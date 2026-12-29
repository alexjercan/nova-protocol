//! station_fleet_sandbox: watch a station's miner fly to its rock, cut ore
//! into its own hold, fly home, dock and unload into the station's hold.
//!
//! Boots the shipped app and starts New Game on a pinned seed as the
//! scavenger, without a save folder: nothing this run does is saved. When
//! the start's window has streamed in, the player lets go of the starting
//! station, and the sandbox picks the miner nearest the player whose run is
//! a mining run, at a living station that is not Enemy, with its site rock
//! in the window. Then the fixture lands, once:
//!
//! - the miner's hold is cut to [`HOLD_UNITS`] units of its site's ore, so a
//!   full hold takes a few pulses of the beam, not a shift;
//! - the miner jumps [`MINER_STANDOFF`] off its rock on the side of its
//!   station, so the flight to the site is short;
//! - the player jumps to a vantage point [`VANTAGE_STANDOFF`] off the rock,
//!   facing where the miner will hold.
//!
//! The miner then flies its run with no further help: its Mine order flies
//! it beside the rock and turns its beam onto it, the beam cuts ore into its
//! hold, a full hold sends it home on a Dock order, and the dock unloads
//! every unit into the station's hold. After a dwell it leaves and flies
//! back to its rock.
//!
//! What to try:
//!
//! 1. watch the miner close on the rock, turn and hold its beam on it;
//! 2. follow it home: it docks at one of the station's ports, never the one
//!    the station keeps for the player;
//! 3. shoot at it: a miner under fire stops cutting and runs home.
//!
//! ```text
//! nix develop --command cargo run --example station_fleet_sandbox --features debug
//! ```
//!
//! The diagnostics (`F3`, on at start) label the miner with its order and
//! leg, its hold against [`HOLD_UNITS`] and whether its beam is held, and
//! draw a line to its rock and to its station. The station's label reads its
//! stock of the site's ore. The panel counts the deliveries; detail
//! (`Shift+F3`) lists the miner's assignment and the last delivery.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk waits for the fixture, waits for
//! the miner to hold its beam on its rock and shoots
//! `station-fleet-sandbox-mining.png`, then waits for a delivery and asserts
//! that the station's stock of the ore rose by what was delivered. Last it
//! shoots `station-fleet-sandbox.png`, all with `NOVA_CAPTURE=1`. Unset, no
//! walk and no deadline run.

#[path = "shared/open_world_stage.rs"]
mod open_world_stage;

use avian3d::prelude::Position;
use bevy::prelude::*;
use clap::Parser;
use diagnostics::{palette, DiagnosticsGizmos, DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use open_world_stage::{jump_facing, jump_to, the_player, window_settled};

#[derive(Parser)]
#[command(name = "station_fleet_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Watch a station's miner cut ore at its rock, fly home, dock and unload into the \
             station's hold",
    long_about = None
)]
struct Cli;

/// The world seed. On seed 10 the start station's miner mines the rock the
/// station stands beside, and its DOCK approach from there overran twice in
/// a row; this seed's miner docks home.
const SANDBOX_SEED: u32 = 13;
/// The start role the player spawns as: the scavenger's salvage hauler.
const SANDBOX_ROLE: &str = "base/scavenger";
/// The units of its site's ore the sandbox cuts the miner's hold to: about
/// ten beam pulses, so the cut is long enough to watch.
const HOLD_UNITS: u32 = 30;
/// How far off its rock's envelope the miner jumps.
const MINER_STANDOFF: Meters = Meters(300.0);
/// How far off the rock's envelope the player watches from.
const VANTAGE_STANDOFF: Meters = Meters(450.0);
/// How far round the rock from the miner's side the player watches,
/// radians.
const VANTAGE_TURN: f32 = 0.7;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));

    let mut app = nova_protocol::prelude::editor_app(true, None);
    app.add_plugins(open_world_stage::OpenWorldStartPlugin {
        seed: SANDBOX_SEED,
        role: SANDBOX_ROLE.to_string(),
    });
    app.init_resource::<Sandbox>();
    let capture = nova_protocol::nova_debug::harness::capturing();
    if !capture {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
            "watch the miner cut ore, fly home and unload",
        ));
    }
    app.add_observer(count_deliveries);
    app.add_systems(
        Update,
        drive_the_sandbox.run_if(in_state(GameStates::Playing)),
    );
    if !capture {
        app.add_systems(
            PostUpdate,
            draw_the_miner
                .in_set(DiagnosticsSystems)
                .after(TransformSystems::Propagate)
                .run_if(in_state(GameStates::Playing)),
        );
    }

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Update, open_world_stage::hold_the_walk_clock);
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        if smoke::miner_loop() {
            app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
            smoke::install_miner_camera(&mut app);
        }
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// Where the sandbox stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PhaseType {
    /// The start's window is streaming in and the start docks the player.
    #[default]
    Streaming,
    /// The player was asked to let go of the starting station.
    Undocking,
    /// The fixture landed: the miner flies its run.
    Watching,
}

/// The miner the sandbox watches.
#[derive(Clone, Debug)]
struct Watched {
    miner: Entity,
    station: Entity,
    rock: Entity,
    /// The site's ore.
    ore: ItemDesignId,
    /// The station's stock of it when the fixture landed.
    stock_before: u32,
}

/// The sandbox's state.
#[derive(Resource, Default, Debug)]
struct Sandbox {
    phase: PhaseType,
    watched: Option<Watched>,
    /// Every delivery to the watched station, in order.
    delivered: Vec<StationDelivered>,
    /// The miner held its beam on its rock at least once.
    cut: bool,
}

/// Keep every delivery to the watched station.
fn count_deliveries(event: On<StationDelivered>, mut sandbox: ResMut<Sandbox>) {
    let ours = sandbox
        .watched
        .as_ref()
        .is_some_and(|watched| watched.station == event.station);
    if ours {
        info!(
            "station fleet sandbox: {} x {} delivered",
            event.count, event.item
        );
        sandbox.delivered.push(event.event().clone());
    }
}

/// Undock the player, pick the miner and land the fixture once, then note
/// the first held beam.
fn drive_the_sandbox(world: &mut World) {
    match world.resource::<Sandbox>().phase {
        PhaseType::Streaming => {
            let Some(player) = the_player(world) else {
                return;
            };
            if window_settled(world) && world.get::<DockedShip>(player).is_some() {
                world.trigger(DockingReleaseRequest { entity: player });
                world.resource_mut::<Sandbox>().phase = PhaseType::Undocking;
            }
        }
        PhaseType::Undocking => {
            let Some(player) = the_player(world) else {
                return;
            };
            if world.get::<DockedShip>(player).is_some() {
                return;
            }
            let watched = pick_the_miner(world, player).unwrap_or_else(|| {
                panic!("station fleet sandbox: the window holds no miner on a mining run")
            });
            land_the_fixture(world, player, &watched);
            let mut sandbox = world.resource_mut::<Sandbox>();
            sandbox.watched = Some(watched);
            sandbox.phase = PhaseType::Watching;
        }
        PhaseType::Watching => {
            let Some(watched) = world.resource::<Sandbox>().watched.clone() else {
                return;
            };
            if !world.resource::<Sandbox>().cut && beam_held(world, watched.miner) {
                info!("station fleet sandbox: the miner holds its beam on its rock");
                world.resource_mut::<Sandbox>().cut = true;
            }
        }
    }
}

/// The settled miner nearest `player` whose run is a mining run, at a living
/// station that is not Enemy, with its site in the window.
fn pick_the_miner(world: &mut World, player: Entity) -> Option<Watched> {
    let at = world.get::<Position>(player)?.0;
    let mut q_stations = world.query_filtered::<(
        Entity,
        &GeneratedBodyId,
        Option<&Allegiance>,
        Has<DerelictShipMarker>,
        Has<ShipInventory>,
    ), With<StationMarker>>();
    let stations: Vec<(Entity, GeneratedBodyId)> = q_stations
        .iter(world)
        .filter(|(_, _, side, derelict, settled)| {
            *settled && !derelict && *side != Some(&Allegiance::Enemy)
        })
        .map(|(entity, id, ..)| (entity, id.clone()))
        .collect();
    let mut q_rocks = world
        .query_filtered::<(Entity, &GeneratedBodyId, &AsteroidDesignId), With<AsteroidMarker>>();
    let rocks: Vec<(Entity, GeneratedBodyId, AsteroidDesignId)> = q_rocks
        .iter(world)
        .map(|(entity, id, design)| (entity, id.clone(), design.clone()))
        .collect();
    let mut q_miners = world.query_filtered::<(
        Entity,
        &GeneratedBodyId,
        &StationAssignment,
        &Position,
    ), (With<AISpaceshipMarker>, With<ShipInventory>)>();
    let rules = world.get_resource::<ActiveEngineRules>()?;
    let mut miners: Vec<(f32, GeneratedBodyId, Watched)> = q_miners
        .iter(world)
        .filter_map(|(miner, id, assignment, position)| {
            let WorkerRunType::Mine { site, .. } = &assignment.run else {
                return None;
            };
            let (station, _) = stations
                .iter()
                .find(|(_, station)| *station == assignment.station)?;
            let (rock, _, design) = rocks.iter().find(|(_, rock, _)| rock == site)?;
            let ore = rules.asteroid_ore(design.as_str())?;
            Some((
                position.0.distance(at),
                id.clone(),
                Watched {
                    miner,
                    station: *station,
                    rock: *rock,
                    ore,
                    stock_before: 0,
                },
            ))
        })
        .collect();
    miners.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let (_, id, mut watched) = miners.into_iter().next()?;
    watched.stock_before = world
        .get::<ShipInventory>(watched.station)
        .map_or(0, |hold| hold.count(&watched.ore));
    info!(
        "station fleet sandbox: watching miner '{id}' ({:?}); its station holds {} {}",
        watched.miner, watched.stock_before, watched.ore
    );
    Some(watched)
}

/// Cut the miner's hold, jump it beside its rock on its station's side, and
/// jump the player to the vantage point facing where the miner will hold.
fn land_the_fixture(world: &mut World, player: Entity, watched: &Watched) {
    let rock_at = world.get::<Position>(watched.rock).map(|at| at.0);
    let station_at = world.get::<Position>(watched.station).map(|at| at.0);
    let (Some(rock_at), Some(station_at)) = (rock_at, station_at) else {
        panic!("station fleet sandbox: the miner's rock and station stand in the world");
    };
    let envelope = world.get::<BodyRadius>(watched.rock).map_or(0.0, |r| **r);
    let home = (station_at - rock_at).normalize_or(Vec3::X);

    let items = world.resource::<GameItems>().clone();
    let room = items.design(&watched.ore).mass_g * HOLD_UNITS;
    world
        .entity_mut(watched.miner)
        .insert(ShipInventory::new(&items, room, []));
    jump_to(
        world,
        watched.miner,
        Meters3::from_engine(rock_at + home * (envelope + MINER_STANDOFF.to_engine())),
    );

    let side = Quat::from_axis_angle(Vec3::Y, VANTAGE_TURN) * home;
    let vantage = rock_at + side * (envelope + VANTAGE_STANDOFF.to_engine());
    let hold_at = rock_at + home * envelope;
    jump_facing(
        world,
        player,
        Meters3::from_engine(vantage),
        (hold_at - vantage).normalize_or(Vec3::NEG_Z),
    );
    info!(
        "station fleet sandbox: fixture: the miner's hold cut to {HOLD_UNITS} {}, the miner \
         jumped {:.0} m off its rock, the player watches from {:.0} m off it",
        watched.ore,
        MINER_STANDOFF.get(),
        VANTAGE_STANDOFF.get()
    );
}

/// Whether any of `miner`'s beams is held.
fn beam_held(world: &mut World, miner: Entity) -> bool {
    world
        .query::<(&ChildOf, &MiningSectionHeld)>()
        .iter(world)
        .any(|(&ChildOf(parent), held)| parent == miner && held.0)
}

/// The miner labelled with its leg, its hold and its beam, a line to its
/// rock and its station, and the station labelled with its stock.
#[expect(
    clippy::type_complexity,
    reason = "one panel reading the miner, its order and its beams"
)]
fn draw_the_miner(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    sandbox: Res<Sandbox>,
    q_ships: Query<(
        &GlobalTransform,
        Option<&ShipInventory>,
        Option<&ShipHelmOrder>,
        Option<&ShipMining>,
        Option<&StationAssignment>,
        Option<&Name>,
    )>,
    q_beams: Query<(&ChildOf, &MiningSectionHeld)>,
) {
    let Some(watched) = sandbox.watched.as_ref() else {
        panel.line(format!("setup: {:?}", sandbox.phase));
        return;
    };
    let Ok((miner_at, hold, order, mining, assignment, _)) = q_ships.get(watched.miner) else {
        panel.line("the miner is gone from the window");
        return;
    };
    let miner_at = miner_at.translation();
    let held = q_beams
        .iter()
        .any(|(&ChildOf(parent), held)| parent == watched.miner && held.0);
    let aboard = hold.map_or(0, |hold| hold.count(&watched.ore));
    let leg = match (order, mining) {
        (Some(order), Some(mining)) => format!("{} {:?}", order.key, mining.phase),
        (Some(order), None) => order.key.clone(),
        (None, _) => "no order".to_string(),
    };
    panel.label_tinted(
        miner_at,
        format!(
            "MINER {leg}\nhold {aboard}/{HOLD_UNITS}   beam {}",
            if held { "HELD" } else { "off" }
        ),
        if held { palette::PUSH } else { palette::OK },
    );
    if let Ok((rock_at, ..)) = q_ships.get(watched.rock) {
        gizmos.line(miner_at, rock_at.translation(), palette::PUSH);
    }
    let stock = q_ships
        .get(watched.station)
        .ok()
        .map(|(at, hold, .., name)| {
            let stock = hold.map_or(0, |hold| hold.count(&watched.ore));
            gizmos.line(miner_at, at.translation(), palette::MUTED);
            panel.label_tinted(
                at.translation(),
                format!(
                    "{}\n{} {stock} (was {})",
                    name.map_or("station", Name::as_str),
                    watched.ore,
                    watched.stock_before
                ),
                palette::TARGET,
            );
            stock
        })
        .unwrap_or(0);
    let units: u32 = sandbox
        .delivered
        .iter()
        .map(|delivery| delivery.count)
        .sum();
    panel.line(format!(
        "deliveries: {}   units: {units}   station stock: {stock}",
        sandbox.delivered.len()
    ));
    if let Some(assignment) = assignment {
        panel.detail(format!(
            "assignment: works for {}, run {:?}",
            assignment.station, assignment.run
        ));
    }
    if let Some(last) = sandbox.delivered.last() {
        panel.detail(format!("last delivery: {} x {}", last.count, last.item));
    }
    panel.hint("F3", "this overlay");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{
        shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
    };

    use super::*;

    /// Seconds the world gets to start, stream and land the fixture on a
    /// software GPU.
    const SETUP_SECS: f32 = 600.0;
    /// Seconds the miner gets to fly beside its rock and hold its beam.
    const CUT_SECS: f32 = 1_200.0;
    /// Seconds the miner gets to fill its hold, fly home and dock.
    const DELIVERY_SECS: f32 = 2_400.0;
    /// Frames the scene gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 3;
    /// The frame of the miner cutting.
    const MINING_SHOT: &str = "station-fleet-sandbox-mining.png";
    /// The frame after the delivery.
    const SHOT: &str = "station-fleet-sandbox.png";
    /// The v0.19.0 post's miner loop, recorded when `NOVA_MINER_LOOP` is set
    /// on an armed run: the miner's beam on its rock, with no diagnostics.
    const MINER_LOOP: &str = "news-0190-station-miner";
    /// End the loop before the first long beam-off interval in this fixture.
    const MINER_LOOP_SECS: f32 = 3.0;

    #[derive(Resource)]
    struct MinerCamera;

    pub(super) fn install_miner_camera(app: &mut App) {
        app.add_systems(
            PostUpdate,
            frame_the_miner
                .run_if(resource_exists::<MinerCamera>)
                .in_set(CameraAuthoritySystems::Solve),
        );
    }

    /// Pose the scenario camera off the miner's flank, looking past it at its
    /// rock, so the player's own hull stays out of the loop.
    fn frame_the_miner(world: &mut World) {
        let Some(watched) = world.resource::<Sandbox>().watched.clone() else {
            return;
        };
        let at = |entity: Entity| {
            world
                .get::<Transform>(entity)
                .map(|transform| transform.translation)
        };
        let (Some(miner), Some(rock)) = (at(watched.miner), at(watched.rock)) else {
            return;
        };
        let toward = (rock - miner).normalize_or(Vec3::NEG_Z);
        let side = toward.cross(Vec3::Y).normalize_or(Vec3::X);
        let miner = Meters3::from_engine(miner);
        // Side on to the cut: the gap between the miner's nose and the
        // rock face, where the beam stands, is in profile.
        let eye = miner + Meters3(toward * -60.0 + side * 280.0 + Vec3::Y * 70.0);
        let look_at = miner + Meters3(toward * 40.0);
        nova_protocol::nova_debug::harness::pose_camera(world, eye, look_at);
    }

    /// [`MINER_LOOP`]: the camera posed off the miner, the HUD and the
    /// debug dress hidden, for [`MINER_LOOP_SECS`] of the cut.
    fn record_the_miner(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        script
            .step("station fleet sandbox: settle the miner loop view")
            .on_enter(|world: &mut World| {
                // The F3 labels and lines are this example's own dress, not
                // the game's; the post's loop shows the game.
                if let Some(mut overlays) = world
                    .get_resource_mut::<nova_protocol::nova_debug::hud::overlays::DebugOverlays>(
                ) {
                    overlays.diagnostics = false;
                }
                // Its version item names a debug build's commit.
                nova_protocol::nova_debug::harness::hide_status_bar(world);
                nova_protocol::nova_debug::harness::hide_hud(world);
                world.insert_resource(MinerCamera);
            })
            // Let the overlay hide and the camera settle before requesting a readback.
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station fleet sandbox: record the miner cutting")
            .on_enter(|world: &mut World| loop_start(world, MINER_LOOP))
            .until(elapsed(MINER_LOOP_SECS))
            .add()
            .step("station fleet sandbox: close the miner loop")
            .on_enter(|world: &mut World| {
                world.remove_resource::<MinerCamera>();
                loop_end(world, MINER_LOOP);
            })
            .until(loop_written(MINER_LOOP))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// Whether this run records [`MINER_LOOP`].
    pub(super) fn miner_loop() -> bool {
        std::env::var_os("NOVA_MINER_LOOP").is_some()
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn sandbox(world: &World) -> Option<&Sandbox> {
        world.get_resource::<Sandbox>()
    }

    /// The watched station's stock of the site's ore rose by every unit
    /// delivered to it.
    fn assert_the_delivery(world: &mut World) {
        let sandbox = world.resource::<Sandbox>();
        let watched = sandbox
            .watched
            .clone()
            .expect("station fleet sandbox: the fixture landed");
        let units: u32 = sandbox
            .delivered
            .iter()
            .filter(|delivery| delivery.item == watched.ore && delivery.worker == watched.miner)
            .map(|delivery| delivery.count)
            .sum();
        assert!(
            units > 0,
            "station fleet sandbox: the miner delivered its ore"
        );
        let stock = world
            .get::<ShipInventory>(watched.station)
            .map_or(0, |hold| hold.count(&watched.ore));
        assert!(
            stock >= watched.stock_before + units,
            "station fleet sandbox: the station holds {stock} {}, {} before and {units} delivered",
            watched.ore,
            watched.stock_before
        );
        info!(
            "station fleet sandbox: PASS the miner delivered {units} {} and the station stock rose \
             from {} to {stock}",
            watched.ore, watched.stock_before
        );
    }

    /// The smoke walk: the fixture, the held beam and its shot, the delivery
    /// and its check, the last shot.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("station fleet sandbox: land the fixture")
            .until(when(|world| {
                sandbox(world).is_some_and(|sandbox| sandbox.phase == PhaseType::Watching)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(SETUP_SECS)
            .add()
            .step("station fleet sandbox: the miner holds its beam on its rock")
            .until(when(|world| {
                sandbox(world).is_some_and(|sandbox| sandbox.cut)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(CUT_SECS)
            .add()
            .step("station fleet sandbox: settle the cut")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station fleet sandbox: shoot the miner cutting")
            .on_enter(|world: &mut World| shoot(world, MINING_SHOT))
            .until(shot_written(MINING_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        // The loop run ends on the loop: its posed camera moves the world's
        // window off the station, and the delivery check is the plain run's.
        if miner_loop() {
            return record_the_miner(script);
        }
        script
            .step("station fleet sandbox: the miner delivers its ore")
            .until(when(|world| {
                sandbox(world).is_some_and(|sandbox| !sandbox.delivered.is_empty())
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(DELIVERY_SECS)
            .add()
            .step("station fleet sandbox: check the station's stock rose")
            .on_enter(assert_the_delivery)
            .add()
            .step("station fleet sandbox: shoot the overlay")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
