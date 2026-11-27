# Lessons for the open world

- STATUS: CLOSED
- PRIORITY: 39
- TAGS: v0.19.0, lessons, onboarding

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions.

## User facts
- Add lessons about the open world.

## Agent findings
- Basic Training ends with "Report to the Scenarios board"
  (`crates/nova_authoring/src/base_content/scenarios/tutorial/script.rs:127`).
- None of the 67 lessons covers jobs, the Station pane, Craft, SOS,
  stance, escorts or strip
  (`crates/nova_authoring/src/base_content/lessons.rs`).
- UI implies state with no prose, so lessons show rather than explain.

## Done when
- Lessons cover the open-world verbs, and the owner plays them.

## Decisions
- D1: a lesson takes an optional authored `cue: Option<LessonCue>`
  (`shown_on`, `done_on`, both the closed `LessonSignalType`). `None` keeps
  it in the handbook only. Additive, so not a format break. Lint error when
  `shown_on == done_on`. Why: the trigger and the completion are content,
  checked at lint, and no owner crate learns about lessons.
- D2: a seventh category, `OpenWorld` ("Open World"), between Interface and
  Advanced. Ids `world_*`, order steps of 10. Why: the verbs belong together
  and a player looks for them under one head.
- D3: the runtime is `nova_menu::lesson_cue`. Detectors read events and
  state the owners already raise. A `done_on` counts only for a lesson cued
  in the same run, so a docked start or a Load does not prove the dock it
  restores. One card at a time, oldest first; showing marks it read; it
  hides 3 s after completion or after 90 s on screen; a hidden card does
  not age; a lesson completed while it waits leaves the queue silently; the
  queue clears when Playing ends. Why: one short card at the moment of use,
  never a pile-up.
- D4: cues count only while an `OpenWorldSession` stands, the same test the
  Ship pane's Distress block uses (`nova_interface/src/ship/rescue.rs:178`).
  Why: written scenarios teach through their own scripts.
- D5: the card sits bottom right (right 16, bottom 96, width 340), over the
  HUD and the interface, at `LESSON_CUE_Z = 2`; `MENU_POPUP_Z` moves to 3 so
  a dropdown draws over it. Clicks pass through. No media on the card. Why:
  that corner is free in flight and over every pane; the handbook keeps the
  picture.
- D6: the stance lesson completes on `StanceRaised` (a merit, a paid fine
  or decay). Rival civilizations are a line in its body: no player action
  shows them, so there is no trigger.
- D7: fleet and books lessons complete on the command press
  (`FleetOrderCommand`, `HireContractCommand`, any `StationLedgerCommand`
  but `Settle`). Why: those orders are not refused except for a dead ship.
- D8: Basic Training's outro now says "Start a New Game for your first
  posting." Why: New Game is the menu's lit call to action and Scenarios
  sits in the Learn group (`crates/nova_menu/src/menu_ui.rs:572`, `:606`).
- D9: media are placeholder stills from `scripts/gen-lesson-media.py`.
  Real footage needs the open world, which this build may not play.
- D10: both examples use an INERT training record, so the owner's record is
  never read or written and every lesson replays on each run.
- D11: the examples stage the management void plus an `OpenWorldSession`.
  The void is a `Void` scenario, so `sync_open_world` disarms and nothing
  streams or saves.
- D12: `StationDeal` reads the player ship's `ShipInventoryReports` in
  `PostUpdate`, not the `On ... Bought` game events. Why: the open
  interface holds the virtual clock, and the fixed tick that turns a report
  into a game event does not run until the pane closes. The first live run
  stalled 120 s on a worker buy with the card still up. ECS test
  `a_deal_paid_with_the_interface_open_completes_the_deals_lesson`.
- D13: the examples insert the `OpenWorldSession` only once the void's
  staging docked the player. Why: the staging's own fleet join, station
  turn and ledger commands cued and completed `world_fleet` and
  `world_station_books` in the first live run, before any player input.
  The walk now drives each lesson by the player's own verb: Buy a worker
  (deals, then fleet), Buy station (books), lock and DOCK (dock).

## Build (2026-11-26)

Twelve cued lessons, category Open World, built in
`crates/nova_authoring/src/base_content/lessons.rs` (`open_world_lessons`).
A lesson shows on its `shown_on` signal and completes on its `done_on`
signal, only while an `OpenWorldSession` stands. One card at a time, bottom
right; 90 s shown, 3 s held after done.

| id | shows when | completes when |
| - | - | - |
| world_dock_station | a lock holds a living station (`StationLocked`) | DOCK clamps to a living station (`StationDocked`) |
| world_jobs_take | docked at a station with a job board (`JobBoardDocked`) | a job is accepted (`JobAccepted`) |
| world_jobs_goto | a job is accepted (`JobAccepted`) | a job is done (`JobDone`) |
| world_jobs_hand_in | a job is done (`JobDone`) | a job is handed in (`JobHandedIn`) |
| world_role_goal | a role goal step is met (`GoalStepMet`) | the step is handed in (`GoalStepHandedIn`) |
| world_station_deals | the Management tab opens (`ManagementOpened`) | a paid hull, worker or station buy, or a hire (`StationDeal`) |
| world_station_books | a station turns the player's (`StationOwned`) | any ledger order but Settle (`StationBooksChanged`) |
| world_fleet | a ship joins the fleet (`FleetJoined`) | a fleet order or contract press (`FleetOrdered`) |
| world_stance | a civilization's stance drops (`StanceDropped`) | a stance rises (`StanceRaised`) |
| world_sos | the player ship is stranded (`Stranded`) | a rescue call goes out (`RescueCalled`) |
| world_craft | the Inventory pane opens (`InventoryOpened`) | a craft starts (`CraftStarted`) |
| world_strip | docked to a wreck (`WreckDocked`) | a strip starts (`StripStarted`) |

How the owner plays them:

- In the game: New Game. Each card shows the first time its verb comes up.
  Each lesson is also in the handbook under Open World.
- In a void, no open world:
  `nix develop --command cargo run --example open_world_lessons_sandbox --features debug`.
  The module doc lists the order: Management, Buy the Shop Hauler, the Ship
  pane's Fleet Hold, Buy station and In, undock, lock HOME, DOCK.

Verification:

- `nova_training --lib`: 47 passed (8 queue tests in `cue.rs`, a lint test).
- `nova_menu --lib -- lesson_cue`: 5 passed; `-- lesson_cue training`: 51
  passed before D12.
- `nova_ui --lib layer`: 1 passed. `nova_probe_cli --test catalog_drift`:
  2 passed. `lesson_wiki_links`: 1 passed.
- `content lint`: 0 errors, 0 warnings.
- `system_open_world_lessons` live on lavapipe: 58 s wall, four PASS lines,
  `autopilot: cycle complete, no panic`.
- `open_world_lessons_sandbox` smoke live: 18 s wall, PASS the deals card
  shows over Management, cycle complete.
- Frames: `frames/lesson-cue-management.jpg`, `frames/lesson-cue-ship-pane.jpg`,
  `frames/lesson-cue-dock.jpg`.

Open limits:

- An `OpenWorldSession` is never removed, so a written scenario played later
  in the same app run would cue lessons. The Ship pane's Distress block has
  the same gap (`nova_interface/src/ship/rescue.rs:178`).
- Jobs, goal, stance, SOS, craft and strip lessons have no live example:
  the void has no job board, goal, civilization, wreck or stranding. Stance
  and books have ECS tests; the rest rest on detector code and queue tests.
- Media are placeholder stills.
- Over a pane the card's "Open Interface" chip names a key whose pane is
  already open.

## Owner change (2026-11-26)
- Owner: "remove the bottom right hints from the gameplay I don't want to
  see "hints" in game while playing on how to do things it makes no
  sense". The lesson cue card (`crates/nova_menu/src/lesson_cue/card.rs`)
  leaves gameplay, in flight and over the interface. Delivered in the
  hint-removal lane; what remains of open-world lessons is decided there.
- Delivered 2026-11-26: the card, its detectors, the cue queue, the
  `cue` field with `LessonCue` and `LessonSignalType`, `LESSON_CUE_Z` and
  both lesson examples are deleted. The twelve Open World lessons stay in
  the handbook, read only: no practice range and no `proven_by`, so
  nothing completes them. The frames above show the removed card.
- Owner, 2026-11-26, on the open-world "Take a job" objective chip: show
  it "as a notification to press Tab but it should disappear after you go
  into Tab the first time". The chip names the Tab key and leaves on the
  first interface open of that game; a resumed save does not bring it back.

## Closed (2026-11-27)
- The owner dropped in-game lesson cards. The twelve Open World lessons
  stay in the handbook, read only. The Take a job chip names Tab and
  leaves on the first interface open (443e6114f, example
  `system_interface_chip`). Owner accepted the frames.
