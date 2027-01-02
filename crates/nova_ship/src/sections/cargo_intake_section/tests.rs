use nova_gameplay::test_support::{settle, test_items, unfinished_integrity_physics_app};

use super::*;

const FACE_Z: f32 = -2.5;
const CAPTURE_GAP: Meters = Meters(1.0);
const APERTURE_WIDTH: Meters = Meters(22.2);

#[derive(Resource, Default)]
struct Takes(Vec<Vec<TakenStack>>);

fn intake_config() -> CargoIntakeSectionConfig {
    CargoIntakeSectionConfig {
        render_mesh: AssetRef::from("intake.glb#Scene0"),
        render_mesh_transform: None,
        canister_mesh: AssetRef::from("canister.glb#Scene0"),
        door_sound: AssetRef::from("door.wav"),
        eject_sound: AssetRef::from("eject.wav"),
        take_sound: AssetRef::from("take.wav"),
        capture_gap: CAPTURE_GAP,
        aperture_width: APERTURE_WIDTH,
        aperture_height: Meters(15.3),
        eject_speed: MetersPerSecond(3.0),
        pull_range: Meters(120.0),
        pull_speed: MetersPerSecond(8.0),
    }
}

/// A headless app with one hull carrying `stock` hull plates in a 400 kg
/// hold and one intake at each hull-local x in `intakes_x`. Returns the app,
/// the ship and the intakes.
fn intakes_app(stock: u32, intakes_x: &[f32]) -> (App, Entity, Vec<Entity>) {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((
        SectionAnimationPlugin,
        NovaRoundPlugin,
        CargoIntakeSectionPlugin { render: false },
    ));
    app.init_resource::<Takes>();
    // Not pulled in by CargoIntakeSectionPlugin itself: only NovaGameplayPlugin
    // owns it in a real app, which this minimal rig never adds.
    app.init_resource::<CargoCanisterIdAllocator>();
    app.add_observer(|taken: On<CargoCanisterTaken>, mut takes: ResMut<Takes>| {
        takes.0.push(taken.stacks.clone());
    });
    app.insert_resource(test_items());
    app.finish();
    let (ship, intakes) = spawn_intake_ship(&mut app, Transform::default(), stock, intakes_x);
    settle(&mut app);
    (app, ship, intakes)
}

/// One hull at `transform` carrying `stock` hull plates in a 400 kg hold,
/// with one intake at each hull-local x in `intakes_x`. Returns the ship and
/// the intakes.
fn spawn_intake_ship(
    app: &mut App,
    transform: Transform,
    stock: u32,
    intakes_x: &[f32],
) -> (Entity, Vec<Entity>) {
    let items = app.world().resource::<GameItems>().clone();
    let ship = app
        .world_mut()
        .spawn((
            Name::new("hull"),
            SpaceshipRootMarker,
            RigidBody::Dynamic,
            transform,
            ShipInventory::new(&items, 400_000, [("base/HullPlate".into(), stock)]),
        ))
        .id();
    app.world_mut().spawn((
        ChildOf(ship),
        Transform::default(),
        Collider::cuboid(1.0, 1.0, 1.0),
        ColliderDensity(1.0),
    ));
    let collider = SectionCollider::Cuboid {
        size: Vec3::new(3.0, 2.0, 1.0),
    };
    let intakes = intakes_x
        .iter()
        .map(|&x| {
            app.world_mut()
                .spawn((
                    ChildOf(ship),
                    Name::new("intake"),
                    Transform::from_xyz(x, 0.0, -2.0),
                    collider,
                    collider.to_collider(),
                    ColliderDensity(1.0),
                    SectionAnimations::new(vec![SectionAnimation {
                        cue: SectionAnimationCue::IntakeDoor,
                        node_prefix: "intake_slat_".to_string(),
                        motion: SectionAnimationMotion::Fold {
                            degrees: 80.0,
                            slat_width: 0.2292,
                            slat_thickness: 0.02,
                        },
                        open_seconds: 1.2,
                        close_seconds: 1.2,
                    }]),
                    cargo_intake_section(intake_config()),
                ))
                .id()
        })
        .collect();
    (ship, intakes)
}

/// A drifting canister of `contents` at `at` with `rotation`, moving at
/// `velocity`.
fn drifting_contents(
    app: &mut App,
    contents: CargoCanister,
    at: Vec3,
    rotation: Quat,
    velocity: Vec3,
) -> Entity {
    let id = app
        .world_mut()
        .resource_mut::<CargoCanisterIdAllocator>()
        .mint();
    app.world_mut()
        .spawn((
            cargo_canister(
                contents,
                Transform::from_translation(at).with_rotation(rotation),
                velocity,
                AssetRef::from("canister.glb#Scene0"),
            ),
            id,
        ))
        .id()
}

/// The canister's stacks as `(item, count)` pairs in id order.
fn contents(app: &App, canister: Entity) -> Vec<(String, u32)> {
    app.world()
        .get::<CargoCanister>(canister)
        .expect("the canister is live")
        .stacks()
        .map(|(item, count)| (item.to_string(), count))
        .collect()
}

/// Every `PickedUp` report on `ship` as `(canister, item, count)`.
fn pickups(app: &App, ship: Entity) -> Vec<(CargoCanisterRuntimeId, String, u32)> {
    app.world()
        .get::<ShipInventoryReports>(ship)
        .expect("a ship carries its reports")
        .0
        .iter()
        .filter_map(|report| match report {
            ShipInventoryReport::PickedUp {
                canister,
                item,
                count,
            } => Some((*canister, item.to_string(), *count)),
            _ => None,
        })
        .collect()
}

fn plates(app: &App, ship: Entity) -> u32 {
    app.world()
        .get::<ShipInventory>(ship)
        .unwrap()
        .count(&"base/HullPlate".into())
}

fn takes(app: &App) -> u32 {
    app.world().resource::<Takes>().0.len() as u32
}

/// A canister centre `gap` in front of the face for an unrotated canister.
fn in_front(gap: f32) -> f32 {
    FACE_Z - CARGO_CANISTER_SIZE.z * 0.5 - gap
}

/// A canister in two intakes' triggers on one ship, with room for only part
/// of it: the first intake takes the plates that fit, and the second, in the
/// same pass, sees the remainder and a full hold. Nothing is taken twice or
/// lost.
#[test]
fn two_intakes_on_one_ship_share_its_holds_room() {
    let (mut app, ship, _) = intakes_app(38, &[-1.5, 1.5]);
    let items = app.world().resource::<GameItems>().clone();
    let mut mixed = CargoCanister::new(&items, &"base/HullPlate".into(), 4);
    mixed.add(&items, &"base/RailSlug".into(), 1);
    let canister = drifting_contents(
        &mut app,
        mixed,
        Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    let id = *app.world().get::<CargoCanisterRuntimeId>(canister).unwrap();

    for _ in 0..120 {
        app.update();
    }
    assert_eq!(plates(&app, ship), 40);
    assert_eq!(takes(&app), 1);
    assert_eq!(pickups(&app, ship), [(id, "base/HullPlate".to_string(), 2)]);
    assert_eq!(
        contents(&app, canister),
        [
            ("base/HullPlate".to_string(), 2),
            ("base/RailSlug".to_string(), 1)
        ]
    );
}

#[test]
fn readiness_orders_by_ship_section_and_canister_ids_after_entity_order_changes() {
    let expected: Vec<_> = [
        ("alpha", "port"),
        ("alpha", "starboard"),
        ("beta", "port"),
        ("beta", "starboard"),
    ]
    .into_iter()
    .flat_map(|(ship, section)| [(ship, section, 0), (ship, section, 1)])
    .collect();

    for reverse in [false, true] {
        let (mut app, first_ship, first_intakes) = intakes_app(0, &[-1.5, 1.5]);
        let (second_ship, second_intakes) = spawn_intake_ship(
            &mut app,
            Transform::from_xyz(50.0, 0.0, 0.0),
            0,
            &[-1.5, 1.5],
        );
        let mut ship_ids = ["alpha", "beta"];
        let mut section_ids = ["port", "starboard"];
        let mut canister_ids = [0, 1];
        if reverse {
            ship_ids.reverse();
            section_ids.reverse();
            canister_ids.reverse();
        }
        for ((ship, intakes), ship_id) in
            [(first_ship, first_intakes), (second_ship, second_intakes)]
                .into_iter()
                .zip(ship_ids)
        {
            app.world_mut()
                .entity_mut(ship)
                .insert(EntityId::new(ship_id));
            for (intake, section_id) in intakes.into_iter().zip(section_ids) {
                app.world_mut()
                    .entity_mut(intake)
                    .insert(EntityId::new(section_id));
            }
        }

        let items = app.world().resource::<GameItems>().clone();
        for (height, id) in [30.0, 40.0].into_iter().zip(canister_ids) {
            let canister = drifting_contents(
                &mut app,
                CargoCanister::new(&items, &"base/HullPlate".into(), 1),
                Vec3::new(0.0, height, -10.0),
                Quat::IDENTITY,
                Vec3::ZERO,
            );
            app.world_mut()
                .entity_mut(canister)
                .insert(CargoCanisterRuntimeId(id));
        }
        settle(&mut app);

        let world = app.world();
        let readiness = world.resource::<CargoPickupReadiness>();
        let pairs: Vec<_> = readiness
            .pairs
            .iter()
            .map(|pair| {
                (
                    world.get::<EntityId>(pair.ship).unwrap().0.as_str(),
                    world.get::<EntityId>(pair.intake).unwrap().0.as_str(),
                    world
                        .get::<CargoCanisterRuntimeId>(pair.canister)
                        .unwrap()
                        .0,
                )
            })
            .collect();
        assert_eq!(pairs, expected, "reversed entity order={reverse}");
    }
}
