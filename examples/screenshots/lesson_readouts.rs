//! lesson_readouts: the `start_units` still - what the numbers on the HUD are
//! measured in.
//!
//! Shot over the player's own shoulder: the speed chip in `m/s` beside the
//! velocity sphere, and the locked contact's distance and closing speed under
//! its bracket. The world is there for scale and nothing else.
//!
//! The WEAPONS are up. With weapons lowered the bracket carries the GOTO
//! affordance, and only the combat lock carries `DST` and `CLS`.
//!
//! The player is pinned on station (`hollow::pin_player`), because the set's
//! geometry is measured from the origin, and its velocity is then written back
//! (`hold_drift`): a pinned hull reads `0.0 m/s`. The raider's own drift is
//! `hollow::nudge_raider`, which gives the closing-speed line something to say.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - drive the whole walk, exit
//!   clean, capturing nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also write the still (staged under
//!   `NOVA_CAPTURE_DIR`).
//!
//! Capture (windowed, real GPU):
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_readouts --features debug
//! ```

#[path = "shared/hollow.rs"]
mod hollow;

use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use nova_protocol::nova_debug::harness::pose_camera;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "lesson_readouts")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's units demonstration", long_about = None)]
struct Cli;

/// `start_units`: the readouts, close, with their units on them.
#[cfg(feature = "debug")]
const UNITS_SHOT: &str = "start_units.png";

/// How fast the player is written to be going.
///
/// A round number a reader can match to the chip, and an ordinary cruising
/// speed for a new player's first flight, so the figure in the picture is one
/// the game actually puts in front of them.
#[cfg(feature = "debug")]
const DRIFT_SPEED: MetersPerSecond = MetersPerSecond(120.0);

/// Where the close framing stands: a little off the player's starboard
/// shoulder and above it, looking down its own bearing.
///
/// The subject is a point 120 m ahead of the parked hull rather than the hull
/// itself, so the camera sits BEHIND the player with the raider it marks in
/// the same frame.
#[cfg(feature = "debug")]
const UNITS_SUBJECT: Meters3 = Meters3::new(0.0, 4.0, -120.0);
#[cfg(feature = "debug")]
const UNITS_EYE: Meters3 = Meters3::new(36.0, 39.0, 137.0);

/// Present once the units framing is up.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct UnitsView;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(readouts_script());
        // The scenario camera eases back toward its own target every frame, so
        // a pose set once drifts off it. It is written again on every frame.
        app.add_systems(Update, units_view.run_if(resource_exists::<UnitsView>));
        // Only under the script, like every other hollow producer: the set's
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
    commands.trigger(LoadScenario::strict(hollow::ordnance_hollow(
        &game_assets,
        &ships,
    )));
}

/// Write the player's velocity back after the pin has zeroed it.
///
/// Chained after `pin_player` on purpose: the pin is what keeps the set's
/// geometry, and it clears the velocity the speed chip reads. Straight down
/// the nose, because nothing here is about drift - `start_hud` owns that
/// claim, and a cone swung off the nose in this shot would be a second thing
/// to explain.
#[cfg(feature = "debug")]
fn hold_drift(
    mut player: Query<
        &mut avian3d::prelude::LinearVelocity,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    for mut velocity in &mut player {
        velocity.0 = Vec3::NEG_Z * DRIFT_SPEED.to_engine();
    }
}

/// The close framing.
#[cfg(feature = "debug")]
fn units_view(world: &mut World) {
    pose_camera(world, UNITS_EYE, UNITS_SUBJECT);
}

/// Advance once the player's COMBAT slot holds THE RAIDER, rather than a rock.
///
/// The combat slot, not the travel one: the radar latches whichever slot the
/// stance current at the hold threshold names
/// (`nova_ship/src/input/targeting/state.rs`), and this walk holds the stance
/// up for the `DST`/`CLS` lines. A predicate that watched `TravelLock` would
/// wait out its deadline on a lock that had already landed.
#[cfg(feature = "debug")]
fn the_raider_is_marked() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        let Some(mut locks) = world
            .try_query_filtered::<&CombatLock, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        else {
            return false;
        };
        locks.iter(world).any(|lock| {
            lock.0.is_some_and(|marked| {
                world
                    .get::<EntityId>(marked)
                    .is_some_and(|id| id.0 == hollow::RAIDER_ID)
            })
        })
    })
}

/// Settle the hollow, take one lock, and photograph it.
#[cfg(feature = "debug")]
fn readouts_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the hollow")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("settle the hollow and set the raider drifting")
        .on_enter(|world: &mut World| {
            hollow::hold_station(world);
            hollow::nudge_raider(world);
        })
        .until(elapsed(2.0))
        .add()
        // Weapons UP before the latch, and that is what the shot turns on: a
        // nav lock draws the GOTO affordance under the bracket, and a COMBAT
        // lock draws `DST <range>` and `CLS <closing speed>` beside it. Those
        // two lines ARE the units lesson, so the stance the walk takes is
        // decided by what the reticle prints rather than by the category the
        // lesson files under.
        // HELD, never released: `combat_stance` is bound to the right mouse
        // button and the weapons stay up only while it is down
        // (`nova_ship/src/input/bindings.rs`). A walk that let it up would
        // photograph a nav lock again, with the GOTO chip back under the
        // bracket.
        .step("raise the weapons, so the lock reads DST and CLS")
        .on_enter(hollow::raise_stance)
        .until(elapsed(0.5))
        .add()
        // The lock is taken from the player's own chase camera with the raider
        // under the screen centre, as a pilot takes it; the close view is
        // posed only after.
        .step("hold the radar until it marks the raider")
        .on_enter(hollow::hold_radar)
        .each(hollow::centre_raider())
        .until(the_raider_is_marked())
        .deadline(30.0)
        .add()
        // Releasing stops the RETARGETING and keeps the last candidate, so the
        // mark survives the camera move.
        .step("release the radar")
        .on_enter(hollow::release_radar)
        .until(elapsed(0.2))
        .add()
        .step("raise the instruments, frame the bearing and let the reticle settle")
        .on_enter(|world: &mut World| {
            hollow::hud_instrument(world);
            world.insert_resource(UnitsView);
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("capture the readouts")
        .on_enter(|world: &mut World| shoot(world, UNITS_SHOT))
        .until(shot_written(UNITS_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}
