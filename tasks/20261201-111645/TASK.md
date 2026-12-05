# Ships: Idle hides the Ore select

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01: the Idle assignment must NOT show the Ore selection.

## Agent findings
- `crates/nova_interface/src/ships/view.rs:962`: the Ore choice builds
  while the job is Mine or Idle; `ships/detail.rs:463` spawns it.
- Added in 0550cb71f: `StationLedgerCommand::Ore` sets the kept ore and
  puts the worker on Mine. Under Idle the select is how a player picks an
  ore and starts Mine.
- Risk: Mine is off while no rock of the kept ore is in reach
  (`job_options`, view.rs:999). With Ore hidden under Idle, such a worker
  cannot change its ore from Idle.
- Docs: `web/src/wiki/interface.md:280` ("a ship on Mine or ...").

## Decisions
- Owner 2026-12-01: Ore never shows under Idle. No hide-only dead end:
  a UI-only Mine draft. Mine is clickable while no rock of the kept ore is
  in reach but a rock of another ore is; it sends no command, keeps the
  current job lit and shows the Ore select. An Ore pick sends the existing
  `StationLedgerCommand::Ore`, which validates again. The draft lives in
  `ShipsRuntime::mine_draft` (never saved) and ends on pane reopen, pick
  change, ship gone, job taken, kept ore back, no ore left or an Ore pick.

## Delivery (source, unchecked until the cargo gate opens)
- `crates/nova_interface/src/ships/{mod,view,detail}.rs`:
  `ShipRow::mine_draftable`, `DetailView::mine_draft`.
- `miner_ore_sandbox` steps 3-5: no Ore on Idle; before/after PASS lines
  for the former dead end; `keptore-draft` shot. Wiki and README row.

## Done when
- A station ship on Idle shows no Ore select; Mine still shows it.

## Verification (2026-12-01, HEAD 8edac0709 + dirty tree)
- Walk `miner_ore_sandbox`: "PASS no Ore row shows on Patrol", "PASS Idle
  keeps Iron ore on the books with no Ore row", "PASS before the draft ...
  Idle with no Ore row and Mine is on", "PASS the Mine draft shows Ore on
  Iron ore and the run stays Idle", "PASS after the draft: the Carbon ore
  pick puts the Lighter on Mine". Frames keptore-gone / keptore-draft
  inspected. Artifacts: /tmp/nova-priority-production/walks/miner_ore_sandbox.

## Follow-up: Mine draft label (approved 2026-12-01, held by the UI freeze)
- Finding: in the verified draft frame (keptore-draft) Idle stays lit and
  only the Ore row shows the draft; Mine has no mark.
- Decision (owner): keep the true Idle state; light Mine as the pending
  pick with the hint "Choose ore" saying no order starts until an ore is
  picked; raise no command before the pick; UI only.
- Scratch patch, not applied (single cue: silent drop on a Job command click):
  `/tmp/nova-priority-production/scratch/mine-draft-label.patch`. In a
  draft Mine gets `Selected` + `Tooltip(MINE_DRAFT_HINT)`; the own job
  is unlit and a click on it drops the draft with no command; another job
  raises its Job and drops the draft. The table row keeps the job.
- Verify after the freeze: miner_ore_sandbox draft step (Mine lit + hint,
  row Idle, books unchanged), Idle drops the draft, Mine again, then the
  Carbon ore pick commits Mine.
- Status: PENDING until the cancel, reselect and commit walk passes. Owner:
  apply as written once the freeze lifts; the hint text is approved; keep
  the prelude export only because the example imports it.
- Applied 2026-12-01 (ships/detail.rs, ships/mod.rs, wiki by hand). Walk
  miner_ore_sandbox exit 0: "PASS the Mine draft shows Ore on Iron ore and
  the run stays Idle" (Mine lit, hint, row Idle), "PASS Idle drops the draft
  with the books on Idle and Iron ore", "PASS after the draft: the Carbon
  ore pick puts the Lighter on Mine". Frame keptore-draft-hardware.png
  shows Mine lit and the hint. Review note: while the pointer rests on
  Mine, the hint panel covers the Ore select below it.
- Overlap, separate follow-up queued by main (not this task's gate): in
  walks/miner_ore_sandbox/capture/keptore-draft-hardware.png (1920x1080)
  the hovered Mine option (about x 1546-1590, y 326-346) shows its hint
  panel under it at about x 1546-1786, y 350-390. The panel covers the Ore
  row (label "Ore" and the select at about y 357-378) while the pointer
  stays on Mine. The frames are kept in /tmp/nova-priority-production/walks.
- #195 applied 2026-12-01, owner option A (ships/detail.rs, example, README,
  wiki). In a draft Mine is `Selected` with no tooltip; the Ore row label
  reads `Choose ore` and carries `MINE_DRAFT_HINT` on a hoverable wrapper
  that spans the row height; outside a draft it reads `Ore` with no hint.
  Commands and the Idle state are unchanged. Walk miner_ore_sandbox exit 0
  (1920x1080, UiScale 1.0, isolated Xvfb, owner settings.ron unchanged):
  "PASS the Choose ore hint hangs under the Ore select: hint y 384-425,
  select y 356-380", "PASS no hint covers the open Ore list" (real click on
  the select), "PASS after the draft: the Carbon ore pick puts the Lighter
  on Mine". Before/after frames:
  /tmp/nova-priority-production/i195/{before,after}; keptore-hint.png and
  keptore-open.png show the hint under the select and the open list clear.
