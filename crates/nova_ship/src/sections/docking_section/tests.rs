use avian3d::prelude::*;
use bevy::ecs::system::RunSystemOnce;
use nova_events::prelude::EntityId;
use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

use super::*;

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
