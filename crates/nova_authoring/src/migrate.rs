//! `content migrate`: the one-shot offline move of a RON mod to `.nova` (D5).
//!
//! The runtime reads gameplay from `.nova` only and refuses a RON mod that
//! still declares it. This tool is the one path from the old format, kept
//! apart from the runtime so no load carries an adapter.
//!
//! What it writes, per RON content file `x.content.ron` that holds gameplay:
//!
//! - `x.nova` with every gameplay item, lowered by [`nova_decl`]. A section or
//!   ship splits ([`split_section`], [`split_hull`]): its presentation stays
//!   in `x.content.ron`, beside every asset kind (campaigns, styles, lessons,
//!   UI themes, music). A RON file left empty is deleted.
//! - Ids: a gameplay id with no `/` takes the mod's namespace
//!   ([`package_namespace`]; an `editor_` save owns its publish id's). A
//!   leading `<namespace>_` is dropped: `example_arena` becomes
//!   `example/arena`. Every reference in the mod follows, the manifest's
//!   `new_game_scenario` too. An id that a scenario also spawns an object
//!   under is renamed only where a spawn names it as a design.
//! - An explicitly styled RON hull moves its style to its spawns. A spawn's
//!   own style takes precedence.
//! - Stations: a mod's station becomes a `.nova` blueprint, which holds the
//!   root research and no `about` text. An `editor_` save keeps a station the
//!   way the editor writes one: whole, inline in its spawn.
//! - An `editor_` save names the designs a scenario owns
//!   `<scenario>__<node>`, from the old `<scenario>.<node>` and from the
//!   older layout's bare design spawned under its own id.
//!
//! Every note on what a migration dropped is printed. Run `content lint
//! --target` after it.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use nova_assets::{
    draft::prelude::AssetDraft,
    mod_cache::package_namespace,
    mod_refs::{map_prototype_refs, map_strings_and_keys, string_leaves},
    nova_decl, split_hull, split_section,
};
use nova_lang::ast::{Decl, EventHandler, HullRepairDecl, IdPattern, NovaFile, SlashId};
use nova_modding::prelude::{parse_manifest, serialize_content, serialize_manifest, RonAssetType};
use nova_scenario::prelude::{SectionSource, ShipDesign, ShipDesignSource, StationDesignSource};
use serde_json::Value;

mod legacy_content;
mod legacy_look;

enum MigrationItem {
    Content(Box<AssetDraft>),
    HullRepair(HullRepairDecl),
    ItemUse(EventHandler),
}

impl MigrationItem {
    fn content(&self) -> Option<&AssetDraft> {
        match self {
            Self::Content(item) => Some(item),
            Self::HullRepair(_) | Self::ItemUse(_) => None,
        }
    }

    fn kind(&self) -> &str {
        match self {
            Self::Content(item) => item.kind(),
            Self::HullRepair(_) => "hull repair",
            Self::ItemUse(_) => "consumable",
        }
    }

    fn id(&self) -> &str {
        match self {
            Self::Content(item) => item.id(),
            Self::HullRepair(rule) => match &rule.target {
                IdPattern::Any => "*",
                IdPattern::Namespace(namespace) => namespace,
                IdPattern::Exact(id) => id.as_str(),
            },
            Self::ItemUse(handler) => handler
                .item_use_repair()
                .expect("migrated repair")
                .0
                .as_str(),
        }
    }

    fn is_gameplay(&self) -> bool {
        match self {
            Self::Content(item) => (**item).clone().into_ron().is_err(),
            Self::HullRepair(_) | Self::ItemUse(_) => true,
        }
    }
}

/// The id prefix of a local editor project.
const EDITOR_PREFIX: &str = "editor_";
/// What joins a scenario and a node in the id of a design the scenario owns,
/// as the editor writes it.
const DESIGN_SEPARATOR: &str = "__";

/// What a migration changed on disk, and what it dropped.
#[derive(Debug, Default)]
pub struct Migration {
    /// Files written, relative to the mod folder.
    pub written: Vec<String>,
    /// Files deleted, relative to the mod folder.
    pub removed: Vec<String>,
    /// What the migration could not carry over, one line each.
    pub notes: Vec<String>,
}

/// Migrate the RON mod in `dir`, whose name is the mod id, in place.
///
/// # Errors
/// The manifest or a content file does not read, an id would land on another,
/// or an item has no `.nova` form. Nothing is written then.
pub fn migrate_dir(dir: &Path) -> Result<Migration, String> {
    let id = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{}: not a mod folder", dir.display()))?
        .to_string();
    let read =
        |path: &str| std::fs::read(dir.join(path)).map_err(|error| format!("{path}: {error}"));
    let bundle = format!("{id}.bundle.ron");
    let manifest = parse_manifest(&read(&bundle)?).map_err(|error| format!("{bundle}: {error}"))?;
    let mut files = Vec::new();
    let mut looks = legacy_look::Looks::default();
    for path in &manifest.content {
        if path.ends_with(".nova") {
            continue;
        }
        // The one reader of RON gameplay: `parse_content` refuses it.
        let bytes = read(path)?;
        let items = std::str::from_utf8(&bytes)
            .map_err(|error| error.to_string())
            .and_then(|source| legacy_content::read(source).map_err(|error| error.to_string()))
            .or_else(|_| legacy_look::read(&bytes, &mut looks))
            .map_err(|error| format!("{path}: {error}"))?;
        files.push((path.clone(), items));
    }
    let planned = plan_with_legacy_looks(&id, manifest, files, &looks)?;
    for (path, bytes) in &planned.write {
        nova_assets::storage::write_atomic(&dir.join(path), bytes)
            .map_err(|error| format!("{path}: {error}"))?;
    }
    for path in &planned.migration.removed {
        std::fs::remove_file(dir.join(path)).map_err(|error| format!("{path}: {error}"))?;
    }
    Ok(planned.migration)
}

/// A migration worked out in memory: the bytes of every file it writes.
pub struct Planned {
    /// Each file to write, relative to the mod folder, with its bytes.
    pub write: Vec<(String, Vec<u8>)>,
    /// The report.
    pub migration: Migration,
}

/// Plan the migration of mod `id`: its manifest and each RON content file it
/// lists, by path.
///
/// # Errors
/// See [`migrate_dir`].
pub fn plan(
    id: &str,
    manifest: nova_mod_format::BundleManifest,
    files: Vec<(String, Vec<AssetDraft>)>,
) -> Result<Planned, String> {
    let files = files
        .into_iter()
        .map(|(path, items)| {
            (
                path,
                items
                    .into_iter()
                    .map(Box::new)
                    .map(MigrationItem::Content)
                    .collect(),
            )
        })
        .collect();
    plan_with_legacy_looks(id, manifest, files, &legacy_look::Looks::default())
}

fn plan_with_legacy_looks(
    id: &str,
    mut manifest: nova_mod_format::BundleManifest,
    files: Vec<(String, Vec<MigrationItem>)>,
    looks: &legacy_look::Looks,
) -> Result<Planned, String> {
    let editor = id.starts_with(EDITOR_PREFIX);
    let namespace = package_namespace(id.strip_prefix(EDITOR_PREFIX).unwrap_or(id));
    let mut notes = looks.notes.clone();
    let all: Vec<&MigrationItem> = files.iter().flat_map(|(_, items)| items).collect();
    let spawn_ids = spawn_ids(
        &all.iter()
            .filter_map(|item| item.content())
            .collect::<Vec<_>>(),
    )?;
    let renames = renames(id, &namespace, editor, &all, &spawn_ids)?;

    let mut migrated: Vec<(String, Vec<MigrationItem>)> = Vec::new();
    for (path, items) in files {
        let mut out = Vec::new();
        for item in items {
            out.push(match item {
                MigrationItem::Content(item) => MigrationItem::Content(Box::new(renamed(
                    &style_legacy_spawns(*item, looks)?,
                    &renames,
                    &spawn_ids,
                )?)),
                MigrationItem::ItemUse(mut handler) => {
                    let old = handler
                        .item_use_repair()
                        .expect("migrated repair")
                        .0
                        .as_str();
                    if let Some(to) = renames.get(old).filter(|_| !spawn_ids.contains(old)) {
                        handler.rename_repair_item(SlashId::new(to));
                    }
                    MigrationItem::ItemUse(handler)
                }
                MigrationItem::HullRepair(mut rule) => {
                    let change = |id: &str| renames.get(id).filter(|_| !spawn_ids.contains(id));
                    if let Some(item) = change(rule.item.as_str()) {
                        rule.item = SlashId::new(item);
                    }
                    match &mut rule.target {
                        IdPattern::Exact(id) => {
                            if let Some(target) = change(id.as_str()) {
                                *id = SlashId::new(target);
                            }
                        }
                        IdPattern::Namespace(id) => {
                            if let Some(target) = change(id) {
                                id.clone_from(target);
                            }
                        }
                        IdPattern::Any => {}
                    }
                    MigrationItem::HullRepair(rule)
                }
            });
        }
        migrated.push((path, out));
    }
    // An editor save's stations go inline into their spawns.
    let stations: BTreeMap<String, AssetDraft> = migrated
        .iter()
        .flat_map(|(_, items)| items.iter().filter_map(MigrationItem::content))
        .filter(|item| editor && matches!(item, AssetDraft::Station(_)))
        .map(|item| (item.id().to_string(), item.clone()))
        .collect();
    if !stations.is_empty() {
        for (_, items) in &mut migrated {
            items.retain(|item| !matches!(item.content(), Some(AssetDraft::Station(_))));
            for item in items.iter_mut() {
                if let MigrationItem::Content(item) = item {
                    **item = inline_stations(item, &stations)?;
                }
            }
        }
    }

    // A hull with a patched or inline section has no blueprint form. A spawn
    // holds it inline, as the `.nova` scenario vocabulary takes it.
    let hulls: BTreeMap<String, ShipDesign> = migrated
        .iter()
        .flat_map(|(_, items)| items.iter().filter_map(MigrationItem::content))
        .filter_map(|item| match item {
            AssetDraft::Ship(ship) if !is_blueprint(&ship.design) => {
                Some((ship.id.as_str().to_string(), ship.design.clone()))
            }
            _ => None,
        })
        .collect();
    if !hulls.is_empty() {
        for item in migrated.iter().flat_map(|(_, items)| items) {
            let leaves = match item {
                MigrationItem::Content(item)
                    if matches!(item.as_ref(), AssetDraft::Scenario(_) | AssetDraft::Ship(_)) =>
                {
                    continue
                }
                MigrationItem::Content(item) => string_leaves(item),
                MigrationItem::ItemUse(_) => vec![item.id().to_owned()],
                MigrationItem::HullRepair(rule) => {
                    let mut leaves = vec![rule.item.to_string()];
                    if !matches!(rule.target, IdPattern::Any) {
                        leaves.push(item.id().to_owned());
                    }
                    leaves
                }
            };
            if let Some(hull) = hulls.keys().find(|hull| leaves.contains(hull)) {
                return Err(format!(
                    "ship '{hull}' patches or inlines a section, so it has no .nova blueprint, \
                     and {} '{}' names it",
                    item.kind(),
                    item.id()
                ));
            }
        }
        for hull in hulls.keys() {
            notes.push(format!(
                "ship '{hull}' patches or inlines a section: each spawn holds it inline"
            ));
        }
        for (_, items) in &mut migrated {
            items.retain(|item| {
                !hulls.contains_key(item.id())
                    || !matches!(item.content(), Some(AssetDraft::Ship(_)))
            });
            for item in items.iter_mut() {
                if let MigrationItem::Content(item) = item {
                    **item = inline_hulls(item, &hulls)?;
                }
            }
        }
    }

    let mut write = Vec::new();
    let mut written = Vec::new();
    let mut removed = Vec::new();
    let mut content = Vec::new();
    for path in &manifest.content {
        let Some((_, items)) = migrated.iter().find(|(held, _)| held == path) else {
            content.push(path.clone());
            continue;
        };
        let mut decls = Vec::new();
        let mut ron = Vec::new();
        for item in items {
            match item {
                MigrationItem::Content(item) => {
                    let (decl, asset) = lowered(item, &mut notes)?;
                    decls.extend(decl);
                    ron.extend(asset);
                }
                MigrationItem::HullRepair(rule) => decls.push(Decl::HullRepair(rule.clone())),
                MigrationItem::ItemUse(handler) => decls.push(Decl::GlobalEvent(handler.clone())),
            }
        }
        if decls.is_empty() {
            let bytes = serialize_content(&ron).map_err(|error| format!("{path}: {error}"))?;
            write.push((path.clone(), bytes.into_bytes()));
            written.push(path.clone());
            content.push(path.clone());
            continue;
        }
        let nova = format!("{}.nova", path.strip_suffix(".content.ron").unwrap_or(path));
        if ron.is_empty() {
            removed.push(path.clone());
        } else {
            let bytes = serialize_content(&ron).map_err(|error| format!("{path}: {error}"))?;
            write.push((path.clone(), bytes.into_bytes()));
            written.push(path.clone());
            content.push(path.clone());
        }
        let source = nova_lang::format::format_nova(&NovaFile {
            mod_header: None,
            decls,
        });
        write.push((nova.clone(), source.into_bytes()));
        written.push(nova.clone());
        content.push(nova);
    }
    manifest.content = content;
    if let Some(start) = &manifest.new_game_scenario {
        if let Some(to) = renames.get(start) {
            manifest.new_game_scenario = Some(to.clone());
        }
    }
    let bundle = format!("{id}.bundle.ron");
    let bytes = serialize_manifest(&manifest).map_err(|error| format!("{bundle}: {error}"))?;
    write.push((bundle.clone(), bytes.into_bytes()));
    written.push(bundle);
    Ok(Planned {
        write,
        migration: Migration {
            written,
            removed,
            notes,
        },
    })
}

/// The `.nova` declaration of `item` and the RON asset it leaves: an asset
/// kind stays RON whole, a section or hull leaves its presentation.
fn lowered(
    item: &AssetDraft,
    notes: &mut Vec<String>,
) -> Result<(Option<Decl>, Option<RonAssetType>), String> {
    let item = match item.clone().into_ron() {
        Ok(asset) => return Ok((None, Some(asset))),
        Err(gameplay) => gameplay,
    };
    Ok(match item.as_ref() {
        AssetDraft::Section(config) => {
            let (decl, presentation) = split_section(config)
                .map_err(|error| format!("section '{}': {error}", config.base.id))?;
            (
                Some(Decl::Section(decl)),
                Some(RonAssetType::SectionPresentation(Box::new(presentation))),
            )
        }
        AssetDraft::Ship(ship) => {
            let (decl, presentation) = split_hull(ship.id.as_str(), &ship.name, &ship.design)?;
            (
                Some(Decl::Ship(decl)),
                Some(RonAssetType::ShipPresentation(Box::new(presentation))),
            )
        }
        AssetDraft::Station(station) => {
            let (decl, presentation) =
                split_hull(station.id.as_str(), &station.name, &station.design.hull)?;
            notes.push(format!(
                "station '{}': a .nova station holds the root research, not {:?}, and no about text",
                station.id.as_str(),
                station
                    .design
                    .research
                    .iter()
                    .map(|node| node.as_str())
                    .collect::<Vec<_>>()
            ));
            (
                Some(Decl::Station(decl)),
                Some(RonAssetType::ShipPresentation(Box::new(presentation))),
            )
        }
        other => (Some(nova_decl(other)?), None),
    })
}

/// Every id a scenario spawns an object under.
fn spawn_ids(items: &[&AssetDraft]) -> Result<BTreeSet<String>, String> {
    fn walk(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::Array(values) => values.iter().for_each(|value| walk(value, out)),
            Value::Object(map) => {
                if let Some(Value::Object(base)) = map.get("base") {
                    if let (Some(Value::String(id)), true) =
                        (base.get("id"), base.contains_key("position"))
                    {
                        out.insert(id.clone());
                    }
                }
                map.values().for_each(|value| walk(value, out));
            }
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    for item in items
        .iter()
        .filter(|item| matches!(item, AssetDraft::Scenario(_)))
    {
        walk(&json(item)?, &mut out);
    }
    Ok(out)
}

/// The new id of each gameplay id the migration moves.
fn renames(
    mod_id: &str,
    namespace: &str,
    editor: bool,
    items: &[&MigrationItem],
    spawn_ids: &BTreeSet<String>,
) -> Result<BTreeMap<String, String>, String> {
    let local = |id: &str| {
        let tail = id
            .strip_prefix(&format!("{namespace}{DESIGN_SEPARATOR}"))
            .or_else(|| id.strip_prefix(&format!("{namespace}_")))
            .unwrap_or(id);
        let tail: String = tail
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        format!("{namespace}/{tail}")
    };
    let mut renames = BTreeMap::new();
    let scenarios: Vec<&str> = items
        .iter()
        .filter(|item| matches!(item.content(), Some(AssetDraft::Scenario(_))))
        .map(|item| item.id())
        .collect();
    for id in &scenarios {
        if !id.contains('/') {
            let to = if editor && *id == format!("{EDITOR_PREFIX}{namespace}") {
                format!("{namespace}/{namespace}")
            } else {
                local(id)
            };
            renames.insert((*id).to_string(), to);
        }
    }
    let scenario_of = |id: &str| renames.get(id).cloned().unwrap_or_else(|| id.to_string());
    let mut owned = BTreeMap::new();
    if editor {
        for item in items.iter().filter(|item| {
            matches!(
                item.content(),
                Some(AssetDraft::Ship(_) | AssetDraft::Station(_))
            )
        }) {
            let id = item.id();
            // `<scenario>.<node>`, as a resave of the one-scenario layout wrote.
            if let Some((scenario, node)) = id.split_once('.') {
                if scenarios.contains(&scenario) {
                    owned.insert(
                        id.to_string(),
                        format!("{}{DESIGN_SEPARATOR}{node}", scenario_of(scenario)),
                    );
                    continue;
                }
            }
            // A bare design the one-scenario layout spawned under its own id.
            if !id.contains('/') && spawn_ids.contains(id) && scenarios.len() == 1 {
                owned.insert(
                    id.to_string(),
                    format!("{}{DESIGN_SEPARATOR}{id}", scenario_of(scenarios[0])),
                );
            }
        }
    }
    for item in items.iter().filter(|item| item.is_gameplay()) {
        let id = item.id();
        if renames.contains_key(id) {
            continue;
        }
        // An id already under the mod's own id, which may hold a `-` a
        // namespace may not.
        if let Some((owner, tail)) = id.split_once('/') {
            if owner == mod_id && owner != namespace {
                renames.insert(id.to_string(), format!("{namespace}/{tail}"));
            }
            continue;
        }
        let to = owned.get(id).cloned().unwrap_or_else(|| local(id));
        renames.insert(id.to_string(), to);
    }
    // Ids are unique per kind: an item and a recipe may share one.
    let mut seen = BTreeMap::new();
    for item in items {
        let id = item.id();
        let to = renames.get(id).map_or(id, String::as_str);
        if let Some(other) = seen.insert((item.kind(), to.to_string()), id) {
            return Err(format!(
                "{} '{other}' and '{id}' would both be '{to}'",
                item.kind()
            ));
        }
    }
    Ok(renames)
}

/// `item` under the new ids. An id a scenario also spawns an object under
/// moves only where a spawn names it as a design, so the object keeps its id.
fn renamed(
    item: &AssetDraft,
    renames: &BTreeMap<String, String>,
    spawn_ids: &BTreeSet<String>,
) -> Result<AssetDraft, String> {
    let whole = |leaf: &str| {
        renames
            .get(leaf)
            .filter(|_| !spawn_ids.contains(leaf))
            .cloned()
    };
    let designs = |leaf: &str| renames.get(leaf).cloned();
    let item = map_strings_and_keys(item, &whole)?;
    let item = map_prototype_refs(&item, &designs)?;
    let own = item.id().to_string();
    match renames.get(&own) {
        Some(to) if spawn_ids.contains(&own) => with_id(&item, to),
        _ => Ok(item),
    }
}

/// `item` with its own id set to `id`.
fn with_id(item: &AssetDraft, id: &str) -> Result<AssetDraft, String> {
    let mut value = json(item)?;
    if let Value::Object(body) = &mut value {
        body.insert("id".to_string(), Value::String(id.to_string()));
    }
    content(item, value)
}

/// Apply catalog styles read from the old RON before renaming their design ids.
fn style_legacy_spawns(item: AssetDraft, looks: &legacy_look::Looks) -> Result<AssetDraft, String> {
    fn walk(value: &mut Value, looks: &legacy_look::Looks) {
        match value {
            Value::Array(values) => values.iter_mut().for_each(|value| walk(value, looks)),
            Value::Object(map) => {
                if let Some(source) = map.get("design").and_then(|design| design.get("Prototype")) {
                    let style = match source {
                        Value::String(id) => looks.stations.get(id),
                        Value::Object(ship) => ship
                            .get("id")
                            .and_then(Value::as_str)
                            .and_then(|id| looks.ships.get(id)),
                        _ => None,
                    };
                    if let Some(style) = style {
                        map.entry("look")
                            .or_insert_with(|| serde_json::json!({"style": style}));
                    }
                }
                map.values_mut().for_each(|value| walk(value, looks));
            }
            _ => {}
        }
    }
    if matches!(item, AssetDraft::Scenario(_))
        && !(looks.ships.is_empty() && looks.stations.is_empty())
    {
        let mut value = json(&item)?;
        walk(&mut value, looks);
        content(&item, value)
    } else {
        Ok(item)
    }
}

/// `item` with each spawn of an editor station holding that station whole.
fn inline_stations(
    item: &AssetDraft,
    stations: &BTreeMap<String, AssetDraft>,
) -> Result<AssetDraft, String> {
    let AssetDraft::Scenario(scenario) = item else {
        return Ok(item.clone());
    };
    let mut value = serde_json::to_value(scenario).map_err(|error| error.to_string())?;
    fn walk(value: &mut Value, stations: &BTreeMap<String, AssetDraft>) -> Result<(), String> {
        match value {
            Value::Array(values) => {
                for value in values {
                    walk(value, stations)?;
                }
            }
            Value::Object(map) => {
                if let Some(Value::Object(station)) = map.get_mut("Station") {
                    let named = station
                        .get("design")
                        .and_then(|design| design.get("Prototype"))
                        .and_then(Value::as_str)
                        .and_then(|id| stations.get(id));
                    if let Some(AssetDraft::Station(design)) = named {
                        let inline = StationDesignSource::Inline(design.design.clone());
                        station.insert(
                            "design".to_string(),
                            serde_json::to_value(inline).map_err(|error| error.to_string())?,
                        );
                    }
                }
                for value in map.values_mut() {
                    walk(value, stations)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    walk(&mut value, stations)?;
    let scenario = serde_json::from_value(value).map_err(|error| error.to_string())?;
    Ok(AssetDraft::Scenario(scenario))
}

/// Whether `design` places only catalog sections, each as it is.
fn is_blueprint(design: &ShipDesign) -> bool {
    design.sections.iter().all(|placed| {
        matches!(&placed.source, SectionSource::Prototype { patch, .. } if patch.is_empty())
    })
}

/// `item` with each spawn of a hull in `hulls` holding it inline,
/// with its section patches over the hull's own, field by field.
fn inline_hulls(
    item: &AssetDraft,
    hulls: &BTreeMap<String, ShipDesign>,
) -> Result<AssetDraft, String> {
    fn walk(value: &mut Value, hulls: &BTreeMap<String, ShipDesign>) -> Result<(), String> {
        match value {
            Value::Array(values) => {
                for value in values {
                    walk(value, hulls)?;
                }
            }
            Value::Object(map) => {
                let named = map
                    .get("design")
                    .and_then(|design| design.get("Prototype"))
                    .and_then(|source| source.get("id"))
                    .and_then(Value::as_str)
                    .is_some_and(|id| hulls.contains_key(id));
                if named {
                    let source: ShipDesignSource =
                        serde_json::from_value(map["design"].clone()).map_err(|e| e.to_string())?;
                    let inline = ShipDesignSource::Inline(inlined(&source, hulls)?);
                    map.insert(
                        "design".to_string(),
                        serde_json::to_value(inline).map_err(|e| e.to_string())?,
                    );
                }
                for value in map.values_mut() {
                    walk(value, hulls)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    if !matches!(item, AssetDraft::Scenario(_)) {
        return Ok(item.clone());
    }
    let mut value = json(item)?;
    walk(&mut value, hulls)?;
    content(item, value)
}

/// The hull a prototype spawn of a hull in `hulls` resolves to, as a design.
fn inlined(
    source: &ShipDesignSource,
    hulls: &BTreeMap<String, ShipDesign>,
) -> Result<ShipDesign, String> {
    let ShipDesignSource::Prototype {
        id,
        section_patches,
    } = source
    else {
        return Err("an inline spawn has no hull to inline".to_string());
    };
    let mut design = hulls[id.as_str()].clone();
    for placed in &mut design.sections {
        let Some(spawn) = section_patches.get(&placed.id) else {
            continue;
        };
        if let Some(position) = spawn.position {
            placed.position = position;
        }
        if let Some(rotation) = spawn.rotation {
            placed.rotation = rotation;
        }
        let SectionSource::Prototype { patch, .. } = &mut placed.source else {
            return Err(format!(
                "ship '{id}' section '{}' is inline and a spawn patches it",
                placed.id
            ));
        };
        if spawn.config.health.is_some() {
            patch.health = spawn.config.health;
        }
        match (&patch.kind, &spawn.config.kind) {
            (_, None) => {}
            (None, Some(kind)) => patch.kind = Some(kind.clone()),
            (Some(_), Some(_)) => {
                return Err(format!(
                    "ship '{id}' section '{}': the hull and a spawn both patch its kind",
                    placed.id
                ))
            }
        }
    }
    for section in section_patches.keys() {
        if !design.sections.iter().any(|placed| &placed.id == section) {
            return Err(format!(
                "a spawn of ship '{id}' patches no section '{section}'"
            ));
        }
    }
    Ok(design)
}

/// The payload of `item` as JSON, for the string and spawn walks.
fn json(item: &AssetDraft) -> Result<Value, String> {
    item.to_json()
        .map_err(|error| format!("{} '{}': {error}", item.kind(), item.id()))
}

/// `value` decoded as the payload of `item`'s kind.
fn content(item: &AssetDraft, value: Value) -> Result<AssetDraft, String> {
    item.with_json(value)
        .map_err(|error| format!("{} '{}': {error}", item.kind(), item.id()))
}

/// The folder of mod `target`: a folder on disk, or an in-repo mod id.
pub fn resolve(target: &str) -> Option<PathBuf> {
    crate::lint_walk::resolve_target(target)
}

#[cfg(test)]
mod tests {
    use nova_assets::draft::prelude::AssetDraft;
    use nova_lang::ast::Decl;
    use nova_mod_format::BundleManifest;
    use nova_scenario::prelude::{
        EventActionConfig, EventFilterConfig, ScenarioConfig, ScenarioObjectKind, SectionSource,
        ShipDesign, ShipDesignSource,
    };

    /// A one-section hull of `source`.
    fn ship(id: &str, source: &str) -> String {
        format!(
            r#"Ship((id: "{id}", name: "Hulk", design: (sections: [(id: "hull",
            position: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0),
            source: {source})], presentation: (style: Some("base/industrial")))))"#
        )
    }

    /// A spawn of design `design` under object id `id`.
    fn spawn(id: &str, design: &str) -> String {
        format!(
            r#"SpawnScenarioObject((base: (id: "{id}", name: "Hulk",
            position: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0)),
            kind: Spaceship((initial_velocity: (0.0, 0.0, 0.0), design: {design},
            controller: r#None, inventory: {{}}, lootable: false, credits: 0))))"#
        )
    }

    /// A scenario `id` that spawns `spawns` and ends when object `hulk` dies.
    fn scenario(id: &str, spawns: &[String]) -> String {
        format!(
            r#"Scenario((id: "{id}", name: "Range", description: "A range.",
            cubemap: "dep://base/textures/cubemap.png",
            world: Void((interface: [Map, Hull])),
            events: [(name: OnStart, actions: [{}]),
            (name: OnDestroyed, once: Some("hulk_down"), filters: [Entity((id: Some("hulk")))],
            actions: [])]))"#,
            spawns.join(",")
        )
    }

    /// The `.nova` declarations and RON items mod `id` migrates to.
    fn migrated(id: &str, items: &[String]) -> (Vec<Decl>, Vec<AssetDraft>) {
        let path = format!("{id}.content.ron");
        let manifest: BundleManifest = ron::de::from_str(&format!(
            r#"(content: ["{path}"], meta: (name: "Old", version: "0.1.0"))"#
        ))
        .expect("the manifest parses");
        let mut looks = super::legacy_look::Looks::default();
        let items =
            super::legacy_look::read(format!("[{}]", items.join(",")).as_bytes(), &mut looks)
                .expect("the offline reader converts the old RON");
        let planned = super::plan_with_legacy_looks(id, manifest, vec![(path, items)], &looks)
            .expect("it migrates");
        let read = |suffix: &str| {
            planned
                .write
                .iter()
                .find(|(path, _)| path.ends_with(suffix))
                .map(|(_, bytes)| String::from_utf8(bytes.clone()).expect("text"))
        };
        let nova = nova_lang::parser::parse_nova(&read(".nova").expect("a .nova file"))
            .expect("the .nova file parses");
        // The installed loader's own decode: a migrated RON file loads.
        let ron = read(".content.ron").map_or_else(Vec::new, |text| {
            nova_modding::prelude::parse_content(text.as_bytes())
                .expect("the RON file loads")
                .into_iter()
                .map(AssetDraft::from)
                .collect()
        });
        (nova.decls, ron)
    }

    #[test]
    fn legacy_hull_repairs_migrate_with_the_item_id_and_pattern() {
        use nova_lang::ast::{HullRepairDecl, IdPattern, SlashId};

        let rule = HullRepairDecl {
            target: IdPattern::Exact(SlashId::new("base/light_hull_section")),
            item: SlashId::new("plate"),
            health: 35.0,
            duration_secs: 2.0,
            span: Default::default(),
        };
        let (decls, ron) = migrated(
            "old-mod",
            &[
                format!(
                    "HullRepair({})",
                    ron::to_string(&rule).expect("serialize legacy rule")
                ),
                r#"Item((id: "plate", name: "Plate", about: "Repair stock", category: Repair,
                mass_g: 100, target_price_cr: 5))"#
                    .to_owned(),
            ],
        );
        assert!(ron.is_empty());
        let [Decl::HullRepair(repair), Decl::Item(item)] = decls.as_slice() else {
            panic!("the rule and item must keep their order in .nova: {decls:?}");
        };
        assert_eq!(repair.target, rule.target);
        assert_eq!(repair.item, item.id);
        assert_eq!(item.id.as_str(), "old_mod/plate");
        assert_eq!((repair.health, repair.duration_secs), (35.0, 2.0));
    }

    #[test]
    fn legacy_consumable_migrates_to_an_explicit_item_use_handler() {
        let (decls, ron) = migrated(
            "old-mod",
            &[
                r#"Item((id: "kit", name: "Kit", about: "Repair stock", category: Repair,
                mass_g: 100, target_price_cr: 5))"#
                    .to_owned(),
                r#"Consumable((item: "kit", effect: Repair(health: 80.0, duration_secs: 10.0)))"#
                    .to_owned(),
            ],
        );
        assert!(ron.is_empty());
        let [Decl::Item(item), Decl::GlobalEvent(handler)] = decls.as_slice() else {
            panic!("{decls:?}");
        };
        let (filter, repair) =
            nova_lang::compile::compile_item_use(handler, |id| id == &item.id).unwrap();
        assert_eq!(filter.as_str(), "old_mod/kit");
        assert_eq!(handler.actions[0].name, "consume_item");
        assert_eq!((repair.health, repair.duration_secs), (80.0, 10.0));
    }

    fn lifted_scenario(decls: &[Decl]) -> ScenarioConfig {
        let file = nova_lang::ast::NovaFile {
            mod_header: None,
            decls: decls.to_vec(),
        };
        nova_assets::lift_nova_file(&file)
            .content
            .into_iter()
            .find_map(|item| match item {
                AssetDraft::Scenario(scenario) => Some(scenario),
                _ => None,
            })
            .expect("a scenario lifts")
    }

    /// Each spawned design source, by object id.
    fn spawned(scenario: &ScenarioConfig) -> Vec<(String, ShipDesignSource)> {
        scenario.events[0]
            .actions
            .iter()
            .filter_map(|action| match action {
                EventActionConfig::SpawnScenarioObject(object) => match &object.kind {
                    ScenarioObjectKind::Spaceship(ship) => {
                        Some((object.base.id.clone(), ship.design.clone()))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// An old editor save named its one scenario after the mod and spawned a
    /// bare design under the design's own id; a resave named a design
    /// `<scenario>.<node>`. Both land as `<scenario>__<node>` in the publish
    /// namespace. The spawn ids and the handler that names one stand.
    #[test]
    fn an_old_editor_save_names_its_designs_by_scenario_and_keeps_its_spawn_ids() {
        let hull = r#"Prototype(id: "base/light_hull_section")"#;
        let (decls, _) = migrated(
            "editor_old",
            &[
                scenario(
                    "editor_old",
                    &[
                        spawn("hulk", r#"Prototype(id: "hulk")"#),
                        spawn(
                            "drone",
                            r#"Prototype(id: "editor_old.drone", style: Some("base/salvage"))"#,
                        ),
                    ],
                ),
                ship("hulk", hull),
                ship("editor_old.drone", hull),
            ],
        );

        let ships: Vec<&str> = decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Ship(ship) => Some(ship.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(ships, ["old/old__hulk", "old/old__drone"]);
        let scenario = lifted_scenario(&decls);
        assert_eq!(scenario.id, "old/old");
        let styles: Vec<_> = scenario.events[0]
            .actions
            .iter()
            .filter_map(|action| {
                let EventActionConfig::SpawnScenarioObject(object) = action else {
                    return None;
                };
                let ScenarioObjectKind::Spaceship(ship) = &object.kind else {
                    return None;
                };
                ship.look.style.as_deref()
            })
            .collect();
        assert_eq!(styles, ["base/industrial", "base/salvage"]);
        for (object, design) in spawned(&scenario) {
            let ShipDesignSource::Prototype { id, .. } = design else {
                panic!("{object} spawns a catalog design")
            };
            assert_eq!(id.as_str(), format!("old/old__{object}"));
        }
        assert!(
            matches!(
                &scenario.events[1].filters[..],
                [EventFilterConfig::Entity(entity)] if entity.id.as_deref() == Some("hulk")
            ),
            "the handler still names the spawn"
        );
    }

    /// A hull that patches a section has no `.nova` blueprint form. Each
    /// spawn holds it inline, with the spawn's own patches over the hull's.
    #[test]
    fn a_patched_hull_moves_inline_into_each_spawn() {
        let patched = r#"Prototype(id: "base/light_hull_section", patch: (health: Some(50.0)))"#;
        let (decls, _) = migrated(
            "range",
            &[
                scenario(
                    "range",
                    &[
                        spawn("hulk", r#"Prototype(id: "rig")"#),
                        spawn(
                            "tough",
                            r#"Prototype(id: "rig", section_patches: {"hull": (config: (health: Some(90.0)))})"#,
                        ),
                    ],
                ),
                ship("rig", patched),
            ],
        );

        assert!(
            !decls.iter().any(|decl| matches!(decl, Decl::Ship(_))),
            "no blueprint is left: {decls:?}"
        );
        let health = |design: &ShipDesign| match &design.sections[0].source {
            SectionSource::Prototype { patch, .. } => patch.health,
            SectionSource::Inline(_) => None,
        };
        let spawned = spawned(&lifted_scenario(&decls));
        let inline: Vec<(&str, Option<f32>)> = spawned
            .iter()
            .map(|(object, design)| {
                let ShipDesignSource::Inline(design) = design else {
                    panic!("{object} holds its hull")
                };
                (object.as_str(), health(design))
            })
            .collect();
        assert_eq!(inline, [("hulk", Some(50.0)), ("tough", Some(90.0))]);
    }
}
