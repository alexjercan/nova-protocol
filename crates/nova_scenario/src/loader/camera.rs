//! Who the scenario camera is pointed at while a script owns it.
//!
//! Two ways to own it, one enforcement path. A [`ScriptedCameraPose`] pins a
//! FIXED world pose - photo mode, the capture scripts, a menu backdrop.  A
//! [`ScriptedCameraAnchor`] pins a pose RELATIVE to a live entity and
//! re-solves it every frame, which is what a cinematic needs: a fixed pose
//! abandons the player's ship the moment it moves, and a shot the player is
//! not in is a shot about nothing.
//!
//! Both write the same [`ScriptedCameraTransform`], and
//! [`enforce_scripted_camera_pose`] copies that onto the camera in
//! [`CameraAuthoritySystems::Override`] - after every base writer, so the
//! script wins the frame. Releasing is spelled `remove`: the chase rig never
//! stopped writing its own solve underneath, so taking the override off hands
//! the camera straight back to it with no restore pose to author.
//!
//! Camera authority is NOT helm authority. Nothing here touches the ship it
//! frames; a cinematic that needed the player parked has to earn that with an
//! objective, not take the controls away.

use bevy::{ecs::entity::EntityHashMap, prelude::*, transform::helper::TransformHelper};
use nova_events::prelude::*;
use nova_ship::prelude::{
    CameraAuthoritySystems, CameraHandbackBlend, ChaseCamera, ChaseCameraCut,
    ChaseSpeedFovSuppressed, HullTeleported, WASDCameraController,
};

use super::lifecycle::ScenarioCameraMarker;
use crate::prelude::NovaEventWorld;

/// A scripted camera pose that overrides the free-fly WASD controller, applied
/// every frame by [`enforce_scripted_camera_pose`]. Set by the `SetCamera`
/// scenario action (photo mode) and the capture scripts (`pose_camera`); while
/// present it pins the `ScenarioCameraMarker` camera at `position` looking at
/// `look_at`.
#[derive(Component, Debug, Clone, Copy)]
#[require(ScriptedCameraTransform)]
pub struct ScriptedCameraPose {
    /// World-space camera position.
    pub position: Meters3,
    /// World-space point the camera looks at (up is +Y).
    pub look_at: Meters3,
}

/// Which frame a [`ScriptedCameraAnchor`]'s offset is measured in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CameraOffsetFrame {
    /// The anchor's own frame: `+Z` is behind it, `+Y` above it. An
    /// over-the-shoulder shot that rides the hull however it turns.
    #[default]
    Local,
    /// World axes. The composition is then fixed no matter which way the
    /// anchor is pointing - what a staged set piece wants, because the player
    /// is still flying and their heading is not the author's to choose.
    World,
}

/// What a [`ScriptedCameraAnchor`] points at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ScriptedCameraLookAt {
    /// The anchor itself.
    #[default]
    Anchor,
    /// A point at this offset from the anchor, measured in the shot's frame.
    Offset(Meters3),
    /// A fixed world point. Survives the death of whatever is standing there,
    /// which is what a shot of something being destroyed needs.
    Point(Meters3),
    /// Another live entity, tracked. Falls back to the anchor if it goes away.
    Entity(Entity),
}

/// A scripted camera pose anchored to a live entity, re-solved every frame by
/// [`track_scripted_camera_anchor`].
///
/// The offset is measured in `frame`, so the same authored numbers give either
/// an over-the-shoulder rig or a fixed staged composition. When `anchor` is
/// gone the whole component is dropped and the camera goes back to its own rig
/// - a cinematic outliving its subject is worse than no cinematic.
#[derive(Component, Debug, Clone, Copy)]
#[require(ScriptedCameraTransform)]
pub struct ScriptedCameraAnchor {
    /// The entity the shot is framed around.
    pub anchor: Entity,
    /// Camera position relative to the anchor, in `frame`.
    pub offset: Meters3,
    /// Which frame `offset` is measured in.
    pub frame: CameraOffsetFrame,
    /// What the camera looks at.
    pub look_at: ScriptedCameraLookAt,
}

/// The Bevy transform a scripted pose means, derived by
/// [`derive_scripted_camera_transform`] only when a fixed pose changes, and
/// every frame by [`track_scripted_camera_anchor`] when the pose follows
/// something alive.
///
/// A fixed pose has to be RE-APPLIED every frame, because the whole point of
/// the override is to win the frame's last write; it does not have to be
/// RE-DERIVED every frame. The identity default is never read: both producers
/// run in `PostUpdate` before the override, and `Changed` fires on the insert,
/// so the transform exists by the first frame the pose does.
#[derive(Component, Debug, Clone, Copy, Default, Deref)]
#[require(ChaseSpeedFovSuppressed)]
pub struct ScriptedCameraTransform {
    #[deref]
    pose: Transform,
    anchor: Option<CameraAnchorView>,
}

#[derive(Debug, Clone, Copy)]
struct CameraAnchorView {
    entity: Entity,
    frame: CameraOffsetFrame,
    look_at: ScriptedCameraLookAt,
    origin: Vec3,
    axes: Quat,
    target: Vec3,
}

impl ScriptedCameraTransform {
    /// The transform `pose` means.
    ///
    /// Engine boundary: the one place a scripted pose becomes a Bevy transform,
    /// so every poser upstream of it stays in meters.
    pub fn of(pose: &ScriptedCameraPose) -> Self {
        Self {
            pose: Transform::from_translation(pose.position.to_engine())
                .looking_at(pose.look_at.to_engine(), Vec3::Y),
            anchor: None,
        }
    }
}

/// How a [`ScriptedCameraBlend`] spends its seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CameraEasing {
    /// Constant rate. A move that starts and stops abruptly, which is what a
    /// camera ON A RAIL looks like - a crane, a dolly, a rig being pushed.
    Linear,
    /// Slow at both ends. What a cut between two compositions wants, and the
    /// default, because a blend exists to stop being a cut.
    #[default]
    Smooth,
}

impl CameraEasing {
    /// Shape a normalized `0..=1` progress.
    fn apply(self, t: f32) -> f32 {
        match self {
            CameraEasing::Linear => t,
            CameraEasing::Smooth => t * t * (3.0 - 2.0 * t),
        }
    }
}

/// A camera move in progress: where the camera was when the new pose landed,
/// and how long it has to get there.
///
/// A blend between offsets in the same framing moves with its anchor.
/// Other poses blend in world space. The override removes a completed blend.
#[derive(Component, Debug, Clone, Copy)]
pub struct ScriptedCameraBlend {
    /// Where the camera was when the move started. Filled on the first frame
    /// from the live Transform rather than authored: the camera may be
    /// anywhere, including part-way through an earlier blend.
    pub from: Option<Transform>,
    /// Camera offset at the start of a blend on a live anchor.
    pub relative_from: Option<Vec3>,
    /// Seconds the move takes.
    pub seconds: f32,
    /// How the seconds are spent.
    pub easing: CameraEasing,
    /// Seconds elapsed.
    pub elapsed: f32,
}

impl ScriptedCameraBlend {
    /// A move of `seconds` on `easing`, not yet started.
    pub fn new(seconds: f32, easing: CameraEasing) -> Self {
        Self {
            from: None,
            relative_from: None,
            seconds,
            easing,
            elapsed: 0.0,
        }
    }
}

/// Below this the eye and its target are the same point and `looking_at` has
/// no direction to build a rotation from, so the solve is skipped and last
/// frame's rotation stands. Only a degenerate authored offset reaches it.
const MIN_LOOK_DISTANCE: f32 = 1e-3;

/// A change of view or a moved subject cancels any in-flight shot blend.
#[derive(Component)]
pub(crate) struct ScriptedCameraCut;

/// Derive each changed [`ScriptedCameraPose`] into the transform the override
/// then writes.
pub(super) fn derive_scripted_camera_transform(
    mut cameras: Query<
        (&mut ScriptedCameraTransform, &ScriptedCameraPose),
        Changed<ScriptedCameraPose>,
    >,
) {
    for (mut derived, pose) in &mut cameras {
        *derived = ScriptedCameraTransform::of(pose);
    }
}

/// Resolve the current render pose after fixed-step easing and before
/// propagation. TransformHelper composes local transforms on this frame.
/// Release the camera if its subject is gone.
pub(super) fn track_scripted_camera_anchor(
    mut commands: Commands,
    mut cameras: Query<(Entity, &mut ScriptedCameraTransform, &ScriptedCameraAnchor)>,
    transforms: TransformHelper,
    teleports: Query<Ref<HullTeleported>>,
) {
    for (camera, mut derived, anchor) in &mut cameras {
        let Ok(subject) = transforms.compute_global_transform(anchor.anchor) else {
            // The shot lost its subject: hand the camera back rather than
            // hold a frame of empty space at the last known pose.
            commands.entity(camera).remove::<ScriptedCameraAnchor>();
            continue;
        };
        let was_teleported = |entity| {
            teleports
                .get(entity)
                .is_ok_and(|teleport| teleport.is_changed())
        };
        if was_teleported(anchor.anchor)
            || matches!(anchor.look_at, ScriptedCameraLookAt::Entity(entity) if was_teleported(entity))
        {
            commands.entity(camera).insert(ScriptedCameraCut);
        }

        let subject = subject.compute_transform();
        let axes = match anchor.frame {
            CameraOffsetFrame::Local => subject.rotation,
            CameraOffsetFrame::World => Quat::IDENTITY,
        };
        let position = subject.translation + axes * anchor.offset.to_engine();
        let target = match anchor.look_at {
            ScriptedCameraLookAt::Anchor => subject.translation,
            ScriptedCameraLookAt::Offset(offset) => subject.translation + axes * offset.to_engine(),
            ScriptedCameraLookAt::Point(point) => point.to_engine(),
            ScriptedCameraLookAt::Entity(entity) => transforms
                .compute_global_transform(entity)
                .map(|transform| transform.translation())
                .unwrap_or(subject.translation),
        };
        derived.anchor = Some(CameraAnchorView {
            entity: anchor.anchor,
            frame: anchor.frame,
            look_at: anchor.look_at,
            origin: subject.translation,
            axes,
            target,
        });
        derived.pose.translation = position;
        if position.distance_squared(target) >= MIN_LOOK_DISTANCE * MIN_LOOK_DISTANCE {
            derived.pose.look_at(target, Vec3::Y);
        }
    }
}

/// Pin every camera carrying a scripted pose to that pose. Runs in
/// [`CameraAuthoritySystems::Override`] so it wins the frame's last write to the
/// camera Transform, shake offset included.
///
/// A camera's own rig has already written this frame's Transform when this
/// runs. So a move out of an earlier scripted pose starts from the pose this
/// system showed last, kept in `shown`: started from the Transform, it would
/// jump back to the rig first.
pub(super) fn enforce_scripted_camera_pose(
    time: Res<Time>,
    mut commands: Commands,
    mut shown: Local<EntityHashMap<ScriptedCameraTransform>>,
    mut cameras: Query<(
        Entity,
        &mut Transform,
        &ScriptedCameraTransform,
        Option<&mut ScriptedCameraBlend>,
        Has<ScriptedCameraCut>,
    )>,
) {
    // A camera that is back with its rig drops out here.
    let last = std::mem::take(&mut *shown);
    for (camera, mut transform, derived, blend, cut) in &mut cameras {
        if cut {
            commands
                .entity(camera)
                .remove::<(ScriptedCameraBlend, ScriptedCameraCut)>();
        }
        let Some(mut blend) = blend.filter(|_| !cut) else {
            *transform = **derived;
            shown.insert(camera, *derived);
            continue;
        };
        if blend.from.is_none() && blend.relative_from.is_none() {
            let previous = last.get(&camera);
            let anchor = previous.and_then(|shown| shown.anchor).filter(|old| {
                derived.anchor.is_some_and(|new| {
                    old.entity == new.entity && old.frame == new.frame && old.look_at == new.look_at
                })
            });
            let from = previous.map_or(*transform, |shown| shown.pose);
            if let Some(anchor) = anchor {
                // Take the offset in the frame it was shown in. Using the
                // current anchor here would start every beat one frame behind.
                blend.relative_from =
                    Some(anchor.axes.inverse() * (from.translation - anchor.origin));
            } else {
                blend.from = Some(from);
            }
        }
        blend.elapsed += time.delta_secs();
        let progress = if blend.seconds > 0.0 {
            (blend.elapsed / blend.seconds).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let eased = blend.easing.apply(progress);
        if let Some((offset, anchor)) = blend.relative_from.zip(derived.anchor) {
            let from = anchor.origin + anchor.axes * offset;
            transform.translation = from.lerp(derived.translation, eased);
            transform.rotation = derived.rotation;
            if transform.translation.distance_squared(anchor.target)
                >= MIN_LOOK_DISTANCE * MIN_LOOK_DISTANCE
            {
                transform.look_at(anchor.target, Vec3::Y);
            }
        } else if let Some(from) = blend.from {
            transform.translation = from.translation.lerp(derived.translation, eased);
            transform.rotation = from.rotation.slerp(derived.rotation, eased);
        } else {
            *transform = **derived;
        }
        transform.scale = derived.scale;
        shown.insert(
            camera,
            ScriptedCameraTransform {
                pose: *transform,
                anchor: derived.anchor,
            },
        );
        if progress >= 1.0 {
            commands.entity(camera).try_remove::<ScriptedCameraBlend>();
        }
    }
}

/// Release the camera when a fixed pose is taken off it.
///
/// A required component outlives the one that required it, so dropping the
/// pose alone would leave the derived transform behind and the override would
/// keep winning every frame - a camera nothing could aim again. Releasing is
/// spelled `remove::<ScriptedCameraPose>()` wherever a script hands the camera
/// back, so the pair is kept honest here rather than at each of those.
pub(super) fn drop_scripted_camera_transform(
    remove: On<Remove<ScriptedCameraPose>>,
    mut commands: Commands,
    q_anchor: Query<(), With<ScriptedCameraAnchor>>,
) {
    release_scripted_camera(
        remove.entity,
        &mut commands,
        q_anchor.contains(remove.entity),
    );
}

/// The same release for an anchored pose.
pub(super) fn drop_scripted_camera_anchor(
    remove: On<Remove<ScriptedCameraAnchor>>,
    mut commands: Commands,
    q_pose: Query<(), With<ScriptedCameraPose>>,
) {
    release_scripted_camera(remove.entity, &mut commands, q_pose.contains(remove.entity));
}

/// Drop the derived transform unless the camera is still held by the OTHER
/// kind of scripted pose - a script that swaps a fixed pose for an anchored one
/// must not lose the override in the frame between them.
fn release_scripted_camera(camera: Entity, commands: &mut Commands, still_held: bool) {
    if still_held {
        return;
    }
    // try_remove: the release may be part of the camera's own despawn.
    commands.entity(camera).try_remove::<(
        ScriptedCameraTransform,
        ScriptedCameraBlend,
        ScriptedCameraCut,
    )>();
}

/// A released shot hands back to the current chase pose on that frame.
fn cut_to_chase_camera(
    remove: On<Remove<ScriptedCameraTransform>>,
    chase: Query<(), With<ChaseCamera>>,
    mut commands: Commands,
) {
    commands
        .entity(remove.entity)
        .try_remove::<ChaseSpeedFovSuppressed>();
    if chase.contains(remove.entity) {
        commands
            .entity(remove.entity)
            .try_insert(ChaseCameraCut)
            .try_remove::<CameraHandbackBlend>();
    }
}

/// The scenario camera's shot as a save keeps it: the fixed pose or the
/// anchored one, by the ids its subjects are addressed by, the blend at its
/// age, and whether the free-fly controller is on the camera. A Load puts
/// it back with [`resume_camera_shot`], so a cinematic shows the same shot
/// at the same age.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedCameraShot {
    /// The fixed pose: the position and the point it looks at.
    pub pose: Option<(Meters3, Meters3)>,
    /// The anchored pose.
    pub anchor: Option<SavedCameraAnchor>,
    /// The blend into the pose.
    pub blend: Option<SavedCameraBlend>,
    /// Whether the camera carries the free-fly controller. A shot takes it
    /// off, and a release does not put it back.
    pub free_fly: bool,
}

/// A [`ScriptedCameraAnchor`] as a save keeps it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedCameraAnchor {
    /// The subject's scenario id.
    pub anchor: String,
    /// The camera's offset from the subject.
    pub offset: Meters3,
    /// The frame of the offset.
    pub frame: CameraOffsetFrame,
    /// What the shot looks at.
    pub look_at: SavedCameraLookAt,
}

/// A [`ScriptedCameraLookAt`] as a save keeps it: an object by its scenario
/// id.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SavedCameraLookAt {
    /// The subject.
    Anchor,
    /// An offset from the subject, in the shot's frame.
    Offset(Meters3),
    /// A fixed point.
    Point(Meters3),
    /// The object with this scenario id.
    Object(String),
}

/// A [`ScriptedCameraBlend`] as a save keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedCameraBlend {
    /// The camera transform the blend started from; `None` before its first
    /// enforced frame.
    pub from: Option<Transform>,
    /// The start offset for a blend on a live anchor.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub relative_from: Option<Vec3>,
    /// The blend length.
    pub seconds: f32,
    /// The easing.
    pub easing: CameraEasing,
    /// The seconds spent.
    pub elapsed: f32,
}

/// The scenario camera's shot in `world`, or `None` with no scenario
/// camera.
///
/// An anchor whose subject is gone is saved as no anchor, and a look-at
/// object that is gone as the subject: the next frame's tracking does the
/// same to the live shot.
pub(crate) fn saved_camera_shot(world: &World) -> Option<SavedCameraShot> {
    let mut cameras = world.try_query_filtered::<(
        Option<&ScriptedCameraPose>,
        Option<&ScriptedCameraAnchor>,
        Option<&ScriptedCameraBlend>,
        Has<ScriptedCameraCut>,
        Has<WASDCameraController>,
    ), With<ScenarioCameraMarker>>()?;
    let (pose, anchor, blend, cut, free_fly) = cameras.iter(world).next()?;
    let id = |entity: Entity| world.get::<EntityId>(entity).map(|id| id.0.clone());
    let anchor = anchor.and_then(|anchor| {
        Some(SavedCameraAnchor {
            anchor: id(anchor.anchor)?,
            offset: anchor.offset,
            frame: anchor.frame,
            look_at: match anchor.look_at {
                ScriptedCameraLookAt::Anchor => SavedCameraLookAt::Anchor,
                ScriptedCameraLookAt::Offset(offset) => SavedCameraLookAt::Offset(offset),
                ScriptedCameraLookAt::Point(point) => SavedCameraLookAt::Point(point),
                ScriptedCameraLookAt::Entity(entity) => {
                    id(entity).map_or(SavedCameraLookAt::Anchor, SavedCameraLookAt::Object)
                }
            },
        })
    });
    let held = pose.is_some() || anchor.is_some();
    Some(SavedCameraShot {
        pose: pose.map(|pose| (pose.position, pose.look_at)),
        anchor,
        // A pending cut or the loss of a subject takes the blend with it.
        blend: blend
            .filter(|_| held && !cut)
            .map(|blend| SavedCameraBlend {
                from: blend.from,
                relative_from: blend.relative_from,
                seconds: blend.seconds,
                easing: blend.easing,
                elapsed: blend.elapsed,
            }),
        free_fly,
    })
}

/// A saved shot a Load waits to put back on the scenario camera, and the
/// real time it began waiting.
#[derive(Resource, Debug)]
pub(crate) struct ResumedCameraShot {
    shot: SavedCameraShot,
    since: Option<std::time::Duration>,
}

impl ResumedCameraShot {
    pub(crate) fn new(shot: SavedCameraShot) -> Self {
        Self { shot, since: None }
    }
}

/// How long a Load waits for the subjects of its saved shot, in real
/// seconds: the cap a world Load waits for its window. A shot past it is
/// dropped with an error, and the camera stays with its own rig.
pub const CAMERA_SHOT_RESUME_SECONDS_MAX: f32 = 240.0;

/// Put a Load's saved shot back on the scenario camera once the camera and
/// every subject the shot names stand: the pose or the anchor, the blend at
/// its age and the free-fly controller as saved. The subjects of an open
/// world stream in after the load, so it waits for them.
pub(super) fn resume_camera_shot(world: &mut World) {
    let Some(resumed) = world.get_resource::<ResumedCameraShot>() else {
        return;
    };
    let shot = resumed.shot.clone();
    let now = world.resource::<Time<Real>>().elapsed();
    let camera = {
        let mut cameras = world.query_filtered::<Entity, With<ScenarioCameraMarker>>();
        cameras.iter(world).next()
    };
    let subject = |world: &mut World, id: &str| crate::prelude::scoped_entity(world, id);
    let anchor = match (&shot.anchor, camera) {
        (_, None) => None,
        (None, Some(_)) => Some(None),
        (Some(anchor), Some(_)) => {
            let look_at = match &anchor.look_at {
                SavedCameraLookAt::Anchor => Some(ScriptedCameraLookAt::Anchor),
                SavedCameraLookAt::Offset(offset) => Some(ScriptedCameraLookAt::Offset(*offset)),
                SavedCameraLookAt::Point(point) => Some(ScriptedCameraLookAt::Point(*point)),
                SavedCameraLookAt::Object(id) => {
                    subject(world, id).map(ScriptedCameraLookAt::Entity)
                }
            };
            subject(world, &anchor.anchor)
                .zip(look_at)
                .map(|(entity, look_at)| {
                    Some(ScriptedCameraAnchor {
                        anchor: entity,
                        offset: anchor.offset,
                        frame: anchor.frame,
                        look_at,
                    })
                })
        }
    };
    let (Some(camera), Some(anchor)) = (camera, anchor) else {
        let mut resumed = world.resource_mut::<ResumedCameraShot>();
        let since = *resumed.since.get_or_insert(now);
        if now.saturating_sub(since).as_secs_f32() > CAMERA_SHOT_RESUME_SECONDS_MAX {
            error!(
                "nova_scenario: the saved camera shot {shot:?} found no camera or subject in \
                 {CAMERA_SHOT_RESUME_SECONDS_MAX} s; the camera stays with its rig"
            );
            world.remove_resource::<ResumedCameraShot>();
        }
        return;
    };
    world.remove_resource::<ResumedCameraShot>();
    let mut entity = world.entity_mut(camera);
    if !shot.free_fly {
        entity.remove::<WASDCameraController>();
    }
    if let Some((position, look_at)) = shot.pose {
        entity.insert(ScriptedCameraPose { position, look_at });
    }
    if let Some(anchor) = anchor {
        entity.insert(anchor);
    }
    if let Some(blend) = shot.blend {
        entity.insert(ScriptedCameraBlend {
            from: blend.from,
            relative_from: blend.relative_from,
            seconds: blend.seconds,
            easing: blend.easing,
            elapsed: blend.elapsed,
        });
    }
}

/// Register the scripted-camera layer's systems and observers.
///
/// The `SetCamera`/`SetCameraAnchor` actions pin their pose on the scenario
/// camera; the enforcement runs in [`CameraAuthoritySystems::Override`], the
/// phase that runs after every base writer - WASD sync, chase sync AND camera
/// shake - and before propagation. Both controllers keep writing the camera
/// Transform every frame (and removing a controller does not stop it - the
/// private state components survive), so a one-shot Transform set would be
/// immediately overwritten; running in the override phase is what makes the
/// pose stick, on every frame rather than on the frames the executor happened
/// to schedule it last.
pub(super) fn register_scripted_camera(app: &mut App) {
    // A queued release or teleport must reach the rigs before they solve this frame.
    app.configure_sets(
        PostUpdate,
        CameraAuthoritySystems::Solve.after(NovaEventWorld::state_to_world_system),
    );
    app.add_systems(
        PostUpdate,
        (
            (
                derive_scripted_camera_transform.after(CameraAuthoritySystems::Solve),
                track_scripted_camera_anchor.before(CameraAuthoritySystems::Solve),
            )
                .after(NovaEventWorld::state_to_world_system)
                .before(CameraAuthoritySystems::Override),
            enforce_scripted_camera_pose.in_set(CameraAuthoritySystems::Override),
        ),
    );
    app.add_systems(
        PostUpdate,
        resume_camera_shot
            .run_if(resource_exists::<ResumedCameraShot>)
            .before(derive_scripted_camera_transform)
            .before(track_scripted_camera_anchor),
    );
    app.add_observer(drop_scripted_camera_transform);
    app.add_observer(drop_scripted_camera_anchor);
    app.add_observer(cut_to_chase_camera);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rig every test below drives: both producers, then the override,
    /// plus the two release observers. No cameras, no rendering - the whole
    /// layer is transform arithmetic.
    fn camera_app() -> App {
        let mut app = App::new();
        // A hand-driven clock rather than `TimePlugin`: the blend spends
        // seconds, and a test that asserts where the camera got to needs to
        // say exactly how many have passed.
        app.init_resource::<Time>();
        app.add_systems(
            PostUpdate,
            (
                (
                    derive_scripted_camera_transform,
                    track_scripted_camera_anchor,
                ),
                enforce_scripted_camera_pose,
            )
                .chain(),
        );
        app.add_observer(drop_scripted_camera_transform);
        app.add_observer(drop_scripted_camera_anchor);
        app
    }

    /// Put `seconds` on the clock, then run the frame that spends them.
    fn tick(app: &mut App, seconds: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(seconds));
        app.update();
    }

    /// Where the override actually left the camera this frame.
    fn camera_at(app: &App, camera: Entity) -> Vec3 {
        app.world()
            .get::<Transform>(camera)
            .expect("the camera has a transform")
            .translation
    }

    #[test]
    fn a_blend_between_offsets_tracks_the_current_interpolated_ship() {
        use std::time::Duration;

        use avian3d::prelude::{
            Collider, Gravity, LinearVelocity, PhysicsPlugins, Position, RigidBody,
            TransformInterpolation,
        };
        use bevy::time::TimeUpdateStrategy;
        use nova_ship::prelude::CameraAuthorityPlugin;

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
            CameraAuthorityPlugin,
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(Time::<Fixed>::from_hz(100.0));
        // The scenario queue is idle in this fixture. Use the same camera
        // phases as the game without running the scenario actions system.
        register_scripted_camera(&mut app);
        let ship = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(1.0, 1.0, 1.0),
                Transform::default(),
                LinearVelocity(Vec3::X * 30.0),
                TransformInterpolation,
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(0.0, 0.0, 100.0),
                    frame: CameraOffsetFrame::World,
                    look_at: ScriptedCameraLookAt::Anchor,
                },
            ))
            .id();
        app.finish();
        app.cleanup();
        let frame = |app: &mut App, millis| {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                millis,
            )));
            app.update();
        };
        frame(&mut app, 0);
        frame(&mut app, 25);

        let start = Vec3::Z * 10.0;
        let end = Vec3::new(0.0, 5.0, 10.0);
        app.world_mut()
            .get_mut::<ScriptedCameraAnchor>(camera)
            .unwrap()
            .offset = Meters3::from_engine(end);
        app.world_mut()
            .entity_mut(camera)
            .insert(ScriptedCameraBlend::new(0.1, CameraEasing::Linear));

        let mut elapsed = 0.0_f32;
        for millis in [4, 17, 7, 22, 6, 8, 29, 13, 11] {
            frame(&mut app, millis);
            elapsed += millis as f32 / 1_000.0;
            let world = app.world();
            let shown = |entity| *world.get::<GlobalTransform>(entity).unwrap();
            let body = shown(ship).translation();
            let camera = shown(camera);
            let offset = start.lerp(end, (elapsed / 0.1).min(1.0));
            assert!((body - world.get::<Position>(ship).unwrap().0).length() > 0.01);
            assert!(
                (camera.translation() - body - offset).length() < 1e-4,
                "camera offset at {elapsed}s: {:?}, expected {offset:?}",
                camera.translation() - body
            );
            assert!(
                camera
                    .forward()
                    .dot((body - camera.translation()).normalize())
                    > 1.0 - 1e-6
            );
        }
    }

    /// A subject the camera can frame, at `position` facing `-Z`.
    fn subject(app: &mut App, position: Vec3) -> Entity {
        app.world_mut()
            .spawn((
                Transform::from_translation(position),
                GlobalTransform::from_translation(position),
            ))
            .id()
    }

    /// A script that hands the camera back gets a camera it can aim again.
    ///
    /// [`ScriptedCameraPose`] REQUIRES [`ScriptedCameraTransform`], and a
    /// required component outlives its requirer: with the derived half left
    /// behind, the override would keep writing the released pose every frame.
    #[test]
    fn releasing_the_scripted_pose_releases_the_camera() {
        let mut app = camera_app();

        let eye = Meters3::new(0.0, 100.0, 0.0);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraPose {
                    position: eye,
                    look_at: Meters3::ZERO,
                },
            ))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .get::<Transform>(camera)
                .expect("the camera has a transform")
                .translation,
            eye.to_engine(),
            "the pose is enforced while it is on the camera"
        );

        app.world_mut()
            .entity_mut(camera)
            .remove::<ScriptedCameraPose>();
        let free = Transform::from_xyz(1.0, 2.0, 3.0);
        app.world_mut().entity_mut(camera).insert(free);
        app.update();

        assert!(
            app.world().get::<ScriptedCameraTransform>(camera).is_none(),
            "the derived transform goes with the pose it came from"
        );
        assert_eq!(
            app.world()
                .get::<Transform>(camera)
                .expect("the camera has a transform")
                .translation,
            free.translation,
            "a released camera keeps what its own controller wrote"
        );
    }

    /// An anchored shot follows its subject. A fixed pose would frame the
    /// place the ship USED to be, which is the whole reason this exists.
    #[test]
    fn an_anchored_pose_follows_the_ship_it_frames() {
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::ZERO);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(0.0, 0.0, 100.0),
                    frame: CameraOffsetFrame::World,
                    look_at: ScriptedCameraLookAt::Anchor,
                },
            ))
            .id();

        app.update();
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            Meters3::new(0.0, 0.0, 100.0).to_engine()
        );

        // The ship flies on; the camera goes with it.
        let moved = Meters3::new(500.0, 0.0, -2_000.0).to_engine();
        app.world_mut().entity_mut(ship).insert((
            Transform::from_translation(moved),
            GlobalTransform::from_translation(moved),
        ));
        app.update();
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            moved + Meters3::new(0.0, 0.0, 100.0).to_engine(),
            "the anchored pose must track the subject, not the world"
        );
    }

    /// A LOCAL offset rides the hull's own frame, so the same authored numbers
    /// stay over the same shoulder however the ship is pointing. A WORLD offset
    /// does not move when the ship turns - which is what a staged composition
    /// needs, because the player's heading is not the author's to choose.
    #[test]
    fn a_local_offset_turns_with_the_hull_and_a_world_offset_does_not() {
        for (frame, expected) in [
            // Yawed 180 degrees: "100 m behind" becomes 100 m the other way.
            (CameraOffsetFrame::Local, Vec3::new(0.0, 0.0, -10.0)),
            (CameraOffsetFrame::World, Vec3::new(0.0, 0.0, 10.0)),
        ] {
            let mut app = camera_app();
            let turned = Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::PI));
            let ship = app
                .world_mut()
                .spawn((turned, GlobalTransform::from(turned)))
                .id();
            let camera = app
                .world_mut()
                .spawn((
                    Transform::default(),
                    ScriptedCameraAnchor {
                        anchor: ship,
                        offset: Meters3::new(0.0, 0.0, 100.0),
                        frame,
                        look_at: ScriptedCameraLookAt::Anchor,
                    },
                ))
                .id();
            app.update();
            let got = app.world().get::<Transform>(camera).unwrap().translation;
            assert!(
                got.distance(expected) < 1e-3,
                "{frame:?} offset put the camera at {got:?}, expected {expected:?}"
            );
        }
    }

    /// A cut list is not one shot. The mainline chapter anchors the camera,
    /// hands it back across a long approach, and anchors it again on a
    /// DIFFERENT subject for the kill - so a released camera has to be
    /// re-poseable, and the second shot must not inherit the first one's
    /// subject.
    #[test]
    fn a_released_camera_can_be_anchored_again_somewhere_else() {
        let mut app = camera_app();
        let first = subject(&mut app, Vec3::ZERO);
        let second = subject(&mut app, Meters3::new(0.0, 0.0, -3_000.0).to_engine());
        let offset = Meters3::new(0.0, 0.0, 100.0);
        let anchor = |anchor| ScriptedCameraAnchor {
            anchor,
            offset,
            frame: CameraOffsetFrame::World,
            look_at: ScriptedCameraLookAt::Anchor,
        };

        let camera = app
            .world_mut()
            .spawn((Transform::default(), anchor(first)))
            .id();
        app.update();

        app.world_mut()
            .entity_mut(camera)
            .remove::<ScriptedCameraAnchor>();
        app.update();
        assert!(
            app.world().get::<ScriptedCameraTransform>(camera).is_none(),
            "the derived transform outlived the anchor it came from"
        );

        app.world_mut().entity_mut(camera).insert(anchor(second));
        app.update();
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            (Meters3::new(0.0, 0.0, -3_000.0) + offset).to_engine(),
            "the second shot is still framing the first shot's subject"
        );
    }

    /// A shot aimed at a POINT keeps aiming there after whatever was standing
    /// there is gone. The mainline cinematic frames a carrier being destroyed,
    /// so this is the difference between a held shot and a camera that snaps
    /// away at the moment of the kill.
    #[test]
    fn a_point_target_outlives_what_was_standing_on_it() {
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::ZERO);
        // Off the camera's own axis, so falling back to the anchor is a
        // visibly different aim rather than the same one by luck.
        let doomed = subject(&mut app, Meters3::new(1_000.0, 0.0, -1_000.0).to_engine());
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(0.0, 0.0, 100.0),
                    frame: CameraOffsetFrame::World,
                    look_at: ScriptedCameraLookAt::Entity(doomed),
                },
            ))
            .id();
        app.update();
        let aimed = app.world().get::<Transform>(camera).unwrap().rotation;

        app.world_mut().entity_mut(doomed).despawn();
        app.update();
        let after = app.world().get::<Transform>(camera).unwrap().rotation;
        assert!(
            after.angle_between(aimed) > 0.1,
            "rig sanity: losing an ENTITY target must fall back to the anchor"
        );

        // The same shot authored as a point does not move at all.
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::ZERO);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(0.0, 0.0, 100.0),
                    frame: CameraOffsetFrame::World,
                    look_at: ScriptedCameraLookAt::Point(Meters3::new(1_000.0, 0.0, -1_000.0)),
                },
            ))
            .id();
        app.update();
        let aimed = app.world().get::<Transform>(camera).unwrap().rotation;
        app.update();
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().rotation,
            aimed,
            "a point target is fixed and nothing can take it away"
        );
    }

    /// A shot of one part of a ship keeps that part in the middle of the frame
    /// after the ship turns.
    #[test]
    fn an_offset_look_at_turns_with_the_anchor() {
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::new(5.0, 0.0, -3.0));
        let port = Meters3::new(-20.0, 0.0, -40.0);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(-60.0, 10.0, -60.0),
                    frame: CameraOffsetFrame::Local,
                    look_at: ScriptedCameraLookAt::Offset(port),
                },
            ))
            .id();
        for turn in [0.0, 1.2] {
            app.world_mut().get_mut::<Transform>(ship).unwrap().rotation =
                Quat::from_rotation_y(turn);
            app.update();
            let hull = *app.world().get::<Transform>(ship).unwrap();
            let shot = app.world().get::<Transform>(camera).unwrap();
            let to_port = (hull.transform_point(port.to_engine()) - shot.translation).normalize();
            assert!(
                shot.forward().dot(to_port) > 0.9999,
                "the port must be in the middle of the frame at turn {turn}"
            );
        }
    }

    /// Losing the SUBJECT ends the shot. A cinematic held on empty space after
    /// the player's ship came apart is worse than no cinematic: the death
    /// handoff (`on_player_spaceship_destroyed`) has to be able to aim the
    /// camera again.
    #[test]
    fn losing_the_anchor_hands_the_camera_back() {
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::ZERO);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(0.0, 0.0, 100.0),
                    frame: CameraOffsetFrame::World,
                    look_at: ScriptedCameraLookAt::Anchor,
                },
            ))
            .id();
        app.update();
        assert!(app.world().get::<ScriptedCameraTransform>(camera).is_some());

        app.world_mut().entity_mut(ship).despawn();
        app.update();

        assert!(
            app.world().get::<ScriptedCameraAnchor>(camera).is_none(),
            "an anchor with no subject must drop itself"
        );
        assert!(
            app.world().get::<ScriptedCameraTransform>(camera).is_none(),
            "and take the override with it, or the camera stays frozen"
        );

        let free = Transform::from_xyz(1.0, 2.0, 3.0);
        app.world_mut().entity_mut(camera).insert(free);
        app.update();
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            free.translation,
            "the camera's own rig owns it again"
        );
    }

    /// Swapping a fixed pose for an anchored one must not blink: the release
    /// observer keeps the derived transform while the OTHER kind of pose still
    /// holds the camera, so the cinematic never drops a frame back to chase.
    #[test]
    fn swapping_one_scripted_pose_for_the_other_never_releases_the_camera() {
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::ZERO);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraPose {
                    position: Meters3::new(0.0, 500.0, 0.0),
                    look_at: Meters3::ZERO,
                },
            ))
            .id();
        app.update();

        app.world_mut()
            .entity_mut(camera)
            .insert(ScriptedCameraAnchor {
                anchor: ship,
                offset: Meters3::new(0.0, 0.0, 100.0),
                frame: CameraOffsetFrame::World,
                look_at: ScriptedCameraLookAt::Anchor,
            });
        app.world_mut()
            .entity_mut(camera)
            .remove::<ScriptedCameraPose>();
        app.update();

        assert!(
            app.world().get::<ScriptedCameraTransform>(camera).is_some(),
            "the anchored pose still holds the camera"
        );
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            Meters3::new(0.0, 0.0, 100.0).to_engine()
        );
    }

    #[test]
    fn cinematic_views_cut_on_entry_switch_and_handback() {
        use bevy::ecs::system::RunSystemOnce;
        use nova_events::prelude::EventWorld;
        use nova_ship::prelude::{CameraAuthorityPlugin, ChaseCameraInput, ChaseCameraPlugin};

        use crate::prelude::{
            advance_scenario_sequences, CameraBlendConfig, CameraLookAtConfig,
            CinematicActionConfig, EventActionConfig, NovaEventWorld, ReleaseCameraActionConfig,
            ScenarioAddressableMarker, ScenarioScopedMarker, SequenceStepConfig,
            SetCameraAnchorActionConfig,
        };

        let mut app = App::new();
        app.add_plugins((
            CameraAuthorityPlugin,
            ChaseCameraPlugin,
            GameEventsPlugin::<NovaEventWorld>::default(),
        ));
        app.init_resource::<Time>()
            .init_resource::<nova_gameplay::prelude::GameObjectives>();
        register_scripted_camera(&mut app);
        for (name, x) in [("first", 10.0), ("second", 50.0)] {
            app.world_mut().spawn((
                ScenarioScopedMarker,
                ScenarioAddressableMarker,
                EntityId(name.to_string()),
                Transform::from_xyz(x, 0.0, 0.0),
            ));
        }
        let camera = app
            .world_mut()
            .spawn((
                ScenarioCameraMarker,
                ChaseCamera {
                    smoothing: 0.5,
                    ..default()
                },
            ))
            .id();
        tick(&mut app, 0.016);

        let pose = |name: &str, meters: f32, blend| SetCameraAnchorActionConfig {
            anchor: name.to_string(),
            offset: Meters3::new(0.0, 0.0, meters),
            frame: CameraOffsetFrame::World,
            look_at: CameraLookAtConfig::Anchor,
            blend,
        };
        let queue_shot = |app: &mut App, shot: SetCameraAnchorActionConfig| {
            shot.action(
                &mut app.world_mut().resource_mut::<NovaEventWorld>(),
                &GameEventInfo::default(),
            );
        };
        let blend = Some(CameraBlendConfig {
            seconds: 1.0,
            easing: CameraEasing::Linear,
        });
        // A scenario can pose its camera while still covered by the loading screen.
        queue_shot(&mut app, pose("first", 80.0, None));
        NovaEventWorld::state_to_world_system(app.world_mut());
        tick(&mut app, 0.016);
        assert_eq!(camera_at(&app, camera), Vec3::new(10.0, 0.0, 8.0));

        // The first presented cinematic beat must cut even after that pose rendered.
        CinematicActionConfig {
            key: "opening".to_string(),
            skippable: true,
            steps: vec![SequenceStepConfig {
                actions: vec![EventActionConfig::SetCameraAnchor(pose(
                    "first", 100.0, blend,
                ))],
                ..default()
            }],
        }
        .action(
            &mut app.world_mut().resource_mut::<NovaEventWorld>(),
            &GameEventInfo::default(),
        );
        app.world_mut()
            .run_system_once(advance_scenario_sequences)
            .unwrap();
        NovaEventWorld::state_to_world_system(app.world_mut());
        tick(&mut app, 0.016);
        assert_eq!(camera_at(&app, camera), Vec3::new(10.0, 0.0, 10.0));

        queue_shot(&mut app, pose("first", 200.0, blend));
        NovaEventWorld::state_to_world_system(app.world_mut());
        tick(&mut app, 0.5);
        assert_eq!(camera_at(&app, camera), Vec3::new(10.0, 0.0, 15.0));

        queue_shot(&mut app, pose("second", 100.0, blend));
        NovaEventWorld::state_to_world_system(app.world_mut());
        tick(&mut app, 0.016);
        let switched = app.world().get::<Transform>(camera).unwrap();
        assert_eq!(switched.translation, Vec3::new(50.0, 0.0, 10.0));
        assert_eq!(switched.rotation, Quat::IDENTITY);

        ReleaseCameraActionConfig.action(
            &mut app.world_mut().resource_mut::<NovaEventWorld>(),
            &GameEventInfo::default(),
        );
        app.world_mut()
            .get_mut::<ChaseCameraInput>(camera)
            .unwrap()
            .anchor_pos = Vec3::X * 5.0;
        tick(&mut app, 0.016);
        assert_eq!(camera_at(&app, camera), Vec3::X * 5.0);
    }

    #[test]
    fn a_teleported_subject_cuts_an_anchored_blend_on_that_frame() {
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::ZERO);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(0.0, 0.0, 100.0),
                    frame: CameraOffsetFrame::World,
                    look_at: ScriptedCameraLookAt::Anchor,
                },
                ScriptedCameraBlend::new(1.0, CameraEasing::Linear),
            ))
            .id();
        tick(&mut app, 0.25);

        let destination = Vec3::new(500.0, 100.0, 30.0);
        // The stored GlobalTransform still describes the previous frame.
        app.world_mut()
            .entity_mut(ship)
            .insert((Transform::from_translation(destination), HullTeleported));
        tick(&mut app, 0.016);
        assert_eq!(camera_at(&app, camera), destination + Vec3::Z * 10.0);
        assert!(app.world().get::<ScriptedCameraBlend>(camera).is_none());
    }

    /// A blend is the difference between a cut and a move: the camera has to
    /// be found BETWEEN the two poses while it runs, and exactly on the new
    /// one when it ends.
    #[test]
    fn a_blend_walks_the_camera_to_the_new_pose_instead_of_cutting() {
        let mut app = camera_app();
        let eye = Meters3::new(0.0, 100.0, 0.0);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraPose {
                    position: eye,
                    look_at: Meters3::ZERO,
                },
                ScriptedCameraBlend::new(1.0, CameraEasing::Linear),
            ))
            .id();

        tick(&mut app, 0.5);
        let midway = camera_at(&app, camera);
        assert!(
            (midway - eye.to_engine() * 0.5).length() < 1e-4,
            "half the seconds put the camera half way, not at the pose: {midway:?}"
        );

        tick(&mut app, 0.5);
        assert!(
            (camera_at(&app, camera) - eye.to_engine()).length() < 1e-4,
            "the move ends ON the authored pose"
        );
        assert!(
            app.world().get::<ScriptedCameraBlend>(camera).is_none(),
            "a finished move is taken off the camera, so the steady state is \
             the plain override"
        );
    }

    /// The rig of a camera writes its Transform on every frame, before the
    /// script does. A move from one shot to the next starts at the first shot
    /// all the same, and never shows the pose of the rig.
    #[test]
    fn a_blend_between_two_shots_does_not_jump_back_to_the_rig() {
        let mut app = camera_app();
        app.add_systems(
            PostUpdate,
            (|mut cameras: Query<&mut Transform, With<ScriptedCameraTransform>>| {
                for mut camera in &mut cameras {
                    camera.translation = Vec3::new(-500.0, 0.0, 0.0);
                }
            })
            .before(enforce_scripted_camera_pose),
        );
        let shot = |east: f32| ScriptedCameraPose {
            position: Meters3::new(east, 100.0, 0.0),
            look_at: Meters3::ZERO,
        };
        let camera = app
            .world_mut()
            .spawn((Transform::default(), shot(0.0)))
            .id();
        tick(&mut app, 0.1);

        app.world_mut().entity_mut(camera).insert((
            shot(100.0),
            ScriptedCameraBlend::new(1.0, CameraEasing::Linear),
        ));
        tick(&mut app, 0.5);
        let midway = camera_at(&app, camera);
        let wanted = Meters3::new(50.0, 100.0, 0.0).to_engine();
        assert!(
            (midway - wanted).length() < 1e-3,
            "half way between the two shots is {wanted:?}, the camera is at {midway:?}"
        );
    }

    /// The start pose is read on the first enforced frame, from wherever the
    /// camera actually is. A blend authored onto a camera the player has been
    /// flying must not snap to some remembered origin first.
    #[test]
    fn a_blend_starts_from_wherever_the_camera_already_was() {
        let mut app = camera_app();
        let eye = Meters3::new(0.0, 100.0, 0.0);
        let camera = app
            .world_mut()
            .spawn((
                Transform::from_xyz(40.0, 0.0, 0.0),
                ScriptedCameraPose {
                    position: eye,
                    look_at: Meters3::ZERO,
                },
                ScriptedCameraBlend::new(1.0, CameraEasing::Linear),
            ))
            .id();

        tick(&mut app, 0.5);
        let midway = camera_at(&app, camera);
        let expected = Vec3::new(40.0, 0.0, 0.0).lerp(eye.to_engine(), 0.5);
        assert!(
            (midway - expected).length() < 1e-4,
            "the move started from the free pose, not from the origin: {midway:?}"
        );
    }

    /// `Smooth` is the default because a blend exists to stop being a cut: it
    /// has to leave slower than the rail-like `Linear` it shares a duration
    /// with.
    #[test]
    fn smooth_easing_leaves_slower_than_linear() {
        let eye = Meters3::new(0.0, 100.0, 0.0);
        let travelled = |easing| {
            let mut app = camera_app();
            let camera = app
                .world_mut()
                .spawn((
                    Transform::default(),
                    ScriptedCameraPose {
                        position: eye,
                        look_at: Meters3::ZERO,
                    },
                    ScriptedCameraBlend::new(1.0, easing),
                ))
                .id();
            tick(&mut app, 0.25);
            camera_at(&app, camera).length()
        };

        assert!(
            travelled(CameraEasing::Smooth) < travelled(CameraEasing::Linear),
            "the eased quarter is shorter than the linear one"
        );
        assert_eq!(
            CameraEasing::default(),
            CameraEasing::Smooth,
            "an authored blend that says nothing about easing is a move, not a rail"
        );
    }

    /// A blend of no seconds is a cut, and must not divide by its duration.
    #[test]
    fn a_blend_of_no_seconds_lands_on_the_first_frame() {
        let mut app = camera_app();
        let eye = Meters3::new(0.0, 100.0, 0.0);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraPose {
                    position: eye,
                    look_at: Meters3::ZERO,
                },
                ScriptedCameraBlend::new(0.0, CameraEasing::Smooth),
            ))
            .id();

        tick(&mut app, 0.016);
        assert!((camera_at(&app, camera) - eye.to_engine()).length() < 1e-4);
        assert!(app.world().get::<ScriptedCameraBlend>(camera).is_none());
    }

    /// A blend onto a live anchor keeps re-solving its destination while it
    /// travels, so a scene can move the camera onto a ship that is moving.
    #[test]
    fn a_blend_chases_an_anchor_that_moves_while_it_runs() {
        let mut app = camera_app();
        let ship = subject(&mut app, Vec3::ZERO);
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraAnchor {
                    anchor: ship,
                    offset: Meters3::new(0.0, 0.0, 100.0),
                    frame: CameraOffsetFrame::World,
                    look_at: ScriptedCameraLookAt::Anchor,
                },
                ScriptedCameraBlend::new(1.0, CameraEasing::Linear),
            ))
            .id();
        tick(&mut app, 0.5);

        let moved = Vec3::new(0.0, 0.0, 500.0);
        app.world_mut().entity_mut(ship).insert((
            Transform::from_translation(moved),
            GlobalTransform::from_translation(moved),
        ));
        tick(&mut app, 0.5);

        let solved = moved + Meters3::new(0.0, 0.0, 100.0).to_engine();
        assert!(
            (camera_at(&app, camera) - solved).length() < 1e-3,
            "the move landed on the anchor's CURRENT solve, not the one it started for"
        );
    }

    /// Handing the camera back drops the move with the pose. A blend left on a
    /// released camera would fight whatever rig took it over.
    #[test]
    fn releasing_the_camera_drops_a_move_in_flight() {
        let mut app = camera_app();
        let camera = app
            .world_mut()
            .spawn((
                Transform::default(),
                ScriptedCameraPose {
                    position: Meters3::new(0.0, 100.0, 0.0),
                    look_at: Meters3::ZERO,
                },
                ScriptedCameraBlend::new(10.0, CameraEasing::Smooth),
            ))
            .id();
        tick(&mut app, 0.5);

        app.world_mut()
            .entity_mut(camera)
            .remove::<ScriptedCameraPose>();
        tick(&mut app, 0.5);

        assert!(app.world().get::<ScriptedCameraBlend>(camera).is_none());
        assert!(app.world().get::<ScriptedCameraTransform>(camera).is_none());
    }

    /// The rig with the Load's shot restore before the producers, as the
    /// plugin orders it.
    fn resuming_camera_app() -> App {
        let mut app = camera_app();
        app.init_resource::<Time<Real>>();
        app.add_systems(
            PostUpdate,
            resume_camera_shot
                .run_if(resource_exists::<ResumedCameraShot>)
                .before(derive_scripted_camera_transform)
                .before(track_scripted_camera_anchor),
        );
        app
    }

    /// The scenario camera, and the ship it frames, addressed as `ship`, at
    /// 100 m on x.
    fn camera_and_ship(app: &mut App, camera_at: Transform) -> (Entity, Entity) {
        use crate::prelude::{ScenarioAddressableMarker, ScenarioScopedMarker};

        let ship_at = Transform::from_xyz(10.0, 0.0, 0.0);
        let ship = app
            .world_mut()
            .spawn((
                ScenarioScopedMarker,
                ScenarioAddressableMarker,
                EntityId("ship".to_string()),
                ship_at,
                GlobalTransform::from(ship_at),
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((ScenarioCameraMarker, WASDCameraController, camera_at))
            .id();
        (camera, ship)
    }

    /// A cinematic saved mid-blend into an anchored shot loads with the same
    /// shot: the same subject by its id, the same offset and look-at, the
    /// blend from the same start at the same age, and no free-fly controller.
    /// The loaded camera then moves frame by frame as the saved one does, and
    /// a save of the loaded camera writes the same shot.
    #[test]
    fn a_camera_shot_saved_mid_blend_loads_at_the_same_shot_and_age() {
        let mut played_on = resuming_camera_app();
        let (camera, ship) = camera_and_ship(&mut played_on, Transform::from_xyz(0.0, 5.0, 0.0));
        played_on
            .world_mut()
            .entity_mut(camera)
            .remove::<WASDCameraController>()
            .insert(ScriptedCameraAnchor {
                anchor: ship,
                offset: Meters3::new(0.0, 0.0, 100.0),
                frame: CameraOffsetFrame::Local,
                look_at: ScriptedCameraLookAt::Anchor,
            });
        tick(&mut played_on, 0.0);
        played_on
            .world_mut()
            .get_mut::<ScriptedCameraAnchor>(camera)
            .unwrap()
            .offset = Meters3::new(0.0, 0.0, 300.0);
        played_on
            .world_mut()
            .entity_mut(camera)
            .insert(ScriptedCameraBlend::new(2.0, CameraEasing::Smooth));
        for _ in 0..3 {
            tick(&mut played_on, 0.25);
        }
        let saved = saved_camera_shot(played_on.world()).expect("the run has a camera");
        assert!(
            saved.blend.is_some_and(|blend| {
                blend.elapsed == 0.75 && blend.relative_from == Some(Vec3::Z * 10.0)
            }),
            "saved mid-blend: {saved:?}"
        );
        let ron = ron::to_string(&saved).expect("the shot saves as RON");

        let mut loaded = resuming_camera_app();
        let (camera_loaded, _) = camera_and_ship(&mut loaded, Transform::from_xyz(-50.0, 0.0, 0.0));
        loaded.world_mut().insert_resource(ResumedCameraShot::new(
            ron::from_str(&ron).expect("the saved shot reads back"),
        ));
        tick(&mut loaded, 0.0);
        assert!(!loaded.world().contains_resource::<ResumedCameraShot>());
        assert!(
            loaded
                .world()
                .get::<WASDCameraController>(camera_loaded)
                .is_none(),
            "the shot holds the camera from its free-fly rig"
        );
        assert_eq!(
            saved_camera_shot(loaded.world()),
            Some(saved),
            "a second save equals the first"
        );

        for _ in 0..3 {
            tick(&mut played_on, 0.25);
            tick(&mut loaded, 0.25);
            let (left, right) = (
                camera_at(&loaded, camera_loaded),
                camera_at(&played_on, camera),
            );
            assert!(
                left.distance(right) < 1e-4,
                "the loaded camera moves as the saved one: {left} vs {right}"
            );
        }
    }
}
