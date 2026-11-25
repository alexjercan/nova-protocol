//! The MINE order: a hull flies beside a rock, turns its beam onto it and
//! holds it there, and a cancel releases the beam.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::Meters;
use nova_gameplay::{prelude::*, test_support::settle};

use super::{
    super::{
        autopilot::autopilot_system,
        mine::{drive_mine_orders, MINE_APPROACH_STANDOFF},
        order::drive_ship_orders,
    },
    support::*,
};
use crate::prelude::*;

/// Fixed ticks the approach and the turn may take before the test gives up:
/// 100 s.
const MINE_FRAMES: usize = 6_000;

/// The beam's reach, engine units.
const REACH: f32 = 10.0;

fn mine_app() -> App {
    let mut app = unfinished_flight_app();
    app.add_systems(
        FixedUpdate,
        (drive_ship_orders, drive_mine_orders)
            .chain()
            .before(autopilot_system)
            .in_set(NovaFlightSystems),
    );
    app.finish();
    app
}

/// A static rock of radius 5 at `at`.
fn spawn_rock(app: &mut App, at: Vec3) -> Entity {
    app.world_mut()
        .spawn((
            RigidBody::Static,
            Transform::from_translation(at),
            Collider::sphere(5.0),
            BodyRadius(5.0),
        ))
        .id()
}

/// A beam of [`REACH`] at the bow of `ship`, firing along the hull's -Z.
fn spawn_beam(app: &mut App, ship: Entity) -> Entity {
    spawn_beam_reaching(app, ship, REACH)
}

/// A beam of `reach` engine units at the bow of `ship`, firing along the
/// hull's -Z.
fn spawn_beam_reaching(app: &mut App, ship: Entity, reach: f32) -> Entity {
    app.world_mut()
        .spawn((
            ChildOf(ship),
            Transform::from_xyz(0.0, 0.0, -2.0),
            SectionCollider::Cuboid { size: Vec3::ONE },
            mining_section(MiningSectionConfig {
                render_mesh: AssetRef::default(),
                render_mesh_transform: None,
                pulse_sound: AssetRef::default(),
                refusal_sound: AssetRef::default(),
                door_open_sound: AssetRef::default(),
                door_close_sound: AssetRef::default(),
                reach: Meters(reach * 10.0),
                pulse_interval_seconds: 1.0,
                carve_radius_cells: 1.5,
            }),
        ))
        .id()
}

fn order_mine(app: &mut App, ship: Entity, rock: Entity) {
    app.world_mut().entity_mut(ship).insert((
        ShipHelmOrder::new("mine".to_string(), ShipOrderDirective::Mine { rock }),
        ShipOrderHelmAuthority,
        ShipOrderReports::default(),
    ));
}

fn outcomes(app: &App, ship: Entity) -> Vec<ShipOrderOutcome> {
    app.world()
        .get::<ShipOrderReports>(ship)
        .unwrap()
        .0
        .iter()
        .map(|report| report.outcome)
        .collect()
}

fn held(app: &App, beam: Entity) -> bool {
    app.world().get::<MiningSectionHeld>(beam).unwrap().0
}

/// A rock off the bow: the hull flies to it, turns its beam onto it inside
/// the beam's reach and reports the order complete once, holding the beam.
/// The cancel releases the beam and takes the maneuver off.
#[test]
fn a_mine_order_flies_beside_the_rock_and_holds_the_beam_on_it_until_cancelled() {
    let mut app = mine_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let beam = spawn_beam(&mut app, ship);
    let rock = spawn_rock(&mut app, Vec3::new(20.0, 0.0, -40.0));
    settle(&mut app);
    order_mine(&mut app, ship, rock);

    let mut frames = 0;
    while outcomes(&app, ship).is_empty() && frames < MINE_FRAMES {
        app.update();
        frames += 1;
    }
    assert_eq!(
        outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the beam is on the rock after {frames} ticks"
    );
    assert!(held(&app, beam), "a completed MINE order holds its beam");
    let rock_at = app.world().get::<Position>(rock).unwrap().0;
    let gap = position_of(&app, ship).distance(rock_at) - 5.0;
    assert!(
        gap < REACH + 2.0,
        "the hull holds beside the rock, {gap} u off it"
    );
    assert_eq!(
        app.world()
            .get::<ShipMining>(ship)
            .map(|mining| mining.phase),
        Some(ShipMiningPhaseType::Hold)
    );

    // The hold keeps running after its completion and reports nothing more.
    run(&mut app, 300);
    assert!(held(&app, beam), "the beam stays on the rock");
    assert_eq!(outcomes(&app, ship), vec![ShipOrderOutcome::Complete]);

    app.world_mut().commands().queue(move |world: &mut World| {
        cancel_ship_order(world, ship);
    });
    app.update();
    assert!(!held(&app, beam), "the cancel releases the beam");
    let entity = app.world().entity(ship);
    assert!(!entity.contains::<ShipMining>());
    assert!(!entity.contains::<Autopilot>());
    assert!(!entity.contains::<ShipHelmOrder>());
}

/// A hull whose GOTO already parks it, bow turned away from the rock and
/// further out than its short beam looks: the hold closes and turns from the
/// park, and never hands the hull back to a GOTO that completes on its first
/// tick. A drift test against the rock's envelope looped GOTO and hold for
/// as long as the hull stood there (seed 13 live run).
#[test]
fn a_mine_order_parked_beyond_its_short_beam_closes_from_the_park_and_holds() {
    const SHORT_REACH: f32 = 2.0;
    let mut app = mine_app();
    let (ship, _, _) = spawn_ship(&mut app);
    // A wide hull: the GOTO parks its centre well out from the rock.
    size_hull(&mut app, ship, 12.0);
    let beam = spawn_beam_reaching(&mut app, ship, SHORT_REACH);
    settle(&mut app);
    let hull = **app.world().get::<HullRadius>(ship).unwrap();
    assert!(hull > 5.0 * SHORT_REACH, "the hull is {hull} u wide");
    // Behind the stern, just inside the GOTO's park distance: the rock's 5,
    // the hull's radius and the MINE standoff.
    let centre = position_of(&app, ship);
    let park = 5.0 + hull + MINE_APPROACH_STANDOFF;
    let rock = spawn_rock(&mut app, centre + Vec3::new(0.0, 0.0, park - 0.5));
    settle(&mut app);
    order_mine(&mut app, ship, rock);

    let mut frames = 0;
    while outcomes(&app, ship).is_empty() && frames < MINE_FRAMES {
        app.update();
        frames += 1;
    }
    assert_eq!(
        outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the beam is on the rock after {frames} ticks"
    );
    assert!(held(&app, beam));
}

/// A hull with no live beam cannot mine: the order fails once and the
/// helm comes back.
#[test]
fn a_mine_order_on_a_hull_with_no_live_beam_fails_and_releases_the_helm() {
    let mut app = mine_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let beam = spawn_beam(&mut app, ship);
    app.world_mut()
        .entity_mut(beam)
        .insert(SectionInactiveMarker);
    let rock = spawn_rock(&mut app, Vec3::new(0.0, 0.0, -40.0));
    settle(&mut app);
    order_mine(&mut app, ship, rock);

    run(&mut app, 10);
    assert_eq!(outcomes(&app, ship), vec![ShipOrderOutcome::Failed]);
    let entity = app.world().entity(ship);
    assert!(!entity.contains::<ShipOrderHelmAuthority>());
    assert!(!entity.contains::<ShipMining>());
    assert!(!entity.contains::<Autopilot>());
}
