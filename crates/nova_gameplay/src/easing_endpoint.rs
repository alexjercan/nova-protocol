//! Exact and free rest for an eased body.
//!
//! avian eases a body's render [`Transform`] between its last two fixed-step
//! poses with `bevy_transform_interpolation`. Upstream writes the transform of
//! every eased body on every frame, whether the body moved or not. That has
//! two costs for a body at rest:
//!
//! - The write marks the transform changed. Each frame then propagates the
//!   body's whole subtree, poses its colliders again and extracts its meshes
//!   again. A ship is hundreds of entities, and most ships are at rest.
//! - `ease_translation_lerp` writes `start.lerp(end, t)`, and glam's `lerp` is
//!   `start * (1 - t) + end * t`. For equal ends that sum can miss `end` by one
//!   `f32` quantum, and the quantum grows with the distance from the origin:
//!   9.5e-6 m at 120 m, 0.31 m at 3,600 km. A body at rest then shakes by one
//!   quantum from frame to frame, and the chase camera, which aims at the
//!   player's eased hull, turns the whole view with it.
//!
//! [`EasingEndpointPlugin`] settles each channel (translation, rotation, scale)
//! whose two ends are bit-equal: the transform is put on that end and the end
//! is cleared. Upstream eases only a channel that has both ends, so it leaves
//! the body alone until the next fixed step sets a new end. Every other channel
//! keeps the upstream result: ends that differ, a missing end, a nonlinear
//! easing and a body that opted out of the easing.
//!
//! Few bodies rest that exactly. The solver leaves a docked station a rotation
//! of 1e-7 rad per step, and a parked ship in orbit drifts 5 mm per step. The
//! plugin therefore also holds a body whose new pose is less than
//! [`HOLD_PIXELS`] from the pose last shown, as the nearest active camera sees
//! it. A held body keeps the shown [`Transform`], unmarked, so its subtree is
//! not propagated. The transform trails the exact pose by at most [`HOLD_MAX`].
//! avian reads a changed `GlobalTransform` back into `Position` and
//! `Rotation`, so each fixed step starts with the held bodies back on their
//! exact pose and their `GlobalTransform` unmarked: the trail never reaches the
//! physics. Read the avian pose where it must be exact, and move a body through
//! it: a transform nudge below the hold is dropped.
//!
//! At the end of a frame the whole subtree of a held body stands on the shown
//! pose, whatever was propagated in the steps. A Load depends on that: it puts
//! the shown pose back and resumes the hold ([`resume_shown_pose`]), and the
//! loaded world then plays on exactly as the saved one.

use avian3d::prelude::{Position, Rotation, Sensor};
use bevy::{
    ecs::{
        change_detection::{Tick, MAX_CHANGE_AGE},
        system::SystemChangeTick,
    },
    prelude::*,
};
use bevy_transform_interpolation::{
    reset_easing_states_on_transform_change, NoRotationEasing, NoScaleEasing, NoTranslationEasing,
    NonlinearRotationEasing, NonlinearTranslationEasing, RotationEasingState, ScaleEasingState,
    TransformEasingSystems, TranslationEasingState,
};

/// The easing endpoint plugin.
pub mod prelude {
    pub use super::{resume_shown_pose, EasingEndpointPlugin, EasingEndpointSystems};
}

/// Shows an eased body at rest at exactly its fixed-step pose, and does not
/// mark its transform changed. Add it with `PhysicsPlugins`, which brings the
/// easing it corrects.
pub struct EasingEndpointPlugin;

/// The settling, in `RunFixedMainLoop` after the fixed steps and before
/// [`TransformEasingSystems::Ease`]. `Update` and the transform propagation in
/// `PostUpdate` read the settled pose.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EasingEndpointSystems;

impl Plugin for EasingEndpointPlugin {
    fn build(&self, app: &mut App) {
        // After the reset, which reads both ends to tell a teleport from an
        // eased pose.
        app.configure_sets(
            RunFixedMainLoop,
            EasingEndpointSystems
                .after(RunFixedMainLoopSystems::FixedMainLoop)
                .after(reset_easing_states_on_transform_change)
                .before(TransformEasingSystems::Ease),
        );
        app.register_required_components::<TranslationEasingState, ShownPose>();
        app.insert_resource(FixedStepsBegan(Tick::new(0)));
        app.add_systems(
            FixedFirst,
            complete_held_pose.before(TransformEasingSystems::Reset),
        );
        app.add_systems(
            RunFixedMainLoop,
            (
                note_fixed_steps_begin.in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
                (
                    hold_unseen_motion,
                    (settle_translation, settle_rotation, settle_scale),
                )
                    .chain()
                    .in_set(EasingEndpointSystems),
                record_shown_pose.after(TransformEasingSystems::Ease),
            ),
        );
    }
}

/// The motion a held body may hide, in pixels of the nearest active camera.
const HOLD_PIXELS: f32 = 0.1;

/// The least motion that is shown, in engine units (1 mm). It covers a body
/// that is at the camera.
const HOLD_MIN: f32 = 1e-4;

/// The most motion that is hidden, in engine units (0.5 m). Gameplay reads the
/// `GlobalTransform` of far hulls too, so distance alone must not decide.
const HOLD_MAX: f32 = 0.05;

/// How far a hull reaches from its root, in engine units. The nearest part of
/// a body, not its root, sets what the camera can see, and a turn moves the
/// far end of the hull the most.
const HULL_REACH: f32 = 100.0;

/// The local pose of an eased body when its subtree was last propagated. It
/// starts as no pose, which no motion is near.
#[derive(Component)]
struct ShownPose {
    translation: Vec3,
    rotation: Quat,
    /// The fixed-step pose of a body that is held off it, until the next step.
    exact: Option<(Vec3, Quat)>,
}

impl Default for ShownPose {
    fn default() -> Self {
        Self {
            translation: Vec3::NAN,
            rotation: Quat::from_xyzw(f32::NAN, f32::NAN, f32::NAN, f32::NAN),
            exact: None,
        }
    }
}

/// Resume the display of a loaded body that stands on its saved shown pose, with
/// its saved easing and its saved physics pose. A body whose easing has no ends
/// is at rest on its physics pose or held off it, so the two poses tell which.
pub fn resume_shown_pose(world: &mut World, body: Entity) {
    let Some(&transform) = world.get::<Transform>(body) else {
        return;
    };
    let eased = world
        .get::<TranslationEasingState>(body)
        .is_some_and(|easing| easing.end.is_some())
        || world
            .get::<RotationEasingState>(body)
            .is_some_and(|easing| easing.end.is_some());
    let exact = (!eased)
        .then(|| stepped_pose(world, body))
        .flatten()
        .filter(|&(translation, rotation)| {
            (translation, rotation) != (transform.translation, transform.rotation)
                && translation.distance(transform.translation) <= HOLD_MAX
        });
    if let Some(mut shown) = world.get_mut::<ShownPose>(body) {
        *shown = ShownPose {
            translation: transform.translation,
            rotation: transform.rotation,
            exact,
        };
    }
}

/// The local pose avian's writeback (`position_to_transform`) gives a body, bit
/// for bit. Under a parent it goes through a matrix, which rounds the rotation
/// and can flip the sign of the quaternion.
fn stepped_pose(world: &World, body: Entity) -> Option<(Vec3, Quat)> {
    let position = world.get::<Position>(body)?.0;
    let rotation = world.get::<Rotation>(body)?.0;
    let Some(parent) = world.get::<ChildOf>(body).map(ChildOf::parent) else {
        return Some((position, rotation));
    };
    let mut frame = world.get::<GlobalTransform>(parent)?.compute_transform();
    if let Some(position) = world.get::<Position>(parent) {
        frame.translation = position.0;
    }
    if let Some(rotation) = world.get::<Rotation>(parent) {
        frame.rotation = rotation.0;
    }
    let local =
        GlobalTransform::from(Transform::from_translation(position).with_rotation(rotation))
            .reparented_to(&GlobalTransform::from(frame));
    Some((local.translation, local.rotation))
}

/// When this frame's fixed steps began. A `GlobalTransform` that changed since
/// was propagated in a step, from the exact pose.
#[derive(Resource)]
struct FixedStepsBegan(Tick);

fn note_fixed_steps_begin(mut began: ResMut<FixedStepsBegan>, ticks: SystemChangeTick) {
    began.0 = ticks.this_run();
}

/// A change tick that every reader takes as long past.
fn long_past(ticks: &SystemChangeTick) -> Tick {
    Tick::new(ticks.this_run().get().wrapping_sub(MAX_CHANGE_AGE))
}

/// The distance a body at `at` can move before the nearest camera shows it.
/// `eyes` holds each camera's position and the size of its pixel at distance 1.
fn unseen_distance(at: Vec3, eyes: &[(Vec3, f32)]) -> f32 {
    eyes.iter()
        .map(|(eye, pixel)| (eye.distance(at) - HULL_REACH).max(0.0) * pixel * HOLD_PIXELS)
        .reduce(f32::min)
        .unwrap_or(0.0)
        .clamp(HOLD_MIN, HOLD_MAX)
}

/// Put a body whose new fixed-step pose cannot be told from the shown one back
/// on the shown one, without marking it changed. The shown pose, not the new
/// one: every ship of a sector is in one tree, and Bevy visits the whole tree
/// when one part of it moves. A transform that differs from its propagated pose
/// would then propagate too. A body that a fixed step propagated is marked, so
/// that the frame puts its subtree back on the shown pose. Only a pose from a
/// fixed step is held: a transform written elsewhere has no end here, and stays
/// a change. A sensor draws nothing, so holding it gains nothing.
#[expect(
    clippy::type_complexity,
    reason = "the filter is the union of the two easing filters"
)]
fn hold_unseen_motion(
    mut bodies: Query<
        (
            &mut Transform,
            Ref<GlobalTransform>,
            &mut ShownPose,
            &mut TranslationEasingState,
            &mut RotationEasingState,
        ),
        (
            Without<NonlinearTranslationEasing>,
            Without<NoTranslationEasing>,
            Without<NonlinearRotationEasing>,
            Without<NoRotationEasing>,
            Without<Sensor>,
        ),
    >,
    cameras: Query<(&Camera, &Projection, &GlobalTransform), With<Camera3d>>,
    steps_began: Res<FixedStepsBegan>,
    ticks: SystemChangeTick,
) {
    let eyes: Vec<(Vec3, f32)> = cameras
        .iter()
        .filter(|(camera, ..)| camera.is_active)
        .map(|(camera, projection, at)| {
            let pixel = match (projection, camera.physical_viewport_size()) {
                (Projection::Perspective(lens), Some(size)) if size.y > 0 => {
                    2.0 * (lens.fov * 0.5).tan() / size.y as f32
                }
                // Not a lens whose pixel grows with distance: hide nothing.
                _ => 0.0,
            };
            (at.translation(), pixel)
        })
        .collect();
    let never = long_past(&ticks);

    for (mut transform, global, mut shown, mut translation, mut rotation) in &mut bodies {
        let (Some(to), Some(turn)) = (translation.end, rotation.end) else {
            continue;
        };
        let unseen = unseen_distance(global.translation(), &eyes);
        // Twice the chord is the angle, for the small angles that matter here.
        let chord = (turn - shown.rotation)
            .length()
            .min((turn + shown.rotation).length());
        let still = to.distance(shown.translation) <= unseen && 2.0 * chord * HULL_REACH <= unseen;
        if !still {
            continue;
        }
        let pose = transform.bypass_change_detection();
        pose.translation = shown.translation;
        pose.rotation = shown.rotation;
        let propagated = global
            .last_changed()
            .is_newer_than(steps_began.0, ticks.this_run());
        if propagated {
            transform.set_changed();
        } else {
            transform.set_last_changed(never);
        }
        translation.end = None;
        rotation.end = None;
        shown.exact = Some((to, turn));
    }
}

/// Put each held body back on its exact pose for the step, unmarked. The
/// upstream completion does this from the easing ends, which a hold clears. The
/// `GlobalTransform` of a held body can be marked with the shown pose, which
/// avian would read back as a move, so it is unmarked too. A body that
/// something moved since the hold is no longer on the shown pose and keeps the
/// move.
fn complete_held_pose(
    mut bodies: Query<(&mut Transform, &mut GlobalTransform, &mut ShownPose)>,
    ticks: SystemChangeTick,
) {
    let never = long_past(&ticks);
    for (mut transform, mut global, mut shown) in &mut bodies {
        let Some((translation, rotation)) = shown.exact else {
            continue;
        };
        shown.exact = None;
        if transform.translation == shown.translation && transform.rotation == shown.rotation {
            let pose = transform.bypass_change_detection();
            pose.translation = translation;
            pose.rotation = rotation;
            global.set_last_changed(never);
        }
    }
}

/// Remember each pose that the next propagation shows.
fn record_shown_pose(mut bodies: Query<(&Transform, &mut ShownPose), Changed<Transform>>) {
    for (transform, mut shown) in &mut bodies {
        shown.translation = transform.translation;
        shown.rotation = transform.rotation;
    }
}

/// Settle each body whose translation ends are bit-equal. The filter is the
/// one `ease_translation_lerp` eases under. A body already on its end is not
/// written.
fn settle_translation(
    mut bodies: Query<
        (&mut Transform, &mut TranslationEasingState),
        (
            Without<NonlinearTranslationEasing>,
            Without<NoTranslationEasing>,
        ),
    >,
) {
    for (mut transform, mut easing) in &mut bodies {
        if let Some(end) = easing.end.filter(|end| easing.start == Some(*end)) {
            if transform.translation != end {
                transform.translation = end;
            }
            easing.end = None;
        }
    }
}

/// [`settle_translation`] for the rotation, under `ease_rotation_slerp`'s
/// filter.
fn settle_rotation(
    mut bodies: Query<
        (&mut Transform, &mut RotationEasingState),
        (Without<NonlinearRotationEasing>, Without<NoRotationEasing>),
    >,
) {
    for (mut transform, mut easing) in &mut bodies {
        if let Some(end) = easing.end.filter(|end| easing.start == Some(*end)) {
            if transform.rotation != end {
                transform.rotation = end;
            }
            easing.end = None;
        }
    }
}

/// [`settle_translation`] for the scale, under `ease_scale_lerp`'s filter.
fn settle_scale(
    mut bodies: Query<(&mut Transform, &mut ScaleEasingState), Without<NoScaleEasing>>,
) {
    for (mut transform, mut easing) in &mut bodies {
        if let Some(end) = easing.end.filter(|end| easing.start == Some(*end)) {
            if transform.scale != end {
                transform.scale = end;
            }
            easing.end = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};
    use bevy_transform_interpolation::prelude::{
        TransformInterpolation, TransformInterpolationPlugin,
    };

    use super::*;

    /// 3,600 km out, in engine units: where the at-rest shake was measured.
    const FAR: Vec3 = Vec3::new(216_000.0, 0.0, 288_000.0);

    /// Uneven frame steps, so the overstep takes many values.
    const FRAME_MICROS: [u64; 8] = [6_000, 11_000, 8_000, 10_000, 7_000, 13_000, 5_000, 10_000];

    /// The translation `Update` read on each frame, after the easing ran.
    #[derive(Resource, Default)]
    struct Shown(Vec<Vec3>);

    fn record_shown(body: Single<&Transform>, mut shown: ResMut<Shown>) {
        shown.0.push(body.translation);
    }

    /// Frames, out of 160, on which `Update` read a resting body at `FAR`
    /// anywhere but `FAR`.
    fn frames_off_rest(with_endpoint_plugin: bool) -> usize {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformInterpolationPlugin::default()));
        if with_endpoint_plugin {
            app.add_plugins(EasingEndpointPlugin);
        }
        app.init_resource::<Shown>();
        app.add_systems(Update, record_shown);
        app.world_mut()
            .spawn((Transform::from_translation(FAR), TransformInterpolation));
        app.finish();
        app.cleanup();
        for step in FRAME_MICROS.iter().cycle().take(160) {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(
                *step,
            )));
            app.update();
        }
        let shown = &app.world().resource::<Shown>().0;
        assert_eq!(shown.len(), 160);
        shown
            .iter()
            .filter(|translation| **translation != FAR)
            .count()
    }

    #[test]
    fn a_resting_body_far_from_the_origin_is_shown_at_its_exact_pose() {
        // The reproduced failure. If upstream ever preserves equal ends, this
        // fails, and the plugin has nothing left to correct: delete both.
        let upstream = frames_off_rest(false);
        assert!(
            upstream > 0,
            "upstream easing kept a resting far body exact on every frame"
        );
        assert_eq!(frames_off_rest(true), 0, "upstream shook {upstream} frames");
    }

    #[test]
    fn only_bit_equal_translation_ends_are_settled() {
        let off = FAR + Vec3::X * 0.015_625;
        let ends = |start: Vec3, end: Vec3| TranslationEasingState {
            start: Some(start),
            end: Some(end),
        };
        let mut world = World::new();
        let held = world
            .spawn((Transform::from_translation(off), ends(FAR, FAR)))
            .id();
        let already_exact = world
            .spawn((Transform::from_translation(FAR), ends(FAR, FAR)))
            .id();
        let moving = world
            .spawn((Transform::from_translation(off), ends(FAR, FAR + Vec3::X)))
            .id();
        let no_end = world
            .spawn((
                Transform::from_translation(off),
                TranslationEasingState {
                    start: Some(FAR),
                    end: None,
                },
            ))
            .id();
        let nonlinear = world
            .spawn((
                Transform::from_translation(off),
                ends(FAR, FAR),
                NonlinearTranslationEasing,
            ))
            .id();
        let opted_out = world
            .spawn((
                Transform::from_translation(off),
                ends(FAR, FAR),
                NoTranslationEasing,
            ))
            .id();
        world.clear_trackers();

        world.run_system_once(settle_translation).unwrap();

        let shown = |world: &World, body: Entity| {
            let entity = world.entity(body);
            let transform = entity.get_ref::<Transform>().unwrap();
            let end = entity.get::<TranslationEasingState>().unwrap().end;
            (transform.translation, transform.is_changed(), end)
        };
        assert_eq!(shown(&world, held), (FAR, true, None));
        assert_eq!(shown(&world, already_exact), (FAR, false, None));
        assert_eq!(shown(&world, moving), (off, false, Some(FAR + Vec3::X)));
        assert_eq!(shown(&world, no_end), (off, false, None));
        for untouched in [nonlinear, opted_out] {
            assert_eq!(
                shown(&world, untouched),
                (off, false, Some(FAR)),
                "{untouched}"
            );
        }
    }

    /// Counts the frames on which `Update` saw the body's transform changed.
    #[derive(Resource, Default)]
    struct Moved(usize);

    #[test]
    fn a_resting_body_does_not_mark_its_transform_changed() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformInterpolationPlugin::default(),
            EasingEndpointPlugin,
        ));
        app.init_resource::<Moved>();
        app.add_systems(
            Update,
            |changed: Query<(), Changed<Transform>>, mut moved: ResMut<Moved>| {
                moved.0 += changed.iter().count();
            },
        );
        app.world_mut()
            .spawn((Transform::from_translation(FAR), TransformInterpolation));
        app.finish();
        app.cleanup();
        for step in FRAME_MICROS.iter().cycle().take(160) {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(
                *step,
            )));
            app.update();
        }
        assert_eq!(app.world().resource::<Moved>().0, 1, "only the spawn");
    }

    /// Drift a body by `per_step` along X on every fixed step for 160 frames.
    /// Returns the frames that marked its transform changed, and the furthest
    /// its propagated pose trailed its exact pose in `Last`.
    fn drift(per_step: f32) -> (usize, f32) {
        /// The exact pose, which avian holds in `Position`.
        #[derive(Resource, Default)]
        struct Exact(f32);
        #[derive(Resource, Default)]
        struct Trail(f32);

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            TransformInterpolationPlugin::default(),
            EasingEndpointPlugin,
        ));
        app.init_resource::<Moved>()
            .init_resource::<Exact>()
            .init_resource::<Trail>();
        app.add_systems(
            FixedUpdate,
            move |mut exact: ResMut<Exact>, mut body: Single<&mut Transform>| {
                exact.0 += per_step;
                body.translation.x = exact.0;
            },
        );
        app.add_systems(
            Update,
            |changed: Query<(), Changed<Transform>>, mut moved: ResMut<Moved>| {
                moved.0 += changed.iter().count();
            },
        );
        app.add_systems(
            Last,
            |body: Single<&GlobalTransform>, exact: Res<Exact>, mut trail: ResMut<Trail>| {
                trail.0 = trail.0.max((exact.0 - body.translation().x).abs());
            },
        );
        app.world_mut()
            .spawn((Transform::default(), TransformInterpolation));
        app.finish();
        app.cleanup();
        for step in FRAME_MICROS.iter().cycle().take(160) {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_micros(
                *step,
            )));
            app.update();
        }
        (
            app.world().resource::<Moved>().0,
            app.world().resource::<Trail>().0,
        )
    }

    #[test]
    fn a_drift_too_small_to_see_is_shown_in_rare_steps_and_never_falls_behind() {
        let (moved, trail) = drift(HOLD_MIN / 10.0);
        assert!((2..=30).contains(&moved), "marked on {moved} frames");
        // One step more than the hold: easing shows the step before.
        assert!(trail <= HOLD_MIN * 1.2, "the shown pose trailed by {trail}");
        // A motion that can be seen is eased on every frame after its first
        // step.
        let (moved, _) = drift(HOLD_MIN * 100.0);
        assert!(moved > 150, "a visible motion showed on {moved} frames");
    }

    #[test]
    fn the_nearest_camera_sets_how_much_motion_is_hidden() {
        let pixel = 0.8 / 1080.0;
        let near = (Vec3::ZERO, pixel);
        let far = (Vec3::X * 1.0e6, pixel);
        // No camera, and a camera at the hull: only the minimum.
        assert_eq!(unseen_distance(Vec3::ZERO, &[]), HOLD_MIN);
        assert_eq!(unseen_distance(Vec3::X * 50.0, &[far, near]), HOLD_MIN);
        // A tenth of a pixel in between, and never past the maximum.
        let at = Vec3::X * (HULL_REACH + 200.0);
        let tenth = 200.0 * pixel * HOLD_PIXELS;
        assert!((unseen_distance(at, &[near, far]) - tenth).abs() < 1e-6);
        assert_eq!(unseen_distance(Vec3::Y * 1.0e5, &[near]), HOLD_MAX);
    }

    #[test]
    fn a_held_hull_moves_exactly_as_one_that_is_shown_exactly() {
        use avian3d::prelude::{Collider, ColliderDensity, LinearVelocity, Position, RigidBody};

        // Far enough out that a frame's motion is under the hold, and with a
        // part that turns, which makes avian read the hull's pose back.
        let run = |hold: bool| {
            let mut app = crate::test_support::unfinished_integrity_physics_app();
            if hold {
                app.add_plugins(EasingEndpointPlugin);
            }
            app.finish();
            let hull = app
                .world_mut()
                .spawn((
                    RigidBody::Dynamic,
                    TransformInterpolation,
                    Transform::from_xyz(12.0, -3.0, 40.0),
                    LinearVelocity(Vec3::new(0.002, 0.001, 0.0)),
                    Collider::cuboid(1.0, 1.0, 1.0),
                    ColliderDensity(1.0),
                ))
                .id();
            let part = app
                .world_mut()
                .spawn((ChildOf(hull), Transform::from_xyz(0.0, 1.0, 0.0)))
                .id();
            (0..200)
                .map(|_| {
                    app.world_mut()
                        .get_mut::<Transform>(part)
                        .unwrap()
                        .rotate_y(0.1);
                    app.update();
                    let world = app.world();
                    let pose = |entity| *world.get::<Transform>(entity).unwrap();
                    assert_eq!(
                        *world.get::<GlobalTransform>(part).unwrap(),
                        GlobalTransform::from(pose(hull)) * pose(part),
                        "the part stands on the pose the hull is shown at"
                    );
                    world.get::<Position>(hull).unwrap().0
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(run(true), run(false));
    }
}
