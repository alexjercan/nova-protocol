//! Background pipeline compiles: the two rules that make them safe.
//!
//! The windowed game compiles render pipelines on worker threads, so the first
//! draw of a new material or effect does not stop the frame for the length of
//! a driver compile. A draw whose pipeline is not ready is skipped, and that
//! costs two callers something:
//!
//! - A STILL, one picture taken by a camera that then stops, would keep the
//!   gap. It holds its camera on until [`CompilingPipelines::drawn_after`].
//! - THE EXIT. A compile still running while the main thread tears the device
//!   down drops the last `Arc<Device>` on a worker and SIGSEGVs in the driver.
//!   The render frame of an [`AppExit`] waits for every running compile, and
//!   dropping the app waits for that frame. A browser has no compile workers
//!   and must not block its thread, so the web build has no such wait.
//!
//! Not gameplay logic: this crate is the lowest one the still cameras
//! (`nova_interface`, `nova_editor`) and the app builder (`nova_core`) share.

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use bevy::{
    prelude::*,
    render::{
        render_resource::{CachedPipelineState, PipelineCache},
        Render, RenderApp, RenderSystems,
    },
};

/// The compile count a still camera waits on, and the plugin that keeps it.
pub mod prelude {
    pub use super::{CompilingPipelines, PipelineCompilePlugin};
}

/// How many main-world frames after a camera turns on the count can first
/// include what that camera queued: the render world runs one frame behind.
const RENDER_LAG_FRAMES: u32 = 2;

/// How many pipelines the render world still has to finish. Shared by the main
/// and the render world. It stays 0 in an app with no renderer.
#[derive(Resource, Clone, Default)]
pub struct CompilingPipelines(Arc<AtomicUsize>);

impl CompilingPipelines {
    /// Whether a camera that has been on for `frames` main-world frames has
    /// drawn a picture with every pipeline it asked for.
    pub fn drawn_after(&self, frames: u32) -> bool {
        frames >= RENDER_LAG_FRAMES && self.0.load(Ordering::Acquire) == 0
    }
}

/// Counts the compiles in flight and finishes them before the app exits.
///
/// Add it after `DefaultPlugins`: it needs the render sub-app to exist.
pub struct PipelineCompilePlugin;

impl Plugin for PipelineCompilePlugin {
    fn build(&self, app: &mut App) {
        let compiling = CompilingPipelines::default();
        app.insert_resource(compiling.clone());
        // A headless app has no render sub-app and compiles nothing.
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .insert_resource(compiling)
            .add_systems(Render, count_compiles.in_set(RenderSystems::Cleanup));
        #[cfg(not(target_arch = "wasm32"))]
        exit::build(render_app);
    }
}

fn count_compiles(cache: Res<PipelineCache>, compiling: Res<CompilingPipelines>) {
    let count = cache
        .pipelines()
        .filter(|pipeline| {
            matches!(
                pipeline.state,
                CachedPipelineState::Queued | CachedPipelineState::Creating(_)
            )
        })
        .count();
    compiling.0.store(count, Ordering::Release);
}

/// The wait of an exit frame for the compiles that worker threads still run.
#[cfg(not(target_arch = "wasm32"))]
mod exit {
    use std::time::Duration;

    use bevy::{
        prelude::*,
        render::{
            render_resource::{CachedPipelineState, PipelineCache},
            Extract, ExtractSchedule, Render, RenderSystems,
        },
    };

    use super::count_compiles;

    /// How long the exit frame sleeps between two looks at the running
    /// compiles.
    const EXIT_POLL: Duration = Duration::from_millis(1);

    /// Whether the main world asked to exit in the frame the render world
    /// draws.
    #[derive(Resource, Default)]
    struct RenderExiting(bool);

    pub(super) fn build(render_app: &mut SubApp) {
        render_app
            .init_resource::<RenderExiting>()
            .add_systems(ExtractSchedule, extract_exit)
            .add_systems(
                Render,
                finish_compiles_before_exit
                    .run_if(|exiting: Res<RenderExiting>| exiting.0)
                    .before(count_compiles)
                    .in_set(RenderSystems::Cleanup),
            );
    }

    fn extract_exit(mut exiting: ResMut<RenderExiting>, exits: Extract<Res<Messages<AppExit>>>) {
        exiting.0 = !exits.is_empty();
    }

    /// Wait for every compile a worker is running.
    ///
    /// It watches the tasks and does not poll the cache: a poll also starts
    /// queued pipelines again, and one whose shader never loads would queue
    /// forever.
    fn finish_compiles_before_exit(cache: Res<PipelineCache>) {
        while cache.pipelines().any(|pipeline| {
            matches!(&pipeline.state, CachedPipelineState::Creating(task) if !task.is_finished())
        }) {
            std::thread::sleep(EXIT_POLL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The count a still reads right after its camera turns on is from before
    /// the camera drew, so a zero there proves nothing.
    #[test]
    fn a_still_is_not_drawn_before_the_render_world_has_seen_its_camera() {
        let compiling = CompilingPipelines::default();
        assert!(!compiling.drawn_after(RENDER_LAG_FRAMES - 1));
        assert!(compiling.drawn_after(RENDER_LAG_FRAMES));

        compiling.0.store(1, Ordering::Release);
        assert!(!compiling.drawn_after(RENDER_LAG_FRAMES));
    }
}
