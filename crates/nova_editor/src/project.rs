//! The mod a builder works on: every item of every kind, one of them open.
//!
//! [`ModProject`] is the model and the ECS node tree is the one asset open in
//! it. The document is the truth for that asset while it is open. Switching
//! lowers it back first ([`lower_open_document`]), so what the project holds for
//! the open scenario may lag the nodes and never the other way round.
//!
//! Lowering happens only when the nodes differ from what was last lowered. A
//! scenario nobody edited is never rewritten, so a hand-written one keeps every
//! field the document has no node for.
//!
//! UNDO. There is one stack for the project, in the order things happened
//! ([`crate::history`]). A snapshot holds the nodes and the [`ProjectData`] they
//! stood beside, so restoring one puts back the asset that was open at the time
//! through the same diff an in-document step uses. Opening another asset is not
//! a step; it lowers and moves on, and Ctrl+Z after it walks back into the
//! asset the last edit was made in.

pub(crate) mod ids;
pub(crate) mod package;
pub(crate) mod ship;
pub(crate) mod store;
pub(crate) mod trail;
pub(crate) mod verbs;

use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

use bevy::prelude::*;
use nova_assets::{
    draft::prelude::AssetDraft,
    mod_refs::prelude::{names_string, prototype_refs, string_leaves},
    prelude::EnabledMods,
};
use nova_events::units::prelude::Meters3;
use nova_lang::ast::{Decl, EventHandler, HullRepairDecl, IdPattern};
use nova_modding::prelude::ModMeta;
use nova_scenario::prelude::{
    EventActionConfig, ScenarioConfig, ScenarioEventConfig, ScenarioObjectConfig,
};

use self::{
    ids::{is_nova_kind, namespace_of, owned_node, scenario_id},
    store::{bundle_file, content_file, new_meta, nova_file},
};
use crate::{bundle::is_layout, config::EditorViewType, template::ScenarioTemplate};

/// What [`AssetDraft::kind`] says for a scenario.
pub(crate) const SCENARIO_KIND: &str = "scenario";

/// How the editor treats one content kind. The one table a new kind joins: a row
/// here lists it in the Assets tab, and `opens` and `add` turn its rows on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KindRow {
    /// What [`AssetDraft::kind`] says.
    pub(crate) kind: &'static str,
    /// The group heading.
    pub(crate) heading: &'static str,
    /// Whether a double click opens an item of this kind.
    pub(crate) opens: bool,
    /// Whether a New Asset tree offers it. True only where choosing the row
    /// makes an item that opens, saves and lints: a kind the editor cannot
    /// make is not offered at all ([`crate::ui::menu_context::verb_state`]).
    pub(crate) add: bool,
}

/// Every content kind, in Assets tab order.
pub(crate) const KINDS: [KindRow; 18] = [
    KindRow::made("scenario", "Scenarios"),
    KindRow::made("ship", "Ships"),
    KindRow::made("section", "Sections"),
    KindRow::made("campaign", "Campaigns"),
    KindRow::made("style", "Styles"),
    KindRow::made("palette", "Palettes"),
    KindRow::listed("lesson", "Lessons"),
    KindRow::made("ui theme", "UI Themes"),
    KindRow::made("item", "Items"),
    KindRow::made("start role", "Start Roles"),
    KindRow::listed("job", "Jobs"),
    KindRow::made("cargo", "Cargo Tables"),
    KindRow::listed("hull repair", "Hull Repairs"),
    KindRow::made("recipe", "Recipes"),
    KindRow::made("consumable", "Consumables"),
    KindRow::listed("research node", "Research Nodes"),
    KindRow::made("encounter", "Encounters"),
    KindRow::made("music track", "Music Tracks"),
];

impl KindRow {
    /// A kind the editor makes blank and opens.
    const fn made(kind: &'static str, heading: &'static str) -> Self {
        Self {
            kind,
            heading,
            opens: true,
            add: true,
        }
    }

    /// A kind the editor lists and keeps through a save, and neither opens
    /// nor makes.
    const fn listed(kind: &'static str, heading: &'static str) -> Self {
        Self {
            kind,
            heading,
            opens: false,
            add: false,
        }
    }
}

/// One content file: its path in the mod, and its items in file order.
///
/// Items are shared with every snapshot that holds them, and an unchanged item
/// stays the same `Arc`, which is how a save knows a file needs no rewrite.
///
/// A `.nova` file ([`is_nova_file`]) holds only the kinds [`is_nova_kind`]
/// names, lifted into `items`; its other declarations ride in `kept`.
#[derive(Debug, Clone)]
pub(crate) struct ContentFile {
    /// Relative to the mod's directory.
    pub(crate) path: String,
    /// The items, of any kind a file of this format holds.
    pub(crate) items: Vec<Arc<AssetDraft>>,
    /// The `.nova` declarations the editor does not lift, written back after
    /// the items. Empty for a RON file.
    pub(crate) kept: Arc<Vec<nova_lang::ast::Decl>>,
}

impl ContentFile {
    /// An empty file at `path`.
    pub(crate) fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            items: vec![],
            kept: Arc::default(),
        }
    }
}

/// Whether the content file at `path` is `.nova` source rather than RON.
pub(crate) fn is_nova_file(path: &str) -> bool {
    path.ends_with(".nova")
}

/// Everything about a mod an undo step can change.
#[derive(Debug, Clone)]
pub(crate) struct ProjectData {
    /// The manifest's description of the mod.
    pub(crate) meta: ModMeta,
    /// The binary files the manifest declares.
    pub(crate) resources: Vec<String>,
    /// Kept for the write. The merge ignores it on any mod but the base game.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "only Package reads this, and the web has no Package"
        )
    )]
    pub(crate) new_game_scenario: Option<String>,
    /// Kept for the write. The merge ignores it on any mod but the base game.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "only Package reads this, and the web has no Package"
        )
    )]
    pub(crate) training_scenario: Option<String>,
    /// Kept for the write. The merge ignores it on any mod but the base game.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "only Package reads this, and the web has no Package"
        )
    )]
    pub(crate) rock_designs: Option<nova_modding::prelude::RockDesignIds>,
    /// The content, in the mod's own file grouping.
    pub(crate) files: Vec<ContentFile>,
    /// The asset open in the document. `None` in a mod that holds no scenario
    /// and has opened nothing else.
    pub(crate) open: Option<OpenAsset>,
}

/// What kind of document is open, which decides its views and its menus.
///
/// Derived, never stored: from the open asset ([`ProjectData::open`]). Every
/// asset opens alone; see [`ship`] for how a ship stands on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DocumentType {
    /// A scenario: its world and its script.
    Scenario,
    /// One ship, alone at identity: a design of the mod, or an ad-hoc ship a
    /// scenario placed.
    Ship,
    /// A section on the bench.
    Section,
    /// Any other item on the bench: a campaign, a style, a UI theme, an item,
    /// a start role or a cargo.
    Form,
}

impl DocumentType {
    /// The document `open` stands for. With nothing open the document is a
    /// scenario: the editor founds one.
    pub(crate) fn of(open: Option<&OpenAsset>) -> Self {
        match open.map(|open| open.kind) {
            None | Some(SCENARIO_KIND) => Self::Scenario,
            Some(kind) if ship::is_ship_kind(kind) => Self::Ship,
            Some("section") => Self::Section,
            Some(_) => Self::Form,
        }
    }

    /// The document open in `world` now.
    pub(crate) fn open_in(world: &World) -> Self {
        let open = world
            .get_resource::<ModProject>()
            .and_then(|project| project.data.open.as_ref());
        Self::of(open)
    }

    /// Its views, the first the one it opens on.
    pub(crate) fn views(self) -> &'static [EditorViewType] {
        match self {
            Self::Scenario => &[EditorViewType::Scene, EditorViewType::Events],
            Self::Ship => &[EditorViewType::Ship],
            Self::Section => &[EditorViewType::Section],
            Self::Form => &[EditorViewType::Form],
        }
    }
}

/// Keep the view one the open document has: a ship shows the Ship view, a
/// scenario the Scene, and an item its own view. Not a step and not an edit,
/// so the unsaved mark never moves for it.
pub(crate) fn conform_view(project: Option<Res<ModProject>>, mut view: ResMut<EditorViewType>) {
    let open = project
        .as_ref()
        .and_then(|project| project.data.open.as_ref());
    let views = DocumentType::of(open).views();
    if !views.contains(&*view) {
        *view = views[0];
    }
}

/// [`conform_view`] for a verb that holds the world, so the view is right the
/// moment the verb returns.
pub(crate) fn conform_view_now(world: &mut World) {
    let views = DocumentType::open_in(world).views();
    if let Some(mut view) = world.get_resource_mut::<EditorViewType>() {
        if !views.contains(&*view) {
            *view = views[0];
        }
    }
}

/// Which item of the mod stands in the document, by kind and id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenAsset {
    /// What [`AssetDraft::kind`] says.
    pub(crate) kind: &'static str,
    /// What [`AssetDraft::id`] says.
    pub(crate) id: String,
}

impl OpenAsset {
    /// The scenario `id`.
    pub(crate) fn scenario(id: impl Into<String>) -> Self {
        Self {
            kind: SCENARIO_KIND,
            id: id.into(),
        }
    }

    /// Whether this is a scenario, which the document holds as a node tree. Any
    /// other kind stands on the bench ([`crate::asset`]).
    pub(crate) fn is_scenario(&self) -> bool {
        self.kind == SCENARIO_KIND
    }
}

impl ProjectData {
    /// Every item, in file order.
    pub(crate) fn items(&self) -> impl Iterator<Item = &AssetDraft> {
        self.files
            .iter()
            .flat_map(|file| file.items.iter().map(Arc::as_ref))
    }

    /// Every scenario, in file order.
    pub(crate) fn scenarios(&self) -> impl Iterator<Item = &ScenarioConfig> {
        self.items().filter_map(|item| match item {
            AssetDraft::Scenario(scenario) => Some(scenario),
            _ => None,
        })
    }

    /// The scenario `id`.
    pub(crate) fn scenario(&self, id: &str) -> Option<&ScenarioConfig> {
        self.scenarios().find(|scenario| scenario.id == id)
    }

    /// The id of the scenario open in the document. `None` with no scenario
    /// open, which is also the bench.
    pub(crate) fn open_scenario(&self) -> Option<&str> {
        self.open
            .as_ref()
            .filter(|open| open.is_scenario())
            .map(|open| open.id.as_str())
    }

    /// What the open asset is called: a scenario's name, a section's name, any
    /// other item's id.
    pub(crate) fn open_name(&self) -> Option<String> {
        self.name_of(self.open.as_ref()?)
    }

    /// What asset `open` is called, as [`Self::open_name`] says it.
    pub(crate) fn name_of(&self, open: &OpenAsset) -> Option<String> {
        if ship::is_ship_kind(open.kind) {
            return ship::ship_document_name(self, open);
        }
        if open.kind == "consumable" {
            return self.item_use(&open.id).map(|_| open.id.clone());
        }
        Some(match self.item(open.kind, &open.id)? {
            AssetDraft::Scenario(scenario) => scenario.name.clone(),
            AssetDraft::Section(config) => config.base.name.clone(),
            other => other.id().to_string(),
        })
    }

    /// The asset on the bench: open, and not a scenario.
    pub(crate) fn open_bench(&self) -> Option<&OpenAsset> {
        self.open.as_ref().filter(|open| !open.is_scenario())
    }

    /// The item of this kind and id.
    pub(crate) fn item(&self, kind: &str, id: &str) -> Option<&AssetDraft> {
        self.items().find(|item| same_item(item, kind, id))
    }

    /// Every id held by an item of `kind`.
    #[cfg(test)]
    pub(crate) fn ids_of(&self, kind: &str) -> HashSet<String> {
        self.items()
            .filter(|item| item.kind() == kind)
            .map(|item| item.id().to_string())
            .chain(
                self.item_uses()
                    .filter(|_| kind == "consumable")
                    .map(|(id, _)| id.to_owned()),
            )
            .collect()
    }

    /// The repair handlers authored in world blocks.
    pub(crate) fn item_uses(&self) -> impl Iterator<Item = (&str, &EventHandler)> {
        self.files
            .iter()
            .flat_map(|file| file.kept.iter())
            .flat_map(world_handlers)
            .filter_map(item_use_handler)
    }

    /// The repair handler opened by its filtered item's ID.
    pub(crate) fn item_use(&self, id: &str) -> Option<&EventHandler> {
        self.item_uses()
            .find(|(held, _)| *held == id)
            .map(|(_, handler)| handler)
    }

    /// Replace the selected handler in its current declaration slot.
    pub(crate) fn replace_item_use(&mut self, id: &str, handler: EventHandler) {
        for file in &mut self.files {
            for (at, decl) in file.kept.iter().enumerate() {
                let Some((index, (_, before))) = world_handlers(decl)
                    .iter()
                    .enumerate()
                    .filter_map(|(index, handler)| Some((index, item_use_handler(handler)?)))
                    .find(|(_, (held, _))| *held == id)
                else {
                    continue;
                };
                if before != &handler {
                    let Decl::World(handlers) = &mut Arc::make_mut(&mut file.kept)[at] else {
                        unreachable!()
                    };
                    handlers[index] = handler;
                }
                return;
            }
        }
    }

    /// Append a new form to the mod's first `.nova` file.
    pub(crate) fn add_item_use(&mut self, handler: EventHandler, file: &str) {
        let at = self.file_of_format(file);
        Arc::make_mut(&mut self.files[at].kept).push(Decl::World(vec![handler]));
    }

    /// Authored hull repairs stay in the document as declarations, not editable assets.
    pub(crate) fn hull_repairs(&self) -> impl Iterator<Item = &HullRepairDecl> {
        self.files
            .iter()
            .flat_map(|file| file.kept.iter())
            .filter_map(|decl| match decl {
                Decl::HullRepair(rule) => Some(rule),
                _ => None,
            })
    }

    /// Every id the mod's items hold, of any kind.
    pub(crate) fn all_ids(&self) -> HashSet<String> {
        self.items()
            .map(AssetDraft::id)
            .chain(self.hull_repairs().map(hull_repair_id))
            .chain(self.item_uses().map(|(id, _)| id))
            .map(str::to_owned)
            .collect()
    }

    /// Put `item` where the item of its kind and `id` stands.
    pub(crate) fn replace_item(&mut self, id: &str, item: AssetDraft) {
        if let Some((file, place)) = self.locate(item.kind(), id) {
            self.files[file].items[place] = Arc::new(item);
        }
    }

    /// Add `item` at the end of the first file of `file`'s format, or of a
    /// new `file`. A section or ship in a `.nova` file also gets the RON file
    /// its presentation is written to, when the mod holds none.
    pub(crate) fn add_item(&mut self, item: AssetDraft, file: &str) {
        let at = self.file_of_format(file);
        self.files[at].items.push(Arc::new(item));
        self.pair_presentations(at);
    }

    /// Add the RON file the presentations of file `at` are written to, when
    /// it is a `.nova` file holding a section or ship and the mod holds none.
    fn pair_presentations(&mut self, at: usize) {
        let file = &self.files[at];
        let presented = file
            .items
            .iter()
            .any(|item| matches!(&**item, AssetDraft::Section(_) | AssetDraft::Ship(_)));
        if !presented || !is_nova_file(&file.path) {
            return;
        }
        let paired = store::presentation_file(&file.path);
        if !self.files.iter().any(|held| held.path == paired) {
            self.files.push(ContentFile::new(paired));
        }
    }

    /// The `.nova` files whose section presentations the RON file at `path`
    /// holds ([`store::presentation_file`]).
    pub(crate) fn nova_files_paired_with<'a>(
        &'a self,
        path: &'a str,
    ) -> impl Iterator<Item = &'a ContentFile> {
        self.files.iter().filter(move |file| {
            is_nova_file(&file.path) && store::presentation_file(&file.path) == path
        })
    }

    /// The first file of `file`'s format (`.nova` or RON), made at `file`
    /// when the mod holds none.
    fn file_of_format(&mut self, file: &str) -> usize {
        let nova = is_nova_file(file);
        if let Some(at) = self
            .files
            .iter()
            .position(|held| is_nova_file(&held.path) == nova)
        {
            return at;
        }
        self.files.push(ContentFile::new(file));
        self.files.len() - 1
    }

    /// Remove the item of this kind and id.
    pub(crate) fn remove_item(&mut self, kind: &str, id: &str) {
        for file in &mut self.files {
            file.items.retain(|item| !same_item(item, kind, id));
            if kind == "consumable"
                && file
                    .kept
                    .iter()
                    .flat_map(world_handlers)
                    .any(|handler| item_use_handler(handler).is_some_and(|(held, _)| held == id))
            {
                Arc::make_mut(&mut file.kept).retain_mut(|decl| {
                    let Decl::World(handlers) = decl else {
                        return true;
                    };
                    if handlers.is_empty() {
                        return true;
                    }
                    handlers.retain(|handler| {
                        !item_use_handler(handler).is_some_and(|(held, _)| held == id)
                    });
                    !handlers.is_empty()
                });
            }

            if kind == "hull repair"
                && file.kept.iter().any(
                    |decl| matches!(decl, Decl::HullRepair(rule) if hull_repair_id(rule) == id),
                )
            {
                Arc::make_mut(&mut file.kept).retain(
                    |decl| !matches!(decl, Decl::HullRepair(rule) if hull_repair_id(rule) == id),
                );
            }
        }
    }

    /// Every item but the one of `kind` and `id` that names `id`, as a line
    /// each.
    pub(crate) fn users_of(&self, kind: &str, id: &str) -> Vec<String> {
        let mut users: Vec<String> = self
            .items()
            .filter(|item| !same_item(item, kind, id))
            .filter(|item| names_string(item, id))
            .map(|item| format!("{} {}", item.kind(), item.id()))
            .chain(
                self.hull_repairs()
                    .filter(|rule| kind != "hull repair" || hull_repair_id(rule) != id)
                    .filter(|rule| hull_repair_names(rule, id))
                    .map(|rule| format!("hull repair {}", hull_repair_id(rule))),
            )
            .chain(
                self.item_uses()
                    .filter(|(held, _)| *held == id && kind != "consumable")
                    .map(|(held, _)| format!("consumable {held}")),
            )
            .collect();
        users.sort();
        users
    }

    /// Every scenario id.
    pub(crate) fn scenario_ids(&self) -> HashSet<String> {
        self.scenarios()
            .map(|scenario| scenario.id.clone())
            .collect()
    }

    /// How many items of each kind, in the order the kinds first appear.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "only the native hub list reads this")
    )]
    pub(crate) fn kind_counts(&self) -> Vec<(&'static str, usize)> {
        let mut counts: Vec<(&'static str, usize)> = Vec::new();
        for item in self.items() {
            match counts.iter_mut().find(|(kind, _)| *kind == item.kind()) {
                Some((_, count)) => *count += 1,
                None => counts.push((item.kind(), 1)),
            }
        }
        let hull_repairs = self.hull_repairs().count();
        if hull_repairs != 0 {
            counts.push(("hull repair", hull_repairs));
        }
        let item_uses = self.item_uses().count();
        if item_uses != 0 {
            counts.push(("consumable", item_uses));
        }
        counts
    }

    /// Which file and place holds the item of this kind and id.
    fn locate(&self, kind: &str, id: &str) -> Option<(usize, usize)> {
        self.files.iter().enumerate().find_map(|(file, held)| {
            held.items
                .iter()
                .position(|item| item.kind() == kind && item.id() == id)
                .map(|place| (file, place))
        })
    }

    /// Whether any item but `except` holds `leaf` as a whole string.
    fn mentioned(&self, leaf: &str, except: &str) -> bool {
        self.items()
            .filter(|item| item.id() != except)
            // A design names itself: it keeps the node's id as its display name.
            .filter(|item| !matches!(item, AssetDraft::Ship(_)))
            .any(|item| string_leaves(item).iter().any(|held| held == leaf))
            || self
                .hull_repairs()
                .any(|rule| hull_repair_id(rule) != except && hull_repair_names(rule, leaf))
    }

    /// Put `lowered`, the designs and scenario of `id`, into the mod.
    ///
    /// The scenario keeps every field a document has no node for: its role, its
    /// world, its thumbnail. Only what the document owns is replaced.
    ///
    /// A design `id` owned and no longer writes goes, unless a spawn that stands
    /// as authored still names it. A hand-written design stays: a mod may
    /// publish one for other mods to spawn.
    pub(crate) fn absorb(&mut self, id: &str, lowered: Vec<AssetDraft>, file: &str) {
        let mut designs = Vec::new();
        let mut written = None;
        for item in lowered {
            match item {
                AssetDraft::Scenario(scenario) => written = Some(scenario),
                other => designs.push(other),
            }
        }
        let Some(written) = written else {
            return;
        };
        let held = self.scenario(id).cloned();
        let stale = self.stale_designs(id, &designs, &written);
        for held_file in &mut self.files {
            held_file
                .items
                .retain(|item| !stale.iter().any(|(kind, id)| same_item(item, kind, id)));
        }
        let unchanged = held.clone();
        let scenario = match held {
            Some(held) => ScenarioConfig {
                name: written.name,
                description: written.description,
                cubemap: written.cubemap,
                skybox_brightness: written.skybox_brightness,
                events: merged_events(&held.events, written.events),
                ..held
            },
            None => written,
        };
        let (at_file, at_place) = match self.locate(SCENARIO_KIND, id) {
            Some(found) => found,
            None => {
                let at = self.file_of_format(file);
                let items = &mut self.files[at].items;
                items.push(Arc::new(AssetDraft::Scenario(scenario.clone())));
                (at, items.len() - 1)
            }
        };
        // An item that came back the same keeps its `Arc`, and so its file keeps
        // its bytes: see `file_is_written`.
        if format!("{unchanged:?}") != format!("{:?}", Some(&scenario)) {
            self.files[at_file].items[at_place] = Arc::new(AssetDraft::Scenario(scenario));
        }
        let mut before = at_place;
        for design in designs {
            match self.locate(design.kind(), design.id()) {
                Some((file, place)) => {
                    if format!("{:?}", self.files[file].items[place]) != format!("{design:?}") {
                        self.files[file].items[place] = Arc::new(design);
                    }
                }
                None => {
                    self.files[at_file].items.insert(before, Arc::new(design));
                    before += 1;
                }
            }
        }
        self.pair_presentations(at_file);
    }

    /// Which designs `absorb` removes, by kind and id.
    fn stale_designs(
        &self,
        id: &str,
        fresh: &[AssetDraft],
        written: &ScenarioConfig,
    ) -> Vec<(&'static str, String)> {
        let fresh: HashSet<&str> = fresh.iter().map(AssetDraft::id).collect();
        let is_design = |item: &&AssetDraft| matches!(item, AssetDraft::Ship(_));
        let still = prototype_refs(&AssetDraft::Scenario(written.clone()));
        self.items()
            .filter(is_design)
            .filter(|item| owned_node(id, item.id()).is_some() && !fresh.contains(item.id()))
            .filter(|item| !still.iter().any(|leaf| leaf == item.id()))
            .map(|item| (item.kind(), item.id().to_string()))
            .collect()
    }

    /// Remove the scenario `id` and the designs only it owned.
    pub(crate) fn remove_scenario(&mut self, id: &str) {
        let owned: Vec<(&'static str, String)> = self
            .items()
            .filter(|item| matches!(item, AssetDraft::Ship(_)))
            .filter(|item| owned_node(id, item.id()).is_some() && !self.mentioned(item.id(), id))
            .map(|item| (item.kind(), item.id().to_string()))
            .collect();
        for file in &mut self.files {
            file.items.retain(|item| {
                !same_item(item, SCENARIO_KIND, id)
                    && !owned.iter().any(|(kind, id)| same_item(item, kind, id))
            });
        }
    }

    /// Replace the scenario `id` through `change`.
    pub(crate) fn change_scenario(&mut self, id: &str, change: impl FnOnce(&mut ScenarioConfig)) {
        let Some((file, place)) = self.locate(SCENARIO_KIND, id) else {
            return;
        };
        let item = &mut self.files[file].items[place];
        if let AssetDraft::Scenario(scenario) = Arc::make_mut(item) {
            change(scenario);
        }
    }

    /// Add `items` after the scenario `after`, in the same file.
    pub(crate) fn insert_after(&mut self, after: &str, items: Vec<AssetDraft>) {
        let Some((file, place)) = self.locate(SCENARIO_KIND, after) else {
            return;
        };
        for (offset, item) in items.into_iter().enumerate() {
            self.files[file]
                .items
                .insert(place + 1 + offset, Arc::new(item));
        }
    }
}

/// The handlers in a world block. Other declarations are not world rules.
pub(crate) fn world_handlers(decl: &Decl) -> &[EventHandler] {
    match decl {
        Decl::World(handlers) => handlers,
        _ => &[],
    }
}

/// The item and handler identified by an authored repair form.
pub(crate) fn item_use_handler(handler: &EventHandler) -> Option<(&str, &EventHandler)> {
    let (id, _) = handler.item_use_repair()?;
    Some((id.as_str(), handler))
}

/// The repair pattern key shown by the Assets tab and editor diagnostics.
pub(crate) fn hull_repair_id(rule: &HullRepairDecl) -> &str {
    match &rule.target {
        IdPattern::Any => "*",
        IdPattern::Namespace(id) => id,
        IdPattern::Exact(id) => id.as_str(),
    }
}

fn hull_repair_names(rule: &HullRepairDecl, id: &str) -> bool {
    rule.item.as_str() == id
        || (!matches!(rule.target, IdPattern::Any) && hull_repair_id(rule) == id)
}

fn same_item(item: &AssetDraft, kind: &str, id: &str) -> bool {
    item.kind() == kind && item.id() == id
}

/// The open mod. Present only while one is open.
#[derive(Resource, Debug)]
pub(crate) struct ModProject {
    /// The local mod id. `None` until a first save names it, which only a walk
    /// and the web reach: the hub writes a new mod before it opens it.
    pub(crate) id: Option<String>,
    /// What this project's scenario ids start with.
    pub(crate) namespace: String,
    /// The manifest's path in the mod.
    pub(crate) bundle: String,
    /// What undo steps through. Change it through [`Arc::make_mut`].
    pub(crate) data: Arc<ProjectData>,
    /// The data as last read or written, so a save can leave alone a file
    /// nothing touched.
    pub(crate) on_disk: Option<Arc<ProjectData>>,
    /// The template the first scenario is founded from, on the way into the
    /// editor.
    pub(crate) seed: Option<ScenarioTemplate>,
}

impl ModProject {
    /// A new mod, named `id` once it is on disk, holding nothing yet.
    pub(crate) fn new(
        id: Option<String>,
        name: &str,
        author: &str,
        seed: ScenarioTemplate,
    ) -> Self {
        let namespace = match &id {
            Some(id) => namespace_of(id).to_string(),
            None => scratch_namespace(),
        };
        let bundle = bundle_file(id.as_deref().unwrap_or(&namespace));
        let data = ProjectData {
            meta: new_meta(name, author),
            resources: vec![],
            new_game_scenario: None,
            training_scenario: None,
            rock_designs: None,
            files: vec![],
            open: None,
        };
        Self {
            id,
            namespace,
            bundle,
            data: Arc::new(data),
            on_disk: None,
            seed: Some(seed),
        }
    }

    /// Change the data, making the copy snapshots need.
    pub(crate) fn edit(&mut self) -> &mut ProjectData {
        Arc::make_mut(&mut self.data)
    }

    /// The file a new scenario of this mod goes in, when it holds none.
    pub(crate) fn default_file(&self) -> String {
        self.file_for(SCENARIO_KIND)
    }

    /// The file a new item of `kind` goes in, when the mod holds no file of
    /// its format.
    pub(crate) fn file_for(&self, kind: &str) -> String {
        let stem = self.id.as_deref().unwrap_or(&self.namespace);
        if is_nova_kind(kind) {
            nova_file(stem)
        } else {
            content_file(stem)
        }
    }

    /// Whether `file` is on disk as it stands.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(dead_code, reason = "only a native save compares files with the disk")
    )]
    fn file_is_written(&self, file: &ContentFile) -> bool {
        let Some(disk) = &self.on_disk else {
            return false;
        };
        // A RON file also writes the presentations of its paired `.nova`
        // file's sections.
        if self
            .data
            .nova_files_paired_with(&file.path)
            .any(|nova| !self.file_is_written(nova))
        {
            return false;
        }
        disk.files.iter().any(|held| {
            held.path == file.path
                && Arc::ptr_eq(&held.kept, &file.kept)
                && held.items.len() == file.items.len()
                && held
                    .items
                    .iter()
                    .zip(&file.items)
                    .all(|(a, b)| Arc::ptr_eq(a, b))
        })
    }
}

/// The namespace of a project with no id yet. A token, because two such projects
/// saved later must not share scenario ids.
#[cfg(not(target_arch = "wasm32"))]
fn scratch_namespace() -> String {
    let token = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    format!("{}{token:x}", ids::SCRATCH_PREFIX)
}

/// The web cannot save, so a token buys nothing there.
#[cfg(target_arch = "wasm32")]
fn scratch_namespace() -> String {
    "scratch".to_string()
}

/// What the enabled set must learn once the game leaves Playing.
///
/// Deferred because a change to [`EnabledMods`] re-runs the bundle merge, and a
/// refusal by that merge during Playing is fatal. Leaving runs the merge anyway,
/// which is also the first moment the Scenarios list can be reached.
#[derive(Resource, Debug, Default)]
pub(crate) struct PendingMods {
    /// Ids to switch on: a saved mod and what it depends on.
    pub(crate) enable: BTreeMap<String, ()>,
    /// Ids to switch off: a deleted mod.
    pub(crate) disable: BTreeMap<String, ()>,
}

impl PendingMods {
    /// Queue `id` and its dependencies.
    pub(crate) fn enable(&mut self, ids: impl IntoIterator<Item = String>) {
        for id in ids {
            self.disable.remove(&id);
            self.enable.insert(id, ());
        }
    }

    /// Queue `id` to go.
    pub(crate) fn disable(&mut self, id: &str) {
        self.enable.remove(id);
        self.disable.insert(id.to_string(), ());
    }
}

/// Apply what [`PendingMods`] holds.
pub(crate) fn apply_pending_mods(
    mut pending: ResMut<PendingMods>,
    enabled: Option<ResMut<EnabledMods>>,
) {
    let (enable, disable) = (
        std::mem::take(&mut pending.enable),
        std::mem::take(&mut pending.disable),
    );
    let Some(mut enabled) = enabled else {
        return;
    };
    if enable.is_empty() && disable.is_empty() {
        return;
    }
    enabled.0.extend(enable.into_keys());
    for id in disable.keys() {
        enabled.0.remove(id);
    }
}

/// A fresh scenario id for this project.
pub(crate) fn mint_scenario_id(project: &ModProject, name: &str) -> String {
    scenario_id(&project.namespace, name, &project.data.scenario_ids())
}

/// `written`, the derived layout and then the script, in the shape `held` gave
/// the same handlers.
///
/// The tree holds one flat set of spawns. A file may hold them in any order,
/// over several layout handlers, between its script: that is its text, so each
/// spawn stays where it stood. A new one joins the last layout handler, and a
/// handler that lost its last spawn goes.
fn merged_events(
    held: &[ScenarioEventConfig],
    mut written: Vec<ScenarioEventConfig>,
) -> Vec<ScenarioEventConfig> {
    if written.is_empty() {
        return written;
    }
    let derived = written.remove(0);
    let mut spawns: Vec<ScenarioObjectConfig> = derived
        .actions
        .iter()
        .filter_map(|action| match action {
            EventActionConfig::SpawnScenarioObject(object) => Some(object.clone()),
            _ => None,
        })
        .collect();
    let mut layouts: Vec<(usize, ScenarioEventConfig)> = held
        .iter()
        .enumerate()
        .filter(|(_, event)| is_layout(event))
        .map(|(at, event)| (at, event.clone()))
        .collect();
    if layouts.is_empty() {
        if !derived.actions.is_empty() {
            written.insert(0, derived);
        }
        return written;
    }
    let count = layouts.len();
    for (place, (at, event)) in layouts.iter_mut().enumerate() {
        let stood = !event.actions.is_empty();
        event.actions.retain_mut(|action| {
            let EventActionConfig::SpawnScenarioObject(object) = action else {
                return false;
            };
            let Some(found) = spawns.iter().position(|new| new.base.id == object.base.id) else {
                return false;
            };
            *object = settled(object, spawns.remove(found));
            true
        });
        if place + 1 == count {
            event
                .actions
                .extend(spawns.drain(..).map(EventActionConfig::SpawnScenarioObject));
        }
        if !stood || !event.actions.is_empty() {
            written.insert((*at).min(written.len()), event.clone());
        }
    }
    written
}

/// `written`, with the position `held` authored where the node only carried it.
/// A node holds engine units, and meters do not survive the trip to the last bit.
fn settled(held: &ScenarioObjectConfig, mut written: ScenarioObjectConfig) -> ScenarioObjectConfig {
    let carried = Meters3::from_engine(held.base.position.to_engine());
    if format!("{carried:?}") == format!("{:?}", written.base.position) {
        written.base.position = held.base.position;
    }
    written
}

#[cfg(test)]
pub(crate) mod tests;
