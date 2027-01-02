//! The saved world on disk: its format, its folder, its lock, and the
//! refusals a folder can give.
//!
//! One world is one folder under the worlds root, named by its slug:
//!
//! - `world.ron`: the [`WorldSaveHeader`]. Small, so the Load list reads only
//!   this file.
//! - `state.<generation>.ron`: the [`WorldSaveState`] the header names.
//! - `world.lock`: held by the one game that has the world open.
//!
//! [`write_world`] writes the new state, then the header, then removes orphan
//! saves and temp files. A crash before publishing the new header leaves the
//! old header naming an old state that still exists. [`open_world`] does not
//! touch these files: live resume can still refuse the world.
//!
//! [`delete_world`] removes the header first, so a world it removes only part
//! of lists as unreadable and never loads.
//!
//! The format is strict: an unknown field, a schema tag other than
//! [`WORLD_SAVE_VERSION`] or a start role the loaded content does not hold
//! refuses the world. Nothing is migrated. A missing or unknown field or
//! variant names a save of another build under the same tag, and refuses as
//! one; there is no exception. A save of another tag, a v0.18.0 release save
//! included, is refused at its header, so no older save reaches a saved
//! ship's repair jobs, rescue call or craft job. Changed content is not a
//! refusal: a save holds world state, not the catalog that made it, and
//! opens under the current content while every id it names resolves. A
//! loaded job is checked like every other record: one naming a section the
//! ship's design lacks or a recipe the loaded catalog lacks refuses the
//! world. A station step waits for a dock at a station that crafts its
//! recipe. A ship step runs on board even when the player's research no
//! longer opens its recipe there: the research opened it at Craft.
//! A saved content reference the loaded [`SaveContent`] does not resolve
//! refuses as [`WorldRefusal::Reference`], by family, id and holder.
//! Native only: the web build has no saved worlds.
//!
//! The prior collider query checkpoint holds child poses and proxy bounds
//! by saved body and collider path. Load verifies live coverage under the
//! Loading cover. The first fixed tick uses these values until normal
//! physics sync; they do not replace the saved rigid-body pose or geometry.
//!
//! The state carries the scenario ([`SavedScenario`]) beside the sectors: a
//! Load resumes the same scenario with its objectives, variables, timers,
//! spent handlers, every sequence and cinematic at its step, the chips its
//! beats hold up, a beat's hold on the helm and the area occupants, and
//! refuses a save naming a scenario the loaded content
//! does not register ([`WorldRefusal::Scenario`]). A persistent ship a
//! handler spawned after the opening is not a sector's and makes the
//! snapshot refuse (`nova_world::snapshot_sectors`, `UnownedBody`); a
//! scenario that saves spawns only the player.
//!
//! It also carries the player's [`Chart`]: the cells the player entered, the
//! stations and wrecks found, and each station's last-seen summary, whose
//! item ids pass the same check as every saved hold, and the player's
//! [`Jobs`]: the jobs held and the jobs completed, checked the same way, the
//! [`JobPostings`]: each station board's slot postings, their stamps and
//! their offers as posted, whose item ids pass the same check, the
//! [`StationVisits`]: each ship's next visit ordinal and pending visit,
//! refused when it names no saved ship or station or is stamped ahead of the
//! clock, the [`StationLedgers`]: the books of each station the player owns,
//! refused when a ledger names no saved owned station, an owned station has
//! none, a worker on the books is no saved ship assigned there, an item or a
//! recipe is not in the catalog, or a stamp is ahead of the clock, the
//! player's [`PlayerResearch`], refused on a fault the merged tree finds
//! ([`PlayerResearch::fault`]) or a settle clock past the saved play clock,
//! the
//! [`WorldClock`], the play time every frozen body's stamp and every
//! posting reads against, the player's [`CivilizationRelations`], refused when
//! a stamp is ahead of that clock, and the role goal's [`GoalRecord`],
//! refused when it pays more steps than the role's goal has or a step is
//! stamped out of order or ahead of the clock.

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{File, OpenOptions, TryLockError},
    io::ErrorKind,
    path::{Path, PathBuf},
};

use bevy::prelude::*;
use bevy_rand::prelude::WyRand;
use nova_assets::storage::write_atomic;
use nova_events::prelude::{EntityId, GeneratedBodyId, OWNED_HULL_STEM};
use nova_gameplay::prelude::{
    CargoCanister, CargoCanisterRuntimeId, Chart, CivilizationRelations, ClusterType, Encounters,
    EncountersFault, GameItems, GameNovaWorld, GameRecipes, GameResearchTree, GoalRecord,
    GoalRecordFault, HandlerDesignId, HeldResearchFault, ItemDesignId, ItemUseRules, JobPostings,
    Jobs, MineOreType, PlayerResearch, RunCheats, SavedBodyRef, SavedOwner, SavedSectionRef,
    SavedTargetRef, StationVisits, TraderMarket, RESCUE_SECS,
};
use nova_scenario::prelude::{
    resolve_ship_design, EventConfig, FleetEscort, FlownTermsType, FrozenParkedBerthType,
    FrozenShip, GameScenarios, GameShipDesigns, GameStartRoles, KnownAsteroidDesigns, SavedMusic,
    SavedScenario, ScenarioId, ShipDesignSource, StartRoleDesignId, StartingStation,
};
use nova_ship::prelude::{
    CameraView, CraftQueueFault, GameSections, GameStyles, RcsBudget, SavedRepairWorkType,
    SavedTorpedoTarget, SectionKind, ShipPaletteConfig, ShipStyle, FLEET_SIDES,
};
use nova_world::prelude::{
    FrozenBody, FrozenBodyType, FrozenSector, FrozenSectors, SectorCoord, WorldClock,
};
use serde::{Deserialize, Serialize};

use crate::station_ledger::StationLedgers;

mod assets;
mod collider_queries;
mod combat;
mod contacts;
mod controls;
mod dock_forecasts;
mod fleet_orders;
mod interface;
mod references;
mod section_codes;
mod session;
mod ship_legs;
mod ship_orders;
mod shown;
#[cfg(test)]
mod tests;
mod transients;

pub use assets::SaveAssetSources;
pub(crate) use assets::{watch_thawed_assets, ThawedAssets};
pub use collider_queries::SavedColliderQueries;
pub use combat::{SavedAICombat, SavedShipCombat, SavedTurretAim};
pub(crate) use contacts::plugin as contacts_plugin;
pub use contacts::SavedContacts;
pub use controls::{
    SavedAutopilot, SavedAutopilotAction, SavedComponentLock, SavedControls, SavedDock,
    SavedDockHelm, SavedLock, SavedStationBerth, SavedStationBerthType, SavedWaypoint,
};
pub use dock_forecasts::SavedDockForecast;
pub use fleet_orders::{
    SavedFleetAutopilot, SavedFleetLegType, SavedFleetOrder, SavedFleetOrderType,
};
pub use interface::{
    InterfaceRecord, ResumedInterface, SavedBodyPickType, SavedCraftPane, SavedFactionsPane,
    SavedHullPane, SavedInterface, SavedInterfaceState, SavedInventoryActionType,
    SavedInventoryDraft, SavedInventoryPane, SavedInventoryPickType, SavedInventorySideType,
    SavedInventoryStoreType, SavedJobsPane, SavedJobsPickType, SavedPaneType, SavedProductionPane,
    SavedResearchPane, SavedShipJobFilterType, SavedShipKeyType, SavedShipsPane, SavedSlotKey,
    SavedSlotStateType, SavedStationPickType, SavedStationsPane, SavedTableSort,
};
use references::ReadFault;
pub use references::{SaveContent, SaveContentParam, SavedReferenceType, UnresolvedReference};
pub use section_codes::SavedHullSectionCodes;
pub use session::{
    copy_open_world, resume_world, LeaveRefusal, LeaveSaveType, ResumedWorld, SaveReason,
    WorldSaveSession, WorldSaveStatus,
};
pub(crate) use session::{restore_resumed_world, save_systems, save_wanted, snapshot_world};
pub use ship_legs::SavedShipLeg;
pub use ship_orders::{
    SavedDockPlan, SavedMiningPhaseType, SavedOrderStandoff, SavedShipAutopilot, SavedShipLegType,
    SavedShipOrder, SavedShipOrderType,
};
pub(crate) use transients::{
    drop_ended_resume, release_uncovered_resume, restore_resumed_transients, settle_applied_resume,
    stop_on_sector_fault, world_ended, ResumedTransients, WorldResumeApplied,
    WorldResumeUncovering,
};
pub use transients::{
    FrozenTransient, FrozenTransientType, WorldResumeCoverMarker, WorldResumeProgress,
    WorldResumeRefused, WorldSectorFaulted, WORLD_RESUME_SECONDS_MAX,
};

/// The save schema tag this build reads and writes, on the header and the
/// state alike.
///
/// Versioned apart from game releases. A breaking change to the save layout
/// bumps it; an addition whose absence has a defined meaning keeps it. A
/// save of another tag, a release-version tag such as `v0.18.0` included,
/// is refused, never read, aliased or migrated. A save records every cell
/// the window held live as Visited, with its planetoids and held
/// descriptors, on each save, and never drops one; a body that moved into a
/// cell nobody held live is recorded as an arrival there. Every cell the
/// player never visited generates from the seed and the current rules on
/// Load. It is not `CARGO_PKG_VERSION`.
pub const WORLD_SAVE_VERSION: &str = "v2";

/// The most characters a world name has, after trimming.
const WORLD_NAME_MAX: usize = 32;

/// The header file every world folder holds.
const HEADER_FILE: &str = "world.ron";

/// The lock file the game that has a world open holds.
const LOCK_FILE: &str = "world.lock";

/// The small part of a save: what the Load list shows and checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldSaveHeader {
    /// [`WORLD_SAVE_VERSION`] when it was written.
    pub format: String,
    /// The name the player gave the world.
    pub name: String,
    /// The world seed every pristine sector is generated from.
    pub seed: u32,
    /// The start role the player ship spawns as. A Load refuses a role the
    /// loaded content does not hold.
    pub role: StartRoleDesignId,
    /// The game version that wrote it. Shown, never checked.
    pub game_version: String,
    /// When it was written, in seconds since the Unix epoch.
    pub saved_at_unix: u64,
    /// The generation of the state file this header names.
    pub generation: u64,
    /// The sector the player was in.
    pub player_sector: SectorCoord,
    /// The player's credits.
    pub credits: u32,
    /// The play-time clock's reading: seconds of unpaused, armed play.
    pub play_seconds: f64,
    /// The name of the hull the player flies: its catalog design's name, or
    /// the ship's own name for a hull authored inline.
    pub hull: String,
    /// What the player keeps beside that hull.
    pub fleet: SavedFleet,
    /// Every objective still open, in the Map's order (`open_objectives`):
    /// the jobs held, then the role goal's current step. A met goal and a
    /// completed job are not listed.
    pub objectives: Vec<SavedObjective>,
    /// The chart as the Load preview draws it: every visited cell and every
    /// find, round the player's cell.
    pub chart: SavedChart,
}

/// The player's fleet beside the hull they fly, counted at the save.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedFleet {
    /// Ships the player owns parked at stations, live or frozen: hulls a
    /// Switch left there, not the one flown and not an escort.
    pub owned_ships: u32,
    /// Escorts flying with the player.
    pub escorts: u32,
    /// Stations the chart records as the player's.
    pub owned_stations: u32,
}

/// What kind of open objective a [`SavedObjective`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedObjectiveType {
    /// A job the player holds.
    Job,
    /// The start role's goal, standing.
    Goal,
}

/// One open objective, as the Load list and details show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedObjective {
    /// What it is.
    pub kind: SavedObjectiveType,
    /// Its one line: the job title or the goal title.
    pub title: String,
    /// Its counts, `label  have / need` each: the goal's current step, as
    /// the Map lists it. A job has none.
    pub lines: Vec<SavedObjectiveLine>,
}

/// One count of an open objective.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedObjectiveLine {
    /// What is counted.
    pub label: String,
    /// What the save shows.
    pub have: u64,
    /// What the objective asks for.
    pub need: u64,
}

/// The chart as the Load preview draws it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedChart {
    /// Every cell the player entered, with its cluster types and planetoid
    /// count, in chart order.
    pub cells: Vec<SavedChartCell>,
    /// Every found station, then one mark per cell that holds a held job,
    /// as the Map's Sectors view marks them, in chart order.
    pub marks: Vec<SavedChartMark>,
}

/// One visited cell of a [`SavedChart`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedChartCell {
    /// The cell.
    pub at: SectorCoord,
    /// The type of every cluster with a body in it, in the generator's order.
    pub clusters: Vec<ClusterType>,
    /// How many generated planetoids the cell owns.
    pub planetoids: u32,
}

/// One mark of a [`SavedChart`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedChartMark {
    /// The cell it stands in.
    pub at: SectorCoord,
    /// What it is.
    pub kind: SavedChartMarkType,
}

/// What a [`SavedChartMark`] stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedChartMarkType {
    /// A found station.
    Station {
        /// Dead when found.
        dead: bool,
        /// The player's when last seen.
        owned: bool,
    },
    /// Every held job of one cell, in its targets' cell.
    Job,
}

impl SavedChart {
    /// The chart `chart` records with the jobs `jobs` holds: every visited
    /// cell, then the stations found and one mark per cell that holds a held
    /// job, each in the cell the Map's Sectors view marks it in. Found wrecks
    /// are not marked, as the Sectors view draws none.
    pub fn of(chart: &Chart, jobs: &Jobs) -> Self {
        let mut job_cells: Vec<SectorCoord> = Vec::new();
        for job in jobs.held() {
            let at = job
                .located_body()
                .map_or(job.target.origin, |body| body.origin);
            if !job_cells.contains(&at) {
                job_cells.push(at);
            }
        }
        Self {
            cells: chart
                .visited()
                .map(|(at, cell)| SavedChartCell {
                    at,
                    clusters: cell.clusters.clone(),
                    planetoids: cell.planetoids,
                })
                .collect(),
            marks: chart
                .stations()
                .iter()
                .map(|station| SavedChartMark {
                    at: station.id.origin,
                    kind: SavedChartMarkType::Station {
                        dead: station.derelict,
                        owned: station.owned,
                    },
                })
                .chain(job_cells.into_iter().map(|at| SavedChartMark {
                    at,
                    kind: SavedChartMarkType::Job,
                }))
                .collect(),
        }
    }
}

/// The whole world as it was saved: the player and every changed sector.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldSaveState {
    /// [`WORLD_SAVE_VERSION`] when it was written.
    pub format: String,
    /// The generation the header names this state by.
    pub generation: u64,
    /// The player ship.
    pub player: SavedPlayer,
    /// The frozen ledger with every live sector frozen into it.
    pub sectors: FrozenSectors,
    /// The first cargo canister id the world had not minted. Every saved
    /// canister id is below it.
    pub canister_ids_next: u64,
    /// The first owned hull id index the world had not minted. Every saved id
    /// under [`OWNED_HULL_STEM`] has an index below it.
    pub owned_hull_ids_next: u32,
    /// Every combat transient in flight in the window.
    pub transients: Vec<FrozenTransient>,
    /// What every live ship in the window was fighting: an AI ship's picks
    /// and relation, each turret's defence pick and target track.
    pub combat: Vec<SavedShipCombat>,
    /// The Dock and Mine helm orders the window's own ships fly: a station
    /// worker's run, a visitor's Dock.
    pub ship_orders: Vec<SavedShipOrder>,
    /// The autopilot legs the window's ships fly on their own: an AI's
    /// patrol, follow, evade or STOP, and its leg over an order it holds the
    /// helm of.
    pub ship_legs: Vec<SavedShipLeg>,
    /// Each DOCK approach's held field forecast, with its age: a Load
    /// steps the next one on the tick the saved world would have.
    pub dock_forecasts: Vec<SavedDockForecast>,
    /// avian's contact pairs, their warm-start impulses and the broad
    /// phase's loose bounds: a contact across the save solves on as it
    /// would have.
    pub contacts: SavedContacts,
    /// Child collider states read by spatial queries before normal physics sync.
    pub collider_queries: SavedColliderQueries,
    /// The shared seeded random stream
    /// ([`GlobalRng`](bevy_rand::prelude::GlobalRng)) at the save: a Load
    /// draws on from the same place, so a plate a hit sheds falls the way it
    /// would have fallen.
    pub rng: WyRand,
    /// The scenario that was running and what it had done.
    pub scenario: SavedScenario,
    /// The player's chart of the world.
    pub chart: Chart,
    /// The jobs the player holds, has done and has completed.
    pub jobs: Jobs,
    /// Every posted station board's slot postings, their play-time stamps
    /// and their offers.
    pub postings: JobPostings,
    /// Every ship's next station-visit ordinal and its pending visit.
    pub station_visits: StationVisits,
    /// The books of every station the player owns.
    pub ledgers: StationLedgers,
    /// The player's research: the done set, the queue and its settle clock.
    pub research: PlayerResearch,
    /// The play-time clock: the seconds of unpaused, armed play the world
    /// has seen. Every frozen body's `frozen_at`, every posting's stamp and
    /// every visit's bind reads against it.
    pub clock: WorldClock,
    /// The player's table of civilization relations: every civilization whose
    /// relation differs from the seed or has something pending.
    pub relations: CivilizationRelations,
    /// The start role's goal: the clock reading of each paid step.
    pub goal: GoalRecord,
    /// The allied station the player started docked at: the one board that
    /// posts starter jobs.
    pub start: StartingStation,
    /// Whether the run's cheats are armed and the run is marked: a Load
    /// carries the same attempt on.
    pub cheats: RunCheats,
    /// The encounters: how many fired, the travel counted toward the next,
    /// the standing hail offer and the live encounter's bodies.
    pub encounters: Encounters,
    /// The music: the director, the scenario's song and the deck, each
    /// voice at its place in the song. The Load's release puts it back.
    pub music: SavedMusic,
    /// The interface as the player left it: the tab and what every pane
    /// keeps while the interface is closed.
    pub interface: SavedInterface,
    /// Existing section-code maps on design-backed hulls at the checkpoint.
    pub hull_section_codes: Vec<SavedHullSectionCodes>,
}

/// The player as it was saved: the hull it controls, its camera, its fleet
/// and its controls.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedPlayer {
    /// The hull the player controls.
    pub controlled: SavedControlledType,
    /// The player's camera: chase anchor, looks, zoom, speed FOV and handback.
    pub view: CameraView,
    /// The escorts that follow the controlled hull, in id order. They
    /// belong to no sector: they cross cells with the player, so the
    /// player's record keeps them.
    pub fleet: Vec<FleetEscort>,
    /// The autopilot order, locks, RCS command and dock of the controlled
    /// hull.
    pub controls: SavedControls,
    /// The Hold and Dock orders of the escorts in `fleet`, in escort id
    /// order. An escort on Follow has none.
    pub fleet_orders: Vec<SavedFleetOrder>,
}

impl SavedPlayer {
    /// The id of the hull the player controls.
    pub fn controlled_id(&self) -> String {
        match &self.controlled {
            SavedControlledType::Ship(ship) => ship.id.0.clone(),
            SavedControlledType::Station(station) => station.to_string(),
        }
    }

    /// The controlled ship's id and record; `None` while the player
    /// controls a station, which its cell's record keeps.
    pub fn controlled_ship(&self) -> Option<(&str, &FrozenShip)> {
        match &self.controlled {
            SavedControlledType::Ship(ship) => Some((&ship.id.0, &ship.ship)),
            SavedControlledType::Station(_) => None,
        }
    }
}

/// The hull the player controls, as it was saved.
#[derive(Debug, Serialize, Deserialize)]
pub enum SavedControlledType {
    /// A ship: it belongs to no cell, so the player's record keeps it.
    Ship(Box<SavedControlledShip>),
    /// An owned station: its cell's record keeps it, under this id. The
    /// Load refuses a station the save does not keep, one that is not the
    /// player's, and a dead one.
    Station(GeneratedBodyId),
}

/// A ship the player controls, as it was saved.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedControlledShip {
    /// The scenario id the ship is spawned by.
    pub id: EntityId,
    /// The name the ship shows.
    pub name: String,
    /// Its pose, in engine units.
    pub transform: Transform,
    /// Its linear and angular velocity, in engine units.
    pub motion: (Vec3, Vec3),
    /// The ship itself.
    pub ship: FrozenShip,
    /// What it returns to when the player leaves it.
    pub terms: FlownTermsType,
}

/// One world folder under the worlds root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldFolder {
    /// The folder.
    pub path: PathBuf,
    /// The folder name: the lowercase form of the world name.
    pub slug: String,
}

/// The lock on one world folder, held while the world is open. Dropping it
/// releases the world.
#[derive(Debug)]
pub struct WorldLock(
    #[expect(
        dead_code,
        reason = "held for its lock, never read; dropping it unlocks"
    )]
    File,
);

/// One folder the Load list found, with its header or the reason it cannot
/// load.
#[derive(Debug)]
pub struct WorldListing {
    /// The folder.
    pub folder: WorldFolder,
    /// The header, or why the world cannot load.
    pub header: Result<WorldSaveHeader, WorldRefusal>,
}

/// Why a world cannot be created, listed, opened or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldRefusal {
    /// The world folder is a link or holds an entry the game did not write,
    /// so Delete removes nothing.
    Foreign(String),
    /// The name or folder name breaks the naming rule.
    InvalidName(String),
    /// A world with the same folder name exists.
    NameTaken,
    /// Another game has the world open.
    Locked,
    /// A save file is missing, corrupt, or names another generation.
    Unreadable(String),
    /// The save was written under another schema tag than this build's.
    Format {
        /// The tag the save was written with, such as a release before the
        /// save schema had its own tag.
        found: String,
    },
    /// A file operation failed.
    Io(String),
    /// The world was opened but did not come back, so the Load was refused.
    /// Nothing was written.
    Unrestored(String),
    /// The save names a scenario the loaded content does not register.
    Scenario {
        /// The scenario id it was saved with.
        saved: ScenarioId,
    },
    /// The header names a start role the loaded content does not hold.
    Role {
        /// The role id it was saved with.
        saved: StartRoleDesignId,
    },
    /// The state names content the loaded content does not resolve.
    Reference(UnresolvedReference),
}

impl std::fmt::Display for WorldRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidName(reason) => f.write_str(reason),
            Self::NameTaken => f.write_str("a world with this name exists"),
            Self::Locked => f.write_str("open in another game"),
            Self::Unreadable(reason) => write!(f, "unreadable: {reason}"),
            Self::Format { found } => {
                write!(
                    f,
                    "save format {found}; this build reads {WORLD_SAVE_VERSION}"
                )
            }
            Self::Scenario { saved } => {
                write!(f, "its scenario '{saved}' is not in the loaded content")
            }
            Self::Role { saved } => {
                write!(f, "its start role '{saved}' is not in the loaded content")
            }
            Self::Reference(reference) => reference.fmt(f),
            Self::Foreign(reason) | Self::Io(reason) | Self::Unrestored(reason) => {
                f.write_str(reason)
            }
        }
    }
}

/// What the loaded content lets a saved scenario run name: what a save's
/// scenario is checked against before the world opens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegisteredScenarios {
    /// Each registered scenario, with the ids of the `once` handlers a run of
    /// it can spend: every `once` handler but `OnResume`, which a run never
    /// records. A saved run of the scenario may list only these as spent.
    pub scenarios: BTreeMap<ScenarioId, BTreeSet<HandlerDesignId>>,
    /// The ids of the `once` handlers in the compiled `.nova` global
    /// handlers: the only global ids a saved run may list as spent.
    pub global_once: BTreeSet<HandlerDesignId>,
    /// Scenarios for which world handlers are active.
    pub session_scenarios: BTreeSet<ScenarioId>,
}

impl RegisteredScenarios {
    /// The scenarios and global `once` handlers of the loaded content. No
    /// compiled `.nova` world is no global handler.
    pub fn new(scenarios: &GameScenarios, nova: Option<&GameNovaWorld>) -> Self {
        let global_once = nova.map_or_else(BTreeSet::new, |nova| {
            nova.global_events
                .iter()
                .filter_map(|handler| handler.once.as_ref())
                .map(|id| HandlerDesignId::from(id.as_str()))
                .collect()
        });
        Self {
            scenarios: scenarios
                .iter()
                .map(|(id, scenario)| {
                    let once = scenario
                        .events
                        .iter()
                        .filter(|event| event.name != EventConfig::OnResume)
                        .filter_map(|event| event.once.clone())
                        .collect();
                    (id.clone(), once)
                })
                .collect(),
            global_once,
            session_scenarios: scenarios
                .iter()
                .filter(|(_, scenario)| scenario.world.needs_session())
                .map(|(id, _)| id.clone())
                .collect(),
        }
    }

    /// [`Self::new`] over the resources in `world`.
    ///
    /// # Panics
    ///
    /// When `world` has no [`GameScenarios`]: loaded content always has it.
    pub fn of(world: &World) -> Self {
        Self::new(
            world.resource::<GameScenarios>(),
            world.get_resource::<GameNovaWorld>(),
        )
    }
}

/// Every world folder under `root`, in folder-name order, each with its
/// header checked against the start `roles`.
///
/// A missing root is no worlds. A root that cannot be read is an error.
pub fn list_worlds(root: &Path, roles: &GameStartRoles) -> Result<Vec<WorldListing>, WorldRefusal> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(WorldRefusal::Io(format!(
                "cannot read {}: {e}",
                root.display()
            )));
        }
    };
    let mut listings = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|e| WorldRefusal::Io(format!("cannot read {}: {e}", root.display())))?;
        if !entry.path().is_dir() {
            continue;
        }
        let slug = entry.file_name().to_string_lossy().into_owned();
        let header = check_slug(&slug).and_then(|()| read_header(&entry.path(), roles));
        listings.push(WorldListing {
            folder: WorldFolder {
                path: entry.path(),
                slug,
            },
            header,
        });
    }
    listings.sort_by(|a, b| a.folder.slug.cmp(&b.folder.slug));
    Ok(listings)
}

/// Make the folder of a new world named `name` under `root` and lock it.
///
/// Refuses a name that breaks the rule and a folder name that exists, and
/// touches nothing then. The folder holds no save until the first
/// [`write_world`].
pub fn create_world(root: &Path, name: &str) -> Result<(WorldFolder, WorldLock), WorldRefusal> {
    let slug = world_slug(name)?;
    let io = |e: std::io::Error| WorldRefusal::Io(format!("cannot create world {slug}: {e}"));
    std::fs::create_dir_all(root).map_err(io)?;
    let path = root.join(&slug);
    match std::fs::create_dir(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err(WorldRefusal::NameTaken),
        Err(e) => return Err(io(e)),
    }
    // The new folder's entry is only durable once the root is synced.
    #[cfg(unix)]
    File::open(root)
        .and_then(|dir| dir.sync_all())
        .map_err(io)?;
    let lock = lock_world(&path)?;
    Ok((WorldFolder { path, slug }, lock))
}

/// Lock the world `slug` under `root` and read its save.
///
/// Refuses a world another game has open and every save [`check_world`]
/// refuses. It leaves the save files untouched even on success, because the
/// world can still refuse during live resume.
pub fn open_world(
    root: &Path,
    slug: &str,
    content: &SaveContent,
) -> Result<(WorldFolder, WorldLock, WorldSaveHeader, WorldSaveState), WorldRefusal> {
    check_slug(slug)?;
    let path = root.join(slug);
    let lock = lock_world(&path)?;
    let header = read_header(&path, &content.roles)?;
    let state = read_state(&path, &header, content)?;
    Ok((
        WorldFolder {
            path,
            slug: slug.to_string(),
        },
        lock,
        header,
        state,
    ))
}

/// Read the save of the world `slug` under `root` and run every check
/// [`open_world`] runs, without taking its lock.
///
/// Refuses a header of another schema tag or naming a start role
/// `content` does not hold, and a state file that is missing, corrupt, of
/// another generation, or holds a record [`read_state`] refuses: a saved
/// content reference `content` does not resolve
/// ([`WorldRefusal::Reference`]) or a record no session wrote. Reads the
/// whole state, so run it off the main thread; the Load list does, before
/// the player can pick the world.
pub fn check_world(root: &Path, slug: &str, content: &SaveContent) -> Result<(), WorldRefusal> {
    check_slug(slug)?;
    let path = root.join(slug);
    let header = read_header(&path, &content.roles)?;
    read_state(&path, &header, content).map(drop)
}

/// Read and check the state file `header` names in the world folder `path`.
///
/// Every check routes its fault through one [`ReadFault`]: a content
/// reference `content` does not resolve refuses as
/// [`WorldRefusal::Reference`], an unregistered scenario as
/// [`WorldRefusal::Scenario`], and any other fault as
/// [`WorldRefusal::Unreadable`]. Nothing is written.
fn read_state(
    path: &Path,
    header: &WorldSaveHeader,
    content: &SaveContent,
) -> Result<WorldSaveState, WorldRefusal> {
    let state_name = state_file(header.generation);
    let text = std::fs::read_to_string(path.join(&state_name))
        .map_err(|e| WorldRefusal::Unreadable(format!("{state_name}: {e}")))?;
    let state: WorldSaveState =
        ron::from_str(&text).map_err(|error| unreadable(&state_name, &error))?;
    if state.format != header.format || state.generation != header.generation {
        return Err(WorldRefusal::Unreadable(format!(
            "{state_name} is schema {} generation {}; {HEADER_FILE} names schema {} generation {}",
            state.format, state.generation, header.format, header.generation
        )));
    }
    check_state(&state, header, content).map_err(|fault| match fault {
        ReadFault::Reference(reference) => WorldRefusal::Reference(reference),
        ReadFault::Scenario(saved) => WorldRefusal::Scenario { saved },
        ReadFault::Invalid(fault) => WorldRefusal::Unreadable(format!("{state_name}: {fault}")),
    })?;
    Ok(state)
}

/// Every check [`read_state`] runs on a parsed `state`, in order; the first
/// fault refuses.
fn check_state(
    state: &WorldSaveState,
    header: &WorldSaveHeader,
    content: &SaveContent,
) -> Result<(), ReadFault> {
    let SaveContent {
        packs,
        roles,
        items,
        scenarios,
        designs,
        recipes,
        consumables,
        encounters,
        research,
        styles,
        asteroids,
        jobs,
        music,
        assets,
    } = content;
    state
        .player
        .view
        .validate()
        .map_err(|e| format!("camera view: {e}"))?;
    for (index, transient) in state.transients.iter().enumerate() {
        transient
            .validate()
            .map_err(|e| format!("transient {index}: {e}"))?;
    }
    check_saved_ids(state).map_err(|fault| fault.to_string())?;
    check_saved_descriptors(state)?;
    // The linker puts each effective section in its winning pack only.
    let sections = GameSections(
        packs
            .packs
            .iter()
            .flat_map(|pack| pack.sections.iter().cloned())
            .collect(),
    );
    references::check_saved_ship_designs(state, designs, &sections)?;
    check_saved_dock_ports(state, designs, &sections)?;
    section_codes::check_section_codes(state, designs, &sections)?;
    check_saved_clock(state)?;
    check_saved_start(state)?;
    state
        .scenario
        .comms
        .validate(state.scenario.story.len())
        .map_err(|fault| format!("comms display: {fault}"))?;
    state.chart.validate()?;
    state.jobs.validate()?;
    state.postings.validate(state.clock.play_seconds)?;
    state.station_visits.validate(state.clock.play_seconds)?;
    check_saved_visits(state)?;
    check_saved_assignments(state)?;
    check_saved_ledgers(state)?;
    check_saved_ledger_catalogs(state, items, recipes)?;
    check_saved_refurbishment(state, designs, items)?;
    state.relations.validate(state.clock.play_seconds)?;
    // `read_header` refused a role the catalog does not hold.
    let role = roles.get_role(&header.role);
    let goal_steps = role.map_or(&[][..], |role| &role.goal.steps);
    state
        .goal
        .validate(
            goal_steps.iter().map(|step| &step.id),
            state.clock.play_seconds,
        )
        .map_err(|fault| match fault {
            GoalRecordFault::UnknownStep(step) => UnresolvedReference::new(
                SavedReferenceType::GoalStep,
                step,
                format!("the goal record of role '{}'", header.role),
            )
            .into(),
            GoalRecordFault::Invalid(fault) => ReadFault::Invalid(fault),
        })?;
    state
        .encounters
        .validate(encounters, state.clock.play_seconds)
        .map_err(|fault| match fault {
            EncountersFault::UnknownDesign(design) => UnresolvedReference::new(
                SavedReferenceType::EncounterDesign,
                design,
                "the live encounter",
            )
            .into(),
            EncountersFault::Invalid(fault) => ReadFault::Invalid(fault),
        })?;
    check_saved_encounters(state)?;
    check_saved_fleet(state)?;
    check_saved_controls(state)?;
    check_saved_items(state, items)?;
    check_saved_looks(state, styles)?;
    check_saved_asteroids(state, asteroids)?;
    check_saved_research(state, research)?;
    check_saved_stock(state, items)?;
    check_saved_rcs(state, designs)?;
    let scenario_id = &state.scenario.scenario_id;
    let Some(scenario_once) = scenarios.scenarios.get(scenario_id) else {
        return Err(ReadFault::Scenario(scenario_id.clone()));
    };
    let no_repairs = ItemUseRules::new();
    check_saved_jobs(
        state,
        designs,
        recipes,
        consumables.get(scenario_id).unwrap_or(&no_repairs),
    )?;
    references::check_saved_job_designs(state, jobs)?;
    references::check_saved_music(state, music)?;
    interface::validate_interface_designs(&state.interface, items, recipes, research)?;
    let no_world_handlers = BTreeSet::new();
    let world_handlers = if scenarios.session_scenarios.contains(scenario_id) {
        &scenarios.global_once
    } else {
        &no_world_handlers
    };
    check_saved_spent_handlers(state, scenario_once, world_handlers)?;
    // Last: a save of a mod the game no longer loads names its content ids
    // first, and those refusals say more than the files they would load.
    assets::check_saved_asset_files(state, assets)
}

/// A saved run lists a spent handler by its authored `once` id: a scenario
/// handler by a `once` id of the saved scenario, a global handler by a `once`
/// id in the loaded `.nova` global handlers. A miss is a handler the loaded
/// content no longer has, so the run's progress cannot be placed: the save
/// is refused and left as it is, never rewritten.
fn check_saved_spent_handlers(
    state: &WorldSaveState,
    scenario_once: &BTreeSet<HandlerDesignId>,
    global_once: &BTreeSet<HandlerDesignId>,
) -> Result<(), ReadFault> {
    let saved = &state.scenario;
    if let Some(id) = saved
        .spent_handlers
        .iter()
        .find(|id| !scenario_once.contains(*id))
    {
        return Err(UnresolvedReference::new(
            SavedReferenceType::ScenarioHandler,
            id,
            format!("the spent handlers of scenario '{}'", saved.scenario_id),
        )
        .into());
    }
    match saved
        .spent_global_handlers
        .iter()
        .find(|id| !global_once.contains(*id))
    {
        Some(id) => Err(UnresolvedReference::new(
            SavedReferenceType::GlobalHandler,
            id,
            "the spent global handlers",
        )
        .into()),
        None => Ok(()),
    }
}

/// The player's saved controls, the fleet's saved orders and the interface
/// record hold readings a session wrote and name only what the save keeps:
/// a body by a saved or generated id, a saved canister or transient, a
/// saved escort and station, a section of a saved ship or station, a
/// charted station and a held job. A save checks before it writes;
/// Load checks on open, so a save whose lock, order or dock lost its target
/// refuses rather than drop it.
fn check_saved_controls(state: &WorldSaveState) -> Result<(), String> {
    let mut ships: BTreeMap<&str, &FrozenShip> = state
        .player
        .controlled_ship()
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    ships.extend(
        state
            .player
            .fleet
            .iter()
            .map(|escort| (escort.id.0.as_str(), &escort.ship)),
    );
    let mut bodies = BTreeSet::new();
    let mut stations = BTreeSet::new();
    let mut parked = BTreeMap::new();
    let mut canisters = HashSet::new();
    for body in state
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
    {
        if let Some(id) = body.id() {
            bodies.insert(id);
        }
        match (body.id(), body.body()) {
            (Some(id), FrozenBodyType::Ship(ship)) => {
                ships.insert(id, ship);
            }
            (Some(id), FrozenBodyType::Station(station, _)) => {
                ships.insert(id, station.ship());
                stations.insert(id);
                parked.insert(id, station.parked().len());
            }
            (_, FrozenBodyType::Canister(canister)) => {
                canisters.insert(canister.id());
            }
            _ => {}
        }
    }
    let body = |id: &str| bodies.contains(id) || ships.contains_key(id);
    let canister = |id: CargoCanisterRuntimeId| canisters.contains(&id);
    let section =
        |ship: &str, section: &str| ships.get(ship).map(|frozen| frozen.has_section(section));
    let controlled = state.player.controlled_id();
    state.player.controls.validate(
        &controlled,
        &controls::SavedReferents {
            body: &body,
            canister: &canister,
            section: &section,
            transients: state.transients.len(),
            chart: &state.chart,
        },
    )?;
    let escort = |id: &str| state.player.fleet.iter().any(|escort| escort.id.0 == id);
    let station = |id: &str| stations.contains(id);
    fleet_orders::validate_fleet_orders(
        &state.player.fleet_orders,
        &fleet_orders::SavedFleetReferents { escort: &escort },
    )?;
    let ship = |id: &str| ships.contains_key(id) && !stations.contains(id);
    ship_orders::validate_ship_orders(
        &state.ship_orders,
        &ship_orders::SavedShipReferents {
            ship: &ship,
            station: &station,
            body: &body,
            section: &section,
        },
    )?;
    let flown = |id: &str| ship(id) || controlled == id || escort(id);
    dock_forecasts::validate_dock_forecasts(&state.dock_forecasts, &flown)?;
    let own = |id: &str| ship(id) || escort(id);
    let target = |what: &str, target: &SavedTargetRef| match target {
        SavedTargetRef::Body(SavedBodyRef(id))
            if body(&id.0) || controlled == id.0 || escort(&id.0) =>
        {
            Ok(())
        }
        SavedTargetRef::Canister(id) if canister(*id) => Ok(()),
        SavedTargetRef::Transient(index) if *index < state.transients.len() => Ok(()),
        _ => Err(format!("{what} {target:?} is not saved")),
    };
    ship_legs::validate_ship_legs(&state.ship_legs, &own, &target)?;
    // A contact names every body in reach, a regenerated planet by the id
    // the generator mints and a parked hull by its station, whose record
    // keeps its park order.
    let contact_body = |what: &str, saved: &SavedTargetRef| match saved {
        SavedTargetRef::Body(SavedBodyRef(id))
        | SavedTargetRef::Parked {
            station: SavedBodyRef(id),
            ..
        } if id.0.parse::<GeneratedBodyId>().is_ok() => Ok(()),
        SavedTargetRef::Parked { station, .. } => {
            target(what, &SavedTargetRef::Body(station.clone()))
        }
        other => target(what, other),
    };
    contacts::validate_contacts(&state.contacts, &contact_body)?;
    let clouds: HashSet<String> = state
        .sectors
        .iter()
        .filter_map(|(_, record)| match record {
            FrozenSector::Visited(visited) => Some(visited.clouds()),
            _ => None,
        })
        .flatten()
        .map(|cloud| cloud.id.to_string())
        .collect();
    let query_body = |what: &str, saved: &SavedTargetRef| match saved {
        // A cloud's colliders are spawned again from its cell's record.
        SavedTargetRef::Body(SavedBodyRef(id)) if clouds.contains(&id.0) => Ok(()),
        // Planet colliders are regenerated with the window, not in the ledger.
        SavedTargetRef::Body(SavedBodyRef(id))
            if id.0.parse::<GeneratedBodyId>().is_ok_and(|id| {
                id.stem.starts_with("cluster_") && id.stem.ends_with("_parent")
            }) =>
        {
            Ok(())
        }
        SavedTargetRef::Parked { station, index } => {
            if parked
                .get(station.0 .0.as_str())
                .is_some_and(|count| index < count)
            {
                Ok(())
            } else {
                Err(format!("{what} {saved:?} is not saved"))
            }
        }
        other => target(what, other),
    };
    collider_queries::validate_collider_queries(
        &state.collider_queries,
        &state.sectors,
        &query_body,
    )?;
    let picked = |id: &str| body(id) || escort(id);
    interface::validate_interface(
        &state.interface,
        &interface::SavedInterfaceReferents {
            body: &picked,
            ledgers: &state.ledgers,
            relations: &state.relations,
        },
    )
}

/// The saved fleet fits the fleet: at most one escort on each of
/// [`FLEET_SIDES`], and no other side; a hired escort's shift is timed by a
/// finite clock and lasts a while. A save checks before it writes; Load
/// checks on open, as a thaw would otherwise fly two escorts on one slot.
fn check_saved_fleet(state: &WorldSaveState) -> Result<(), String> {
    let mut held: Vec<Vec3> = Vec::new();
    for escort in &state.player.fleet {
        if let Some(contract) = &escort.contract {
            if !(contract.ends_at.is_finite()
                && contract.shift_seconds.is_finite()
                && contract.shift_seconds > 0.0)
            {
                return Err(format!(
                    "the escort '{}' is hired by no finite shift: {contract:?}",
                    escort.id.0
                ));
            }
        }
        if !FLEET_SIDES.contains(&escort.side) {
            return Err(format!(
                "the escort '{}' holds the side {:?}, which is no fleet slot",
                escort.id.0, escort.side
            ));
        }
        if held.contains(&escort.side) {
            return Err(format!(
                "the escort '{}' holds the side {:?} another escort holds",
                escort.id.0, escort.side
            ));
        }
        held.push(escort.side);
    }
    Ok(())
}

/// The encounter record and the jobs agree with each other and with the
/// ledger.
///
/// Every held hail job has its caller on the live encounter: the director
/// ends the record only with the job, and the travel clock counts no
/// second while a hail job is held, so a held hail job with no record
/// would stop every later encounter.
///
/// Every body of the live encounter is a ship the save holds: the director
/// puts each in a live cell, and a save records every cell the window held
/// live and every frozen one, so a body the save lacks names nothing a Load
/// could thaw. A ship held back by the observer counts, by its generated id.
/// A destroyed body is off the record before the save reads it
/// (`encounters::drop_lost_bodies`), so a fight in progress passes.
pub(crate) fn check_saved_encounters(state: &WorldSaveState) -> Result<(), String> {
    let live = state.encounters.live.as_ref();
    let orphaned = state.jobs.held().iter().find(|job| {
        job.id.is_hail() && live.is_none_or(|live| !live.bodies.contains(&job.id.poster))
    });
    if let Some(job) = orphaned {
        return Err(format!(
            "the hail job '{}' is held but no live encounter names its caller '{}'",
            job.id, job.id.poster
        ));
    }
    let Some(live) = live else {
        return Ok(());
    };
    let ships: BTreeSet<&str> = state
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
        .filter(|body| {
            matches!(
                body.body(),
                FrozenBodyType::Ship(_) | FrozenBodyType::PendingShip { .. }
            )
        })
        .filter_map(|body| body.id())
        .collect();
    match live
        .bodies
        .iter()
        .find(|body| !ships.contains(body.to_string().as_str()))
    {
        Some(lost) => Err(format!(
            "the live encounter '{}' names the body '{lost}', which is no ship the save holds",
            live.design
        )),
        None => Ok(()),
    }
}

/// Every pending station visit names a ship and a station the save holds. A
/// visit binds bodies in a live cell, and a save records every cell the
/// window held live, so a pending visit at a body the save lacks names
/// nothing a Load could thaw. A ship held back by the observer counts, by its
/// generated id.
fn check_saved_visits(state: &WorldSaveState) -> Result<(), String> {
    if state.station_visits.pending_visits().next().is_none() {
        return Ok(());
    }
    let mut ships = BTreeSet::new();
    let mut stations = BTreeSet::new();
    for body in state
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
    {
        let Some(id) = body.id() else {
            continue;
        };
        match body.body() {
            FrozenBodyType::Ship(_) | FrozenBodyType::PendingShip { .. } => {
                ships.insert(id);
            }
            FrozenBodyType::Station(..) | FrozenBodyType::PendingStation { .. } => {
                stations.insert(id);
            }
            _ => {}
        }
    }
    for visit in state.station_visits.pending_visits() {
        if !ships.contains(visit.id.ship.to_string().as_str()) {
            return Err(format!(
                "the station visit '{}' is pending for no saved ship",
                visit.id
            ));
        }
        if !stations.contains(visit.station.to_string().as_str()) {
            return Err(format!(
                "the station visit '{}' is pending at '{}', which is no saved station",
                visit.id, visit.station
            ));
        }
    }
    Ok(())
}

/// Every saved station worker, hired escorts in the fleet included, works
/// for a saved station. A trader may
/// freeze in its market's cell, away from its station's, but a station's
/// cell, once generated, is always in the save, and a lost station strips
/// its workers' assignments. A worker whose station is in no record is a
/// save this build cannot drive, so the Load refuses it rather than fly the
/// worker home to nothing. Every saved ship's helm record is checked on the
/// same pass ([`check_helm`]).
pub(crate) fn check_saved_assignments(state: &WorldSaveState) -> Result<(), String> {
    let mut stations = BTreeSet::new();
    let mut workers = Vec::new();
    for body in state
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
    {
        match body.body() {
            FrozenBodyType::Station(..) | FrozenBodyType::PendingStation { .. } => {
                if let Some(id) = body.id() {
                    stations.insert(id.to_string());
                }
            }
            FrozenBodyType::Ship(ship) => {
                check_worker_run(ship, body.id().unwrap_or_default())?;
                check_helm(ship, body.id().unwrap_or_default())?;
                if let Some(assignment) = ship.assignment() {
                    workers.push((body.id().unwrap_or_default(), assignment));
                }
            }
            FrozenBodyType::PendingShip(ship) => {
                if let Some(assignment) = &ship.assignment {
                    workers.push((body.id().unwrap_or_default(), assignment));
                }
            }
            _ => {}
        }
    }
    // A hired escort keeps its station's assignment in the fleet.
    for escort in &state.player.fleet {
        check_worker_run(&escort.ship, &escort.id.0)?;
        check_helm(&escort.ship, &escort.id.0)?;
        if let Some(assignment) = escort.ship.assignment() {
            workers.push((escort.id.0.as_str(), assignment));
        }
    }
    for (worker, assignment) in workers {
        if !stations.contains(&assignment.station.to_string()) {
            return Err(format!(
                "the worker '{worker}' works for '{}', which is no saved station",
                assignment.station
            ));
        }
    }
    Ok(())
}

/// A ship's saved Move order and cruise cap are ones a helm wrote
/// ([`FrozenShip::validate_helm`]): a thaw would otherwise fly a mark no
/// session set, or panic on the cap.
fn check_helm(ship: &FrozenShip, owner: &str) -> Result<(), String> {
    ship.validate_helm()
        .map_err(|fault| format!("the ship '{owner}' helm: {fault}"))
}

/// A worker's run progress rides with its assignment, and its times are
/// finite: the driver writes both together and no session writes another.
fn check_worker_run(ship: &FrozenShip, worker: &str) -> Result<(), String> {
    match (ship.assignment(), ship.worker_run()) {
        (Some(_), Some(progress)) => progress
            .validate()
            .map_err(|fault| format!("the worker '{worker}' run progress: {fault}")),
        (None, None) => Ok(()),
        (Some(_), None) => Err(format!(
            "the worker '{worker}' carries an assignment with no run progress"
        )),
        (None, Some(_)) => Err(format!(
            "the ship '{worker}' carries run progress with no assignment"
        )),
    }
}

/// Every saved ledger books a saved owned station and every saved owned
/// station has one; every worker on a ledger is a saved ship, in a cell or
/// the one the player controls, assigned to that station; no ledger stamp
/// is ahead of the clock or past finite.
pub(crate) fn check_saved_ledgers(state: &WorldSaveState) -> Result<(), String> {
    let mut owned = BTreeSet::new();
    let mut assigned = BTreeMap::new();
    for body in state
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
    {
        match body.body() {
            FrozenBodyType::Station(station, _) if station.owned() => {
                owned.extend(body.id().map(str::to_string));
            }
            FrozenBodyType::Ship(ship) => {
                if let (Some(id), Some(assignment)) = (body.id(), ship.assignment()) {
                    assigned.insert(id.to_string(), assignment.station.to_string());
                }
            }
            _ => {}
        }
    }
    // A worker the player controls is saved in the player's record, not in
    // a cell, and stays on its station's books.
    if let Some((id, ship)) = state.player.controlled_ship() {
        if let Some(assignment) = ship.assignment() {
            assigned.insert(id.to_string(), assignment.station.to_string());
        }
    }
    let now = state.clock.play_seconds;
    for (station, ledger) in state.ledgers.iter() {
        let station = station.to_string();
        if !owned.remove(&station) {
            return Err(format!(
                "the ledger of '{station}' books no saved station the player owns"
            ));
        }
        if !(ledger.settled_at.is_finite() && ledger.settled_at <= now) {
            return Err(format!(
                "the ledger of '{station}' is settled to {} s, past the clock's {now} s",
                ledger.settled_at
            ));
        }
        for (worker, record) in &ledger.workers {
            if assigned.get(&worker.to_string()) != Some(&station) {
                return Err(format!(
                    "the ledger of '{station}' books the worker '{worker}', which is no saved \
                     ship assigned to it"
                ));
            }
            if record.busy_until.is_some_and(|until| !until.is_finite())
                || record
                    .run
                    .as_ref()
                    .is_some_and(|run| !(run.seconds.is_finite() && run.seconds >= 0.0))
            {
                return Err(format!(
                    "the ledger of '{station}' times the worker '{worker}' by no finite clock"
                ));
            }
        }
    }
    if let Some(station) = owned.into_iter().next() {
        return Err(format!(
            "the station '{station}' is the player's but has no ledger"
        ));
    }
    Ok(())
}

/// Every item a saved ledger keeps or remembers a market by, every recipe
/// its line makes and every ore a saved miner picked is in the loaded
/// catalogs.
fn check_saved_ledger_catalogs(
    state: &WorldSaveState,
    items: &GameItems,
    recipes: &GameRecipes,
) -> Result<(), ReadFault> {
    for (station, ledger) in state.ledgers.iter() {
        let remembered = ledger
            .markets
            .values()
            .flat_map(|memory| memory.stock.keys().chain(memory.market.target.keys()));
        let mined = ledger.workers.values().flat_map(|record| {
            let run = match record.run.as_ref().map(|run| &run.work) {
                Some(crate::station_ledger::AbstractWorkType::Mine { ore, .. }) => Some(ore),
                _ => None,
            };
            let picked = match &record.ore {
                MineOreType::Ore(ore) => Some(ore),
                MineOreType::Nearest => None,
            };
            run.into_iter().chain(picked)
        });
        if let Some(item) = ledger
            .keep
            .keys()
            .chain(remembered)
            .chain(mined)
            .find(|item| items.get(item).is_none())
        {
            return Err(UnresolvedReference::new(
                SavedReferenceType::Item,
                item,
                format!("the ledger of '{station}'"),
            )
            .into());
        }
        if ledger.slots.is_empty() {
            return Err(ReadFault::Invalid(format!(
                "the ledger of '{station}' runs no production slot; a ledger runs at least one"
            )));
        }
        if let Some(recipe) = ledger
            .slots
            .iter()
            .filter_map(|slot| slot.make.as_ref())
            .find(|id| recipes.get(id).is_none())
        {
            return Err(UnresolvedReference::new(
                SavedReferenceType::Recipe,
                recipe,
                format!("the ledger of '{station}'"),
            )
            .into());
        }
    }
    Ok(())
}

/// The saved starting station stands somewhere: its position and its spawn
/// point are finite. Load checks on open: the jobs board compares its id,
/// and the spawn pose is read only by a fresh start, so a hand-edited save
/// with a non-finite point must refuse here rather than carry one. The
/// game's own writer copies the session's pick.
fn check_saved_start(state: &WorldSaveState) -> Result<(), String> {
    let start = &state.start;
    if !start.position.get().is_finite() || !start.spawn.get().is_finite() {
        return Err(format!(
            "the starting station '{}' stands at {:?} with its spawn at {:?}, which no \
             generation placed",
            start.id,
            start.position.get(),
            start.spawn.get()
        ));
    }
    Ok(())
}

/// The saved clock is a reading the play-time clock wrote (finite, at least
/// zero), every ledger body froze at or before it, every frozen trader
/// prices by role preferences `price` accepts (each finite and at least
/// zero, their sum above zero:
/// [`TraderMarket::validate`](nova_gameplay::prelude::TraderMarket::validate)).
/// Runs before the stamp checks that read the clock.
/// Load checks on open: a thaw asserts its stamp against the clock
/// (`WorldClock::elapsed_since`) and the first trade asserts the preference
/// sum (`nova_gameplay::market::price`). A hand-edited save must refuse here
/// rather than panic there. The game's own writer stamps from the
/// live clock and freezes the market the generator drew, so it never
/// produces one.
fn check_saved_clock(state: &WorldSaveState) -> Result<(), String> {
    let clock = state.clock.play_seconds;
    if !clock.is_finite() || clock < 0.0 {
        return Err(format!(
            "the clock reads {clock} s of play, which no session wrote"
        ));
    }
    let check_held_market = |market: Option<&TraderMarket>, owner: &str| -> Result<(), String> {
        market.map_or(Ok(()), |market| {
            market
                .validate()
                .map_err(|fault| format!("{owner} prices by {fault}"))
        })
    };
    let check_market = |ship: &FrozenShip, owner: &str| check_held_market(ship.market(), owner);
    if let Some((id, ship)) = state.player.controlled_ship() {
        check_market(ship, &format!("the player ship '{id}'"))?;
    }
    for escort in &state.player.fleet {
        check_market(&escort.ship, &format!("the escort '{}'", escort.id.0))?;
    }
    for (coord, record) in state.sectors.iter() {
        for body in record.each_body() {
            let owner = match body.id() {
                Some(id) => format!("'{id}'"),
                None => format!("a body in sector {coord}"),
            };
            let frozen_at = body.frozen_at();
            if !frozen_at.is_finite() || frozen_at < 0.0 || frozen_at > clock {
                return Err(format!(
                    "{owner} froze at {frozen_at} s of play, which the clock at {clock} s never \
                     wrote"
                ));
            }
            match body.body() {
                FrozenBodyType::Ship(ship) => check_market(ship, &owner)?,
                FrozenBodyType::Station(station, _) => {
                    // An owned station runs owner services without trade
                    // data; a living faction station trades.
                    if !station.ship().is_derelict()
                        && !station.owned()
                        && station.ship().market().is_none()
                    {
                        return Err(format!("the living station {owner} prices by no market"));
                    }
                    check_market(station.ship(), &owner)?;
                    station
                        .pdc_reserve()
                        .validate()
                        .map_err(|fault| format!("{owner}: {fault}"))?;
                    for parked in station.parked() {
                        let name = parked.name();
                        check_market(parked.ship(), &format!("'{name}' parked at {owner}"))?;
                    }
                }
                FrozenBodyType::PendingShip(ship) => {
                    check_held_market(ship.market.as_ref(), &owner)?;
                }
                FrozenBodyType::PendingStation(station) => {
                    check_held_market(station.market.as_ref(), &owner)?;
                }
                FrozenBodyType::Asteroid(_)
                | FrozenBodyType::Canister(_)
                | FrozenBodyType::WreckFragment(_)
                | FrozenBodyType::OreDrop(_) => {}
            }
        }
    }
    Ok(())
}

/// Every item id the saved state holds is in `items`: the player's and its
/// hull strip's, its research's kept units and banked time, every ledger
/// body's, every chart summary's, held job's and pickup notice's. A save
/// checks before it writes, and Load checks the same way: an item a changed or missing mod
/// no longer holds refuses as a missing [`SavedReferenceType::Item`].
fn check_saved_items(state: &WorldSaveState, items: &GameItems) -> Result<(), ReadFault> {
    let unknown = |mut ids: &mut dyn Iterator<Item = &ItemDesignId>| {
        Iterator::find(&mut ids, |item| items.get(item).is_none()).cloned()
    };
    let refuse = |item: ItemDesignId, holder: String| {
        Err(UnresolvedReference::new(SavedReferenceType::Item, item, holder).into())
    };
    if let Some((id, ship)) = state.player.controlled_ship() {
        if let Some(item) = unknown(&mut ship.item_ids()) {
            return refuse(item, format!("the player ship '{id}'"));
        }
    }
    if let Some(item) = unknown(&mut state.player.controls.item_ids()) {
        return refuse(item, "the player's hull strip".to_string());
    }
    for escort in &state.player.fleet {
        if let Some(item) = unknown(&mut escort.ship.item_ids()) {
            return refuse(item, format!("the escort '{}'", escort.id.0));
        }
    }
    if let Some(item) = unknown(&mut state.research.item_ids()) {
        return refuse(item, "the player's research".to_string());
    }
    if let Some(item) = unknown(&mut state.chart.item_ids()) {
        return refuse(item, "the chart".to_string());
    }
    if let Some(item) = unknown(&mut state.jobs.item_ids()) {
        return refuse(item, "a held job".to_string());
    }
    if let Some(item) = unknown(&mut state.postings.item_ids()) {
        return refuse(item, "a posted offer".to_string());
    }
    let mut pickup_items = state
        .player
        .controls
        .shown
        .notices
        .iter()
        .filter_map(|notice| match &notice.line {
            shown::SavedNoticeLineType::Pickup { item, .. } => Some(item),
            shown::SavedNoticeLineType::Text { .. } => None,
        });
    if let Some(item) = unknown(&mut pickup_items) {
        return refuse(item, "a pickup notice".to_string());
    }
    for (coord, record) in state.sectors.iter() {
        for body in record.each_body() {
            let found = match body.body() {
                FrozenBodyType::Asteroid(rock) => unknown(&mut rock.item_ids()),
                FrozenBodyType::Ship(ship) => unknown(&mut ship.item_ids()),
                FrozenBodyType::Station(station, _) => unknown(&mut station.item_ids()),
                FrozenBodyType::PendingShip(ship) => unknown(&mut ship.item_ids()),
                FrozenBodyType::PendingStation(station) => unknown(&mut station.item_ids()),
                FrozenBodyType::Canister(canister) => unknown(&mut canister.item_ids()),
                FrozenBodyType::WreckFragment(fragment) => unknown(&mut fragment.item_ids()),
                FrozenBodyType::OreDrop(drop) => unknown(&mut drop.item_ids()),
            };
            let Some(item) = found else {
                continue;
            };
            let owner = match (body.id(), body.body()) {
                (Some(id), _) => format!("'{id}'"),
                (None, FrozenBodyType::Canister(canister)) => {
                    format!("the canister {}", canister.id().0)
                }
                (None, _) => format!("a body in sector {coord}"),
            };
            return refuse(item, owner);
        }
    }
    Ok(())
}

/// Load checks every saved rock against the current design catalog before
/// any cell thaws. A missing design or mismatched look is invalid; a known
/// design without a reward handler is valid.
fn check_saved_asteroids(
    state: &WorldSaveState,
    asteroids: &KnownAsteroidDesigns,
) -> Result<(), ReadFault> {
    for (coord, record) in state.sectors.iter() {
        for body in record.each_body() {
            let FrozenBodyType::Asteroid(rock) = body.body() else {
                continue;
            };
            let owner = || {
                body.id().map_or_else(
                    || format!("a rock in sector {coord}"),
                    |id| format!("the rock '{id}'"),
                )
            };
            let design = rock.design();
            match asteroids.kind(design) {
                None => {
                    return Err(UnresolvedReference::new(
                        SavedReferenceType::AsteroidDesign,
                        design.as_str(),
                        owner(),
                    )
                    .into());
                }
                Some(kind) if kind != rock.kind() => {
                    return Err(ReadFault::Invalid(format!(
                        "{} shades as kind '{}', but its asteroid '{}' is kind '{}'",
                        owner(),
                        rock.kind(),
                        design.as_str(),
                        kind
                    )));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}

/// Every style and faction palette a saved hull, wreck fragment or
/// transient wears is in `styles`, in every saved cell: the player ship, its
/// escorts, ships, stations with their docked visitors and parked hulls,
/// wreck fragments, shed fixtures and detached pieces. A skin resolves its
/// look by these ids and panics on a miss (`ShipStyle::resolve`), so Load
/// refuses a look the current content lacks before anything thaws, rather
/// than when its cell later streams in. Only the read path checks: a live
/// hull resolved its look against the same loaded styles as it spawned.
fn check_saved_looks(state: &WorldSaveState, styles: &GameStyles) -> Result<(), ReadFault> {
    let missing = |style: Option<&String>, palette: Option<&ShipPaletteConfig>| {
        if let Some(style) = style.filter(|style| styles.get_style(style).is_none()) {
            return Some((SavedReferenceType::Style, style.clone()));
        }
        palette
            .filter(|palette| styles.get_palette(&palette.id).is_none())
            .map(|palette| (SavedReferenceType::FactionPalette, palette.id.to_string()))
    };
    let hull =
        |ship: &FrozenShip| missing(ship.look().style.as_ref(), ship.look().palette.as_ref());
    let worn = |look: &ShipStyle| missing(look.style.as_ref(), look.palette.as_ref());
    let refuse = |owner: String, (family, id): (SavedReferenceType, String)| {
        Err(UnresolvedReference::new(family, id, owner).into())
    };
    if let Some((id, ship)) = state.player.controlled_ship() {
        if let Some(look) = hull(ship) {
            return refuse(format!("the player ship '{id}'"), look);
        }
    }
    for escort in &state.player.fleet {
        if let Some(look) = hull(&escort.ship) {
            return refuse(format!("the escort '{}'", escort.id.0), look);
        }
    }
    for (coord, record) in state.sectors.iter() {
        for body in record.each_body() {
            let owner = || {
                body.id().map_or_else(
                    || format!("a body in sector {coord}"),
                    |id| format!("'{id}'"),
                )
            };
            let found = match body.body() {
                FrozenBodyType::Ship(ship) => hull(ship).map(|look| (owner(), look)),
                FrozenBodyType::Station(station, _) => hull(station.ship())
                    .map(|look| (owner(), look))
                    .or_else(|| {
                        station.parked().iter().find_map(|parked| {
                            hull(parked.ship())
                                .map(|look| (format!("the parked hull '{}'", parked.id()), look))
                        })
                    }),
                FrozenBodyType::WreckFragment(fragment) => {
                    fragment.style().and_then(worn).map(|look| (owner(), look))
                }
                FrozenBodyType::PendingShip(ship) => missing(
                    ship.spawn.look.style.as_ref(),
                    ship.spawn.look.palette.as_ref(),
                )
                .map(|look| (owner(), look)),
                FrozenBodyType::PendingStation(station) => missing(
                    station.spawn.look.style.as_ref(),
                    station.spawn.look.palette.as_ref(),
                )
                .map(|look| (owner(), look)),
                FrozenBodyType::Asteroid(_)
                | FrozenBodyType::Canister(_)
                | FrozenBodyType::OreDrop(_) => None,
            };
            if let Some((owner, look)) = found {
                return refuse(owner, look);
            }
        }
    }
    for (index, transient) in state.transients.iter().enumerate() {
        let look = match &transient.body {
            FrozenTransientType::ShedFixture(shed) => worn(&shed.style),
            FrozenTransientType::DetachedPiece(piece) => worn(piece.style()),
            FrozenTransientType::Round(_)
            | FrozenTransientType::Torpedo(_)
            | FrozenTransientType::RockChunk(_) => None,
        };
        if let Some(look) = look {
            return refuse(format!("transient {index}"), look);
        }
    }
    Ok(())
}

/// Every saved station's own research set names nodes the merged `research`
/// tree holds, the root among them. A need the content added after the save
/// is not refused: the station runtime reads only the held set, so a held
/// node stays held. The player's research is one the tree holds
/// ([`PlayerResearch::fault`]) and it settled no later than the saved play
/// clock, so a Load banks no time the save did not hold. The saved grants
/// are that world's start terms: a later change to the role's grants applies
/// to new worlds only. A grant is held alone: no prerequisite of it is read
/// as done. A save checks before it writes, and Load checks the same way. A
/// node the tree lacks, as from a mod the game no longer loads, refuses as a
/// missing [`SavedReferenceType::ResearchNode`] with its holder, never
/// dropped: the thaw derives the station's catalogue from it. Any other
/// fault refuses as invalid.
fn check_saved_research(
    state: &WorldSaveState,
    research: &GameResearchTree,
) -> Result<(), ReadFault> {
    let refuse = |fault: HeldResearchFault, holder: String| match fault {
        HeldResearchFault::Unknown(node) => {
            UnresolvedReference::new(SavedReferenceType::ResearchNode, node, holder).into()
        }
        HeldResearchFault::Invalid(fault) => ReadFault::Invalid(format!("{holder} {fault}")),
    };
    for (coord, record) in state.sectors.iter() {
        for body in record.each_body() {
            let owner = body.id().map_or_else(
                || format!("a station in sector {coord}"),
                |id| format!("'{id}'"),
            );
            let listed;
            let held = match body.body() {
                FrozenBodyType::Station(station, _) => &station.research().0,
                // `check_saved_descriptors` refused a catalog design.
                FrozenBodyType::PendingStation(station) => {
                    let nodes = &station.design().research;
                    listed = nodes.iter().cloned().collect::<BTreeSet<_>>();
                    if listed.len() != nodes.len() {
                        return Err(ReadFault::Invalid(format!(
                            "the held station {owner} lists a research node twice"
                        )));
                    }
                    &listed
                }
                _ => continue,
            };
            if let Some(node) = held.iter().find(|node| !research.contains(node)) {
                return Err(UnresolvedReference::new(
                    SavedReferenceType::ResearchNode,
                    node,
                    format!("the station {owner}"),
                )
                .into());
            }
            if let Some(root) = research
                .starting_nodes()
                .map(|node| &node.id)
                .find(|root| !held.contains(*root))
            {
                return Err(ReadFault::Invalid(format!(
                    "the station {owner} holds no research root '{root}'; every station holds it"
                )));
            }
        }
    }
    if let Some(fault) = state.research.fault(research) {
        return Err(refuse(fault, "the player's research".to_string()));
    }
    if state.research.settled_at > state.clock.play_seconds {
        return Err(ReadFault::Invalid(format!(
            "the player's research settled at {} s, after the {} s of play the save holds",
            state.research.settled_at, state.clock.play_seconds
        )));
    }
    Ok(())
}

/// Saved inventory, storage, loose and ejection canisters, and remembered
/// markets keep stock even above an admission cap. Stock needs known items,
/// positive counts and a total that fits in `u64`.
fn check_saved_stock(state: &WorldSaveState, items: &GameItems) -> Result<(), String> {
    let check_stacks = |stacks: &mut dyn Iterator<Item = (&ItemDesignId, u32)>,
                        owner: &str|
     -> Result<(), String> {
        let mut total_g = 0u64;
        for (item, count) in stacks {
            if count == 0 {
                return Err(format!("{owner} holds a zero count of '{item}'"));
            }
            let design = items
                .get(item)
                .ok_or_else(|| format!("unknown item '{item}' held by {owner}"))?;
            total_g = total_g
                .checked_add(design.stack_mass_g(count))
                .ok_or_else(|| format!("{owner} has stock mass that exceeds u64 grams"))?;
        }
        Ok(())
    };
    let check_ejection =
        |canisters: &mut dyn Iterator<Item = &CargoCanister>, owner: &str| -> Result<(), String> {
            for canister in canisters {
                check_stacks(
                    &mut canister.stacks(),
                    &format!("an ejection canister on {owner}"),
                )?;
            }
            Ok(())
        };
    let check_hold = |ship: &FrozenShip, owner: &str| {
        check_stacks(&mut ship.inventory().stacks(), owner)?;
        check_ejection(&mut ship.ejection_canisters(), owner)
    };
    if let Some((id, ship)) = state.player.controlled_ship() {
        check_hold(ship, &format!("the player ship '{id}'"))?;
    }
    for escort in &state.player.fleet {
        check_hold(&escort.ship, &format!("the escort '{}'", escort.id.0))?;
    }
    for (station, ledger) in state.ledgers.iter() {
        for (market, memory) in &ledger.markets {
            check_stacks(
                &mut memory.stock.iter().map(|(item, &count)| (item, count)),
                &format!("the market '{market}' remembered by '{station}'"),
            )?;
        }
    }
    for (coord, record) in state.sectors.iter() {
        for body in record.each_body() {
            match body.body() {
                FrozenBodyType::Ship(ship) => {
                    let id = body
                        .id()
                        .expect("a frozen ship is a persistent body with an id");
                    check_hold(ship, &format!("'{id}'"))?;
                }
                FrozenBodyType::Station(station, _) => {
                    let id = body
                        .id()
                        .expect("a frozen station is a persistent body with an id");
                    check_hold(station.ship(), &format!("'{id}'"))?;
                    for parked in station.parked() {
                        check_hold(
                            parked.ship(),
                            &format!("'{}' parked at '{id}'", parked.name()),
                        )?;
                    }
                    check_stacks(
                        &mut station.storage().stacks(),
                        &format!("storage at '{id}'"),
                    )?;
                }
                FrozenBodyType::PendingStation(station) => check_stacks(
                    &mut station.spawn.inventory.stacks(),
                    &format!("the held station '{}'", station.id),
                )?,
                FrozenBodyType::Canister(canister) => check_stacks(
                    &mut canister.contents().stacks(),
                    &format!("the canister {}", canister.id().0),
                )?,
                FrozenBodyType::WreckFragment(fragment) => check_ejection(
                    &mut fragment.ejection_canisters(),
                    &format!("a wreck fragment in sector {coord}"),
                )?,
                FrozenBodyType::PendingShip(ship) => check_stacks(
                    &mut ship.spawn.inventory.stacks(),
                    &format!("the held ship '{}'", ship.id),
                )?,
                FrozenBodyType::Asteroid(_) | FrozenBodyType::OreDrop(_) => {}
            }
        }
    }
    Ok(())
}

/// The number of sections `source` resolves to, by `designs`: the whole
/// section list of an inline design, or the catalog design's own list for a
/// prototype reference. A spawn patch tunes a named section's config; it
/// cannot add or remove one, so the saved capacity never drifts from what
/// `designs` would resolve the ship to now. A prototype this build does not
/// load is refused here, as its thaw would panic.
fn design_section_count(
    source: &ShipDesignSource,
    designs: &GameShipDesigns,
) -> Result<usize, String> {
    match source {
        ShipDesignSource::Inline(design) => Ok(design.sections.len()),
        ShipDesignSource::Prototype { id, .. } => designs
            .get_design(id)
            .map(|prototype| prototype.design.sections.len())
            .ok_or_else(|| format!("ship design '{id}' is not loaded")),
    }
}

/// The section ids `source` resolves to, by `designs`, as
/// [`design_section_count`] counts them.
fn design_section_ids(
    source: &ShipDesignSource,
    designs: &GameShipDesigns,
) -> Result<Vec<String>, String> {
    let sections = match source {
        ShipDesignSource::Inline(design) => &design.sections,
        ShipDesignSource::Prototype { id, .. } => {
            &designs
                .get_design(id)
                .ok_or_else(|| format!("ship design '{id}' is not loaded"))?
                .design
                .sections
        }
    };
    Ok(sections.iter().map(|section| section.id.clone()).collect())
}

/// Validate authored references on open. Runtime readiness and affordability
/// are checked after restoring the joint, not trusted from the record.
fn check_saved_refurbishment(
    state: &WorldSaveState,
    designs: &GameShipDesigns,
    items: &GameItems,
) -> Result<(), ReadFault> {
    let Some(job) = &state.player.controls.refurbishment else {
        return Ok(());
    };
    if let Some(item) = job.fit.parts.keys().find(|item| items.get(item).is_none()) {
        return Err(UnresolvedReference::new(
            SavedReferenceType::Item,
            item,
            "the refurbishment fit",
        )
        .into());
    }
    let target = &job.dock.target;
    let ship = state
        .sectors
        .ship(target)
        .map(|(_, ship)| ship)
        .or_else(|| {
            state
                .sectors
                .station(target)
                .map(|(_, station)| station.ship())
        })
        .ok_or_else(|| format!("refurbishment target '{target}' is not a saved wreck"))?;
    let ids = design_section_ids(ship.design(), designs)?;
    if let Some(id) = job.fit.systems.iter().find(|id| !ids.contains(id)) {
        return Err(missing_design_section(
            ship.design(),
            id,
            format!("the refurbishment of '{target}'"),
            format!("refurbishment of '{target}' names unknown section '{id}'"),
        ));
    }
    Ok(())
}

/// A saved record names the section `section`, which the design `source`
/// resolves to lacks. A catalog design's sections are current content, so
/// the miss is a [`SavedReferenceType::DesignSection`] the loaded design
/// lacks, by `holder`. An inline design is saved whole with the hull, so
/// the miss is a record no session wrote: `invalid`.
fn missing_design_section(
    source: &ShipDesignSource,
    section: &str,
    holder: String,
    invalid: String,
) -> ReadFault {
    match source {
        ShipDesignSource::Prototype { id, .. } => UnresolvedReference::new(
            SavedReferenceType::DesignSection,
            section,
            format!("{holder}, design '{id}'"),
        )
        .into(),
        ShipDesignSource::Inline(_) => ReadFault::Invalid(invalid),
    }
}

/// Every saved repair job, rescue call, craft queue and consumable effect
/// is one a session ran: a plate job on a section the ship kept, a rebuild
/// job on a section of its design the ship lost, a rescue chain on sections
/// its design names, at most one job a section, a craft queue a Make could
/// push (every rule of `ShipCraftQueue::faults`: loaded recipes, the entry
/// and batch caps, parents after their children, enough held input for the
/// terms each step accepted at Craft, not the recipe's current ones, a job
/// label only on a top step; a ship-mode step runs on whatever the player's
/// research opens now) whose labels
/// each name a saved rebuild job of the ship, a running consumable effect of
/// a loaded consumable, and finite clocks within their spans.
/// Only the read path checks: Load runs it on open, so a job naming a
/// section the design lacks or a recipe the catalog lacks refuses the
/// world rather than drop the job or panic in its thaw or tick. The write
/// path does not: it takes every id from a live job on a section of the
/// same design or of a loaded recipe.
fn check_saved_jobs(
    state: &WorldSaveState,
    designs: &GameShipDesigns,
    recipes: &GameRecipes,
    consumables: &ItemUseRules,
) -> Result<(), ReadFault> {
    let check = |ship: &FrozenShip, owner: &str| -> Result<(), ReadFault> {
        if let Some(queue) = ship.craft_queue() {
            let faults = queue.faults(recipes);
            if let Some((step, recipe)) = faults.iter().find_map(|fault| match fault {
                CraftQueueFault::UnknownRecipe { step, recipe } => Some((step, recipe)),
                CraftQueueFault::Invalid(_) => None,
            }) {
                return Err(UnresolvedReference::new(
                    SavedReferenceType::Recipe,
                    recipe,
                    format!("craft step {step} of {owner}"),
                )
                .into());
            }
            if !faults.is_empty() {
                return Err(ReadFault::Invalid(format!(
                    "{owner} has a craft queue no session wrote: {}",
                    faults
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("; ")
                )));
            }
        }
        if let Some(running) = ship.consumable_effect() {
            let Some(design) = consumables.get(running.item.as_str()) else {
                return Err(UnresolvedReference::new(
                    SavedReferenceType::Consumable,
                    &running.item,
                    format!("the running effect of {owner}"),
                )
                .into());
            };
            // A clock at or past a duration changed content lowered is a
            // finished effect: its next tick ends it and repairs nothing.
            let duration = design.duration_secs;
            if !running.elapsed_secs.is_finite() || running.elapsed_secs < 0.0 {
                return Err(ReadFault::Invalid(format!(
                    "{owner} runs a consumable effect of '{}' at {} s of {duration} s, which no \
                     session wrote",
                    running.item, running.elapsed_secs
                )));
            }
        }
        if let Some(queue) = ship.craft_queue() {
            for step in &queue.steps {
                let Some(label) = &step.job else {
                    continue;
                };
                let rebuild = ship
                    .repair_jobs()
                    .iter()
                    .any(|job| job.section == *label && job.work == SavedRepairWorkType::Rebuild);
                if !rebuild {
                    return Err(ReadFault::Invalid(format!(
                        "{owner} has craft step {} labeled for section '{label}', which has no \
                         rebuild job",
                        step.id
                    )));
                }
            }
        }
        if ship.repair_jobs().is_empty() && ship.rescue_call().is_none() {
            return Ok(());
        }
        let ids = design_section_ids(ship.design(), designs)
            .map_err(|fault| ReadFault::Invalid(format!("{owner} names a {fault}")))?;
        let mut seen = BTreeSet::new();
        for job in ship.repair_jobs() {
            let section = job.section.as_str();
            let code = &job.code;
            if !ids.iter().any(|id| id == section) {
                return Err(missing_design_section(
                    ship.design(),
                    section,
                    format!("repair job {code} of {owner}"),
                    format!(
                        "{owner} runs repair job {code} on section '{section}', which its design \
                         lacks"
                    ),
                ));
            }
            if !seen.insert(section) {
                return Err(ReadFault::Invalid(format!(
                    "{owner} runs two repair jobs on section '{section}'"
                )));
            }
            match &job.work {
                SavedRepairWorkType::Plates {
                    queued,
                    spent,
                    elapsed_secs,
                } => {
                    if !ship.has_section(section) {
                        return Err(ReadFault::Invalid(format!(
                            "{owner} runs repair job {code} on section '{section}', which it lost"
                        )));
                    }
                    if *queued == 0 || spent >= queued {
                        return Err(ReadFault::Invalid(format!(
                            "{owner} runs plate job {code} at {spent} of {queued} plates"
                        )));
                    }
                    if !elapsed_secs.is_finite() || *elapsed_secs < 0.0 {
                        return Err(ReadFault::Invalid(format!(
                            "{owner} runs repair job {code} with invalid elapsed time {elapsed_secs} s"
                        )));
                    }
                }
                SavedRepairWorkType::Rebuild => {
                    if ship.has_section(section) {
                        return Err(ReadFault::Invalid(format!(
                            "{owner} runs rebuild job {code} on section '{section}', which it \
                             kept"
                        )));
                    }
                }
            }
        }
        if let Some(call) = ship.rescue_call() {
            if !call.elapsed_secs.is_finite()
                || call.elapsed_secs < 0.0
                || call.elapsed_secs > RESCUE_SECS
                || !call.spawn.get().is_finite()
            {
                return Err(ReadFault::Invalid(format!(
                    "{owner} carries a rescue call at {} s to {:?}, which no session wrote",
                    call.elapsed_secs,
                    call.spawn.get()
                )));
            }
            for rebuild in &call.chain {
                if !ids.contains(&rebuild.section) {
                    return Err(missing_design_section(
                        ship.design(),
                        &rebuild.section,
                        format!("the rescue call of {owner}"),
                        format!(
                            "{owner} carries a rescue call rebuilding section '{}', which its \
                             design lacks",
                            rebuild.section
                        ),
                    ));
                }
            }
        }
        Ok(())
    };
    if let Some((id, ship)) = state.player.controlled_ship() {
        check(ship, &format!("the player ship '{id}'"))?;
    }
    for escort in &state.player.fleet {
        check(&escort.ship, &format!("the escort '{}'", escort.id.0))?;
    }
    for (_, record) in state.sectors.iter() {
        for body in record.each_body() {
            if let FrozenBodyType::Ship(ship) = body.body() {
                check(ship, &format!("'{}'", body.id().unwrap_or("a ship")))?;
            }
        }
    }
    Ok(())
}

/// Every saved ship's RCS magazine is a reading a session wrote: finite,
/// not negative, idle not negative, and spent at most the hull's own
/// capacity for the design it froze with. A neutralized sector ship carries
/// the brake state `nova_ship`'s observer gave it. A save checks before it
/// writes; Load checks on open, as a thaw would otherwise spawn a magazine
/// past its own hull's ceiling, or restart a finished brake at `Braking`.
/// The player's ship, a station and a parked hull are player-flown or never
/// brake, and a neutralized escort leaves the fleet, so none is checked.
fn check_saved_rcs(state: &WorldSaveState, designs: &GameShipDesigns) -> Result<(), String> {
    let check_brake = |ship: &FrozenShip, owner: &str| -> Result<(), String> {
        if ship.is_neutralized() && ship.brake().is_none() {
            return Err(format!(
                "{owner} froze neutralized with no RCS brake state, so a thaw would restart \
                 its brake"
            ));
        }
        Ok(())
    };
    let check_rcs = |ship: &FrozenShip, owner: &str| -> Result<(), String> {
        let (spent, idle) = (ship.rcs_spent(), ship.rcs_idle());
        if !spent.is_finite() || !idle.is_finite() || spent < 0.0 || idle < 0.0 {
            return Err(format!(
                "{owner} carries an RCS magazine spent {spent} idle {idle} s, which no session \
                 wrote"
            ));
        }
        if let Some(intent) = ship.rcs_intent().filter(|intent| !intent.is_finite()) {
            return Err(format!(
                "{owner} holds an RCS command {intent} no session wrote"
            ));
        }
        let sections = design_section_count(ship.design(), designs)
            .map_err(|fault| format!("{owner} names a {fault}"))?;
        let capacity = RcsBudget::capacity_for_sections(sections);
        if spent > capacity {
            return Err(format!(
                "{owner} spent {spent} of an RCS magazine of {capacity}"
            ));
        }
        Ok(())
    };
    if let Some((id, ship)) = state.player.controlled_ship() {
        check_rcs(ship, &format!("the player ship '{id}'"))?;
    }
    for escort in &state.player.fleet {
        check_rcs(&escort.ship, &format!("the escort '{}'", escort.id.0))?;
    }
    for (_, record) in state.sectors.iter() {
        for body in record.each_body() {
            match body.body() {
                FrozenBodyType::Ship(ship) => {
                    let id = body
                        .id()
                        .expect("a frozen ship is a persistent body with an id");
                    let owner = format!("'{id}'");
                    check_rcs(ship, &owner)?;
                    check_brake(ship, &owner)?;
                }
                FrozenBodyType::Station(station, _) => {
                    let id = body
                        .id()
                        .expect("a frozen station is a persistent body with an id");
                    check_rcs(station.ship(), &format!("'{id}'"))?;
                    for parked in station.parked() {
                        check_rcs(
                            parked.ship(),
                            &format!("'{}' parked at '{id}'", parked.name()),
                        )?;
                    }
                }
                FrozenBodyType::Asteroid(_)
                | FrozenBodyType::PendingShip { .. }
                | FrozenBodyType::PendingStation { .. }
                | FrozenBodyType::Canister(_)
                | FrozenBodyType::WreckFragment(_)
                | FrozenBodyType::OreDrop(_) => {}
            }
        }
    }
    Ok(())
}

/// Why the ids of a saved state cannot open.
#[derive(Debug)]
enum SavedIdFault {
    /// Two saved bodies have this id: the player and a ledger body, or two
    /// bodies of different cells.
    Duplicate(EntityId),
    /// An id with a `/` that is not a minted wreck id
    /// `<base>/wreck/<section>`, repeated for a wreck of a wreck.
    Malformed(EntityId),
    /// Two saved canisters have this id.
    DuplicateCanister(CargoCanisterRuntimeId),
    /// A saved canister id at or past the saved next canister id: a resumed
    /// allocator would mint it again.
    CanisterUnminted {
        /// The saved canister's id.
        id: CargoCanisterRuntimeId,
        /// The saved next canister id.
        next: u64,
    },
    /// A saved owned hull id at or past the saved next owned hull id: a
    /// resumed allocator would mint it again.
    OwnedHullUnminted {
        /// The saved hull's id.
        id: GeneratedBodyId,
        /// The saved next owned hull id.
        next: u32,
    },
    /// A saved reference that names nothing the save keeps.
    Dangling(String),
}

impl std::fmt::Display for SavedIdFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Duplicate(id) => write!(f, "two saved bodies have the id '{}'", id.0),
            Self::Malformed(id) => write!(
                f,
                "the id '{}' has a '/' but is not a minted wreck id",
                id.0
            ),
            Self::DuplicateCanister(id) => {
                write!(f, "two saved canisters have the id {}", id.0)
            }
            Self::CanisterUnminted { id, next } => write!(
                f,
                "the saved canister {} was never minted: the next canister id is {next}",
                id.0
            ),
            Self::OwnedHullUnminted { id, next } => write!(
                f,
                "the saved owned hull {id} was never minted: the next owned hull id is {next}"
            ),
            Self::Dangling(reason) => f.write_str(reason),
        }
    }
}

/// Every generated record a visited cell keeps stands as generation wrote
/// it: each planetoid ([`nova_world::prelude::SectorPlanet::check`]), each
/// cloud ([`nova_world::prelude::SectorCloud::check`]) and each held ship's and station's descriptor
/// ([`nova_world::prelude::SectorShip::check`],
/// [`nova_world::prelude::SectorStation::check`]),
/// under the id its body is saved by. A thaw spawns them as they read, so a
/// descriptor no generation writes, a station design that names a catalog
/// prototype among them, is a save this build cannot drive.
fn check_saved_descriptors(state: &WorldSaveState) -> Result<(), String> {
    for (coord, record) in state.sectors.iter() {
        if let FrozenSector::Visited(visited) = record {
            for planet in visited.planets() {
                planet
                    .check()
                    .map_err(|fault| format!("a planetoid of sector {coord}: {fault}"))?;
            }
            for cloud in visited.clouds() {
                cloud
                    .check()
                    .map_err(|fault| format!("a cloud of sector {coord}: {fault}"))?;
            }
        }
        for body in record.each_body() {
            let (id, fault) = match body.body() {
                FrozenBodyType::PendingShip(ship) => (&ship.id, ship.check().err()),
                FrozenBodyType::PendingStation(station) => (&station.id, station.check().err()),
                _ => continue,
            };
            let id = id.to_string();
            if body.id() != Some(id.as_str()) {
                return Err(format!(
                    "the held body '{id}' in sector {coord} is saved as {:?}",
                    body.id()
                ));
            }
            if let Some(fault) = fault {
                return Err(format!("the held body '{id}': {fault}"));
            }
        }
    }
    Ok(())
}

/// Every saved body id, a parked hull's included, is well formed and names
/// one body, every saved canister id names one canister below the saved next
/// canister id, every
/// owned hull id of the player, a saved body or a station's worker is below
/// the saved next owned hull id, every saved reference names a body, bay or
/// canister the save keeps, a torpedo that tracks a transient names another
/// saved transient, and every ship docked inside a station record is a ship
/// with an id that docks through a port of its own hull at a port of the
/// station no other ship takes.
///
/// The ledger refuses a duplicate inside one cell when it freezes; this also
/// covers ids across cells and the player. A save checks before it writes,
/// and a Load checks before it opens.
fn check_saved_ids(state: &WorldSaveState) -> Result<(), SavedIdFault> {
    let mut ids = BTreeSet::new();
    let mut ships: BTreeMap<&str, &FrozenShip> = state
        .player
        .controlled_ship()
        .into_iter()
        .collect::<BTreeMap<_, _>>();
    ships.extend(
        state
            .player
            .fleet
            .iter()
            .map(|escort| (escort.id.0.as_str(), &escort.ship)),
    );
    let mut canisters = HashSet::new();
    let bodies: Vec<&FrozenBody> = state
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
        .collect();
    for body in &bodies {
        match (body.id(), body.body()) {
            (Some(id), FrozenBodyType::Ship(ship)) => {
                ships.insert(id, ship);
            }
            (_, FrozenBodyType::Canister(canister)) => {
                let id = canister.id();
                if id.0 >= state.canister_ids_next {
                    return Err(SavedIdFault::CanisterUnminted {
                        id,
                        next: state.canister_ids_next,
                    });
                }
                if !canisters.insert(id) {
                    return Err(SavedIdFault::DuplicateCanister(id));
                }
            }
            _ => {}
        }
    }
    if let SavedControlledType::Station(controlled) = &state.player.controlled {
        let id = controlled.to_string();
        let kept = bodies.iter().find_map(|body| match body.body() {
            FrozenBodyType::Station(frozen, _) if body.id() == Some(id.as_str()) => Some(frozen),
            _ => None,
        });
        match kept {
            None => {
                return Err(SavedIdFault::Dangling(format!(
                    "the controlled station '{controlled}' is not saved"
                )))
            }
            Some(frozen) if !frozen.owned() || frozen.ship().is_derelict() => {
                return Err(SavedIdFault::Dangling(format!(
                    "the controlled station '{controlled}' is not a living station of the player"
                )))
            }
            Some(_) => {}
        }
    }
    for station in &bodies {
        let FrozenBodyType::Station(frozen, docked) = station.body() else {
            continue;
        };
        let station_id = station.id().unwrap_or("<no id>");
        let mut ports = BTreeSet::new();
        for visitor in docked {
            let dock = visitor.dock();
            let (Some(id), FrozenBodyType::Ship(ship)) =
                (visitor.body().id(), visitor.body().body())
            else {
                return Err(SavedIdFault::Dangling(format!(
                    "a body docked at the station '{station_id}' is no ship with an id"
                )));
            };
            if !ship.has_section(&dock.ship_port().0) {
                return Err(SavedIdFault::Dangling(format!(
                    "the ship '{id}' docked at the station '{station_id}' has no port '{}'",
                    dock.ship_port().0
                )));
            }
            if !frozen.ship().has_section(&dock.station_port().0) {
                return Err(SavedIdFault::Dangling(format!(
                    "the station '{station_id}' has no port '{}' for the ship '{id}'",
                    dock.station_port().0
                )));
            }
            if !ports.insert(dock.station_port().0.as_str()) {
                return Err(SavedIdFault::Dangling(format!(
                    "two ships dock at the port '{}' of the station '{station_id}'",
                    dock.station_port().0
                )));
            }
        }
        for parked in frozen.parked() {
            let FrozenParkedBerthType::Docked(dock) = parked.berth() else {
                continue;
            };
            let name = parked.name();
            if !parked.ship().has_section(&dock.hull_port().0) {
                return Err(SavedIdFault::Dangling(format!(
                    "the hull '{name}' parked at the station '{station_id}' has no port '{}'",
                    dock.hull_port().0
                )));
            }
            if !frozen.ship().has_section(&dock.station_port().0) {
                return Err(SavedIdFault::Dangling(format!(
                    "the station '{station_id}' has no port '{}' for the hull '{name}' parked \
                     there",
                    dock.station_port().0
                )));
            }
            if !ports.insert(dock.station_port().0.as_str()) {
                return Err(SavedIdFault::Dangling(format!(
                    "two ships dock at the port '{}' of the station '{station_id}'",
                    dock.station_port().0
                )));
            }
        }
    }
    // A parked hull keeps its id inside its station's record.
    let parked_ids: Vec<String> = bodies
        .iter()
        .filter_map(|body| match body.body() {
            FrozenBodyType::Station(frozen, _) => Some(frozen.parked()),
            _ => None,
        })
        .flatten()
        .map(|parked| parked.id().to_string())
        .collect();
    let ids_saved = state
        .player
        .controlled_ship()
        .map(|(id, _)| id)
        .into_iter()
        .chain(state.player.fleet.iter().map(|escort| escort.id.0.as_str()))
        .chain(bodies.iter().filter_map(|body| body.id()))
        .chain(parked_ids.iter().map(String::as_str));
    let owned_hull_minted = |id: &GeneratedBodyId| {
        if id.stem == OWNED_HULL_STEM && id.index >= state.owned_hull_ids_next {
            return Err(SavedIdFault::OwnedHullUnminted {
                id: id.clone(),
                next: state.owned_hull_ids_next,
            });
        }
        Ok(())
    };
    // A worker's record can name a hull no saved body keeps.
    for (_, ledger) in state.ledgers.iter() {
        ledger.workers.keys().try_for_each(owned_hull_minted)?;
    }
    for id in ids_saved {
        if id.contains('/')
            && id
                .split("/wreck/")
                .any(|part| part.is_empty() || part.contains('/'))
        {
            return Err(SavedIdFault::Malformed(EntityId::new(id)));
        }
        // A wreck keeps the id of the hull it broke from as its base.
        let base = id.split("/wreck/").next().unwrap_or(id);
        if let Ok(generated) = base.parse::<GeneratedBodyId>() {
            owned_hull_minted(&generated)?;
        }
        if !ids.insert(id) {
            return Err(SavedIdFault::Duplicate(EntityId::new(id)));
        }
    }
    let dangling = |index: usize, what: String| {
        Err(SavedIdFault::Dangling(format!("transient {index}: {what}")))
    };
    for (index, transient) in state.transients.iter().enumerate() {
        let (owner, section, target) = match &transient.body {
            FrozenTransientType::Round(round) => (Some(&round.flight.owner), None, None),
            FrozenTransientType::Torpedo(torpedo) => (
                Some(&torpedo.owner),
                torpedo.section.as_ref(),
                match &torpedo.target {
                    SavedTorpedoTarget::Tracking { target, .. } => Some(target),
                    _ => None,
                },
            ),
            FrozenTransientType::ShedFixture(_)
            | FrozenTransientType::RockChunk(_)
            | FrozenTransientType::DetachedPiece(_) => (None, None, None),
        };
        // A shooter that died before the save is `Gone`, which names no body.
        if let Some(SavedOwner::Ship(id)) = owner {
            if !ids.contains(id.0.as_str()) {
                return dangling(index, format!("its owner '{}' is not saved", id.0));
            }
        }
        if let Some(SavedSectionRef { ship, section }) = section {
            if !ships
                .get(ship.0.as_str())
                .is_some_and(|frozen| frozen.has_section(&section.0))
            {
                return dangling(
                    index,
                    format!(
                        "its bay '{}' of the ship '{}' is not saved",
                        section.0, ship.0
                    ),
                );
            }
        }
        match target {
            None => {}
            Some(SavedTargetRef::Body(SavedBodyRef(id))) => {
                if !ids.contains(id.0.as_str()) {
                    return dangling(index, format!("its target '{}' is not saved", id.0));
                }
            }
            Some(SavedTargetRef::Canister(id)) => {
                if !canisters.contains(id) {
                    return dangling(index, format!("its target canister {} is not saved", id.0));
                }
            }
            Some(&SavedTargetRef::Transient(other))
                if other == index || other >= state.transients.len() =>
            {
                return dangling(
                    index,
                    format!(
                        "its target transient {other} is not another of the {} saved",
                        state.transients.len()
                    ),
                );
            }
            Some(SavedTargetRef::Transient(_)) => {}
            Some(SavedTargetRef::Parked {
                station: SavedBodyRef(id),
                ..
            }) if !ids.contains(id.0.as_str()) => {
                return dangling(
                    index,
                    format!("its target's station '{}' is not saved", id.0),
                );
            }
            Some(SavedTargetRef::Parked { .. }) => {}
        }
    }
    Ok(())
}

/// Occupancy and survival are checked by `check_saved_ids`. Check the kind
/// against the design thaw uses, including docks outside the live window.
fn check_saved_dock_ports(
    state: &WorldSaveState,
    designs: &GameShipDesigns,
    sections: &GameSections,
) -> Result<(), String> {
    for (coord, record) in state.sectors.iter() {
        for body in record.bodies() {
            let FrozenBodyType::Station(station, docked) = body.body() else {
                continue;
            };
            let visitors = docked.iter().filter_map(|visitor| {
                // The intrinsic check has already refused any other kind.
                let FrozenBodyType::Ship(ship) = visitor.body().body() else {
                    return None;
                };
                let dock = visitor.dock();
                Some((
                    visitor.body().id().unwrap_or("<no id>"),
                    ship.as_ref(),
                    dock.ship_port(),
                    dock.station_port(),
                ))
            });
            let parked = station.parked().iter().filter_map(|parked| {
                let FrozenParkedBerthType::Docked(dock) = parked.berth() else {
                    return None;
                };
                Some((
                    parked.name(),
                    parked.ship(),
                    dock.hull_port(),
                    dock.station_port(),
                ))
            });
            let mut berths = visitors.chain(parked).peekable();
            if berths.peek().is_none() {
                continue;
            }
            let station_id = body.id().unwrap_or("<no id>");
            let station_design = resolve_ship_design(station.ship().design(), designs, sections);
            for (id, ship, ship_port, station_port) in berths {
                let ship_design = resolve_ship_design(ship.design(), designs, sections);
                for (owner, port, (design, faults)) in [
                    (id, ship_port, &ship_design),
                    (station_id, station_port, &station_design),
                ] {
                    let reason = match design.sections.iter().find(|section| section.id == port.0) {
                        Some(section) if matches!(section.config.kind, SectionKind::Docking(_)) => {
                            continue;
                        }
                        Some(_) => "is not a docking port".to_string(),
                        None if faults.is_empty() => "is absent from its design".to_string(),
                        None => format!("does not resolve in its design: {faults:?}"),
                    };
                    return Err(format!(
                        "sector {coord}: dock between '{id}' and '{station_id}': section '{}' of \
                         '{owner}' {reason}",
                        port.0
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Write `state` and then `header` into the locked `folder`, then clean up
/// saves and temp files the header does not name.
///
/// Run off the main thread: it encodes and syncs the whole world. A failure
/// before publishing the new header leaves the previous pair committed.
///
/// # Panics
///
/// When `header` and `state` name different generations.
pub fn write_world(
    folder: &WorldFolder,
    header: &WorldSaveHeader,
    state: &WorldSaveState,
) -> Result<(), String> {
    let files = encode_world(header, state)?;
    for (name, text) in &files {
        write_atomic(&folder.path.join(name), text.as_bytes())
            .map_err(|e| format!("cannot write {name}: {e}"))?;
    }
    sweep_orphans(&folder.path, &files[0].0);
    Ok(())
}

/// The files of a world folder with their names: the state, then the header
/// that names it.
///
/// # Panics
///
/// When `header` and `state` name different generations.
pub fn encode_world(
    header: &WorldSaveHeader,
    state: &WorldSaveState,
) -> Result<[(String, String); 2], String> {
    assert_eq!(
        header.generation, state.generation,
        "encode_world: header generation {} and state generation {} differ",
        header.generation, state.generation
    );
    let state_ron = ron::to_string(state).map_err(|e| format!("cannot encode the world: {e}"))?;
    let header_ron = ron::ser::to_string_pretty(header, ron::ser::PrettyConfig::default())
        .map_err(|e| format!("cannot encode the header: {e}"))?;
    Ok([
        (state_file(state.generation), state_ron),
        (HEADER_FILE.to_string(), header_ron),
    ])
}

/// Lock the world `slug` under `root`, remove its save files, and then its
/// folder.
///
/// Refuses a folder no world name gives, a missing folder, a world another
/// game has open, and a folder that is a link or holds anything but regular
/// files the game writes, and removes nothing then. Links are never followed.
///
/// On unix every file is removed relative to the folder handle opened first,
/// and the folder only while its name still names that handle, so a folder
/// swapped for a link cannot send a removal outside it. On Windows the folder
/// handle is held without delete sharing until every file is removed, so
/// nothing can rename or replace the folder before then.
///
/// The header goes first. A failed removal stops there and keeps what is
/// already removed; the world then lists as unreadable, and a second delete
/// removes the rest.
pub fn delete_world(root: &Path, slug: &str) -> Result<(), WorldRefusal> {
    check_slug(slug)?;
    let missing = || WorldRefusal::Io(format!("the world folder {slug} no longer exists"));
    let foreign = |name: &str| {
        WorldRefusal::Foreign(format!(
            "{slug} holds {name}, which the game did not write; move it out first"
        ))
    };
    let linked = || {
        WorldRefusal::Foreign(format!(
            "the world folder {slug} is a link or not a folder; remove it by hand"
        ))
    };
    let io = |what: String, e: std::io::Error| WorldRefusal::Io(format!("cannot {what}: {e}"));
    // The header first, so a partial delete never leaves a world that loads.
    let in_order = |mut names: Vec<String>| {
        names.sort_by_key(|name| name != HEADER_FILE);
        names
    };

    #[cfg(unix)]
    {
        use rustix::{
            fs::{fstat, fsync, openat, statat, unlinkat, AtFlags, Dir, FileType, Mode, OFlags},
            io::Errno,
        };

        let unlink =
            |dir: &rustix::fd::OwnedFd, name: &str| match unlinkat(dir, name, AtFlags::empty()) {
                Ok(()) | Err(Errno::NOENT) => Ok(()),
                Err(e) => Err(io(format!("remove {slug}/{name}"), e.into())),
            };
        let root_dir = rustix::fs::open(
            root,
            OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| io(format!("open {}", root.display()), e.into()))?;
        let dir = match openat(
            &root_dir,
            slug,
            OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        ) {
            Ok(dir) => dir,
            Err(Errno::NOENT) => return Err(missing()),
            Err(Errno::LOOP | Errno::NOTDIR) => return Err(linked()),
            Err(e) => return Err(io(format!("open {slug}"), e.into())),
        };
        let folder = fstat(&dir).map_err(|e| io(format!("read {slug}"), e.into()))?;
        // The save files other than the lock, or the first entry the game did
        // not write.
        let scan = |dir: &rustix::fd::OwnedFd| {
            let mut names = Vec::new();
            let entries = Dir::read_from(dir).map_err(|e| io(format!("read {slug}"), e.into()))?;
            for entry in entries {
                let entry = entry.map_err(|e| io(format!("read {slug}"), e.into()))?;
                let raw = entry.file_name().to_bytes();
                if raw == b"." || raw == b".." {
                    continue;
                }
                let Ok(name) = std::str::from_utf8(raw) else {
                    return Err(foreign(&String::from_utf8_lossy(raw)));
                };
                let stat = statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)
                    .map_err(|e| io(format!("read {slug}/{name}"), e.into()))?;
                if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
                    || !is_save_file(name)
                {
                    return Err(foreign(name));
                }
                if name != LOCK_FILE {
                    names.push(name.to_string());
                }
            }
            Ok(names)
        };
        // Before the lock too, so a foreign folder is refused before the
        // lock file is made in it. The scan under the lock decides.
        scan(&dir)?;
        // NONBLOCK so a FIFO in place of the lock refuses instead of hanging
        // the open.
        let lock = match openat(
            &dir,
            LOCK_FILE,
            OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o644),
        ) {
            Ok(lock) => File::from(lock),
            Err(Errno::LOOP | Errno::ISDIR | Errno::NXIO) => return Err(foreign(LOCK_FILE)),
            Err(e) => return Err(io(format!("open {slug}/{LOCK_FILE}"), e.into())),
        };
        let lock_stat =
            fstat(&lock).map_err(|e| io(format!("read {slug}/{LOCK_FILE}"), e.into()))?;
        if FileType::from_raw_mode(lock_stat.st_mode) != FileType::RegularFile {
            return Err(foreign(LOCK_FILE));
        }
        // The same flock `lock_world` takes.
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(WorldRefusal::Locked),
            Err(TryLockError::Error(e)) => return Err(io(format!("lock {slug}/{LOCK_FILE}"), e)),
        }
        let names = scan(&dir)?;
        for name in in_order(names) {
            unlink(&dir, &name)?;
        }
        // Still locked: a game that opens the world now makes a new lock
        // file, finds no header and refuses, and the folder removal below
        // fails on its lock file.
        unlink(&dir, LOCK_FILE)?;
        drop(lock);
        let named = match statat(&root_dir, slug, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(named) => named,
            Err(Errno::NOENT) => return Err(missing()),
            Err(e) => return Err(io(format!("read {slug}"), e.into())),
        };
        if (named.st_dev, named.st_ino) != (folder.st_dev, folder.st_ino) {
            return Err(WorldRefusal::Foreign(format!(
                "the world folder {slug} was replaced while it was deleted; remove it by hand"
            )));
        }
        // Removes only an empty folder; never follows a link.
        unlinkat(&root_dir, slug, AtFlags::REMOVEDIR)
            .map_err(|e| io(format!("remove the world folder {slug}"), e.into()))?;
        if let Err(e) = fsync(&root_dir) {
            warn!("delete_world: cannot sync {}: {e}", root.display());
        }
        Ok(())
    }

    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};

        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };

        let path = root.join(slug);
        // The folder the path names, never a link's target: it opens the
        // link itself, which `identity` then refuses.
        let open = |options: &mut OpenOptions| match options
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)
        {
            Ok(dir) => Ok(dir),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(missing()),
            Err(e) => Err(io(format!("open {slug}"), e)),
        };
        // The volume serial and file index of an open folder handle: the
        // identity the path is rechecked by once the first handle closes.
        let identity = |dir: &File| {
            let kind = dir
                .metadata()
                .map_err(|e| io(format!("read {slug}"), e))?
                .file_type();
            // `is_symlink` is true for a junction too: any name-surrogate
            // reparse point.
            if kind.is_symlink() || !kind.is_dir() {
                return Err(linked());
            }
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: `dir` owns an open handle, and `info` is a writable
            // BY_HANDLE_FILE_INFORMATION that outlives the call.
            if unsafe { GetFileInformationByHandle(dir.as_raw_handle(), &mut info) } == 0 {
                return Err(io(format!("read {slug}"), std::io::Error::last_os_error()));
            }
            let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
            Ok((info.dwVolumeSerialNumber, index))
        };
        // Read access, because a handle without data access neither checks
        // nor imposes a share mode. No FILE_SHARE_DELETE: while this handle
        // is open nothing can rename, move or delete the folder, so every
        // child path below names it.
        let dir = open(
            OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE),
        )?;
        let identity_before = identity(&dir)?;
        // The save files other than the lock, or the first entry the game did
        // not write.
        let scan = || {
            let mut names = Vec::new();
            for entry in std::fs::read_dir(&path).map_err(|e| io(format!("read {slug}"), e))? {
                let entry = entry.map_err(|e| io(format!("read {slug}"), e))?;
                let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                    return Err(foreign(&entry.file_name().to_string_lossy()));
                };
                let kind = entry
                    .file_type()
                    .map_err(|e| io(format!("read {slug}/{name}"), e))?;
                if kind.is_symlink() || !kind.is_file() || !is_save_file(&name) {
                    return Err(foreign(&name));
                }
                if name != LOCK_FILE {
                    names.push(name);
                }
            }
            Ok(names)
        };
        // Before the lock too, so a foreign folder is refused before the
        // lock file is made in it. The scan under the lock decides.
        scan()?;
        let lock_path = path.join(LOCK_FILE);
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&lock_path)
            .map_err(|e| io(format!("open {slug}/{LOCK_FILE}"), e))?;
        let kind = lock
            .metadata()
            .map_err(|e| io(format!("read {slug}/{LOCK_FILE}"), e))?
            .file_type();
        if kind.is_symlink() || !kind.is_file() {
            return Err(foreign(LOCK_FILE));
        }
        // The same LockFileEx `lock_world` takes.
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(WorldRefusal::Locked),
            Err(TryLockError::Error(e)) => return Err(io(format!("lock {slug}/{LOCK_FILE}"), e)),
        }
        let names = scan()?;
        let remove = |name: &str| match std::fs::remove_file(path.join(name)) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(io(format!("remove {slug}/{name}"), e))
            }
            _ => Ok(()),
        };
        for name in in_order(names) {
            remove(&name)?;
        }
        // Windows removes neither an open lock file's name nor a folder with
        // an open handle, so both close first.
        drop(lock);
        remove(LOCK_FILE)?;
        drop(dir);
        // The handle closed: nothing stops a rename or replacement between
        // here and the removal below, so the path is rechecked by identity
        // first. This narrows but cannot close the race; closing it needs a
        // share mode this folder cannot hold while files are removed by path.
        // No data access, so another handle on the folder, such as an
        // indexer's, cannot refuse the recheck with a sharing violation.
        let named = open(OpenOptions::new().access_mode(0))?;
        if identity(&named)? != identity_before {
            return Err(WorldRefusal::Foreign(format!(
                "the world folder {slug} was replaced while it was deleted; remove it by hand"
            )));
        }
        drop(named);
        // Removes only an empty folder, or a link itself, never its target.
        std::fs::remove_dir(&path).map_err(|e| io(format!("remove the world folder {slug}"), e))?;
        Ok(())
    }
}

/// A file the game writes in a world folder: the header, the lock, a state,
/// or the temp file of an interrupted header or state write.
fn is_save_file(name: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let saved = |name: &str| {
        name == HEADER_FILE
            || name
                .strip_prefix("state.")
                .and_then(|rest| rest.strip_suffix(".ron"))
                .is_some_and(digits)
    };
    // `write_atomic` names its temp file `.<name>.<pid>.tmp`.
    let temp = name
        .strip_prefix('.')
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .and_then(|rest| rest.rsplit_once('.'))
        .is_some_and(|(written, pid)| digits(pid) && saved(written));
    name == LOCK_FILE || saved(name) || temp
}

/// The folder name of the world name `name`: trimmed, lowercase, spaces as
/// `-`.
///
/// # Errors
///
/// [`WorldRefusal::InvalidName`] with the reason, for a name that is empty
/// after trimming, longer than 32 characters, or holds a character other
/// than a letter, a digit, a space, `_` or `-`.
pub fn world_slug(name: &str) -> Result<String, WorldRefusal> {
    let name = name.trim();
    if name.is_empty() {
        return Err(WorldRefusal::InvalidName("name the world".to_string()));
    }
    if name.chars().count() > WORLD_NAME_MAX {
        return Err(WorldRefusal::InvalidName(format!(
            "a name has at most {WORLD_NAME_MAX} characters"
        )));
    }
    if let Some(bad) = name
        .chars()
        .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-')))
    {
        return Err(WorldRefusal::InvalidName(format!(
            "'{bad}' is not allowed; use letters, digits, space, _ and -"
        )));
    }
    Ok(name.to_ascii_lowercase().replace(' ', "-"))
}

/// Refuse a folder name no world name gives, so a slug cannot leave the root.
fn check_slug(slug: &str) -> Result<(), WorldRefusal> {
    match world_slug(slug) {
        Ok(same) if same == slug => Ok(()),
        _ => Err(WorldRefusal::InvalidName(format!(
            "'{slug}' is not a world folder name"
        ))),
    }
}

/// Lock the world folder `path`, making its lock file when it has none.
fn lock_world(path: &Path) -> Result<WorldLock, WorldRefusal> {
    let lock_path = path.join(LOCK_FILE);
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| WorldRefusal::Io(format!("cannot open {}: {e}", lock_path.display())))?;
    match file.try_lock() {
        Ok(()) => Ok(WorldLock(file)),
        Err(TryLockError::WouldBlock) => Err(WorldRefusal::Locked),
        Err(TryLockError::Error(e)) => Err(WorldRefusal::Io(format!(
            "cannot lock {}: {e}",
            lock_path.display()
        ))),
    }
}

/// The refusal of `file`, which does not read as this build's layout. A
/// missing or unknown field or variant is a save of another build under the
/// same [`WORLD_SAVE_VERSION`], and the message says so: the tag check cannot
/// tell a layout the tag does not name apart. Any other fault reads as it
/// is.
fn unreadable(file: &str, error: &ron::error::SpannedError) -> WorldRefusal {
    match error.code {
        ron::Error::MissingStructField { .. }
        | ron::Error::NoSuchStructField { .. }
        | ron::Error::NoSuchEnumVariant { .. } => WorldRefusal::Unreadable(format!(
            "{file} does not match the {WORLD_SAVE_VERSION} layout of this build; a save from \
             another {WORLD_SAVE_VERSION} build is refused, not migrated: {error}"
        )),
        _ => WorldRefusal::Unreadable(format!("{file}: {error}")),
    }
}

/// Only the schema tag of a header, read before the whole header so a
/// header of another layout refuses as [`WorldRefusal::Format`], not as
/// unreadable. A tag is a string; a header with no tag, or a tag of another
/// type, is bad data.
#[derive(Deserialize)]
struct HeaderFormat {
    format: String,
}

/// Read the header of the world folder `path`, refuse a schema tag other
/// than [`WORLD_SAVE_VERSION`] before the typed read, and check its start
/// role against `roles`.
fn read_header(path: &Path, roles: &GameStartRoles) -> Result<WorldSaveHeader, WorldRefusal> {
    let text = std::fs::read_to_string(path.join(HEADER_FILE))
        .map_err(|e| WorldRefusal::Unreadable(format!("{HEADER_FILE}: {e}")))?;
    let HeaderFormat { format } = ron::from_str(&text)
        .map_err(|e| WorldRefusal::Unreadable(format!("{HEADER_FILE}: {e}")))?;
    if format != WORLD_SAVE_VERSION {
        return Err(WorldRefusal::Format { found: format });
    }
    let header: WorldSaveHeader =
        ron::from_str(&text).map_err(|error| unreadable(HEADER_FILE, &error))?;
    if roles.get_role(&header.role).is_none() {
        return Err(WorldRefusal::Role { saved: header.role });
    }
    Ok(header)
}

/// The name of the state file of `generation`.
fn state_file(generation: u64) -> String {
    format!("state.{generation}.ron")
}

/// Remove the state files other than `kept` and the temp files an
/// interrupted write left in the locked world folder `path`.
fn sweep_orphans(path: &Path, kept: &str) {
    let Ok(entries) = std::fs::read_dir(path) else {
        warn!(
            "write_world: cannot read {} to remove old saves",
            path.display()
        );
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == kept
            || name == HEADER_FILE
            || name == LOCK_FILE
            || !is_save_file(&name)
            || !entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            continue;
        }
        if let Err(e) = std::fs::remove_file(entry.path()) {
            warn!("write_world: cannot remove {}: {e}", entry.path().display());
        }
    }
}
