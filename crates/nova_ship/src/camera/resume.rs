//! The player's view as a saved world keeps it, and how a Load shows it again.
//!
//! The save takes the chase smoothing's anchor as the last displayed frame
//! left it, in world space: the point the base chase solve stands the camera
//! at and eases from. The camera's rotation follows from that anchor and the
//! ship's pose, which the save keeps, so it is not saved. Shake and a scripted
//! pose come after the solve, so neither is saved. A Load opens the chase at
//! that anchor, so its first frame eases and solves as the next frame of the
//! saved world does.
//!
//! The save also takes each look rig's output as it is, in world space: the
//! Normal rig the ship steers by, the FreeLook rig, and the Turret rig whose
//! ray the player's turrets aim along without a lock. A Load opens each rig
//! there, so the ship steers and the turrets aim as in the saved world. It
//! takes the player ship's [`BurnPush`] too, so the camera leans as far
//! back on the first loaded tick as it did on the next tick of the save.

use avian3d::prelude::ComputedCenterOfMass;
use bevy::prelude::*;
use bevy_transform_interpolation::{LastEasingTick, RotationEasingState, TranslationEasingState};
use nova_gameplay::prelude::*;

use super::{
    chase::ChaseCameraState,
    framing::BurnPush,
    rig::{
        SpaceshipCameraController, SpaceshipCameraFreeLookInputMarker,
        SpaceshipCameraNormalInputMarker, SpaceshipCameraTurretInputMarker,
    },
    zoom::{ChaseZoom, CHASE_ZOOM_MAX},
};

#[cfg(test)]
mod tests;

/// The player's camera as a saved world keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct CameraView {
    /// The chase smoothing's anchor, the point the camera stands at, world
    /// space, engine units. It is world space and not relative to the ship:
    /// the save keeps the ship's pose exactly, and a trip through the ship's
    /// frame rounds the anchor by a few ulps, which the next frame's ease
    /// and every listener-relative sound and screen-space mark then show.
    pub anchor: Vec3,
    /// The Normal rig's look, the one the ship steers by, in world space.
    pub steer: Quat,
    /// The FreeLook rig's look, in world space.
    pub free_look: Quat,
    /// The Turret rig's look, in world space.
    pub turret: Quat,
    /// The session zoom level, 1 to `CHASE_ZOOM_MAX`.
    pub zoom: f32,
    /// The player ship's burn push: how far the camera leans back.
    pub burn_push: BurnPush,
}

impl CameraView {
    /// The player camera as the last displayed frame showed it, without
    /// shake or a scripted pose, or `None` while the controller, one of its
    /// look rigs or a solved pose does not exist yet.
    ///
    /// Run it in `Update`: the anchor is then the last displayed frame's.
    pub fn capture(world: &mut World) -> Option<Self> {
        let anchor = world
            .query_filtered::<&ChaseCameraState, With<SpaceshipCameraController>>()
            .single(world)
            .ok()
            .and_then(|state| state.solved.map(|_| state.anchor_pos))?;
        let steer = rig_output::<SpaceshipCameraNormalInputMarker>(world)?;
        let free_look = rig_output::<SpaceshipCameraFreeLookInputMarker>(world)?;
        let turret = rig_output::<SpaceshipCameraTurretInputMarker>(world)?;
        let burn_push = *world
            .query_filtered::<&BurnPush, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
            .single(world)
            .ok()?;
        Some(Self {
            anchor,
            steer,
            free_look,
            turret,
            zoom: world.resource::<ChaseZoom>().manual,
            burn_push,
        })
    }

    /// # Errors
    ///
    /// A non-finite anchor, a look that is not a finite unit
    /// quaternion, a zoom that is not finite or is outside 1 to
    /// `CHASE_ZOOM_MAX`, or a burn push no step makes.
    pub fn validate(&self) -> Result<(), CameraViewFault> {
        if !self.anchor.is_finite() {
            return Err(CameraViewFault::NonFinitePosition(self.anchor));
        }
        for rotation in [self.steer, self.free_look, self.turret] {
            if !rotation.is_finite() || !rotation.is_normalized() {
                return Err(CameraViewFault::NonUnitRotation(rotation));
            }
        }
        if !(1.0..=CHASE_ZOOM_MAX).contains(&self.zoom) {
            return Err(CameraViewFault::ZoomOutOfRange(self.zoom));
        }
        if !self.burn_push.is_valid() {
            return Err(CameraViewFault::InvalidBurnPush(self.burn_push));
        }
        Ok(())
    }
}

/// Why a saved view cannot open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraViewFault {
    /// The position is NaN or infinite.
    NonFinitePosition(Vec3),
    /// A rotation is not a finite unit quaternion.
    NonUnitRotation(Quat),
    /// The zoom is not finite or is outside 1 to `CHASE_ZOOM_MAX`.
    ZoomOutOfRange(f32),
    /// The burn push holds a quiet time or extension no step makes.
    InvalidBurnPush(BurnPush),
}

impl std::fmt::Display for CameraViewFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFinitePosition(position) => {
                write!(f, "the position {position} is not finite")
            }
            Self::NonUnitRotation(rotation) => {
                write!(f, "the rotation {rotation} is not a unit quaternion")
            }
            Self::ZoomOutOfRange(zoom) => {
                write!(f, "the zoom {zoom} is outside 1 to {CHASE_ZOOM_MAX}")
            }
            Self::InvalidBurnPush(push) => {
                write!(f, "the burn push {push:?} is not one a step makes")
            }
        }
    }
}

/// The view the next player camera opens at. The first
/// `insert_camera_controller` takes it; a later respawn opens the default.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ResumedCameraView(
    /// The saved view.
    pub CameraView,
);

/// The player ship as the last displayed frame showed it: the inputs the
/// camera solves from besides [`CameraView`].
///
/// A displayed frame shows an interpolated ship: its [`Transform`] trails the
/// physics pose a save keeps by up to one fixed step, blended by the fixed
/// clock's overstep. The camera aims at that transform, lifted to the live
/// center of mass, and avian computes the center of mass only on a fixed
/// step. A Load puts all of it back on its apply frame, so that frame aims
/// the camera as the saved frame did, and every voice and screen mark the
/// first loaded tick places against the camera matches the saved world.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct ShownShipPose {
    /// The eased transform the frame showed.
    pub transform: Transform,
    /// The easing's translation start and end; `None` where the ship had
    /// no easing under way.
    pub translation_easing: (Option<Vec3>, Option<Vec3>),
    /// The easing's rotation start and end; `None` where the ship had no
    /// easing under way.
    pub rotation_easing: (Option<Quat>, Option<Quat>),
    /// The live center of mass, in the ship's frame; `None` for a ship avian
    /// keeps no mass properties for.
    pub center_of_mass: Option<Vec3>,
    /// The fixed clock's overstep, which sets how far the easing blended
    /// and when the next fixed step runs.
    pub overstep: std::time::Duration,
}

impl ShownShipPose {
    /// The pose `ship` shows now, or `None` when it has no transform.
    pub fn capture(world: &World, ship: Entity) -> Option<Self> {
        let entity = world.get_entity(ship).ok()?;
        let transform = *entity.get::<Transform>()?;
        let translation_easing = entity
            .get::<TranslationEasingState>()
            .map_or((None, None), |easing| (easing.start, easing.end));
        let rotation_easing = entity
            .get::<RotationEasingState>()
            .map_or((None, None), |easing| (easing.start, easing.end));
        Some(Self {
            transform,
            translation_easing,
            rotation_easing,
            center_of_mass: entity.get::<ComputedCenterOfMass>().map(|com| com.0),
            overstep: world
                .get_resource::<Time<Fixed>>()
                .map_or(std::time::Duration::ZERO, Time::overstep),
        })
    }

    /// Show `ship` as the saved frame did. Run it on the Load's apply frame
    /// before the camera solves, and [`Self::settle`] in `Last` of it.
    pub fn restore(self, world: &mut World, ship: Entity) {
        if let Some(mut time) = world.get_resource_mut::<Time<Fixed>>() {
            let overstep = time.overstep();
            time.discard_overstep(overstep);
            time.accumulate_overstep(self.overstep);
        }
        let Ok(mut entity) = world.get_entity_mut(ship) else {
            return;
        };
        if let Some(mut transform) = entity.get_mut::<Transform>() {
            *transform = self.transform;
        }
        if let Some(mut easing) = entity.get_mut::<TranslationEasingState>() {
            (easing.start, easing.end) = self.translation_easing;
        }
        if let Some(mut easing) = entity.get_mut::<RotationEasingState>() {
            (easing.start, easing.end) = self.rotation_easing;
        }
        if let (Some(com), Some(mut computed)) = (
            self.center_of_mass,
            entity.get_mut::<ComputedCenterOfMass>(),
        ) {
            computed.0 = com;
        }
    }

    /// Date the restored transform of `ship` to the last easing, as the
    /// easing's own write is dated. The easing drops a blend whose transform
    /// changed after it and matches neither end, which a blended pose never
    /// does; the transform propagated on the apply frame before this runs.
    pub fn settle(world: &mut World, ship: Entity) {
        let Some(eased) = world.get_resource::<LastEasingTick>().map(|tick| **tick) else {
            return;
        };
        if let Some(mut transform) = world
            .get_entity_mut(ship)
            .ok()
            .and_then(|entity| entity.into_mut::<Transform>())
        {
            transform.set_last_changed(eased);
        }
    }
}

/// The output of the one look rig that carries `M`.
fn rig_output<M: Component>(world: &mut World) -> Option<Quat> {
    world
        .query_filtered::<&PointRotationOutput, With<M>>()
        .single(world)
        .ok()
        .map(|output| output.0)
}
