//! loop_section_docking: the wiki's docking footage - a tender flown into the
//! capture envelope of a moored spar, and the dock taken.
//!
//! It writes two files:
//! - `loop-section-docking`: the creep down the last capture tick, both sleeves
//!   coming halfway out as the sight turns green, the clamp, and the sleeves
//!   reaching across the gap;
//! - `wiki-section-docking.png`: close on the two ports, the HUD down.
//!
//! The walk also checks the sleeves themselves: halfway out while every gate
//! holds, in again when the tender backs off, all the way out once docked, and
//! in after the undock.
//!
//! ## Why the approach is flown rather than posed
//!
//! Every number the docking sight grades is a MEASUREMENT of two rigid bodies:
//! `DockingPorts::nearest_pair` reads avian's own poses and velocities. A walk
//! that moved the hull by writing its transform would show a sight colouring
//! against a relative speed of zero. So the tender flies: [`measure_the_pair`]
//! reads the same pair the instrument draws, [`aim_the_helm`] points the ship's
//! own mouse rig at the attitude that opposes the two ports, and
//! [`fly_the_approach`] holds the closing burn.
//!
//! ## Why the camera leaves the cockpit
//!
//! The subject is in WORLD space and spans two hulls. The player's own chase
//! camera stands astern of the tender and looks down its bow, which
//! foreshortens the gap line to a dot and hides the near face plate inside the
//! hull it is drawn on. The eye is therefore pinned off the quarter
//! ([`DOCK_EYE`]). The HUD stays up in the loop: the lock bracket on the spar
//! says which hull the sight belongs to.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - lock, fly the approach, check
//!   the gates, dock, exit clean, recording nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also record the loop and shoot the
//!   still (staged under `NOVA_CAPTURE_DIR`).
//!
//! Capture (windowed, real GPU):
//! ```text
//! NOVA_CAPTURE_DIR=target/shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example loop_section_docking --features debug
//! ```

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "loop_section_docking")]
#[command(version = "1.0.0")]
#[command(about = "Record the wiki's docking footage", long_about = None)]
struct Cli;

/// Scenario id of the hull the walk flies.
const TENDER_ID: &str = "envelope_tender";
/// Scenario id of the hull it is lining up on.
const SPAR_ID: &str = "envelope_spar";

/// How far ahead the spar is moored, in meters.
///
/// Both port faces stand 15 m off their hull's origin and the mooring's own
/// error swings the far one out, which opens the approach on a face gap of
/// about 16 m - a gap and a half of the 10 m capture distance, so the run-in
/// has to fly the gap gate shut.
const SPAR_RANGE: f32 = 43.0;

/// How far the spar is moored off square, in degrees.
///
/// The error the tender has to turn out. Twice the 15 degree facing gate, so
/// the approach starts with the facing gate open.
const SPAR_YAW_ERROR: f32 = 24.0;

/// A little pitch on the mooring as well, in degrees, so the error the tender
/// turns out is not a flat yaw.
const SPAR_PITCH_ERROR: f32 = 5.0;

/// How fast the tender runs the gap down, in meters a second.
///
/// Deliberately OVER the envelope's 5 m/s ceiling: the hull arrives inside the
/// capture distance too fast to dock, so the walk proves the closing-rate gate
/// as well.
#[cfg(feature = "debug")]
const RUN_SPEED: MetersPerSecond = MetersPerSecond(9.0);

/// What it brakes to at the capture distance, in meters a second.
///
/// Well inside the ceiling. The brake is triggered by the gap gate itself
/// (`fly_the_approach`), not by a frame count.
#[cfg(feature = "debug")]
const CREEP_SPEED: MetersPerSecond = MetersPerSecond(2.0);

/// Which way is up when the helm is pointed at the spar.
///
/// World up, so the hull arrives square with the scene rather than clocked to
/// wherever the turn left it. Roll is outside the capture envelope, so this
/// picks the look of the shot and nothing else.
#[cfg(feature = "debug")]
const HELM_UP: Vec3 = Vec3::Y;

/// The face gap the tender stops closing at, in meters.
///
/// Well inside the 10 m capture distance and well outside a collision.
#[cfg(feature = "debug")]
const HOLD_GAP: f32 = 6.0;

/// Seconds the script holds the radar key on the spar.
///
/// Past the gesture threshold and the acquisition dwell at this range, the way
/// `docking_approach` holds it - the lock is what picks the pair the sight
/// draws, so a walk that tapped it would record an empty sky.
#[cfg(feature = "debug")]
const LOCK_HOLD: f32 = 3.0;

/// The face gap the tender backs out to before the loop opens, in
/// meters.
///
/// Just OVER one capture distance, and that is the whole reason the tender
/// backs off at all. The sight rules a tick every capture distance out from
/// the target face (`nova_hud::docking_sight`), so at [`HOLD_GAP`] there is
/// no tick left to lose. From here the last tick is still on the line and goes
/// DURING the loop, on the frame the gap gate closes and the offer appears.
#[cfg(feature = "debug")]
const DOCK_OPEN_GAP: f32 = 11.5;

/// How fast it backs out, in meters a second. Brisk: nothing records it.
#[cfg(feature = "debug")]
const BACK_SPEED: MetersPerSecond = MetersPerSecond(4.0);

/// How fast it creeps back in while the loop records, in meters a second.
///
/// Inside the envelope's 5 m/s ceiling, because the loop ends in a DOCK and an
/// illegal run-in would be refused - but near it, so most of the loop shows
/// the held pair.
#[cfg(feature = "debug")]
const DOCK_CREEP: MetersPerSecond = MetersPerSecond(4.0);

/// Frames the loop spends closing before the key is taken.
///
/// A floor, not a schedule: the beat waits on this AND on every gate holding,
/// so the key is pressed on the frame the dock would actually be accepted
/// rather than on a frame number that happens to agree with it.
#[cfg(feature = "debug")]
const DOCK_LEAD_FRAMES: u32 = 6;

/// Where the eye stands, in meters.
///
/// Above the line on purpose. An eye under the line
/// looks at the pair through the tender's belly and its drive, and an eye
/// swung round toward the approach line stacks the two hulls into one
/// silhouette with the sight buried inside it. Over the line and well across
/// it, the two hulls stay separate and the sight stays between them, which is
/// the only arrangement in which the joint is VISIBLE as a joint.
///
/// The standoff is set by the INSTRUMENTS, not by the hulls. A plate's arms
/// span two and a half cells, so the sight is 50 m across whatever the gap has
/// come down to; the travel lock's bracket is wider still, and it belongs in
/// the frame, because DOCK clamps onto the ship you HOLD A LOCK ON. Ten meters
/// nearer, the bracket's corners run off every edge.
#[cfg(feature = "debug")]
const DOCK_EYE: Meters3 = Meters3::new(-79.0, 33.0, 24.0);

/// What it looks at: the middle of the PAIR, not the gap.
///
/// The loop ends with two hulls held as one, so it is framed as one object
/// from the start, and the joint happens in the middle of the frame.
#[cfg(feature = "debug")]
const DOCK_LOOK: Meters3 = Meters3::new(0.0, 0.0, -23.0);

/// The site's docking loop.
#[cfg(feature = "debug")]
const DOCK_LOOP: &str = "loop-section-docking";

/// Game seconds the loop keeps recording once both sleeves are out.
#[cfg(feature = "debug")]
const DOCK_LOOP_TAIL_SECS: f32 = 1.0;

/// The wiki's docking still: the held pair with both sleeves out.
#[cfg(feature = "debug")]
const DOCK_STILL: &str = "wiki-section-docking.png";

/// How far the still's eye stands from the middle of the two ports, in
/// meters, on the bearing [`DOCK_EYE`] looks from: near enough that the two
/// 5 m sleeves read, far enough that both hulls stay in the frame.
#[cfg(feature = "debug")]
const STILL_RANGE: f32 = 45.0;

/// What the sight sees, and the two orders that answer it.
///
/// Written by [`measure_the_pair`] from the same `DockingPair` the instrument
/// draws, and read by [`fly_the_approach`] and by the walk's own assertions -
/// so the footage, the flying and the check are all grading one measurement.
#[cfg(feature = "debug")]
#[derive(Resource, Debug, Clone, Copy, Default)]
struct Approach {
    /// Face gap, in meters.
    gap: f32,
    /// How far the two port axes are from opposed, in degrees.
    facing: f32,
    /// How fast the two hulls are closing, in meters a second.
    closing: f32,
    /// How fast they are turning relative to each other, in degrees a second.
    spin: f32,
    /// Whether the faces are near enough.
    gap_holds: bool,
    /// Whether the axes are opposed enough.
    facing_holds: bool,
    /// Whether the pair is calm enough.
    motion_holds: bool,
    /// Unit direction from the tender's face to the spar's, engine axes.
    closing_axis: Vec3,
    /// The direction the tender's bow has to point for the two port axes to be
    /// opposed - what the helm is aimed at.
    opposed: Vec3,
}

#[cfg(feature = "debug")]
impl Approach {
    /// Every gate the dock asks for, holding at once.
    fn holds(&self) -> bool {
        self.gap_holds && self.facing_holds && self.motion_holds
    }
}

/// Set while the tender is flying the approach. Absent, the hull sits where
/// the scenario put it - which is what the lock beats and the framing beats
/// need.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct Approaching;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(envelope_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::new(
            LoopProfile::default(),
        ));
        app.init_resource::<Approach>();
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(dock_envelope_script());
        // The pair is measured on every frame the walk is armed, so the beats
        // can wait on a gate rather than on a stopwatch; the orders it writes
        // only reach the hull once the approach has started.
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.add_systems(
                Update,
                (
                    measure_the_pair,
                    fly_the_approach.run_if(resource_exists::<Approaching>),
                    fly_the_dock.run_if(resource_exists::<DockRun>),
                )
                    .chain(),
            );
        }
    }

    app.run()
}

fn envelope_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_envelope);
}

fn load_envelope(mut commands: Commands, game_assets: Res<GameAssets>) {
    commands.trigger(LoadScenario::strict(envelope_scene(&game_assets)));
}

/// One prototype section at a build cell, square with the hull.
fn part(id: &str, prototype: &str, cell: Vec3) -> SpaceshipSectionConfig {
    SpaceshipSectionConfig {
        id: id.to_string(),
        position: cell,
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(prototype),
    }
}

/// The tender: a bow port, a spine, two shoulder plates and a drive.
///
/// The port stands at the very bow with nothing in front of it, which is the
/// port's own clearance rule - its face is what the capture is measured from.
fn tender() -> ShipDesign {
    clad(vec![
        part(
            "dock_bow",
            "base/docking_port_section",
            Vec3::new(0.0, 0.0, -1.0),
        ),
        part("bridge", "base/basic_controller_section", Vec3::ZERO),
        part("shoulder_port", "base/light_hull_section", Vec3::NEG_X),
        part("shoulder_starboard", "base/light_hull_section", Vec3::X),
        part("drive", "base/basic_thruster_section", Vec3::Z),
    ])
}

/// The spar: a moored stack with one port on its near end and nothing that
/// flies. It is the thing you dock WITH, not a second ship.
fn spar() -> ShipDesign {
    clad(vec![
        part(
            "dock_fore",
            "base/docking_port_section",
            Vec3::new(0.0, 0.0, -1.0),
        ),
        part("midships", "base/reinforced_hull_section", Vec3::ZERO),
        part("aft", "base/reinforced_hull_section", Vec3::Z),
        part("mast_high", "base/light_hull_section", Vec3::Y),
        part("mast_low", "base/light_hull_section", Vec3::NEG_Y),
    ])
}

/// A hand-built cell list wearing the derived skin, the way every block hull
/// in the fleet is dressed. A design that leaves this off renders as bare
/// cells, which is a look the game ships nowhere.
fn clad(sections: Vec<SpaceshipSectionConfig>) -> ShipDesign {
    ShipDesign {
        sections,
        voice: ShipVoice::base_voice(),
        prop: false,
    }
}

fn ship_object(
    id: &str,
    name: &str,
    position: Meters3,
    rotation: Quat,
    controller: SpaceshipController,
    design: ShipDesign,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller,
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(design),
            ..default()
        }),
    })
}

/// The tender at the origin and the spar moored ahead of it, out of square.
fn envelope_scene(game_assets: &GameAssets) -> ScenarioConfig {
    let spar_position = Meters3::new(0.0, 0.0, -SPAR_RANGE);
    let tender = ship_object(
        TENDER_ID,
        "Tender",
        Meters3::ZERO,
        Quat::IDENTITY,
        SpaceshipController::Player(PlayerControllerConfig::default()),
        tender(),
    );
    let spar = ship_object(
        SPAR_ID,
        "Mooring Spar",
        spar_position,
        Quat::from_rotation_y(std::f32::consts::PI + SPAR_YAW_ERROR.to_radians())
            * Quat::from_rotation_x(SPAR_PITCH_ERROR.to_radians()),
        SpaceshipController::None,
        spar(),
    );

    ScenarioConfig {
        description: "A ported tender lining up on a moored spar".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![tender, spar],
                ThreePointRig::around("envelope", spar_position, 8.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "loop_section_docking".to_string(),
            "Docking Envelope".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// Read the pair the sight is drawing, and work out the two orders that fly it
/// into the envelope.
///
/// The same `DockingPorts::nearest_pair` the instrument calls, so the approach
/// cannot be flown against one set of numbers while it is coloured against
/// another.
#[cfg(feature = "debug")]
fn measure_the_pair(
    ports: DockingPorts,
    player: Query<(Entity, &TravelLock), (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    mut approach: ResMut<Approach>,
) {
    let Ok((ship, lock)) = player.single() else {
        return;
    };
    let Some(target) = lock.0 else {
        return;
    };
    let Some(pair) = ports.nearest_pair(ship, target) else {
        return;
    };

    // Where the bow has to point for the two axes to be opposed. The port is
    // mounted square on the bow, so the port's axis IS the hull's forward and
    // the helm can be given this directly.
    let opposed = -pair.second.axis;
    let error = pair.first.axis.angle_between(opposed);

    *approach = Approach {
        gap: Meters::from_engine(pair.gap).get(),
        facing: error.to_degrees(),
        closing: MetersPerSecond::from_engine(pair.relative_speed).get(),
        spin: pair.relative_spin.to_degrees(),
        gap_holds: pair.gap_holds(),
        facing_holds: pair.facing_holds(),
        motion_holds: pair.motion_holds(),
        closing_axis: (pair.second.face - pair.first.face).normalize_or_zero(),
        opposed,
    };
    // One line per frame, off by default: the frame a gate changes on is what
    // the staging constants are tuned against, and a capture is too slow to
    // watch. `RUST_LOG=info,loop_section_docking=debug` prints the approach.
    debug!(
        "dock approach: gap {:.1} m ({}), facing {:.1} deg ({}), closing {:.1} m/s, spin {:.1} \
         deg/s ({})",
        approach.gap,
        approach.gap_holds,
        approach.facing,
        approach.facing_holds,
        approach.closing,
        approach.spin,
        approach.motion_holds
    );
}

/// Hold the closing burn on the hull.
///
/// A velocity rather than a transform: the closing-rate gate is a measurement
/// of how the two bodies are MOVING, and a hull teleported down the line would
/// be graded as a hull at rest. The TURN is not written here at all - it is
/// the ship's own helm, aimed by [`aim_the_helm`].
#[cfg(feature = "debug")]
fn fly_the_approach(
    approach: Res<Approach>,
    mut player: Query<
        &mut avian3d::prelude::LinearVelocity,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    // Three regimes, in the order a pilot flies them: run the gap down, brake
    // to a legal closing rate once the last capture tick has gone, and stop
    // inside the hold gap - a tender that kept closing would ram the spar.
    let speed = if approach.gap <= HOLD_GAP {
        MetersPerSecond::ZERO
    } else if approach.gap_holds {
        CREEP_SPEED
    } else {
        RUN_SPEED
    };
    let closing = approach.closing_axis * speed.to_engine();
    for mut linear in &mut player {
        linear.0 = closing;
    }
}

/// Point the helm at the spar: the rig the player's mouse turns, written to
/// the attitude that opposes the two port axes.
///
/// The hull is NOT turned here. `update_controller_target_rotation_torque`
/// slews the ship's commanded heading toward this rig at the computer's own
/// turn rate and the PD loop flies it, so the spin in the footage is the
/// ship's, it eases in and out the way a real correction does, and it stops
/// when the hull has actually arrived. An angular velocity written straight onto
/// the body would fight this helm, which still points where the rig does.
#[cfg(feature = "debug")]
fn aim_the_helm(world: &mut World) {
    let opposed = world.resource::<Approach>().opposed;
    let heading = Transform::default().looking_to(opposed, HELM_UP).rotation;
    let rigs: Vec<Entity> = world
        .query_filtered::<Entity, With<PointRotationOutput>>()
        .iter(world)
        .collect();
    for rig in rigs {
        world.entity_mut(rig).insert((
            PointRotation {
                initial_rotation: heading,
            },
            PointRotationOutput(heading),
        ));
    }
}

/// Raise the instruments and drop the fps/version bar, which names the build
/// the capture came from.
#[cfg(feature = "debug")]
fn raise_the_instruments(world: &mut World) {
    if let Some(mut hud) = world.get_resource_mut::<HudVisibility>() {
        *hud = HudVisibility::On;
    }
    hide_status_bar(world);
}

/// Advance once the lock has landed on the spar - the selector the sight and
/// the DOCK verb both read.
#[cfg(feature = "debug")]
fn the_spar_is_locked() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        let Some(locked) = world
            .try_query_filtered::<&TravelLock, With<PlayerSpaceshipMarker>>()
            .and_then(|mut ships| ships.iter(world).next().and_then(|lock| lock.0))
        else {
            return false;
        };
        world
            .get::<EntityId>(locked)
            .is_some_and(|id| id.0 == SPAR_ID)
    })
}

/// Advance once every gate the dock asks for is holding at once.
#[cfg(feature = "debug")]
fn every_gate_holds() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    resource_where::<Approach>(|approach| approach.holds())
}

/// Advance once the sight is actually being drawn.
#[cfg(feature = "debug")]
fn the_sight_is_drawn() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        world
            .try_query::<&DockingSightPart>()
            .is_some_and(|mut parts| parts.iter(world).next().is_some())
    })
}

/// Check the approach closed inside the envelope, and say what the four gates
/// read.
#[cfg(feature = "debug")]
fn the_envelope_holds(world: &mut World) {
    let approach = *world.resource::<Approach>();
    info!(
        "docking loop: gap {:.1} m, facing {:.1} deg, closing {:.1} m/s, spin {:.1} deg/s",
        approach.gap, approach.facing, approach.closing, approach.spin
    );
    assert!(
        approach.holds(),
        "the approach must end inside the envelope: gap {:.1} m (holds {}), facing {:.1} deg \
         (holds {}), motion {:.1} m/s and {:.1} deg/s (holds {})",
        approach.gap,
        approach.gap_holds,
        approach.facing,
        approach.facing_holds,
        approach.closing,
        approach.spin,
        approach.motion_holds
    );
}

/// Which way the tender is flying before and during the loop.
///
/// Absent, nothing writes the hull's velocity.
#[cfg(feature = "debug")]
#[derive(Resource, Clone, Copy, PartialEq, Eq)]
enum DockRun {
    /// Out to [`DOCK_OPEN_GAP`], so the last capture tick is back on the line.
    BackOff,
    /// Stopped, while the eye is moved and the scene settles.
    Hold,
    /// In at [`DOCK_CREEP`], the run the loop records.
    Creep,
}

/// Fly the loop's run-in.
///
/// A velocity, for the reason [`fly_the_approach`] gives: the closing-rate
/// gate grades how the two bodies are MOVING, and the loop ends in a dock
/// that gate has to accept.
///
/// A DOCKED hull is excluded by the query rather than by a branch. Once the
/// joint is made the two hulls are held by it, and a walk still writing a
/// velocity onto one of them would be dragging against the very connection the
/// loop records.
#[cfg(feature = "debug")]
fn fly_the_dock(
    run: Res<DockRun>,
    approach: Res<Approach>,
    mut player: Query<
        &mut avian3d::prelude::LinearVelocity,
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            Without<DockedShip>,
        ),
    >,
) {
    let speed = match *run {
        DockRun::BackOff => -BACK_SPEED.to_engine(),
        DockRun::Hold => 0.0,
        DockRun::Creep => DOCK_CREEP.to_engine(),
    };
    let closing = approach.closing_axis * speed;
    for mut linear in &mut player {
        linear.0 = closing;
    }
}

/// Advance once the tender has backed out past the first capture tick.
#[cfg(feature = "debug")]
fn the_tick_is_back_on_the_line() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    resource_where::<Approach>(|approach| approach.gap >= DOCK_OPEN_GAP)
}

/// Advance once the joint exists - the state the second half of the loop
/// holds.
#[cfg(feature = "debug")]
fn the_hulls_are_held() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        world
            .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
            .is_some_and(|mut held| held.iter(world).next().is_some())
    })
}

/// Check the clamp ended on a hull that is actually held, and that the
/// instrument went out with it.
///
/// Both halves, because either one alone would pass on wrong footage: a sight still being drawn means the dock was refused and the
/// walk recorded a pilot pressing a key that did nothing, and a dock with no
/// instrument before it means the loop never showed what was being lined up.
#[cfg(feature = "debug")]
fn the_dock_took(world: &mut World) {
    let held = world
        .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
        .is_some_and(|mut held| held.iter(world).next().is_some());
    let sight = world
        .try_query::<&DockingSightPart>()
        .is_some_and(|mut parts| parts.iter(world).next().is_some());
    let approach = *world.resource::<Approach>();
    info!(
        "docking loop: docked {held}, sight drawn {sight}, gap {:.1} m at the clamp",
        approach.gap
    );
    assert!(held, "the loop must end on a hull the dock is holding");
    assert!(
        !sight,
        "a held hull has nothing left to line up, so the sight must be down"
    );
}

/// The world positions of the ports whose sleeves are fully out.
#[cfg(feature = "debug")]
fn extended_ports(world: &World) -> Vec<Vec3> {
    world
        .try_query::<(&DockingSectionState, &GlobalTransform)>()
        .map(|mut ports| {
            ports
                .iter(world)
                .filter(|(state, _)| **state == DockingSectionState::Extended)
                .map(|(_, pose)| pose.translation())
                .collect()
        })
        .unwrap_or_default()
}

/// Advance once both ports are in `state` with their sleeves arrived at
/// `reach`, a share of the full travel.
#[cfg(feature = "debug")]
fn both_sleeves_at(
    state: DockingSectionState,
    reach: f32,
) -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(move |world: &World| {
        world
            .try_query::<(&DockingSectionState, &SectionAnimations)>()
            .is_some_and(|mut ports| {
                ports
                    .iter(world)
                    .filter(|(port, animations)| {
                        **port == state
                            && animations.cue_progress(SectionAnimationCue::DockTube) == Some(reach)
                    })
                    .count()
                    == 2
            })
    })
}

/// Advance once both ports' sleeves are fully out.
#[cfg(feature = "debug")]
fn both_sleeves_out() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| extended_ports(world).len() == 2)
}

/// Lower the HUD and stand the eye [`STILL_RANGE`] off the middle of the two
/// ports, on the bearing the loop was shot from.
#[cfg(feature = "debug")]
fn frame_the_ports(world: &mut World) {
    let ports = extended_ports(world);
    assert_eq!(ports.len(), 2, "both sleeves are out for the still");
    let middle = Meters3::from_engine((ports[0] + ports[1]) * 0.5);
    let bearing = (DOCK_EYE.0 - DOCK_LOOK.0).normalize();
    hide_hud(world);
    pose_camera(world, Meters3(middle.0 + bearing * STILL_RANGE), middle);
}

/// Load, lock the spar, frame the pair, and record the approach coming good.
#[cfg(feature = "debug")]
fn dock_envelope_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the tender and the spar")
        .enter(GameStates::Loading)
        .until(and(state_is(GameStates::Playing), player_ship_present()))
        .deadline(30.0)
        .add()
        .step("settle the scene on the spar")
        .on_enter(raise_the_instruments)
        .each(keep_centred_on(scenario_object(SPAR_ID)))
        .until(elapsed(1.0))
        .add()
        // The lock is a HOLD, and it happens while the camera is still the
        // player's own: the radar picks the body under the screen centre, and
        // [`DOCK_EYE`] is off the quarter where that centre is empty space.
        .step("hold the radar onto the spar")
        .on_enter(press_action("radar_hold"))
        .each(keep_centred_on(scenario_object(SPAR_ID)))
        .until(elapsed(LOCK_HOLD))
        .add()
        .step("release the radar")
        .on_enter(release_action("radar_hold"))
        .until(and(the_spar_is_locked(), the_sight_is_drawn()))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("stand the eye off the quarter")
        .on_enter(|world: &mut World| pose_camera(world, DOCK_EYE, DOCK_LOOK))
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("fly the approach")
        .on_enter(aim_the_helm)
        .on_enter(|world: &mut World| world.insert_resource(Approaching))
        .until(every_gate_holds())
        .deadline(60.0)
        .add()
        .step("every gate holds")
        .on_enter(the_envelope_holds)
        .add()
        .step("both sleeves come halfway out")
        .until(both_sleeves_at(DockingSectionState::Ready, 0.5))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        // `Approaching` goes first: it and `DockRun` both write the hull's
        // velocity, and left running it would drive the tender back in against
        // every meter the back-off buys.
        .step("back the tender out past the first capture tick")
        .on_enter(|world: &mut World| {
            world.remove_resource::<Approaching>();
            world.insert_resource(DockRun::BackOff);
        })
        .until(the_tick_is_back_on_the_line())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("stop, and stand the eye on the gap")
        .on_enter(|world: &mut World| {
            world.insert_resource(DockRun::Hold);
            pose_camera(world, DOCK_EYE, DOCK_LOOK);
        })
        .until(and(
            frames(SETTLE_FRAMES),
            both_sleeves_at(DockingSectionState::Retracted, 0.0),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("open the loop and creep the last tick down")
        .on_enter(|world: &mut World| {
            loop_start(world, DOCK_LOOP);
            world.insert_resource(DockRun::Creep);
        })
        .until(and(frames(DOCK_LEAD_FRAMES), every_gate_holds()))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("let both sleeves come halfway out")
        .until(both_sleeves_at(DockingSectionState::Ready, 0.5))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("take the dock")
        .on_enter(press_action("dock"))
        .until(frames(1))
        .add()
        .step("release the key and let the joint take")
        .on_enter(release_action("dock"))
        .until(the_hulls_are_held())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("the dock took")
        .on_enter(the_dock_took)
        .add()
        .step("let both sleeves reach out")
        .until(both_sleeves_out())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("hold the sleeves out to the end of the loop")
        .until(elapsed(DOCK_LOOP_TAIL_SECS))
        .add()
        .step("close the loop")
        .on_enter(|world: &mut World| loop_end(world, DOCK_LOOP))
        .until(loop_written(DOCK_LOOP))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("frame the two ports")
        .on_enter(frame_the_ports)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("shoot the held pair")
        .on_enter(|world: &mut World| shoot(world, DOCK_STILL))
        .until(shot_written(DOCK_STILL))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        // The ports still line up here, and the sleeves have to go in anyway.
        .step("undock")
        .on_enter(|world: &mut World| world.insert_resource(DockRun::Hold))
        .on_enter(press_action("dock"))
        .until(frames(1))
        .add()
        .step("both sleeves go in")
        .on_enter(release_action("dock"))
        .until(both_sleeves_at(DockingSectionState::Retracting, 0.0))
        .deadline(STEP_DEADLINE_SECS)
        .add()
}
