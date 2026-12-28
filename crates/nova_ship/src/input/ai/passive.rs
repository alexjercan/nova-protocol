//! What an AI ship does with nothing hostile in range: fly its patrol legs,
//! hold an orbit, or station-keep. Drives the real autopilot rather than
//! steering directly; the autopilot itself routes each GOTO leg around any
//! sized body blocking it.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use crate::{
    flight::{LiveWells, WellTargetFault},
    prelude::*,
};

/// Arrival slack (world units, 250 m) on top of the autopilot's arrival
/// standoff for calling a patrol waypoint reached and turning onto the next leg. Turning early,
/// while the arrival curve is still braking, keeps the loop flowing instead
/// of stop-and-go at every corner.
const AI_WAYPOINT_SLACK: f32 = 25.0;

/// Per-ship override of [`AI_WAYPOINT_SLACK`]: how much slack this ship's
/// patrol adds on top of the autopilot's arrival standoff before calling a
/// waypoint reached. Small = the ship presses in close to each mark and the
/// loop reads deliberate (a nav drill hugging its beacons); the default 250 m
/// keeps combat patrols flowing. The autopilot still brakes toward rest one
/// resolved margin off this hull's own face, and the gate counts both and
/// measures from the same centre of mass the leg parks - so the slack has only
/// the arrival's own terminal drift left to cover. Author small, not zero.
/// Authored in meters via `AIControllerConfig::waypoint_slack`; this component
/// holds the world units the patrol compares against.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
pub struct AIWaypointSlack(pub f32);
/// Drift speed (u/s) above which a station-keeping ship burns to rest.
/// Holding position "loosely" means arresting drift, not chasing crumbs: kept
/// above the speed a completed STOP can hand back, so the helm rests between
/// corrections instead of re-engaging for ever. That bound is
/// `FlightSettings::settle_deadband` (0.75 u/s), not `stop_speed_epsilon`: a
/// STOP releases a residual it would have to turn the hull for. The margin is
/// therefore 1.33x, so raising `settle_deadband` past this constant is what
/// would break the guarantee.
const AI_IDLE_DRIFT_SPEED: f32 = 1.0;
/// Fly the passive states through the real autopilot (flight/) instead of
/// a parallel steering path: `Patrol` keeps a GOTO engaged toward the
/// current [`AIPatrolRoute`] waypoint (the autopilot itself routes the leg
/// around any sized body blocking it) and turns onto the next leg on
/// arrival; `Orbit` keeps an ORBIT engaged on its directive's well (the
/// autopilot plans its own insertion on the first tick and never
/// self-completes, so one engage holds the ring); `Idle` engages a STOP
/// burn while drifting faster than
/// [`AI_IDLE_DRIFT_SPEED`] (station keeping - the drift is arrested, not
/// rewound). The engaging states drop the autopilot: the AI's own actuator
/// systems own the helm and engines in combat, and a leftover passive
/// maneuver would fight them. Runs right after the state transition so a
/// flip takes effect the same frame.
///
/// Idle and Orbit let an already-engaged maneuver finish before taking
/// over, so a ship whose route is removed mid-leg (not a supported flow
/// today) flies out its stale GOTO once before settling into its routine.
pub(super) fn update_passive_flight(
    time: Res<Time>,
    settings: Res<FlightSettings>,
    mut commands: Commands,
    mut q_spaceship: Query<
        (
            Entity,
            &Transform,
            &LinearVelocity,
            &AIBehaviorState,
            Option<&mut AIPatrolRoute>,
            Option<&AIOrbitDirective>,
            Option<&Autopilot>,
            Option<&AIWaypointSlack>,
            Option<&FlightArrivalStandoff>,
            Option<&HullRadius>,
            Option<&ComputedCenterOfMass>,
            Option<&DominantWell>,
            (Option<&DockedShip>, Option<&DockedAssembly>),
        ),
        // A ship under a scenario helm order does not fly its own routine:
        // the order owns the helm until it is interrupted or reaches a
        // terminal outcome, and two writers on one hull's autopilot would
        // churn the maneuver between them every frame.
        // A follower's passive helm is the follow order's (`follow`).
        (
            With<SpaceshipRootMarker>,
            With<AISpaceshipMarker>,
            Without<ShipOrderHelmAuthority>,
            Without<AIFollow>,
            // A neutralized hull's crew is gone: its own RCS brake holds the
            // helm (`flight::neutralized_brake`).
            Without<NeutralizedMarker>,
        ),
    >,
    wells: LiveWells,
    // A hull built of sections flies its routine only while one of them is a
    // live thruster, as `update_combat_flight` asks. A station never had one
    // and a hulk lost them: the autopilot would disengage on both and this
    // driver re-engage the next frame, and on a station the maneuver's turn
    // would fight the controller that holds it level.
    q_section: Query<
        (&ChildOf, Has<ThrusterSectionMarker>),
        (With<SectionMarker>, Without<SectionInactiveMarker>),
    >,
) {
    let mut built = bevy::platform::collections::HashSet::new();
    let mut driven = bevy::platform::collections::HashSet::new();
    for (&ChildOf(parent), thruster) in &q_section {
        built.insert(parent);
        if thruster {
            driven.insert(parent);
        }
    }
    for (
        ship,
        transform,
        velocity,
        state,
        route,
        orbit,
        autopilot,
        slack,
        standoff,
        hull_radius,
        center_of_mass,
        dominant,
        (docked, assembly),
    ) in &mut q_spaceship
    {
        // A docked hull that does not drive its pair keeps its maneuver
        // frozen until it drives again or undocks. A driver holds the pair
        // on its centre of mass and velocity, the numbers the autopilot flies
        // it on. With no assembly it plans nothing: the flight writers log
        // that state once they are asked to move it.
        if docked.is_some_and(|docked| !docked.drives || assembly.is_none()) {
            continue;
        }
        if built.contains(&ship) && !driven.contains(&ship) {
            continue;
        }
        let has_autopilot = autopilot.is_some();
        let waypoint_slack = slack.map_or(AI_WAYPOINT_SLACK, |slack| slack.0);
        let hull_arm = hull_radius.map_or(0.0, |radius| **radius);
        // The gate mirrors the autopilot's own arrival rule, per-ship override
        // and hull size included: the leg comes to rest one resolved margin off
        // this hull's own face, so a gate that counted only the margin would
        // sit INSIDE the rest point on a big hull with tight slack and the
        // route would never turn.
        let rest_radius = resolved_arrival_standoff(standoff, &settings) + hull_arm;
        // WHERE THE SHIP IS, in the frame the flight computer answers in.
        // Every radius this routine spends is measured from the centre of
        // mass - `rest_radius` is `HullRadius`, which is COM-to-face, and the
        // leg the autopilot flies closes `goal - com_world` - so the position
        // they are compared against has to be the centre of mass too. On a
        // hull whose origin is well forward of it (49 m aft on the block
        // warship) the origin sits that much further from the waypoint than
        // the COM does: with the default 250 m slack the offset is absorbed,
        // but the menu weave authors 50 m (`main_menu/weave.rs`), which leaves
        // about a metre of headroom - and under the offset the route never
        // advances, `on_station` never latches, and the ship re-runs the same
        // GOTO forever, which is the exact churn the gate exists to prevent.
        let (position, velocity) = match assembly {
            Some(assembly) => (assembly.center_of_mass, assembly.linear_velocity),
            None => (
                transform.translation
                    + center_of_mass.map_or(Vec3::ZERO, |com| transform.rotation.mul_vec3(com.0)),
                velocity.0,
            ),
        };
        // A docked driver holds the pair still for its partner: no patrol,
        // orbit or stop runs until the undock, and the route picks up where it
        // was. A maneuver left from the routine is replaced by a STOP.
        if docked.is_some() {
            let routine = autopilot
                .is_some_and(|autopilot| !matches!(autopilot.action, AutopilotAction::Stop));
            if routine || (!has_autopilot && velocity.length() > AI_IDLE_DRIFT_SPEED) {
                commands
                    .entity(ship)
                    .insert(Autopilot::engage(AutopilotAction::Stop));
            }
            continue;
        }
        match *state {
            AIBehaviorState::Patrol => {
                // Patrol without a route cannot happen through the
                // transition function (the fallback picks Patrol only with
                // one), but a hand-set state should idle, not panic.
                let Some(mut route) = route else {
                    continue;
                };
                let Some(waypoint) = route.current_waypoint() else {
                    continue;
                };
                // Arrived: turn onto the next leg. The check runs on the
                // ship's position, not on autopilot completion, so a ship
                // shoved onto its waypoint (or re-entering Patrol on top of
                // one) advances too.
                let arrive_radius = rest_radius + waypoint_slack;
                // A running stop: station-keep at the waypoint until it runs
                // out, then turn onto the next leg. An engaged GOTO is left to
                // park on the waypoint it was flying to, as Idle lets a
                // maneuver finish.
                if let Some(hold) = route.hold.as_mut() {
                    hold.tick(time.delta_secs());
                    if hold.ready() {
                        route.hold = None;
                        route.advance();
                    } else {
                        if !has_autopilot && velocity.length() > AI_IDLE_DRIFT_SPEED {
                            commands
                                .entity(ship)
                                .insert(Autopilot::engage(AutopilotAction::Stop));
                        }
                        continue;
                    }
                } else if position.distance(waypoint) <= arrive_radius {
                    let stop = route.current_stop();
                    if stop > 0.0 {
                        route.hold = Some(Cooldown::started(stop));
                        continue;
                    }
                    route.advance();
                }
                let Some(raw_goal) = route.current_waypoint() else {
                    continue;
                };
                // On station (a single-waypoint route, parked at it with the
                // drift killed) there is nothing left to fly; re-engaging
                // would churn engage/complete every frame.
                let on_station = position.distance(raw_goal) <= arrive_radius
                    && velocity.length() <= AI_IDLE_DRIFT_SPEED;
                // (Re)engage when the goal changed or nothing is engaged; a
                // maneuver already flying the current goal is left alone
                // (re-engaging churns the autopilot phase). The autopilot
                // itself routes this leg around any sized body blocking it.
                let engaged_goto = autopilot.and_then(|autopilot| match autopilot.action {
                    AutopilotAction::GotoPos { position } => Some(position),
                    _ => None,
                });
                if engaged_goto != Some(raw_goal) && !on_station {
                    commands
                        .entity(ship)
                        .insert(Autopilot::engage(AutopilotAction::GotoPos {
                            position: raw_goal,
                        }));
                }
            }
            AIBehaviorState::Orbit => {
                drop_hold(route);
                // Orbit without a directive cannot happen through the
                // transition function; a hand-set state drifts, not panics.
                let Some(directive) = orbit else {
                    continue;
                };
                // A non-ORBIT maneuver (e.g. a stale patrol GOTO after a
                // hot-inserted directive) flies out first, same as Idle's
                // let-it-finish policy - and skips the well scan entirely.
                let engaged_well = match autopilot.map(|autopilot| autopilot.action) {
                    Some(AutopilotAction::Orbit { well, .. }) => Some(well),
                    Some(_) => continue,
                    None => None,
                };
                // The nearest well is picked when the ORBIT engages: ranking
                // again every frame would hop between two wells whose
                // surfaces a ring passes equally close to.
                if engaged_well.is_some() && directive.well == WellTargetType::NearestToShip {
                    continue;
                }
                // The ORBIT autopilot self-plans on its first engaged tick
                // and disengages itself if the well dies, so a bare engage
                // is enough; re-resolve and retry every calm frame (also
                // covers a well that spawns or streams in later than the
                // ship).
                let well = match wells.resolve(
                    &directive.well,
                    transform.translation,
                    dominant.map(|dominant| **dominant),
                ) {
                    Ok(well) => well,
                    Err(fault @ WellTargetFault::Missing(_)) => {
                        debug_once!(
                            "update_passive_flight: {fault}; ship {ship:?} drifts until one \
                             loads"
                        );
                        continue;
                    }
                    Err(fault @ WellTargetFault::Ambiguous { .. }) => {
                        warn_once!(
                            "update_passive_flight: {fault}; ship {ship:?} refuses to pick \
                             one and drifts"
                        );
                        continue;
                    }
                };
                // (Re)engage when nothing is engaged or the directive was
                // retargeted to another well - the ORBIT analogue of the
                // patrol arm's leg_changed; an autopilot already circling the
                // right well is left alone.
                if engaged_well != Some(well) {
                    commands
                        .entity(ship)
                        .insert(Autopilot::engage(AutopilotAction::Orbit {
                            well,
                            plan: None,
                        }));
                }
            }
            AIBehaviorState::Idle => {
                drop_hold(route);
                if !has_autopilot && velocity.length() > AI_IDLE_DRIFT_SPEED {
                    commands
                        .entity(ship)
                        .insert(Autopilot::engage(AutopilotAction::Stop));
                }
            }
            // Combat: `update_combat_flight` owns the helm, and takes it from
            // whatever passive leg was still flying. Clearing the maneuver here
            // would only churn the component it is about to write. Combat
            // also ends a running stop: the ship holds it again once it is
            // back at the waypoint.
            _ => {
                drop_hold(route);
            }
        }
    }
}

/// End a running patrol stop. Written only when one runs, so a route is not
/// marked changed every frame a ship spends off its patrol.
fn drop_hold(route: Option<Mut<AIPatrolRoute>>) {
    if let Some(mut route) = route {
        if route.hold.is_some() {
            route.hold = None;
        }
    }
}
