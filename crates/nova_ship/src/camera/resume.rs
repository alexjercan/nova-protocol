//! The player's view as a saved world keeps it, and how a Load shows it again.
//!
//! The save takes the chase smoothing's anchor as the saved frame's solve
//! left it, in world space: the point the base chase solve stands the camera
//! at and eases from on the next frame. This record seeds the chase solve
//! rather than storing the final camera transform with shake or a scripted
//! pose applied. It also keeps any active handback that feeds the solve's
//! look direction, as that frame advanced it.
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
    handback::{CameraHandbackBlend, HANDBACK_BLEND_SECONDS},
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
    /// Whether the controller is easing from autopilot back to manual look.
    pub handback: SavedCameraHandbackType,
}

/// The saved state of the camera controller's handback transition.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub enum SavedCameraHandbackType {
    /// Manual look has no handback in progress.
    Inactive,
    /// Resume the existing blend without reseeding it or resetting its time.
    Active {
        /// World-space direction held at disengage.
        from: Quat,
        /// Seconds already elapsed in the transition.
        elapsed: f32,
    },
}

impl CameraView {
    /// The player camera as this frame shows it, without shake or a scripted
    /// pose, or `None` while the controller, one of its look rigs or a solved
    /// pose does not exist yet.
    ///
    /// Run it at the end of the frame, after the chase solve: the anchor and
    /// the handback are then this frame's, and a Load's first tick solves
    /// from them as the saved world's next frame does.
    pub fn capture(world: &mut World) -> Option<Self> {
        let (state, blend) = world
            .query_filtered::<
                (&ChaseCameraState, Option<&CameraHandbackBlend>),
                With<SpaceshipCameraController>,
            >()
            .single(world)
            .ok()?;
        let anchor = state.solved.map(|_| state.anchor_pos)?;
        let handback = blend.map_or(SavedCameraHandbackType::Inactive, |blend| {
            SavedCameraHandbackType::Active {
                from: blend.from,
                elapsed: blend.elapsed,
            }
        });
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
            handback,
        })
    }

    /// # Errors
    ///
    /// A non-finite anchor, a look that is not a finite unit
    /// quaternion, a zoom that is not finite or is outside 1 to
    /// `CHASE_ZOOM_MAX`, a burn push no step makes, or a handback outside its
    /// active interval.
    pub fn validate(&self) -> Result<(), CameraViewFault> {
        if !self.anchor.is_finite() {
            return Err(CameraViewFault::NonFinitePosition(self.anchor));
        }
        for rotation in [self.steer, self.free_look, self.turret] {
            if !rotation.is_finite() || !rotation.is_normalized() {
                return Err(CameraViewFault::NonUnitRotation(rotation));
            }
        }
        if let SavedCameraHandbackType::Active { from, elapsed } = self.handback {
            if !from.is_finite() || !from.is_normalized() {
                return Err(CameraViewFault::NonUnitRotation(from));
            }
            if !(0.0..HANDBACK_BLEND_SECONDS).contains(&elapsed) {
                return Err(CameraViewFault::InvalidHandbackElapsed(elapsed));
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
    /// An active handback has a non-finite, negative or completed clock.
    InvalidHandbackElapsed(f32),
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
            Self::InvalidHandbackElapsed(elapsed) => write!(
                f,
                "the active camera handback elapsed {elapsed} is outside [0, {HANDBACK_BLEND_SECONDS})"
            ),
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

/// A body as the saved frame shows it: the inputs the camera, the screen
/// marks and the voices place against besides its physics pose.
///
/// A displayed frame shows an interpolated body: its [`Transform`] trails
/// the physics pose a save keeps by up to one fixed step, blended by the
/// fixed clock's overstep ([`restore_fixed_overstep`]). The camera aims at the
/// player's transform, lifted to the live center of mass, and avian computes
/// the center of mass only on a fixed step. A Load puts all of it back on
/// every saved body on its apply frame, so that frame shows each ship, rock
/// and round where the saved frame showed it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct ShownBodyPose {
    /// The eased transform the frame showed.
    pub transform: Transform,
    /// The easing's translation start and end; `None` where the body had
    /// no easing under way.
    pub translation_easing: (Option<Vec3>, Option<Vec3>),
    /// The easing's rotation start and end; `None` where the body had no
    /// easing under way.
    pub rotation_easing: (Option<Quat>, Option<Quat>),
    /// The live center of mass, in the body's frame; `None` for a body avian
    /// keeps no mass properties for.
    pub center_of_mass: Option<Vec3>,
}

impl ShownBodyPose {
    /// Every body an easing shows, in no order.
    pub fn eased_bodies(world: &World) -> Vec<Entity> {
        // One query per easing: a filter naming a component the world never
        // saw finds nothing at all, so an `Or` of both would drop every body
        // when only one kind of easing exists.
        let mut bodies: Vec<Entity> = world
            .try_query_filtered::<Entity, With<TranslationEasingState>>()
            .map_or_else(Vec::new, |mut query| query.iter(world).collect());
        if let Some(mut query) = world.try_query_filtered::<Entity, With<RotationEasingState>>() {
            bodies.extend(query.iter(world));
        }
        bodies.sort_unstable();
        bodies.dedup();
        bodies
    }

    /// The pose `body` shows now, or `None` when it has no transform.
    pub fn capture(world: &World, body: Entity) -> Option<Self> {
        let entity = world.get_entity(body).ok()?;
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
        })
    }

    /// Show `body` as the saved frame did. Run it on the Load's apply
    /// frame, after the thaw wrote the saved physics pose and before the
    /// camera solves, and [`Self::settle`] in `Last` of it.
    pub fn restore(self, world: &mut World, body: Entity) {
        let Ok(mut entity) = world.get_entity_mut(body) else {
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
        resume_shown_pose(world, body);
    }

    /// Date the restored transform of `body` to the last easing, as the
    /// easing's own write is dated. The easing drops a blend whose transform
    /// changed after it and matches neither end, which a blended pose never
    /// does; the transform propagated on the apply frame before this runs.
    pub fn settle(world: &mut World, body: Entity) {
        let Some(eased) = world.get_resource::<LastEasingTick>().map(|tick| **tick) else {
            return;
        };
        if let Some(mut transform) = world
            .get_entity_mut(body)
            .ok()
            .and_then(|entity| entity.into_mut::<Transform>())
        {
            transform.set_last_changed(eased);
        }
    }
}

/// The fixed clock's overstep now: how far every easing has blended, and
/// when the next fixed step runs. `ZERO` in an app with no fixed clock.
pub fn fixed_overstep(world: &World) -> std::time::Duration {
    world
        .get_resource::<Time<Fixed>>()
        .map_or(std::time::Duration::ZERO, Time::overstep)
}

/// Put back the fixed clock's overstep a save kept ([`fixed_overstep`]).
pub fn restore_fixed_overstep(world: &mut World, overstep: std::time::Duration) {
    if let Some(mut time) = world.get_resource_mut::<Time<Fixed>>() {
        let live = time.overstep();
        time.discard_overstep(live);
        time.accumulate_overstep(overstep);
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
