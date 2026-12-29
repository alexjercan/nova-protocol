use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

use super::*;

/// A physics app running only the lance's cycle. Real avian, because the
/// recoil is applied through `Forces` and a hand-built rig cannot stand in
/// for a mass and an inertia tensor.
fn railgun_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.add_systems(FixedUpdate, charge_and_fire_railgun);
    app.add_observer(insert_railgun_section);
    app.finish();
    app
}

/// A ship with one lance, mounted `offset` from the root in the ship's frame.
///
/// The hull block is deliberately at the origin and the gun is placed off it,
/// so a caller can put the bore on the centre of mass or well off it and get
/// the two different recoil answers the mechanic is about.
fn spawn_lance_ship(app: &mut App, config: RailgunSectionConfig, offset: Vec3) -> (Entity, Entity) {
    let ship = app
        .world_mut()
        .spawn((
            Name::new("ship"),
            RigidBody::Dynamic,
            Transform::default(),
            SpaceshipRootMarker,
        ))
        .id();
    app.world_mut().spawn((
        ChildOf(ship),
        Name::new("hull"),
        Transform::default(),
        Collider::cuboid(1.0, 1.0, 1.0),
        ColliderDensity(1.0),
    ));
    let lance = app
        .world_mut()
        .spawn((
            ChildOf(ship),
            Name::new("lance"),
            Transform::from_translation(offset),
            Collider::cuboid(1.0, 1.0, 3.0),
            ColliderDensity(1.0),
            railgun_section(config),
        ))
        .id();
    settle(app);
    (ship, lance)
}

/// Every slug in the world, as its damage budget.
fn slugs(app: &mut App) -> Vec<ProjectileDamage> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&ProjectileDamage, With<RailgunSlugProjectileMarker>>();
    q.iter(world).copied().collect()
}

fn hold_trigger(app: &mut App, lance: Entity, held: bool) {
    **app
        .world_mut()
        .get_mut::<RailgunSectionInput>(lance)
        .expect("the lance carries its trigger") = held;
}

/// The safety is live through the charge, not just at the trigger: a ship
/// that goes safe mid-charge dumps the charge and KEEPS the shell. A lance is
/// one shell per reload cycle, so firing it into a friendly because the
/// safety came on a tick late is the expensive version of the mistake.
#[test]
fn safing_a_ship_mid_charge_dumps_the_charge_and_keeps_the_shell() {
    let mut app = railgun_app();
    let (ship, lance) = spawn_lance_ship(
        &mut app,
        RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            charge_seconds: 0.2,
            ammunition: AmmoCapacity::Limited(1),
            ..default()
        },
        Vec3::NEG_Z * 2.0,
    );
    app.world_mut().entity_mut(ship).insert(WeaponsHot(true));

    hold_trigger(&mut app, lance, true);
    app.update();
    assert!(matches!(
        app.world().get::<RailgunCharge>(lance),
        Some(RailgunCharge::Charging { .. })
    ));

    app.world_mut()
        .get_mut::<WeaponsHot>(ship)
        .expect("a safety")
        .0 = false;
    hold_trigger(&mut app, lance, false);
    for _ in 0..20 {
        app.update();
    }

    assert!(slugs(&mut app).is_empty(), "the safed gun fired nothing");
    assert_eq!(
        app.world().get::<RailgunCharge>(lance),
        Some(&RailgunCharge::Ready),
        "the charge was dumped"
    );
    assert!(
        !app.world()
            .get::<SectionAmmo>(lance)
            .expect("a magazine")
            .is_empty(),
        "the shell is still in the tube"
    );
}
