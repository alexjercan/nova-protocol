//! The MINE helm order's flight: the GOTO to the rock, then the hold beside
//! it with a live mining beam on it. See [`ShipOrderDirective::Mine`].
//!
//! [`drive_mine_orders`] is the one writer of a mining hull's
//! [`MiningSectionHeld`] while the order runs, and of the hold's
//! [`AutopilotAction::MatchVelocity`]. It runs after `drive_ship_orders`,
//! which engages the GOTO leg, and before the autopilot, so the hold flies the
//! tick it is written. Retiring the order's execution releases every beam.
//!
//! Engine units throughout: every distance here is compared against an avian
//! `Position`.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::{
    order::{complete, fail, retire_completed_order},
    resolved_arrival_standoff, retire_ship_order_execution, Autopilot, AutopilotAction, BodyRadius,
    FlightArrivalStandoff, FlightSettings, ShipHelmOrder, ShipOrderDirective,
    ShipOrderHelmAuthority, ShipOrderReported, ShipOrderReports,
};
use crate::prelude::*;

/// How far off the rock's envelope the GOTO leg parks the hull, engine units.
/// Close enough that the hold closes the rest on the RCS in a few seconds;
/// the envelope is the rock's outermost reach, so the surface along the beam
/// is often further.
pub const MINE_APPROACH_STANDOFF: f32 = 2.0;

/// The share of the beam's reach the hold keeps between the emitter face and
/// the rock along the line to its centre: inside reach with room for the
/// rock's tumble, outside the hull's own clearance.
const MINE_HOLD_REACH_SHARE: f32 = 0.5;

/// How fast the hold closes or backs off per engine unit off its gap, per
/// second.
const MINE_CLOSE_GAIN: f32 = 0.5;

/// The fastest the hold closes on or backs off the rock, engine units per
/// second: an RCS trim, so the nose stays on the rock.
const MINE_CLOSE_SPEED_MAX: f32 = 1.5;

/// How far off the line to the rock's centre the beam may point while it is
/// held, radians. The beam's own ray still has to meet the rock in reach.
const MINE_AIM_TOLERANCE: f32 = 0.25;

/// How many beam reaches past the GOTO's park distance a holding hull may
/// drift before it flies the GOTO leg again. Measured from the park distance,
/// not the rock's envelope: a GOTO that parks a large hull with its bow
/// turned away leaves the emitter further out than any share of the reach,
/// and a drift test against the envelope sent such a hull back to a GOTO
/// that completed on its first tick, over and over (seed 13 live run).
const MINE_DRIFT_REACHES: f32 = 3.0;

/// Which leg of a MINE order a hull flies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum ShipMiningPhaseType {
    /// The GOTO to the rock.
    Approach,
    /// Beside the rock, the beam turned onto it.
    Hold,
}

/// A live MINE order's transient execution, on the ship root. Installed when
/// the order engages, removed when its execution retires.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct ShipMining {
    /// The rock the order mines.
    pub rock: Entity,
    /// The leg it flies.
    pub phase: ShipMiningPhaseType,
}

/// One live mining beam of a hull, in world space.
struct Beam {
    origin: Vec3,
    direction: Vec3,
    reach: f32,
}

/// Fly every engaged MINE order: wait out the GOTO leg, then hold beside the
/// rock with the beam on it. See [`ShipOrderDirective::Mine`] for the rules.
#[expect(
    clippy::type_complexity,
    reason = "the ship, its order and its maneuver are read together"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the hold reads the rock, the beams, the ray and the hull's capability"
)]
pub(super) fn drive_mine_orders(
    mut commands: Commands,
    mut q_ships: Query<
        (
            Entity,
            &ShipHelmOrder,
            &mut ShipOrderReports,
            &mut ShipMining,
            (&Position, &Rotation),
            Option<&mut Autopilot>,
            Has<ShipOrderReported>,
            (Option<&HullRadius>, Option<&FlightArrivalStandoff>),
        ),
        (With<SpaceshipRootMarker>, With<ShipOrderHelmAuthority>),
    >,
    q_rocks: Query<(&Position, Option<&LinearVelocity>, Option<&BodyRadius>)>,
    mut q_beams: Query<
        (
            &ChildOf,
            &Transform,
            &MiningSectionConfigHelper,
            &SectionCollider,
            &mut MiningSectionHeld,
        ),
        (With<MiningSectionMarker>, Without<SectionInactiveMarker>),
    >,
    q_computer: Query<
        &ChildOf,
        (
            With<ControllerSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
    q_engine: Query<&ChildOf, (With<ThrusterSectionMarker>, Without<SectionInactiveMarker>)>,
    q_collider_of: Query<&ColliderOf>,
    spatial: SpatialQuery,
    settings: Res<FlightSettings>,
) {
    for (
        ship,
        order,
        mut reports,
        mut mining,
        (position, rotation),
        autopilot,
        reported,
        (hull_radius, standoff),
    ) in &mut q_ships
    {
        let ShipOrderDirective::Mine { rock } = order.directive else {
            continue;
        };
        let lose = |commands: &mut Commands, reports: &mut ShipOrderReports, reason: &str| {
            warn!(
                "drive_mine_orders: ship {ship:?} MINE order '{}' at rock {rock:?} ends: {reason}",
                order.key
            );
            if reported {
                retire_completed_order(commands, ship);
            } else {
                fail(commands, ship, order, reports, reported);
                commands.queue(move |world: &mut World| retire_ship_order_execution(world, ship));
            }
        };
        let Ok((rock_at, rock_velocity, rock_radius)) = q_rocks.get(rock) else {
            lose(&mut commands, &mut reports, "the rock is gone");
            continue;
        };
        let can_turn = q_computer.iter().any(|&ChildOf(parent)| parent == ship);
        let can_burn = q_engine.iter().any(|&ChildOf(parent)| parent == ship);
        if !(can_turn && can_burn) {
            lose(
                &mut commands,
                &mut reports,
                "the ship lost the flight computer or engine it flies on",
            );
            continue;
        }
        // The first live beam in query order aims the hull; a mirrored pair
        // fires parallel out of the bow, so one aim serves both.
        let Some(beam) = q_beams
            .iter()
            .filter(|(&ChildOf(parent), ..)| parent == ship)
            .map(|(_, local, config, collider, _)| {
                let (origin, direction) = mining_emitter_face(
                    position.0 + rotation.0 * local.translation,
                    rotation.0 * local.rotation,
                    *collider,
                );
                Beam {
                    origin,
                    direction,
                    reach: config.reach.to_engine(),
                }
            })
            .next()
        else {
            lose(
                &mut commands,
                &mut reports,
                "the ship has no live mining beam",
            );
            continue;
        };

        if mining.phase == ShipMiningPhaseType::Approach {
            // The GOTO removes itself on arrival or when it gives up; the
            // hold closes whatever gap it left.
            if autopilot.is_none() {
                mining.phase = ShipMiningPhaseType::Hold;
            }
            continue;
        }

        let to_rock = rock_at.0 - beam.origin;
        let Ok(line) = Dir3::new(to_rock) else {
            // The emitter face stands at the rock's centre: nothing to aim at
            // this tick.
            continue;
        };
        let on_rock =
            |collider: Entity| q_collider_of.get(collider).is_ok_and(|of| of.body == rock);
        let look = beam.reach * MINE_DRIFT_REACHES;
        let gap = spatial
            .cast_ray_predicate(
                beam.origin,
                line,
                look,
                true,
                &SpatialQueryFilter::default(),
                &on_rock,
            )
            .map(|hit| hit.distance);
        // Where the GOTO parks this hull's centre: the rock's envelope, the
        // hull's own radius and the standoff it flies now.
        let park = rock_radius.map_or(0.0, |radius| **radius)
            + hull_radius.map_or(0.0, |radius| **radius)
            + resolved_arrival_standoff(standoff, &settings);
        if gap.is_none() && position.0.distance(rock_at.0) > park + look {
            // Drifted off: fly the GOTO leg again.
            debug!("drive_mine_orders: ship {ship:?} drifted off rock {rock:?}; approaching again");
            mining.phase = ShipMiningPhaseType::Approach;
            set_beams(&mut q_beams, ship, false);
            commands
                .entity(ship)
                .insert(Autopilot::engage(AutopilotAction::Goto { target: rock }));
            continue;
        }
        let closing = gap.map_or(MINE_CLOSE_SPEED_MAX, |gap| {
            ((gap - beam.reach * MINE_HOLD_REACH_SHARE) * MINE_CLOSE_GAIN)
                .clamp(-MINE_CLOSE_SPEED_MAX, MINE_CLOSE_SPEED_MAX)
        });
        let velocity = rock_velocity.map_or(Vec3::ZERO, |velocity| velocity.0) + *line * closing;
        // The nose the hull needs for its beam to point down the line: the
        // turn that takes the beam onto the line, applied to the nose. The
        // MATCH facing holds the nose, so this aims a beam on any face.
        let nose = Quat::from_rotation_arc(beam.direction, *line) * (rotation.0 * Vec3::NEG_Z);
        let action = AutopilotAction::MatchVelocity {
            velocity,
            facing: Dir3::new(nose).ok(),
            rcs: true,
        };
        match autopilot {
            Some(mut autopilot)
                if matches!(autopilot.action, AutopilotAction::MatchVelocity { .. }) =>
            {
                autopilot.action = action;
            }
            _ => {
                commands.entity(ship).insert(Autopilot::engage(action));
            }
        }

        let aimed = beam.direction.angle_between(*line) <= MINE_AIM_TOLERANCE;
        let in_reach = Dir3::new(beam.direction).is_ok_and(|direction| {
            spatial
                .cast_ray_predicate(
                    beam.origin,
                    direction,
                    beam.reach,
                    true,
                    &SpatialQueryFilter::default(),
                    &on_rock,
                )
                .is_some()
        });
        let held = aimed && in_reach;
        set_beams(&mut q_beams, ship, held);
        if held && !reported {
            complete(&mut commands, ship, order, &mut reports);
        }
    }
}

/// Hold or release every live beam of `ship`, writing only a change.
#[expect(
    clippy::type_complexity,
    reason = "the same beam query the driver reads"
)]
fn set_beams(
    q_beams: &mut Query<
        (
            &ChildOf,
            &Transform,
            &MiningSectionConfigHelper,
            &SectionCollider,
            &mut MiningSectionHeld,
        ),
        (With<MiningSectionMarker>, Without<SectionInactiveMarker>),
    >,
    ship: Entity,
    held: bool,
) {
    for (&ChildOf(parent), .., mut beam) in q_beams.iter_mut() {
        if parent == ship && beam.0 != held {
            beam.0 = held;
        }
    }
}

/// Release every mining beam of `ship`, live or not: a retired MINE order
/// must not leave a beam cutting.
pub(super) fn release_mining_beams(world: &mut World, ship: Entity) {
    let mut beams = world.query::<(&ChildOf, &mut MiningSectionHeld)>();
    for (&ChildOf(parent), mut beam) in beams.iter_mut(world) {
        if parent == ship && beam.0 {
            beam.0 = false;
        }
    }
}
