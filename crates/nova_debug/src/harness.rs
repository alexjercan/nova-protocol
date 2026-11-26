//! Nova adapter layer over the [`mod@nova_autopilot`] driver.
//!
//! The driver itself (the scripted autopilot) lives
//! in `nova_autopilot`, which depends on `bevy` alone and knows nothing about
//! Nova. Everything Nova-shaped they need is a caller hook, and this module is
//! what fills those hooks: the [`GameStates`] presets, the [`ScenarioLoaded`]
//! smoke assertion, camera posing, body freezing and overlay hiding. The
//! example fleet talks to this module, not to the crate.
//!
//! ## One capture idiom
//!
//! A capturing example is an ordinary autopilot script whose steps call
//! [`shoot`] from an `on_enter` hook - act, frame, shoot, in step order. The
//! same file is also the smoke path: [`shoot`] captures only when
//! [`capturing`] says the run is armed, so an unarmed run walks the identical
//! steps and writes nothing. [`force_capture_resolution`], [`hide_dev_overlays`],
//! [`hide_hud`] and [`freeze_bodies`] are the scene dressing every capturing
//! example needs; none of them is a driver.
//!
//! Every preset here is inert unless `NOVA_AUTOPILOT` is set, and every shot
//! is inert unless `NOVA_CAPTURE` is, so an example wires them permanently and
//! pays nothing in a normal run.
//!
//! ## What a step deadline counts
//!
//! A step's `deadline` is `Time<Real>` seconds and an `elapsed()` predicate is
//! simulated ones, so the two are different clocks - and on a capturing walk
//! `Time<Real>` is not wall clock either:
//!
//! - ARMED (`NOVA_CAPTURE`), with [`LoopCapturePlugin`]: the plugin pins
//!   `TimeUpdateStrategy::ManualDuration` at the profile's frame step, from
//!   plugin build on and not just while a loop is open, and that strategy
//!   drives `Time<Real>` as well as the simulation. One app update is then
//!   exactly one frame step on BOTH clocks, however long the frame took to
//!   draw. So a deadline here counts frames, no frame reaches
//!   `Time<Virtual>`'s max-delta clamp, and the wall cost of a slow renderer
//!   does not spend the budget.
//! - UNARMED: the capture plugin returns before it arms anything, so nothing
//!   is recorded and no frame pays for a recording; [`shoot`] writes nothing
//!   and `shot_written` holds immediately, so a shot beat is one polled frame.
//!   `Time<Real>` is ordinary wall clock, and the simulation runs under
//!   `Time<Virtual>`'s clamp.
//!
//! A bound argued from "a captured frame is expensive" is therefore still a
//! safe backstop on both paths, but not for the reason it gives: on the armed
//! path the deadline is a frame count, and on the unarmed one there is no
//! capture to pay for.
//!
//! ## Why the autopilot does not force `Playing`
//!
//! Nova's `Loading -> Playing` transition is *asset-gated*: the loader flips it
//! in `OnEnter(GameAssetsStates::Loaded)`, not on any input. If the autopilot
//! force-set `Playing` on its own timeline it would either fire before the
//! `GameAssets` resource exists (panicking scene setup that reads it) or re-enter
//! `Playing` after the loader already did (double-running `OnEnter(Playing)`
//! setup). So [`nova_autopilot`](nova_autopilot()) holds `Loading` on a single
//! generous step instead of forcing anything: the loader reaches `Playing` on its
//! own within that window, the run exercises gameplay (and any
//! [`input`](AutopilotPlugin::input) closure) there, and the autopilot reports
//! done when the step ends. The `nova harness: reached Playing` line (emitted by
//! [`DebugPlugin`](crate::DebugPlugin) under the autopilot) confirms the loader
//! got there before the exit, so a run that silently never leaves `Loading`
//! fails probe's `reached_playing` check instead of passing.
//!
//! ## Usage
//!
//! Add the preset under the `debug` feature (the harness lives there); it is a
//! no-op unless `NOVA_AUTOPILOT` is set, so leaving it in costs nothing:
//!
//! ```no_run
//! # use bevy::prelude::*;
//! # use nova_debug::harness::nova_autopilot;
//! # fn add(app: &mut App) {
//! // No input needed -- just drive to Playing and exit without panic:
//! app.add_plugins(nova_autopilot());
//!
//! // Poke fire/thrust while in Playing (gate input to the gameplay state so it
//! // does not run during Loading):
//! app.add_plugins(nova_autopilot().input(|world, _elapsed, _frame| {
//!     use nova_gameplay::GameStates;
//!     if *world.resource::<State<GameStates>>().get() != GameStates::Playing {
//!         return;
//!     }
//!     world.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Space);
//! }));
//! # }
//! ```
//!
//! Run it headless:
//!
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_scenario_grammar --features debug
//! # look for: `nova harness: reached Playing`
//! #           `autopilot: cycle complete, no panic`
//! ```

// Re-export the underlying drivers so examples can name/extend them (e.g. build
// a bespoke timeline) without reaching into nova_autopilot themselves.
use std::sync::Arc;

use avian3d::prelude::RigidBody;
use bevy::{prelude::*, window::PrimaryWindow};
use nova_autopilot::predicate::{any_entity, frames, resource_where, shot_written};
pub use nova_autopilot::{
    autopilot::{AutopilotLoop, AutopilotPlugin},
    capture::{
        capture_size_override, capture_window, capturing, CaptureLog, CAPTURE_DIR_ENV, CAPTURE_ENV,
        CAPTURE_RESOLUTION, CAPTURE_SIZE_ENV, CAPTURE_UI_SCALE_ENV,
    },
    // The self-ending examples (menu_scenarios) report the autopilot collector
    // done early rather than idling out the runway. They must reach the SAME
    // protocol instance the drivers register with, so it is re-exported here
    // alongside them.
    completion::{self, HarnessCompletion, AUTOPILOT},
    // The loop idiom rides the same route as the shot one: loop_start /
    // loop_end are the step calls, LoopCapturePlugin is the recorder an
    // example adds next to its autopilot, and the knobs are what the capture
    // script sizes its budget against. A sprite sheet is the same recorder
    // with a grid for a length: sheet_start opens it and there is no end call.
    loops::{
        loop_end, loop_start, sheet_start, LoopCapturePlugin, LoopProfile, SheetGrid, LOOP_CRF,
        LOOP_FPS, LOOP_FRAME_CAP,
    },
    // `not` reaches the examples HERE rather than through the prelude: the
    // name collides with `bevy::prelude::not`, which every example globs, so
    // it must stay a qualified call. The examples' package does not depend on
    // `nova_autopilot` directly (only on `nova_debug` and `nova_probe`), which
    // is why re-exporting it is the route rather than a third path dependency.
    predicate::{not, Predicate},
};
use nova_editor::prelude::{EditorPlacement, EditorProbe, EditorTool};
use nova_events::prelude::{EntityId, Meters3};
use nova_gameplay::{
    prelude::{PlayerSpaceshipMarker, PointRotationOutput, SectionMarker, SpaceshipRootMarker},
    GameStates,
};
use nova_hud::prelude::{HudTier, HudVisibility};
use nova_input::prelude::{dispatch, InputPhase};
use nova_interface::{nova_command::prelude::CommandTerminal, prelude::nova_os_openness};
use nova_menu::prelude::SeedStart;
use nova_scenario::prelude::{
    NovaEventWorld, ScenarioCameraMarker, ScenarioId, ScenarioLoadGate, ScenarioLoaded,
    ScriptedCameraPose, VariableLiteral,
};
use nova_ship::prelude::{
    chase_rotation_through, live_structure_anchor, ChaseCamera, ChaseCameraInput,
    SpaceshipCameraController, SpaceshipCameraInputMarker, WASDCameraController,
};
use nova_ui::widget::TextFieldValue;

/// Seconds the [`nova_autopilot()`] preset holds `Loading` before exiting. Must
/// comfortably outlast asset loading (the loader drives `Loading -> Playing` on
/// its own) so the run spends real time in `Playing` before the clean exit.
pub const NOVA_AUTOPILOT_SECS: f32 = 6.0;

/// Frames a beat settles before its shot: long enough for the scene to come to
/// rest, the UI to lay out and the render to reach the frame the shot wants.
///
/// ONE value for every capture example and BOTH paths. The per-example splits
/// this replaced (90/6, 40/6, 30/2, 20/2) were not disagreements about
/// stillness - they were each absorbing the PNG write latency on top of it,
/// with a `capturing` branch to keep the smoke walk short. [`shoot`] acks now
/// ([`shot_written`](nova_autopilot::predicate::shot_written)), so what is left
/// is the stillness figure alone, and it is the same on both paths.
pub const SETTLE_FRAMES: u32 = 30;

/// In-step seconds a shot gets to land before the run ABORTS naming the step.
///
/// The ack turns a lost capture into a step that never advances, and a step
/// with no deadline hangs the whole run silently. Generous against a
/// software-rendered GPU reading back a 1920x1080 frame, far under the
/// completion deadline, and never reached by a capture that works.
pub const SHOT_DEADLINE_SECS: f32 = 20.0;

/// In-step seconds a beat gets to reach a WORLD condition before the run
/// aborts naming it: an asset load finishing, a state transition landing, a
/// scene coming up.
///
/// One value for the whole fleet: how long a scene takes to come up is not a
/// per-example judgement, so a range that wants its own number wants a reason
/// written beside it.
///
/// It is a BACKSTOP, not a settle: a beat that waits on a condition reaches
/// this only when the condition never came, and then the abort names the beat.
pub const STEP_DEADLINE_SECS: f32 = 30.0;

/// In-step seconds a GESTURE beat gets: a widget laying out, the picking
/// pointer registering a press or a release, the pointer arriving where it was
/// sent.
///
/// Shorter than [`STEP_DEADLINE_SECS`] because a gesture that landed is
/// answered within a few frames; one that takes twenty seconds missed.
pub const BEAT_DEADLINE_SECS: f32 = 20.0;

/// The name of the single step [`nova_autopilot()`] builds, so a caller can
/// [`loop_from`](AutopilotPlugin::loop_from) it without repeating the string.
pub const NOVA_AUTOPILOT_STEP: &str = "nova: play the loading-gated window";

/// The line a harnessed run logs once its app has reached gameplay state, and
/// the line probe's `reached_playing` check greps a run log for.
///
/// [`DebugPlugin`](crate::DebugPlugin) emits it for every app that carries the
/// nova debug layer; an app that does NOT carry it (the `widget_zoo` showcase
/// runs a bare `App` on the widget library alone) emits it itself on entering
/// its own `Playing`, and means by it "the library is up", not "gameplay".
/// Several callers across two crates are exactly why the string is a const: a
/// literal duplicated that widely drifts.
pub const REACHED_PLAYING: &str = "nova harness: reached Playing";

/// Env-gated autopilot preset for nova examples.
///
/// One step, holding `Loading` for [`NOVA_AUTOPILOT_SECS`] (the asset loader
/// reaches `Playing` within that window on its own -- see the module docs on
/// why this does not force the transition), after which the driver reports done
/// to the completion protocol. Chain [`input`](AutopilotPlugin::input) to poke
/// fire/thrust while in `Playing`. Inert unless `NOVA_AUTOPILOT` is set.
///
/// It is a WALL-CLOCK preset, which the step model makes the exception rather
/// than the rule: an example with something observable to wait on should build
/// its own beats on [`player_ship_present`] / [`scenario_variable_is`] instead.
pub fn nova_autopilot() -> AutopilotPlugin<GameStates> {
    AutopilotPlugin::new()
        .step(NOVA_AUTOPILOT_STEP)
        .enter(GameStates::Loading)
        .until(nova_autopilot::predicate::elapsed(NOVA_AUTOPILOT_SECS))
        .add()
}

/// Advance once the scenario's own [`NovaEventWorld`] holds `key` as the number
/// `value`.
///
/// The scenario's variables are what its event handlers actually wrote, so a
/// script that waits on one waits on the GAME agreeing the beat happened -
/// "the target is down" rather than "three seconds have passed". They are
/// latches (`0 -> 1`), which is why an exact comparison is the right one here.
///
/// False while the variable is absent or holds another type, so it doubles as
/// "wait for the scenario to seed its state" - the gate a reloading scene
/// needs, since the variables outlive the load that is replacing them.
pub fn scenario_variable_is(key: impl Into<String>, value: f64) -> Arc<Predicate> {
    let key = key.into();
    resource_where::<NovaEventWorld>(
        move |events| matches!(events.get_variable(&key), Some(VariableLiteral::Number(live)) if *live == value),
    )
}

/// Advance once no live section carries the scenario id `id`.
///
/// The end of the real disable -> destroy -> despawn pipeline: a script that
/// kills a section waits for THIS rather than for however long the pipeline
/// usually takes. Matches on [`SectionMarker`], so an editor preview of the
/// same id does not hold the step open.
pub fn section_gone(id: impl Into<String>) -> Arc<Predicate> {
    let id = id.into();
    Arc::new(move |world: &World| {
        world
            .try_query_filtered::<&EntityId, With<SectionMarker>>()
            .is_none_or(|mut query| query.iter(world).all(|live| live.0 != id))
    })
}

/// Advance once the script has reported the autopilot collector done itself.
///
/// The advance condition of a SELF-ENDING step: an example whose closure walks
/// its own beat list and calls
/// [`HarnessCompletion::done`](HarnessCompletion::done) on its last one wants a
/// step that ends exactly there and nowhere else. Pair it with a
/// [`deadline`](nova_autopilot::autopilot::StepBuilder::deadline) sized as the
/// old runway, so a walk that never finishes error-exits naming the step
/// instead of idling out and passing.
///
/// Not in `nova_autopilot`'s own vocabulary on purpose: it reads a collector's
/// state to decide a step. That is the right shape only where the beat list is
/// not known when the script is BUILT - `system_scenario_picker` walks however
/// many scenario rows the catalog holds - and the wrong shape everywhere else.
/// A script with a fixed beat list ends each step on a world predicate and lets
/// the driver report done.
pub fn script_reports_done() -> Arc<Predicate> {
    resource_where::<HarnessCompletion>(|completion| !completion.is_pending(AUTOPILOT))
}

/// Advance once the player's ship root exists.
///
/// The scenario-is-live gate for a script that drives the player: the ship is
/// spawned by an `OnStart` handler after the asset load, so this is the honest
/// end of "loading", where a wall-clock runway is only a guess at it.
pub fn player_ship_present() -> Arc<Predicate> {
    any_entity::<(With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
}

/// Advance once the editor is holding `tool`.
///
/// Which tool is armed is a decision the editor makes - a rail chip sets it,
/// the gallery sets it, Escape clears it - and [`EditorProbe`] is where it
/// became readable. A beat that clicks Delete waits for THIS, so a rail that
/// stopped answering fails at the click rather than at whatever the next
/// gesture happened to build.
pub fn editor_tool_is(tool: EditorTool) -> Arc<Predicate> {
    resource_where::<EditorProbe>(move |editor| editor.tool == tool)
}

/// Advance once the editor is holding a PART - whichever one.
///
/// "A part is armed" is the one thing the gallery beats used to prove only by
/// clicking the ship afterwards and seeing what appeared.
pub fn editor_part_armed() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| matches!(editor.tool, EditorTool::Place(_)))
}

/// Advance once nothing is being placed: no part armed, or nothing under the
/// pointer. The wait that puts the ghost AWAY before a figure is taken.
pub fn editor_placement_clear() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| editor.placement == EditorPlacement::None)
}

/// Advance once the editor has SOLVED a legal placement under the pointer.
///
/// The gate every placing click owes itself: the ghost on screen is the thing
/// a press commits, so a press before the solve has landed commits nothing.
/// Frame counts were guessing at this, and guessing wrong on a software
/// renderer.
pub fn editor_placement_solved() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| {
        matches!(editor.placement, EditorPlacement::Solved { .. })
    })
}

/// Advance once the editor has REFUSED the placement under the pointer.
///
/// The refusal beats' gate. Paired with [`editor_placement_solved`] through
/// [`or`](nova_autopilot::predicate::or) it is "the solver has an ANSWER",
/// which is what an assertion about the answer has to wait for.
pub fn editor_placement_refused() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| {
        matches!(editor.placement, EditorPlacement::Refused { .. })
    })
}

/// Advance once the parts gallery overlay is up.
pub fn editor_gallery_open() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| editor.gallery_open)
}

/// Advance once the parts gallery overlay is down - what taking a part from it
/// is supposed to do, and the gate the click that follows needs, because the
/// overlay covers the ship that click aims at.
pub fn editor_gallery_closed() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| !editor.gallery_open)
}

/// Advance once the gallery's filter field holds the caret. Typing reaches the
/// filter only while it does, so a beat that types waits for this first.
pub fn editor_filter_focused() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| editor.filter_focused)
}

/// Advance once the transform handles are up on the node called `id`.
///
/// The handles are hidden wherever the pointer belongs to something else, so a
/// beat that means to drag an axis waits for this rather than for the
/// selection alone.
pub fn editor_gizmo_on(id: impl Into<String>) -> Arc<Predicate> {
    let id = id.into();
    resource_where::<EditorProbe>(move |editor| editor.gizmo_node.as_deref() == Some(id.as_str()))
}

/// Advance once an inspector field holds the caret. Typing reaches the
/// document only while one does, so a beat that types waits for this first.
pub fn editor_field_focused() -> Arc<Predicate> {
    resource_where::<EditorProbe>(|editor| editor.inspector_focused)
}

/// Advance once the inspector's row `label` reads `value`.
///
/// Read off the DOCUMENT rather than off the panel's text, so this is the
/// honest end of "type a number into a field": the config took it, not just
/// the widget. The value is the row's canonical form - `3`, not `3.000`.
pub fn editor_inspector_reads(
    label: impl Into<String>,
    value: impl Into<String>,
) -> Arc<Predicate> {
    let label = label.into();
    let value = value.into();
    resource_where::<EditorProbe>(move |editor| {
        editor
            .inspector
            .iter()
            .any(|(row, reading)| *row == label && *reading == value)
    })
}

/// Advance once the gallery's selection resolves to `prototype` through the
/// active filter - the honest end of "type enough of the id to leave one tile",
/// where a frame count only guessed at how long the grid takes to narrow.
pub fn editor_gallery_selected(prototype: impl Into<String>) -> Arc<Predicate> {
    let prototype = prototype.into();
    resource_where::<EditorProbe>(move |editor| editor.selected.as_deref() == Some(&*prototype))
}

/// Advance once the ship computer's raster has finished blooming open.
///
/// Not a dwell: the raster blooms on over real time and the tube shows a
/// squeezed window onto the image until it settles, so a beat that reads the
/// screen - or a shot that photographs it - waits for this rather than for a
/// frame count that only guessed at the slide.
pub fn nova_os_raster_open() -> Arc<Predicate> {
    Arc::new(|world: &World| nova_os_openness(world).is_some_and(|open| open >= 1.0 - f32::EPSILON))
}

/// Advance once the terminal's command line holds exactly `text`.
///
/// The shell's own record of what it took. Typing writes every character in
/// ONE frame, so a frame count after it was never a typing rate - it was a
/// guess at how long the shell takes to answer.
pub fn nova_os_command_line_reads(text: &'static str) -> Arc<Predicate> {
    resource_where::<CommandTerminal>(move |terminal| terminal.prompt() == text)
}

/// The PNG a [`nova_screenshot`] beat writes. Relative, so it stages under
/// `NOVA_CAPTURE_DIR` like every other shot.
pub const NOVA_SCREENSHOT_PATH: &str = "screenshot.png";

/// Append the ONE capture beat to `script`: drop the dev overlays, settle
/// [`SETTLE_FRAMES`] frames, shoot [`NOVA_SCREENSHOT_PATH`], and hold until the
/// PNG is on disk.
///
/// The picture idiom for a range that already drives itself. A range takes its
/// own script, wraps it here, and adds ONE plugin:
///
/// ```no_run
/// # use bevy::prelude::*;
/// # use nova_debug::harness::{nova_autopilot, nova_screenshot};
/// # fn add(app: &mut App) {
/// app.add_plugins(nova_screenshot(nova_autopilot()));
/// # }
/// ```
///
/// It EXTENDS the run's one driver rather than adding a second: two
/// [`AutopilotPlugin`]s in an app is a duplicate-plugin panic, and two drivers
/// writing `NextState` was what the old stand-down rule existed to referee.
/// The shot itself is armed by `NOVA_CAPTURE` like every other shot in the
/// fleet - [`shoot`] is a logged no-op otherwise and [`shot_written`] already
/// holds, so an unarmed run walks the identical beats and writes nothing.
pub fn nova_screenshot(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
    script
        .step("nova: settle for the screenshot")
        .on_enter(hide_dev_overlays)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("nova: shoot the screenshot")
        .on_enter(|world: &mut World| shoot(world, NOVA_SCREENSHOT_PATH))
        .until(shot_written(NOVA_SCREENSHOT_PATH))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

/// Smoke-test assertion preset: fail a headless run if scenario init is broken.
///
/// A scenario-loading example passes `autopilot: cycle complete, no panic` even
/// if the scenario silently came up empty. This preset closes that gap: it
/// observes the [`ScenarioLoaded`] init-status payload and panics (which fails
/// the `NOVA_AUTOPILOT` run with a non-zero exit) when init is trivial -- the
/// wrong scenario id, zero event handlers, or zero objects -- and, via a `fired`
/// flag checked on entering `Playing`, when the event never fires at all.
///
/// Add it under the `debug` feature next to [`nova_autopilot()`], passing the id
/// the example expects to load:
///
/// ```no_run
/// # use bevy::prelude::*;
/// # use nova_debug::harness::assert_scenario_loaded;
/// # fn add(app: &mut App) {
/// app.add_plugins(assert_scenario_loaded("asteroid_field"));
/// # }
/// ```
///
/// The assertion is an invariant every scenario-loading example already holds,
/// so it is harmless (a single observer) in a normal `cargo run` too. It expects
/// exactly one scenario to load, which fits the examples that load once and do
/// not switch scenarios within the autopilot window.
pub fn assert_scenario_loaded(expected_id: impl Into<ScenarioId>) -> ScenarioLoadedAssertPlugin {
    ScenarioLoadedAssertPlugin {
        expected_id: expected_id.into(),
    }
}

/// Plugin returned by [`assert_scenario_loaded`]. Construct it through that
/// preset rather than directly.
pub struct ScenarioLoadedAssertPlugin {
    expected_id: ScenarioId,
}

impl Plugin for ScenarioLoadedAssertPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ScenarioLoadAssertion {
            expected_id: self.expected_id.clone(),
            fired: false,
        });
        app.add_observer(assert_scenario_loaded_payload);
        app.add_systems(OnEnter(GameStates::Playing), assert_scenario_loaded_fired);
    }
}

/// Backs [`ScenarioLoadedAssertPlugin`]: the id the smoke run expects to load and
/// whether [`ScenarioLoaded`] has fired for it yet.
#[derive(Resource)]
struct ScenarioLoadAssertion {
    expected_id: ScenarioId,
    fired: bool,
}

/// Assert the [`ScenarioLoaded`] payload is non-trivial, right where the data is
/// known good. A panic here fails the smoke run, so a regression that loads the
/// wrong scenario or spawns nothing is caught instead of passing on
/// `autopilot: cycle complete` alone.
fn assert_scenario_loaded_payload(
    loaded: On<ScenarioLoaded>,
    mut assertion: ResMut<ScenarioLoadAssertion>,
) {
    info!(
        "smoke: ScenarioLoaded id={:?} handlers={} objects={}",
        loaded.scenario_id, loaded.handler_count, loaded.object_count
    );

    // The smoke contract covers the FIRST load only - the app must boot
    // into the expected scenario with real content. LATER loads are
    // legitimate gameplay (completing an objective advances to the next
    // scenario, which may be an object-less epilogue) - an assertion that
    // stays armed panics the whole app on the player's first success
    // (playtest 2026-07-13: finishing asteroid_field crashed on the
    // asteroid_next transition).
    if assertion.fired {
        return;
    }

    assert_eq!(
        loaded.scenario_id, assertion.expected_id,
        "smoke: ScenarioLoaded reported scenario id {:?}, expected {:?}",
        loaded.scenario_id, assertion.expected_id
    );
    assert!(
        loaded.handler_count > 0,
        "smoke: ScenarioLoaded for {:?} reported zero event handlers -- scenario init registered no handlers",
        loaded.scenario_id
    );
    assert!(
        loaded.object_count > 0,
        "smoke: ScenarioLoaded for {:?} reported zero objects -- scenario init spawned nothing",
        loaded.scenario_id
    );

    assertion.fired = true;
}

/// By the time gameplay starts, the scenario must have loaded. If [`ScenarioLoaded`]
/// never fired, the payload assertion never ran, so guard the silent-empty case
/// here: reaching `Playing` with no load is itself a failure.
fn assert_scenario_loaded_fired(assertion: Res<ScenarioLoadAssertion>) {
    assert!(
        assertion.fired,
        "smoke: reached Playing but ScenarioLoaded for {:?} never fired -- scenario init silently failed",
        assertion.expected_id
    );
}

/// Capture the primary window to `path`, but only when this run is on the
/// capture path ([`capturing`]).
///
/// THE capture idiom: a script's shot step is `on_enter(|world| shoot(world,
/// "wiki-gravity.png"))`, so the same file drives both the capture run and the
/// smoke run - unarmed, this is a logged no-op and the walk carries on.
///
/// Asynchronous, like the [`capture_window`] it wraps, but it ACKS: the shot
/// step holds on `until(shot_written(path))` rather than on a guessed number of
/// frames, and that predicate is already satisfied on the smoke path.
pub fn shoot(world: &mut World, path: &str) {
    if !capturing() {
        return;
    }
    capture_window(world, path);
    info!("nova capture: {path}");
}

/// Press whatever the player action called `name` is bound to.
///
/// The Nova-typed half of [`nova_autopilot::input::press_key`]: a beat says
/// `press_action("radar_hold")`
/// and the bindings registry decides which key that is. A script written this
/// way survives a rebind, and - more to the point - stops being a SECOND copy
/// of the binding table that can silently disagree with the rig it drives.
///
/// The press is not released, like the generic helpers: a hold is one
/// [`press_action`] beat and one [`release_action`] beat. A range that instead
/// re-presses every frame calls [`drive_action`] directly.
pub fn press_action(name: impl Into<String>) -> impl Fn(&mut World) + Send + Sync + 'static {
    let name = name.into();
    move |world: &mut World| drive_action(world, &name, InputPhase::Press)
}

/// Release whatever the player action called `name` is bound to.
pub fn release_action(name: impl Into<String>) -> impl Fn(&mut World) + Send + Sync + 'static {
    let name = name.into();
    move |world: &mut World| drive_action(world, &name, InputPhase::Release)
}

/// The body of [`press_action`] and [`release_action`], for a caller that has
/// the world already - a per-frame hold, which must not build a closure and
/// allocate its name every frame inside a range that measures frame cost.
///
/// Writes the button state and nothing else, which is exactly what the raw
/// `ButtonInput` presses these calls replaced wrote. The pointer helpers'
/// extra `WindowEvent` is deliberately NOT sent: no registry action is a UI
/// click, every one of them is read through `bevy_enhanced_input`, and feeding
/// `bevy_picking` a synthetic press each frame would add event churn to the
/// stress ranges for nothing.
///
/// A pad-only name presses a synthesized pad - `dispatch` connects one. An
/// unknown name, or an axis-only one with no button anywhere, is an error in
/// the log and no press: the beat then stalls on its own predicate and the
/// deadline watcher names it, a better report than a panic inside a step
/// closure.
pub fn drive_action(world: &mut World, name: &str, phase: InputPhase) {
    if let Err(error) = dispatch::apply(world, name, phase) {
        error!("nova harness: {error}");
    }
}

/// Advance once the scenario is live - its camera has spawned.
///
/// The scene-is-dressed gate for a capturing script: the scenario camera is
/// spawned by the loader after the asset load, and a framing step that poses
/// before it exists poses nothing (see [`pose_camera`]).
pub fn scenario_camera_present() -> Arc<Predicate> {
    any_entity::<With<ScenarioCameraMarker>>()
}

/// Advance once the scenario the run loaded is BUILT and the world is running
/// again.
///
/// Not [`scenario_camera_present`], and a load beat that commands the scene
/// wants BOTH: the camera is spawned partway through the build, while the
/// loader still holds the simulation (`ScenarioLoadGate::Loading`) for the
/// spawns and the art that have not landed. Real time keeps running through
/// that hold - it is what animates the loading panel - so a following beat held
/// on a FRAME COUNT passes inside it, and a walk that lays a gun, puts a
/// trigger down or reads a section writes to entities that do not exist yet.
/// The failure is host-dependent, which is the worst kind: a slow renderer
/// spends the same frame budget waiting and never sees it.
///
/// A build that FAILED never releases the hold, so this never holds either and
/// the beat stalls into its own deadline rather than walking a half-built
/// scene.
///
/// The gate alone is not enough: it reads `Idle` before the load has started as
/// readily as after it finished, so pair it with a presence predicate that says
/// the scenario's own actions have run.
pub fn scenario_is_built() -> Arc<Predicate> {
    resource_where::<ScenarioLoadGate>(|gate| !gate.is_held())
}

/// Advance once New Game's world step drew the seed its field holds and
/// found the seed's start: the frame its Next button goes live.
///
/// The seed's chart is drawn on a worker and Next stands greyed until it
/// lands, so a walk that clicks Next a fixed number of frames after the
/// modal opens or a seed is typed races the draw. Hold this beat before the
/// click instead.
pub fn world_seed_drawn() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query::<(&TextFieldValue, &SeedStart)>()
            .is_some_and(|mut fields| {
                fields.iter(world).any(|(typed, drawn)| {
                    typed.0.trim().parse::<u32>().ok() == Some(drawn.seed) && drawn.start.is_some()
                })
            })
    })
}

/// Force the primary window to the capture size and pin it there, so every
/// shot in the fleet lands at the same known framing the web figures use.
/// A `Startup` system; non-resizable so a tiling WM cannot reflow it mid-run.
///
/// The size is [`CAPTURE_SIZE_ENV`] when set. Else it is
/// [`LoopProfile::window_resolution`] when a [`LoopCapturePlugin`] published a
/// profile - armed or not, it inserts one during plugin build, so it is
/// already there when this runs and no `Startup` ordering decides the answer.
/// An example with no loop recorder at all keeps [`CAPTURE_RESOLUTION`], the
/// fleet's 16:9.
///
/// [`CAPTURE_UI_SCALE_ENV`] sets bevy's [`UiScale`] here too. The harness
/// settings store is inert and registers no scale system, so nothing writes
/// the scale after this, and this is the one way a scripted run lays the
/// interface out at a scale other than 100%. The Settings row still reads
/// 100% in such a run.
pub fn force_capture_resolution(
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    profile: Option<Res<LoopProfile>>,
    scale: Option<ResMut<UiScale>>,
) {
    let (width, height) = capture_size_override()
        .unwrap_or_else(|| profile.map_or(CAPTURE_RESOLUTION, |profile| profile.window_resolution));
    if let Ok(mut window) = windows.single_mut() {
        window.resolution.set(width as f32, height as f32);
        window.resizable = false;
    }
    if let (Some(mut scale), Some(factor)) = (scale, capture_ui_scale()) {
        scale.0 = factor;
    }
}

/// The [`UiScale`] factor [`CAPTURE_UI_SCALE_ENV`] asks for, or `None` when
/// it is unset.
///
/// # Panics
///
/// On a value that is not one of the Settings steps: a typo that fell back to
/// 100% would label a shot with a scale it does not have, and a scale the
/// Settings cannot reach is not a state a player sees. Also outside a harness
/// run, where the settings store is live and owns the scale.
fn capture_ui_scale() -> Option<f32> {
    let value = std::env::var(CAPTURE_UI_SCALE_ENV).ok()?;
    assert!(
        nova_gameplay::settings::harness_env_active(),
        "{CAPTURE_UI_SCALE_ENV} needs NOVA_AUTOPILOT or NOVA_CAPTURE: without one the settings \
         store is live and owns the scale"
    );
    Some(match value.as_str() {
        "75" => 0.75,
        "100" => 1.0,
        "125" => 1.25,
        "150" => 1.5,
        _ => panic!("{CAPTURE_UI_SCALE_ENV}={value:?} is not one of 75, 100, 125, 150"),
    })
}

/// Freeze the scene so every shot is a deterministic still: make every dynamic
/// body static. Scenario props are dynamic rigidbodies, so a spawn impulse or an
/// idle thruster would drift them between shots (in zero-g nothing damps the
/// motion) and a later framing would catch empty space. Pinning them static
/// holds every position for the whole run while leaving visuals intact - the
/// photo-mode "freeze the scene" behaviour. Idempotent (only rewrites dynamic
/// bodies), so it costs nothing once the scene has settled.
///
/// An `Update` system a capturing example adds behind its own [`capturing`]
/// check, so a normal run keeps its physics.
pub fn freeze_bodies(mut commands: Commands, bodies: Query<(Entity, &RigidBody)>) {
    for (entity, body) in &bodies {
        // RigidBody is an immutable component, so swap it via a command
        // insert.
        if matches!(body, RigidBody::Dynamic) {
            commands.entity(entity).insert(RigidBody::Static);
        }
    }
}

/// Disable the dev overlays so a captured frame is clean game render: every
/// flag of [`DebugOverlays`](crate::hud::overlays::DebugOverlays) (physics,
/// wireframe, gravity, sections, the ammo number) except the F3 diagnostics
/// layer, and close the Nova Debug window. This leaves the HUD alone, so a capture
/// example that wants the HUD in shot (the 3-tier HUD showcase) can keep it -
/// add [`hide_dev_overlays`] at `Startup` and manage [`HudVisibility`] per
/// beat.
///
/// Exclusive rather than a parameterised system so ONE function satisfies both
/// the `Startup` registration the screenshot examples use and the drivers'
/// `Fn(&mut World)` `hide_overlay` hook.
pub fn hide_dev_overlays(world: &mut World) {
    if let Some(mut overlays) = world.get_resource_mut::<crate::hud::overlays::DebugOverlays>() {
        // The F3 layer stays: a hand-played example turns it on as its own
        // subject, and its autopilot captures show the panel.
        let diagnostics = overlays.diagnostics;
        overlays.set_if_neq(crate::hud::overlays::DebugOverlays {
            diagnostics,
            ..default()
        });
    }
    crate::hud::close_debug_hud(world);
}

/// Drop the HUD to [`HudVisibility::Cinematic`] so the fps/version bar is out
/// of shot. Kept OUT of [`hide_dev_overlays`] so a HUD-showcase capture can
/// hide the dev chrome and keep the HUD up; a scene shot calls both.
///
/// Called right before a shot rather than once at `Startup` in the examples
/// that enter the editor or a new scenario, which re-raise the HUD.
pub fn hide_hud(world: &mut World) {
    if let Some(mut hud) = world.get_resource_mut::<HudVisibility>() {
        *hud = HudVisibility::Cinematic;
    }
}

/// Take the fps/version status bar out of shot WITHOUT lowering the HUD.
///
/// [`hide_hud`] clears every tier, which is the wrong tool for a capture whose
/// subject IS the flight instruments: those captures kept the HUD up and shipped
/// the bar with it. The bar is the one widget that must never reach a recording -
/// its version item names the commit a debug build came from, so every re-shoot
/// bakes a different hash into the footage, and its fps item puts the capture
/// rig's cadence on the page.
///
/// Despawned rather than hidden because `apply_hud_visibility` re-asserts
/// visibility from the level every frame; a capture process is throwaway, so
/// taking the widget out of the world is the version that holds.
pub fn hide_status_bar(world: &mut World) {
    let bars: Vec<Entity> = world
        .query::<(Entity, &HudTier)>()
        .iter(world)
        .filter_map(|(entity, tier)| (*tier == HudTier::Status).then_some(entity))
        .collect();
    for bar in bars {
        world.entity_mut(bar).despawn();
    }
}

/// Pose the scenario camera (the [`ScenarioCameraMarker`] entity) at `position`
/// looking at `look_at` by pinning a [`ScriptedCameraPose`] on it (and dropping
/// [`WASDCameraController`] so free-fly input stops). The loader's enforcer
/// applies the pose after the WASD sync every frame, so it holds. The world-level
/// twin of the `SetCamera` scenario action, and the framing half of every
/// capture step. A no-op with a warning when no scenario camera is present yet -
/// gate the script on [`scenario_camera_present`] to make that a stall the
/// harness names rather than an unframed shot.
pub fn pose_camera(world: &mut World, position: Meters3, look_at: Meters3) {
    let camera = {
        let mut query = world.query_filtered::<Entity, With<ScenarioCameraMarker>>();
        query.iter(world).next()
    };
    let Some(camera) = camera else {
        warn!("pose_camera: no scenario camera present yet");
        return;
    };
    if let Ok(mut entity) = world.get_entity_mut(camera) {
        entity.remove::<WASDCameraController>();
        entity.insert(ScriptedCameraPose { position, look_at });
    }
}

/// Turn the player's look rigs so `point` sits under the centre of the screen
/// once the chase camera settles: the aim a player makes to lock it, since the
/// radar picks the body under the screen centre.
///
/// Writes every look rig's output through [`set_look_rotation`]. In the Normal
/// stance the hull follows the rig, so this turns the ship too. The chase
/// camera eases onto it over a few frames, so call it from a step's `each`
/// hook (see [`keep_centred_on`]) rather than once. A no-op with a warning while there
/// is no player camera yet.
pub fn aim_screen_centre_at(world: &mut World, point: Vec3) {
    let rig = {
        let mut query = world
            .query_filtered::<(&ChaseCamera, &ChaseCameraInput), With<SpaceshipCameraController>>();
        query.iter(world).next().map(|(chase, input)| {
            chase_rotation_through(chase, input.anchor_pos, point, input.anchor_rot)
        })
    };
    let Some(rotation) = rig else {
        warn!("aim_screen_centre_at: no player camera present yet");
        return;
    };
    set_look_rotation(world, rotation);
}

/// Write `rotation` to every player look rig, so the pose holds whichever rig
/// the stance makes active. In the Normal stance the hull turns after the
/// rig, so this is also how a script turns the ship.
pub fn set_look_rotation(world: &mut World, rotation: Quat) {
    let mut rigs =
        world.query_filtered::<&mut PointRotationOutput, With<SpaceshipCameraInputMarker>>();
    for mut output in rigs.iter_mut(world) {
        output.0 = rotation;
    }
}

/// Find the scenario body authored as `id`: the rigid body carrying that
/// [`EntityId`], which is the root a lock names. The finder
/// [`keep_centred_on`] takes for a named target.
pub fn scenario_object(id: &'static str) -> impl Fn(&mut World) -> Option<Entity> + Send + Sync {
    move |world: &mut World| {
        let mut query = world.query_filtered::<(Entity, &EntityId), With<RigidBody>>();
        query
            .iter(world)
            .find(|(_, entity_id)| entity_id.0 == id)
            .map(|(entity, _)| entity)
    }
}

/// A step `each` hook that keeps the live structure of the body `find` names
/// under the screen centre, frame by frame, so a radar hold beside it picks
/// that body. `find` returning `None` (the body is not spawned yet, or gone)
/// skips the frame.
pub fn keep_centred_on(
    find: impl Fn(&mut World) -> Option<Entity> + Send + Sync + 'static,
) -> impl Fn(&mut World, f32, u32) + Send + Sync + 'static {
    move |world: &mut World, _, _| {
        let Some(body) = find(world) else {
            return;
        };
        let Some(anchor) = world.get::<Transform>(body).map(|transform| {
            live_structure_anchor(
                transform,
                world.get::<avian3d::prelude::ComputedCenterOfMass>(body),
            )
        }) else {
            return;
        };
        aim_screen_centre_at(world, anchor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The smoke assertion covers the FIRST load only: a later legitimate
    /// scenario transition (completing an objective -> an object-less
    /// epilogue scenario) must NOT panic the app (playtest 2026-07-13:
    /// finishing asteroid_field crashed on the asteroid_next load).
    #[test]
    fn a_second_scenario_load_is_not_the_smoke_contract() {
        let mut world = World::new();
        world.insert_resource(ScenarioLoadAssertion {
            expected_id: "asteroid_field".to_string(),
            fired: false,
        });
        world.add_observer(assert_scenario_loaded_payload);

        // The boot load: matches the contract, arms `fired`.
        world.trigger(ScenarioLoaded {
            scenario_id: "asteroid_field".to_string(),
            handler_count: 5,
            object_count: 12,
        });
        assert!(world.resource::<ScenarioLoadAssertion>().fired);

        // The gameplay transition: different id, ZERO objects - both would
        // have tripped the old always-armed asserts. Must be a no-op.
        world.trigger(ScenarioLoaded {
            scenario_id: "asteroid_next".to_string(),
            handler_count: 1,
            object_count: 0,
        });
    }

    /// `pose_camera` moves the scenario camera onto the scripted pose and
    /// drops WASD control so the free-fly controller cannot overwrite it.
    #[test]
    fn pose_camera_pins_a_pose_and_drops_wasd() {
        let mut world = World::new();
        let camera = world
            .spawn((
                ScenarioCameraMarker,
                WASDCameraController,
                Transform::from_xyz(0.0, 10.0, 20.0),
            ))
            .id();

        pose_camera(&mut world, Meters3::new(30.0, 40.0, 50.0), Meters3::ZERO);

        let pose = world
            .get::<ScriptedCameraPose>(camera)
            .expect("the camera is pinned to a scripted pose");
        assert_eq!(pose.position, Meters3::new(30.0, 40.0, 50.0));
        assert_eq!(pose.look_at, Meters3::ZERO);
        assert!(
            world.get::<WASDCameraController>(camera).is_none(),
            "WASD control is dropped so free-fly input stops"
        );
    }

    /// `pose_camera` with no scenario camera is a warn-and-continue no-op.
    #[test]
    fn pose_camera_without_a_camera_is_harmless() {
        let mut world = World::new();
        let bystander = world.spawn(Transform::default()).id();
        pose_camera(&mut world, Meters3::new(1.0, 1.0, 1.0), Meters3::ZERO);
        assert!(world.get_entity(bystander).is_ok());
    }

    /// The scene-is-dressed gate is exactly "the scenario camera spawned":
    /// false on a world without one, true once the marker exists. A capturing
    /// script holds its first framing step on it, because `pose_camera` before
    /// that point poses nothing.
    #[test]
    fn scenario_camera_present_gates_on_the_marker() {
        let mut world = World::new();
        world.spawn(Transform::default());
        let present = scenario_camera_present();
        assert!(!present(&world));

        world.spawn((ScenarioCameraMarker, Transform::default()));
        assert!(present(&world));
    }

    /// `shoot` on an UNARMED run captures nothing: no `Screenshot` request is
    /// spawned, so the smoke path of a capturing example walks the identical
    /// steps and writes no PNG. (The armed branch spawns a bare `Screenshot`
    /// that only a real render app resolves, so only a capturing run can
    /// observe it.)
    #[test]
    fn shoot_captures_nothing_when_the_run_is_not_armed() {
        // The test binary never sets `NOVA_CAPTURE`, and `capturing()` reads
        // the process env - so this is the unarmed branch by construction.
        assert!(!capturing(), "the test binary must not arm {CAPTURE_ENV}");

        let mut world = World::new();
        shoot(&mut world, "never-written.png");

        let requests = world
            .query::<&bevy::render::view::screenshot::Screenshot>()
            .iter(&world)
            .count();
        assert_eq!(requests, 0, "an unarmed shoot spawns no capture request");
    }
}

/// The `nova_autopilot` script preset and the `nova_screenshot` capture beat,
/// the `shoot` idiom and its scene dressing, and the Nova-typed predicates the
/// beats compose from.
pub mod prelude {
    pub use super::{
        assert_scenario_loaded, editor_filter_focused, editor_gallery_closed, editor_gallery_open,
        editor_gallery_selected, editor_part_armed, editor_placement_clear,
        editor_placement_refused, editor_placement_solved, editor_tool_is,
        force_capture_resolution, freeze_bodies, hide_dev_overlays, hide_hud, hide_status_bar,
        nova_autopilot, nova_screenshot, player_ship_present, pose_camera, scenario_camera_present,
        scenario_variable_is, script_reports_done, section_gone, shoot, LoopCapturePlugin,
        LoopProfile, ScenarioLoadedAssertPlugin, NOVA_AUTOPILOT_SECS, NOVA_AUTOPILOT_STEP,
        NOVA_SCREENSHOT_PATH, REACHED_PLAYING, SETTLE_FRAMES, SHOT_DEADLINE_SECS,
    };
}
