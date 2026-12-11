//! The port's contract: which pairs `DOCK` accepts, what one accepted pair
//! builds, and what takes it apart again.
//!
//! Real avian, because the thing docking produces is a joint between two
//! rigid bodies and a hand-built rig cannot stand in for one. Every fixture
//! here is two one-cell hulls facing each other along Z with their ports on
//! the facing ends, so a gap in these tests is a gap in engine units and the
//! authored `capture_distance` (10 m, one cell) is the number under test.

use avian3d::prelude::*;
use bevy::ecs::system::RunSystemOnce;
use nova_events::prelude::EntityId;
use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

use super::*;
use crate::{
    flight::NovaFlightPlugin,
    sections::docking_section::connection::release_broken_docking_connections,
};

/// The face gap the fixture stands at unless a test says otherwise: half a
/// cell, comfortably inside the one-cell capture distance.
const NOMINAL_GAP: f32 = 0.5;

/// A headless app carrying docking and nothing else.
fn docking_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins(DockingSectionPlugin { render: false });
    app.finish();
    app
}

/// One hull at `at`, facing down `rotation`, as a dynamic body. Its
/// `HullRadius` is the one-cell block's half diagonal, set here because the
/// section plugin that measures it is not in these apps.
fn spawn_hull(app: &mut App, at: Vec3, rotation: Quat) -> Entity {
    let ship = app
        .world_mut()
        .spawn((
            Name::new("hull"),
            SpaceshipRootMarker,
            RigidBody::Dynamic,
            Transform::from_translation(at).with_rotation(rotation),
            HullRadius(0.87),
        ))
        .id();
    app.world_mut().spawn((
        ChildOf(ship),
        Name::new("hull block"),
        Transform::default(),
        Collider::cuboid(1.0, 1.0, 1.0),
        ColliderDensity(1.0),
    ));
    ship
}

/// One port on `ship`, mounted at `offset` and turned by `rotation` in the
/// hull's own frame. `id` is the design-local section id the tie-break reads.
fn spawn_port(app: &mut App, ship: Entity, id: &str, offset: Vec3, rotation: Quat) -> Entity {
    app.world_mut()
        .spawn((
            ChildOf(ship),
            Name::new(id.to_string()),
            EntityId(id.to_string()),
            Transform::from_translation(offset).with_rotation(rotation),
            docking_section(DockingSectionConfig::default()),
        ))
        .id()
}

/// The standard fixture: two hulls nose to nose down Z, one port each on the
/// facing end, `gap` engine units between the two retracted faces.
///
/// The ports sit on the hull origin and face local -Z, so the second hull is
/// turned about Y to point its port back at the first. Each face stands half
/// a cell off its own hull centre, which is why the hull separation carries
/// the two half-cells plus the gap.
fn facing_pair(app: &mut App, gap: f32) -> (Entity, Entity, Entity, Entity) {
    let first = spawn_hull(app, Vec3::ZERO, Quat::IDENTITY);
    let second = spawn_hull(
        app,
        Vec3::NEG_Z * (1.0 + gap),
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    let first_port = spawn_port(app, first, "fore", Vec3::ZERO, Quat::IDENTITY);
    let second_port = spawn_port(app, second, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(app);
    (first, first_port, second, second_port)
}

/// The best candidate between two ships, run as a one-off system.
fn candidate(app: &mut App, first: Entity, second: Entity) -> Option<DockingPair> {
    app.world_mut()
        .run_system_once(move |ports: DockingPorts| -> Option<DockingPair> {
            ports.best_candidate(first, second)
        })
        .expect("the candidate search runs")
}

/// Ask for a dock, then let the world act on it.
fn request_dock(app: &mut App, first: Entity, second: Entity) {
    app.world_mut().trigger(DockingConnectionRequest {
        entity: first,
        target: second,
    });
    settle(app);
}

/// Every live connection in the world.
fn connections(app: &mut App) -> Vec<DockingConnection> {
    let world = app.world_mut();
    let mut q = world.query::<&DockingConnection>();
    q.iter(world).copied().collect()
}

/// Every live fixed joint in the world.
fn joints(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut q = world.query::<&FixedJoint>();
    q.iter(world).count()
}

fn state(app: &App, port: Entity) -> DockingSectionState {
    *app.world()
        .get::<DockingSectionState>(port)
        .expect("a live port carries its sleeve state")
}

#[test]
fn a_facing_pair_inside_the_envelope_is_a_candidate() {
    let mut app = docking_app();
    let (first, first_port, second, second_port) = facing_pair(&mut app, NOMINAL_GAP);

    let found = candidate(&mut app, first, second).expect("a facing pair half a cell apart docks");

    assert_eq!(found.first_section, first_port);
    assert_eq!(found.second_section, second_port);
    assert!(
        (found.gap - NOMINAL_GAP).abs() < 1e-3,
        "the gap is measured between the two FACES, not the two origins: {}",
        found.gap
    );
}

/// The gap gate is `capture_distance` plus [`GAP_SLACK`], inclusive: a pair
/// at the one-cell berth gap and one at the slack's edge are candidates, one
/// a step past the slack is not, and a pair a half cell or a whole cell past
/// the reach two sleeves can bridge is refused as it always was.
#[test]
fn a_pair_within_the_capture_slack_docks_and_one_beyond_it_is_refused() {
    let cases = [
        (BERTH_GAP, true),
        (BERTH_GAP + GAP_SLACK, true),
        (BERTH_GAP + 2.0 * GAP_SLACK, false),
        (BERTH_GAP + 0.5, false),
        (BERTH_GAP + 1.0, false),
    ];
    for (gap, docks) in cases {
        let mut app = docking_app();
        let (first, .., second, _) = facing_pair(&mut app, gap);
        assert_eq!(
            candidate(&mut app, first, second).is_some(),
            docks,
            "a facing pair {gap} apart is a candidate: {docks}"
        );
    }
}

/// The target's combat state, not only the geometry, decides a new dock: an
/// active Enemy, a ship answering fire and a fighting ally refuse it; a calm
/// ally or Neutral admits it, and any neutralized ship admits a boarding.
#[test]
fn a_fighting_or_enemy_target_refuses_a_dock_and_a_calm_or_neutralized_one_admits_it() {
    let other = Entity::from_raw_u32(999).unwrap();
    let cases: [(
        &str,
        Allegiance,
        Option<Entity>,
        AIBehaviorState,
        bool,
        bool,
    ); 6] = [
        (
            "active enemy",
            Allegiance::Enemy,
            None,
            AIBehaviorState::Patrol,
            false,
            false,
        ),
        (
            "neutralized enemy",
            Allegiance::Enemy,
            None,
            AIBehaviorState::Patrol,
            true,
            true,
        ),
        (
            "calm neutral",
            Allegiance::Neutral,
            None,
            AIBehaviorState::Patrol,
            false,
            true,
        ),
        (
            "answering neutral",
            Allegiance::Neutral,
            Some(other),
            AIBehaviorState::Patrol,
            false,
            false,
        ),
        (
            "fighting ally",
            Allegiance::Player,
            None,
            AIBehaviorState::Engage,
            false,
            false,
        ),
        (
            "calm ally",
            Allegiance::Player,
            None,
            AIBehaviorState::Patrol,
            false,
            true,
        ),
    ];
    for (case, side, answering, state, neutralized, admitted) in cases {
        let mut app = docking_app();
        let (first, _, second, _) = facing_pair(&mut app, NOMINAL_GAP);
        app.world_mut().entity_mut(first).insert(Allegiance::Player);
        let mut target = app.world_mut().entity_mut(second);
        target.insert((side, RetaliationTarget(answering), state));
        if neutralized {
            target.insert(NeutralizedMarker);
        }

        request_dock(&mut app, first, second);

        assert_eq!(
            connections(&mut app).len(),
            usize::from(admitted),
            "{case}: admitted {admitted}"
        );
    }
}

#[test]
fn a_pair_whose_axes_are_not_opposed_is_refused() {
    let mut app = docking_app();
    let first = spawn_hull(&mut app, Vec3::ZERO, Quat::IDENTITY);
    // Turned a quarter, so its port faces across the gap rather than into it.
    let second = spawn_hull(
        &mut app,
        Vec3::NEG_Z * (1.0 + NOMINAL_GAP),
        Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
    );
    spawn_port(&mut app, first, "fore", Vec3::ZERO, Quat::IDENTITY);
    spawn_port(&mut app, second, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(&mut app);

    assert!(
        candidate(&mut app, first, second).is_none(),
        "ports must face each other within the capture cone"
    );
}

#[test]
fn roll_about_the_docking_axis_does_not_refuse_a_pair() {
    let mut app = docking_app();
    let first = spawn_hull(&mut app, Vec3::ZERO, Quat::IDENTITY);
    // A half turn to face back, then a third of a turn of ROLL about the
    // docking axis itself. A keyed port would refuse this; a cylinder does
    // not care, and the joint keeps whatever clocking it met.
    let second = spawn_hull(
        &mut app,
        Vec3::NEG_Z * (1.0 + NOMINAL_GAP),
        Quat::from_rotation_y(std::f32::consts::PI)
            * Quat::from_rotation_z(std::f32::consts::FRAC_PI_3),
    );
    spawn_port(&mut app, first, "fore", Vec3::ZERO, Quat::IDENTITY);
    spawn_port(&mut app, second, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(&mut app);

    assert!(
        candidate(&mut app, first, second).is_some(),
        "roll alone must not refuse a cylindrical port"
    );
}

#[test]
fn a_pair_closing_faster_than_the_limit_is_refused() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);

    // 8 m/s of closing rate against an authored 5 m/s ceiling.
    app.world_mut().entity_mut(first).insert(LinearVelocity(
        Vec3::NEG_Z * MetersPerSecond(8.0).to_engine(),
    ));
    settle(&mut app);

    assert!(
        candidate(&mut app, first, second).is_none(),
        "a pair closing above the safe rate is not a candidate"
    );

    // The same pair, drifting TOGETHER, is eligible again: what the gate
    // reads is relative motion, not speed through the world.
    app.world_mut().entity_mut(second).insert(LinearVelocity(
        Vec3::NEG_Z * MetersPerSecond(8.0).to_engine(),
    ));
    settle(&mut app);

    assert!(
        candidate(&mut app, first, second).is_some(),
        "two hulls holding station on each other dock at any shared speed"
    );
}

/// A beam of 21 one-cell blocks along X, its centre of mass at its origin
/// and its one port on the +X end facing -Z, ten cells off the centre; and a
/// one-cell visitor whose port faces it half a cell off. Both at rest.
fn beam_and_visitor(app: &mut App) -> (Entity, Entity) {
    const HALF: i32 = 10;
    let beam = app
        .world_mut()
        .spawn((
            Name::new("beam"),
            SpaceshipRootMarker,
            RigidBody::Dynamic,
            Transform::default(),
        ))
        .id();
    for x in -HALF..=HALF {
        app.world_mut().spawn((
            ChildOf(beam),
            Transform::from_xyz(x as f32, 0.0, 0.0),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(1.0),
        ));
    }
    spawn_port(
        app,
        beam,
        "end",
        Vec3::new(HALF as f32, 0.0, 0.0),
        Quat::IDENTITY,
    );
    let visitor = spawn_hull(
        app,
        Vec3::new(HALF as f32, 0.0, -1.0 - NOMINAL_GAP),
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    spawn_port(app, visitor, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(app);
    (beam, visitor)
}

/// The nearest pair between two ships, eligible or not.
fn nearest(app: &mut App, first: Entity, second: Entity) -> DockingPair {
    app.world_mut()
        .run_system_once(move |ports: DockingPorts| ports.nearest_pair(first, second))
        .expect("the pair search runs")
        .expect("the two ports face each other")
}

/// The world centre of mass of `root`.
fn centre_of_mass(app: &App, root: Entity) -> Vec3 {
    let world = app.world();
    world.get::<Position>(root).unwrap().0
        + world.get::<Rotation>(root).unwrap().0
            * world.get::<ComputedCenterOfMass>(root).unwrap().0
}

/// The beam's spin about its port's axis: 4 deg/s, under the 5 deg/s spin
/// limit, which moves its port face 7 m/s on the 100 m lever.
fn beam_spin() -> Vec3 {
    Vec3::Z * 4.0_f32.to_radians()
}

#[test]
fn a_co_rotating_pair_at_a_spinning_port_passes_the_motion_gate() {
    let mut app = docking_app();
    let (beam, visitor) = beam_and_visitor(&mut app);
    let spin = beam_spin();
    // The visitor turns with the beam and rides its turn: the two faces
    // stand still to each other while the visitor's centre moves 7 m/s.
    let lever = centre_of_mass(&app, visitor) - centre_of_mass(&app, beam);
    app.world_mut()
        .entity_mut(beam)
        .insert(AngularVelocity(spin));
    app.world_mut()
        .entity_mut(visitor)
        .insert((AngularVelocity(spin), LinearVelocity(spin.cross(lever))));

    let pair = nearest(&mut app, visitor, beam);

    assert!(
        spin.cross(lever).length() > pair.envelope.maximum_relative_speed,
        "the centres move apart faster than the limit"
    );
    assert!(
        pair.relative_speed < 1e-3,
        "the faces stand still: {} u/s",
        pair.relative_speed
    );
    assert!(pair.motion_holds() && pair.is_eligible());
}

#[test]
fn a_linear_only_match_at_a_spinning_port_is_too_fast() {
    let mut app = docking_app();
    let (beam, visitor) = beam_and_visitor(&mut app);
    // MATCH's answer: the visitor holds the beam's centre velocity, zero
    // here, and does not turn.
    app.world_mut()
        .entity_mut(beam)
        .insert(AngularVelocity(beam_spin()));

    let pair = nearest(&mut app, visitor, beam);

    assert!(
        pair.relative_spin <= pair.envelope.maximum_relative_angular_speed,
        "the spin alone passes"
    );
    assert!(
        pair.relative_speed > pair.envelope.maximum_relative_speed,
        "the beam's port face sweeps past at {} u/s",
        pair.relative_speed
    );
    assert!(!pair.motion_holds());
    assert!(candidate(&mut app, visitor, beam).is_none());
}

#[test]
fn a_reserved_port_is_not_a_candidate() {
    let mut app = docking_app();
    let (first, first_port, second, _) = facing_pair(&mut app, NOMINAL_GAP);

    let held = app.world_mut().spawn(Name::new("other connection")).id();
    app.world_mut()
        .entity_mut(first_port)
        .insert(DockedPort(held));

    assert!(
        candidate(&mut app, first, second).is_none(),
        "a port already spoken for is not on offer"
    );
}

#[test]
fn the_nearer_pair_wins_and_equal_pairs_break_on_section_id() {
    let mut app = docking_app();
    let first = spawn_hull(&mut app, Vec3::ZERO, Quat::IDENTITY);
    let second = spawn_hull(
        &mut app,
        Vec3::NEG_Z * (1.0 + NOMINAL_GAP),
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    // Two ports a cell apart across the hull's X, both facing the same way:
    // same gap, same alignment, nothing to separate them but their ids.
    let port_b = spawn_port(&mut app, first, "port_b", Vec3::X, Quat::IDENTITY);
    let port_a = spawn_port(&mut app, first, "port_a", Vec3::NEG_X, Quat::IDENTITY);
    // The partner sits opposite `port_a`, so both of the first hull's ports
    // are the same distance from it.
    spawn_port(&mut app, second, "fore", Vec3::X, Quat::IDENTITY);
    settle(&mut app);

    let found = candidate(&mut app, first, second).expect("a tied pair still resolves");

    assert_ne!(
        found.first_section, port_b,
        "the lower section id wins a tie, so iteration order cannot decide it"
    );
    assert_eq!(found.first_section, port_a);
}

#[test]
fn one_command_builds_one_connection_and_one_joint() {
    let mut app = docking_app();
    let (first, first_port, second, second_port) = facing_pair(&mut app, NOMINAL_GAP);

    request_dock(&mut app, first, second);

    let live = connections(&mut app);
    assert_eq!(live.len(), 1, "one command, one connection");
    assert_eq!(joints(&mut app), 1, "one connection, one root joint");
    assert_eq!(live[0].first_ship, first);
    assert_eq!(live[0].second_ship, second);

    for port in [first_port, second_port] {
        assert!(
            app.world().get::<DockedPort>(port).is_some(),
            "both ports are reserved by the connection"
        );
    }
    for ship in [first, second] {
        assert!(
            app.world().get::<DockedShip>(ship).is_some(),
            "both hulls know they are held"
        );
    }

    // A second command finds nothing left to offer: both ports are spoken
    // for, and one connection per hull is the whole of this baseline.
    request_dock(&mut app, first, second);
    assert_eq!(connections(&mut app).len(), 1, "no second connection");
}

#[test]
fn a_dock_between_a_pitched_and_a_yawed_hull_holds_the_capture_pose() {
    let mut app = docking_app();
    // Belly up against a hull yawed 12 deg: two rotations that do not
    // commute, so a joint frame composed in the wrong order is off by 24 deg.
    let first = spawn_hull(
        &mut app,
        Vec3::ZERO,
        Quat::from_rotation_x(std::f32::consts::PI),
    );
    let second = spawn_hull(
        &mut app,
        Vec3::Z * (1.0 + NOMINAL_GAP),
        Quat::from_rotation_y(12.0_f32.to_radians()),
    );
    let first_port = spawn_port(&mut app, first, "fore", Vec3::ZERO, Quat::IDENTITY);
    let second_port = spawn_port(&mut app, second, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(&mut app);

    let (p1, r1, p2, r2, anchor) = app
        .world_mut()
        .run_system_once(move |ports: DockingPorts| {
            let (p1, r1) = ports.body_pose(first).expect("the first hull is a body");
            let (p2, r2) = ports.body_pose(second).expect("the second hull is a body");
            let face1 = ports.pose(first_port, first).expect("a posed port").face;
            let face2 = ports.pose(second_port, second).expect("a posed port").face;
            (p1, r1, p2, r2, face1.midpoint(face2))
        })
        .expect("the capture pose reads");

    // Advance the app once so the new joint is processed before inspection.
    app.world_mut().trigger(DockingConnectionRequest {
        entity: first,
        target: second,
    });
    app.update();

    let world = app.world_mut();
    let joint = world
        .query::<&FixedJoint>()
        .single(world)
        .expect("one joint");
    let (frame1, frame2) = (
        joint.local_frame1().expect("frame 1 is local"),
        joint.local_frame2().expect("frame 2 is local"),
    );
    let anchor1 = p1 + r1 * Vec3::from(frame1.translation);
    let anchor2 = p2 + r2 * Vec3::from(frame2.translation);
    assert!(
        anchor1.distance(anchor) < 1e-4 && anchor2.distance(anchor) < 1e-4,
        "both anchors sit on the capture midpoint {anchor}: {anchor1} {anchor2}"
    );
    let basis1 = r1 * frame1.rotation;
    let basis2 = r2 * frame2.rotation;
    let error = basis1.angle_between(basis2).to_degrees();
    // f32 `angle_between` resolves about 0.04 deg next to identity.
    assert!(
        error < 0.1,
        "the joint holds the relative rotation the hulls met at, not one \
         {error} deg off it"
    );
}

/// A manual Q/E roll turns the hull about its nose, which is the docking
/// axis of a bow port. A dock taken from that rolled pose, against a partner
/// yawed so the two rotations do not commute, pairs the two exact ports,
/// anchors the joint on the capture midpoint at the clocking the hulls met
/// at, and holds that clocking without spin on every following tick.
#[test]
fn a_dock_after_a_roll_about_the_nose_holds_the_rolled_capture_pose() {
    let mut app = docking_app();
    let roll = 45.0_f32.to_radians();
    let first = spawn_hull(&mut app, Vec3::ZERO, Quat::from_rotation_z(roll));
    let second = spawn_hull(
        &mut app,
        Vec3::NEG_Z * (1.0 + NOMINAL_GAP),
        Quat::from_rotation_y(std::f32::consts::PI + 8.0_f32.to_radians()),
    );
    let first_port = spawn_port(&mut app, first, "fore", Vec3::ZERO, Quat::IDENTITY);
    let second_port = spawn_port(&mut app, second, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(&mut app);

    let (p1, r1, p2, r2, anchor) = app
        .world_mut()
        .run_system_once(move |ports: DockingPorts| {
            let (p1, r1) = ports.body_pose(first).expect("the first hull is a body");
            let (p2, r2) = ports.body_pose(second).expect("the second hull is a body");
            let face1 = ports.pose(first_port, first).expect("a posed port").face;
            let face2 = ports.pose(second_port, second).expect("a posed port").face;
            (p1, r1, p2, r2, face1.midpoint(face2))
        })
        .expect("the capture pose reads");
    let rolled = r1.angle_between(Quat::from_rotation_z(roll)).to_degrees();
    assert!(
        rolled < 0.1,
        "the first hull meets the dock still rolled, {rolled} deg off the roll"
    );

    app.world_mut().trigger(DockingConnectionRequest {
        entity: first,
        target: second,
    });
    app.update();

    let live = connections(&mut app);
    assert_eq!(live.len(), 1, "one command, one connection");
    assert_eq!(
        (
            live[0].first_ship,
            live[0].first_section,
            live[0].second_ship,
            live[0].second_section,
        ),
        (first, first_port, second, second_port),
        "the connection pairs the two bow ports of the two hulls"
    );
    let connection = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<DockingConnection>>()
            .single(world)
            .expect("one connection entity")
    };
    for port in [first_port, second_port] {
        assert_eq!(
            app.world().get::<DockedPort>(port).map(|docked| docked.0),
            Some(connection),
            "both ports are reserved by that connection"
        );
    }

    let world = app.world_mut();
    let joint = world
        .query::<&FixedJoint>()
        .single(world)
        .expect("one joint");
    let (frame1, frame2) = (
        joint.local_frame1().expect("frame 1 is local"),
        joint.local_frame2().expect("frame 2 is local"),
    );
    let anchor1 = p1 + r1 * Vec3::from(frame1.translation);
    let anchor2 = p2 + r2 * Vec3::from(frame2.translation);
    assert!(
        anchor1.distance(anchor) < 1e-4 && anchor2.distance(anchor) < 1e-4,
        "both anchors sit on the capture midpoint {anchor}: {anchor1} {anchor2}"
    );
    let basis1 = r1 * frame1.rotation;
    let basis2 = r2 * frame2.rotation;
    let error = basis1.angle_between(basis2).to_degrees();
    // f32 `angle_between` resolves about 0.04 deg next to identity.
    assert!(
        error < 0.1,
        "the joint holds the rolled relative rotation the hulls met at, not \
         one {error} deg off it"
    );

    let met = r2.inverse() * r1;
    for tick in 0..60 {
        app.update();
        let r1 = app.world().get::<Rotation>(first).expect("a body").0;
        let r2 = app.world().get::<Rotation>(second).expect("a body").0;
        let slip = (r2.inverse() * r1).angle_between(met).to_degrees();
        assert!(
            slip < 0.1,
            "tick {tick}: the docked pair keeps the clocking it met at, not \
             {slip} deg off it"
        );
        for ship in [first, second] {
            let spin = app
                .world()
                .get::<AngularVelocity>(ship)
                .expect("a docked hull is a body")
                .0
                .length();
            assert!(
                spin < 0.1,
                "tick {tick}: the dock holds {ship} still, not at {spin} rad/s"
            );
        }
    }
    assert_eq!(joints(&mut app), 1, "the joint holds");
    assert_eq!(connections(&mut app).len(), 1, "the dock holds");
}

/// A Load can hand a dock back with its saved basis on the other quaternion
/// sign cover than the thawed hulls: the basis was taken against the body
/// quaternions the dock saw, and avian rebuilds a thawed `Rotation` from the
/// global transform matrix. The rotation is the same, so the restored dock
/// still holds both hulls still.
#[test]
fn a_restored_dock_whose_saved_basis_is_on_the_other_sign_cover_holds_still() {
    let mut app = docking_app();
    let (player, player_port, station, station_port) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, Allegiance::Neutral));
    settle(&mut app);

    let (p1, r1, p2, r2, anchor) = app
        .world_mut()
        .run_system_once(move |ports: DockingPorts| {
            let (p1, r1) = ports.body_pose(player).expect("the player is a body");
            let (p2, r2) = ports.body_pose(station).expect("the station is a body");
            let face1 = ports.pose(player_port, player).expect("a posed port").face;
            let face2 = ports
                .pose(station_port, station)
                .expect("a posed port")
                .face;
            (p1, r1, p2, r2, face1.midpoint(face2))
        })
        .expect("the capture pose reads");
    // The relative rotation the hulls stand at, negated: zero geometric
    // error, but `(r1 * basis1) * (r2 * basis2)^-1` comes out as -IDENTITY.
    let frames = [
        JointFrame {
            anchor: JointAnchor::Local(r1.inverse() * (anchor - p1)),
            basis: JointBasis::Local(Quat::IDENTITY),
        },
        JointFrame {
            anchor: JointAnchor::Local(r2.inverse() * (anchor - p2)),
            basis: JointBasis::Local(-(r2.inverse() * r1)),
        },
    ];
    // The drift a station helm leaves on a docked pair. A joint that corrects
    // the wrong way multiplies it every step.
    app.world_mut()
        .entity_mut(player)
        .insert(AngularVelocity(Vec3::new(0.0, 0.01, 0.0)));
    let record = DockingConnection {
        first_ship: player,
        first_section: player_port,
        second_ship: station,
        second_section: station_port,
        helm: DockedHelmType::Station(station),
        measurement_fault: false,
    };
    restore_docking_connection(app.world_mut(), record, frames);

    for tick in 0..60 {
        app.update();
        for ship in [player, station] {
            let spin = app
                .world()
                .get::<AngularVelocity>(ship)
                .expect("a docked hull is a body")
                .0
                .length();
            assert!(
                spin < 0.1,
                "tick {tick}: the restored dock holds {ship} still, not at {spin} rad/s"
            );
        }
    }
    assert_eq!(joints(&mut app), 1, "the restored joint holds");
    assert_eq!(connections(&mut app).len(), 1, "the restored dock holds");
    for port in [player_port, station_port] {
        assert!(
            app.world().get::<DockedPort>(port).is_some(),
            "both ports stay reserved"
        );
    }
}

#[test]
fn both_sleeves_reach_out_once_the_joint_holds() {
    let mut app = docking_app();
    let (first, first_port, second, second_port) = facing_pair(&mut app, NOMINAL_GAP);

    assert_eq!(state(&app, first_port), DockingSectionState::Retracted);

    request_dock(&mut app, first, second);

    // No authored track on this fixture, so each sleeve arrives the frame it
    // is told to leave: the state machine is what is under test, not a clock.
    for port in [first_port, second_port] {
        assert_eq!(
            state(&app, port),
            DockingSectionState::Extended,
            "a captured port reaches across"
        );
    }
}

#[test]
fn docking_never_zeroes_the_drift_the_two_hulls_share() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);

    let drift = Vec3::new(0.0, MetersPerSecond(30.0).to_engine(), 0.0);
    for ship in [first, second] {
        app.world_mut()
            .entity_mut(ship)
            .insert(LinearVelocity(drift));
    }
    settle(&mut app);

    request_dock(&mut app, first, second);

    let carried = app
        .world()
        .get::<LinearVelocity>(first)
        .expect("the hull keeps its velocity")
        .0;
    assert!(
        carried.y > drift.y * 0.5,
        "the pair keeps sailing: the joint constrains the two hulls to each \
         other, it does not stop them: {carried:?}"
    );
}

#[test]
fn dock_pressed_again_by_either_hull_takes_the_joint_away_and_stows_both_sleeves() {
    let mut app = docking_app();
    let (first, first_port, second, second_port) = facing_pair(&mut app, NOMINAL_GAP);
    request_dock(&mut app, first, second);
    assert_eq!(connections(&mut app).len(), 1);

    // The SECOND hull asks to be free. Either endpoint may leave; nothing
    // here makes the ship that issued the command the one in charge.
    app.world_mut()
        .trigger(DockingReleaseRequest { entity: second });
    app.update();

    assert!(connections(&mut app).is_empty(), "the connection is gone");
    assert_eq!(joints(&mut app), 0, "and the joint with it");
    for port in [first_port, second_port] {
        assert!(
            app.world().get::<DockedPort>(port).is_none(),
            "both ports are free again"
        );
        assert_eq!(
            state(&app, port),
            DockingSectionState::Retracted,
            "both sleeves come home"
        );
    }
    for ship in [first, second] {
        assert!(
            app.world().get::<DockedShip>(ship).is_none(),
            "neither hull is held any more"
        );
    }
}

/// Every live undock separation in the world.
fn separations(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut q = world.query::<&UndockSeparation>();
    q.iter(world).count()
}

/// Put `ship` at `at`, as a teleport does.
fn place(app: &mut App, ship: Entity, at: Vec3) {
    let mut ship = app.world_mut().entity_mut(ship);
    ship.insert(Position(at));
    ship.get_mut::<Transform>()
        .expect("a hull has a transform")
        .translation = at;
}

/// The shared drift of the undock fixture, engine units per second: enough
/// to move a body's box past avian's broad-phase margin within a few steps.
const DRIFT: f32 = 0.5;

#[test]
fn an_undocked_pair_stays_collision_free_until_its_hulls_separate() {
    let mut app = docking_app();
    let (first, _, second, _) = facing_pair(&mut app, 0.0);
    request_dock(&mut app, first, second);
    assert_eq!(connections(&mut app).len(), 1, "the touching pair docks");
    // A greeble on the second hull that reaches past its port face into the
    // first hull, as a skin plate does on a real hull.
    app.world_mut().spawn((
        ChildOf(second),
        Name::new("greeble"),
        Transform::from_xyz(0.0, 0.0, -0.55),
        Collider::cuboid(0.2, 0.2, 0.2),
        ColliderDensity(1.0),
    ));
    settle(&mut app);
    // The pair drifts together, as a docked pair in flight does: a body at
    // rest keeps its broad-phase box, so avian would never pair the greeble
    // with the first hull, fix or no fix.
    for ship in [first, second] {
        app.world_mut()
            .entity_mut(ship)
            .insert(LinearVelocity(Vec3::X * DRIFT));
    }

    app.world_mut()
        .trigger(DockingReleaseRequest { entity: second });
    for _ in 0..30 {
        app.update();
    }
    assert!(connections(&mut app).is_empty(), "the dock is gone");
    assert_eq!(separations(&mut app), 1, "the overlapping pair stays apart");
    assert!(
        !island_linked_contact(&app, first, second),
        "the greeble holds no contact with the first hull"
    );
    let velocity =
        |app: &App, ship: Entity| app.world().get::<LinearVelocity>(ship).expect("a body").0;
    let shove = (velocity(&app, second) - velocity(&app, first)).length();
    assert!(
        shove < 1.0e-4,
        "the undock shoves the hulls apart at {shove}"
    );

    let at = |app: &App| app.world().get::<Position>(first).expect("a body").0;
    let clear = at(&app) + Vec3::NEG_Z * 4.0;
    place(&mut app, second, clear);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(
        separations(&mut app),
        0,
        "the separated pair is filtered no more"
    );

    let overlap = at(&app) + Vec3::NEG_Z;
    place(&mut app, second, overlap);
    for _ in 0..10 {
        app.update();
    }
    assert!(
        island_linked_contact(&app, first, second),
        "the greeble collides with the first hull again"
    );
}

#[test]
fn an_undock_separation_ends_with_its_hulls() {
    let mut app = docking_app();
    let (first, _, second, _) = facing_pair(&mut app, 0.0);
    request_dock(&mut app, first, second);
    settle(&mut app);
    app.world_mut()
        .trigger(DockingReleaseRequest { entity: second });
    app.update();
    assert_eq!(separations(&mut app), 1, "the touching pair stays apart");

    // A world teardown: both hulls leave in one pass, and the next world's
    // first body joins an island before the docking pass runs. avian gives a
    // new body its `BodyIslandNode` on its next step; it is inserted here so
    // it is there first. The separation joint must then end without a panic
    // in `PhysicsIslands::remove_joint`.
    for ship in [first, second] {
        app.world_mut().despawn(ship);
    }
    let next = spawn_hull(&mut app, Vec3::X * 20.0, Quat::IDENTITY);
    app.world_mut()
        .entity_mut(next)
        .insert(avian3d::dynamics::solver::islands::BodyIslandNode::default());
    settle(&mut app);

    assert_eq!(
        separations(&mut app),
        0,
        "the separation leaves with its hulls"
    );
}

#[test]
fn a_release_request_from_a_hull_that_is_not_docked_does_nothing() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    request_dock(&mut app, first, second);

    let bystander = spawn_hull(&mut app, Vec3::X * 20.0, Quat::IDENTITY);
    app.world_mut()
        .trigger(DockingReleaseRequest { entity: bystander });
    app.update();

    assert_eq!(
        connections(&mut app).len(),
        1,
        "only the hulls a connection names can let it go"
    );
}

#[test]
fn a_dock_holds_through_burn_and_helm_because_the_verb_is_what_ends_it() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    request_dock(&mut app, first, second);

    // Everything the first cut read as "intent": a throttle held down, and a
    // helm swung a quarter turn - which is what a hand on the mouse writes
    // every frame it moves.
    app.world_mut()
        .entity_mut(second)
        .insert(FlightIntent { burn: 1.0 });
    for _ in 0..10 {
        app.update();
    }

    assert_eq!(
        connections(&mut app).len(),
        1,
        "a dock ends on the verb, not on a control that moved"
    );
}

#[test]
fn a_docked_helm_is_re_parked_on_the_attitude_the_hull_actually_has() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    let computers = [first, second].map(|ship| {
        app.world_mut()
            .spawn((
                ChildOf(ship),
                Name::new("computer"),
                Transform::default(),
                ControllerSectionMarker,
                ControllerSectionRotationInput(Quat::IDENTITY),
            ))
            .id()
    });
    request_dock(&mut app, first, second);

    // The same order on both computers. The suppressed hull must drop it for
    // its live attitude; the driver's computer must keep it as its command.
    let stale = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    for computer in computers {
        **app
            .world_mut()
            .get_mut::<ControllerSectionRotationInput>(computer)
            .expect("the computer holds a command") = stale;
    }
    app.update();

    // Neutral: the player's hull is suppressed and the partner drives.
    let live = app
        .world()
        .get::<Rotation>(first)
        .expect("a docked hull still has an attitude")
        .0;
    let parked = app
        .world()
        .get::<ControllerSectionRotationInput>(computers[0])
        .expect("the computer holds a command")
        .0;
    assert!(
        parked.angle_between(live) < 1e-3,
        "the suppressed helm follows the hull: {parked:?} against {live:?}"
    );
    assert!(
        app.world()
            .get::<DockedShip>(first)
            .expect("the hull is held")
            .helm
            .angle_between(live)
            < 1e-3,
        "and the hull records the same attitude"
    );
    let driven = app
        .world()
        .get::<ControllerSectionRotationInput>(computers[1])
        .expect("the computer holds a command")
        .0;
    assert!(
        driven.angle_between(stale) < 1e-3,
        "the driver's command is its own, never parked: {driven:?}"
    );
}

#[test]
fn a_dock_starts_neutral_and_the_helm_toggle_never_touches_the_joint() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    request_dock(&mut app, first, second);

    let drives = |app: &App, ship: Entity| {
        app.world()
            .get::<DockedShip>(ship)
            .expect("the hull is docked")
            .drives
    };
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Neutral);
    assert!(
        drives(&app, second) && !drives(&app, first),
        "neutral: the partner drives the pair, the player does not"
    );

    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Held(first));
    assert!(drives(&app, first) && !drives(&app, second));
    assert_eq!(joints(&mut app), 1, "taking the helm keeps the joint");

    // Only the player may hold a helm: the partner cannot take it back.
    app.world_mut()
        .trigger(DockingHelmRequest { entity: second });
    app.update();
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Held(first));

    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Neutral);
    assert!(drives(&app, second) && !drives(&app, first));
    assert_eq!(joints(&mut app), 1, "handing the helm back keeps the joint");
    assert_eq!(connections(&mut app).len(), 1);
}

#[test]
fn only_the_driver_actuates_a_docked_pair() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    let engines = [first, second].map(|ship| {
        app.world_mut()
            .spawn((
                ChildOf(ship),
                ThrusterSectionMarker,
                ThrusterSectionInput(0.0),
            ))
            .id()
    });
    // Each hull's attitude loop asks for the opposite turn: the pair turns
    // the way the driver's loop asks, and the other loop is not applied.
    for (ship, torque) in [(first, Vec3::NEG_Y * 50.0), (second, Vec3::Y * 0.5)] {
        app.world_mut().spawn((
            ChildOf(ship),
            PDControllerOutput(torque),
            PDControllerTarget(ship),
        ));
    }
    request_dock(&mut app, first, second);

    for engine in engines {
        **app
            .world_mut()
            .get_mut::<ThrusterSectionInput>(engine)
            .expect("the engine has a throttle") = 1.0;
    }
    for _ in 0..10 {
        app.update();
    }

    let throttle =
        |app: &App, engine: Entity| **app.world().get::<ThrusterSectionInput>(engine).unwrap();
    assert_eq!(
        throttle(&app, engines[0]),
        0.0,
        "the suppressed player's throttle is cut"
    );
    assert_eq!(
        throttle(&app, engines[1]),
        1.0,
        "the driving partner's is not"
    );
    for ship in [first, second] {
        let spin = app.world().get::<AngularVelocity>(ship).unwrap().0;
        assert!(
            spin.y > 0.0,
            "both hulls turn the way the DRIVER asks: {ship:?} {spin:?}"
        );
    }

    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    for engine in engines {
        **app
            .world_mut()
            .get_mut::<ThrusterSectionInput>(engine)
            .expect("the engine has a throttle") = 1.0;
    }
    app.update();
    assert_eq!(throttle(&app, engines[0]), 1.0, "the holder drives");
    assert_eq!(throttle(&app, engines[1]), 0.0, "and the partner is cut");
}

#[test]
fn an_engaged_maneuver_no_longer_releases_the_dock() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    request_dock(&mut app, first, second);

    // A docked partner flies the pair; its maneuver is how it does it.
    app.world_mut()
        .entity_mut(second)
        .insert(Autopilot::engage(AutopilotAction::Stop));
    for _ in 0..10 {
        app.update();
    }

    assert_eq!(connections(&mut app).len(), 1, "the dock holds");
    assert_eq!(joints(&mut app), 1, "and the joint with it");
    assert!(
        app.world().get::<Autopilot>(second).is_some(),
        "and nothing took the maneuver away"
    );
}

#[test]
fn a_suppressed_partner_keeps_its_order_and_autopilot_until_released() {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((DockingSectionPlugin { render: false }, NovaFlightPlugin));
    app.finish();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    app.world_mut().spawn((
        ChildOf(second),
        ControllerSectionMarker,
        ControllerSectionRotationInput::default(),
        PDController {
            frequency: 4.0,
            damping_ratio: 4.0,
            max_angular_acceleration: 100.0,
            sustained_angular_speed: f32::INFINITY,
        },
        Transform::default(),
    ));
    let engine = app
        .world_mut()
        .spawn((
            ChildOf(second),
            ThrusterSectionMarker,
            ThrusterSectionMagnitude(1.0),
            ThrusterSectionInput(0.0),
            Transform::default(),
        ))
        .id();
    app.world_mut().entity_mut(second).insert((
        ShipHelmOrder::new(
            "job".to_string(),
            ShipOrderDirective::Move {
                position: Vec3::new(0.0, 0.0, -1000.0),
                arrival_standoff: None,
            },
        ),
        ShipOrderHelmAuthority,
        ShipOrderReports::default(),
    ));
    request_dock(&mut app, first, second);
    let engaged = app
        .world()
        .get::<Autopilot>(second)
        .map(|autopilot| autopilot.action)
        .expect("in neutral the partner's order flies the pair");

    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    for _ in 0..30 {
        app.update();
    }

    assert_eq!(
        app.world()
            .get::<Autopilot>(second)
            .map(|autopilot| autopilot.action),
        Some(engaged),
        "the held partner's maneuver is frozen, not removed"
    );
    assert!(app.world().get::<ShipOrderEngaged>(second).is_some());
    assert!(
        app.world()
            .get::<ShipOrderReports>(second)
            .unwrap()
            .0
            .is_empty(),
        "a paused order neither completes nor fails"
    );
    assert_eq!(
        **app.world().get::<ThrusterSectionInput>(engine).unwrap(),
        0.0
    );

    app.world_mut()
        .trigger(DockingReleaseRequest { entity: first });
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(
        app.world()
            .get::<Autopilot>(second)
            .map(|autopilot| autopilot.action),
        Some(engaged),
        "released, the partner flies its order on"
    );
    assert!(app
        .world()
        .get::<ShipOrderReports>(second)
        .unwrap()
        .0
        .is_empty());
}

/// A player's own GOTO is frozen exactly like a partner's order while the
/// player's root is docked without driving the pair: the autopilot stays
/// engaged but the root's own engine burns nothing until the undock, then the
/// same trip flies.
#[test]
fn a_player_goto_waits_while_docked_and_flies_after_the_undock() {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((DockingSectionPlugin { render: false }, NovaFlightPlugin));
    app.finish();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    for ship in [first, second] {
        app.world_mut().spawn((
            ChildOf(ship),
            ControllerSectionMarker,
            ControllerSectionRotationInput::default(),
            PDController {
                frequency: 4.0,
                damping_ratio: 4.0,
                max_angular_acceleration: 100.0,
                sustained_angular_speed: f32::INFINITY,
            },
            Transform::default(),
        ));
    }
    let engine = app
        .world_mut()
        .spawn((
            ChildOf(first),
            ThrusterSectionMarker,
            ThrusterSectionMagnitude(1.0),
            ThrusterSectionInput(0.0),
            Transform::default(),
        ))
        .id();
    let target = app
        .world_mut()
        .spawn(Transform::from_translation(Vec3::new(0.0, 0.0, -100_000.0)))
        .id();

    request_dock(&mut app, first, second);
    // Two plain ships dock Neutral, and the fallback driver is whichever root
    // is NOT the player - this picks the "player does not drive" case without
    // a DockingHelmRequest the other way.
    assert!(
        !app.world().get::<DockedShip>(first).unwrap().drives,
        "precondition: the player's root does not drive the pair"
    );

    app.world_mut()
        .entity_mut(first)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));
    let throttle =
        |app: &App, engine: Entity| **app.world().get::<ThrusterSectionInput>(engine).unwrap();

    for _ in 0..30 {
        app.update();
    }
    assert_eq!(
        app.world()
            .get::<Autopilot>(first)
            .map(|autopilot| autopilot.action),
        Some(AutopilotAction::Goto { target }),
        "the GOTO is frozen, not dropped, while docked without the helm"
    );
    assert_eq!(
        throttle(&app, engine),
        0.0,
        "a root that does not drive the pair burns nothing"
    );

    app.world_mut()
        .trigger(DockingReleaseRequest { entity: first });
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(
        app.world()
            .get::<Autopilot>(first)
            .map(|autopilot| autopilot.action),
        Some(AutopilotAction::Goto { target }),
        "undocked, the same GOTO is still the order"
    );
    assert!(throttle(&app, engine) > 0.0, "and now it flies the trip");
}

#[test]
fn release_and_port_destruction_clear_the_helm_and_the_assembly() {
    let mut app = docking_app();
    let (first, first_port, second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    request_dock(&mut app, first, second);
    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    for ship in [first, second] {
        assert!(app.world().get::<DockedAssembly>(ship).is_some());
    }

    app.world_mut()
        .trigger(DockingReleaseRequest { entity: first });
    app.update();
    for ship in [first, second] {
        assert!(app.world().get::<DockedShip>(ship).is_none());
        assert!(
            app.world().get::<DockedAssembly>(ship).is_none(),
            "a released hull flies on its own numbers"
        );
    }

    request_dock(&mut app, first, second);
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Neutral,
        "a re-dock starts neutral, whoever held the last one"
    );

    app.world_mut().entity_mut(first_port).despawn();
    app.update();
    assert!(connections(&mut app).is_empty());
    for ship in [first, second] {
        assert!(app.world().get::<DockedShip>(ship).is_none());
        assert!(app.world().get::<DockedAssembly>(ship).is_none());
    }
}

#[test]
fn a_held_helm_without_a_computer_applies_no_attitude_wrench() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    let engine = app
        .world_mut()
        .spawn((
            ChildOf(first),
            ThrusterSectionMarker,
            ThrusterSectionInput(0.0),
        ))
        .id();
    request_dock(&mut app, first, second);
    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();

    // Only the held partner has an attitude loop, and it is asking hard.
    app.world_mut().spawn((
        ChildOf(second),
        PDControllerOutput(Vec3::Y * 50.0),
        PDControllerTarget(second),
    ));
    **app
        .world_mut()
        .get_mut::<ThrusterSectionInput>(engine)
        .unwrap() = 1.0;
    for _ in 0..10 {
        app.update();
    }

    for ship in [first, second] {
        let spin = app.world().get::<AngularVelocity>(ship).unwrap().0;
        assert!(
            spin.length() < 1e-3,
            "no computer on the holder, no turn: {ship:?} {spin:?}"
        );
    }
    assert_eq!(
        **app.world().get::<ThrusterSectionInput>(engine).unwrap(),
        1.0,
        "the holder still has its drive"
    );
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Held(first));
}

#[test]
fn a_lost_player_marker_returns_the_helm_to_neutral() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    request_dock(&mut app, first, second);
    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Held(first));

    app.world_mut()
        .entity_mut(first)
        .remove::<PlayerSpaceshipMarker>();
    app.update();

    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Neutral);
    let drives = |ship: Entity| app.world().get::<DockedShip>(ship).unwrap().drives;
    assert!(
        drives(second) && !drives(first),
        "with no player aboard, the second ship drives"
    );
    assert_eq!(joints(&mut app), 1);
}

/// The fault the HUD's speed chip shows in the danger tone: set by the
/// refusal that suppresses both roots, cleared by the first pass that
/// measures the pair.
#[test]
fn an_unmeasurable_assembly_faults_both_roots_until_it_measures() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    let engines = [first, second].map(|ship| {
        app.world_mut()
            .spawn((
                ChildOf(ship),
                ThrusterSectionMarker,
                ThrusterSectionInput(0.0),
            ))
            .id()
    });
    request_dock(&mut app, first, second);
    assert!(app.world().get::<DockedShip>(second).unwrap().drives);

    // A hull with no measured reach cannot be planned for.
    app.world_mut().entity_mut(second).remove::<HullRadius>();
    for engine in engines {
        **app
            .world_mut()
            .get_mut::<ThrusterSectionInput>(engine)
            .unwrap() = 1.0;
    }
    app.update();

    for (ship, engine) in [first, second].into_iter().zip(engines) {
        assert!(!app.world().get::<DockedShip>(ship).unwrap().drives);
        assert!(app.world().get::<DockedAssembly>(ship).is_none());
        assert_eq!(
            **app.world().get::<ThrusterSectionInput>(engine).unwrap(),
            0.0
        );
    }
    let [connection] = connections(&mut app)[..] else {
        panic!("the dock is not let go");
    };
    assert!(connection.measurement_fault);

    app.world_mut().entity_mut(second).insert(HullRadius(0.87));
    app.update();

    let [connection] = connections(&mut app)[..] else {
        panic!("the dock is still held");
    };
    assert!(!connection.measurement_fault, "a measured pair clears it");
    assert!(app.world().get::<DockedShip>(second).unwrap().drives);
    assert!(!app.world().get::<DockedShip>(first).unwrap().drives);
}

#[test]
fn a_faulted_neutral_pair_refuses_the_helm_until_it_measures() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    request_dock(&mut app, first, second);
    app.world_mut().entity_mut(second).remove::<HullRadius>();
    app.update();
    assert!(connections(&mut app)[0].measurement_fault);

    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    let [connection] = connections(&mut app)[..] else {
        panic!("a refused helm keeps the dock");
    };
    assert_eq!(connection.helm, DockedHelmType::Neutral, "H is refused");
    assert!(!app.world().get::<DockedShip>(first).unwrap().drives);

    app.world_mut().entity_mut(second).insert(HullRadius(0.87));
    app.update();
    assert!(!connections(&mut app)[0].measurement_fault);
    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Held(first),
        "a measured pair gives the helm back"
    );
    assert!(app.world().get::<DockedShip>(first).unwrap().drives);
}

#[test]
fn a_helm_held_through_a_fault_can_be_released_but_not_retaken() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    request_dock(&mut app, first, second);
    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Held(first));

    app.world_mut().entity_mut(second).remove::<HullRadius>();
    app.update();
    assert!(connections(&mut app)[0].measurement_fault);

    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Neutral,
        "a faulted helm is still handed back"
    );

    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    let [connection] = connections(&mut app)[..] else {
        panic!("the dock is still held");
    };
    assert_eq!(connection.helm, DockedHelmType::Neutral, "and not retaken");
    assert!(connection.measurement_fault);
}

#[test]
fn a_re_dock_after_a_fault_starts_clear() {
    let mut app = docking_app();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    request_dock(&mut app, first, second);
    app.world_mut().entity_mut(second).remove::<HullRadius>();
    app.update();
    assert!(connections(&mut app)[0].measurement_fault);

    app.world_mut()
        .trigger(DockingReleaseRequest { entity: first });
    app.update();
    assert!(connections(&mut app).is_empty());

    // Checked before any tick: a measured pass would clear a fault anyway.
    app.world_mut().trigger(DockingConnectionRequest {
        entity: first,
        target: second,
    });
    app.world_mut().flush();
    let [connection] = connections(&mut app)[..] else {
        panic!("the pair docks again");
    };
    assert!(
        !connection.measurement_fault,
        "a new dock keeps no old fault"
    );
}

#[test]
fn docked_rcs_translates_the_pair_without_turning_it() {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((DockingSectionPlugin { render: false }, NovaFlightPlugin));
    app.finish();
    let (first, .., second, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(first)
        .insert(PlayerSpaceshipMarker);
    request_dock(&mut app, first, second);
    app.world_mut()
        .trigger(DockingHelmRequest { entity: first });
    app.update();
    let start = [first, second].map(|ship| app.world().get::<Position>(ship).unwrap().0);

    // A sideways trim across the docking axis: pushed on the driver alone,
    // the joint would drag the partner and turn the pair.
    app.world_mut().get_mut::<RcsIntent>(first).unwrap().0 = Vec3::X;
    for _ in 0..20 {
        app.update();
    }

    let velocity = [first, second].map(|ship| app.world().get::<LinearVelocity>(ship).unwrap().0);
    assert!(velocity[0].x > 0.0, "the pair moves: {velocity:?}");
    assert!(
        velocity[0].abs_diff_eq(velocity[1], 1e-3 * velocity[0].length()),
        "both hulls move together: {velocity:?}"
    );
    for ship in [first, second] {
        let spin = app.world().get::<AngularVelocity>(ship).unwrap().0;
        assert!(spin.length() < 1e-3, "and neither turns: {ship:?} {spin:?}");
    }
    let end = [first, second].map(|ship| app.world().get::<Position>(ship).unwrap().0);
    assert!(
        ((end[0] - end[1]) - (start[0] - start[1])).length() < 1e-3,
        "the joint does not stretch"
    );
}

/// Which clamp events fired, as `(port, partner)` in order.
#[derive(Resource, Default)]
struct DockEvents {
    clamped: Vec<(Entity, Entity)>,
    released: Vec<(Entity, Entity)>,
}

fn record_dock_events(app: &mut App) {
    app.init_resource::<DockEvents>();
    app.add_observer(|ev: On<DockClamped>, mut log: ResMut<DockEvents>| {
        log.clamped.push((ev.entity, ev.partner));
    });
    app.add_observer(|ev: On<DockReleased>, mut log: ResMut<DockEvents>| {
        log.released.push((ev.entity, ev.partner));
    });
}

#[test]
fn one_capture_reports_one_clamp_and_one_request_reports_one_release() {
    let mut app = docking_app();
    record_dock_events(&mut app);
    let (first, first_port, second, second_port) = facing_pair(&mut app, NOMINAL_GAP);

    request_dock(&mut app, first, second);
    // Refused: both ports are spoken for, so nothing new clamps.
    request_dock(&mut app, first, second);
    assert_eq!(
        app.world().resource::<DockEvents>().clamped,
        vec![(first_port, second)],
        "one capture, one clamp, on the port of the hull that pressed DOCK"
    );

    app.world_mut()
        .trigger(DockingReleaseRequest { entity: second });
    app.update();
    // Not docked any more: a second request has nothing to let go of.
    app.world_mut()
        .trigger(DockingReleaseRequest { entity: second });
    app.update();
    let events = app.world().resource::<DockEvents>();
    assert_eq!(
        events.released,
        vec![(second_port, first)],
        "one request, one release, on the port of the hull that asked"
    );
    assert_eq!(events.clamped.len(), 1, "a release never clamps");
}

#[test]
fn a_restored_dock_and_a_damage_release_report_nothing() {
    let mut app = docking_app();
    record_dock_events(&mut app);
    let (first, first_port, second, second_port) = facing_pair(&mut app, NOMINAL_GAP);

    let (p1, r1, p2, r2, anchor) = app
        .world_mut()
        .run_system_once(move |ports: DockingPorts| {
            let (p1, r1) = ports.body_pose(first).expect("the first hull is a body");
            let (p2, r2) = ports.body_pose(second).expect("the second hull is a body");
            let face1 = ports.pose(first_port, first).expect("a posed port").face;
            let face2 = ports.pose(second_port, second).expect("a posed port").face;
            (p1, r1, p2, r2, face1.midpoint(face2))
        })
        .expect("the capture pose reads");
    let frames = [
        JointFrame {
            anchor: JointAnchor::Local(r1.inverse() * (anchor - p1)),
            basis: JointBasis::Local(Quat::IDENTITY),
        },
        JointFrame {
            anchor: JointAnchor::Local(r2.inverse() * (anchor - p2)),
            basis: JointBasis::Local(r2.inverse() * r1),
        },
    ];
    let record = DockingConnection {
        first_ship: first,
        first_section: first_port,
        second_ship: second,
        second_section: second_port,
        helm: DockedHelmType::Neutral,
        measurement_fault: false,
    };
    restore_docking_connection(app.world_mut(), record, frames);
    app.update();
    assert_eq!(connections(&mut app).len(), 1, "the restored dock holds");

    // The port is shot off: the dock goes with it, and says nothing.
    app.world_mut().entity_mut(first_port).despawn();
    app.update();
    assert!(connections(&mut app).is_empty(), "the connection is gone");

    let events = app.world().resource::<DockEvents>();
    assert!(events.clamped.is_empty(), "a Load is not a capture");
    assert!(events.released.is_empty(), "damage is not a request");
}

#[test]
fn a_destroyed_port_frees_its_partner() {
    let mut app = docking_app();
    let (first, first_port, second, second_port) = facing_pair(&mut app, NOMINAL_GAP);
    request_dock(&mut app, first, second);

    app.world_mut().entity_mut(first_port).despawn();
    app.update();

    assert!(connections(&mut app).is_empty(), "the connection is gone");
    assert_eq!(joints(&mut app), 0, "and the joint with it");
    assert!(
        app.world().get::<DockedPort>(second_port).is_none(),
        "the surviving port is free"
    );
    assert_eq!(
        state(&app, second_port),
        DockingSectionState::Retracted,
        "and its sleeve comes home"
    );
}

#[test]
fn a_destroyed_hull_releases_the_ship_that_outlived_it() {
    let mut app = docking_app();
    let (first, .., second, second_port) = facing_pair(&mut app, NOMINAL_GAP);
    request_dock(&mut app, first, second);

    app.world_mut().entity_mut(first).despawn();
    app.world_mut()
        .run_system_once(release_broken_docking_connections)
        .expect("the liveness pass runs");
    app.update();

    assert!(connections(&mut app).is_empty());
    assert!(
        app.world().get::<DockedShip>(second).is_none(),
        "the surviving hull flies free"
    );
    assert!(app.world().get::<DockedPort>(second_port).is_none());
}

#[test]
fn a_pair_grades_against_the_stricter_of_its_two_ports() {
    let generous = DockingSectionConfig {
        capture_distance: Meters(20.0),
        capture_angle: 40.0,
        maximum_relative_speed: MetersPerSecond(9.0),
        maximum_relative_angular_speed: 9.0,
        ..DockingSectionConfig::default()
    };
    let delicate = DockingSectionConfig {
        capture_distance: Meters(4.0),
        capture_angle: 5.0,
        maximum_relative_speed: MetersPerSecond(1.0),
        maximum_relative_angular_speed: 1.0,
        ..DockingSectionConfig::default()
    };

    let strictest = generous.envelope().strictest(delicate.envelope());

    assert_eq!(strictest.capture_distance, Meters(4.0).to_engine());
    assert_eq!(strictest.capture_angle, 5.0_f32.to_radians());
    assert_eq!(
        strictest.maximum_relative_speed,
        MetersPerSecond(1.0).to_engine()
    );
    assert_eq!(
        strictest.maximum_relative_angular_speed,
        1.0_f32.to_radians()
    );
}

/// The station branch of admission, pure: a living Enemy station refuses, a
/// living station on any other side admits, a derelict admits whatever its
/// side, and a station already holding its one connection refuses the next
/// hull before its side is read.
#[test]
fn a_station_admits_by_its_side_unless_it_is_dead_or_occupied() {
    assert_eq!(
        station_admission(Some(Allegiance::Enemy), false, false, false, false),
        Err(DockRefusalType::EnemyStation)
    );
    for side in [Some(Allegiance::Neutral), Some(Allegiance::Player), None] {
        assert_eq!(
            station_admission(side, false, false, false, false),
            Ok(()),
            "a living {side:?} station admits"
        );
    }
    assert_eq!(
        station_admission(Some(Allegiance::Enemy), true, false, false, true),
        Ok(()),
        "a derelict Enemy station is a hull to loot"
    );
    assert_eq!(
        station_admission(Some(Allegiance::Neutral), false, true, false, false),
        Err(DockRefusalType::StationOccupied)
    );
    assert_eq!(
        station_admission(Some(Allegiance::Enemy), true, true, false, false),
        Err(DockRefusalType::StationOccupied),
        "a derelict with every port held is full"
    );
}

/// A living station refuses a ship hostile to it; one the player owns
/// refuses nobody, on the Enemy side or hostile to the ship, but is still
/// full once every port is held.
#[test]
fn an_owned_station_refuses_nobody_and_a_hostile_one_refuses_the_ship() {
    assert_eq!(
        station_admission(Some(Allegiance::Player), false, false, false, true),
        Err(DockRefusalType::HostileStation),
        "a living Player station refuses an Enemy-flagged ship"
    );
    for (side, hostile) in [
        (Some(Allegiance::Player), true),
        (Some(Allegiance::Enemy), false),
        (Some(Allegiance::Neutral), true),
    ] {
        assert_eq!(
            station_admission(side, false, false, true, hostile),
            Ok(()),
            "an owned {side:?} station admits a ship hostile {hostile}"
        );
    }
    assert_eq!(
        station_admission(Some(Allegiance::Player), false, true, true, false),
        Err(DockRefusalType::StationOccupied),
        "an owned station with every port held is full"
    );
}

/// The helm a capture opens with, pure: a living station holds its pair, a
/// dead hull (station or ship) hands it to the docked player, and two living
/// ships start neutral.
#[test]
fn a_living_station_holds_the_helm_and_a_dead_hull_hands_it_to_the_player() {
    let station = Entity::from_raw_u32(7).unwrap();
    let player = Entity::from_raw_u32(8).unwrap();
    assert_eq!(
        helm_on_capture(DockPartnerType::LivingStation, station, Some(player)),
        DockedHelmType::Station(station)
    );
    assert_eq!(
        helm_on_capture(DockPartnerType::Dead, station, Some(player)),
        DockedHelmType::Held(player)
    );
    assert_eq!(
        helm_on_capture(DockPartnerType::Dead, Entity::PLACEHOLDER, Some(player)),
        DockedHelmType::Held(player),
        "a dead ship pair names no station and still hands the player the helm"
    );
    assert_eq!(
        helm_on_capture(DockPartnerType::Dead, station, None),
        DockedHelmType::Neutral,
        "a dead hull with no player in the pair is flown by no one in particular"
    );
    assert_eq!(
        helm_on_capture(DockPartnerType::Ship, Entity::PLACEHOLDER, Some(player)),
        DockedHelmType::Neutral
    );
    assert!(!helm_request_admitted(DockedHelmType::Station(station)));
    assert!(helm_request_admitted(DockedHelmType::Neutral));
    assert!(helm_request_admitted(DockedHelmType::Held(player)));
}

/// The station facts reach the one admission point: a facing pair with a
/// station root on the far end docks or not by the station rule (its side,
/// its death as a derelict or as a neutralized hull, the ship's side against
/// it and whether the player owns it). A station is a hub: it admits a hull
/// while any port is free, and refuses only once every port is held.
#[test]
fn a_station_root_is_admitted_through_the_station_rule() {
    let station_marker = || StationMarker;
    for (case, side, derelict, neutralized, owned, player_side, admitted) in [
        (
            "living enemy",
            Allegiance::Enemy,
            false,
            false,
            false,
            Allegiance::Player,
            false,
        ),
        (
            "living neutral",
            Allegiance::Neutral,
            false,
            false,
            false,
            Allegiance::Player,
            true,
        ),
        (
            "dead enemy",
            Allegiance::Enemy,
            true,
            false,
            false,
            Allegiance::Player,
            true,
        ),
        (
            "neutralized enemy",
            Allegiance::Enemy,
            false,
            true,
            false,
            Allegiance::Player,
            true,
        ),
        (
            "living player, enemy ship",
            Allegiance::Player,
            false,
            false,
            false,
            Allegiance::Enemy,
            false,
        ),
        (
            "owned player, enemy ship",
            Allegiance::Player,
            false,
            false,
            true,
            Allegiance::Enemy,
            true,
        ),
    ] {
        let mut app = docking_app();
        let (first, _, second, _) = facing_pair(&mut app, NOMINAL_GAP);
        app.world_mut()
            .entity_mut(first)
            .insert((PlayerSpaceshipMarker, player_side));
        let mut station = app.world_mut().entity_mut(second);
        station.insert((station_marker(), side));
        if derelict {
            station.insert(DerelictShipMarker);
        }
        if neutralized {
            station.insert(NeutralizedMarker);
        }
        if owned {
            station.insert(OwnedStationMarker);
        }

        request_dock(&mut app, first, second);

        assert_eq!(
            connections(&mut app).len(),
            usize::from(admitted),
            "{case}: admitted {admitted}"
        );
    }

    // A station with two ports: the first hull docks at the fore port, the
    // second at the aft one, and a third meets a full station.
    let mut app = docking_app();
    let (first, _, station, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(station)
        .insert((station_marker(), Allegiance::Neutral));
    spawn_port(
        &mut app,
        station,
        "aft",
        Vec3::Z,
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    let second = spawn_hull(
        &mut app,
        Vec3::NEG_Z * (3.0 + 2.0 * NOMINAL_GAP),
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    spawn_port(&mut app, second, "fore", Vec3::ZERO, Quat::IDENTITY);
    let third = spawn_hull(&mut app, Vec3::new(0.0, 4.0, 0.0), Quat::IDENTITY);
    spawn_port(&mut app, third, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(&mut app);
    let refusal = |app: &mut App, ship: Entity| {
        app.world_mut()
            .run_system_once(move |admission: DockAdmission| admission.refusal(ship, station))
            .expect("the admission runs")
    };

    request_dock(&mut app, first, station);
    assert_eq!(connections(&mut app).len(), 1);
    assert_eq!(
        refusal(&mut app, second),
        None,
        "a station with a free port admits the next hull"
    );
    request_dock(&mut app, second, station);
    assert_eq!(
        connections(&mut app).len(),
        2,
        "the second hull docks at the free port"
    );
    for ship in [first, second] {
        assert!(app.world().get::<DockedShip>(ship).is_some());
    }
    assert!(
        app.world().get::<DockedShip>(station).is_none(),
        "a station holds no ship record"
    );
    assert_eq!(
        app.world()
            .get::<StationDocks>(station)
            .expect("the station lists its docks")
            .len(),
        2
    );
    assert_eq!(
        refusal(&mut app, third),
        Some(DockRefusalType::StationOccupied),
        "every port is held"
    );
    request_dock(&mut app, third, station);
    assert_eq!(
        connections(&mut app).len(),
        2,
        "a full station admits no hull"
    );
}

/// A station keeps one port for the player: with two ports, the other kept,
/// an AI ship docks at the free one, a second AI ship is refused the kept
/// port as `StationOccupied` and its request docks nothing, and the player
/// is admitted to the kept port and docks there.
#[test]
fn an_ai_ship_is_refused_the_kept_port_and_the_player_takes_it() {
    let mut app = docking_app();
    let (visitor, _, station, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut().entity_mut(station).insert((
        StationMarker,
        Allegiance::Neutral,
        StationKeptPort("aft".to_string()),
    ));
    app.world_mut()
        .entity_mut(visitor)
        .insert((AISpaceshipMarker, Allegiance::Neutral));
    spawn_port(
        &mut app,
        station,
        "aft",
        Vec3::Z,
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    let aft = Vec3::NEG_Z * (3.0 + 2.0 * NOMINAL_GAP);
    let late = spawn_hull(&mut app, aft, Quat::from_rotation_y(std::f32::consts::PI));
    spawn_port(&mut app, late, "fore", Vec3::ZERO, Quat::IDENTITY);
    app.world_mut()
        .entity_mut(late)
        .insert((AISpaceshipMarker, Allegiance::Neutral));
    settle(&mut app);
    let refusal = |app: &mut App, ship: Entity| {
        app.world_mut()
            .run_system_once(move |admission: DockAdmission| admission.refusal(ship, station))
            .expect("the admission runs")
    };

    assert_eq!(
        refusal(&mut app, visitor),
        None,
        "an AI ship takes the port the station does not keep"
    );
    request_dock(&mut app, visitor, station);
    assert_eq!(connections(&mut app).len(), 1, "the visitor docks");

    assert_eq!(
        refusal(&mut app, late),
        Some(DockRefusalType::StationOccupied),
        "an AI ship is refused the kept port"
    );
    request_dock(&mut app, late, station);
    assert_eq!(
        connections(&mut app).len(),
        1,
        "the AI ship's request docks nothing"
    );
    app.world_mut().entity_mut(late).despawn();

    let player = spawn_hull(&mut app, aft, Quat::from_rotation_y(std::f32::consts::PI));
    spawn_port(&mut app, player, "fore", Vec3::ZERO, Quat::IDENTITY);
    app.world_mut()
        .entity_mut(player)
        .insert((PlayerSpaceshipMarker, Allegiance::Player));
    settle(&mut app);
    assert_eq!(
        refusal(&mut app, player),
        None,
        "the player is admitted to the kept port"
    );
    request_dock(&mut app, player, station);
    assert_eq!(
        connections(&mut app).len(),
        2,
        "the player docks at the kept port"
    );
    assert!(app.world().get::<DockedShip>(player).is_some());
}

/// An AI ship whose nearest pair is the kept port docks nothing there, even
/// while another port is free; the player in the same place docks at it.
#[test]
fn an_ai_ship_at_the_kept_port_docks_nothing_while_another_port_is_free() {
    let mut app = docking_app();
    let (visitor, _, station, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut().entity_mut(station).insert((
        StationMarker,
        Allegiance::Neutral,
        StationKeptPort("fore".to_string()),
    ));
    app.world_mut()
        .entity_mut(visitor)
        .insert((AISpaceshipMarker, Allegiance::Neutral));
    spawn_port(
        &mut app,
        station,
        "aft",
        Vec3::Z,
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    settle(&mut app);

    assert_eq!(
        app.world_mut()
            .run_system_once(move |admission: DockAdmission| admission.refusal(visitor, station))
            .expect("the admission runs"),
        None,
        "the station admits the AI ship to its free port"
    );
    request_dock(&mut app, visitor, station);
    assert!(
        connections(&mut app).is_empty(),
        "the AI ship's pair is the kept port: its request docks nothing"
    );

    app.world_mut()
        .entity_mut(visitor)
        .remove::<AISpaceshipMarker>()
        .insert((PlayerSpaceshipMarker, Allegiance::Player));
    request_dock(&mut app, visitor, station);
    assert_eq!(
        connections(&mut app).len(),
        1,
        "the player docks at the kept port"
    );
}

/// Docked to a living station the station holds the helm and `HELM` is
/// refused; docked to a dead station the player holds it from the capture.
#[test]
fn a_station_dock_opens_on_the_station_helm_rule() {
    let drives = |app: &App, root: Entity| match app.world().get::<DockedShip>(root) {
        Some(ship) => ship.drives,
        None => {
            app.world()
                .get::<DockedStation>(root)
                .expect("the root is docked")
                .drives
        }
    };

    let mut app = docking_app();
    let (player, _, station, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, Allegiance::Neutral));
    request_dock(&mut app, player, station);
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Station(station)
    );
    assert!(
        drives(&app, station) && !drives(&app, player),
        "the living station drives its pair"
    );
    app.world_mut()
        .trigger(DockingHelmRequest { entity: player });
    app.update();
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Station(station),
        "HELM is refused at a living station"
    );
    assert!(drives(&app, station) && !drives(&app, player));
    assert_eq!(joints(&mut app), 1);

    let mut app = docking_app();
    let (player, _, station, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    app.world_mut().entity_mut(station).insert((
        StationMarker,
        Allegiance::Enemy,
        DerelictShipMarker,
    ));
    request_dock(&mut app, player, station);
    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Held(player));
    assert!(
        drives(&app, player) && !drives(&app, station),
        "the player drives the pair from the capture at a dead station"
    );
    app.world_mut()
        .trigger(DockingHelmRequest { entity: player });
    app.update();
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Neutral,
        "a dead station's helm is an ordinary held helm: HELM hands it back"
    );

    // A station neutralized in combat carries `NeutralizedMarker` and no
    // `DerelictShipMarker` until the scenario layer turns it derelict; the
    // helm rule and the admission read it as dead on their own.
    let mut app = docking_app();
    let (player, _, station, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    app.world_mut().entity_mut(station).insert((
        StationMarker,
        Allegiance::Enemy,
        NeutralizedMarker,
    ));
    request_dock(&mut app, player, station);
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Held(player),
        "a neutralized station hands the player the helm at capture"
    );
    assert!(
        drives(&app, player) && !drives(&app, station),
        "the player drives the pair from the capture at a neutralized station"
    );
}

/// A ship neutralized in combat has nobody at its helm: the docked player
/// holds the pair from the capture, as at a dead station, and `HELM` hands
/// it back to neutral as on any held helm.
#[test]
fn a_neutralized_ship_hands_the_docked_player_the_helm_at_capture() {
    let mut app = docking_app();
    let (player, _, partner, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(player)
        .insert((PlayerSpaceshipMarker, Allegiance::Player));
    app.world_mut()
        .entity_mut(partner)
        .insert((Allegiance::Enemy, NeutralizedMarker));

    request_dock(&mut app, player, partner);

    assert_eq!(connections(&mut app)[0].helm, DockedHelmType::Held(player));
    assert!(
        app.world().get::<DockedShip>(player).unwrap().drives,
        "the player drives the pair from the capture"
    );
    assert!(
        !app.world().get::<DockedShip>(partner).unwrap().drives,
        "the neutralized partner is held"
    );
    app.world_mut()
        .trigger(DockingHelmRequest { entity: player });
    app.update();
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Neutral,
        "HELM hands a dead ship's helm back as it does any held helm"
    );
    assert_eq!(joints(&mut app), 1, "the dock holds");
}

/// A living station that dies with the player docked hands the player the
/// helm, as a dock made at a dead station would.
#[test]
fn a_station_that_dies_while_docked_hands_the_player_the_helm() {
    let mut app = docking_app();
    let (player, _, station, _) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, Allegiance::Neutral));
    request_dock(&mut app, player, station);
    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Station(station)
    );

    app.world_mut()
        .entity_mut(station)
        .insert(DerelictShipMarker);
    app.update();

    assert_eq!(
        connections(&mut app)[0].helm,
        DockedHelmType::Held(player),
        "the dead station's pair is the player's to fly"
    );
    assert!(
        app.world().get::<DockedShip>(player).unwrap().drives,
        "the player drives the pair"
    );
    assert_eq!(joints(&mut app), 1, "the dock holds");
}

/// The station's port destroyed, or switched off, under a docked player
/// releases the dock and frees the player's port.
#[test]
fn losing_the_station_port_while_docked_releases_the_dock() {
    for destroyed in [true, false] {
        let mut app = docking_app();
        let (player, player_port, station, station_port) = facing_pair(&mut app, NOMINAL_GAP);
        app.world_mut()
            .entity_mut(player)
            .insert(PlayerSpaceshipMarker);
        app.world_mut()
            .entity_mut(station)
            .insert((StationMarker, Allegiance::Neutral));
        request_dock(&mut app, player, station);
        assert_eq!(connections(&mut app).len(), 1);

        if destroyed {
            app.world_mut().entity_mut(station_port).despawn();
        } else {
            app.world_mut()
                .entity_mut(station_port)
                .insert(SectionInactiveMarker);
            app.world_mut()
                .run_system_once(release_broken_docking_connections)
                .expect("the liveness pass runs");
        }
        app.update();

        assert!(
            connections(&mut app).is_empty(),
            "destroyed {destroyed}: the connection is gone"
        );
        assert_eq!(joints(&mut app), 0, "and the joint with it");
        assert!(
            app.world().get::<DockedShip>(player).is_none(),
            "the player flies free"
        );
        assert!(
            app.world().get::<DockedPort>(player_port).is_none(),
            "the player's port is free"
        );
        let hub = app.world().entity(station);
        assert!(
            !hub.contains::<StationDocks>()
                && !hub.contains::<DockedStation>()
                && !hub.contains::<DockedAssembly>(),
            "the station holds no dock once its last one is gone"
        );
    }
}

/// Whether any collider of `first` holds a touching contact with any collider
/// of `second` that avian has linked into a simulation island.
fn island_linked_contact(app: &App, first: Entity, second: Entity) -> bool {
    let world = app.world();
    let graph = world.resource::<ContactGraph>();
    let islands = world.resource::<avian3d::dynamics::solver::islands::PhysicsIslands>();
    let colliders = |body: Entity| {
        world
            .get::<RigidBodyColliders>(body)
            .expect("a settled body lists its colliders")
            .iter()
            .collect::<Vec<_>>()
    };
    let others = colliders(second);
    colliders(first).into_iter().any(|a| {
        others.iter().any(|&b| {
            graph.get(a, b).is_some_and(|(edge, pair)| {
                pair.is_touching() && islands.contact_node(edge.id).is_some()
            })
        })
    })
}

#[test]
fn docking_two_touching_hulls_leaves_their_island_sound_for_the_next_contact() {
    let mut app = docking_app();
    let (first, _, second, _) = facing_pair(&mut app, 0.0);
    for _ in 0..10 {
        app.update();
    }
    assert!(
        island_linked_contact(&app, first, second),
        "the hulls touch face to face before the dock"
    );

    request_dock(&mut app, first, second);
    assert_eq!(connections(&mut app).len(), 1, "the touching pair docks");

    // A third hull meets the docked pair. Its contact joins the pair's island,
    // which reads the island's contact list.
    let third = spawn_hull(&mut app, Vec3::NEG_Z * 2.0, Quat::IDENTITY);
    for _ in 0..30 {
        app.update();
    }
    assert!(
        island_linked_contact(&app, second, third),
        "the third hull's contact is linked into the docked pair's island"
    );
}

/// Frames a key stays down in the `DOCK` press tests. One frame would depend
/// on the rig having been rebuilt, which a fresh app does on its first update.
const PRESS_FRAMES: usize = 4;

/// What the `DOCK` press rig saw since the last [`drain_press_log`].
#[derive(Resource, Default)]
struct PressLog {
    refusals: Vec<DockPressRefusalType>,
    /// Every [`DockingConnectionRequest`], whoever sent it.
    requests: usize,
}

/// The docking section plus the REAL player input plugin and the devices it
/// listens to, so a key reaches `on_dock_input` the way it does in the game.
fn piloted_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((
        bevy::state::app::StatesPlugin,
        bevy::input::InputPlugin,
        bevy_enhanced_input::prelude::EnhancedInputPlugin,
        DockingSectionPlugin { render: false },
        NovaFlightPlugin,
        crate::input::player::SpaceshipPlayerInputPlugin,
    ));
    app.init_state::<nova_gameplay::PauseStates>();
    app.init_resource::<PressLog>();
    app.add_systems(
        Update,
        |mut messages: MessageReader<DockPressRefusal>, mut log: ResMut<PressLog>| {
            for DockPressRefusal(refusal) in messages.read() {
                log.refusals.push(*refusal);
            }
        },
    );
    app.add_observer(
        |_: On<DockingConnectionRequest>, mut log: ResMut<PressLog>| {
            log.requests += 1;
        },
    );
    app.finish();
    app
}

/// Make `ship` the player, holding `lock` as its travel lock, and let the
/// flight rig spawn and settle.
fn take_the_helm(app: &mut App, ship: Entity, lock: Option<Entity>) {
    app.world_mut()
        .entity_mut(ship)
        .insert((PlayerSpaceshipMarker, TravelLock(lock)));
    settle(app);
}

/// The first keyboard key the live table binds to `dock`.
fn dock_key(app: &App) -> KeyCode {
    let bindings = app.world().resource::<nova_input::prelude::InputBindings>();
    match bindings
        .get("dock")
        .expect("the player input plugin registers `dock`")
        .keyboard
        .first()
    {
        Some(nova_input::prelude::InputSource::Keyboard(key)) => *key,
        other => panic!("`dock` carries no keyboard key: {other:?}"),
    }
}

/// Hold `key` for [`PRESS_FRAMES`] frames, then let go and let the release
/// land.
fn hold_key(app: &mut App, key: KeyCode, frames: usize) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    for _ in 0..frames {
        app.update();
    }
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
    for _ in 0..PRESS_FRAMES {
        app.update();
    }
}

/// Press whatever key `dock` is bound to right now.
fn press_dock(app: &mut App) {
    let key = dock_key(app);
    hold_key(app, key, PRESS_FRAMES);
}

/// The refusals and requests since the last call.
fn drain_press_log(app: &mut App) -> (Vec<DockPressRefusalType>, usize) {
    let mut log = app.world_mut().resource_mut::<PressLog>();
    (
        std::mem::take(&mut log.refusals),
        std::mem::take(&mut log.requests),
    )
}

/// A press with no lock, as a control that the key is heard: it must say
/// `NoLock` exactly once and send no request.
fn assert_dock_press_is_heard(app: &mut App, case: &str) {
    press_dock(app);
    assert_eq!(
        drain_press_log(app),
        (vec![DockPressRefusalType::NoLock], 0),
        "{case}: the control press is heard"
    );
}

/// A `DOCK` press that does nothing says why, once per press, and the
/// silent cases stay silent: a target that is no ship root, a target that
/// refuses, a withheld verb, a frozen game, a dock and its undock, no key at
/// all, and a request nobody pressed for. Every press goes through the real
/// rig and the live `dock` binding.
#[test]
fn a_dock_press_says_why_it_did_nothing_once_and_only_on_a_press() {
    use DockPressRefusalType::*;

    type Scene = fn(&mut App) -> (Entity, Option<Entity>);
    let refusals: [(&str, DockPressRefusalType, usize, Scene); 5] = [
        ("no lock", NoLock, 0, |app| {
            let (player, ..) = facing_pair(app, NOMINAL_GAP);
            (player, None)
        }),
        ("no free port", NoFreePort, 1, |app| {
            let player = spawn_hull(app, Vec3::ZERO, Quat::IDENTITY);
            let target = spawn_hull(app, Vec3::NEG_Z * 2.0, Quat::IDENTITY);
            spawn_port(app, player, "fore", Vec3::ZERO, Quat::IDENTITY);
            settle(app);
            (player, Some(target))
        }),
        ("too far", TooFar, 1, |app| {
            let (player, _, target, _) = facing_pair(app, BERTH_GAP + 1.0);
            (player, Some(target))
        }),
        ("not facing", NotFacing, 1, |app| {
            let player = spawn_hull(app, Vec3::ZERO, Quat::IDENTITY);
            // Turned a quarter, with its face moved back inside the capture
            // distance so that the angle alone fails the pair.
            let target = spawn_hull(
                app,
                Vec3::new(0.5, 0.0, -1.1),
                Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            );
            spawn_port(app, player, "fore", Vec3::ZERO, Quat::IDENTITY);
            spawn_port(app, target, "fore", Vec3::ZERO, Quat::IDENTITY);
            settle(app);
            (player, Some(target))
        }),
        ("too fast", TooFast, 1, |app| {
            let (player, _, target, _) = facing_pair(app, NOMINAL_GAP);
            app.world_mut().entity_mut(player).insert(LinearVelocity(
                Vec3::NEG_Z * MetersPerSecond(8.0).to_engine(),
            ));
            (player, Some(target))
        }),
    ];
    for (case, refusal, requests, scene) in refusals {
        let mut app = piloted_app();
        let (player, lock) = scene(&mut app);
        take_the_helm(&mut app, player, lock);

        press_dock(&mut app);

        assert_eq!(
            drain_press_log(&mut app),
            (vec![refusal], requests),
            "{case}: one line, and the request only when there was a lock"
        );
        assert!(connections(&mut app).is_empty(), "{case}: nothing docked");
    }

    // A lock on a body that is no ship root: the request goes out, no line.
    let mut app = piloted_app();
    let (player, ..) = facing_pair(&mut app, NOMINAL_GAP);
    let rock = app
        .world_mut()
        .spawn((
            Name::new("rock"),
            RigidBody::Static,
            Transform::from_translation(Vec3::NEG_Z * 3.0),
        ))
        .id();
    take_the_helm(&mut app, player, Some(rock));
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 1),
        "a lock on a non-root body sends the request and says nothing"
    );

    // A target that refuses: the pair is too far, so a press that skipped
    // admission would say `TooFar`, as it does once the target calms.
    let mut app = piloted_app();
    let (player, _, target, _) = facing_pair(&mut app, BERTH_GAP + 1.0);
    app.world_mut()
        .entity_mut(player)
        .insert(Allegiance::Player);
    app.world_mut()
        .entity_mut(target)
        .insert((Allegiance::Enemy, AIBehaviorState::Patrol));
    take_the_helm(&mut app, player, Some(target));
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 1),
        "a target that refuses sends the request and says nothing"
    );
    app.world_mut()
        .entity_mut(target)
        .insert(Allegiance::Neutral);
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![TooFar], 1),
        "the same pair, now calm, says why"
    );

    // DOCK withheld: no lock would say NoLock, so silence is the gate.
    let mut app = piloted_app();
    let (player, ..) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut().entity_mut(player).insert(ShipCapabilities {
        dock_enabled: false,
        ..default()
    });
    take_the_helm(&mut app, player, None);
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 0),
        "a withheld DOCK says nothing and asks nothing"
    );
    app.world_mut()
        .entity_mut(player)
        .insert(ShipCapabilities::default());
    assert_dock_press_is_heard(&mut app, "dock enabled again");

    // A frozen game: the same silent setup, held by the pause state.
    let mut app = piloted_app();
    let (player, ..) = facing_pair(&mut app, NOMINAL_GAP);
    take_the_helm(&mut app, player, None);
    for frozen in [
        nova_gameplay::PauseStates::Paused,
        nova_gameplay::PauseStates::Interface,
    ] {
        app.world_mut()
            .resource_mut::<NextState<nova_gameplay::PauseStates>>()
            .set(frozen);
        settle(&mut app);
        press_dock(&mut app);
        assert_eq!(
            drain_press_log(&mut app),
            (vec![], 0),
            "{frozen:?}: a frozen game ignores the key"
        );
    }
    app.world_mut()
        .resource_mut::<NextState<nova_gameplay::PauseStates>>()
        .set(nova_gameplay::PauseStates::Unpaused);
    settle(&mut app);
    assert_dock_press_is_heard(&mut app, "unfrozen");

    // Held keys and presses: one line per press, however long the key is down.
    let key = dock_key(&app);
    hold_key(&mut app, key, 40);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![NoLock], 0),
        "a key held for forty frames says it once"
    );
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![NoLock], 0),
        "the next press says it again"
    );

    // A rebind moves the verb to the new key and takes it off the old one.
    let old_key = dock_key(&app);
    let new_key = KeyCode::KeyJ;
    assert_ne!(old_key, new_key, "the rebind moves `dock` to a new key");
    assert!(
        app.world_mut()
            .resource_mut::<nova_input::prelude::InputBindings>()
            .rebind(
                "dock",
                nova_input::prelude::BindingSpec {
                    keyboard: vec![nova_input::prelude::InputSource::Keyboard(new_key)],
                    gamepad: vec![],
                },
            ),
        "the table takes the rebind"
    );
    settle(&mut app);
    assert_eq!(dock_key(&app), new_key, "the live table names the new key");
    hold_key(&mut app, old_key, PRESS_FRAMES);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 0),
        "the old key is unbound"
    );
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![NoLock], 0),
        "the new key gives the line"
    );

    // No key for a long time with a lock too far to dock, and then a request
    // nobody pressed for - world start and a redock send the same one.
    let mut app = piloted_app();
    let (player, _, target, _) = facing_pair(&mut app, BERTH_GAP + 1.0);
    take_the_helm(&mut app, player, Some(target));
    for _ in 0..120 {
        app.update();
    }
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 0),
        "a lock that is too far says nothing until a key asks"
    );
    app.world_mut().trigger(DockingConnectionRequest {
        entity: player,
        target,
    });
    settle(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 1),
        "a request with no key writes no line"
    );
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![TooFar], 1),
        "the first real press on that lock says why"
    );

    // An eligible press docks, and the press after it undocks, both silent.
    let mut app = piloted_app();
    let (player, _, target, _) = facing_pair(&mut app, NOMINAL_GAP);
    take_the_helm(&mut app, player, Some(target));
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 1),
        "an eligible press asks once and says nothing"
    );
    assert_eq!(connections(&mut app).len(), 1, "the press docked");
    assert!(
        app.world().get::<DockedShip>(player).is_some(),
        "the player ship holds the dock"
    );
    press_dock(&mut app);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 0),
        "the undock press asks for no new dock and says nothing"
    );
    assert!(
        connections(&mut app).is_empty(),
        "the second press undocked"
    );
}

/// Set a pad button the way a device does: the rig reads the analog value.
fn set_pad_button(app: &mut App, pad: Entity, button: GamepadButton, down: bool) {
    let mut gamepad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
    gamepad
        .analog_mut()
        .set(button, if down { 1.0 } else { 0.0 });
    if down {
        gamepad.digital_mut().press(button);
    } else {
        gamepad.digital_mut().release(button);
    }
}

/// Hold a pad button for [`PRESS_FRAMES`] frames, then let go and let the
/// release land.
fn press_pad_button(app: &mut App, pad: Entity, button: GamepadButton) {
    set_pad_button(app, pad, button, true);
    for _ in 0..PRESS_FRAMES {
        app.update();
    }
    set_pad_button(app, pad, button, false);
    for _ in 0..PRESS_FRAMES {
        app.update();
    }
}

/// The pad DOCK chord through the real rig. L3 is a flight input and enters
/// RCS mode. The dock the Y press then asks for is a request and no maneuver,
/// so nothing the held L3 does can cancel it: the pair holds while L3 stays
/// down, and the next Y under the same hold undocks.
#[test]
fn the_pad_chord_docks_under_a_held_rcs_modifier_and_undocks_again() {
    let mut app = piloted_app();
    let (player, _, target, _) = facing_pair(&mut app, NOMINAL_GAP);
    take_the_helm(&mut app, player, Some(target));
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    settle(&mut app);

    set_pad_button(&mut app, pad, GamepadButton::LeftThumb, true);
    for _ in 0..PRESS_FRAMES {
        app.update();
    }
    assert!(
        app.world().get::<RcsActive>(player).is_some(),
        "L3 enters RCS mode on the free hull"
    );
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 0),
        "L3 alone asks nothing"
    );

    press_pad_button(&mut app, pad, GamepadButton::North);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 1),
        "L3 + Y asks once and says nothing"
    );
    assert_eq!(connections(&mut app).len(), 1, "the chord docked");
    for _ in 0..60 {
        app.update();
    }
    assert!(
        app.world().get::<DockedShip>(player).is_some(),
        "the dock holds while L3 stays down"
    );
    assert!(
        app.world().get::<RcsActive>(player).is_none(),
        "a docked hull without the helm is out of RCS mode"
    );
    assert!(
        app.world().get::<Autopilot>(player).is_none(),
        "Y under L3 flew no GOTO at the lock"
    );

    press_pad_button(&mut app, pad, GamepadButton::North);
    assert_eq!(
        drain_press_log(&mut app),
        (vec![], 0),
        "the next L3 + Y asks for no new dock"
    );
    assert!(connections(&mut app).is_empty(), "and undocks");
}

/// One body of the station crush, as the live sandbox measured it on the
/// first step after the third dock: pose relative to the station, motion, and
/// mass properties. The inertia is `[xx, xy, xz, yy, yz, zz]`.
struct CrushBody {
    position: Vec3,
    rotation: Quat,
    velocity: Vec3,
    spin: Vec3,
    mass: f32,
    centre_of_mass: Vec3,
    inertia: [f32; 6],
}

impl CrushBody {
    fn spawn(&self, app: &mut App) -> Entity {
        let ship = spawn_hull(app, self.position, self.rotation.normalize());
        let [xx, xy, xz, yy, yz, zz] = self.inertia;
        let tensor = Mat3::from_cols(
            Vec3::new(xx, xy, xz),
            Vec3::new(xy, yy, yz),
            Vec3::new(xz, yz, zz),
        );
        app.world_mut().entity_mut(ship).insert((
            Mass(self.mass),
            CenterOfMass(self.centre_of_mass),
            AngularInertia::from_tensor(AngularInertiaTensor::from_mat3_unchecked(tensor)),
            NoAutoMass,
            NoAutoCenterOfMass,
            NoAutoAngularInertia,
            LinearVelocity(self.velocity),
            AngularVelocity(self.spin),
        ));
        ship
    }
}

/// The reproduced `station_ports_sandbox` crush (seed 13): a station of mass
/// 117 holding three docked hulls. With rigid docking
/// joints the error grew every substep and the assembly spun up to thousands
/// of rad/s within two seconds, broke the ports and threw the ships about
/// 57 km. The station and the hulls must stay as still as they docked.
#[test]
#[expect(
    clippy::approx_constant,
    reason = "recorded crush rotations; -0.707_106_7 is one f32 step off FRAC_1_SQRT_2"
)]
fn a_light_station_holding_three_heavy_hulls_stays_still() {
    let mut app = docking_app();
    let station = CrushBody {
        position: Vec3::ZERO,
        rotation: Quat::from_xyzw(-1.685_378_3e-6, 0.923_744, -1.762_912_3e-6, 0.383_010_33),
        velocity: Vec3::new(0.026_59, -0.006_095_382, 0.047_623_035),
        spin: Vec3::new(-0.009_741_897, -0.000_419_825, 0.010_954_455),
        mass: 116.685_89,
        centre_of_mass: Vec3::new(0.000_645_873, 0.009_632_12, 0.121_095_52),
        inertia: [
            3311.2544,
            -1.097_209,
            -17.044_403,
            3444.0906,
            -10.519_915,
            293.431_9,
        ],
    }
    .spawn(&mut app);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, Allegiance::Neutral));
    // Each hull, its port anchor and the station's anchor and basis.
    let hulls = [
        (
            CrushBody {
                position: Vec3::new(7.775_69, -0.999_3, 3.541),
                rotation: Quat::from_xyzw(5.855_79e-6, 0.923_743_3, -9.170_079e-7, 0.383_012),
                velocity: Vec3::new(0.010_720_423, -0.005_042_462, 0.043_641_13),
                spin: Vec3::new(0.005_186_23, -0.004_459_062_6, -0.005_841_478),
                mass: 92.480_79,
                centre_of_mass: Vec3::new(-3.004_883_4e-5, 0.264_584_72, 0.641_721_1),
                inertia: [
                    465.912_38,
                    0.223_866_24,
                    -0.085_060_164,
                    518.3668,
                    -9.917_151,
                    238.4121,
                ],
            },
            Vec3::new(3.000_198, 1.0, 0.000_125_289),
            Vec3::new(-4.999_808, 0.000_488_281, 3.000_145_4),
            Quat::from_xyzw(0.0, -1.192_092_9e-7, 0.0, 1.0),
        ),
        (
            CrushBody {
                position: Vec3::new(-0.005_92, 0.000_7, 8.484),
                rotation: Quat::from_xyzw(-0.270_829_14, -0.653_186_9, 0.653_186_1, -0.270_825_33),
                velocity: Vec3::new(0.013_531_061, -0.000_542_360_4, 0.060_834_598),
                spin: Vec3::new(0.000_594_882_8, -0.004_974_360_6, -0.000_698_066_9),
                mass: 148.4791,
                centre_of_mass: Vec3::new(-0.000_551_254_7, 0.104_513_2, 0.429_504_7),
                inertia: [
                    1120.5175,
                    0.160_905_24,
                    -0.023_713_857,
                    1273.1779,
                    39.089_25,
                    455.458_16,
                ],
            },
            Vec3::new(4.000_064, 1.000_046, 4.768_371_6e-7),
            Vec3::new(-1.999_303, 0.000_488_281, -4.999_306),
            Quat::from_xyzw(-0.707_106_7, 8.940_697e-8, -8.940_697e-8, -0.707_106_65),
        ),
        (
            CrushBody {
                position: Vec3::new(-2.845_16, 0.0, -8.551),
                rotation: Quat::from_xyzw(
                    -4.954_021_3e-5,
                    0.923_736_9,
                    0.000_119_862_71,
                    0.383_027_73,
                ),
                velocity: Vec3::new(0.016_748_41, 0.011_772_369, 0.028_881_78),
                spin: Vec3::new(-0.011_839_697, -0.000_158_868_86, 0.009_243_66),
                mass: 117.281_24,
                centre_of_mass: Vec3::new(0.000_450_049_3, 0.191_307_98, 1.208_739),
                inertia: [
                    1112.2789,
                    -0.014_348_022,
                    0.362_725_35,
                    1140.4417,
                    -44.015_068,
                    258.979_03,
                ],
            },
            Vec3::new(-3.030_692_6, -0.000_221_915, -1.014_416_3),
            Vec3::new(5.030_468, -0.000_491_058_4, 3.014_212),
            Quat::from_xyzw(-0.000_131_326_16, 5.662_441e-7, -2.698_798_2e-7, 1.0),
        ),
    ];
    let mut ships = vec![station];
    let mut docks = Vec::new();
    for (index, (body, anchor1, anchor2, basis2)) in hulls.iter().enumerate() {
        let hull = body.spawn(&mut app);
        let hull_port = spawn_port(&mut app, hull, "fore", Vec3::ZERO, Quat::IDENTITY);
        let station_port = spawn_port(
            &mut app,
            station,
            &format!("port {index}"),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        ships.push(hull);
        docks.push((
            DockingConnection {
                first_ship: hull,
                first_section: hull_port,
                second_ship: station,
                second_section: station_port,
                helm: DockedHelmType::Station(station),
                measurement_fault: false,
            },
            [
                JointFrame {
                    anchor: JointAnchor::Local(*anchor1),
                    basis: JointBasis::Local(Quat::IDENTITY),
                },
                JointFrame {
                    anchor: JointAnchor::Local(*anchor2),
                    basis: JointBasis::Local(basis2.normalize()),
                },
            ],
        ));
    }
    app.update();
    for (record, frames) in docks {
        restore_docking_connection(app.world_mut(), record, frames);
    }

    for tick in 0..300 {
        app.update();
        for ship in &ships {
            let spin = app
                .world()
                .get::<AngularVelocity>(*ship)
                .expect("a docked hull is a body")
                .0
                .length();
            assert!(
                spin < 0.05,
                "tick {tick}: the station assembly holds {ship} still, not at {spin} rad/s"
            );
        }
    }
    assert_eq!(joints(&mut app), 3, "every dock holds");
}

/// A port's DOCK corridor clears its own design when every box beside the
/// port stands behind its face; a block standing proud of the face beside
/// it, or a hull reaching past its own port onto plating flush with the
/// face, meets the design. The port's own box never counts.
#[test]
fn a_port_corridor_meets_its_own_hull_only_where_a_box_stands_in_it() {
    use crate::sections::base_section::{PlacedSectionCollider, SectionCollider};

    let port = DesignPort {
        index: 0,
        pose: PortPose::of_section(Vec3::ZERO, Quat::IDENTITY),
        envelope: DockingEnvelope {
            capture_distance: 2.0,
            capture_angle: 0.3,
            maximum_relative_speed: 1.0,
            maximum_relative_angular_speed: 0.3,
        },
    };
    let cell = |at: Vec3| PlacedSectionCollider {
        position: at,
        rotation: Quat::IDENTITY,
        collider: SectionCollider::Cuboid { size: Vec3::ONE },
    };
    let flat_hull = PortExtent {
        radius: 3.0,
        front: 0.0,
        back: 2.0,
        reach: 3.5,
    };
    // The port, its backing block, and a face of blocks one cell behind the
    // port face.
    let mut station = vec![cell(Vec3::ZERO), cell(Vec3::Z)];
    for x in -4..=4 {
        for y in -4..=4 {
            if (x, y) != (0, 0) {
                station.push(cell(Vec3::new(x as f32, y as f32, 1.0)));
            }
        }
    }
    assert!(
        !port.meets_own_hull(&flat_hull, &station),
        "a port standing one cell proud of a flat face clears its own hull"
    );

    let mut recess = station.clone();
    recess.push(cell(Vec3::new(2.0, 0.0, 0.0)));
    assert!(
        !port.meets_own_hull(&flat_hull, &recess),
        "a block flush with the port face stays clear of a hull whose port is its foremost point"
    );
    let reaching = PortExtent {
        front: -1.5,
        ..flat_hull
    };
    assert!(
        port.meets_own_hull(&reaching, &recess),
        "a hull reaching past its own port meets a block flush with the port face"
    );

    let mut proud = station;
    proud.push(cell(Vec3::new(2.0, 0.0, -1.0)));
    assert!(
        port.meets_own_hull(&flat_hull, &proud),
        "a block standing proud of the port face beside it meets the corridor"
    );
}

/// A station holding two docks, one made by `DOCK` and one restored by a
/// Load: the station and its two joints.
fn station_with_two_docks(app: &mut App) -> (Entity, [Entity; 2]) {
    let (player, _, station, _) = facing_pair(app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, Allegiance::Neutral));
    request_dock(app, player, station);
    let docked = *app
        .world()
        .get::<Transform>(station)
        .expect("the station has a pose");
    let anchor = Vec3::X * 3.0;
    let hull = spawn_hull(app, docked.transform_point(anchor), docked.rotation);
    let hull_port = spawn_port(app, hull, "fore", Vec3::ZERO, Quat::IDENTITY);
    let station_port = spawn_port(app, station, "beam", anchor, Quat::IDENTITY);
    settle(app);
    let frame = |anchor| JointFrame {
        anchor: JointAnchor::Local(anchor),
        basis: JointBasis::Local(Quat::IDENTITY),
    };
    restore_docking_connection(
        app.world_mut(),
        DockingConnection {
            first_ship: hull,
            first_section: hull_port,
            second_ship: station,
            second_section: station_port,
            helm: DockedHelmType::Station(station),
            measurement_fault: false,
        },
        [frame(Vec3::ZERO), frame(anchor)],
    );
    settle(app);
    let world = app.world_mut();
    let docks: Vec<Entity> = world
        .query_filtered::<(Entity, &StationDock), With<FixedJoint>>()
        .iter(world)
        .filter(|(_, dock)| dock.0 == station)
        .map(|(joint, _)| joint)
        .collect();
    let [first, second] = docks[..] else {
        panic!("the station must hold two docks, not {}", docks.len());
    };
    (station, [first, second])
}

/// The table `entity` is stored in.
fn table(app: &App, entity: Entity) -> bevy::ecs::storage::TableId {
    app.world()
        .entities()
        .get(entity)
        .ok()
        .flatten()
        .expect("the entity is live")
        .table_id
}

/// `order_docking_joints` sorts joints inside one table, and a joint
/// updates only its own two bodies. A station's docks share its body, so
/// they must share a table whichever way they were made, while a ship pair
/// shares no body with them and may sit in a table of its own.
#[test]
fn a_stations_docks_share_one_table_and_a_ship_pair_shares_no_body_with_them() {
    let mut app = docking_app();
    let (station, [first, second]) = station_with_two_docks(&mut app);
    let a = spawn_hull(&mut app, Vec3::X * 50.0, Quat::IDENTITY);
    let b = spawn_hull(
        &mut app,
        Vec3::X * 50.0 + Vec3::NEG_Z * (1.0 + NOMINAL_GAP),
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    spawn_port(&mut app, a, "fore", Vec3::ZERO, Quat::IDENTITY);
    spawn_port(&mut app, b, "fore", Vec3::ZERO, Quat::IDENTITY);
    settle(&mut app);
    request_dock(&mut app, a, b);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(joints(&mut app), 3, "every dock holds");
    assert_eq!(
        table(&app, first),
        table(&app, second),
        "a DOCK and a restored dock at station {station} share a table"
    );
    let world = app.world_mut();
    let pair = world
        .query_filtered::<(Entity, &FixedJoint), Without<StationDock>>()
        .iter(world)
        .map(|(joint, fixed)| (joint, [fixed.body1, fixed.body2]))
        .collect::<Vec<_>>();
    let [(pair, bodies)] = pair[..] else {
        panic!("the ship pair must hold one dock");
    };
    assert!(
        !bodies.contains(&station),
        "the ship pair shares no body with the station"
    );
    assert_ne!(
        table(&app, pair),
        table(&app, first),
        "delivery guard: the ship pair's joint sits in another table"
    );
}

/// A marker on one of a station's docks moves it to another table, and the
/// solve order of the two docks would then follow the order each world made
/// its tables. The ordering pass refuses that loudly.
#[test]
#[should_panic(expected = "but sit in two tables")]
fn two_docks_on_one_station_in_two_tables_panic_in_the_ordering_pass() {
    #[derive(Component)]
    struct Odd;

    let mut app = docking_app();
    let (_, [first, _]) = station_with_two_docks(&mut app);
    app.world_mut().entity_mut(first).insert(Odd);
    for _ in 0..10 {
        app.update();
    }
}

/// A ship far from a drifting, turning target, and that target's fore and
/// aft ports.
fn distant_pair(app: &mut App) -> (Entity, Entity, Entity, Entity) {
    let (ship, _, target, fore) = facing_pair(app, 200.0);
    let aft = spawn_port(
        app,
        target,
        "aft",
        Vec3::ZERO,
        Quat::from_rotation_y(std::f32::consts::PI),
    );
    settle(app);
    app.world_mut().entity_mut(target).insert((
        LinearVelocity(Vec3::new(3.0, 0.0, -2.0)),
        AngularVelocity(Vec3::Y * 0.05),
    ));
    (ship, target, fore, aft)
}

fn hull_pose(app: &App, hull: Entity) -> HullPose {
    HullPose::of(app.world(), hull).expect("a body")
}

#[test]
fn a_dock_at_a_named_clear_port_moves_the_ship_there_matched_to_the_target() {
    let mut app = docking_app();
    let (ship, target, _, aft) = distant_pair(&mut app);
    let lead = hull_pose(&app, target);

    let connection = dock_at_clear_port(app.world_mut(), ship, target, Some(aft))
        .expect("the aft port is free and clear");

    assert_eq!(
        (connection.first_ship, connection.second_ship),
        (ship, target)
    );
    assert_eq!(connection.second_section, aft);
    assert_eq!(hull_pose(&app, target), lead, "the target does not move");
    let docked = hull_pose(&app, ship);
    assert!(
        docked.centre().abs_diff_eq(
            lead.centre() + lead.rotation * Vec3::Z * (1.0 + BERTH_GAP),
            1e-3
        ),
        "the ship stands a berth gap off the aft face: {docked:?} off {lead:?}"
    );
    let arm = docked.centre() - lead.centre();
    assert!(
        docked.spin == lead.spin
            && docked
                .velocity
                .abs_diff_eq(lead.velocity + lead.spin.cross(arm), 1e-4),
        "the ship rides the target: {docked:?} off {lead:?}"
    );
    for _ in 0..30 {
        app.update();
    }
    assert_eq!((connections(&mut app).len(), joints(&mut app)), (1, 1));
    let apart = hull_pose(&app, ship)
        .centre()
        .distance(hull_pose(&app, target).centre());
    assert!(
        (apart - (1.0 + BERTH_GAP)).abs() < 0.02,
        "the joint holds the pair {apart} apart"
    );
}

#[test]
fn a_refused_dock_at_a_clear_port_moves_neither_hull() {
    let mut app = docking_app();
    let (ship, target, fore, aft) = distant_pair(&mut app);
    // Settling runs the clock, so the target drifts off this pose.
    let stand = Vec3::NEG_Z * 201.0;
    app.world_mut().spawn((
        RigidBody::Static,
        Collider::sphere(0.4),
        Transform::from_translation(stand + Vec3::NEG_Z * (1.0 + BERTH_GAP)),
    ));
    settle(&mut app);
    app.world_mut().entity_mut(target).insert((
        Position(stand),
        Rotation(Quat::from_rotation_y(std::f32::consts::PI)),
    ));
    let before = [hull_pose(&app, ship), hull_pose(&app, target)];
    let after = |app: &App| [hull_pose(app, ship), hull_pose(app, target)];

    assert_eq!(
        dock_at_clear_port(app.world_mut(), ship, target, Some(aft)).unwrap_err(),
        ClearDockRefusalType::NoClearPose,
        "the block stands at the aft berth"
    );
    assert_eq!(after(&app), before);
    assert_eq!(
        dock_at_clear_port(app.world_mut(), ship, ship, None).unwrap_err(),
        ClearDockRefusalType::SameHull
    );

    let connection =
        dock_at_clear_port(app.world_mut(), ship, target, None).expect("the fore port is clear");
    assert_eq!(connection.second_section, fore);
    let docked = after(&app);
    assert_eq!(
        dock_at_clear_port(app.world_mut(), ship, target, None).unwrap_err(),
        ClearDockRefusalType::Docked(ship)
    );
    assert_eq!(after(&app), docked);
}
