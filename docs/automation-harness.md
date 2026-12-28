# The automation harness

How Nova Protocol drives itself without a human at the keyboard: a scripted
autopilot walks the game through its states, screenshot drivers capture the
result, and a completion protocol decides when the run is over. It is what
makes headless verification, the web figures and the performance reports
repeatable rather than a manual pass.

All of it lives in the `nova_autopilot` crate, which depends on `bevy` alone -
no `nova_*` crate, no `avian3d`. It ships the drivers and the protocol; it does
not ship anything Nova-specific. The adapters that know about Nova (scenario
presets, camera posing, freezing rigid bodies, hiding the dev overlay) stay in
`nova_debug` and reach in through caller-supplied closures. The drivers are
generic over the app's state type, and that generic is what keeps
`GameStates` - and with it the whole game dependency tree - out of the crate.

**Read this page as the crate's contract.** Nova's own examples run these
drivers, reaching them through the `nova_debug` prelude and the
`nova_debug::harness` presets - the Nova-flavored adapter, not a second
implementation - while `nova_probe` names `nova_autopilot::completion`
directly.

## What it drives

| Driver | Does | What Nova uses it for |
| --- | --- | --- |
| `AutopilotPlugin` | Walks a list of named steps, each advancing when its predicate over the world holds | Headless smoke runs, driving a scenario while something else measures |
| `capture_window` | Writes the primary window to a PNG and acks it into `CaptureLog`. Not a driver - the primitive a script's shot step calls | The web figures and thumbnails, captured at 1920x1080 |
| `completion` | The registration and exit protocol every driver reports to | Ending a run once, when everyone is finished |

`nova_probe_cli` (the game binary's `probe` subcommand, debug feature only) is the host layer above: it arms the
harness variables, spawns a subject as a child process and turns the output
into a correctness and performance report. It arms the variables below -
including a `NOVA_AUTOPILOT_DEADLINE` sized to the capture window for its fps
pass and to `--timeout` for its behavioral pass, which your own value
overrides. Its in-game half, `nova_probe`, is what the subject
wires to collect the evidence.

A harness run is headless, which for these drivers means a SOFTWARE X server,
and that is not free: presenting a window under Xvfb costs a CPU copy of every
pixel, charged to the frame. Correctness is unaffected and so is any ratio, but
an absolute millisecond off a headless run is the game plus the display server.
[Measuring performance](performance.md) has the size of it and what survives.

The subject is usually an example, which wires the collectors itself. For
`probe scenario` it is the GAME BINARY: `src/main.rs` adds
`nova_probe::NovaProbePlugin` and the `nova_autopilot()` preset under the same
`debug` feature that carries the `probe` subcommand. Both are inert without
their variables, so a plain `cargo run --features debug` behaves exactly as
before - and a scenario becomes measurable without an example file existing for
it.

## The environment contract

Every driver is inert unless its own variable is set, so an app adds the
plugins unconditionally and a normal run pays nothing for them. Setting the
variable is what arms the driver; the value only matters where the table says
so.

| Variable | Arms | Read by | Value |
| --- | --- | --- | --- |
| `NOVA_AUTOPILOT` | the scripted state driver | `AutopilotPlugin` | any (presence only) |
| `NOVA_CAPTURE` | the CAPTURE path of a script that has one: its shot steps write PNGs instead of driving straight through | `capturing()`, which a script reads while building its steps | any (presence only) |
| `NOVA_CAPTURE_DIR` | nothing on its own | `capture_window`, and the scenario `Screenshot` action (`nova_scenario/src/actions/view.rs`) reads it independently | directory that relative capture paths resolve under; absolute paths ignore it |
| `NOVA_CAPTURE_SIZE` | nothing on its own | `capture_size_override`, applied by `force_capture_resolution` | `<width>x<height>` in pixels, in place of 1920x1080; a malformed value panics |
| `NOVA_CAPTURE_UI_SCALE` | nothing on its own | `force_capture_resolution`, which sets the `UiScale` factor | `75`, `100`, `125` or `150`; any other value panics |
| `NOVA_AUTOPILOT_DEADLINE` | nothing on its own | the completion watcher | seconds before the run gives up and error-exits naming the laggards (default 120); the RUN-level backstop under a script's own per-step deadlines |

`NOVA_CAPTURE` arms the SHOTS, never a driver. A capturing run therefore sets
`NOVA_AUTOPILOT` too, and one script owns the window: there is no second driver
to fight it over `NextState`.

That is the DRIVER contract in full - four variables. It is not every `NOVA_*`
variable the workspace reads: [Environment variables](environment-variables.md)
indexes the whole set and says which crate owns each, and the measurement
knobs' own values and defaults are tabulated once in `nova_probe`'s crate
rustdoc - `cargo doc --open -p nova_probe` - because the same table serves the
wasm build as URL query parameters. [Measuring performance](performance.md)
covers what they are FOR. A variable that arms nothing is silent, so a run
pinned to a name that is on none of those pages does a plain play-through and
reports nothing wrong.

## Reading the world instead of looking at it

The timeline says what HAPPENED. The world-state snapshot
(`nova_probe::capabilities::snapshot`) says what the world LOOKS like: one JSON
object holding every ship - identity, pose, velocity, aggregate health, mass,
the collapse/defeat flags, its weapon locks and its capabilities - each ship's
sections with their class, pose, health and magazine state, each section's
fixtures
(the skin plates and decor bolted to it), and every torpedo and round in flight
with its owner, damage, remaining lifetime and - for a torpedo - which ordnance
TYPE it is, since two bays on one hull can load different torpedoes that are
identical in every other field.

Use it when a defect would otherwise be judged from a render. A skin bug, a
section that took damage it should not have, a turret that never reloaded: all
of them are one `jq` query away instead of a picture to squint at.

```text
Xvfb :95 -screen 0 1280x720x24 &
NOVA_AUTOPILOT=1 NOVA_PROBE_SNAPSHOT=/tmp/snap.jsonl \
  NOVA_PROBE_SNAPSHOT_FRAMES=600,600 BEVY_ASSET_ROOT="$PWD" DISPLAY=:95 \
  cargo run --example system_turret_gunnery --features debug
jq -S '.ships[0].sections[] | {id, class, health}' /tmp/snap.jsonl
```

Two rules make it a DIFFABLE artifact rather than a dump. Every list is sorted
by a value-derived key, never by entity id or query order, so a respawn that
renumbers entities does not churn the diff. Every float is rounded to four
decimals with `-0.0` normalized, so the last bit of an `f32` does not either.
Two snapshots of one frozen frame are byte-identical, which is what the repeated
frame number above checks.

It is read-only, deliberately. There is no restore: a scenario is already
replayable and is its own checkpoint.

## The completion protocol

One run can carry several collectors - an autopilot timeline, a frame capture -
each finishing on its own clock. A collector that writes `AppExit` on its own
clock discards every other collector's data, and does it silently: a capture
cut short by another collector's exit still writes a plausible file, just a
shorter one. So the exit is NEGOTIATED. Two rules:

1. **Register before the run starts.** A collector calls
   `completion::register` from its `Plugin::build`, behind its own armed check.
   Nothing joins later, and an unarmed collector must not join at all - it
   would hold the exit open until the deadline.
2. **The app exits only when every registrant reports done.** A collector calls
   `HarnessCompletion::done` and never writes `AppExit::Success` itself; the
   watcher writes it once the pending set empties.

An error exit is the exception: a collector that genuinely fails (a screenshot
that cannot save, a stalled script) writes `AppExit::error` directly, because
an abort is not a completion and must not wait for anyone. The deadline backstop
does the same, naming the collectors still pending, so a supervisor reads
"capture never completed" in the log instead of watching a silent hang.

## Writing a script

A script is a list of STEPS. A step is a name plus four optional parts and one
required one:

| Part | Meaning |
| --- | --- |
| `name` | what a log line and a stall message call this beat |
| `enter` | the state to set on entry |
| `on_enter` | a world action run once, on entry (a synthesized gesture, a scenario poke) |
| `each` | a world action run every frame, with the IN-STEP elapsed seconds and the IN-STEP frame index |
| `until` | the predicate that advances the step |
| `deadline` | in-step seconds after which an unsatisfied `until` ABORTS the run, naming the step |
| `diagnose` | a reader of the world appended to that abort message, so the stall says WHY |

The step advances the first frame `until` holds. **Name a step after what it is
waiting FOR, not after what it pokes** - the name is what a stall message
carries, and "stalled on `lock the prey`" is a diagnosis where "stalled after 30
seconds" is a shrug.

Elapsed time is one predicate among many, and there is no second mechanism
beside the step list: "wait N seconds in this state" is
`step("...").enter(state).until(elapsed(secs))`, written out where anyone
reading the script can see what it waits for. The vocabulary is in
`nova_autopilot::predicate` (`elapsed`,
`frames`, `state_is`, `resource_where`, `any_entity`, `ui_node_present`,
`pointer_pressed`, `pointer_released`, `pointer_at`, `pointer_at_node`,
`window_size_is`, `window_scale_factor_is`, `shot_written`,
`loop_written`, `and`, `or`, `not`), the
gestures in `nova_autopilot::input` (`press_key`, `release_key`, `type_text`,
`press_edit_key`, `press_mouse`, `release_mouse`, `move_cursor`, `click_at`,
`click_named`, `scroll_lines`, `scroll_pixels`), and the Nova-typed
predicates in `nova_debug::harness` (`scenario_variable_is`, `section_gone`,
`player_ship_present`, and the `editor_*` set below). Anything the vocabulary
cannot express is a plain closure: `Arc::new(|world: &World| ...)`.

### A key press is two channels, and a beat has to pick

Bevy delivers a key twice. `press_key` writes `ButtonInput<KeyCode>`, which is
what a VERB reads. `press_edit_key` writes a `KeyboardInput` message, which is
what a TEXT FIELD reads. Nothing bridges them, so a beat that drives one channel
proves nothing about the other: pressing only `KeyCode::Delete` at a focused
field asserts that the verb stayed quiet while the field was never asked to
delete anything, and pressing only `Key::Delete` asserts the opposite half.

A beat about who owns the keyboard therefore drives BOTH and reads both
outcomes - see `examples/systems/system_input_modes.rs`, which presses each key
down both channels and then asserts what the field holds as well as what the
document holds.

### A UI gesture is four waits, not four sleeps

A click on a widget owes the app four acks, and each one is a predicate:

| Beat | Waits on | Why a frame count is not that |
| --- | --- | --- |
| the widget is up | `ui_node_present(name)` | `click_named` WARNS and continues on an unresolved name, so a press at a panel that has not laid out is a beat silently lost |
| aim | `pointer_over_node(name)` | a resolvable rect is not a clickable widget: an overlay on its way out takes every pick, and a reflow moves the widget out from under an aim already sent |
| press | `pointer_pressed()` | the picking backend turns the button event into pointer state a `PreUpdate` later, and a release before that is a click the widget never saw |
| release | `pointer_released()` | `Activate` fires on the release edge, so this is the beat the button's effect belongs after |

Two things those predicates are careful about, because both were wrong once.
`ui_node_present` waits for a BOX, not for an entity: a node that has not been
through `ui_layout_system` carries `ComputedNode::default()` - zero size at the
origin, the same value a `Display::None` node keeps - and advancing on that
hands `click_named` a degenerate rect at the window corner, which is the race
the settles existed for. And the pointer acks answer for `PointerId::Mouse`
alone, because that is the pointer the gestures drive; an app may carry others
(Nova's terminal parks a forwarded one), and a second pointer sitting in the
opposite state would otherwise ack for the one the beat actually moved.

A headless range that clicks UI must SPAWN A WINDOW, as
`system_headless_drag` does. `nova_core` holds `UiSystems::Layout` while any UI
root is aimed at a target with no area - a zero-size target makes taffy hand
bevy a negative node size, which panics - so an app with no window at all never
lays its UI out and no `ui_node_present` beat can ever advance.

The aim beat re-hovers EVERY frame rather than holding the coordinate it first
sent, so a reflow moves it along instead of stranding it; it carries
`pointer_hover_diagnosis(name)`, which names the occluder that took the pick.

Those four beats are one builder, not a shape each script re-types:
`AutopilotPlugin::click_named(label, name, landed, deadline)`, with
`double_click_named` beside it. `landed` is the caller's own condition - what
the click was FOR - so a click whose effect never arrived stalls on the beat
that made it. `pointer_released()` is the weakest thing to pass and the right
one where the effect is waited on by the beat after.

The layout beat carries `ui_node_diagnosis(name)`, so a stall there says which
of the four ways `ui_node_present` can be false actually happened: no such name,
a name hidden by its ancestry, a visible node with no laid-out box, or no UI
node type registered at all. Those are three different bugs with three different
fixes, and the deadline message used to name none of them.

What the button DID is the caller's next beat, and it is a condition too. The
editor publishes its own decisions as data for exactly this: `nova_editor`'s
public, read-only `EditorProbe` carries the armed tool, what a click would build
right now (solved, refused with the reason, or nothing), whether the parts
gallery is up, whether its filter holds the caret, and which prototype the
selection resolves to. `nova_debug::harness` wraps those as `editor_tool_is`,
`editor_part_armed`, `editor_placement_solved`, `editor_placement_refused`,
`editor_placement_clear`, `editor_gallery_open`, `editor_gallery_closed`,
`editor_filter_focused` and `editor_gallery_selected`.

The probe exists only in a `debug` build, which is the only build that has
those predicates: `nova_debug` and the snapshot are linked by the same feature.
A shipped editor does not carry it, and does not pay the document sweep that
fills it.

So a placing gesture reads: aim, hold until the editor SOLVED a placement there;
press, hold until the pointer registered it; release; hold until the section
landed. `system_ship_editor` and the `screenshot_editor` walk are written that
way end to end, and neither counts a frame outside a pre-shot settle.

**Where the only observable IS the outcome, the beat may share the assert's
quantity** - the exception to the strictly-weaker rule below. "The socket
filled" has no stimulus-side twin: the count is both what the beat waits for and
what the verdict states. The trade is deliberate, and it is the better half: an
unmet `until` aborts naming the beat that missed, where a snapshot assertion a
fixed number of frames later reported a wrong number and left which gesture
produced it to be guessed. Keep the assert anyway - it is where the claim is
written down.

Typing is its own gesture because a key has two halves. `press_key` writes the
HELD state (`ButtonInput<KeyCode>`), which is what flight code polls;
`type_text` writes the keyboard MESSAGE carrying the text a keypress produced,
which is what a text field reads. A run that drives a filter or a name field
wants the second - pressing `KeyR` fills nothing in.

**A driven run owns the pointer.** The examples run on a real display, so a
real cursor event - the window manager's enter/motion pair, a developer nudging
the mouse, the echo of the OS-level warp the driver itself performs - lands in
the same stream the synthesized one does. One of those between a press beat and
its release beat CANCELS the click silently: `bevy_picking` dispatches
`Pointer<Click>` from the PREVIOUS frame's hover map, so a pointer that moved
off the widget in between produces a release, no click, and no `Activate` - a
90-second stall on the beat AFTER the one that actually went wrong. So the
autopilot pins its pointer: whenever the window disagrees with the last
position a gesture set, `nova_autopilot::input` puts the pinned position back
in `First`, before the picking backend reads the frame's events. Nothing at a
call site changes, and a script needs no defensive re-hover. The pin holds the
REAL cursor too, since that is what `Window::cursor_position` moves - so a
driven run on your own desktop pulls the mouse back whenever you move it off,
until the run ends.

**A settle predicate over a physics quantity belongs on the physics schedule.**
"The value held still for N frames" is a common way to write "the solve is
done", and on `Update` it does not mean that: avian runs in `FixedPostUpdate`,
so above the fixed rate most `Update` frames carry no solve pass at all and N
unchanged frames can all precede the recompute the beat is waiting for. Sample
in `FixedPostUpdate` after `PhysicsSystems::Prepare`, so one sample is one
pass, and carry any second fact the beat needs (an entity count, say) in the
same sample rather than reading it live off the world. `system_hull_damage`'s
`ComSettle` is the worked example.

The rule is "sample where the quantity is WRITTEN", not "sample on the fixed
schedule" - `system_turret_gunnery`'s `AimSettle` stays on `Update` precisely
because its aim error is produced by `SmoothLookRotationPlugin` in
`PostUpdate`, so consecutive fixed ticks inside one frame would read the same
value and saturate
the streak mid-slew. What that costs is framerate independence, which you buy
back separately: a per-frame delta threshold means a different physical
threshold at every framerate, so compare a RATE against `Time::delta_secs()`.
`AimSettle` is the worked example for that half.

Related, and the other half of the same mistake: **a beat must be strictly
weaker than the assert that follows it.** If the beat's predicate and the next
step's assert share a constant, the assert cannot fail and a real regression
surfaces as a deadline stall on the beat's name instead of the message that
explains it. Gate on the stimulus and the world having stopped changing; assert
on where it ended up. When the two must read the same quantity, give the beat a
margin - the driver enters the next step on the FOLLOWING frame, so a beat that
opened at exactly the assert's threshold on a falling value hands the assert a
failing one (`system_attitude_hold`'s `OFFSET_BEAT_MARGIN_SECS`, and
`system_turret_gunnery`'s `GATE_TRAVEL_BEAT_MARGIN` over a sweep that is not
even monotonic).

Where the invariant has no separate stimulus-side observable - "the torpedo
detonated", "the burn accelerated" - the beat is the stimulus plus a bounded
settle sized off the mechanism (`LAUNCH_SETTLE_SECS`, `BURN_WINDOW_SECS`,
`HIT_SETTLE_SECS`), never the outcome itself. A settle is a runway, so it owes
a derivation on its constant; what it must not do is read the quantity the
assert decides.

### What a frame count is for

`frames(n)` stays in the vocabulary, with a narrow job. A frame is not a unit of
work - the same count is milliseconds on a workstation and most of a second
under lavapipe - so a count is only honest where the thing being waited for is
counted in frames. Four cases qualify:

| Case | Example |
| --- | --- |
| render, raster or shader work coming to rest before a shot | `frames(SETTLE_FRAMES)` ahead of `shoot` |
| deterministic media duration | the `loop_*` ranges, where `LoopProfile` pins the frame clock so a count IS a webm length |
| a verdict that NOTHING happened | "the pointer stayed put while a stray moved" has no positive event to wait on |
| deliberate separation between an action and the assert that tests it | keeping a beat strictly weaker than the claim it precedes |

Everything else is a guess at how long hidden state takes to change, and the
state is nearly always readable: a window resize lands in
`Camera::logical_viewport_size`, a DPI change lands in
`ComputedNode::inverse_scale_factor`, a shell command lands in the terminal's
own scrollback revision. Wait on the landing. `frames(1)` in particular is
nothing at all - a step with no `until` already advances on its first driven
frame - so it says only that its author wanted a step.

Deadlines come from two shared constants rather than a copy per file:
`STEP_DEADLINE_SECS` (30s, a world condition) and `BEAT_DEADLINE_SECS` (20s, one
gesture), both in `nova_debug::harness`.

### The runway anti-pattern

The shape to avoid is a wall-clock RUNWAY plus one closure that re-derives a
step machine from booleans:

```rust
app.add_plugins(
    AutopilotPlugin::<GameStates>::new()
        .self_completing()
        .step("hold")                      // a runway, unrelated to Loading
        .enter(GameStates::Loading)
        .until(elapsed(30.0))
        .add()
        .input(script),                    // every frame, in every state
);
app.add_systems(Last, guard_script_completion);

fn script(world: &mut World, elapsed: f32, _frame: u32) {
    if *world.resource::<State<GameStates>>().get() != GameStates::Playing {
        return;
    }
    // Re-derive a step-relative clock by hand, because `elapsed` is the run's.
    let playing_since = { /* get_or_insert into a script resource */ };
    let t = elapsed - playing_since;
    if t > 1.0 && !script.spun { script.spun = true; apply_spin(world); }
    if t > 2.0 && !script.killed_controller { /* ... */ }
    // ... and a hand-rolled panic if the runway expires with beats unplayed.
}
```

Everything in it is a symptom: the `playing_since` offset exists because the
closure's clock is the RUN's and not the beat's, the booleans exist because a
closure has no notion of having advanced, and the hand-rolled guard exists
because nothing else knows the runway expired with beats unplayed. Each is
carried by the step list for free.

Write the beats themselves, each waiting on the world
(`examples/systems/system_hull_damage.rs`):

```rust
app.add_plugins(
    AutopilotPlugin::<GameStates>::new()
        .step("load the rig")
        .enter(GameStates::Loading)
        .until(player_ship_present())   // not "30 seconds should do it"
        .deadline(15.0)
        .add()
        .step("spin the ship")
        .on_enter(apply_spin)
        .add()
        .step("kill the controller section")
        .on_enter(kill_frontmost_section)
        .until(section_gone("controller"))  // the real despawn, not a guess
        .deadline(6.0)
        .add()
        // Last beat: the driver reports done after it, so the run ends on the
        // assertion instead of idling out the rest of a runway.
        .step("assert the com follows the surviving sections")
        .on_enter(assert_com_follows_sections)
        .add(),
);
```

There is no runway, and a stalled step is the driver's job to report, by name.

### Capturing: one idiom

There is one way to take a screenshot from a script, and it is a step. A shot
step calls `shoot(world, "name.png")` from `on_enter`, so the act, the framing
and the shot it produces read top-to-bottom in the step list:

```rust
.step("frame the planetoid")
.on_enter(|world| pose_camera(world, EYE, LOOK))
.until(frames(SETTLE_FRAMES))
.add()
.step("shoot wiki-gravity.png")
.on_enter(|world| shoot(world, "wiki-gravity.png"))
.until(shot_written("wiki-gravity.png"))
.deadline(SHOT_DEADLINE_SECS)
.add()
```

`shoot` is its own gate: it captures only when `NOVA_CAPTURE` is set, so the
SAME script is both the capture run and the smoke run.

`shoot` is asynchronous (the PNG lands at the end of a later frame), which is
why the shot step holds instead of ending immediately: move the camera in the
same frame and the pending capture renders the NEXT framing. It holds on the
ACK, not on a guessed number of frames - `capture_window` records the path in
`CaptureLog` once the write completes, and `shot_written` reads that. On the
smoke path, which shoots nothing, the same predicate holds immediately, so a
script never branches its step timing on `capturing()`.

That leaves ONE settle in a capture script, the same on both paths:
`SETTLE_FRAMES`, the frames a beat needs to come to rest before its shot. The
per-example splits that preceded it were each carrying the write latency on top
of the stillness, which is why they disagreed.

The scene dressing is separate from the steps and lives in `nova_debug::harness`
too: `force_capture_resolution` (a known framing for every shot in the fleet),
`hide_dev_overlays` / `hide_hud`, and `freeze_bodies` for a posed set that must
not drift between framings.

A moving figure is the same idiom on a longer beat: `loop_start` / `loop_end`
around the action, `loop_written` to hold the closing step, and
`LoopCapturePlugin` next to the script. Every size and rate that recorder uses
is ONE value, `LoopProfile` - the window it renders into, the resolution it
encodes to, the frame clock, the CRF and the frame cap:

```rust
app.add_plugins(LoopCapturePlugin::default());          // 1920x1080 -> 720p30
app.add_plugins(LoopCapturePlugin::new(LoopProfile {    // a portrait master
    window_resolution: (1080, 1920),
    output_resolution: (1080, 1920),
    fps: 60,
    crf: 18,
    frame_cap: 1200,
}));
```

`LoopCapturePlugin::default()` is what the docs fleet captures with; a
production caller passes its own profile and changes nothing else.
`force_capture_resolution` reads the profile the plugin publishes (armed or
not), so the window, the frame clock and the encode cannot disagree about the
framing - and a profile whose output equals its window encodes with no scale
filter at all, rather than resampling a master through itself.

A loop also records what it HEARD, with no extra step calls. `DebugPlugin`
observes the recorder's `LoopCaptureStarted` / `LoopCaptureFrame` /
`LoopCaptureEnded` events and samples each voice's engine-resolved `VoiceMix`
immediately before each frame request. At `loop_end` it stages the audio and
writes the sidecar, and the drain that follows encodes the WebM:

- `<name>.webm` with VP9 video and an Opus track, rendered offline from the
  loaded samples at each frame's pre-master `VoiceMix::channel_gains` and
  speed. A positional voice plays the sum of its sample's channels at its
  per-ear gains, as the spatial sink does; a flat voice keeps its channels.
  A voice that the voice cap or a frozen sim holds is silent and paused. A
  one-shot plays its whole sample; a loop ends with its last frame. If the
  summed PCM peak is over -1 dBFS, the whole loop is attenuated once to put it
  there before the Opus encode, which can overshoot it on decode; a quieter
  loop is never boosted. The log names the original peak and
  the attenuation.
- `<name>.jsonl`, the version 1 SFX sidecar for the editor: a header
  `{version, loop, fps, frames}`, then `{f, v, gain}` rows with `clip` and
  `looping` on a voice's first row. `gain` is the pre-master sink gain, the
  editorial contract, so it carries neither the pan nor the WebM's peak
  attenuation. A held voice's row has gain 0. Speed is not in version 1.
- each named sample at its asset-relative path beside the sidecar. A sample
  that cannot be copied warns. Any other sidecar or audio failure, such as a
  voice with no asset path, a path that is not plain relative names, a path
  under the `.loop-frames` staging directory, or an existing symlink,
  non-directory parent or uninspectable entry on a sample's path under the
  capture directory, aborts the run before the encode, so `loop_written` never
  acks a silent loop. The destination check runs before any write but does not
  stop a link created during the copy, and it does not detect a hardlinked
  sample file. The sidecar and samples are on disk before the encode, so an
  ffmpeg mux failure after them fails the run but leaves the complete sidecar.

A Bevy-only app with `LoopCapturePlugin` and no `DebugPlugin` still writes a
silent WebM. Sheets record no audio.

A SPRITE SHEET is the same recorder with a grid for a length. The training
handbook draws a lesson loop from one image of cells - the game has no video
decoder, so an atlas is how a panel animates - and a producer opens the
recording with `sheet_start(world, name, grid)` and holds the closing step on
`sheet_written(name)`. There is no `sheet_end`: the grid IS the length, so the
recorder stops at `SheetGrid::frames()` frames, tiles them left to right and
top to bottom, and acks `<name>.png` itself. Calling `loop_end` on a sheet is
an error that names the predicate to hold on instead.

```rust
sheet_start(world, "flight_velocity", SheetGrid {
    columns: 4, rows: 5, cell: (960, 540),  // the grid the LESSON authors
});
```

The cells are recorded frames, so what happens under a sheet has to survive
the WRAP: a sheet plays on a cycle, and twenty frames at ten a second is two
seconds of it. `examples/screenshots/shared/lesson.rs` carries both answers. A
POSE loop freezes the scene and puts the camera on one period of a sine arc, so
the last cell hands back to the first. An ACTION loop holds the camera still
and lets the act be the motion - a few cells before, the press, and the rest of
the sheet holding the result - which wraps the way a tutorial clip wraps. When
the act is the SHIP MOVING, a camera fixed in the world loses it inside two
seconds, so `LessonChase` holds a fixed offset IN WORLD AXES from the moving
hull: the ship keeps its place in the cell and its attitude on the screen, and
a hull the flight computer turns end for end is SEEN to turn. What does not
work is a one-way clip of gameplay under a camera bolted to the hull's own
frame: that shows a still ship with the background spinning round it.
`scripts/capture-lesson-media.sh` runs the `lesson_*` producers, plays the
practice levels through `lesson_level --film`, and packages what they write into
`assets/base/training/`, encoding the staged PNG as the WebP the handbook ships - a sheet sized to fill the Lessons pane is
megabytes lossless and about 150 KB encoded.

Do not add a second capture idiom beside it. A driver that walks its own list
of shots builds that list away from the script producing the state each shot
frames, which puts timing and framing in different files - and they drift. A
range that only wants ONE settled picture of itself does not get a driver
either: `nova_screenshot(script)` appends the settle-and-shoot beat to the
script it already has.

### Deadlines

A step's `deadline` is IN-STEP REAL seconds and is unset by default, leaving
`NOVA_AUTOPILOT_DEADLINE` as the run-level backstop for a script that hangs
somewhere without one. Set a deadline where a stall is worth NAMING, and **keep
the sum of a script's deadlines under the run-level value** - otherwise the
generic hang detector wins the race and the named-step diagnostic is lost. That
ordering is documented, not enforced: the run-level value comes from the harness
that launches the process, which the crate cannot see.

Real seconds, not the app's: Nova pauses `Time<Virtual>` behind the pause
overlay, and behind the TAB interface when World in Tab is Stops, so a deadline measured on the game clock stops
counting the moment a walk opens either - and a beat that stalls there holds the
run open with nothing naming the step. Both clocks that time a run read
`Time<Real>` for that reason: the step deadline, and the run-level watcher's own
`elapsed`.

One exception, and it is by design: an ARMED run pins the REAL clock to the
loop profile's frame duration, so every deadline on it counts RENDERED FRAMES
over the profile fps and not wall seconds. `LoopCapturePlugin::build` inserts
the pin as soon as `NOVA_CAPTURE` is set - at plugin build, before any loop
opens - so the pin covers the armed run END TO END and a beat outside a loop is
frame-clocked too. Budget every beat of a capture script in frames, and expect
a slow capture host to spend longer in the room than the deadline names. A
pre-loop beat sized in wall seconds is silently a frame count:
`loop_command_shell`'s `.deadline(30.0)` on its load step is 900 frames at the
default 30 fps.

### Do not `enter` a state something else owns

`enter` force-sets `NextState`, which is why a Nova script does not enter
`GameStates::Playing`: the `Loading -> Playing` transition is asset-gated by the
loader, so forcing `Playing` either fires before the `GameAssets` resource
exists (panicking the scene setup that reads it) or re-enters a state the loader
already entered, double-running `OnEnter(Playing)`. Enter the state BEFORE the
gate and let the loader do its own transition, then wait on something the load
produced - `player_ship_present()`, a seeded scenario variable. Nova's
`nova_autopilot()` preset (`crates/nova_debug/src/harness.rs`) is the wall-clock
fallback for examples with nothing observable to wait on.

Then arm it from the shell - `driven_app` is the crate's own example, the
`scenario` forms are Nova's:

```sh
NOVA_AUTOPILOT=1 cargo run -p nova_autopilot --example driven_app
NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=target/shots \
  cargo run --example system_scenario_grammar --features debug
NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=target/shots \
  cargo run --example screenshot_hero_ship --features debug
```

`crates/nova_autopilot/examples/driven_app.rs` is the end-to-end read: a
self-contained `DefaultPlugins` app with its own state machine, driven through
named predicate steps and exited by the completion protocol, importing no
`nova_*` crate but `nova_autopilot`. Run it with
`NOVA_AUTOPILOT=1 cargo run -p nova_autopilot --example driven_app`;
`crates/nova_autopilot/tests/autopilot_example.rs` runs the same thing headless
and asserts on the exit status and the log lines.

The full API reference is the crate's rustdoc
(`cargo doc -p nova_autopilot --open`); every public item is reachable through
`nova_autopilot::prelude`.

## Find it in the code

- Driver: `AutopilotPlugin` - `crates/nova_autopilot/src/autopilot.rs`;
  `capture_window` - `crates/nova_autopilot/src/capture.rs`.
- Protocol and vocabulary: completion -
  `crates/nova_autopilot/src/completion.rs`; predicates -
  `crates/nova_autopilot/src/predicate.rs`; gestures -
  `crates/nova_autopilot/src/input.rs`.
- Nova adapter: the `nova_autopilot()` and `nova_screenshot()` presets,
  `shoot`, scene dressing - `crates/nova_debug/src/harness.rs`.
- Host layer: the `probe` subcommand - `crates/nova_probe_cli/src/native.rs`;
  in-game half: `NovaProbePlugin` -
  `crates/nova_probe/src/capabilities/mod.rs`. What the capture measures and
  how to read it: [Measuring performance](performance.md).
- End-to-end example: `crates/nova_autopilot/examples/driven_app.rs`.
- API detail: `cargo doc --open -p nova_autopilot`.
