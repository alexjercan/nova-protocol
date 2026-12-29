//! The GOTO and GotoPos verbs: the arrival curve, the surface-relative
//! standoff, the ORBIT handoff at a well body, and a quiet arrival.

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};
use nova_gameplay::{prelude::*, test_support::settle};

use super::support::*;
use crate::prelude::*;

#[test]
fn goto_arrives_at_standoff_and_disengages() {
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(PlayerSpaceshipMarker);
    let target = app
        .world_mut()
        .spawn((
            Transform::from_xyz(0.0, 0.0, -300.0),
            GlobalTransform::from(Transform::from_xyz(0.0, 0.0, -300.0)),
        ))
        .id();
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    // Run until the autopilot releases the ship (the slewed command
    // makes the terminal creep slower), then assert AT that moment -
    // the accepted below-deadband crumb may slowly drift the parked
    // ship afterwards, which is the twitch-fix tradeoff, not a missed
    // arrival.
    let mut released_at = None;
    for tick in 0..4800 {
        app.update();
        if app.world().get::<Autopilot>(ship).is_none() {
            released_at = Some(tick);
            break;
        }
    }
    assert!(
        released_at.is_some(),
        "GOTO must complete and disengage within the budget"
    );

    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    let pos = app.world().get::<Position>(ship).unwrap().0;
    let distance = (Vec3::new(0.0, 0.0, -300.0) - pos).length();
    let speed = velocity_of(&app, ship).length();
    assert!(
        distance <= standoff + 6.0 && distance >= standoff - 45.0,
        "should arrive near the {standoff}u standoff, got {distance}"
    );
    assert!(speed < 0.5, "should arrive at rest, got {speed}");
    assert_eq!(
        app.world().get::<PlayerAutopilotCompleted>(ship),
        Some(&PlayerAutopilotCompleted {
            action: AutopilotAction::Goto { target },
        }),
        "a successful player GOTO reports its physical completion"
    );
}

#[test]
fn goto_reaches_a_beacon_without_leaving_clearance() {
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(PlayerSpaceshipMarker);
    let hull_radius = 4.0;
    size_hull(&mut app, ship, hull_radius);
    let goal = Vec3::new(0.0, 0.0, -300.0);
    let target = app
        .world_mut()
        .spawn((
            Transform::from_translation(goal),
            RigidBody::Static,
            BeaconMarker,
            BodyRadius(12.0),
        ))
        .id();
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));
    app.update();
    let plan = app.world().get::<ManeuverTelemetry>(ship).unwrap();
    assert!(
        (plan.park_point.distance(goal) - hull_radius).abs() < 1e-3,
        "the park point should leave only the mover radius: {plan:?}"
    );

    for _ in 0..4800 {
        app.update();
        if app.world().get::<Autopilot>(ship).is_none() {
            break;
        }
    }
    assert_eq!(
        app.world().get::<PlayerAutopilotCompleted>(ship),
        Some(&PlayerAutopilotCompleted {
            action: AutopilotAction::Goto { target },
        }),
    );
    let position = app.world().get::<Position>(ship).unwrap().0;
    let distance = position.distance(goal);
    assert!(
        distance <= hull_radius + 0.1,
        "parked {distance} u from the beacon"
    );
    let speed = velocity_of(&app, ship).length();
    assert!(speed < 0.5, "should arrive at rest, got {speed}");
}

#[test]
fn goto_passes_an_off_axis_well_and_arrives_at_rest_with_slow_or_fast_turns() {
    // The target is not the well. Every run uses the same gravity-enabled
    // rig advanced one fixed physics tick per update (FixedUpdate runs at
    // 1/64s, the shared rig's default is 1/60s); only the off-axis well and
    // the turn authority differ between runs.
    let goal = Vec3::new(0.0, 0.0, -600.0);
    let well_center = Vec3::new(95.0, 0.0, -300.0);
    let gravity = GravitySettings::default();
    let well_data = nova_gameplay::gravity::GravityWell::from_mass(8000.0, 40.0, &gravity);
    for (with_well, low_turn_authority) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let mut app = orbit_app();
        let fixed_step = app.world().resource::<Time<Fixed>>().timestep();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(fixed_step));
        if with_well {
            app.world_mut().spawn((
                RigidBody::Static,
                Transform::from_translation(well_center),
                well_data.clone(),
            ));
        }
        let (ship, _, controller) = spawn_ship(&mut app);
        if low_turn_authority {
            // The generic rig uses 100 rad/s^2, at its turn-rate ceiling;
            // this run uses the shipped-scale authority instead (see
            // flight/tests/manual.rs), to prove arrival survives it too.
            app.world_mut()
                .get_mut::<PDController>(controller)
                .unwrap()
                .max_angular_acceleration = 0.5;
        }
        app.world_mut()
            .entity_mut(ship)
            .insert(PlayerSpaceshipMarker);
        let target = app
            .world_mut()
            .spawn((
                Transform::from_translation(goal),
                GlobalTransform::from(Transform::from_translation(goal)),
            ))
            .id();
        settle(&mut app);
        assert!(app.world().get::<GravityAffected>(ship).is_some());
        app.world_mut()
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::Goto { target }));

        let mut released = false;
        let mut entered_well = false;
        let mut min_well_distance = f32::MAX;
        for _ in 0..6000 {
            app.update();
            // Physics pose, not the transform that can lag behind Avian.
            let position = app.world().get::<Position>(ship).unwrap().0;
            min_well_distance = min_well_distance.min(position.distance(well_center));
            entered_well |= app.world().get::<DominantWell>(ship).is_some();
            if app.world().get::<Autopilot>(ship).is_none() {
                released = true;
                break;
            }
        }

        let case = format!("well={with_well} low_turn={low_turn_authority}");
        assert_eq!(
            entered_well, with_well,
            "{case}: the ship must enter only the present well's SOI"
        );
        assert!(
            released,
            "{case}: GOTO must complete and disengage in budget"
        );
        assert_eq!(
            app.world().get::<PlayerAutopilotCompleted>(ship),
            Some(&PlayerAutopilotCompleted {
                action: AutopilotAction::Goto { target },
            }),
            "{case}: a successful GOTO reports its physical completion"
        );
        let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
        let distance = app.world().get::<Position>(ship).unwrap().0.distance(goal);
        let speed = velocity_of(&app, ship).length();
        assert!(
            distance <= standoff + 6.0 && distance >= standoff - 45.0,
            "{case}: arrival must be near the {standoff}u standoff, got {distance}"
        );
        assert!(speed < 0.5, "{case}: arrival must be at rest, got {speed}");
        if with_well {
            assert!(
                min_well_distance > well_data.body_radius + gravity.surface_margin,
                "{case}: the off-axis flight must clear the well body, got {min_well_distance}u"
            );
        }
    }
}

#[test]
fn goto_pos_arrives_at_standoff_and_disengages() {
    // The position-goal twin of the entity GOTO (the AI patrol leg):
    // same arrival rule, no entity to track.
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    settle(&mut app);
    let destination = Vec3::new(0.0, 0.0, -300.0);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::GotoPos {
            position: destination,
        }));

    let mut released = false;
    for _ in 0..4800 {
        app.update();
        if app.world().get::<Autopilot>(ship).is_none() {
            released = true;
            break;
        }
    }
    assert!(released, "GotoPos must complete and disengage in budget");

    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    let pos = app.world().get::<Position>(ship).unwrap().0;
    let distance = (destination - pos).length();
    let speed = velocity_of(&app, ship).length();
    assert!(
        distance <= standoff + 6.0 && distance >= standoff - 45.0,
        "should arrive near the {standoff}u standoff, got {distance}"
    );
    assert!(speed < 0.5, "should arrive at rest, got {speed}");
}

#[test]
fn goto_into_a_well_stops_at_the_standoff_instead_of_crashing() {
    // The playtest crash: GOTO a well body from outside the SOI at speed. A
    // gravity-blind plan flips on the vacuum curve, the well keeps feeding
    // speed through the descent, and the ship punches through the standoff into
    // the surface. The gravity-aware plan must keep the hull outside the body
    // the whole way and still park at the standoff.
    let mut app = orbit_app();
    let gravity = GravitySettings::default();
    // The strongest well the guardrail allows on a 40u body: mu = 8000
    // (5 u/s^2 at the surface), SOI 179u.
    let well = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::default(),
            nova_gameplay::gravity::GravityWell::from_mass(8000.0, 40.0, &gravity),
        ))
        .id();
    let (ship, _, _) = spawn_ship(&mut app);
    disable_rcs(&mut app, ship);
    app.world_mut()
        .entity_mut(ship)
        .insert(Transform::from_xyz(0.0, 0.0, 500.0));
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(LinearVelocity(Vec3::new(0.0, 0.0, -25.0)));
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target: well }));

    let body_radius = 40.0;
    let mut min_distance = f32::MAX;
    let mut parked = false;
    for _ in 0..6000 {
        app.update();
        let distance = app.world().get::<Position>(ship).unwrap().0.length();
        min_distance = min_distance.min(distance);
        match app.world().get::<Autopilot>(ship) {
            // A GOTO at a well body hands off to ORBIT instead of releasing.
            Some(autopilot) if matches!(autopilot.action, AutopilotAction::Orbit { .. }) => {
                parked = true;
                break;
            }
            Some(_) => {}
            None => panic!("a GOTO at a well body must park, not release"),
        }
    }
    assert!(parked, "GOTO must arrive and hand off to ORBIT in budget");
    // The done gate structurally guarantees the handoff residual is bounded by
    // the settle band (sub-band crumbs are accepted rather than hunted); assert
    // that contract to keep the old arrival-curve check.
    let handoff_speed = velocity_of(&app, ship).length();
    let settle_band = app.world().resource::<FlightSettings>().settle_deadband;
    assert!(
        handoff_speed < settle_band + 0.05,
        "the handoff happens within the settle band ({settle_band}), got {handoff_speed}"
    );
    assert!(
        min_distance > body_radius + gravity.surface_margin,
        "the hull must never dip below the surface, got {min_distance}"
    );
    // The handoff happens at the surface-relative park point: standoff +
    // body_radius from the center, with the flat-space tests' terminal-creep
    // lower bound.
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    let park = standoff + body_radius;
    let distance = app.world().get::<Position>(ship).unwrap().0.length();
    assert!(
        distance <= park + 6.0 && distance >= park - 45.0,
        "should hand off near {park}u from the center ({standoff}u above the \
         surface), got {distance}"
    );

    // ORBIT never completes: the computer station-keeps. Run on and
    // require the ship to stay engaged and above the surface while
    // the insertion pulls it onto the ring.
    for _ in 0..1200 {
        app.update();
        let distance = app.world().get::<Position>(ship).unwrap().0.length();
        assert!(
            distance > body_radius + gravity.surface_margin,
            "the parked orbit must keep the hull above the surface, got {distance}"
        );
    }
    let autopilot = app
        .world()
        .get::<Autopilot>(ship)
        .expect("ORBIT station-keeps; it never completes");
    let AutopilotAction::Orbit {
        plan: Some(plan), ..
    } = autopilot.action
    else {
        panic!("the parked autopilot flies a planned orbit");
    };
    // The insertion actually holds: after the settle window the ship
    // is on (or tight around) the planned ring, not slowly decaying
    // past it.
    let radius = app.world().get::<Position>(ship).unwrap().0.length();
    assert!(
        (radius - plan.radius).abs() < 15.0,
        "the ship should ride the {}u ring, got {radius}",
        plan.radius
    );
}

#[test]
fn goto_standoff_is_surface_relative_for_sized_targets() {
    // A big rock WITHOUT a well: the authored BodyRadius alone must
    // push the park point out, and the published telemetry distance
    // must read to the surface, not the center (the chip should never
    // say "50" while hovering over a mountain).
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let center = Vec3::new(0.0, 0.0, -300.0);
    let target = app
        .world_mut()
        .spawn((
            Transform::from_translation(center),
            GlobalTransform::from(Transform::from_translation(center)),
            BodyRadius(30.0),
        ))
        .id();
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    // Mid-leg the telemetry distance is surface-relative: center
    // distance minus the radius.
    app.update();
    let telemetry = app
        .world()
        .get::<ManeuverTelemetry>(ship)
        .expect("engaged GOTO publishes telemetry");
    let center_distance = (center - app.world().get::<Position>(ship).unwrap().0).length();
    assert!(
        (telemetry.distance - (center_distance - 30.0)).abs() < 1.0,
        "telemetry reads to the surface: got {} for center distance {center_distance}",
        telemetry.distance
    );
    // The published park point budgets the radius too: standoff plus
    // radius from the center, on the closing line (the ribbon terminates
    // here).
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    assert!(
        (telemetry.park_point.distance(center) - (standoff + 30.0)).abs() < 1e-2,
        "the park point sits standoff + radius from the center, got {}",
        telemetry.park_point.distance(center)
    );

    let mut released = false;
    // Once inside the park envelope the park point degenerates to the
    // ship itself: the computer stops where it is, it never plans a
    // leg back out to the boundary - and the ribbon must not draw one.
    let mut inside_sample: Option<(Vec3, Vec3)> = None;
    for _ in 0..4800 {
        app.update();
        if let Some(numbers) = app.world().get::<ManeuverTelemetry>(ship) {
            if inside_sample.is_none() && numbers.distance <= standoff {
                inside_sample = Some((
                    numbers.park_point,
                    app.world().get::<Position>(ship).unwrap().0,
                ));
            }
        }
        if app.world().get::<Autopilot>(ship).is_none() {
            released = true;
            break;
        }
    }
    assert!(released, "GOTO must complete and disengage in budget");
    let (inside_park, inside_position) =
        inside_sample.expect("the leg passes through the park envelope before release");
    assert!(
        inside_park.distance(inside_position) < 2.0,
        "inside the envelope the park point pins to the ship, got {}u away",
        inside_park.distance(inside_position)
    );

    let park = standoff + 30.0;
    let distance = (center - app.world().get::<Position>(ship).unwrap().0).length();
    let speed = velocity_of(&app, ship).length();
    assert!(
        distance <= park + 6.0 && distance >= park - 45.0,
        "should park near {park}u from the center, got {distance}"
    );
    assert!(speed < 0.5, "should arrive at rest, got {speed}");
}

#[test]
fn handoff_ring_clears_the_geometric_radius() {
    // A well whose real collider (BodyRadius 70) reaches far past its
    // nominal physics radius (40): the parking handoff must ring at
    // the GEOMETRIC park radius (70 + 0 + 50 = 120 - target radius,
    // this point-mass rig hull, margin), not clamp the crept position
    // against a band floored on the nominal sphere - that ring could
    // sit inside the actual rock.
    let mut app = orbit_app();
    let gravity = GravitySettings::default();
    let well = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Transform::default(),
            nova_gameplay::gravity::GravityWell::from_mass(8000.0, 40.0, &gravity),
            BodyRadius(70.0),
        ))
        .id();
    let (ship, _, _) = spawn_ship(&mut app);
    // At rest inside the park envelope: surface distance 115 - 70 =
    // 45 <= the 50u standoff, so the leg is immediately done and the
    // handoff fires.
    app.world_mut()
        .entity_mut(ship)
        .insert(Transform::from_xyz(0.0, 0.0, 115.0));
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target: well }));

    let mut plan_radius = None;
    for _ in 0..600 {
        app.update();
        match app.world().get::<Autopilot>(ship) {
            Some(autopilot) => {
                if let AutopilotAction::Orbit {
                    plan: Some(plan), ..
                } = autopilot.action
                {
                    plan_radius = Some(plan.radius);
                    break;
                }
            }
            None => panic!("a GOTO at a well body must park, not release"),
        }
    }
    let radius = plan_radius.expect("handoff in budget");
    assert!(
        (radius - 120.0).abs() < 2.0,
        "ring at the geometric park radius, got {radius}"
    );
}

#[test]
fn goto_radius_resolution_prefers_the_larger_source() {
    // A target carrying BOTH an authored BodyRadius and a well whose
    // body_radius disagrees: the arrival must budget the larger of
    // the two (conservative if they ever drift apart).
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let center = Vec3::new(0.0, 0.0, -300.0);
    let gravity = GravitySettings::default();
    let target = app
        .world_mut()
        .spawn((
            Transform::from_translation(center),
            GlobalTransform::from(Transform::from_translation(center)),
            Position(center),
            BodyRadius(20.0),
            nova_gameplay::gravity::GravityWell::from_mass(4800.0, 40.0, &gravity),
        ))
        .id();
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    app.update();
    let telemetry = app
        .world()
        .get::<ManeuverTelemetry>(ship)
        .expect("engaged GOTO publishes telemetry");
    let center_distance = (center - app.world().get::<Position>(ship).unwrap().0).length();
    assert!(
        (telemetry.distance - (center_distance - 40.0)).abs() < 1.0,
        "the larger well radius wins over BodyRadius(20): got {} for center distance \
         {center_distance}",
        telemetry.distance
    );
}

#[test]
fn a_goto_at_a_rock_anchors_on_the_origin_its_radius_was_measured_from() {
    // A carved field rock. `BodyRadius` is the mesh's outermost vertex from
    // the object ORIGIN, so the goal the arrival subtracts it from has to be
    // that origin too. The convex hull's centre of mass is nowhere near it -
    // put the offset ALONG the closing line, where anchoring on the centre of
    // mass would move the park point by the whole 40 u (400 m).
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let origin = Vec3::new(0.0, 0.0, -300.0);
    let com = Vec3::new(0.0, 0.0, 40.0);
    let target = app
        .world_mut()
        .spawn((
            Transform::from_translation(origin),
            GlobalTransform::from(Transform::from_translation(origin)),
            Position(origin),
            Rotation::default(),
            ComputedCenterOfMass(com),
            BodyRadius(30.0),
        ))
        .id();
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    app.update();
    let goal = app
        .world()
        .get::<ManeuverTelemetry>(ship)
        .expect("engaged GOTO publishes telemetry")
        .goal;
    assert!(
        goal.distance(origin) < 1e-3,
        "the goal sits on the origin BodyRadius was measured from, got {goal}"
    );

    // And the rock tumbles. A goal anchored on the centre of mass would swing
    // the whole 80 u across half a turn; this one must not move at all.
    app.world_mut()
        .entity_mut(target)
        .insert(Rotation(Quat::from_rotation_y(std::f32::consts::PI)));
    app.update();
    let spun = app
        .world()
        .get::<ManeuverTelemetry>(ship)
        .expect("engaged GOTO publishes telemetry")
        .goal;
    assert!(
        spun.distance(goal) < 1e-3,
        "spinning the rock must not sweep the goal, {goal} -> {spun}"
    );
}

#[test]
fn goto_disengages_when_the_target_is_gone() {
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let target = app
        .world_mut()
        .spawn((
            Transform::from_xyz(0.0, 0.0, -300.0),
            GlobalTransform::from(Transform::from_xyz(0.0, 0.0, -300.0)),
        ))
        .id();
    settle(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));
    run(&mut app, 5);

    app.world_mut().entity_mut(target).despawn();
    run(&mut app, 2);

    assert!(
        app.world().get::<Autopilot>(ship).is_none(),
        "a vanished destination disengages the autopilot"
    );
}

/// A GOTO leg must ARRIVE quietly. The feel-filtering work traced the playtest
/// "wobbles on GOTO" to a terminal attitude hunt: the endgame of a translation
/// leg lives in sub-u/s velocity errors, and
/// with the tight crumb band (attitude_deadband 0.4) plus its 8x
/// urgency denominator the computer chased them with visible attitude
/// swings (~0.6 rad/s) for seconds at every arrival - while STOP,
/// whose error passes the band exactly once nose-on, settled
/// perfectly. With the settle band (and the urgency denominator it
/// carries) scoped to rest legs, the terminal phase stays under
/// 0.15 rad/s and the hull releases essentially still. A/B: the
/// pre-fix config fails this at ~0.6 rad/s terminal spin.
///
/// Wiring history: the arrival dynamics are wiring-SENSITIVE. Under the older
/// Update-schedule command copy, the doorstep brake's spool-tail overshoot
/// happened to land under the settle band (accidental dither); the same-tick
/// handoff phase-locked it into a boundary-bounce limit cycle until the
/// spool-tail cutoff in autopilot_system removed the overshoot at its source.
/// This rig runs the harness wiring (same-tick copy), which matches production
/// now that the shipped copy runs in FixedUpdate - so a hunt reappearing under
/// EITHER the cutoff regressing or the wiring changing fails here.
#[test]
fn goto_arrival_settles_without_hunting() {
    let mut app = flight_app();
    let (ship, _controller) = diag_ship(&mut app);
    let goal = Vec3::new(300.0, 0.0, -600.0);
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::GotoPos {
            position: goal,
        }));
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;

    let mut max_spin_overall = 0.0f32;
    let mut max_spin_terminal = 0.0f32;
    let mut min_remaining = f32::MAX;
    let mut done = false;
    for _ in 0..4000 {
        app.update();
        let spin = app.world().get::<AngularVelocity>(ship).unwrap().length();
        let remaining = (goal - position_of(&app, ship)).length() - standoff;
        max_spin_overall = max_spin_overall.max(spin);
        min_remaining = min_remaining.min(remaining);
        if remaining < 15.0 {
            max_spin_terminal = max_spin_terminal.max(spin);
        }
        if app.world().get::<Autopilot>(ship).is_none() {
            done = true;
            break;
        }
    }

    // Delivery guards: the maneuver must actually have flown - a leg
    // that never engages, never flips, or never reaches the envelope
    // would pass the quiet-arrival bounds vacuously.
    assert!(done, "the GotoPos leg must complete and release in budget");
    assert!(
        min_remaining < 1.0,
        "the ship must actually reach the park envelope, got to {min_remaining}"
    );
    assert!(
        max_spin_overall > 0.5,
        "a real flip-and-burn must have happened (max spin {max_spin_overall})"
    );

    let release_spin = app.world().get::<AngularVelocity>(ship).unwrap().length();
    assert!(
        max_spin_terminal < 0.15,
        "the arrival must not hunt: terminal max spin {max_spin_terminal} rad/s"
    );
    assert!(
        release_spin < 0.1,
        "the hull must release still, not mid-swing: {release_spin} rad/s"
    );
}

/// The training range's own well, so the numbers a cadet flies are the numbers
/// under test: a 600 m rock, at the two ends of the pull a planetoid is
/// authored with.
fn spawn_range_planetoid(app: &mut App, mu: f32) -> Entity {
    app.world_mut()
        .spawn((
            RigidBody::Static,
            Transform::default(),
            nova_gameplay::gravity::GravityWell::from_mass(mu, 60.0, &GravitySettings::default()),
        ))
        .id()
}

/// A cadet's trainer at a range planetoid: the shipped five-section geometry,
/// player-marked (so the leg reports its completion) and carrying the RCS
/// intent production ships carry.
fn spawn_trainer(app: &mut App) -> Entity {
    let (ship, _controller) = diag_ship(app);
    app.world_mut()
        .entity_mut(ship)
        .insert((PlayerSpaceshipMarker, RcsIntent::default()));
    ship
}

/// Fly a GOTO at `well` from outside the standoff, and report how long the leg
/// ran PAST the moment it first reached the park envelope. `None` when it never
/// terminated at all.
fn ticks_held_after_arriving(
    app: &mut App,
    ship: Entity,
    well: Entity,
    budget: usize,
) -> Option<usize> {
    // The rig has already finalized its mass, so avian owns the pose: place the
    // ship through `Position`, not the Transform it no longer reads.
    let start = Vec3::new(0.0, 0.0, 300.0);
    app.world_mut()
        .entity_mut(ship)
        .insert((Transform::from_translation(start), Position(start)));
    settle(app);
    assert!(
        (app.world().get::<Position>(ship).unwrap().0 - start).length() < 1.0,
        "the leg has to start outside the well's standoff to be a leg at all"
    );
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target: well }));
    let park = 60.0 + app.world().resource::<FlightSettings>().arrival_standoff;
    let mut arrived_at = None;
    for tick in 0..budget {
        app.update();
        if arrived_at.is_none() && app.world().get::<Position>(ship).unwrap().0.length() <= park {
            arrived_at = Some(tick);
        }
        let ended = match app.world().get::<Autopilot>(ship) {
            None => true,
            Some(autopilot) => matches!(autopilot.action, AutopilotAction::Orbit { .. }),
        };
        if ended {
            return Some(tick - arrived_at.unwrap_or(tick));
        }
    }
    None
}

/// The park into ORBIT used to SWALLOW the arrival: the computer replaced the
/// GOTO with an orbit and reported nothing, so `OnGotoComplete` never fired and
/// every scenario beat hanging off the arrival stalled with the ship visibly
/// parked - Basic Training's ORBIT lesson, which is granted by that beat.
/// Arriving IS the leg's terminal condition, whatever the computer does next.
#[test]
fn a_goto_that_parks_into_orbit_still_reports_its_arrival() {
    for mu in [10_000.0, 40_000.0] {
        let mut app = orbit_app();
        let well = spawn_range_planetoid(&mut app, mu);
        let ship = spawn_trainer(&mut app);

        let held = ticks_held_after_arriving(&mut app, ship, well, 6000);
        assert!(
            held.is_some_and(|ticks| ticks < 320),
            "a GOTO at a mu={mu} planetoid must end when it arrives, held {held:?} ticks"
        );
        assert!(
            matches!(
                app.world().get::<Autopilot>(ship).map(|ap| ap.action),
                Some(AutopilotAction::Orbit { .. })
            ),
            "a GOTO at a well body parks into ORBIT when the verb is granted"
        );
        assert_eq!(
            app.world().get::<PlayerAutopilotCompleted>(ship),
            Some(&PlayerAutopilotCompleted {
                action: AutopilotAction::Goto { target: well },
            }),
            "the arrival is reported even when the computer parks into ORBIT"
        );
    }
}

/// ORBIT is a CAPABILITY, and the park is ORBIT: a ship without it (Basic
/// Training, until the lesson that hands it over) must get its ship back at the
/// standoff instead of the computer quietly flying a maneuver the cadet has not
/// been given - which is also what left the cadet parked in an orbit the card
/// was still waiting to teach.
#[test]
fn goto_at_a_well_hands_the_ship_back_when_orbit_is_off() {
    let mut app = orbit_app();
    let well = spawn_range_planetoid(&mut app, 10_000.0);
    let ship = spawn_trainer(&mut app);
    disable_capabilities(&mut app, ship, |capabilities| {
        capabilities.orbit_enabled = false
    });

    let held = ticks_held_after_arriving(&mut app, ship, well, 6000);
    assert!(
        held.is_some_and(|ticks| ticks < 320),
        "the leg must still end when it arrives, held {held:?} ticks"
    );
    assert!(
        app.world().get::<Autopilot>(ship).is_none(),
        "a ship that cannot ORBIT is released instead of parked"
    );
    assert_eq!(
        app.world().get::<PlayerAutopilotCompleted>(ship),
        Some(&PlayerAutopilotCompleted {
            action: AutopilotAction::Goto { target: well },
        }),
        "the arrival is reported, so the ORBIT lesson gated on it can arm"
    );
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    let distance = app.world().get::<Position>(ship).unwrap().0.length();
    assert!(
        distance > 60.0 + GravitySettings::default().surface_margin,
        "the ship is handed back above the surface, got {distance}"
    );
    assert!(
        distance <= 60.0 + standoff + 10.0,
        "the ship is handed back at the standoff, got {distance}"
    );
}

/// The gap between `stop_speed_epsilon` (0.2 u/s) and the flip estimate's own
/// floor (0.5 u/s). A leg engaged while closing in that band publishes no flip
/// point because the estimate is meaningless there, not because the brake has
/// begun. Reading the absence as a brake pointed the hull retrograde; the
/// drive then fell outside the prograde authority cone, went cold, and the
/// ship stayed in the band that caused it - forever.
#[test]
fn a_goto_engaged_below_the_estimate_floor_burns_toward_the_goal() {
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let goal = Vec3::new(0.0, 0.0, -400.0);
    let target = app
        .world_mut()
        .spawn((
            Transform::from_translation(goal),
            GlobalTransform::from(Transform::from_translation(goal)),
        ))
        .id();
    settle(&mut app);

    // Drifting at 0.3 u/s straight at the goal: inside the band, and far
    // enough out that the real flip point is still a long way ahead.
    app.world_mut()
        .entity_mut(ship)
        .insert(LinearVelocity(Vec3::new(0.0, 0.0, -0.3)));
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    // The first published plan is the one the bug read wrong.
    run(&mut app, 4);
    let telemetry = *app
        .world()
        .get::<ManeuverTelemetry>(ship)
        .expect("an engaged leg publishes telemetry");
    assert!(
        !telemetry.braking,
        "a leg drifting at 0.3 u/s, 400u out, has not begun braking"
    );

    // Fly the approach and hold the hull to account for as long as the leg
    // says it is not braking. That is the contract the bug broke: a leg that
    // is not braking points at its goal and burns.
    let mut fastest: f32 = 0.0;
    let mut braked = false;
    for tick in 0..2000 {
        app.update();
        let Some(numbers) = app.world().get::<ManeuverTelemetry>(ship).copied() else {
            break;
        };
        if numbers.braking {
            braked = true;
            break;
        }
        fastest = fastest.max(-velocity_of(&app, ship).z);
        let facing = forward_of(&app, ship);
        assert!(
            facing.z < 0.0,
            "tick {tick}: not braking, so the hull must hold the goal; got {facing}"
        );
    }

    assert!(
        fastest > 0.5,
        "the leg must accelerate out of the estimate band, got {fastest} u/s"
    );
    assert!(
        braked,
        "the leg must still reach its flip point and brake normally"
    );
}

/// Avian publishes a root's `ComputedMass` a tick after its colliders land, so
/// a scenario that engages the computer on the frame the hull appears hands
/// the planner a massless ship. The arrival leg reads zero brake authority
/// there, publishes a zero desired velocity, and the release test - "the goal
/// wants rest here and the ship is at rest" - is satisfied by a leg that never
/// flew. `loop_goto_arrival` stalled on exactly this: GOTO engaged, one tick
/// later the computer reported the maneuver complete 8 km short.
#[test]
fn a_leg_engaged_before_the_hull_has_mass_is_not_already_complete() {
    let mut app = flight_app();
    let (ship, _, _) = spawn_ship(&mut app);
    let target = app
        .world_mut()
        .spawn((
            Transform::from_xyz(0.0, 0.0, -300.0),
            GlobalTransform::from(Transform::from_xyz(0.0, 0.0, -300.0)),
        ))
        .id();
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    app.update();

    assert!(
        app.world().get::<Autopilot>(ship).is_some(),
        "a leg 300u short of its goal must not release on the frame the hull \
         has no mass yet"
    );

    settle(&mut app);
    assert!(
        app.world().get::<Autopilot>(ship).is_some(),
        "and it must still be flying once the mass lands"
    );
}

#[test]
fn a_goto_at_a_target_orbiting_a_planet_arrives_within_the_standoff() {
    // The target coasts on a circular orbit 400 u from a planet's centre at
    // 12.2 u/s, falling toward it at 0.37 u/s^2. The ship starts outside the
    // planet's SOI at rest. Arriving means resting in the target's frame:
    // inside the standoff, with the target's velocity.
    let mut app = orbit_app();
    let fixed_step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(fixed_step));
    let mu = 60_000.0;
    spawn_planet(&mut app, 90.0, mu);
    let (ship, _, _) = spawn_ship(&mut app);
    app.world_mut().entity_mut(ship).insert((
        PlayerSpaceshipMarker,
        Transform::from_xyz(-300.0, 0.0, -450.0),
    ));
    let (target, _, _) = spawn_ship(&mut app);
    let orbit_radius = 400.0;
    app.world_mut()
        .entity_mut(target)
        .insert(Transform::from_xyz(0.0, 0.0, -orbit_radius));
    settle(&mut app);
    let orbit_speed = (mu / orbit_radius).sqrt();
    app.world_mut()
        .entity_mut(target)
        .insert(LinearVelocity(Vec3::X * orbit_speed));
    app.world_mut()
        .entity_mut(ship)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));

    let com_of = |app: &App, entity: Entity| {
        let rotation = app.world().get::<Rotation>(entity).unwrap();
        let com = app.world().get::<ComputedCenterOfMass>(entity).unwrap().0;
        position_of(app, entity) + rotation.mul_vec3(com)
    };
    let mut released_at = None;
    for tick in 1..=64 * 240 {
        app.update();
        if app.world().get::<Autopilot>(ship).is_none() {
            released_at = Some(tick);
            break;
        }
    }
    let gap = com_of(&app, ship).distance(com_of(&app, target))
        - app.world().get::<HullRadius>(ship).map_or(0.0, |r| **r)
        - app.world().get::<HullRadius>(target).map_or(0.0, |r| **r);
    let relative_speed = (velocity_of(&app, ship) - velocity_of(&app, target)).length();
    let target_radius = position_of(&app, target).length();
    println!(
        "released at {released_at:?}; gap {gap} u, relative speed {relative_speed} u/s, target \
         {target_radius} u from the planet"
    );
    let released_at = released_at.expect("the GOTO must arrive at the orbiting target");
    assert!(
        (orbit_radius - target_radius).abs() < 10.0,
        "the target must still be on its orbit"
    );
    assert!(
        released_at as f32 / 64.0 > 10.0,
        "the leg must have flown, not ended at engage"
    );
    let standoff = app.world().resource::<FlightSettings>().arrival_standoff;
    assert!(
        gap <= standoff + 1.0,
        "the ship must rest inside the {standoff} u standoff, gap {gap} u"
    );
    assert!(
        relative_speed < 0.5,
        "the ship must rest in the target's frame, relative speed {relative_speed} u/s"
    );
    assert_eq!(
        app.world().get::<PlayerAutopilotCompleted>(ship),
        Some(&PlayerAutopilotCompleted {
            action: AutopilotAction::Goto { target },
        }),
        "the arrival reports its completion"
    );
}
