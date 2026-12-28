//! The training handbook's demonstrations: the grid every lesson loop is cut
//! on, the profile a producer records at, and the camera a lesson
//! sheet is shot with.
//!
//! A lesson's art is REAL FOOTAGE of the game at
//! `assets/base/training/<lesson>.webp`, and the game cuts a loop by the grid
//! the LESSON authors (`crates/nova_authoring/src/base_content/lessons/`),
//! not by anything in the file. [`LESSON_GRID`] is this side of that
//! agreement; `crates/nova_authoring/tests/lesson_media.rs` holds the other.
//!
//! ## Why a loop wraps cleanly
//!
//! Twenty frames at ten a second is TWO SECONDS, played back forever. A loop
//! shows a thing being DONE - a key pressed, a lock charging, a bracket
//! landing. The camera holds still and the action is the motion: a few cells of
//! the state before, the act itself, and the rest of the sheet holding the
//! state after. It wraps back to the start to do it again, which reads as a
//! repeat rather than as a glitch because the camera never moved.
//!
//! When the act is the SHIP MOVING, a camera fixed in the world loses it in
//! two seconds, and the player's own chase camera sits close astern where the
//! hull is a drive bell filling the cell. [`LessonChase`] holds a fixed offset
//! IN THE WORLD from the moving hull. The ship keeps its place in the cell and
//! its attitude on the screen, the rock field goes past behind it, and a hull
//! the flight computer turns end for end is SEEN to turn, because the eye it
//! turns under did not turn with it.

// Each producer includes the whole module and uses the part its lesson needs;
// the unused half is not dead code, it is another lesson's tool.
#![allow(
    dead_code,
    reason = "one source, many example targets: what one producer leaves unused another needs, so no single build can fulfil an expectation"
)]

use bevy::prelude::*;
use nova_protocol::{
    nova_debug::harness::{AutopilotPlugin, CAPTURE_RESOLUTION, LOOP_CRF, LOOP_FPS},
    prelude::*,
};

/// The grid the base handbook authors for every loop lesson: twenty frames as
/// a 4x5 sheet of 960x540 cells. The cell is 16:9, so a producer records at a
/// 16:9 window and every frame scales without squashing.
///
/// The cell is HALF the capture window on each side, and that is the point:
/// the Lessons pane draws a demonstration about 900 logical pixels wide, so a
/// smaller cell would be shown as an upscale. The whole sheet is 3840x2700 -
/// one clean 2x downscale per frame, and both sides inside the 4096 texture
/// size a WebGL2 target is allowed to stop at. That ceiling is what sets the
/// LENGTH: twenty cells of this size is as long as a demonstration can be
/// without either shrinking the cell or splitting the sheet.
pub const LESSON_GRID: SheetGrid = SheetGrid {
    columns: 4,
    rows: 5,
    cell: (960, 540),
};

/// Frames a second a lesson sheet is recorded and played back at - the
/// `frames_per_second` the authored lesson carries. The recorder pins the
/// armed run's clock to it, so one rendered frame IS one cell, and a beat held
/// on `frames(n)` inside a recording is n cells of the sheet.
///
/// Ten rather than twelve: with the cell size fixed by the pane and the sheet
/// fixed by the texture ceiling, the frame RATE is the only knob left that
/// buys duration, and two seconds of demonstration is worth more than the
/// smoothness the last two frames a second would add.
pub const LESSON_FPS: u32 = 10;

/// How long ONE cell of a lesson sheet lasts, in ship seconds: the handbook's
/// cadence, inverted.
pub const LESSON_CELL_SECS: f32 = 1.0 / LESSON_FPS as f32;

/// The pixel size of a still lesson's demonstration: the capture window
/// itself, kept whole. A still has no grid to pay for, so there is nothing to
/// gain by shrinking it - `scripts/capture-lesson-media.sh` only changes the
/// codec.
pub const LESSON_STILL: (u32, u32) = CAPTURE_RESOLUTION;

/// What a lesson producer records at: a 16:9 master at the handbook's cadence,
/// with no output scale of its own - a sheet is scaled by its own cell size at
/// tile time, and a still by the packaging script.
///
/// The frame cap is four sheets' worth. A sheet closes itself at its own
/// twenty, so the cap only catches a producer that opened a loop it never
/// closes.
pub fn lesson_profile() -> LoopProfile {
    LoopProfile {
        window_resolution: (1920, 1080),
        output_resolution: (1920, 1080),
        fps: LESSON_FPS,
        crf: LOOP_CRF,
        frame_cap: LESSON_GRID.frames() * 4,
    }
}

/// Record the requested simulation seconds at web cadence.
pub fn record_web_loop(
    script: AutopilotPlugin<GameStates>,
    name: &'static str,
    seconds: u32,
) -> AutopilotPlugin<GameStates> {
    script
        .step(format!("record {name}"))
        .on_enter(move |world| loop_start(world, name))
        .until(frames(seconds * LOOP_FPS))
        .add()
        .step(format!("write {name}"))
        .on_enter(move |world| loop_end(world, name))
        .until(loop_written(name))
        .deadline(60.0)
        .add()
}

/// A camera that rides beside the player's hull: the same offset from it in
/// WORLD axes on every frame, looking at it.
///
/// World axes, not ship axes, and that is the whole design. A rig bolted to
/// the hull's own frame shows a flip as the background spinning round a still
/// ship, which is the opposite of what a braking order looks like to fly. Held
/// in world axes, the hull turns on the screen and the field behind it only
/// slides, so the sheet reads the way the maneuver feels.
#[derive(Resource, Debug, Clone, Copy)]
pub struct LessonChase {
    /// Where the eye stands relative to the hull, in world axes.
    pub offset: Meters3,
    /// What it looks at, relative to the hull, in world axes.
    ///
    /// Zero for the lessons whose subject IS the ship. A lesson about the ship
    /// against something far bigger than it - a hull on a ring around a
    /// planetoid - aims PAST the hull instead, so the body takes the middle of
    /// the cell and the ship falls out to a corner on the end of its spoke.
    pub aim: Meters3,
}

impl LessonChase {
    /// An eye `offset` from the hull, looking at the hull.
    pub fn new(offset: Meters3) -> Self {
        Self {
            offset,
            aim: Meters3::ZERO,
        }
    }

    /// Aim `aim` from the hull rather than at it.
    pub fn looking(mut self, aim: Meters3) -> Self {
        self.aim = aim;
        self
    }
}

/// Ride beside the hull: inert until a step inserts a [`LessonChase`].
///
/// The hull it follows is the player's, which is the subject of every lesson
/// shot this way. A frame with no player ship yet poses nothing and says so
/// once per frame is too noisy to warn about, so it simply waits.
///
/// ## Why it reads the local `Transform`
///
/// `GlobalTransform` is written by `TransformSystems::Propagate`, which the
/// whole camera authority chain runs BEFORE, so reading it here would sample
/// where the hull was at the end of the previous frame. A spaceship root has
/// no parent, so its `Transform` IS its world pose, and it is the value the
/// physics step of THIS frame has already written.
pub fn chase_lesson_camera(world: &mut World) {
    let Some(chase) = world.get_resource::<LessonChase>().copied() else {
        return;
    };
    let mut hulls = world
        .query_filtered::<&Transform, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>();
    let Some(hull) = hulls.iter(world).next() else {
        return;
    };
    let subject = Meters3::from_engine(hull.translation);
    pose_camera(
        world,
        Meters3(subject.0 + chase.offset.0),
        Meters3(subject.0 + chase.aim.0),
    );
}

/// Register [`chase_lesson_camera`] where a camera that follows a moving ship
/// has to run, which is NOT `Update`.
///
/// The hull is moved by the fixed-step physics, and a rendered frame carries
/// however many fixed steps its own length paid for - six of them, then seven,
/// then six. A camera solved in `Update` is therefore always one rendered
/// frame behind the hull it is bracketed to, by a distance that CHANGES with
/// the step count: the ship sits off its mark in the cell, and the amount it
/// is off by moves from frame to frame. That is the drift and snap a chase
/// loop shows.
///
/// `PostUpdate` in [`CameraAuthoritySystems::Solve`] is where the game's own
/// chase rig solves, for this reason and with this comment on it
/// (`nova_ship/src/camera/chase.rs`): after the step that moved the hull, and
/// before the override that writes the camera. Solved there the offset is
/// exact every frame, so the rig needs no smoothing - a lesson chase is meant
/// to be RIGID, and easing toward the hull would build the lag back in
/// deliberately.
pub fn lesson_chase_plugin(app: &mut App) {
    app.add_systems(
        PostUpdate,
        chase_lesson_camera.in_set(CameraAuthoritySystems::Solve),
    );
}
