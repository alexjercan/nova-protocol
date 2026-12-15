//! RON scenario/mod format for Nova Protocol.
//!
//! This crate is the authoring surface of the modding language. It loads a
//! single uniform content format:
//! - `*.content.ron` -> [`ContentAsset`], a RON `Vec<`[`Content`]`>` where each
//!   item carries its KIND as a data flag (`Section((..))` / `Scenario((..))`).
//!
//! A [`Content`] item is one of:
//! - [`Content::Section`] - a [`SectionConfig`] prototype,
//! - [`Content::SectionPresentation`] / [`Content::AsteroidPresentation`] /
//!   [`Content::ShipPresentation`] - the RON look of a `.nova` section,
//!   asteroid, or ship or station,
//! - [`Content::Scenario`] - a [`ScenarioConfig`],
//! - [`Content::Campaign`] - a [`CampaignConfig`], the ordered scenario-id
//!   mapping the Scenarios picker groups and launches by,
//! - [`Content::Style`] - a [`ShipStyleConfig`], the look a ship's derived skin
//!   wears: materials per surface role plus the decoration it scatters,
//! - [`Content::Palette`] - a [`FactionPaletteConfig`], one civilization's hull
//!   colours per role,
//! - [`Content::Ship`] - a [`ShipDesignPrototype`], a whole hull a scenario spawns by id,
//! - [`Content::Lesson`] - a [`Lesson`], one screen of the training handbook,
//! - [`Content::UiTheme`] - a [`UiThemeConfig`], one look the whole UI paints in,
//! - [`Content::Item`] - an [`ItemDesign`], a thing a ship carries and trades,
//! - [`Content::Station`] - a [`StationDesignPrototype`], a parked hull a scenario spawns by id,
//! - [`Content::StartRole`] - a [`StartRole`], one New Game start: a hull and a kit,
//! - [`Content::Cargo`] - a named table of starting items and credits,
//! - [`Content::ResearchNode`] - a [`ResearchNodeDesign`], one node of the station research tree.
//!
//! The kind lives IN the RON structure (an externally-tagged enum), so ONE
//! loader reads any content file and a downstream router (`nova_assets`'s
//! `register_bundles`) dispatches each item into its id-keyed registry
//! (`GameSections` / `GameScenarios` / `GameCampaigns`). A single file may mix
//! kinds.
//!
//! The config trees are `serde` under nova_scenario's / nova_gameplay's `serde`
//! features (which this crate enables), so the loader is a pure RON decode.
//!
//! Asset references inside the configs (section render meshes, particle effects,
//! the skybox cubemap, asteroid textures) are authored as paths and stay as paths
//! in the loaded config - each is an
//! [`AssetRef`](nova_gameplay::prelude::AssetRef) that resolves to a live `Handle`
//! lazily at spawn time through the `AssetServer`. So the loader does not touch the
//! `AssetServer`/`LoadContext`; it just deserializes.
//!
//! Downstream (`nova_assets`) drives the actual load of `assets/**/*.content.ron`
//! and routes each item into `GameScenarios` / `GameSections`.
#![warn(missing_docs)]

use bevy::{
    asset::{
        io::Reader, Asset, AssetLoader, AssetPath, LoadContext, UntypedAssetId,
        VisitAssetDependencies,
    },
    prelude::*,
    reflect::TypePath,
};
use nova_gameplay::prelude::{
    CargoDesign, ConsumableDesign, EncounterDesign, ItemDesign, JobDesign, RecipeDesign,
    ResearchNodeDesign,
};
// The pure serde format types live in the engine-free `nova_mod_format`
// crate so the portal generator builds without bevy; re-exported here so game
// code keeps importing them from nova_modding.
pub use nova_mod_format::{
    is_nova_content_path, BundleManifest, CatalogManifest, ModEntry, ModMeta, RockDesignIds,
    BASE_MOD_ID,
};
use nova_scenario::prelude::{
    AsteroidPresentation, CampaignConfig, MusicTrackDesign, ScenarioConfig, ShipDesignPrototype,
    ShipPresentation, StartRole, StationDesignPrototype,
};
use nova_ship::prelude::{
    FactionPaletteConfig, SectionConfig, SectionPresentation, ShipStyleConfig,
};
use nova_training::prelude::Lesson;
use nova_ui::theme::UiThemeConfig;
use serde::{Deserialize, Serialize};

/// Glob-import surface: `use nova_modding::prelude::*` brings the content/bundle
/// asset types, their loaders, and [`NovaModdingPlugin`] into scope.
pub mod prelude {
    pub use super::{
        is_nova_content_path, parse_content, parse_manifest, parse_nova_bytes, pretty_config,
        serialize_content, serialize_manifest, serialize_nova_file, BundleAsset, BundleAssetLoader,
        BundleManifest, CatalogEntry, CatalogLoader, CatalogManifest, Content, ContentAsset,
        ContentAssetLoader, InstalledCatalog, ModEntry, ModMeta, ModdingLoaderError,
        NovaAssetLoader, NovaFileAsset, NovaModdingPlugin, RockDesignIds, BASE_MOD_ID,
    };
}

/// A single piece of authored content, with its KIND as a data flag.
///
/// A content file is a RON `Vec<Content>`; this externally-tagged enum makes the
/// kind explicit in the data (`Section((..))` / `Scenario((..))`) so one loader
/// reads any file and a router dispatches each item into its registry. Adding a
/// kind is one variant here plus one router arm downstream - no new loader or
/// asset type.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Content {
    /// A section-prototype ([`SectionConfig`]) the ships reference by id -
    /// registers into `GameSections`. Boxed so the enum is not sized by its
    /// largest payload (`Box<T>` serializes exactly like `T`, so the RON
    /// wire shape is unchanged - the content parity tests pin that).
    Section(Box<SectionConfig>),
    /// A [`SectionPresentation`]: the meshes, sounds, effects and turret rig
    /// of one `.nova` section, keyed by the section id. `.nova` authors only
    /// the gameplay; the load composes the two into the section config.
    ///
    /// Every `.nova` section needs one. A presentation for an id no `.nova`
    /// section declares, two in one mod, one in a namespace its mod does not
    /// depend on, and two unrelated mods that dress one id fail at lint and
    /// at load. Boxed for the same reason [`Content::Section`] is.
    SectionPresentation(Box<SectionPresentation>),
    /// An [`AsteroidPresentation`]: the texture and destruction sound of one
    /// `.nova` asteroid, keyed by the asteroid id. Every `.nova` asteroid needs
    /// one; it resolves and fails like a [`Content::SectionPresentation`].
    AsteroidPresentation(AsteroidPresentation),
    /// A [`ShipPresentation`]: the cockpit voice and hull-alarm threshold of
    /// one `.nova` ship or station, keyed by its id. Every `.nova` ship and
    /// station needs one; it resolves and fails like a
    /// [`Content::SectionPresentation`]. Boxed for the same reason
    /// [`Content::Section`] is.
    ShipPresentation(Box<ShipPresentation>),
    /// A [`ScenarioConfig`] - registers into `GameScenarios` keyed by its id.
    Scenario(ScenarioConfig),
    /// A [`CampaignConfig`] - registers into `GameCampaigns` keyed by its id.
    /// Carries the campaign's ordered member scenario ids so the picker can
    /// group and launch them as a unit. Every member is a player-launchable
    /// chapter; naming a menu backdrop is a content-lint Error.
    Campaign(CampaignConfig),
    /// A [`ShipStyleConfig`] - registers into `GameStyles` keyed by its id. A
    /// ship names one and its derived skin wears it, so a mod can ship a look
    /// and a scenario can put it on the enemies without any code changing.
    Style(ShipStyleConfig),
    /// A [`FactionPaletteConfig`] - registers into `GameStyles` keyed by its
    /// id. One civilization's hull colours per role;
    /// the world generator deals one to each civilization.
    ///
    /// A mod adds a palette by declaring a new id and recolours a base one by
    /// declaring its id. A hue in the greeble key magenta band, a greeble
    /// density out of range and an unknown accent piece fail at lint and drop
    /// the palette at load.
    Palette(FactionPaletteConfig),
    /// A [`ShipDesignPrototype`] - registers into `GameShipDesigns` keyed by its id. A whole
    /// hull (its section list, its skin and style, its collapse threshold),
    /// authored once and spawned by id, so a scenario names a corvette instead
    /// of carrying a copy of one.
    Ship(ShipDesignPrototype),
    /// A [`Lesson`] - registers into `TrainingCatalog` keyed by its id. One
    /// screen of the training handbook: a demonstration, a few lines, the
    /// actions it is about and, when there is something to fly, the focused
    /// range its Practice action hands off to.
    ///
    /// One item per lesson, in an ordinary content file, because a lesson is
    /// content like everything else here: a mod adds a lesson to a category by
    /// declaring a new id and re-teaches a base one by declaring that id. The
    /// id denotes a learning OUTCOME - persisted progress names it - so an
    /// overlay may change the presentation and must keep the meaning.
    Lesson(Lesson),
    /// A [`UiThemeConfig`] - registers into `GameUiThemes` keyed by its id. One
    /// complete look for the whole UI: the palette, the metrics and the paint
    /// for every widget role.
    ///
    /// A mod restyles a shipped look by declaring its id and adds a look by
    /// declaring a new one. The player's choice is persisted as that id, so an
    /// id is a promise: renaming one drops every player who had it back to
    /// `base/phosphor`.
    ///
    /// Boxed for the same reason [`Content::Section`] is: a whole theme is
    /// ~8 KB of palette, metrics and per-role paint, and an unboxed variant
    /// would size every `Content` in every content file by it. `Box<T>`
    /// serializes exactly like `T`, so the RON wire shape is unchanged.
    UiTheme(Box<UiThemeConfig>),
    /// An [`ItemDesign`] - registers into `GameItems` keyed by its id. What a
    /// ship can carry, trade and drop: its name, category, mass and prices.
    ///
    /// A mod adds an item by declaring a new id. Only a mod that depends on
    /// the item's owner may declare its id again, and then replaces the whole
    /// item; two packs that declare one id without that are both refused
    /// (`nova_assets::items`). Stock, cargo and saves name the id, so an id
    /// is a promise.
    Item(ItemDesign),
    /// A [`StationDesignPrototype`] - registers into `GameStationDesigns` keyed by its
    /// id. A parked hull with a docking port, what it offers, what it holds
    /// and what it pays with, authored once and spawned by id through a
    /// `Station` scenario object.
    ///
    /// A mod adds a station by declaring a new id and rebuilds a base one by
    /// declaring its id. A spawn naming an id no bundle declares fails at
    /// lint and at load.
    Station(StationDesignPrototype),
    /// A [`StartRole`] - registers into `GameStartRoles` keyed by its id. One
    /// New Game start: the catalog hull the player flies and the kit of
    /// credits and items it starts with.
    ///
    /// A mod adds a role by declaring a new id and replaces a base one by
    /// declaring its id. A hull no visible ship design carries, an unknown
    /// kit item and a kit heavier than the hull's hold fail at lint and at
    /// load.
    StartRole(StartRole),
    /// A station board job or charter milestone.
    Job(JobDesign),
    /// A named table of starting items and credits.
    Cargo(CargoDesign),
    /// A repair rule keyed by section pattern.
    HullRepair(nova_lang::ast::HullRepairDecl),
    /// A [`RecipeDesign`] - registers into `GameRecipes` keyed by its id.
    /// What one craft batch takes from the hold, what it makes, how long it
    /// runs and where: on the ship, or docked at a living station
    /// for a fee.
    ///
    /// A mod adds a recipe by declaring a new id and replaces a base one by
    /// declaring its id, like an item. An unknown item, a bad count
    /// or duration, a batch that pays or an output heavier than its inputs
    /// fail at lint and refuse the mod that owns the recipe at load. The
    /// rules judge the merged item catalog, so a mod that replaces an item
    /// until a recipe of another pack pays is the mod refused.
    Recipe(RecipeDesign),
    /// A [`ConsumableDesign`] - registers into `GameConsumables` keyed by its
    /// item id. Makes an item usable from the Inventory pane: one use takes
    /// one item and starts a repair over time.
    ///
    /// A mod makes any item usable by declaring a consumable for it, and
    /// replaces a base one by declaring the same item, like a recipe. An
    /// unknown item, an item engine code spends, a bad number and a second
    /// consumable of one item in a pack fail at lint and refuse the owning
    /// mod at load.
    Consumable(ConsumableDesign),
    /// A [`ResearchNodeDesign`] - registers into `GameResearchTree` keyed by
    /// its id, in merge order. One node of the station research tree: what
    /// it needs, what a unit costs and what it opens.
    ///
    /// A mod adds a node by declaring a new id and replaces a base one by
    /// declaring its id, restating the whole node; only a mod that depends
    /// on the node's owner may declare its id again, and two packs that
    /// declare one id without that are both refused, like an item. Lint
    /// judges the merged tree; a fault refuses the pack that last set the
    /// nodes, section or recipe it names. Saves and authored stations name
    /// the id, so an id is a promise.
    ResearchNode(ResearchNodeDesign),
    /// An [`EncounterDesign`] - registers into `GameEncounters` keyed by its
    /// id. One thing the open world may put ahead of the player on a long
    /// flight: a hull that hails with a job, an ambush or a derelict, with
    /// the weight it is drawn by and the player it may fire for.
    ///
    /// A mod adds an encounter by declaring a new id and replaces a base one
    /// by declaring its id, like a recipe. A weight of zero, a hail line
    /// that is empty, longer than one line or too long, and a second
    /// encounter of one id in a pack fail at lint and refuse the owning mod
    /// at load. A catalog with no encounter is valid: none fires.
    Encounter(EncounterDesign),
    /// A [`MusicTrackDesign`] - registers into `GameMusicTracks` keyed by
    /// its id. One song, the situations whose playlists it joins, and the
    /// licence record it ships under.
    ///
    /// A mod adds a song to a playlist by declaring a new id and replaces a
    /// base one by declaring its id. A file that is not `.ogg`, an empty or
    /// unsourced credit, a situation with no playlist, and a second track of
    /// one id in a pack fail at lint and refuse the owning mod at load.
    MusicTrack(MusicTrackDesign),
}

impl Content {
    /// What kind of item this is, as the word the authoring messages use.
    ///
    /// Paired with [`id`](Content::id) it replaces the per-kind match every
    /// caller used to write out - the merge's duplicate check, its overlay
    /// router and the resource-ref gate each had their own copy, and a new
    /// content kind had to be added to all of them or be silently exempt.
    pub fn kind(&self) -> &'static str {
        match self {
            Content::Section(_) => "section",
            Content::SectionPresentation(_) => "section presentation",
            Content::AsteroidPresentation(_) => "asteroid presentation",
            Content::ShipPresentation(_) => "ship presentation",
            Content::Scenario(_) => "scenario",
            Content::Campaign(_) => "campaign",
            Content::Style(_) => "style",
            Content::Palette(_) => "palette",
            Content::Ship(_) => "ship",
            Content::Lesson(_) => "lesson",
            Content::UiTheme(_) => "ui theme",
            Content::Item(_) => "item",
            Content::Station(_) => "station",
            Content::StartRole(_) => "start role",
            Content::Job(_) => "job",
            Content::Cargo(_) => "cargo",
            Content::HullRepair(_) => "hull repair",
            Content::Recipe(_) => "recipe",
            Content::Consumable(_) => "consumable",
            Content::ResearchNode(_) => "research node",
            Content::Encounter(_) => "encounter",
            Content::MusicTrack(_) => "music track",
        }
    }

    /// The item's own id - the overlay key, and what a duplicate is a duplicate
    /// OF.
    pub fn id(&self) -> &str {
        match self {
            Content::Section(cfg) => &cfg.base.id,
            Content::SectionPresentation(presentation) => &presentation.id,
            Content::AsteroidPresentation(presentation) => &presentation.id,
            Content::ShipPresentation(presentation) => &presentation.id,
            Content::Scenario(cfg) => &cfg.id,
            Content::Campaign(cfg) => &cfg.id,
            Content::Style(cfg) => &cfg.id,
            Content::Palette(cfg) => cfg.id.as_str(),
            Content::Ship(cfg) => cfg.id.as_str(),
            Content::Lesson(lesson) => &lesson.id,
            Content::UiTheme(cfg) => &cfg.id,
            Content::Item(design) => design.id.as_str(),
            Content::Station(design) => design.id.as_str(),
            Content::StartRole(role) => role.id.as_str(),
            Content::Job(job) => job.id.as_str(),
            Content::Cargo(table) => table.id.as_str(),
            Content::HullRepair(rule) => match &rule.target {
                nova_lang::ast::IdPattern::Exact(id) => id.as_str(),
                nova_lang::ast::IdPattern::Namespace(id) => id,
                nova_lang::ast::IdPattern::Any => "*",
            },
            Content::Recipe(recipe) => recipe.id.as_str(),
            Content::Consumable(consumable) => consumable.item.as_str(),
            Content::ResearchNode(node) => node.id.as_str(),
            Content::Encounter(encounter) => encounter.id.as_str(),
            Content::MusicTrack(track) => track.id.as_str(),
        }
    }

    /// Whether this item is gameplay, which a mod declares in `.nova` (D5).
    /// [`parse_content`] refuses it in a RON file; `content migrate` moves it.
    pub fn is_gameplay(&self) -> bool {
        match self {
            Content::Item(_)
            | Content::Recipe(_)
            | Content::ResearchNode(_)
            | Content::HullRepair(_)
            | Content::Palette(_)
            | Content::Job(_)
            | Content::StartRole(_)
            | Content::Encounter(_)
            | Content::Scenario(_)
            | Content::Consumable(_)
            | Content::Section(_)
            | Content::Ship(_)
            | Content::Station(_)
            | Content::Cargo(_) => true,
            Content::Style(_)
            | Content::SectionPresentation(_)
            | Content::AsteroidPresentation(_)
            | Content::ShipPresentation(_)
            | Content::Campaign(_)
            | Content::Lesson(_)
            | Content::UiTheme(_)
            | Content::MusicTrack(_) => false,
        }
    }

    /// This item as a declaration a `.nova` override may target, or `None`
    /// for a kind `.nova` cannot declare.
    ///
    /// Lint and load both build the `.nova` compiler input through this, so
    /// they resolve the same override targets.
    pub fn external_declaration(&self) -> Option<nova_lang::compile::ExternalDeclaration> {
        use nova_lang::compile::DeclarationType;
        let kind = match self {
            Content::Section(_) => DeclarationType::Section,
            Content::Scenario(_) => DeclarationType::Scenario,
            Content::Style(_) => DeclarationType::Style,
            Content::Palette(_) => DeclarationType::FactionProfile,
            Content::Ship(_) => DeclarationType::Ship,
            Content::Item(_) => DeclarationType::Item,
            Content::Station(_) => DeclarationType::Station,
            Content::StartRole(_) => DeclarationType::StartRole,
            Content::Job(_) => DeclarationType::Job,
            Content::Cargo(_) => DeclarationType::Cargo,
            Content::Recipe(_) => DeclarationType::Recipe,
            Content::ResearchNode(_) => DeclarationType::Research,
            Content::Encounter(_) => DeclarationType::Encounter,
            Content::SectionPresentation(_)
            | Content::AsteroidPresentation(_)
            | Content::ShipPresentation(_)
            | Content::Campaign(_)
            | Content::Lesson(_)
            | Content::UiTheme(_)
            | Content::HullRepair(_)
            | Content::Consumable(_)
            | Content::MusicTrack(_) => return None,
        };
        Some(nova_lang::compile::ExternalDeclaration {
            kind,
            id: self.id().to_owned(),
        })
    }

    /// The scenario this item is, or `None` for any other kind.
    ///
    /// A content file is heterogeneous, so a caller that wants the scenario out
    /// of one otherwise writes a match over every kind to answer a question
    /// about one - and has to revisit it each time a kind is added.
    pub fn into_scenario(self) -> Option<ScenarioConfig> {
        match self {
            Content::Scenario(cfg) => Some(cfg),
            _ => None,
        }
    }
}

/// The content of one `*.content.ron` file: a thin [`Asset`] wrapper around a
/// `Vec` of [`Content`] items.
///
/// [`Asset`] is implemented by hand rather than derived: the derive would try to
/// walk the wrapped configs for `Handle` dependencies, but asset references are
/// [`AssetRef`](nova_gameplay::prelude::AssetRef) paths that resolve lazily at
/// spawn, so this asset declares no dependencies of its own.
#[derive(TypePath, Clone, Debug)]
pub struct ContentAsset(pub Vec<Content>);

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
    /// A RON content file declares gameplay, which only `.nova` declares.
    /// Holds the kind and id of the first such item.
    RonGameplay {
        /// [`Content::kind`] of the item.
        kind: &'static str,
        /// [`Content::id`] of the item.
        id: String,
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
            ModdingLoaderError::RonGameplay { kind, id } => write!(
                f,
                "RON {kind} '{id}' is gameplay, which a mod declares in .nova; \
                 run `content migrate --target <mod>` once"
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
            ModdingLoaderError::EscapingContentPath(_) | ModdingLoaderError::RonGameplay { .. } => {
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
pub fn serialize_content(content: &[Content]) -> Result<String, ron::Error> {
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
/// The bytes are not a RON `Vec<Content>`, or an item is gameplay
/// ([`Content::is_gameplay`]).
pub fn parse_content(bytes: &[u8]) -> Result<Vec<Content>, ModdingLoaderError> {
    let items: Vec<Content> = ron::de::from_bytes(bytes)?;
    if let Some(item) = items.iter().find(|item| item.is_gameplay()) {
        return Err(ModdingLoaderError::RonGameplay {
            kind: item.kind(),
            id: item.id().to_string(),
        });
    }
    Ok(items)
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

/// Bevy [`AssetLoader`] for `*.content.ron` files (a RON `Vec<`[`Content`]`>`).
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

    /// A `*.content.ron` body mixing a `Section((..))` and a `Scenario((..))`
    /// decodes into a `Vec<Content>` of length 2, with the kind flag driving
    /// which variant each item becomes. (The full nested-tree decode of each
    /// config is covered by nova_scenario's / nova_gameplay's own RON round-trip
    /// tests; here we only pin the loader's `Vec<Content>` decode path and the
    /// externally-tagged `Section`/`Scenario` mapping.)
    #[test]
    fn mixed_content_ron_decodes() {
        let ron = r#"[
            Section((
                base: (
                    id: "basic_hull_section",
                    name: "Basic Hull",
                    description: "a hull",
                    health: 100.0,
                    density: 1.0,

                ),
                kind: Hull((
                    render_mesh: Some("gltf/hull-01.glb#Scene0"),
                )),
            )),
            Scenario((
                id: "demo",
                name: "Demo",
                description: "a tiny scenario",
                cubemap: "scenarios/space.cube.png",
                world: Void((interface: [Map, Hull, Inventory])),
                events: [],
            )),
            Campaign((
                id: "demo_campaign",
                name: "Demo Campaign",
                scenarios: ["demo", "demo_two"],
            )),
        ]"#;

        let items: Vec<Content> =
            ron::de::from_bytes(ron.as_bytes()).expect("content RON should decode");
        assert_eq!(items.len(), 3);
        match &items[0] {
            Content::Section(section) => assert_eq!(section.base.id, "basic_hull_section"),
            other => panic!("expected a Section, got {other:?}"),
        }
        match &items[1] {
            Content::Scenario(scenario) => {
                assert_eq!(scenario.id, "demo");
                assert!(scenario.events.is_empty());
                assert_eq!(scenario.cubemap.path(), Some("scenarios/space.cube.png"));
            }
            other => panic!("expected a Scenario, got {other:?}"),
        }
        match &items[2] {
            Content::Campaign(campaign) => {
                assert_eq!(campaign.id, "demo_campaign");
                assert_eq!(campaign.name, "Demo Campaign");
                assert_eq!(campaign.scenarios, vec!["demo", "demo_two"]);
            }
            other => panic!("expected a Campaign, got {other:?}"),
        }
    }

    /// What [`serialize_content`] writes is what [`parse_content`] reads, and
    /// it writes the same bytes twice. The editor saves through this pair, so a
    /// file it cannot read back is a lost document and a file that differs from
    /// itself is a save that diffs on every write.
    #[test]
    fn a_written_content_file_reads_back_and_writes_the_same_twice() {
        let written: Vec<Content> = ron::de::from_str(
            r#"[Campaign((id: "demo_campaign", name: "Demo", scenarios: ["demo/demo"]))]"#,
        )
        .expect("campaign RON");

        let body = serialize_content(&written).expect("serialize");
        let read = parse_content(body.as_bytes()).expect("parse back");

        assert_eq!(read.len(), 1);
        match &read[0] {
            Content::Campaign(campaign) => assert_eq!(campaign.id, "demo_campaign"),
            other => panic!("expected a Campaign, got {other:?}"),
        }
        assert_eq!(serialize_content(&read).expect("re-serialize"), body);
        assert!(body.ends_with('\n'), "content files end in a newline");
    }

    /// A mod declares gameplay in `.nova`; a RON content file that still
    /// holds a scenario is refused with the id and the migrate command.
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
        assert!(matches!(
            fault,
            ModdingLoaderError::RonGameplay { kind: "scenario", ref id } if id == "demo"
        ));
        assert!(message.contains("content migrate"), "{message}");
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
