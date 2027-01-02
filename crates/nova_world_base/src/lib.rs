//! `nova_world_base` is the base game's open world: the sector generator that
//! fills it from shipped content, and the session integration that streams it
//! around the player while an open-world scenario runs.
//!
//! `nova_world` owns the mechanism and names no content. This crate is the
//! complete concrete generator: its environment fields, its cluster policy,
//! its clearance margin, and the base content it fills cells from. It names
//! base content, so the stable ids the world and its bootstrap are built from
//! live here too: the authoring builders and the generator read the same
//! constants.
//!
//! The policy is diagnosable from outside: [`EnvironmentFields`] reads the
//! three fields anywhere, and [`sector_clusters`] answers which clusters a
//! sector owns bodies of and what it placed and skipped, with the same numbers
//! the generator used. Only the types of those clusters ride on a streamed
//! cell's root, for the player's chart; a debug view asks for the rest.
//! [`CivilizationField`] answers which seeded civilizations
//! reach a place. [`ShipPartSnapshot`] validates the section prototypes
//! generated ships may use and carries each one's authored tier and draw
//! weight. The open world pins one to its generator when it arms, built
//! from the loaded catalog, and refuses a
//! catalog that changes under it; the content lint and the `world_ships`
//! debug example build their own. [`generate_ship`] lays out one ship from a
//! snapshot and [`generate_wreck`] ruins that same ship. The sector planner picks
//! the civilization and role of one planned hull, lays it out from the pinned
//! snapshot, and poses it: every ship a sector holds comes from it, and the
//! example-owned clustered world lays its hulls out through it too.
//!
//! The one promise a world seed makes: the same build on the same platform
//! generates the same pristine sectors from it, in any exploration order.
//! What a player changes lasts: a retired sector is frozen and comes back as
//! it was left, so a derelict destroyed there stays destroyed. On native
//! builds the world is also a folder on disk: [`create_world`] makes it,
//! [`WorldSaveSession`] saves the player, the frozen ledger and every live
//! sector on each sector crossing and on leaving, and [`open_world`] with
//! [`resume_world`] brings it back. The web build has no saved worlds.
//!
//! While a world streams, this crate also feeds the player's
//! [`Chart`]: the cells the player enters, the stations and derelict hulls
//! the player's sensors find, and what the player sees at a docked station,
//! and posts a [`nova_gameplay::prelude::JobBoard`] on every living generated
//! station, seeded from the world seed, the station and what stands around
//! it, renews an offer that stood past the price table's window or was
//! handed in, puts an accepted job's bodies in the world and marks a held job
//! done. It derives the start role's goal progress from those records every
//! frame and says when its current step is met; the Jobs pane stamps each
//! paid step in a saved fact (`nova_gameplay::prelude::GoalRecord`). A world
//! save carries the chart,
//! the player's [`Jobs`], the [`JobPostings`], the [`StationVisits`], the
//! [`WorldClock`] and the goal record; on the web they last one session.
#![warn(missing_docs)]

use bevy::prelude::*;
use nova_assets::prelude::LoadedSectionPacks;
use nova_events::prelude::{GeneratedBodyId, Meters};
use nova_gameplay::prelude::{
    Chart, ClockFreeze, GameCargoTables, GameItems, GameRecipes, GameResearchTree, JobPostings,
    Jobs, PauseStates, PlayerSpaceshipMarker, PresentationClock, RefurbishmentJob, StationVisits,
};
use nova_scenario::prelude::{
    thaw_fleet_escort, CurrentScenario, MusicSystems, OpenWorldSession, ResumedStationControl,
    RockDesigns, ScenarioWorldType,
};
use nova_ship::prelude::{FlightVerbHintSystems, GameStyles, ShipAudioSystems};
#[cfg(not(target_arch = "wasm32"))]
use nova_ship::prelude::{RepairJobSystems, RescueSystems, SpaceshipTargetingSystems};
use nova_sound::prelude::MusicDeckSystems;
use nova_world::prelude::*;

mod build_doctrine;
mod chart;
mod civilizations;
mod clusters;
mod economy;
mod encounters;
mod environment;
mod fleet_orders;
mod goal;
mod hire_shifts;
mod hull_names;
mod jobs;
mod layered;
mod loot;
mod pdc_reserve;
mod player_research;
mod rcs_reserve;
mod refurbishment;
mod relation;
mod rescue;
#[cfg(not(target_arch = "wasm32"))]
mod save;
mod sector_ships;
mod sector_stations;
mod ship_layout;
mod ship_parts;
mod start;
mod station_fleet;
mod station_layout;
mod station_ledger;
mod station_visits;
mod supply_experiment;
mod waypoint;

#[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
pub mod test_support;
#[cfg(test)]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
pub use crate::save::{
    check_world, copy_open_world, create_world, delete_world, encode_world, list_worlds,
    open_world, resume_world, world_slug, write_world, FrozenTransient, FrozenTransientType,
    InterfaceRecord, LeaveRefusal, LeaveSaveType, RegisteredScenarios, ResumedInterface,
    ResumedWorld, SaveAssetSources, SaveContent, SaveContentParam, SaveReason, SavedAICombat,
    SavedAutopilot, SavedAutopilotAction, SavedBodyPickType, SavedChart, SavedChartCell,
    SavedChartMark, SavedChartMarkType, SavedComponentLock, SavedControlledShip,
    SavedControlledType, SavedControls, SavedCraftPane, SavedDock, SavedDockForecast,
    SavedDockHelm, SavedDockPlan, SavedFactionsPane, SavedFleet, SavedFleetAutopilot,
    SavedFleetLegType, SavedFleetOrder, SavedFleetOrderType, SavedHullPane, SavedHullSectionCodes,
    SavedInterface, SavedInterfaceState, SavedInventoryActionType, SavedInventoryDraft,
    SavedInventoryPane, SavedInventoryPickType, SavedInventorySideType, SavedInventoryStoreType,
    SavedJobsPane, SavedJobsPickType, SavedLock, SavedMiningPhaseType, SavedObjective,
    SavedObjectiveLine, SavedObjectiveType, SavedOrderStandoff, SavedPaneType, SavedPlayer,
    SavedProductionPane, SavedReferenceType, SavedResearchPane, SavedShipAutopilot,
    SavedShipCombat, SavedShipJobFilterType, SavedShipKeyType, SavedShipLegType, SavedShipOrder,
    SavedShipOrderType, SavedShipsPane, SavedSlotKey, SavedSlotStateType, SavedStationBerth,
    SavedStationBerthType, SavedStationPickType, SavedStationsPane, SavedTableSort, SavedTurretAim,
    SavedWaypoint, UnresolvedReference, WorldFolder, WorldListing, WorldLock, WorldRefusal,
    WorldResumeCoverMarker, WorldResumeProgress, WorldResumeRefused, WorldSaveHeader,
    WorldSaveSession, WorldSaveState, WorldSaveStatus, WorldSectorFaulted,
    WORLD_RESUME_SECONDS_MAX, WORLD_SAVE_VERSION,
};
pub use crate::{
    build_doctrine::{BuildDoctrine, CubePatternType},
    civilizations::{
        Civilization, CivilizationField, CivilizationReach, CivilizationStatusType, LAWFUL_SHARE,
        RELATION_ALLY_SHARE, RELATION_ENEMY_SHARE, RELATION_NEIGHBOUR_RADIUS,
    },
    clusters::{
        generated_planet_name, sector_clusters, station_worker_distance, ClusterSummary,
        SectorClusters,
    },
    encounters::{
        run_hail_answer, EncounterPlugin, EncounterSystems, HailAnswerRefusalType, HAIL_CHIP,
        SIGNAL_CHIP,
    },
    environment::{Environment, EnvironmentFieldType, EnvironmentFields},
    fleet_orders::{run_fleet_order, FleetOrderCommand, FleetOrderType, FLEET_HOLD_KEY},
    hull_names::{
        apply_hull_renames, hull_name, HullNameRefusalType, HullRenameCommand,
        HullRenameTargetType, OwnedHulls, HULL_NAME_MAX_CHARS,
    },
    jobs::{
        count_recover_transfers, post_station_boards, retire_dropped_job_bodies, FieldBodies,
        PlayerHull, HAULER_CRUISE,
    },
    layered::{NovaLayeredWorld, CLEARANCE_MARGIN},
    player_research::{run_research_command, ResearchCommand},
    relation::{
        apply_offence, ceasefire, ceasefire_cr, civilization_hostility, civilization_relation,
        record_merit, seeded_relation, sync_civilization_hostility, CivilizationRelation,
        CEASEFIRE_CR,
    },
    rescue::{find_rescue_station, RescueStation},
    sector_ships::{
        ship_stock, worker_buildable, HullLineageType, HullRoleType, HullSlot, PlannedShip,
    },
    sector_stations::station_count,
    ship_layout::{
        generate_ship, generate_wreck, ship_ceiling, ShipDriveLayoutType, ShipLayout,
        ShipLayoutConstraintType, ShipLayoutFailure, ShipLayoutRequest, ShipMiningType,
        ShipSpareDriveType, MAX_SHIP_SECTIONS,
    },
    ship_parts::{
        ShipPart, ShipPartExclusionType, ShipPartFamilyType, ShipPartFault, ShipPartPack,
        ShipPartSnapshot,
    },
    start::{start_preview, start_session, starting_station, StartPreview, START_PREVIEW_REACH},
    station_fleet::{StationFleetPlugin, StationFleetSystems, TRADE_REACH},
    station_layout::{
        generate_station, generated_station, largest_visitor, station_archetype, station_ceiling,
        station_visitor, GeneratedStation, StationArchetypeType, StationLayout,
        StationLayoutConstraintType, StationLayoutFailure, StationLayoutRequest,
    },
    station_ledger::{
        buy_slot, finish_frozen_runs, mine_run, mine_site, ores_in_reach, patrol_run,
        run_station_ledger_command, settle_ledger, slot_block, start_run, trade_run,
        transfer_credits, AbstractRun, AbstractWorkType, MarketMemory, OreRock, ProductionSlot,
        RunStartType, SettleModeType, SettleReport, SettleResearch, SettleWorld, SlotBlockType,
        StationLedger, StationLedgerCommand, StationLedgerSystems, StationLedgers, StationSites,
        WorkerRecord,
    },
    waypoint::{waypoint_mark, WaypointFault, WaypointPlugin, WaypointSystems},
};

/// Glob-import surface: `use nova_world_base::prelude::*` brings the plugin,
/// the generator, its clearance margin, the environment, cluster and
/// civilization diagnostics, the build doctrine, the ship-part snapshot, the
/// ship layout, the ship planner, the base-world ids, the role style ids and
/// the saved-world format into scope.
pub mod prelude {
    pub use super::{
        apply_hull_renames, apply_offence, ceasefire, ceasefire_cr, civilization_hostility,
        civilization_relation, count_recover_transfers, find_rescue_station, generate_ship,
        generate_station, generate_wreck, generated_planet_name, generated_station, hull_name,
        largest_visitor, mine_site, ores_in_reach, post_station_boards, record_merit,
        retire_dropped_job_bodies, run_fleet_order, run_hail_answer, run_research_command,
        run_station_ledger_command, sector_clusters, seeded_relation, ship_ceiling, ship_stock,
        slot_block, start_preview, start_session, starting_station, station_archetype,
        station_ceiling, station_count, station_visitor, station_worker_distance,
        sync_civilization_hostility, waypoint_mark, BuildDoctrine, Civilization, CivilizationField,
        CivilizationReach, CivilizationRelation, CivilizationStatusType, ClusterSummary,
        CubePatternType, EncounterPlugin, EncounterSystems, Environment, EnvironmentFieldType,
        EnvironmentFields, FieldBodies, FleetOrderCommand, FleetOrderType, GeneratedStation,
        HailAnswerRefusalType, HullLineageType, HullNameRefusalType, HullRenameCommand,
        HullRenameTargetType, HullRoleType, HullSlot, NovaLayeredWorld, NovaWorldBasePlugin,
        NovaWorldBaseSystems, OreRock, OwnedHulls, PlannedShip, PlayerHull, ProductionSlot,
        RescueStation, ResearchCommand, SectorClusters, ShipDriveLayoutType, ShipLayout,
        ShipLayoutConstraintType, ShipLayoutFailure, ShipLayoutRequest, ShipMiningType, ShipPart,
        ShipPartExclusionType, ShipPartFamilyType, ShipPartFault, ShipPartPack, ShipPartSnapshot,
        ShipSpareDriveType, SlotBlockType, StartPreview, StationArchetypeType, StationFleetPlugin,
        StationFleetSystems, StationLayout, StationLayoutConstraintType, StationLayoutFailure,
        StationLayoutRequest, StationLedger, StationLedgerCommand, StationLedgerSystems,
        StationLedgers, StationSites, WaypointFault, WaypointPlugin, WaypointSystems, WorkerRecord,
        CEASEFIRE_CR, CLEARANCE_MARGIN, FLEET_HOLD_KEY, HAIL_CHIP, HAULER_CRUISE,
        HULL_NAME_MAX_CHARS, MAX_SHIP_SECTIONS, OPEN_WORLD_ACTIVE_RADIUS,
        OPEN_WORLD_BOUNDS_RADIUS_MAX, OPEN_WORLD_SECTOR_EDGE, RELATION_ALLY_SHARE,
        RELATION_ENEMY_SHARE, RELATION_NEIGHBOUR_RADIUS, SIGNAL_CHIP, START_PREVIEW_REACH,
        TRADE_REACH,
    };
    #[cfg(not(target_arch = "wasm32"))]
    pub use super::{
        check_world, copy_open_world, create_world, delete_world, encode_world, list_worlds,
        open_world, resume_world, world_slug, write_world, FrozenTransient, FrozenTransientType,
        InterfaceRecord, LeaveRefusal, LeaveSaveType, RegisteredScenarios, ResumedInterface,
        ResumedWorld, SaveAssetSources, SaveContent, SaveContentParam, SaveReason, SavedAICombat,
        SavedAutopilot, SavedAutopilotAction, SavedBodyPickType, SavedChart, SavedChartCell,
        SavedChartMark, SavedChartMarkType, SavedComponentLock, SavedControlledShip,
        SavedControlledType, SavedControls, SavedCraftPane, SavedDock, SavedDockForecast,
        SavedDockHelm, SavedDockPlan, SavedFactionsPane, SavedFleet, SavedFleetAutopilot,
        SavedFleetLegType, SavedFleetOrder, SavedFleetOrderType, SavedHullPane,
        SavedHullSectionCodes, SavedInterface, SavedInterfaceState, SavedInventoryActionType,
        SavedInventoryDraft, SavedInventoryPane, SavedInventoryPickType, SavedInventorySideType,
        SavedInventoryStoreType, SavedJobsPane, SavedJobsPickType, SavedLock, SavedMiningPhaseType,
        SavedObjective, SavedObjectiveLine, SavedObjectiveType, SavedOrderStandoff, SavedPaneType,
        SavedPlayer, SavedProductionPane, SavedReferenceType, SavedResearchPane,
        SavedShipAutopilot, SavedShipCombat, SavedShipJobFilterType, SavedShipKeyType,
        SavedShipLegType, SavedShipOrder, SavedShipOrderType, SavedShipsPane, SavedSlotKey,
        SavedSlotStateType, SavedStationBerth, SavedStationBerthType, SavedStationPickType,
        SavedStationsPane, SavedTableSort, SavedTurretAim, SavedWaypoint, UnresolvedReference,
        WorldFolder, WorldListing, WorldLock, WorldRefusal, WorldResumeCoverMarker,
        WorldResumeProgress, WorldResumeRefused, WorldSaveHeader, WorldSaveSession, WorldSaveState,
        WorldSaveStatus, WorldSectorFaulted, WORLD_RESUME_SECONDS_MAX, WORLD_SAVE_VERSION,
    };
    pub use crate::{
        refurbishment::{press_refurbishment, refurbishment_quote, RefurbishmentQuote},
        supply_experiment::SUPPLY_EXPERIMENT_ENV,
    };
}

/// The open world's cell edge.
///
/// A travel-scale cell: a boundary is reached under way, not by drifting over
/// a line 30 s out. The same edge the world examples stream at.
pub const OPEN_WORLD_SECTOR_EDGE: Meters = Meters(32_000.0);

/// How many cells out from the player's the open world keeps live.
///
/// Radius 2 keeps 125 sectors live across a 160 km cube, so at least 64 km of
/// world stands ahead of the player on every axis.
pub const OPEN_WORLD_ACTIVE_RADIUS: i32 = 2;

/// The largest `bounds` radius a generated scenario may author: the active
/// window's half edge, so the whole bounded sphere stands in streamed cells
/// while the player is at its centre. The content lint refuses a larger one.
pub const OPEN_WORLD_BOUNDS_RADIUS_MAX: Meters =
    Meters(OPEN_WORLD_SECTOR_EDGE.0 * (2 * OPEN_WORLD_ACTIVE_RADIUS + 1) as f32 / 2.0);

/// The base game's open world.
///
/// Installs `NovaWorldPlugin<NovaLayeredWorld>` and the one system that arms
/// it. `AppBuilder` adds this on the default game path, after
/// `NovaScenarioPlugin`. An app with its own game plugins does not get it, so
/// an example can install a generator of its own.
///
/// The world streams only while a scenario whose world is
/// [`ScenarioWorldType::Generated`] is live and exactly one player ship stands
/// in it. Every other frame has no [`WorldConfig`], and with no config the
/// streaming stages do not run.
pub struct NovaWorldBasePlugin;

/// The base world's own stages, for a plugin above it to order against.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NovaWorldBaseSystems {
    /// Feed the player's [`Chart`]: the cell the player stands in, the
    /// sensor finds and the docked station. After
    /// [`NovaWorldSystems::Retire`], so a cell materialized this frame is on
    /// hand. A reader that wants the chart as it stood before this frame's
    /// crossing was recorded (the HUD's `FIRST VISIT`) orders before it.
    Chart,
    /// Put a Load's saved transients and controls back, on the frame the
    /// Load holds the clocks for. A reader that latches an edge or eases
    /// toward the state (the HUD, the ship cues) orders after it, so it takes
    /// the restored state under that frame's hold and not on the first tick.
    Resume,
    /// Take the wanted world save, in `Last`: after every `Update` and
    /// `PostUpdate` writer (the camera solve, the eased bodies, the HUD, the
    /// interface and the music deck), before the frame is drawn and before
    /// the next frame's time and input. A writer in `Last` whose state a save
    /// keeps orders before it.
    Checkpoint,
}

impl Plugin for NovaWorldBasePlugin {
    fn build(&self, app: &mut App) {
        trace!("NovaWorldBasePlugin: build");
        // Owned by `nova_ship`; the save snapshots and restores it.

        app.add_plugins(NovaWorldPlugin::<NovaLayeredWorld>::default());
        app.add_plugins(EncounterPlugin);
        app.add_plugins(WaypointPlugin);
        app.add_plugins(StationFleetPlugin);
        app.add_systems(
            PostUpdate,
            refurbishment::advance_refurbishment.run_if(any_with_component::<RefurbishmentJob>),
        );
        // After the visits, so a worker the visits leave alone takes its
        // run's order in the same frame; before the boards, as the visits.
        app.configure_sets(
            Update,
            StationFleetSystems
                .after(station_visits::drive_station_visits)
                .before(jobs::post_station_boards),
        );
        // After `Retire`, so a station thawed this frame settles on the
        // frame it lands, and before the fleet, as `StationFleetPlugin`
        // orders it.
        app.configure_sets(Update, StationLedgerSystems.after(NovaWorldSystems::Retire));
        // After the boards and before the held jobs mark their bodies: the
        // `DISTRESS CALL` chip is off a caller before its accepted job's chip goes on.
        app.configure_sets(
            Update,
            EncounterSystems
                .after(jobs::post_station_boards)
                .before(jobs::mark_held_job_targets),
        );
        // The ship's edge cues latch the restored locks and hulls on the
        // apply frame, under its hold. The dock's verb hints read the restored
        // dock there too: the dialogue box and the skip prompt stand on the
        // dock row's last layout, so a row laid out from the world before the
        // Load put them off their saved place on the first tick.
        app.configure_sets(
            Update,
            NovaWorldBaseSystems::Resume
                .before(ShipAudioSystems)
                .before(FlightVerbHintSystems)
                .before(MusicSystems),
        );
        app.configure_sets(Update, MusicSystems.run_if(world_music_frame));
        app.configure_sets(PostUpdate, MusicDeckSystems.run_if(world_music_frame));
        // A save carries the HUD's pulse clock; the HUD advances it.
        app.init_resource::<PresentationClock>();
        app.init_resource::<Chart>();
        app.init_resource::<Jobs>();
        app.init_resource::<JobPostings>();
        app.init_resource::<StationVisits>();
        // A hull the player neutralizes is an offence against its
        // civilization the moment its marker lands; a provocation is stamped
        // the moment the tally crosses.
        app.add_observer(relation::record_offence);
        app.add_observer(goal::count_hull_taken);
        app.add_observer(relation::record_provocation);
        // A scenario's `SetRelation` asks; the seed's draw lives here.
        app.add_observer(relation::apply_relation_request);
        // An accepted job puts its bodies in the world; one observer per
        // event kind marks the held job done off the existing event kinds.
        // A procurement and a recovery are ready off the hold
        // (`jobs::announce_ready_item_jobs`).
        app.add_observer(jobs::spawn_job_bodies);
        app.add_observer(jobs::count_recover_transfers);
        app.add_observer(jobs::escort_on_arrival);
        app.add_observer(jobs::distress_on_answer);
        app.add_observer(jobs::supply_on_dock);
        app.add_observer(jobs::neutralize_on_kill);
        app.add_observer(jobs::drop_on_loss);
        app.add_observer(jobs::retire_dropped_job_bodies);
        app.add_observer(station_visits::end_visits_on_loss);
        app.add_observer(player_research::start_player_research);
        // In `Update`, not `PreUpdate`: a menu entry swaps the scenario in
        // `StateTransition`, and a ship destroyed in `FixedUpdate` leaves the
        // world. Both land after `PreUpdate`, and the streaming stages would
        // then read a config nobody re-checked. Exclusive, so its writes are
        // in the world before `Cleanup` decides what to clear. Skipped until
        // New Game or a Load inserts the session, a generated scenario is
        // live, or a config is armed: a campaign that never opened a world
        // pays nothing for it.
        app.add_systems(
            Update,
            sync_open_world
                .run_if(
                    resource_exists::<OpenWorldSession>
                        .or_else(resource_exists::<WorldConfig<NovaLayeredWorld>>)
                        .or_else(generated_scenario_is_live),
                )
                .before(NovaWorldSystems::Cleanup),
        );
        // The chart clears with the frozen ledger. It is fed after `Retire`,
        // so a cell materialized this frame is on hand, and before the save,
        // so the snapshot holds this frame's chart.
        app.add_systems(
            Update,
            (
                chart::clear_chart.in_set(NovaWorldSystems::Cleanup),
                station_ledger::clear_station_ledgers.in_set(NovaWorldSystems::Cleanup),
                (
                    (
                        chart::chart_visited_cell.run_if(resource_exists::<CurrentSector>),
                        chart::chart_sensor_finds,
                        chart::chart_docked_station,
                    )
                        .chain()
                        .in_set(NovaWorldBaseSystems::Chart),
                    // The goal reads this frame's hand-ins before the save
                    // snapshots the record.
                    goal::track_role_goal,
                    // A due rescue call is answered after this frame's
                    // tick, and the rescued ship berths in the same frame
                    // its station stands, like the fresh player ship at the
                    // starting station. After the repair jobs too: both take
                    // from the hold.
                    // Native only: both move the ship through avian's
                    // `Position`/`Rotation`, which the web build has none of.
                    #[cfg(not(target_arch = "wasm32"))]
                    rescue::answer_rescue_calls
                        .after(RescueSystems)
                        .after(RepairJobSystems),
                    #[cfg(not(target_arch = "wasm32"))]
                    start::berth_at_station,
                    // A thawed trader's hold catches up before a board reads
                    // it; a served window is forgotten and every body's side
                    // follows its civilization's relation before the save.
                    economy::restock_thawed_traders,
                    // A thawed station's balance catches up before a hand-in
                    // reads what it can pay.
                    economy::refill_thawed_station_credits,
                    // A thawed station's PDC reserve catches up in the thaw's
                    // frame, before the next fixed tick reloads from it.
                    pdc_reserve::recharge_thawed_station_pdc_reserves,
                    // A thawed root's RCS magazine catches up the same way,
                    // before the next fixed tick's `recover` or `spend`.
                    rcs_reserve::recover_thawed_rcs_budgets,
                    relation::expire_relations,
                    relation::sync_civilization_sides,
                    // The same bodies carry their civilization's Enemy
                    // edges, which the AI's relation reads.
                    relation::sync_civilization_hostility,
                    // Before the visits, whose trades and postings read the
                    // marker.
                    relation::sync_lawful_stations,
                    // After the thawed holds catch up and the sides follow
                    // their relations; before the boards, so a visit's posted
                    // jobs are on this frame's board.
                    station_visits::drive_station_visits,
                    jobs::post_station_boards,
                    jobs::announce_ready_item_jobs,
                    // After the boards, so a renewal's despawns land first.
                    jobs::mark_held_job_targets,
                    // After the boards, so a renewal's bodies are gone and a
                    // fresh accept's bodies stand.
                    jobs::identify_job_bodies,
                    // A started leg orders a hauler that stands with no
                    // order: just spawned, thawed or loaded this frame.
                    jobs::fly_escort_legs,
                )
                    .chain()
                    .after(NovaWorldSystems::Retire)
                    .run_if(resource_exists::<WorldConfig<NovaLayeredWorld>>),
            ),
        );
        // A sector fault ends a save-backed world before this frame's
        // restore and save request, so neither runs over it. Without a
        // session it fails loudly.
        app.init_resource::<SectorFaultOwner>();
        app.add_systems(
            Update,
            stop_on_sector_fault
                .run_if(resource_exists_and_changed::<SectorFaults>)
                .after(NovaWorldSystems::Retire)
                .before(NovaWorldBaseSystems::Resume),
        );
        // A thawed record's asset loads start on its materialize frame, and
        // a failed one is a sector fault before this frame's restore and
        // save request.
        #[cfg(not(target_arch = "wasm32"))]
        {
            app.init_resource::<save::ThawedAssets>();
            app.add_systems(
                Update,
                save::watch_thawed_assets
                    .after(NovaWorldSystems::Materialize)
                    .before(stop_on_sector_fault),
            );
        }
        // The saved world, native only. Restore runs on the arming frame,
        // after `Cleanup` cleared the ledger and before `Observe` asks the
        // first cells for their records. The request runs after `Retire`, so
        // a crossing is wanted on the frame it is made. The saved transients
        // come back after `Retire`, once this frame's sector spawns are
        // applied. The player's saved controls come back with them after the
        // targeting pass, so the restored locks meet their first sensor pass
        // with their floors held.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                save::restore_resumed_world
                    .run_if(resource_exists::<save::ResumedWorld>)
                    .after(NovaWorldSystems::Cleanup)
                    .before(NovaWorldSystems::Observe),
                (
                    save::restore_resumed_transients
                        .run_if(resource_exists::<save::ResumedTransients>)
                        .after(SpaceshipTargetingSystems)
                        .in_set(NovaWorldBaseSystems::Resume),
                    save::save_systems(),
                )
                    .chain()
                    .after(NovaWorldSystems::Retire)
                    // The apply frame's goal, encounter and ledger passes
                    // run before the restore, so none of them recomputes
                    // over the restored world on that frame.
                    .after(goal::track_role_goal)
                    .after(EncounterSystems)
                    .after(StationLedgerSystems),
            ),
        );
        // The snapshot is the end of the frame: it sees what this frame's
        // writers left, before the frame is drawn. Gated on a wanted request
        // so idle frames do not hit this exclusive `Last` barrier.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Last,
            save::snapshot_world
                .run_if(save::save_wanted)
                .in_set(NovaWorldBaseSystems::Checkpoint),
        );
        // A Load puts avian's saved contacts back in its first physics step.
        #[cfg(not(target_arch = "wasm32"))]
        save::contacts_plugin(app);
        // What a Load keeps for that step goes with its world, wherever in the
        // frame the world ended.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            RunFixedMainLoop,
            save::drop_ended_resume
                .run_if(save::world_ended)
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
        );
        // A Load settles its apply frame in `Last`, after every cue of that
        // frame latched the restored state, and drops its hold at the end of
        // the first frame no cover hides. Both run after the snapshot: a
        // frame whose end drops the hold is still a held frame, and a save
        // waits for the first tick after it.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Last,
            (
                save::settle_applied_resume.run_if(resource_exists::<save::WorldResumeApplied>),
                save::release_uncovered_resume
                    .run_if(resource_exists::<save::WorldResumeUncovering>),
            )
                .chain()
                .after(NovaWorldBaseSystems::Checkpoint),
        );
    }
}

/// End the world on the first sector a worker could not prepare. A
/// save-backed world refuses its Load under the cover and stops saving after
/// handback; a world with no session panics with the cell and the cause.
///
/// `stopped` holds until the faults are cleared, so a later fault in the same
/// session does not end it twice.
///
/// # Panics
///
/// When no world save session is open.
pub(crate) fn stop_on_sector_fault(world: &mut World, mut stopped: Local<bool>) {
    let Some((coord, fault)) = world
        .resource::<SectorFaults>()
        .0
        .first_key_value()
        .map(|(coord, fault)| (*coord, fault.clone()))
    else {
        *stopped = false;
        return;
    };
    if *stopped {
        return;
    }
    *stopped = true;
    #[cfg(not(target_arch = "wasm32"))]
    if save::stop_on_sector_fault(world, coord, &fault) {
        return;
    }
    panic!("nova_world_base: the sector {coord} could not be prepared: {fault}");
}

/// Whether the live scenario declares a generated world, so the arming system
/// runs for a fixed-seed scenario that never inserted a session.
// The saved director and deck have already consumed the save frame's time.
// Neither may spend time under the Load cover. On an in-place unpause, Bevy
// gives the transition frame real time but no game time; do not spend that
// extra frame before the first common tick. Music still runs while paused.
fn world_music_frame(
    freeze: Option<Res<ClockFreeze>>,
    world: Option<Res<WorldConfig<NovaLayeredWorld>>>,
    pause: Option<Res<State<PauseStates>>>,
    time: Res<Time<Virtual>>,
) -> bool {
    !ClockFreeze::is_resuming(freeze.as_deref())
        && !(world.is_some()
            && time.delta().is_zero()
            && pause
                .is_some_and(|pause| pause.is_changed() && *pause.get() == PauseStates::Unpaused))
}

fn generated_scenario_is_live(current: Option<Res<CurrentScenario>>) -> bool {
    current.is_some_and(|current| {
        current
            .0
            .as_ref()
            .is_some_and(|scenario| scenario.world.is_generated())
    })
}

/// Arm the world over a live generated-world scenario and its one player
/// ship, and disarm it everywhere else.
///
/// - No live scenario, or a scenario whose world is `Void`: remove the config.
/// - A generated scenario and no player ship (still spawning, or gone):
///   remove the config, so `nova_world` never looks for an observer that is
///   not there. Its roots retire with it.
/// - Exactly one player ship: put the [`WorldObserver`] on it, and insert the
///   config unless the same config is already armed. The seed is the
///   scenario's own fixed seed, or the [`OpenWorldSession`]'s for a scenario
///   that declares none. The generator fills the scenario's extent. An
///   armed world keeps the content it armed with, over the scenario's
///   extent, so a changed extent writes a new config and re-arms; an unarmed
///   one builds its ship-part snapshot from [`LoadedSectionPacks`], once,
///   and checks [`GameStyles`] for every role's style.
///
/// The plugin runs it only while an [`OpenWorldSession`] or an armed
/// [`WorldConfig`] exists or a generated scenario is live; an app that never
/// opened a world skips it.
///
/// # Panics
///
/// A generated scenario with no fixed seed and no [`OpenWorldSession`] has no
/// seed. Two or more player ships give the world no one place to stream
/// around. Both are assembly faults, not runtime conditions, and there is no
/// world to guess.
///
/// With exactly one player ship, it also panics when there are no
/// [`LoadedSectionPacks`] or no [`GameStyles`] (the merge logged why), when
/// the loaded ship parts do not build a snapshot or a role's style is
/// missing, and when the loaded catalog digest differs from the armed one.
/// The last check runs before any config is written: a new config would
/// retire every sector and regenerate the world from content it was not
/// armed over.
fn sync_open_world(world: &mut World) {
    let (fixed_seed, extent, loot_table) = match world.resource::<CurrentScenario>().0.as_ref() {
        Some(scenario) => match &scenario.world {
            ScenarioWorldType::Generated(config) => (
                config.seed,
                config.extent.clone(),
                config.loot_table.clone(),
            ),

            ScenarioWorldType::Void(_) => {
                disarm(world);
                return;
            }
        },
        None => {
            disarm(world);
            return;
        }
    };

    let seed = match fixed_seed {
        Some(seed) => seed,
        None => match world.get_resource::<OpenWorldSession>() {
            Some(session) => session.seed,
            None => panic!(
                "nova_world_base: a generated-world scenario with no fixed seed is live with no \
                 OpenWorldSession; the world has no seed. Start it through New Game, which \
                 inserts the session."
            ),
        },
    };

    let players: Vec<Entity> = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .collect();
    let observer = match players.as_slice() {
        [] => match station_resume_observer(world) {
            Some(observer) => observer,
            None => {
                disarm(world);
                return;
            }
        },
        [player] => *player,
        many => panic!(
            "nova_world_base: a generated-world scenario holds {} player ships {many:?}; the \
             world streams around exactly one",
            many.len()
        ),
    };

    // The player spawn takes the record; one still here was saved for an id
    // the scenario never spawned, and the world would arm around a fresh ship.
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(resumed) = world.get_resource::<nova_scenario::prelude::ResumedSpaceship>() {
        panic!(
            "nova_world_base: the open world armed with its player while the saved ship '{}' \
             was never spawned; the scenario has no player spawn of that id",
            resumed.id.0
        );
    }
    // The observer is the hull the player controls: a Switch moves it.
    let others: Vec<Entity> = world
        .query_filtered::<Entity, With<WorldObserver>>()
        .iter(world)
        .filter(|entity| *entity != observer)
        .collect();
    for other in others {
        if world.get::<StationResumeObserver>(other).is_some() {
            world.entity_mut(other).despawn();
        } else {
            world.entity_mut(other).remove::<WorldObserver>();
        }
    }
    if !world.entity(observer).contains::<WorldObserver>() {
        world.entity_mut(observer).insert(WorldObserver);
    }
    if players.len() == 1 {
        resume_station_fleet(world, observer);
    }
    let Some(loaded) = world.get_resource::<LoadedSectionPacks>() else {
        panic!(
            "nova_world_base: a generated-world scenario is live with no LoadedSectionPacks; \
             the content merge refused the catalog and logged why"
        );
    };
    let Some(styles) = world.get_resource::<GameStyles>() else {
        panic!(
            "nova_world_base: a generated-world scenario is live with no GameStyles; the \
             content merge refused the catalog and logged why"
        );
    };
    let Some(items) = world.get_resource::<GameItems>() else {
        panic!(
            "nova_world_base: a generated-world scenario is live with no GameItems; the \
             content merge refused the catalog and logged why"
        );
    };
    let Some(recipes) = world.get_resource::<GameRecipes>() else {
        panic!(
            "nova_world_base: a generated-world scenario is live with no GameRecipes; the \
             content merge refused the catalog and logged why"
        );
    };
    let Some(cargo) = world.get_resource::<GameCargoTables>() else {
        panic!(
            "nova_world_base: a generated-world scenario is live with no GameCargoTables; the \
             content merge refused the catalog and logged why"
        );
    };
    let Some(research) = world.get_resource::<GameResearchTree>() else {
        panic!(
            "nova_world_base: a generated-world scenario is live with no GameResearchTree; the \
             content merge refused the catalog and logged why"
        );
    };
    let Some(rocks) = world.get_resource::<RockDesigns>() else {
        panic!(
            "nova_world_base: a generated-world scenario is live with no RockDesigns; the base \
             manifest declares no rock_designs or the content merge refused them and logged why"
        );
    };
    let armed = world.get_resource::<WorldConfig<NovaLayeredWorld>>();
    let generator =
        match armed {
            Some(armed) if armed.generator.catalog() != loaded.digest => panic!(
                "nova_world_base: the loaded content changed under an armed open world (catalog \
             {:#018x} became {:#018x}); the world is generated from the catalog it armed over",
                armed.generator.catalog().0,
                loaded.digest.0
            ),
            Some(armed) if armed.generator.rocks() != rocks => panic!(
            "nova_world_base: the rock designs changed under an armed open world; the world is \
             generated from the designs it armed with"
        ),
            Some(armed) => armed.generator.over(extent),
            None => {
                let generator =
                    NovaLayeredWorld::from_loaded(
                        loaded, styles, items, recipes, research, cargo, rocks, extent,
                    )
                    .unwrap_or_else(|faults| {
                        panic!(
                    "nova_world_base: the loaded content does not arm the open world:\n  {}",
                    faults.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n  ")
                )
                    });
                #[cfg(all(not(target_arch = "wasm32"), any(test, feature = "test-support")))]
                let generator = match world.get_resource::<test_support::FixtureCargo>() {
                    Some(input) => input.clone().install(generator),
                    None => generator,
                };
                generator
            }
        };
    let generator = generator.with_loot_table(loot_table);
    let config = WorldConfig {
        seed,
        sector_edge: OPEN_WORLD_SECTOR_EDGE,
        active_radius: OPEN_WORLD_ACTIVE_RADIUS,
        generator,
    };
    if armed != Some(&config) {
        world.insert_resource(config);
    }
}

/// The bare observer a Load of a world where the player controls a station
/// arms around until the station's cell thaws it: no body, at the station's
/// saved pose.
#[derive(Component)]
struct StationResumeObserver;

/// The bare observer of a Load that resumes control of a station
/// ([`ResumedStationControl`]), spawned at the station's saved pose on the
/// first call; `None` for any other world.
///
/// # Panics
///
/// On a station the saved ledger does not keep: the save checks it first.
fn station_resume_observer(world: &mut World) -> Option<Entity> {
    let id = world
        .get_resource::<ResumedStationControl>()?
        .station
        .to_string();
    if let Some(observer) = world
        .query_filtered::<Entity, With<StationResumeObserver>>()
        .iter(world)
        .next()
    {
        return Some(observer);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let sectors = world.get_resource::<save::ResumedWorld>().map_or_else(
        || world.resource::<FrozenSectors>(),
        |resumed| &resumed.sectors,
    );
    #[cfg(target_arch = "wasm32")]
    let sectors = world.resource::<FrozenSectors>();
    let pose = sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
        .find(|body| body.id() == Some(id.as_str()))
        .map(|body| body.transform())
        .unwrap_or_else(|| {
            panic!("nova_world_base: the controlled station '{id}' is in no saved sector")
        });
    info!("nova_world_base: the world arms around the controlled station '{id}'");
    Some(
        world
            .spawn((
                StationResumeObserver,
                WorldObserver,
                pose,
                GlobalTransform::from(pose),
            ))
            .id(),
    )
}

/// Once the controlled station of a Load stands with the control, thaw the
/// fleet that follows it and end the resume of its control.
fn resume_station_fleet(world: &mut World, player: Entity) {
    let Some(resumed) = world.get_resource::<ResumedStationControl>() else {
        return;
    };
    let id = resumed.station.clone();
    assert_eq!(
        world.get::<GeneratedBodyId>(player),
        Some(&id),
        "nova_world_base: a Load resumed control of the station '{id}' and another hull took it"
    );
    let ResumedStationControl { fleet, .. } = world
        .remove_resource::<ResumedStationControl>()
        .expect("checked above");
    let mut commands = world.commands();
    for escort in fleet {
        thaw_fleet_escort(&mut commands, escort, player);
    }
    world.flush();
}

/// Remove the config, if one is armed. `nova_world`'s `Cleanup` sees the
/// removal, retires every sector root and despawns every persistent body
/// waiting top-level for a cell.
fn disarm(world: &mut World) {
    if world.contains_resource::<WorldConfig<NovaLayeredWorld>>() {
        world.remove_resource::<WorldConfig<NovaLayeredWorld>>();
    }
}
