//! Mod resource references: the `self://` (own folder) and `dep://<id>/` (a
//! declared dependency's folder) sentinels, their rewrite to concrete asset
//! paths, and membership validation. See the modding guide (`web/src/create/mod-files.md`).
//!
//! Two reserved schemes, both resolved at bundle-merge time where the owning mod
//! and its loaded dependencies are known, and both rewritten away before the path
//! ever reaches the `AssetServer` (neither is a real bevy asset source):
//!
//! - `self://X` -> the file `X` THIS mod ships, against its own folder (shipped
//!   `assets/mods/<id>/` or downloaded `mods://<id>/`).
//! - `dep://<id>/X` -> the file `X` that DEPENDENCY `<id>` ships, against `<id>`'s
//!   own folder - so a shared "art pack" mod (or the base game) can be referenced
//!   without copying its bytes. `<id>` must be a DECLARED dependency
//!   (`meta.dependencies`) of the referencing bundle, OR the special id `base`:
//!   `base` is the implicit universal dependency, so `dep://base/X` is always
//!   allowed (base need not be declared).
//!
//! Both are gated in every domain: the ref must name a DECLARED resource of the
//! mod it points at, and a `dep://` target must be a declared dependency (or
//! `base`).

/// Glob-import surface: `use nova_assets::mod_refs::prelude::*` re-exports the
/// public API of this module.
pub mod prelude {
    pub use super::{
        bare_asset_refs, map_prototype_refs, map_string_leaves, map_strings_and_keys, names_string,
        prototype_refs, resource_ref_violations, rewrite_refs, string_leaves, DepRef, RefScope,
        DEP_SCHEME, SELF_SCHEME,
    };
}

use std::collections::{HashMap, HashSet};

use nova_modding::prelude::{ContentDeclarationType, BASE_MOD_ID};

use crate::draft::prelude::AssetDraft;

/// The reserved scheme for a ref to the owning mod's OWN folder.
pub const SELF_SCHEME: &str = "self://";
/// The reserved scheme for a ref to a declared DEPENDENCY's folder
/// (`dep://<id>/<path>`).
pub const DEP_SCHEME: &str = "dep://";

/// What one declared, AVAILABLE dependency contributes to ref resolution: where
/// its files live (for the rewrite) and which it declares (for membership).
#[derive(Clone, Copy)]
pub struct DepRef<'a> {
    /// The dependency's `resource_base`, used to rewrite `dep://<id>/X`. `None`
    /// in domains that only VALIDATE and never rewrite (the static lint), where
    /// the base is irrelevant.
    pub base: Option<&'a str>,
    /// The dependency's declared `resources`, for membership validation. `None`
    /// when this domain cannot see them (a SHIPPED dependency in the portal
    /// generator, which only knows portal-mod resources) - membership is then
    /// skipped, backstopped by the runtime gate and the repo lint.
    pub resources: Option<&'a [String]>,
}

/// The resolution context for ONE owning bundle's content: its own folder plus
/// the declared dependencies it may reach into. Shared by the rewrite (which
/// uses the base fields) and the violation scan (which uses the resource fields).
pub struct RefScope<'a> {
    /// The owning bundle's `resource_base` (target of `self://`).
    pub self_base: &'a str,
    /// The owning bundle's declared `resources` (for `self://` membership).
    pub self_resources: &'a [String],
    /// Every id the owning bundle DECLARES as a dependency (`base` excluded from
    /// this set - it is the implicit universal dependency, allowed for `dep://`
    /// without being declared, and supplied in `deps` instead).
    pub declared_deps: &'a HashSet<String>,
    /// The available `dep://` targets by id - the declared deps that are loaded,
    /// PLUS `base` (the implicit universal dep). A declared id ABSENT here is
    /// declared-but-unavailable - `dep://` to it is a
    /// violation and its ref is left literal.
    pub deps: &'a HashMap<String, DepRef<'a>>,
}

impl RefScope<'_> {
    /// The concrete asset path a resource-ref leaf rewrites to, or `None` to
    /// leave the leaf literal. BOTH schemes rewrite only what they are allowed
    /// to name: `self://` only a DECLARED own resource, `dep://` only a
    /// declared, available dependency's. An ungated ref is left literal (an
    /// unknown asset source that fails loudly) and the violation scan reports
    /// it by name.
    ///
    /// Defense in depth: containment rests on `UnapprovedPathMode::Forbid` and
    /// the sandboxed reader, not on this. The gate is here so the two schemes
    /// cannot drift apart.
    fn rewrite_leaf(&self, s: &str) -> Option<String> {
        if let Some(rest) = s.strip_prefix(SELF_SCHEME) {
            if !self.self_resources.iter().any(|x| x == strip_label(rest)) {
                return None;
            }
            return Some(join_base(self.self_base, rest));
        }
        if let Some(rest) = s.strip_prefix(DEP_SCHEME) {
            let (id, path) = rest.split_once('/')?;
            if id.is_empty() || path.is_empty() {
                return None;
            }
            // `base` is the implicit universal dependency: allowed without being
            // in `declared_deps`. Every other id must be declared.
            if id != BASE_MOD_ID && !self.declared_deps.contains(id) {
                return None;
            }
            let base = self.deps.get(id)?.base?;
            return Some(join_base(base, path));
        }
        None
    }

    /// The reason `r` is invalid in this scope, or `None` if it is a valid ref.
    /// Each reason opens with a verb ("references .." / "has ..") so a caller can
    /// prefix a subject ("scenario X ..", "section Y ..").
    fn violation(&self, r: &ResourceRef) -> Option<String> {
        match r {
            ResourceRef::SelfRef { file } => {
                (!self.self_resources.iter().any(|x| x == file)).then(|| {
                    format!(
                        "references undeclared mod resource '{SELF_SCHEME}{file}' - add it to \
                         the bundle manifest's `resources` list"
                    )
                })
            }
            ResourceRef::DepRef { id, file } => {
                // `base` is the implicit universal dependency - `dep://base/X` is
                // always allowed (base need not be in `meta.dependencies`). Every
                // other id must be a declared dependency.
                if id != BASE_MOD_ID && !self.declared_deps.contains(id) {
                    return Some(format!(
                        "references resource '{DEP_SCHEME}{id}/{file}' but '{id}' is not a \
                         declared dependency - add '{id}' to the bundle manifest's \
                         `meta.dependencies`"
                    ));
                }
                match self.deps.get(id) {
                    None => Some(format!(
                        "references resource '{DEP_SCHEME}{id}/{file}' but dependency '{id}' is \
                         not available (not installed, not loaded, or not enabled)"
                    )),
                    Some(dep) => match dep.resources {
                        Some(res) if !res.iter().any(|x| x == file) => Some(format!(
                            "references undeclared resource '{DEP_SCHEME}{id}/{file}' of \
                             dependency '{id}' - add it to that mod's `resources` list"
                        )),
                        _ => None,
                    },
                }
            }
            ResourceRef::MalformedDep { raw } => Some(format!(
                "has a malformed dependency resource ref '{raw}' - expected \
                 '{DEP_SCHEME}<id>/<path>'"
            )),
        }
    }
}

/// A parsed resource reference found in content, scheme-detected and (for the
/// file part) `#label`-stripped - the form the membership gate checks.
enum ResourceRef {
    /// `self://<file>` - the owning mod's own folder.
    SelfRef { file: String },
    /// `dep://<id>/<file>` - dependency `<id>`'s folder.
    DepRef { id: String, file: String },
    /// A `dep://` leaf that is not `dep://<id>/<path>` shaped.
    MalformedDep { raw: String },
}

/// Rewrite every resource-ref leaf (`self://` and gated `dep://`) in `content` to
/// its concrete asset path per `scope`. Returns the rewritten owned item; a
/// `content` with nothing to rewrite is cloned unchanged.
///
/// Generic over the whole content tree: its payload serializes to a
/// `serde_json::Value` ([`AssetDraft::to_json`]),
/// rewrites every matching string leaf, and deserializes back, so it catches
/// EVERY `AssetRef` field (all serialize as bare strings) with no per-field code
/// and no maintenance as fields are added. The round-trip is lossless - the
/// content tree has only string map keys (`SectionId = String`) and f32<->f64 is
/// exact. On the rare (de)serialization failure it logs and returns a clone of
/// the original, so bad data never panics the merge.
///
/// A draft can contain an `AssetRef::Handle` or another value with no authored
/// form. If the rewrite cannot round-trip the payload, it leaves the refs
/// literal rather than guessing an asset source.
pub fn rewrite_refs(content: &AssetDraft, scope: &RefScope) -> AssetDraft {
    rewrite_refs_with(
        content,
        content.to_json(),
        |value| content.with_json(value),
        scope,
    )
}

/// Check and rewrite a concrete payload without routing it through a draft.
pub(crate) fn resolve_serialized_refs<T>(asset: &T, scope: &RefScope) -> (T, Vec<String>)
where
    T: Clone + serde::Serialize + serde::de::DeserializeOwned,
{
    let value = serde_json::to_value(asset);
    let violations = ref_violations(value.as_ref().ok(), scope);
    let rewritten = rewrite_refs_with(asset, value, serde_json::from_value, scope);
    (rewritten, violations)
}

fn rewrite_refs_with<T: Clone>(
    content: &T,
    value: Result<serde_json::Value, serde_json::Error>,
    rebuild: impl FnOnce(serde_json::Value) -> Result<T, serde_json::Error>,
    scope: &RefScope,
) -> T {
    let mut value = match value {
        Ok(value) => value,
        Err(err) => {
            bevy::log::error!(
                "mod asset-ref rewrite: content did not serialize ({err}); \
                 leaving its refs unresolved"
            );
            return content.clone();
        }
    };
    if !rewrite_value(&mut value, scope) {
        // No resource-ref leaf anywhere - skip the deserialize round-trip.
        return content.clone();
    }
    match rebuild(value) {
        Ok(rewritten) => rewritten,
        Err(err) => {
            bevy::log::error!(
                "mod asset-ref rewrite: rewritten content did not deserialize ({err}); \
                 leaving its refs unresolved"
            );
            content.clone()
        }
    }
}

/// Rewrite resource-ref string leaves in place. Returns whether anything changed.
fn rewrite_value(value: &mut serde_json::Value, scope: &RefScope) -> bool {
    match value {
        serde_json::Value::String(s) => match scope.rewrite_leaf(s) {
            Some(rewritten) => {
                *s = rewritten;
                true
            }
            None => false,
        },
        serde_json::Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= rewrite_value(item, scope);
            }
            changed
        }
        serde_json::Value::Object(map) => {
            let mut changed = false;
            for v in map.values_mut() {
                changed |= rewrite_value(v, scope);
            }
            changed
        }
        _ => false,
    }
}

/// Join a `resource_base` prefix with the path after the scheme. An empty base (a
/// bundle at the asset root) yields the bare relative path.
fn join_base(base: &str, rest: &str) -> String {
    if base.is_empty() {
        rest.to_string()
    } else {
        format!("{base}/{rest}")
    }
}

/// The FILE part of a resource ref, with any asset label (`#Scene0`) stripped -
/// the form to check against a declared `resources` list.
fn strip_label(s: &str) -> &str {
    s.split('#').next().unwrap_or(s)
}

/// Parse one string leaf into a resource ref, or `None` if it names no scheme.
fn parse_leaf(s: &str) -> Option<ResourceRef> {
    if let Some(rest) = s.strip_prefix(SELF_SCHEME) {
        return Some(ResourceRef::SelfRef {
            file: strip_label(rest).to_string(),
        });
    }
    if let Some(rest) = s.strip_prefix(DEP_SCHEME) {
        return Some(match rest.split_once('/') {
            Some((id, path)) if !id.is_empty() && !path.is_empty() => ResourceRef::DepRef {
                id: id.to_string(),
                file: strip_label(path).to_string(),
            },
            _ => ResourceRef::MalformedDep { raw: s.to_string() },
        });
    }
    None
}

fn collect_value(value: &serde_json::Value, out: &mut Vec<ResourceRef>) {
    match value {
        serde_json::Value::String(s) => {
            if let Some(r) = parse_leaf(s) {
                out.push(r);
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|i| collect_value(i, out)),
        serde_json::Value::Object(map) => map.values().for_each(|v| collect_value(v, out)),
        _ => {}
    }
}

/// The reasons a content item's resource refs are invalid in `scope` - the
/// validation gate's finding set, sorted and deduplicated. Empty means every
/// `self://` and `dep://` ref names a declared resource of a valid target.
pub fn resource_ref_violations(content: &AssetDraft, scope: &RefScope) -> Vec<String> {
    ref_violations(content.to_json().as_ref().ok(), scope)
}

/// Invalid resource references and bare asset paths in a presentation asset, respectively.
pub fn content_ref_findings(
    asset: &ContentDeclarationType,
    scope: &RefScope,
) -> (Vec<String>, Vec<String>) {
    find_ref_faults(serde_json::to_value(asset).as_ref().ok(), scope)
}

pub(crate) fn find_ref_faults(
    value: Option<&serde_json::Value>,
    scope: &RefScope,
) -> (Vec<String>, Vec<String>) {
    (ref_violations(value, scope), bare_refs(value))
}

fn ref_violations(value: Option<&serde_json::Value>, scope: &RefScope) -> Vec<String> {
    let mut refs = Vec::new();
    if let Some(value) = value {
        collect_value(value, &mut refs);
    }
    let mut out: Vec<String> = refs.iter().filter_map(|r| scope.violation(r)).collect();
    out.sort();
    out.dedup();
    out
}

/// Binary-asset file extensions an authored asset ref carries. A content string
/// ending in one of these (optionally with a `#label`) but WITHOUT a `self:/` /
/// `dep:/` scheme is almost certainly a forgotten scheme - the canonical model
/// requires every asset ref be namespaced.
const ASSET_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "glb", "gltf", "ktx2", "exr", "hdr", "dds", "basis", "ogg", "wav", "mp3",
    "flac",
];

/// Whether a scheme-less string leaf LOOKS like a bare asset-path ref: it ends in
/// a known binary-asset extension (after stripping any `#label`). Ids, scenario
/// names, messages and variable keys do not end in an asset extension, so this
/// does not flag them. HEURISTIC by necessity - the generic content walk cannot
/// type-distinguish an `AssetRef` string from any other string, and `AssetRef`'s
/// dual authoring/resolved role rules out a deserialize-level ban (the merge
/// rewrite round-trips bare RESOLVED paths back through it). The HARD guarantee is
/// structural: a bare ref resolves against the default source and 404s at load
/// (base art now lives under `assets/base/`); this is the author-time catch.
fn looks_like_bare_asset(s: &str) -> bool {
    if s.starts_with(SELF_SCHEME) || s.starts_with(DEP_SCHEME) {
        return false;
    }
    let file = s.split('#').next().unwrap_or(s);
    match file.rsplit_once('.') {
        Some((_, ext)) => ASSET_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)),
        None => false,
    }
}

/// Every BARE (scheme-less) asset-path ref a content item makes - the canonical
/// gate's finding set, sorted and deduplicated. Empty means every asset ref
/// carries a `self:/` or `dep:/` scheme.
pub fn bare_asset_refs(content: &AssetDraft) -> Vec<String> {
    bare_refs(content.to_json().as_ref().ok())
}

fn bare_refs(value: Option<&serde_json::Value>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(value) = value {
        collect_bare(value, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// Every string in `content`, keys excepted. What a reference search reads: an
/// id or a ref is a whole leaf in any kind of content, so one walk answers for
/// the twelve kinds and for a kind added later.
pub fn string_leaves(content: &AssetDraft) -> Vec<String> {
    fn collect(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(items) => items.iter().for_each(|i| collect(i, out)),
            serde_json::Value::Object(map) => map.values().for_each(|v| collect(v, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    match content.to_json() {
        Ok(value) => collect(&value, &mut out),
        Err(err) => bevy::log::error!("mod content walk: did not serialize ({err})"),
    }
    out
}

/// Whether `content` holds `text` as a whole string, map keys included. A build
/// recipe holds its parts by key, so a search for what uses an item has to read
/// the keys [`string_leaves`] leaves out.
pub fn names_string(content: &AssetDraft, text: &str) -> bool {
    fn holds(value: &serde_json::Value, text: &str) -> bool {
        match value {
            serde_json::Value::String(s) => s == text,
            serde_json::Value::Array(items) => items.iter().any(|i| holds(i, text)),
            serde_json::Value::Object(map) => map
                .iter()
                .any(|(key, held)| key == text || holds(held, text)),
            _ => false,
        }
    }
    match content.to_json() {
        Ok(value) => holds(&value, text),
        Err(err) => {
            bevy::log::error!("mod content walk: did not serialize ({err})");
            false
        }
    }
}

/// Every id `content` names through a `Prototype` source: the designs a scenario
/// spawns, at any depth. Apart from [`string_leaves`] because a spawned ship's
/// own id is a leaf too, and an old save gives it the same text as its design.
pub fn prototype_refs(content: &AssetDraft) -> Vec<String> {
    fn collect(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Array(items) => items.iter().for_each(|i| collect(i, out)),
            serde_json::Value::Object(map) => {
                for (key, held) in map {
                    if key == "Prototype" {
                        let id = held.as_str().or_else(|| held.get("id")?.as_str());
                        out.extend(id.map(str::to_string));
                    }
                    collect(held, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    match content.to_json() {
        Ok(value) => collect(&value, &mut out),
        Err(err) => bevy::log::error!("mod content walk: did not serialize ({err})"),
    }
    out
}

/// `content` with each string leaf `change` answers for replaced, or `Err` with
/// why the item could not be rebuilt. Keys are left alone. The same round trip
/// [`rewrite_refs`] rests on, without its scope: a caller renaming ids or
/// respelling refs has no owning bundle.
pub fn map_string_leaves(
    content: &AssetDraft,
    change: &dyn Fn(&str) -> Option<String>,
) -> Result<AssetDraft, String> {
    rebuilt(content, |value| walk_leaves(value, change, false))
}

/// [`map_string_leaves`] with map keys too: a build recipe holds its parts by
/// key, so a caller moving ids has to reach those. Field names are keys here as
/// well, so `change` must answer only for ids no field is named.
pub fn map_strings_and_keys(
    content: &AssetDraft,
    change: &dyn Fn(&str) -> Option<String>,
) -> Result<AssetDraft, String> {
    rebuilt(content, |value| walk_leaves(value, change, true))
}

/// `content` with each id it names through a `Prototype` source replaced where
/// `change` answers. The other half of [`prototype_refs`].
pub fn map_prototype_refs(
    content: &AssetDraft,
    change: &dyn Fn(&str) -> Option<String>,
) -> Result<AssetDraft, String> {
    fn walk(value: &mut serde_json::Value, change: &dyn Fn(&str) -> Option<String>) -> bool {
        match value {
            serde_json::Value::Array(items) => {
                items.iter_mut().fold(false, |any, i| walk(i, change) | any)
            }
            serde_json::Value::Object(map) => {
                let mut any = false;
                for (key, held) in map.iter_mut() {
                    if key == "Prototype" {
                        any |= respell(held, change);
                    }
                    any |= walk(held, change);
                }
                any
            }
            _ => false,
        }
    }
    fn respell(held: &mut serde_json::Value, change: &dyn Fn(&str) -> Option<String>) -> bool {
        let id = match held {
            serde_json::Value::Object(source) => source.get_mut("id"),
            bare => Some(bare),
        };
        let Some(id) = id else {
            return false;
        };
        match id.as_str().and_then(change) {
            Some(changed) => {
                *id = serde_json::Value::String(changed);
                true
            }
            None => false,
        }
    }
    rebuilt(content, |value| walk(value, change))
}

/// Rewrite the leaves of `value`, and the keys when `keys` is set. Answers
/// whether anything changed.
fn walk_leaves(
    value: &mut serde_json::Value,
    change: &dyn Fn(&str) -> Option<String>,
    keys: bool,
) -> bool {
    match value {
        serde_json::Value::String(s) => match change(s) {
            Some(changed) => {
                *s = changed;
                true
            }
            None => false,
        },
        serde_json::Value::Array(items) => items
            .iter_mut()
            .fold(false, |any, i| walk_leaves(i, change, keys) | any),
        serde_json::Value::Object(map) => {
            let moved: Vec<(String, String)> = map
                .keys()
                .filter(|_| keys)
                .filter_map(|key| Some((key.clone(), change(key)?)))
                .collect();
            let any = !moved.is_empty();
            for (from, to) in moved {
                if let Some(held) = map.remove(&from) {
                    map.insert(to, held);
                }
            }
            map.values_mut()
                .fold(any, |any, v| walk_leaves(v, change, keys) | any)
        }
        _ => false,
    }
}

/// `content` through its JSON form, with `walk` run over it. The item is only
/// rebuilt when the walk says it changed.
fn rebuilt(
    content: &AssetDraft,
    walk: impl FnOnce(&mut serde_json::Value) -> bool,
) -> Result<AssetDraft, String> {
    let mut value = content.to_json().map_err(|error| error.to_string())?;
    if !walk(&mut value) {
        return Ok(content.clone());
    }
    content.with_json(value).map_err(|error| error.to_string())
}

fn collect_bare(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) => {
            if looks_like_bare_asset(s) {
                out.push(s.clone());
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|i| collect_bare(i, out)),
        serde_json::Value::Object(map) => map.values().for_each(|v| collect_bare(v, out)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::AssetRef;
    use nova_scenario::prelude::{EventActionConfig, ScenarioConfig};
    use nova_ship::prelude::SectionKind;

    use super::*;

    /// A scope with no declared dependencies - only `self://` is resolvable.
    fn self_only_scope<'a>(base: &'a str, resources: &'a [String]) -> RefScope<'a> {
        // Leak-free statics for the empty dep collections.
        static NO_DEPS: std::sync::OnceLock<HashSet<String>> = std::sync::OnceLock::new();
        static NO_DEP_MAP: std::sync::OnceLock<HashMap<String, DepRef<'static>>> =
            std::sync::OnceLock::new();
        RefScope {
            self_base: base,
            self_resources: resources,
            declared_deps: NO_DEPS.get_or_init(HashSet::new),
            deps: NO_DEP_MAP.get_or_init(HashMap::new),
        }
    }

    /// A scenario whose skybox is a mod-relative ref and whose asteroid texture
    /// (buried in a spawn action) is a base ref - exercises both the rewrite and
    /// the "leave base refs alone" rule across a nested tree.
    fn scenario_with_refs() -> ScenarioConfig {
        let ron = r#"(
            id: "example_scenario",
            name: "Example Demo",
            description: "",
            cubemap: "self://textures/nebula.png",
            world: Void((interface: [Map, Hull, Inventory])),
            events: [
                (
                    name: OnStart,
                    filters: [],
                    actions: [
                        SpawnScenarioObject((
                            base: (
                                id: "rock",
                                name: "Rock",
                                position: (0.0, 0.0, -10.0),
                                rotation: (0.0, 0.0, 0.0, 1.0),
                            ),
                            kind: Asteroid((
                                design: "base/rock",
                                radius: 2.0,
                                initial_velocity: (0.0, 0.0, 0.0),
                                texture: "self://textures/rock.png",
                                kind: "rock",
                                seed: None,
                                lock_signature: None,
                            )),
                        )),
                    ],
                ),
            ],
        )"#;
        ron::from_str(ron).expect("scenario parses")
    }

    #[test]
    fn rewrites_self_refs_against_the_bundle_base() {
        let content = AssetDraft::Scenario(scenario_with_refs());
        let resources = vec![
            "textures/nebula.png".to_string(),
            "textures/rock.png".to_string(),
        ];
        let rewritten = rewrite_refs(&content, &self_only_scope("mods/example", &resources));
        let AssetDraft::Scenario(cfg) = rewritten else {
            panic!("still a scenario");
        };
        assert_eq!(
            cfg.cubemap.path(),
            Some("mods/example/textures/nebula.png"),
            "the skybox self:// ref resolves against the mod folder"
        );
    }

    #[test]
    fn downloaded_base_keeps_the_mods_scheme() {
        let content = AssetDraft::Scenario(scenario_with_refs());
        let resources = vec![
            "textures/nebula.png".to_string(),
            "textures/rock.png".to_string(),
        ];
        let rewritten = rewrite_refs(&content, &self_only_scope("mods://example", &resources));
        let AssetDraft::Scenario(cfg) = rewritten else {
            panic!("still a scenario");
        };
        assert_eq!(
            cfg.cubemap.path(),
            Some("mods://example/textures/nebula.png"),
            "a downloaded bundle's self:// ref keeps the mods:// source"
        );
    }

    #[test]
    fn a_base_relative_ref_is_untouched() {
        // `cubemap` is base-relative here (no scheme): it must survive verbatim.
        let mut cfg = scenario_with_refs();
        cfg.cubemap = AssetRef::from("textures/cubemap.png".to_string());
        let content = AssetDraft::Scenario(cfg);
        let resources = vec!["textures/rock.png".to_string()];
        let rewritten = rewrite_refs(&content, &self_only_scope("mods/example", &resources));
        let AssetDraft::Scenario(cfg) = rewritten else {
            panic!("still a scenario");
        };
        assert_eq!(cfg.cubemap.path(), Some("textures/cubemap.png"));
    }

    #[test]
    fn a_handle_bearing_config_falls_back_gracefully() {
        // An `AssetRef::Handle` makes `serde_json::to_value` fail (the Handle
        // variant errors on serialize). The rewrite must NOT panic; it returns
        // the item unchanged (the Handle survives, still not a path).
        let mut cfg = scenario_with_refs();
        cfg.cubemap = AssetRef::from(bevy::prelude::Handle::<bevy::prelude::Image>::default());
        assert_eq!(
            cfg.cubemap.path(),
            None,
            "precondition: a handle, not a path"
        );
        let content = AssetDraft::Scenario(cfg);
        let rewritten = rewrite_refs(&content, &self_only_scope("mods/example", &[]));
        let AssetDraft::Scenario(cfg) = rewritten else {
            panic!("still a scenario");
        };
        assert_eq!(
            cfg.cubemap.path(),
            None,
            "a handle-bearing config is returned unchanged, not mis-rewritten or panicked"
        );
    }

    #[test]
    fn undeclared_self_refs_are_flagged() {
        let content = AssetDraft::Scenario(scenario_with_refs());
        // Only the skybox is declared; the rock texture is not.
        let declared = vec!["textures/nebula.png".to_string()];
        let violations =
            resource_ref_violations(&content, &self_only_scope("mods/example", &declared));
        assert_eq!(
            violations.len(),
            1,
            "one undeclared self ref: {violations:?}"
        );
        assert!(
            violations[0].contains("self://textures/rock.png"),
            "names the undeclared file: {}",
            violations[0]
        );
        // Declare both: nothing undeclared.
        let declared = vec![
            "textures/nebula.png".to_string(),
            "textures/rock.png".to_string(),
        ];
        assert!(
            resource_ref_violations(&content, &self_only_scope("mods/example", &declared))
                .is_empty()
        );
    }

    #[test]
    fn a_labeled_glb_ref_validates_against_the_bare_file() {
        // A section render mesh with a `#Scene0` label: validation strips the
        // label, rewrite keeps it.
        let ron = r#"(
            base: (id: "hull", name: "Hull", description: "", health: 100.0, density: 1.0),
            kind: Hull((render_mesh: Some("self://models/hull.glb#Scene0"))),
        )"#;
        let content = AssetDraft::Section(ron::from_str(ron).expect("section parses"));
        let declared = vec!["models/hull.glb".to_string()];
        assert!(
            resource_ref_violations(&content, &self_only_scope("mods/example", &declared))
                .is_empty(),
            "the bare file path satisfies the label-bearing ref"
        );
        let rewritten = rewrite_refs(&content, &self_only_scope("mods/example", &declared));
        let ron_out = rewritten.to_json().expect("re-serializes").to_string();
        assert!(
            ron_out.contains("mods/example/models/hull.glb#Scene0"),
            "the rewrite keeps the #Scene0 label: {ron_out}"
        );
    }

    /// A turret section whose `fire_sound` (an `AssetRef<AudioSource>` content
    /// field) references `reference`. Only the required config fields are set;
    /// the mesh/effect/ammo options are omitted.
    fn turret_section_with_fire_sound(reference: &str) -> AssetDraft {
        let ron = format!(
            r#"(
                base: (id: "mod_turret", name: "Mod Turret", description: "", health: 100.0, density: 1.0),
                kind: Turret((
                    ammo: "base/PdcRound",
                    root: (
                        offset: (0.0, 0.0, 0.0),
                        muzzle: Some((id: "main", fire_rate: 10.0)),
                    ),
                    muzzle_speed: 600.0, projectile_lifetime: 5.0,
                    bullet_damage: 4.0, bullet_kind: Kinetic,
                    fire_sound: Some("{reference}"),
                )),
            )"#
        );
        AssetDraft::Section(ron::from_str(&ron).expect("turret section parses"))
    }

    /// F56: `register_bundles` only turned a violation into a gate-blocking
    /// content issue for `AssetDraft::Scenario`, so a SECTION with a bad ref was
    /// logged and merged anyway. The detector always covered every kind - the
    /// generic walk is over the serialized `AssetDraft` - which is what makes the
    /// scenario-only filter on the push side a defect rather than a gap here.
    #[test]
    fn a_section_ref_to_an_undeclared_resource_is_a_violation() {
        let content = turret_section_with_fire_sound("self://sounds/nope.wav");
        let scope = self_only_scope("mods/consumer", &[]);
        let violations = resource_ref_violations(&content, &scope);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("self://sounds/nope.wav")),
            "a section's undeclared ref is reported: {violations:?}"
        );
    }

    #[test]
    fn a_mod_turret_references_a_base_sound_via_dep_base() {
        // The mod-shippable audio round-trip: a mod turret declares its fire
        // sound as `dep:/base/sounds/turret_fire.wav`; with base declaring that
        // sound in its resources the ref is valid and rewrites to the base
        // bundle's folder - exactly the path `register_sounds` loads, so the
        // mod turret plays the shipped base cue. Proves an AudioSource AssetRef
        // flows through the same generic walk as textures and meshes.
        let content = turret_section_with_fire_sound("dep://base/sounds/turret_fire.wav");
        let declared: HashSet<String> = ["base".to_string()].into_iter().collect();
        let base_resources = vec!["sounds/turret_fire.wav".to_string()];
        let mut deps = HashMap::new();
        deps.insert(
            "base".to_string(),
            DepRef {
                base: Some("base"),
                resources: Some(&base_resources),
            },
        );
        let scope = RefScope {
            self_base: "mods/consumer",
            self_resources: &[],
            declared_deps: &declared,
            deps: &deps,
        };
        assert!(
            resource_ref_violations(&content, &scope).is_empty(),
            "a declared base dep + declared base sound resource is valid"
        );
        let AssetDraft::Section(cfg) = rewrite_refs(&content, &scope) else {
            panic!("still a section");
        };
        let SectionKind::Turret(turret) = cfg.kind else {
            panic!("still a turret");
        };
        assert_eq!(
            turret.fire_sound.as_ref().and_then(|s| s.path()),
            Some("base/sounds/turret_fire.wav"),
            "the dep://base sound ref resolves against the base bundle folder"
        );
    }

    #[test]
    fn a_mod_turret_shipping_its_own_sound_rewrites_against_self() {
        // The other half: a mod ships its OWN weapon sound and references it with
        // `self://` - it must rewrite against the mod's own folder, giving the mod
        // turret a distinct sound from the base cue (the moddability win).
        let content = turret_section_with_fire_sound("self://sounds/railgun.wav");
        let declared = vec!["sounds/railgun.wav".to_string()];
        let scope = self_only_scope("mods/example", &declared);
        assert!(
            resource_ref_violations(&content, &scope).is_empty(),
            "a self:// sound the mod declares in its own resources is valid"
        );
        let AssetDraft::Section(cfg) = rewrite_refs(&content, &scope) else {
            panic!("still a section");
        };
        let SectionKind::Turret(turret) = cfg.kind else {
            panic!("still a turret");
        };
        assert_eq!(
            turret.fire_sound.as_ref().and_then(|s| s.path()),
            Some("mods/example/sounds/railgun.wav"),
            "the self:// sound rewrites against the mod's own folder"
        );
    }

    /// A scenario whose skybox references dependency `art`'s texture.
    fn scenario_with_dep_ref(reference: &str) -> AssetDraft {
        let ron = format!(
            r#"(
                id: "consumer",
                name: "Consumer",
                description: "",
                cubemap: "{reference}",
                world: Void((interface: [Map, Hull, Inventory])),
                events: [],
            )"#
        );
        AssetDraft::Scenario(ron::from_str(&ron).expect("scenario parses"))
    }

    /// A scope declaring dependency `art` with the given availability/resources.
    fn dep_scope<'a>(
        declared: &'a HashSet<String>,
        deps: &'a HashMap<String, DepRef<'a>>,
    ) -> RefScope<'a> {
        RefScope {
            self_base: "mods/consumer",
            self_resources: &[],
            declared_deps: declared,
            deps,
        }
    }

    #[test]
    fn dep_ref_rewrites_against_the_dependency_folder() {
        let content = scenario_with_dep_ref("dep://art/textures/sky.png");
        let declared: HashSet<String> = ["art".to_string()].into_iter().collect();
        let art_resources = vec!["textures/sky.png".to_string()];
        let mut deps = HashMap::new();
        deps.insert(
            "art".to_string(),
            DepRef {
                base: Some("mods/art"),
                resources: Some(&art_resources),
            },
        );
        let scope = dep_scope(&declared, &deps);
        assert!(
            resource_ref_violations(&content, &scope).is_empty(),
            "a declared dep + declared resource is valid"
        );
        let AssetDraft::Scenario(cfg) = rewrite_refs(&content, &scope) else {
            panic!("still a scenario");
        };
        assert_eq!(
            cfg.cubemap.path(),
            Some("mods/art/textures/sky.png"),
            "the dep:// ref resolves against the dependency's folder"
        );
    }

    #[test]
    fn dep_ref_to_a_downloaded_dependency_keeps_the_mods_scheme() {
        let content = scenario_with_dep_ref("dep://art/textures/sky.png");
        let declared: HashSet<String> = ["art".to_string()].into_iter().collect();
        let art_resources = vec!["textures/sky.png".to_string()];
        let mut deps = HashMap::new();
        deps.insert(
            "art".to_string(),
            DepRef {
                base: Some("mods://art"),
                resources: Some(&art_resources),
            },
        );
        let AssetDraft::Scenario(cfg) = rewrite_refs(&content, &dep_scope(&declared, &deps)) else {
            panic!("still a scenario");
        };
        assert_eq!(
            cfg.cubemap.path(),
            Some("mods://art/textures/sky.png"),
            "a downloaded dependency's dep:// ref keeps the mods:// source"
        );
    }

    #[test]
    fn dep_ref_to_a_non_declared_mod_is_a_violation_and_left_literal() {
        let content = scenario_with_dep_ref("dep://art/textures/sky.png");
        // `art` is NOT declared as a dependency.
        let declared: HashSet<String> = HashSet::new();
        let deps: HashMap<String, DepRef> = HashMap::new();
        let scope = dep_scope(&declared, &deps);
        let violations = resource_ref_violations(&content, &scope);
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(
            violations[0].contains("not a declared dependency"),
            "{}",
            violations[0]
        );
        // Ungated dep refs are left literal so they fail to load loudly.
        let AssetDraft::Scenario(cfg) = rewrite_refs(&content, &scope) else {
            panic!("still a scenario");
        };
        assert_eq!(cfg.cubemap.path(), Some("dep://art/textures/sky.png"));
    }

    #[test]
    fn dep_ref_to_an_undeclared_resource_of_a_dependency_is_a_violation() {
        let content = scenario_with_dep_ref("dep://art/textures/missing.png");
        let declared: HashSet<String> = ["art".to_string()].into_iter().collect();
        let art_resources = vec!["textures/sky.png".to_string()];
        let mut deps = HashMap::new();
        deps.insert(
            "art".to_string(),
            DepRef {
                base: Some("mods/art"),
                resources: Some(&art_resources),
            },
        );
        let violations = resource_ref_violations(&content, &dep_scope(&declared, &deps));
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(
            violations[0].contains("undeclared resource 'dep://art/textures/missing.png'"),
            "{}",
            violations[0]
        );
    }

    #[test]
    fn dep_ref_to_a_declared_but_unavailable_dependency_is_a_violation() {
        let content = scenario_with_dep_ref("dep://art/textures/sky.png");
        // `art` is declared but not present in the available `deps` map.
        let declared: HashSet<String> = ["art".to_string()].into_iter().collect();
        let deps: HashMap<String, DepRef> = HashMap::new();
        let violations = resource_ref_violations(&content, &dep_scope(&declared, &deps));
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("not available"), "{}", violations[0]);
    }

    #[test]
    fn dep_ref_to_base_resolves_without_being_declared() {
        // `base` is the implicit universal dependency: `dep://base/X` is allowed
        // even though `base` is NOT in `declared_deps`. Base is supplied in the
        // `deps` map (as callers always do), with base's own `resource_base`.
        let content = scenario_with_dep_ref("dep://base/textures/cubemap.png");
        let declared: HashSet<String> = HashSet::new(); // base NOT declared
        let base_resources = vec!["textures/cubemap.png".to_string()];
        let mut deps = HashMap::new();
        deps.insert(
            "base".to_string(),
            DepRef {
                base: Some("base"),
                resources: Some(&base_resources),
            },
        );
        let scope = dep_scope(&declared, &deps);
        assert!(
            resource_ref_violations(&content, &scope).is_empty(),
            "dep://base with a declared base resource is valid without declaring base",
        );
        let AssetDraft::Scenario(cfg) = rewrite_refs(&content, &scope) else {
            panic!("still a scenario");
        };
        assert_eq!(
            cfg.cubemap.path(),
            Some("base/textures/cubemap.png"),
            "dep://base resolves against base's own folder",
        );
    }

    #[test]
    fn story_message_icon_refs_rewrite_and_validate_like_other_assets() {
        let ron = r#"(
            id: "comms_icons",
            name: "Comms Icons",
            description: "",
            cubemap: "self://textures/sky.png",
            world: Void((interface: [Map, Hull, Inventory])),
            events: [
                ( name: OnStart, filters: [], actions: [
                    NarrativeCue((
                        speaker: "Alpha",
                        text: "Own icon.",
                        icon: Some("self://icons/alpha.png"),
                    )),
                    NarrativeCue((
                        speaker: "Relay",
                        text: "Shared icon.",
                        icon: Some("dep://base/icons/comms.png"),
                    )),
                ]),
            ],
        )"#;
        let content = AssetDraft::Scenario(ron::from_str(ron).expect("scenario content parses"));
        let declared: HashSet<String> = HashSet::new();
        let self_resources = vec![
            "textures/sky.png".to_string(),
            "icons/alpha.png".to_string(),
        ];
        let base_resources = vec!["icons/comms.png".to_string()];
        let mut deps = HashMap::new();
        deps.insert(
            "base".to_string(),
            DepRef {
                base: Some("base"),
                resources: Some(&base_resources),
            },
        );
        let scope = RefScope {
            self_base: "mods/comms",
            self_resources: &self_resources,
            declared_deps: &declared,
            deps: &deps,
        };
        assert!(
            resource_ref_violations(&content, &scope).is_empty(),
            "NarrativeCue icon refs use the normal resource-ref gate"
        );

        let AssetDraft::Scenario(cfg) = rewrite_refs(&content, &scope) else {
            panic!("still a scenario");
        };
        let actions = &cfg.events[0].actions;
        let EventActionConfig::NarrativeCue(own) = &actions[0] else {
            panic!("first action is NarrativeCue");
        };
        let EventActionConfig::NarrativeCue(shared) = &actions[1] else {
            panic!("second action is NarrativeCue");
        };
        assert_eq!(
            own.icon.as_ref().and_then(|icon| icon.path()),
            Some("mods/comms/icons/alpha.png")
        );
        assert_eq!(
            shared.icon.as_ref().and_then(|icon| icon.path()),
            Some("base/icons/comms.png")
        );

        let missing_self = vec!["textures/sky.png".to_string()];
        let missing_scope = RefScope {
            self_base: "mods/comms",
            self_resources: &missing_self,
            declared_deps: &declared,
            deps: &deps,
        };
        let violations = resource_ref_violations(&content, &missing_scope);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("self://icons/alpha.png")),
            "missing icon resource is reported: {violations:?}"
        );

        // F68: reporting it is not enough - an undeclared `self://` must also
        // be left literal, the way an ungated `dep://` already is. Rewriting it
        // hands an untrusted string to the path join.
        let AssetDraft::Scenario(cfg) = rewrite_refs(&content, &missing_scope) else {
            panic!("still a scenario");
        };
        let EventActionConfig::NarrativeCue(own) = &cfg.events[0].actions[0] else {
            panic!("first action is NarrativeCue");
        };
        assert_eq!(
            own.icon.as_ref().and_then(|icon| icon.path()),
            Some("self://icons/alpha.png"),
            "an undeclared self:// ref stays literal"
        );
    }

    #[test]
    fn dep_ref_to_an_undeclared_base_resource_is_a_violation() {
        // base is available but does not declare the referenced file.
        let content = scenario_with_dep_ref("dep://base/textures/missing.png");
        let declared: HashSet<String> = HashSet::new();
        let base_resources = vec!["textures/cubemap.png".to_string()];
        let mut deps = HashMap::new();
        deps.insert(
            "base".to_string(),
            DepRef {
                base: Some("base"),
                resources: Some(&base_resources),
            },
        );
        let violations = resource_ref_violations(&content, &dep_scope(&declared, &deps));
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(
            violations[0].contains("undeclared resource 'dep://base/textures/missing.png'"),
            "{}",
            violations[0]
        );
    }

    #[test]
    fn a_malformed_dep_ref_is_a_violation() {
        let content = scenario_with_dep_ref("dep://art");
        let declared: HashSet<String> = ["art".to_string()].into_iter().collect();
        let deps: HashMap<String, DepRef> = HashMap::new();
        let violations = resource_ref_violations(&content, &dep_scope(&declared, &deps));
        assert_eq!(violations.len(), 1, "{violations:?}");
        assert!(violations[0].contains("malformed"), "{}", violations[0]);
    }

    #[test]
    fn a_bare_asset_ref_is_flagged_and_schemed_refs_are_not() {
        // A bare cubemap ref (no scheme, asset extension) is flagged.
        let bare = scenario_with_dep_ref("textures/cubemap.png");
        assert_eq!(
            bare_asset_refs(&bare),
            vec!["textures/cubemap.png".to_string()],
            "a scheme-less asset-extension ref is a bare ref"
        );
        // self:// and dep:// refs are NOT flagged.
        assert!(
            bare_asset_refs(&scenario_with_dep_ref("dep://base/textures/cubemap.png")).is_empty(),
            "a dep:// ref is not bare"
        );
        assert!(
            bare_asset_refs(&AssetDraft::Scenario(scenario_with_refs())).is_empty(),
            "self:// refs are not bare"
        );
    }

    #[test]
    fn a_bare_labeled_model_ref_is_flagged() {
        let ron = r#"(
            base: (id: "hull", name: "Hull", description: "", health: 100.0, density: 1.0),
            kind: Hull((render_mesh: Some("gltf/hull-01.glb#Scene0"))),
        )"#;
        let content = AssetDraft::Section(ron::from_str(ron).expect("section parses"));
        assert_eq!(
            bare_asset_refs(&content),
            vec!["gltf/hull-01.glb#Scene0".to_string()],
            "a bare model ref is flagged with its #label intact"
        );
    }

    #[test]
    fn non_asset_strings_are_not_flagged() {
        // Scenario id, name, description, and a slashed non-asset message must NOT
        // be flagged - none end in an asset extension.
        let ron = r#"(
            id: "shakedown_run",
            name: "Shakedown Run",
            description: "a mission with a slash and/or two",
            cubemap: "self://textures/nebula.png",
            world: Void((interface: [Map, Hull, Inventory])),
            events: [
                ( name: OnStart, filters: [], actions: [
                    DebugMessage((message: "hold and/or release; see the readme")),
                ] ),
            ],
        )"#;
        let content: AssetDraft =
            AssetDraft::Scenario(ron::from_str(ron).expect("scenario parses"));
        assert!(
            bare_asset_refs(&content).is_empty(),
            "ids/names/messages are not asset refs: {:?}",
            bare_asset_refs(&content)
        );
    }
}
