//! AI torpedo launches: the per-ship/target in-flight limit, the launch
//! envelope (range band plus rough alignment), and the launch-time target write.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::Meters;
use nova_gameplay::prelude::*;

use super::{guns::ai_line_of_fire_blocked, maneuver::ai_target_anchor};
use crate::prelude::*;

/// Outer edge of the launch envelope. Beyond detection range
/// (AI_ENGAGE_RANGE) but well inside the AI sensor reach
/// (AI_SENSOR_RANGE), so a launch can open the approach on a fight the
/// ship is already committing to. Playtest knob.
///
/// Public because the balance audit's threat envelope IS this number: a copy
/// there would drift from the range the AI actually launches at.
pub const AI_TORPEDO_MAX_RANGE: Meters = Meters(10_000.0);
/// Tactical margin at the inner edge of the envelope, as a multiple of the
/// bay's configured blast radius: a point-blank launch detonates inside the
/// shooter's own blast, which damages everything it reaches. The factor keeps
/// the detonation point - the target - clear of the shooter, with margin for
/// the closure that happens while the torpedo flies. Playtest knob.
///
/// A MARGIN between two hulls, not the whole floor. It is added to both ships'
/// live arms, so the gap it buys is FACE to face; on its own it is measured
/// between two origins, and a carrier 194 m to its own bow keeps most of the
/// margin inside itself.
const AI_TORPEDO_MIN_RANGE_BLAST_FACTOR: f32 = 3.0;
/// Rough hull-alignment gate (cos) on a launch. Deliberately loose - PN
/// guidance does the turning - it exists so launches read as aimed attack
/// runs rather than popping off an orbit tangent pointed away, and so the
/// torpedo does not open its flight turning back through the shooter.
const AI_TORPEDO_ALIGNMENT_COS: f32 = 0.5;

/// The geometric half of the launch decision: the target inside the range
/// band with the hull roughly on the bearing ([`AI_TORPEDO_ALIGNMENT_COS`]).
/// The per-ship gates (behavior state, ship target, in-flight limit) live in
/// the calling system. Pure for unit testing.
///
/// The inner edge is a FACE gap. `to_target` runs anchor to anchor, so the
/// floor sums what each hull spends on itself - `own_arm` and `target_arm`,
/// both live [`HullRadius`] values - and the tactical margin
/// (`blast_radius * `[`AI_TORPEDO_MIN_RANGE_BLAST_FACTOR`]) sits between them.
/// Taking the margin alone made the floor mean something different for every
/// hull: a carrier reaches 194 m out of its own anchor, so 900 m of margin
/// bought it 700 m of clear space at one end and less than that at the other.
fn ai_torpedo_envelope(
    to_target: Vec3,
    forward: Vec3,
    blast_radius: f32,
    own_arm: f32,
    target_arm: f32,
) -> bool {
    let distance = to_target.length();
    let floor = own_arm + target_arm + blast_radius * AI_TORPEDO_MIN_RANGE_BLAST_FACTOR;
    if distance <= f32::EPSILON || distance < floor || distance > AI_TORPEDO_MAX_RANGE.to_engine() {
        return false;
    }
    forward.dot(to_target / distance) > AI_TORPEDO_ALIGNMENT_COS
}

/// Pull each AI ship's torpedo triggers: write [`TorpedoSectionInput`] on
/// its bays when the launch envelope is open. The per-ship gates: an
/// Engage-like state - Evade excluded, a jinking hull is no launch
/// platform (Retreat inherits, per its stub) - and a SHIP target: hostile
/// torpedoes are the guns' job (point defense), not worth a bay's ordnance.
/// Per ship: the number of torpedoes in flight at this target stays below
/// the number of working bays on this ship, and only one bay claims a launch
/// each frame. Per bay: active with stock, the envelope
/// ([`ai_torpedo_envelope`]) open from the ship's anchor, and line of fire
/// clear ([`ai_line_of_fire_blocked`]) and its native spawner ready. The
/// bay's own reload and muzzle door still apply.
#[expect(
    clippy::type_complexity,
    reason = "one query per torpedo-bay lifecycle stage"
)]
pub(super) fn update_torpedo_section_input(
    mut q_section: Query<
        (
            &mut TorpedoSectionInput,
            &TorpedoEngineFigures,
            &ChildOf,
            &crate::sections::torpedo_section::TorpedoSectionSpawnerEntity,
            Option<&SectionAmmo>,
            Has<SectionInactiveMarker>,
        ),
        With<TorpedoSectionMarker>,
    >,
    q_working_bays: Query<&ChildOf, (With<TorpedoSectionMarker>, Without<SectionInactiveMarker>)>,
    q_spawner: Query<&TorpedoSectionSpawnerFireState, With<TorpedoSectionSpawnerMarker>>,
    q_spaceship: Query<
        (
            Entity,
            &Transform,
            Option<&ComputedCenterOfMass>,
            &AIBehaviorState,
            &AITarget,
        ),
        (With<SpaceshipRootMarker>, With<AISpaceshipMarker>),
    >,
    q_torpedo: Query<
        (
            &ProjectileOwner,
            Option<&TorpedoTargetEntity>,
            Has<TorpedoTargetChosen>,
        ),
        With<TorpedoProjectileMarker>,
    >,
    q_target: Query<(&Transform, Option<&ComputedCenterOfMass>)>,
    q_hull_radius: Query<&HullRadius>,
    q_ship_root: Query<(), With<SpaceshipRootMarker>>,
    spatial: SpatialQuery,
    q_sensor: Query<(), With<Sensor>>,
    q_collider_of: Query<&ColliderOf>,
) {
    for (entity, transform, com, state, target) in &q_spaceship {
        let engaged = state.engages() && *state != AIBehaviorState::Evade;
        // The launch bearing runs anchor to anchor, like every AI vector.
        let own_anchor = live_structure_anchor(transform, com);
        let target_ship = (**target).filter(|&target| q_ship_root.contains(target));
        let target_anchor =
            target_ship.and_then(|target| ai_target_anchor(Some(target), &q_target));
        // Live arms, read this frame: a hull that has lost its bow asks for
        // less room than it did whole, and so does the thing it is shooting
        // at. A root with no published arm is a point.
        let own_arm = q_hull_radius.get(entity).map_or(0.0, |arm| **arm);
        let target_arm = target_ship
            .and_then(|target| q_hull_radius.get(target).ok())
            .map_or(0.0, |arm| **arm);
        // Only working bays contribute slots, even when their magazines are
        // empty. A destroyed or disabled section closes its slot immediately.
        let bay_count = q_working_bays
            .iter()
            .filter(|ChildOf(parent)| *parent == entity)
            .count();
        // Newly launched projectiles have not yet had their target committed;
        // hold a slot for them so consecutive render frames cannot overshoot.
        let in_flight = q_torpedo
            .iter()
            .filter(|(owner, committed, chosen)| {
                ***owner == entity
                    && (!*chosen
                        || committed.is_some_and(|committed| Some(**committed) == target_ship))
            })
            .count();
        let mut claimed = false;
        // Line-of-fire gate, memoized so the ship casts AT MOST one ray per
        // frame (every bay launches down the same anchor-to-anchor bearing)
        // and none at all while the cheap per-bay gates hold the trigger
        // anyway. A torpedo PN-navigates, so the straight ray is conservative
        // - it can hold a launch that would have curved around a rock's edge;
        // the cost is a delayed launch, never a torpedo spent on cover.
        let mut line_clear: Option<bool> = None;
        let mut line_clear = |own_anchor: Vec3| {
            *line_clear.get_or_insert_with(|| match (target_ship, target_anchor) {
                (Some(target_ship), Some(anchor)) => !ai_line_of_fire_blocked(
                    &spatial,
                    &q_sensor,
                    &q_collider_of,
                    entity,
                    target_ship,
                    own_anchor,
                    anchor,
                ),
                _ => false,
            })
        };

        for (mut input, figures, _, spawner, ammo, inactive) in q_section
            .iter_mut()
            .filter(|(_, _, ChildOf(parent), _, _, _)| *parent == entity)
        {
            let launch = engaged
                && target_ship.is_some()
                && !inactive
                && ammo.is_none_or(|ammo| !ammo.is_empty())
                && q_spawner.get(**spawner).is_ok_and(|state| state.ready())
                && in_flight < bay_count
                && !claimed
                && target_anchor.is_some_and(|anchor| {
                    ai_torpedo_envelope(
                        anchor - own_anchor,
                        *transform.forward(),
                        figures.blast_radius,
                        own_arm,
                        target_arm,
                    )
                })
                && line_clear(own_anchor);
            claimed |= launch;
            // Change-detection hygiene, and an explicit release (not a
            // skip) so a bay holding the trigger drops it the moment any
            // gate closes.
            if **input != launch {
                **input = launch;
            }
        }
    }
}

/// Commit each freshly launched AI torpedo to its owner's launch-time
/// [`AITarget`] - the AI-side sibling of the player's commit-on-launch
/// (input/player/intent.rs): the targeting decision is made exactly once, right
/// after launch, and an owner with no target by commit time makes it a
/// dumb-fire shot for life. Torpedoes owned by non-AI ships are left to the
/// player's commit system, and vice versa.
///
/// Only a SHIP target commits, matching the trigger side's gate: the
/// launch and the commit are one frame apart, and an [`AITarget`] that
/// flipped to a hostile torpedo in that frame (ship target died, ordnance
/// in range) must not send this torpedo chasing ordnance - it dumb-fires
/// instead.
pub(super) fn update_torpedo_target_input(
    mut commands: Commands,
    q_torpedo: Query<
        (Entity, &ProjectileOwner),
        (
            With<TorpedoProjectileMarker>,
            Without<TorpedoTargetEntity>,
            Without<TorpedoTargetChosen>,
        ),
    >,
    q_spaceship: Query<&AITarget, With<AISpaceshipMarker>>,
    q_ship_root: Query<(), With<SpaceshipRootMarker>>,
) {
    for (torpedo, owner) in &q_torpedo {
        let Ok(target) = q_spaceship.get(**owner) else {
            continue;
        };
        let target = (**target).filter(|&target| q_ship_root.contains(target));

        debug!(
            "update_torpedo_target_input: committing AI torpedo {:?} to target {:?}",
            torpedo, target
        );

        let mut torpedo_commands = commands.entity(torpedo);
        torpedo_commands.insert(TorpedoTargetChosen);
        if let Some(target_entity) = target {
            torpedo_commands.insert(TorpedoTargetEntity(target_entity));
        }
    }
}
