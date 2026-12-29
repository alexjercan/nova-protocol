use avian3d::prelude::*;
use bevy::ecs::system::RunSystemOnce;
use nova_events::prelude::EntityId;
use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

use super::{connection::release_broken_docking_connections, *};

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

/// The best candidate between two ships, run as a one-off system.
fn candidate(app: &mut App, first: Entity, second: Entity) -> Option<DockingPair> {
    app.world_mut()
        .run_system_once(move |ports: DockingPorts| -> Option<DockingPair> {
            ports.best_candidate(first, second)
        })
        .expect("the candidate search runs")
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

#[test]
fn an_inactive_station_port_releases_its_ship_and_frees_the_berth() {
    let mut app = docking_app();
    let (player, player_port, station, station_port) = facing_pair(&mut app, NOMINAL_GAP);
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, Allegiance::Neutral));
    app.world_mut().trigger(DockingConnectionRequest {
        entity: player,
        target: station,
    });
    settle(&mut app);
    assert!(app.world().get::<DockedShip>(player).is_some());
    assert!(app.world().get::<DockedStation>(station).is_some());

    app.world_mut()
        .entity_mut(station_port)
        .insert(SectionInactiveMarker);
    app.world_mut()
        .run_system_once(release_broken_docking_connections)
        .expect("the liveness pass runs");
    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&DockingConnection>().iter(world).count(), 0);
    assert_eq!(world.query::<&FixedJoint>().iter(world).count(), 0);
    assert!(world.get::<DockedShip>(player).is_none());
    assert!(world.get::<DockedPort>(player_port).is_none());
    let hub = world.entity(station);
    assert!(!hub.contains::<StationDocks>());
    assert!(!hub.contains::<DockedStation>());
    assert!(!hub.contains::<DockedAssembly>());
}
