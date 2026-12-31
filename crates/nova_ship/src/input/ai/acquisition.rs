//! Who an AI ship fights: primary target selection over the relation model
//! ([`AITarget`]), the inbound-torpedo override the guns defend against
//! ([`AIPointDefenseTarget`]), and the mirror that publishes the AI's
//! engagement onto the shared combat components.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::{behavior::AI_ENGAGE_RANGE, threat::AI_THREAT_ATTACKER_DISCOUNT};
use crate::prelude::*;

/// The entity this AI ship currently fights - what every AI behavior system
/// aims, chases and shoots at. Written by `update_ai_target` from the
/// relation model; `None` means nothing hostile in acquisition range and in
/// line of sight, which `update_behavior_state` turns into `Idle`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct AITarget(pub Option<Entity>);

/// The ship this AI ship hunts ahead of every other hostile: an escort's
/// raider preys on the hauler it was spawned against. Inserted by whoever
/// owns the relationship (the open world's job spawn), never authored in
/// RON, like [`AIFollow`](super::AIFollow). An `Entity` does not survive a
/// freeze or a save, so the owner inserts it again on a thaw or a Load.
/// Read by `update_ai_target`: while the prey is a candidate this frame (in
/// sensor range, in sight, hostile, not neutralized) it is the pick unless a
/// candidate shot this ship within the threat memory; a ship without prey is
/// untouched.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct AIPrey(pub Entity);

/// Mirror the AI's engagement onto the shared combat components (deliberate-
/// radar AI parity): `CombatLock` = the point-defense override else the
/// primary target, refreshed every frame (the AI's own acquisition hygiene
/// replaces the player's validity/decay upkeep), and the stance is raised
/// while engaged - so the shared section-side weapons-safety gate never
/// silences a fighting AI, and the AI's guns go SAFE the moment it
/// disengages. Instant acquisition for AI is the accepted spec (the human
/// gesture is the deliberate part, not the machine's).
pub(super) fn mirror_ai_combat_state(
    mut commands: Commands,
    mut q_ships: Query<
        (
            Entity,
            &AITarget,
            &AIPointDefenseTarget,
            Option<&mut CombatLock>,
            Option<&mut WeaponsRaised>,
        ),
        With<AISpaceshipMarker>,
    >,
) {
    for (ship, target, pd_target, lock, raised) in &mut q_ships {
        let engaged = pd_target.0.or(target.0);
        let managed = lock.is_some();
        match lock {
            Some(mut lock) => {
                if lock.0 != engaged {
                    lock.0 = engaged;
                }
            }
            None => {
                commands.entity(ship).insert(CombatLock(engaged));
            }
        }
        let is_raised = engaged.is_some();
        match raised {
            Some(mut raised) => {
                raised.set_if_neq(WeaponsRaised(is_raised));
            }
            None => {
                commands.entity(ship).insert(WeaponsRaised(is_raised));
            }
        }
        // WeaponsHot itself is derived by the shared safety system; give the
        // ship the component so it becomes a MANAGED ship.
        if !managed {
            commands.entity(ship).insert(WeaponsHot::default());
        }
    }
}

/// What kind of body a target candidate is. Priority TIER, not a score tweak:
/// hostile ships always beat hostile torpedoes (the urgency flip for an
/// incoming torpedo is the point-defense).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum AITargetKind {
    Ship,
    Torpedo,
}

/// Switch hysteresis: the current target's distance is discounted by this
/// factor, so a rival has to be meaningfully closer (not a frame-noise
/// sliver) to steal the pick.
const AI_TARGET_HYSTERESIS_DISCOUNT: f32 = 0.8;

/// Choose the best target from `candidates`: highest priority tier first
/// ([`AITargetKind`] order), nearest within the tier, with the current
/// target's distance discounted by [`AI_TARGET_HYSTERESIS_DISCOUNT`] so the
/// pick does not flip-flop between two comparably distant hostiles, and the
/// ship that recently damaged me discounted by
/// [`AI_THREAT_ATTACKER_DISCOUNT`] so whoever is shooting me steals the
/// pick from comparably distant bystanders (the discounts stack). A ship
/// with `prey` ([`AIPrey`]) takes precedence over the scoring: the
/// candidate that recently damaged it, else its prey when a candidate, else
/// the scored pick. With no candidates the pick is `None`.
///
/// RANGE and LINE OF SIGHT are not asked here: the ship's own sensor pass
/// ([`SensorContacts`]) already answered both, with the same policy the
/// player's locks are held under, and a candidate that reaches this is one
/// this ship can see. Pure for unit testing.
fn pick_ai_target(
    own_anchor: Vec3,
    current: Option<Entity>,
    attacker: Option<Entity>,
    prey: Option<Entity>,
    candidates: impl Iterator<Item = (Entity, Vec3, AITargetKind)>,
) -> Option<Entity> {
    let scored: Vec<(Entity, AITargetKind, f32)> = candidates
        .filter_map(|(entity, position, kind)| {
            let mut distance = own_anchor.distance(position);
            if distance <= f32::EPSILON {
                return None;
            }
            if current == Some(entity) {
                distance *= AI_TARGET_HYSTERESIS_DISCOUNT;
            }
            if attacker == Some(entity) {
                distance *= AI_THREAT_ATTACKER_DISCOUNT;
            }
            Some((entity, kind, distance))
        })
        .collect();
    if prey.is_some() {
        let seen = |wanted: Option<Entity>| {
            wanted.filter(|wanted| scored.iter().any(|(entity, ..)| entity == wanted))
        };
        if let Some(pick) = seen(attacker).or_else(|| seen(prey)) {
            return Some(pick);
        }
    }
    scored
        .into_iter()
        .min_by(|(_, kind_a, dist_a), (_, kind_b, dist_b)| {
            kind_a.cmp(kind_b).then(dist_a.total_cmp(dist_b))
        })
        .map(|(entity, _, _)| entity)
}

/// How far past its engage range an alerted [`AIDetection`] keeps its contact.
/// The margin stops a contact at the edge from being lost and found again.
const AI_ALERT_RANGE_FACTOR: f32 = 1.25;

/// Acquire each AI ship's [`AITarget`] over the relation model: every hostile
/// ship or committed hostile torpedo its own sensor pass can see is a
/// candidate; [`pick_ai_target`] scores them. Runs first in the AI chain -
/// acquisition drives engagement, so a ship in `Idle` still scans.
///
/// Range, relation and line of sight all come off [`SensorContacts`], which
/// the shared pass published for this ship this frame. The pass asks this
/// ship's line only for an [`is_acquirable`](SensorContact::is_acquirable)
/// contact - the same filter as here - so a [`SightType::Clear`] here is the
/// ray any observer would cast. That is the player's
/// rule applied to the machine, out of ONE collection: a hostile behind an
/// asteroid or a planetoid ([`RadarOccluder`]) is not a candidate, so cover
/// works in both directions, and it has TEETH - a ship that loses its pick
/// behind a rock falls back through the behaviour FSM to its passive routine,
/// and re-acquires when the rock clears. Point defense is deliberately
/// untouched: an inbound torpedo is a thing to survive, not a thing to see,
/// and a ship that stops defending itself because a rock crossed the line
/// eats the torpedo.
///
/// A ship with an [`AIDetection`] also loses a contact that it has detected
/// past [`AI_ALERT_RANGE_FACTOR`] of its engage range, as if a rock covered it.
pub(super) fn update_ai_target(
    time: Res<Time>,
    mut q_spaceship: Query<
        (
            &SensorContacts,
            &AIThreat,
            Option<&AIPrey>,
            &mut AITarget,
            Has<AINonCombatant>,
            Has<DockedShip>,
            Option<&mut AIDetection>,
            Option<&AIEngageRange>,
        ),
        (With<SpaceshipRootMarker>, With<AISpaceshipMarker>),
    >,
) {
    for (contacts, threat, prey, mut target, non_combatant, docked, detection, range) in
        &mut q_spaceship
    {
        // A non-combatant never fights: keep its target clear so the behavior
        // FSM holds the passive routine. Cleared defensively in case the ship
        // was armed when it last acquired one (a future critical-damage path
        // could flip this flag mid-fight). A docked ship holds its fire the
        // same way until it undocks: a retaliation it recorded while docked
        // waits for the undock.
        if non_combatant || docked {
            if let Some(mut detection) = detection.filter(|detection| detection.contact.is_some()) {
                detection.clear();
            }
            if target.is_some() {
                **target = None;
            }
            continue;
        }
        let engage_range = range.map_or(AI_ENGAGE_RANGE, |range| range.0);
        let attacker = threat.recent_attacker();
        let candidates = contacts.iter().filter_map(|contact| {
            if !contact.is_acquirable() || contact.sight != SightType::Clear {
                return None;
            }
            let kind = if contact.is_ship {
                if let Some(detection) = detection.as_deref() {
                    let distance = contact.anchor.distance(contacts.origin);
                    let cannot_acquire = if detection.alerted() {
                        detection.contact != Some(contact.entity)
                            || distance > engage_range * AI_ALERT_RANGE_FACTOR
                    } else {
                        distance > engage_range
                    };
                    if cannot_acquire && attacker != Some(contact.entity) {
                        return None;
                    }
                }
                AITargetKind::Ship
            } else if contact.is_torpedo {
                AITargetKind::Torpedo
            } else {
                return None;
            };
            Some((contact.entity, contact.anchor, kind))
        });

        let next = pick_ai_target(
            contacts.origin,
            (**target).or_else(|| detection.as_deref().and_then(|detection| detection.contact)),
            attacker,
            prey.map(|prey| **prey),
            candidates,
        );
        let next = if let Some(mut detection) = detection {
            let ship =
                next.filter(|&entity| contacts.get(entity).is_some_and(|contact| contact.is_ship));
            let mut updated = *detection;
            let picked = if let Some(ship) = ship.filter(|&ship| attacker == Some(ship)) {
                updated.alert_on(ship);
                Some(ship)
            } else {
                updated.observe(ship, time.delta_secs())
            };
            detection.set_if_neq(updated);
            picked.or(next.filter(|_| ship.is_none()))
        } else {
            next
        };
        // Change-detection hygiene: only write on a real change. A dead or
        // out-of-range target clears here (the pick simply no longer finds
        // it), so consumers never chase a stale entity.
        if **target != next {
            **target = next;
        }
    }
}

/// The inbound torpedo this ship's guns are currently defending against. When
/// set, it OVERRIDES the primary [`AITarget`] for turret aim and fire - the
/// PDC role is the turrets' main purpose - while flight keeps chasing the
/// primary target. Written by `update_point_defense_target`.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct AIPointDefenseTarget(pub Option<Entity>);

/// Range (u) inside which an inbound hostile torpedo pulls the guns off the
/// primary target. Kept inside the default turret's fire gate
/// (muzzle_speed * lifetime * margin = 180 u) so a defending turret can
/// actually reach what it defends against, and moves with any lifetime change
/// - see AI_FIRE_RANGE_FACTOR in `guns.rs`.
///
/// It is also the ammunition knob. Point defense holds the trigger for one
/// full time of flight before the first rounds arrive, so rounds spent per
/// intercept are
/// `fire_rate * pd_range / (muzzle_speed + torpedo_speed)`: ~111 at 150 u
/// against a standard torpedo, where the shipped 400 u burned ~296 for the
/// same 2-round kill.
pub(crate) const AI_POINT_DEFENSE_RANGE: f32 = 150.0;

/// Per-ship override of the point-defense range: this ship's guns hold their
/// fire until an inbound hostile torpedo is inside THIS range instead of the
/// default [`AI_POINT_DEFENSE_RANGE`]. Author it SHORT to stage close-in
/// intercepts (a display scene that wants the kill to happen in frame, a
/// ship that conserves ammo); authoring it past the turret's own reach just
/// wastes the opening shots. Authored via `AIControllerConfig::pd_range`.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
pub struct AIPointDefenseRange(pub f32);

/// Choose the torpedo to defend against: ones hunting THIS ship outrank
/// ones hunting someone else (a tier, like the ship/torpedo target tiers),
/// nearest wins within a tier, nothing outside `pd_range` (the authored
/// [`AIPointDefenseRange`] or the [`AI_POINT_DEFENSE_RANGE`] default). Pure
/// for unit testing.
fn pick_point_defense_target(
    own_anchor: Vec3,
    candidates: impl Iterator<Item = (Entity, Vec3, bool)>,
    pd_range: f32,
) -> Option<Entity> {
    candidates
        .filter_map(|(entity, position, targeting_me)| {
            let distance = own_anchor.distance(position);
            if distance > pd_range || distance <= f32::EPSILON {
                return None;
            }
            // false < true, so invert: hunting-me sorts first.
            Some((entity, !targeting_me, distance))
        })
        .min_by(|(_, me_a, dist_a), (_, me_b, dist_b)| {
            me_a.cmp(me_b).then(dist_a.total_cmp(dist_b))
        })
        .map(|(entity, _, _)| entity)
}

/// Acquire each AI ship's [`AIPointDefenseTarget`]: hostile committed
/// torpedoes inside point-defense range, preferring ones whose
/// [`TorpedoTargetEntity`] is this ship. Runs right after primary
/// acquisition; the turret systems consume the override the same frame.
///
/// An [`AINonCombatant`] hull defends against nothing, exactly as it acquires
/// nothing above - point defense is a crew job, and a neutralized wreck has no
/// crew. Cleared rather than skipped so a ship neutralized mid-intercept drops
/// the torpedo it was tracking instead of holding a stale pick forever.
#[expect(
    clippy::type_complexity,
    reason = "one query term per point-defense target input"
)]
pub(super) fn update_point_defense_target(
    q_torpedoes: Query<
        (
            Entity,
            &Transform,
            Option<&Allegiance>,
            Option<&ProjectileOwner>,
            Option<&TorpedoTargetEntity>,
        ),
        (With<TorpedoProjectileMarker>, With<TorpedoTargetChosen>),
    >,
    q_terms: Query<HostilityTerms>,
    mut q_spaceship: Query<
        (
            Entity,
            &Transform,
            Option<&ComputedCenterOfMass>,
            &Allegiance,
            Option<&AIPointDefenseRange>,
            &mut AIPointDefenseTarget,
            Has<AINonCombatant>,
        ),
        (With<SpaceshipRootMarker>, With<AISpaceshipMarker>),
    >,
) {
    for (ship, transform, com, own_allegiance, pd_range, mut pd_target, non_combatant) in
        &mut q_spaceship
    {
        if non_combatant {
            if pd_target.is_some() {
                **pd_target = None;
            }
            continue;
        }
        let own_anchor = live_structure_anchor(transform, com);
        let own = ship_party(ship, Some(own_allegiance), &q_terms);
        let candidates = q_torpedoes.iter().filter_map(
            |(entity, t_transform, allegiance, owner, torpedo_target)| {
                let threat = projectile_party(entity, allegiance, owner, &q_terms);
                if ship_hostility(own, threat) != HostilityType::Hostile {
                    return None;
                }
                let targeting_me = torpedo_target.map(|t| **t) == Some(ship);
                Some((entity, t_transform.translation, targeting_me))
            },
        );

        let next = pick_point_defense_target(
            own_anchor,
            candidates,
            pd_range.map_or(AI_POINT_DEFENSE_RANGE, |range| range.0),
        );
        // Change-detection hygiene, and stale-entity safety as with AITarget.
        if **pd_target != next {
            **pd_target = next;
        }
    }
}

// Ch3's Lifeline convoy is the first content to put `Allegiance::Player` on
// an `AISpaceshipMarker` root - an AI-flown ship on the player's SIDE. These
// rigs prove the relation model treats it as a first-class combatant on both
// ends of acquisition, driven through the real systems (update_ai_target +
// update_behavior_state), never a hand-set target. The spawn-path half
// (authored config -> component, beating the marker's Enemy requirement
// default) is pinned in nova_scenario's
// `authored_allegiance_overrides_the_controller_default`.
