//! The intake's contract: what it takes, what it refuses, and what it drops.
//!
//! Real avian, because a take is avian's own sensor contact. Every fixture is
//! one hull, at rest at the origin until a canister hits it, with an intake
//! mounted 2 units down its -Z, so the door face is the hull-local plane
//! z = -2.5 and the trigger fills the capture gap in front of it.

use std::{collections::BTreeMap, f32::consts::FRAC_1_SQRT_2};

use bevy::ecs::system::RunSystemOnce;
use nova_gameplay::test_support::{settle, test_items, unfinished_integrity_physics_app};

use super::*;

/// The door face plane of the fixture intake, hull-local, in world units.
const FACE_Z: f32 = -2.5;
const CAPTURE_GAP: Meters = Meters(1.0);
const APERTURE_WIDTH: Meters = Meters(22.2);
/// Frames a pull may take before a test calls it hung: a cap that names a
/// hang, not a budget.
const PULL_FRAME_CAP: usize = 2_000;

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

/// Rebuild `frozen` as a live canister through [`thaw_canister`].
fn thaw(app: &mut App, frozen: FrozenCanister, transform: Transform, velocity: Vec3) -> Entity {
    let mut commands = app.world_mut().commands();
    let mut entity = commands.spawn_empty();
    thaw_canister(&mut entity, frozen, transform, velocity);
    let entity = entity.id();
    app.world_mut().flush();
    entity
}

/// Every [`CargoCanisterTaken`] that fired, as its stacks.
#[derive(Resource, Default)]
struct Takes(Vec<Vec<TakenStack>>);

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

/// [`intakes_app`] with one intake on the hull's centre line.
fn intake_app(stock: u32) -> (App, Entity, Entity) {
    let (app, ship, intakes) = intakes_app(stock, &[0.0]);
    (app, ship, intakes[0])
}

/// A drifting canister of `count` hull plates at `at` with `rotation`,
/// moving at `velocity`.
fn drifting_canister(
    app: &mut App,
    count: u32,
    at: Vec3,
    rotation: Quat,
    velocity: Vec3,
) -> Entity {
    let items = app.world().resource::<GameItems>().clone();
    let contents = CargoCanister::new(&items, &"base/HullPlate".into(), count);
    drifting_contents(app, contents, at, rotation, velocity)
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

/// Update until `canister` is gone, at most `frames` times. Returns whether
/// it went.
fn run_until_gone(app: &mut App, canister: Entity, frames: u32) -> bool {
    for _ in 0..frames {
        if app.world().get_entity(canister).is_err() {
            return true;
        }
        app.update();
    }
    app.world().get_entity(canister).is_err()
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

fn door(app: &App, intake: Entity) -> f32 {
    app.world()
        .get::<SectionAnimations>(intake)
        .unwrap()
        .cue_progress(SectionAnimationCue::IntakeDoor)
        .unwrap()
}

fn canisters(app: &mut App) -> Vec<(Entity, CargoCanister, Vec3)> {
    let world = app.world_mut();
    let mut q = world.query::<(Entity, &CargoCanister, &Position)>();
    q.iter(world)
        .map(|(entity, canister, position)| (entity, canister.clone(), position.0))
        .collect()
}

/// A canister centre `gap` in front of the face for an unrotated canister.
fn in_front(gap: f32) -> f32 {
    FACE_Z - CARGO_CANISTER_SIZE.z * 0.5 - gap
}

#[test]
fn a_canister_in_the_trigger_is_taken_whatever_its_velocity() {
    let capture_gap = CAPTURE_GAP.to_engine();
    let cases = [
        (
            "drifting away inside the trigger",
            Vec3::new(0.0, 0.0, in_front(capture_gap * 0.5)),
            Vec3::new(0.0, 0.0, -0.05),
        ),
        (
            "at rest inside the trigger",
            Vec3::new(0.0, 0.0, in_front(capture_gap * 0.5)),
            Vec3::ZERO,
        ),
        (
            "closing at 0.5 m/s",
            Vec3::new(0.0, 0.0, in_front(0.3)),
            Vec3::new(0.0, 0.0, 0.05),
        ),
        (
            "closing at 20 m/s",
            Vec3::new(0.0, 0.0, in_front(1.5)),
            Vec3::new(0.0, 0.0, 2.0),
        ),
        (
            "closing at 200 m/s",
            Vec3::new(0.0, 0.0, in_front(1.5)),
            Vec3::new(0.0, 0.0, 20.0),
        ),
        (
            "crossing the face at 200 m/s",
            Vec3::new(-3.0, 0.0, in_front(capture_gap * 0.5)),
            Vec3::new(20.0, 0.0, 0.0),
        ),
    ];
    let missed: Vec<_> = cases
        .into_iter()
        .filter(|&(_, at, velocity)| {
            let (mut app, ship, _) = intake_app(12);
            let canister = drifting_canister(&mut app, 4, at, Quat::IDENTITY, velocity);
            !(run_until_gone(&mut app, canister, 600)
                && plates(&app, ship) == 16
                && takes(&app) == 1)
        })
        .map(|(case, ..)| case)
        .collect();
    assert!(missed.is_empty(), "not taken whole once: {missed:?}");
}

#[test]
fn a_rotated_canister_whose_corner_reaches_the_trigger_is_taken() {
    let (mut app, ship, _) = intake_app(12);
    // Yawed 45 degrees, the canister's leading corner (nearest the face) is
    // (x - z) / sqrt 2 of its half size behind its centre across the face.
    // That corner enters the trigger just inside the aperture edge; the rest
    // of the footprint hangs over the frame.
    let half = CARGO_CANISTER_SIZE * 0.5;
    let leading = (half.x - half.z) * FRAC_1_SQRT_2;
    let footprint = (half.x + half.z) * FRAC_1_SQRT_2;
    let centre_x = APERTURE_WIDTH.to_engine() * 0.5 - 0.05 + leading;
    assert!(centre_x + footprint > APERTURE_WIDTH.to_engine() * 0.5 + 0.5);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(centre_x, 0.3, FACE_Z - footprint - 0.5),
        Quat::from_rotation_y(core::f32::consts::FRAC_PI_4),
        Vec3::new(0.0, 0.0, 0.3),
    );

    assert!(
        run_until_gone(&mut app, canister, 400),
        "the canister was never taken"
    );
    assert_eq!(plates(&app, ship), 16);
}

#[test]
fn the_door_does_not_gate_a_take() {
    let (mut app, ship, intake) = intake_app(12);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );

    assert!(run_until_gone(&mut app, canister, 400));
    assert_eq!(plates(&app, ship), 16);
    let progress = door(&app, intake);
    assert!(
        progress < 1.0,
        "taken only once the door was open: {progress}"
    );
    // With nothing in front of it the door shuts again.
    for _ in 0..120 {
        app.update();
    }
    assert_eq!(door(&app, intake), 0.0);
}

#[test]
fn a_canister_in_two_triggers_is_taken_once() {
    // Side by side, the two apertures leave a 0.78 unit gap on the hull's
    // centre line, which a lengthwise canister there spans into both.
    let (mut app, ship, _) = intakes_app(12, &[-1.5, 1.5]);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );

    assert!(run_until_gone(&mut app, canister, 400));
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(plates(&app, ship), 16);
    assert_eq!(takes(&app), 1);
}

/// The contact rule alone: a pull that reaches no further than the trigger
/// leaves each canister on its own course into the frame or the hull.
#[test]
fn a_canister_striking_the_frame_or_hull_outside_the_trigger_is_not_taken() {
    let (mut app, ship, intake) = intake_app(12);
    app.world_mut()
        .entity_mut(intake)
        .insert(CargoIntakeSectionConfigHelper(CargoIntakeSectionConfig {
            pull_range: Meters(1.01),
            ..intake_config()
        }));
    // Square on, its near face spans x 1.28 to 2.22: clear of the 1.11 unit
    // half aperture, and over the frame up to the collider's 1.5 edge.
    let frame = drifting_canister(
        &mut app,
        4,
        Vec3::new(1.75, 0.0, in_front(0.5)),
        Quat::IDENTITY,
        Vec3::new(0.0, 0.0, 0.3),
    );
    // Into the hull's back, far from the door.
    let hull = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, 1.0),
        Quat::IDENTITY,
        Vec3::new(0.0, 0.0, -0.3),
    );

    for _ in 0..240 {
        app.update();
    }
    for (canister, closing) in [(frame, Vec3::Z), (hull, Vec3::NEG_Z)] {
        let velocity = app.world().get::<LinearVelocity>(canister).unwrap().0;
        assert!(
            velocity.dot(closing) < 0.15,
            "{canister:?} never struck the ship: {velocity}"
        );
    }
    assert_eq!(plates(&app, ship), 12);
    assert_eq!(takes(&app), 0);
}

#[test]
fn a_round_crosses_the_trigger_and_hits_the_intake() {
    let (mut app, _, intake) = intake_app(12);
    app.world_mut()
        .entity_mut(intake)
        .insert(Health::new(100.0));
    settle(&mut app);

    let round = app
        .world_mut()
        .spawn((
            Name::new("bullet"),
            TurretBulletProjectileMarker,
            Transform::from_xyz(0.0, 0.0, -8.0),
            RoundVelocity(Vec3::Z * 100.0),
            ProjectileDamage::new(10.0, DamageType::Kinetic),
        ))
        .id();
    for _ in 0..20 {
        app.update();
    }

    assert!(app.world().get_entity(round).is_err(), "the round flew on");
    let health = app.world().get::<Health>(intake).unwrap().current;
    assert!(health < 100.0, "the intake took no hit: {health}");
}

#[test]
fn published_pickup_readiness_matches_the_take() {
    let (mut app, ship, intake) = intake_app(12);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    app.update();
    let pair = app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .find(|pair| pair.intake == intake && pair.canister == canister)
        .copied()
        .unwrap();
    assert_eq!(pair.ship, ship);
    // The HUD recomputes the face from the intake's rendered pose; on the
    // settled fixture that is the -Z face the trigger sits on.
    let intake_pose = app.world().get::<GlobalTransform>(intake).unwrap();
    let (face, normal) = cargo_intake_face(
        intake_pose.translation(),
        intake_pose.rotation(),
        *app.world().get::<SectionCollider>(intake).unwrap(),
    );
    assert!((face - Vec3::new(0.0, 0.0, FACE_Z)).length() < 0.01);
    assert!((normal - Vec3::NEG_Z).length() < 1e-5);

    // The candidate is ready only on the pass that takes it.
    let mut frames = 0;
    while app.world().get_entity(canister).is_ok() {
        assert!(app
            .world()
            .resource::<CargoPickupReadiness>()
            .pairs
            .iter()
            .all(|pair| pair.canister != canister || !pair.ready));
        app.update();
        frames += 1;
        assert!(frames < 200, "the canister was never taken");
    }
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.canister == canister && pair.ready));
    assert_eq!(plates(&app, ship), 16);

    // A distant candidate still gets a pair, but it is not ready.
    let far = drifting_canister(
        &mut app,
        1,
        Vec3::new(0.0, 0.0, in_front(8.0)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    app.update();
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.canister == far && pair.in_reach && !pair.ready));
}

#[test]
fn zero_health_destroys_canister_and_loses_its_stock() {
    let (mut app, ship, _) = intake_app(12);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, in_front(4.0)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    assert_eq!(app.world().get::<Health>(canister).unwrap().current, 20.0);
    app.world_mut().trigger(HealthApplyDamage {
        entity: canister,
        source: None,
        amount: 20.0,
    });
    app.update();
    assert!(app.world().get_entity(canister).is_err());
    assert_eq!(plates(&app, ship), 12);
}

/// A hold with room for two of four plates takes two through the real
/// trigger contact. The other two stay in the same canister entity under the
/// same id, through a freeze and a thaw, until room opens for them.
#[test]
fn a_canister_heavier_than_the_free_room_gives_up_the_whole_items_that_fit() {
    let (mut app, ship, intake) = intake_app(38);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    let id = *app.world().get::<CargoCanisterRuntimeId>(canister).unwrap();

    for _ in 0..120 {
        app.update();
    }
    assert_eq!(plates(&app, ship), 40, "the two that fit are taken");
    assert_eq!(takes(&app), 1);
    assert_eq!(
        app.world().resource::<Takes>().0[0],
        [TakenStack {
            item: "base/HullPlate".into(),
            count: 2,
            hold_total: 40
        }],
        "the take reports the count moved and the post-transfer hold count"
    );
    assert_eq!(pickups(&app, ship), [(id, "base/HullPlate".to_string(), 2)]);
    assert_eq!(
        contents(&app, canister),
        [("base/HullPlate".to_string(), 2)]
    );
    assert_eq!(
        app.world().get::<CargoCanisterRuntimeId>(canister),
        Some(&id)
    );
    assert_eq!(door(&app, intake), 0.0, "a full hold shuts the door");
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.canister == canister && !pair.ready));

    // The remainder freezes and thaws as itself.
    let frozen = freeze_canister(app.world(), canister).expect("a drifting canister freezes");
    assert_eq!(frozen.id(), id);
    let items = app.world().resource::<GameItems>().clone();
    assert_eq!(frozen.contents().total_mass_g(&items), 20_000);
    app.world_mut().entity_mut(canister).despawn();
    let at = Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5));
    let thawed = thaw(
        &mut app,
        frozen,
        Transform::from_translation(at),
        Vec3::ZERO,
    );

    app.world_mut()
        .get_mut::<ShipInventory>(ship)
        .unwrap()
        .remove(&"base/HullPlate".into(), 2);
    assert!(
        run_until_gone(&mut app, thawed, 120),
        "the rest was never taken"
    );
    assert_eq!(plates(&app, ship), 40);
    assert_eq!(takes(&app), 2);
    assert_eq!(
        pickups(&app, ship),
        [
            (id, "base/HullPlate".to_string(), 2),
            (id, "base/HullPlate".to_string(), 2)
        ]
    );
}

#[test]
fn a_full_hold_takes_nothing_and_keeps_the_door_shut() {
    let (mut app, ship, intake) = intake_app(40);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );

    for _ in 0..120 {
        app.update();
    }
    assert_eq!(door(&app, intake), 0.0, "the door stays shut for it");
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.canister == canister && !pair.ready));
    assert_eq!(plates(&app, ship), 40);
    assert_eq!(takes(&app), 0);
    assert!(pickups(&app, ship).is_empty());
    assert_eq!(
        contents(&app, canister),
        [("base/HullPlate".to_string(), 4)]
    );

    let id = *app.world().get::<CargoCanisterRuntimeId>(canister).unwrap();
    let frozen = freeze_canister(app.world(), canister).expect("a refused canister freezes");
    assert_eq!(frozen.id(), id);
    app.world_mut().entity_mut(canister).despawn();
    let thawed = thaw(
        &mut app,
        frozen,
        Transform::from_translation(Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5))),
        Vec3::ZERO,
    );
    for _ in 0..120 {
        app.update();
    }
    assert_eq!(app.world().get::<CargoCanisterRuntimeId>(thawed), Some(&id));
    assert_eq!(contents(&app, thawed), [("base/HullPlate".to_string(), 4)]);
    assert_eq!(plates(&app, ship), 40);
    assert_eq!(takes(&app), 0);
    assert!(pickups(&app, ship).is_empty());
    assert_eq!(door(&app, intake), 0.0);
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.canister == thawed && !pair.ready));
}

#[test]
fn pickup_waits_until_an_overweight_hold_has_room_for_a_whole_item() {
    let (mut app, ship, _) = intake_app(40);
    let plate = ItemDesignId::from("base/HullPlate");
    let tuned = GameItems::new(app.world().resource::<GameItems>().iter().cloned().map(
        |mut design| {
            if design.id == plate {
                design.mass_g = 15_000;
            }
            design
        },
    ));
    app.insert_resource(tuned);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    assert!(!run_until_gone(&mut app, canister, 30));
    assert_eq!(plates(&app, ship), 40);
    assert_eq!(contents(&app, canister), [(plate.to_string(), 4)]);
    assert!(pickups(&app, ship).is_empty());

    app.world_mut()
        .get_mut::<ShipInventory>(ship)
        .unwrap()
        .remove(&plate, 14);
    assert!(!run_until_gone(&mut app, canister, 30));
    assert_eq!(plates(&app, ship), 26);
    assert_eq!(contents(&app, canister), [(plate.to_string(), 4)]);

    app.world_mut()
        .get_mut::<ShipInventory>(ship)
        .unwrap()
        .remove(&plate, 4);
    assert!(run_until_gone(&mut app, canister, 120));
    assert_eq!(plates(&app, ship), 26);
    assert_eq!(takes(&app), 1);
}

/// With 10 kg free, a 20 kg slug canister cannot give up an item, but a
/// one-plate canister beside it can: the door opens for that one and pulls
/// only it, and the slug canister stays where it was through the open door.
#[test]
fn a_canister_the_hold_cannot_take_is_not_pulled_through_an_open_door() {
    let (mut app, ship, intake) = intake_app(39);
    let items = app.world().resource::<GameItems>().clone();
    let oversized_at = Vec3::new(-1.0, 0.0, -4.5);
    let oversized = drifting_contents(
        &mut app,
        CargoCanister::new(&items, &"base/RailSlug".into(), 1),
        oversized_at,
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    let fitting = drifting_canister(
        &mut app,
        1,
        Vec3::new(1.0, 0.0, -4.5),
        Quat::IDENTITY,
        Vec3::ZERO,
    );

    let mut opened = false;
    for _ in 0..PULL_FRAME_CAP {
        app.update();
        opened |= door(&app, intake) == 1.0;
        let at = app.world().get::<Position>(oversized).unwrap().0;
        assert!(
            at.distance(oversized_at) < 1e-4,
            "the canister that does not fit moved: {at}"
        );
        if app.world().get_entity(fitting).is_err() {
            break;
        }
    }
    assert!(opened, "the door opened for the fitting one");
    assert!(
        app.world().get_entity(fitting).is_err(),
        "the fitting one was never pulled in"
    );
    assert_eq!(plates(&app, ship), 40);
    assert_eq!(takes(&app), 1);
    assert!(app.world().get_entity(oversized).is_ok());
}

/// A canister at rest just inside the pull range, off the axis, is pulled
/// from the first tick, while the door is still opening: it closes on the
/// trigger every frame at no more than the pull speed and is taken. Without
/// the pull it would never move.
#[test]
fn a_canister_at_the_pull_range_edge_is_pulled_before_the_door_is_fully_open() {
    let (mut app, ship, intake) = intake_app(12);
    let face = Vec3::new(0.0, 0.0, FACE_Z);
    let reach = intake_config().pull_range.to_engine();
    let start = face + Vec3::new(0.3, 0.2, -1.0).normalize() * (reach - 0.05);
    let canister = drifting_canister(&mut app, 4, start, Quat::IDENTITY, Vec3::ZERO);
    let trigger = Vec3::new(0.0, 0.0, FACE_Z - CAPTURE_GAP.to_engine() * 0.5);
    let pull_speed = intake_config().pull_speed.to_engine();

    let mut last = start.distance(trigger);
    let mut pulled_while_opening = false;
    let mut published_in_reach = false;
    for _ in 0..PULL_FRAME_CAP {
        app.update();
        let Some(at) = app.world().get::<Position>(canister).map(|at| at.0) else {
            break;
        };
        published_in_reach |= app
            .world()
            .resource::<CargoPickupReadiness>()
            .pairs
            .iter()
            .any(|pair| pair.canister == canister && pair.in_reach);
        let distance = at.distance(trigger);
        if door(&app, intake) < 1.0 && distance < start.distance(trigger) - 1e-3 {
            pulled_while_opening = true;
        }
        let ship_velocity = app.world().get::<LinearVelocity>(ship).unwrap().0;
        let velocity = app.world().get::<LinearVelocity>(canister).unwrap().0;
        assert!(
            (velocity - ship_velocity).length() <= pull_speed + 1e-3,
            "pulled faster than the pull speed: {velocity}"
        );
        assert!(
            distance <= last + 1e-4,
            "it fell back from the trigger: {last} -> {distance}"
        );
        last = distance;
    }
    assert!(published_in_reach, "the pass published it in reach");
    assert!(
        pulled_while_opening,
        "it was pulled before the door was fully open"
    );
    assert!(
        app.world().get_entity(canister).is_err(),
        "the pulled canister was never taken"
    );
    assert_eq!(plates(&app, ship), 16);
    assert_eq!(takes(&app), 1);
}

/// A canister just past the pull range, and one well inside it but behind
/// the face plane, beside the hull: neither is in reach, neither moves, and
/// the door stays shut though the hold has room for both.
#[test]
fn a_canister_past_the_pull_range_or_behind_the_face_is_not_pulled() {
    let (mut app, ship, intake) = intake_app(12);
    let face = Vec3::new(0.0, 0.0, FACE_Z);
    let reach = intake_config().pull_range.to_engine();
    let past_at = face + Vec3::new(0.3, 0.2, -1.0).normalize() * (reach + 0.05);
    let behind_at = Vec3::new(5.0, 0.0, FACE_Z + 1.0);
    let past = drifting_canister(&mut app, 1, past_at, Quat::IDENTITY, Vec3::ZERO);
    let behind = drifting_canister(&mut app, 1, behind_at, Quat::IDENTITY, Vec3::ZERO);

    for _ in 0..240 {
        app.update();
        assert_eq!(door(&app, intake), 0.0, "the door stays shut");
    }
    for (canister, start) in [(past, past_at), (behind, behind_at)] {
        let at = app.world().get::<Position>(canister).unwrap().0;
        assert!(at.distance(start) < 1e-4, "{canister:?} moved: {at}");
        assert!(app
            .world()
            .resource::<CargoPickupReadiness>()
            .pairs
            .iter()
            .any(|pair| pair.canister == canister && !pair.in_reach));
    }
    assert_eq!(plates(&app, ship), 12);
    assert_eq!(takes(&app), 0);
}

/// A full hold keeps the door shut and pulls nothing: a canister at rest
/// 30 m out, in reach, stays where it is.
#[test]
fn a_canister_a_full_hold_cannot_take_is_not_pulled() {
    let (mut app, ship, intake) = intake_app(40);
    let start = Vec3::new(1.0, 0.5, FACE_Z - 3.0);
    let canister = drifting_canister(&mut app, 4, start, Quat::IDENTITY, Vec3::ZERO);

    for _ in 0..240 {
        app.update();
        assert_eq!(door(&app, intake), 0.0, "the door stays shut");
    }
    let at = app.world().get::<Position>(canister).unwrap().0;
    assert!(at.distance(start) < 1e-4, "it moved: {at}");
    assert_eq!(
        app.world().get::<LinearVelocity>(canister).unwrap().0,
        Vec3::ZERO
    );
    assert_eq!(plates(&app, ship), 40);
    assert_eq!(takes(&app), 0);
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

/// Two ships face to face, each with room for two plates, touch one
/// four-plate canister in the same pass: the first intake in entity order
/// takes two, the second takes the two left, and the canister goes. No item
/// is taken twice.
#[test]
fn two_ships_touching_one_canister_split_it_without_taking_an_item_twice() {
    let (mut app, first, _) = intakes_app(38, &[0.0]);
    let centre = in_front(CAPTURE_GAP.to_engine() * 0.5);
    // Turned to face the first ship's door across the canister, its own
    // trigger reaches the canister's far side.
    let (second, _) = spawn_intake_ship(
        &mut app,
        Transform::from_xyz(0.0, 0.0, 2.0 * centre)
            .with_rotation(Quat::from_rotation_y(core::f32::consts::PI)),
        38,
        &[0.0],
    );
    settle(&mut app);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, centre),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    let id = *app.world().get::<CargoCanisterRuntimeId>(canister).unwrap();

    assert!(
        run_until_gone(&mut app, canister, 120),
        "the canister was never emptied"
    );
    for _ in 0..4 {
        app.update();
    }
    assert_eq!((plates(&app, first), plates(&app, second)), (40, 40));
    assert_eq!(takes(&app), 2);
    for ship in [first, second] {
        assert_eq!(pickups(&app, ship), [(id, "base/HullPlate".to_string(), 2)]);
    }
}

#[test]
fn an_ejected_canister_leaves_without_being_taken_back() {
    let (mut app, ship, intake) = intake_app(8);
    let items = app.world().resource::<GameItems>().clone();
    app.world_mut()
        .entity_mut(intake)
        .insert(CargoIntakeEjectionQueue(VecDeque::from([
            CargoCanister::new(&items, &"base/HullPlate".into(), 4),
        ])));

    // The ejection waits for the door, then leaves across the face.
    let hull_plate = "base/HullPlate".into();
    let mut frames = 0;
    let (canister, birth) = loop {
        app.update();
        frames += 1;
        assert!(frames < 200, "the ejection never left");
        if let Some((entity, held, position)) = canisters(&mut app).first() {
            assert_eq!(door(&app, intake), 1.0, "it left through an open door");
            assert_eq!(held.stacks().collect::<Vec<_>>(), [(&hull_plate, 4)]);
            break (*entity, *position);
        }
    };
    assert!(app
        .world()
        .get::<CargoIntakeEjectionQueue>(intake)
        .is_none());
    let born_at = in_front(CAPTURE_GAP.to_engine() + CARGO_CANISTER_CLEARANCE);
    assert!(
        (birth.z - born_at).abs() < 0.01 && birth.x.abs() < 1e-3,
        "born just past the trigger: {birth}"
    );

    for _ in 0..180 {
        app.update();
    }
    let position = app.world().get::<Position>(canister).unwrap().0;
    assert!(position.z < birth.z - 0.5, "it never left: {position}");
    assert_eq!(plates(&app, ship), 8);
    assert_eq!(takes(&app), 0);
    assert_eq!(
        door(&app, intake),
        0.0,
        "a drop in reach does not hold the door open"
    );

    // Still inside the pull range, it keeps its jettison mark through a
    // freeze and thaw, so a Load does not pull it back either.
    assert!(app
        .world()
        .get::<CargoCanisterJettisoned>(canister)
        .is_some());
    let velocity = app.world().get::<LinearVelocity>(canister).unwrap().0;
    let frozen = freeze_canister(app.world(), canister).expect("a drifting canister freezes");
    app.world_mut().entity_mut(canister).despawn();
    let thawed = thaw(
        &mut app,
        frozen,
        Transform::from_translation(position),
        velocity,
    );
    assert!(app.world().get::<CargoCanisterJettisoned>(thawed).is_some());
    for _ in 0..120 {
        app.update();
    }
    assert_eq!(takes(&app), 0, "the thawed drop was pulled back");
}

#[test]
fn speculative_ejection_contact_is_refused_until_actual_reentry() {
    let (mut app, ship, intake) = intake_app(8);
    let items = app.world().resource::<GameItems>().clone();
    app.world_mut().get_mut::<LinearVelocity>(ship).unwrap().0 = Vec3::NEG_Z * 3.0;
    app.world_mut()
        .entity_mut(intake)
        .insert(CargoIntakeEjectionQueue(VecDeque::from([
            CargoCanister::new(&items, &"base/HullPlate".into(), 4),
        ])));

    let mut frames = 0;
    let canister = loop {
        app.update();
        frames += 1;
        assert!(frames < 200, "the ejection never left");
        if let Some((entity, ..)) = canisters(&mut app).first() {
            break *entity;
        }
    };
    let trigger = app.world().get::<CargoIntakeTrigger>(intake).unwrap().0;
    let (_, speculative) = app
        .world()
        .resource::<ContactGraph>()
        .get(trigger, canister)
        .expect("ejected canister has a speculative contact");
    assert!(speculative.is_touching());
    let deepest = speculative
        .manifolds
        .iter()
        .flat_map(|manifold| &manifold.points)
        .map(|point| point.penetration)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        deepest.is_finite() && deepest < 0.0,
        "separated contact: {deepest}"
    );
    app.update();
    assert!(app.world().get_entity(canister).is_ok());
    assert_eq!(plates(&app, ship), 8);
    assert_eq!(takes(&app), 0);
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.intake == intake && pair.canister == canister && !pair.ready));

    // Move the same ship back toward its dropped canister. No origin ban may
    // prevent a real return through this intake.
    app.world_mut()
        .entity_mut(ship)
        .insert(ConstantLinearAcceleration(Vec3::NEG_Z));
    let mut overlapped = false;
    for _ in 0..180 {
        if let Some((_, contact)) = app
            .world()
            .resource::<ContactGraph>()
            .get(trigger, canister)
        {
            overlapped |= contact
                .manifolds
                .iter()
                .any(|manifold| manifold.points.iter().any(|point| point.penetration >= 0.0));
        }
        app.update();
        if app.world().get_entity(canister).is_err() {
            break;
        }
        assert_eq!(plates(&app, ship), 8);
        assert_eq!(takes(&app), 0);
    }
    assert!(overlapped, "the canister never intersected the trigger");
    assert!(
        app.world().get_entity(canister).is_err(),
        "actual reentry was refused"
    );
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.intake == intake && pair.canister == canister && pair.ready));
    assert_eq!(plates(&app, ship), 12);
    assert_eq!(takes(&app), 1);
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(plates(&app, ship), 12);
    assert_eq!(takes(&app), 1);
}

/// The item counts held by live canisters and by `intake`'s queue.
fn queued_and_drifting(app: &mut App, intake: Entity) -> BTreeMap<ItemDesignId, u32> {
    let mut held = BTreeMap::new();
    let queued = app
        .world()
        .get::<CargoIntakeEjectionQueue>(intake)
        .map_or(Vec::new(), |queue| queue.0.iter().cloned().collect());
    let drifting = canisters(app).into_iter().map(|(_, canister, _)| canister);
    for canister in queued.into_iter().chain(drifting) {
        for (item, count) in canister.stacks() {
            *held.entry(item.clone()).or_default() += count;
        }
    }
    held
}

#[test]
fn queued_canisters_leave_in_order_through_an_open_door_once_each_birth_point_clears() {
    let (mut app, ship, intake) = intake_app(8);
    let items = app.world().resource::<GameItems>().clone();
    let queued = [
        CargoCanister::new(&items, &"base/Torpedo".into(), 1),
        CargoCanister::new(&items, &"base/RailSlug".into(), 10),
        CargoCanister::new(&items, &"base/PdcRound".into(), 1_000),
    ];

    // The interface pauses virtual time: a queue confirmed then waits.
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    app.world_mut()
        .entity_mut(intake)
        .insert(CargoIntakeEjectionQueue(VecDeque::from(queued.clone())));
    let expected = queued_and_drifting(&mut app, intake);
    for _ in 0..120 {
        app.update();
    }
    assert!(canisters(&mut app).is_empty(), "nothing left while paused");
    assert_eq!(door(&app, intake), 0.0);
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();

    // Each canister leaves front first while the door stays open, once the
    // last has drifted clear of the birth point.
    let mut left: Vec<(Entity, CargoCanister)> = Vec::new();
    let mut minted = Vec::new();
    let mut frames = 0;
    while left.len() < queued.len() {
        app.update();
        frames += 1;
        assert!(frames < 2_000, "the queue stalled after {}", left.len());
        let born: Vec<_> = canisters(&mut app)
            .into_iter()
            .filter(|(entity, ..)| left.iter().all(|(seen, _)| seen != entity))
            .collect();
        assert!(born.len() <= 1, "two canisters left in one frame");
        if let Some((entity, canister, _)) = born.into_iter().next() {
            let id = app
                .world()
                .get::<CargoCanisterRuntimeId>(entity)
                .expect("each jettisoned canister has a runtime id")
                .0;
            assert!(!minted.contains(&id), "jettison reused canister id {id}");
            minted.push(id);
            assert_eq!(door(&app, intake), 1.0, "it left through an open door");
            left.push((entity, canister));
            let waiting = app
                .world()
                .get::<CargoIntakeEjectionQueue>(intake)
                .map_or(0, |queue| queue.0.len());
            assert_eq!(waiting, queued.len() - left.len());
        }
        assert_eq!(queued_and_drifting(&mut app, intake), expected);
    }
    assert_eq!(
        left.into_iter()
            .map(|(_, canister)| canister)
            .collect::<Vec<_>>(),
        queued
    );
    assert_eq!(plates(&app, ship), 8, "the hold never changed");
}

/// An item only the content catalog defines, with no engine code naming it,
/// is taken by the real avian intake sensor into the hold.
#[test]
fn a_canister_of_a_catalog_only_item_is_taken_into_the_hold() {
    let fixture = ItemDesign {
        id: ItemDesignId::from("fixture_core"),
        name: "Fixture core".into(),
        about: "A catalog-only item for tests.".into(),
        category: ItemCategoryType::Parts,
        mass_g: 5_000,
        target_price_cr: 52,
    };
    let fixture_id = ItemDesignId::from("fixture_core");
    // One plate, because a stock stack may not be zero.
    let (mut app, ship, _intake) = intake_app(1);
    app.insert_resource(GameItems::new(
        test_items().iter().cloned().chain([fixture]),
    ));
    let catalog = app.world().resource::<GameItems>().clone();
    let id = app
        .world_mut()
        .resource_mut::<CargoCanisterIdAllocator>()
        .mint();
    let canister = app
        .world_mut()
        .spawn((
            cargo_canister(
                CargoCanister::new(&catalog, &fixture_id, 3),
                Transform::from_xyz(0.0, 0.0, in_front(CAPTURE_GAP.to_engine() * 0.5)),
                Vec3::ZERO,
                AssetRef::from("canister.glb#Scene0"),
            ),
            id,
        ))
        .id();

    assert!(run_until_gone(&mut app, canister, 600));
    assert_eq!(takes(&app), 1);
    let hold = app.world().get::<ShipInventory>(ship).unwrap();
    assert_eq!(hold.count(&fixture_id), 3);
    assert_eq!(hold.used_g(&catalog), 25_000);
    assert_eq!(plates(&app, ship), 1);
}

#[test]
fn a_despawned_intake_loses_its_waiting_canisters() {
    let (mut app, ship, intake) = intake_app(8);
    let items = app.world().resource::<GameItems>().clone();
    app.world_mut()
        .entity_mut(intake)
        .insert(CargoIntakeEjectionQueue(VecDeque::from([
            CargoCanister::new(&items, &"base/HullPlate".into(), 4),
            CargoCanister::new(&items, &"base/HullPlate".into(), 3),
        ])));
    let mut frames = 0;
    while canisters(&mut app).is_empty() {
        app.update();
        frames += 1;
        assert!(frames < 200, "the first canister never left");
    }

    app.world_mut().entity_mut(intake).despawn();
    for _ in 0..600 {
        app.update();
    }
    let left: Vec<_> = canisters(&mut app)
        .into_iter()
        .map(|(_, canister, _)| canister)
        .collect();
    assert_eq!(
        left,
        [CargoCanister::new(&items, &"base/HullPlate".into(), 4)]
    );
    assert!(app
        .world_mut()
        .query::<&CargoIntakeEjectionQueue>()
        .iter(app.world())
        .next()
        .is_none());
    assert_eq!(plates(&app, ship), 8, "the lost canister does not return");
    assert!(
        app.world_mut()
            .query::<&CargoIntakeTriggerOf>()
            .iter(app.world())
            .next()
            .is_none(),
        "the trigger outlived its intake"
    );
}

/// The intake goes in the same frame its trigger is due, after the pass has
/// read it: no trigger may stay behind.
#[test]
fn an_intake_that_dies_as_its_trigger_is_due_leaves_no_trigger() {
    let (mut app, _, intake) = intake_app(1);
    let trigger = app.world().get::<CargoIntakeTrigger>(intake).map(|t| t.0);
    if let Some(trigger) = trigger {
        app.world_mut().despawn(trigger);
    }
    let die = move |mut commands: Commands| commands.entity(intake).despawn();
    app.world_mut()
        .run_system_once(die.pipe(spawn_cargo_intake_triggers))
        .expect("the pass runs");

    assert!(app.world().get_entity(intake).is_err());
    let left = app
        .world_mut()
        .query::<&Name>()
        .iter(app.world())
        .filter(|name| name.as_str() == "Cargo Intake Trigger")
        .count();
    assert_eq!(left, 0, "a trigger stayed behind its gone intake");
}

/// A moving, turning ship renders its trigger where its rendered intake's
/// face is, on every frame: the trigger eases on the render clock as the
/// interpolated ship does, rather than jumping once per fixed step behind
/// it. Frames are 1/60 s against the 64 Hz fixed step, so each frame lands
/// at a different point between two steps.
#[test]
fn a_moving_ship_renders_its_trigger_on_its_rendered_intake_face() {
    let (mut app, ship, intake) = intake_app(1);
    app.world_mut().entity_mut(ship).insert((
        TransformInterpolation,
        LinearVelocity(Vec3::new(20.0, 0.0, 5.0)),
        AngularVelocity(Vec3::new(0.0, 0.3, 0.0)),
    ));
    let gap = CAPTURE_GAP.to_engine();
    let mut worst = 0.0_f32;
    for _ in 0..90 {
        app.update();
        let world = app.world();
        let (_, rotation, translation) = world
            .get::<GlobalTransform>(intake)
            .expect("the intake renders")
            .to_scale_rotation_translation();
        let collider = *world.get::<SectionCollider>(intake).expect("a collider");
        let (face, normal) = cargo_intake_face(translation, rotation, collider);
        let trigger = world
            .get::<CargoIntakeTrigger>(intake)
            .expect("a live intake keeps a trigger")
            .0;
        let rendered = world
            .get::<GlobalTransform>(trigger)
            .expect("the trigger renders")
            .translation();
        worst = worst.max(rendered.distance(face + normal * (gap * 0.5)));
    }
    assert!(
        worst < 1e-3,
        "the trigger renders {worst} units off the rendered intake face"
    );
}

/// A free hull, 20 m across, at rest at `at`: a plain body, no intake.
fn spawn_blocking_hull(app: &mut App, at: Vec3) -> Entity {
    let hull = app
        .world_mut()
        .spawn((
            Name::new("blocking hull"),
            SpaceshipRootMarker,
            RigidBody::Dynamic,
            Transform::from_translation(at),
        ))
        .id();
    app.world_mut().spawn((
        ChildOf(hull),
        Transform::default(),
        Collider::cuboid(2.0, 2.0, 2.0),
        ColliderDensity(1.0),
    ));
    hull
}

/// A canister at rest with a free hull square across its straight line to
/// the trigger: the beam carries it through the hull and into the door, and
/// the hull does not move.
#[test]
fn a_pulled_canister_does_not_push_a_hull_in_its_path() {
    let (mut app, ship, _) = intake_app(12);
    let blocker_at = Vec3::new(0.0, 0.0, FACE_Z - 4.0);
    let blocker = spawn_blocking_hull(&mut app, blocker_at);
    settle(&mut app);
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, FACE_Z - 8.0),
        Quat::IDENTITY,
        Vec3::ZERO,
    );

    for _ in 0..PULL_FRAME_CAP {
        app.update();
        let velocity = app.world().get::<LinearVelocity>(blocker).unwrap().0;
        assert!(
            velocity.length() < 1e-3,
            "the canister pushed the hull: {velocity}"
        );
        if app.world().get_entity(canister).is_err() {
            break;
        }
    }
    let at = app.world().get::<Position>(blocker).unwrap().0;
    assert!(at.distance(blocker_at) < 1e-3, "the hull moved: {at}");
    assert!(
        app.world().get_entity(canister).is_err(),
        "the pulled canister was never taken"
    );
    assert_eq!(plates(&app, ship), 16);
}

/// The ship moves away from a canister at rest 50 m off its door at 30 m/s:
/// the beam cannot accelerate the canister to that speed before it is out of
/// reach, so it lags out of the pull range, is let go, and coasts. No step
/// changes its velocity by more than the beam's acceleration allows.
#[test]
fn a_canister_lags_out_of_reach_when_the_ship_outruns_the_beam() {
    let (mut app, ship, _) = intake_app(12);
    let ship_velocity = Vec3::Z * 3.0;
    app.world_mut().get_mut::<LinearVelocity>(ship).unwrap().0 = ship_velocity;
    let canister = drifting_canister(
        &mut app,
        4,
        Vec3::new(0.0, 0.0, FACE_Z - 5.0),
        Quat::IDENTITY,
        Vec3::ZERO,
    );
    // A 1/60 s update runs at most two ticks of the faster fixed clock.
    let tick = app
        .world()
        .resource::<Time<Fixed>>()
        .timestep()
        .as_secs_f32();
    let step_bound = CARGO_BEAM_ACCELERATION.to_engine() * tick * 2.0 + 1e-4;

    let mut last = Vec3::ZERO;
    let mut pulled = false;
    for _ in 0..300 {
        app.update();
        let velocity = app
            .world()
            .get::<LinearVelocity>(canister)
            .expect("never taken")
            .0;
        let change = (velocity - last).length();
        assert!(change <= step_bound, "one step changed it by {change}");
        pulled |= change > 0.0;
        last = velocity;
    }
    assert!(pulled, "the beam never pulled it");
    assert!(
        last.dot(Vec3::Z) < ship_velocity.dot(Vec3::Z),
        "it matched the ship: {last}"
    );
    assert!(app
        .world()
        .resource::<CargoPickupReadiness>()
        .pairs
        .iter()
        .any(|pair| pair.canister == canister && !pair.in_reach));
    for _ in 0..60 {
        app.update();
        let velocity = app.world().get::<LinearVelocity>(canister).unwrap().0;
        assert!(
            (velocity - last).length() < 1e-5,
            "the beam still holds it: {velocity}"
        );
    }
    assert_eq!(plates(&app, ship), 12);
    assert_eq!(takes(&app), 0);
}
