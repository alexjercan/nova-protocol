//! loop_player_flight: a built hull accelerates across the rock hollow under
//! the production player camera.
//!
//! The default script holds the flight-burn key. With `--free-look`, it holds
//! Free Look and moves the mouse to orbit the camera around a stationary ship.
//! With `--thruster`, a rear-quarter camera follows a single ship during startup.

#[path = "shared/hollow.rs"]
mod hollow;

use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use nova_protocol::nova_debug::harness::LOOP_FPS;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "loop_player_flight")]
#[command(version = "1.0.0")]
#[command(about = "Capture a flight burn through the normal player camera")]
struct Cli {
    /// Record the Free Look loop for Basic Flight.
    #[arg(long)]
    free_look: bool,
    /// Record the Thruster reference loop with one ship.
    #[arg(long, conflicts_with = "free_look")]
    thruster: bool,
    /// Record an asteroid flyby proving chase-camera obstruction avoidance.
    #[arg(long, conflicts_with_all = ["free_look", "thruster"])]
    obstruction_flyby: bool,
}

#[cfg(feature = "debug")]
const LOOP_NAME: &str = "landing-player-flight";
#[cfg(feature = "debug")]
const FREE_LOOK_LOOP: &str = "howto-flight-camera";
#[cfg(feature = "debug")]
const THRUSTER_LOOP: &str = "loop-section-thruster";
#[cfg(feature = "debug")]
const SWEEP_FRAMES: u32 = 3 * LOOP_FPS;

fn main() -> bevy::app::AppExit {
    let Cli {
        free_look,
        thruster,
        obstruction_flyby,
    } = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            if obstruction_flyby {
                app.add_systems(
                    OnEnter(GameAssetsStates::Loaded),
                    load_obstruction_flyby_scene,
                );
            } else if free_look || thruster {
                app.add_systems(OnEnter(GameAssetsStates::Loaded), load_free_look_scene);
            } else {
                app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
            }
        })
        .build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
        app.add_plugins(if obstruction_flyby {
            obstruction_flyby_script()
        } else if free_look {
            free_look_script()
        } else if thruster {
            thruster_script()
        } else {
            flight_script()
        });
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    }

    app.run()
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(hollow::ordnance_hollow(
        &game_assets,
        &ships,
    )));
}

fn load_free_look_scene(
    mut commands: Commands,
    assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
) {
    commands.trigger(LoadScenario::strict(hollow::flight_hollow(&assets, &ships)));
}

fn load_obstruction_flyby_scene(
    mut commands: Commands,
    assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
) {
    let mut scene = hollow::flight_hollow(&assets, &ships);
    let rock = |id: &str, position: Meters3, radius: f32, seed: u32| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.into(),
                name: id.into(),
                position,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/rock".into(),
                kind: KIND_ROCK.into(),
                destroy_sound: Some(AssetRef::from("base/sounds/destroy_rock.wav")),
                radius: Meters(radius),
                texture: AssetRef::from(assets.asteroid_texture.clone()),
                initial_velocity: MetersPerSecond3::ZERO,
                seed: Some(seed),
                lock_signature: None,
            }),
        })
    };
    // Overhead asteroid directly along the chase camera's sightline once the
    // player flies underneath it along -Z. AsteroidConfig::radius scales by
    // ROCK_BASE (~4x), so radius=12m builds a ~48m rock (bottom ~y=+22m,
    // clearing the interceptor hull while sweeping squarely across the chase
    // sightline from y=0 to y=+50m at z=+200m behind the ship).
    scene.events[0].actions.push(rock(
        "obstruction_rock",
        Meters3::new(0.0, 78.0, -240.0),
        12.0,
        7,
    ));
    scene.events[0].actions.push(rock(
        "flank_rock_left",
        Meters3::new(-220.0, 20.0, -320.0),
        10.0,
        11,
    ));
    scene.events[0].actions.push(rock(
        "flank_rock_right",
        Meters3::new(220.0, -30.0, -380.0),
        11.0,
        19,
    ));
    commands.trigger(LoadScenario::strict(scene));
}

#[cfg(feature = "debug")]
fn flight_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the player ship")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("settle the production chase camera")
        .on_enter(hide_hud)
        .until(elapsed(0.8))
        .add()
        .step("open the player-flight loop")
        .on_enter(|world| loop_start(world, LOOP_NAME))
        .add()
        .step("hold the built hull")
        .until(elapsed(0.5))
        .add()
        .step("start the flight burn")
        .on_enter(press_action("main_drive"))
        .until(elapsed(3.0))
        .add()
        .step("release the flight burn")
        .on_enter(release_action("main_drive"))
        .until(elapsed(1.0))
        .add()
        .step("close the player-flight loop")
        .on_enter(|world| loop_end(world, LOOP_NAME))
        .until(loop_written(LOOP_NAME))
        .deadline(60.0)
        .add()
}

#[cfg(feature = "debug")]
fn thruster_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the single ship")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("wait for the flight hollow")
        .until(scenario_is_built())
        .deadline(30.0)
        .add()
        .step("frame the idle thrusters")
        .on_enter(hide_hud)
        .each(track_thrusters)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("record the idle thrusters")
        .on_enter(|world| loop_start(world, THRUSTER_LOOP))
        .each(track_thrusters)
        .until(frames(LOOP_FPS))
        .add()
        .step("spool the main drive to full thrust")
        .on_enter(press_action("main_drive"))
        .each(track_thrusters)
        .until(frames(4 * LOOP_FPS))
        .add()
        .step("close the thruster loop")
        .on_enter(|world| loop_end(world, THRUSTER_LOOP))
        .on_enter(release_action("main_drive"))
        .until(loop_written(THRUSTER_LOOP))
        .deadline(60.0)
        .add()
}

#[cfg(feature = "debug")]
fn track_thrusters(world: &mut World, _: f32, _: u32) {
    let player = hollow::player_root(world).expect("thruster loop needs a player ship");
    let ship = world
        .get::<GlobalTransform>(player)
        .expect("player ship transform");
    let centre = Meters3::from_engine(ship.translation());
    let rotation = ship.rotation();
    hollow::pose(
        world,
        centre + Meters3(rotation * Vec3::new(-90.0, 28.0, 130.0)),
        centre + Meters3(rotation * Vec3::new(0.0, 0.0, 25.0)),
    );
}

#[cfg(feature = "debug")]
fn free_look_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the stationary ship")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("wait for the flight hollow")
        .until(scenario_is_built())
        .deadline(30.0)
        .add()
        .step("settle in Free Look")
        .on_enter(hide_hud)
        .on_enter(press_action("free_look"))
        .until(resource_where::<SpaceshipCameraControlMode>(|mode| {
            matches!(mode, SpaceshipCameraControlMode::FreeLook)
        }))
        .deadline(10.0)
        .add()
        .step("sweep around the ship and record the second cycle")
        .each(sweep_free_look)
        .until(frames(2 * SWEEP_FRAMES + 1))
        .add()
        .step("finish the Free Look loop")
        .on_enter(release_action("free_look"))
        .until(loop_written(FREE_LOOK_LOOP))
        .deadline(60.0)
        .add()
}

#[cfg(feature = "debug")]
fn sweep_free_look(world: &mut World, _: f32, frame: u32) {
    use bevy::input::mouse::MouseMotion;
    use nova_input::prelude::{MousePath, MouseSensitivity};

    // Let the chase camera settle into the motion before recording a full cycle.
    if frame == SWEEP_FRAMES + 1 {
        loop_start(world, FREE_LOOK_LOOP);
    }
    if frame == 2 * SWEEP_FRAMES + 1 {
        loop_end(world, FREE_LOOK_LOOP);
        return;
    }
    if frame == SWEEP_FRAMES + SWEEP_FRAMES / 4 {
        let player = world
            .query_filtered::<&Transform, With<PlayerSpaceshipMarker>>()
            .single(world)
            .expect("Free Look clip needs the interceptor");
        let heading = player.rotation;
        assert!(
            player.translation.length() < Meters(1.0).to_engine()
                && heading.angle_between(Quat::IDENTITY) < 1.0_f32.to_radians(),
            "the interceptor moved during the Free Look sweep"
        );
        let camera = world
            .query_filtered::<&ChaseCameraInput, With<SpaceshipCameraController>>()
            .single(world)
            .expect("Free Look clip needs the player chase camera");
        assert!(
            camera.anchor_rot.angle_between(heading) > 40.0_f32.to_radians(),
            "Free Look did not sweep far enough from the ship's initial heading"
        );
    }

    let phase_step = std::f32::consts::TAU / SWEEP_FRAMES as f32;
    let phase = (frame - 1) as f32 * phase_step;
    let yaw = 60.0_f32.to_radians() * ((phase + phase_step).sin() - phase.sin());
    let gain = world.resource::<MouseSensitivity>().raw(MousePath::Look);
    world.write_message(MouseMotion {
        delta: Vec2::new(yaw / gain, 0.0),
    });
}

#[cfg(feature = "debug")]
#[derive(Resource)]
struct ObstructionProof {
    min_pull: f32,
    current_pull: f32,
}

#[cfg(feature = "debug")]
fn sample_obstruction_pull(world: &mut World, _: f32, _: u32) {
    let pull = world
        .query_filtered::<&ChaseCameraObstructionState, With<SpaceshipCameraController>>()
        .single(world)
        .expect("player camera has obstruction state")
        .pull_fraction;
    let mut proof = world.resource_mut::<ObstructionProof>();
    proof.current_pull = pull;
    if pull < proof.min_pull {
        proof.min_pull = pull;
    }
}

#[cfg(feature = "debug")]
fn obstruction_flyby_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    const SHOT_APPROACH: &str = "obstruction-01-approach.png";
    const SHOT_PULLED: &str = "obstruction-02-pulled.png";
    const SHOT_RECOVERED: &str = "obstruction-03-recovered.png";

    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the obstruction flyby scene")
        .enter(GameStates::Loading)
        .until(and(scenario_is_built(), player_ship_present()))
        .deadline(30.0)
        .add()
        .step("settle chase camera on approach")
        .on_enter(|world| {
            world.insert_resource(ObstructionProof {
                min_pull: 1.0,
                current_pull: 1.0,
            });
            hide_hud(world);
        })
        .until(elapsed(0.6))
        .add()
        .step("capture clear approach shot")
        .on_enter(|world| {
            let pull = world
                .query_filtered::<&ChaseCameraObstructionState, With<SpaceshipCameraController>>()
                .single(world)
                .expect("player camera has obstruction state")
                .pull_fraction;
            assert!(
                (pull - 1.0).abs() < 1e-3,
                "approach should be unobstructed (pull=1.0), got {pull}"
            );
            shoot(world, SHOT_APPROACH);
        })
        .until(shot_written(SHOT_APPROACH))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("burn under overhead asteroid until chase camera pulls clear")
        .on_enter(press_action("main_drive"))
        .each(sample_obstruction_pull)
        .until(resource_where::<ObstructionProof>(|p| {
            p.current_pull < 0.72
        }))
        .deadline(12.0)
        .add()
        .step("capture pulled-in shot while passing under asteroid")
        .on_enter(|world| {
            let pull = world.resource::<ObstructionProof>().current_pull;
            info!("obstruction flyby mid-pass pull_fraction={pull:.3}");
            shoot(world, SHOT_PULLED);
        })
        .each(sample_obstruction_pull)
        .until(shot_written(SHOT_PULLED))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("finish clearing asteroid and ease back to full chase distance")
        .each(sample_obstruction_pull)
        .until(elapsed(2.2))
        .add()
        .step("release burn and wait for full recovery")
        .on_enter(release_action("main_drive"))
        .each(sample_obstruction_pull)
        .until(resource_where::<ObstructionProof>(|p| {
            p.current_pull > 0.99
        }))
        .deadline(10.0)
        .add()
        .step("capture recovered shot and assert pull")
        .on_enter(|world| {
            let proof = world.resource::<ObstructionProof>();
            let pull = proof.current_pull;
            let min_pull = proof.min_pull;
            info!("obstruction flyby: min_pull={min_pull:.3}, final_pull={pull:.3}");
            assert!(
                min_pull < 0.72,
                "expected asteroid flyby to pull chase camera in (<0.72), min_pull={min_pull}"
            );
            assert!(
                pull > 0.99,
                "expected chase camera to recover smoothly (>0.99) after clearing rock, got {pull}"
            );
            shoot(world, SHOT_RECOVERED);
        })
        .until(shot_written(SHOT_RECOVERED))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}
