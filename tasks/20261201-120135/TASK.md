# Jobs pane: no head counts, no reward terms, stable detail order

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01 (relayed by main): the Jobs pane section heads show no
  numeric count: Available, Assigned and Goal.
- Keep the job's reward total. Remove the reward breakdown (Base, Goods or
  Cargo, Range, Threat) from the main UI: no expander, no admin report.
- Common detail fields keep one order and position whatever job kind is
  picked. Keep the compact stacked sections at their own height; no global
  grid redesign.
- The Available detail's Hand in line repeats what the pane already shows;
  remove it there. Assigned keeps its progress and actions.
- Unchanged: eligibility, starter fallback, accept, drop, paid refresh,
  hand-in, pins, expiry, economics, Show on map, row and verb `Name`s.
- Owner asks for a ship or map preview for a job target. Only a real,
  live, known body; never a hidden, future or unspawned target. A render
  change needs a proposal first.

## Decisions
- Main, 2026-12-01: preview option C for this task. No icon well (B), no
  Jobs renderer (A). Proposal A stays recorded below; its cost is
  UNMEASURED. A cannot show a future target, so it does not answer the
  owner's Available example.
- Main, 2026-12-01: drop the Distress line only on a board offer whose
  value is the generic `Caller` placeholder. A real caller name stays.
- Main, 2026-12-01: a changelog entry for the cleanup. Agent finding: the
  head counts and the term lines never shipped (v0.18.0 `jobs.rs` has no
  such heads), so the unreleased Jobs pane entry is revised in place, per
  the AGENTS.md rule to collapse pre-release revisions.

## Agent findings
- Head counts: `crates/nova_interface/src/jobs/page.rs:97`, `:116`, `:484`.
  `GoalView::paid` (`jobs.rs:742`) feeds only the Goal head.
- Breakdown: `reward_term_rows` (`jobs.rs:552`), used at `jobs.rs:1363`.
- Kind lines come before the common lines (`jobs.rs:1311-1350`) and vary
  from 1 to 3 lines plus `You have`, so Sector, Hand in at, Reward and From
  move per kind.
- `Job::target` is always the poster (`nova_gameplay/src/jobs.rs:1330`), so
  `Hand in at` and `From` name the same body; on a board offer both repeat
  the Available head's Board tag.
- The Distress line reads `Answer | Caller`, a placeholder, for a board
  offer (`jobs.rs:470`); the Escort line reads `Escort | Hauler` always.
  Possible source of the owner's "answer color" remark; unconfirmed.
- Map pick camera (`map/picture.rs`) lives under the Map scene root and
  exists only while the Map scene stands (`map/scene.rs:169`). A Jobs
  preview needs its own camera and image target: a render change.

## Delivery
1. Section heads pass an empty count; delete `GoalView::paid`.
2. Delete `reward_term_rows` and its unit test.
3. Detail order for every kind: Reward, Sector, From, Hand in at (held
   only), then the kind's own lines.
4. Update `jobs_sandbox`, `job_board_sandbox`, `system_station_jobs`
   assertions, the module doc and the wiki Jobs section.
5. Preview: proposal only, DEFERRED until the owner approves.

## Status (OPEN, checked 2026-12-01; owner closes)
- Before: section heads read `Available 3`, `Assigned 1`, `Goal 1 / 3`.
  The detail listed Base, Goods or Cargo, Range and Threat under the
  total, and the line order changed with the kind. An Available detail
  had `Hand in at`, the same station as `From`. A board Distress offer
  read `Answer | Caller`.
- After: no head count. The detail shows the total only, then Sector,
  From, `Hand in at` (held jobs only), then the kind's own lines. A
  board Distress offer has no Answer line. Rows, hovers, verbs, pins,
  expiry, economics, IDs and colors are not changed.
- Passed: `cargo check -p nova_interface --tests`; `cargo test -p
  nova_interface --lib jobs::` (28); `cargo clippy -p nova_interface
  --tests` (no Jobs warnings); rustfmt check on the changed files.
- Passed at 1920x1080 scale 1.0: `jobs_sandbox` (16 PASS lines),
  `job_board_sandbox` (default and bounty_hunter roles, cycle complete).
  `system_station_jobs` passes the board, refused row, detail and
  accept steps, then stalls at "let the chart key up": it waits for a
  `JOB-1` chart text and `MapChartMarkJOB-1` that the Map rework
  removed. Unrelated Map fixture failure; Map is not changed in this
  lane.
- OPEN until main reviews the 1920x1080 frames. Main may ask for
  Neutralize or held Escort detail proof.
- Frames (1920x1080 scale 1.0, inspected), under /tmp/nova-jobs-ui/runs/:
  - Heads, held Procure: `jobs-1080-100/shots/jobs-phosphor.png`.
  - Held board Distress: `jobs-1080-100/shots/jobs-rescue-done-hardware.png`.
  - Goal step: `jobs-1080-100/shots/jobs-icons-disabled-phosphor.png`.
  - Procure offer: `station-1080-100/shots/station-jobs-detail.png`.
  - Escort offer: `station-1080-100/shots/station-jobs-board.png`.
  - Supply offer, Distress offer, held Supply:
    `board-1080-100/shots/sandbox-jobs-detail-1.png`,
    `sandbox-jobs-detail-2.png`, `sandbox-jobs-held.png`.
  - Recover offer, Neutralize row:
    `board-bounty-1080-100/shots/sandbox-jobs-starter.png`.
- #189 (owner-authorized 2026-12-01): the detail's `Where to get it`
  head showed the source count (`WHERE TO GET IT 2`); it now reads no
  count. Source rows and their stock and short figures stay. Audit of
  every Jobs head (`jobs/page.rs` 94, 111, 476, 631, 645, 660, 707): no
  other head count; 645 and 707 show the `JOB-n` / `GOAL-n` code, an ID.
  The summary detail's `Available N` / `Assigned N` are values, kept.
  `jobs_sandbox` asserts the detail's one head count reads empty (PASS).
  Frame: `jobs-189-1080-100/shots/jobs-phosphor.png` replaces
  `jobs-1080-100/shots/jobs-phosphor.png`.
- Held Neutralize and held Recover details (#162): `job_board_sandbox`,
  `NOVA_SANDBOX_ROLE=bounty_hunter`, pinned seed; the walk accepts the
  starter board's own-target jobs with `JobAcceptCommand` and picks the
  Assigned row by name. Frames:
  `board-bounty-189-1080-100/shots/sandbox-jobs-held-neutralize.png`,
  `sandbox-jobs-held-recovery.png`.
- Neutralize offer detail (#162): the same bounty_hunter walk picks the
  starter board's Neutralize row by name before any accept and waits for
  a detail Neutralize line. Frame:
  `board-bounty-162-1080-100/shots/sandbox-jobs-offer-neutralize.png`.
- Held Escort detail (#162): `escort_job_sandbox`, band `start`, military
  start, its existing staging: the poster's market civilization is
  disclosed fixture state, and the escort is accepted with
  `JobAcceptCommand`, the Accept button's message. New walk steps, docked
  at the poster before the undock: the interface key, the Jobs tab by
  harness pointer click, the Assigned row by `Activate` (not a pointer
  click), then the interface key again. The walk waits for Escort, Hand
  in at, Cargo and Raiders in the detail. Frame:
  `escort-162-1080-100/shots/escort-job-sandbox-detail-start.png`.
- Limits: a title that wraps
  its kind tag to a second line moves the common lines down one line
  (held Recover frame); their order holds.
  A held board Distress keeps `Answer | Caller` (decision). 720 frames
  are diagnostic only.
- Deferred finding (owner 2026-12-01: keep in this task, no new task,
  no fix in this lane, no more 720p captures). A real inaccessible-action
  defect, not cosmetic, and not caused by this change: at 1280x720 scale
  1.5 the Jobs table is clipped (`page_panel(Val::Auto, Overflow::clip())`,
  vertical scroll only). The Job column collapses and Ship needs and the
  Accept and Drop icons are off the panel with no way to scroll to them.
  Fixed columns are 632 px of about 590 logical px. Frame:
  `station-720-150/shots/station-jobs-board.png`.

## Preview proposal (not approved, not built)
- A: a Jobs pick camera, a still render like the Map's, for a held job
  only, of its `located_body()` while that body is live and
  `InsetZoomable`. Reuses `inset_camera_pose`, `zoomable_framing_radius`,
  `INSET_CLEAR_COLOR`, `new_render_target_image` and `image_well`. Needs a
  new component, camera spawn and system. No picture for an offer, a
  Procure or a goal step. Render target 672 x 336 as the Map's.
- B: kind icon in an image well, no camera. C: no preview (chosen).
- The cost of A is unmeasured: "one render per pick change" is read from
  the Map's source, not proven as one GPU frame.
- No preview of any kind is built, rendered or captured for Jobs. No
  frame shows a held-ship render.

## Verification
- `nova_interface` jobs unit tests; the three Jobs examples under Xvfb at
  1280x720 scale 1.5 and 1920x1080 scale 1.0; frames inspected.

## Done when
- No section head count; reward total in rows, hover and detail; no
  breakdown line; common lines stand in one order for Procure, Escort,
  Distress, Neutralize offered and held; Available detail has no Hand in
  at line; examples pass.

## Closure (2026-12-02)
Closed on owner acceptance and fresh preserved evidence from an isolated
gate (Xvfb :131, WAYLAND_DISPLAY unset, disposable XDG, no X0 connection in
any run). Evidence: `/tmp/claude-1000/nova-jobs-stations/runs/`.
- Before: `jobs-before/run.log` stalls at `station jobs: let the chart key
  up` (240.2 s): the Map wait read stale JOB-1 text.
- Change: `examples/systems/system_station_jobs.rs` assertion update only.
  Claim 3 selects the job mark `MapChartMarkJOBS (x, y, z)`, asserts it is
  the only selected label, the Map panel head reads the cell, and the panel
  lists `JOB-1  <title>` as Assigned. The Map Reward check is gone: the job
  mark panel shows no reward. Claim 6 reads the held row as
  `<code>  <title>`; claim 8 refuses the bare title and the coded row.
- After: `jobs-after/run.log` exit 0, cycle complete; claim 3 selects
  `MapChartMarkJOBS (0, -1, 0)` with `JOB-1  Bring 8 Repair kit` Assigned;
  hand-in paid 1490 cr; thaw and renew pass. Frames: board, detail, map,
  refused, renewed. `jobs-after-1-claim6` is the kept failed first try.
- Done when: head counts, reward placement, no breakdown, common order and
  no Hand in at on an offer read in the fresh frames; examples pass.
Limits:
- The 720 clipping defect stays deferred and has no capture.
- The earlier representative frames (Neutralize, held) were deleted; they
  exist only as the notes above. This gate does not restore them.
