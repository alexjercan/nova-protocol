//! A Bevy plugin that implements a smooth chase camera with configurable offset,
//! smoothing, and look-ahead behavior.
//!
//! ## Overview
//!
//! The `ChaseCameraPlugin` provides functionality for attaching a chase-style
//! third-person camera to any entity. The camera follows the target with a
//! configurable positional offset, smoothly interpolates toward its desired
//! location, and automatically rotates to look ahead of the target using a
//! separate focus offset.
//!
//! The system is split into three conceptual parts:
//!
//! 1. **`ChaseCamera`** - the main configuration component describing how the
//!    camera should behave (offset, look-ahead offset, smoothing).
//! 2. **`ChaseCameraInput`** - a driver component that external systems can
//!    update each frame to tell the camera *where the target is* and *which
//!    rotation to orbit around*.
//! 3. **`ChaseCameraState`** - internal state used for smooth interpolation.
//!
//! This separation allows your game logic or player controller to update
//! `ChaseCameraInput` freely without worrying about camera smoothing logic.
//!
//! ## Usage
//!
//! ```rust
//! # use bevy::prelude::*;
//! # use nova_ship::prelude::{ChaseCamera, ChaseCameraInput};
//! # fn setup(mut commands: Commands) {
//! commands.spawn((
//!     Camera3d::default(),
//!     ChaseCamera {
//!         offset: Vec3::new(0.0, 5.0, -20.0),
//!         focus_offset: Vec3::new(0.0, 0.0, 20.0),
//!         smoothing: 0.1,
//!         ..default()
//!     },
//! ));
//! # }
//!
//! // In your player movement system:
//! # fn player_movement(input: &mut ChaseCameraInput, player_position: Vec3, player_rotation: Quat) {
//! input.anchor_pos = player_position;
//! input.anchor_rot = player_rotation;
//! # }
//! ```
//!
//! After inserting `ChaseCamera`, the plugin automatically initializes required
//! components and ensures the camera updates after gameplay logic.

use bevy::prelude::*;
use nova_gameplay::{
    math::prelude::*,
    prelude::{PointRotation, PointRotationOutput},
};

/// Glob-import surface for the chase camera rig.
pub mod prelude {
    pub use super::{
        chase_rotation_through, point_rigs, shift_chase_cameras, ChaseCamera, ChaseCameraCut,
        ChaseCameraInput, ChaseCameraPlugin, ChaseCameraSystems,
    };
}

/// A component describing how a chase camera should behave.
///
/// The `ChaseCamera` causes a camera to follow a target with a configurable
/// positional offset and smooth interpolation. It can also look ahead of the
/// target using a separate focus offset for improved visual clarity.
///
/// The final camera transform is computed by combining:
/// - `ChaseCameraInput.anchor_pos`  - where the target currently is
/// - `ChaseCameraInput.anchor_rot`  - the rotation the camera should orbit around
/// - `offset`                       - relative position behind or above the target
/// - `focus_offset`                 - point in front of the target to look toward
///
/// The motion is smoothed using a time-based lerp controlled by `smoothing`.
#[derive(Component, Debug, Reflect)]
#[require(Transform)]
pub struct ChaseCamera {
    /// The position offset relative to the target's anchor frame.
    /// Positive Z moves **behind** the target when using the typical -Z forward direction.
    pub offset: Vec3,

    /// World-space compensation for the smoothing lag during steady flight.
    pub velocity_lead: Vec3,

    /// A second offset used to determine the camera's look-at target.
    /// Positive Z looks **ahead** of the target.
    pub focus_offset: Vec3,

    /// Smoothing factor for camera movement.
    ///
    /// `0.0`  -> no smoothing (camera snaps to target)
    /// `1.0`  -> extremely smooth (slowly interpolates)
    pub smoothing: f32,
}

impl Default for ChaseCamera {
    /// The UNFRAMED rig: glued to the anchor, looking the way the anchor
    /// faces, no smoothing. Deliberately not a chase composition - the one it
    /// used to carry was a copy of the player camera's Normal rig, and a copy
    /// sized for a small craft is a copy that parks inside a big hull for the
    /// frame a respawn wears it.
    ///
    /// A driver owns every field. The player camera's is stamped from the live
    /// hull envelope the moment its controller is inserted, so this is what an
    /// undriven rig looks like, not a framing anything ships with.
    fn default() -> Self {
        Self {
            offset: Vec3::ZERO,
            velocity_lead: Vec3::ZERO,
            focus_offset: Vec3::new(0.0, 0.0, 1.0),
            smoothing: 0.0,
        }
    }
}

/// Make the chase camera take its current rig pose on the next solve.
#[derive(Component)]
pub struct ChaseCameraCut;

/// Input component used to drive the chase camera.
///
/// This component defines the "anchor frame" that the camera uses each frame.
/// External systems (such as player controllers or AI controllers) should write
/// to this component to tell the camera **where the target is** and **how the
/// camera's offset frame should be oriented**.
#[derive(Component, Default, Debug, Reflect)]
pub struct ChaseCameraInput {
    /// The rotation representing the target's forward/up frame.
    /// The camera offset and look-at computations are performed in this space.
    pub anchor_rot: Quat,

    /// The target position the camera should follow.
    pub anchor_pos: Vec3,
}

/// Internal state used for smoothing camera motion.
///
/// Not intended to be modified manually.
#[derive(Component, Default, Debug, Reflect)]
pub(super) struct ChaseCameraState {
    /// The smoothed anchor position used to compute the final camera transform.
    pub(super) anchor_pos: Vec3,
    /// The pose the base solve wrote last, before shake and any scripted
    /// pose. A saved world keeps this pose, so a jolt or a cutscene in flight
    /// is not saved as the player's view. `None` until the first sync.
    pub(super) solved: Option<Transform>,
}

/// The system set used by the chase camera plugin.
///
/// Only contains camera sync systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChaseCameraSystems {
    /// Systems that update camera smoothing state and apply transforms.
    Sync,
}

/// Plugin that manages chase camera components.
///
/// Automatically attaches required components, handles cleanup, and manages
/// system execution order so camera updates occur after gameplay input.
pub struct ChaseCameraPlugin;

impl Plugin for ChaseCameraPlugin {
    fn build(&self, app: &mut App) {
        trace!("ChaseCameraPlugin: build");

        app.add_observer(initialize_chase_camera);
        app.add_observer(destroy_chase_camera);

        // PostUpdate, so camera motion is computed after game logic and input
        // systems -- in Update it would lag them by a frame and jitter.
        app.add_systems(
            PostUpdate,
            (
                chase_camera_update_state_system,
                chase_camera_sync_transform_system,
            )
                .chain()
                .in_set(ChaseCameraSystems::Sync),
        );
    }
}

/// Initializes the associated input and state for any newly-added `ChaseCamera`.
///
/// INITIALIZE, never reset: a driver re-stamping the rig on a live camera (the
/// player controller does exactly that when it is re-inserted) must not blank
/// the anchor it is already following, which would snap the camera to the world
/// origin for a frame. `insert_if_new` resolves against the world at flush
/// time, so a driver that seeds the anchor in the same flush keeps it whatever
/// order the observers ran in. A genuine re-add still initializes, because
/// [`destroy_chase_camera`] removes both on removal.
fn initialize_chase_camera(insert: On<Insert<ChaseCamera>>, mut commands: Commands) {
    let entity = insert.entity;
    trace!("initialize_chase_camera: entity {:?}", entity);

    // `try_*`: the insert may be part of a bundle on an entity a later command
    // in the same flush despawns.
    commands
        .entity(entity)
        .try_insert_if_new(ChaseCameraInput::default())
        .try_insert_if_new(ChaseCameraState::default());
}

/// Removes related internal components when the chase camera is removed.
fn destroy_chase_camera(remove: On<Remove<ChaseCamera>>, mut commands: Commands) {
    let entity = remove.entity;
    trace!("destroy_chase_camera: entity {:?}", entity);

    // `try_remove`, since the entity may already be despawned.
    commands
        .entity(entity)
        .try_remove::<(ChaseCameraInput, ChaseCameraState, ChaseCameraCut)>();
}

/// Move every chase camera, and the smoothed position it eases from, by
/// `offset`. Call it when the target jumps by `offset`: the camera keeps its
/// pose to the target until the rig solves its exact destination pose.
pub fn shift_chase_cameras(world: &mut World, offset: Vec3) {
    let mut q_camera = world.query::<(Entity, &mut ChaseCameraState, &mut Transform)>();
    let cameras: Vec<_> = q_camera
        .iter_mut(world)
        .map(|(entity, mut state, mut transform)| {
            state.anchor_pos += offset;
            transform.translation += offset;
            entity
        })
        .collect();
    for camera in cameras {
        world.entity_mut(camera).insert(ChaseCameraCut);
    }
}

/// Point every mouse flight rig at `turn`, so a hull put on that heading is
/// not turned back the moment it flies.
pub fn point_rigs(world: &mut World, turn: Quat) {
    let rigs: Vec<Entity> = world
        .query_filtered::<Entity, With<PointRotationOutput>>()
        .iter(world)
        .collect();
    for rig in rigs {
        world.entity_mut(rig).insert((
            PointRotation {
                initial_rotation: turn,
            },
            PointRotationOutput(turn),
        ));
    }
}

/// The anchor rotation that puts `point` under the centre of the screen once a
/// chase camera with this rig, anchored at `anchor`, has settled: the look a
/// player steers to hold `point` in the middle of the view. Starts from
/// `from`, so the roll the camera already has is kept.
///
/// There is no closed form for a rig with an arbitrary offset, because turning
/// the anchor also swings the camera round it. Each pass turns the rig by the
/// angle between the camera's centre ray and the line to `point`; the camera
/// stands a rig length from the anchor and `point` usually many rig lengths
/// out, so each pass leaves a small share of the error and a few passes
/// converge. A `point` inside the rig's own reach converges slower or not at
/// all, and the result is the last pass.
pub fn chase_rotation_through(chase: &ChaseCamera, anchor: Vec3, point: Vec3, from: Quat) -> Quat {
    /// Passes of the fixed-point solve: enough for a point ten rig lengths
    /// out to settle well inside a pixel.
    const PASSES: usize = 16;
    // `chase_camera_update_state_system`'s frame: the rig's own Z counts
    // FORWARD, so a rig standing behind the hull has a negative one.
    let frame = |offset: Vec3| Vec3::new(offset.x, offset.y, -offset.z);
    let mut rotation = from.normalize();
    for _ in 0..PASSES {
        let camera = anchor + rotation * frame(chase.offset);
        let focus = anchor + rotation * frame(chase.focus_offset);
        let (Some(centre), Some(wanted)) = (
            (focus - camera).try_normalize(),
            (point - camera).try_normalize(),
        ) else {
            break;
        };
        rotation = (Quat::from_rotation_arc(centre, wanted) * rotation).normalize();
    }
    rotation
}

/// Updates the smoothed camera state based on target movement.
fn chase_camera_update_state_system(
    time: Res<Time>,
    mut commands: Commands,
    mut q_camera: Query<(
        Entity,
        &ChaseCamera,
        &ChaseCameraInput,
        &mut ChaseCameraState,
        Has<ChaseCameraCut>,
    )>,
) {
    let dt = time.delta_secs();

    for (entity, chase, input, mut state, cut) in &mut q_camera {
        let target_pos = input.anchor_pos;

        let desired_pos = target_pos
            + input.anchor_rot * Vec3::NEG_Z * chase.offset.z
            + input.anchor_rot * Vec3::Y * chase.offset.y
            + input.anchor_rot * Vec3::X * chase.offset.x;

        state.anchor_pos = if cut {
            commands.entity(entity).remove::<ChaseCameraCut>();
            desired_pos
        } else {
            state
                .anchor_pos
                .lerp_and_snap(desired_pos + chase.velocity_lead, chase.smoothing, dt)
        };
    }
}

/// Syncs the actual camera transform with the smoothed state and look-at point.
fn chase_camera_sync_transform_system(
    mut q_camera: Query<
        (
            &ChaseCamera,
            &ChaseCameraInput,
            &mut ChaseCameraState,
            &mut Transform,
        ),
        With<ChaseCamera>,
    >,
) {
    for (chase, input, mut state, mut transform) in q_camera.iter_mut() {
        transform.translation = state.anchor_pos;

        let focus = input.anchor_pos
            + input.anchor_rot * Vec3::NEG_Z * chase.focus_offset.z
            + input.anchor_rot * Vec3::Y * chase.focus_offset.y
            + input.anchor_rot * Vec3::X * chase.focus_offset.x;

        transform.look_at(focus, input.anchor_rot * Vec3::Y);
        state.solved = Some(*transform);
    }
}

#[cfg(test)]
mod tests {
    use avian3d::prelude::*;
    use nova_gameplay::prelude::PlayerSpaceshipMarker;

    use super::*;
    use crate::prelude::{
        move_hull, BurnPush, HullPose, SpaceshipCameraControlMode, SpaceshipCameraController,
        SpaceshipCameraInputMarker, SpaceshipRotationInputActiveMarker,
    };

    #[test]
    fn a_late_cut_on_a_moving_ship_holds_the_rig_pose() {
        use crate::camera::{
            framing::{spaceship_camera_rig, update_camera_rig, update_chase_camera_input},
            zoom::ChaseZoom,
        };

        let mut app = App::new();
        app.add_plugins(ChaseCameraPlugin)
            .init_resource::<Time>()
            .init_resource::<SpaceshipCameraControlMode>()
            .init_resource::<ChaseZoom>();
        app.world_mut().spawn((
            SpaceshipCameraInputMarker,
            SpaceshipRotationInputActiveMarker,
            PointRotationOutput(Quat::IDENTITY),
        ));
        let velocity = Vec3::X * 30.0;
        let ship = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                Transform::default(),
                LinearVelocity(velocity),
                BurnPush::default(),
            ))
            .id();
        let camera = app.world_mut().spawn(SpaceshipCameraController).id();
        app.add_systems(
            Update,
            (update_chase_camera_input, update_camera_rig).chain(),
        );
        app.add_systems(
            PostUpdate,
            (|mut commands: Commands, camera: Single<Entity, With<ChaseCamera>>| {
                commands.entity(*camera).insert(ChaseCameraCut);
            })
            .run_if(run_once)
            .before(ChaseCameraSystems::Sync),
        );

        let dt = std::time::Duration::from_secs_f32(1.0 / 60.0);
        let rig = spaceship_camera_rig(&SpaceshipCameraControlMode::Normal, 0.0, 1.0);
        let offset = rig.offset * Vec3::new(1.0, 1.0, -1.0);
        for frame in 0..4 {
            let at = velocity * dt.as_secs_f32() * frame as f32;
            app.world_mut()
                .get_mut::<Transform>(ship)
                .unwrap()
                .translation = at;
            app.world_mut().resource_mut::<Time>().advance_by(dt);
            app.update();

            let expected = at + offset;
            let actual = app.world().get::<Transform>(camera).unwrap().translation;
            assert!(
                actual.abs_diff_eq(expected, 1e-4),
                "frame {frame}: {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn a_teleport_cuts_the_chase_pose_and_normal_motion_still_eases() {
        let mut app = App::new();
        app.add_plugins(ChaseCameraPlugin);
        app.init_resource::<Time>();
        let ship = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                Transform::default(),
                Position::default(),
                Rotation::default(),
                LinearVelocity::ZERO,
                AngularVelocity::ZERO,
                ComputedCenterOfMass::default(),
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn(ChaseCamera {
                offset: Vec3::new(0.0, 3.0, -10.0),
                smoothing: 0.5,
                ..default()
            })
            .id();
        app.add_systems(
            Update,
            |ship: Single<&Transform, With<PlayerSpaceshipMarker>>,
             mut input: Single<&mut ChaseCameraInput>| {
                input.anchor_pos = ship.translation;
                input.anchor_rot = ship.rotation;
            },
        );
        let tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(16));
            app.update();
            *app.world().get::<Transform>(camera).unwrap()
        };
        tick(&mut app);
        let destination = HullPose {
            position: Vec3::new(500.0, 10.0, -300.0),
            rotation: Quat::from_rotation_y(1.0),
            ..HullPose::of(app.world(), ship).unwrap()
        };
        move_hull(app.world_mut(), ship, destination);
        let wanted = destination.position + destination.rotation * Vec3::new(0.0, 3.0, 10.0);
        let focus = destination.position + destination.rotation * Vec3::NEG_Z;
        let expected = Transform::from_translation(wanted).looking_at(focus, Vec3::Y);
        let snapped = tick(&mut app);
        assert!(snapped.translation.abs_diff_eq(expected.translation, 1e-4));
        assert!(snapped.rotation.abs_diff_eq(expected.rotation, 1e-4));

        app.world_mut()
            .get_mut::<Transform>(ship)
            .unwrap()
            .translation
            .x += 1.0;
        let eased = tick(&mut app);
        assert!(eased.translation.x > wanted.x && eased.translation.x < wanted.x + 1.0);
    }
}
