//! Pure serde types for the Nova Protocol mod formats - the ENGINE-FREE half of
//! the modding data model, split out of `nova_modding` so the portal wire
//! schema stays engine-free (the portal generator is the stdlib-only
//! `scripts/gen-portal.py`, no bevy in its path).
//!
//! Three format families live here:
//! - the on-disk bundle manifest (`*.bundle.nova`): [`BundleManifest`] + the mod's
//!   [`ModMeta`] self-description;
//! - the installed catalog (`mods.catalog.nova`): [`CatalogManifest`] of thin
//!   [`ModEntry`] declarations;
//! - the PORTAL wire schema (`catalog.json`, JSON): [`PortalCatalog`] /
//!   [`PortalEntry`] / [`PortalFile`] - what the static mod portal serves and the
//!   game fetches when browsing Explore.
//!
//! `nova_modding` re-exports the manifest types, so game code keeps importing them
//! from there; the asset LOADERS (which need bevy) stay in `nova_modding`.

#![warn(missing_docs)]

use serde::{Deserialize, Serialize};

mod manifest;

pub use manifest::{parse_bundle, parse_catalog, write_bundle, write_catalog, ManifestError};

/// Pure mod-dependency resolution (topological order, transitive closure,
/// dependents) over an id-keyed graph. Engine-free; shared by the merge, the
/// menu and the portal.
pub mod deps;

/// The portal catalog schema version THIS build writes and reads. Bump on any
/// breaking change to the wire types below; the game checks it before trusting
/// a fetched catalog, so old clients fail loud instead of misparsing.
pub const PORTAL_SCHEMA_VERSION: u32 = 1;

/// [`ModEntry::id`] of the base game's own bundle - the `base: true` entry, the
/// implicit universal `dep://base` target, and the one mod a player cannot
/// disable.
///
/// It lives in this engine-free crate because every side that special-cases it
/// (the merge, the reference scope, the portal installer, the menu list, the
/// offline lint) reaches this crate and nothing lower.
pub const BASE_MOD_ID: &str = "base";

/// True if the path lists a .nova presentation and catalog declaration file.
pub fn is_presentation_path(path: &str) -> bool {
    path.ends_with(".content.nova")
}

/// True if the path lists .nova gameplay declarations.
pub fn is_nova_content_path(path: &str) -> bool {
    path.ends_with(".nova")
        && !is_presentation_path(path)
        && !path.ends_with(".bundle.nova")
        && !path.ends_with(".catalog.nova")
}

/// A mod's SELF-DESCRIPTION, authored in its `*.bundle.nova` manifest - the
/// Factorio `info.json` analog and the single source of truth for mod metadata
/// (the menu list, the details panel, and the mod portal all read it).
///
/// A bundle may omit metadata. Conventions: `version` is an opaque semver-ish string
/// (empty = unversioned; the base game leaves it empty, the GAME version is
/// authoritative there; the PORTAL requires it non-empty to publish);
/// `dependencies` lists mod ids - `base` is an IMPLICIT dependency and is not
/// declared (resolved by [`deps`]: install pulls them, enable auto-enables them,
/// merge order is topological); `icon`/`screenshots` are paths
/// relative to the bundle's directory, reserved for the portal and details panel.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ModMeta {
    /// Display name for the mods list (falls back to the catalog id when empty).
    #[serde(default)]
    pub name: String,
    /// One-line description for the mods list / details panel.
    #[serde(default)]
    pub description: String,
    /// Author credit, shown in the details panel.
    #[serde(default)]
    pub author: String,
    /// Opaque version string (semver-ish); empty = unversioned.
    #[serde(default)]
    pub version: String,
    /// Ids of mods this one needs (`base` is implicit, never listed). Resolved
    /// by [`deps`]: installing pulls missing ones, enabling auto-enables them,
    /// and merge order is dependency-topological. Ids only - no version ranges.
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Icon image path, relative to the bundle directory (reserved).
    #[serde(default)]
    pub icon: Option<String>,
    /// Screenshot image paths, relative to the bundle directory (reserved).
    #[serde(default)]
    pub screenshots: Vec<String>,
}

/// The on-disk `*.bundle.nova` manifest: the list of content files a bundle
/// folder packages, as paths RELATIVE to the manifest file's own directory,
/// plus the mod's [`ModMeta`] self-description.
///
/// A bundle is a DIRECTORY plus this manifest - the manifest, not directory
/// enumeration, is what makes bundles wasm-safe (`load_folder` is broken on the
/// web target, so a bundle can never rely on listing its directory).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleManifest {
    /// Content-file paths, relative to the `bundle.nova` file's directory (e.g.
    /// `"sections/base.content.nova"`, `"scenarios/shakedown_run.content.nova"`).
    pub content: Vec<String>,
    /// Binary resource files the bundle ships (PNG/skybox textures, GLB models,
    /// audio, ...), as paths RELATIVE to the `bundle.nova` file's directory - the
    /// same base as `content` and `meta.icon`. Content references one with the
    /// reserved `self://` scheme in any asset path
    /// (`cubemap: "self://textures/nebula.png"`), which resolves against the
    /// mod's OWN folder (shipped `assets/mods/<id>/` or downloaded
    /// `mods://<id>/`) instead of the base game. A `self://` ref that names no
    /// listed resource is rejected by the portal generator, the static content
    /// lint, and the runtime content gate. Sidecar `.meta` files ride along
    /// automatically and are NOT listed here. Defaulted so existing
    /// resource-less manifests stay valid; omitted from output when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<String>,
    /// The mod's self-description; defaulted so meta-less manifests stay valid.
    #[serde(default)]
    pub meta: ModMeta,
    /// The scenario id New Game launches. HONORED ONLY when this bundle is
    /// the catalog's `base: true` entry - the merge warns and ignores it on
    /// any other bundle, so a mod cannot redirect the New Game start. Write the scenario ID as a string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_game_scenario: Option<String>,
    /// The scenario id the training menu's Basic Training entry and the
    /// first-launch offer start. Honored only from the base bundle, like
    /// `new_game_scenario`: the merge warns and ignores it on any other
    /// bundle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub training_scenario: Option<String>,
    /// Asteroid selection for the open world and editor templates. Honored
    /// only from the base bundle. Every id resolves against compiled `.nova`
    /// asteroid declarations, after dependency overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rock_designs: Option<RockDesignIds>,
}

/// Authored asteroid selection. Look presets do not identify gameplay designs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RockDesignIds {
    /// Design used for a single stock rock in the editor.
    pub default: String,
    /// Ordered pool for natural generation and the editor's range belts.
    pub natural: Vec<NaturalRock>,
}

/// One entry in the ordered natural asteroid pool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NaturalRock {
    /// Compiled `.nova` asteroid design id.
    pub design: String,
    /// Positive weight before environmental effects.
    pub weight: f32,
    /// Nonnegative additional weight at full influence.
    pub boost: f32,
    /// Environmental influence on the boost.
    pub influence: RockInfluenceType,
    /// Weight in the editor's range belts, independent of world conditions.
    pub belt_weight: u32,
}

/// Environmental inputs to natural selection, not asteroid types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RockInfluenceType {
    /// Material density times one minus volatiles.
    DryMaterial,
    /// Volatiles times one minus human activity.
    QuietVolatiles,
    /// Volatiles times material density.
    VolatileMaterial,
}

/// One INSTALLED mod's catalog DECLARATION: identity + where to find it +
/// deployment flags. A thin pointer, not metadata - the mod's self-description
/// (name, author, version, ...) lives in its own bundle's [`ModMeta`].
///
/// `id` is what `register_bundles` keys enable/disable on and the merge-overlay
/// namespace. `bundle` is the mod's `*.bundle.nova` manifest path, RELATIVE to the
/// asset root (the catalog lives at the root). `base` marks the base game's own
/// entry - enabled by default and (in the UI) locked on. It is the only entry a
/// fresh install enables; every other mod starts off and is the player's toggle.
///
/// Every installed entry gets a player-facing row: there is no way to install
/// content the player cannot see or switch off. Dev-only content belongs in its
/// owning example or test fixture, not in the shipped catalog.
///
/// STRICT: an unknown key is a load error rather than a key quietly dropped, so
/// a catalog still declaring a removed flag - `hidden`, `enabled_by_default` -
/// is refused by name.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModEntry {
    /// Stable id - the enable/disable key and the merge-overlay namespace.
    pub id: String,
    /// The mod's `*.bundle.nova` manifest path, asset-root-relative.
    pub bundle: String,
    /// True for the base game's entry: enabled by default, locked on in the UI.
    #[serde(default)]
    pub base: bool,
}

/// The on-disk `mods.catalog.nova`: every INSTALLED mod, in load order (base first).
///
/// This is the wasm-safe source of truth for what is installed - a manifest, never
/// directory enumeration (`load_folder` is broken on the web target). Which entries
/// are ENABLED is a separate runtime concern (`nova_assets::EnabledMods`), not baked
/// into this read-only asset.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogManifest {
    /// Installed mods, in load order. `base` should come first so it merges first.
    pub mods: Vec<ModEntry>,
}

/// One file of a published portal mod: its path within the mod directory plus
/// the size and sha256 the client verifies after download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortalFile {
    /// Path relative to the mod's version directory (mirrors the source layout).
    pub path: String,
    /// File size in bytes (also the download-size display and a cheap pre-check).
    pub size: u64,
    /// Lowercase hex sha256 of the file's bytes.
    pub sha256: String,
}

/// One published mod in the portal catalog: identity + self-description + the
/// complete, generated file list (the client never enumerates directories - the
/// generator did, at publish time).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PortalEntry {
    /// Stable mod id (the mod's source directory name).
    pub id: String,
    /// The published version (from the bundle meta; non-empty - the generator
    /// rejects unversioned mods). Files live under `<id>/<version>/`.
    pub version: String,
    /// The bundle manifest's path within the mod directory (identifies which of
    /// `files` is the entry point).
    pub bundle: String,
    /// The mod's self-description, copied from its bundle meta at publish time.
    pub meta: ModMeta,
    /// Every file of the mod, with sizes + hashes, sorted by path.
    pub files: Vec<PortalFile>,
    /// Sum of `files[].size` (download-size display without iterating).
    pub total_size: u64,
}

/// The portal's `catalog.json`: everything the static mod portal serves,
/// generated by `scripts/gen-portal.py` - never hand-maintained. JSON (not RON) so the
/// TypeScript site and a future server API can produce/consume the same shape.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PortalCatalog {
    /// Wire-schema version ([`PORTAL_SCHEMA_VERSION`]); clients reject unknown.
    pub schema_version: u32,
    /// Published mods, sorted by id.
    pub entries: Vec<PortalEntry>,
}

/// Largest `catalog.json` body a client will decode.
///
/// The real catalog is a few KiB. The body is untrusted and is parsed TWICE
/// (schema probe, then the full shape), so the cap is what stops a hostile
/// server from making a client allocate without bound.
pub const MAX_CATALOG_BYTES: usize = 1 << 20;

/// Largest number of entries a `catalog.json` may declare.
///
/// The per-entry file cap bounds files PER ENTRY, not entries, so without this
/// a catalog of a million one-file entries passes every other gate.
pub const MAX_CATALOG_ENTRIES: usize = 4096;

impl PortalCatalog {
    /// Reject a catalog whose entry count is not plausibly a real portal's.
    /// Runs after decode, before anything walks `entries`.
    pub fn check_size(&self) -> Result<(), String> {
        if self.entries.len() > MAX_CATALOG_ENTRIES {
            return Err(format!(
                "portal catalog lists {} entries (max {MAX_CATALOG_ENTRIES})",
                self.entries.len()
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_round_trip_preserves_content_order_and_optional_metadata() {
        let source = r#"bundle {
            content = ["sections/base.nova", "scenarios/demo.nova"],
            meta = { name = "Demo Mod", dependencies = ["other-mod"], icon = "icon.png" },
            training_scenario = "demo/drills",
            rock_designs = {
                default = "demo/scenery",
                natural = [
                    { design = "demo/rubble", weight = 1.0, boost = 0.4,
                      influence = dry_material, belt_weight = 2 },
                ],
            },
        }"#;
        let bundle = parse_bundle(source).expect("bundle decodes");
        let text = write_bundle(&bundle).expect("bundle encodes");
        let loaded = parse_bundle(&text).expect("written bundle decodes");
        assert_eq!(
            loaded.content,
            ["sections/base.nova", "scenarios/demo.nova"]
        );
        assert_eq!(loaded.meta.name, "Demo Mod");
        assert_eq!(loaded.meta.dependencies, ["other-mod"]);
        assert_eq!(loaded.meta.icon.as_deref(), Some("icon.png"));
        assert_eq!(loaded.training_scenario.as_deref(), Some("demo/drills"));
        assert_eq!(loaded.rock_designs, bundle.rock_designs);
    }

    #[test]
    fn catalog_round_trip_preserves_installed_order_and_base_flag() {
        let catalog = parse_catalog(
            r#"catalog {
            mods = [
                { id = "base", bundle = "base/base.bundle.nova", base = true },
                { id = "demo", bundle = "mods/demo/demo.bundle.nova" },
            ],
        }"#,
        )
        .expect("catalog decodes");
        let text = write_catalog(&catalog).expect("catalog encodes");
        let loaded = parse_catalog(&text).expect("written catalog decodes");
        assert_eq!(loaded.mods.len(), 2);
        assert_eq!(loaded.mods[0].id, "base");
        assert!(loaded.mods[0].base);
        assert_eq!(loaded.mods[1].id, "demo");
        assert!(!loaded.mods[1].base);
        assert_eq!(loaded.mods[1].bundle, "mods/demo/demo.bundle.nova");
    }

    #[test]
    fn catalog_rejects_an_unknown_entry_field() {
        let error = parse_catalog(
            r#"catalog {
            mods = [{ id = "demo", bundle = "mods/demo/demo.bundle.nova", hidden = true }],
        }"#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("hidden"), "{error}");
    }

    /// The portal wire schema round-trips through JSON byte-identically enough
    /// to trust between the generator and the game: every field survives, and
    /// the schema-version constant is what the catalog carries.
    #[test]
    fn portal_catalog_json_round_trips() {
        let catalog = PortalCatalog {
            schema_version: PORTAL_SCHEMA_VERSION,
            entries: vec![PortalEntry {
                id: "fixture_pack".to_string(),
                version: "1.0.0".to_string(),
                bundle: "fixture_pack.bundle.nova".to_string(),
                meta: ModMeta {
                    name: "Fixture Pack".to_string(),
                    description: "a synthetic fixture pack".to_string(),
                    author: "someone".to_string(),
                    version: "1.0.0".to_string(),
                    dependencies: vec![],
                    icon: None,
                    screenshots: vec![],
                },
                files: vec![PortalFile {
                    path: "fixture_pack.bundle.nova".to_string(),
                    size: 123,
                    sha256: "ab".repeat(32),
                }],
                total_size: 123,
            }],
        };
        let json = serde_json::to_string_pretty(&catalog).expect("serialize");
        let back: PortalCatalog = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.schema_version, PORTAL_SCHEMA_VERSION);
        assert_eq!(back.entries.len(), 1);
        let entry = &back.entries[0];
        assert_eq!(entry.id, "fixture_pack");
        assert_eq!(entry.version, "1.0.0");
        assert_eq!(entry.bundle, "fixture_pack.bundle.nova");
        assert_eq!(entry.meta.name, "Fixture Pack");
        assert_eq!(entry.files, catalog.entries[0].files);
        assert_eq!(entry.total_size, 123);
    }

    #[test]
    fn is_nova_content_path_matches_only_dot_nova_files() {
        assert!(is_nova_content_path("items.nova"));
        assert!(is_nova_content_path("base/items.nova"));
        assert!(!is_nova_content_path("sections/base.content.nova"));
        assert!(!is_nova_content_path("base.bundle.nova"));
        assert!(!is_nova_content_path("items.nova.bak"));
        assert!(!is_nova_content_path("nova"));
    }
}
