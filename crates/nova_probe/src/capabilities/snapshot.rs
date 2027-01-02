//! The world-state snapshot: WHAT THE WORLD LOOKS LIKE right now, as one JSON
//! object - the counterpart to [`timeline`](super::timeline), which records
//! what HAPPENED.
//!
//! [`capture_snapshot`] is the whole serializer and it does no IO: give it a
//! `&mut World` and it returns the object. Everything else in this module is
//! plumbing around that one function - an env-gated sink, and the triggers that
//! decide when to call it. A future headless "JSON mode" that reads actions on
//! stdin and emits state on stdout is the same call with a different sink.
//!
//! ## What is in a snapshot
//!
//! A header (`schema`, `scenario`, `frame`, `elapsed`, `t_real`, `t_game`,
//! `game_state`, `new_game_scenario`, `world_seed`, `reason`), then:
//!
//! - `ui` - the screen a GUI player sees, as data: the pause rung, the command
//!   terminal model while the modal owns the screen (prompt, caret, parse,
//!   hint and the revealed scrollback rows with their kind), every named
//!   visible UI rect with a button flag, and the CRT glass slice (map contact
//!   code -> window px). What the process channel's pointer lane resolves
//!   against.
//! - `ships` - every [`SpaceshipRootMarker`]: identity, transform, velocity,
//!   aggregate health, mass, the collapse/defeat/neutralize flags, weapon
//!   locks, its `capabilities`, its `skin`, and its `sections`.
//! - `ships[].capabilities` - what the root is permitted to do (stop, goto,
//!   orbit, lock, rcs, point_defense), as the flight gate reads it. A root
//!   carrying no component is the all-enabled default.
//! - `ships[].cargo` - the hold and the purse: `capacity_g`, `used_g`,
//!   `free_g` (grams), `credits`, and `items` as `{item, count}` in
//!   [`ItemDesignId`](nova_gameplay::prelude::ItemDesignId) order, empty when
//!   the hold is.
//! - `ships[].docking` - whether a clamp holds the hull and to whom, and the
//!   approach: the nearest pair of free ports between the ship and its travel
//!   lock, measured the way the docking sight draws it and graded against the
//!   envelope the verb applies (`eligible`), whether or not it passes.
//! - `ships[].skin` - the DERIVED SKIN as a whole, for a clad ship: the relief
//!   histogram, how many plates have a flat top rather than a chamfered one,
//!   the mean flat area, the per-rule decoration
//!   tally, and every cell the derivation refused to clad with the reason. Null
//!   for a ship wearing none.
//! - `ships[].sections` - every [`SectionMarker`] child: id, prototype, class,
//!   local pose, health, alive/disabled, its `weapon` state when it carries
//!   one, and its `fixtures`.
//! - `ships[].sections[].fixtures` - every [`SectionFixture`] hanging off that
//!   section (skin plates, decor), with health and alive. A skin plate also
//!   carries `plate`: the shape's level, feet, edges and soft corners, the
//!   relief they read as, and
//!   every zone fact read off it. A decoration carries
//!   `stands_on`, which is the plate under it.
//! - `camera` - the player's view: the chase camera's `position` and
//!   `rotation` (looking down its local -Z), or `null` with no player ship.
//!   The radar picks the body under the centre of this view, so a pilot who
//!   wants a lock aims this, not the nose.
//! - `ordnance` - every torpedo and turret round in flight: owner, position,
//!   velocity, damage, remaining lifetime, target.
//! - `canisters` - every [`CargoCanister`]: numeric runtime id, position,
//!   velocity, and ordered item stacks.
//! - `beacons` - every [`BeaconMarker`]: id, label, position. The nav marks a
//!   scenario tells the player to fly to.
//! - `bodies` - every asteroid and planet: id, name, kind, position, the
//!   derived surface radius (a carved rock shrinks). The kind says whether
//!   it can be destroyed: every asteroid can, no planet can. A rock that was
//!   carved away is simply gone from the list.
//! - `mission` - what the player is being asked to do: the `objectives` on the
//!   HUD, the declared `outcome` (`null` in play, else the Victory or Defeat
//!   banner with its message), the `comms` lines the story feed has delivered
//!   so far, the objective `log` behind them (every card posted and completed,
//!   in order - what the `log` command prints), the `cinematic` playing
//!   over the top and whether it may be skipped, and the run's `cheats` mark.
//!   What an external pilot reads its goal from, and what a referee scores a
//!   driven run against.
//!
//! ## Why the skin, and why in this much detail
//!
//! Because it is the one subsystem a dump makes REPRODUCIBLE. The skin is a
//! pure function of structure - no RNG, the decoration hashed off the cell - so
//! the eight samples on a plate record are a complete repro of that tile, and a
//! defect can be pinned in a test instead of photographed. The derivation is
//! re-run here over the ship's live sections rather than read back off the
//! plates, which is also the only way to report a cell that carries NO plate.
//!
//! ## Why JSON, and why it diffs clean
//!
//! JSON, not RON: a snapshot is machine output nobody authors, the rest of the
//! probe wire format is already JSON, and the eventual stdout mode is a JSON
//! object per frame. RON stays the authoring format for content people write.
//!
//! Two snapshots of one world must be BYTE-IDENTICAL or the artifact is
//! useless for diffing, so:
//!
//! - **Order is value-derived.** Every list is sorted by a natural key. The
//!   general [`ordered`] helper uses the serialized record as a tie-break;
//!   canisters sort by their unique numeric runtime id. Never use entity,
//!   query, or hash order - a respawn renumbers entities and must not churn the
//!   diff.
//! - **Floats are rounded** to [`SNAPSHOT_DECIMALS`] decimals, and `-0.0` is
//!   normalized to `0.0`. Four decimals is 0.1 mm at world scale and about
//!   0.01 degrees on a quaternion, which is finer than anything worth reading
//!   and coarse enough to swallow the last bit of an `f32`.
//! - **References are named, never indexed.** A referenced entity (a lock, a
//!   projectile owner, a torpedo's target) resolves to its scenario
//!   [`EntityId`] or its [`Name`], and to `null` when it has neither. Canister
//!   records are the exception: their `id` is the stable runtime id, not an
//!   entity index.
//!
//! ## Arming and triggering
//!
//! Inert unless `NOVA_PROBE_SNAPSHOT` names a `.jsonl` sink (native only - the
//! browser has no filesystem). One snapshot is one line, appended and flushed,
//! so a run that panics keeps everything it took. Three triggers:
//!
//! | Trigger | Set | Fires |
//! |---------|-----|-------|
//! | `NOVA_PROBE_SNAPSHOT_FRAMES` | comma-separated [`FrameCount`] values | once per LISTED value, so `600,600` takes two snapshots of one frozen frame |
//! | [`SNAPSHOT_KEY`] | (always, when a keyboard exists) | on key press, for a hand-run game |
//! | [`probe_snapshot`] | (always) | wherever a script, an autopilot beat, or a driver calls it |
//!
//! Per-frame emission needs no rewrite: call [`probe_snapshot`] every frame and
//! the sink already appends one line each.

/// Glob-import surface for the world-state snapshot capability.
pub mod prelude {
    pub use super::{
        capture_snapshot, nova_snapshot, parse_snapshots, probe_snapshot, ProbeSnapshots,
        SnapshotPlugin, SnapshotSchedule, SNAPSHOT_DECIMALS, SNAPSHOT_FRAMES_PARAM, SNAPSHOT_KEY,
        SNAPSHOT_PARAM, SNAPSHOT_SCHEMA,
    };
}

use std::{
    collections::HashMap,
    fs::{File, OpenOptions, TryLockError},
    io::{BufWriter, Write},
    path::PathBuf,
};

use avian3d::prelude::{AngularVelocity, ComputedMass, LinearVelocity};
use bevy::{diagnostic::FrameCount, ecs::system::RunSystemOnce, prelude::*};
use nova_events::prelude::{EntityId, EntityTypeName};
use nova_gameplay::{
    prelude::{
        Allegiance, BeaconLabel, BeaconMarker, CargoCanister, CargoCanisterRuntimeId,
        DefeatedMarker, DominantWell, GameItems, GameObjectives, Health, HealthZeroMarker,
        IntegrityDisabledMarker, MapContactCode, NeutralizedMarker, PlayerSpaceshipMarker,
        ProjectileDamage, ProjectileOwner, RunCheats, SectionClass, SectionMarker, ShipCredits,
        ShipInventory, SpaceshipRootMarker, TempEntity, TempEntityState, TorpedoProjectileMarker,
        TurretBulletProjectileMarker,
    },
    GameStates, PauseStates,
};
use nova_hud::prelude::StoryFeed;
use nova_interface::{
    nova_command::prelude::{CommandTerminal, TerminalRowKind},
    terminal::{nova_os_window_px_showing, NovaOsFlightLog, NovaOsFlightLogEntryKind},
};
use nova_scenario::{
    prelude::{
        AsteroidMarker, CurrentOutcome, CurrentScenario, NewGameStart, OpenWorldSession,
        PlanetMarker, ScenarioWorldType, SpaceshipController,
    },
    world::NovaEventWorld,
};
use nova_ship::prelude::{
    derive_skin, muzzle_aim_error, on_target_cone, read_plates, read_structure, section_cell,
    skin_report, skin_summary, solve_decor, AITarget, Autopilot, AutopilotAction, BodyRadius,
    CombatLock, DecorKeepOut, DockedHelmType, DockedShip, DockingConnection, DockingPair,
    DockingPorts, GameStyles, LockedTurretLead, MountAuthority, PlacedPart, PlateReport,
    PlayerAutopilotCompleted, PointDefenseMount, RadarState, RailgunCharge, RailgunSectionInput,
    SectionAmmo, SectionBuildConfig, SectionExit, SectionFixture, SectionFootprint,
    SectionLinkPoints, SectionReload, ShipCapabilities, ShipDecorMarker, ShipSkin, ShipSkinMarker,
    ShipStyle, SkinReport, StructuralCollapseMarker, TorpedoArming, TorpedoBlast,
    TorpedoSectionInput, TorpedoTargetEntity, TorpedoTargetPosition, TorpedoType, TravelLock,
    TurretDefenseTarget, TurretSectionAimPoint, TurretSectionInput, TurretSectionMuzzleEntity,
    TurretSectionTargetInput, TurretSectionTargetRadius, WeaponsHot,
};

use crate::capabilities::{frametime::prelude::*, timeline::stamp};

/// Wire-format version of a snapshot object. Bump it when a field changes
/// meaning or disappears; adding a field does not need a bump, because a reader
/// that does not know a key ignores it.
///
/// `2` drops `applied[].state` from the lines the channel merges in: a field a
/// v0.12.0 driver reads is gone, which is exactly the case the rule above
/// names. The `radar.dwell_fill` gate landed in the same commit and does NOT
/// earn a bump - that field never shipped, so no reader outside this tree has
/// seen the shape it replaced.
/// `3` makes a player-locked turret's `on_target` false without a fresh intercept.
pub const SNAPSHOT_SCHEMA: u32 = 3;

/// Decimals every float in a snapshot is rounded to. See the module docs for
/// why the number is fixed rather than "whatever the float prints as".
pub const SNAPSHOT_DECIMALS: i32 = 4;

/// Param (via [`probe_param`], so `NOVA_PROBE_SNAPSHOT` on native) naming the
/// JSONL sink that arms [`nova_snapshot`].
pub const SNAPSHOT_PARAM: &str = "snapshot";

/// Param (`NOVA_PROBE_SNAPSHOT_FRAMES` on native) listing the [`FrameCount`]
/// values to snapshot at, comma-separated. A repeated value snapshots that
/// frame that many times, which is how a run proves its own determinism.
pub const SNAPSHOT_FRAMES_PARAM: &str = "snapshot_frames";

/// Key that takes a snapshot in a hand-run game (armed runs only).
pub const SNAPSHOT_KEY: KeyCode = KeyCode::F9;

/// Env-gated world-snapshot preset. Inert unless `NOVA_PROBE_SNAPSHOT` names a
/// sink (or an explicit [`out`](SnapshotPlugin::out) override is given, which
/// tests use to avoid process-global env races). See the module docs.
pub fn nova_snapshot() -> SnapshotPlugin {
    SnapshotPlugin {
        out: None,
        frames: None,
    }
}

/// Plugin returned by [`nova_snapshot`]. Construct it through that preset.
pub struct SnapshotPlugin {
    out: Option<PathBuf>,
    frames: Option<Vec<u32>>,
}

impl SnapshotPlugin {
    /// Force the sink path, bypassing the env lookup. For tests (env vars are
    /// process-global and race across parallel tests) and for callers that
    /// already resolved a run directory.
    pub fn out(mut self, path: impl Into<PathBuf>) -> Self {
        self.out = Some(path.into());
        self
    }

    /// Force the frame schedule, bypassing the env lookup.
    pub fn at_frames(mut self, frames: impl IntoIterator<Item = u32>) -> Self {
        self.frames = Some(frames.into_iter().collect());
        self
    }
}

impl Plugin for SnapshotPlugin {
    fn build(&self, app: &mut App) {
        crate::contract::declare(app, crate::contract::Capability::Snapshot);
        let Some(path) = self
            .out
            .clone()
            .or_else(|| probe_param(SNAPSHOT_PARAM).map(PathBuf::from))
        else {
            return;
        };
        let sink = match ProbeSnapshots::create(path) {
            Ok(sink) => sink,
            Err(error) => {
                // ERROR, not WARN, for the same reason the timeline's failure
                // is: the artifact was explicitly asked for, and `log_clean`
                // greps whole-word ERROR, so a lost sink fails the run instead
                // of thinning it.
                error!("nova probe: snapshot disabled: {error}");
                return;
            }
        };
        let frames = self.frames.clone().unwrap_or_else(parse_frame_schedule);
        info!(
            "nova probe: snapshot armed -> {:?} (frames {:?}, key {:?})",
            sink.path, frames, SNAPSHOT_KEY
        );
        app.insert_resource(sink);
        app.insert_resource(SnapshotSchedule(frames));
        // Last: after physics, transform propagation and every gameplay
        // system, so the snapshot is the state the frame ENDED in rather than
        // a half-stepped one.
        app.add_systems(Last, capture_triggered_snapshots);
    }
}

/// The [`FrameCount`] values an armed run snapshots at, in the order given.
///
/// A repeated value is honored rather than deduplicated: two snapshots of one
/// frozen frame is the determinism check, and it is the only way to take it.
#[derive(Resource, Debug, Clone, Default)]
pub struct SnapshotSchedule(pub Vec<u32>);

/// Parse `NOVA_PROBE_SNAPSHOT_FRAMES`. A malformed entry is dropped with a
/// warning rather than failing the run: the sink is still armed and the key
/// still works.
fn parse_frame_schedule() -> Vec<u32> {
    let Some(raw) = probe_param(SNAPSHOT_FRAMES_PARAM) else {
        return Vec::new();
    };
    raw.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .filter_map(|entry| match entry.parse::<u32>() {
            Ok(frame) => Some(frame),
            Err(error) => {
                warn!("nova probe: snapshot frame {entry:?} ignored: {error}");
                None
            }
        })
        .collect()
}

/// The live JSONL sink. Present only while the capability is armed, so
/// [`probe_snapshot`] can treat its absence as "not armed".
#[derive(Resource)]
pub struct ProbeSnapshots {
    sink: BufWriter<File>,
    path: PathBuf,
    written: u64,
}

impl ProbeSnapshots {
    fn create(path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
        }
        // SINGLETON GUARD, then truncate - the ordering the timeline sink
        // learned the hard way: a plain `File::create` truncates to offset 0
        // while an earlier writer's `BufWriter` keeps writing at its own
        // offset, splicing two streams into one line.
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| format!("could not create {}: {e}", path.display()))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(format!(
                    "another run is already writing {} - refusing to share the path",
                    path.display()
                ));
            }
            Err(TryLockError::Error(e)) => {
                return Err(format!("could not lock {}: {e}", path.display()));
            }
        }
        file.set_len(0)
            .map_err(|e| format!("could not truncate {}: {e}", path.display()))?;
        Ok(Self {
            sink: BufWriter::new(file),
            path,
            written: 0,
        })
    }

    /// Append one snapshot as a line and FLUSH it, so a panic a frame later
    /// cannot lose it.
    fn record(&mut self, snapshot: &serde_json::Value) {
        let line = snapshot.to_string();
        if let Err(error) = writeln!(self.sink, "{line}").and_then(|()| self.sink.flush()) {
            warn!("nova probe: snapshot write failed: {error}");
        }
        self.written += 1;
    }
}

/// Capture a snapshot and append it to the armed sink. A no-op when the
/// capability is not armed, so scripts call it unconditionally:
///
/// ```ignore
/// nova_probe::probe_snapshot(world, "beat: after the first salvo");
/// ```
pub fn probe_snapshot(world: &mut World, reason: &str) {
    if world.get_resource::<ProbeSnapshots>().is_none() {
        return;
    }
    let snapshot = capture_snapshot(world, reason);
    world.resource_mut::<ProbeSnapshots>().record(&snapshot);
}

/// Take the snapshots this frame's triggers ask for.
///
/// Exclusive because [`capture_snapshot`] reads the whole world; it costs
/// nothing on a frame that snapshots nothing, and the capability is not even
/// wired unless the run is armed.
fn capture_triggered_snapshots(world: &mut World) {
    let frame = world.resource::<FrameCount>().0;
    let scheduled = world
        .resource::<SnapshotSchedule>()
        .0
        .iter()
        .filter(|listed| **listed == frame)
        .count();
    for _ in 0..scheduled {
        probe_snapshot(world, "frame");
    }
    if world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|keys| keys.just_pressed(SNAPSHOT_KEY))
    {
        probe_snapshot(world, "key");
    }
}

/// Parse a whole JSONL snapshot file back into objects, preserving order.
/// Blank lines are skipped; a line that is not a snapshot is an error naming
/// its number, so a corrupt file is caught instead of silently dropping one.
pub fn parse_snapshots(contents: &str) -> Result<Vec<serde_json::Value>, String> {
    contents
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .filter(|value| {
                    value
                        .get("schema")
                        .and_then(serde_json::Value::as_u64)
                        .is_some()
                })
                .ok_or_else(|| format!("malformed snapshot line {}: {line:?}", i + 1))
        })
        .collect()
}

/// Serialize the whole world as one snapshot object. Pure: no IO, no world
/// mutation beyond the query state bevy builds to read it.
///
/// `reason` is recorded verbatim in the header so a multi-line sink says why
/// each line is there.
pub fn capture_snapshot(world: &mut World, reason: &str) -> serde_json::Value {
    let (t_real, frame, elapsed) = stamp(
        &world.resource::<Time<Real>>().clone(),
        world.resource::<FrameCount>(),
        world.get_resource::<NovaEventWorld>(),
    );
    // The game clock beside the wall clock: virtual seconds freeze with the
    // pause states, which is how a reader tells "frozen" from "running" -
    // `elapsed` (the scenario event clock) runs on its own cadence and cannot.
    let t_game = world.resource::<Time<Virtual>>().elapsed_secs_f64();
    let scenario = world
        .get_resource::<CurrentScenario>()
        .and_then(|current| current.0.as_ref().map(|config| config.id.clone()));
    let game_state = world
        .get_resource::<State<GameStates>>()
        .map(|state| format!("{:?}", state.get()));
    let playing = world
        .get_resource::<State<GameStates>>()
        .is_some_and(|state| state.get() == &GameStates::Playing);
    // The seed a generated world streams from: the scenario's own fixed seed,
    // or the New Game session's for a scenario that declares none. Null in a
    // void and in the menu, where a retained session is not a live world.
    let world_seed = world
        .get_resource::<CurrentScenario>()
        .and_then(|current| current.0.as_ref())
        .filter(|_| playing)
        .and_then(|scenario| match &scenario.world {
            ScenarioWorldType::Generated(config) => config.seed.or_else(|| {
                world
                    .get_resource::<OpenWorldSession>()
                    .map(|session| session.seed)
            }),
            ScenarioWorldType::Void(_) => None,
        });

    let mut q_ships = world.query_filtered::<Entity, With<SpaceshipRootMarker>>();
    let ship_entities: Vec<Entity> = q_ships.iter(world).collect();
    // The port search is a `SystemParam`, and the records below read a plain
    // `&World`: run it once here, before the world is borrowed shared.
    let docking = world.run_system_once(docking_pairs).unwrap_or_default();
    let mut q_ordnance = world.query_filtered::<Entity, Or<(
        With<TorpedoProjectileMarker>,
        With<TurretBulletProjectileMarker>,
    )>>();
    let ordnance_entities: Vec<Entity> = q_ordnance.iter(world).collect();

    let ships = ordered(
        ship_entities
            .into_iter()
            .map(|entity| ship_record(world, entity, docking.get(&entity)))
            .collect(),
    );
    let ordnance = ordered(
        ordnance_entities
            .into_iter()
            .map(|entity| ordnance_record(world, entity))
            .collect(),
    );
    let mut q_canisters = world.query_filtered::<Entity, With<CargoCanister>>();
    let canister_entities: Vec<Entity> = q_canisters.iter(world).collect();
    let mut canisters: Vec<_> = canister_entities
        .into_iter()
        .map(|entity| canister_record(world, entity))
        .collect();
    canisters.sort_by_key(|(id, _)| *id);
    for pair in canisters.windows(2) {
        assert_ne!(
            pair[0].0, pair[1].0,
            "duplicate CargoCanisterRuntimeId({}) in snapshot",
            pair[0].0
        );
    }
    let canisters = canisters
        .into_iter()
        .map(|(_, record)| record)
        .collect::<Vec<_>>();
    let mut q_beacons = world.query_filtered::<Entity, With<BeaconMarker>>();
    let beacon_entities: Vec<Entity> = q_beacons.iter(world).collect();
    let beacons = ordered(
        beacon_entities
            .into_iter()
            .map(|entity| beacon_record(world, entity))
            .collect(),
    );
    let mut q_bodies =
        world.query_filtered::<Entity, Or<(With<AsteroidMarker>, With<PlanetMarker>)>>();
    let body_entities: Vec<Entity> = q_bodies.iter(world).collect();
    let bodies = ordered(
        body_entities
            .into_iter()
            .map(|entity| body_record(world, entity))
            .collect(),
    );
    let ui = ui_block(world);
    let mission = mission_block(world);
    let camera = camera_block(world);
    let new_game_scenario = world
        .get_resource::<NewGameStart>()
        .and_then(|start| start.0.as_deref());

    serde_json::json!({
        "schema": SNAPSHOT_SCHEMA,
        "reason": reason,
        "scenario": scenario,
        "new_game_scenario": new_game_scenario,
        "game_state": game_state,
        "world_seed": world_seed,
        "frame": frame,
        "elapsed": elapsed,
        "t_real": t_real,
        "t_game": t_game,
        "ui": ui,
        "mission": mission,
        "ships": ships,
        "camera": camera,
        "canisters": canisters,
        "beacons": beacons,
        "bodies": bodies,
        "ordnance": ordnance,
    })
}

/// The player's chase camera pose, last frame's render: the view whose centre
/// the radar picks by. `null` while no player ship owns the camera.
pub(crate) fn camera_block(world: &mut World) -> serde_json::Value {
    let mut cameras = world
        .query_filtered::<&GlobalTransform, With<nova_ship::prelude::SpaceshipCameraController>>();
    cameras
        .iter(world)
        .next()
        .map_or(serde_json::Value::Null, |pose| {
            let (_, rotation, position) = pose.to_scale_rotation_translation();
            serde_json::json!({ "position": vec3(position), "rotation": quat(rotation) })
        })
}

/// What the player is being asked to do, as the HUD would show it: the
/// objective stack in display order, the declared outcome, every comms line
/// delivered so far in delivery order, the objective log behind them, the
/// scene playing over the top, and the run's cheat mark. Each list keeps its authored
/// order rather than a value sort, because the order IS the information -
/// the top objective is the current one and the last line is the newest.
///
/// A world without the resources (a headless rig with no scenario loader)
/// reads as a mission with nothing on it, never as a missing block.
pub(crate) fn mission_block(world: &World) -> serde_json::Value {
    let objectives: Vec<serde_json::Value> = world
        .get_resource::<GameObjectives>()
        .map(|objectives| {
            objectives
                .objectives
                .iter()
                .map(|objective| {
                    serde_json::json!({ "id": objective.id, "message": objective.message })
                })
                .collect()
        })
        .unwrap_or_default();
    let outcome = world
        .get_resource::<CurrentOutcome>()
        .and_then(|current| current.0.as_ref())
        .map_or(serde_json::Value::Null, |outcome| {
            serde_json::json!({
                "kind": format!("{:?}", outcome.outcome),
                "message": outcome.message,
            })
        });
    let comms: Vec<serde_json::Value> = world
        .get_resource::<StoryFeed>()
        .map(|feed| {
            feed.0
                .iter()
                .map(|line| {
                    serde_json::json!({
                        "speaker": line.speaker,
                        "text": line.text,
                        "objective": line.objective,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // Every objective card posted and completed, in order - the flight log,
    // which is what the `log` command prints. A card that goes up
    // and comes down between two reads leaves no trace in `objectives`; it
    // leaves one here, so a reader that samples the world can still see it
    // happened.
    let log: Vec<serde_json::Value> = world
        .get_resource::<NovaOsFlightLog>()
        .map(|log| {
            log.entries
                .iter()
                .filter_map(|entry| {
                    let kind = match entry.kind {
                        NovaOsFlightLogEntryKind::ObjectivePosted => "posted",
                        NovaOsFlightLogEntryKind::ObjectiveCompleted => "completed",
                        NovaOsFlightLogEntryKind::Comms | NovaOsFlightLogEntryKind::System => {
                            return None;
                        }
                    };
                    Some(serde_json::json!({
                        "kind": kind,
                        "id": entry.objective_id,
                        "message": entry.message,
                    }))
                })
                .collect()
        })
        .unwrap_or_default();
    // The scene the player is sitting through, and whether the skip binding
    // would end it. `inputs.live` cannot answer the second question: it lists
    // the whole raised context, so the skip action reads live through a scene
    // that refuses to be skipped.
    let cinematic = world.get_resource::<NovaEventWorld>().map_or_else(
        || serde_json::json!({ "playing": serde_json::Value::Null, "skippable": serde_json::Value::Null }),
        |scenario| {
            serde_json::json!({
                "playing": scenario.playing_cinematic(),
                "skippable": scenario.skippable_cinematic(),
            })
        },
    );
    // The run's cheat mark, the same one `cheats status` prints. A benchmark
    // that cannot see a cheat is not a benchmark.
    let cheats = world.get_resource::<RunCheats>().map_or_else(
        || serde_json::json!({ "armed": false, "marked": false }),
        |cheats| serde_json::json!({ "armed": cheats.is_armed(), "marked": cheats.is_marked() }),
    );
    serde_json::json!({
        "objectives": objectives,
        "outcome": outcome,
        "comms": comms,
        "log": log,
        "cinematic": cinematic,
        "cheats": cheats,
    })
}

/// One nav beacon, keyed by its scenario object id.
fn beacon_record(world: &World, entity: Entity) -> (String, serde_json::Value) {
    let id = label(world, entity);
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let record = serde_json::json!({
        "id": id,
        "label": world.get::<BeaconLabel>(entity).map(|label| label.0.clone()),
        "position": vec3(transform.translation),
    });
    (key(&id), record)
}

/// One asteroid or planet, keyed by its scenario object id. `radius` is the
/// derived surface the sim measures the body by, in world units; a carved
/// rock reports a smaller one after every remesh.
fn body_record(world: &World, entity: Entity) -> (String, serde_json::Value) {
    let id = label(world, entity);
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let kind = if world.get::<PlanetMarker>(entity).is_some() {
        "Planet"
    } else {
        "Asteroid"
    };
    let record = serde_json::json!({
        "id": id,
        "name": world.get::<Name>(entity).map(ToString::to_string),
        "kind": kind,
        "position": vec3(transform.translation),
        "radius": world.get::<BodyRadius>(entity).map(|radius| num(radius.0)),
    });
    (key(&id), record)
}

/// The radar gesture in flight, as the HUD's lock ring paints it: the slot the
/// gesture latched, the candidate under the ray, and the acquisition dwell -
/// which target is charging, for how long, and how long it needs.
///
/// `null` whenever the radar is not held: [`RadarState`] lives on the ship
/// only for the length of one gesture. Without the dwell a reader cannot tell
/// "the lock is charging" from "this contact cannot be locked", which is the
/// difference the ring shows a player at a glance. `dwell_fill` is itself
/// `null` when no dwell is running, for the reason stated on it below.
pub(crate) fn radar_record(world: &World, entity: Entity, namer: Namer) -> serde_json::Value {
    let Some(radar) = world.get::<RadarState>(entity) else {
        return serde_json::Value::Null;
    };
    // `dwell_fill` is a FRACTION OF A DWELL, so it says nothing when there is no
    // dwell: `dwell_fraction` returns 1.0 for a non-positive `needed`, which
    // published unguarded reads as "locked" the whole time the radar is held on
    // empty space - and the manual tells an agent to hold until it reaches 1.
    // The gate is the existence of a dwell and NOT `is_dwelling`, which also
    // goes false the instant the dwell completes: that moment is exactly the
    // 1.0 the reader is waiting for. The HUD's ring makes the same distinction.
    let dwelling = radar.dwell_target.is_some() && radar.dwell_needed > 0.0;
    serde_json::json!({
        "slot": radar.engaged.map(|slot| format!("{slot:?}")),
        "candidate": name_of(world, radar.candidate, namer),
        "dwell_target": name_of(world, radar.dwell_target, namer),
        "dwell_secs": num(radar.dwell_secs),
        "dwell_needed": num(radar.dwell_needed),
        "dwell_fill": dwelling.then(|| num(radar.dwell_fill())),
    })
}

/// The ship's autopilot as the HUD status line reads it: the engaged action
/// and its target, the phase, and the last action that completed. `null`
/// when the helm is manual.
pub(crate) fn autopilot_record(world: &World, entity: Entity, namer: Namer) -> serde_json::Value {
    let engaged = world.get::<Autopilot>(entity).map(|autopilot| {
        let (action, target) = match autopilot.action {
            AutopilotAction::Stop => ("Stop", serde_json::Value::Null),
            AutopilotAction::Goto { target } => ("Goto", namer(world, target)),
            AutopilotAction::GotoPos { position } => ("GotoPos", vec3(position)),
            AutopilotAction::Orbit { well, .. } => ("Orbit", namer(world, well)),
            // The velocity IS the goal, so it is what the record carries.
            AutopilotAction::MatchVelocity { velocity, .. } => ("MatchVelocity", vec3(velocity)),
            AutopilotAction::MatchTarget { target } => ("MatchTarget", namer(world, target)),
            AutopilotAction::DockApproach { station, .. } => {
                ("DockApproach", namer(world, station))
            }
        };
        serde_json::json!({
            "action": action,
            "target": target,
            "phase": format!("{:?}", autopilot.phase),
        })
    });
    let completed = world
        .get::<PlayerAutopilotCompleted>(entity)
        .map(|completed| match completed.action {
            AutopilotAction::Stop => "Stop",
            AutopilotAction::Goto { .. } => "Goto",
            AutopilotAction::GotoPos { .. } => "GotoPos",
            AutopilotAction::Orbit { .. } => "Orbit",
            AutopilotAction::MatchVelocity { .. } => "MatchVelocity",
            AutopilotAction::MatchTarget { .. } => "MatchTarget",
            AutopilotAction::DockApproach { .. } => "DockApproach",
        });
    serde_json::json!({
        "engaged": engaged,
        "completed": completed,
    })
}

/// The nearest pair of free ports between every ship holding a travel lock
/// and the ship it locks, keyed by the locking ship.
///
/// The mechanic's own search ([`DockingPorts::nearest_pair`], what the docking
/// sight draws), so a record can never disagree with the instrument or with
/// the verb. A ship with no lock, no free port, or a clamp already holding
/// either hull has no entry.
pub(crate) fn docking_pairs(
    ports: DockingPorts,
    ships: Query<(Entity, &TravelLock), With<SpaceshipRootMarker>>,
) -> HashMap<Entity, DockingPair> {
    ships
        .iter()
        .filter_map(|(ship, lock)| {
            let target = lock.0?;
            ports.nearest_pair(ship, target).map(|pair| (ship, pair))
        })
        .collect()
}

/// The ship's docking state as the DOCK chip and the docking sight read it.
///
/// `docked` and `connection` say whether a clamp holds this hull, and name
/// the other ship and the two reserved ports when one does. The connection
/// also carries the pair's `helm` (`"neutral"` or `"held"`), the ship holding
/// it (`helm_holder`, `null` in neutral), and whether THIS ship `drives` the
/// pair this tick. `pair` is the
/// approach: the nearest pair of free ports between this ship and its travel
/// lock, graded against the stricter of the two envelopes whether or not it
/// passes, so a reader watches the gap and the facing close all the way in
/// and `eligible` is the exact gate the verb applies. Faces and axes are
/// world-space in engine units; angles are degrees, because a reader compares
/// them to the authored cone and nobody authors radians. `pair` is `null`
/// while nothing is measurable: no lock, no free ports, or either hull
/// already docked.
pub(crate) fn docking_record(
    world: &World,
    entity: Entity,
    pair: Option<&DockingPair>,
    namer: Namer,
) -> serde_json::Value {
    let docked = world.get::<DockedShip>(entity);
    let connection = docked
        .and_then(|docked| world.get::<DockingConnection>(docked.connection))
        .map(|connection| {
            let (ship, my_port, their_port) = if connection.first_ship == entity {
                (
                    connection.second_ship,
                    connection.first_section,
                    connection.second_section,
                )
            } else {
                (
                    connection.first_ship,
                    connection.second_section,
                    connection.first_section,
                )
            };
            let (helm, holder) = match connection.helm {
                DockedHelmType::Neutral => ("neutral", None),
                DockedHelmType::Held(holder) => ("held", Some(namer(world, holder))),
                DockedHelmType::Station(station) => ("station", Some(namer(world, station))),
            };
            serde_json::json!({
                "ship": namer(world, ship),
                "my_port": namer(world, my_port),
                "their_port": namer(world, their_port),
                "helm": helm,
                "helm_holder": holder,
                "drives": docked.is_some_and(|docked| docked.drives),
            })
        });
    let pair = pair.map(|pair| {
        // `opposition` is the dot of the two outward axes, -1 when they look
        // straight at each other; the angle off that is what a pilot flies.
        let facing = (-pair.opposition).clamp(-1.0, 1.0).acos().to_degrees();
        serde_json::json!({
            "my_port": namer(world, pair.first_section),
            "their_port": namer(world, pair.second_section),
            "my_face": vec3(pair.first.face),
            "my_axis": vec3(pair.first.axis),
            "their_face": vec3(pair.second.face),
            "their_axis": vec3(pair.second.axis),
            "gap": num(pair.gap),
            "facing_deg": num(facing),
            "relative_speed": num(pair.relative_speed),
            "relative_spin_dps": num(pair.relative_spin.to_degrees()),
            "capture_distance": num(pair.envelope.capture_distance),
            "capture_deg": num(pair.envelope.capture_angle.to_degrees()),
            "maximum_relative_speed": num(pair.envelope.maximum_relative_speed),
            "maximum_relative_spin_dps": num(pair.envelope.maximum_relative_angular_speed.to_degrees()),
            "gap_holds": pair.gap_holds(),
            "facing_holds": pair.facing_holds(),
            "motion_holds": pair.motion_holds(),
            "eligible": pair.is_eligible(),
        })
    });
    serde_json::json!({
        "docked": connection.is_some(),
        "connection": connection,
        "pair": pair,
    })
}

/// The screen a GUI player sees, as data: the pause rung, the terminal model
/// while the command modal owns the screen, every named clickable rect, and the
/// CRT glass slice. This is what makes a driven `pointer to "Resume"` honest -
/// the driver clicks what it was told exists.
pub(crate) fn ui_block(world: &mut World) -> serde_json::Value {
    let pause = world
        .get_resource::<State<PauseStates>>()
        .map(|state| format!("{:?}", state.get()));
    let modal_up = world
        .get_resource::<State<PauseStates>>()
        .is_some_and(|state| *state.get() == PauseStates::Commands);
    let computer = world
        .get_resource::<CommandTerminal>()
        .filter(|_| modal_up)
        .map(|terminal| {
            serde_json::json!({
                "prompt": terminal.prompt(),
                "cursor": terminal.cursor(),
                "parse": format!("{:?}", terminal.parse_status()),
                "hint": terminal.completion_hint(),
                "scrollback": scrollback(terminal),
            })
        });
    serde_json::json!({
        "pause": pause,
        "computer": computer,
        "targets": ui_targets(world),
        "glass": glass_census(world),
    })
}

/// The CRT's scrollback as the player can scroll it: every revealed row,
/// oldest first, with its kind. The rows a reveal still holds back
/// ([`CommandTerminal::has_pending_boot_rows`]) are not rows yet, and the
/// terminal keeps no more than the UI draws, so this is the whole reach.
fn scrollback(terminal: &CommandTerminal) -> Vec<serde_json::Value> {
    terminal
        .scrollback()
        .iter()
        .map(|row| {
            let kind = match row.kind {
                TerminalRowKind::Input => "input",
                TerminalRowKind::Output => "output",
                TerminalRowKind::Dim => "dim",
                TerminalRowKind::Info => "info",
                TerminalRowKind::Warn => "warn",
                TerminalRowKind::Error => "error",
            };
            serde_json::json!({ "kind": kind, "text": row.text })
        })
        .collect()
}

/// Every laid-out, visible, named UI node: its logical-pixel rect and whether
/// it is a button. The same filter `ui_node_rect` applies, so a name in here
/// is one a pointer gesture can resolve.
fn ui_targets(world: &mut World) -> Vec<serde_json::Value> {
    let mut query = world.query::<(
        Entity,
        &Name,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>();
    let nodes: Vec<(String, Vec2, Vec2, Entity)> = query
        .iter(world)
        .filter(|(_, _, _, _, visibility)| visibility.get())
        .filter_map(|(entity, name, node, transform, _)| {
            let scale = node.inverse_scale_factor();
            let size = node.size() * scale;
            if size.x <= 0.0 || size.y <= 0.0 {
                return None;
            }
            let min = transform.translation * scale - size * 0.5;
            Some((name.to_string(), min, size, entity))
        })
        .collect();
    ordered(
        nodes
            .into_iter()
            .map(|(name, min, size, entity)| {
                let button = world.get::<bevy::ui_widgets::Button>(entity).is_some();
                let record = serde_json::json!({
                    "name": name,
                    "rect": [px(min.x), px(min.y), px(size.x), px(size.y)],
                    "button": button,
                });
                (name, record)
            })
            .collect(),
    )
}

/// The CRT glass slice: every plotted map contact code with the WINDOW pixels
/// showing its blip - the blip's image-space centre pushed through the shipped
/// warp inverse - or null for one the picture does not include. The blips
/// carry no `Name`, so this is the pointer lane's only address for them.
fn glass_census(world: &mut World) -> Vec<serde_json::Value> {
    let mut codes: Vec<String> = world
        .query::<&MapContactCode>()
        .iter(world)
        .map(|code| code.0.clone())
        .collect();
    codes.sort();
    codes.dedup();
    codes
        .into_iter()
        .map(|code| {
            let shown = blip_labelled(world, &code).and_then(|blip| blip_window_px(world, blip));
            serde_json::json!({
                "code": code,
                "window_px": shown.map(|shown| [px(shown.x), px(shown.y)]),
            })
        })
        .collect()
}

/// The blip button whose label pill holds `code`, if the map has plotted one:
/// label `Text` -> pill -> blip, the reverse of how `spawn_blip` builds it.
fn blip_labelled(world: &mut World, code: &str) -> Option<Entity> {
    let mut texts = world.query::<(Entity, &Text)>();
    let label = texts
        .iter(world)
        .find(|(_, text)| text.0 == code)
        .map(|(entity, _)| entity)?;
    let pill = world.get::<ChildOf>(label)?.parent();
    let blip = world.get::<ChildOf>(pill)?.parent();
    world.get::<bevy::ui_widgets::Button>(blip)?;
    Some(blip)
}

/// Where the CRT shows `blip`, if it is plotted, visible, and on the picture.
fn blip_window_px(world: &mut World, blip: Entity) -> Option<Vec2> {
    if !world.get::<InheritedVisibility>(blip)?.get() {
        return None;
    }
    let node = world.get::<ComputedNode>(blip)?;
    let scale = node.inverse_scale_factor();
    if (node.size() * scale).cmple(Vec2::ZERO).any() {
        return None;
    }
    let image_px = world.get::<UiGlobalTransform>(blip)?.translation * scale;
    nova_os_window_px_showing(world, image_px)
}

/// A logical-pixel coordinate as the whole number the `ui` block prints.
/// Sub-pixel layout jitter is not something a pointer can aim at, and whole
/// numbers keep two snapshots of one screen byte-identical.
fn px(value: f32) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "screen coordinates are far inside i64"
    )]
    let rounded = f64::from(value).round() as i64;
    rounded
}

/// Sort `records` into a total, value-derived order and drop the keys.
///
/// The key is the record's natural id; its serialized form breaks a tie. So the
/// order never falls back to entity id or query order, and two snapshots of one
/// world diff clean even after a respawn renumbered every entity.
pub(crate) fn ordered(mut records: Vec<(String, serde_json::Value)>) -> Vec<serde_json::Value> {
    records.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.to_string().cmp(&b.1.to_string()))
    });
    records.into_iter().map(|(_, record)| record).collect()
}

/// Round to [`SNAPSHOT_DECIMALS`] and normalize `-0.0`, so one state always
/// prints the same bytes. NaN and infinity become `null`: JSON cannot spell
/// them, and a snapshot must not panic on a physics blow-up.
pub(crate) fn num(value: f32) -> serde_json::Value {
    let scale = 10f64.powi(SNAPSHOT_DECIMALS);
    let rounded = (f64::from(value) * scale).round() / scale;
    let rounded = if rounded == 0.0 { 0.0 } else { rounded };
    serde_json::Number::from_f64(rounded).map_or(serde_json::Value::Null, serde_json::Value::Number)
}

pub(crate) fn vec3(value: Vec3) -> serde_json::Value {
    serde_json::json!([num(value.x), num(value.y), num(value.z)])
}

/// A cell or a cardinal direction. Whole numbers, so nothing is rounded and
/// [`num`] does not apply.
fn ivec3(value: IVec3) -> serde_json::Value {
    serde_json::json!([value.x, value.y, value.z])
}

pub(crate) fn quat(value: Quat) -> serde_json::Value {
    serde_json::json!([num(value.x), num(value.y), num(value.z), num(value.w)])
}

pub(crate) fn health(value: Option<&Health>) -> serde_json::Value {
    value.map_or(
        serde_json::Value::Null,
        |health| serde_json::json!({ "current": num(health.current), "max": num(health.max) }),
    )
}

/// How a referenced entity is written: its scenario [`EntityId`], else its
/// [`Name`], else `null`. Never the entity index - that is not stable across
/// runs and would churn every diff.
pub(crate) fn label(world: &World, entity: Entity) -> serde_json::Value {
    world
        .get::<EntityId>(entity)
        .map(|id| id.0.clone())
        .or_else(|| world.get::<Name>(entity).map(ToString::to_string))
        .map_or(serde_json::Value::Null, serde_json::Value::String)
}

/// `label` for an optional reference, flattening "no target" and "target is
/// gone" into the same `null` - both mean nothing is being pointed at.
fn label_of(world: &World, entity: Option<Entity>) -> serde_json::Value {
    name_of(world, entity, &label)
}

/// How a record that may be printed for either reader writes an entity
/// reference: [`label`] in the raw snapshot, a player-visible name in the
/// player view ([`super::player_view`]).
pub(crate) type Namer<'a> = &'a dyn Fn(&World, Entity) -> serde_json::Value;

/// `namer` for an optional reference; `null` for none, as [`label_of`].
pub(crate) fn name_of(world: &World, entity: Option<Entity>, namer: Namer) -> serde_json::Value {
    entity.map_or(serde_json::Value::Null, |entity| namer(world, entity))
}

/// A string that identifies a record for sorting. Falls back to the empty
/// string, which sorts first and is then broken by the record itself.
pub(crate) fn key(value: &serde_json::Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// One live cargo canister, keyed and ordered by its stable runtime id.
fn canister_record(world: &World, entity: Entity) -> (u64, serde_json::Value) {
    let id = world
        .get::<CargoCanisterRuntimeId>(entity)
        .unwrap_or_else(|| panic!("live cargo canister {entity:?} has no runtime id"))
        .0;
    let canister = world
        .get::<CargoCanister>(entity)
        .expect("canister query returned an entity without CargoCanister");
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let record = serde_json::json!({
        "id": id,
        "position": vec3(transform.translation),
        "velocity": world
            .get::<LinearVelocity>(entity)
            .map(|velocity| vec3(velocity.0)),
        "stacks": canister
            .stacks()
            .map(|(item, count)| {
                serde_json::json!({ "item": item.as_str(), "count": count })
            })
            .collect::<Vec<_>>(),
    });
    (id, record)
}

/// One ship, keyed by its scenario object id. `pair` is the ship's docking
/// approach out of [`docking_pairs`], for a ship that has one.
fn ship_record(
    world: &World,
    entity: Entity,
    pair: Option<&DockingPair>,
) -> (String, serde_json::Value) {
    let id = label(world, entity);
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let skin = skin_index(world, entity);
    let sections = ordered(
        world
            .get::<Children>(entity)
            .map(|children| {
                children
                    .iter()
                    .filter(|child| world.get::<SectionMarker>(*child).is_some())
                    .map(|child| section_record(world, child, skin.as_ref()))
                    .collect()
            })
            .unwrap_or_default(),
    );

    let record = serde_json::json!({
        "id": id,
        "name": world.get::<Name>(entity).map(ToString::to_string),
        "allegiance": world.get::<Allegiance>(entity).map(|a| format!("{a:?}")),
        "controller": world.get::<SpaceshipController>(entity).map(controller_kind),
        "position": vec3(transform.translation),
        "rotation": quat(transform.rotation),
        "linear_velocity": world.get::<LinearVelocity>(entity).map(|v| vec3(v.0)),
        "angular_velocity": world.get::<AngularVelocity>(entity).map(|v| vec3(v.0)),
        // The ship root's own Health IS the aggregate: `aggregate_ship_health`
        // sums the living sections into it every frame, and pins `max` at the
        // running maximum so a destroyed section keeps its share of the
        // denominator.
        "health": health(world.get::<Health>(entity)),
        "mass": world.get::<ComputedMass>(entity).map(|m| num(m.value())),
        "collapsing": world.get::<StructuralCollapseMarker>(entity).is_some(),
        "defeated": world.get::<DefeatedMarker>(entity).is_some(),
        "neutralized": world.get::<NeutralizedMarker>(entity).is_some(),
        "weapons_hot": world.get::<WeaponsHot>(entity).map(|hot| hot.0),
        "capabilities": capabilities(world, entity),
        "cargo": cargo_record(world, entity),
        "travel_lock": label_of(world, world.get::<TravelLock>(entity).and_then(|lock| lock.0)),
        "combat_lock": label_of(world, world.get::<CombatLock>(entity).and_then(|lock| lock.0)),
        "ai_target": label_of(world, world.get::<AITarget>(entity).and_then(|target| target.0)),
        "autopilot": autopilot_record(world, entity, &label),
        "radar": radar_record(world, entity, &label),
        "docking": docking_record(world, entity, pair, &label),
        "gravity_well": label_of(world, world.get::<DominantWell>(entity).map(|well| well.0)),
        // The derived skin as a whole: the histogram, the measurements and the
        // cells it refused. Per-plate detail hangs off the plate's own fixture
        // record; this is the half no single plate can answer.
        "skin": skin.map(|skin| skin.summary),
        "sections": sections,
    });
    (key(&record["id"]), record)
}

/// A ship's hold and purse: `capacity_g`, `used_g`, `free_g` (grams),
/// `credits`, and `items` as `{item, count}` in item id order.
pub(crate) fn cargo_record(world: &World, entity: Entity) -> serde_json::Value {
    // `SpaceshipRootMarker` requires both, so a root without one is a bug.
    let inventory = world
        .get::<ShipInventory>(entity)
        .expect("a ship root carries a ShipInventory");
    let credits = world
        .get::<ShipCredits>(entity)
        .expect("a ship root carries ShipCredits");
    let items = world.resource::<GameItems>();
    serde_json::json!({
        "capacity_g": inventory.capacity_g(),
        "used_g": inventory.used_g(items),
        "free_g": inventory.free_g(items),
        "credits": credits.0,
        "items": inventory
            .stacks()
            .map(|(item, count)| {
                serde_json::json!({ "item": item.as_str(), "count": count })
            })
            .collect::<Vec<_>>(),
    })
}

/// One ship's derived skin, indexed the way a fixture record asks for it.
///
/// The dump RE-DERIVES rather than reading the plates back off the ship, and it
/// can: the skin is a pure function of the structure, so the derivation over a
/// live ship's sections is the same one that clad it. That is also the only way
/// to answer the other half - a cell that carries NO plate has no entity to
/// hang a record on, and "why is this hull face bare" is the question the dump
/// was asked for.
struct SkinIndex {
    /// Where the cell lattice this ship's sections stand on has its origin.
    phase: Vec3,
    /// One record per clad cell.
    rows: std::collections::HashMap<IVec3, serde_json::Value>,
    /// The ship-level summary.
    summary: serde_json::Value,
}

impl SkinIndex {
    /// The cell a live plate stands in, off its pose in its section's frame.
    ///
    /// Never off the plate's own translation alone: the derivation works in the
    /// SHIP's cells and a plate is parented to the section it clads.
    fn cell_of(&self, world: &World, plate: Entity, section: Entity) -> Option<IVec3> {
        let local = world.get::<Transform>(plate)?;
        let pose = world.get::<Transform>(section)?;
        Some(section_cell(
            pose.rotation * local.translation + pose.translation,
            self.phase,
        ))
    }
}

/// Derive `root`'s skin and index it, or `None` for a ship that wears none.
fn skin_index(world: &World, root: Entity) -> Option<SkinIndex> {
    if !world.get::<ShipSkin>(root).is_some_and(|skin| skin.0) {
        return None;
    }
    let sections: Vec<(
        &Transform,
        &SectionLinkPoints,
        Option<&SectionExit>,
        Option<&SectionFootprint>,
        Option<&SectionBuildConfig>,
    )> = world
        .get::<Children>(root)?
        .iter()
        .filter(|child| world.get::<SectionMarker>(*child).is_some())
        .filter_map(|child| {
            Some((
                world.get::<Transform>(child)?,
                world.get::<SectionLinkPoints>(child)?,
                world.get::<SectionExit>(child),
                world.get::<SectionFootprint>(child),
                world.get::<SectionBuildConfig>(child),
            ))
        })
        .collect();
    let placed: Vec<PlacedPart> = sections
        .iter()
        .map(|(pose, sockets, exit, footprint, _)| PlacedPart {
            position: pose.translation,
            rotation: pose.rotation,
            link_points: sockets.as_slice(),
            footprint: footprint.map_or(UVec3::ONE, |footprint| **footprint),
            exit: exit.map(|exit| exit.0),
        })
        .collect();

    let (structure, phase, _) = read_structure(&placed);
    if structure.is_empty() {
        return None;
    }
    let style = world
        .get::<ShipStyle>(root)
        .zip(world.get_resource::<GameStyles>())
        .and_then(|(worn, styles)| worn.resolve(styles))
        .map(|look| look.style);
    let mut plates = derive_skin(&structure);
    let decor = style.map_or_else(Vec::new, |style| {
        let keep_out = DecorKeepOut::of(
            sections.iter().filter_map(|(pose, .., config)| {
                Some((pose.translation, pose.rotation, &config.as_ref()?.0))
            }),
            &plates,
            phase,
        );
        solve_decor(&structure, &mut plates, style, &keep_out)
    });
    let readings = read_plates(&structure, &plates);
    let report = skin_report(&structure, &plates, &readings, style, &decor);

    Some(SkinIndex {
        phase,
        rows: report
            .plates
            .iter()
            .map(|row| (row.cell, plate_record(row)))
            .collect(),
        summary: skin_record(&report),
    })
}

/// The ship-level half of a skin dump: what the hull came out as, and what it
/// refused.
fn skin_record(report: &SkinReport) -> serde_json::Value {
    let histogram = |counted: &[nova_ship::prelude::ReliefCount]| {
        serde_json::Value::Object(
            counted
                .iter()
                .map(|count| {
                    (
                        count.relief.name().to_string(),
                        serde_json::json!(count.count),
                    )
                })
                .collect(),
        )
    };
    serde_json::json!({
        // The one line a human reads; every number in it is also a field.
        "summary": skin_summary(report),
        "plates": report.plates.len(),
        "shapes": report.shapes,
        "relief": histogram(&report.relief),
        // The measurements the shell-shape work is sized against: how many
        // plates have a whole flat top rather than a chamfered one, and how
        // much room the average plate offers a piece.
        "coplanar": report.coplanar,
        "leaning": report.leaning,
        "flat_area": num(report.flat_area),
        // STRUCTURE FACING VACUUM. The coverage rule's claim is that this is
        // zero, so anything else is a defect and the cells below say which.
        "bare_faces": report.bare_faces,
        "bare": report.bare.iter().map(|bare| serde_json::json!({
            "cell": ivec3(bare.cell),
            "reason": bare.reason.name(),
            "faces": bare.faces,
        })).collect::<Vec<_>>(),
        "decor": {
            "placed": report.decor,
            "off_flat": report.decor_off_flat,
            "unseated": report.decor_unseated,
            // How raked the ground under the decoration is, in radians. A piece
            // is bedded onto its plate's own top normal, so this reads the HULL
            // the pieces landed on rather than how far any of them leans off
            // its own footing.
            "tilt": num(report.decor_tilt),
            "relief": histogram(&report.decor_relief),
            "rules": report.rules.iter().map(|rule| serde_json::json!({
                "id": rule.id,
                "taken": rule.taken,
            })).collect::<Vec<_>>(),
        },
    })
}

/// One clad cell: the shape it wears, every fact read off it, and the piece
/// the greeble solve put on it.
fn plate_record(row: &PlateReport) -> serde_json::Value {
    let reading = &row.reading;
    serde_json::json!({
        "cell": ivec3(row.cell),
        "anchor": ivec3(row.anchor),
        "out": ivec3(row.out),
        // The shape, in the order its id spells it. These ARE the shape:
        // given them, the tile is reproducible offline.
        "level": row.shape.level,
        "feet": row.shape.feet,
        "edges": row.shape.edges.map(|edge| format!("{edge:?}")),
        "soft_corners": row.shape.soft_corners,
        "seat": row.shape.seat,
        "relief": reading.relief.name(),
        // Which corner slots stand beside an edge the hull falls away
        // across. The derivation falls an edge for exactly one reason - open
        // space stands across it.
        "fallen": row.fallen,
        // Whether the top inside the cell is ONE surface, and how much of the
        // cell the widest flat piece of it covers.
        "coplanar": row.coplanar,
        "flat_area": num(row.flat_area),
        "tilt": num(row.tilt),
        // The zone facts read off the plate.
        "along": ivec3(reading.along),
        "fall": ivec3(reading.fall),
        "run": reading.run,
        "border": reading.border,
        "enclosure": reading.enclosure,
        "height": reading.height,
        "depth": reading.depth,
        "fitting": reading.fitting,
        // What landed here, and by which of the two paths.
        "decor": row.decor.iter().map(|piece| serde_json::json!({
            "id": piece.id,
            "turns": piece.turns,
        })).collect::<Vec<_>>(),
    })
}

/// The controller kind, without its config: `None`, `Player` or `AI`.
fn controller_kind(controller: &SpaceshipController) -> &'static str {
    match controller {
        SpaceshipController::None => "None",
        SpaceshipController::Player(_) => "Player",
        SpaceshipController::AI(_) => "AI",
    }
}

/// One section, keyed by its ship-local id.
fn section_record(
    world: &World,
    entity: Entity,
    skin: Option<&SkinIndex>,
) -> (String, serde_json::Value) {
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let class = world.get::<SectionClass>(entity);
    let record = serde_json::json!({
        // The ship-local slot id; `prototype` is the catalog key it resolved.
        "id": label(world, entity),
        "prototype": world.get::<EntityTypeName>(entity).map(|name| name.0.clone()),
        "name": world.get::<Name>(entity).map(ToString::to_string),
        "class": class.map(|class| format!("{class:?}")),
        "position": vec3(transform.translation),
        "rotation": quat(transform.rotation),
        "health": health(world.get::<Health>(entity)),
        "alive": world.get::<HealthZeroMarker>(entity).is_none(),
        // Dead but still holding the ship together: it stopped working without
        // cutting the integrity graph.
        "disabled": world.get::<IntegrityDisabledMarker>(entity).is_some(),
        "weapon": weapon(world, entity, class, &label),
        "fixtures": fixtures(world, entity, skin),
    });
    (key(&record["id"]), record)
}

/// What the ship is permitted to do, as the gate reads it. A root carrying no
/// [`ShipCapabilities`] at all can do everything, so the record reports the
/// all-enabled default rather than null: a dump has to answer the question the
/// gate answers, not the one the spawn happened to author.
pub(crate) fn capabilities(world: &World, entity: Entity) -> serde_json::Value {
    let capabilities = world
        .get::<ShipCapabilities>(entity)
        .copied()
        .unwrap_or_default();
    serde_json::json!({
        "stop": capabilities.stop_enabled,
        "goto": capabilities.goto_enabled,
        "orbit": capabilities.orbit_enabled,
        "lock": capabilities.lock_enabled,
        "rcs": capabilities.rcs_enabled,
        "point_defense": capabilities.point_defense_enabled,
        "dock": capabilities.dock_enabled,
    })
}

/// How far a turret's PRIMARY muzzle points off its own aim point, in degrees,
/// or `None` for a section that has no muzzle or nothing to aim at.
///
/// The trigger says what the pilot (or the AI) WANTS; this says whether the
/// barrel can deliver it, and the section fire path spends a round only when
/// this is inside the gate returned alongside it. Without the pair a dump
/// cannot tell a mount that is shooting from one that is holding fire mid-slew
/// - the muzzle's bearing appears nowhere else in a snapshot.
///
/// The gate is the target's own angular size ([`on_target_cone`]), so it moves
/// with what the mount is shooting at: quoting the error against one fixed
/// number would read "on target" for a bearing that flies past a torpedo.
fn muzzle_aim_error_deg(world: &World, entity: Entity) -> Option<(f32, f32)> {
    let aim = world
        .get::<TurretSectionAimPoint>(entity)
        .and_then(|a| a.0)?;
    let muzzle = world.get::<TurretSectionMuzzleEntity>(entity)?.0;
    let pose = world.get::<GlobalTransform>(muzzle)?;
    let hit_radius = world
        .get::<TurretSectionTargetRadius>(entity)
        .and_then(|radius| radius.0);
    Some((
        muzzle_aim_error(pose.forward().into(), pose.translation(), aim).to_degrees(),
        on_target_cone(hit_radius, pose.translation().distance(aim)).to_degrees(),
    ))
}

/// A weapon section's live state, or `null` for a section that is not one.
///
/// Magazine and reload live on the SECTION entity; a section with no
/// [`SectionAmmo`] fires without limit, which is `null` rather than zero.
pub(crate) fn weapon(
    world: &World,
    entity: Entity,
    class: Option<&SectionClass>,
    namer: Namer,
) -> Option<serde_json::Value> {
    let kind = match class? {
        SectionClass::Turret => "turret",
        SectionClass::Torpedo => "torpedo_bay",
        SectionClass::Railgun => "railgun",
        _ => return None,
    };
    let firing = world
        .get::<TurretSectionInput>(entity)
        .map(|input| input.0)
        .or_else(|| {
            world
                .get::<TorpedoSectionInput>(entity)
                .map(|input| input.0)
        })
        .or_else(|| {
            world
                .get::<RailgunSectionInput>(entity)
                .map(|input| input.0)
        });
    let aim_error = muzzle_aim_error_deg(world, entity);
    let locked_intercept = world.get::<ChildOf>(entity).and_then(|parent| {
        let ship = parent.parent();
        let mount = world.get::<PointDefenseMount>(entity)?;
        if mount.authority != MountAuthority::PlayerLock
            || world.get::<PlayerSpaceshipMarker>(ship).is_none()
        {
            return None;
        }
        Some(
            world
                .get::<CombatLock>(ship)
                .and_then(|lock| lock.0)
                .is_some_and(|target| {
                    world.entities().contains(target)
                        && world
                            .get::<LockedTurretLead>(entity)
                            .zip(world.get_resource::<Time<Fixed>>())
                            .is_some_and(|(lead, time)| lead.matches(target, time.elapsed()))
                }),
        )
    });
    let on_target = if locked_intercept == Some(false) {
        Some(false)
    } else {
        aim_error.map(|(error, gate)| error <= gate)
    };
    Some(serde_json::json!({
        "kind": kind,
        // `firing` is the trigger. `on_target` is the primary muzzle's aim gate,
        // including intercept validity for a player lock. Neither reports a shot.
        "firing": firing,
        // Only a railgun has one. A lance that is charging has already
        // committed - the trigger is long released - so `firing` alone cannot
        // tell a probe whether a shot is on its way.
        "charge": world.get::<RailgunCharge>(entity).map(|charge| match charge {
            RailgunCharge::Ready => serde_json::Value::Null,
            RailgunCharge::Charging { elapsed } => serde_json::json!(num(*elapsed)),
        }),
        "aim_error_deg": aim_error.map(|(error, _)| num(error)),
        "on_target_gate_deg": aim_error.map(|(_, gate)| num(gate)),
        "on_target": on_target,
        "locked_intercept_valid": locked_intercept,
        "ammo": world.get::<SectionAmmo>(entity).map(|ammo| serde_json::json!({
            "rounds": ammo.rounds,
            "capacity": ammo.capacity,
        })),
        "reload": world.get::<SectionReload>(entity).map(|reload| serde_json::json!({
            "elapsed": num(reload.elapsed),
            "delay": num(reload.delay),
            "amount": reload.amount,
        })),
        // A turret aims at a POINT, not an entity: `target` is the world-space
        // point it was told to hit, `aim_point` the lead solution it steers
        // for. `defense_target` is the one entity a mount holds - the inbound
        // torpedo its point-defense is assigned to - and `authority` says WHO
        // is working the mount, which on a player hull is the whole question
        // (a fired round with `authority: "FlightComputer"` is the ship
        // defending itself, not the player shooting).
        "target": world
            .get::<TurretSectionTargetInput>(entity)
            .and_then(|target| target.0)
            .map(vec3),
        "aim_point": world
            .get::<TurretSectionAimPoint>(entity)
            .and_then(|aim| aim.0)
            .map(vec3),
        "defense_target": name_of(
            world,
            world.get::<TurretDefenseTarget>(entity).and_then(|target| target.0),
            namer,
        ),
        "authority": world
            .get::<PointDefenseMount>(entity)
            .map(|mount| format!("{:?}", mount.authority)),
    }))
}

/// Every fixture hanging off `section`, at any depth (a greeble bolted to a
/// plate is a fixture on a fixture), keyed by kind + name.
///
/// Recursion does not stop at a fixture and does not cross into another
/// section: sections are children of the ship ROOT, never of each other, so a
/// walk from one section can only reach its own dressing and render children.
fn fixtures(world: &World, section: Entity, skin: Option<&SkinIndex>) -> Vec<serde_json::Value> {
    let mut found = Vec::new();
    collect_fixtures(world, section, skin, None, &mut found);
    ordered(found)
}

/// `cell` is the clad cell the walk is currently INSIDE: `None` at the section,
/// and the plate's own cell everywhere under a plate. That is what lets a
/// greeble say which plate it stands on - its own pose is on top of the plate's
/// surface rather than at the middle of the cell, so nothing about its
/// transform alone would answer.
fn collect_fixtures(
    world: &World,
    parent: Entity,
    skin: Option<&SkinIndex>,
    cell: Option<IVec3>,
    found: &mut Vec<(String, serde_json::Value)>,
) {
    let Some(children) = world.get::<Children>(parent) else {
        return;
    };
    for child in children.iter() {
        let cell = match world.get::<ShipSkinMarker>(child).is_some() {
            true => skin.and_then(|skin| skin.cell_of(world, child, parent)),
            false => cell,
        };
        if world.get::<SectionFixture>(child).is_some() {
            found.push(fixture_record(world, child, parent, skin, cell));
        }
        collect_fixtures(world, child, skin, cell, found);
    }
}

/// One fixture: what it is, what it hangs off, where it sits in its parent's
/// frame, and whether it is still there.
///
/// `shape` is a skin plate's [`ShellShape`](nova_ship::prelude::ShellShape) id,
/// and it is the ANCHOR the skin dump extends from: `plate` carries the parts
/// that spell that shape, the relief they read as, and every zone fact read
/// off it. One serializer, not two.
///
/// `plate` is null on a plate whose cell the CURRENT structure no longer derives
/// one for - a section died and took the neighbourhood with it, while the plate
/// beside it survived. That is a real state and the null says so rather than
/// inventing a reading.
///
/// A decoration answers `stands_on` instead: the plate under it, and whether
/// that plate is a surface or a crease. It is the placement complaint in one
/// field.
fn fixture_record(
    world: &World,
    entity: Entity,
    parent: Entity,
    skin: Option<&SkinIndex>,
    cell: Option<IVec3>,
) -> (String, serde_json::Value) {
    let plate = world.get::<ShipSkinMarker>(entity);
    let decor = world.get::<ShipDecorMarker>(entity).is_some();
    let kind = if plate.is_some() {
        "skin_plate"
    } else if decor {
        "skin_decor"
    } else {
        "fixture"
    };
    let row = cell.zip(skin).and_then(|(cell, skin)| skin.rows.get(&cell));
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let record = serde_json::json!({
        "kind": kind,
        "name": world.get::<Name>(entity).map(ToString::to_string),
        "attached_to": label(world, parent),
        "shape": plate.map(|plate| plate.0.id()),
        "position": vec3(transform.translation),
        "rotation": quat(transform.rotation),
        "health": health(world.get::<Health>(entity)),
        "alive": world.get::<HealthZeroMarker>(entity).is_none(),
        "plate": plate.map(|_| row.cloned().unwrap_or(serde_json::Value::Null)),
        "stands_on": decor.then(|| row.map_or(serde_json::Value::Null, |row| serde_json::json!({
            "cell": row["cell"],
            "relief": row["relief"],
            "coplanar": row["coplanar"],
            "flat_area": row["flat_area"],
            "tilt": row["tilt"],
        }))),
    });
    (format!("{kind}/{}", key(&record["name"])), record)
}

/// One round or torpedo in flight, keyed by kind + owner.
///
/// The two carry damage differently and the record says so rather than
/// flattening it: a round has an authored [`ProjectileDamage`], a torpedo has a
/// [`TorpedoBlast`] it only spends when it fuzes, always as `Explosive`.
fn ordnance_record(world: &World, entity: Entity) -> (String, serde_json::Value) {
    let torpedo = world.get::<TorpedoProjectileMarker>(entity).is_some();
    let kind = if torpedo { "torpedo" } else { "bullet" };
    let transform = world.get::<Transform>(entity).copied().unwrap_or_default();
    let owner = label_of(
        world,
        world.get::<ProjectileOwner>(entity).map(|owner| owner.0),
    );
    let damage = if let Some(blast) = world.get::<TorpedoBlast>(entity) {
        serde_json::json!({
            "kind": "Explosive",
            "amount": num(blast.damage),
            "radius": num(blast.radius),
        })
    } else if let Some(damage) = world.get::<ProjectileDamage>(entity) {
        serde_json::json!({
            "kind": format!("{:?}", damage.kind),
            "amount": num(damage.amount),
            "power": num(damage.power),
        })
    } else {
        serde_json::Value::Null
    };

    let record = serde_json::json!({
        "kind": kind,
        // Torpedo only: WHICH ordnance type this is. Two bays on one hull can
        // load different torpedoes, and every other field here - owner, damage,
        // lifetime - is identical between them, so without this a snapshot
        // cannot tell a Lance from a Serpent.
        "type": world
            .get::<TorpedoType>(entity)
            .map(|torpedo_type| torpedo_type.name.clone()),
        "owner": owner,
        "allegiance": world.get::<Allegiance>(entity).map(|a| format!("{a:?}")),
        "position": vec3(transform.translation),
        "velocity": world.get::<LinearVelocity>(entity).map(|v| vec3(v.0)),
        "damage": damage,
        "lifetime": world.get::<TempEntity>(entity).map(|total| serde_json::json!({
            "total": num(total.0),
            "remaining": world
                .get::<TempEntityState>(entity)
                .map(|state| num(state.remaining_secs())),
        })),
        // Torpedo only: what it is chasing, where it last saw it, and whether
        // its safety has let go yet.
        "target": label_of(
            world,
            world.get::<TorpedoTargetEntity>(entity).map(|target| target.0),
        ),
        "target_position": world.get::<TorpedoTargetPosition>(entity).map(|at| vec3(at.0)),
        "armed": world.get::<TorpedoArming>(entity).map(TorpedoArming::is_armed),
    });
    (format!("{kind}/{}", key(&record["owner"])), record)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use nova_gameplay::{prelude::DamageType, test_support::test_items};
    use nova_ship::prelude::{unit_cube_link_points, SectionReloadConfig};

    use super::*;

    /// A unique temp path per test (no clock: process id + counter).
    fn temp_sink() -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "nova_probe_snapshot_{}_{n}.jsonl",
            std::process::id()
        ))
    }

    fn rig() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<FrameCount>();
        app.insert_resource(test_items());
        app
    }

    #[test]
    fn an_aligned_locked_fallback_is_not_on_target() {
        let mut world = World::new();
        world.init_resource::<Time<Fixed>>();
        let target = world.spawn_empty().id();
        let ship = world
            .spawn((PlayerSpaceshipMarker, CombatLock(Some(target))))
            .id();
        let muzzle = world.spawn(GlobalTransform::IDENTITY).id();
        let turret = world
            .spawn((
                ChildOf(ship),
                PointDefenseMount {
                    authority: MountAuthority::PlayerLock,
                    ..default()
                },
                TurretSectionMuzzleEntity(muzzle),
                TurretSectionAimPoint(Some(Vec3::NEG_Z * 100.0)),
                LockedTurretLead::default(),
            ))
            .id();
        let read_weapon = |world: &World| {
            weapon(world, turret, Some(&SectionClass::Turret), &|_, _| {
                serde_json::Value::Null
            })
            .unwrap()
        };
        let locked = read_weapon(&world);
        assert_eq!(locked["aim_error_deg"], 0.0);
        assert_eq!(locked["on_target"], false);
        assert_eq!(locked["locked_intercept_valid"], false);

        world
            .get_mut::<PointDefenseMount>(turret)
            .unwrap()
            .authority = MountAuthority::FlightComputer;
        let computer = read_weapon(&world);
        assert_eq!(computer["on_target"], true);
        assert!(computer["locked_intercept_valid"].is_null());
    }

    /// A ship with one turret section carrying a magazine and one skin plate,
    /// plus a round of its own in flight. Every field group the schema claims,
    /// spawned the way production spawns it (markers, not bundles - the
    /// bundles need the whole asset stack).
    fn ship(app: &mut App, id: &str, at: Vec3) -> Entity {
        let root = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new(id),
                Name::new(id.to_string()),
                Allegiance::Player,
                SpaceshipController::None,
                Transform::from_translation(at),
                Health {
                    current: 120.0,
                    max: 200.0,
                },
                WeaponsHot(true),
            ))
            .id();
        let mut reload = SectionReload::from_config(
            SectionReloadConfig {
                delay: 4.0,
                amount: 5,
            },
            "base/PdcRound".into(),
        );
        reload.elapsed = 1.5;
        let section = app
            .world_mut()
            .spawn((
                SectionMarker,
                SectionClass::Turret,
                EntityId::new(format!("{id}_turret")),
                EntityTypeName::new("pdc_turret_section"),
                Name::new("Turret"),
                Transform::from_xyz(0.0, 1.0, -2.0),
                Health {
                    current: 130.0,
                    max: 130.0,
                },
                SectionAmmo {
                    rounds: 7,
                    capacity: 20,
                },
                reload,
                TurretSectionInput(true),
                ChildOf(root),
            ))
            .id();
        app.world_mut().spawn((
            SectionFixture,
            Name::new("Skin Plate a"),
            Transform::from_xyz(0.5, 0.0, 0.0),
            Health {
                current: 8.0,
                max: 12.0,
            },
            ChildOf(section),
        ));
        app.world_mut().spawn((
            TurretBulletProjectileMarker,
            ProjectileOwner(root),
            Transform::from_translation(at + Vec3::Z),
            ProjectileDamage {
                amount: 4.0,
                power: 1.0,
                kind: DamageType::Kinetic,
            },
            TempEntity(3.0),
        ));
        root
    }

    /// A clad ship: one hull cube, and the six plates the derivation lays on
    /// it, spawned the way `spawn_ship_skin` spawns them (children of the
    /// section, posed in ITS frame).
    fn clad_ship(app: &mut App, at: Vec3) -> Entity {
        let root = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("clad"),
                ShipSkin(true),
                Transform::from_translation(at),
            ))
            .id();
        let section = app
            .world_mut()
            .spawn((
                SectionMarker,
                EntityId::new("clad_hull"),
                SectionLinkPoints(unit_cube_link_points()),
                Transform::IDENTITY,
                ChildOf(root),
            ))
            .id();
        for cell in [
            IVec3::X,
            IVec3::NEG_X,
            IVec3::Y,
            IVec3::NEG_Y,
            IVec3::Z,
            IVec3::NEG_Z,
        ] {
            // Every face of a lone cube folds round all four of its edges, so
            // one flat shape stands in for the six.
            let folded = nova_ship::prelude::ShellShape::new(
                nova_ship::prelude::HALF,
                [nova_ship::prelude::HALF; 4],
                [nova_ship::prelude::ShellEdgeType::Fold; 4],
                [nova_ship::prelude::HALF; 4],
            )
            .expect("a legal shape");
            app.world_mut().spawn((
                SectionFixture,
                ShipSkinMarker(folded),
                Name::new(format!("Skin Plate {}", folded.id())),
                Transform::from_translation(cell.as_vec3()),
                ChildOf(section),
            ));
        }
        root
    }

    /// The skin half of the dump: a plate carries the parts that spell its
    /// shape, the relief they read as, and the zone facts read off it,
    /// and the ship carries the histogram and the cells the derivation refused.
    ///
    /// The shape is the part a repro needs. The skin is a pure function of
    /// the structure, so a dumped shape is a COMPLETE repro - the tile can be
    /// rebuilt offline from it and pinned in a test.
    #[test]
    fn a_clad_ship_carries_its_derivation_per_plate_and_a_summary_per_ship() {
        let mut app = rig();
        clad_ship(&mut app, Vec3::ZERO);
        app.update();

        let snapshot = capture_snapshot(app.world_mut(), "test");
        let ship = &snapshot["ships"][0];
        let skin = &ship["skin"];
        assert_eq!(skin["plates"], 6, "a lone cube is clad on all six faces");
        // Each face folds round its four edges; which plate owns the skirt at
        // each edge goes by face, so the six come out as three shapes.
        assert_eq!(skin["shapes"], 3, "a lone cube wears three shapes");
        assert_eq!(skin["relief"]["peak"], 6);
        assert_eq!(
            skin["coplanar"], 6,
            "a folded plate is flat inside its cell"
        );
        assert_eq!(skin["bare_faces"], 0, "nothing on a lone cube is bare");
        assert_eq!(skin["decor"]["placed"], 0, "it wears no style");
        assert!(skin["summary"]
            .as_str()
            .is_some_and(|line| line.contains("6 plate(s)")));

        let plate = ship["sections"][0]["fixtures"]
            .as_array()
            .expect("the plates are fixtures")
            .iter()
            .find(|fixture| fixture["plate"]["cell"] == serde_json::json!([0, 1, 0]))
            .expect("a plate stands on the roof of the cube");
        assert_eq!(plate["kind"], "skin_plate");
        assert_eq!(plate["shape"], "shell_2_2222_ffff_2222");
        assert_eq!(plate["plate"]["level"], 2);
        assert_eq!(plate["plate"]["feet"], serde_json::json!([2, 2, 2, 2]));
        assert_eq!(plate["plate"]["relief"], "peak");
        assert_eq!(plate["plate"]["out"], serde_json::json!([0, 1, 0]));
        assert_eq!(plate["plate"]["anchor"], serde_json::json!([0, 0, 0]));
        assert_eq!(
            plate["plate"]["fallen"], 15,
            "the hull falls away across every edge"
        );
        assert_eq!(plate["plate"]["coplanar"], true);
        assert_eq!(plate["plate"]["enclosure"], 0, "nothing stands beside it");
        assert_eq!(plate["plate"]["depth"], 1, "one cell of hull under it");
        assert_eq!(plate["plate"]["decor"], serde_json::json!([]));

        // A ship that wears no skin says so, rather than carrying an empty one.
        let mut bare = rig();
        self::ship(&mut bare, "player", Vec3::ZERO);
        bare.update();
        assert!(capture_snapshot(bare.world_mut(), "test")["ships"][0]["skin"].is_null());
    }

    /// The skin half diffs clean too: it is derived from the structure rather
    /// than read off entity order, so two dumps of one clad ship are the same
    /// bytes and two ships built back to front are the same bytes.
    #[test]
    fn a_clad_ship_dumps_the_same_bytes_twice_and_in_either_spawn_order() {
        let mut app = rig();
        clad_ship(&mut app, Vec3::ZERO);
        app.update();
        let first = capture_snapshot(app.world_mut(), "test").to_string();
        assert_eq!(first, capture_snapshot(app.world_mut(), "test").to_string());

        let mut second = rig();
        ship(&mut second, "player", Vec3::new(10.0, 0.0, 0.0));
        clad_ship(&mut second, Vec3::ZERO);
        second.update();
        let mut third = rig();
        clad_ship(&mut third, Vec3::ZERO);
        ship(&mut third, "player", Vec3::new(10.0, 0.0, 0.0));
        third.update();
        assert_eq!(
            capture_snapshot(second.world_mut(), "test").to_string(),
            capture_snapshot(third.world_mut(), "test").to_string(),
        );
    }

    #[test]
    fn canister_snapshots_order_same_content_by_numeric_runtime_id() {
        fn spawn_canisters(app: &mut App, ids: [u64; 2]) {
            let items = test_items();
            for id in ids {
                let mut canister = CargoCanister::new(&items, &"base/IronOre".into(), 2);
                canister.add(&items, &"base/HullPlate".into(), 1);
                app.world_mut().spawn((
                    canister,
                    CargoCanisterRuntimeId(id),
                    Transform::from_xyz(1.0, 2.0, 3.0),
                    LinearVelocity(Vec3::new(4.0, 5.0, 6.0)),
                ));
            }
        }

        let mut forward = rig();
        spawn_canisters(&mut forward, [10, 2]);
        forward.update();
        let first = capture_snapshot(forward.world_mut(), "test");
        let repeated = capture_snapshot(forward.world_mut(), "test");

        let mut backward = rig();
        spawn_canisters(&mut backward, [2, 10]);
        backward.update();
        let reverse_spawn = capture_snapshot(backward.world_mut(), "test");

        let expected = serde_json::json!([
            {
                "id": 2,
                "position": [1.0, 2.0, 3.0],
                "velocity": [4.0, 5.0, 6.0],
                "stacks": [
                    { "item": "base/HullPlate", "count": 1 },
                    { "item": "base/IronOre", "count": 2 },
                ],
            },
            {
                "id": 10,
                "position": [1.0, 2.0, 3.0],
                "velocity": [4.0, 5.0, 6.0],
                "stacks": [
                    { "item": "base/HullPlate", "count": 1 },
                    { "item": "base/IronOre", "count": 2 },
                ],
            },
        ]);
        assert_eq!(first["canisters"], expected);
        assert_eq!(first["canisters"], repeated["canisters"]);
        assert_eq!(first["canisters"], reverse_spawn["canisters"]);
    }

    #[test]
    #[should_panic(expected = "has no runtime id")]
    fn a_live_canister_without_runtime_id_fails_snapshot_capture() {
        let mut app = rig();
        // The spawn refuses a canister without an id, so the id is lost after.
        app.world_mut()
            .spawn((
                CargoCanister::new(&test_items(), &"base/IronOre".into(), 1),
                CargoCanisterRuntimeId(3),
            ))
            .remove::<CargoCanisterRuntimeId>();
        capture_snapshot(app.world_mut(), "test");
    }

    #[test]
    #[should_panic(expected = "duplicate CargoCanisterRuntimeId(7) in snapshot")]
    fn duplicate_canister_runtime_ids_fail_snapshot_capture() {
        let mut app = rig();
        for _ in 0..2 {
            app.world_mut().spawn((
                CargoCanister::new(&test_items(), &"base/IronOre".into(), 1),
                CargoCanisterRuntimeId(7),
                Transform::IDENTITY,
                LinearVelocity(Vec3::ZERO),
            ));
        }
        app.update();
        capture_snapshot(app.world_mut(), "test");
    }

    #[test]
    fn a_snapshot_carries_the_ship_its_sections_its_fixtures_and_its_ordnance() {
        let mut app = rig();
        ship(&mut app, "player", Vec3::new(1.0, 2.0, 3.0));
        app.update();

        let snapshot = capture_snapshot(app.world_mut(), "test");

        assert_eq!(snapshot["schema"], SNAPSHOT_SCHEMA);
        assert_eq!(snapshot["reason"], "test");
        let ship = &snapshot["ships"][0];
        assert_eq!(ship["id"], "player");
        assert_eq!(ship["allegiance"], "Player");
        assert_eq!(ship["controller"], "None");
        assert_eq!(ship["position"], serde_json::json!([1.0, 2.0, 3.0]));
        assert_eq!(ship["health"]["current"], 120.0);
        assert_eq!(ship["health"]["max"], 200.0);
        assert_eq!(ship["weapons_hot"], true);
        assert_eq!(ship["collapsing"], false);

        let section = &ship["sections"][0];
        assert_eq!(section["id"], "player_turret");
        assert_eq!(section["prototype"], "pdc_turret_section");
        assert_eq!(section["class"], "Turret");
        assert_eq!(section["alive"], true);
        assert_eq!(section["weapon"]["kind"], "turret");
        assert_eq!(section["weapon"]["firing"], true);
        assert_eq!(section["weapon"]["ammo"]["rounds"], 7);
        assert_eq!(section["weapon"]["reload"]["elapsed"], 1.5);

        let fixture = &section["fixtures"][0];
        assert_eq!(fixture["kind"], "fixture");
        assert_eq!(fixture["attached_to"], "player_turret");
        assert_eq!(fixture["health"]["current"], 8.0);
        assert_eq!(fixture["alive"], true);

        let round = &snapshot["ordnance"][0];
        assert_eq!(round["kind"], "bullet");
        assert_eq!(round["owner"], "player");
        assert_eq!(round["damage"]["kind"], "Kinetic");
        assert_eq!(round["damage"]["amount"], 4.0);
        assert_eq!(round["lifetime"]["total"], 3.0);
    }

    /// The cargo record is what a driver reads a trade, a transfer, or a
    /// mining haul off: the hold and the purse before and after one change.
    #[test]
    fn the_cargo_record_follows_the_hold_and_the_purse_through_a_change() {
        let mut app = rig();
        let items = test_items();
        let player = ship(&mut app, "player", Vec3::ZERO);
        app.world_mut().entity_mut(player).insert((
            ShipInventory::new(
                &items,
                100_000,
                [("base/IronOre".into(), 3), ("base/HullPlate".into(), 2)],
            ),
            ShipCredits(250),
        ));
        app.update();

        assert_eq!(
            capture_snapshot(app.world_mut(), "before")["ships"][0]["cargo"],
            serde_json::json!({
                "capacity_g": 100_000,
                "used_g": 50_000,
                "free_g": 50_000,
                "credits": 250,
                "items": [
                    { "item": "base/HullPlate", "count": 2 },
                    { "item": "base/IronOre", "count": 3 },
                ],
            }),
        );

        let mut entity = app.world_mut().entity_mut(player);
        let mut inventory = entity.get_mut::<ShipInventory>().unwrap();
        inventory.remove(&"base/HullPlate".into(), 2);
        inventory.add(&items, &"base/PdcRound".into(), 5);
        entity.get_mut::<ShipCredits>().unwrap().0 = 330;
        app.update();

        assert_eq!(
            capture_snapshot(app.world_mut(), "after")["ships"][0]["cargo"],
            serde_json::json!({
                "capacity_g": 100_000,
                "used_g": 31_000,
                "free_g": 69_000,
                "credits": 330,
                "items": [
                    { "item": "base/IronOre", "count": 3 },
                    { "item": "base/PdcRound", "count": 5 },
                ],
            }),
            "an emptied stack leaves the list and items keep id order",
        );
    }

    /// The whole point of the artifact: one state, one set of bytes. Two
    /// captures of the SAME frame must not differ, or a diff of two runs is
    /// noise.
    #[test]
    fn bodies_and_the_autopilot_say_where_the_ship_is_and_where_it_is_going() {
        use nova_gameplay::prelude::DominantWell;
        use nova_scenario::prelude::{AsteroidMarker, PlanetMarker};
        use nova_ship::prelude::{Autopilot, AutopilotAction, BodyRadius};

        let mut app = rig();
        assert_eq!(
            capture_snapshot(app.world_mut(), "test")["bodies"],
            serde_json::json!([])
        );
        let planet = app
            .world_mut()
            .spawn((
                PlanetMarker,
                EntityId::new("planetoid"),
                Name::new("Kestrel"),
                Transform::from_xyz(0.0, 0.0, -700.0),
                BodyRadius(66.0),
            ))
            .id();
        app.world_mut().spawn((
            AsteroidMarker,
            EntityId::new("rock"),
            Name::new("Rock"),
            Transform::from_xyz(30.0, 0.0, -150.0),
            BodyRadius(1.4),
        ));
        let ship = ship(&mut app, "cutter", Vec3::ZERO);
        app.world_mut().entity_mut(ship).insert((
            Autopilot::engage(AutopilotAction::Orbit {
                well: planet,
                plan: None,
            }),
            DominantWell(planet),
        ));

        let snapshot = capture_snapshot(app.world_mut(), "test");
        let bodies = snapshot["bodies"].as_array().expect("a list");
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[0]["id"], "planetoid");
        assert_eq!(bodies[0]["kind"], "Planet");
        assert_eq!(bodies[0]["name"], "Kestrel");
        assert_eq!(bodies[0]["radius"], 66.0);
        assert_eq!(bodies[1]["id"], "rock");
        assert_eq!(bodies[1]["kind"], "Asteroid");
        assert_eq!(
            bodies[1]["position"],
            serde_json::json!([30.0, 0.0, -150.0])
        );

        let me = &snapshot["ships"][0];
        assert_eq!(me["autopilot"]["engaged"]["action"], "Orbit");
        assert_eq!(me["autopilot"]["engaged"]["target"], "planetoid");
        assert_eq!(me["autopilot"]["engaged"]["phase"], "Align");
        assert_eq!(me["autopilot"]["completed"], serde_json::Value::Null);
        assert_eq!(me["gravity_well"], "planetoid");
    }

    /// Two ported hulls nose to nose, 30 m apart and square. The record
    /// carries the mechanic's own measurement of the pair, graded against the
    /// shipped envelope - the gap fails, the facing and the motion hold - and
    /// says no clamp holds either hull. The hull with no lock has no approach.
    #[test]
    fn the_docking_record_measures_the_pair_the_sight_draws() {
        use avian3d::prelude::{ComputedCenterOfMass, Position, Rotation};
        use nova_ship::prelude::{docking_section, DockingSectionConfig};

        let mut app = rig();
        let tender = ship(&mut app, "tender", Vec3::ZERO);
        let spar = ship(&mut app, "spar", Vec3::new(0.0, 0.0, -8.0));
        for (root, at, facing) in [
            (tender, Vec3::ZERO, Quat::IDENTITY),
            (
                spar,
                Vec3::new(0.0, 0.0, -8.0),
                Quat::from_rotation_y(std::f32::consts::PI),
            ),
        ] {
            app.world_mut().entity_mut(root).insert((
                Position(at),
                Rotation(facing),
                LinearVelocity(Vec3::ZERO),
                AngularVelocity(Vec3::ZERO),
                // The pair grades port-face motion about each hull's centre
                // of mass; a root avian has not weighed has no pair.
                ComputedCenterOfMass(Vec3::ZERO),
            ));
        }
        for (root, id) in [(tender, "dock_bow"), (spar, "dock_fore")] {
            app.world_mut().spawn((
                SectionMarker,
                EntityId::new(id),
                Transform::from_xyz(0.0, 0.0, -2.0),
                ChildOf(root),
                docking_section(DockingSectionConfig::default()),
            ));
        }
        app.world_mut()
            .entity_mut(tender)
            .insert(TravelLock(Some(spar)));

        let snapshot = capture_snapshot(app.world_mut(), "test");
        let ships = snapshot["ships"].as_array().expect("a list");
        let by_id = |id: &str| ships.iter().find(|ship| ship["id"] == id).expect(id);
        let docking = &by_id("tender")["docking"];
        assert_eq!(docking["docked"], false);
        assert_eq!(docking["connection"], serde_json::Value::Null);
        let pair = &docking["pair"];
        assert_eq!(pair["my_port"], "dock_bow");
        assert_eq!(pair["their_port"], "dock_fore");
        assert!((pair["gap"].as_f64().unwrap() - 3.0).abs() < 1e-3, "{pair}");
        assert!(pair["facing_deg"].as_f64().unwrap() < 0.1, "{pair}");
        assert_eq!(pair["capture_distance"], 1.0);
        assert_eq!(pair["capture_deg"], 15.0);
        assert_eq!(pair["gap_holds"], false);
        assert_eq!(pair["facing_holds"], true);
        assert_eq!(pair["motion_holds"], true);
        assert_eq!(pair["eligible"], false);
        assert_eq!(by_id("spar")["docking"]["pair"], serde_json::Value::Null);
    }

    #[test]
    fn a_snapshot_reports_the_declared_new_game_scenario_before_launch() {
        let mut app = rig();
        app.insert_resource(State::new(GameStates::MainMenu));
        app.insert_resource(NewGameStart(Some("fixture/frontier".into())));
        let menu = capture_snapshot(app.world_mut(), "test");
        assert_eq!(menu["new_game_scenario"], "fixture/frontier");
        assert!(menu["scenario"].is_null());
    }

    #[test]
    fn the_mission_block_and_the_beacons_say_what_the_player_is_asked_to_do() {
        use nova_gameplay::prelude::{AssetRef, Objective};
        use nova_hud::prelude::StoryLine;
        use nova_scenario::prelude::{
            OutcomeActionConfig, ScenarioConfig, ScenarioOutcomeKind, WorldExtentType,
        };

        let mut app = rig();
        // Before any scenario resource exists, the block is empty, not absent.
        let bare = capture_snapshot(app.world_mut(), "test");
        assert_eq!(bare["world_seed"], serde_json::Value::Null);
        assert_eq!(bare["mission"]["objectives"], serde_json::json!([]));
        assert_eq!(bare["mission"]["outcome"], serde_json::Value::Null);
        assert_eq!(bare["mission"]["comms"], serde_json::json!([]));
        assert_eq!(bare["mission"]["log"], serde_json::json!([]));
        assert_eq!(
            bare["mission"]["cinematic"],
            serde_json::json!({ "playing": null, "skippable": null })
        );
        assert_eq!(
            bare["mission"]["cheats"],
            serde_json::json!({ "armed": false, "marked": false })
        );
        assert_eq!(bare["beacons"], serde_json::json!([]));

        app.insert_resource(State::new(GameStates::MainMenu));
        app.insert_resource(OpenWorldSession {
            seed: 12_345,
            role: "industrial".into(),
            start: nova_scenario::prelude::StartingStation {
                id: nova_events::prelude::GeneratedBodyId::new(
                    nova_events::prelude::SectorCoord::new(1, 0, 0),
                    "cluster_1_0_0_station",
                    0,
                ),
                position: nova_events::prelude::Meters3::new(40_000.0, 0.0, 0.0),
                spawn: nova_events::prelude::Meters3::new(41_000.0, 0.0, 0.0),
            },
        });
        assert_eq!(
            capture_snapshot(app.world_mut(), "test")["world_seed"],
            serde_json::Value::Null,
            "a retained session seed is not a menu world seed"
        );

        app.insert_resource(State::new(GameStates::Playing));
        let open_world = ScenarioConfig::new(
            "open_world".to_string(),
            "Open World",
            AssetRef::default(),
            ScenarioWorldType::Generated(nova_scenario::prelude::GeneratedWorldConfig {
                loot_table: None,
                seed: None,
                bounds: None,
                extent: WorldExtentType::Unbounded,
                interface: nova_core::prelude::InterfaceFeatureType::ALL.to_vec(),
            }),
        );
        app.insert_resource(CurrentScenario(Some(open_world)));
        assert_eq!(
            capture_snapshot(app.world_mut(), "test")["world_seed"],
            12_345
        );

        app.insert_resource(GameObjectives {
            objectives: vec![
                Objective::new("burn", "Burn to the work mark."),
                Objective::new("stop", "Come to a full stop."),
            ],
            ..default()
        });
        app.insert_resource(CurrentOutcome(Some(OutcomeActionConfig::new(
            ScenarioOutcomeKind::Victory,
            "The shift is over.",
        ))));
        app.insert_resource(StoryFeed(vec![
            StoryLine {
                objective: None,
                speaker: "Halloran".to_string(),
                text: "Bring us to a full stop first.".to_string(),
                hint: None,
                dwell: None,
                icon: None,
                said_at: None,
            },
            StoryLine {
                objective: None,
                speaker: "Control".to_string(),
                text: "Copy.".to_string(),
                hint: None,
                dwell: None,
                icon: None,
                said_at: None,
            },
        ]));
        app.world_mut().spawn((
            BeaconMarker,
            EntityId::new("work_mark"),
            BeaconLabel::new("WORK MARK"),
            Transform::from_xyz(-50.0, 8.0, 90.0),
        ));
        app.world_mut().spawn((
            BeaconMarker,
            EntityId::new("alpha"),
            BeaconLabel::new("ALPHA"),
            Transform::from_xyz(1.0, 2.0, 3.0),
        ));

        let snapshot = capture_snapshot(app.world_mut(), "test");
        // Objectives and comms keep authored order: the top objective is the
        // current one, the last line the newest.
        assert_eq!(
            snapshot["mission"]["objectives"],
            serde_json::json!([
                { "id": "burn", "message": "Burn to the work mark." },
                { "id": "stop", "message": "Come to a full stop." },
            ])
        );
        assert_eq!(
            snapshot["mission"]["outcome"],
            serde_json::json!({ "kind": "Victory", "message": "The shift is over." })
        );
        assert_eq!(snapshot["mission"]["comms"][0]["speaker"], "Halloran");
        assert_eq!(snapshot["mission"]["comms"][1]["text"], "Copy.");
        // Beacons are value-ordered by id like every other entity list.
        assert_eq!(snapshot["beacons"][0]["id"], "alpha");
        assert_eq!(snapshot["beacons"][1]["id"], "work_mark");
        assert_eq!(snapshot["beacons"][1]["label"], "WORK MARK");
        assert_eq!(
            snapshot["beacons"][1]["position"],
            serde_json::json!([-50.0, 8.0, 90.0])
        );
    }

    /// The three shapes `dwell_fill` has to tell apart, over the gate that
    /// tells them apart. A driver holds until the fill reaches 1, so "no dwell
    /// is running" must not read as 1.0 (which `dwell_fraction` returns for a
    /// non-positive `needed`) and the completed dwell must still report 1.0 -
    /// which is why the gate is the existence of a dwell and not
    /// `is_dwelling`, that goes false on the very frame the reader waits for.
    #[test]
    fn dwell_fill_is_null_without_a_dwell_and_one_when_the_dwell_completes() {
        let mut world = World::new();
        let mark = world.spawn(EntityId::new("mark")).id();
        let ship = world.spawn(RadarState::default()).id();

        let record = radar_record(&world, ship, &label);
        assert_eq!(record["dwell_fill"], serde_json::Value::Null);
        assert_eq!(record["dwell_target"], serde_json::Value::Null);

        world.entity_mut(ship).insert(RadarState {
            dwell_target: Some(mark),
            dwell_secs: 0.5,
            dwell_needed: 2.0,
            ..default()
        });
        let record = radar_record(&world, ship, &label);
        assert_eq!(record["dwell_target"], "mark");
        assert_eq!(record["dwell_fill"], serde_json::json!(0.25));

        world.entity_mut(ship).insert(RadarState {
            dwell_target: Some(mark),
            dwell_secs: 2.0,
            dwell_needed: 2.0,
            ..default()
        });
        assert_eq!(
            radar_record(&world, ship, &label)["dwell_fill"],
            serde_json::json!(1.0),
            "the completed dwell is exactly the 1.0 a holding driver waits for"
        );
    }

    #[test]
    fn two_captures_of_one_frame_are_byte_identical() {
        let mut app = rig();
        ship(&mut app, "player", Vec3::ZERO);
        ship(&mut app, "raider", Vec3::new(10.0, 0.0, 0.0));
        app.update();

        let first = capture_snapshot(app.world_mut(), "test").to_string();
        let second = capture_snapshot(app.world_mut(), "test").to_string();

        assert_eq!(first, second);
    }

    /// ...and the bytes must not depend on the order the world happened to
    /// spawn things in. This is what rules out entity id and query order as
    /// the sort key: the two worlds hold the same ships, built back to front.
    #[test]
    fn spawn_order_does_not_change_the_bytes() {
        let mut forward = rig();
        ship(&mut forward, "alpha", Vec3::ZERO);
        ship(&mut forward, "beta", Vec3::new(10.0, 0.0, 0.0));
        forward.update();

        let mut backward = rig();
        ship(&mut backward, "beta", Vec3::new(10.0, 0.0, 0.0));
        ship(&mut backward, "alpha", Vec3::ZERO);
        backward.update();

        assert_eq!(
            capture_snapshot(forward.world_mut(), "test").to_string(),
            capture_snapshot(backward.world_mut(), "test").to_string()
        );
    }

    /// A rounded float and a normalized negative zero: `-0.0` and `0.0` are
    /// the same state and used to print differently, which is a dirty diff for
    /// nothing.
    #[test]
    fn floats_are_rounded_and_negative_zero_is_normalized() {
        assert_eq!(num(1.234_567_9), serde_json::json!(1.2346));
        assert_eq!(num(-0.0), serde_json::json!(0.0));
        assert_eq!(num(0.000_01), serde_json::json!(0.0));
        assert_eq!(num(f32::NAN), serde_json::Value::Null);
        assert_eq!(num(f32::INFINITY), serde_json::Value::Null);
    }

    #[test]
    fn the_sink_appends_one_line_per_snapshot() {
        let path = temp_sink();
        let mut app = rig();
        app.add_plugins(nova_snapshot().out(&path).at_frames([1, 1, 2]));
        ship(&mut app, "player", Vec3::ZERO);

        app.update();
        app.update();
        app.update();

        // FLUSH-PER-LINE PIN: read the file NOW, before any teardown.
        let lines = parse_snapshots(&std::fs::read_to_string(&path).expect("sink exists"))
            .expect("snapshots parse");
        assert_eq!(lines.len(), 3, "two at frame 1, one at frame 2");
        assert_eq!(lines[0]["frame"], 1);
        assert_eq!(lines[1]["frame"], 1);
        assert_eq!(lines[2]["frame"], 2);
        // The determinism proof, taken the way a real run takes it: a repeated
        // frame in the schedule captures the same frozen state twice.
        assert_eq!(lines[0].to_string(), lines[1].to_string());

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn an_unarmed_run_writes_nothing_and_probe_snapshot_is_safe() {
        let mut app = rig();
        app.add_plugins(SnapshotPlugin {
            out: None,
            frames: None,
        });
        app.update();
        assert!(app.world().get_resource::<ProbeSnapshots>().is_none());
        probe_snapshot(app.world_mut(), "beat");
    }

    #[test]
    fn parse_snapshots_rejects_a_line_that_is_not_a_snapshot() {
        let error = parse_snapshots("{\"ships\": []}\n").expect_err("a headerless line is refused");
        assert!(error.contains("malformed snapshot line 1"), "{error}");
        assert!(parse_snapshots("")
            .expect("an empty file is an empty sink")
            .is_empty());
    }

    /// The exported scrollback is the rows the CRT has revealed, oldest first,
    /// with their kind: a row the intro still holds back is not in it.
    #[test]
    fn the_scrollback_exports_only_revealed_rows() {
        let mut world = World::new();
        world.insert_resource(State::new(PauseStates::Commands));
        let mut terminal = CommandTerminal::default();
        terminal.begin_reveal(vec![
            nova_interface::nova_command::prelude::TerminalRow::info("NOVA OS"),
            nova_interface::nova_command::prelude::TerminalRow::dim("POST ok"),
            nova_interface::nova_command::prelude::TerminalRow::output("type help"),
        ]);
        assert!(terminal.reveal_next_boot_row());
        world.insert_resource(terminal);

        let ui = ui_block(&mut world);
        assert_eq!(
            ui["computer"]["scrollback"],
            serde_json::json!([{ "kind": "info", "text": "NOVA OS" }])
        );
        assert!(world.resource::<CommandTerminal>().has_pending_boot_rows());

        world.insert_resource(State::new(PauseStates::Unpaused));
        assert!(
            ui_block(&mut world)["computer"].is_null(),
            "the modal is down"
        );
    }
}
