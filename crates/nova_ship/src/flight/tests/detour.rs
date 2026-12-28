//! GOTO and GotoPos legs around sized bodies: the leg the autopilot plans
//! through `flight::navigation` on the real actuator chain.
//!
//! Reproduces the straight-leg-into-rock defect: before the planner moved into
//! `autopilot_step`, a GotoPos through a body on the leg flew into it
//! (`/tmp/nova-goto-repro`, scenario `goto_through_body`). The rocks here
//! carry no collider, so a hull that flies through one does so silently and
//! the daylight census is the proof.
//!
//! A ship and a station are obstacles too, sized by their envelope: the
//! hulls here carry no collider either, so the same census is the proof.

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};
use nova_events::units::prelude::*;
use nova_gameplay::{prelude::*, test_support::settle};

use super::support::*;
use crate::{flight::prediction::predict_flight_path, prelude::*};

/// The two reference arms: a skiff's and a carrier's.
const ARMS: [f32; 2] = [4.0, 18.3];

/// The leg: from the origin to a mark 300 u down -Z.
const MARK: Vec3 = Vec3::new(0.0, 0.0, -300.0);

/// A 40 u rock sitting 5 u off the leg's line, halfway down it.
const ROCK: Vec3 = Vec3::new(5.0, 0.0, -150.0);
const ROCK_RADIUS: f32 = 40.0;

/// The closest the hull's SKIN came to the rock's surface over a flight, with
/// the tick the leg released at. Panics when the leg does not release inside
/// the budget.
fn fly_until_released(app: &mut App, ship: Entity, arm: f32, rock: Vec3) -> (f32, usize) {
    let mut min_daylight = f32::INFINITY;
    for tick in 0..9600 {
        app.update();
        let com = com_of(app, ship);
        min_daylight = min_daylight.min(com.distance(rock) - ROCK_RADIUS - arm);
        if app.world().get::<Autopilot>(ship).is_none() {
            return (min_daylight, tick);
        }
    }
    panic!("the {arm}u hull must round the rock and release at its mark (closest daylight {min_daylight:.1}u)");
}

fn com_of(app: &App, ship: Entity) -> Vec3 {
    let position = app.world().get::<Position>(ship).unwrap().0;
    let rotation = app.world().get::<Rotation>(ship).unwrap();
    let com = app
        .world()
        .get::<ComputedCenterOfMass>(ship)
        .map_or(Vec3::ZERO, |com| com.0);
    rotation.mul_vec3(com) + position
}

/// A hull of `arm`, at rest at the origin, engaged on a GotoPos at [`MARK`].
fn engaged_ship(app: &mut App, arm: f32) -> Entity {
    let (ship, _, _) = spawn_ship(app);
    size_hull(app, ship, arm);
    settle(app);
    assert_eq!(
        app.world().get::<HullRadius>(ship).map(|radius| **radius),
        Some(arm),
        "the rig publishes the arm it was asked for"
    );
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::GotoPos {
            position: MARK,
        }));
    ship
}

/// The reproduced defect, held down: a body on the leg is rounded with the
/// whole hull, not flown through. Run on both reference hulls because the
/// hull arm is exactly what a margin judged against the centre line spends.
/// The flip the instruments mark is the final leg's: braking toward a corner
/// never consumes it.
#[test]
fn a_goto_leg_blocked_by_a_rock_is_flown_around_it_with_its_whole_hull() {
    for arm in ARMS {
        let mut app = flight_app();
        app.world_mut()
            .spawn((Transform::from_translation(ROCK), BodyRadius(ROCK_RADIUS)));
        let ship = engaged_ship(&mut app, arm);
        let margin = app.world().resource::<FlightSettings>().avoid_margin;
        let standoff = app.world().resource::<FlightSettings>().arrival_standoff;

        let mut min_daylight = f32::INFINITY;
        let mut detoured = false;
        let mut released = None;
        for tick in 0..9600 {
            app.update();
            let com = com_of(&app, ship);
            min_daylight = min_daylight.min(com.distance(ROCK) - ROCK_RADIUS - arm);
            match app.world().get::<Autopilot>(ship) {
                Some(autopilot) => {
                    if autopilot.detour.is_some() {
                        detoured = true;
                        assert!(
                            !autopilot.flip_marker_consumed,
                            "braking toward a corner must not spend the leg's flip"
                        );
                        assert_eq!(
                            app.world()
                                .get::<ManeuverTelemetry>(ship)
                                .map(|t| t.goal_entity),
                            Some(None),
                            "a corner is a mark of its own, not the target"
                        );
                    }
                }
                None => {
                    released = Some(tick);
                    break;
                }
            }
        }
        assert!(
            released.is_some(),
            "the {arm}u hull must round the rock and release at its mark (closest daylight \
             {min_daylight:.1}u)"
        );
        assert!(
            detoured,
            "the {arm}u hull planned a corner for the rock on its leg"
        );
        assert!(
            min_daylight >= margin,
            "the {arm}u hull's SKIN must keep the {margin}u margin off the rock, got \
             {min_daylight:.1}u"
        );
        let gap = com_of(&app, ship).distance(MARK) - arm;
        assert!(
            gap <= standoff + 6.0,
            "the {arm}u hull parks at its mark, not at a corner: gap {gap:.1}u"
        );
    }
}

/// A hull parked inside a body's margin leaves it without crossing the rock:
/// the margin is already spent, so the leg is judged on contact and the corner
/// steers the hull out before it goes around.
#[test]
fn a_hull_inside_a_rocks_margin_leaves_without_crossing_it() {
    let arm = ARMS[0];
    // 55 u off the centre of a 40 u rock: inside its 40 + 4 + 20 bubble, with
    // the mark dead behind the rock.
    let rock = Vec3::new(0.0, 0.0, -55.0);
    let mut app = flight_app();
    app.world_mut()
        .spawn((Transform::from_translation(rock), BodyRadius(ROCK_RADIUS)));
    let ship = engaged_ship(&mut app, arm);

    let (min_daylight, _) = fly_until_released(&mut app, ship, arm, rock);
    assert!(
        min_daylight > 0.0,
        "the hull never crosses the rock's surface, got {min_daylight:.1}u of daylight"
    );
    let gap = com_of(&app, ship).distance(MARK) - arm;
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    assert!(
        gap <= standoff + 6.0,
        "the leg still parks at its mark: gap {gap:.1}u"
    );
}

/// A nav beacon is a mark to fly to, not a rock to fly around: its published
/// size never blocks a leg, even dead on the line.
#[test]
fn a_beacon_dead_on_the_leg_is_flown_through_not_around() {
    let arm = ARMS[0];
    let beacon = Vec3::new(0.0, 0.0, -150.0);
    let mut app = flight_app();
    app.world_mut().spawn((
        Transform::from_translation(beacon),
        BodyRadius(ROCK_RADIUS),
        BeaconMarker,
    ));
    let ship = engaged_ship(&mut app, arm);
    for tick in 0..9600 {
        app.update();
        match app.world().get::<Autopilot>(ship) {
            Some(autopilot) => assert_eq!(
                autopilot.detour, None,
                "a beacon is no obstacle: no corner on tick {tick}"
            ),
            None => break,
        }
    }
    let gap = com_of(&app, ship).distance(MARK) - arm;
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    assert!(
        gap <= standoff + 6.0,
        "the leg parks at its mark through the beacon: gap {gap:.1}u"
    );
}

/// Cancelling the maneuver drops the corner with it, and a new engage starts
/// with no corner and replans against the live field.
#[test]
fn cancelling_a_detouring_goto_drops_the_corner_and_a_new_engage_replans() {
    let mut app = flight_app();
    app.world_mut()
        .spawn((Transform::from_translation(ROCK), BodyRadius(ROCK_RADIUS)));
    let ship = engaged_ship(&mut app, ARMS[0]);
    app.update();
    let held = app
        .world()
        .get::<Autopilot>(ship)
        .and_then(|autopilot| autopilot.detour)
        .expect("the blocked leg holds a corner after its first tick");
    assert_eq!(
        app.world().get::<ManeuverTelemetry>(ship).map(|t| t.goal),
        Some(held),
        "the published leg flies the corner"
    );

    app.world_mut().entity_mut(ship).remove::<Autopilot>();
    app.update();
    assert!(
        app.world().get::<ManeuverTelemetry>(ship).is_none(),
        "a cancelled leg publishes nothing, corner included"
    );

    let fresh = Autopilot::engage(AutopilotAction::GotoPos { position: MARK });
    assert_eq!(fresh.detour, None, "a new engage holds no corner");
    app.world_mut().entity_mut(ship).insert(fresh);
    app.update();
    assert!(
        app.world()
            .get::<Autopilot>(ship)
            .is_some_and(|autopilot| autopilot.detour.is_some()),
        "the re-engaged leg replans its corner against the rock"
    );
}

/// The prediction flies the same planner against the bodies it saw at its
/// seed, so the drawn path bends around the rock instead of running through
/// it.
#[test]
fn a_prediction_of_a_blocked_leg_bends_around_the_rock() {
    let mut app = flight_app();
    let fixed_step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(fixed_step));
    app.add_systems(
        FixedPostUpdate,
        predict_flight_path.after(PhysicsSystems::Writeback),
    );
    app.world_mut()
        .spawn((Transform::from_translation(ROCK), BodyRadius(ROCK_RADIUS)));
    let arm = ARMS[0];
    let ship = engaged_ship(&mut app, arm);
    app.world_mut()
        .entity_mut(ship)
        .insert(PlayerSpaceshipMarker);
    let margin = app.world().resource::<FlightSettings>().avoid_margin;

    let mut prediction = None;
    for _ in 0..400 {
        app.update();
        if let Some(published) = app.world().get::<FlightPrediction>(ship) {
            prediction = Some(published.clone());
            break;
        }
    }
    let prediction = prediction.expect("a GotoPos on the player ship publishes a prediction");
    let closest = prediction
        .points
        .iter()
        .map(|point| point.distance(ROCK) - ROCK_RADIUS - arm)
        .fold(f32::INFINITY, f32::min);
    assert!(
        closest >= margin,
        "the predicted path keeps the margin off the rock, closest {closest:.1}u"
    );
    let bend = prediction
        .points
        .iter()
        .map(|point| Vec2::new(point.x, point.y).length())
        .fold(0.0f32, f32::max);
    assert!(
        bend > ROCK_RADIUS,
        "the predicted path leaves the straight line to round the rock, bend {bend:.1}u"
    );
}

/// A body that is not finite plans a goal that is not finite. The leg is not
/// flown: the autopilot disengages and publishes nothing.
#[test]
fn a_non_finite_body_on_the_leg_refuses_the_leg_instead_of_flying_it() {
    let mut app = flight_app();
    app.world_mut().spawn((
        Transform::from_translation(Vec3::new(f32::NAN, 0.0, -150.0)),
        BodyRadius(ROCK_RADIUS),
    ));
    let ship = engaged_ship(&mut app, ARMS[0]);
    app.update();
    assert!(
        app.world().get::<Autopilot>(ship).is_none(),
        "a leg planned against a non-finite body disengages"
    );
    assert!(
        app.world().get::<ManeuverTelemetry>(ship).is_none(),
        "and publishes no leg"
    );
    assert_eq!(
        velocity_of(&app, ship),
        Vec3::ZERO,
        "the hull did not fly the tick"
    );
}

/// A hull parked at `at`: a ship or station root with one live section of
/// half extent `half`, so its published envelope is `half * sqrt(3)` about
/// its origin. A station stands still as a static body; a ship holds still
/// as a kinematic one.
fn parked_hull(app: &mut App, at: Vec3, half: f32, station: bool) -> Entity {
    let body = if station {
        RigidBody::Static
    } else {
        RigidBody::Kinematic
    };
    let hull = app
        .world_mut()
        .spawn((body, Transform::from_translation(at), SpaceshipRootMarker))
        .id();
    if station {
        app.world_mut().entity_mut(hull).insert(StationMarker);
    }
    size_hull(app, hull, half);
    hull
}

/// The envelope `hull` publishes.
fn envelope_of(app: &App, hull: Entity) -> f32 {
    **app
        .world()
        .get::<HullEnvelopeRadius>(hull)
        .expect("a parked hull publishes its envelope")
}

/// Fly `ship` until its leg releases: the closest its skin came to `hull`'s
/// envelope, and whether the leg ever held a corner. Panics when the leg
/// does not release inside the budget.
fn fly_past_hull(app: &mut App, ship: Entity, arm: f32, hull: Entity) -> (f32, bool) {
    let mut min_daylight = f32::INFINITY;
    let mut detoured = false;
    for _ in 0..9600 {
        app.update();
        let gap = com_of(app, ship).distance(com_of(app, hull)) - envelope_of(app, hull) - arm;
        min_daylight = min_daylight.min(gap);
        match app.world().get::<Autopilot>(ship) {
            Some(autopilot) => detoured |= autopilot.detour.is_some(),
            None => return (min_daylight, detoured),
        }
    }
    panic!("the {arm}u hull must release at its mark (closest daylight {min_daylight:.1}u)");
}

/// A station on the leg is rounded like a rock, with the same margin off its
/// envelope, on both reference hulls.
#[test]
fn a_station_on_the_leg_is_flown_around_with_its_whole_hull() {
    for arm in ARMS {
        let mut app = flight_app();
        let station = parked_hull(&mut app, ROCK, 23.0, true);
        let ship = engaged_ship(&mut app, arm);
        let margin = app.world().resource::<FlightSettings>().avoid_margin;

        let (min_daylight, detoured) = fly_past_hull(&mut app, ship, arm, station);
        assert!(detoured, "the {arm}u hull planned a corner for the station");
        assert!(
            min_daylight >= margin,
            "the {arm}u hull keeps the {margin}u margin off the station's envelope, got \
             {min_daylight:.1}u"
        );
    }
}

/// A ship parked on the leg is rounded with the same margin as a station:
/// a ship and a station are the same thing to the planner.
#[test]
fn a_parked_ship_on_the_leg_is_flown_around() {
    let arm = ARMS[0];
    let mut app = flight_app();
    let parked = parked_hull(&mut app, Vec3::new(0.0, 0.0, -150.0), 4.0, false);
    let ship = engaged_ship(&mut app, arm);
    let margin = app.world().resource::<FlightSettings>().avoid_margin;

    let (min_daylight, detoured) = fly_past_hull(&mut app, ship, arm, parked);
    assert!(detoured, "the leg planned a corner for the parked ship");
    assert!(
        min_daylight >= margin,
        "the hull keeps the {margin}u margin off the parked ship, got {min_daylight:.1}u"
    );
    let gap = com_of(&app, ship).distance(MARK) - arm;
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    assert!(
        gap <= standoff + 6.0,
        "the leg still parks at its mark: gap {gap:.1}u"
    );
}

/// The hull a GOTO flies to is never an obstacle, even dead on the leg: the
/// leg flies straight at it and parks off it.
#[test]
fn the_target_of_a_goto_is_never_detoured() {
    let arm = ARMS[0];
    let mut app = flight_app();
    let target = parked_hull(&mut app, Vec3::new(0.0, 0.0, -150.0), 4.0, false);
    let ship = engaged_ship(&mut app, arm);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    let (min_daylight, detoured) = fly_past_hull(&mut app, ship, arm, target);
    assert!(!detoured, "no corner round the GOTO's own target");
    assert!(
        min_daylight > 0.0,
        "the leg parks off its target, not in it: {min_daylight:.1}u"
    );
}

/// A leader's own escort is never in its way: an escort parked dead on the
/// leader's leg gets no corner, where the same hull with no follow order
/// does ([`a_parked_ship_on_the_leg_is_flown_around`]).
#[test]
fn a_leader_ignores_its_own_escorts() {
    let arm = ARMS[0];
    let mut app = flight_app();
    let escort = parked_hull(&mut app, Vec3::new(0.0, 0.0, -150.0), 4.0, false);
    let ship = engaged_ship(&mut app, arm);
    app.world_mut().entity_mut(escort).insert(AIFollow {
        leader: ship,
        side: Vec3::X,
    });
    for tick in 0..9600 {
        app.update();
        match app.world().get::<Autopilot>(ship) {
            Some(autopilot) => assert_eq!(
                autopilot.detour, None,
                "no corner round the leader's own escort on tick {tick}"
            ),
            None => return,
        }
    }
    panic!("the leader's leg must release at its mark");
}

/// The prediction reads the same hulls as the live leg, so the drawn path
/// bends round a station instead of running through it.
#[test]
fn a_prediction_of_a_leg_past_a_station_bends_round_it() {
    let mut app = flight_app();
    let fixed_step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(fixed_step));
    app.add_systems(
        FixedPostUpdate,
        predict_flight_path.after(PhysicsSystems::Writeback),
    );
    let station = parked_hull(&mut app, ROCK, 23.0, true);
    let arm = ARMS[0];
    let ship = engaged_ship(&mut app, arm);
    app.world_mut()
        .entity_mut(ship)
        .insert(PlayerSpaceshipMarker);
    let margin = app.world().resource::<FlightSettings>().avoid_margin;
    let envelope = envelope_of(&app, station);

    let mut prediction = None;
    for _ in 0..400 {
        app.update();
        if let Some(published) = app.world().get::<FlightPrediction>(ship) {
            prediction = Some(published.clone());
            break;
        }
    }
    let prediction = prediction.expect("a GotoPos on the player ship publishes a prediction");
    let closest = prediction
        .points
        .iter()
        .map(|point| point.distance(ROCK) - envelope - arm)
        .fold(f32::INFINITY, f32::min);
    assert!(
        closest >= margin,
        "the predicted path keeps the margin off the station, closest {closest:.1}u"
    );
    let bend = prediction
        .points
        .iter()
        .map(|point| Vec2::new(point.x, point.y).length())
        .fold(0.0f32, f32::max);
    assert!(
        bend > envelope,
        "the predicted path leaves the straight line to round the station, bend {bend:.1}u"
    );
}

/// A hull of `arm` at rest at `at`, engaged on a GotoPos at `mark`.
fn engaged_ship_at(app: &mut App, arm: f32, at: Vec3, mark: Vec3) -> Entity {
    let (ship, _, _) = spawn_ship(app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Transform::from_translation(at));
    size_hull(app, ship, arm);
    settle(app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::GotoPos {
            position: mark,
        }));
    ship
}

/// Two hulls flying head-on down one line each round the other on its own
/// right, so they part instead of swerving into each other: the first flies
/// -Z and passes on +X, the second flies +Z and passes on -X. Neither touches
/// the other's envelope, and both park at their marks.
#[test]
fn two_head_on_movers_pass_each_other_on_their_own_right() {
    let arm = ARMS[0];
    let mut app = flight_app();
    let first = engaged_ship_at(
        &mut app,
        arm,
        Vec3::new(0.0, 0.0, 150.0),
        Vec3::new(0.0, 0.0, -250.0),
    );
    let second = engaged_ship_at(
        &mut app,
        arm,
        Vec3::new(0.0, 0.0, -150.0),
        Vec3::new(0.0, 0.0, 250.0),
    );
    let envelope = envelope_of(&app, second);

    let mut min_daylight = f32::INFINITY;
    let mut at_closest = (Vec3::ZERO, Vec3::ZERO);
    let mut ticks = 0;
    while (app.world().get::<Autopilot>(first).is_some()
        || app.world().get::<Autopilot>(second).is_some())
        && ticks < 19_200
    {
        app.update();
        ticks += 1;
        let (a, b) = (com_of(&app, first), com_of(&app, second));
        let daylight = a.distance(b) - envelope - arm;
        if daylight < min_daylight {
            min_daylight = daylight;
            at_closest = (a, b);
        }
    }
    assert!(
        app.world().get::<Autopilot>(first).is_none()
            && app.world().get::<Autopilot>(second).is_none(),
        "both legs release at their marks within {ticks} ticks"
    );
    let (a, b) = at_closest;
    println!("head-on: closest daylight {min_daylight:.1}u, first at {a}, second at {b}");
    assert!(
        a.x > 0.0 && b.x < 0.0,
        "at the closest pass the first stands on its right (+X) and the second on its \
         right (-X): first {a}, second {b}"
    );
    assert!(
        min_daylight > 0.0,
        "neither hull touches the other's envelope, closest daylight {min_daylight:.1}u"
    );
}

/// A ship that crosses the leg is rounded where the two will pass, not where
/// it stands when the leg is planned. Each start is timed to bring the
/// crossing ship onto the leg together with the mover: rounded only where it
/// stood, the first passed 17 m off and the second ran through its envelope.
#[test]
fn a_ship_crossing_the_leg_is_given_the_whole_margin() {
    let arm = ARMS[0];
    for (speed, secs_to_leg) in [(MetersPerSecond(70.0), 6.5), (MetersPerSecond(120.0), 4.5)] {
        let mut app = flight_app();
        let ship = engaged_ship(&mut app, arm);
        let course = Vec3::X * speed.to_engine();
        let crossing = parked_hull(
            &mut app,
            Vec3::NEG_Z * 150.0 - course * secs_to_leg,
            4.0,
            false,
        );
        app.world_mut()
            .entity_mut(crossing)
            .insert(LinearVelocity(course));
        // The first step gives the new hull its envelope.
        app.update();
        let margin = app.world().resource::<FlightSettings>().avoid_margin;

        let (min_daylight, detoured) = fly_past_hull(&mut app, ship, arm, crossing);
        assert!(detoured, "the leg planned a corner for the crossing ship");
        assert!(
            min_daylight >= margin,
            "the hull keeps the {margin}u margin off a ship crossing at {speed:?}, got \
             {min_daylight:.1}u"
        );
    }
}
