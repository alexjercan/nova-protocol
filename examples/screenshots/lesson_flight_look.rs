//! lesson_flight_look: the `flight_velocity` loop, a ship that moves another
//! way than its nose points.
//!
//! The velocity is WRITTEN, not flown (`hold_drift`). It turns one full circle
//! around the ship while the nose stays where it is, and the speed swings with
//! it, so the glow of the sphere is the only thing in the picture that moves.
//! The hull is frozen because the framing is posed, and a frozen hull
//! integrates nothing, the written velocity included.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - drive the whole script, exit
//!   clean, recording nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also tile the sheet (staged under
//!   `NOVA_CAPTURE_DIR`).
//!
//! Capture (windowed, real GPU):
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_flight_look --features debug
//! ```

#[path = "shared/hollow.rs"]
mod hollow;
#[cfg(feature = "debug")]
#[path = "shared/lesson.rs"]
mod lesson;

use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use lesson::{lesson_profile, LESSON_GRID};
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "lesson_flight_look")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's velocity demonstration", long_about = None)]
struct Cli {
    /// Record the demonstration as a 30 fps web loop.
    #[arg(long)]
    web_loop: bool,
    /// Length of the web loop in seconds (default: 2).
    #[arg(long, requires = "web_loop", value_parser = clap::value_parser!(u32).range(1..=19))]
    web_loop_seconds: Option<u32>,
}

/// The sheet for "Velocity HUD".
#[cfg(feature = "debug")]
const VELOCITY_LESSON: &str = "flight_velocity";

/// The speed of the drift, and how far it swings to each side of that.
#[cfg(feature = "debug")]
const DRIFT_SPEED: MetersPerSecond = MetersPerSecond(90.0);
#[cfg(feature = "debug")]
const DRIFT_SWING: MetersPerSecond = MetersPerSecond(50.0);

/// Where the velocity shot stands: square on the starboard beam. The drift
/// turns in the vertical plane through the nose, and only a camera on the beam
/// sees that circle at its full width.
#[cfg(feature = "debug")]
const VELOCITY_EYE: Meters3 = Meters3::new(200.0, 22.0, 0.0);

/// What the framing looks at: the hull, which `hollow::pin_player` holds at
/// the hollow's origin.
#[cfg(feature = "debug")]
const SUBJECT: Meters3 = Meters3::ZERO;

/// How far the drift has turned, in cells of the sheet.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct DriftCell {
    frame: u32,
    turn_frames: u32,
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        let web_seconds = cli.web_loop.then(|| cli.web_loop_seconds.unwrap_or(2));
        let profile = if web_seconds.is_some() {
            LoopProfile::default()
        } else {
            lesson_profile()
        };
        let turn_frames = web_seconds.map_or(LESSON_GRID.frames(), |seconds| seconds * profile.fps);
        app.add_plugins(LoopCapturePlugin::new(profile));
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(look_script(web_seconds));
        // The framing is posed, so nothing in the set may drift - but only on a capture run, so a plain `cargo run` keeps its
        // physics and the hollow really does float.
        app.add_systems(Update, freeze_bodies.run_if(capturing));
        app.insert_resource(DriftCell {
            frame: 0,
            turn_frames,
        });
        // Only under the script, like the other hollow producers: the set's
        // geometry is measured from a player at the origin, and a plain run is
        // the owner flying it.
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.add_systems(
                Update,
                (hollow::pin_player, hold_drift)
                    .chain()
                    // The pin writes a zero that the speed chip must not read.
                    .before(NovaHudSystems)
                    .run_if(resource_exists::<hollow::HoldStation>),
            );
        }
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    // The SOLO set: the lesson is about the player's own hull, so no second
    // ship may stand in the frame.
    commands.trigger(LoadScenario::strict(hollow::solo_hollow(
        &game_assets,
        &ships,
    )));
}

/// Write the velocity of this cell, AFTER the pin has zeroed it.
///
/// One rendered frame is one cell while the recorder holds the clock, so the
/// circle closes with the sheet.
#[cfg(feature = "debug")]
fn hold_drift(
    mut cell: ResMut<DriftCell>,
    mut player: Query<
        &mut avian3d::prelude::LinearVelocity,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    let turn = std::f32::consts::TAU * cell.frame as f32 / cell.turn_frames as f32;
    // The nose is world -Z; the circle starts on it and goes up.
    let heading = Vec3::new(0.0, turn.sin(), -turn.cos());
    let speed = MetersPerSecond(DRIFT_SPEED.0 + DRIFT_SWING.0 * turn.cos());
    for mut velocity in &mut player {
        velocity.0 = heading * speed.to_engine();
    }
    cell.frame = (cell.frame + 1) % cell.turn_frames;
}

/// Settle the hollow, then record the velocity.
#[cfg(feature = "debug")]
fn look_script(
    web_seconds: Option<u32>,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the hollow")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("settle the hollow on station")
        .on_enter(hollow::hold_station)
        .until(elapsed(2.0))
        .add()
        .step("raise the instruments and frame the beam")
        .on_enter(|world: &mut World| {
            hollow::hud_instrument(world);
            // One cell is a quarter of the screen, and the speed is the lesson.
            world.insert_resource(UiScale(2.0));
            pose_camera(world, VELOCITY_EYE, SUBJECT);
        })
        .until(frames(SETTLE_FRAMES))
        .add();
    if let Some(seconds) = web_seconds {
        lesson::record_web_loop(script, "howto-flight-velocity", seconds)
    } else {
        script
            .step("record one circle of the velocity")
            .on_enter(|world: &mut World| sheet_start(world, VELOCITY_LESSON, LESSON_GRID))
            .until(sheet_written(VELOCITY_LESSON))
            .deadline(60.0)
            .add()
    }
}
