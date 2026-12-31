//! The autopilot handback: when a maneuver disengages the mouse rig is
//! re-seeded from the hull instantly (the ship's no-lurch contract), and the
//! camera eases across that discontinuity instead of teleporting.

use avian3d::prelude::Rotation;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::rig::{
    SpaceshipCameraController, SpaceshipCameraNormalInputMarker, SpaceshipRotationInputActiveMarker,
};
use crate::prelude::*;

/// How long the camera takes to swing from its autopilot free-look
/// direction onto the re-seeded manual rig after a disengage, seconds.
/// The re-seed itself is instant (the PD's no-lurch contract); only the
/// camera's view of that discontinuity is eased. Playtest knob.
pub(super) const HANDBACK_BLEND_SECONDS: f32 = 0.45;

/// Blends the camera's anchor rotation across the autopilot-to-manual re-seed
/// discontinuity: from the free-look direction the camera held at disengage
/// toward the live rig output, over `HANDBACK_BLEND_SECONDS`. Lives on the
/// camera controller entity; `update_chase_camera_input` ticks and removes it.
#[derive(Component, Debug, Clone, Reflect)]
pub struct CameraHandbackBlend {
    /// The rig output the camera was following when the autopilot let go.
    pub from: Quat,
    /// Seconds since the handback.
    pub elapsed: f32,
}

/// The blended anchor rotation `elapsed` seconds into a handback:
/// smoothstep-eased slerp from the held direction to the live rig. Pure
/// for unit testing.
pub(super) fn handback_anchor_rot(from: Quat, to: Quat, elapsed: f32) -> Quat {
    let t = (elapsed / HANDBACK_BLEND_SECONDS.max(1e-3)).clamp(0.0, 1.0);
    let eased = t * t * (3.0 - 2.0 * t);
    from.slerp(to, eased)
}

/// When an autopilot maneuver disengages, or a scenario's order gives the helm
/// back, re-seed the normal rotation rig
/// from the ship's *current* attitude. While engaged the mouse kept turning
/// the rig (as camera free-look) but the hull followed the maneuver, so the
/// rig's quat is stale; without this re-seed the PD would violently swing the
/// ship back to wherever the rig last pointed. Re-inserting `PointRotation`
/// resets its internal state, exactly like the free-look mode switches do.
///
/// The re-seed is instant for the SHIP (no-lurch contract) but a visible
/// snap for the CAMERA, whose anchor follows the rig quat - so when the
/// normal rig is the active one, the camera gets a [`CameraHandbackBlend`]
/// seeded with the direction it was actually looking, and eases onto the
/// new rig like a mode switch instead of teleporting (the mode switches
/// are smooth precisely because they re-seed from the CURRENT output;
/// this is the one re-seed that cannot, so the camera bridges it).
pub(super) fn on_autopilot_disengaged(
    remove: On<Remove<(Autopilot, ShipOrderHelmAuthority)>>,
    mut commands: Commands,
    q_ship: Query<&Rotation, With<PlayerSpaceshipMarker>>,
    q_rig: Query<
        (
            Entity,
            Option<&PointRotationOutput>,
            Has<SpaceshipRotationInputActiveMarker>,
        ),
        With<SpaceshipCameraNormalInputMarker>,
    >,
    q_camera: Query<Entity, With<SpaceshipCameraController>>,
) {
    let Ok(rotation) = q_ship.get(remove.entity) else {
        // Not the player's ship - nothing to re-seed. (A despawning ship
        // still passes this guard - Remove observers see sibling
        // components during the despawn flush - so a dead ship's camera
        // briefly carries a blend; the controller teardown removes it,
        // and a fresh controller clears any stale one defensively.)
        return;
    };

    for (rig, output, active) in &q_rig {
        // Bridge the camera only when this rig is the one it follows (in
        // FreeLook/Turret the normal rig is dormant, so its re-seed only shows
        // on the later switch back to Normal - a pre-existing transition,
        // left as it is). A re-disengage mid-blend restarts from the
        // rig's pre-reseed output, not the mid-blend display value - a small
        // pop in a rare double-handback, accepted for a stateless observer.
        if active {
            if let Some(output) = output {
                for camera in &q_camera {
                    commands.entity(camera).try_insert(CameraHandbackBlend {
                        from: **output,
                        elapsed: 0.0,
                    });
                }
            }
        }
        commands.entity(rig).try_insert(PointRotation {
            initial_rotation: rotation.0,
        });
    }
}
