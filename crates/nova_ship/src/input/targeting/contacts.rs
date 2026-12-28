//! Per-frame lock upkeep: validate and drop the held locks (naming the branch
//! that dropped one), rank the hostile [`ThreatContacts`] for the edge arrows,
//! and accumulate the [`LockFocus`] dwell.
//!
//! WHAT the ship can see is not decided here. The one sensor pass in
//! [`sensing`](super::sensing) publishes that, and this reads it - so the
//! locks, the radar picker and an AI picket beside the player cannot disagree
//! about the same sighting.

use avian3d::prelude::RigidBody;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use crate::prelude::*;

/// Seconds of continuous lock on the same target before the component layer
/// unlocks (the WoT-style aim-in dwell).
pub(super) const FOCUS_TIME: f32 = 1.5;

/// Focus: how long the COMBAT lock has been held on the same target.
/// Component fine-locking unlocks at `FOCUS_TIME`; the HUD renders the
/// fill fraction while it accumulates. On the player ship root; the
/// provisional radar candidate never touches it - only a committed lock
/// accrues dwell.
#[derive(Component, Debug, Clone, PartialEq, Default, Reflect)]
#[reflect(Component)]
pub struct LockFocus {
    /// The target the timer is accumulating on (mirrors the combat lock).
    pub target: Option<Entity>,
    /// Continuous seconds the lock has stayed on `target`.
    pub seconds: f32,
}

impl LockFocus {
    /// Focus completion in [0, 1], for the HUD meter.
    pub fn fraction(&self) -> f32 {
        (self.seconds / FOCUS_TIME).clamp(0.0, 1.0)
    }

    /// Whether the component layer is unlocked for `target`.
    pub fn focused_on(&self, target: Entity) -> bool {
        self.target == Some(target) && self.seconds >= FOCUS_TIME
    }
}

/// How many hostile contacts the threat tracker keeps for the edge
/// indicators. A feel knob; more would clutter the HUD.
const TARGET_CANDIDATE_COUNT: usize = 5;

/// Per-frame lock upkeep, always on: hold the LOCKS only while their targets
/// stay in sight (death/despawn, range and cover clear them), give an empty
/// travel lock to an engaged GOTO's target in sight, clear the combat lock
/// when a hostile target turns non-hostile, and maintain the ranked hostile
/// [`ThreatContacts`] for the edge indicators.
///
/// A lock does NOT time out. It is held until the world takes it or the
/// player taps it away: a pilot who locks a hostile and then flies for a
/// minute still has the hostile locked.
#[expect(
    clippy::type_complexity,
    reason = "one query term per contact and lock input"
)]
pub(super) fn update_contacts_and_locks(
    look_ray: ActiveLookRay,
    q_flipped: Query<(), Changed<Allegiance>>,
    q_allegiances: Query<&Allegiance>,
    q_bodies: Query<(), With<RigidBody>>,
    mut dropped: MessageWriter<CombatLockDropped>,
    mut spaceship: Query<
        (
            &Transform,
            Option<&Allegiance>,
            &SensorContacts,
            &mut TravelLock,
            &mut CombatLock,
            &mut ThreatContacts,
            Option<&Autopilot>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    for (transform, ship_allegiance, contacts, mut travel, mut combat, mut threats, autopilot) in
        &mut spaceship
    {
        let origin = contacts.origin;

        // BOTH slots need the line. A lock is a radio link either way: the
        // travel designation used to ride through cover on the reading that a
        // place you were shown stays shown, and the two slots behaving
        // differently under the same rock is exactly the inconsistency the one
        // sensor pass exists to retire. Neither re-locks on its own when the
        // line clears - a fresh dwell is what takes a lock - except that an
        // empty travel lock goes to an engaged GOTO's target the frame it is
        // in sight, with no dwell: a Map GOTO set beyond sensor range is locked
        // for DOCK when the ship closes. A lock held on another body stays.
        let travel_now = travel
            .0
            .filter(|target| contacts.in_sight(*target))
            .or_else(|| match autopilot {
                Some(Autopilot {
                    action: AutopilotAction::Goto { target },
                    ..
                }) if contacts.in_sight(*target) => Some(*target),
                _ => None,
            });
        if travel.0 != travel_now {
            travel.0 = travel_now;
        }
        let mut combat_now = combat.0.filter(|target| contacts.in_sight(*target));
        // Name the branch that let go, rather than leaving the owner (and any
        // future investigation) to infer it from the wreckage - and name it off
        // the pass that made the decision, so the log cannot disagree with the
        // gate. Seen but out of sight is COVER; gone from the sensor pass while
        // still a body is RANGE; not a body at all is GONE.
        if let (Some(target), None) = (combat.0, combat_now) {
            let reason = match contacts.get(target) {
                Some(_) => CombatLockDrop::Occluded,
                None if q_bodies.get(target).is_ok() => CombatLockDrop::OutOfRange,
                None => CombatLockDrop::TargetGone,
            };
            report_combat_lock_drop(&mut dropped, target, reason);
        }

        // A hostile combat target FLIPPING to non-hostile clears the lock (a
        // scripted surrender must not keep the guns hot); a deliberate lock
        // on an always-neutral body is untouched - only a CHANGE trips this.
        let before_flip = combat_now;
        combat_now = combat_now.filter(|target| {
            !(q_flipped.get(*target).is_ok()
                && hostility(ship_allegiance, q_allegiances.get(*target).ok())
                    != HostilityType::Hostile)
        });
        if let (Some(target), None) = (before_flip, combat_now) {
            report_combat_lock_drop(&mut dropped, target, CombatLockDrop::AllegianceFlip);
        }

        if combat.0 != combat_now {
            combat.0 = combat_now;
        }

        // The threat set: hostile combat targets ranked toward the look ray
        // (ship-forward fallback keeps the arrows meaningful rig-less).
        let aim = look_ray
            .direction()
            .unwrap_or_else(|| (transform.rotation * Vec3::NEG_Z).normalize());
        let ranked = rank_combat_targets(
            origin,
            aim,
            contacts
                .iter()
                .filter(|contact| {
                    contact.is_hostile()
                        && contact.is_combat_target()
                        && contact.sight == SightType::Clear
                        && !contact.neutralized
                })
                .map(|contact| (contact.entity, contact.anchor)),
        );
        let entries = maintain_contacts(&ranked, combat.0);
        if threats.entries != entries {
            threats.entries = entries;
        }
    }
}

/// Announce a combat-lock drop: one `debug!` line naming the branch, and the
/// [`CombatLockDropped`] message for any cue that wants to react. The log is
/// the point - "why did my lock let go?" was unanswerable from a shipped run
/// before.
fn report_combat_lock_drop(
    dropped: &mut MessageWriter<CombatLockDropped>,
    target: Entity,
    reason: CombatLockDrop,
) {
    debug!("combat lock dropped: target {target} - {reason:?}");
    dropped.write(CombatLockDropped { target, reason });
}

/// Rank the lockable hostile COMBAT targets (ships + committed torpedoes) for
/// the threat set: nearest the look ray first (largest cosine), distance as
/// the tie-breaker. Not cone-gated - a hostile behind the player is still
/// tracked (the edge-indicator overlay points at it).
///
/// Pure and camera/physics-free so the ranking rule can be unit-tested.
fn rank_combat_targets(
    origin: Vec3,
    aim: Vec3,
    targets: impl Iterator<Item = (Entity, Vec3)>,
) -> Vec<Entity> {
    let mut scored: Vec<(Entity, f32, f32)> = targets
        .filter_map(|(entity, position)| {
            let to_ship = position - origin;
            let distance = to_ship.length();
            (distance > f32::EPSILON).then(|| (entity, to_ship.normalize().dot(aim), distance))
        })
        .collect();
    scored.sort_by(|(_, cos_a, dist_a), (_, cos_b, dist_b)| {
        cos_b.total_cmp(cos_a).then(dist_a.total_cmp(dist_b))
    });
    scored.into_iter().map(|(entity, ..)| entity).collect()
}

/// Compose the threat entries: the top [`TARGET_CANDIDATE_COUNT`] by rank,
/// with the combat lock kept a member while it is still ranked (the arrow to
/// your own target must never vanish).
fn maintain_contacts(ranked: &[Entity], combat_lock: Option<Entity>) -> Vec<Entity> {
    let mut entries: Vec<Entity> = ranked
        .iter()
        .copied()
        .take(TARGET_CANDIDATE_COUNT)
        .collect();
    if let Some(lock) = combat_lock {
        if ranked.contains(&lock) && !entries.contains(&lock) {
            entries.pop();
            entries.push(lock);
        }
    }
    entries
}

/// Accumulate focus while the COMBAT lock stays on one target; any change
/// (new target or lock lost) restarts the dwell from zero. Generic over any
/// ship carrying the components (AI parity).
pub(super) fn tick_lock_focus(time: Res<Time>, mut q_ships: Query<(&CombatLock, &mut LockFocus)>) {
    for (lock, mut focus) in &mut q_ships {
        if focus.target != lock.0 {
            focus.target = lock.0;
            focus.seconds = 0.0;
            continue;
        }
        if focus.target.is_some() {
            focus.seconds += time.delta_secs();
        }
    }
}
