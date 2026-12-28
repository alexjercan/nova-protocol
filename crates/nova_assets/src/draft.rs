//! Editable asset drafts for the editor and authoring tools. Not a file format.

/// Draft types shared by the editor and offline authoring tools.
pub mod prelude {
    pub use super::{AssetDraft, PaletteDraft, RoleCargoPools};
}

use nova_gameplay::prelude::{
    CargoDesign, CargoDesignId, EncounterDesign, ItemDesign, JobDesign, RecipeDesign,
    ResearchNodeDesign,
};
use nova_modding::prelude::ContentDeclarationType;
use nova_scenario::prelude::{
    AsteroidPresentation, CampaignConfig, MusicTrackDesign, ScenarioConfig, ShipDesignPrototype,
    ShipPresentation, StartRole, StationDesignPrototype,
};
use nova_ship::prelude::{
    FactionPaletteConfig, SectionConfig, SectionPresentation, ShipStyleConfig,
};
use nova_training::prelude::Lesson;
use nova_ui::theme::UiThemeConfig;

/// An authoring draft with concrete values the editor can inspect and change.
/// Gameplay drafts lower to `.nova`; other assets lower to `ContentDeclarationType`.
#[derive(Clone, Debug)]
pub enum AssetDraft {
    /// A section-prototype ([`SectionConfig`]) the ships reference by id -
    /// registers into `GameSections`. Boxed so the enum is not sized by its
    /// largest payload.
    Section(Box<SectionConfig>),
    /// A [`SectionPresentation`]: the meshes, sounds, effects and turret rig
    /// of one `.nova` section, keyed by the section id. `.nova` authors only
    /// the gameplay; the load composes the two into the section config.
    ///
    /// Every `.nova` section needs one. A presentation for an id no `.nova`
    /// section declares, two in one mod, one in a namespace its mod does not
    /// depend on, and two unrelated mods that dress one id fail at lint and
    /// at load. Boxed for the same reason [`AssetDraft::Section`] is.
    SectionPresentation(Box<SectionPresentation>),
    /// An [`AsteroidPresentation`]: the texture and destruction sound of one
    /// `.nova` asteroid, keyed by the asteroid id. Every `.nova` asteroid needs
    /// one; it resolves and fails like a [`AssetDraft::SectionPresentation`].
    AsteroidPresentation(AsteroidPresentation),
    /// A [`ShipPresentation`]: the cockpit voice and hull-alarm threshold of
    /// one `.nova` ship or station, keyed by its id. Every `.nova` ship and
    /// station needs one; it resolves and fails like a
    /// [`AssetDraft::SectionPresentation`]. Boxed for the same reason
    /// [`AssetDraft::Section`] is.
    ShipPresentation(Box<ShipPresentation>),
    /// Cockpit voice and hull alarm for a station blueprint.
    StationPresentation(Box<ShipPresentation>),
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
    /// A [`PaletteDraft`]: a [`FactionPaletteConfig`], which registers into
    /// `GameStyles` keyed by its id, and the cargo pools of its profile's
    /// roles. One civilization's hull colours per role;
    /// the world generator deals one to each civilization.
    ///
    /// A mod adds a palette by declaring a new id and recolours a base one by
    /// declaring its id. A hue in the greeble key magenta band, a greeble
    /// density out of range and an unknown accent piece fail at lint and drop
    /// the palette at load.
    Palette(PaletteDraft),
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
    /// Boxed for the same reason [`AssetDraft::Section`] is: a whole theme is
    /// ~8 KB of palette, metrics and per-role paint, and an unboxed variant
    /// would size every `AssetDraft` in every content file by it. `Box<T>`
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

/// A `faction_profile` the editor edits as a palette: the [`FactionPaletteConfig`]
/// its form shows, and the cargo pools of its roles. No editor control writes
/// `cargo`; lift, copy, rename and lower carry it unchanged, so a saved
/// profile keeps the tables its generated hulls roll from.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaletteDraft {
    /// The colours, name and role styles.
    pub palette: FactionPaletteConfig,
    /// The cargo table ids each generated role rolls from.
    pub cargo: RoleCargoPools,
}

/// The cargo table ids of each generated role of a `faction_profile`. The
/// world generator rolls one table of a role's pool per hull; an empty pool
/// gives that role's hulls no stock and no credits.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleCargoPools {
    /// Civilian hulls.
    pub civilian: Vec<CargoDesignId>,
    /// Industrial hulls.
    pub industrial: Vec<CargoDesignId>,
    /// Scavenger hulls.
    pub scavenger: Vec<CargoDesignId>,
    /// Armored hulls.
    pub armored: Vec<CargoDesignId>,
    /// Generated stations, of every archetype.
    pub station: Vec<CargoDesignId>,
}

impl AssetDraft {
    /// What kind of item this is, as the word the authoring messages use.
    ///
    /// Paired with [`id`](AssetDraft::id) it replaces the per-kind match every
    /// caller used to write out - the merge's duplicate check, its overlay
    /// router and the resource-ref gate each had their own copy, and a new
    /// content kind had to be added to all of them or be silently exempt.
    pub fn kind(&self) -> &'static str {
        match self {
            AssetDraft::Section(_) => "section",
            AssetDraft::SectionPresentation(_) => "section presentation",
            AssetDraft::AsteroidPresentation(_) => "asteroid presentation",
            AssetDraft::ShipPresentation(_) => "ship presentation",
            AssetDraft::StationPresentation(_) => "station presentation",
            AssetDraft::Scenario(_) => "scenario",
            AssetDraft::Campaign(_) => "campaign",
            AssetDraft::Style(_) => "style",
            AssetDraft::Palette(_) => "palette",
            AssetDraft::Ship(_) => "ship",
            AssetDraft::Lesson(_) => "lesson",
            AssetDraft::UiTheme(_) => "ui theme",
            AssetDraft::Item(_) => "item",
            AssetDraft::Station(_) => "station",
            AssetDraft::StartRole(_) => "start role",
            AssetDraft::Job(_) => "job",
            AssetDraft::Cargo(_) => "cargo",
            AssetDraft::Recipe(_) => "recipe",
            AssetDraft::ResearchNode(_) => "research node",
            AssetDraft::Encounter(_) => "encounter",
            AssetDraft::MusicTrack(_) => "music track",
        }
    }

    /// The item's own id - the overlay key, and what a duplicate is a duplicate
    /// OF.
    pub fn id(&self) -> &str {
        match self {
            AssetDraft::Section(cfg) => &cfg.base.id,
            AssetDraft::SectionPresentation(presentation) => &presentation.id,
            AssetDraft::AsteroidPresentation(presentation) => &presentation.id,
            AssetDraft::ShipPresentation(presentation)
            | AssetDraft::StationPresentation(presentation) => &presentation.id,
            AssetDraft::Scenario(cfg) => &cfg.id,
            AssetDraft::Campaign(cfg) => &cfg.id,
            AssetDraft::Style(cfg) => &cfg.id,
            AssetDraft::Palette(draft) => draft.palette.id.as_str(),
            AssetDraft::Ship(cfg) => cfg.id.as_str(),
            AssetDraft::Lesson(lesson) => &lesson.id,
            AssetDraft::UiTheme(cfg) => &cfg.id,
            AssetDraft::Item(design) => design.id.as_str(),
            AssetDraft::Station(design) => design.id.as_str(),
            AssetDraft::StartRole(role) => role.id.as_str(),
            AssetDraft::Job(job) => job.id.as_str(),
            AssetDraft::Cargo(table) => table.id.as_str(),
            AssetDraft::Recipe(recipe) => recipe.id.as_str(),
            AssetDraft::ResearchNode(node) => node.id.as_str(),
            AssetDraft::Encounter(encounter) => encounter.id.as_str(),
            AssetDraft::MusicTrack(track) => track.id.as_str(),
        }
    }

    /// This item as a .nova content declaration, or itself back for a gameplay kind, which
    /// only `.nova` declares.
    ///
    /// # Errors
    /// The item is gameplay.
    pub fn into_content_declaration(self) -> Result<ContentDeclarationType, Box<AssetDraft>> {
        Ok(match self {
            AssetDraft::SectionPresentation(payload) => {
                ContentDeclarationType::SectionPresentation(payload)
            }
            AssetDraft::AsteroidPresentation(payload) => {
                ContentDeclarationType::AsteroidPresentation(payload)
            }
            AssetDraft::ShipPresentation(payload) => {
                ContentDeclarationType::ShipPresentation(payload)
            }
            AssetDraft::StationPresentation(payload) => {
                ContentDeclarationType::StationPresentation(payload)
            }
            AssetDraft::Campaign(payload) => ContentDeclarationType::Campaign(payload),
            AssetDraft::Style(payload) => ContentDeclarationType::Style(payload),
            AssetDraft::Lesson(payload) => ContentDeclarationType::Lesson(payload),
            AssetDraft::UiTheme(payload) => ContentDeclarationType::UiTheme(payload),
            AssetDraft::MusicTrack(payload) => ContentDeclarationType::MusicTrack(payload),
            gameplay @ (AssetDraft::Section(_)
            | AssetDraft::Scenario(_)
            | AssetDraft::Palette(_)
            | AssetDraft::Ship(_)
            | AssetDraft::Item(_)
            | AssetDraft::Station(_)
            | AssetDraft::StartRole(_)
            | AssetDraft::Job(_)
            | AssetDraft::Cargo(_)
            | AssetDraft::Recipe(_)
            | AssetDraft::ResearchNode(_)
            | AssetDraft::Encounter(_)) => return Err(Box::new(gameplay)),
        })
    }

    /// The payload's serde form, for a walk over its strings.
    ///
    /// # Errors
    /// The payload does not serialize.
    pub fn to_json(&self) -> Result<serde_json::Value, serde_json::Error> {
        match self {
            AssetDraft::Section(payload) => serde_json::to_value(payload),
            AssetDraft::SectionPresentation(payload) => serde_json::to_value(payload),
            AssetDraft::AsteroidPresentation(payload) => serde_json::to_value(payload),
            AssetDraft::ShipPresentation(payload) => serde_json::to_value(payload),
            AssetDraft::StationPresentation(payload) => serde_json::to_value(payload),
            AssetDraft::Scenario(payload) => serde_json::to_value(payload),
            AssetDraft::Campaign(payload) => serde_json::to_value(payload),
            AssetDraft::Style(payload) => serde_json::to_value(payload),
            AssetDraft::Palette(payload) => serde_json::to_value(payload),
            AssetDraft::Ship(payload) => serde_json::to_value(payload),
            AssetDraft::Lesson(payload) => serde_json::to_value(payload),
            AssetDraft::UiTheme(payload) => serde_json::to_value(payload),
            AssetDraft::Item(payload) => serde_json::to_value(payload),
            AssetDraft::Station(payload) => serde_json::to_value(payload),
            AssetDraft::StartRole(payload) => serde_json::to_value(payload),
            AssetDraft::Job(payload) => serde_json::to_value(payload),
            AssetDraft::Cargo(payload) => serde_json::to_value(payload),
            AssetDraft::Recipe(payload) => serde_json::to_value(payload),
            AssetDraft::ResearchNode(payload) => serde_json::to_value(payload),
            AssetDraft::Encounter(payload) => serde_json::to_value(payload),
            AssetDraft::MusicTrack(payload) => serde_json::to_value(payload),
        }
    }

    /// An item of this kind whose payload is `value`: the [`to_json`] form of
    /// a payload after a walk changed it.
    ///
    /// # Errors
    /// `value` is not a payload of this kind.
    ///
    /// [`to_json`]: AssetDraft::to_json
    pub fn with_json(&self, value: serde_json::Value) -> Result<AssetDraft, serde_json::Error> {
        use serde_json::from_value as payload;
        Ok(match self {
            AssetDraft::Section(_) => AssetDraft::Section(payload(value)?),
            AssetDraft::SectionPresentation(_) => AssetDraft::SectionPresentation(payload(value)?),
            AssetDraft::AsteroidPresentation(_) => {
                AssetDraft::AsteroidPresentation(payload(value)?)
            }
            AssetDraft::ShipPresentation(_) => AssetDraft::ShipPresentation(payload(value)?),
            AssetDraft::StationPresentation(_) => AssetDraft::StationPresentation(payload(value)?),
            AssetDraft::Scenario(_) => AssetDraft::Scenario(payload(value)?),
            AssetDraft::Campaign(_) => AssetDraft::Campaign(payload(value)?),
            AssetDraft::Style(_) => AssetDraft::Style(payload(value)?),
            AssetDraft::Palette(_) => AssetDraft::Palette(payload(value)?),
            AssetDraft::Ship(_) => AssetDraft::Ship(payload(value)?),
            AssetDraft::Lesson(_) => AssetDraft::Lesson(payload(value)?),
            AssetDraft::UiTheme(_) => AssetDraft::UiTheme(payload(value)?),
            AssetDraft::Item(_) => AssetDraft::Item(payload(value)?),
            AssetDraft::Station(_) => AssetDraft::Station(payload(value)?),
            AssetDraft::StartRole(_) => AssetDraft::StartRole(payload(value)?),
            AssetDraft::Job(_) => AssetDraft::Job(payload(value)?),
            AssetDraft::Cargo(_) => AssetDraft::Cargo(payload(value)?),
            AssetDraft::Recipe(_) => AssetDraft::Recipe(payload(value)?),
            AssetDraft::ResearchNode(_) => AssetDraft::ResearchNode(payload(value)?),
            AssetDraft::Encounter(_) => AssetDraft::Encounter(payload(value)?),
            AssetDraft::MusicTrack(_) => AssetDraft::MusicTrack(payload(value)?),
        })
    }
}

impl From<ContentDeclarationType> for AssetDraft {
    fn from(asset: ContentDeclarationType) -> Self {
        match asset {
            ContentDeclarationType::SectionPresentation(payload) => {
                AssetDraft::SectionPresentation(payload)
            }
            ContentDeclarationType::AsteroidPresentation(payload) => {
                AssetDraft::AsteroidPresentation(payload)
            }
            ContentDeclarationType::ShipPresentation(payload) => {
                AssetDraft::ShipPresentation(payload)
            }
            ContentDeclarationType::StationPresentation(payload) => {
                AssetDraft::StationPresentation(payload)
            }
            ContentDeclarationType::Campaign(payload) => AssetDraft::Campaign(payload),
            ContentDeclarationType::Style(payload) => AssetDraft::Style(payload),
            ContentDeclarationType::Lesson(payload) => AssetDraft::Lesson(payload),
            ContentDeclarationType::UiTheme(payload) => AssetDraft::UiTheme(payload),
            ContentDeclarationType::MusicTrack(payload) => AssetDraft::MusicTrack(payload),
        }
    }
}
