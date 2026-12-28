//! The installed mod file formats of Nova Protocol and their loaders.
//!
//! - `*.nova` -> [`NovaFileAsset`]: a mod's gameplay, parsed by `nova_lang`.
//! - `*.content.nova` -> [`ContentAsset`]: presentation, styles, campaigns,
//!   lessons, UI themes, and music declarations.
//! - `*.bundle.nova` -> [`BundleAsset`]: a manifest and the loaded content it lists.
//! - `*.catalog.nova` -> [`InstalledCatalog`]: the game's installed mod list.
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
    is_nova_content_path, is_presentation_path, BundleManifest, CatalogManifest, ManifestError,
    ModEntry, ModMeta, RockDesignIds, BASE_MOD_ID,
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
        is_nova_content_path, parse_content, parse_manifest, parse_nova_bytes, serialize_content,
        serialize_manifest, serialize_nova_file, BundleAsset, BundleAssetLoader, BundleManifest,
        CatalogEntry, CatalogLoader, CatalogManifest, ContentAsset, ContentAssetLoader,
        ContentDeclarationType, InstalledCatalog, ModEntry, ModMeta, ModdingLoaderError,
        NovaAssetLoader, NovaFileAsset, NovaModdingPlugin, RockDesignIds, BASE_MOD_ID,
    };
}

/// One presentation or catalog declaration in a `*.content.nova` file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ContentDeclarationType {
    /// Art, sounds, effects and turret rig for a `.nova` section.
    SectionPresentation(Box<SectionPresentation>),
    /// Texture and destruction sound for a `.nova` asteroid.
    AsteroidPresentation(AsteroidPresentation),
    /// Voice and hull alarm for a `.nova` ship.
    ShipPresentation(Box<ShipPresentation>),
    /// Voice and hull alarm for a `.nova` station.
    StationPresentation(Box<ShipPresentation>),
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

impl ContentDeclarationType {
    /// The kind label used in authoring diagnostics and catalog keys.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SectionPresentation(_) => "section presentation",
            Self::AsteroidPresentation(_) => "asteroid presentation",
            Self::ShipPresentation(_) => "ship presentation",
            Self::StationPresentation(_) => "station presentation",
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
            Self::ShipPresentation(asset) | Self::StationPresentation(asset) => &asset.id,
            Self::Campaign(asset) => &asset.id,
            Self::Style(asset) => &asset.id,
            Self::Lesson(asset) => &asset.id,
            Self::UiTheme(asset) => &asset.id,
            Self::MusicTrack(asset) => asset.id.as_str(),
        }
    }

    /// A style declaration the `.nova` compiler can resolve from a presentation file.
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

/// The content of one `*.content.nova` file: a thin [`Asset`] wrapper around a
/// `Vec` of [`ContentDeclarationType`] items.
///
/// [`Asset`] is implemented by hand rather than derived: the derive would try to
/// walk the wrapped configs for `Handle` dependencies, but asset references are
/// [`AssetRef`](nova_gameplay::prelude::AssetRef) paths that resolve lazily at
/// spawn, so this asset declares no dependencies of its own.
#[derive(TypePath, Clone, Debug)]
pub struct ContentAsset(pub Vec<ContentDeclarationType>);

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
    /// One handle per `*.content.nova` file the manifest listed, in manifest order.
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

/// Errors produced while loading a modding asset (`*.content.nova`,
/// `*.bundle.nova`, `*.catalog.nova`, `*.nova`).
#[derive(Debug)]
pub enum ModdingLoaderError {
    /// The file could not be read.
    Io(std::io::Error),
    /// A `.nova` file was not valid UTF-8.
    Utf8(std::string::FromUtf8Error),
    /// A `.nova` file failed to lex or parse.
    Nova(nova_lang::parser::ParseError),
    /// A bundle or catalog failed its .nova grammar or schema.
    Manifest(ManifestError),
    /// A bundle manifest lists a content path that resolves outside the
    /// bundle's asset source, such as `../../x.content.nova` in a mod.
    EscapingContentPath(String),
    /// A bundle lists a path that does not name a .nova content file.
    InvalidContentPath(String),
}

impl std::fmt::Display for ModdingLoaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModdingLoaderError::Io(err) => write!(f, "failed to read modding file: {err}"),
            ModdingLoaderError::Utf8(err) => {
                write!(f, "failed to decode .nova file as UTF-8: {err}")
            }
            ModdingLoaderError::Nova(err) => write!(f, "failed to parse .nova file: {err}"),
            ModdingLoaderError::Manifest(err) => write!(f, "failed to parse .nova manifest: {err}"),
            ModdingLoaderError::EscapingContentPath(path) => {
                write!(f, "bundle content path '{path}' leaves its asset source")
            }
            ModdingLoaderError::InvalidContentPath(path) => {
                write!(
                    f,
                    "bundle content path '{path}' must name a .nova content file"
                )
            }
        }
    }
}

impl std::error::Error for ModdingLoaderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ModdingLoaderError::Io(err) => Some(err),
            ModdingLoaderError::Utf8(err) => Some(err),
            ModdingLoaderError::Nova(err) => Some(err),
            ModdingLoaderError::Manifest(err) => Some(err),
            ModdingLoaderError::EscapingContentPath(_)
            | ModdingLoaderError::InvalidContentPath(_) => None,
        }
    }
}

impl From<std::io::Error> for ModdingLoaderError {
    fn from(err: std::io::Error) -> Self {
        ModdingLoaderError::Io(err)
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

/// Write presentation declarations in canonical .nova syntax.
pub fn serialize_content(
    content: &[ContentDeclarationType],
) -> Result<String, nova_lang::value::ValueError> {
    use nova_lang::{
        format::format_record_document,
        value::{to_variant_call, Surface, ValueError},
    };
    let mut source = String::new();
    for declaration in content {
        let call = to_variant_call(declaration, &Surface::SERDE)?;
        let fields = call
            .args
            .into_iter()
            .map(|arg| {
                arg.name
                    .map(|name| (name, arg.value))
                    .ok_or_else(|| ValueError(format!("`{}` requires a record body", call.name)))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !source.is_empty() {
            source.push('\n');
        }
        source.push_str(&format_record_document(&call.name, fields));
    }
    Ok(source)
}

/// Read presentation declarations from a .nova file.
pub fn parse_content(bytes: &[u8]) -> Result<Vec<ContentDeclarationType>, ModdingLoaderError> {
    use nova_lang::{
        ast::{CallArg, CallArgValue, CallExpr},
        parser::{parse_record_documents, ParseError},
        value::{from_value, Surface},
    };
    let source = String::from_utf8(bytes.to_vec())?;
    parse_record_documents(&source)?
        .into_iter()
        .map(|(name, span, body)| {
            let CallArgValue::Record(fields) = body else {
                unreachable!("presentation declarations have record bodies");
            };
            let call = CallArgValue::Call(CallExpr {
                name,
                span,
                args: fields
                    .into_iter()
                    .map(|(name, value)| CallArg {
                        name: Some(name),
                        value,
                    })
                    .collect(),
            });
            from_value(&call, &Surface::SERDE).map_err(|error| {
                ModdingLoaderError::Nova(ParseError {
                    span,
                    message: error.to_string(),
                })
            })
        })
        .collect()
}

/// One bundle manifest as a `*.bundle.nova` file body, in the same style.
pub fn serialize_manifest(
    manifest: &BundleManifest,
) -> Result<String, nova_lang::value::ValueError> {
    nova_mod_format::write_bundle(manifest)
}

/// Decode a `*.bundle.nova` file body, for callers that hold the bytes rather
/// than an asset path.
pub fn parse_manifest(bytes: &[u8]) -> Result<BundleManifest, ModdingLoaderError> {
    let source = String::from_utf8(bytes.to_vec())?;
    nova_mod_format::parse_bundle(&source).map_err(ModdingLoaderError::Manifest)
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

/// Bevy [`AssetLoader`] for `*.content.nova` files, a file of [`ContentDeclarationType`] declarations.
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
        &["content.nova"]
    }
}

/// Bevy [`AssetLoader`] for `*.bundle.nova` files (a [`BundleManifest`] record).
///
/// Decodes the manifest, then for each listed content path issues a
/// `load_context.load::<ContentAsset>` and collects the handles into a
/// [`BundleAsset`]. The manifest paths are resolved RELATIVE to the bundle
/// file's own directory (via [`AssetPath::resolve`] against the bundle path's
/// parent), so a bundle folder is self-contained and relocatable.
///
/// Use `<pack>.bundle.nova`. Bevy selects the manifest loader using the
/// full extension. A bare `bundle.nova` selects the gameplay loader.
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
        let manifest = parse_manifest(&bytes)?;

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
            } else if is_presentation_path(rel) {
                content.push(load_context.load::<ContentAsset>(resolved));
            } else {
                return Err(ModdingLoaderError::InvalidContentPath(rel.clone()));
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
        &["bundle.nova"]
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

/// Bevy [`AssetLoader`] for `mods.catalog.nova` files (a [`CatalogManifest`] record).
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
/// Use `<name>.catalog.nova` so Bevy selects the catalog loader by its
/// full extension during the untyped collection load.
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
        let source = String::from_utf8(bytes)?;
        let manifest =
            nova_mod_format::parse_catalog(&source).map_err(ModdingLoaderError::Manifest)?;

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
        &["catalog.nova"]
    }
}

/// Registers the modding asset types and their loaders for .nova files.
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

    #[test]
    fn presentation_declarations_round_trip_in_file_order() {
        let source = br#"
section_presentation { id = "demo/hull", kind = hull(render_mesh = "self://hull.glb#Scene0") }
campaign { id = "demo_campaign", name = "Demo", scenarios = ["demo/one", "demo/two"] }
"#;
        let items = parse_content(source).expect("declarations parse");
        assert!(matches!(
            &items[..],
            [ContentDeclarationType::SectionPresentation(hull), ContentDeclarationType::Campaign(campaign)]
                if hull.id == "demo/hull" && campaign.scenarios == ["demo/one", "demo/two"]
        ));
        let body = serialize_content(&items).expect("serialize");
        let read = parse_content(body.as_bytes()).expect("parse back");
        assert_eq!(serialize_content(&read).expect("re-serialize"), body);
    }

    #[test]
    fn presentation_file_rejects_unknown_declarations_at_their_source() {
        let error = parse_content(b"scenario { id = \"demo/run\" }").unwrap_err();
        assert!(matches!(error, ModdingLoaderError::Nova(_)));
        assert!(error.to_string().contains("scenario"), "{error}");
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
