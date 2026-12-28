# Save and Load continuity

Save, close, and Load must be equivalent to never saving or closing. A
successful Load must resume the exact state at the save point, without a
player-visible discontinuity. Time spent closed or loading must not advance
that state. This contract applies to saved Open Worlds, including Continue.

The first resumed frame and the first advancing tick must match uninterrupted
play at the same point. This includes simulation and presentation: docks and
pending docking phases, orders and timers, camera pose and transitions
(including handback), open panes and selections, popups and notifications,
HUD easing, visible effects, and audio in progress. Do not reset, replay, skip,
or advance state because of Save or Load. This is a state and behavior
requirement, not a byte-identical save file requirement.

The save path in `nova_world_base::save` captures state; the Load path holds
world clocks while it restores that state. Snapshot ordering and the choice to
store or reconstruct a value are implementation details, not exceptions. If a
successful Load changes the resumed experience, that is a defect. Existing
refusal rules still apply; a refused Load is not a successful resume.

## Checkpoint and resume

The save is one end-of-frame checkpoint. `snapshot_world` runs in `Last`
(`NovaWorldBaseSystems::Checkpoint`), after every `Update` and `PostUpdate`
writer, so it reads the frame the player saw. It only reads the world: the
encounter record drops lost bodies on every frame, and a predicted path in
flight makes the save wait for its publish, as play that never saves does.

One write runs at a time. A snapshot taken while a write runs waits for that
writer. A newer snapshot can replace a waiting crossing snapshot, but not a
leave snapshot. Save & Quit keeps the pause hold for the whole wait, so the
leave save is the world where the pause stopped it. Its held frames count toward
the settling bound. A body that settles only as the world runs fails the leave
save, and the player chooses. While the leave save is live, no crossing snapshot
is taken. Save & Quit waits for its own write, not the result of an earlier save.

A Load holds the clocks until the end of the first frame that no
`WorldResumeCoverMarker` (the loading screen) hides. Every frame under the
hold shows the restored checkpoint. A save waits for the first tick, the
music director does not tick, and flight input, camera mode and look input
are frozen, so a key pressed under the cover is not replayed. A refused Load
stops the session, so it writes nothing over the save.

The scenario save keeps the open and the completed objectives, the full story
log and a required `comms` checkpoint. A v0.19.0 save has no completed
objectives and loads with none.
The checkpoint records the feed cursor, the waiting story indexes in order,
and the index and age of the line on screen. Load validates it before opening
the world. It restores that line without playing its cue again. Waiting lines
play their cues when they first appear after play resumes. A v0.19.0 checkpoint
can hold three lines on screen: the box says the first and the others wait.
Expired and dropped lines stay in the log but do not return. A missing or invalid
checkpoint refuses the Load without rewriting the save. This does not save
an interface sound that is still playing.

## Known gaps and proof limits

Proven with a disposable headless fixture on the real 64 Hz Open World app:

- Camera handback: the file holds the blend frame S ended on, every held
  frame shows the end of S, and the first advancing tick (camera input, blend,
  dt, play time), retirement and 26 end-of-frame camera and ship poses match
  play that never saved, bit for bit.
- Paused Save & Quit with a busy writer and a predicted path in flight: the
  world does not move, the leave closes on its own generation, and its state
  equals a save of the same paused world, apart from the music gap.

Not proven or not met:

- Under a Load's cover the music director is held, but the deck and mixer
  voices advance on real time. Music under a pause runs on real time in play
  that never saves too, so a leave save holds the music of its own frame.
- The proof for comms checks card text, order, fade and sound requests. It
  does not measure rendered pixels or audio playback. Other HUD and
  wall-clock presentation still need their own checks.
- A save wanted while an interface pane is open still waits for its close.
- Some visible effects are not saved, and the Map pane's view and selection
  are not restored.
- Dock and other bounded proofs cover their own cases, not whole-world
  continuity. A stationary mined rock did not evaluate moving-rock collider
  continuity.

These are defects, not approved exceptions.

Compare the same state and inputs with and without a save/close/Load, at aligned
resume points. Inspect state and the first resumed frame and advancing tick;
use rendered or audio evidence for presentation claims. A successful write,
load, or narrow fixture is not proof of the whole contract.
