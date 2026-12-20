//! The loaded content a saved world is read against, and the typed refusal a
//! saved content reference gives when that content cannot resolve it.
//!
//! [`check_world`](super::check_world) and [`open_world`](super::open_world)
//! read one [`SaveContent`], so a Load list preview and an open refuse the
//! same save. Every check routes its fault through one [`ReadFault`]: a miss
//! in a content catalog is a [`UnresolvedReference`] and refuses as
//! [`WorldRefusal::Reference`](super::WorldRefusal::Reference); any other fault
//! refuses as unreadable. A refusal never rewrites the save.

use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_assets::prelude::LoadedSectionPacks;
use nova_gameplay::prelude::{
    GameEncounters, GameItems, GameJobDesigns, GameNovaWorld, GameRecipes, GameResearchTree,
    ItemUseRules, Job,
};
use nova_scenario::prelude::{
    resolve_ship_design, GameMusicTracks, GameScenarios, GameShipDesigns, GameStartRoles,
    KnownAsteroidDesigns, ScenarioId, ShipDesignError, ShipDesignSource,
};
use nova_ship::prelude::{GameSections, GameStyles};
use nova_world::prelude::FrozenBodyType;

use super::{RegisteredScenarios, SaveAssetSources, WorldSaveState};

/// Every catalog and asset source a saved world's references must resolve
/// in.
#[derive(Clone)]
pub struct SaveContent {
    /// The section packs: every section prototype a saved hull names.
    pub packs: LoadedSectionPacks,
    /// The start roles the header's role must name.
    pub roles: GameStartRoles,
    /// The items every saved hold, ledger, chart and job names.
    pub items: GameItems,
    /// The scenarios and `once` handlers a saved run names.
    pub scenarios: RegisteredScenarios,
    /// The ship designs a saved hull names.
    pub designs: GameShipDesigns,
    /// The recipes a saved ledger, craft queue and interface name.
    pub recipes: GameRecipes,
    /// The consumables a running effect can name, by saved scenario ID.
    pub consumables: BTreeMap<ScenarioId, ItemUseRules>,
    /// The encounter designs a live encounter names.
    pub encounters: GameEncounters,
    /// The research tree saved research sets are checked against.
    pub research: GameResearchTree,
    /// The styles and faction palettes a saved look names.
    pub styles: GameStyles,
    /// The `.nova` asteroids a saved rock names.
    pub asteroids: KnownAsteroidDesigns,
    /// The job designs a held, completed or posted job names.
    pub jobs: GameJobDesigns,
    /// The music tracks the saved director names.
    pub music: GameMusicTracks,
    /// The asset sources every saved asset path must resolve in.
    pub assets: SaveAssetSources,
}

impl SaveContent {
    /// The content `world` loaded.
    ///
    /// # Panics
    ///
    /// When `world` has not loaded content: a [`GameNovaWorld`] or another
    /// catalog is missing.
    pub fn of(world: &World) -> Self {
        Self::new(
            world.resource::<LoadedSectionPacks>(),
            world.resource::<GameStartRoles>(),
            world.resource::<GameItems>(),
            world.resource::<GameScenarios>(),
            world.resource::<GameNovaWorld>(),
            world.resource::<GameShipDesigns>(),
            world.resource::<GameRecipes>(),
            world.resource::<GameEncounters>(),
            world.resource::<GameResearchTree>(),
            world.resource::<GameStyles>(),
            world.resource::<GameJobDesigns>(),
            world.resource::<GameMusicTracks>(),
            world.resource::<AssetServer>(),
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per loaded catalog, shared by the world and system-param readers"
    )]
    fn new(
        packs: &LoadedSectionPacks,
        roles: &GameStartRoles,
        items: &GameItems,
        scenarios: &GameScenarios,
        nova: &GameNovaWorld,
        designs: &GameShipDesigns,
        recipes: &GameRecipes,
        encounters: &GameEncounters,
        research: &GameResearchTree,
        styles: &GameStyles,
        jobs: &GameJobDesigns,
        music: &GameMusicTracks,
        assets: &AssetServer,
    ) -> Self {
        Self {
            packs: packs.clone(),
            roles: roles.clone(),
            items: items.clone(),
            scenarios: RegisteredScenarios::new(scenarios, Some(nova)),
            designs: designs.clone(),
            recipes: recipes.clone(),
            consumables: scenarios
                .iter()
                .map(|(id, scenario)| {
                    let rules = nova.rules_for(id, scenario.world.needs_session());
                    (id.clone(), rules.item_use_rules().clone())
                })
                .collect(),
            encounters: encounters.clone(),
            research: research.clone(),
            styles: styles.clone(),
            asteroids: KnownAsteroidDesigns::from_world(&nova.0),
            jobs: jobs.clone(),
            music: music.clone(),
            assets: SaveAssetSources::new(assets),
        }
    }
}

/// The loaded catalogs, for a system that builds a [`SaveContent`].
#[derive(SystemParam)]
pub struct SaveContentParam<'w> {
    packs: Res<'w, LoadedSectionPacks>,
    roles: Res<'w, GameStartRoles>,
    items: Res<'w, GameItems>,
    scenarios: Res<'w, GameScenarios>,
    nova: Res<'w, GameNovaWorld>,
    designs: Res<'w, GameShipDesigns>,
    recipes: Res<'w, GameRecipes>,
    encounters: Res<'w, GameEncounters>,
    research: Res<'w, GameResearchTree>,
    styles: Res<'w, GameStyles>,
    jobs: Res<'w, GameJobDesigns>,
    music: Res<'w, GameMusicTracks>,
    assets: Res<'w, AssetServer>,
}

impl SaveContentParam<'_> {
    /// The loaded content, owned, for a check off the main thread.
    pub fn content(&self) -> SaveContent {
        SaveContent::new(
            &self.packs,
            &self.roles,
            &self.items,
            &self.scenarios,
            &self.nova,
            &self.designs,
            &self.recipes,
            &self.encounters,
            &self.research,
            &self.styles,
            &self.jobs,
            &self.music,
            &self.assets,
        )
    }

    /// The start roles, for the header-only Load list read.
    pub fn roles(&self) -> &GameStartRoles {
        &self.roles
    }
}

/// The family of a saved content reference: the catalog it must resolve in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SavedReferenceType {
    /// An item of [`GameItems`].
    Item,
    /// A recipe of [`GameRecipes`].
    Recipe,
    /// A consumable of [`ItemUseRules`].
    Consumable,
    /// A ship design of [`GameShipDesigns`].
    ShipDesign,
    /// A section prototype of the loaded section packs.
    SectionPrototype,
    /// A style of [`GameStyles`].
    Style,
    /// A faction palette of [`GameStyles`].
    FactionPalette,
    /// A `.nova` asteroid design.
    AsteroidDesign,
    /// A job design of [`GameJobDesigns`].
    JobDesign,
    /// A research node of [`GameResearchTree`].
    ResearchNode,
    /// A step of the start role's goal.
    GoalStep,
    /// An encounter design of [`GameEncounters`].
    EncounterDesign,
    /// A section of the catalog ship design a saved hull is built from.
    DesignSection,
    /// A music track of [`GameMusicTracks`].
    MusicTrack,
    /// A file of an asset source: the asset folder or a downloaded mod.
    AssetFile,
    /// A `once` handler of the saved scenario.
    ScenarioHandler,
    /// A `once` handler of the compiled `.nova` global handlers.
    GlobalHandler,
}

impl std::fmt::Display for SavedReferenceType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Item => "item",
            Self::Recipe => "recipe",
            Self::Consumable => "consumable",
            Self::ShipDesign => "ship design",
            Self::SectionPrototype => "section prototype",
            Self::Style => "style",
            Self::FactionPalette => "faction palette",
            Self::AsteroidDesign => "asteroid design",
            Self::JobDesign => "job design",
            Self::ResearchNode => "research node",
            Self::GoalStep => "goal step",
            Self::EncounterDesign => "encounter design",
            Self::DesignSection => "design section",
            Self::MusicTrack => "music track",
            Self::AssetFile => "asset file",
            Self::ScenarioHandler => "scenario handler",
            Self::GlobalHandler => "global handler",
        })
    }
}

/// A saved content reference the loaded content does not resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnresolvedReference {
    /// The catalog it must resolve in.
    pub family: SavedReferenceType,
    /// The id the save names.
    pub id: String,
    /// The saved record that names it.
    pub holder: String,
}

impl UnresolvedReference {
    /// A reference of `family` to `id`, named by `holder`.
    pub(super) fn new(
        family: SavedReferenceType,
        id: impl std::fmt::Display,
        holder: impl Into<String>,
    ) -> Self {
        Self {
            family,
            id: id.to_string(),
            holder: holder.into(),
        }
    }
}

impl std::fmt::Display for UnresolvedReference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} names the {} '{}', which the loaded content lacks",
            self.holder, self.family, self.id
        )
    }
}

/// Why a check of the saved state refused it. `read_state` maps every fault
/// to its [`WorldRefusal`](super::WorldRefusal) in one place.
#[derive(Debug)]
pub(super) enum ReadFault {
    /// A content reference the loaded content does not resolve.
    Reference(UnresolvedReference),
    /// The saved scenario is not registered.
    Scenario(ScenarioId),
    /// A record no session wrote.
    Invalid(String),
}

impl std::fmt::Display for ReadFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reference(reference) => reference.fmt(f),
            Self::Scenario(saved) => write!(f, "the scenario '{saved}' is not registered"),
            Self::Invalid(fault) => f.write_str(fault),
        }
    }
}

impl From<String> for ReadFault {
    fn from(fault: String) -> Self {
        Self::Invalid(fault)
    }
}

impl From<UnresolvedReference> for ReadFault {
    fn from(reference: UnresolvedReference) -> Self {
        Self::Reference(reference)
    }
}

/// Every saved hull's design resolves in the loaded content: a catalog
/// design by its id, each section by its prototype, and each patch on a
/// section that takes it. A spawn logs a design that does not resolve and
/// carries on without the missing sections, so Load refuses it instead,
/// before anything thaws. Walks the player ship, its escorts, and every
/// ship, station hull, docked visitor and parked hull of every saved cell,
/// and the inline design of every held ship and station. A held station's
/// catalog design refused as invalid first (`check_saved_descriptors`).
pub(super) fn check_saved_ship_designs(
    state: &WorldSaveState,
    designs: &GameShipDesigns,
    sections: &GameSections,
) -> Result<(), ReadFault> {
    let check = |design: &ShipDesignSource, owner: &dyn Fn() -> String| -> Result<(), ReadFault> {
        let (_, errors) = resolve_ship_design(design, designs, sections);
        let Some(error) = errors.into_iter().next() else {
            return Ok(());
        };
        Err(match error {
            ShipDesignError::UnknownDesign(id) => {
                UnresolvedReference::new(SavedReferenceType::ShipDesign, id, owner()).into()
            }
            ShipDesignError::UnknownSectionPrototype { section, prototype } => {
                UnresolvedReference::new(
                    SavedReferenceType::SectionPrototype,
                    prototype,
                    format!("section '{section}' of {}", owner()),
                )
                .into()
            }
            error => ReadFault::Invalid(format!(
                "{} has a design that does not resolve: {error}",
                owner()
            )),
        })
    };
    if let Some((id, ship)) = state.player.controlled_ship() {
        check(ship.design(), &|| format!("the player ship '{id}'"))?;
    }
    for escort in &state.player.fleet {
        check(escort.ship.design(), &|| {
            format!("the escort '{}'", escort.id.0)
        })?;
    }
    for (coord, record) in state.sectors.iter() {
        for body in record.each_body() {
            let owner = || {
                body.id().map_or_else(
                    || format!("a body in sector {coord}"),
                    |id| format!("'{id}'"),
                )
            };
            match body.body() {
                FrozenBodyType::Ship(ship) => check(ship.design(), &owner)?,
                FrozenBodyType::Station(station, _) => {
                    check(station.ship().design(), &owner)?;
                    for parked in station.parked() {
                        check(parked.ship().design(), &|| {
                            format!("the parked hull '{}'", parked.id())
                        })?;
                    }
                }
                FrozenBodyType::PendingShip(ship) => check(&ship.spawn.design, &owner)?,
                FrozenBodyType::PendingStation(station) => check(
                    &ShipDesignSource::Inline(station.design().hull.clone()),
                    &owner,
                )?,
                FrozenBodyType::Asteroid(_)
                | FrozenBodyType::Canister(_)
                | FrozenBodyType::WreckFragment(_)
                | FrozenBodyType::OreDrop(_) => {}
            }
        }
    }
    Ok(())
}

/// Every job the player holds or completed and every posted offer that names
/// a job design names a loaded one. A job with no design (scripted,
/// visiting, hail) names none.
pub(super) fn check_saved_job_designs(
    state: &WorldSaveState,
    jobs: &GameJobDesigns,
) -> Result<(), ReadFault> {
    let unknown = |job: &&Job| {
        job.job_id
            .as_ref()
            .is_some_and(|id| !jobs.0.contains_key(id))
    };
    let found = state
        .jobs
        .held()
        .iter()
        .chain(state.jobs.completed())
        .map(|job| (job, "the job"))
        .chain(
            state
                .postings
                .each_offer()
                .map(|job| (job, "the posted job")),
        )
        .find(|(job, _)| unknown(job));
    match found {
        Some((job, holder)) => Err(UnresolvedReference::new(
            SavedReferenceType::JobDesign,
            job.job_id
                .as_ref()
                .map_or_else(String::new, ToString::to_string),
            format!("{holder} {}", job.id),
        )
        .into()),
        None => Ok(()),
    }
}

/// Every catalog track the saved music director names is loaded: its
/// current and leaving song and each playlist. The director and the deck
/// otherwise skip a track they cannot find, so Load refuses it instead.
pub(super) fn check_saved_music(
    state: &WorldSaveState,
    music: &GameMusicTracks,
) -> Result<(), ReadFault> {
    match state.music.track_ids().find(|id| music.get(id).is_none()) {
        Some(id) => {
            Err(
                UnresolvedReference::new(SavedReferenceType::MusicTrack, id, "the music director")
                    .into(),
            )
        }
        None => Ok(()),
    }
}
