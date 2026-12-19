//! Exact rest for an eased body far from the world origin.
//!
//! avian eases a body's render [`Transform`] between its last two fixed-step
//! poses with `bevy_transform_interpolation`'s `ease_translation_lerp`, which
//! writes `start.lerp(end, t)`. glam's `lerp` is `start * (1 - t) + end * t`.
//! For equal ends that sum can miss `end` by one `f32` quantum, and the
//! quantum grows with the distance from the origin: 9.5e-6 m at 120 m, 0.31 m
//! at 3,600 km. A body at rest then shakes by one quantum from frame to frame,
//! and the chase camera, which aims at the player's eased hull, turns the
//! whole view with it.
//!
//! [`EasingEndpointPlugin`] shows a body whose two translation ends are
//! bit-equal at exactly that translation. Every other translation keeps the
//! upstream result: ends that differ, a missing end, a nonlinear easing and a
//! body that opted out of translation easing. Rotation keeps the upstream
//! `slerp`.

use bevy::prelude::*;
use bevy_transform_interpolation::{
    NoTranslationEasing, NonlinearTranslationEasing, TransformEasingSystems, TranslationEasingState,
};

/// The easing endpoint plugin.
pub mod prelude {
    pub use super::{EasingEndpointPlugin, EasingEndpointSystems};
}

/// Shows an eased body at rest at exactly its fixed-step translation. Add it
/// with `PhysicsPlugins`, which brings the easing it corrects.
pub struct EasingEndpointPlugin;

/// The correction, in `RunFixedMainLoop` after
/// [`TransformEasingSystems::Ease`] and before
/// [`TransformEasingSystems::UpdateEasingTick`]. `Update` and the transform
/// propagation in `PostUpdate` read the corrected pose.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EasingEndpointSystems;

impl Plugin for EasingEndpointPlugin {
    fn build(&self, app: &mut App) {
        // Before the easing tick, so the write is dated as easing. A later
        // write reads as a teleport to `reset_easing_states_on_transform_change`.
        app.configure_sets(
            RunFixedMainLoop,
            EasingEndpointSystems
                .after(TransformEasingSystems::Ease)
                .before(TransformEasingSystems::UpdateEasingTick),
        );
        app.add_systems(
            RunFixedMainLoop,
            hold_equal_translation.in_set(EasingEndpointSystems),
        );
    }
}

/// Put a body whose translation ends are bit-equal on that end. The filter is
/// the one `ease_translation_lerp` eases under. A body already on its end is
/// not written, so the correction never marks a `Transform` changed itself.
fn hold_equal_translation(
    mut bodies: Query<
        (&mut Transform, &TranslationEasingState),
        (
            Without<NonlinearTranslationEasing>,
            Without<NoTranslationEasing>,
        ),
    >,
) {
    for (mut transform, easing) in &mut bodies {
        let (Some(start), Some(end)) = (easing.start, easing.end) else {
            continue;
        };
        if start == end && transform.translation != end {
            transform.translation = end;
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
    fn only_bit_equal_translation_ends_are_held() {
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

        world.run_system_once(hold_equal_translation).unwrap();

        let shown = |world: &World, body: Entity| {
            let transform = world.entity(body).get_ref::<Transform>().unwrap();
            (transform.translation, transform.is_changed())
        };
        assert_eq!(shown(&world, held), (FAR, true));
        assert_eq!(shown(&world, already_exact), (FAR, false));
        for untouched in [moving, no_end, nonlinear, opted_out] {
            assert_eq!(shown(&world, untouched), (off, false), "{untouched}");
        }
    }
}
