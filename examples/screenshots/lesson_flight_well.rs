//! lesson_flight_well: the "Gravity wells" demonstration, `flight_gravity` - a
//! coasting hull that falls to a planet, with the yellow pull shell off to one
//! side of the velocity shell.
//!
//! The set is the one the flight figures own: "the ring" (`shared/ring.rs`), a
//! 900 m ice world whose authored mass puts a 4.9 km sphere of influence
//! around it, with the player parked on the 3.2 km ring.
//!
//! It is an ACTION loop. Gravity is an ACCELERATION, so the drive is CUT before
//! the sheet opens and stays out for every cell: the speed that climbs over a
//! dead drive is the lesson, and a plume would name the wrong cause.
//!
//! The fall starts from a short burn along the ring's track, not from rest. A
//! ship dropped from rest falls straight down the radius, where both shells
//! POINT THE SAME WAY and the yellow one hides inside the other. Sixty meters a
//! second across the track is well under this ring's 137 m/s circular speed,
//! so the ship still falls, on a curve, and the two shells show two directions.
//!
//! The eye (`lesson::LessonChase`) stands BEHIND and above, aimed down the
//! track: that is where the planet is, so the body grows into the cell. The
//! framing is taken once, from the track the ship is on when the sheet opens,
//! and then swings with the line from the ship to the planet. The hull keeps its
//! place in every cell and the planet only grows, so the wrap of the loop shows
//! as little as a fall allows.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - fly the whole script, exit
//!   clean, recording nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also tile the sheet (staged under
//!   `NOVA_CAPTURE_DIR`).
//!
//! Capture (windowed, real GPU):
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_flight_well --features debug
//! ```

#[cfg(feature = "debug")]
#[path = "shared/lesson.rs"]
mod lesson;
#[path = "shared/ring.rs"]
mod ring;

use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use lesson::{chase_lesson_camera, lesson_chase_plugin, lesson_profile, LessonChase, LESSON_GRID};
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "lesson_flight_well")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's gravity-well demonstration", long_about = None)]
struct Cli {
    /// Record the demonstration as a 30 fps web loop.
    #[arg(long)]
    web_loop: bool,
    /// Length of the web loop in seconds (default: 2).
    #[arg(long, requires = "web_loop", value_parser = clap::value_parser!(u32).range(1..=19))]
    web_loop_seconds: Option<u32>,
}

/// The sheet for "Gravity wells".
#[cfg(feature = "debug")]
const GRAVITY_LESSON: &str = "flight_gravity";

/// How much speed across the ring the drive builds before it is cut.
///
/// See the module docs: enough that the velocity shell and the pull shell
/// point in visibly different directions, and well under the 137 m/s circular
/// speed at this radius, so what follows is a fall and not an orbit.
#[cfg(feature = "debug")]
const TRACK_SPEED: MetersPerSecond = MetersPerSecond(60.0);

/// How fast the ship is falling when the sheet opens.
///
/// A speed rather than an altitude, because speed is what the readout in the
/// cell shows. On this body it is reached around 2.8 km out, which is the
/// altitude the framing wants as well: close enough that the planetoid is a
/// world filling the lower half of the cell, far enough that it is still a
/// body with a limb rather than ground.
#[cfg(feature = "debug")]
const FALL_SPEED: MetersPerSecond = MetersPerSecond(120.0);

/// The fall's eye, relative to the track: how far onto the key light's side of
/// the hull it stands.
///
/// The eye is behind the ship, because the ship falls toward the thing the
/// lesson is about. The lens aims past the hull ([`FALL_LOOK_AHEAD`]), so the
/// planetoid gets the upper half of the cell and the ship sits under it.
#[cfg(feature = "debug")]
const FALL_SIDE: Meters = Meters(95.0);
/// How far back down the track the fall's eye rides.
#[cfg(feature = "debug")]
const FALL_BACK: Meters = Meters(190.0);
/// How far above the track the fall's eye rides.
///
/// Both shells are spheres around the hull, and from an eye level with the ship
/// their shaded caps are hidden behind it. This rise puts both caps clear of
/// the hull's outline.
#[cfg(feature = "debug")]
const FALL_RISE: Meters = Meters(45.0);
/// How far down the track the fall's eye aims past the hull. More than this
/// pushes the hull into the key row at the bottom of the cell.
#[cfg(feature = "debug")]
const FALL_LOOK_AHEAD: Meters = Meters(90.0);

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        let profile = if cli.web_loop {
            LoopProfile::default()
        } else {
            lesson_profile()
        };
        app.add_plugins(LoopCapturePlugin::new(profile));
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(flight_well_script(
            cli.web_loop.then(|| cli.web_loop_seconds.unwrap_or(2)),
        ));
        // Both are inert until a step takes the framing.
        app.add_plugins(lesson_chase_plugin);
        app.add_systems(
            PostUpdate,
            swing_with_the_fall
                .run_if(resource_exists::<FallFraming>)
                .in_set(CameraAuthoritySystems::Solve)
                .before(chase_lesson_camera),
        );
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(ring::the_ring(&game_assets, &ships)));
}

/// Advance once the player's hull is moving at least this fast.
///
/// Read off the hull's own velocity rather than counting seconds, because what
/// this body's pull does to this hull's mass is the well's arithmetic and the
/// ship catalog's, and a timed fall would re-shoot at a different altitude the
/// day either is retuned.
#[cfg(feature = "debug")]
fn speed_at_least(
    wanted: MetersPerSecond,
) -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(move |world: &World| {
        let Some(mut ships) = world.try_query_filtered::<
            &avian3d::prelude::LinearVelocity,
            (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
        >() else {
            return false;
        };
        // Engine boundary: avian publishes world units per second, and the
        // threshold above is authored in meters per second.
        let floor = wanted.to_engine();
        ships
            .iter(world)
            .any(|velocity| velocity.0.length() >= floor)
    })
}

/// Whether the player is inside a sphere of influence.
///
/// The yellow shell hides itself in flat space
/// (`nova_hud::velocity`'s `HudSelfDrivenVisibility`), so this is the
/// difference between the lesson's picture and the same frame without it.
#[cfg(feature = "debug")]
fn inside_a_well(world: &World) -> bool {
    world
        .try_query_filtered::<&DominantWell, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .is_some_and(|mut ships| ships.iter(world).next().is_some())
}

/// The framing the sheet opened with, and the line to the planet it is for.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct FallFraming {
    chase: LessonChase,
    down: Dir3,
}

/// The direction from the ship to the centre of the planet, which `the_ring`
/// puts at the world origin.
///
/// The hull's `Transform`, not its velocity: a frame carries six or seven
/// physics steps, so a bearing read off the velocity would shake the lens by
/// the step count, and the pose is eased between the steps.
#[cfg(feature = "debug")]
fn down_from(hull: &Transform) -> Dir3 {
    Dir3::new(-hull.translation).expect("the ship is not at the centre of the planet")
}

/// Hang the eye on the ship, at an offset solved from the track it is on now.
#[cfg(feature = "debug")]
fn frame_the_fall(world: &mut World) {
    let track = ring::ship_heading(world);
    let offset = ring::lit_side(track) * FALL_SIDE.get() - track * FALL_BACK.get()
        + Vec3::Y * FALL_RISE.get();
    let chase = LessonChase::new(Meters3(offset)).looking(Meters3(track * FALL_LOOK_AHEAD.get()));
    let hull = ring::player_root(world)
        .and_then(|player| world.get::<Transform>(player))
        .expect("the player's ship is in the scene");
    let down = down_from(hull);
    world.insert_resource(FallFraming { chase, down });
}

/// Swing the opening framing with the line from the ship to the planet.
#[cfg(feature = "debug")]
fn swing_with_the_fall(
    mut commands: Commands,
    framing: Res<FallFraming>,
    hull: Single<&Transform, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    let swing = Quat::from_rotation_arc(*framing.down, *down_from(&hull));
    commands.insert_resource(LessonChase {
        offset: Meters3(swing * framing.chase.offset.get()),
        aim: Meters3(swing * framing.chase.aim.get()),
    });
}

/// Fall down one well, and photograph the lesson out of it.
#[cfg(feature = "debug")]
fn flight_well_script(
    web_seconds: Option<u32>,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the ring")
        .enter(GameStates::Loading)
        .until(and(player_ship_present(), scenario_camera_present()))
        .deadline(30.0)
        .add()
        .step("raise the instruments")
        .on_enter(ring::hud_instrument)
        .until(elapsed(1.0))
        .add()
        // GRAVITY WELLS. The burn is the run-up, not the subject: it buys the
        // cross-track component that keeps the two shells apart, and it is out
        // long before the sheet opens.
        .step("build a little speed across the ring")
        .on_enter(press_action("main_drive"))
        .until(speed_at_least(TRACK_SPEED))
        .deadline(60.0)
        .add()
        .step("cut the drive and take up the fall")
        .on_enter(release_action("main_drive"))
        .until(and(
            speed_at_least(FALL_SPEED),
            std::sync::Arc::new(inside_a_well),
        ))
        .deadline(120.0)
        .add()
        .step("frame the fall")
        .on_enter(frame_the_fall)
        .until(frames(2))
        .add();
    let script = if let Some(seconds) = web_seconds {
        lesson::record_web_loop(script, "howto-flight-gravity", seconds)
    } else {
        script
            .step("record the fall")
            .on_enter(|world: &mut World| sheet_start(world, GRAVITY_LESSON, LESSON_GRID))
            .until(sheet_written(GRAVITY_LESSON))
            .deadline(60.0)
            .add()
    };
    script
        // A sheet shot outside the sphere of influence has no yellow shell in
        // it at all, and one shot with the drive lit is a picture of a burn.
        // Fail the run rather than ship either.
        .step("the fall was the well's doing")
        .on_enter(|world: &mut World| {
            assert!(
                inside_a_well(world),
                "the gravity sheet closed outside every sphere of influence: the pull shell hides \
                 itself in flat space, so the demonstration would be a ship with one plain \
                 velocity sphere around it. Check the planetoid still carries its authored mass."
            );
        })
        .until(frames(1))
        .add()
        .step("park the camera")
        .on_enter(|world: &mut World| {
            world.remove_resource::<FallFraming>();
            world.remove_resource::<LessonChase>();
        })
        .add()
}
