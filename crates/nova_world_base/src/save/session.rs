//! The open save of one world: when it saves, the snapshot, and the writer.
//!
//! A save is wanted on the frame the world first arms with its player, on
//! every sector crossing, and when the player leaves. The snapshot is the
//! whole world at the end of one frame, in `Last`, after every writer of
//! that frame (see [`NovaWorldBaseSystems::Checkpoint`]): the ledger, every
//! live sector, the player, the canister counter, the chart, the jobs and
//! what the frame showed. Taking it changes nothing in the world. One write
//! runs at a time, off the main thread. A snapshot taken while a write runs
//! waits for it. A newer snapshot can replace a waiting crossing snapshot,
//! but cannot replace a leave snapshot.
//!
//! [`NovaWorldBaseSystems::Checkpoint`]: crate::NovaWorldBaseSystems::Checkpoint

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::{
    ecs::{schedule::ScheduleConfigs, system::ScheduleSystem},
    prelude::*,
    tasks::{block_on, poll_once, IoTaskPool, Task},
};
use bevy_rand::prelude::{GlobalRng, WyRand};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    open_objectives, CargoCanisterIdAllocator, CargoCanisterRuntimeId, Chart,
    CivilizationRelations, ClockFreeze, Encounters, GameEncounters, GoalProgress, GoalRecord,
    GoalStepDesignId, JobPostings, Jobs, OpenObjectiveType, OwnedShipMarker, PlayerFleetMarker,
    PlayerResearch, PlayerSpaceshipMarker, RunCheats, ShipCredits, StationMarker, StationVisits,
    UnsettledBody,
};
use nova_hud::prelude::capture_comms_display;
use nova_scenario::prelude::{
    freeze_fleet, freeze_ship, save_music, CurrentScenario, FlownTerms, GameShipDesigns,
    GameStartRoles, OpenWorldSession, OwnedHullIdAllocator, ResumedScenario, ResumedSpaceship,
    ResumedStationControl, SavedScenario, ShipDesignSource, StartRoleDesignId,
};
use nova_ship::prelude::{CameraView, GameSections, ResumedCameraView};
use nova_world::prelude::{
    sectors_are_retiring, snapshot_sectors, CurrentSector, FrozenBodyType, FrozenSectors,
    SectorSnapshotError, WorldClock, WorldConfig,
};

use super::{
    check_saved_assignments, check_saved_controls, check_saved_encounters, check_saved_fleet,
    check_saved_ids, check_saved_items, check_saved_ledgers, check_saved_rcs, check_saved_research,
    check_saved_stock, check_saved_visits,
    collider_queries::freeze_collider_queries,
    combat::freeze_combat,
    contacts::freeze_contacts,
    controls::freeze_controls,
    dock_forecasts::freeze_dock_forecasts,
    fleet_orders::freeze_fleet_orders,
    interface::freeze_interface,
    section_codes::{check_section_codes, freeze_section_codes},
    ship_legs::freeze_ship_legs,
    ship_orders::freeze_ship_orders,
    transients::{freeze_transients, hold_resumed_transients},
    write_world, SavedChart, SavedControlledShip, SavedControlledType, SavedFleet, SavedIdFault,
    SavedObjective, SavedObjectiveLine, SavedObjectiveType, SavedPlayer, WorldFolder, WorldLock,
    WorldSaveHeader, WorldSaveState, WORLD_SAVE_VERSION,
};
use crate::{station_ledger::StationLedgers, NovaLayeredWorld};

/// How many frames a wanted save waits for its bodies to settle before it
/// fails: frames on which virtual time advanced, and the held frames of a
/// leave save. The bound `nova_world` gives a retiring cell's unsettled
/// bodies.
const SAVE_SETTLING_FRAMES_MAX: u32 = 600;

/// Why a save is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveReason {
    /// The world first armed, or the player crossed into another sector.
    Crossing,
    /// The player is leaving the world.
    Leave,
}

/// A leave save was refused because one is already live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeaveRefusal;

/// What became of the leave save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveSaveType {
    /// Wanted, pending or writing.
    Saving,
    /// The leave snapshot is on disk.
    Saved {
        /// The generation written.
        generation: u64,
    },
    /// The leave snapshot was not taken or written. The last good save stays.
    Failed(String),
}

/// What the last save did, for the save notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldSaveStatus {
    /// A created world that has no save yet.
    Unsaved,
    /// The save of this generation is on disk.
    Saved {
        /// The generation written.
        generation: u64,
    },
    /// A write is running.
    Writing,
    /// The last save failed. The last good save is on disk unchanged.
    Failed(String),
    /// A wanted save waits for a body to settle.
    Waiting(String),
}

/// The world open in this game, its lock, and its save in progress.
///
/// Inserted by Create or Load before the open-world scenario loads. The menu
/// removes it when the player leaves, after the leave save or the player's
/// consent to leave without one.
///
/// One session saves one run of the world. Once the world it armed with
/// disarms (the player died, or the scenario ended) or arms again (a reload
/// from the seed), the session is spent and never writes again: what streams
/// after that is not the saved world, and saving it would overwrite the last
/// good save. Only a new session, from Create or Load, saves again.
///
/// Dropping the session does not cut a write in flight short: the write runs
/// on to the end and keeps the world locked until it does, so no other open
/// of the folder can read or delete a half-written save. A detached write
/// that fails is logged; nothing is left to show it to the player.
#[derive(Resource, Debug)]
pub struct WorldSaveSession {
    folder: WorldFolder,
    /// Held for its lock. Each writer holds a clone, so the world is released
    /// only when the session and its last write are both gone.
    _lock: Arc<WorldLock>,
    name: String,
    seed: u32,
    role: StartRoleDesignId,
    /// The generation of the last good save, zero before the first.
    generation: u64,
    writer: Option<(SaveReason, Task<Result<u64, String>>)>,
    /// A snapshot taken while `writer` ran. It is written when the writer
    /// ends; its generation is set then.
    pending: Option<Box<(SaveReason, WorldSaveHeader, WorldSaveState)>>,
    wanted: Option<SaveReason>,
    /// Frames counted against [`SAVE_SETTLING_FRAMES_MAX`] while `wanted`
    /// waited for a body to settle.
    settling_frames: u32,
    status: WorldSaveStatus,
    leave: Option<LeaveSaveType>,
    /// The world armed with this session's run.
    armed: bool,
    /// That run ended; nothing is written again.
    spent: bool,
}

impl WorldSaveSession {
    /// The session of a world Create just made: nothing is saved yet, and the
    /// first armed frame saves it.
    pub fn created(
        folder: WorldFolder,
        lock: WorldLock,
        name: String,
        seed: u32,
        role: StartRoleDesignId,
    ) -> Self {
        Self::new(folder, lock, name, seed, role, 0, WorldSaveStatus::Unsaved)
    }

    /// The session of a world Load opened at `header`'s generation.
    pub fn opened(folder: WorldFolder, lock: WorldLock, header: &WorldSaveHeader) -> Self {
        let status = WorldSaveStatus::Saved {
            generation: header.generation,
        };
        let (name, role) = (header.name.clone(), header.role.clone());
        Self::new(
            folder,
            lock,
            name,
            header.seed,
            role,
            header.generation,
            status,
        )
    }

    fn new(
        folder: WorldFolder,
        lock: WorldLock,
        name: String,
        seed: u32,
        role: StartRoleDesignId,
        generation: u64,
        status: WorldSaveStatus,
    ) -> Self {
        Self {
            folder,
            _lock: Arc::new(lock),
            name,
            seed,
            role,
            generation,
            writer: None,
            pending: None,
            wanted: None,
            settling_frames: 0,
            status,
            leave: None,
            armed: false,
            spent: false,
        }
    }

    /// Whether a save generation has been committed for this world.
    pub fn has_committed_save(&self) -> bool {
        self.generation > 0
    }

    /// What the last save did.
    pub fn status(&self) -> &WorldSaveStatus {
        &self.status
    }

    /// The world folder.
    pub fn folder(&self) -> &WorldFolder {
        &self.folder
    }

    /// The name the player gave the world.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Want the leave save. It replaces any save still waiting.
    /// Refuses a second request while a leave save is live.
    pub fn request_leave(&mut self) -> Result<(), LeaveRefusal> {
        if self.leave == Some(LeaveSaveType::Saving) {
            return Err(LeaveRefusal);
        }
        self.leave = Some(LeaveSaveType::Saving);
        self.wanted = Some(SaveReason::Leave);
        self.settling_frames = 0;
        // A save from before the leave is not the leave save.
        if !matches!(self.status, WorldSaveStatus::Writing) {
            self.status = WorldSaveStatus::Waiting("saving before leaving".to_string());
        }
        Ok(())
    }

    /// The leave save's own result, or `None` before the first request.
    pub fn leave_save(&self) -> Option<&LeaveSaveType> {
        self.leave.as_ref()
    }

    /// Never write again. A wanted save and a snapshot that waits for the
    /// writer are dropped; a write in flight still finishes. "Load last save"
    /// calls it, so nothing is written before the world reopens from disk,
    /// and a refused Load calls it, so the world it left is not written over
    /// the save.
    pub fn stop_saving(&mut self) {
        self.spent = true;
        let wanted = self.wanted.take();
        let pending = self.pending.take();
        self.settling_frames = 0;
        if wanted == Some(SaveReason::Leave)
            || pending.is_some_and(|snapshot| snapshot.0 == SaveReason::Leave)
        {
            self.fail_save(
                SaveReason::Leave,
                "saving stopped; the last save is kept".to_string(),
            );
        }
    }

    /// The session's run ended, or saving was stopped: nothing is written
    /// again, and a leave save would only fail.
    pub fn is_spent(&self) -> bool {
        self.spent
    }

    /// A write is in flight, or a taken snapshot waits for one.
    pub fn is_writing(&self) -> bool {
        self.writer.is_some() || self.pending.is_some()
    }

    /// No write runs or waits and no save is wanted.
    pub fn is_idle(&self) -> bool {
        !self.is_writing() && self.wanted.is_none()
    }

    /// Record one failed save for the player and the log.
    fn fail_save(&mut self, taken: SaveReason, reason: String) {
        error!("nova_world_base: the world save failed: {reason}");
        if taken == SaveReason::Leave {
            self.leave = Some(LeaveSaveType::Failed(reason.clone()));
        }
        self.status = WorldSaveStatus::Failed(reason);
    }
}

/// The saved ledger, chart and jobs a Load seeds the world with, taken on
/// the frame the world arms.
#[derive(Resource, Debug)]
pub struct ResumedWorld {
    /// The ledger the save holds.
    pub sectors: FrozenSectors,
    /// The player's chart the save holds.
    pub chart: Chart,
    /// The player's jobs the save holds.
    pub jobs: Jobs,
    /// The station boards' slot postings the save holds.
    pub postings: JobPostings,
    /// The ships' station visits the save holds.
    pub station_visits: StationVisits,
    /// The owned stations' books the save holds.
    pub ledgers: StationLedgers,
    /// The player's research the save holds.
    pub research: PlayerResearch,
    /// The first owned hull id index the save had not minted.
    pub owned_hull_ids_next: u32,
    /// The play-time clock the save holds.
    pub clock: WorldClock,
    /// The player's table of civilization relations the save holds.
    pub relations: CivilizationRelations,
    /// The start role's goal record the save holds.
    pub goal: GoalRecord,
    /// The encounter record the save holds.
    pub encounters: Encounters,
    /// The run's cheat arming and mark the save holds.
    pub cheats: RunCheats,
}

/// Seed `world` with everything a Load resumes: the session, the saved
/// ledger, chart, jobs and owned hull counter, the player ship the scenario's player spawn
/// thaws, the camera view its controller opens at, the seed and start role, the canister counter
/// past every saved id, and the saved transients and player controls, with the clocks held until
/// they are back.
///
/// An armed world is disarmed first. The saved ledger is restored only on
/// the frame the world arms, and "Load last save" resumes over a live world
/// whose config would otherwise stay armed through the reload.
pub fn resume_world(
    world: &mut World,
    folder: WorldFolder,
    lock: WorldLock,
    header: &WorldSaveHeader,
    state: WorldSaveState,
) {
    world.remove_resource::<WorldConfig<NovaLayeredWorld>>();
    let first_frame_assets = super::assets::first_frame_asset_paths(&state);
    let WorldSaveState {
        player,
        sectors,
        canister_ids_next,
        owned_hull_ids_next,
        transients,
        combat,
        ship_orders,
        ship_legs,
        dock_forecasts,
        contacts,
        collider_queries,
        rng,
        scenario,
        chart,
        jobs,
        postings,
        station_visits,
        ledgers,
        research,
        clock,
        relations,
        goal,
        start,
        encounters,
        cheats,
        music,
        interface,
        hull_section_codes,
        ..
    } = state;
    world.insert_resource(WorldSaveSession::opened(folder, lock, header));
    world.insert_resource(ResumedWorld {
        sectors,
        chart,
        jobs,
        postings,
        station_visits,
        ledgers,
        research,
        owned_hull_ids_next,
        clock,
        relations,
        goal,
        encounters,
        cheats,
    });
    world.insert_resource(ResumedScenario(scenario));
    world.insert_resource(ResumedCameraView(player.view));
    match player.controlled {
        SavedControlledType::Ship(ship) => world.insert_resource(ResumedSpaceship {
            id: ship.id,
            name: ship.name,
            transform: ship.transform,
            motion: ship.motion,
            ship: ship.ship,
            fleet: player.fleet,
            terms: ship.terms,
        }),
        SavedControlledType::Station(station) => world.insert_resource(ResumedStationControl {
            station,
            fleet: player.fleet,
        }),
    }
    world.insert_resource(OpenWorldSession {
        seed: header.seed,
        role: header.role.clone(),
        start,
    });
    world
        .resource_mut::<CargoCanisterIdAllocator>()
        .resume_after(CargoCanisterRuntimeId(canister_ids_next));
    hold_resumed_transients(
        world,
        transients,
        player.controls,
        (
            player.fleet_orders,
            (ship_orders, ship_legs),
            combat,
            (dock_forecasts, contacts, collider_queries),
        ),
        rng,
        (music, interface, player.view.handback, hull_section_codes),
        first_frame_assets,
    );
}

/// The `Update` save systems in their order: the request, then the writer
/// poll, which starts a waiting snapshot on the frame the last write
/// finishes. They run while a session is open. The snapshot itself is
/// [`snapshot_world`], at the end of the frame.
pub(crate) fn save_systems() -> ScheduleConfigs<ScheduleSystem> {
    (request_world_save, poll_world_writer)
        .chain()
        .run_if(resource_exists::<WorldSaveSession>)
}

/// Seed the ledger, the owned hull counter, the chart, the jobs, the
/// postings, the station visits, the clock, the civilization relations, the
/// goal record and the encounters `Cleanup` just cleared with the save's, on
/// the frame the world arms.
///
/// # Panics
///
/// When a [`ResumedWorld`] is still there on a frame the world was already
/// armed: it came too late, and the sectors already streamed from the seed.
pub(crate) fn restore_resumed_world(world: &mut World) {
    let Some(config) = world.get_resource_ref::<WorldConfig<NovaLayeredWorld>>() else {
        return;
    };
    assert!(
        config.is_added(),
        "nova_world_base: a ResumedWorld was inserted after the open world armed; a Load must \
         insert it before the scenario loads"
    );
    let ResumedWorld {
        sectors,
        chart,
        jobs,
        postings,
        station_visits,
        ledgers,
        research,
        owned_hull_ids_next,
        clock,
        relations,
        goal,
        encounters,
        cheats,
    } = world
        .remove_resource::<ResumedWorld>()
        .expect("run only with a ResumedWorld");
    world.resource_mut::<FrozenSectors>().restore(sectors);
    *world.resource_mut::<Chart>() = chart;
    *world.resource_mut::<Jobs>() = jobs;
    *world.resource_mut::<JobPostings>() = postings;
    *world.resource_mut::<StationVisits>() = station_visits;
    world.resource_mut::<StationLedgers>().restore(ledgers);
    *world.resource_mut::<PlayerResearch>() = research;
    // Before any mint: a Load mints no start ship id.
    *world.resource_mut::<OwnedHullIdAllocator>() =
        OwnedHullIdAllocator::restored(owned_hull_ids_next);
    *world.resource_mut::<WorldClock>() = clock;
    *world.resource_mut::<CivilizationRelations>() = relations;
    *world.resource_mut::<GoalRecord>() = goal;
    *world.resource_mut::<Encounters>() = encounters;
    // After the scenario load's teardown began a new run: the Load is the
    // same run.
    world.insert_resource(cheats);
}

/// Want a save when the world first arms and when the player crosses into
/// another sector, and spend the session when its run ends.
///
/// A run ends when the config it armed with is removed or replaced, and when
/// the scenario reloads under it: the reload clears the ledger and the world
/// streams from the seed again, with the same config.
pub(crate) fn request_world_save(
    config: Option<Res<WorldConfig<NovaLayeredWorld>>>,
    scenario: Option<Res<CurrentScenario>>,
    current: Option<Res<CurrentSector>>,
    mut session: ResMut<WorldSaveSession>,
) {
    if session.armed && scenario.is_some_and(|scenario| scenario.is_changed()) {
        session.spent = true;
    }
    match config {
        Some(config) if session.armed && config.is_changed() => session.spent = true,
        Some(_) if !session.armed => {
            session.armed = true;
            // Not left to the crossing below: a world that starts in the
            // sector the last world ended in never changes `CurrentSector`.
            session.wanted.get_or_insert(SaveReason::Crossing);
        }
        Some(_) => {}
        None if session.armed => session.spent = true,
        None => {}
    }
    if session.spent {
        return;
    }
    if current.is_some_and(|current| current.is_changed()) && session.wanted.is_none() {
        session.wanted = Some(SaveReason::Crossing);
    }
}

/// Run condition: a save session is open and currently wants a snapshot at the
/// end of this frame.
pub(crate) fn save_wanted(session: Option<Res<WorldSaveSession>>) -> bool {
    session.is_some_and(|session| session.wanted.is_some())
}

/// Take the snapshot of the wanted save at the end of this frame, and start
/// its writer or keep it for the writer that runs.
///
/// Runs in `Last` ([`NovaWorldBaseSystems::Checkpoint`]), after every writer
/// of the frame, so the snapshot is the frame the player saw, and the next
/// frame's time and input come after it. It only reads the world: what a
/// save needs settled is settled by the world's own systems on every frame,
/// saved or not.
///
/// A spent session, no player ship (dead, or not spawned yet) or no armed
/// world drops the request: there is nothing to save, and the last good save
/// stays. A body that cannot freeze yet, or a Load that still holds the
/// world it put back, holds the request to a later frame, for at
/// most [`SAVE_SETTLING_FRAMES_MAX`] frames on which virtual time advanced.
/// A leave save takes the world where the pause stopped it: its held frames
/// count too, so a body that settles only as the world runs fails the leave
/// save instead of moving it. Frames a Load holds do not count: a Load that
/// does not finish is refused, and the refusal drops the request.
///
/// [`NovaWorldBaseSystems::Checkpoint`]: crate::NovaWorldBaseSystems::Checkpoint
pub(crate) fn snapshot_world(world: &mut World) {
    let Some(session) = world.get_resource::<WorldSaveSession>() else {
        return;
    };
    let Some(wanted) = session.wanted else {
        return;
    };
    if wanted == SaveReason::Crossing && session.leave == Some(LeaveSaveType::Saving) {
        let mut session = world.resource_mut::<WorldSaveSession>();
        session.wanted = None;
        session.settling_frames = 0;
        info!("nova_world_base: a crossing save is skipped during the leave save");
        return;
    }
    if session.spent {
        let mut session = world.resource_mut::<WorldSaveSession>();
        session.wanted = None;
        session.settling_frames = 0;
        if wanted == SaveReason::Leave {
            session.fail_save(wanted, "the world ended; the last save is kept".to_string());
        }
        return;
    }
    // The sectors behind a crossing leave over the next frames, and a snapshot
    // cannot finish while they do: a body that stays still touches one that
    // goes. Asking first saves a copy of every live cell per frame of the wait.
    // Retire bounds that wait itself, so it does not count here. A leave save
    // does not wait: the world it saves is paused.
    if wanted == SaveReason::Crossing && sectors_are_retiring::<NovaLayeredWorld>(world) {
        return;
    }
    let players: Vec<Entity> = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .collect();
    let ([player], true) = (
        players.as_slice(),
        world.contains_resource::<WorldConfig<NovaLayeredWorld>>(),
    ) else {
        let mut session = world.resource_mut::<WorldSaveSession>();
        session.wanted = None;
        session.settling_frames = 0;
        if wanted == SaveReason::Leave {
            session.fail_save(
                wanted,
                "no player ship in an open world to save; the last save is kept".to_string(),
            );
        }
        return;
    };
    let (header, state) = match take_snapshot(world, *player, wanted) {
        Ok(snapshot) => snapshot,
        Err(unsettled @ SectorSnapshotError::Unsettled { .. }) => {
            let time = world.resource::<Time<Virtual>>();
            let advanced = time.delta() > Duration::ZERO;
            // A Load's hold is bounded by its own refusal, not by this one.
            let held = time.is_paused() && !ClockFreeze::is_resuming(world.get_resource());
            let mut session = world.resource_mut::<WorldSaveSession>();
            let leave = wanted == SaveReason::Leave;
            session.settling_frames += u32::from(advanced || (leave && held));
            if session.settling_frames > SAVE_SETTLING_FRAMES_MAX {
                let reason = format!("{unsettled}; it did not settle");
                session.wanted = None;
                session.settling_frames = 0;
                session.fail_save(wanted, reason);
            } else {
                let waiting = WorldSaveStatus::Waiting(unsettled.to_string());
                // Logged once per reason, not per frame: an unsettled body
                // can hold a save for hundreds of frames.
                if session.status != waiting {
                    info!("nova_world_base: the save waits: {unsettled}");
                    session.status = waiting;
                }
            }
            return;
        }
        Err(
            refused @ (SectorSnapshotError::UnownedBody { .. }
            | SectorSnapshotError::UnsavedDock { .. }
            | SectorSnapshotError::NoDurableId { .. }
            | SectorSnapshotError::DuplicateId { .. }
            | SectorSnapshotError::InvalidSavedState { .. }),
        ) => {
            let mut session = world.resource_mut::<WorldSaveSession>();
            session.wanted = None;
            session.settling_frames = 0;
            session.fail_save(wanted, refused.to_string());
            return;
        }
    };
    let mut session = world.resource_mut::<WorldSaveSession>();
    assert!(
        wanted != SaveReason::Crossing || session.leave != Some(LeaveSaveType::Saving),
        "a crossing snapshot cannot be taken during a live leave save"
    );
    session.wanted = None;
    session.settling_frames = 0;
    session.status = WorldSaveStatus::Writing;
    if session.writer.is_some() {
        if session.pending.is_some() {
            info!("nova_world_base: a newer snapshot replaces the one waiting for the writer");
        }
        session.pending = Some(Box::new((wanted, header, state)));
    } else {
        session.start_writer(wanted, header, state);
    }
}

/// A snapshot of the open world for a folder that is not its own, as
/// [`write_world`] takes it. The world's own save, its session and its next
/// checkpoint do not change.
///
/// `None` without a save session, a player ship or an armed world: there is
/// nothing to copy. An error names what cannot freeze on this frame. Call it in
/// `Last`, after [`NovaWorldBaseSystems::Checkpoint`], as the session does.
///
/// [`NovaWorldBaseSystems::Checkpoint`]: crate::NovaWorldBaseSystems::Checkpoint
pub fn copy_open_world(
    world: &mut World,
) -> Option<Result<(WorldSaveHeader, WorldSaveState), String>> {
    let spent = world.get_resource::<WorldSaveSession>()?.spent;
    if spent || !world.contains_resource::<WorldConfig<NovaLayeredWorld>>() {
        return None;
    }
    let player = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .single(world)
        .ok()?;
    Some(take_snapshot(world, player, SaveReason::Crossing).map_err(|error| error.to_string()))
}

/// Read the whole open world into a header and a state, and check that a Load
/// takes them. Only reads the world.
fn take_snapshot(
    world: &mut World,
    player: Entity,
    wanted: SaveReason,
) -> Result<(WorldSaveHeader, WorldSaveState), SectorSnapshotError> {
    let unsettled = |world: &World, label: &str, reason| SectorSnapshotError::Unsettled {
        label: label.to_string(),
        coord: world.resource::<CurrentSector>().0,
        reason: UnsettledBody { reason },
    };
    // The frames under a Load's hold show the save it came from: the request
    // waits for the first tick. Then the camera: a camera that is not ready
    // waits before the sectors are copied.
    let snapshot = (!ClockFreeze::is_resuming(world.get_resource::<ClockFreeze>()))
        .then_some(())
        .ok_or_else(|| unsettled(world, "the world", "it is still resuming"))
        .and_then(|()| {
            CameraView::capture(world)
                .ok_or_else(|| unsettled(world, "the player camera", "it is not ready"))
        })
        .and_then(|view| {
            let (transients, indices) = freeze_transients(world)?;
            let controls = freeze_controls(world, player, &indices)?;
            let combat = freeze_combat(world, &indices)?;
            let scenario = capture_scenario(world)?;
            let ship =
                freeze_ship(world, player).map_err(|reason| SectorSnapshotError::Unsettled {
                    label: "the player ship".to_string(),
                    coord: world.resource::<CurrentSector>().0,
                    reason,
                })?;
            let fleet =
                freeze_fleet(world).map_err(|(label, reason)| SectorSnapshotError::Unsettled {
                    label,
                    coord: world.resource::<CurrentSector>().0,
                    reason,
                })?;
            let fleet_orders = freeze_fleet_orders(world, player)?;
            let ship_orders = freeze_ship_orders(world)?;
            let dock_forecasts = freeze_dock_forecasts(world, &indices)?;
            let contacts = freeze_contacts(world, &indices)?;
            let collider_queries = freeze_collider_queries(world, &indices)?;
            let ship_legs = freeze_ship_legs(world, &indices)?;
            let music = save_music(world)
                .map_err(|reason| SectorSnapshotError::InvalidSavedState { reason })?;
            let interface = freeze_interface(world, player, wanted)?;
            let hull_section_codes = freeze_section_codes(world)?;
            // Last: it copies every live cell, and a refusal above drops the copy.
            let sectors = snapshot_sectors::<NovaLayeredWorld>(world)?;
            Ok((
                sectors,
                transients,
                (
                    combat,
                    (ship_orders, ship_legs),
                    (dock_forecasts, contacts, collider_queries),
                ),
                scenario,
                ship,
                fleet,
                controls,
                fleet_orders,
                view,
                (music, interface, hull_section_codes),
            ))
        });
    let (
        sectors,
        transients,
        (combat, (ship_orders, ship_legs), (dock_forecasts, contacts, collider_queries)),
        scenario,
        ship,
        fleet,
        controls,
        fleet_orders,
        view,
        (music, interface, hull_section_codes),
    ) = snapshot?;

    let body = world.entity(player);
    let mut transform = *body
        .get::<Transform>()
        .expect("a player ship has a transform");
    // The physics pose, not the interpolated transform that trails it.
    if let Some((position, rotation)) = body.get::<Position>().zip(body.get::<Rotation>()) {
        transform.translation = position.0;
        transform.rotation = rotation.0;
    }
    let motion = (
        body.get::<LinearVelocity>()
            .map_or(Vec3::ZERO, |linear| linear.0),
        body.get::<AngularVelocity>()
            .map_or(Vec3::ZERO, |angular| angular.0),
    );
    let credits = body
        .get::<ShipCredits>()
        .expect("a scenario ship has credits")
        .0;
    let name = body
        .get::<Name>()
        .expect("a scenario ship has a name")
        .to_string();
    // A controlled station is its cell's body: its record keeps it, and the
    // player's names it. A controlled ship belongs to no cell.
    let controlled = match body.get::<GeneratedBodyId>() {
        Some(id) if body.contains::<StationMarker>() => SavedControlledType::Station(id.clone()),
        _ => SavedControlledType::Ship(Box::new(SavedControlledShip {
            id: body
                .get::<nova_events::prelude::EntityId>()
                .cloned()
                .expect("the open world's controlled ship is a scenario object with an id"),
            name: name.clone(),
            transform,
            motion,
            ship: ship.clone(),
            terms: body
                .get::<FlownTerms>()
                .expect("a controlled ship carries its terms")
                .0
                .clone(),
        })),
    };
    // The catalog the world armed over: the arming check refuses any other.
    let items = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .generator
        .items()
        .clone();
    let research = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .generator
        .parts()
        .research()
        .clone();
    let canister_ids_next = world
        .resource::<CargoCanisterIdAllocator>()
        .next_unminted()
        .0;
    let owned_hull_ids_next = world.resource::<OwnedHullIdAllocator>().next_unminted();
    let player_sector = world.resource::<CurrentSector>().0;
    let chart = world.resource::<Chart>().clone();
    let jobs = world.resource::<Jobs>().clone();
    let postings = world.resource::<JobPostings>().clone();
    let station_visits = world.resource::<StationVisits>().clone();
    let ledgers = world.resource::<StationLedgers>().clone();
    let player_research = world.resource::<PlayerResearch>().clone();
    let clock = *world.resource::<WorldClock>();
    let relations = world.resource::<CivilizationRelations>().clone();
    let rng = world
        .query_filtered::<&WyRand, With<GlobalRng>>()
        .single(world)
        .expect("an open world has its one seeded GlobalRng")
        .clone();
    let goal = world.resource::<GoalRecord>().clone();
    let role = world
        .resource::<GameStartRoles>()
        .get_role(&world.resource::<OpenWorldSession>().role);
    let goal_steps: Vec<GoalStepDesignId> = role.map_or_else(Vec::new, |role| {
        role.goal.steps.iter().map(|step| step.id.clone()).collect()
    });
    let start = world.resource::<OpenWorldSession>().start.clone();
    let encounters = world.resource::<Encounters>().clone();
    // A build with no command shell arms nothing: its run is clean.
    let cheats = world
        .get_resource::<RunCheats>()
        .copied()
        .unwrap_or_default();
    let encounter_designs = world.resource::<GameEncounters>().clone();
    let saved_at_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let designs = world.resource::<GameShipDesigns>().clone();
    let hull = match ship.design() {
        ShipDesignSource::Prototype { id, .. } => designs
            .get_design(id)
            .map_or_else(|| id.to_string(), |design| design.name.clone()),
        ShipDesignSource::Inline(_) => name.clone(),
    };
    let fleet_counts = SavedFleet {
        owned_ships: owned_ships(world, &sectors),
        escorts: fleet.len() as u32,
        owned_stations: chart
            .stations()
            .iter()
            .filter(|station| station.owned)
            .count() as u32,
    };
    // A world with no derived goal progress yet lists no milestone.
    let progress = world
        .get_resource::<GoalProgress>()
        .cloned()
        .unwrap_or_default();
    let objectives = open_objectives(&chart, &jobs, Some(&items), None, &progress, &goal)
        .into_iter()
        .map(|objective| match objective {
            OpenObjectiveType::Job { title, .. } => SavedObjective {
                kind: SavedObjectiveType::Job,
                title,
                lines: Vec::new(),
            },
            OpenObjectiveType::Milestone { line, .. } => SavedObjective {
                kind: SavedObjectiveType::Goal,
                title: progress.title.clone(),
                lines: vec![SavedObjectiveLine {
                    label: line.label,
                    have: line.have,
                    need: line.need,
                }],
            },
        })
        .collect();
    let chart_summary = SavedChart::of(&chart, &jobs);

    let session = world.resource::<WorldSaveSession>();
    // Set again when the write starts: a snapshot that waits for a writer
    // takes the generation after that writer's.
    let generation = session.generation + 1;
    let header = WorldSaveHeader {
        format: WORLD_SAVE_VERSION.to_string(),
        name: session.name.clone(),
        seed: session.seed,
        role: session.role.clone(),
        game_version: env!("CARGO_PKG_VERSION").to_string(),
        saved_at_unix,
        generation,
        player_sector,
        credits,
        play_seconds: clock.play_seconds,
        hull,
        fleet: fleet_counts,
        objectives,
        chart: chart_summary,
    };
    let state = WorldSaveState {
        format: WORLD_SAVE_VERSION.to_string(),
        generation,
        player: SavedPlayer {
            controlled,
            view,
            fleet,
            controls,
            fleet_orders,
        },
        sectors,
        canister_ids_next,
        owned_hull_ids_next,
        transients,
        combat,
        ship_orders,
        ship_legs,
        dock_forecasts,
        contacts,
        collider_queries,
        rng,
        scenario,
        chart,
        jobs,
        postings,
        station_visits,
        ledgers,
        research: player_research,
        clock,
        relations,
        goal,
        start,
        encounters,
        cheats,
        music,
        interface,
        hull_section_codes,
    };
    state
        .player
        .view
        .validate()
        .map_err(|fault| SectorSnapshotError::InvalidSavedState {
            reason: format!("camera view: {fault}"),
        })
        .and_then(|()| {
            check_saved_ids(&state).map_err(|fault| match fault {
                SavedIdFault::Duplicate(id) => SectorSnapshotError::DuplicateId { id },
                fault => SectorSnapshotError::InvalidSavedState {
                    reason: fault.to_string(),
                },
            })
        })
        .and_then(|()| {
            state
                .chart
                .validate()
                .and_then(|()| state.jobs.validate())
                .and_then(|()| state.postings.validate(state.clock.play_seconds))
                .and_then(|()| state.station_visits.validate(state.clock.play_seconds))
                .and_then(|()| check_saved_visits(&state))
                .and_then(|()| check_saved_assignments(&state))
                .and_then(|()| check_saved_ledgers(&state))
                .and_then(|()| state.relations.validate(state.clock.play_seconds))
                .and_then(|()| {
                    state
                        .goal
                        .validate(&goal_steps, state.clock.play_seconds)
                        .map_err(|fault| fault.to_string())
                })
                .and_then(|()| {
                    state
                        .encounters
                        .validate(&encounter_designs, state.clock.play_seconds)
                        .map_err(|fault| fault.to_string())
                })
                .and_then(|()| check_saved_encounters(&state))
                .and_then(|()| check_saved_fleet(&state))
                .and_then(|()| check_saved_controls(&state))
                .and_then(|()| check_saved_items(&state, &items).map_err(|fault| fault.to_string()))
                .and_then(|()| {
                    check_saved_research(&state, &research).map_err(|fault| fault.to_string())
                })
                .and_then(|()| check_saved_stock(&state, &items))
                .and_then(|()| check_saved_rcs(&state, &designs))
                .and_then(|()| {
                    if state.hull_section_codes.is_empty() {
                        Ok(())
                    } else {
                        check_section_codes(&state, &designs, world.resource::<GameSections>())
                    }
                })
                .map_err(|reason| SectorSnapshotError::InvalidSavedState { reason })
        })?;
    Ok((header, state))
}

impl WorldSaveSession {
    /// Write `header` and `state` as the next generation, off the main
    /// thread.
    fn start_writer(
        &mut self,
        reason: SaveReason,
        mut header: WorldSaveHeader,
        mut state: WorldSaveState,
    ) {
        let generation = self.generation + 1;
        header.generation = generation;
        state.generation = generation;
        let folder = self.folder.clone();
        let lock = Arc::clone(&self._lock);
        let writer = IoTaskPool::get().spawn(async move {
            let written = write_world(&folder, &header, &state).map(|()| generation);
            drop(lock);
            written
        });
        self.writer = Some((reason, writer));
        self.status = WorldSaveStatus::Writing;
    }
}

/// How many ships the player owns parked at stations: every live owned hull
/// that is neither the player's own ship nor an escort of the fleet, plus
/// every hull parked at a frozen station of `sectors`.
fn owned_ships(world: &mut World, sectors: &FrozenSectors) -> u32 {
    let live = world
        .query_filtered::<Entity, (
            With<OwnedShipMarker>,
            Without<PlayerFleetMarker>,
            Without<PlayerSpaceshipMarker>,
        )>()
        .iter(world)
        .count();
    let frozen = sectors
        .iter()
        .flat_map(|(_, sector)| sector.bodies())
        .filter_map(|body| match body.body() {
            FrozenBodyType::Station(station, _) => Some(station),
            _ => None,
        })
        .flat_map(|station| station.parked())
        .count();
    (live + frozen) as u32
}

/// The loaded scenario's state for the save, or why it cannot be taken.
///
/// A save on any frame takes a running sequence or cinematic at its step
/// ([`SavedScenario::sequences`]). No loaded scenario is a fault: a world
/// save names its scenario, and an armed world without one is broken.
fn capture_scenario(world: &World) -> Result<SavedScenario, SectorSnapshotError> {
    let Some(scenario) = world.resource::<CurrentScenario>().0.as_ref() else {
        return Err(SectorSnapshotError::InvalidSavedState {
            reason: "no scenario is loaded; a world save names its scenario".to_string(),
        });
    };
    Ok(SavedScenario::capture(
        scenario,
        world,
        capture_comms_display(world),
    ))
}

impl Drop for WorldSaveSession {
    /// Detach a write in flight. Dropping its task would cancel a write that
    /// has not started and release the lock under one that has.
    fn drop(&mut self) {
        let Some((_, writer)) = self.writer.take() else {
            return;
        };
        IoTaskPool::get()
            .spawn(async move {
                if let Err(reason) = writer.await {
                    error!(
                        "nova_world_base: the world save failed after the world closed: {reason}"
                    );
                }
            })
            .detach();
    }
}

/// Record what a finished writer did, then start the snapshot that waited
/// for it. A spent session writes no waiting snapshot.
pub(crate) fn poll_world_writer(mut session: ResMut<WorldSaveSession>) {
    let Some((taken, writer)) = session.writer.as_mut() else {
        return;
    };
    let Some(written) = block_on(poll_once(writer)) else {
        return;
    };
    let taken = *taken;
    session.writer = None;
    assert!(
        taken != SaveReason::Leave || session.leave == Some(LeaveSaveType::Saving),
        "a leave writer finished without a live leave save"
    );
    // A crossing wanted before this poll still belongs to the live leave
    // frame. Last must not take it after we publish the terminal result.
    if taken == SaveReason::Leave && session.wanted == Some(SaveReason::Crossing) {
        session.wanted = None;
        session.settling_frames = 0;
        info!("nova_world_base: a crossing save is skipped during the leave save");
    }
    match written {
        Ok(generation) => {
            session.generation = generation;
            session.status = WorldSaveStatus::Saved { generation };
            if taken == SaveReason::Leave {
                session.leave = Some(LeaveSaveType::Saved { generation });
            }
        }
        Err(reason) => session.fail_save(taken, reason),
    }
    if let Some(pending) = session.pending.take() {
        let (taken, header, state) = *pending;
        if !session.spent {
            session.start_writer(taken, header, state);
        } else if taken == SaveReason::Leave {
            session.fail_save(taken, "the world ended; the last save is kept".to_string());
        }
    }
}
