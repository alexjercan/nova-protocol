//! system_sos_docked_station: an SOS rescue answered by a station with
//! another ship docked docks the player at the port the station keeps for
//! it, clear of that ship, and damages neither.
//!
//! Boots the shipped app and starts New Game on a pinned seed as the
//! scavenger, without a save folder. When the start's window has streamed
//! in and the start has docked the player at the starting station's kept
//! port, the walk picks the station's nearest undocked worker and the
//! player lets go and jumps [`STANDOFF`] off the station, at rest.
//!
//! DISCLOSED FIXTURE STATE:
//!
//! - the worker's run is set to Idle and it is put on the berth of a free
//!   port clear of every other body each frame until the dock takes
//!   (`berth_and_dock_clear`), as a worker docked home stands;
//! - the SOS call is placed straight on the ship (`ShipRescueCall`, what
//!   the Hull pane's Call SOS inserts) to the station `find_rescue_station`
//!   names, with no rebuild chain: the ship is not stranded, so the pane
//!   would not offer the call. The answer runs as it does for a stranded
//!   ship: the fee, the move beside the station and the berth.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a rescue at a station with a ship docked docks the player at the kept port` | the call ended, the berth came off and the player is docked with the station that answered, through the port the station keeps for it |
//! | 2 | `outcome: the rescue leaves the docked ship and the player undamaged` | the worker is still docked with the station; every section of the player and of the worker that stood before the call stands at the health it had; the docked pair is at rest |
//!
//! The berth's port choice and its wait off a full station are the unit
//! tests in `nova_world_base::start` (`rescue_berth`).
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=1800 \
//!   cargo run --example system_sos_docked_station --features debug
//! # look for: `sos docked station: PASS`, `autopilot: cycle complete, no panic`
//! ```

#[path = "../playable/shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "../playable/shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;

#[derive(Parser)]
#[command(name = "system_sos_docked_station")]
#[command(version = "1.0.0")]
#[command(
    about = "New Game on a pinned seed: a station worker docked at the starting station, then an \
             SOS from 3 km off; the rescue docks the player at the kept port and damages \
             nothing. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// The world seed and the start role.
const SEED: u32 = 13;
const ROLE: &str = "base/scavenger";

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));

    let mut app = nova_protocol::prelude::editor_app(true, None);
    app.add_plugins(open_world_stage::OpenWorldStartPlugin {
        seed: SEED,
        role: ROLE.to_string(),
    });

    #[cfg(feature = "debug")]
    {
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
            app.add_systems(Update, open_world_stage::hold_the_walk_clock);
        }
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.init_resource::<walk::Watch>();
        app.add_systems(
            Update,
            walk::stage.run_if(in_state(nova_protocol::prelude::GameStates::Playing)),
        );
        app.add_plugins(walk::script());
    }

    app.run()
}

/// How far off the station the player waits to call SOS: inside the
/// station's window, so the station and its docked worker stay live.
#[cfg(feature = "debug")]
const STANDOFF: nova_protocol::prelude::Meters = nova_protocol::prelude::Meters(3_000.0);

#[cfg(feature = "debug")]
mod walk {
    use std::{collections::BTreeMap, sync::Arc};

    use avian3d::prelude::Position;
    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate},
        prelude::*,
    };

    use super::*;

    /// Real seconds the world gets to start, stream and dock the player, on
    /// a software GPU.
    const SETUP_SECS: f32 = 900.0;
    /// Real seconds the worker's dock and the jump get.
    const STAGE_SECS: f32 = 300.0;
    /// Real seconds the call, the answer and the dock get.
    const RESCUE_SECS: f32 = 600.0;
    /// Frames each settle waits.
    const SETTLE_FRAMES: u32 = 10;
    /// The health a section may differ by and still be undamaged.
    const HEALTH_TOLERANCE: f32 = 1e-3;

    /// Where the staging stands.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(super) enum PhaseType {
        /// The start's window streams in and the start docks the player.
        #[default]
        Streaming,
        /// The player let go of the station.
        Leaving,
        /// The player jumped off; the worker is put on its berth each frame.
        Crowding,
        /// The worker is docked and the player waits off the station.
        Ready,
    }

    /// The staging state and what the walk recorded.
    #[derive(Resource, Default, Debug)]
    pub(super) struct Watch {
        pub(super) phase: PhaseType,
        station: Option<(Entity, GeneratedBodyId)>,
        worker: Option<Entity>,
        /// Each section's health, by root, at the call.
        health: BTreeMap<Entity, BTreeMap<Entity, f32>>,
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn player(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next())
    }

    /// The station worker of `station` nearest it that is not docked and
    /// has a free docking port.
    fn pick_worker(world: &mut World, station: Entity, id: &GeneratedBodyId) -> Option<Entity> {
        let at = world.get::<Position>(station)?.0;
        let mut workers = world.query_filtered::<(
            Entity,
            &StationAssignment,
            &Position,
            Has<DockedShip>,
        ), (With<AISpaceshipMarker>, Without<PlayerFleetMarker>)>();
        let mut found: Vec<(f32, Entity)> = workers
            .iter(world)
            .filter(|(_, assignment, _, docked)| assignment.station == *id && !docked)
            .map(|(worker, _, position, _)| (position.0.distance(at), worker))
            .collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        found
            .into_iter()
            .map(|(_, worker)| worker)
            .find(|worker| !open_world_stage::free_ports(world, *worker).is_empty())
    }

    /// Every live section of `root` with its health.
    fn section_health(world: &mut World, root: Entity) -> BTreeMap<Entity, f32> {
        let mut sections =
            world.query_filtered::<(Entity, &Health, &ChildOf), With<SectionMarker>>();
        sections
            .iter(world)
            .filter(|(_, _, child)| child.parent() == root)
            .map(|(section, health, _)| (section, health.current))
            .collect()
    }

    /// The station port the docked `ship` holds, if it is docked with
    /// `station`.
    fn station_port(world: &World, ship: Entity, station: Entity) -> Option<Entity> {
        let connection = world.get::<DockedShip>(ship)?.connection;
        let connection = world.get::<DockingConnection>(connection)?;
        if connection.first_ship == station {
            Some(connection.first_section)
        } else if connection.second_ship == station {
            Some(connection.second_section)
        } else {
            None
        }
    }

    /// Advance the staging one phase at a time.
    pub(super) fn stage(world: &mut World) {
        let phase = world.resource::<Watch>().phase;
        let Some(player) = open_world_stage::the_player(world) else {
            return;
        };
        let next = match phase {
            PhaseType::Ready => return,
            PhaseType::Streaming => {
                if !open_world_stage::window_settled(world) {
                    return;
                }
                let Some(station) = station_void::docked_station(world) else {
                    return;
                };
                let id = world
                    .get::<GeneratedBodyId>(station)
                    .expect("sos docked station: the starting station is generated")
                    .clone();
                let worker = pick_worker(world, station, &id).unwrap_or_else(|| {
                    panic!("sos docked station: station {id} has no undocked worker in the window")
                });
                if let Some(mut assignment) = world.get_mut::<StationAssignment>(worker) {
                    assignment.run = WorkerRunType::Idle;
                }
                info!("sos docked station: worker {worker:?} of {id} will dock there");
                {
                    let mut watch = world.resource_mut::<Watch>();
                    watch.station = Some((station, id));
                    watch.worker = Some(worker);
                }
                world.trigger(DockingReleaseRequest { entity: player });
                PhaseType::Leaving
            }
            PhaseType::Leaving => {
                if world.get::<DockedShip>(player).is_some() {
                    return;
                }
                let (station, _) = world.resource::<Watch>().station.clone().expect("picked");
                let at = Meters3::from_engine(
                    world
                        .get::<Position>(station)
                        .expect("sos docked station: the station stands")
                        .0,
                );
                open_world_stage::park_beside(world, player, at, STANDOFF);
                PhaseType::Crowding
            }
            PhaseType::Crowding => {
                let watch = world.resource::<Watch>();
                let ((station, _), worker) = (
                    watch.station.clone().expect("picked"),
                    watch.worker.expect("picked"),
                );
                if world.get::<DockedShip>(worker).is_none() {
                    open_world_stage::berth_and_dock_clear(world, worker, station);
                    return;
                }
                info!("sos docked station: the worker is docked at the station");
                PhaseType::Ready
            }
        };
        world.resource_mut::<Watch>().phase = next;
    }

    /// Place the call to the station that answers from where the player
    /// waits, and record every section's health. Logs the port the
    /// outward-first order takes and the kept port, the before/after pair.
    fn place_the_call(world: &mut World) {
        let player = player(world).expect("sos docked station: a player");
        let (station, id) = world.resource::<Watch>().station.clone().expect("picked");
        let worker = world.resource::<Watch>().worker.expect("picked");
        assert!(
            world.get::<DockedShip>(worker).is_some(),
            "sos docked station: the worker is docked at the call"
        );
        let outward = open_world_stage::outward_port(world, station)
            .and_then(|port| world.get::<EntityId>(port).cloned());
        let kept = open_world_stage::kept_port(world, station)
            .and_then(|port| world.get::<EntityId>(port).cloned());
        let worker_port = station_port(world, worker, station)
            .and_then(|port| world.get::<EntityId>(port).cloned());
        info!(
            "sos docked station: worker at port {worker_port:?}; the outward-most free port is \
             {outward:?}, the kept port {kept:?}"
        );
        let from = Meters3::from_engine(
            world
                .get::<Position>(player)
                .expect("sos docked station: the player stands")
                .0,
        );
        let rescue = find_rescue_station(world, from)
            .expect("sos docked station: the block's stations plan")
            .expect("sos docked station: a station answers");
        assert_eq!(
            rescue.id, id,
            "sos docked station: the station with the worker answers"
        );
        let health = [player, worker]
            .into_iter()
            .map(|root| (root, section_health(world, root)))
            .collect();
        world.resource_mut::<Watch>().health = health;
        world.entity_mut(player).insert(ShipRescueCall::new(
            rescue.id,
            rescue.civilization,
            rescue.spawn,
            Vec::new(),
        ));
        info!("sos docked station: SOS placed to {id}");
    }

    fn rescued(world: &World) -> bool {
        player(world).is_some_and(|player| {
            world.get::<ShipRescueCall>(player).is_none()
                && world.get::<StationBerth>(player).is_none()
                && world.get::<DockedShip>(player).is_some()
        })
    }

    fn assert_the_rescue(world: &mut World) {
        let player = player(world).expect("sos docked station: a player");
        let (station, id) = world.resource::<Watch>().station.clone().expect("picked");
        let worker = world.resource::<Watch>().worker.expect("picked");
        let port = station_port(world, player, station)
            .unwrap_or_else(|| panic!("sos docked station: the player is docked with {id}"));
        let kept = world
            .get::<StationKeptPort>(station)
            .expect("sos docked station: the station keeps a port")
            .0
            .clone();
        let port_id = world.get::<EntityId>(port).map(|id| id.0.clone());
        assert_eq!(
            port_id.as_deref(),
            Some(kept.as_str()),
            "sos docked station: the rescue docks at the kept port"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a rescue at a station with a ship docked docks the player at the kept port",
            serde_json::json!({ "station": id.to_string(), "port": kept }),
        );
        info!("sos docked station: PASS docked at the kept port '{kept}' of {id}");

        assert!(
            station_port(world, worker, station).is_some(),
            "sos docked station: the worker is still docked with the station"
        );
        let before = world.resource::<Watch>().health.clone();
        for (root, sections) in before {
            let now = section_health(world, root);
            for (section, health) in sections {
                let after = now.get(&section).copied();
                assert!(
                    after.is_some_and(|after| (after - health).abs() <= HEALTH_TOLERANCE),
                    "sos docked station: section {section:?} of {root:?} kept its health \
                     {health}, got {after:?}"
                );
            }
        }
        station_void::assert_at_rest(world, player, station);
        nova_probe::probe_marker(
            world,
            "outcome: the rescue leaves the docked ship and the player undamaged",
            serde_json::json!({}),
        );
        info!("sos docked station: PASS the worker stayed docked and no section took damage");
    }

    /// The walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("sos docked station: start, stream and dock the player")
            .until(when(|world| {
                world
                    .get_resource::<Watch>()
                    .is_some_and(|watch| watch.phase != PhaseType::Streaming)
            }))
            .deadline(SETUP_SECS)
            .add()
            .step("sos docked station: dock the worker, jump off")
            .until(when(|world| {
                world
                    .get_resource::<Watch>()
                    .is_some_and(|watch| watch.phase == PhaseType::Ready)
            }))
            .deadline(STAGE_SECS)
            .add()
            .step("sos docked station: settle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("sos docked station: call SOS and wait for the dock")
            .on_enter(place_the_call)
            .until(when(rescued))
            .deadline(RESCUE_SECS)
            .add()
            .step("sos docked station: settle the dock")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("sos docked station: check the rescue")
            .on_enter(assert_the_rescue)
            .until(frames(SETTLE_FRAMES))
            .add()
    }
}
