//! Camera framing: where the chase rig anchors (the live centre of mass,
//! eased across a handback) and how far back it sits - the per-mode rig, the
//! wheel zoom, the orbit survey dolly, and the velocity lead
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
/// Leading the camera by exactly this cancels the lag; the focus stays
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
/// [`update_camera_rig`] adds the survey dolly every frame.
/// The controller observer applies the session zoom so a large hull opens
/// with its own framing on the first frame.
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
        ..default()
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

/// Size the rig to the live hull and apply wheel zoom or the ORBIT survey distance.
pub(super) fn update_camera_rig(
    time: Res<Time>,
    mode: Res<SpaceshipCameraControlMode>,
    mut zoom: ResMut<ChaseZoom>,
    mut camera: Single<&mut ChaseCamera, With<SpaceshipCameraController>>,
    spaceship: Single<
        (Entity, Option<&LinearVelocity>, Option<&HullEnvelopeRadius>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_autopilot: Query<&Autopilot>,
) {
    // The rig sizes from the controlled root's own envelope: a station is
    // 100 to 1,500 m, so a ship's offset would stand inside it.
    let (ship, ship_velocity, envelope) = spaceship.into_inner();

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
    // The solver applies this lead only while smoothing. A cut can arrive
    // after the rig runs, and the focus stays on the true anchor at any speed.
    camera.velocity_lead = ship_velocity.map_or(Vec3::ZERO, |v| v.0)
        * chase_lag_lead_seconds(CAMERA_SMOOTHING, time.delta_secs());

    camera.offset = base_offset * scale;
    camera.focus_offset = focus_offset;
    camera.smoothing = CAMERA_SMOOTHING;
}
