//! Station keeping: a living station rides back onto its [`StationPost`] on
//! its cold-gas RCS after a ram or a kick moves it off.
//!
//! The law is the ORBIT verb's hold loop with a station's numbers: the
//! desired velocity on the post (circular speed on the ring, or rest at a
//! fixed point) plus a bounded return toward the post, flown as a
//! proportional `RcsIntent` that `rcs_burn_system` spends from the station's
//! own magazine and spreads over every hull docked at it. Torque-free at
//! each root's centre of mass, so the Controller section's attitude hold is
//! untouched and the dock joints see no load.
//!
//! The point held on the post is the station's centre of mass, the point the
//! push and the well pull act on. avian turns a body about it, so a station
//! that turns moves its root and not its centre: the root of a generated
//! station sits metres off its mass, and a keeper that held the root pushed
//! the whole station off its orbit to follow the root round while the
//! station levelled.
//!
//! Intentional motion wins: a scenario order on the station
//! ([`ShipOrderHelmAuthority`]), a dead station a docked player tows
//! ([`DerelictShipMarker`], or a hub that does not drive its group) and the
//! orbit itself (the post IS the ring) write no command. The keeper is the
//! one writer of a station's `RcsIntent`, so it writes zero where it does
//! not own the motion and a stale command never outlives its authority.
//!
//! Engine units throughout, as every flight system.

use avian3d::prelude::*;
use bevy::{ecs::entity::EntityHashSet, prelude::*};
use nova_gameplay::prelude::*;

use super::guidance::{arrival_speed_limit, orbit_ring_offset, orbit_ring_radial};
use crate::prelude::*;

/// The body-frame RCS command that moves a station whose centre of mass is
/// at `position` with `velocity` and attitude `rotation` back onto `post`: the velocity error
/// toward the post's desired velocity over
/// [`FlightSettings::orbit_hold_enter`], each axis clamped to unit. Zero
/// inside both deadbands - within [`FlightSettings::station_post_deadband`]
/// of the post and under [`FlightSettings::station_hold_deadband`] of
/// velocity error - so a settled station spends nothing and its magazine
/// refills, and zero for an `Orbit` post whose well is not matched (`mu`
/// is `None`): nothing to ride, nothing to fight.
///
/// The return toward the post is the arrival curve from the post deadband's
/// edge at [`FlightSettings::rcs_accel`], the one RCS rate of every hull, capped at
/// [`FlightSettings::station_return_speed`]; inside the deadband it is zero
/// and only the velocity error is trimmed. Pure for unit testing.
pub(super) fn station_keeping_command(
    post: &StationPost,
    mu: Option<f32>,
    position: Vec3,
    velocity: Vec3,
    rotation: Quat,
    settings: &FlightSettings,
) -> Vec3 {
    let (desired, offset) = match *post {
        StationPost::Orbit {
            centre,
            radius,
            normal,
        } => {
            let Some(mu) = mu else {
                return Vec3::ZERO;
            };
            let plan = OrbitPlan { radius, normal };
            let r_vec = position - centre;
            // The circular speed at the station's CURRENT in-plane radius,
            // not the ring's: an RCS far weaker than the pull can only
            // circularize where it is and let the return walk the radius
            // in. Holding the ring's speed off the ring is positive
            // feedback - too fast outside raises the orbit further - and
            // the proof's well runs away on it; this target is neutral.
            let in_plane = (r_vec - normal * r_vec.dot(normal)).length();
            let speed = circular_orbit_speed(mu, if in_plane > 0.0 { in_plane } else { radius });
            let tangential = normal.cross(orbit_ring_radial(r_vec, &plan)) * speed;
            let to_ring = orbit_ring_offset(r_vec, &plan);
            (
                tangential + return_speed(to_ring, settings),
                to_ring.length(),
            )
        }
        StationPost::Fixed { position: post } => {
            let to_post = post - position;
            (return_speed(to_post, settings), to_post.length())
        }
    };
    let error = desired - velocity;
    if offset < settings.station_post_deadband && error.length() < settings.station_hold_deadband {
        return Vec3::ZERO;
    }
    (rotation.inverse() * error / settings.orbit_hold_enter)
        .clamp(Vec3::splat(-1.0), Vec3::splat(1.0))
}

/// The velocity a station `to_post` away from its post rides back with:
/// the arrival curve over the distance outside the post deadband, capped at
/// `station_return_speed`, zero inside the deadband.
fn return_speed(to_post: Vec3, settings: &FlightSettings) -> Vec3 {
    let Some(direction) = to_post.try_normalize() else {
        return Vec3::ZERO;
    };
    let outside = to_post.length() - settings.station_post_deadband;
    if outside <= 0.0 {
        return Vec3::ZERO;
    }
    direction
        * arrival_speed_limit(outside, settings.rcs_accel, settings.decel_margin, 0.0, 0.0)
            .min(settings.station_return_speed)
}

/// The strength of the well an `Orbit` post rides: the nearest well whose
/// reach covers `centre`. A planet is on rails, so the match is exact in
/// practice; the reach only spares a tolerance constant.
fn post_well_mu(
    centre: Vec3,
    q_wells: &Query<(&Position, &GravityWell), Without<SpaceshipRootMarker>>,
) -> Option<f32> {
    q_wells
        .iter()
        .filter(|(position, well)| position.0.distance(centre) <= well.soi_radius)
        .min_by(|(a, _), (b, _)| {
            a.0.distance_squared(centre)
                .total_cmp(&b.0.distance_squared(centre))
        })
        .map(|(_, well)| well.mu)
}

/// Write every station's `RcsIntent` from its post. Runs in
/// `NovaFlightSystems` after `autopilot_system` and before
/// `rcs_burn_system`, so the command is spent this tick.
///
/// A living station holds its post. A dead station, a station under a
/// scenario order and a hub that does not drive its group get a zero
/// command: whoever moves them is not fought. A station the player controls
/// is not kept at all: the keeper is its AI's hold, as follow or hold is a
/// ship's, and the player's RCS writes its intent. An `Orbit` post whose well is
/// not up gets zero too, logged once per loss: a cell still materializing
/// is a valid wait, and the ECS proof asserts it never fires in a rig.
#[expect(
    clippy::type_complexity,
    reason = "one query over the station root's post, pose, motion and helm state"
)]
pub(super) fn station_keeping_system(
    settings: Res<FlightSettings>,
    mut commands: Commands,
    mut q_station: Query<
        (
            Entity,
            &StationPost,
            &Position,
            &Rotation,
            &ComputedCenterOfMass,
            &LinearVelocity,
            Option<&DockedStation>,
            Has<DerelictShipMarker>,
            Has<ShipOrderHelmAuthority>,
            Option<&mut RcsIntent>,
        ),
        (With<StationMarker>, Without<PlayerSpaceshipMarker>),
    >,
    q_wells: Query<(&Position, &GravityWell), Without<SpaceshipRootMarker>>,
    // Orbit posts whose well is missing and already logged.
    mut unmatched: Local<EntityHashSet>,
) {
    for (
        station,
        post,
        position,
        rotation,
        center_of_mass,
        velocity,
        hub,
        derelict,
        ordered,
        intent,
    ) in &mut q_station
    {
        let mu = match post {
            StationPost::Orbit { centre, .. } => {
                let mu = post_well_mu(*centre, &q_wells);
                if mu.is_none() {
                    if unmatched.insert(station) {
                        warn!(
                            "station_keeping_system: station {station:?} orbits a well at \
                             {centre:?} that is not up; holding nothing until it is"
                        );
                    }
                } else {
                    unmatched.remove(&station);
                }
                mu
            }
            StationPost::Fixed { .. } => None,
        };
        let held = derelict || ordered || hub.is_some_and(|hub| !hub.drives);
        let command = if held {
            Vec3::ZERO
        } else {
            station_keeping_command(
                post,
                mu,
                position.0 + rotation.0 * center_of_mass.0,
                velocity.0,
                rotation.0,
                &settings,
            )
        };
        // A station without the component only needs one once it pushes, as
        // the autopilot's step does.
        match intent {
            Some(mut intent) => {
                if intent.0 != command {
                    intent.0 = command;
                }
            }
            None if command != Vec3::ZERO => {
                commands.entity(station).insert(RcsIntent(command));
            }
            None => {}
        }
    }
}

/// Whether a hull is on the final approach to `station` or being captured
/// at it: an engaged DOCK approach with its pair selected and its deadline
/// armed. While it is, the player controlling the station has no RCS and
/// no turn, so the port the hull flies at holds still.
pub fn approach_holds_station<'a>(
    station: Entity,
    autopilots: impl IntoIterator<Item = &'a Autopilot>,
) -> bool {
    autopilots.into_iter().any(|autopilot| {
        matches!(
            autopilot.action,
            AutopilotAction::DockApproach {
                station: target,
                plan: Some(_),
                deadline: Some(_),
                ..
            } if target == station
        )
    })
}

/// Zero the player's RCS command on a controlled station while a hull is
/// on its final approach ([`approach_holds_station`]). Runs after the
/// player's command is written and before `rcs_burn_system` spends it.
pub(super) fn hold_controlled_station_for_approach(
    mut q_station: Query<
        (Entity, &mut RcsIntent),
        (With<StationMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_autopilots: Query<&Autopilot>,
) {
    for (station, mut intent) in &mut q_station {
        if intent.0 != Vec3::ZERO && approach_holds_station(station, q_autopilots) {
            intent.0 = Vec3::ZERO;
        }
    }
}
