//! Camera framing: where the chase rig anchors (the live centre of mass,
//! eased across a handback) and how far back it sits - the per-mode rig, the
//! wheel zoom, the burn push, the orbit survey dolly, and the velocity lead
//! that keeps the framing speed-invariant.
//!
//! Engine units throughout: a rig offset is a Bevy transform and a lead is
//! measured against an avian velocity, so every distance below is a world
//! unit (10 m) and every speed is a world unit per second (10 m/s). Nothing
//! here is authored.

use avian3d::prelude::{ComputedCenterOfMass, LinearVelocity};
use bevy::prelude::*;
use nova_events::units::prelude::*;
use nova_gameplay::prelude::*;

use super::{
    handback::{handback_anchor_rot, CameraHandbackBlend, HANDBACK_BLEND_SECONDS},
    mode::SpaceshipCameraControlMode,
    rig::{
        SpaceshipCameraController, SpaceshipCameraInputMarker, SpaceshipRotationInputActiveMarker,
    },
    zoom::ChaseZoom,
};
use crate::prelude::*;

pub(super) fn update_chase_camera_input(
    mut commands: Commands,
    time: Res<Time>,
    camera: Single<
        (
            Entity,
            &mut ChaseCameraInput,
            Option<&mut CameraHandbackBlend>,
            Has<ChaseCameraCut>,
        ),
        (With<ChaseCamera>, With<SpaceshipCameraController>),
    >,
    player: Single<
        (&Transform, Option<&ComputedCenterOfMass>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    point_rotation: Single<
        &PointRotationOutput,
        (
            With<SpaceshipCameraInputMarker>,
            With<SpaceshipRotationInputActiveMarker>,
        ),
    >,
) {
    let (camera_entity, mut camera_input, blend, cut) = camera.into_inner();
    // The root the player controls, ship or station.
    let (spaceship_transform, center_of_mass) = player.into_inner();
    let point_rotation = point_rotation.into_inner();

    // Anchor on the live center of mass, not the root origin: a camera anchored
    // at the origin makes a section-stripped wreck appear to orbit an empty
    // point in space. The COM lift lives in the shared helper so aim, locks
    // and the camera agree on the anchor. Every real ship root has a
    // `RigidBody`, which requires the component; the None fallback is defensive
    // (marker-only roots in tests).
    camera_input.anchor_pos =
        crate::sections::live_structure_anchor(spaceship_transform, center_of_mass);

    // An in-flight handback eases the anchor from the direction the
    // camera held at disengage onto the live rig; mouse motion during the
    // blend moves the live target, so it converges to wherever the player
    // is looking. Everywhere else the rig drives directly.
    let live = **point_rotation;
    camera_input.anchor_rot = match blend {
        Some(_) if cut => {
            commands
                .entity(camera_entity)
                .remove::<CameraHandbackBlend>();
            live
        }
        Some(mut blend) => {
            let dt = time.delta_secs();
            if dt > 0.0 {
                blend.elapsed += dt;
            }
            if blend.elapsed >= HANDBACK_BLEND_SECONDS {
                commands
                    .entity(camera_entity)
                    .remove::<CameraHandbackBlend>();
                live
            } else {
                handback_anchor_rot(blend.from, live, blend.elapsed)
            }
        }
        None => live,
    };
}

/// Chase smoothing for the gameplay camera modes (`ChaseCamera::smoothing`;
/// 0.0 = bolted on). Gives the camera weight: it trails the hull into and out
/// of maneuvers instead of teleporting with it. Deliberate default from the
/// flight-feel retune.
pub(super) const CAMERA_SMOOTHING: f32 = 0.15;

/// Seconds of velocity lead that cancel the chase lerp's steady-state lag at
/// the given smoothing and frame delta. `lerp_and_snap` keeps `r =
/// (smoothing^7)^dt` of the remaining error each frame, so a camera tracking an
/// anchor that advances `v * dt` per frame settles `v * dt * r / (1 - r)`
/// BEHIND its rig position - about 20 u at 300 u/s and 60 fps with the shipped
/// 0.15 (the "camera zooms out too much at speed" was never a designed zoom).
/// Leading the camera offset by exactly this cancels the lag; the focus stays
/// on the true anchor, so framing is speed-invariant and the steady camera
/// distance is the RIG distance at any cruise speed - the cap the playtest
/// asked for, by construction. (The discrete form, not the continuous tau =
/// -1/(7 ln s): at 60 fps the difference is a visible 2.4 u overshoot at 300
/// u/s.)
fn chase_lag_lead_seconds(smoothing: f32, dt: f32) -> f32 {
    if smoothing <= 0.0 || smoothing >= 1.0 || dt <= 0.0 {
        // A rigid camera has no lag; a smoothing of 1.0 never converges and
        // has no finite lead either - both degenerate to no compensation.
        return 0.0;
    }
    let remaining = smoothing.powi(7).powf(dt);
    if remaining >= 1.0 - f32::EPSILON {
        return 0.0;
    }
    dt * remaining / (1.0 - remaining)
}

/// How far outside a hull's own physical envelope
/// ([`HullEnvelopeRadius`]) the camera stands.
///
/// The envelope is the collider reach; the visible skin, its greebles and its
/// running lights live in the gap, and a camera parked on that surface frames
/// plating instead of a ship. A FIXED metric gap, the same one the HUD shells
/// keep: a clearance that scaled with hull size would put the carrier's camera
/// a kilometre out for the same picture.
pub const CAMERA_HULL_CLEARANCE: Meters = Meters(5.0);

/// The fraction of the live rig distance a fully extended burn push moves the
/// camera back (anchor-frame -Z, away from the hull).
///
/// A fraction and not a distance, because the rig distance is already what
/// tracks hull size: the old fixed 30 m was a lurch behind a 49 m skiff and
/// nothing behind a 195 m carrier. Flat: throttle, heat and acceleration do
/// not scale it, so a modulated brake cannot breathe the zoom.
const BURN_PUSH_RIG_FRACTION: f32 = 0.15;

/// How long the forward main-drive command must stay quiet without a break to
/// release the burn push, seconds of fixed (virtual) time. Engaging needs no
/// hold. The gaps between the autopilot's brake pulses and orbit micro-burns
/// end inside it, so the camera does not ease home and back out between them.
const BURN_PUSH_DEBOUNCE_SECONDS: f32 = 0.5;

/// The chase camera's burn push, on the player ship root: whether the camera
/// leans back, how long [`MainDriveCommanded`] has been quiet without a break
/// while engaged, and how far the lean has eased out.
///
/// Stepped in `FixedUpdate` by [`update_burn_push`], on the same clock as the
/// command, so pause freezes it and the render rate cannot change the timing.
/// Required by [`MainDriveCommanded`], so a respawned hull starts disengaged.
/// A save keeps the player's in its [`CameraView`](super::CameraView), so a
/// Load leans the camera as far as the world that never exited.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct BurnPush {
    /// The camera holds its lean instead of easing home. Set on the first
    /// commanded tick, cleared after [`BURN_PUSH_DEBOUNCE_SECONDS`] of quiet.
    engaged: bool,
    /// Contiguous seconds the command has been quiet while `engaged`.
    disagreeing: f32,
    /// The share of the [`BURN_PUSH_RIG_FRACTION`] lean applied, 0 to 1.
    /// Spools out on commanded ticks and home after the release at the
    /// thruster spool rates, so the camera target never moves a whole rig
    /// fraction in one tick.
    extension: f32,
}

impl BurnPush {
    /// Whether the saved fields can come from a step: finite, a quiet time
    /// of 0 up to the debounce while engaged and 0 while not, and an
    /// extension of 0 to 1.
    pub fn is_valid(&self) -> bool {
        let quiet = if self.engaged {
            (0.0..BURN_PUSH_DEBOUNCE_SECONDS).contains(&self.disagreeing)
        } else {
            self.disagreeing == 0.0
        };
        quiet && (0.0..=1.0).contains(&self.extension)
    }

    /// One fixed tick of `dt` seconds with the forward drive `commanded` or
    /// not, spooling the extension at `up_rate` and `down_rate` (1/s).
    ///
    /// A commanded tick engages and eases the extension out on that tick. A
    /// quiet tick while engaged holds the extension, so a tap leans only as
    /// far as its lit ticks took it and a gap never eases it back in. Releases
    /// on the quiet tick nearest the debounce: half a tick of slack, so an
    /// `f32` sum of `dt` that lands a hair short of it (fifteen 1/30 s ticks)
    /// cannot add a tick at any fixed rate. The extension eases home from the
    /// release tick.
    fn step(self, commanded: bool, dt: f32, up_rate: f32, down_rate: f32) -> Self {
        let (engaged, disagreeing) = if commanded || !self.engaged {
            (commanded, 0.0)
        } else {
            let disagreeing = self.disagreeing + dt;
            if disagreeing + 0.5 * dt >= BURN_PUSH_DEBOUNCE_SECONDS {
                (false, 0.0)
            } else {
                (true, disagreeing)
            }
        };
        let target = match (commanded, engaged) {
            (true, _) => 1.0,
            (false, true) => self.extension,
            (false, false) => 0.0,
        };
        Self {
            engaged,
            disagreeing,
            extension: crate::flight::spool(self.extension, target, up_rate, down_rate, dt),
        }
    }
}

/// Steps the player's forward main-drive command into the camera's
/// [`BurnPush`], which debounces the release, and eases its extension at the
/// [`FlightSettings`] spool rates, once per fixed tick after the flight layer
/// writes the command.
///
/// The spool rates only pace the camera: the live thruster inputs, throttle and
/// heat never reach it.
pub(super) fn update_burn_push(
    time: Res<Time>,
    settings: Res<FlightSettings>,
    mut q_ship: Query<(&MainDriveCommanded, &mut BurnPush), With<PlayerSpaceshipMarker>>,
) {
    let dt = time.delta_secs();
    for (commanded, mut push) in &mut q_ship {
        *push = push.step(
            **commanded,
            dt,
            settings.spool_up_rate,
            settings.spool_down_rate,
        );
    }
}

/// Survey dolly while parked in orbit: the camera distance grows to this
/// multiple of the planned ring radius, so the orbited body, the ring and the
/// surrounding area read as a whole instead of the hull filling the screen.
/// Playtest knob.
const SURVEY_RING_FACTOR: f32 = 1.4;

/// Cap on how far BEYOND the hull's cleared rig the survey dolly may go, world
/// units, so a giant well cannot push the camera out to where the scene is
/// specks. Measured from the hull's own envelope plus
/// [`CAMERA_HULL_CLEARANCE`], not from the anchor: a flat cap that ignored hull
/// size would dolly a carrier barely clear of its own stern. Playtest knob.
const SURVEY_MAX_DISTANCE: f32 = 250.0;

/// Each control mode's AUTHORED camera composition: `(offset, focus_offset)`,
/// world units, framed on a small craft. Normal is the standard chase view,
/// Turret is closer and elevated with its focus pushed ahead so the hull leaves
/// the combat area clear, FreeLook is the wider view.
///
/// These are compositions, not distances: a hull too big to fit inside one
/// grows it uniformly ([`hull_clearance_scale`]) rather than reframing it, so
/// every ship is shot the same way at whatever size it needs.
fn mode_camera_rig(mode: &SpaceshipCameraControlMode) -> (Vec3, Vec3) {
    match mode {
        SpaceshipCameraControlMode::Normal => {
            (Vec3::new(0.0, 5.0, -20.0), Vec3::new(0.0, 0.0, 20.0))
        }
        SpaceshipCameraControlMode::FreeLook => (Vec3::new(0.0, 10.0, -30.0), Vec3::ZERO),
        SpaceshipCameraControlMode::Turret => {
            (Vec3::new(0.0, 5.0, -10.0), Vec3::new(0.0, 0.0, 50.0))
        }
    }
}

/// How much the authored composition has to grow for the camera to stand
/// [`CAMERA_HULL_CLEARANCE`] outside a hull whose envelope is `envelope` world
/// units.
///
/// Never below 1.0: the mode rigs ARE the framing, so a hull that already fits
/// inside one is shot exactly as it is shipped today, and only a hull that
/// would swallow the camera moves it. Uniform, so the composition - the lift,
/// the lead ahead, the angle - survives the growth.
fn hull_clearance_scale(base_offset: Vec3, envelope: f32) -> f32 {
    let base = base_offset.length();
    if base <= f32::EPSILON {
        return 1.0;
    }
    ((envelope + CAMERA_HULL_CLEARANCE.to_engine()) / base).max(1.0)
}

/// The hull-cleared rig for `mode` on a hull of `envelope` world units, dollied
/// out to `zoom` times its distance: the authored composition grown to clear
/// the hull, with the gameplay smoothing. The zoom moves only the camera; the
/// focus stays where the composition puts it.
///
/// [`update_camera_rig`] composes the survey dolly, the burn push and the
/// velocity lead onto this every frame; the controller observer stamps it
/// with the session zoom, so a camera inserted into a big hull opens OUTSIDE it
/// instead of wearing a cutter-sized rig for its first frame.
pub(super) fn spaceship_camera_rig(
    mode: &SpaceshipCameraControlMode,
    envelope: f32,
    zoom: f32,
) -> ChaseCamera {
    let (offset, focus_offset) = mode_camera_rig(mode);
    let scale = hull_clearance_scale(offset, envelope);
    ChaseCamera {
        offset: offset * scale * zoom,
        focus_offset: focus_offset * scale,
        smoothing: CAMERA_SMOOTHING,
    }
}

/// Where the chase camera stands the moment it opens on a hull of `envelope`
/// world units at the session `zoom` level, anchored at `anchor` and facing
/// `facing`.
///
/// The SAME composition [`spaceship_camera_rig`] gives, resolved to a pose:
/// this is the rig's own settled answer, not an approximation of it, so the
/// frame the scenario opens on is the frame the chase camera would have eased
/// to. A scenario spawns its camera before the player hull exists, and a fixed
/// pose there opened a big hull from inside its own plate and a distant player
/// on empty space.
///
/// Engine units, like everything else in this module: `envelope` is a world
/// unit reach and the returned transform is a Bevy transform.
pub fn chase_camera_opening_pose(
    anchor: Vec3,
    facing: Quat,
    envelope: f32,
    zoom: f32,
) -> Transform {
    let rig = spaceship_camera_rig(&SpaceshipCameraControlMode::Normal, envelope, zoom);
    // `chase_camera_update_state_system`'s frame, written out: the rig's own Z
    // counts FORWARD, so a rig standing behind the hull has a negative one.
    let behind = |offset: Vec3| facing * Vec3::new(offset.x, offset.y, -offset.z);
    Transform::from_translation(anchor + behind(rig.offset))
        .looking_at(anchor + behind(rig.focus_offset), facing * Vec3::Y)
}

/// The survey dolly scale for the current autopilot state: while parked
/// in a PLANNED orbit the mode offset stretches so the camera distance
/// reaches `plan.radius * SURVEY_RING_FACTOR` (capped, never closer than
/// the mode's own hull-cleared rig) - the ring radius IS the area to
/// visualize, so the dolly adapts to the orbit scale. 1.0 (no dolly)
/// everywhere else, including the plan-less first orbit tick. Both bounds
/// carry the hull: `base_len` is already the cleared rig, and the cap is
/// measured out from the same cleared distance. Pure for unit testing.
fn survey_scale(action: Option<&AutopilotAction>, base_len: f32, envelope: f32) -> f32 {
    let Some(AutopilotAction::Orbit {
        plan: Some(plan), ..
    }) = action
    else {
        return 1.0;
    };
    if base_len <= f32::EPSILON {
        return 1.0;
    }
    // min-then-max, not clamp: f32::clamp panics when min > max, and both
    // bounds are playtest knobs - a knob turn (or a future rig longer than
    // the cap) must degrade to "no dolly", not a per-frame panic.
    (plan.radius * SURVEY_RING_FACTOR)
        .min(envelope + CAMERA_HULL_CLEARANCE.to_engine() + SURVEY_MAX_DISTANCE)
        .max(base_len)
        / base_len
}

/// Applies the whole camera rig, every frame: `offset = mode rig * hull
/// clearance * (wheel zoom or survey dolly) + burn push`, the mode's focus
/// offset, and the gameplay smoothing. Per-frame ownership (not on mode change) is
/// load-bearing: player death removes `ChaseCamera` and respawn re-inserts one,
/// so anything applied only on `mode.is_changed()` is silently lost after the
/// first life. The hull clearance grows the composition until the camera stands
/// outside the live [`HullEnvelopeRadius`] - without it the Turret rig parks
/// 10 u back inside a hull that reaches 19.5 u. The burn push is the debounced
/// [`BurnPush`], so autopilot burns push too, and the smoothing eases the
/// camera out and home. In
/// FreeLook/Turret the offset lives in the mouse-rig frame, so the push is a
/// dolly-out rather than a hull-frame lean; acceptable juice either way. The
/// survey dolly (engaged ORBIT) applies in Normal and FreeLook but NOT Turret -
/// a fight while orbiting should not be fought from survey range - and rides
/// the same per-frame smoothing as everything else, so engage and breakout ease
/// exactly like a mode switch instead of snapping. The wheel zoom rides that
/// smoothing as well; inside a planned orbit the wheel overrides the survey
/// distance ([`ChaseZoom`]).
pub(super) fn update_camera_rig(
    time: Res<Time>,
    mode: Res<SpaceshipCameraControlMode>,
    mut zoom: ResMut<ChaseZoom>,
    camera: Single<
        (&mut ChaseCamera, &ChaseCameraInput, Has<ChaseCameraCut>),
        With<SpaceshipCameraController>,
    >,
    spaceship: Single<
        (
            Entity,
            &BurnPush,
            Option<&LinearVelocity>,
            Option<&HullEnvelopeRadius>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_autopilot: Query<&Autopilot>,
) {
    // The rig sizes from the controlled root's own envelope: a station is
    // 100 to 1,500 m, so a ship's offset would stand inside it.
    let (ship, burn_push, ship_velocity, envelope) = spaceship.into_inner();
    let (mut camera, camera_input, cut) = camera.into_inner();

    let envelope = envelope.map_or(0.0, |envelope| **envelope);
    let (base_offset, focus_offset) = mode_camera_rig(&mode);
    let hull_scale = hull_clearance_scale(base_offset, envelope);
    let base_offset = base_offset * hull_scale;
    let focus_offset = focus_offset * hull_scale;
    let action = q_autopilot.get(ship).ok().map(|a| &a.action);
    let planned_orbit = matches!(action, Some(AutopilotAction::Orbit { plan: Some(_), .. }));
    let scale = zoom.drain_scale(
        matches!(*mode, SpaceshipCameraControlMode::Turret),
        planned_orbit.then(|| survey_scale(action, base_offset.length(), envelope)),
    );
    // Velocity lead: cancel the chase lerp's steady-state lag (see
    // chase_lag_tau) so the camera holds the rig distance at any cruise speed.
    // Expressed in the anchor rotation frame because the chase rig re-rotates
    // the offset by anchor_rot; the offset convention is world = rot * (x, y, -z),
    // hence the z sign flip. The lead moves only the CAMERA - focus_offset
    // stays untouched, so the look-at point (and the ship's framing) is
    // identical at every speed.
    let world_lead = if cut {
        Vec3::ZERO
    } else {
        ship_velocity.map(|v| v.0).unwrap_or(Vec3::ZERO)
            * chase_lag_lead_seconds(CAMERA_SMOOTHING, time.delta_secs())
    };
    let local_lead = camera_input.anchor_rot.inverse() * world_lead;
    let offset_lead = Vec3::new(local_lead.x, local_lead.y, -local_lead.z);

    let rig = base_offset * scale;
    let push = rig.length() * BURN_PUSH_RIG_FRACTION * burn_push.extension;
    camera.offset = rig + Vec3::new(0.0, 0.0, -push) + offset_lead;
    camera.focus_offset = focus_offset;
    camera.smoothing = CAMERA_SMOOTHING;
}
