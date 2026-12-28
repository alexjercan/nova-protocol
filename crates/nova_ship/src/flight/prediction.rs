//! The flight prediction: the path the player's autopilot will fly a GOTO,
//! GotoPos or STOP leg on, found by flying the leg ahead of the ship.
//!
//! The predictor does not model the autopilot. It runs the live chain itself,
//! one fixed tick at a time: [`autopilot_step`], then [`step_flight_body`],
//! which applies the RCS push, the PD torque, the dominant-well pull and the
//! thruster impulses the live systems apply, and integrates them the way avian
//! 0.8 does. A GOTO target flies with it as a [`BallisticTarget`]: as avian
//! moves and turns a body with no input. The leg routes round the same sized
//! bodies and hulls the live leg does (`flight::obstacles`): the bodies stand
//! where the seed found them, and every hull coasts on its seed velocity. The
//! predicted centre of mass
//! therefore matches the flown one for as long as the world the run froze at
//! its seed holds. A run flies the leg to its end, wherever that is, so the
//! path always reaches the arrival point; there is no horizon and nothing
//! draws past the path. A target that leaves its coast, a collision, a docking
//! or a change to the hull shows in the next run, seeded as soon as this one
//! publishes. A moving well is not predicted: it stops the prediction with an
//! error.
//!
//! A docked pair flies as one body: its driver's autopilot plans on the
//! assembly, only the driver's engines and flight computers act, the attitude
//! torque turns the assembly as one rigid body (`apply_docked_helm_wrench`) and
//! the fixed joint carries each engine's push to the other roots. The run
//! flies that rigid assembly from the driver's root: its mass, centre of mass,
//! inertia and reach, measured as `measure_docked_assemblies` measures them,
//! and every root's own well pull. A player root held by its partner flies no
//! leg and has no prediction.
//!
//! Engine units throughout, as in the autopilot.

use std::time::Duration;

use avian3d::{dynamics::integrator::solve_gyroscopic_torque, math::MatExt, prelude::*};
use bevy::{ecs::entity::EntityHashSet, prelude::*};
use nova_gameplay::prelude::*;

use super::{
    autopilot::{
        arrival_target, autopilot_step, flight_body, flight_helm, well_samples, ArrivalAnchorType,
        ArrivalTarget, ArrivalTargetQuery, AutopilotEndType, FlightBody, FlightEnvironment,
        FlightHelm, FlightWellQuery, HelmControllerQuery, HelmThrusterQuery, WellSample,
    },
    capability::{ship_capabilities, LiveFlightComputers, ShipCapabilityQuery},
    manual::rcs_push,
    obstacles::{
        kept_spheres, leg_target, push_hull_spheres, routes_around_bodies, LegExclusion, LegField,
        LegObstacles,
    },
};
use crate::{
    physics::compute_pd_torque,
    prelude::*,
    sections::{
        docking_section::{assembly_root, assembly_roots, measure_docked_assembly},
        thruster_section::engine_direction,
    },
};

/// The longest leg a run flies before it gives up, seconds. A run that
/// reaches it publishes nothing and logs an error: a leg that has not ended by
/// then is a defect to fix, never a reason to draw part of a path.
///
/// Far past any leg the game flies. A GOTO target is a loaded body: at most
/// three 32 km open-world cells out on each axis (two active cells past the
/// player's own), about 166 km on the diagonal. Rest to rest that leg takes
/// `2 * sqrt(166 km / a)`: 120 s at the slowest start hull's 46.3 m/s^2, and
/// 379 s for a wreck left with a tenth of that thrust. Reaching 1800 s on
/// 166 km takes less than 0.21 m/s^2.
/// A moving target is met at its own velocity, so its leg is about as long as
/// one to a target at rest.
pub(super) const PREDICTION_CAP_SECONDS: f32 = 1800.0;

/// Predicted ticks one [`predict_flight_path`] pass advances a run. A pass runs
/// on each live fixed tick, or on each rendered frame while `Time<Virtual>` is
/// paused. A run flies its leg to the end, so it publishes
/// `leg ticks / PREDICTED_TICKS_PER_FIXED_TICK` passes after its seed: at
/// 64 Hz a 30 s leg after 16 fixed updates or paused frames, a 120 s leg after
/// 64. The shown path stays until the run replaces it. A measured 240-tick
/// pass exceeded the approved 1 ms per-pass bound, so the pass is 120 ticks. A
/// tumbling GOTO target in a well flown with the run raised the pass about
/// 40%, to a 311 us max on one pinned slower core of one host. That is not a
/// frame-budget guarantee: a loaded host measured passes over 1 ms with and
/// without the target.
const PREDICTED_TICKS_PER_FIXED_TICK: u32 = 120;

/// Predicted ticks between two regular points of a prediction.
const SAMPLE_TICKS: u32 = 8;

/// The path the player's autopilot will fly its GOTO, GotoPos or STOP leg on.
///
/// Flown ahead through the same autopilot step, actuator chain and avian
/// integration as the live ship, from the ship's state at its seed; see the
/// module docs for what the run cannot see. Runs from the seed to the
/// end of the leg: for a GOTO the last point is where the leg arrives. Present
/// only while such a leg flies a player ship with a live flight computer, a
/// live engine and a measured mass, and only while every well is at rest. A
/// docked player ship flies its leg only while it drives its measured
/// assembly, and the path is then the assembly's. Replaced by each finished
/// run; a new leg removes it at once.
#[derive(Component, Clone, Debug, Reflect)]
#[reflect(Component)]
pub struct FlightPrediction {
    /// The leg the path flies. A pass that finds this leg engaged and no run
    /// reseeds a run for it and keeps the path shown until the run replaces
    /// it, as it does for a published run; a Load puts the path back that
    /// way.
    pub action: AutopilotAction,
    /// The flown centre of mass, world space: the seed state first, then one
    /// point every [`Self::sample_interval`], and last the state the leg ends
    /// at, at [`Self::final_point_time`].
    pub points: Vec<Vec3>,
    /// The first point at or after the tick the leg starts braking. `None`
    /// when the leg does not brake.
    pub flip_index: Option<usize>,
    /// A `Time<Fixed>` elapsed time at or before now that the seed's age is
    /// kept from: the seed tick for a path this clock flew, the Load tick for
    /// a restored one. See [`Self::seed_age`].
    pub age_reference: Duration,
    /// The age of the seed state, `points[0]`, at [`Self::age_reference`]:
    /// zero for a path this clock flew, the saved age for a restored one.
    pub age_at_reference: Duration,
    /// Seconds between two regular points.
    pub sample_interval: f32,
    /// Seconds from the seed state to the last point: the predicted tick
    /// it was flown at, which is off the [`Self::sample_interval`] grid when
    /// the leg ends between two samples.
    pub final_point_time: f32,
    /// How the predicted leg ends.
    pub end: FlightPredictionEndType,
    /// The point [`Self::points`] follow, in the ship root's body frame: the
    /// root's centre of mass, or its docked assembly's while it drives one.
    /// The drawn line starts at this point on the rendered hull.
    pub flown_point: Vec3,
}

impl FlightPrediction {
    /// The `Time<Fixed>` time from the seed state, `points[0]`, to `now`.
    ///
    /// # Panics
    ///
    /// When `now` is before [`Self::age_reference`] (the fixed clock ran
    /// backwards) or the age overflows a [`Duration`].
    #[must_use]
    pub fn seed_age(&self, now: Duration) -> Duration {
        now.checked_sub(self.age_reference)
            .expect("the fixed clock runs forward from a predicted path's age reference")
            .checked_add(self.age_at_reference)
            .expect("a predicted path's seed age fits in a Duration")
    }
}

/// How a predicted leg ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FlightPredictionEndType {
    /// The leg arrives and the autopilot lets go.
    Completed,
    /// The leg arrives at a well body and the autopilot parks into ORBIT.
    ParkedIntoOrbit,
    /// The autopilot disengages before the leg arrives.
    Disengaged,
}

/// A [`FlightPrediction`] as a save keeps it. The seed is an age on the fixed
/// clock, so a Load on any fixed clock, even one that has run less than the
/// age, shows the same points ahead of the ship. The leg is the saved
/// autopilot order.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedFlightPrediction {
    /// See [`FlightPrediction::points`].
    pub points: Vec<Vec3>,
    /// See [`FlightPrediction::flip_index`].
    pub flip_index: Option<usize>,
    /// The `Time<Fixed>` time from the seed to the save.
    pub seed_age: Duration,
    /// See [`FlightPrediction::sample_interval`].
    pub sample_interval: f32,
    /// See [`FlightPrediction::final_point_time`].
    pub final_point_time: f32,
    /// See [`FlightPrediction::end`].
    pub end: FlightPredictionEndType,
    /// See [`FlightPrediction::flown_point`].
    pub flown_point: Vec3,
}

/// The predicted path of `ship` as a save keeps it: `None` when it shows none.
///
/// A run mid-leg keeps state a save does not write, so the save waits for the
/// frame its run publishes (or fails). Then the next pass seeds a new run from
/// the live ship in both the saved world and the loaded one; the world that
/// never saved reseeds there too, so the save changes nothing. While the
/// clocks are paused, the save also waits for the run the paused pass seeds on
/// the frozen tick, and for the pass to drop a path of another leg.
///
/// # Errors
///
/// Why the path cannot be saved yet.
pub fn save_flight_prediction(
    world: &World,
    ship: Entity,
) -> Result<Option<SavedFlightPrediction>, &'static str> {
    let now = world.resource::<Time<Fixed>>().elapsed();
    let run = world.get::<FlightPredictionRun>(ship);
    let published = world.get::<FlightPrediction>(ship);
    if run.is_some_and(|run| !run.points.is_empty()) {
        return Err("its predicted path is still being flown");
    }
    if world.resource::<Time<Virtual>>().is_paused()
        && run.is_some_and(|run| run.seed_time != now)
        && published.is_none_or(|path| !path.seed_age(now).is_zero())
    {
        return Err("its predicted path reseeds on the frozen tick");
    }
    let Some(path) = published else {
        return Ok(None);
    };
    if world
        .get::<Autopilot>(ship)
        .map(|autopilot| autopilot.action)
        != Some(path.action)
    {
        return Err("its predicted path flies another leg");
    }
    Ok(Some(SavedFlightPrediction {
        points: path.points.clone(),
        flip_index: path.flip_index,
        seed_age: path.seed_age(now),
        sample_interval: path.sample_interval,
        final_point_time: path.final_point_time,
        end: path.end,
        flown_point: path.flown_point,
    }))
}

/// Put the saved path of `ship` back, with its saved age at this fixed tick,
/// for the leg its restored [`Autopilot`] flies. Drops any run: the next pass
/// seeds one from the live ship, as it does after a run publishes.
///
/// # Panics
///
/// When `saved` is a path and `ship` has no autopilot.
pub fn restore_flight_prediction(
    world: &mut World,
    ship: Entity,
    saved: Option<&SavedFlightPrediction>,
) {
    let now = world.resource::<Time<Fixed>>().elapsed();
    let action = world
        .get::<Autopilot>(ship)
        .map(|autopilot| autopilot.action);
    let mut root = world.entity_mut(ship);
    root.remove::<(FlightPredictionRun, FlightPrediction)>();
    let Some(saved) = saved else {
        return;
    };
    root.insert(FlightPrediction {
        action: action.expect("a saved predicted path flies the saved autopilot order"),
        points: saved.points.clone(),
        flip_index: saved.flip_index,
        age_reference: now,
        age_at_reference: saved.seed_age,
        sample_interval: saved.sample_interval,
        final_point_time: saved.final_point_time,
        end: saved.end,
        flown_point: saved.flown_point,
    });
}

/// Reduce a polyline to at most `max` vertices, keeping its ends and its
/// sharpest bends: starting from the two ends, repeatedly keep the vertex that
/// lies furthest from the chord between its kept neighbours (top-N
/// Ramer-Douglas-Peucker). It works in world space, so the pick depends only
/// on the points: one path always draws one line, and the kept bends do not
/// change while a camera moves. A polyline already within `max` is returned
/// whole.
///
/// The drawn GOTO line on the Map and in the HUD both decimate a
/// [`FlightPrediction`] with it. A leg flown to its arrival has thousands of
/// points, so each span keeps its furthest vertex: a pick searches only the
/// two spans it splits.
pub fn decimate_path(points: &[Vec3], max: usize) -> Vec<Vec3> {
    if points.len() <= max.max(2) {
        return points.to_vec();
    }
    let furthest = |a: usize, b: usize| {
        let chord = points[b] - points[a];
        let length_squared = chord.length_squared();
        (a + 1..b)
            .map(|i| {
                let offset = points[i] - points[a];
                let deviation = if length_squared <= f32::EPSILON {
                    offset.length()
                } else {
                    offset
                        .reject_from_normalized(chord / length_squared.sqrt())
                        .length()
                };
                (i, deviation)
            })
            .max_by(|x, y| x.1.total_cmp(&y.1))
    };
    let mut kept = vec![0, points.len() - 1];
    // The furthest vertex of the span from `kept[k]` to `kept[k + 1]`.
    let mut spans = vec![furthest(0, points.len() - 1)];
    while kept.len() < max {
        let Some((span, index)) = spans
            .iter()
            .enumerate()
            .filter_map(|(span, pick)| pick.map(|pick| (span, pick)))
            .max_by(|x, y| x.1 .1.total_cmp(&y.1 .1))
            .map(|(span, (index, _))| (span, index))
        else {
            break;
        };
        kept.insert(span + 1, index);
        spans[span] = furthest(kept[span], index);
        spans.insert(span + 1, furthest(index, kept[span + 2]));
    }
    kept.into_iter().map(|i| points[i]).collect()
}

/// The player ship's prediction run. Each [`predict_flight_path`] pass advances
/// it until its leg ends and it is published as a [`FlightPrediction`]. A
/// published run stays with its points taken and its leg kept until the next
/// pass reseeds it: a reseed for the same leg keeps the published path visible
/// until the new run replaces it, and a different leg removes the path at
/// once. A failed run (non-finite, or past [`PREDICTION_CAP_SECONDS`]) instead
/// keeps empty points and no published path. Neither run reseeds for the same
/// leg on the frozen fixed tick.
#[derive(Component)]
pub(super) struct FlightPredictionRun {
    /// The leg the run was seeded for. A different engaged leg restarts it.
    action: AutopilotAction,
    /// The predicted autopilot.
    autopilot: Autopilot,
    /// The predicted mover.
    body: FlightBody,
    /// The motion the mover's next predicted step carries
    /// ([`PositionCarry`]).
    carry: Vec3,
    /// The predicted actuators.
    helm: FlightHelm,
    /// The mover's mass, for the impulses: the root's avian mass, or its
    /// docked assembly's.
    mass: ComputedMass,
    /// The leg's goal at the seed, then moved with the predicted target.
    target: Option<ArrivalTarget>,
    /// The GOTO target flown with the run; `None` for GotoPos, STOP and a
    /// target that avian does not move.
    target_motion: Option<TargetMotion>,
    /// The telemetry the last predicted tick published.
    telemetry: Option<ManeuverTelemetry>,
    /// The wells the autopilot reads, frozen at the seed.
    wells: Vec<WellSample>,
    /// The wells the gravity force system reads, frozen at the seed.
    gravity_wells: Vec<(Entity, Vec3, GravityWell)>,
    /// Every root of the mover the gravity force system pulls.
    pulled: Vec<PulledRoot>,
    /// The mover's resolved arrival margin.
    arrival_standoff: f32,
    /// The mover's resolved detour margin.
    avoid_margin: f32,
    /// The sized bodies the leg routes around, (centre, radius), frozen at the
    /// seed. A body that moves after the seed is not foreseen, like a moving
    /// target.
    bodies: Vec<(Vec3, f32)>,
    /// The hulls the leg routes around at the seed, (centre, radius,
    /// velocity). Each coasts on its seed velocity through the run
    /// ([`HullCoast::at`]): a hull is flown, so a later burn or turn of it
    /// shows in the next run, as a target's does.
    hulls: Vec<HullCoast>,
    /// The mover's cruise cap, engine units per second, when it wears one.
    cruise_cap: Option<f32>,
    /// What the mover is permitted to do.
    capabilities: ShipCapabilities,
    /// Predicted ticks flown.
    pub(super) ticks: u32,
    /// The first predicted tick whose state the leg brakes from.
    braking_tick: Option<u32>,
    /// The `Time<Fixed>` elapsed time of the seed state, the published
    /// [`FlightPrediction::age_reference`].
    seed_time: Duration,
    /// See [`FlightPrediction::flown_point`].
    flown_point: Vec3,
    /// See [`FlightPrediction::points`].
    pub(super) points: Vec<Vec3>,
}

/// A hull a predicted leg routes around, coasting on the velocity it had at
/// the seed.
#[derive(Clone, Copy, Debug)]
struct HullCoast {
    /// Its centre of mass at the seed.
    center: Vec3,
    /// Its containment radius.
    radius: f32,
    /// Its centre-of-mass velocity at the seed; zero for a static hull.
    velocity: Vec3,
}

impl HullCoast {
    /// Its (centre, radius) `elapsed` seconds after the seed.
    fn at(self, elapsed: f32) -> (Vec3, f32) {
        (self.center + self.velocity * elapsed, self.radius)
    }
}

/// One root of the mover that `gravity_well_system` pulls: the ship itself, or
/// each pulled root of its docked assembly. The system finds and applies each
/// root's pull at that root's centre of mass, with its own dominant well; on
/// a rigid assembly that is a push of the mass share and a torque about the
/// assembly's centre of mass.
#[derive(Clone)]
struct PulledRoot {
    /// The root's centre of mass in the mover's root frame.
    center_of_mass: Vec3,
    /// The root's mass over the mover's: exactly 1 for an undocked ship.
    share: f32,
    /// The well that owned the root's last predicted pull.
    dominant_well: Option<Entity>,
}

/// A GOTO target as avian moves it with no input: it coasts and tumbles. A
/// dynamic body feels avian's [`Gravity`] and, as [`GravityAffected`] without
/// a [`GravityWell`], the dominant-well pull at its centre of mass, as in
/// `gravity_well_system`; a kinematic body keeps its velocities.
///
/// It assumes a body with no damping, `GravityScale`, `LockedAxes` or speed
/// cap, and no contact or joint. A shown path does not foresee a later burn,
/// turn or collision of its target; the next run, seeded when it publishes,
/// starts from the target's new course.
/// `a_goto_to_a_coasting_target_is_predicted_along_the_target_flight` checks
/// the coast against flown paths.
#[derive(Clone, Copy)]
struct BallisticTarget {
    /// The avian `Position`, the body origin.
    position: Vec3,
    /// The avian `Rotation`.
    rotation: Quat,
    /// The avian `LinearVelocity`, the velocity of the centre of mass.
    velocity: Vec3,
    /// The avian `AngularVelocity`.
    angular_velocity: Vec3,
    /// The avian `ComputedAngularInertia`, for the gyroscopic motion.
    angular_inertia: ComputedAngularInertia,
    /// The avian `ComputedCenterOfMass`, which the body turns about.
    local_center_of_mass: Vec3,
    /// Forces act on the body: `RigidBody::Dynamic`.
    dynamic: bool,
    /// `gravity_well_system` pulls the body.
    feels_wells: bool,
    /// The well that owned the last pull.
    dominant_well: Option<Entity>,
    /// The motion the next predicted step carries ([`PositionCarry`]).
    carry: Vec3,
}

impl BallisticTarget {
    /// One fixed tick: the pull at the centre of mass as
    /// `gravity_well_system` finds it, then avian's `substeps` (count, substep
    /// duration) as [`step_flight_body`] integrates them, with no torque.
    fn step(
        &mut self,
        wells: &[(Entity, Vec3, GravityWell)],
        gravity: &GravitySettings,
        substeps: (u32, Duration),
        avian_gravity: Vec3,
        candidates: &mut Vec<(Entity, f32, Vec3)>,
        pulls: &mut Vec<(Entity, f32)>,
    ) {
        let mut linear_increment = Vec3::ZERO;
        if self.feels_wells {
            let pull = dominant_well_acceleration(
                self.position + self.rotation * self.local_center_of_mass,
                self.dominant_well,
                wells,
                gravity,
                candidates,
                pulls,
            );
            self.dominant_well = pull.map(|(well, _)| well);
            if let Some((_, acceleration)) = pull {
                linear_increment += acceleration;
            }
        }
        integrate_avian_substeps(
            (&mut self.position, &mut self.rotation, &mut self.carry),
            (&mut self.velocity, &mut self.angular_velocity),
            (linear_increment, Vec3::ZERO),
            (&self.angular_inertia, self.local_center_of_mass),
            self.dynamic,
            substeps,
            avian_gravity,
        );
    }

    /// The [`ArrivalTarget::goal`] `arrival_target` reads off this pose.
    fn goal(&self, anchor: ArrivalAnchorType) -> Vec3 {
        match anchor {
            ArrivalAnchorType::Origin => self.position,
            ArrivalAnchorType::CenterOfMass => {
                self.position + Rotation(self.rotation).mul_vec3(self.local_center_of_mass)
            }
        }
    }
}

/// The GOTO target flown with a prediction run.
#[derive(Clone, Copy)]
struct TargetMotion {
    /// The target at the predicted tick.
    predicted: BallisticTarget,
    /// Where the leg's [`ArrivalTarget::goal`] sits on the target.
    anchor: ArrivalAnchorType,
}

/// One fixed tick of the live chain after [`autopilot_step`] for a mover,
/// applied to `body` and `helm` in the live order: `rcs_burn_system`'s push,
/// the PD torque of every live flight computer, the well pull (the
/// acceleration and the angular acceleration of [`PulledRoot`]), every
/// thruster impulse, then avian's `substeps` (count, substep duration) of
/// semi-implicit Euler with gyroscopic motion, and its writeback about the
/// centre of mass, with `carry`, the motion the last writeback rounded away
/// (`PositionCarryPlugin`). `avian_gravity` is avian's global [`Gravity`]. A docked
/// driver's mover is its rigid assembly: `mass` and `body` are the
/// assembly's, and the helm is the driver's alone, as it is live.
///
/// The mirror follows the live f32 operation order and is checked against
/// flown COM positions with an explicit error bound. It assumes a ship root
/// with no `LockedAxes`, damping or `GravityScale`, as ships spawn today. A change to any of those systems, a ship root that gains
/// one of those components, or an avian upgrade must change this mirror with
/// it;
/// `flight_prediction_follows_the_flown_center_of_mass_within_one_unit` fails
/// when the two drift apart.
pub(super) fn step_flight_body(
    (body, carry): (&mut FlightBody, &mut Vec3),
    helm: &mut FlightHelm,
    mass: &ComputedMass,
    (well_pull, well_turn): (Vec3, Vec3),
    env: &FlightEnvironment,
    (substep_count, substep): (u32, Duration),
    avian_gravity: Vec3,
) {
    let settings = env.settings;
    let dt = env.dt;
    let rotation = Rotation(body.rotation);
    let inverse_inertia = body.angular_inertia.rotated(body.rotation).inverse();
    let mut linear_velocity = body.linear_velocity;
    let mut angular_velocity = body.angular_velocity;
    // `Forces::apply_linear_impulse`.
    let apply_linear_impulse = |velocity: &mut Vec3, impulse: Vec3| {
        if impulse != Vec3::ZERO {
            *velocity += Vec3::splat(mass.inverse()) * impulse;
        }
    };

    // rcs_burn_system.
    helm.rcs_budget.applied = 0.0;
    if dt > 0.0 {
        let command = helm.rcs_intent;
        if command == Vec3::ZERO {
            helm.rcs_budget.recover(dt, settings);
        } else {
            helm.rcs_budget.idle = 0.0;
            let root_mass = mass.value();
            if env.capabilities.rcs_enabled && root_mass.is_finite() && root_mass > 0.0 {
                if let Some(delta_v) = rcs_push(
                    command,
                    rotation,
                    &mut helm.rcs_budget,
                    settings.rcs_accel,
                    dt,
                ) {
                    apply_linear_impulse(&mut linear_velocity, delta_v * root_mass);
                }
            }
        }
    }

    // gravity_well_system, then the PD pass and its torque, which read the
    // velocity before the thruster impulses.
    let mut linear_increment = Vec3::ZERO;
    let mut angular_increment = Vec3::ZERO;
    if well_pull != Vec3::ZERO {
        linear_increment += well_pull;
    }
    if well_turn != Vec3::ZERO {
        angular_increment += well_turn;
    }
    let (principal, local_frame) = body
        .angular_inertia
        .principal_angular_inertia_with_local_frame();
    for controller in &helm.controllers {
        let Some(pd) = controller.live_pd else {
            continue;
        };
        let torque = compute_pd_torque(
            pd.frequency,
            pd.damping_ratio,
            pd.max_angular_acceleration,
            pd.sustained_angular_speed,
            body.rotation,
            controller.command,
            angular_velocity,
            principal,
            local_frame,
        );
        if torque != Vec3::ZERO {
            angular_increment += inverse_inertia * torque;
        }
    }

    // thruster_impulse_system.
    let center_of_mass = body.position + rotation * body.local_center_of_mass;
    for engine in &helm.engines {
        let Some(thrust_direction) = engine_direction(&rotation, &engine.mount) else {
            continue;
        };
        let thrust_impulse = thrust_direction * engine.magnitude * engine.input.clamp(0.0, 1.0);
        let world_point = body.position + rotation.mul_vec3(engine.mount.translation);
        apply_linear_impulse(&mut linear_velocity, thrust_impulse);
        let angular_impulse = (world_point - center_of_mass).cross(thrust_impulse);
        if angular_impulse != Vec3::ZERO {
            angular_velocity += inverse_inertia * angular_impulse;
        }
    }

    integrate_avian_substeps(
        (&mut body.position, &mut body.rotation, carry),
        (&mut linear_velocity, &mut angular_velocity),
        (linear_increment, angular_increment),
        (&body.angular_inertia, body.local_center_of_mass),
        true,
        (substep_count, substep),
        avian_gravity,
    );
    body.linear_velocity = linear_velocity;
    body.angular_velocity = angular_velocity;
    body.center_of_mass =
        Rotation(body.rotation).mul_vec3(body.local_center_of_mass) + body.position;
}

/// The well pull this tick on the mover `body` of `mass`, as
/// `gravity_well_system` applies it to each of `pulled`: the acceleration of
/// the mover's centre of mass and its angular acceleration about it. Moves
/// each root's dominant well on. An undocked ship is its own one root at its
/// centre of mass, so it takes its pull whole and no turn.
fn well_pull(
    body: &FlightBody,
    mass: f32,
    pulled: &mut [PulledRoot],
    wells: &[(Entity, Vec3, GravityWell)],
    gravity: &GravitySettings,
    (candidates, pulls): (&mut Vec<(Entity, f32, Vec3)>, &mut Vec<(Entity, f32)>),
) -> (Vec3, Vec3) {
    let rotation = Rotation(body.rotation);
    let mut acceleration = Vec3::ZERO;
    let mut torque = Vec3::ZERO;
    for root in pulled {
        let pull = dominant_well_acceleration(
            body.position + rotation.mul_vec3(root.center_of_mass),
            root.dominant_well,
            wells,
            gravity,
            candidates,
            pulls,
        );
        root.dominant_well = pull.map(|(well, _)| well);
        let Some((_, pull)) = pull else {
            continue;
        };
        let shared = pull * root.share;
        acceleration += shared;
        let arm = rotation.mul_vec3(root.center_of_mass - body.local_center_of_mass);
        torque += arm.cross(shared * mass);
    }
    let turn = if torque == Vec3::ZERO {
        Vec3::ZERO
    } else {
        body.angular_inertia.rotated(body.rotation).inverse() * torque
    };
    (acceleration, turn)
}

/// The rigid assembly a docked driver at `pose` flies, measured from its
/// roots' state now as `measure_docked_assemblies` measures it at the start
/// of the next tick, with its inertia in the driver's frame; then every root
/// of it the gravity force system pulls. `None` when it cannot be measured.
fn docked_assembly(
    connection: Entity,
    (position, rotation): (&Position, &Rotation),
    q_connections: &Query<(&DockingConnection, Option<&StationDock>)>,
    q_hubs: &Query<&StationDocks>,
    q_roots: &Query<(
        (
            &ComputedMass,
            &ComputedCenterOfMass,
            &ComputedAngularInertia,
        ),
        (&Position, &Rotation, &LinearVelocity),
        Option<&HullRadius>,
        (
            Option<&DominantWell>,
            Has<GravityAffected>,
            Has<GravityWell>,
        ),
    )>,
) -> Option<(DockedAssembly, Vec<PulledRoot>)> {
    let roots = assembly_roots(connection, q_connections, q_hubs)?;
    let readings = roots
        .iter()
        .map(|&root| {
            let (props, motion, radius, _) = q_roots.get(root).ok()?;
            Some(assembly_root(root, props, motion, radius))
        })
        .collect::<Option<Vec<_>>>()?;
    let assembly = measure_docked_assembly(&readings).ok()?;
    let inverse = rotation.0.inverse();
    let pulled = readings
        .iter()
        .filter_map(|&(root, root_mass, center, ..)| {
            let (.., (dominant, affected, is_well)) = q_roots.get(root).ok()?;
            (affected && !is_well).then(|| PulledRoot {
                center_of_mass: inverse * (center - position.0),
                share: root_mass / assembly.mass,
                dominant_well: dominant.map(|well| **well),
            })
        })
        .collect();
    Some((
        DockedAssembly {
            inertia: assembly.inertia.rotated(inverse),
            ..assembly
        },
        pulled,
    ))
}

/// avian 0.8's `pre_process_velocity_increments` with no damping, gravity
/// scale or locked axes, `integrate_velocities` and `integrate_positions` for
/// each of `substeps` (count, substep duration), then
/// `writeback_solver_bodies`, with `PositionCarryPlugin`'s carry into and
/// out of the step. The increments are accelerations; `avian_gravity`
/// is avian's global [`Gravity`]. A kinematic body (`dynamic` false) takes no
/// increment, gravity or gyroscopic motion and keeps its velocities.
fn integrate_avian_substeps(
    (position, rotation, carry): (&mut Vec3, &mut Quat, &mut Vec3),
    (linear_velocity, angular_velocity): (&mut Vec3, &mut Vec3),
    (mut linear_increment, mut angular_increment): (Vec3, Vec3),
    (angular_inertia, local_center_of_mass): (&ComputedAngularInertia, Vec3),
    dynamic: bool,
    (substep_count, substep): (u32, Duration),
    avian_gravity: Vec3,
) {
    let substep_secs = substep.as_secs_f32();
    let damping = 1.0 / (1.0 + substep_secs * 0.0);
    linear_increment += avian_gravity * 1.0;
    linear_increment *= substep_secs;
    angular_increment *= substep_secs;
    let gyroscopic = !angular_inertia.inverse().is_isotropic(1e-6);
    let start = Rotation(*rotation);
    // `PositionCarryPlugin` adds the motion the last step rounded away to
    // the solver body before the substeps.
    let mut delta_position = *carry;
    let mut delta_rotation = Rotation::IDENTITY;
    for _ in 0..substep_count {
        if dynamic {
            *linear_velocity *= damping;
            *angular_velocity *= damping;
            *linear_velocity += linear_increment;
            *angular_velocity += angular_increment;
            if gyroscopic {
                solve_gyroscopic_torque(
                    angular_velocity,
                    delta_rotation.0 * start.0,
                    angular_inertia,
                    substep_secs,
                );
            }
        }
        delta_position += *linear_velocity * substep_secs;
        delta_rotation.0 =
            Quat::from_scaled_axis(*angular_velocity * substep_secs) * delta_rotation.0;
    }
    let old_world_com = start * local_center_of_mass;
    let end = (delta_rotation * start).fast_renormalize();
    let new_world_com = end * local_center_of_mass;
    let motion = delta_position + (old_world_com - new_world_com);
    let start_position = *position;
    *position += motion;
    *carry = rounded_away(motion, start_position, *position);
    *rotation = end.0;
}

/// Advances the player ship's [`FlightPredictionRun`] by up to
/// [`PREDICTED_TICKS_PER_FIXED_TICK`] ticks and publishes it as a
/// [`FlightPrediction`] when its leg ends; seeds a run from the ship's state
/// when none is in progress for the engaged leg or the last one is published.
/// The published path stays until the next run for the same leg replaces it;
/// a different leg removes it at the reseed. A run that goes non-finite or
/// flies [`PREDICTION_CAP_SECONDS`] without its leg ending logs an error, keeps
/// a failed empty-points seed and removes the published path; so does a
/// moving well. Removes both when the ship leaves the scope
/// [`FlightPrediction`] documents.
///
/// Runs in `FixedPostUpdate` after avian's writeback, so the seed is the state
/// the next live tick starts from: this tick's pose, velocities, actuator
/// writes, RCS magazine, telemetry and dominant well. Also runs in
/// `PostUpdate` while `Time<Virtual>` is paused and no Load holds it, so a leg
/// ordered on the paused map is predicted from the frozen state, one run step
/// per frame. A published
/// run seeded on the frozen tick is not flown again until the fixed clock
/// advances: the paused frames would only repeat the same path or failure.
pub(super) fn predict_flight_path(
    mut commands: Commands,
    (time, substep_time, substep_count, avian_gravity): (
        Res<Time<Fixed>>,
        Res<Time<Substeps>>,
        Res<SubstepCount>,
        Res<Gravity>,
    ),
    (settings, gravity_settings): (Res<FlightSettings>, Res<GravitySettings>),
    mut q_ship: Query<
        (
            Entity,
            Option<&Autopilot>,
            (&Position, &Rotation, Option<&PositionCarry>),
            (&LinearVelocity, &AngularVelocity),
            (
                &ComputedMass,
                &ComputedAngularInertia,
                Option<&ComputedCenterOfMass>,
            ),
            (
                Option<&ManeuverTelemetry>,
                (Option<&FlightArrivalStandoff>, Option<&FlightAvoidMargin>),
                Option<&FlightCruiseCap>,
                Option<&HullRadius>,
            ),
            (&RcsBudget, Option<&RcsIntent>),
            (
                Option<&DominantWell>,
                Has<GravityAffected>,
                Has<GravityWell>,
                Option<&DockedShip>,
            ),
            (Option<&mut FlightPredictionRun>, Option<&FlightPrediction>),
        ),
        (With<PlayerSpaceshipMarker>, With<SpaceshipRootMarker>),
    >,
    (q_thruster, q_rotation_input, q_computer, q_capabilities): (
        HelmThrusterQuery,
        HelmControllerQuery,
        LiveFlightComputers,
        ShipCapabilityQuery,
    ),
    (q_target, q_wells, obstacles, q_gravity_wells, q_motion): (
        ArrivalTargetQuery,
        FlightWellQuery,
        LegObstacles,
        Query<(Entity, &Position, &GravityWell)>,
        Query<(
            (Option<&Position>, Option<&Rotation>, Option<&PositionCarry>),
            (Option<&LinearVelocity>, Option<&AngularVelocity>),
            (
                Option<&ComputedAngularInertia>,
                Option<&ComputedCenterOfMass>,
            ),
            Option<&RigidBody>,
            Option<&DominantWell>,
            Has<GravityAffected>,
            Has<GravityWell>,
        )>,
    ),
    // A docked driver's assembly, measured as `measure_docked_assemblies`
    // measures it, and each root's pull.
    (q_connections, q_hubs, q_roots): (
        Query<(&DockingConnection, Option<&StationDock>)>,
        Query<&StationDocks>,
        Query<(
            (
                &ComputedMass,
                &ComputedCenterOfMass,
                &ComputedAngularInertia,
            ),
            (&Position, &Rotation, &LinearVelocity),
            Option<&HullRadius>,
            (
                Option<&DominantWell>,
                Has<GravityAffected>,
                Has<GravityWell>,
            ),
        )>,
    ),
    // Ships whose failed prediction is already logged, so the error is said
    // once per leg, not at the fixed rate; then the scratch buffers of the
    // well pull and obstacle seeding.
    (mut failed, mut candidates, mut pulls, mut hulls, mut leg_scratch): (
        Local<EntityHashSet>,
        Local<Vec<(Entity, f32, Vec3)>>,
        Local<Vec<(Entity, f32)>>,
        Local<Vec<(Vec3, f32)>>,
        Local<(LegField, LegExclusion)>,
    ),
) {
    let dt = time.delta_secs();
    let substeps = (substep_count.0, substep_time.delta());
    let moving = |entity: Entity| {
        q_motion
            .get(entity)
            .is_ok_and(|(_, (linear, angular), ..)| {
                linear.is_some_and(|v| v.0 != Vec3::ZERO)
                    || angular.is_some_and(|w| w.0 != Vec3::ZERO)
            })
    };

    for (
        ship,
        autopilot,
        pose,
        velocities,
        (mass, angular_inertia, com),
        (telemetry, (standoff_override, avoid_margin), cruise_cap, hull_radius),
        (rcs_budget, rcs_intent),
        (dominant_well, gravity_affected, is_well, docked),
        (run, published),
    ) in &mut q_ship
    {
        let hide = |commands: &mut Commands| {
            if run.is_some() {
                commands.entity(ship).remove::<FlightPredictionRun>();
            }
            if published.is_some() {
                commands.entity(ship).remove::<FlightPrediction>();
            }
        };
        let autopilot = autopilot.filter(|autopilot| {
            matches!(
                autopilot.action,
                AutopilotAction::Goto { .. }
                    | AutopilotAction::GotoPos { .. }
                    | AutopilotAction::Stop
            )
        });
        // A docked root flies a leg only while it drives its pair, and then
        // flies the pair. A held root's leg is frozen until it drives again or
        // undocks, and an assembly that cannot be measured flies nothing:
        // `measure_docked_assemblies` logs that and the HUD's speed chip turns
        // to the danger tone.
        let assembly = match docked {
            None => Ok(None),
            Some(docked) if !docked.drives => Err(()),
            Some(docked) => docked_assembly(
                docked.connection,
                (pose.0, pose.1),
                &q_connections,
                &q_hubs,
                &q_roots,
            )
            .map(Some)
            .ok_or(()),
        };
        let Some((autopilot, assembly)) = autopilot.zip(assembly.ok()).filter(|(_, assembly)| {
            dt > 0.0
                && assembly
                    .as_ref()
                    .map_or(mass.value(), |(assembly, _)| assembly.mass)
                    > 0.0
        }) else {
            failed.remove(&ship);
            hide(&mut commands);
            continue;
        };
        let wells = well_samples(&q_wells, &q_target);
        let target = arrival_target(
            autopilot.action,
            &wells,
            &q_target,
            &gravity_settings,
            &settings,
        );
        // The GOTO target as avian moves it now.
        let target_body = match autopilot.action {
            AutopilotAction::Goto { target } => q_motion.get(target).ok().and_then(
                |(
                    (position, rotation, carry),
                    (velocity, angular_velocity),
                    (angular_inertia, com),
                    body,
                    dominant,
                    affected,
                    is_well,
                )| {
                    let body = body.filter(|body| !body.is_static())?;
                    let dynamic = body.is_dynamic();
                    let position = position?.0;
                    Some(BallisticTarget {
                        position,
                        carry: carry.map_or(Vec3::ZERO, |carry| carry.pending(position)),
                        rotation: rotation?.0,
                        velocity: velocity?.0,
                        angular_velocity: angular_velocity?.0,
                        angular_inertia: *angular_inertia?,
                        local_center_of_mass: com?.0,
                        dynamic,
                        feels_wells: dynamic && affected && !is_well,
                        dominant_well: dominant.map(|well| **well),
                    })
                },
            ),
            _ => None,
        };
        let gravity_wells: Vec<(Entity, Vec3, GravityWell)> = q_gravity_wells
            .iter()
            .map(|(well, position, data)| (well, position.0, data.clone()))
            .collect();
        let wells_move = gravity_wells.iter().any(|&(well, ..)| moving(well))
            || wells.iter().any(|sample| moving(sample.entity));
        let helm = flight_helm(
            ship,
            rcs_intent,
            rcs_budget,
            &q_thruster,
            &q_rotation_input,
            &q_computer,
        );
        let flies = helm.controllers.iter().any(|c| c.live_pd.is_some())
            && helm
                .engines
                .iter()
                .any(|engine| engine_direction(pose.1, &engine.mount).is_some());
        let goal_gone =
            matches!(autopilot.action, AutopilotAction::Goto { .. }) && target.is_none();
        if !flies || goal_gone {
            failed.remove(&ship);
            hide(&mut commands);
            continue;
        }
        // Every shipped well is static. One that moves is a body the run
        // cannot fly, and a path through frozen wells would be a lie.
        if wells_move {
            if failed.insert(ship) {
                error!(
                    "predict_flight_path: a gravity well near {ship:?} moves, which the \
                     prediction does not model; showing no predicted path"
                );
            }
            hide(&mut commands);
            continue;
        }

        let mut seeded = None;
        let run = match run {
            Some(run) if run.action == autopilot.action && !run.points.is_empty() => {
                run.into_inner()
            }
            stale => {
                // A Load restores the path without its run.
                let same_leg = stale
                    .as_ref()
                    .map(|run| run.action)
                    .or(published.map(|path| path.action))
                    == Some(autopilot.action);
                if same_leg
                    && (stale.as_ref().is_some_and(|run| {
                        run.points.is_empty() && run.seed_time == time.elapsed()
                    }) || published.is_some_and(|path| path.seed_age(time.elapsed()).is_zero()))
                {
                    continue;
                }
                // A different leg makes the published path a lie at once.
                if !same_leg && published.is_some() {
                    commands.entity(ship).remove::<FlightPrediction>();
                }
                let body = flight_body(
                    (pose.0, pose.1),
                    velocities,
                    (mass, angular_inertia),
                    com,
                    assembly.as_ref().map(|(assembly, _)| assembly),
                    hull_radius,
                );
                let flown_point = body.local_center_of_mass;
                let pulled = match &assembly {
                    None => (gravity_affected && !is_well)
                        .then(|| PulledRoot {
                            center_of_mass: body.local_center_of_mass,
                            share: 1.0,
                            dominant_well: dominant_well.map(|well| **well),
                        })
                        .into_iter()
                        .collect(),
                    Some((_, pulled)) => pulled.clone(),
                };
                let target_motion =
                    target_body
                        .zip(target.as_ref())
                        .map(|(body, goal)| TargetMotion {
                            predicted: body,
                            anchor: goal.anchor,
                        });
                // The same source and exclusion the live leg reads.
                let leg_field = if routes_around_bodies(autopilot.action) {
                    let (field, exclusion) = &mut *leg_scratch;
                    obstacles.fill_field(field);
                    obstacles.fill_exclusion(ship, leg_target(autopilot.action), exclusion);
                    (
                        kept_spheres(&field.bodies, exclusion),
                        field
                            .hulls
                            .iter()
                            .filter(|hull| exclusion.keeps(hull.entity))
                            .map(|hull| HullCoast {
                                center: hull.center,
                                radius: hull.radius,
                                velocity: hull.velocity.unwrap_or(Vec3::ZERO),
                            })
                            .collect(),
                    )
                } else {
                    (Vec::new(), Vec::new())
                };
                let seed = FlightPredictionRun {
                    action: autopilot.action,
                    autopilot: *autopilot,
                    points: vec![body.center_of_mass],
                    body,
                    // A docked mover is an assembly of bodies, each with its
                    // own carry: the mirror carries none.
                    carry: match (&assembly, pose.2) {
                        (None, Some(carry)) => carry.pending(pose.0 .0),
                        _ => Vec3::ZERO,
                    },
                    helm,
                    mass: assembly
                        .as_ref()
                        .map_or(*mass, |(assembly, _)| ComputedMass::new(assembly.mass)),
                    target,
                    target_motion,
                    telemetry: telemetry.copied(),
                    wells,
                    gravity_wells,
                    pulled,
                    arrival_standoff: resolved_arrival_standoff(standoff_override, &settings),
                    avoid_margin: resolved_avoid_margin(avoid_margin, &settings),
                    bodies: leg_field.0,
                    hulls: leg_field.1,
                    cruise_cap: cruise_cap.map(|cap| **cap),
                    capabilities: ship_capabilities(ship, &q_capabilities),
                    ticks: 0,
                    braking_tick: None,
                    seed_time: time.elapsed(),
                    flown_point,
                };
                match stale {
                    Some(stale) => {
                        let stale = stale.into_inner();
                        *stale = seed;
                        stale
                    }
                    None => seeded.insert(seed),
                }
            }
        };

        let cap_ticks = (PREDICTION_CAP_SECONDS / dt).round() as u32;
        let mut end = None;
        let mut finite = true;
        let mut capped = false;
        for _ in 0..PREDICTED_TICKS_PER_FIXED_TICK {
            if run.ticks >= cap_ticks {
                capped = true;
                break;
            }
            if let (Some(motion), Some(goal)) = (&run.target_motion, run.target.as_mut()) {
                goal.goal = motion.predicted.goal(motion.anchor);
                goal.velocity = motion.predicted.velocity;
            }
            let elapsed = run.ticks as f32 * dt;
            hulls.clear();
            for hull in &run.hulls {
                push_hull_spheres(
                    run.body.center_of_mass,
                    run.body.linear_velocity,
                    hull.at(elapsed),
                    hull.velocity,
                    &mut hulls,
                );
            }
            let env = FlightEnvironment {
                dt,
                settings: &settings,
                gravity: &gravity_settings,
                wells: &run.wells,
                arrival_standoff: run.arrival_standoff,
                avoid_margin: run.avoid_margin,
                bodies: &run.bodies,
                hulls: &hulls,
                cruise_cap: run.cruise_cap,
                capabilities: run.capabilities,
                // Only GOTO, GotoPos and STOP legs are predicted.
                dock: None,
                match_velocity: None,
                match_docked: false,
            };
            let step = autopilot_step(
                &mut run.autopilot,
                &run.body,
                &mut run.helm,
                run.target.as_ref(),
                run.telemetry.as_ref(),
                &env,
                None,
            );
            if let Some(ended) = step.end {
                end = Some(match ended {
                    AutopilotEndType::Completed => FlightPredictionEndType::Completed,
                    AutopilotEndType::ParkedIntoOrbit => FlightPredictionEndType::ParkedIntoOrbit,
                    AutopilotEndType::Disengaged(_) => FlightPredictionEndType::Disengaged,
                });
                break;
            }
            run.telemetry = step.telemetry;
            if run.braking_tick.is_none() && run.telemetry.is_some_and(|numbers| numbers.braking) {
                run.braking_tick = Some(run.ticks);
            }
            let pull = well_pull(
                &run.body,
                run.mass.value(),
                &mut run.pulled,
                &run.gravity_wells,
                &gravity_settings,
                (&mut candidates, &mut pulls),
            );
            step_flight_body(
                (&mut run.body, &mut run.carry),
                &mut run.helm,
                &run.mass,
                pull,
                &env,
                substeps,
                avian_gravity.0,
            );
            if let Some(motion) = run.target_motion.as_mut() {
                motion.predicted.step(
                    &run.gravity_wells,
                    &gravity_settings,
                    substeps,
                    avian_gravity.0,
                    &mut candidates,
                    &mut pulls,
                );
            }
            run.ticks += 1;
            finite = run.body.position.is_finite()
                && run.body.rotation.is_finite()
                && run.body.linear_velocity.is_finite()
                && run.body.angular_velocity.is_finite()
                && run.target_motion.as_ref().is_none_or(|motion| {
                    motion.predicted.position.is_finite()
                        && motion.predicted.rotation.is_finite()
                        && motion.predicted.velocity.is_finite()
                        && motion.predicted.angular_velocity.is_finite()
                });
            if !finite {
                break;
            }
            if run.ticks % SAMPLE_TICKS == 0 {
                run.points.push(run.body.center_of_mass);
            }
        }

        if !finite || capped {
            if failed.insert(ship) {
                if capped {
                    error!(
                        "predict_flight_path: the predicted {:?} leg of {ship:?} did not end in \
                         {PREDICTION_CAP_SECONDS} s; showing no predicted path",
                        run.action
                    );
                } else {
                    error!(
                        "predict_flight_path: the predicted flight of {ship:?} went non-finite \
                         {} ticks after its seed; showing no predicted path",
                        run.ticks
                    );
                }
            }
            run.points.clear();
            if let Some(seed) = seeded {
                commands.entity(ship).insert(seed);
            }
            commands.entity(ship).remove::<FlightPrediction>();
            continue;
        }
        let Some(end) = end else {
            if let Some(seed) = seeded {
                commands.entity(ship).insert(seed);
            }
            continue;
        };
        if run.ticks % SAMPLE_TICKS != 0 {
            run.points.push(run.body.center_of_mass);
        }
        let last = run.points.len() - 1;
        let prediction = FlightPrediction {
            action: run.action,
            points: std::mem::take(&mut run.points),
            flip_index: run
                .braking_tick
                .map(|tick| (tick.div_ceil(SAMPLE_TICKS) as usize).min(last)),
            age_reference: run.seed_time,
            age_at_reference: Duration::ZERO,
            sample_interval: SAMPLE_TICKS as f32 * dt,
            final_point_time: run.ticks as f32 * dt,
            end,
            flown_point: run.flown_point,
        };
        commands.entity(ship).insert(prediction);
        if let Some(seed) = seeded {
            commands.entity(ship).insert(seed);
        }
    }
}
