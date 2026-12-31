//! The behavior state machine: [`AIBehaviorState`] and the transition rules
//! that pick it each frame from target, threat, territorial [`AILeash`] and
//! the passive assignment ([`AIPatrolRoute`] / [`AIOrbitDirective`]).

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::{
    Cooldown, RailgunSectionMarker, SectionInactiveMarker, TorpedoSectionMarker,
    TurretSectionMarker, WasArmedCombatant,
};

#[cfg(test)]
use super::guns::{on_projectile_input, update_turret_target_input};
#[cfg(test)]
use super::maneuver::update_combat_flight;
use super::{
    maneuver::{ai_evade_direction, ai_evade_leg, ai_evade_leg_flown},
    threat::{AI_EVADE_LEGS, AI_THREAT_AIM_COS, AI_THREAT_AIM_RANGE},
};
use crate::prelude::*;

/// What an AI ship is currently doing - the state skeleton of the AI combat
/// arc. One state per ship root, driven by `update_behavior_state`; every AI
/// system gates its behavior on it.
///
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AIBehaviorState {
    /// Station-keeping: kill drift, hold position loosely, no fire.
    Idle,
    /// Fly the ship's [`AIPatrolRoute`] waypoint loop through the GOTO
    /// autopilot, holding each waypoint's stop on arrival; no fire.
    Patrol,
    /// Circle the [`AIOrbitDirective`]'s gravity well through the ORBIT
    /// autopilot; no fire. Passive like Patrol/Idle: combat pulls the ship
    /// out and calm returns it.
    Orbit,
    /// Chase and shoot the hostile - today's whole AI, and the default so
    /// an AI ship dropped into a fight behaves exactly as before the state
    /// machine existed.
    #[default]
    Engage,
    /// Under-fire jinking: timed maneuvers off the pursuit vector while the
    /// guns keep fighting, decaying back to `Engage`.
    Evade,
    /// Disarmed: run straight away from the hostile. The ship has no working
    /// weapon left, so it holds no fight; it stops running when the hostile
    /// is out of its sensors, and fights again if a weapon is repaired.
    Retreat,
}

impl AIBehaviorState {
    /// Whether this state runs the engage-style chase/aim/fire pipeline.
    /// `Evade` fights it too - the jink only swaps the flight direction,
    /// the guns stay on target. `Retreat` does not: it has nothing to fire.
    pub fn engages(&self) -> bool {
        matches!(self, Self::Engage | Self::Evade)
    }

    /// Whether this state runs a passive routine (no fire, autopilot-flown);
    /// the calm fallback states of [`next_behavior_state`].
    fn is_passive(&self) -> bool {
        matches!(self, Self::Idle | Self::Patrol | Self::Orbit)
    }
}

/// The waypoint loop an AI ship flies while nothing hostile is close enough
/// to fight. Present = the ship has a patrol assignment: the no-hostile
/// fallback state becomes `Patrol` instead of `Idle`
/// (`next_behavior_state`). Spawn-configured (scenario/editor); flown by
/// `update_passive_flight` through the real GOTO autopilot, leg by leg.
///
/// A waypoint with a stop is a timed hold: on arrival the ship station-keeps
/// there for the stop before it turns onto the next leg. Leaving `Patrol`
/// drops a running hold, so a ship that fought flies back to the waypoint it
/// was holding at and holds its whole stop again.
#[derive(Component, Debug, Clone, PartialEq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct AIPatrolRoute {
    /// The loop's waypoints, world coordinates. Legs shorter than the
    /// arrival radius (arrival_standoff + `AI_WAYPOINT_SLACK`) are all
    /// "arrived" at once and collapse into station keeping at the cluster.
    pub waypoints: Vec<Vec3>,
    /// Seconds held on station at each waypoint, in waypoint order. Empty is
    /// a route without stops. The spawn refuses a list of another length; a
    /// waypoint an inspector edit left without a stop holds none.
    pub stops: Vec<f32>,
    /// Index of the waypoint currently being flown to. Out-of-range values
    /// (both fields are inspector-editable) self-heal by wrapping.
    pub current: usize,
    /// The stop running at the current waypoint; `None` while a leg is flown.
    pub hold: Option<Cooldown>,
}

impl AIPatrolRoute {
    /// A route without stops, starting at its first waypoint.
    pub fn new(waypoints: Vec<Vec3>) -> Self {
        Self {
            waypoints,
            stops: Vec::new(),
            current: 0,
            hold: None,
        }
    }

    /// The stop at the current waypoint in seconds; zero without one.
    pub(crate) fn current_stop(&self) -> f32 {
        self.wrapped_current()
            .and_then(|current| self.stops.get(current).copied())
            .unwrap_or(0.0)
    }

    /// `current` wrapped into range; `None` for an empty route. An edited
    /// route (waypoints shrunk below `current`) must strand the patrol
    /// never, so out-of-range indices wrap instead of failing the lookup.
    fn wrapped_current(&self) -> Option<usize> {
        (!self.waypoints.is_empty()).then(|| self.current % self.waypoints.len())
    }

    /// The waypoint currently being flown to; `None` for an empty route.
    pub(crate) fn current_waypoint(&self) -> Option<Vec3> {
        Some(self.waypoints[self.wrapped_current()?])
    }

    /// Turn onto the next leg, wrapping - the route is a loop. Also snaps
    /// an out-of-range `current` back into range.
    pub(crate) fn advance(&mut self) {
        if let Some(current) = self.wrapped_current() {
            self.current = (current + 1) % self.waypoints.len();
        }
    }
}

/// Directs an AI ship to orbit a gravity well while nothing hostile is close
/// enough to fight. Present = the no-hostile fallback state becomes `Orbit`,
/// taking precedence over `Patrol` (`next_behavior_state`).
/// `update_passive_flight` resolves the target and keeps the ORBIT autopilot
/// engaged on it, mirroring how Patrol flies its GOTO legs. Spawn-configured
/// (scenario config); a target that resolves to no live well behaves like
/// Idle-without-a-STOP (the ship simply drifts) and is retried every calm
/// frame until a well answers.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
pub struct AIOrbitDirective {
    /// Which gravity well to circle.
    pub well: WellTargetType,
}

/// Fraction of the leash radius a PASSIVE leashed ship must be inside of
/// before it may engage again. The asymmetry is hysteresis: combat breaks off
/// strictly beyond the radius, but re-engagement needs the ship well back
/// inside - without the band, a hostile parked at the boundary makes the ship
/// ping-pong Engage/Patrol every crossing.
const LEASH_REENGAGE_FRACTION: f32 = 0.8;

/// Whether `distance` from the leash center exceeds the state-dependent
/// threshold: the full radius for combat states (break off), the tighter
/// re-engage band for passive ones (hold fire until well inside). Pure
/// for unit testing.
fn leash_exceeded(current: AIBehaviorState, distance: f32, leash: &AILeash) -> bool {
    let threshold = if current.is_passive() {
        leash.radius * LEASH_REENGAGE_FRACTION
    } else {
        leash.radius
    };
    distance > threshold
}

/// Territorial tether (round 3): a leashed ship abandons combat and returns
/// to its passive routine whenever it strays beyond `radius` of `center` -
/// the shakedown scavenger stays at the debris field instead of chasing
/// across the map. Being under fire overrides the leash (a ship dragged out
/// and shot may defend itself); the tether reasserts once the damage memory
/// fades.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct AILeash {
    /// World-space anchor (the patrol centroid, else the spawn position).
    pub center: Vec3,
    /// Distance from `center` beyond which combat breaks off.
    pub radius: f32,
}

/// Hostile-detection range (u): a passive ship (Idle/Patrol/Orbit) leaves
/// its routine and engages only when the acquired target is inside this range.
/// Acquisition itself scans out to the ship's own [`SensorRange`], so a
/// patrolling ship knows what is out there without aborting the patrol for it;
/// combat states keep holding on any acquired target, as before.
///
/// This is the APPROACH-LENGTH knob, not a reach knob: the gap between it and
/// the fire gate is how long a committed ship flies before it can shoot. The
/// 220 u of it is crossed at whatever speed the hull can still stop from
/// (`ai_radial_speed` in `maneuver.rs`), which is seconds on a picket and
/// tens of them on a barge. It has to come down with `projectile_lifetime` or
/// the approach stretches instead of the fight tightening (at the old 800 u
/// against a 180 u gate it was four times this). See AI_FIRE_RANGE_FACTOR in
/// `guns.rs` for the chain.
pub(super) const AI_ENGAGE_RANGE: f32 = 400.0;

/// Per-ship override of the hostile-detection range: a passive ship leaves
/// its routine for a hostile inside THIS range instead of the default
/// [`AI_ENGAGE_RANGE`]. The asymmetry is the point: a long-watch emplacement
/// (a torpedo battery parked outside everyone else's detection) authors it
/// wide and wakes for targets the targets themselves cannot be pulled
/// toward; a cowardly hauler could author it short and ignore a brawl the
/// default range would drag it into. The ship's [`SensorRange`] still caps
/// what can be seen at all. Authored via `AIControllerConfig::engage_range`.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
pub struct AIEngageRange(pub f32);

/// The skeleton's transitions: combat states need a hostile to fight - with
/// none acquired every state falls back to its passive routine (`Orbit` with
/// an orbit directive, else `Patrol` with a route, else `Idle`) - and a
/// hostile inside [`AI_ENGAGE_RANGE`] pulls the passive states into `Engage`.
/// One merely acquired further out does not abort the routine (detection
/// range) - unless it is shooting: a recent hostile hit interrupts the
/// routine at any acquired distance. Under threat, `Engage` breaks into
/// `Evade` (gated by the refractory cooldown and by having the authority to
/// jink at all), which decays back to `Engage` when its legs are flown or its
/// authority is gone. A `disarmed` ship goes to `Retreat` wherever an armed
/// one would fight; the leash and the arrival grace still come first. Pure for
/// unit testing.
fn next_behavior_state(
    current: AIBehaviorState,
    hostile_distance: Option<f32>,
    engage_range: f32,
    has_orbit: bool,
    has_route: bool,
    beyond_leash: bool,
    grace_held: bool,
    threat: ThreatSignals,
) -> AIBehaviorState {
    let passive = if has_orbit {
        AIBehaviorState::Orbit
    } else if has_route {
        AIBehaviorState::Patrol
    } else {
        AIBehaviorState::Idle
    };
    // The territorial tether: beyond the leash, combat breaks off and
    // passive states refuse to engage - the routine (patrol home) walks
    // the ship back inside. Recent damage overrides it: a ship dragged
    // out and shot defends itself until the memory fades.
    if beyond_leash && !threat.recently_damaged {
        return passive;
    }
    // The arrival grace: a telegraphed ship holds its routine until the timer
    // runs out. Damage overrides here too - and the ticking system makes that
    // override permanent by pinning the timer (a shot ship never calms back
    // into its entrance). UNCONDITIONAL on the current state on purpose:
    // `AIBehaviorState`'s default is Engage, so every graced scenario spawn
    // takes THIS return on its first behavior tick to land on its routine -
    // restricting it to passive states would silently break every real
    // telegraphed arrival ('s mutation probe).
    if grace_held && !threat.recently_damaged {
        return passive;
    }
    let Some(distance) = hostile_distance else {
        return passive;
    };
    if threat.disarmed {
        return if current.is_passive() && distance > engage_range && !threat.recently_damaged {
            passive
        } else {
            AIBehaviorState::Retreat
        };
    }
    match current {
        // A repaired weapon puts the ship back in the fight.
        AIBehaviorState::Retreat => AIBehaviorState::Engage,
        state if state.is_passive() && (distance <= engage_range || threat.recently_damaged) => {
            AIBehaviorState::Engage
        }
        state if state.is_passive() => passive,
        AIBehaviorState::Engage
            if threat.threatened() && threat.evade_ready && threat.can_evade =>
        {
            AIBehaviorState::Evade
        }
        // Out of legs, or out of the authority to fly one. A hull with its
        // drives shot off cannot jink, and leaving it in Evade would park it
        // on a leg it can never complete instead of fighting on.
        AIBehaviorState::Evade if threat.evade_expired || !threat.can_evade => {
            AIBehaviorState::Engage
        }
        // The remaining combat states hold; their exit triggers are not this
        // function's.
        state => state,
    }
}

/// The threat model's inputs to [`next_behavior_state`], gathered by
/// [`update_behavior_state`]. A struct (not bools in the signature) so the
/// call sites stay readable and the pure tests name what they assert.
#[derive(Debug, Clone, Copy, Default)]
struct ThreatSignals {
    /// A hostile hit landed within the memory window ([`AIThreat`]).
    recently_damaged: bool,
    /// The current target is inside [`AI_THREAT_AIM_RANGE`] holding its
    /// nose on me ([`AI_THREAT_AIM_COS`]).
    aimed_at: bool,
    /// The evade cooldown has elapsed ([`AIEvade`]).
    evade_ready: bool,
    /// The running evade cycle has flown all of its legs ([`AIEvade`]).
    evade_expired: bool,
    /// The hull has drive and attitude left to fly a jink leg with
    /// ([`FlightAuthority`]).
    can_evade: bool,
    /// Damage took the last working weapon of an armed ship
    /// ([`WasArmedCombatant`]).
    disarmed: bool,
}

impl ThreatSignals {
    /// The threat model proper: under fire, or under a hostile's guns.
    fn threatened(&self) -> bool {
        self.recently_damaged || self.aimed_at
    }
}

/// Drive each AI ship's [`AIBehaviorState`] from its [`AITarget`] and the
/// threat model ([`AIThreat`] + the aiming-at-me signal). Runs after
/// acquisition and before the behavior systems in the same frame so a
/// transition takes effect immediately (no one-frame stale-state window).
/// Also owns the threat and evade state: the damage memory and evade
/// cooldown tick every frame, the jink legs advance only while evading, and
/// the Evade edges arm them (a fresh stock of legs on entry, the refractory
/// cooldown on exit).
pub(super) fn update_behavior_state(
    time: Res<Time>,
    mut q_spaceship: Query<
        (
            &Transform,
            Option<&ComputedCenterOfMass>,
            &mut AIBehaviorState,
            &AITarget,
            &mut AIThreat,
            &mut AIEvade,
            // What the hull can still do, and how much of it is in the way:
            // both ends of a jink leg's plan.
            Option<&FlightAuthority>,
            Option<&HullRadius>,
            Has<AIOrbitDirective>,
            Has<AIPatrolRoute>,
            Option<&AILeash>,
            Option<&AIEngageRange>,
            Option<&mut AIEngageGrace>,
            (
                Has<WasArmedCombatant>,
                Has<AIFollow>,
                Option<&Children>,
                Option<&AIDetection>,
            ),
        ),
        With<AISpaceshipMarker>,
    >,
    q_weapon: Query<
        (),
        (
            Or<(
                With<TurretSectionMarker>,
                With<TorpedoSectionMarker>,
                With<RailgunSectionMarker>,
            )>,
            Without<SectionInactiveMarker>,
        ),
    >,
    q_target: Query<(&Transform, Option<&ComputedCenterOfMass>)>,
) {
    for (
        transform,
        com,
        mut state,
        target,
        mut threat,
        mut evade,
        authority,
        arm,
        has_orbit,
        has_route,
        leash,
        engage_range,
        mut grace,
        (was_armed, following, children, detection),
    ) in &mut q_spaceship
    {
        threat.damage_memory.tick(time.delta_secs());
        let grace_held = match grace.as_deref_mut() {
            Some(grace) => {
                grace.timer.tick(time.delta_secs());
                if threat.recently_damaged() && !grace.timer.ready() {
                    // Shot during the entrance: the courtesy is over for good.
                    // Burn the whole window now, so a ready cooldown can never
                    // hold again.
                    grace.timer.trigger_for(0.0);
                }
                !grace.timer.ready()
            }
            None => false,
        };
        evade.cooldown.tick(time.delta_secs());

        // The detection distance runs anchor to anchor - the same
        // live-structure vector the behavior systems fly and shoot along.
        let own_anchor = live_structure_anchor(transform, com);
        let target_info = (**target).and_then(|target| q_target.get(target).ok());
        let hostile_distance = target_info.map(|(t_transform, t_com)| {
            live_structure_anchor(t_transform, t_com).distance(own_anchor)
        });

        // One leg's plan for THIS hull, wanted twice below: to judge the leg
        // being flown, and to arm the first leg of a cycle that starts this
        // frame.
        let authority = authority.copied().unwrap_or_default();
        let leg = ai_evade_leg(arm.map_or(0.0, |radius| **radius), authority);
        // Where the ship stands relative to its target, which is the frame
        // a jink leg's displacement is measured in.
        let offset = target_info
            .map(|(t_transform, t_com)| own_anchor - live_structure_anchor(t_transform, t_com));
        if *state == AIBehaviorState::Evade {
            evade.leg_deadline.tick(time.delta_secs());
            // A leg ends on the clearance it ACHIEVED. The deadline is the
            // backstop for the hull that cannot make it, so a capital is
            // never parked on one leg for the whole fight.
            let flown = offset.is_some_and(|offset| {
                ai_evade_leg_flown(
                    offset - evade.leg_origin,
                    ai_evade_direction(-offset, evade.leg),
                    leg,
                )
            });
            if flown || evade.leg_deadline.ready() {
                evade.legs_left = evade.legs_left.saturating_sub(1);
                evade.leg = evade.leg.wrapping_add(1);
                evade.leg_deadline.trigger_for(leg.deadline);
                evade.leg_origin = offset.unwrap_or(evade.leg_origin);
            }
        }
        // Aiming-at-me: the hostile's hull forward held on my anchor inside
        // aim range. The hull axis is a cheap proxy for its guns (see
        // AI_THREAT_AIM_COS). Anchor to anchor, like every other AI vector.
        let aimed_at =
            target_info
                .zip(hostile_distance)
                .is_some_and(|((t_transform, t_com), distance)| {
                    distance <= AI_THREAT_AIM_RANGE
                        && (own_anchor - live_structure_anchor(t_transform, t_com))
                            .try_normalize()
                            .is_some_and(|bearing| {
                                t_transform.forward().dot(bearing) > AI_THREAT_AIM_COS
                            })
                });
        let signals = ThreatSignals {
            recently_damaged: threat.recently_damaged(),
            aimed_at,
            evade_ready: evade.cooldown.ready(),
            evade_expired: evade.legs_left == 0,
            can_evade: authority.linear_acceleration > 0.0 && authority.turn_rate > 0.0,
            disarmed: was_armed
                && !children
                    .is_some_and(|children| children.iter().any(|part| q_weapon.contains(part))),
        };

        let beyond_leash = leash
            .is_some_and(|leash| leash_exceeded(*state, own_anchor.distance(leash.center), leash));
        // A disarmed follower stays with its leader, which protects it better
        // than running alone; without a hostile it keeps its formation slot.
        let hostile_distance = hostile_distance.filter(|_| !(signals.disarmed && following));
        let next = next_behavior_state(
            *state,
            hostile_distance,
            engage_range.map_or(AI_ENGAGE_RANGE, |range| range.0),
            has_orbit,
            has_route,
            beyond_leash,
            grace_held,
            signals,
        );
        // A hidden contact keeps the observer alert, without an AITarget
        // for its guns or combat helm. The tether and grace still take precedence.
        let next = if hostile_distance.is_none()
            && !signals.disarmed
            && (!beyond_leash && !grace_held || signals.recently_damaged)
            && detection.is_some_and(AIDetection::alerted)
        {
            AIBehaviorState::Engage
        } else {
            next
        };
        // Change-detection hygiene: only write on a real transition.
        if *state != next {
            // The Evade edges arm the cycle: a fresh stock of legs and the
            // first leg's deadline on entry, and the refractory cooldown on
            // the exit of a cycle that was actually FLOWN.
            if next == AIBehaviorState::Evade {
                evade.legs_left = AI_EVADE_LEGS;
                evade.leg_deadline.trigger_for(leg.deadline);
                evade.leg_origin = offset.unwrap_or(Vec3::ZERO);
            }
            // `legs_left == 0` is the whole gate: the window is what the ship
            // OWES for a weave, so only a weave it got to fly can owe it. Every
            // other way out of Evade leaves the legs unflown - authority lost
            // to a drive hit, the leash breaking off the fight, a target gone
            // behind a rock for one frame - and arming it there charged the
            // ship for a jink it never made. The flicker is the one that shows:
            // a hostile skimming a rock edge drops out of the contact list and
            // comes back, and the hull it was evading spent its evade clock on
            // the blink.
            if *state == AIBehaviorState::Evade && evade.legs_left == 0 {
                // One leg's worth of fighting between weaves. The window has
                // to scale with the cycle or a hull whose legs take seconds
                // spends the whole fight weaving and its standoff orbit is
                // never seen; the constant is the floor under a hull whose
                // legs are quick.
                let floor = evade.cooldown.duration();
                evade.cooldown.trigger_for(leg.deadline.max(floor));
            }
            *state = next;
        }
    }
}

#[cfg(test)]
mod behavior_state_tests {
    use avian3d::collider_tree::ColliderTrees;
    use bevy::ecs::system::RunSystemOnce;
    use nova_gameplay::prelude::*;

    use super::*;

    /// No threat, evade ready: the baseline signals of a ship that has
    /// never been shot.
    fn calm() -> ThreatSignals {
        ThreatSignals {
            evade_ready: true,
            can_evade: true,
            ..default()
        }
    }

    /// The arrival grace: a graced passive ship refuses the engage pull with
    /// a hostile in range; damage overrides the grace; grace composes with
    /// the leash (passive either way).
    #[test]
    fn the_grace_holds_passive_and_damage_overrides_it() {
        use AIBehaviorState::*;
        let near = Some(100.0);

        // Graced, hostile in range: the routine holds.
        assert_eq!(
            next_behavior_state(
                Patrol,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                true,
                calm()
            ),
            Patrol
        );
        assert_eq!(
            next_behavior_state(
                Idle,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                true,
                calm()
            ),
            Idle
        );
        // Shot during the entrance: the grace yields NOW.
        let shot = ThreatSignals {
            recently_damaged: true,
            evade_ready: false,
            ..default()
        };
        assert_eq!(
            next_behavior_state(
                Patrol,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                true,
                shot
            ),
            Engage
        );
        // Grace + beyond-leash compose: passive, no double-engage path.
        assert_eq!(
            next_behavior_state(
                Patrol,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                true,
                true,
                calm()
            ),
            Patrol
        );
        // The LOAD-BEARING row: a graced ship in Engage demotes to its
        // routine - AIBehaviorState defaults to Engage, so every graced
        // scenario spawn's first tick IS this transition.
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                true,
                calm()
            ),
            Patrol
        );
        // Delivery guard: the same ungraced shape engages immediately.
        assert_eq!(
            next_behavior_state(
                Patrol,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                false,
                calm()
            ),
            Engage
        );
    }

    /// Leash hysteresis: combat breaks off strictly beyond the radius, but a
    /// passive ship only re-engages once well back inside the re-engage
    /// band - between the two thresholds an engaged ship keeps fighting and a
    /// passive one keeps walking home, so a hostile parked at the boundary
    /// cannot ping-pong the state.
    #[test]
    fn leash_hysteresis_uses_a_reengage_band() {
        use AIBehaviorState::*;
        let leash = AILeash {
            center: Vec3::ZERO,
            radius: 100.0,
        };
        // In the band (between 80 and 100): combat holds, passive holds.
        assert!(
            !leash_exceeded(Engage, 90.0, &leash),
            "combat holds in the band"
        );
        assert!(
            leash_exceeded(Patrol, 90.0, &leash),
            "passive holds fire in the band"
        );
        // Beyond the radius: everyone is out.
        assert!(leash_exceeded(Engage, 110.0, &leash));
        // Well inside: everyone is in.
        assert!(!leash_exceeded(Patrol, 70.0, &leash));
    }

    /// The territorial tether (playtest round 3): an engaged leashed ship
    /// beyond its radius breaks off to its passive routine, and a passive
    /// one beyond the leash refuses to engage - but recent damage
    /// overrides the tether (a dragged-out ship defends itself). Inside
    /// the leash everything behaves exactly as unleashed (delivery
    /// guard).
    #[test]
    fn the_leash_breaks_off_combat_beyond_its_radius() {
        use AIBehaviorState::*;
        let near = Some(100.0);

        // Engaged beyond the leash: back to the routine.
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                true,
                false,
                calm()
            ),
            Patrol
        );
        // Passive beyond the leash: refuses to engage a hostile in range.
        assert_eq!(
            next_behavior_state(
                Patrol,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                true,
                false,
                calm()
            ),
            Patrol
        );
        // Under fire the tether yields: the ship fights back.
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                true,
                false,
                ThreatSignals {
                    recently_damaged: true,
                    evade_ready: false,
                    ..Default::default()
                }
            ),
            Engage
        );
        // Delivery guard: INSIDE the leash the same engaged ship keeps
        // engaging - the tether only acts beyond the radius.
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                false,
                calm()
            ),
            Engage
        );
    }

    #[test]
    fn transitions_need_a_hostile_to_fight() {
        use AIBehaviorState::*;

        // No hostile: every state falls back to the passive routine - Idle
        // without a patrol assignment, Patrol with one.
        for state in [Idle, Patrol, Engage, Evade, Retreat] {
            assert_eq!(
                next_behavior_state(
                    state,
                    None,
                    AI_ENGAGE_RANGE,
                    false,
                    false,
                    false,
                    false,
                    calm()
                ),
                Idle,
                "from {state:?}"
            );
            assert_eq!(
                next_behavior_state(
                    state,
                    None,
                    AI_ENGAGE_RANGE,
                    false,
                    true,
                    false,
                    false,
                    calm()
                ),
                Patrol,
                "from {state:?}"
            );
        }
        // Hostile inside detection range: passive states engage, combat
        // states hold (their exit triggers are elsewhere).
        let near = Some(AI_ENGAGE_RANGE * 0.5);
        assert_eq!(
            next_behavior_state(
                Idle,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                calm()
            ),
            Engage
        );
        assert_eq!(
            next_behavior_state(
                Patrol,
                near,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                false,
                calm()
            ),
            Engage
        );
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                calm()
            ),
            Engage
        );
        assert_eq!(
            next_behavior_state(
                Evade,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                calm()
            ),
            Evade
        );
    }

    #[test]
    fn a_hostile_beyond_detection_range_does_not_abort_the_routine() {
        use AIBehaviorState::*;

        // Acquired (inside the 2000 m scan) but outside the 800 m detection
        // range: the passive states keep their routine...
        let far = Some(AI_ENGAGE_RANGE * 1.5);
        assert_eq!(
            next_behavior_state(
                Patrol,
                far,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                false,
                calm()
            ),
            Patrol
        );
        assert_eq!(
            next_behavior_state(
                Idle,
                far,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                calm()
            ),
            Idle
        );
        // ...while a combat state already on that target keeps fighting -
        // the detection range gates entry, not pursuit.
        assert_eq!(
            next_behavior_state(
                Engage,
                far,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                calm()
            ),
            Engage
        );
    }

    #[test]
    fn an_authored_engage_range_moves_the_detection_gate() {
        use AIBehaviorState::*;

        // The same hostile distance, two authored ranges: a long-watch ship
        // wakes for a target the default range ignores, and a short-range
        // one ignores a target the default would engage.
        let distance = Some(AI_ENGAGE_RANGE * 1.5);
        assert_eq!(
            next_behavior_state(
                Idle,
                distance,
                AI_ENGAGE_RANGE * 2.0,
                false,
                false,
                false,
                false,
                calm()
            ),
            Engage,
            "a widened range pulls the passive ship in from further out"
        );
        let close = Some(AI_ENGAGE_RANGE * 0.5);
        assert_eq!(
            next_behavior_state(
                Idle,
                close,
                AI_ENGAGE_RANGE * 0.25,
                false,
                false,
                false,
                false,
                calm()
            ),
            Idle,
            "a shortened range keeps the routine against a close hostile"
        );
    }

    #[test]
    fn threats_break_engage_into_evade_when_the_cooldown_allows() {
        use AIBehaviorState::*;

        let near = Some(AI_ENGAGE_RANGE * 0.5);
        // Either threat signal breaks Engage into Evade...
        let shot = ThreatSignals {
            recently_damaged: true,
            ..calm()
        };
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                shot
            ),
            Evade
        );
        let aimed = ThreatSignals {
            aimed_at: true,
            ..calm()
        };
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                aimed
            ),
            Evade
        );
        // ...but not during the refractory cooldown: threats between evade
        // cycles are fought through, or the standoff orbit never shows.
        let refractory = ThreatSignals {
            recently_damaged: true,
            aimed_at: true,
            evade_ready: false,
            ..default()
        };
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                refractory
            ),
            Engage
        );
    }

    #[test]
    fn evade_holds_until_its_cycle_expires_then_reengages() {
        use AIBehaviorState::*;

        let near = Some(AI_ENGAGE_RANGE * 0.5);
        // Mid-cycle, even with the threat gone: the cycle runs until its
        // legs are flown, not until the signal clears.
        assert_eq!(
            next_behavior_state(
                Evade,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                calm()
            ),
            Evade
        );
        // Expiry decays back to Engage even under an ongoing threat - the
        // cooldown (armed on exit) is what spaces the cycles.
        let expired_under_fire = ThreatSignals {
            recently_damaged: true,
            evade_expired: true,
            ..calm()
        };
        assert_eq!(
            next_behavior_state(
                Evade,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                expired_under_fire
            ),
            Engage
        );
    }

    #[test]
    fn a_hull_with_no_authority_left_never_jinks_and_never_sticks() {
        use AIBehaviorState::*;

        // A jink leg is a displacement the hull has to fly. With no drive or
        // no attitude left there is no leg, so the threat is fought through
        // instead of entered on - and a hull that loses its authority while
        // evading comes out rather than sitting on a leg it cannot complete.
        let near = Some(AI_ENGAGE_RANGE * 0.5);
        let crippled = ThreatSignals {
            recently_damaged: true,
            can_evade: false,
            ..calm()
        };
        assert_eq!(
            next_behavior_state(
                Engage,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                crippled
            ),
            Engage
        );
        assert_eq!(
            next_behavior_state(
                Evade,
                near,
                AI_ENGAGE_RANGE,
                false,
                false,
                false,
                false,
                crippled
            ),
            Engage
        );
    }

    #[test]
    fn getting_shot_interrupts_the_routine_beyond_detection_range() {
        use AIBehaviorState::*;

        // Acquired but outside detection range: a passive ship normally
        // keeps its routine (test above) - but not while taking fire.
        let far = Some(AI_ENGAGE_RANGE * 1.5);
        let shot = ThreatSignals {
            recently_damaged: true,
            ..calm()
        };
        assert_eq!(
            next_behavior_state(
                Patrol,
                far,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                false,
                shot
            ),
            Engage
        );
        assert_eq!(
            next_behavior_state(Idle, far, AI_ENGAGE_RANGE, false, false, false, false, shot),
            Engage
        );
        // Merely being aimed at from out there does not: the aim signal is
        // range-gated well inside detection range anyway.
        let aimed = ThreatSignals {
            aimed_at: true,
            ..calm()
        };
        assert_eq!(
            next_behavior_state(
                Patrol,
                far,
                AI_ENGAGE_RANGE,
                false,
                true,
                false,
                false,
                aimed
            ),
            Patrol
        );
    }

    #[test]
    fn an_orbit_directive_wins_the_passive_fallback() {
        use AIBehaviorState::*;

        // Precedence orbit > patrol > idle, from every state with no
        // hostile acquired.
        for state in [Idle, Patrol, Orbit, Engage, Evade, Retreat] {
            assert_eq!(
                next_behavior_state(
                    state,
                    None,
                    AI_ENGAGE_RANGE,
                    true,
                    true,
                    false,
                    false,
                    calm()
                ),
                Orbit,
                "orbit beats patrol from {state:?}"
            );
            assert_eq!(
                next_behavior_state(
                    state,
                    None,
                    AI_ENGAGE_RANGE,
                    true,
                    false,
                    false,
                    false,
                    calm()
                ),
                Orbit,
                "orbit without a route from {state:?}"
            );
        }
        // A far-off acquired hostile does not abort the orbit...
        let far = Some(AI_ENGAGE_RANGE * 1.5);
        assert_eq!(
            next_behavior_state(
                Orbit,
                far,
                AI_ENGAGE_RANGE,
                true,
                false,
                false,
                false,
                calm()
            ),
            Orbit
        );
        // ...one in detection range pulls it into combat, as does taking a
        // hit from further out.
        let near = Some(AI_ENGAGE_RANGE * 0.5);
        assert_eq!(
            next_behavior_state(
                Orbit,
                near,
                AI_ENGAGE_RANGE,
                true,
                false,
                false,
                false,
                calm()
            ),
            Engage
        );
        let shot = ThreatSignals {
            recently_damaged: true,
            ..calm()
        };
        assert_eq!(
            next_behavior_state(Orbit, far, AI_ENGAGE_RANGE, true, false, false, false, shot),
            Engage
        );
        // And calm returns the fight to the ring.
        assert_eq!(
            next_behavior_state(
                Engage,
                None,
                AI_ENGAGE_RANGE,
                true,
                false,
                false,
                false,
                calm()
            ),
            Orbit
        );
    }

    #[test]
    fn an_ai_ship_spawns_engaged_by_requirement() {
        // The default state preserves pre-state-machine behavior: an AI
        // ship dropped into a fight chases and shoots immediately.
        let mut world = crate::input::ai::ai_test_world();
        let ship = world.spawn(AISpaceshipMarker).id();
        assert_eq!(
            *world.entity(ship).get::<AIBehaviorState>().unwrap(),
            AIBehaviorState::Engage
        );
    }

    #[test]
    fn the_state_idles_without_a_target_and_reengages_with_one() {
        // Drive the real acquisition -> transition pipeline: no hostile in
        // range means no target means Idle; a hostile appearing re-engages.
        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<Time>();
        let ship = world
            .spawn((AISpaceshipMarker, RigidBody::Dynamic, Transform::default()))
            .id();

        crate::input::ai::sense_and_pick(&mut world);
        world.run_system_once(update_behavior_state).unwrap();
        assert_eq!(
            *world.entity(ship).get::<AIBehaviorState>().unwrap(),
            AIBehaviorState::Idle,
            "no hostile in the world: nothing to engage"
        );

        world.spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            RigidBody::Dynamic,
            Transform::from_translation(Vec3::new(100.0, 0.0, 0.0)),
        ));
        crate::input::ai::sense_and_pick(&mut world);
        world.run_system_once(update_behavior_state).unwrap();
        assert_eq!(
            *world.entity(ship).get::<AIBehaviorState>().unwrap(),
            AIBehaviorState::Engage,
            "a hostile appearing pulls Idle back into the fight"
        );
    }

    /// The refractory window is what a ship OWES for a weave it flew. A
    /// hostile skimming a rock edge drops out of the contact list for a frame
    /// and comes back; the hull evading it leaves Evade with every leg still
    /// unflown, and charging it the window there burned the evade clock on the
    /// blink - the jink it was mid-way through never happened and the next one
    /// was refused.
    #[test]
    fn an_evade_cut_short_with_its_legs_unflown_keeps_its_cooldown() {
        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<Time>();
        let ship = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                Transform::default(),
                FlightAuthority {
                    linear_acceleration: 20.0,
                    turn_rate: 1.0,
                    ..default()
                },
            ))
            .id();
        let hostile = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_translation(Vec3::new(100.0, 0.0, 0.0)),
            ))
            .id();

        // Shot at: Engage breaks into Evade and stocks a fresh cycle.
        world
            .entity_mut(ship)
            .get_mut::<AIThreat>()
            .unwrap()
            .record(Some(hostile));
        crate::input::ai::sense_and_pick(&mut world);
        world.run_system_once(update_behavior_state).unwrap();
        assert_eq!(
            *world.entity(ship).get::<AIBehaviorState>().unwrap(),
            AIBehaviorState::Evade,
            "delivery guard: a shot ship with the authority to jink evades"
        );
        assert_eq!(
            world.entity(ship).get::<AIEvade>().unwrap().legs_left,
            AI_EVADE_LEGS,
            "delivery guard: the cycle is stocked and none of it is flown"
        );

        // The target blinks out - cover, or a contact list that flickered -
        // and the state falls back to the routine with the cycle unflown.
        world.entity_mut(hostile).despawn();
        crate::input::ai::sense_and_pick(&mut world);
        world.run_system_once(update_behavior_state).unwrap();
        assert_ne!(
            *world.entity(ship).get::<AIBehaviorState>().unwrap(),
            AIBehaviorState::Evade,
            "delivery guard: losing the target leaves Evade"
        );
        assert!(
            world.entity(ship).get::<AIEvade>().unwrap().legs_left > 0,
            "delivery guard: the cycle was cut short, not flown out"
        );
        assert!(
            world
                .entity(ship)
                .get::<AIEvade>()
                .unwrap()
                .cooldown
                .ready(),
            "an evade nobody got to fly owes no refractory window"
        );
    }

    /// A non-combatant (the convoy hauler) never acquires a target even with
    /// a hostile point-blank, so it holds its passive routine instead of
    /// chasing. An armed ship in the same spot engages - the control.
    #[test]
    fn a_non_combatant_never_targets_or_engages() {
        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<Time>();

        // A hostile (player-marked) ship well inside acquisition range.
        world.spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            RigidBody::Dynamic,
            Transform::from_translation(Vec3::new(100.0, 0.0, 0.0)),
        ));

        let hauler = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                AINonCombatant,
                Transform::default(),
            ))
            .id();
        crate::input::ai::sense_and_pick(&mut world);
        world.run_system_once(update_behavior_state).unwrap();
        assert_eq!(
            *world.entity(hauler).get::<AITarget>().unwrap(),
            AITarget(None),
            "a non-combatant never acquires a target"
        );
        assert!(
            world
                .entity(hauler)
                .get::<AIBehaviorState>()
                .unwrap()
                .is_passive(),
            "so it holds its passive routine instead of engaging"
        );

        // Control: an ARMED ship (no tag) acquires the same hostile.
        let fighter = world
            .spawn((AISpaceshipMarker, RigidBody::Dynamic, Transform::default()))
            .id();
        crate::input::ai::sense_and_pick(&mut world);
        assert!(
            world.entity(fighter).get::<AITarget>().unwrap().is_some(),
            "an ordinary AI ship acquires the hostile the non-combatant ignored"
        );
    }

    #[test]
    fn idle_releases_the_helm_and_cuts_fire_and_aim() {
        // Flip a fully engaged ship to Idle with its target still present:
        // the helm goes back and every weapon actuator is explicitly
        // cleared, not left at its last value.
        let mut world = crate::input::ai::ai_test_world();
        // Empty collider trees for the fire gate's SpatialQuery: no
        // colliders means no occluders, which is this rig's intent.
        world.init_resource::<ColliderTrees>();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_translation(Vec3::new(100.0, 0.0, 0.0)),
            ))
            .id();
        let ship = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                AIBehaviorState::Idle,
                AITarget(Some(player)),
                Transform::default(),
                LinearVelocity(Vec3::ZERO),
            ))
            .id();
        world
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::MatchVelocity {
                velocity: Vec3::X * 10.0,
                facing: None,
                rcs: true,
            }));
        let turret = world
            .spawn((
                TurretSectionMarker,
                TurretSectionTargetInput(Some(Vec3::X)),
                TurretSectionTargetVelocity(Vec3::ZERO),
                TurretSectionAimPoint(None),
                TurretSectionConfigHelper(TurretSectionConfig::default()),
                TurretSectionInput(true),
                TurretSectionMuzzleEntity(Entity::PLACEHOLDER),
                ChildOf(ship),
            ))
            .id();

        world.run_system_once(update_combat_flight).unwrap();
        world.run_system_once(update_turret_target_input).unwrap();
        world.run_system_once(on_projectile_input).unwrap();

        assert!(
            world.entity(ship).get::<Autopilot>().is_none(),
            "Idle hands the helm back"
        );
        assert_eq!(
            **world
                .entity(turret)
                .get::<TurretSectionTargetInput>()
                .unwrap(),
            None,
            "Idle clears the turret aim"
        );
        assert!(
            !**world.entity(turret).get::<TurretSectionInput>().unwrap(),
            "Idle holds fire"
        );
    }

    /// A ship that lost its guns runs from a fight it would take, still obeys
    /// its leash and its arrival grace, and fights again after a repair.
    #[test]
    fn a_disarmed_ship_retreats_where_it_would_fight() {
        let near = Some(AI_ENGAGE_RANGE * 0.5);
        let disarmed = ThreatSignals {
            disarmed: true,
            ..Default::default()
        };
        let next = |current, distance, leash, grace, threat| {
            next_behavior_state(
                current,
                distance,
                AI_ENGAGE_RANGE,
                false,
                true,
                leash,
                grace,
                threat,
            )
        };
        for state in [
            AIBehaviorState::Engage,
            AIBehaviorState::Evade,
            AIBehaviorState::Patrol,
            AIBehaviorState::Retreat,
        ] {
            assert_eq!(
                next(state, near, false, false, disarmed),
                AIBehaviorState::Retreat,
                "from {state:?}"
            );
        }
        let far = Some(AI_ENGAGE_RANGE * 2.0);
        assert_eq!(
            next(AIBehaviorState::Patrol, far, false, false, disarmed),
            AIBehaviorState::Patrol,
            "a hostile out of engage range does not scare it off its route"
        );
        for (hostile, leash, grace) in [
            (near, true, false),
            (near, false, true),
            (None, false, false),
        ] {
            assert_eq!(
                next(AIBehaviorState::Retreat, hostile, leash, grace, disarmed),
                AIBehaviorState::Patrol
            );
        }
        assert_eq!(
            next(
                AIBehaviorState::Retreat,
                near,
                false,
                false,
                ThreatSignals::default()
            ),
            AIBehaviorState::Engage
        );
    }
}

#[cfg(test)]
mod engage_grace_tests {
    use core::time::Duration;

    use bevy::time::TimeUpdateStrategy;
    use nova_gameplay::prelude::*;

    use super::*;

    /// An app ticking the real behavior-state system on a manual clock
    /// (0.25s/update measured - the virtual-time clamp), with a hostile
    /// player well inside engage range.
    fn grace_app(grace: Option<f32>) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.5,
        )));
        app.add_systems(Update, update_behavior_state);
        let player = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_translation(Vec3::new(0.0, 0.0, -300.0)),
                LinearVelocity(Vec3::ZERO),
            ))
            .id();
        let mut ship = app.world_mut().spawn((
            AISpaceshipMarker,
            RigidBody::Dynamic,
            // The DEFAULT state (Engage) - the production spawn shape: the
            // grace's first job is demoting it onto the routine.
            AIBehaviorState::default(),
            AIPatrolRoute::new(vec![Vec3::ZERO, Vec3::X * 100.0]),
            AITarget(Some(player)),
            Transform::default(),
            LinearVelocity(Vec3::ZERO),
        ));
        if let Some(seconds) = grace {
            ship.insert(AIEngageGrace::new(seconds));
        }
        let ship = ship.id();
        (app, ship)
    }

    fn state(app: &mut App, ship: Entity) -> AIBehaviorState {
        *app.world().entity(ship).get::<AIBehaviorState>().unwrap()
    }

    /// A graced arrival holds its patrol with the player in plain range,
    /// then engages when the timer runs out. Delivery guard in the same
    /// test family: the ungraced twin engages on the first tick.
    #[test]
    fn a_graced_arrival_holds_its_routine_then_engages() {
        let (mut app, ship) = grace_app(Some(2.0));
        for _ in 0..4 {
            app.update();
        }
        assert_eq!(
            state(&mut app, ship),
            AIBehaviorState::Patrol,
            "inside the grace the entrance holds (player at 300u, engage \
             range 800u - only the grace explains the restraint)"
        );
        for _ in 0..12 {
            app.update();
        }
        assert_eq!(
            state(&mut app, ship),
            AIBehaviorState::Engage,
            "the grace ran out: the arrival goes hot"
        );

        let (mut app, ship) = grace_app(None);
        app.update();
        app.update();
        assert_eq!(
            state(&mut app, ship),
            AIBehaviorState::Engage,
            "delivery guard: without a grace the same shape engages at once"
        );
    }

    /// A side flip inside the grace is no shot: a Neutral arrival the world
    /// layer turns Enemy mid-grace (a civilization the player turned Enemy
    /// streams its ships in on the seed's side first) keeps holding its
    /// routine until the timer runs out, then engages.
    #[test]
    fn a_side_flip_inside_the_grace_holds_until_the_timer_runs_out() {
        let (mut app, ship) = grace_app(Some(2.0));
        app.world_mut().entity_mut(ship).insert(Allegiance::Neutral);
        app.update();
        assert_eq!(state(&mut app, ship), AIBehaviorState::Patrol);

        app.world_mut().entity_mut(ship).insert(Allegiance::Enemy);
        for _ in 0..2 {
            app.update();
        }
        assert_eq!(
            state(&mut app, ship),
            AIBehaviorState::Patrol,
            "the flip to Enemy inside the grace holds the entrance like a seeded Enemy's"
        );
        for _ in 0..12 {
            app.update();
        }
        assert_eq!(
            state(&mut app, ship),
            AIBehaviorState::Engage,
            "the grace ran out: the flipped arrival goes hot"
        );
    }

    /// Shot during the entrance: the ship engages NOW and the grace never
    /// holds again (the timer is pinned to finished).
    #[test]
    fn damage_ends_the_grace_immediately_and_permanently() {
        let (mut app, ship) = grace_app(Some(30.0));
        app.update();
        assert_eq!(state(&mut app, ship), AIBehaviorState::Patrol);

        app.world_mut()
            .entity_mut(ship)
            .get_mut::<AIThreat>()
            .unwrap()
            .record(None);
        app.update();
        assert_eq!(
            state(&mut app, ship),
            AIBehaviorState::Engage,
            "a shot telegraphed ship goes hot immediately"
        );
        assert!(
            app.world()
                .entity(ship)
                .get::<AIEngageGrace>()
                .unwrap()
                .timer
                .ready(),
            "the grace is pinned ready - it can never re-hold"
        );
    }

    /// Point defense ignores the grace: a graced ship still swats inbound
    /// ordnance (the PD path bypasses behavior states by design).
    #[test]
    fn point_defense_fires_through_the_grace() {
        use avian3d::collider_tree::ColliderTrees;
        use bevy::ecs::system::RunSystemOnce;

        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<ColliderTrees>();
        let torpedo = world
            .spawn((Transform::from_translation(Vec3::new(0.0, 0.0, -100.0)),))
            .id();
        let ship = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                AIBehaviorState::Patrol,
                AIEngageGrace::new(30.0),
                AITarget(None),
                AIPointDefenseTarget(Some(torpedo)),
                Transform::default(),
                LinearVelocity(Vec3::ZERO),
            ))
            .id();
        let muzzle = world
            .spawn((TurretSectionBarrelMuzzleMarker, GlobalTransform::IDENTITY))
            .id();
        let turret = world
            .spawn((
                TurretSectionMarker,
                TurretSectionTargetInput(None),
                TurretSectionTargetVelocity(Vec3::ZERO),
                TurretSectionAimPoint(None),
                TurretSectionConfigHelper(TurretSectionConfig::default()),
                TurretSectionInput(false),
                TurretSectionMuzzleEntity(muzzle),
                ChildOf(ship),
            ))
            .id();

        world.run_system_once(on_projectile_input).unwrap();
        assert!(
            **world.entity(turret).get::<TurretSectionInput>().unwrap(),
            "a graced ship still point-defends (defending bypasses state)"
        );
    }
}
