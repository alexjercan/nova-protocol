//! The installed mod file formats of Nova Protocol and their loaders.
//!
//! - `*.nova` -> [`NovaFileAsset`]: a mod's gameplay, parsed by `nova_lang`.
//! - `*.content.ron` -> [`ContentAsset`]: a RON `Vec<`[`RonAssetType`]`>`, the
//!   assets a mod authors beside its gameplay. Each item carries its kind as
//!   a data flag (`SectionPresentation((..))` / `Campaign((..))`).
//! - `*.bundle.ron` -> [`BundleAsset`]: a manifest and the handles of the
//!   content files it lists.
//!
//! A RON file holds no gameplay. An item kind that is not a [`RonAssetType`]
//! variant fails the load with [`ModdingLoaderError::NotRonAsset`]; a mod
//! from before `.nova` runs the offline `content migrate` once.
//!
//! Asset references inside the configs (section render meshes, particle effects,
//! the skybox cubemap, asteroid textures) are authored as paths and stay as paths
//! in the loaded config - each is an
//! [`AssetRef`](nova_gameplay::prelude::AssetRef) that resolves to a live `Handle`
//! lazily at spawn time through the `AssetServer`. So the loader does not touch the
//! `AssetServer`/`LoadContext`; it just deserializes.
#![warn(missing_docs)]

use bevy::{
    asset::{
        io::Reader, Asset, AssetLoader, AssetPath, LoadContext, UntypedAssetId,
        VisitAssetDependencies,
    },
    prelude::*,
    reflect::TypePath,
};
// The pure serde format types live in the engine-free `nova_mod_format`
// crate so the portal generator builds without bevy; re-exported here so game
// code keeps importing them from nova_modding.
pub use nova_mod_format::{
    is_nova_content_path, BundleManifest, CatalogManifest, ModEntry, ModMeta, RockDesignIds,
    BASE_MOD_ID,
};
use nova_scenario::prelude::{
    AsteroidPresentation, CampaignConfig, MusicTrackDesign, ShipPresentation,
};
use nova_ship::prelude::{SectionPresentation, ShipStyleConfig};
use nova_training::prelude::Lesson;
use nova_ui::theme::UiThemeConfig;
use serde::{Deserialize, Serialize};

/// Glob-import surface: `use nova_modding::prelude::*` brings the content/bundle
/// asset types, their loaders, and [`NovaModdingPlugin`] into scope.
pub mod prelude {
    pub use super::{
        is_nova_content_path, parse_content, parse_manifest, parse_nova_bytes, pretty_config,
        serialize_content, serialize_manifest, serialize_nova_file, BundleAsset, BundleAssetLoader,
        BundleManifest, CatalogEntry, CatalogLoader, CatalogManifest, ContentAsset,
        ContentAssetLoader, InstalledCatalog, ModEntry, ModMeta, ModdingLoaderError,
        NovaAssetLoader, NovaFileAsset, NovaModdingPlugin, RockDesignIds, RonAssetType,
        BASE_MOD_ID,
    };
}

/// One item of a `*.content.ron` file: an asset a mod authors beside its
/// `.nova` gameplay.
///
/// An externally tagged enum, so the kind is in the data
/// (`SectionPresentation((..))`). The only serde form of mod content: a kind
/// not listed here, such as a pre-`.nova` `Scenario((..))`, fails the decode
/// ([`ModdingLoaderError::NotRonAsset`]).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum RonAssetType {
    /// Art, sounds, effects and turret rig for a `.nova` section.
    SectionPresentation(Box<SectionPresentation>),
    /// Texture and destruction sound for a `.nova` asteroid.
    AsteroidPresentation(AsteroidPresentation),
    /// Voice and hull alarm for a `.nova` ship or station.
    ShipPresentation(Box<ShipPresentation>),
    /// A named, ordered group of playable scenarios.
    Campaign(CampaignConfig),
    /// Hull cladding style and WFC rules.
    Style(ShipStyleConfig),
    /// One entry in the training handbook.
    Lesson(Lesson),
    /// A UI palette and its widget paints and metrics.
    UiTheme(Box<UiThemeConfig>),
    /// A music asset, its playlist situations and license.
    MusicTrack(MusicTrackDesign),
}

impl RonAssetType {
    /// The kind label used in authoring diagnostics and catalog keys.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SectionPresentation(_) => "section presentation",
            Self::AsteroidPresentation(_) => "asteroid presentation",
            Self::ShipPresentation(_) => "ship presentation",
            Self::Campaign(_) => "campaign",
            Self::Style(_) => "style",
            Self::Lesson(_) => "lesson",
            Self::UiTheme(_) => "ui theme",
            Self::MusicTrack(_) => "music track",
        }
    }

    /// The asset's authored id within its kind.
    pub fn id(&self) -> &str {
        match self {
            Self::SectionPresentation(asset) => &asset.id,
            Self::AsteroidPresentation(asset) => &asset.id,
            Self::ShipPresentation(asset) => &asset.id,
            Self::Campaign(asset) => &asset.id,
            Self::Style(asset) => &asset.id,
            Self::Lesson(asset) => &asset.id,
            Self::UiTheme(asset) => &asset.id,
            Self::MusicTrack(asset) => asset.id.as_str(),
        }
    }

    /// A style declaration the `.nova` compiler can resolve from RON.
    pub fn external_declaration(&self) -> Option<nova_lang::compile::ExternalDeclaration> {
        match self {
            Self::Style(style) => Some(nova_lang::compile::ExternalDeclaration {
                kind: nova_lang::compile::DeclarationType::Style,
                id: style.id.clone(),
            }),
            _ => None,
        }
    }
}

/// The content of one `*.content.ron` file: a thin [`Asset`] wrapper around a
/// `Vec` of [`RonAssetType`] items.
///
/// [`Asset`] is implemented by hand rather than derived: the derive would try to
/// walk the wrapped configs for `Handle` dependencies, but asset references are
/// [`AssetRef`](nova_gameplay::prelude::AssetRef) paths that resolve lazily at
/// spawn, so this asset declares no dependencies of its own.
#[derive(TypePath, Clone, Debug)]
pub struct ContentAsset(pub Vec<RonAssetType>);

impl VisitAssetDependencies for ContentAsset {
    fn visit_dependencies(&self, _visit: &mut impl FnMut(UntypedAssetId)) {}
}

impl Asset for ContentAsset {}

/// The parsed AST of one `*.nova` file: a leaf [`Asset`] wrapper around
/// [`nova_lang::ast::NovaFile`].
///
/// Asset references inside `.nova` declarations remain string paths resolved
/// downstream, so a `.nova` file declares no Bevy asset sub-dependencies.
#[derive(TypePath, Clone, Debug)]
pub struct NovaFileAsset(pub nova_lang::ast::NovaFile);

impl VisitAssetDependencies for NovaFileAsset {
    fn visit_dependencies(&self, _visit: &mut impl FnMut(UntypedAssetId)) {}
}

impl Asset for NovaFileAsset {}

/// A loaded bundle: the [`ContentAsset`] and [`NovaFileAsset`] handles for every
/// content file its [`BundleManifest`] listed, in manifest order, plus the
/// manifest's [`ModMeta`].
///
/// Unlike [`ContentAsset`] and [`NovaFileAsset`] (leaves with no dependencies),
/// a bundle HAS dependencies - its content files. [`Asset`] and
/// [`VisitAssetDependencies`] are implemented by hand so that
/// `visit_dependencies` reports every content handle: this is what tells bevy to
/// load the content along with the bundle and to only report the bundle's
/// RECURSIVE load state as `Loaded` once all its content has loaded.
#[derive(TypePath, Clone, Debug)]
pub struct BundleAsset {
    /// One handle per legacy `*.content.ron` file the manifest listed, in manifest order.
    pub content: Vec<Handle<ContentAsset>>,
    /// One handle per `*.nova` file the manifest listed, in manifest order.
    pub nova_files: Vec<Handle<NovaFileAsset>>,
    /// The mod's self-description, carried from the manifest.
    pub meta: ModMeta,
    /// The manifest's New Game declaration, carried through verbatim; the
    /// merge honors it only from the base bundle (see `BundleManifest`).
    pub new_game_scenario: Option<String>,
    /// The manifest's Basic Training declaration; honored only from the base
    /// bundle (see `BundleManifest::training_scenario`).
    pub training_scenario: Option<String>,
    /// The manifest's rock design defaults; honored only from the base bundle
    /// (see `BundleManifest::rock_designs`).
    pub rock_designs: Option<RockDesignIds>,
    /// The binary resource files the manifest declared (bundle-dir-relative),
    /// carried verbatim. The merge validates every `self://` content ref against
    /// this list before rewriting it (see `BundleManifest::resources`).
    pub resources: Vec<String>,
    /// The bundle's own folder as an asset-path prefix, computed from this
    /// bundle's load path with the source scheme preserved: `mods/<id>` for a
    /// shipped bundle (default source), `mods://<id>` for a downloaded one. A
    /// `self://X` content ref rewrites to `<resource_base>/X` at merge time, so
    /// it resolves against the mod's own folder on native and web alike.
    pub resource_base: String,
}

impl VisitAssetDependencies for BundleAsset {
    fn visit_dependencies(&self, visit: &mut impl FnMut(UntypedAssetId)) {
        for handle in &self.content {
            visit(handle.id().untyped());
        }
        for handle in &self.nova_files {
            visit(handle.id().untyped());
        }
    }
}

impl Asset for BundleAsset {}

/// Errors produced while loading a modding asset (`*.content.ron`,
/// `*.bundle.ron`, `*.catalog.ron`, `*.nova`).
#[derive(Debug)]
pub enum ModdingLoaderError {
    /// The file could not be read.
    Io(std::io::Error),
    /// The bytes were not valid RON for the expected type.
    Ron(ron::error::SpannedError),
    /// A `.nova` file was not valid UTF-8.
    Utf8(std::string::FromUtf8Error),
    /// A `.nova` file failed to lex or parse.
    Nova(nova_lang::parser::ParseError),
    /// A bundle manifest lists a content path that resolves outside the
    /// bundle's asset source, such as `../../x.content.ron` in a mod.
    EscapingContentPath(String),
    /// A RON content file holds an item kind that is not a [`RonAssetType`]:
    /// pre-`.nova` gameplay, or a typo.
    NotRonAsset {
        /// The kind as written.
        found: String,
        /// Where it stands in the file, as `line:column`.
        at: String,
    },
}

impl std::fmt::Display for ModdingLoaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModdingLoaderError::Io(err) => write!(f, "failed to read modding file: {err}"),
            ModdingLoaderError::Ron(err) => write!(f, "failed to parse modding RON: {err}"),
            ModdingLoaderError::Utf8(err) => {
                write!(f, "failed to decode .nova file as UTF-8: {err}")
            }
            ModdingLoaderError::Nova(err) => write!(f, "failed to parse .nova file: {err}"),
            ModdingLoaderError::EscapingContentPath(path) => {
                write!(f, "bundle content path '{path}' leaves its asset source")
            }
            ModdingLoaderError::NotRonAsset { found, at } if found == "Consumable" => write!(
                f,
                "{at}: legacy RON `Consumable` is not supported or migrated; author a .nova `OnItemUsed` rule"
            ),
            ModdingLoaderError::NotRonAsset { found, at } => write!(
                f,
                "{at}: `{found}` is not a RON asset kind; gameplay is declared in .nova, \
                 and a mod from before .nova runs `content migrate --target <mod>` once"
            ),
        }
    }
}

impl std::error::Error for ModdingLoaderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ModdingLoaderError::Io(err) => Some(err),
            ModdingLoaderError::Ron(err) => Some(err),
            ModdingLoaderError::Utf8(err) => Some(err),
            ModdingLoaderError::Nova(err) => Some(err),
            ModdingLoaderError::EscapingContentPath(_) | ModdingLoaderError::NotRonAsset { .. } => {
                None
            }
        }
    }
}

impl From<std::io::Error> for ModdingLoaderError {
    fn from(err: std::io::Error) -> Self {
        ModdingLoaderError::Io(err)
    }
}

impl From<ron::error::SpannedError> for ModdingLoaderError {
    fn from(err: ron::error::SpannedError) -> Self {
        ModdingLoaderError::Ron(err)
    }
}

impl From<std::string::FromUtf8Error> for ModdingLoaderError {
    fn from(err: std::string::FromUtf8Error) -> Self {
        ModdingLoaderError::Utf8(err)
    }
}

impl From<nova_lang::parser::ParseError> for ModdingLoaderError {
    fn from(err: nova_lang::parser::ParseError) -> Self {
        ModdingLoaderError::Nova(err)
    }
}

/// The deterministic pretty-printer every writer of a content file shares.
///
/// Struct names omitted, indented, tuple members on their own lines - the
/// style the hand-authored mods are written in
/// (`assets/mods/example/example.content.ron`), so a generated file and an
/// authored one read the same and a regenerated file diffs against itself
/// rather than against its own formatting.
pub fn pretty_config() -> ron::ser::PrettyConfig {
    ron::ser::PrettyConfig::default()
        .struct_names(false)
        .separate_tuple_members(true)
        .enumerate_arrays(false)
}

/// One content `Vec` as a `*.content.ron` file body: the pretty config above
/// plus a trailing newline (POSIX-clean).
///
/// Here rather than in the offline authoring tool because the editor writes
/// content files too, and two writers with two formatters would produce two
/// dialects of one format.
pub fn serialize_content(content: &[RonAssetType]) -> Result<String, ron::Error> {
    let body = ron::ser::to_string_pretty(&content, pretty_config())?;
    Ok(format!("{body}\n"))
}

/// One bundle manifest as a `*.bundle.ron` file body, in the same style.
pub fn serialize_manifest(manifest: &BundleManifest) -> Result<String, ron::Error> {
    let body = ron::ser::to_string_pretty(manifest, pretty_config())?;
    Ok(format!("{body}\n"))
}

/// Decode a `*.content.ron` file body - the same read [`ContentAssetLoader`]
/// does, for callers that hold the bytes rather than an asset path.
///
/// # Errors
/// The bytes are not a RON `Vec<RonAssetType>`. An item kind that is not a
/// [`RonAssetType`] is [`ModdingLoaderError::NotRonAsset`].
pub fn parse_content(bytes: &[u8]) -> Result<Vec<RonAssetType>, ModdingLoaderError> {
    ron::de::from_bytes(bytes).map_err(|error| match error.code {
        ron::Error::NoSuchEnumVariant {
            found,
            outer: Some(outer),
            ..
        } if outer == "RonAssetType" => ModdingLoaderError::NotRonAsset {
            found,
            at: format!("{}:{}", error.span.start.line, error.span.start.col),
        },
        _ => ModdingLoaderError::Ron(error),
    })
}

/// Decode a `*.bundle.ron` file body, for callers that hold the bytes rather
/// than an asset path.
pub fn parse_manifest(bytes: &[u8]) -> Result<BundleManifest, ron::error::SpannedError> {
    ron::de::from_bytes(bytes)
}

/// Decode a `*.nova` file body as UTF-8 and parse it into a [`nova_lang::ast::NovaFile`]
/// AST - the same path [`NovaAssetLoader`] takes, for callers holding raw bytes.
pub fn parse_nova_bytes(bytes: &[u8]) -> Result<nova_lang::ast::NovaFile, ModdingLoaderError> {
    let source = String::from_utf8(bytes.to_vec())?;
    Ok(nova_lang::parser::parse_nova(&source)?)
}

/// Format a [`nova_lang::ast::NovaFile`] into canonical `.nova` source text.
pub fn serialize_nova_file(file: &nova_lang::ast::NovaFile) -> String {
    nova_lang::format::format_nova(file)
}

/// Bevy [`AssetLoader`] for `*.nova` files.
#[derive(Default, TypePath)]
pub struct NovaAssetLoader;

impl AssetLoader for NovaAssetLoader {
    type Asset = NovaFileAsset;
    type Settings = ();
    type Error = ModdingLoaderError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let file = parse_nova_bytes(&bytes)?;
        Ok(NovaFileAsset(file))
    }

    fn extensions(&self) -> &[&str] {
        &["nova"]
    }
}

/// Bevy [`AssetLoader`] for `*.content.ron` files, a RON list of [`RonAssetType`].
#[derive(Default, TypePath)]
pub struct ContentAssetLoader;

impl AssetLoader for ContentAssetLoader {
    type Asset = ContentAsset;
    type Settings = ();
    type Error = ModdingLoaderError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        _load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        Ok(ContentAsset(parse_content(&bytes)?))
    }

    fn extensions(&self) -> &[&str] {
        &["content.ron"]
    }
}

/// Bevy [`AssetLoader`] for `*.bundle.ron` files (a RON [`BundleManifest`]).
///
/// Decodes the manifest, then for each listed content path issues a
/// `load_context.load::<ContentAsset>` and collects the handles into a
/// [`BundleAsset`]. The manifest paths are resolved RELATIVE to the bundle
/// file's own directory (via [`AssetPath::resolve`] against the bundle path's
/// parent), so a bundle folder is self-contained and relocatable.
///
/// NAMING: a bundle manifest MUST be named `<pack>.bundle.ron` (e.g.
/// `base.bundle.ron`), never a bare `bundle.ron`. bevy resolves an UNTYPED load
/// (which is how `bevy_asset_loader` kicks off collection fields) by the file's
/// FULL extension - everything after the FIRST dot. `bundle.ron` yields the bare
/// `ron` extension (this loader is registered for `bundle.ron`, so it would not
/// match, and the load fails with "Could not find an asset loader"); a stemmed
/// `base.bundle.ron` yields `bundle.ron` and matches.
#[derive(Default, TypePath)]
pub struct BundleAssetLoader;

impl AssetLoader for BundleAssetLoader {
    type Asset = BundleAsset;
    type Settings = ();
    type Error = ModdingLoaderError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let manifest: BundleManifest = ron::de::from_bytes(&bytes)?;

        // Content paths resolve against the bundle file's DIRECTORY, which
        // is what makes a bundle folder self-contained and relocatable.
        let base = load_context
            .path()
            .parent()
            .unwrap_or_else(|| AssetPath::from(""));

        // An escaping path fails the whole bundle. The asset server refuses to
        // read it, but it returns a default handle and no longer tracks it as
        // a dependency, so without this check the bundle would load with a
        // content entry that never arrives.
        let mut content = Vec::new();
        let mut nova_files = Vec::new();
        for rel in &manifest.content {
            // The owned `to_string` is required: an `AssetPath::from(&str)`
            // would borrow `manifest.content`, which does not outlive the
            // resolved path.
            let resolved = base.resolve(&AssetPath::from(rel.to_string()));
            if resolved.is_unapproved() {
                return Err(ModdingLoaderError::EscapingContentPath(rel.clone()));
            }
            if is_nova_content_path(rel) {
                nova_files.push(load_context.load::<NovaFileAsset>(resolved));
            } else {
                content.push(load_context.load::<ContentAsset>(resolved));
            }
        }

        // `base` keeps its source scheme, so this is `mods/<id>` for a
        // shipped bundle and `mods://<id>` for a downloaded one - exactly the
        // prefix a `self://` content ref rewrites against at merge time. Must
        // stay after the content map, which borrows `base`.
        let resource_base = base.to_string();

        Ok(BundleAsset {
            content,
            nova_files,
            meta: manifest.meta,
            new_game_scenario: manifest.new_game_scenario,
            training_scenario: manifest.training_scenario,
            rock_designs: manifest.rock_designs,
            resources: manifest.resources,
            resource_base,
        })
    }

    fn extensions(&self) -> &[&str] {
        &["bundle.ron"]
    }
}

/// One loaded catalog entry: a mod's [`ModEntry`] declaration paired with the
/// handle for its [`BundleAsset`] when the catalog itself loaded one.
#[derive(Clone, Debug)]
pub struct CatalogEntry {
    /// The catalog declaration (id, bundle path, deployment flags).
    pub decl: ModEntry,
    /// The bundle handle for a MANDATORY entry, loaded WITH the catalog.
    ///
    /// `None` says the entry is OPTIONAL: the catalog declares the mod but does
    /// not load it, so the bundle is not in the catalog's dependency tree and a
    /// broken one cannot fail the collection the whole boot waits on.
    /// `nova_assets` loads those at runtime instead, the way it loads a
    /// downloaded mod, and a failure there disables that mod rather than the
    /// game. [`CatalogLoader`] fills this for `base` entries only; a synthetic
    /// catalog built in a test may fill it for any entry, and a consumer that
    /// finds a handle here uses it.
    pub bundle: Option<Handle<BundleAsset>>,
}

/// A loaded installed-mods catalog: every installed mod's declaration + bundle
/// handle, in catalog (load) order.
///
/// Like [`BundleAsset`] one level up, an `InstalledCatalog` HAS dependencies -
/// but only its MANDATORY ones, the entries [`CatalogLoader`] loaded a handle
/// for. [`Asset`] and [`VisitAssetDependencies`] are hand-implemented to visit
/// exactly those, so bevy loads the base game's bundle (and, through it, its
/// content) along with the catalog and reports the catalog's RECURSIVE load
/// state as `Loaded` only once all of that has loaded.
///
/// An OPTIONAL mod is deliberately absent from that tree. It used to be in it,
/// which made one unreadable file in one installed mod fail the whole
/// `GameAssets` collection - before anything could ask whether that mod was
/// even enabled, and with no way out but editing the cache by hand.
#[derive(TypePath, Clone, Debug)]
pub struct InstalledCatalog {
    /// One entry per installed mod, in catalog order.
    pub entries: Vec<CatalogEntry>,
}

impl VisitAssetDependencies for InstalledCatalog {
    fn visit_dependencies(&self, visit: &mut impl FnMut(UntypedAssetId)) {
        for entry in self
            .entries
            .iter()
            .filter_map(|entry| entry.bundle.as_ref())
        {
            visit(entry.id().untyped());
        }
    }
}

impl Asset for InstalledCatalog {}

/// Bevy [`AssetLoader`] for `mods.catalog.ron` files (a RON [`CatalogManifest`]).
///
/// Decodes the manifest, then for each MANDATORY installed mod issues a
/// `load_context.load::<BundleAsset>` (the paths are asset-root-relative) and
/// pairs the handle with its declaration into an [`InstalledCatalog`]. Mirrors
/// [`BundleAssetLoader`] one level up (a catalog of bundles instead of a bundle
/// of content).
///
/// Mandatory means `base`. An optional mod gets an entry with no handle: a
/// `load_context.load` here is a recursive dependency of the catalog whatever
/// [`VisitAssetDependencies`] says (the loader records it too), so the only way
/// to keep an optional mod out of the boot gate is not to load it here.
/// `nova_assets` picks those up and loads them through the asset server.
///
/// NAMING: same rule as bundles - the catalog MUST be named `<name>.catalog.ron`
/// (e.g. `mods.catalog.ron`), never a bare `catalog.ron`. bevy_asset_loader loads it
/// UNTYPED (as a `GameAssets` field), which resolves the loader by the file's full
/// extension - everything after the FIRST dot. A single-dot name yields the bare
/// `ron` extension (no loader, fails in-game); `mods.catalog.ron` yields
/// `catalog.ron` and matches.
#[derive(Default, TypePath)]
pub struct CatalogLoader;

impl AssetLoader for CatalogLoader {
    type Asset = InstalledCatalog;
    type Settings = ();
    type Error = ModdingLoaderError;

    async fn load(
        &self,
        reader: &mut dyn Reader,
        _settings: &Self::Settings,
        load_context: &mut LoadContext<'_>,
    ) -> Result<Self::Asset, Self::Error> {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).await?;
        let manifest: CatalogManifest = ron::de::from_bytes(&bytes)?;

        // Bundle paths are asset-root-relative (the catalog lives at the
        // root), so they load as-is - no dir resolution, unlike a bundle's own
        // content paths.
        let entries = manifest
            .mods
            .into_iter()
            .map(|decl| {
                let bundle = decl.base.then(|| {
                    load_context.load::<BundleAsset>(AssetPath::from(decl.bundle.clone()))
                });
                CatalogEntry { decl, bundle }
            })
            .collect();

        Ok(InstalledCatalog { entries })
    }

    fn extensions(&self) -> &[&str] {
        &["catalog.ron"]
    }
}

/// Registers the modding asset types and their loaders (legacy RON and `.nova`).
pub struct NovaModdingPlugin;

impl Plugin for NovaModdingPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<ContentAsset>()
            .init_asset_loader::<ContentAssetLoader>()
            .init_asset::<NovaFileAsset>()
            .init_asset_loader::<NovaAssetLoader>()
            .init_asset::<BundleAsset>()
            .init_asset_loader::<BundleAssetLoader>()
            .init_asset::<InstalledCatalog>()
            .init_asset_loader::<CatalogLoader>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `*.content.ron` body decodes each item by its kind flag, in file
    /// order.
    #[test]
    fn a_ron_asset_file_decodes_each_item_by_its_kind() {
        let ron = r#"[
            SectionPresentation((
                id: "demo/hull",
                kind: Hull((render_mesh: Some("gltf/hull-01.glb#Scene0"))),
            )),
            Campaign((
                id: "demo_campaign",
                name: "Demo Campaign",
                scenarios: ["demo/demo", "demo/two"],
            )),
        ]"#;

        let items = parse_content(ron.as_bytes()).expect("asset RON decodes");

        assert!(matches!(
            &items[..],
            [RonAssetType::SectionPresentation(hull), RonAssetType::Campaign(campaign)]
                if hull.id == "demo/hull" && campaign.scenarios == ["demo/demo", "demo/two"]
        ));
    }

    /// What [`serialize_content`] writes is what [`parse_content`] reads, and
    /// it writes the same bytes twice. The editor saves through this pair, so a
    /// file it cannot read back is a lost document and a file that differs from
    /// itself is a save that diffs on every write.
    #[test]
    fn a_written_content_file_reads_back_and_writes_the_same_twice() {
        let written = parse_content(
            br#"[Campaign((id: "demo_campaign", name: "Demo", scenarios: ["demo/demo"]))]"#,
        )
        .expect("campaign RON");

        let body = serialize_content(&written).expect("serialize");
        let read = parse_content(body.as_bytes()).expect("parse back");

        assert_eq!(read.len(), 1);
        match &read[0] {
            RonAssetType::Campaign(campaign) => assert_eq!(campaign.id, "demo_campaign"),
            other => panic!("expected a Campaign, got {other:?}"),
        }
        assert_eq!(serialize_content(&read).expect("re-serialize"), body);
        assert!(body.ends_with('\n'), "content files end in a newline");
    }

    /// A mod declares gameplay in `.nova`; a RON content file that still
    /// holds a scenario is refused where it stands, with the migrate command.
    #[test]
    fn a_ron_content_file_with_gameplay_is_refused_and_names_migrate() {
        let ron = r#"[
            Campaign((id: "demo_campaign", name: "Demo", scenarios: ["demo"])),
            Scenario((
                id: "demo",
                name: "Demo",
                description: "a tiny scenario",
                cubemap: "scenarios/space.cube.png",
                world: Void((interface: [Map])),
                events: [],
            )),
        ]"#;

        let fault = parse_content(ron.as_bytes()).expect_err("gameplay RON is refused");

        let message = fault.to_string();
        assert!(
            matches!(
                fault,
                ModdingLoaderError::NotRonAsset { ref found, ref at }
                    if found == "Scenario" && at == "3:13"
            ),
            "{message}"
        );
        assert!(message.contains("content migrate"), "{message}");
    }

    #[test]
    fn a_ron_consumable_is_refused_without_a_migration_suggestion() {
        let source = br#"[
  Consumable((item: "kit", effect: Repair(health: 80.0, duration_secs: 10.0))),
]"#;
        let error = parse_content(source).unwrap_err().to_string();
        assert!(error.starts_with("2:3: legacy RON `Consumable`"), "{error}");
        assert!(error.contains("not supported or migrated"), "{error}");
        assert!(!error.contains("content migrate"), "{error}");
    }

    #[test]
    fn parse_nova_bytes_and_serialize_nova_file_round_trip_deterministically() {
        let source = r#"mod "base"

item base/iron_ore {
  name = "Iron Ore"
  description = "Unrefined ferric asteroid rock."
  category = material
  mass_g = 500
  target_price_cr = 18
}
"#;
        let parsed = parse_nova_bytes(source.as_bytes()).expect("valid .nova parses");
        assert_eq!(
            parsed
                .mod_header
                .as_ref()
                .map(|header| header.name.as_str()),
            Some("base")
        );
        assert_eq!(parsed.decls.len(), 1);

        let formatted = serialize_nova_file(&parsed);
        let reparsed = parse_nova_bytes(formatted.as_bytes()).expect("formatted .nova reparses");
        assert_eq!(
            serialize_nova_file(&reparsed),
            formatted,
            "canonical formatting must be idempotent"
        );
    }

    #[test]
    fn parse_nova_bytes_reports_utf8_and_syntax_errors() {
        let utf8_err =
            parse_nova_bytes(&[0xff, 0xfe]).expect_err("invalid UTF-8 bytes must be rejected");
        assert!(
            matches!(utf8_err, ModdingLoaderError::Utf8(_)),
            "expected Utf8 error, got {utf8_err:?}"
        );
        assert!(
            utf8_err.to_string().contains("UTF-8"),
            "display message should mention UTF-8: {utf8_err}"
        );

        let syntax_err = parse_nova_bytes(b"item base/broken { name = ")
            .expect_err("truncated .nova syntax must be rejected");
        assert!(
            matches!(syntax_err, ModdingLoaderError::Nova(_)),
            "expected Nova parse error, got {syntax_err:?}"
        );
        assert!(
            syntax_err.to_string().contains("parse .nova file"),
            "display message should identify .nova parse failure: {syntax_err}"
        );
    }
}
