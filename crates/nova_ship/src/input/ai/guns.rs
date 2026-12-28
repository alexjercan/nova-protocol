//! AI gunnery: turret aim, the line-of-fire check that keeps friendlies out
//! of the beam, and the trigger itself.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::maneuver::ai_target_anchor;
use crate::{input::point_defense::mount_may_shoot, prelude::*};

/// Fraction of a turret's maximum bullet travel (muzzle_speed * lifetime)
/// inside which the AI considers a shot worth taking: a margin below 1.0 so
/// bullets arrive with the target still catchable, not at their despawn
/// range.
///
/// # The engagement-range chain - every constant below moves TOGETHER
///
/// A turret has no `range` field. Its reach is
/// `muzzle_speed * projectile_lifetime`, and this factor turns that reach
/// into the gate below. Muzzle speed is pinned by
/// [`REFERENCE_CLOSING_SPEED`](nova_gameplay::prelude::REFERENCE_CLOSING_SPEED)
/// (both damage curves read 1.0 at the muzzle speed a creator authors as
/// 1 000 m/s), so LIFETIME is the only knob that moves reach, and everything
/// here is tuned against the gate it produces. The reach source is AUTHORED
/// and quoted in meters; the reach and the gate are compared against avian
/// positions, so they are world units, one of which is 10 m:
///
/// | reach source | reach | fire gate (x0.9) |
/// |---|---|---|
/// | every shipped PDC, 1 000 m/s x 2.0 s | 200 u (2.0 km) | 180 u (1.8 km) |
///
/// The shipped catalog is one gun in four dressings, so 180 u is the weakest
/// gate as well as the only one. A mod authoring a slower round or a shorter
/// lifetime moves its own gate down under every constant below.
///
/// Change a lifetime and these must be re-derived in the SAME commit:
///
/// - `AI_STANDOFF_CLEARANCE` + `AI_STANDOFF_BAND` (`maneuver.rs`) - where a
///   fight actually settles. Those 125 u are a FACE clearance, and the round
///   crosses the centre distance, which adds both ships' live `HullRadius`:
///   the shipped warship and carrier put 31 u of arm on top. The sum must sit
///   well inside the WEAKEST shipped gun's gate, or AI ships orbit outside
///   their own reach and never fire. There is no error when that happens; the
///   guns simply stay quiet.
/// - `AI_POINT_DEFENSE_RANGE` (`acquisition.rs`) - at or under the gate, or
///   the opening rounds of every intercept are wasted.
/// - `AI_ENGAGE_RANGE` (`behavior.rs`) - above the gate; the difference is
///   how long a committed ship flies before it can shoot.
/// - `AI_THREAT_AIM_RANGE` (`threat.rs`) - tracks the gate: a nose held on
///   me from beyond weapon reach is not a threat yet.
/// - `EFFECTIVE_RANGE_MARGIN` (`nova_authoring::balance`) - mirrors THIS
///   constant to derive each ship's audited threat envelope. A lifetime
///   change is a balance-audit change; re-run `balance_audit_gate`.
///
/// The factor stays at 0.9 rather than tightening to the ~0.85 that would be
/// strictly safe against a target fleeing at 150 m/s, the reference runner
/// speed the balance audit is quoted against.
/// The gate is computed in the SHOOTER's frame while true reach is
/// `closing_speed * lifetime`, so it over-reads against a runner and
/// under-reads against a charger. That error scales with reach, and the
/// lifetime cut shrank it 2.5x on its own (750 m of overshoot at the old
/// 5.0 s, 300 m now); buying the rest would cost a quarter of the envelope in
/// the head-on case a fight is actually decided in. The gate itself and every
/// constant listed above stay engine-side, in world units.
pub const AI_FIRE_RANGE_FACTOR: f32 = 0.9;
/// Ship-target fire leaves at least one fifth of a finite magazine for point defense.
pub(crate) const AI_POINT_DEFENSE_MAGAZINE_DIVISOR: u32 = 5;

/// What ONE turret has its guns on this frame, and whether that is a
/// point-defense engagement.
///
/// The turret's own [`TurretDefenseTarget`] decides first, because it is the
/// only reading of point defense that knows what THIS mount can reach. A
/// turret carrying that component with `None` has been told there is nothing in
/// its arc, and drops back to the ship's primary target - it must NOT fall back
/// on the ship-wide [`AIPointDefenseTarget`], because that fallback is exactly
/// the dogpile the per-turret pass exists to break, and it is what leaves a
/// mount slewed onto something under its own hull.
///
/// The ship-wide pick is the fallback only for a turret with no assignment at
/// all: its first frame, a player-flown hull, or a rig that runs the gun
/// systems without the assignment pass.
///
/// Point defense applies in EVERY behavior state - a patrolling or idle ship
/// still defends itself - while the engaging states otherwise track the primary
/// target and non-engaging states clear the aim so turrets slew back to rest.
pub(crate) fn ai_turret_gun_target(
    turret_defense: Option<&TurretDefenseTarget>,
    ship_defense: &AIPointDefenseTarget,
    state: &AIBehaviorState,
    target: &AITarget,
) -> (Option<Entity>, bool) {
    let defending = match turret_defense {
        Some(assignment) => **assignment,
        None => **ship_defense,
    };
    match defending {
        Some(torpedo) => (Some(torpedo), true),
        None => (if state.engages() { **target } else { None }, false),
    }
}

pub(super) fn update_turret_target_input(
    mut q_turret: Query<
        (
            &mut TurretSectionTargetInput,
            &mut TurretSectionTargetVelocity,
            &mut TurretSectionTargetEntity,
            &mut TurretSectionTargetRadius,
            Option<&TurretDefenseTarget>,
            &ChildOf,
        ),
        With<TurretSectionMarker>,
    >,
    q_spaceship: Query<
        (&AIBehaviorState, &AITarget, &AIPointDefenseTarget),
        (With<SpaceshipRootMarker>, With<AISpaceshipMarker>),
    >,
    q_target: Query<(&Transform, Option<&ComputedCenterOfMass>)>,
    q_target_velocity: Query<&LinearVelocity>,
    q_target_radius: Query<&TargetHitRadius>,
) {
    // Iterated turret-first, not ship-first: every turret now resolves its own
    // gun target, so there is nothing left to hoist out of the inner loop.
    for (
        mut turret_input,
        mut turret_velocity,
        mut turret_tracked,
        mut turret_radius,
        turret_defense,
        ChildOf(ship),
    ) in &mut q_turret
    {
        let Ok((state, target, ship_defense)) = q_spaceship.get(*ship) else {
            continue;
        };
        let (gun_target, _) = ai_turret_gun_target(turret_defense, ship_defense, state, target);
        // Aim at the live structure: fire converging on the root origin lands
        // in empty space once the front sections die.
        let aim = ai_target_anchor(gun_target, &q_target);
        // Feed the target root's velocity alongside the position so
        // lead_intercept_point computes a real lead for AI turrets - the AI-
        // side sibling of the player lock feed. The solve is shooter-frame-
        // correct on its own.
        let velocity = aim
            .and_then(|_| gun_target.and_then(|entity| q_target_velocity.get(entity).ok()))
            .map(|velocity| **velocity)
            .unwrap_or(Vec3::ZERO);
        **turret_input = aim;
        **turret_velocity = velocity;
        // The body the velocity belongs to, so the mount's velocity track
        // restarts when the guns swing to a different target rather than
        // leading the new one along the old one's course.
        **turret_tracked = aim.and(gun_target);
        // How wide the thing being shot at actually is, so the fire gate opens
        // on a cone that fits it rather than on one fixed angle.
        **turret_radius = aim
            .and(gun_target)
            .and_then(|entity| q_target_radius.get(entity).ok())
            .map(|radius| **radius);
    }
}

/// Whether the straight line from `origin` to `aim` is blocked by a tangible
/// collider belonging to neither the shooter nor the target.
///
/// The ray IS the bullet's path: turrets steer to the LEADED aim point, so
/// occlusion is judged against that line, not the target's current position.
/// A hit that resolves to the TARGET's own body (a slow or near target whose
/// collider straddles the line before the lead point) is not occlusion.
/// Sensor colliders are transparent to the ray for the same reason they are
/// transparent to rounds (`resolve_bullet_hit` skips sensors): a beacon's
/// trigger sphere or a blast shell must not read as cover. The shooter's own
/// colliders are transparent too - the muzzle sits on its hull.
///
/// An unattributable tangible hit (no [`ColliderOf`]) counts as blocked:
/// failing closed holds one burst, failing open shoots through a wall.
///
/// The collider trees are maintained by the physics schedule, so this
/// Update-schedule reader sees poses at most one physics tick stale; for a
/// fire gate the cost is a one-frame-late hold or release at a cover edge,
/// never a wrong sustained decision.
pub(super) fn ai_line_of_fire_blocked(
    spatial: &SpatialQuery,
    q_sensor: &Query<(), With<Sensor>>,
    q_collider_of: &Query<&ColliderOf>,
    shooter: Entity,
    target: Entity,
    origin: Vec3,
    aim: Vec3,
) -> bool {
    let to_aim = aim - origin;
    let Ok(direction) = Dir3::new(to_aim) else {
        // Degenerate line (aim on the muzzle): nothing to occlude.
        return false;
    };
    let body_of = |collider: Entity| q_collider_of.get(collider).map(|of| of.body);
    spatial
        .cast_ray_predicate(
            origin,
            direction,
            to_aim.length(),
            true,
            &SpatialQueryFilter::default(),
            // Predicate false = the collider is transparent to the ray.
            &|collider| !q_sensor.contains(collider) && body_of(collider) != Ok(shooter),
        )
        .is_some_and(|hit| body_of(hit.entity) != Ok(target))
}

pub(super) fn on_projectile_input(
    mut q_turret: Query<
        (
            &TurretSectionMuzzleEntity,
            &TurretSectionAimPoint,
            &TurretEngineFigures,
            &mut TurretSectionInput,
            Option<&TurretDefenseTarget>,
            Option<&SectionAmmo>,
            &ChildOf,
        ),
        With<TurretSectionMarker>,
    >,
    q_muzzle: Query<&GlobalTransform, With<TurretSectionBarrelMuzzleMarker>>,
    q_spaceship: Query<
        (&AIBehaviorState, &AITarget, &AIPointDefenseTarget),
        (With<SpaceshipRootMarker>, With<AISpaceshipMarker>),
    >,
    q_target: Query<(&Transform, Option<&ComputedCenterOfMass>)>,
    q_target_hit_radius: Query<&TargetHitRadius>,
    spatial: SpatialQuery,
    q_sensor: Query<(), With<Sensor>>,
    q_collider_of: Query<&ColliderOf>,
) {
    // Turret-first, like the aim system: the gun target, and therefore whether
    // the magazine reserve and line-of-fire gate apply, is a per-MOUNT answer.
    // One turret on a hull can defend while its neighbour keeps working the
    // primary target.
    for (muzzle, aim_point, figures, mut input, turret_defense, ammo, ChildOf(ship)) in
        &mut q_turret
    {
        let Ok((state, target, ship_defense)) = q_spaceship.get(*ship) else {
            continue;
        };
        // Point defense spends the share held back from ship-target fire.
        let (gun_target, defending) =
            ai_turret_gun_target(turret_defense, ship_defense, state, target);
        let target_anchor = ai_target_anchor(gun_target, &q_target);
        let firing_allowed = defending
            || (state.engages()
                && ammo.is_none_or(|ammo| {
                    ammo.rounds > ammo.capacity.div_ceil(AI_POINT_DEFENSE_MAGAZINE_DIVISOR)
                }));
        // Hold fire with no gun target or below the point-defense share -
        // written as an explicit false so a firing turret stops.
        let (Some(target_anchor), true) = (target_anchor, firing_allowed) else {
            **input = false;
            continue;
        };

        let Ok(muzzle_transform) = q_muzzle.get(**muzzle) else {
            error!(
                "on_projectile_input: muzzle entity {:?} not found in q_muzzle",
                **muzzle
            );
            continue;
        };

        // The RANGE gate (past the distance its bullets can actually live, a
        // shot is noise, not pressure) and the BEARING gate, both out of
        // `mount_may_shoot` - the one place the two triggers on this path
        // share, so the player's Flight Computer cannot drift onto a looser
        // number of its own.
        //
        // Alignment is judged against the LEADED aim point the turret actually
        // steers to, falling back to the anchor before the lead resolves: a
        // turret correctly leading a crossing target never aligns with the raw
        // anchor, and would otherwise hold fire forever.
        //
        // The SECTION fire path applies `muzzle_on_target` too, per muzzle and
        // on the raw physics pose, so this is not the enforcement - it is what
        // keeps an AI trigger meaning "this mount is shooting" for the readers
        // of `TurretSectionInput`.
        let muzzle_position = muzzle_transform.translation();
        let aim = aim_point.unwrap_or(target_anchor);
        let hit_radius = gun_target
            .and_then(|entity| q_target_hit_radius.get(entity).ok())
            .map(|radius| **radius);
        if !mount_may_shoot(muzzle_transform, figures, target_anchor, aim, hit_radius) {
            **input = false;
            continue;
        }

        // Line-of-fire gate, last so only a shot that would otherwise
        // fire pays for the ray. Point defense is exempt: inbound
        // ordnance is hunting THIS ship, so its line is short, closing,
        // and the one case where a wasted round beats a held trigger.
        // `target_anchor` came through `ai_target_anchor`, so gun_target is
        // Some here; the else arm is unreachable belt-and-braces.
        let Some(gun_target) = gun_target else {
            **input = false;
            continue;
        };
        **input = defending
            || !ai_line_of_fire_blocked(
                &spatial,
                &q_sensor,
                &q_collider_of,
                *ship,
                gun_target,
                muzzle_position,
                aim,
            );
    }
}
