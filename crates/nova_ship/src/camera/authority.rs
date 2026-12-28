//! Who owns the camera `Transform` this frame, and in what order.
//!
//! The camera Transform has four independent writers - chase sync, WASD sync,
//! camera shake (`Restore`/`Apply`) and `enforce_scripted_camera_pose`. A
//! PARTIAL lattice between them leaves the missing edges to executor readiness,
//! i.e. a per-frame coin flip: the scripted pose in the capture scripts
//! flickers because some frames the chase camera writes last.
//!
//! Shake sits BEFORE the scripted pose on purpose: a posed shot (photo mode,
//! the capture scripts, the cinematic framings) must be steady even when combat
//! next to the camera is feeding trauma.
//!
//! [`CameraAuthorityPlugin`] declares the total order once, using only the
//! `SystemSet`s the rigs already export. No rig changes and no writer is
//! disabled - a loser still runs and still writes, it is simply overwritten in
//! the same order every frame ("order, don't disable").

use bevy::{prelude::*, transform::TransformSystems};
use nova_gameplay::shake::{CameraShakeSuppressed, CameraShakeSystems};

use super::{
    chase::ChaseCameraSystems,
    wasd::{WASDCamera, WASDCameraSystems},
};

/// The camera-`Transform` write order in `PostUpdate`, from the base pose to
/// the pose the frame renders with.
///
/// Every camera writer belongs to exactly one phase. The rigs' own sets are
/// folded into these by [`CameraAuthorityPlugin`], so a system joins the chain
/// by naming a phase and nothing else.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CameraAuthoritySystems {
    /// Solve the base pose from game state: chase sync and WASD sync.
    Solve,
    /// Add an offset on top of the solved pose: camera shake `Apply`.
    Additive,
    /// Overwrite the pose with a scripted one (photo mode, the capture
    /// scripts). Runs LAST, so the script wins the frame and a posed shot is
    /// shake-free - trauma from nearby combat must not jitter a cinematic
    /// framing or a screenshot.
    Override,
}

/// Declares the [`CameraAuthoritySystems`] chain. Added by
/// [`SpaceshipCameraControllerPlugin`](super::SpaceshipCameraControllerPlugin);
/// add it directly in a test app that drives a camera writer without the
/// gameplay plugin.
pub struct CameraAuthorityPlugin;

impl Plugin for CameraAuthorityPlugin {
    fn build(&self, app: &mut App) {
        trace!("CameraAuthorityPlugin: build");

        // `Restore` un-applies the previous frame's shake offset and so must
        // precede every base writer. `nova_gameplay::shake` pins only
        // `Restore.before(Apply)` and names no driver, so this is the ONLY
        // place the shake is ordered against the rigs that write the base pose.
        //
        // The `.before(Propagate)` on the tail is the edge the rigs never had for
        // shake or for a scripted pose: without it the frame can propagate
        // LAST frame's camera pose (a per-build coin flip). WASD sync carries
        // its own such edge; being inside `Solve` keeps it.
        app.configure_sets(
            PostUpdate,
            (
                CameraShakeSystems::Restore,
                CameraAuthoritySystems::Solve,
                CameraAuthoritySystems::Additive,
                CameraAuthoritySystems::Override,
            )
                .chain()
                .before(TransformSystems::Propagate),
        );

        // Fold the rigs' writers into the phases. Set-in-set rather than a
        // bare ordering edge: a rig writer is then ordered against every phase
        // at once, including phases added later.
        app.configure_sets(
            PostUpdate,
            (
                (ChaseCameraSystems::Sync, WASDCameraSystems::Sync)
                    .in_set(CameraAuthoritySystems::Solve),
                CameraShakeSystems::Apply.in_set(CameraAuthoritySystems::Additive),
            ),
        );

        app.add_observer(suppress_shake_while_wasd_drives);
        app.add_observer(release_shake_when_wasd_stops);
    }
}

/// Free-fly is not a player camera, so combat trauma must never jitter it: the
/// WASD rig is a detached observer's tripod, not a cockpit. The gate is keyed
/// on the RIG component itself - present exactly while WASD drives - because
/// the camera ENTITY persists across the WASD<->chase handoffs (its
/// `CameraShake` rides along), so component insertion alone cannot scope the
/// shake. This module owns the gate for the same reason it owns the write
/// order: `nova_gameplay::shake` names no driver, and only the authority layer
/// knows which rig currently is one.
fn suppress_shake_while_wasd_drives(insert: On<Insert<WASDCamera>>, mut commands: Commands) {
    commands.entity(insert.entity).insert(CameraShakeSuppressed);
}

/// Hand the camera back to the shake when the WASD rig stops driving. Trauma
/// kept accruing and decaying while suppressed, so the handoff resumes from
/// live state instead of replaying a freeze-frame.
fn release_shake_when_wasd_stops(remove: On<Remove<WASDCamera>>, mut commands: Commands) {
    // try_remove: the WASDCamera removal may be part of the camera's own
    // despawn, and a plain remove would panic on the dead entity.
    commands
        .entity(remove.entity)
        .try_remove::<CameraShakeSuppressed>();
}
