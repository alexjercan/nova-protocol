//! Escort flight: an AI ship that flies formation on a leader while nothing
//! hostile is close enough to fight. The player's fleet escorts, bought or
//! hired, are the one user ([`AIFollow`] is inserted by nova_scenario's
//! fleet join and thaw).
//!
//! The follower flies its leader's heading at a lagged speed plus a closing
//! speed toward its slot, handed to the flight computer as a held
//! [`AutopilotAction::MatchVelocity`] that refuses the RCS except to dodge
//! its leader. Its own drive and turn move it; nothing writes its pose or
//! velocity, and the lag makes it follow a leader that starts rather than
//! share the leader's motion.
//!
//! The order owns the passive helm: `update_passive_flight` skips a follower,
//! and `update_combat_flight` leaves a held velocity to this driver when the
//! fight ends, so the two never hand the maneuver back and forth.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::maneuver::ai_radial_speed;
use crate::{
    flight::{plan_leg_iter, LegExclusion, LegField, LegObstacles},
    prelude::*,
};

/// Gap (world units, 200 m) beside the leader at the formation slot, between
/// the leader's hull and the follower's.
pub const AI_FOLLOW_GAP: f32 = 20.0;

/// How far (world units, 100 m) the formation slot sits behind the leader's
/// anchor, along the leader's travel.
pub const AI_FOLLOW_TRAIL: f32 = 10.0;

/// The leader's speed (world units per second, 10 m/s) at and above which it
/// counts as travelling, and its travel sets the formation's frame. Below it
/// the follower holds where it is.
pub const AI_FOLLOW_TRAVEL_SPEED: f32 = 1.0;

/// The nearest and furthest gaps (world units, 150 m and 400 m) between the
/// two hulls at which a follower of a leader that does not travel holds where
/// it is. Outside them it closes to, or opens to, the nearer edge.
pub const AI_FOLLOW_HOLD: (f32, f32) = (15.0, 40.0);

/// Daylight (world units, 100 m) a follower keeps between its own hull and
/// the leader, or any hull or sized body on its way.
const AI_FOLLOW_CLEARANCE: f32 = 10.0;

/// Distance (world units, 30 m) inside which the follower counts as at its
/// goal and only matches the leader's velocity. Without it the closing speed
/// hunts back and forth across the goal.
const AI_FOLLOW_SLACK: f32 = 3.0;

/// Time constant (seconds) of the follower's lag on its leader's speed gains.
/// The follower flies the leader's heading at the lagged speed plus a closing
/// speed toward its goal, so a leader that starts or speeds up opens a gap
/// first and the follower then flies after it, instead of matching the
/// leader's acceleration the step it starts. A turn and a slow-down are not
/// lagged: a lagged turn carried an inside escort across the leader's new
/// path, and a lagged stop flew it past a stopped leader.
pub const AI_FOLLOW_FEED_LAG: f32 = 2.0;

/// The fastest (world units per second, 20 m/s) a follower closes on its goal
/// over the lagged leader speed it flies. Without it a slot hundreds of
/// meters off asked for the full speed the hull could brake from, and an
/// escort raced past a starting leader at three times its speed.
pub const AI_FOLLOW_CLOSING_SPEED: f32 = 2.0;

/// How near (world units, 60 m) its goal a follower trims on its RCS, and how
/// long (seconds) its leader must have held its velocity first. The trim
/// takes only errors inside the flight computer's crumb band, which the drive
/// leaves alone. A leader that starts, speeds up, stops or turns leaves the
/// follower to its drive: an RCS that tracked the leader's change slid the
/// escort along as if dragged.
const AI_FOLLOW_TRIM: (f32, f32) = (6.0, 1.0);

/// Time (seconds) ahead at which a follower closing on its leader may use its
/// RCS to dodge: about the time its drive takes to turn onto the dodge. A
/// leader that turned into an escort on the drive alone came within its hull.
const AI_FOLLOW_DODGE_LEAD: f32 = 2.0;

/// Distance (world units, 200 m) from its goal inside which a follower points
/// its nose where the leader points; further out it points at its goal, so
/// the drive it closes with faces the way it closes.
const AI_FOLLOW_FORM_UP: f32 = 20.0;

/// Where a follower at `from` flies to keep formation on its leader.
///
/// `leader` is the leader's anchor, `velocity` its velocity and `up` its up
/// axis; `side` is the follower's [`AIFollow::side`] and `arms` the two hull
/// radii summed.
///
/// A travelling leader (at or above [`AI_FOLLOW_TRAVEL_SPEED`]) sets the
/// formation's frame with its velocity: the slot is `side` times both arms
/// plus [`AI_FOLLOW_GAP`], [`AI_FOLLOW_TRAIL`] behind the leader. The frame
/// is the travel and not the nose, so a leader that turns its nose without
/// turning its travel does not swing the slot round itself. A leader that
/// does not travel leaves the follower where it is, pulled into the
/// [`AI_FOLLOW_HOLD`] gaps, so a hull turning in place keeps its escort still.
pub fn formation_goal(
    from: Vec3,
    leader: Vec3,
    velocity: Vec3,
    up: Vec3,
    side: Vec3,
    arms: f32,
) -> Vec3 {
    if velocity.length() < AI_FOLLOW_TRAVEL_SPEED {
        let offset = from - leader;
        let (near, far) = AI_FOLLOW_HOLD;
        let distance = offset.length().clamp(arms + near, arms + far);
        return leader + offset.normalize_or(Vec3::X) * distance;
    }
    let ahead = velocity.normalize();
    let up = up
        .reject_from(ahead)
        .try_normalize()
        .unwrap_or_else(|| ahead.any_orthonormal_vector());
    let frame = Mat3::from_cols(ahead.cross(up), up, -ahead);
    leader + frame * (side * (arms + AI_FOLLOW_GAP) + Vec3::Z * AI_FOLLOW_TRAIL)
}

/// Cap the inward component of the order if either course reaches a body
/// inside the drive's stopping distance. Check both courses: the leader feed
/// can steer into a rock, and the ship can still be carrying an earlier order.
fn clear_formation_velocity(
    from: Vec3,
    hull: f32,
    current: Vec3,
    requested: Vec3,
    bodies: impl Iterator<Item = (Vec3, f32, Vec3)>,
    speed_limit: impl Fn(f32) -> f32,
) -> Vec3 {
    let mut threat = None;
    let mut largest_excess = 0.0;
    for (center, radius, body_velocity) in bodies {
        let toward = center - from;
        let clearance = radius + hull + AI_FOLLOW_CLEARANCE;
        let distance_sq = toward.length_squared();
        let inward = toward.normalize_or_zero();
        let unsafe_course = |course: Vec3| {
            let direction = course.try_normalize()?;
            let along = toward.dot(direction);
            if along <= 0.0 {
                return None;
            }
            let half_chord_sq = clearance * clearance - (distance_sq - along * along);
            if half_chord_sq <= 0.0 {
                return None;
            }
            let limit = speed_limit((along - half_chord_sq.sqrt()).max(0.0));
            let excess = course.length() - limit;
            (excess > 0.0).then_some((excess, limit * inward.dot(direction)))
        };
        let request_threat = unsafe_course(requested - body_velocity);
        for (excess, limit) in request_threat
            .into_iter()
            .chain(unsafe_course(current - body_velocity))
        {
            if excess > largest_excess {
                largest_excess = excess;
                threat = Some((body_velocity, inward, limit, request_threat.is_some()));
            }
        }
    }

    let Some((body_velocity, inward, limit, needs_detour)) = threat else {
        return requested;
    };
    let relative = requested - body_velocity;
    let closing = relative.dot(inward);
    let sideways = relative - inward * closing;
    // A head-on request needs a way round the body. Drift toward a body
    // only needs braking, so a stopped leader's escort can stay in place.
    let sideways = if needs_detour && sideways.length() < AI_FOLLOW_CLOSING_SPEED {
        sideways.normalize_or(inward.any_orthonormal_vector()) * AI_FOLLOW_CLOSING_SPEED
    } else {
        sideways
    };
    body_velocity + sideways + inward * closing.min(limit)
}

/// A standing follow order: fly formation on `leader`, on `side`.
///
/// `side` is a unit vector in the formation's frame, which
/// [`formation_goal`] builds from the leader's travel: +X is starboard of the
/// travel, -Z along it. The follower settles to the leader's velocity there,
/// its nose on the leader's, and its [`AILeash`] centre rides the leader, so
/// a fight breaks off when it strays from the leader rather than from a
/// spawn point.
///
/// While the leader is docked the follower holds still beside it. A leader
/// that no longer exists ends the order.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
pub struct AIFollow {
    /// The ship root the follower flies formation on.
    pub leader: Entity,
    /// The slot direction in the formation's frame, unit length.
    pub side: Vec3,
}

/// What a follower keeps of its leader between frames. The AI freeze keeps
/// it (`FrozenAI`), so a thawed or loaded follower flies on as it did.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(opaque, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub(super) struct FollowFeed {
    /// The leader speed (world units per second) the follower flies on: the
    /// leader's speed with its gains seen through a lag of
    /// [`AI_FOLLOW_FEED_LAG`]. Seeded from the follower's own speed when it
    /// starts to fly formation, so it takes up nothing it does not already
    /// have.
    speed: f32,
    /// The velocity the leader holds, within the flight computer's crumb
    /// band, and for how long (seconds), to tell a leader that changes its
    /// motion from one that holds it.
    leader_velocity: Vec3,
    held_for: f32,
    /// The follower undocked while its leader locks it. The leader's lock
    /// asks it to hold still for a dock only once: it resumes formation at
    /// the undock, until the leader locks something else.
    undocked: bool,
}

/// Flies every [`AIFollow`] ship that is not fighting to its formation goal.
///
/// The goal comes from [`formation_goal`], and the leg to it is planned in
/// the leader's frame by `flight::navigation`, round the leader and every
/// hull and sized body within [`AI_FOLLOW_CLEARANCE`] of the leg: the same
/// obstacles and exclusion every leg reads (`flight::obstacles`), so a hull
/// is sized by its envelope and the follower's own escorts are not in its
/// way. The held
/// velocity is the leader's heading at the [`FollowFeed`] speed plus a
/// closing speed toward the leg's next point that the hull can still brake
/// from at the goal, as the combat pilot closes on its ring, and never more
/// than [`AI_FOLLOW_CLOSING_SPEED`]. The final velocity is checked in each
/// sized body's frame with the same stopping rule. In clear space the
/// follower waits for a slot behind it instead of flying back to it. The
/// flight computer reaches the held
/// velocity with the hull's drive alone: an RCS push turns no hull and lights
/// no plume, so an escort that took up its leader's start on it slid along as
/// if dragged. A follower may use its RCS only to get out of its leader's
/// way: inside [`AI_FOLLOW_CLEARANCE`] of it, or closing on it fast enough
/// to get there within [`AI_FOLLOW_DODGE_LEAD`]. Inside that clearance it
/// first flies straight out, since the leg planner cannot steer out of a
/// clearance it starts inside.
///
/// Runs after `update_combat_flight` in the AI chain, so a ship that broke off
/// this frame flies to its slot this frame.
pub(super) fn update_follow_flight(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<FlightSettings>,
    mut q_follower: Query<
        (
            Entity,
            &AIFollow,
            (
                &Transform,
                Option<&ComputedCenterOfMass>,
                Option<&LinearVelocity>,
            ),
            &AIBehaviorState,
            (Option<&HullRadius>, Option<&HullEnvelopeRadius>),
            Option<&FlightAuthority>,
            Option<&mut Autopilot>,
            Option<&mut AILeash>,
            Option<&mut FollowFeed>,
            Has<DockedShip>,
        ),
        (
            With<SpaceshipRootMarker>,
            With<AISpaceshipMarker>,
            Without<ShipOrderHelmAuthority>,
            // A neutralized follower's own RCS brake holds the helm.
            Without<NeutralizedMarker>,
        ),
    >,
    q_leader: Query<
        (
            &Transform,
            Option<&ComputedCenterOfMass>,
            Option<&LinearVelocity>,
            Option<&HullRadius>,
            Has<DockedShip>,
            Option<&TravelLock>,
        ),
        Without<AIFollow>,
    >,
    // Every other hull and sized body on the leg: stations, the rest of the
    // fleet, traffic, rocks.
    leg_obstacles: LegObstacles,
    mut routing_scratch: Local<(LegField, LegExclusion)>,
    // As `update_combat_flight` asks: a hull with no live thruster would see
    // the autopilot disengage and this driver re-engage every frame.
    q_engine: Query<&ChildOf, (With<ThrusterSectionMarker>, Without<SectionInactiveMarker>)>,
) {
    let lag = 1.0 - (-time.delta_secs() / AI_FOLLOW_FEED_LAG).exp();
    let (field, exclusion) = &mut *routing_scratch;
    let mut field_filled = false;
    for (
        ship,
        follow,
        (transform, com, own_velocity),
        state,
        (arm, envelope),
        authority,
        autopilot,
        leash,
        feed,
        docked,
    ) in &mut q_follower
    {
        let Ok((
            leader_transform,
            leader_com,
            leader_velocity,
            leader_arm,
            leader_docked,
            leader_lock,
        )) = q_leader.get(follow.leader)
        else {
            commands.entity(ship).remove::<AIFollow>();
            continue;
        };
        let leader_anchor = live_structure_anchor(leader_transform, leader_com);
        if let Some(mut leash) = leash {
            leash.center = leader_anchor;
        }
        let own_velocity = own_velocity.map_or(Vec3::ZERO, |velocity| **velocity);
        let leader_velocity = leader_velocity.map_or(Vec3::ZERO, |velocity| **velocity);
        let locked = leader_lock.is_some_and(|lock| lock.0 == Some(ship));
        if docked || state.engages() || !q_engine.iter().any(|&ChildOf(parent)| parent == ship) {
            // Formation resumes from the motion the follower has then.
            if let Some(mut feed) = feed {
                *feed = FollowFeed {
                    speed: own_velocity.length(),
                    leader_velocity,
                    held_for: 0.0,
                    undocked: docked || (feed.undocked && locked),
                };
            }
            // Docked, the follower holds the pair still, as a docked passive
            // driver does, instead of flying the pair to its slot on the
            // velocity it held when it docked.
            if docked
                && autopilot
                    .is_some_and(|autopilot| !matches!(autopilot.action, AutopilotAction::Stop))
            {
                commands
                    .entity(ship)
                    .insert(Autopilot::engage(AutopilotAction::Stop));
            }
            continue;
        }
        let leader_speed = leader_velocity.length();
        let last = feed.as_deref().copied().unwrap_or(FollowFeed {
            speed: own_velocity.length(),
            leader_velocity,
            held_for: 0.0,
            undocked: false,
        });
        let fed_speed = (last.speed + (leader_speed - last.speed) * lag).min(leader_speed);
        let crumb = settings.attitude_deadband;
        let next_feed = if leader_velocity.distance(last.leader_velocity) <= crumb {
            FollowFeed {
                speed: fed_speed,
                held_for: last.held_for + time.delta_secs(),
                undocked: last.undocked && locked,
                ..last
            }
        } else {
            FollowFeed {
                speed: fed_speed,
                leader_velocity,
                held_for: 0.0,
                undocked: last.undocked && locked,
            }
        };
        match feed {
            Some(mut feed) => *feed = next_feed,
            None => {
                commands.entity(ship).insert(next_feed);
            }
        }
        let fed = leader_velocity.normalize_or_zero() * fed_speed;
        let own_arm = arm.map_or(0.0, |arm| **arm);
        let leader_arm = leader_arm.map_or(0.0, |arm| **arm);
        let from = live_structure_anchor(transform, com);
        // A leader that locks its follower near it is coming to dock: the
        // follower coasts on its own velocity, with no dodge, no clearance
        // and no RCS, so the leader can match it and the ports can meet.
        let docking = locked
            && !next_feed.undocked
            && from.distance(leader_anchor) < leader_arm + own_arm + AI_FOLLOW_HOLD.1;
        let action = if docking {
            AutopilotAction::MatchVelocity {
                velocity: own_velocity,
                facing: None,
                rcs: false,
            }
        } else if leader_docked {
            AutopilotAction::MatchVelocity {
                velocity: fed,
                facing: None,
                rcs: false,
            }
        } else {
            let goal = formation_goal(
                from,
                leader_anchor,
                leader_velocity,
                leader_transform.rotation * Vec3::Y,
                follow.side,
                own_arm + leader_arm,
            );
            // The leg in the leader's frame, where the leader stands still
            // and the formation goal holds. The leader is the one hull the
            // exclusion leaves out that the leg still rounds, by its arm.
            if !field_filled {
                leg_obstacles.fill_field(field);
                field_filled = true;
            }
            leg_obstacles.fill_exclusion(ship, None, exclusion);
            // The leader's clearance, in the leader's frame. Inside it
            // `plan_leg` judges the leader on hull contact only, so a leg to a
            // goal past the leader may still run across its bow within the
            // margin. The follower flies straight out first.
            let offset = from - leader_anchor;
            let bubble = leader_arm + own_arm + AI_FOLLOW_CLEARANCE;
            let next = if offset.length() < bubble {
                offset.normalize_or(Vec3::X) * (bubble + AI_FOLLOW_SLACK)
            } else if leader_speed < AI_FOLLOW_TRAVEL_SPEED
                && from.distance_squared(goal) <= AI_FOLLOW_SLACK * AI_FOLLOW_SLACK
            {
                // There is no leg to route. The planner would push a parked
                // goal out of a nearby body's clearance and make the escort move.
                goal - leader_anchor
            } else {
                plan_leg_iter(
                    from - leader_anchor,
                    goal - leader_anchor,
                    None,
                    DetourPolicy {
                        clearance: own_arm + AI_FOLLOW_CLEARANCE,
                        hull: own_arm,
                        hysteresis: AI_FOLLOW_SLACK,
                        arrive_radius: AI_FOLLOW_SLACK,
                    },
                    || {
                        std::iter::once((Vec3::ZERO, leader_arm)).chain(
                            field
                                .kept_spheres(exclusion)
                                .map(|(center, radius)| (center - leader_anchor, radius)),
                        )
                    },
                )
                .goal
            };
            // The drive must turn before it pushes, too slow to dodge a
            // leader that turns into the follower; the RCS may help only
            // when the follower is in the leader's clearance or will be
            // within AI_FOLLOW_DODGE_LEAD at the speed they close. Not round
            // the other hulls: two escorts holding side by side sit inside
            // each other's clearance, and their RCS took up the leader's
            // start again.
            let closing_on_leader = (leader_velocity - own_velocity)
                .dot(offset.normalize_or_zero())
                .max(0.0);
            let crowded = offset.length() - bubble < closing_on_leader * AI_FOLLOW_DODGE_LEAD;
            let to_next = next + leader_anchor - from;
            // The way left, round a body when the leg detours, so the closing
            // speed brakes for the goal and not for the corner.
            let distance = to_next.length() + (next + leader_anchor).distance(goal);
            let authority = authority.copied().unwrap_or_default();
            let speed_limit = |distance| ai_radial_speed(distance, authority, &settings);
            let closing = if distance > AI_FOLLOW_SLACK {
                to_next.normalize_or_zero()
                    * speed_limit(distance - AI_FOLLOW_SLACK).min(AI_FOLLOW_CLOSING_SPEED)
            } else {
                Vec3::ZERO
            };
            let facing = if distance > AI_FOLLOW_FORM_UP {
                Dir3::new(to_next).ok()
            } else {
                Dir3::new(leader_transform.rotation * Vec3::NEG_Z).ok()
            };
            let mut velocity = fed + closing;
            if leader_velocity.length() >= AI_FOLLOW_TRAVEL_SPEED {
                let ahead = leader_velocity.normalize();
                velocity -= ahead * velocity.dot(ahead).min(0.0);
            }
            velocity = clear_formation_velocity(
                from,
                envelope.map_or(own_arm, |radius| **radius),
                own_velocity,
                velocity,
                field.kept_bodies(exclusion),
                speed_limit,
            );
            // Fine positioning: at the slot, on its velocity, beside a
            // leader that holds its motion.
            let (trim_radius, trim_settle) = AI_FOLLOW_TRIM;
            let trim = distance < trim_radius
                && next_feed.held_for >= trim_settle
                && leader_speed - fed_speed < crumb
                && (velocity - own_velocity).length() < crumb;
            AutopilotAction::MatchVelocity {
                velocity,
                facing,
                rcs: crowded || trim,
            }
        };
        match autopilot {
            // Retarget a held velocity in place: engaging afresh every tick
            // resets the phase the computer reports.
            Some(mut autopilot)
                if matches!(autopilot.action, AutopilotAction::MatchVelocity { .. }) =>
            {
                autopilot.action = action;
            }
            _ => {
                commands.entity(ship).insert(Autopilot::engage(action));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drifting_near_a_rock_does_not_send_a_parked_escort_sideways() {
        let velocity = clear_formation_velocity(
            Vec3::X * 11.0,
            1.5,
            Vec3::NEG_X * 0.01,
            Vec3::ZERO,
            [(Vec3::ZERO, 5.0, Vec3::ZERO)].into_iter(),
            |_| 0.0,
        );
        assert_eq!(velocity, Vec3::ZERO);
    }

    #[test]
    fn a_head_on_formation_request_steers_around_a_rock() {
        let velocity = clear_formation_velocity(
            Vec3::X * 11.0,
            1.5,
            Vec3::NEG_X * 3.0,
            Vec3::NEG_X * 2.0,
            [(Vec3::ZERO, 5.0, Vec3::ZERO)].into_iter(),
            |_| 0.0,
        );
        assert_eq!(velocity.x, 0.0);
        assert_eq!(velocity.length(), AI_FOLLOW_CLOSING_SPEED);
    }
}

#[cfg(all(test, feature = "serde"))]
mod save_tests {
    use nova_events::prelude::EntityId;

    use super::*;

    /// A follower saved while it flies formation loads with the lagged
    /// leader speed, the leader motion it held and for how long, and its
    /// undock latch: a Load must not drop a follower that undocked from its
    /// leader back into holding still for the dock. Through the AI save RON,
    /// and a second save equals the first.
    #[test]
    fn a_follower_loaded_from_a_save_keeps_its_formation_feed() {
        let mut world = crate::input::ai::ai_test_world();
        let ship = world
            .spawn((AISpaceshipMarker, EntityId("follower".to_string())))
            .id();
        let feed = FollowFeed {
            speed: 3.5,
            leader_velocity: Vec3::new(0.0, 0.0, -3.0),
            held_for: 1.25,
            undocked: true,
        };
        world.entity_mut(ship).insert(feed);

        let saved = ron::to_string(&freeze_ai(&world, ship).expect("an AI ship freezes")).unwrap();
        world.entity_mut(ship).despawn();
        let loaded = world
            .spawn((AISpaceshipMarker, EntityId("follower".to_string())))
            .id();
        thaw_ai(
            &mut world.commands().entity(loaded),
            ron::from_str(&saved).unwrap(),
        );
        world.flush();

        assert_eq!(
            world.get::<FollowFeed>(loaded),
            Some(&feed),
            "the follower loads with its feed"
        );
        let resaved = ron::to_string(&freeze_ai(&world, loaded).unwrap()).unwrap();
        assert_eq!(resaved, saved, "a second save equals the first");
    }
}
