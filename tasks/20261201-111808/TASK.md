# Menu: weave course stalls after the first checkpoint

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01 (relayed by main): the main-menu obstacle course with
  the industrial ship gets stuck after the first checkpoint.
- Reproduce progression before and after the fix with the real controller.
  No teleport and no hard-coded checkpoint pass.
- Audit the main-menu scene order and the AI update order and forward axis
  after the recent GOTO and new NPC changes.
- Do not change gameplay AI globally to make an attract scene pass.
- New permanent tests need owner approval. Use existing asserted examples or
  disposable before/after runs.

## Agent findings (static reading, NOT reproduced)
- Scene: `menu_weave`, a mining tug (the industrial start hull) on a
  10-waypoint ring through a 40-rock scatter with no waypoint keep-out
  (`crates/nova_authoring/src/base_content/scenarios/main_menu/weave.rs:32-152`).
  NAV marks are indices 0, 2, 4, 6, 8; the tug spawns on index 0.
- Suspect: the patrol gate measures the authored waypoint
  (`crates/nova_ship/src/input/ai/passive.rs:205,223`, radius = rest radius
  + 50 m slack), but the GOTO planner moves a goal buried in a rock's
  clearance out to the clearance edge (`crates/nova_ship/src/flight/autopilot.rs:2136-2143`,
  `flight/navigation.rs:149-162,220`). The autopilot completes at the moved
  goal; the gate still sees the ship outside the radius and re-engages the
  same goal (`passive.rs:243-252`). Push over about 50 m stalls the route.
- Candidate origin: `e5fdd7d3` (route GOTO legs around bodies). Diff unread.
- Menu order: AI runs in `Update`, flight in `FixedUpdate`; no ordering
  fault found. Forward-axis fault judged unlikely. Unverified.
- No existing example or test asserts weave progress. `AIPatrolRoute.current`
  has no log line; the scene cuts at 150 s (`weave.rs:175-191`).

## Historical alternatives (resolved below)
- If the repro confirms the suspect, the root fault is in shared patrol code,
  not the menu: the gate and the planner disagree on the goal. A fix there
  changes every AI patrol with a buried waypoint. A menu-only alternative is
  moving the weave marks clear of the scatter. The owner chose the latter.

## Repro (run `weave-c1`, HEAD 8edac0709, sandboxed Xvfb, lavapipe, 300 s)
- Suspect confirmed. The tug advanced 0 -> 1 at start, then engaged GOTO
  waypoint 1 524 times in about 200 s and never advanced. Each engage: goal
  (73.3, -50, 82.3) u, ship fixed at (63.69, -26.22, 85.31) u, distance
  25.8 u, gate 21.4 u. Frames at 32 s, 98 s and 175 s are identical. NAV-2
  never reached.
- Rock dump (disposable log in `plan_leg`'s caller): 34 rocks, meshed radius
  47-141 m, clear clearance 364 m. All 10 authored marks sat inside a rock's
  clearance, 144-372 m deep. Inside the band no point is clear.
- Not chased: the next backdrop's ship engages through 6 waypoints every
  ~0.3 s while idle; unrelated, noted only.
- Shared fault tracked in 20261201-115652 (OPEN, not implemented here).

## Decision
- Owner (main), 2026-12-01: A, menu content only. Move all weave marks out
  of the seeded clearances, keep the loop and the 9 -> 0 wrap, keep NAV
  beacons on the builder marks.
- Current owner policy: the shipped rotation may show a partial course. No
  full lap, wrap before the cut, or timer change is required. Do not change
  the timer, camera or route in this reconciliation; reconsider waypoint
  placement only if the existing proof demonstrates a placement defect.

## Delivery
- `weave.rs`: marks keep their ring xz; y alternates +100 m (even, NAV
  beacons) and -1,050 m (odd), so each 1.44 km leg dives through the band.
  Each mark clears every rock by at least 77 m (offline check on the dump,
  `audit/vertical-clear-heights.txt`). Regenerated `menu_weave.content.ron`
  (mark heights, beacon heights, spawn); lint 0 errors, 0 warnings.
- Debug build, sandboxed Xvfb, lavapipe, render on, real controller. Each
  advance below is judged by the logged ship position against the mark.
- Shipped 150 s rotation (`weave-ship-1`): advances 0 -> 6 at +0, 31.9,
  60.9 (NAV-2: 202 m from mark 2), 90.6, 120.1, 141.6 s; each 202-212 m from
  its mark; one engage per leg, no re-engage churn. A lap does not fit the
  150 s rotation (about 30 s a leg); no shipped lap is claimed.
- Disposable copy, rotation 420 s (`weave-long-1`, asset copy outside the
  repo, not shipped): advances through 9, then 9 -> 0 at +298.4 s, 209 m
  from mark 9; 203-213 m from every mark; one engage per leg. The run ended
  before the tug was back at mark 0.
- Frames: the tug is in view near the high marks and on the back half of
  the loop (tracked 187-310 s in `weave-long-1`). At the front low marks
  (1, 3) it is below the frame or behind the bottom-left menu panels; no
  moving object found in the window at 31, 45 and 105 s of `weave-ship-1`.
- Old marks: all 10 buried 144-372 m deep (`audit/before-marks-clearance.txt`).
- Debug lines in `passive.rs`/`autopilot.rs` removed; both files match HEAD.

## Navigation result (separate from visibility)
- Fixed: the tug no longer stalls. Proven 0 -> 6 in the shipped rotation
  and 9 -> 0 in the extended copy. No full lap is claimed in either run.

## Historical visibility review (not authorization to change the camera)
- Main, 2026-12-01: the hidden low legs are not accepted as shipped motion
  (`weave-ship-1/weave-strip.jpg`).
- Camera model (pinhole, FOV 45, 1024x768, fit to 3 beacons within 1 px):
  under the current camera (0, 1,010, 3,380) m, 61% of the route is in open
  view; mark 3 is below the frame, mark 4 off the left edge, mark 0 behind
  the menu panel, mark 5 behind the cards.
- Proposal, model only, not rendered and not applied:
  `audit/camera-proposal.md`. One position literal in `weave.rs`; candidate
  (1,200, 1,900, 4,400) m gives 85% open view, nothing off-frame, at 0.7x
  draw size. The stale camera comment in `weave.rs` must change with it.
- Main, 2026-12-01: C approved as a candidate only, for one regen/lint and
  one rendered 150 s proof in a later gate slot; not accepted footage. The
  offline model also covers 1280x720 and the returning-player layout:
  off-window goes to 0 in all four, the left cards still hide marks 3 and 5
  in the fresh state. Proof and reject rules: `audit/camera-proposal.md`.

## Verification (existing evidence only)
- The 150 s runs reached NAV-2 with the real controller and continued until
  the normal cut. The archived #244 run reached NAV-2 at 54.9 s and mark 5
  at 129.0 s, with one GOTO engage per leg and arrivals 204-212 m from the
  marks (213.8 m gate). The old full-lap judge failed in that run; that
  historical result stands but no longer gates shipped playback.
- The timer-only 420 s #244 copy wrapped 9 -> 0 at 245.7 s and reached mark
  0 at 281.1 s, in order, at 203-213 m from each flown mark, with one GOTO
  engage per leg. This is placement and wrap evidence, not shipped footage.
  The independent `audit/after-long-timer-advances.txt` shows the wrap only.
- The generated patrol matches the builder's ten marks. Using the archived
  34-rock dump, every mark has positive clearance beyond the planner buffer
  (about 77-278 m). The proof does not identify a waypoint placement defect
  for the tested seeded scatter. It does not cover other layouts or seeds.
- #244's archived frame review found the tug below the window near mark 3
  and behind cards near mark 5 in the 150 s run. The original #244 frames
  are unavailable for fresh review. Candidate C was not rendered or accepted.
  The old candidate approval does not authorize work in this reconciliation.

## Done when
- Met: the real controller reaches NAV-2 and progresses without re-engage
  churn in the normal rotation; the menu audit findings are recorded; no
  shared AI change was made for the menu.
- Owner accepted the menu weave with the existing visibility limitation:
  low legs can be hidden behind or below the menu. No route, camera, timer,
  or full-lap follow-up is required for this closure.
