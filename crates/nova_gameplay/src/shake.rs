//! A Bevy plugin that adds trauma-driven camera shake as a reusable module.
//!
//! ## Overview
//!
//! `CameraShakePlugin` implements the classic "trauma" camera shake: game code
//! adds *trauma* (a `0..1` energy value) on impactful events, the trauma decays
//! back to zero over time, and while it is positive the camera is offset by a
//! random jitter whose magnitude is `amount = trauma^exponent` (squared by
//! default, so small residual energy fades out fast).
//!
//! The one bug this module exists to prevent is the *accumulating* shake: if you
//! write the jitter as `transform.translation += offset` on a camera whose base
//! position is not rewritten every frame, the offsets pile up and the camera
//! drifts off-center. This module never
//! accumulates. It applies the offset in two phases:
//!
//! - [`CameraShakeSystems::Restore`] runs *before* any base-writing driver and
//!   un-applies the previous frame's offset, so the transform is back to the
//!   driver's clean base.
//! - [`CameraShakeSystems::Apply`] runs *after* the driver and re-applies a
//!   fresh offset.
//!
//! The result is always `driver_base + offset`, whether the base comes from a
//! chase camera, a custom framing system, or nothing at all (a static camera).
//! This module names NO driver: `nova_ship`'s `CameraAuthorityPlugin` folds
//! every camera-`Transform` writer, this one included, into one total order.
//! Ordering against a specific rig from here would be an edge pointing up out
//! of the shared layer, and it was always the weaker guarantee - it silently
//! dropped whenever that rig's plugin was absent.
//!
//! The component split follows the crate convention:
//!
//! 1. [`CameraShake`] - config: decay rate, peak offset/kick, trauma exponent.
//! 2. [`CameraShakeInput`] - written by game code each frame to add trauma (or
//!    reset it).
//! 3. [`CameraShakeOutput`] - the offset/kick currently applied, for reading.
//! 4. `CameraShakeState` - private trauma + last-applied bookkeeping.
//!
//! ## Usage
//!
//! ```rust
//! # use bevy::prelude::*;
//! # use nova_gameplay::prelude::*;
//! # fn setup(mut commands: Commands) {
//! commands.spawn((
//!     Camera3d::default(),
//!     Transform::from_xyz(0.0, 0.0, 22.0),
//!     CameraShake {
//!         decay: 1.8,
//!         max_offset: Vec3::splat(0.6),
//!         ..default()
//!     },
//! ));
//! # }
//!
//! // On an impactful event, add trauma (clamped to 1.0):
//! # fn on_hit(mut input: Single<&mut CameraShakeInput>) {
//! input.add_trauma += 0.3;
//! # }
//! ```

use bevy::prelude::*;
use rand::RngExt;

/// Glob-import surface for the trauma camera-shake rig.
pub mod prelude {
    pub use super::{
        CameraShake, CameraShakeInput, CameraShakeOutput, CameraShakePlugin, CameraShakeSuppressed,
        CameraShakeSystems,
    };
}

/// Configuration for trauma-driven camera shake on a camera entity.
///
/// Add trauma through [`CameraShakeInput`]; the plugin decays it and offsets the
/// camera transform while it is positive. Peak jitter at full trauma is
/// `max_offset` (translation) and `max_kick` (rotation, radians per axis).
#[derive(Component, Debug, Clone, Reflect)]
#[require(Transform, CameraShakeInput, CameraShakeOutput, CameraShakeState)]
pub struct CameraShake {
    /// Trauma decay per second. Trauma falls linearly from its current value to
    /// zero at this rate, so `1.0 / decay` seconds is the longest a full shake
    /// can last.
    pub decay: f32,

    /// Peak positional offset at full trauma, in world units, sampled per axis.
    /// Set an axis to zero to keep the shake in a plane (e.g. `Vec3::new(x, y,
    /// 0.0)` for a 2D game).
    pub max_offset: Vec3,

    /// Peak rotational kick at full trauma, in radians, applied as an euler
    /// (pitch, yaw, roll) rotation on top of the base rotation. Defaults to
    /// [`Vec3::ZERO`] (translation-only shake).
    pub max_kick: Vec3,

    /// Exponent mapping trauma to shake amount (`amount = trauma^exponent`).
    /// The classic value is `2.0`, which makes small residual trauma fade out
    /// quickly.
    pub exponent: f32,
}

impl Default for CameraShake {
    fn default() -> Self {
        Self {
            decay: 1.8,
            max_offset: Vec3::splat(0.6),
            max_kick: Vec3::ZERO,
            exponent: 2.0,
        }
    }
}

/// Input component written by game code to drive [`CameraShake`].
///
/// Add impulse trauma by increasing `add_trauma`; the plugin consumes it each
/// frame (clamping the running trauma to `1.0`) and resets the field to zero.
/// Set `reset` to snap trauma and the current offset back to zero immediately,
/// for example when restarting a run so a lingering shake does not bleed into
/// the next scene.
#[derive(Component, Default, Debug, Reflect)]
pub struct CameraShakeInput {
    /// Trauma to add this frame. Consumed and reset to zero after it is applied.
    pub add_trauma: f32,

    /// Raise trauma to at least this, this frame, after `add_trauma` lands.
    /// Consumed and reset to zero after it is applied. A floor and not an
    /// impulse: it never stacks on trauma that is already higher.
    pub trauma_floor: f32,

    /// When true, trauma and the applied offset are cleared this frame and the
    /// flag is reset to false.
    pub reset: bool,
}

/// The offset the plugin is currently applying to the camera, for reading.
///
/// Game code does not need to apply this itself; the plugin writes it to the
/// camera transform. It is exposed so systems can react to the shake (for
/// example to nudge a HUD in sympathy).
#[derive(Component, Default, Debug, Reflect)]
pub struct CameraShakeOutput {
    /// Positional offset currently added to the camera transform.
    pub offset: Vec3,

    /// Rotational kick currently composed onto the camera rotation.
    pub kick: Quat,
}

/// While present on a shaken camera, the applied offset and kick are held at
/// zero: the driver's base pose is the frame's final pose.
///
/// A mode gate, not a kill switch. The camera ENTITY persists while its
/// controller flips between rigs (Nova toggles one camera between free-fly
/// WASD and chase), so stripping [`CameraShake`] on every flip would shed and
/// rebuild shake state each time. Trauma still accrues and decays underneath:
/// combat near a suppressed camera spends its energy silently instead of
/// freezing it and replaying a stale shake the moment the marker is removed.
/// Maintained by whoever owns the camera mode (`nova_ship`'s camera authority
/// suppresses while the WASD rig drives); this module names no driver.
#[derive(Component, Default, Debug, Clone, Copy, Reflect)]
pub struct CameraShakeSuppressed;

/// Private per-camera state: trauma energy and the last-applied shake, kept so
/// [`CameraShakeSystems::Restore`] can un-apply it before drivers run.
#[derive(Component, Default, Debug, Reflect)]
struct CameraShakeState {
    /// Current trauma energy, `0..1`.
    trauma: f32,

    /// Offset applied last frame, subtracted during restore.
    last_offset: Vec3,

    /// Rotational kick applied last frame, inverted during restore.
    last_kick: Quat,
}

/// System ordering hooks for the camera shake plugin.
///
/// A base-writing driver (a chase camera, a framing system) must run *between*
/// these two sets: `Restore` un-applies the previous offset before the driver
/// rewrites the base, and `Apply` re-applies a fresh offset afterwards. The
/// Order a driver `.after(Restore).before(Apply)`, or fold it into
/// `nova_ship`'s `CameraAuthoritySystems::Solve`, which already sits between
/// them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CameraShakeSystems {
    /// Un-applies the previous frame's offset. Ordered before base drivers.
    Restore,
    /// Decays trauma and applies a fresh offset. Ordered after base drivers.
    Apply,
}

/// Plugin that manages trauma-driven camera shake.
///
/// Registers the [`CameraShakeSystems::Restore`] and
/// [`CameraShakeSystems::Apply`] systems in `PostUpdate`, pinned only relative
/// to each other. Placing the base-pose drivers between them is
/// `CameraAuthorityPlugin`'s job.
pub struct CameraShakePlugin;

impl Plugin for CameraShakePlugin {
    fn build(&self, app: &mut App) {
        trace!("CameraShakePlugin: build");

        app.register_type::<CameraShake>()
            .register_type::<CameraShakeInput>()
            .register_type::<CameraShakeOutput>()
            .register_type::<CameraShakeSuppressed>()
            .register_type::<CameraShakeState>();

        // Pin Restore before Apply explicitly. This is the ONE edge this
        // module owns; everything else - where the base writers sit between them -
        // is `CameraAuthorityPlugin`'s. Without this pin the two `Transform`
        // writers are unordered and the drift this module exists to prevent comes
        // back in any app that does not add the authority plugin.
        app.configure_sets(
            PostUpdate,
            CameraShakeSystems::Apply.after(CameraShakeSystems::Restore),
        );

        app.add_systems(
            PostUpdate,
            (
                camera_shake_restore_system.in_set(CameraShakeSystems::Restore),
                camera_shake_apply_system.in_set(CameraShakeSystems::Apply),
            ),
        );
    }
}

/// Decays trauma by `decay * dt`, clamped to zero so the shake settles.
fn decay_trauma(trauma: f32, decay: f32, dt: f32) -> f32 {
    (trauma - decay * dt).max(0.0)
}

/// Adds impulse trauma, clamped to the `0..1` range so the shake has a ceiling.
fn add_trauma(trauma: f32, amount: f32) -> f32 {
    (trauma + amount).clamp(0.0, 1.0)
}

/// Maps trauma to a shake amount via the configured exponent. Squaring (the
/// default `2.0`) makes small residual trauma fade out quickly.
fn shake_amount(trauma: f32, exponent: f32) -> f32 {
    trauma.max(0.0).powf(exponent)
}

/// Builds the positional offset from a shake amount, per-axis peak offset, and a
/// unit-ish random sample in `[-1, 1]` per axis.
fn shake_offset(amount: f32, max_offset: Vec3, sample: Vec3) -> Vec3 {
    max_offset * sample * amount
}

/// Builds the rotational kick from a shake amount, per-axis peak kick (radians),
/// and a random sample in `[-1, 1]` per axis.
fn shake_kick(amount: f32, max_kick: Vec3, sample: Vec3) -> Quat {
    let angles = max_kick * sample * amount;
    Quat::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z)
}

/// Un-applies the previous frame's offset and kick so the transform is back to
/// the driver's clean base before any base-writing system runs.
fn camera_shake_restore_system(
    mut q_camera: Query<(&mut Transform, &CameraShakeState), With<CameraShake>>,
) {
    for (mut transform, state) in q_camera.iter_mut() {
        trace!("camera_shake_restore_system: un-applying last offset");
        transform.translation -= state.last_offset;
        transform.rotation = state.last_kick.inverse() * transform.rotation;
    }
}

/// Consumes input, decays trauma, and applies a fresh offset and kick on top of
/// whatever base the driver wrote this frame. A [`CameraShakeSuppressed`]
/// camera goes through the same input/decay bookkeeping but applies zero, so
/// the trauma model never forks per mode.
fn camera_shake_apply_system(
    time: Res<Time>,
    mut q_camera: Query<(
        &CameraShake,
        &mut CameraShakeInput,
        &mut CameraShakeOutput,
        &mut CameraShakeState,
        &mut Transform,
        Has<CameraShakeSuppressed>,
    )>,
) {
    let dt = time.delta_secs();
    let mut rng = rand::rng();

    for (shake, mut input, mut output, mut state, mut transform, suppressed) in q_camera.iter_mut()
    {
        trace!("camera_shake_apply_system: trauma {}", state.trauma);

        // Reset is a floor, not a veto -- it clears trauma first, so a
        // same-frame `add_trauma` still lands and a game can reset and re-kick at once.
        if input.reset {
            state.trauma = 0.0;
            input.reset = false;
        }
        if input.add_trauma != 0.0 {
            state.trauma = add_trauma(state.trauma, input.add_trauma);
            input.add_trauma = 0.0;
        }
        if input.trauma_floor > 0.0 {
            state.trauma = state.trauma.max(input.trauma_floor.min(1.0));
            input.trauma_floor = 0.0;
        }

        state.trauma = decay_trauma(state.trauma, shake.decay, dt);
        let amount = shake_amount(state.trauma, shake.exponent);

        let (offset, kick) = if suppressed || amount <= 0.0 {
            (Vec3::ZERO, Quat::IDENTITY)
        } else {
            // Two INDEPENDENT samples: one sample for both would lock the
            // rotational kick to the translational offset, so the camera would
            // always roll the same way it slid.
            let mut sample = || {
                Vec3::new(
                    rng.random_range(-1.0..1.0),
                    rng.random_range(-1.0..1.0),
                    rng.random_range(-1.0..1.0),
                )
            };
            (
                shake_offset(amount, shake.max_offset, sample()),
                shake_kick(amount, shake.max_kick, sample()),
            )
        };

        transform.translation += offset;
        transform.rotation = kick * transform.rotation;

        state.last_offset = offset;
        state.last_kick = kick;
        output.offset = offset;
        output.kick = kick;
    }
}
