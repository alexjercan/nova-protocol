//! The DOCK order: a hull flies one of its ports onto a free port of a moving
//! station and is captured through the real connection request.

use std::{
    collections::HashSet,
    f32::consts::{FRAC_PI_2, PI},
};

use avian3d::prelude::*;
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_events::prelude::EntityId;
use nova_gameplay::{prelude::*, test_support::settle};

use super::{
    super::{
        autopilot::dock_turns,
        dock_corridor::{forecast_blocker, DockCorridors},
        dock_forecast::{station_frame_sweep, DockForecast, FieldBody, ForecastPath},
        spin_settle::settle_dead_hull_spin,
        state::DOCK_BLOCKED_SECS,
    },
    support::*,
};
use crate::{
    flight::LegObstacles,
    prelude::*,
    sections::docking_section::{CorridorSweep, PortExtent},
};

/// The station's drift, engine units per second (5 m/s along +X).
const STATION_VELOCITY: Vec3 = Vec3::new(0.5, 0.0, 0.0);

/// Fixed ticks the approach may take before the test gives up on it: 200 s,
/// well past the approach's own liveness deadline.
const APPROACH_FRAMES: usize = 12_000;

/// Fixed ticks an approach round an orbiting station may take: 500 s, past
/// the 422 s liveness deadline of its 300 u start.
const ORBIT_APPROACH_FRAMES: usize = 30_000;

/// The containment radius of a one-cell hull about its centre: half the cube's
/// diagonal. This rig runs no section plugin to publish it.
const CELL_ENVELOPE: f32 = 0.866;

/// One port on `root`, at the root's origin, facing `rotation * -Z`.
fn spawn_port(app: &mut App, root: Entity, id: &str, rotation: Quat) -> Entity {
    app.world_mut()
        .spawn((
            ChildOf(root),
            Name::new(id.to_string()),
            EntityId(id.to_string()),
            Transform::from_rotation(rotation),
            docking_section(DockingSectionConfig::default()),
        ))
        .id()
}

/// A one-cell hull at `at`, drifting at `velocity`.
fn spawn_block(app: &mut App, at: Vec3, velocity: Vec3, density: f32) -> Entity {
    let root = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            RigidBody::Dynamic,
            Transform::from_translation(at),
            LinearVelocity(velocity),
        ))
        .id();
    app.world_mut().spawn((
        ChildOf(root),
        Transform::default(),
        Collider::cuboid(1.0, 1.0, 1.0),
        ColliderDensity(density),
    ));
    root
}

/// The moving station with two ports, its +Z port already held by a docked
/// tender. Returns the station, the held port and the free +Y port.
fn station_with_one_free_port(app: &mut App) -> (Entity, Entity, Entity) {
    let station = spawn_block(app, Vec3::ZERO, STATION_VELOCITY, 100.0);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, HullEnvelopeRadius(CELL_ENVELOPE)));
    let held = spawn_port(app, station, "top", Quat::from_rotation_y(PI));
    let free = spawn_port(app, station, "dorsal", Quat::from_rotation_x(FRAC_PI_2));
    // The tender's port faces -Z from its origin, half a cell off the
    // station's +Z face.
    let tender = spawn_block(app, Vec3::new(0.0, 0.0, 1.5), STATION_VELOCITY, 1.0);
    spawn_port(app, tender, "fore", Quat::IDENTITY);
    settle(app);
    app.world_mut().trigger(DockingConnectionRequest {
        entity: tender,
        target: station,
    });
    settle(app);
    assert!(
        app.world().get::<DockedPort>(held).is_some(),
        "the tender holds the station's +Z port"
    );
    (station, held, free)
}

/// The flight rig's ship with RCS and a port on the side of its middle cell,
/// facing +X: off the nose axis, so meeting a port that faces +Y takes a roll
/// about the nose that pointing the nose never asks for.
fn visitor(app: &mut App, at: Vec3) -> (Entity, Entity) {
    let (ship, ..) = spawn_ship(app);
    app.world_mut()
        .entity_mut(ship)
        .insert((Transform::from_translation(at), RcsIntent::default()));
    let port = spawn_port(app, ship, "side", Quat::from_rotation_y(-FRAC_PI_2));
    settle(app);
    (ship, port)
}

/// A dock order flies a side-port hull from rest onto the free port of a
/// station drifting past it: it skips the nearer port a tender holds, rolls
/// its port onto the free one, and is captured through
/// `DockingConnectionRequest`. One connection on the selected pair, one
/// completion, and the order keeps the helm.
#[test]
fn a_dock_order_flies_a_side_port_hull_onto_a_moving_stations_free_port() {
    let mut app = dock_flight_app();
    let (station, held, free) = station_with_one_free_port(&mut app);
    // At rest while the station drifts, and nearer the held port's face
    // (0, 0, 0.5) than the free one's (0, 0.5, 0).
    let (ship, port) = visitor(&mut app, Vec3::new(0.0, 10.0, 20.0));
    let start = position_of(&app, ship).distance(position_of(&app, station));
    app.world_mut().entity_mut(ship).insert((
        ShipHelmOrder::new("visit".to_string(), ShipOrderDirective::Dock { station }),
        ShipOrderHelmAuthority,
        ShipOrderReports::default(),
    ));

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }

    let reports: Vec<_> = app
        .world()
        .get::<ShipOrderReports>(ship)
        .unwrap()
        .0
        .iter()
        .map(|report| report.outcome)
        .collect();
    assert_eq!(
        reports,
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks from {start} u out"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (
            connection.first_ship,
            connection.first_section,
            connection.second_ship,
            connection.second_section,
        ),
        (ship, port, station, free),
        "the capture joins the selected pair, not the tender's port {held:?}"
    );
    assert!(app.world().get::<ShipOrderHelmAuthority>(ship).is_some());
    assert!(app.world().get::<Autopilot>(ship).is_none());
}

/// A dock order captures at a station in a circular orbit 200 u from a
/// strong well, where the pull (1.05 u/s^2) is over the RCS gravity gate. The
/// visitor co-orbits from 28 u off. Both bodies fall in the well, so the
/// approach trims on the RCS against the tidal difference only. Gated on the
/// whole pull, the hull hunts on its drive and overruns its deadline.
#[test]
fn a_dock_order_captures_at_a_station_orbiting_a_strong_well() {
    const RADIUS: f32 = 200.0;
    let mut app = dock_orbit_app();
    let well = spawn_strong_well(&mut app);
    let mu = app
        .world()
        .get::<nova_gameplay::gravity::GravityWell>(well)
        .unwrap()
        .mu;
    let at = Vec3::new(RADIUS, 0.0, 0.0);
    let orbit = Vec3::Z * nova_gameplay::gravity::circular_orbit_speed(mu, RADIUS);
    let station = spawn_block(&mut app, at, orbit, 100.0);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, HullEnvelopeRadius(CELL_ENVELOPE)));
    let free = spawn_port(
        &mut app,
        station,
        "dorsal",
        Quat::from_rotation_x(FRAC_PI_2),
    );
    settle(&mut app);
    let offset = Vec3::new(0.0, 20.0, 20.0);
    let (ship, port) = visitor(&mut app, at + offset);
    // The settles let the well pull both bodies: start them again on the
    // orbit, together.
    for (body, position) in [(station, at), (ship, at + offset)] {
        app.world_mut().entity_mut(body).insert((
            Transform::from_translation(position),
            Position(position),
            LinearVelocity(orbit),
            AngularVelocity::ZERO,
        ));
    }
    app.world_mut().entity_mut(ship).insert((
        ShipHelmOrder::new("visit".to_string(), ShipOrderDirective::Dock { station }),
        ShipOrderHelmAuthority,
        ShipOrderReports::default(),
    ));

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }

    let reports: Vec<_> = app
        .world()
        .get::<ShipOrderReports>(ship)
        .unwrap()
        .0
        .iter()
        .map(|report| report.outcome)
        .collect();
    assert_eq!(
        reports,
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, free),
        "the capture joins the visitor's port to the station's"
    );
    let radius = position_of(&app, station).length();
    assert!(
        (radius - RADIUS).abs() < 0.05 * RADIUS,
        "the station still orbits near {RADIUS} u, at {radius} u"
    );
}

/// The moving station with two free ports facing +Y: `forward` stands 0.3 u
/// further out than `flush` and 0.3 u to its side, so a hull resting at
/// `flush`'s berth gap is nearer `forward`'s face than `flush`'s. Returns the
/// station, `forward` and `flush`.
fn station_with_a_forward_port(app: &mut App) -> (Entity, Entity, Entity) {
    let station = spawn_block(app, Vec3::ZERO, STATION_VELOCITY, 100.0);
    app.world_mut()
        .entity_mut(station)
        .insert((StationMarker, HullEnvelopeRadius(CELL_ENVELOPE)));
    let dorsal = Quat::from_rotation_x(FRAC_PI_2);
    let flush = spawn_port(app, station, "flush", dorsal);
    let forward = spawn_port(app, station, "forward", dorsal);
    app.world_mut()
        .entity_mut(forward)
        .insert(Transform::from_xyz(0.3, 0.3, 0.0).with_rotation(dorsal));
    (station, forward, flush)
}

/// The visitor drifting with the station at `offset` from it, rolled by
/// `rotation`. Spawned clear of the station, then placed after its settle.
fn placed_visitor(
    app: &mut App,
    station: Entity,
    offset: Vec3,
    rotation: Quat,
) -> (Entity, Entity) {
    let (ship, port) = visitor(app, position_of(app, station) + offset);
    let at = position_of(app, station) + offset;
    app.world_mut().entity_mut(ship).insert((
        Transform::from_translation(at).with_rotation(rotation),
        Position(at),
        Rotation(rotation),
        LinearVelocity(STATION_VELOCITY),
        AngularVelocity::ZERO,
    ));
    (ship, port)
}

/// Install `ShipOrderDirective::Dock` on `ship` as already engaged on
/// `action`, the way a long approach leaves it.
fn engage_dock(app: &mut App, ship: Entity, station: Entity, action: AutopilotAction) {
    app.world_mut().entity_mut(ship).insert((
        ShipHelmOrder::new("visit".to_string(), ShipOrderDirective::Dock { station }),
        ShipOrderHelmAuthority,
        ShipOrderReports::default(),
        ShipOrderEngaged,
        Autopilot::engage(action),
    ));
}

/// A selection already made, the way a long approach leaves it: the pair, a
/// corridor entry 5 u out and the gate's own 0.3 u tube. These tests seed it
/// to prove what is done with a selection; the sweep that makes one is
/// proved by the corridor tests.
fn seeded_plan(own_port: Entity, station_port: Entity) -> DockPlan {
    DockPlan {
        own_port,
        station_port,
        entry: 5.0,
        lateral: 0.3,
    }
}

fn report_outcomes(app: &App, ship: Entity) -> Vec<ShipOrderOutcome> {
    app.world()
        .get::<ShipOrderReports>(ship)
        .unwrap()
        .0
        .iter()
        .map(|report| report.outcome)
        .collect()
}

/// A hull holding its selected pair inside the capture envelope, while a
/// different pair at the same station ranks best, is captured on the pair
/// `DockingConnectionRequest` picks, not left to overrun its deadline.
#[test]
fn a_dock_order_captures_on_the_best_eligible_pair_when_it_is_not_the_selected_one() {
    let mut app = dock_flight_app();
    let (station, forward, flush) = station_with_a_forward_port(&mut app);
    // The side port faces -Y one berth gap above `flush`'s face (0, 0.5, 0).
    let (ship, port) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 2.0, 0.0),
        Quat::from_rotation_z(-FRAC_PI_2),
    );
    engage_dock(
        &mut app,
        ship,
        station,
        AutopilotAction::DockApproach {
            station,
            plan: Some(seeded_plan(port, flush)),
            deadline: None,
            settled: false,
            engaged_s: 0.0,
            blocked_s: None,
        },
    );

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (
            connection.first_ship,
            connection.first_section,
            connection.second_ship,
            connection.second_section,
        ),
        (ship, port, station, forward),
        "the capture joins the best eligible pair, not the selected {flush:?}"
    );
}

/// A nearer free pair does not replace the selected one or re-arm its
/// deadline: the approach overruns on the first deadline and the order fails.
#[test]
fn a_nearer_free_pair_does_not_rearm_a_dock_approachs_deadline() {
    let mut app = dock_flight_app();
    let (station, _forward, flush) = station_with_a_forward_port(&mut app);
    let (ship, port) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 10.0, 20.0),
        Quat::IDENTITY,
    );
    let armed = 1.0;
    engage_dock(
        &mut app,
        ship,
        station,
        AutopilotAction::DockApproach {
            station,
            plan: Some(seeded_plan(port, flush)),
            deadline: Some(armed),
            settled: true,
            engaged_s: 0.0,
            blocked_s: None,
        },
    );

    let mut left = armed;
    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let Some(autopilot) = app.world().get::<Autopilot>(ship) else {
            continue;
        };
        let AutopilotAction::DockApproach { plan, deadline, .. } = autopilot.action else {
            panic!("the approach is the only maneuver: {:?}", autopilot.action);
        };
        assert_eq!(
            plan,
            Some(seeded_plan(port, flush)),
            "the selection holds, tick {frames}"
        );
        let now = deadline.expect("the armed deadline stays armed");
        assert!(
            now <= left,
            "the deadline re-armed at tick {frames}: {left} -> {now}"
        );
        left = now;
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Failed],
        "the approach overruns once, after {frames} ticks"
    );
}

/// A hull ordered to dock while 12 u/s off the station's velocity arms its
/// deadline on the first tick, brakes past where it planned from and re-arms
/// once, on the first tick it flies within 2.6 u/s of the station's velocity,
/// from the leg it plans there. It docks; the deadline rose that once.
#[test]
fn a_dock_approach_armed_off_the_stations_velocity_rearms_once_when_it_settles() {
    let mut app = dock_flight_app();
    let (station, _forward, _flush) = station_with_a_forward_port(&mut app);
    let (ship, _port) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 10.0, 20.0),
        Quat::IDENTITY,
    );
    app.world_mut()
        .entity_mut(ship)
        .insert(LinearVelocity(STATION_VELOCITY + Vec3::new(12.0, 0.0, 0.0)));
    engage_dock(
        &mut app,
        ship,
        station,
        AutopilotAction::DockApproach {
            station,
            plan: None,
            deadline: None,
            settled: false,
            engaged_s: 0.0,
            blocked_s: None,
        },
    );

    let mut last = None;
    let mut rises = Vec::new();
    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let Some(autopilot) = app.world().get::<Autopilot>(ship) else {
            continue;
        };
        let AutopilotAction::DockApproach {
            deadline, settled, ..
        } = autopilot.action
        else {
            panic!("the approach is the only maneuver: {:?}", autopilot.action);
        };
        if let (Some(before), Some(now)) = (last, deadline) {
            if now > before {
                let speed = (app.world().get::<LinearVelocity>(ship).unwrap().0
                    - app.world().get::<LinearVelocity>(station).unwrap().0)
                    .length();
                rises.push((frames, settled, speed));
            }
        }
        last = deadline;
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the approach docks, after {frames} ticks"
    );
    assert_eq!(rises.len(), 1, "the deadline rises once: {rises:?}");
    let (_, settled, speed) = rises[0];
    assert!(
        settled && speed <= 2.6,
        "it rises when the hull settles: {rises:?}"
    );
}

/// A hull that leaves the world mid DOCK approach takes its held forecast
/// with it on the same frame: a sector that retires freezes its ships into
/// the ledger between two fixed ticks, and a save that frame must not find
/// a forecast of a ship that is gone.
#[test]
fn a_dock_approach_hull_that_is_despawned_drops_its_held_forecast_at_once() {
    let mut app = dock_flight_app();
    let (station, _forward, _flush) = station_with_a_forward_port(&mut app);
    let (ship, _port) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 10.0, 20.0),
        Quat::IDENTITY,
    );
    engage_dock(
        &mut app,
        ship,
        station,
        AutopilotAction::DockApproach {
            station,
            plan: None,
            deadline: None,
            settled: false,
            engaged_s: 0.0,
            blocked_s: None,
        },
    );
    for _ in 0..4 {
        app.update();
    }
    let held = |app: &App| {
        app.world()
            .resource::<DockForecasts>()
            .iter()
            .any(|(held, _)| held == ship)
    };
    assert!(held(&app), "the flying approach holds its forecast");

    app.world_mut().entity_mut(ship).despawn();
    assert!(
        !held(&app),
        "the despawned hull's forecast is gone before the next fixed tick"
    );
}

/// Two hulls ordered to dock at one station do not fly their approaches at
/// once: the second waits at the station's velocity with no deadline armed
/// until the first docks.
#[test]
fn a_second_dock_approach_to_a_station_waits_until_the_first_ends() {
    let mut app = dock_flight_app();
    let (station, _forward, _flush) = station_with_a_forward_port(&mut app);
    let (first, _) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 10.0, 20.0),
        Quat::IDENTITY,
    );
    let (second, _) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 10.0, -20.0),
        Quat::IDENTITY,
    );
    let approach = AutopilotAction::DockApproach {
        station,
        plan: None,
        deadline: None,
        settled: false,
        engaged_s: 0.0,
        blocked_s: None,
    };
    engage_dock(&mut app, first, station, approach);
    engage_dock(&mut app, second, station, approach);
    // Equal claims go to the lower entity bits.
    let (first, second) = if first.to_bits() < second.to_bits() {
        (first, second)
    } else {
        (second, first)
    };

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(first).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        if app.world().get::<DockedShip>(first).is_some() {
            continue;
        }
        let waiting = app
            .world()
            .get::<Autopilot>(second)
            .map(|autopilot| autopilot.action);
        assert!(
            matches!(
                waiting,
                Some(AutopilotAction::DockApproach { deadline: None, .. })
            ),
            "the second approach waits unarmed at tick {frames}: {waiting:?}"
        );
        let drift = (app.world().get::<LinearVelocity>(second).unwrap().0
            - app.world().get::<LinearVelocity>(station).unwrap().0)
            .length();
        assert!(
            drift < 0.05,
            "the second hull holds the station's velocity at tick {frames}: {drift} u/s"
        );
    }

    assert_eq!(
        report_outcomes(&app, first),
        vec![ShipOrderOutcome::Complete],
        "the first approach docks, after {frames} ticks"
    );
}

/// A hull 30 km out never holds the station's turn, even with an armed
/// approach engaged for an hour, nor does one just past the leash: the hull beside the station takes the turn
/// and docks while the far one closes in with no pair and no deadline. A far
/// trader that kept the turn stopped every other ship bound for the station
/// for the whole length of its trip.
#[test]
fn a_distant_dock_approach_leaves_the_stations_turn_to_a_hull_near_it() {
    // The queue starts 113.6 u out for this hull and the leash is 100 u.
    for out in [3000.0, 220.0] {
        leaves_the_turn_to_a_near_hull(out);
    }
}

/// Fly an armed approach from `out` over the slab beside a hull near it, and
/// assert the near one docks first.
fn leaves_the_turn_to_a_near_hull(out: f32) {
    let mut app = dock_flight_app();
    let (station, station_port) = slab_station(&mut app, false, Vec3::ZERO);
    let (far, far_port) =
        placed_visitor(&mut app, station, Vec3::new(0.0, out, 0.0), Quat::IDENTITY);
    let (near, _) = placed_visitor(&mut app, station, Vec3::new(0.0, 60.0, 0.0), Quat::IDENTITY);
    engage_dock(
        &mut app,
        far,
        station,
        AutopilotAction::DockApproach {
            station,
            plan: Some(seeded_plan(far_port, station_port)),
            deadline: Some(5000.0),
            settled: true,
            engaged_s: 3600.0,
            blocked_s: None,
        },
    );
    order_dock(&mut app, near, station);
    let gap = |app: &App| position_of(app, far).distance(position_of(app, station));
    let start = gap(&app);

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(near).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let flying = app
            .world()
            .get::<Autopilot>(far)
            .map(|autopilot| autopilot.action);
        assert!(
            matches!(
                flying,
                Some(AutopilotAction::DockApproach {
                    plan: None,
                    deadline: None,
                    ..
                })
            ),
            "the far approach holds no pair and no deadline at tick {frames}: {flying:?}"
        );
    }
    assert_eq!(
        report_outcomes(&app, near),
        vec![ShipOrderOutcome::Complete],
        "the near hull docks, after {frames} ticks"
    );
    assert!(
        gap(&app) < start - 20.0,
        "the far hull flies its transit meanwhile: {start} u, then {} u",
        gap(&app)
    );
}

/// An armed approach a little outside the queue keeps its pair, its deadline
/// and the station's turn, comes back and docks, while a hull that waits
/// beside the station stays unarmed. A leg that swings out over the queue's
/// edge must not start its approach again.
#[test]
fn an_armed_dock_approach_just_outside_the_queue_keeps_the_turn_and_docks() {
    let mut app = dock_flight_app();
    let (station, station_port) = slab_station(&mut app, false, Vec3::ZERO);
    let (armed, port) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 160.0, 0.0),
        Quat::IDENTITY,
    );
    let (waiting, _) = placed_visitor(&mut app, station, Vec3::new(60.0, 0.0, 0.0), Quat::IDENTITY);
    engage_dock(
        &mut app,
        armed,
        station,
        AutopilotAction::DockApproach {
            station,
            plan: Some(seeded_plan(port, station_port)),
            deadline: Some(5000.0),
            settled: true,
            engaged_s: 0.0,
            blocked_s: None,
        },
    );
    order_dock(&mut app, waiting, station);
    let armed_now = |app: &App, ship: Entity| {
        matches!(
            app.world()
                .get::<Autopilot>(ship)
                .map(|autopilot| autopilot.action),
            Some(AutopilotAction::DockApproach {
                deadline: Some(_),
                ..
            })
        )
    };
    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(armed).is_none() && frames < APPROACH_FRAMES {
        assert!(armed_now(&app, armed), "it stays armed at tick {frames}");
        app.update();
        frames += 1;
        if app.world().get::<DockedShip>(armed).is_none() {
            assert!(
                !armed_now(&app, waiting),
                "the hull beside the station waits at tick {frames}"
            );
        }
    }
    assert_eq!(
        report_outcomes(&app, armed),
        vec![ShipOrderOutcome::Complete],
        "the armed hull docks, after {frames} ticks"
    );
}

/// The queue starts at most this far from the slab station's centre for the
/// rig's visitor, engine units; the tests below start farther out.
const SLAB_QUEUE_EDGE: f32 = 125.0;

/// A body of `radius` that moves with the station and covers it, so every
/// point nearer than `radius` and the clearance is closed.
fn shroud(app: &mut App, station: Entity, radius: f32) -> Entity {
    let at = position_of(app, station);
    app.world_mut()
        .spawn((
            Name::new("shroud"),
            RigidBody::Kinematic,
            Transform::from_translation(at),
            Position(at),
            LinearVelocity(STATION_VELOCITY),
            BodyRadius(radius),
        ))
        .id()
}

/// A body that closes every point close to the station does not stop a hull
/// outside the dock queue: it flies to a clear point farther out and joins
/// the queue there. With the goal only on the nearest shell it stood still
/// outside the queue without end.
#[test]
fn a_body_close_round_the_station_does_not_keep_a_hull_out_of_the_dock_queue() {
    let mut app = dock_flight_app();
    let (station, _) = slab_station(&mut app, false, Vec3::ZERO);
    let (ship, _) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 200.0, 0.0),
        Quat::IDENTITY,
    );
    shroud(&mut app, station, 60.0);
    order_dock(&mut app, ship, station);
    let queued = |app: &App| {
        matches!(
            app.world()
                .get::<Autopilot>(ship)
                .map(|autopilot| autopilot.action),
            Some(AutopilotAction::DockApproach { engaged_s, .. }) if engaged_s > 0.0
        )
    };
    let mut frames = 0;
    while !queued(&app) && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }
    let out = position_of(&app, ship).distance(position_of(&app, station));
    assert!(
        queued(&app) && out < SLAB_QUEUE_EDGE,
        "the hull joins the queue, after {frames} ticks at {out} u"
    );
}

/// A hull whose whole dock queue is closed holds outside it and fails its
/// order at the bound of a blocked corridor, not without end.
#[test]
fn a_dock_order_whose_whole_queue_is_closed_fails_at_the_blocked_bound() {
    let mut app = dock_flight_app();
    let (station, _) = slab_station(&mut app, false, Vec3::ZERO);
    let (ship, _) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 400.0, 0.0),
        Quat::IDENTITY,
    );
    shroud(&mut app, station, 200.0);
    order_dock(&mut app, ship, station);
    fly_for(&mut app, DOCK_BLOCKED_SECS - 10.0, |app| {
        assert!(app.world().get::<ShipOrderReported>(ship).is_none());
    });
    fly_for(&mut app, 20.0, |_| {});
    let outcomes = report_outcomes(&app, ship);
    assert!(
        matches!(outcomes[..], [ShipOrderOutcome::Failed]),
        "the order fails once: {outcomes:?}"
    );
}

/// The wait outside a closed dock queue ends when the way there clears: the
/// hull joins the queue with its whole blocked bound left, and does not rank
/// behind the others there as one that holds for a clear corridor.
#[test]
fn a_dock_order_drops_its_blocked_wait_when_the_way_to_the_queue_clears() {
    let mut app = dock_flight_app();
    let (station, _) = slab_station(&mut app, false, Vec3::ZERO);
    let (ship, _) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, 400.0, 0.0),
        Quat::IDENTITY,
    );
    let body = shroud(&mut app, station, 200.0);
    order_dock(&mut app, ship, station);
    let blocked = |app: &App| match app.world().get::<Autopilot>(ship).map(|a| a.action) {
        Some(AutopilotAction::DockApproach { blocked_s, .. }) => blocked_s,
        other => panic!("the hull flies its DOCK order: {other:?}"),
    };
    fly_for(&mut app, 5.0, |_| {});
    let held = blocked(&app);
    assert!(
        held.is_some_and(|held| held > 3.0),
        "the wait outside the closed queue counts: {held:?}"
    );

    app.world_mut().entity_mut(body).despawn();
    fly_for(&mut app, 5.0, |_| {});
    assert_eq!(blocked(&app), None, "the clear way ends the wait");
}

/// Two hulls that arrive on one line at a station whose only port is held
/// stop outside every corridor, clear of the station and of each other, at
/// the station's velocity and with no deadline.
#[test]
fn hulls_that_arrive_at_a_full_station_wait_clear_of_it_and_of_each_other() {
    let mut app = dock_flight_app();
    let (station, _) = slab_station(&mut app, false, Vec3::ZERO);
    let (docked, _) = placed_visitor(&mut app, station, Vec3::new(0.0, 20.0, 0.0), Quat::IDENTITY);
    order_dock(&mut app, docked, station);
    let arrivals = [220.0, 260.0]
        .map(|out| placed_visitor(&mut app, station, Vec3::new(0.0, out, 0.0), Quat::IDENTITY).0);
    // A leg routes round a hull only once its envelope is measured.
    for ship in arrivals.into_iter().chain([docked]) {
        app.world_mut()
            .entity_mut(ship)
            .insert(HullEnvelopeRadius(CELL_ENVELOPE));
    }
    for ship in arrivals {
        order_dock(&mut app, ship, station);
    }
    fly_for(&mut app, 180.0, |app| {
        for ship in arrivals {
            assert!(touching(app, ship, station).is_empty());
            assert!(touching(app, ship, docked).is_empty());
        }
        assert!(touching(app, arrivals[0], arrivals[1]).is_empty());
    });
    assert!(
        app.world().get::<DockedShip>(docked).is_some(),
        "the first hull holds the only port"
    );
    let velocity = app.world().get::<LinearVelocity>(station).unwrap().0;
    for ship in arrivals {
        let out = position_of(&app, ship).distance(position_of(&app, station));
        assert!(
            (60.0..200.0).contains(&out),
            "an arrival waits near the station and outside its corridors, at {out} u"
        );
        let drift = (app.world().get::<LinearVelocity>(ship).unwrap().0 - velocity).length();
        assert!(drift < 0.1, "it moves with the station: {drift} u/s");
        let action = app.world().get::<Autopilot>(ship).unwrap().action;
        assert!(
            matches!(action, AutopilotAction::DockApproach { deadline: None, .. }),
            "it waits unarmed: {action:?}"
        );
    }
    let apart = position_of(&app, arrivals[0]).distance(position_of(&app, arrivals[1]));
    assert!(apart > 15.0, "the arrivals wait apart, at {apart} u");
}

/// A selected pair whose station port another hull holds is replaced by the
/// free pair, and only that replacement re-arms the deadline: an approach
/// armed with one second left still docks on the free port.
#[test]
fn a_dock_approach_on_a_held_port_retargets_to_the_free_one() {
    let mut app = dock_flight_app();
    let (station, held, free) = station_with_one_free_port(&mut app);
    let (ship, port) = visitor(&mut app, Vec3::new(0.0, 10.0, 20.0));
    engage_dock(
        &mut app,
        ship,
        station,
        AutopilotAction::DockApproach {
            station,
            plan: Some(seeded_plan(port, held)),
            deadline: Some(1.0),
            settled: true,
            engaged_s: 0.0,
            blocked_s: None,
        },
    );

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, free),
        "the capture joins the free port, not the held {held:?}"
    );
}

/// The containment radius of the 5x1x5 slab with its pylon about the centre
/// of mass, rounded up.
const SLAB_ENVELOPE: f32 = 3.6;

/// A 5x1x5 cell slab centred `at` and drifting at [`STATION_VELOCITY`], with
/// one free port on its top face facing +Y. With `pylon`, one more cell stands
/// 2.5 u over the port, in the only corridor. Returns the station and its port.
fn slab_station(app: &mut App, pylon: bool, at: Vec3) -> (Entity, Entity) {
    let station = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            HullEnvelopeRadius(SLAB_ENVELOPE),
            RigidBody::Dynamic,
            Transform::from_translation(at),
            LinearVelocity(STATION_VELOCITY),
        ))
        .id();
    let mut cells: Vec<(String, Vec3)> = (-2..=2)
        .flat_map(|x| {
            (-2..=2).map(move |z| (format!("slab_{x}_{z}"), Vec3::new(x as f32, 0.0, z as f32)))
        })
        .collect();
    if pylon {
        cells.push(("pylon".to_string(), Vec3::new(0.0, 3.0, 0.0)));
    }
    for (id, at) in cells {
        app.world_mut().spawn((
            ChildOf(station),
            Name::new(id.clone()),
            EntityId(id),
            Transform::from_translation(at),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(100.0),
        ));
    }
    let port = spawn_port(app, station, "dorsal", Quat::from_rotation_x(FRAC_PI_2));
    settle(app);
    (station, port)
}

/// Every pair of a `ship` collider and a `station` collider touching now.
fn touching(app: &App, ship: Entity, station: Entity) -> HashSet<(Entity, Entity)> {
    let body = |collider: Entity| app.world().get::<ColliderOf>(collider).map(|of| of.body);
    app.world()
        .resource::<ContactGraph>()
        .iter_active_touching()
        .filter_map(|pair| match (body(pair.collider1), body(pair.collider2)) {
            (Some(a), Some(b)) if a == ship && b == station => {
                Some((pair.collider1, pair.collider2))
            }
            (Some(a), Some(b)) if a == station && b == ship => {
                Some((pair.collider2, pair.collider1))
            }
            _ => None,
        })
        .collect()
}

/// Install `ShipOrderDirective::Dock` on `ship`, not yet engaged.
fn order_dock(app: &mut App, ship: Entity, station: Entity) {
    app.world_mut().entity_mut(ship).insert((
        ShipHelmOrder::new("visit".to_string(), ShipOrderDirective::Dock { station }),
        ShipOrderHelmAuthority,
        ShipOrderReports::default(),
    ));
}

/// A hull that starts under the slab, behind its only port, routes round the
/// station to the corridor entry and closes down the corridor: captured on
/// that port, with no collider of it ever touching the station. A straight
/// approach flew into the slab's underside and pressed there until its
/// deadline ran out.
#[test]
fn a_dock_order_from_behind_the_station_routes_round_it_and_captures_with_no_contact() {
    docks_from_behind_the_slab(Vec3::ZERO);
}

/// The same approach 250 km out, where the f32 position quantum is 0.002 u: the
/// final close still captures. A close that decayed with the gap stalled
/// there short of the gate, its commanded step per tick under half a quantum,
/// until its deadline ran out.
#[test]
fn a_dock_order_far_from_the_origin_still_closes_to_capture() {
    docks_from_behind_the_slab(Vec3::new(25000.0, 25000.0, 0.0));
}

/// The same approach at the far market of `station_trade_sandbox`, 1,900 km
/// out, where the f32 position quantum is 0.0156 u. The final close commands
/// 0.2 u/s, 0.0031 u per tick, under half a quantum: before
/// `PositionCarryPlugin` the hull stood 4 u over the slab for 9,494 ticks
/// with that velocity and never captured.
#[test]
fn a_dock_order_at_a_far_market_closes_to_capture() {
    docks_from_behind_the_slab(Vec3::new(25816.0, 189_759.0, 44939.0));
}

/// The same approach at the 400,000 u advancement saturation radius, the
/// farthest a generated station stands, where the quantum is 0.031 u.
#[test]
fn a_dock_order_at_the_advancement_edge_closes_to_capture() {
    docks_from_behind_the_slab(Vec3::new(25816.0, 400_000.0, 44939.0));
}

/// Order a hull under a slab centred `at` to dock, and assert it captures on
/// the slab's port with no contact on any tick.
fn docks_from_behind_the_slab(at: Vec3) {
    let mut app = dock_flight_app();
    let (station, station_port) = slab_station(&mut app, false, at);
    let (ship, port) = placed_visitor(&mut app, station, Vec3::new(0.0, -9.0, 0.0), Quat::IDENTITY);
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let contacts = touching(&app, ship, station);
        assert!(
            contacts.is_empty(),
            "the hull touches the station at tick {frames}: {contacts:?}"
        );
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port),
        "the capture joins the hull's port to the slab's"
    );
}

/// The same approach from 300 u under a slab orbiting a strong well at
/// 12 u/s, close to a generated station's orbit, captures with no contact.
/// Two faults each failed it on its deadline. A detour corner held as a fixed
/// world point fell behind the station, and the hull chased it round the
/// orbit. A trim against the tidal pull emptied the RCS magazine, then spent
/// each tick's refill at once, so the hull held at the corridor entry with the
/// drive and the RCS trading the goal and the axes never inside the gate.
#[test]
fn a_dock_order_from_far_behind_an_orbiting_station_routes_round_it_and_captures() {
    const RADIUS: f32 = 300.0;
    let mut app = dock_orbit_app();
    let well = spawn_strong_well(&mut app);
    let mu = app
        .world()
        .get::<nova_gameplay::gravity::GravityWell>(well)
        .unwrap()
        .mu;
    let at = Vec3::new(RADIUS, 0.0, 0.0);
    let orbit = Vec3::Z * nova_gameplay::gravity::circular_orbit_speed(mu, RADIUS);
    let (station, station_port) = slab_station(&mut app, false, at);
    let offset = Vec3::new(0.0, -300.0, 0.0);
    let (ship, port) = placed_visitor(&mut app, station, offset, Quat::IDENTITY);
    // The settles let the well pull both bodies: start them again on the
    // orbit, together.
    for (body, position) in [(station, at), (ship, at + offset)] {
        app.world_mut().entity_mut(body).insert((
            Transform::from_translation(position),
            Position(position),
            LinearVelocity(orbit),
            AngularVelocity::ZERO,
        ));
    }
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < ORBIT_APPROACH_FRAMES {
        app.update();
        frames += 1;
        let contacts = touching(&app, ship, station);
        assert!(
            contacts.is_empty(),
            "the hull touches the station at tick {frames}: {contacts:?}"
        );
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port),
        "the capture joins the hull's port to the slab's"
    );
}

/// A station on a circular orbit 148 u out about an 88.5 u planet (period
/// 72 s), 60 u over its surface, with its only port 60 degrees out of the
/// orbit plane, is docked with no contact with the planet. In the station's
/// frame the planet circles it at 12.9 u/s. Leg A once planned round the
/// planet's world snapshot, so the hull was dragged onto the planet's surface:
/// its collider touched the planet's 3947 ticks in, with the centre of mass
/// 89.5 u from the planet's centre.
#[test]
fn a_dock_order_at_a_station_orbiting_close_to_a_planet_captures_without_touching_it() {
    const RADIUS: f32 = 88.5;
    const MU: f32 = 24_700.0;
    const ORBIT: f32 = 148.0;
    let mut app = dock_orbit_app();
    let planet = spawn_planet(&mut app, RADIUS, MU);
    let at = Vec3::new(ORBIT, 0.0, 0.0);
    let velocity = Vec3::Z * nova_gameplay::gravity::circular_orbit_speed(MU, ORBIT);
    let (station, station_port) = slab_station(&mut app, false, at);
    // The orbit's normal is -Y: the port leans 60 degrees out of the plane
    // toward it and 30 degrees in-plane toward the planet.
    let axis = Vec3::new(-0.5, -(60.0_f32).to_radians().sin(), 0.0).normalize();
    let tilt = Quat::from_rotation_arc(Vec3::Y, axis);
    // Past the planet on the far side of the orbit, so the straight leg to
    // the corridor entry crosses the planet.
    let offset = Vec3::new(-280.0, 0.0, 0.0);
    let (ship, port) = placed_visitor(&mut app, station, offset, Quat::IDENTITY);
    // The slab's colliders take the tilt in a settle: the corridor sweep
    // reads them, not the root.
    app.world_mut().entity_mut(station).insert((
        Transform::from_translation(at).with_rotation(tilt),
        Position(at),
        Rotation(tilt),
    ));
    settle(&mut app);
    // The settles let the well pull both bodies: start them again on the
    // orbit, together.
    app.world_mut().entity_mut(station).insert((
        Transform::from_translation(at).with_rotation(tilt),
        Position(at),
        Rotation(tilt),
        LinearVelocity(velocity),
        AngularVelocity::ZERO,
    ));
    app.world_mut().entity_mut(ship).insert((
        Transform::from_translation(at + offset),
        Position(at + offset),
        LinearVelocity(velocity),
        AngularVelocity::ZERO,
    ));
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    let mut closest = f32::MAX;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < ORBIT_APPROACH_FRAMES {
        app.update();
        frames += 1;
        closest = closest.min(position_of(&app, ship).length());
        let contacts = touching(&app, ship, station);
        assert!(
            contacts.is_empty(),
            "the hull touches the station at tick {frames}: {contacts:?}"
        );
        let contacts = touching(&app, ship, planet);
        assert!(
            contacts.is_empty(),
            "the hull touches the planet at tick {frames}, {closest} u from its centre: {contacts:?}"
        );
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port),
        "the capture joins the hull's port to the slab's"
    );
}

/// A hull that takes its Dock order inside the ring an orbiting station's
/// planet sweeps in the station's frame leaves the ring and docks with no
/// contact. The station orbits 148 u out about an 88.5 u planet (72 s); the
/// hull starts 170 u from it in the orbit plane, at its velocity, where the
/// planet comes round in about 47 s. Every leg from inside the ring was
/// blocked, so the corner hopped each refresh and the 2 u/s closing cap held
/// the hull there until the planet struck it (seed 26 of
/// `system_station_visits`).
#[test]
fn a_dock_order_taken_inside_a_planets_swept_ring_leaves_it_and_captures_without_touching_it() {
    const RADIUS: f32 = 88.5;
    const MU: f32 = 24_700.0;
    const ORBIT: f32 = 148.0;
    let mut app = dock_orbit_app();
    let planet = spawn_planet(&mut app, RADIUS, MU);
    let at = Vec3::new(ORBIT, 0.0, 0.0);
    let velocity = Vec3::Z * nova_gameplay::gravity::circular_orbit_speed(MU, ORBIT);
    let (station, station_port) = slab_station(&mut app, false, at);
    let axis = Vec3::new(-0.5, -(60.0_f32).to_radians().sin(), 0.0).normalize();
    let tilt = Quat::from_rotation_arc(Vec3::Y, axis);
    let offset = Vec3::new(0.0, 0.0, 170.0);
    let (ship, port) = placed_visitor(&mut app, station, offset, Quat::IDENTITY);
    app.world_mut().entity_mut(station).insert((
        Transform::from_translation(at).with_rotation(tilt),
        Position(at),
        Rotation(tilt),
    ));
    settle(&mut app);
    app.world_mut().entity_mut(station).insert((
        Transform::from_translation(at).with_rotation(tilt),
        Position(at),
        Rotation(tilt),
        LinearVelocity(velocity),
        AngularVelocity::ZERO,
    ));
    app.world_mut().entity_mut(ship).insert((
        Transform::from_translation(at + offset),
        Position(at + offset),
        LinearVelocity(velocity),
        AngularVelocity::ZERO,
    ));
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    let mut closest = f32::MAX;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < ORBIT_APPROACH_FRAMES {
        app.update();
        frames += 1;
        closest = closest.min(position_of(&app, ship).length());
        let contacts = touching(&app, ship, station);
        assert!(
            contacts.is_empty(),
            "the hull touches the station at tick {frames}: {contacts:?}"
        );
        let contacts = touching(&app, ship, planet);
        assert!(
            contacts.is_empty(),
            "the hull touches the planet at tick {frames}, {closest} u from its centre: {contacts:?}"
        );
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port),
        "the capture joins the hull's port to the slab's"
    );
}

/// A DOCK approach to a station on a 72 s orbit 148 u out about an 88.5 u
/// planet spends no RCS before its port is within 2 u of the corridor entry,
/// and captures.
/// The hull holds against the tidal pull all the way in; trimmed on the RCS
/// through leg A, the 30 u/s magazine ran dry before the entry (seed 26 of
/// `system_station_visits`), and with the RCS refused the hull turned its
/// drive onto each error and swung its port past the gates until its deadline.
#[test]
fn a_dock_approach_to_an_orbiting_station_keeps_its_rcs_for_the_corridor() {
    const RADIUS: f32 = 88.5;
    const MU: f32 = 24_700.0;
    const ORBIT: f32 = 148.0;
    let mut app = dock_orbit_app();
    spawn_planet(&mut app, RADIUS, MU);
    let at = Vec3::new(ORBIT, 0.0, 0.0);
    let velocity = Vec3::Z * nova_gameplay::gravity::circular_orbit_speed(MU, ORBIT);
    let (station, station_port) = slab_station(&mut app, false, at);
    let axis = Vec3::new(-0.5, -(60.0_f32).to_radians().sin(), 0.0).normalize();
    let tilt = Quat::from_rotation_arc(Vec3::Y, axis);
    let offset = Vec3::new(-280.0, 0.0, 0.0);
    let (ship, port) = placed_visitor(&mut app, station, offset, Quat::IDENTITY);
    app.world_mut().entity_mut(station).insert((
        Transform::from_translation(at).with_rotation(tilt),
        Position(at),
        Rotation(tilt),
    ));
    settle(&mut app);
    app.world_mut().entity_mut(station).insert((
        Transform::from_translation(at).with_rotation(tilt),
        Position(at),
        Rotation(tilt),
        LinearVelocity(velocity),
        AngularVelocity::ZERO,
    ));
    app.world_mut().entity_mut(ship).insert((
        Transform::from_translation(at + offset),
        Position(at + offset),
        LinearVelocity(velocity),
        AngularVelocity::ZERO,
        RcsBudget::default(),
    ));
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    let mut first_spend = None;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < ORBIT_APPROACH_FRAMES {
        app.update();
        frames += 1;
        if first_spend.is_some() {
            continue;
        }
        let spent = app
            .world()
            .get::<RcsBudget>(ship)
            .expect("a root budget")
            .spent;
        if spent > 0.0 {
            let Some(Autopilot {
                action:
                    AutopilotAction::DockApproach {
                        plan: Some(plan), ..
                    },
                ..
            }) = app.world().get::<Autopilot>(ship)
            else {
                panic!("the hull spends RCS at tick {frames} with no DOCK pair planned");
            };
            let gap = app
                .world()
                .get::<GlobalTransform>(port)
                .expect("a port pose")
                .translation()
                .distance(
                    app.world()
                        .get::<GlobalTransform>(station_port)
                        .expect("a station port pose")
                        .translation(),
                );
            first_spend = Some((frames, gap, plan.entry));
        }
    }

    let (tick, gap, entry) = first_spend.expect("the close spends RCS");
    // The RCS opens 2 u from the entry; the port origins sit 0.5 u behind
    // their faces, so the origin gap reads 1 u more.
    assert!(
        gap <= entry + 3.0,
        "the hull first spends RCS at tick {tick}, {gap} u from the station port, more than \
         2 u short of the {entry} u corridor entry"
    );
    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
}

/// A DOCK approach leads the port with the station's spin measured from its
/// rotation over a forecast refresh: a steady spin keeps its rate, and a
/// jitter that leaves the station where it was leads with nothing, whatever
/// the instantaneous angular velocity said between.
#[test]
fn a_stations_mean_spin_keeps_a_steady_spin_and_drops_a_jitter_that_returns() {
    let steady = Vec3::new(0.0, 2.0_f32.to_radians(), 0.0);
    let start = Quat::from_rotation_x(0.7);
    let turned = Quat::from_scaled_axis(steady * 1.5) * start;
    let spin = DockForecast::mean_spin(start, 1.5, turned);
    assert!(
        (spin - steady).length() < 1e-4,
        "a steady 2 deg/s spin is led at {spin:?} rad/s"
    );
    // The same turn written on the other quaternion cover is the same spin.
    let spin = DockForecast::mean_spin(start, 1.5, -turned);
    assert!(
        (spin - steady).length() < 1e-4,
        "the negated rotation is led at {spin:?} rad/s"
    );
    assert_eq!(
        DockForecast::mean_spin(start, 1.0, start),
        Vec3::ZERO,
        "a station back where it stood a second before leads with no spin"
    );
}

/// A station on a 72 s orbit 148 u out about an 88.5 u planet sees the planet
/// circle it in its own frame. The forecast keeps that ring: a corridor 71 u
/// out along the orbit's track is refused on the planet, though the planet
/// stands 148 u from the station now, and a corridor along the orbit's normal
/// is not.
#[test]
fn a_planet_an_orbiting_station_circles_refuses_a_corridor_its_path_crosses() {
    const RADIUS: f32 = 88.5;
    const MU: f32 = 24_700.0;
    const ORBIT: f32 = 148.0;
    let planet = Entity::from_raw_u32(7).expect("a valid index");
    let gravity = GravitySettings::default();
    let wells = [(
        planet,
        Vec3::ZERO,
        nova_gameplay::gravity::GravityWell::from_mass(MU, RADIUS, &gravity),
    )];
    let field = [FieldBody {
        entity: planet,
        center: Vec3::ZERO,
        radius: RADIUS,
        velocity: None,
        feels_wells: false,
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
    }];
    let station = Vec3::new(ORBIT, 0.0, 0.0);
    let velocity = Vec3::Z * nova_gameplay::gravity::circular_orbit_speed(MU, ORBIT);
    let forecast: Vec<ForecastPath> =
        station_frame_sweep(station, velocity, &field, &wells, &gravity, 80.0)
            .iter()
            .map(|path| path.moved(station))
            .collect();
    let now = [ForecastPath {
        body: planet,
        offsets: vec![Vec3::ZERO; 2],
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
        spheres: Vec::new(),
    }];
    let hull = PortExtent {
        radius: 1.0,
        front: 0.0,
        back: 1.0,
        reach: 1.0,
    };
    let corridor = |axis: Vec3, paths: &[ForecastPath]| {
        let port = PortPose {
            face: station + axis * 4.0,
            axis,
        };
        let sweep = CorridorSweep::new(port, &hull, 1.0, 66.0).expect("the port has an axis");
        forecast_blocker(&sweep, port, paths, |_| {
            vec![(Collider::sphere(RADIUS), Vec3::ZERO, Quat::IDENTITY)]
        })
    };

    assert_eq!(
        corridor(Vec3::Z, &now),
        None,
        "the planet where it stands now is clear of the corridor along the orbit's track"
    );
    assert_eq!(
        corridor(Vec3::Z, &forecast).map(|(body, _)| body),
        Some(planet),
        "the planet's path crosses the corridor along the orbit's track"
    );
    assert_eq!(
        corridor(Vec3::Y, &forecast),
        None,
        "the planet's path stays clear of the corridor along the orbit's normal"
    );
}

/// Seconds of fixed time the rig has flown.
fn flown_s(app: &App) -> f32 {
    app.world().resource::<Time<Fixed>>().elapsed_secs()
}

/// Run the rig for `secs` of fixed time, calling `each` after every update.
fn fly_for(app: &mut App, secs: f32, mut each: impl FnMut(&App)) {
    let until = flown_s(app) + secs;
    while flown_s(app) < until {
        app.update();
        each(app);
    }
}

/// A pylon standing in the only corridor holds the approach before the hull
/// moves: the hull waits where it started, nothing touched, and the order
/// fails once the approach has held for its bound with no clear corridor.
#[test]
fn a_dock_order_whose_only_corridor_stays_blocked_holds_unmoved_then_fails_and_names_the_blocker() {
    let mut app = dock_flight_app();
    let (station, _) = slab_station(&mut app, true, Vec3::ZERO);
    let offset = Vec3::new(0.0, -9.0, 0.0);
    let (ship, _) = placed_visitor(&mut app, station, offset, Quat::IDENTITY);

    let blocker = app
        .world_mut()
        .run_system_once(move |corridors: DockCorridors| {
            let pair = corridors.ports.ranked_pairs(ship, station)[0];
            corridors.plan(ship, &pair, 0.0, &[]).err().flatten()
        })
        .expect("the sweep runs");
    assert_eq!(
        blocker.and_then(|blocker| blocker.id),
        Some("pylon".to_string()),
        "the sweep names the pylon"
    );

    order_dock(&mut app, ship, station);
    let start = flown_s(&app);
    while app.world().get::<ShipOrderReported>(ship).is_none()
        && flown_s(&app) - start < DOCK_BLOCKED_SECS + 2.0
    {
        app.update();
        assert!(touching(&app, ship, station).is_empty());
        let moved = (position_of(&app, ship) - position_of(&app, station) - offset).length();
        assert!(
            moved < 0.05,
            "the holding hull moved {moved} u off its start at {} s",
            flown_s(&app) - start
        );
    }
    let held = flown_s(&app) - start;
    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Failed],
        "the order fails once, after {held} s"
    );
    assert!(
        held >= DOCK_BLOCKED_SECS - 0.1,
        "the approach held {held} s, short of its {DOCK_BLOCKED_SECS} s bound"
    );
}

/// A rock that drifts with the station beside its only corridor, clear of the
/// swept hull by about 3 u but inside the rock's radius plus the leg's
/// clearance of the corridor's axis, holds no approach: the hull docks and
/// never touches the rock. Refused on that grown sphere, a station whose
/// corridors its cast found clear held its visitor 300 s and failed the
/// order (`station_ports_sandbox`, seed 13: a 44 u rock 58 u past the
/// corridor's end).
#[test]
fn a_rock_beside_a_clear_corridor_holds_no_dock_approach_and_the_hull_docks_clear_of_it() {
    const ROCK: f32 = 4.0;
    let mut app = dock_flight_app();
    let (station, station_port) = slab_station(&mut app, false, Vec3::ZERO);
    let (ship, port) = placed_visitor(&mut app, station, Vec3::new(0.0, -9.0, 0.0), Quat::IDENTITY);
    let (entry, clearance) = app
        .world_mut()
        .run_system_once(
            move |corridors: DockCorridors, settings: Res<FlightSettings>| {
                let pair = corridors.ports.ranked_pairs(ship, station)[0];
                let plan = corridors
                    .plan(ship, &pair, 0.0, &[])
                    .expect("the corridor is clear before the rock");
                (plan.entry, settings.avoid_margin)
            },
        )
        .expect("the sweep runs");
    // Beside the corridor's middle, 10 u off its axis: the swept hull is
    // under 3 u wide about it, the leg's clearance 20 u and more.
    let off_axis = ROCK + 6.0;
    assert!(
        off_axis < ROCK + clearance,
        "the rock stands inside its radius plus the leg's clearance of the axis"
    );
    let rock_at = position_of(&app, station) + Vec3::new(off_axis, entry * 0.5, 0.0);
    let rock = app
        .world_mut()
        .spawn((
            Name::new("rock"),
            RigidBody::Dynamic,
            Transform::from_translation(rock_at),
            LinearVelocity(STATION_VELOCITY),
            BodyRadius(ROCK),
        ))
        .id();
    app.world_mut().spawn((
        ChildOf(rock),
        Transform::default(),
        Collider::sphere(ROCK),
        ColliderDensity(1.0),
    ));
    settle(&mut app);
    app.world_mut().entity_mut(rock).insert((
        Transform::from_translation(rock_at),
        Position(rock_at),
        LinearVelocity(STATION_VELOCITY),
    ));
    let start = position_of(&app, station) + Vec3::new(0.0, -9.0, 0.0);
    app.world_mut().entity_mut(ship).insert((
        Position(start),
        LinearVelocity(STATION_VELOCITY),
        AngularVelocity::ZERO,
    ));
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let contacts = touching(&app, ship, rock);
        assert!(
            contacts.is_empty(),
            "the hull touches the rock at tick {frames}: {contacts:?}"
        );
        let contacts = touching(&app, ship, station);
        assert!(
            contacts.is_empty(),
            "the hull touches the station at tick {frames}: {contacts:?}"
        );
    }
    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port),
        "the capture joins the hull's port to the slab's"
    );
}

/// A hull that parks in a flying approach's corridor drops its pair on the
/// next forecast refresh; the approach holds, touching nothing, and docks once
/// the hull leaves. Cast only at selection, the corridor was flown into
/// whatever entered it later; refused on a parked hull, the order failed for
/// good where the hull would soon leave (a player's order behind a docked
/// visitor, seed 29).
#[test]
fn a_hull_that_parks_in_a_flying_approachs_corridor_holds_it_until_the_hull_leaves() {
    let mut app = dock_flight_app();
    let (station, station_port) = slab_station(&mut app, false, Vec3::ZERO);
    let (ship, port) = placed_visitor(&mut app, station, Vec3::new(0.0, -9.0, 0.0), Quat::IDENTITY);
    order_dock(&mut app, ship, station);
    let selected = |app: &App| {
        matches!(
            app.world()
                .get::<Autopilot>(ship)
                .map(|autopilot| autopilot.action),
            Some(AutopilotAction::DockApproach { plan: Some(_), .. })
        )
    };
    let holding = |app: &App| {
        matches!(
            app.world()
                .get::<Autopilot>(ship)
                .map(|autopilot| autopilot.action),
            Some(AutopilotAction::DockApproach {
                plan: None,
                blocked_s: Some(_),
                ..
            })
        )
    };
    let mut frames = 0;
    while !selected(&app) && frames < 10 {
        app.update();
        frames += 1;
    }
    assert!(selected(&app), "the clear corridor is selected at once");
    fly_for(&mut app, 2.0, |_| {});

    let above = position_of(&app, station) + Vec3::new(0.0, 3.0, 0.0);
    let parked = spawn_block(&mut app, above, STATION_VELOCITY, 1.0);
    let parked_at = flown_s(&app);
    while !holding(&app) && flown_s(&app) - parked_at < 2.5 {
        app.update();
    }
    assert!(
        holding(&app),
        "the approach drops its pair within a refresh of the hull parking: {:?}",
        app.world()
            .get::<Autopilot>(ship)
            .map(|autopilot| autopilot.action)
    );
    fly_for(&mut app, 30.0, |app| {
        assert!(holding(app), "the approach holds while the hull stays");
        assert!(touching(app, ship, station).is_empty());
        assert!(touching(app, ship, parked).is_empty());
    });

    app.world_mut().entity_mut(parked).despawn();
    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let contacts = touching(&app, ship, station);
        assert!(
            contacts.is_empty(),
            "the hull touches the station at tick {frames}: {contacts:?}"
        );
    }
    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once the hull has left, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port)
    );
}

/// A beam of 13 heavy cells along X, its centre of mass at the root, with one
/// free port on the +X end cell facing -Z, drifting with the rig's station.
///
/// It carries a live flight computer with no authority: the hull is flown,
/// so no settle takes its spin, and its loop applies no torque, so the spin
/// a test gives it holds by inertia alone.
fn beam_station(app: &mut App) -> (Entity, Entity) {
    const HALF: i32 = 6;
    let station = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            HullEnvelopeRadius(HALF as f32 + 1.0),
            RigidBody::Dynamic,
            Transform::default(),
            LinearVelocity(STATION_VELOCITY),
        ))
        .id();
    for x in -HALF..=HALF {
        app.world_mut().spawn((
            ChildOf(station),
            Name::new(format!("cell_{x}")),
            EntityId(format!("cell_{x}")),
            Transform::from_xyz(x as f32, 0.0, 0.0),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(100.0),
        ));
    }
    app.world_mut().spawn((
        ChildOf(station),
        Name::new("computer"),
        ControllerSectionMarker,
        PDController {
            frequency: 4.0,
            damping_ratio: 4.0,
            max_angular_acceleration: 0.0,
            sustained_angular_speed: f32::INFINITY,
        },
        PDControllerTarget(station),
        Transform::default(),
    ));
    let port = spawn_port(app, station, "end", Quat::IDENTITY);
    app.world_mut()
        .entity_mut(port)
        .insert(Transform::from_xyz(HALF as f32, 0.0, 0.0));
    settle(app);
    (station, port)
}

/// A dock order captures at a station spinning 2 deg/s, about its port's axis
/// and about an axis across it, with no contact. Matched to the centre of
/// mass's velocity alone, the hull lagged the turning entry and the port by
/// their speed over the 0.3/s closing gain, 1.5 to 4.3 u off the axis, outside
/// the 0.3 u gate, and held at the entry until its deadline ran out.
///
/// The spin settle runs as in production; the station's live computer keeps
/// it off the station, and the end check proves the spin held.
#[test]
fn a_dock_order_captures_at_a_spinning_station() {
    for axis in [Vec3::Z, Vec3::Y] {
        let mut app = dock_flight_app();
        app.add_systems(FixedUpdate, settle_dead_hull_spin.in_set(NovaFlightSystems));
        let (station, station_port) = beam_station(&mut app);
        let at = position_of(&app, station) + Vec3::new(6.0, 3.0, -20.0);
        let (ship, port) = visitor(&mut app, at);
        app.world_mut()
            .entity_mut(station)
            .insert(AngularVelocity(axis * 2.0_f32.to_radians()));
        order_dock(&mut app, ship, station);

        let mut frames = 0;
        while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
            app.update();
            frames += 1;
            let contacts = touching(&app, ship, station);
            assert!(
                contacts.is_empty(),
                "spin about {axis}: the hull touches the station at tick {frames}: {contacts:?}"
            );
        }
        assert_eq!(
            report_outcomes(&app, ship),
            vec![ShipOrderOutcome::Complete],
            "spin about {axis}: the order completes once, after {frames} ticks"
        );
        let docked = *app
            .world()
            .get::<DockedShip>(ship)
            .expect("the captured ship is docked");
        let connection = *app
            .world()
            .get::<DockingConnection>(docked.connection)
            .expect("the dock names its connection");
        assert_eq!(
            (connection.first_section, connection.second_section),
            (port, station_port),
            "spin about {axis}"
        );
        let held = app
            .world()
            .get::<AngularVelocity>(station)
            .unwrap()
            .0
            .length()
            .to_degrees();
        assert!(
            held > 1.5,
            "spin about {axis}: the station still turns at capture, {held} deg/s"
        );
    }
}

/// A station's turn goes to an armed approach, else to the longest engaged,
/// whatever the entity bits: a visitor bound after the player was ordered in
/// never takes the turn from it.
#[test]
fn a_later_dock_approach_never_takes_a_stations_turn_from_one_already_waiting() {
    let station = Entity::from_raw_u32(1).expect("a valid index");
    let approach = |engaged_s: f32, deadline: Option<f32>| AutopilotAction::DockApproach {
        station,
        plan: None,
        deadline,
        settled: false,
        engaged_s,
        blocked_s: None,
    };
    // Both index orders, so the entity bits favour each hull once.
    for (early, late) in [(2, 90), (90, 2)] {
        let early = Entity::from_raw_u32(early).expect("a valid index");
        let late = Entity::from_raw_u32(late).expect("a valid index");
        let armed = Entity::from_raw_u32(50).expect("a valid index");
        let waiting = [(early, approach(120.0, None)), (late, approach(4.0, None))];
        assert_eq!(
            dock_turns(waiting.into_iter()).get(&station),
            Some(&early),
            "the longest engaged takes the turn over the entity bits ({early:?}, {late:?})"
        );
        let flying = [
            (early, approach(120.0, None)),
            (late, approach(4.0, None)),
            (armed, approach(1.0, Some(300.0))),
        ];
        assert_eq!(
            dock_turns(flying.into_iter()).get(&station),
            Some(&armed),
            "an armed approach keeps the turn"
        );
    }
}

/// An approach holding for a clear corridor yields the station's turn to one
/// that is not, however long it has been engaged, and takes it back when that
/// one holds too: one visitor held on a blocked corridor never starves the
/// player's approach to a clear port.
#[test]
fn a_dock_approach_holding_for_a_clear_corridor_yields_the_stations_turn() {
    let station = Entity::from_raw_u32(1).expect("a valid index");
    let approach = |engaged_s: f32, blocked_s: Option<f32>| AutopilotAction::DockApproach {
        station,
        plan: None,
        deadline: None,
        settled: false,
        engaged_s,
        blocked_s,
    };
    let holder = Entity::from_raw_u32(2).expect("a valid index");
    let player = Entity::from_raw_u32(90).expect("a valid index");
    let yielded = [
        (holder, approach(300.0, Some(120.0))),
        (player, approach(4.0, None)),
    ];
    assert_eq!(
        dock_turns(yielded.into_iter()).get(&station),
        Some(&player),
        "the approach that is not holding takes the turn"
    );
    let both = [
        (holder, approach(300.0, Some(120.0))),
        (player, approach(4.0, Some(0.5))),
    ];
    assert_eq!(
        dock_turns(both.into_iter()).get(&station),
        Some(&holder),
        "with both holding, the longest engaged takes the turn back"
    );
}

/// The containment radius of [`walled_station`] about its centre of mass,
/// rounded up.
const WALLED_ENVELOPE: f32 = 8.5;

/// A slab with a wall standing on its +X edge, a heavy keel hung well off its
/// -X edge so the centre of mass sits level with the berth and far to the
/// port's -X side, and one port facing +Y 1.2 u in from the slab's centre
/// toward -X. Static. Returns the station and its port.
///
/// From a hull beside the port, a corner pushed out of the centre of mass
/// points almost straight at the wall.
fn walled_station(app: &mut App) -> (Entity, Entity) {
    let station = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            HullEnvelopeRadius(WALLED_ENVELOPE),
            RigidBody::Dynamic,
            Transform::default(),
        ))
        .id();
    let mut cells: Vec<(String, Vec3, f32)> = Vec::new();
    for z in -2..=2 {
        for x in -2..=2 {
            cells.push((
                format!("slab_{x}_{z}"),
                Vec3::new(x as f32, 0.0, z as f32),
                100.0,
            ));
        }
        for y in 1..=3 {
            let at = Vec3::new(2.0, y as f32, z as f32);
            cells.push((format!("wall_{y}_{z}"), at, 100.0));
            let at = Vec3::new(-5.0, y as f32, z as f32);
            cells.push((format!("keel_{y}_{z}"), at, 5000.0));
        }
    }
    for (id, at, density) in cells {
        app.world_mut().spawn((
            ChildOf(station),
            Name::new(id.clone()),
            EntityId(id),
            Transform::from_translation(at),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(density),
        ));
    }
    let port = spawn_port(app, station, "dorsal", Quat::from_rotation_x(FRAC_PI_2));
    app.world_mut().entity_mut(port).insert(
        Transform::from_xyz(-1.2, 0.0, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
    );
    settle(app);
    (station, port)
}

/// The face centre and outward axis of `port`, mounted directly on `root`, in
/// avian's pose.
fn port_face(app: &App, root: Entity, port: Entity) -> (Vec3, Vec3) {
    let position = app.world().get::<Position>(root).unwrap().0;
    let rotation = app.world().get::<Rotation>(root).unwrap().0;
    let mount = app.world().get::<Transform>(port).unwrap();
    let face =
        position + rotation * (mount.translation + mount.rotation * Vec3::new(0.0, 0.0, -0.5));
    (face, rotation * mount.rotation * Vec3::NEG_Z)
}

/// A hull inside the swept corridor that has drifted off the axis past the
/// final leg's gate, but not out of the tube, backs out along the axis and
/// closes again: its port never leaves the tube and nothing touches the
/// station. Routed by the leg planner from inside the station's bubble, it
/// cornered out of the centre of mass and into the wall beside the port.
#[test]
fn a_dock_approach_that_drifts_off_axis_inside_the_corridor_backs_out_along_it() {
    let mut app = dock_flight_app();
    let (station, station_port) = walled_station(&mut app);
    // The port faces -Y with its face 1.5 u above the station port's face and
    // 0.5 u toward the wall: in the tube, outside the 0.3 u gate.
    let (ship, port) = placed_visitor(
        &mut app,
        station,
        Vec3::new(-0.7, 2.5, 0.0),
        Quat::from_rotation_z(-FRAC_PI_2),
    );
    app.world_mut()
        .entity_mut(ship)
        .insert(LinearVelocity(Vec3::ZERO));
    // The rig's controller holds the attitude it spawned with; hold the placed
    // one instead, or the hull swings its port off the axis before any
    // approach flies.
    let mut inputs = app
        .world_mut()
        .query::<(&ChildOf, &mut ControllerSectionRotationInput)>();
    for (&ChildOf(parent), mut input) in inputs.iter_mut(app.world_mut()) {
        if parent == ship {
            **input = Quat::from_rotation_z(-FRAC_PI_2);
        }
    }
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    let mut planned = None;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let contacts = touching(&app, ship, station);
        assert!(
            contacts.is_empty(),
            "the hull touches the station at tick {frames}: {contacts:?}"
        );
        if let Some(AutopilotAction::DockApproach {
            plan: Some(plan), ..
        }) = app
            .world()
            .get::<Autopilot>(ship)
            .map(|autopilot| autopilot.action)
        {
            planned = Some(plan);
        }
        let Some(plan) = planned else {
            continue;
        };
        let (station_face, axis) = port_face(&app, station, station_port);
        let (face, _) = port_face(&app, ship, port);
        let from_face = face - station_face;
        let along = from_face.dot(axis);
        let lateral = (from_face - axis * along).length();
        assert!(
            along >= 0.0 && along <= plan.entry + 0.3 && lateral < plan.lateral,
            "the port left the tube at tick {frames}: {along} u along, {lateral} u off \
             (entry {}, tube {})",
            plan.entry,
            plan.lateral
        );
    }

    let plan = planned.expect("the approach planned a corridor");
    assert!(
        plan.lateral > 0.5,
        "the start sits inside the tube: {}",
        plan.lateral
    );
    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
}

/// A hull aligned with the slab's port, 1.5 u beyond the corridor entry and
/// 1 u off the axis, nearly at rest in the station's frame, trims into the
/// tube and captures. Within 2 u of the entry the 0.2 u/s closing command sits
/// inside the drive's crumb band, so on the drive alone the port sat aligned
/// outside the tube until the order's deadline ran out (seed 13 of
/// `system_station_visits`).
#[test]
fn a_dock_hull_drifting_just_outside_the_corridor_entry_trims_into_it_and_captures() {
    let mut app = dock_flight_app();
    let (station, station_port) = slab_station(&mut app, false, Vec3::ZERO);
    let facing_down = Quat::from_rotation_z(-FRAC_PI_2);
    let (ship, port) = placed_visitor(&mut app, station, Vec3::new(1.0, 12.0, 0.0), facing_down);
    let mut inputs = app
        .world_mut()
        .query::<(&ChildOf, &mut ControllerSectionRotationInput)>();
    for (&ChildOf(parent), mut input) in inputs.iter_mut(app.world_mut()) {
        if parent == ship {
            **input = facing_down;
        }
    }
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    let plan = loop {
        app.update();
        frames += 1;
        if let Some(AutopilotAction::DockApproach {
            plan: Some(plan), ..
        }) = app
            .world()
            .get::<Autopilot>(ship)
            .map(|autopilot| autopilot.action)
        {
            break plan;
        }
        assert!(frames < 600, "the approach never planned a corridor");
    };

    // Re-place the port 1.5 u beyond the entry and 1 u off the axis, at rest
    // in the station's frame but for a 0.02 u/s drift toward the axis: faster
    // carries the hull past 2 u from the entry, where the drive burns again.
    let (station_face, axis) = port_face(&app, station, station_port);
    let (face, _) = port_face(&app, ship, port);
    let target = station_face + axis * (plan.entry + 1.5) + Vec3::X;
    let at = position_of(&app, ship) + (target - face);
    let station_velocity = **app.world().get::<LinearVelocity>(station).unwrap();
    app.world_mut().entity_mut(ship).insert((
        Transform::from_translation(at).with_rotation(facing_down),
        Position(at),
        Rotation(facing_down),
        LinearVelocity(station_velocity + Vec3::new(-0.02, 0.0, 0.0)),
        AngularVelocity::ZERO,
    ));

    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port),
        "the capture joins the hull's port to the slab's"
    );
}

/// The containment radius of the 7x1x1 beam about its centre, rounded up.
const BEAM_ROW_ENVELOPE: f32 = 3.6;

/// A 7x1x1 cell beam along X drifting at [`STATION_VELOCITY`], with three free
/// ports on its top face facing +Y: `left` at x -3, `middle` at x 0 and
/// `right` at x 3, and `left` the port it keeps for the player
/// ([`StationKeptPort`]). A hull of the flight rig docked at the middle port
/// stands in both outer ports' corridors; docked at an outer port it leaves
/// the far one clear. Returns the station and the ports, left to right.
fn beam_row_station(app: &mut App) -> (Entity, [Entity; 3]) {
    let station = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            StationKeptPort("left".to_string()),
            HullEnvelopeRadius(BEAM_ROW_ENVELOPE),
            RigidBody::Dynamic,
            Transform::default(),
            LinearVelocity(STATION_VELOCITY),
        ))
        .id();
    for x in -3..=3 {
        let id = format!("beam_{x}");
        app.world_mut().spawn((
            ChildOf(station),
            Name::new(id.clone()),
            EntityId(id),
            Transform::from_xyz(x as f32, 0.0, 0.0),
            Collider::cuboid(1.0, 1.0, 1.0),
            ColliderDensity(100.0),
        ));
    }
    let dorsal = Quat::from_rotation_x(FRAC_PI_2);
    let ports = [("left", -3.0), ("middle", 0.0), ("right", 3.0)].map(|(id, x)| {
        let port = spawn_port(app, station, id, dorsal);
        app.world_mut()
            .entity_mut(port)
            .insert(Transform::from_xyz(x, 0.0, 0.0).with_rotation(dorsal));
        port
    });
    settle(app);
    (station, ports)
}

/// An AI visitor that starts over the middle port, whose berth would stand in
/// the kept `left` port's corridor, takes neither the kept port nor the
/// middle one: it docks at `right`, and the player then docks at the kept
/// port. Taking the nearest port, a visitor left the player no clear
/// corridor, and the player's approach held for its bound and failed
/// (`station_ports_sandbox`, seed 13).
#[test]
fn an_ai_visitor_never_takes_the_kept_port_nor_docks_where_it_blocks_it() {
    let mut app = dock_flight_app();
    let (station, [left, middle, right]) = beam_row_station(&mut app);
    let facing_down = Quat::from_rotation_z(-FRAC_PI_2);
    let (visitor, _) = placed_visitor(&mut app, station, Vec3::new(0.0, 8.0, 0.0), facing_down);
    app.world_mut()
        .entity_mut(visitor)
        .insert(AISpaceshipMarker);
    let (player, _) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, -12.0, 0.0),
        Quat::IDENTITY,
    );
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    order_dock(&mut app, visitor, station);

    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(visitor).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }
    assert_eq!(
        report_outcomes(&app, visitor),
        vec![ShipOrderOutcome::Complete],
        "the visitor docks, after {frames} ticks"
    );
    let held = |app: &App, ship: Entity| {
        let docked = *app
            .world()
            .get::<DockedShip>(ship)
            .expect("the ship is docked");
        app.world()
            .get::<DockingConnection>(docked.connection)
            .expect("the dock names its connection")
            .second_section
    };
    let visited = held(&app, visitor);
    assert_eq!(
        visited, right,
        "the visitor docks at the right port, not the kept left {left:?} nor the middle \
         {middle:?} that blocks it"
    );

    order_dock(&mut app, player, station);
    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(player).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }
    assert_eq!(
        report_outcomes(&app, player),
        vec![ShipOrderOutcome::Complete],
        "the player docks, after {frames} ticks"
    );
    assert_eq!(
        held(&app, player),
        left,
        "the player docks at the kept port"
    );
}

/// With only the kept port and its neighbour free, the station keeps an AI
/// visitor off both: the kept port is the player's, and a berth at the
/// neighbour stands in its corridor. The visitor waits on its order and takes
/// no dock turn, so the player ordered after it still flies in and docks.
/// Holding the turn, the waiting visitor starved the player's
/// approach (`station_ports_sandbox`, seed 13).
#[test]
fn a_visitor_kept_off_every_port_leaves_the_dock_turn_to_the_player() {
    let mut app = dock_flight_app();
    let (station, [left, middle, right]) = beam_row_station(&mut app);
    app.world_mut().entity_mut(right).despawn();
    settle(&mut app);
    // Off the beam's end, clear of both corridors, as a waiting hull is put.
    let (visitor, _) = placed_visitor(&mut app, station, Vec3::new(14.0, 0.0, 0.0), Quat::IDENTITY);
    app.world_mut()
        .entity_mut(visitor)
        .insert(AISpaceshipMarker);
    let (player, _) = placed_visitor(
        &mut app,
        station,
        Vec3::new(0.0, -12.0, 0.0),
        Quat::IDENTITY,
    );
    app.world_mut()
        .entity_mut(player)
        .insert(PlayerSpaceshipMarker);
    order_dock(&mut app, visitor, station);
    for _ in 0..60 {
        app.update();
    }
    let kept_off = app
        .world_mut()
        .run_system_once(move |corridors: DockCorridors| {
            corridors.keeps_off_every_pair(visitor, station)
        })
        .expect("the corridor queries run");
    assert!(
        kept_off,
        "the station keeps the visitor off the kept port and the one that blocks it"
    );

    order_dock(&mut app, player, station);
    let mut frames = 0;
    while app.world().get::<ShipOrderReported>(player).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
    }
    assert_eq!(
        report_outcomes(&app, player),
        vec![ShipOrderOutcome::Complete],
        "the player docks while the visitor waits, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(player)
        .expect("the player is docked");
    let taken = app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection")
        .second_section;
    assert!(
        [left, middle].contains(&taken),
        "the player docks at a free port"
    );
    assert!(
        app.world().get::<DockedShip>(visitor).is_none()
            && app.world().get::<ShipOrderReported>(visitor).is_none(),
        "the visitor still waits on its order, undocked"
    );
}

/// A visitor whose only free port but the kept one is blocked holds for a
/// clear corridor and fails its order once the hold reaches its bound. The
/// clear kept port does not make the station full to it: waited out as full,
/// a visitor whose free ports a rock's forecast closed held off the station
/// without end and logged nothing (`station_ports_sandbox`, seed 13).
#[test]
fn a_visitor_whose_free_ports_are_blocked_beside_the_clear_kept_port_holds_then_fails() {
    let mut app = dock_flight_app();
    let (station, [_, middle, right]) = beam_row_station(&mut app);
    app.world_mut().entity_mut(middle).despawn();
    app.world_mut().spawn((
        ChildOf(station),
        Name::new("pylon"),
        EntityId("pylon".to_string()),
        Transform::from_xyz(3.0, 3.0, 0.0),
        Collider::cuboid(1.0, 1.0, 1.0),
        ColliderDensity(100.0),
    ));
    settle(&mut app);
    let (visitor, _) = placed_visitor(&mut app, station, Vec3::new(14.0, 0.0, 0.0), Quat::IDENTITY);
    app.world_mut()
        .entity_mut(visitor)
        .insert(AISpaceshipMarker);

    let blocker = app
        .world_mut()
        .run_system_once(move |corridors: DockCorridors| {
            let pairs = corridors.ports.ranked_pairs(visitor, station);
            let pair = pairs
                .iter()
                .find(|pair| pair.second_section == right)
                .copied()
                .expect("the visitor has a pair to the right port");
            corridors.plan(visitor, &pair, 0.0, &[]).err().flatten()
        })
        .expect("the sweep runs");
    assert_eq!(
        blocker.and_then(|blocker| blocker.id),
        Some("pylon".to_string()),
        "the pylon blocks the right port's corridor"
    );

    order_dock(&mut app, visitor, station);
    let start = flown_s(&app);
    while app.world().get::<ShipOrderReported>(visitor).is_none()
        && flown_s(&app) - start < DOCK_BLOCKED_SECS + 2.0
    {
        app.update();
    }
    let held = flown_s(&app) - start;
    assert_eq!(
        report_outcomes(&app, visitor),
        vec![ShipOrderOutcome::Failed],
        "the order fails once, after {held} s"
    );
    assert!(
        held >= DOCK_BLOCKED_SECS - 0.1,
        "the approach held {held} s, short of its {DOCK_BLOCKED_SECS} s bound"
    );
    assert!(
        app.world().get::<DockedShip>(visitor).is_none(),
        "the visitor never docks"
    );
}

/// The angular authority of [`miner`]'s controller, rad/s^2: the 56 deg/s
/// turn the station miners of `station_fleet_sandbox` fly with.
const MINER_ANGULAR_ACCELERATION: f32 = 1.5;

/// The flight rig's ship as a station miner: its port on the stern, facing
/// aft, 4.5 u behind the centre of mass, so a burn toward the station turns
/// the port away from it, and the controller's authority cut to
/// [`MINER_ANGULAR_ACCELERATION`]. Placed at `offset` from `station`, rolled
/// by `rotation`, drifting with the station, and the controller holding that
/// attitude.
fn miner(app: &mut App, station: Entity, offset: Vec3, rotation: Quat) -> (Entity, Entity) {
    let at = position_of(app, station) + offset;
    let (ship, ..) = spawn_ship(app);
    app.world_mut()
        .entity_mut(ship)
        .insert((Transform::from_translation(at), RcsIntent::default()));
    let aft = Quat::from_rotation_y(PI);
    let port = spawn_port(app, ship, "stern", aft);
    app.world_mut()
        .entity_mut(port)
        .insert(Transform::from_xyz(0.0, 0.0, 4.0).with_rotation(aft));
    let mut controllers = app.world_mut().query::<(
        &ChildOf,
        &mut PDController,
        &mut ControllerSectionRotationInput,
    )>();
    for (&ChildOf(parent), mut pd, mut input) in controllers.iter_mut(app.world_mut()) {
        if parent == ship {
            pd.max_angular_acceleration = MINER_ANGULAR_ACCELERATION;
            **input = rotation;
        }
    }
    settle(app);
    app.world_mut().entity_mut(ship).insert((
        Transform::from_translation(at).with_rotation(rotation),
        Position(at),
        Rotation(rotation),
        LinearVelocity(STATION_VELOCITY),
        AngularVelocity::ZERO,
    ));
    (ship, port)
}

/// A miner at rest just inside its corridor entry, 30 u off the slab, with its
/// stern port 90 deg off the axis, turns the port on there, keeps it on and
/// docks inside its deadline. The turn swings the face, 4.5 u from the centre
/// of mass, out of the tube and over 2 u from the entry. With the RCS gate
/// measured from the face, the drive then took the hull to burn and turned
/// the aligned port away; the miners of `station_fleet_sandbox` (seed 10)
/// flew out and back that way until their deadline.
#[test]
fn a_stern_port_miner_turning_its_port_on_at_the_corridor_entry_keeps_it_on_and_docks() {
    let mut app = dock_flight_app();
    let (station, station_port) = slab_station(&mut app, false, Vec3::ZERO);
    let port_sideways = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
    let (ship, port) = miner(&mut app, station, Vec3::new(0.0, 40.0, 0.0), port_sideways);
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    let plan = loop {
        app.update();
        frames += 1;
        if let Some(AutopilotAction::DockApproach {
            plan: Some(plan), ..
        }) = app
            .world()
            .get::<Autopilot>(ship)
            .map(|autopilot| autopilot.action)
        {
            break plan;
        }
        assert!(frames < 600, "the approach never planned a corridor");
    };

    // Re-place the face on the axis 0.5 u inside the entry, at rest in the
    // station's frame.
    let (station_face, axis) = port_face(&app, station, station_port);
    let (face, _) = port_face(&app, ship, port);
    let target = station_face + axis * (plan.entry - 0.5);
    let at = position_of(&app, ship) + (target - face);
    let start = at.distance(position_of(&app, station));
    assert!(
        (25.0..=60.0).contains(&start),
        "the miner starts {start} u off the station"
    );
    let station_velocity = **app.world().get::<LinearVelocity>(station).unwrap();
    app.world_mut().entity_mut(ship).insert((
        Transform::from_translation(at).with_rotation(port_sideways),
        Position(at),
        Rotation(port_sideways),
        LinearVelocity(station_velocity),
        AngularVelocity::ZERO,
    ));

    // Degrees the port stands off opposing the station port's axis.
    let off_axis = |app: &App| {
        let (_, axis) = port_face(app, station, station_port);
        let (_, own) = port_face(app, ship, port);
        own.angle_between(-axis).to_degrees()
    };
    let mut aligned = false;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        let off = off_axis(&app);
        aligned |= off < 5.0;
        assert!(
            !aligned || off < 20.0,
            "the port turned {off} deg off the axis after it was on, at tick {frames}"
        );
    }

    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured miner is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, station_port),
        "the capture joins the miner's stern port to the slab's"
    );
}

/// Every docked tender of `station`.
fn docked_at(app: &mut App, station: Entity) -> Vec<Entity> {
    let mut docked = app.world_mut().query::<(Entity, &DockedShip)>();
    docked
        .iter(app.world())
        .filter_map(|(ship, docked)| {
            app.world()
                .get::<DockingConnection>(docked.connection)
                .is_some_and(|connection| connection.joins(station))
                .then_some(ship)
        })
        .collect()
}

/// A DOCK approach reads the one obstacle filter every leg reads: a hull
/// parked beside the station is in its way, the station it docks at and the
/// hull docked there are not, and neither is its own hull.
#[test]
fn a_dock_approach_routes_round_a_parked_hull_but_never_its_station_or_the_hulls_docked_there() {
    let mut app = dock_flight_app();
    let (station, ..) = station_with_one_free_port(&mut app);
    let tender = docked_at(&mut app, station);
    assert_eq!(tender.len(), 1, "the rig docks one tender");
    let (ship, _) = visitor(&mut app, Vec3::new(0.0, 10.0, 20.0));
    let parked = spawn_block(&mut app, Vec3::new(0.0, 8.0, 10.0), STATION_VELOCITY, 1.0);
    for hull in [tender[0], ship, parked] {
        app.world_mut()
            .entity_mut(hull)
            .insert(HullEnvelopeRadius(CELL_ENVELOPE));
    }
    settle(&mut app);

    let kept = app
        .world_mut()
        .run_system_once(move |obstacles: LegObstacles| {
            let field = obstacles.field();
            let exclusion = obstacles.exclusion(ship, Some(station));
            field
                .hulls
                .iter()
                .map(|hull| hull.entity)
                .filter(|&hull| exclusion.keeps(hull))
                .collect::<Vec<_>>()
        })
        .expect("the obstacle source reads the rig");
    assert_eq!(kept, vec![parked], "only the parked hull is in the way");
}

/// A busy station still takes a visitor: with a tender docked at one port and
/// a hull parked across the way to the other, the order routes round the
/// parked hull, touches nothing and captures on the free port.
#[test]
fn a_dock_order_at_a_busy_station_routes_round_a_parked_hull_and_captures() {
    let mut app = dock_flight_app();
    let (station, _held, free) = station_with_one_free_port(&mut app);
    let tender = docked_at(&mut app, station);
    let (ship, port) = visitor(&mut app, Vec3::new(0.0, 10.0, 20.0));
    let parked = spawn_block(&mut app, Vec3::new(0.0, 8.0, 10.0), STATION_VELOCITY, 1.0);
    for hull in tender.into_iter().chain([parked]) {
        app.world_mut()
            .entity_mut(hull)
            .insert(HullEnvelopeRadius(CELL_ENVELOPE));
    }
    order_dock(&mut app, ship, station);

    let mut frames = 0;
    let mut detoured = false;
    while app.world().get::<ShipOrderReported>(ship).is_none() && frames < APPROACH_FRAMES {
        app.update();
        frames += 1;
        detoured |= app
            .world()
            .get::<Autopilot>(ship)
            .is_some_and(|autopilot| autopilot.detour.is_some());
        let contacts = touching(&app, ship, parked);
        assert!(
            contacts.is_empty(),
            "the hull touches the parked hull at tick {frames}: {contacts:?}"
        );
    }
    assert_eq!(
        report_outcomes(&app, ship),
        vec![ShipOrderOutcome::Complete],
        "the order completes once, after {frames} ticks"
    );
    assert!(detoured, "the approach held a corner round the parked hull");
    let docked = *app
        .world()
        .get::<DockedShip>(ship)
        .expect("the captured ship is docked");
    let connection = *app
        .world()
        .get::<DockingConnection>(docked.connection)
        .expect("the dock names its connection");
    assert_eq!(
        (connection.first_section, connection.second_section),
        (port, free),
        "the capture joins the free port"
    );
}
