//! Capture the GOTO flip, brake and arrival from a steady side view.

#[path = "shared/ring.rs"]
mod ring;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "loop_goto_arrival")]
#[command(version = "1.0.0")]
#[command(about = "Capture a complete GOTO arrival flown by the production autopilot")]
struct Cli;

#[cfg(feature = "debug")]
const LOOP_NAME: &str = "goto-arrival";

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
        app.add_plugins(arrival_script());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_systems(
            PostUpdate,
            frame_arrival
                .run_if(resource_exists::<ArrivalCamera>)
                .in_set(CameraAuthoritySystems::Solve),
        );
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(ring::the_ring_with_hull(
        &game_assets,
        &ships,
        "base/interceptor",
        default(),
    )));
}

#[cfg(feature = "debug")]
#[derive(Resource)]
struct ArrivalCamera;

#[cfg(feature = "debug")]
fn frame_arrival(world: &mut World) {
    let ship = ring::ship_position(world).get();
    let beacon = ring::BEACON_POSITION.get();
    let track = (beacon - ring::start_position().get()).normalize();
    let eye = ship + ring::lit_side(track) * 170.0 - track * 65.0;
    // Frame by angle so the distant beacon cannot pull the ship off screen.
    let ship_ray = (ship - eye).normalize();
    let beacon_ray = (beacon - eye).normalize();
    let aim = eye + ship_ray.lerp(beacon_ray, 0.46) * 200.0;
    ring::pose(world, Meters3(eye), Meters3(aim));
}

#[cfg(feature = "debug")]
fn arrival_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the ring")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("engage GOTO and coast to the flip")
        .on_enter(|world| {
            ring::hud_instrument(world);
            let player = ring::player_root(world).expect("GOTO loop needs a player ship");
            let beacon =
                ring::entity_by_id(world, ring::BEACON_ID).expect("GOTO loop needs a beacon");
            world.entity_mut(player).insert(TravelLock(Some(beacon)));
            // Start the brake closer to the beacon so both subjects can stay in view.
            world
                .entity_mut(player)
                .insert(FlightCruiseCap(MetersPerSecond(300.0).to_engine()));
            ring::engage_goto(world);
        })
        .until(std::sync::Arc::new(|world| {
            ring::maneuver(world).is_some_and(|telemetry| {
                telemetry
                    .seconds_to_flip
                    .is_some_and(|seconds| seconds <= 0.45)
            })
        }))
        .deadline(150.0)
        .add()
        .step("frame the approach from the lit side")
        .on_enter(|world| {
            let mut cameras = world.query_filtered::<&mut Projection, With<ScenarioCameraMarker>>();
            let mut projection = cameras.single_mut(world).expect("GOTO loop needs a camera");
            let Projection::Perspective(lens) = &mut *projection else {
                panic!("GOTO loop needs a perspective camera");
            };
            // The wide side view needs room for the beacon and the braking plume.
            lens.fov = 74.0_f32.to_radians();
            world.insert_resource(ArrivalCamera);
        })
        .until(frames(3))
        .add()
        .step("record until GOTO releases the settled ship")
        .on_enter(|world| loop_start(world, LOOP_NAME))
        .until(std::sync::Arc::new(|world| {
            ring::player_root_ref(world)
                .is_some_and(|player| world.get::<Autopilot>(player).is_none())
        }))
        .deadline(10.8)
        .add()
        .step("hold the settled arrival")
        .until(elapsed(1.0))
        .add()
        .step("close the arrival loop")
        .on_enter(|world| {
            world.remove_resource::<ArrivalCamera>();
            loop_end(world, LOOP_NAME);
        })
        .until(loop_written(LOOP_NAME))
        .deadline(60.0)
        .add()
}
