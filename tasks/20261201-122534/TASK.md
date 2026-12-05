# Research page: two-axis diagram, queue overlay, station detail

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01 (Research page polish):
  - Keep the current diagram scale, node positions and the station select
    mostly as they are. No zoom, no new renderer, no shrink-to-fit.
  - The diagram pans on both axes for larger future trees. Consider drag
    pan by existing conventions, with a click-vs-drag threshold; no click
    leak, clear input ownership.
  - The queue is a bottom-anchored overlay over the diagram: wraps left to
    right, then the next row; grows upward to at most half the usable pane,
    then scrolls inside. It never pushes, resizes or reflows the diagram;
    the diagram pans under it so a hidden node stays reachable. The
    overlay's real rect is opaque and blocks input; empty area outside it
    does not block the canvas. Distinct from the Inventory Craft queue.
  - The queue is finite (tree node count); no new limit. At 0 queued: no
    count and no empty half panel; keep the minimum existing affordance and
    the queue actions.
  - Station detail with no node picked: name head with the tier at the
    right; keep Bonuses; remove Done, the Queue count and the duplicate
    Time summary.
  - Ownership badge: audit statuses; hide only a clearly redundant Owned;
    no mislabel, no change to ownership gating.
  - Packs: Inventory style icon, have count (0 too), queued need, short in
    red; real planner stock of the known station; consumption unchanged.
  - Keep the picked node's detail (name, cost, needs, unlocks).
  - Select: name + tier, no done counter.
- Proof at 1920x1080, UI scale 1.0; a bigger tree fixture with valid
  IDs, disposable, no new content. No schema change, no new permanent test
  without approval.

## Decisions
- Main, 2026-12-01: drag pan with a 6 logical px threshold; past it the
  press pans and the release selects nothing; no leak to game controls.
  No new zoom or input binding.
- The canvas gets trailing bottom clearance equal to the measured queue
  overlay height; node coordinates, scale and initial position stay; no
  re-centring when the queue height changes.
- The overlay caps at half the diagram pane's own usable height, then
  scrolls inside. A wheel over the overlay never also pans the tree.
- Zero queued: hide the overlay.
- Mechanical cleanup approved: select "name tier"; station detail head
  with the tier at the right, no Owned tag, no Done/Queue/Time; Packs with
  category icon, no heading count; queue "Work time" with the tooltip.
- All writes wait for the build freeze to lift.

## Verification (owner, 2026-12-01)
- Screenshots: full, readable 1920x1080 at UI scale 1.0 only; no 720p.
- Map each frame to a requested difference; keep before/after frames
  (outside git). Passing tests alone never close an outcome.
- Larger disposable tree fixture with valid IDs; pan both axes, queue
  overlay at 0 / few / many rows, drag vs click.

## Done when
- The diagram pans both ways at default scale; the queue overlay sits over
  its bottom edge as above; the station detail and Packs read as above.

## Findings (2026-12-01)
- A width-0 clearance node is left out of the tree's scroll range; the
  clearance spans the viewport width. Proof: tree max y 242 -> 295 px with a
  53 px overlay.
- The queue scroll node lays its wrap row out as a column; as a row the
  wrap row stretched to the node and never scrolled.
- `bevy_ui_widgets` Button stops `DragEnd` at a node chip
  (`button.rs:115-121`), so a pan that starts on a chip never reached the
  tree's observer and blocked every later pick. The drag-end reset observes
  every drag end and acts only on the end of the drag that started in the
  tree (`ResearchTreeDrag.from`, the pressed node). An unrelated drag end
  mid-pan leaves the pan exact at (360, 240); without the guard it jumps to
  (540, 360).
- During a pan with weapons forced hot and mouse motion fed: no section
  fire input, no camera turn, the interface stays up. The camera check
  fails in flight (control); the fire check could not be shown to fail
  because the docked ship's safety re-engages.
- The base tree (24 nodes) fits 1920x1080 without a pan; the proof grows it
  by 186 disposable nodes (12 chains of 15 T2, 6 chained T3).

## Closure (2026-12-03)
Closed on owner approval of the measured proof. Gate: Xvfb :131,
WAYLAND_DISPLAY unset, disposable XDG, no X0 connection in any run.
Evidence: `/tmp/claude-1000/nova-243/` (README.md, fix/AUDIT-249-250.md).
No Research source change in this batch; the source under test was
already in the working tree (research/mod.rs a9410674...).
- runs/research-3 (1920x1080 UI scale 1.0, 186 disposable nodes, 210 in
  all): B1 wheel pans y and Shift wheel pans x to the max (3712, 142); B2
  a 3 px press picks, a 40 px drag pans (-40, -40) and picks nothing; B3
  0 queued: no overlay, clearance 0; B4 3 queued: overlay on the area
  bottom 1038, h 79, clearance 79; B5 186 queued: overlay h 464 = half the
  area, rows scroll (max 707), a wheel over it scrolls it to its end and
  the tree stays at (3672, 102); B6 the lowest chip sits above the
  overlay top. B7 station detail reads HOME, T1, Bonuses, Packs with have
  5 (short) and 0; no Owned, Done, Queue or Time.
  Frames: research-q0, -panned, -qfew, -qmany, -overlay-end, -bottom,
  -station.
- Wheel ownership (#250): runs/real-2, real X input by xdotool, no
  autopilot: 10 trials with the move and the wheel in one frame; 7
  effective directional movements (4 entering, 3 leaving), the last three
  responses clamped. No leakage observed; not every trial scrolled.
  runs/harness-1: the autopilot's same-frame move and notch reach picking
  one frame late (wrong owner 4/4 both ways); one frame lead or a rest
  gives the right owner. Closed as a bounded harness-input diagnosis, not
  exhaustive real-input correctness. No production routing change.
Limits:
- No before run in this batch: frames from before the Research change are
  references only (nova-ui-followups), not matched proof.
- 1920x1080 scale 1.0 only, as the Verification asks.
- The proof walk is a disposable copy edit; wheel beats lead the pointer
  one frame before each notch.
- B6 checks vertical reach only; horizontal reach is B1.
