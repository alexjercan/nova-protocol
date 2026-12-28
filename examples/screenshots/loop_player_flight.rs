//! loop_player_flight: a built hull accelerates across the rock hollow under
//! the production player camera.
//!
//! The default script holds the flight-burn key. With `--free-look`, it holds
//! Free Look and moves the mouse to orbit the camera around a stationary ship.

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
}

#[cfg(feature = "debug")]
const LOOP_NAME: &str = "landing-player-flight";
#[cfg(feature = "debug")]
const FREE_LOOK_LOOP: &str = "howto-flight-camera";
#[cfg(feature = "debug")]
const SWEEP_FRAMES: u32 = 3 * LOOP_FPS;

fn main() -> bevy::app::AppExit {
    let free_look = Cli::parse().free_look;
    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            if free_look {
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
        app.add_plugins(if free_look {
            free_look_script()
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
