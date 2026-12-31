//! Player intent on the ship: the mouse-driven rotation command and the
//! turret/torpedo target feeds derived from the active lock.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use crate::{prelude::*, sections::local_pose_in_root};

/// System that takes the point rotation output from the chase camera and applies it to the
/// controller of the player's spaceship.
///
/// Gated on `Without<Autopilot>` and on driving any docked pair: while a
/// maneuver is engaged the autopilot owns the rotation command, and the mouse -
/// which keeps driving the camera rig - becomes camera-only free-look for free.
pub(super) fn update_controller_target_rotation_torque(
    time: Res<Time>,
    settings: Res<FlightSettings>,
    point_rotation: Single<
        &PointRotationOutput,
        (
            With<SpaceshipCameraInputMarker>,
            With<SpaceshipCameraNormalInputMarker>,
        ),
    >,
    mut q_controller: Query<
        (&mut ControllerSectionRotationInput, &ChildOf),
        With<ControllerSectionMarker>,
    >,
    spaceship: Single<
        (Entity, Option<&DockedShip>),
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            Without<Autopilot>,
            // RCS fine-adjust repurposes the mouse to translation and freezes
            // the heading, exactly as an engaged maneuver does.
            Without<RcsActive>,
            // A scripted turn has no `Autopilot`, and it holds the helm too.
            Without<ShipOrderHelmAuthority>,
        ),
    >,
    q_computer: Query<
        (&PDController, &ChildOf),
        (
            With<ControllerSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
    q_autopilots: Query<&Autopilot>,
) {
    let point_rotation = point_rotation.into_inner();
    let (spaceship, docked) = spaceship.into_inner();
    // A controlled station holds its heading while a hull flies its final
    // approach: the port it flies at must not swing away.
    if approach_holds_station(spaceship, q_autopilots) {
        return;
    }
    // A docked hull that does not drive its pair holds: the mouse still
    // swings the camera. Writing a command here would only fight the parked
    // helm that taking the helm resumes from.
    if docked.is_some_and(|docked| !docked.drives) {
        return;
    }
    // Slew the command toward the camera instead of jumping - a mouse 180 fed
    // to the PD in one step drives it into saturation where its damping is
    // swamped and the hull limit-cycles. The camera stays instant; the hull's
    // commanded target ramps at the computer's acceleration-derived turn rate,
    // shared with autopilot planning. With no live computer the command FREEZES:
    // nothing consumes it, and slewing a dead helm would drift it so a later
    // re-activation snaps the hull.
    let Some(turn_rate) = crate::flight::ship_turn_rate(
        q_computer
            .iter()
            .filter(|(_, &ChildOf(parent))| parent == spaceship)
            .map(|(pd, _)| pd.max_angular_acceleration),
        &settings,
    ) else {
        return;
    };
    let max_step = turn_rate * time.delta_secs();

    for (mut controller, _) in q_controller
        .iter_mut()
        .filter(|(_, ChildOf(c_parent))| *c_parent == spaceship)
    {
        **controller = crate::flight::slew_rotation(**controller, **point_rotation, max_step);
    }
}

/// System that takes the point rotation output from the chase camera and applies it to the
/// turret target input of the player's spaceship.
///
/// Runs on the fixed clock: the aim solve and the fire gate branch on what it
/// writes, so it reads the physics poses of the tick (see
/// `docs/architecture.md`). On the render clock it read the eased pose of the
/// last frame, so a Load, which shows the saved pose with no easing, aimed
/// the first tick about 3 u off the world that never exited.
///
/// Skips the mounts the Flight Computer is working. That is the ONE place the
/// ownership precedence touches the player's own aim: an idle battery with
/// nothing inbound still follows the crosshair exactly as it always has, and a
/// mount only stops following it once the computer has a torpedo to put on it.
pub(super) fn update_turret_target_input(
    point_rotation: Single<
        &PointRotationOutput,
        (
            With<SpaceshipCameraInputMarker>,
            With<SpaceshipCameraTurretInputMarker>,
        ),
    >,
    mut q_turret: Query<
        (
            &mut TurretSectionTargetInput,
            &mut TurretSectionTargetVelocity,
            &mut TurretSectionTargetEntity,
            &mut TurretSectionTargetRadius,
            &ChildOf,
            Option<&PointDefenseMount>,
            Option<&TurretDefenseTarget>,
        ),
        With<TurretSectionMarker>,
    >,
    spaceship: Single<
        (
            &Transform,
            Option<&ComputedCenterOfMass>,
            Entity,
            Option<&CombatLock>,
            Option<&ComponentLock>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_lock_target: Query<(
        &Transform,
        Option<&ComputedCenterOfMass>,
        Option<&LinearVelocity>,
        Option<&TargetHitRadius>,
    )>,
    q_section: Query<Option<&SectionCollider>, With<SectionMarker>>,
    q_chain: Query<(&Transform, &ChildOf)>,
) {
    let point_rotation = point_rotation.into_inner();
    let (transform, com, spaceship, lock, component) = spaceship.into_inner();
    let lock = lock.and_then(|lock| lock.0);
    let component_section = component.and_then(|component| component.section);

    // Base the aim ray on the live structure so the turret aim point matches
    // the COM-anchored camera crosshair after losing sections.
    let position = live_structure_anchor(transform, com);

    // Three-tier auto-fire feed: the fine-locked section, else the locked
    // ship's live structure, else the camera ray as always. Lock tiers carry
    // the lock root's velocity so lead_intercept_point computes a real
    // intercept; the ray tier aims at a commanded point, not a body, so its
    // velocity is zero. A dead section or lock falls through to the next tier
    // the same frame (the targeting systems clear the stale state on their
    // next run).
    //
    // Each tier also names the BODY its velocity came from, which is what tells
    // a mount's velocity track it has changed target. The component tier names
    // the lock ROOT, not the section: the velocity is the root's, so a fine
    // lock moving between sections of one ship is the same track, not a switch.
    let lock_tier = lock.and_then(|target| {
        q_lock_target.get(target).ok().map(
            |(target_transform, target_com, target_velocity, hit_radius)| {
                (
                    live_structure_anchor(target_transform, target_com),
                    target_velocity
                        .map(|velocity| **velocity)
                        .unwrap_or(Vec3::ZERO),
                    Some(target),
                    hit_radius.map(|radius| **radius),
                )
            },
        )
    });
    // A FINE lock is a smaller thing to hit than the ship carrying it, and the
    // gate has to say so: the section's own collider, not the hull's arm.
    // The section's pose composed onto the lock root's: `GlobalTransform` on
    // the fixed clock is the last frame's eased pose.
    let component_tier = component_section.and_then(|section| {
        let collider = q_section.get(section).ok()?;
        let (_, lock_velocity, lock_entity, _) = lock_tier?;
        let lock_root = lock_entity?;
        let (root_transform, ..) = q_lock_target.get(lock_root).ok()?;
        let (local, _) = local_pose_in_root(section, lock_root, &q_chain)?;
        let section_position = root_transform.translation + root_transform.rotation * local;
        let radius = collider.copied().unwrap_or_default().furthest_distance(
            Vec3::ZERO,
            Quat::IDENTITY,
            Vec3::ZERO,
        );
        Some((section_position, lock_velocity, lock_entity, Some(radius)))
    });
    let ray_tier = {
        let forward = **point_rotation * Vec3::NEG_Z;
        (position + forward * 100.0, Vec3::ZERO, None, None)
    };
    // LOCK-WINS routing (flipping the manual-wins knob): a
    // combat lock holds the turrets even while RAISED - moving the cursor
    // must not pull them off the target; tap CTRL (clearing the lock) is the
    // explicit road back to manual. With NO lock, the ray tier IS the raised
    // manual aim, so no stance special-case remains - the pure three-tier
    // feed.
    let (target_point, target_velocity, target_entity, target_radius) =
        component_tier.or(lock_tier).unwrap_or(ray_tier);

    for (mut turret, mut velocity, mut tracked, mut radius, _, mount, assignment) in q_turret
        .iter_mut()
        .filter(|(_, _, _, _, ChildOf(t_parent), _, _)| *t_parent == spaceship)
    {
        if flight_computer_works(mount, assignment) {
            continue;
        }
        **turret = Some(target_point);
        **velocity = target_velocity;
        **tracked = target_entity;
        **radius = target_radius;
    }
}

/// Commit each freshly launched torpedo to its launch-time target.
///
/// A torpedo's targeting decision is made exactly once, right after launch:
/// whatever the crosshair has locked at that moment becomes the torpedo's target
/// for life (`TorpedoTargetChosen` marks the decision as made). No lock means a
/// dumb-fire shot that never acquires anything mid-flight - so, e.g., bullets
/// fired past a loitering torpedo are not picked up as targets, and a torpedo
/// whose target died (link dropped by `update_target_position`, position frozen)
/// is not re-assigned to whatever the player locks next.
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
    spaceship: Single<
        (Entity, Option<&CombatLock>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    let (spaceship, lock) = spaceship.into_inner();
    let lock = lock.and_then(|lock| lock.0);

    for (torpedo, owner) in &q_torpedo {
        if **owner != spaceship {
            continue;
        }

        debug!(
            "update_torpedo_target_input: committing torpedo {:?} to target {:?}",
            torpedo, lock
        );

        let mut torpedo_commands = commands.entity(torpedo);
        torpedo_commands.insert(TorpedoTargetChosen);
        if let Some(target_entity) = lock {
            torpedo_commands.insert(TorpedoTargetEntity(target_entity));
        }
    }
}
