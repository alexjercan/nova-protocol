# Make SOS noticeable and simplify repair and lost-section recovery

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

Reference: issue #469 (owner number). The bounded #472 slice (pending
Rebuild jobs on the shared craft queue) is implemented in the working tree,
not committed. See "Approved rules (#472)" and "Open choices (#472)". The owner design for #469 replaces the A/B board proposal of #462.
`gh issue view` does not resolve these numbers in this repository.

Mocks (open from this checkout; they load Iosevka from `../../assets/fonts`):

- HUD and SOS flow: [sos-hud-led.html](sos-hud-led.html)
- Hull pane recovery: [sos-recovery-led.html](sos-recovery-led.html)

Each page has a MOCK FIXTURE drawer (bottom right) and notes under the
screen. Blue dashed tags mark current behavior, magenta proposed behavior,
yellow an open decision. Proof is in [proof/](proof/).

## User facts

- SOS must be more noticeable. Repair and lost-section recovery must be
  simpler. Concise stock game copy: no shortcut or gesture copy, no text that
  repeats a chip.
- Recovery uses the existing Inventory craft queue. Missing craftable parts
  join the same In progress queue. There is no second parts queue.
- Show a job that needs held, already queued and uncraftable parts. Avoid
  double queueing. Tell waiting for parts apart from waiting for a valid
  location.

## Approved decisions (owner, #469)

Hull pane:

- Keep the full Hull ship view and the ordinary side detail. No lower board,
  no damaged or missing list, no count summary.
- Select sections on the hull. Pristine (100%) green, under 100% yellow,
  critical red. Missing sections are black selectable silhouettes with enough
  contrast.
- Detail order: action first, then the recipe, then Craft and Raw as in the
  approved Inventory and the Hull Catalogue, then the queue.
- Recipe tiles for Repair and Rebuild use the Inventory and Catalogue tile:
  the required count (`x3`) only. Normal when held, yellow for a craftable
  shortage (craft or queued output), red for an uncraftable shortage. Held,
  queued, craft and missing counts go in the hover.
- A missing section offers Rebuild and Remove. Remove gives no refund and only
  releases the pending footprint.
- Repair runs on board from repair packs and is timed. Rebuild is
  station-only and instant when the parts are held.
- Short but craftable: queue only the deficit, after held parts and output
  already queued. Repair or Rebuild then runs by itself when its inputs and
  conditions are met. Model blocked and no-service states. Waiting for parts
  is apart from waiting for a valid station.
- One shared craft queue, at the foot of the detail. No queue at the top of
  the HUD.

Distress and HUD:

- Distress block: red accent, one total with the bill on hover, a large
  full-width Call SOS. No missing list, no full bill.
- A subtle lost-section sound (proposal; documented only, not played or
  verified in the mock).
- A neutralized / SOS cue on the speed chip, and an objective-style
  `CALL SOS` at the top.
- No automatic broadcast: the player sends the call.

## Approved rules (#472)

Owner approvals, 2026-12-07 and 2026-12-08:

- Soft claims in strict press order (`claim_parts`,
  `crates/nova_ship/src/sections/repair_jobs.rs`): each job takes held
  units, then its own labeled top steps' output, then any other step's
  unowed output. Nothing is reserved; `free_hold` is the hold less every
  held claim.
- One ordered input stream: Repair and Rebuild presses are one
  `SectionRecoveryCommand` stream, applied in write order with a flush
  after each press (`apply_hull_recovery_commands`,
  `crates/nova_interface/src/hull/recovery.rs`).
- Immediate payable Rebuild: when the free hold and the station's stock
  pay, Rebuild is instant, with no job and no craft.
- Only a missing-parts refusal starts a pending job. The press queues only
  the deficit after the job's claim and the station's stock, labels the top
  steps with the section id, and takes inputs and fees at press time.
- Planner refusal is visible and changes nothing: deny cue, no job, no
  step, no payment. The card gate uses the same planner and shows Disabled.
- Execution-time revalidation (`rebuild_pending_sections`): dock, Rebuild
  service, build list, lost section, mount and payment from the job's held
  claim plus live station stock. First passing job in press order; one a
  frame; labels clear on completion.
- Executor location (owner, 2026-12-08, option B): `nova_ship` owns the
  shared Rebuild rules in `crates/nova_ship/src/sections/station_rebuild.rs`:
  `RebuildSite` / `ResolvedRebuildSite` (resolve, `plan`, `rebuild`),
  `docked_site`, `site_offers`, `pay_at_site`, `SiteHolds`, `claimed_hold`
  and `rebuild_pending_sections`. The Rebuild press, the Rebuild card and
  the executor use `RebuildSite`; `StationSite` (general site, fitting,
  codes, refit, delete) stays in `nova_interface` and calls `docked_site`,
  `site_offers` and, for Add, `pay_at_site`. `SpaceshipSectionPlugin`
  registers the executor once in `Update` after `RepairJobSystems` and
  `CraftJobSystems`; `HullPaneSystems` orders
  `apply_hull_recovery_commands` before it and
  `apply_hull_lost_remove_commands` after it. Evidence (disposable, deleted;
  logs in `/tmp/claude-1000/472-proof/`):
  - `nova_scenario_executor.log`, real spaceship and section plugins, no
    interface crate: an eligible job rebuilds once, pays once (500 -> 490
    cr, station 1000 -> 1010, one `Rebuilt` report, one request) and nothing
    moves for 5 more frames; no Rebuild service, one Panel short and 5 cr
    short each leave job, queue, hold and credits equal for 6 frames, then
    rebuild once the cause is fixed; a craft that makes the last Panel
    rebuilds in the same frame; the executor runs after Repair and Craft
    and has no unordered conflict with them.
  - `nova_core_full_app.log`: the headless app with the interface plugin
    builds and runs; the executor is registered once, after Repair and
    Craft.
  - `s123_before.txt` = `s123_after.txt`: the Hull press proofs (instant,
    pending then rebuilt, mixed press order) print the same books.
  - Remaining unordered: the executor against `use_consumables`
    (ShipInventory, ShipRepairJobs) and two unnamed `Update` systems (one on
    ShipInventory). Before the move it had no order against these, nor
    against Repair and Craft.
- Cancel of a rebuild job: its own steps rank last; a labeled group another
  job claims is relabeled to it; other groups leave with held inputs back,
  never fees; refused when the refund does not fit.
- Persisted: `SavedRepairWorkType::Rebuild` and `CraftQueueStep.job`.
  Strict refusal of incompatible v0.19 dev saves, no rewrite.
- Unchanged: field Repair, ordinary Inventory Cancel, no-station SOS
  fallback (#471).
- SOS answer overlap (owner, 2026-12-08): the answer rebuilds the section
  and, in the same exclusive step after the bill and before the rebuild
  request (`take_the_bill_and_rebuild`,
  `crates/nova_world_base/src/rescue.rs`), ends that section's pending
  Rebuild job and clears only its labels; its unfinished crafts stay as
  plain crafts. A refused or docked-ended call changes nothing. Other jobs
  and labels, station search and Remove are unchanged. The bill is planned
  from the free hold, so parts the ended job held stay in the hold.
- Lost-section Remove with a pending Rebuild (owner, 2026-12-08): Remove
  cancels the job by the recovery Cancel rule (`plan_rebuild_cancel`,
  `RebuildCancel::apply`, `crates/nova_ship/src/sections/repair_jobs.rs`):
  groups another job claims relabel, the rest leave, inputs refunded, never
  fees; Inventory orders stay. The panel gate and
  `apply_hull_lost_remove_commands` each preflight the cancel; a refused
  cancel is the refusal `LostSectionRemoveRefusalType::RebuildRefund
  { free_g, need_g }` with the live Remove hold tooltip `Hold: X free / Y`,
  and nothing changes, a stale Ready gate included.
  `remove_lost_design_section` cancels and drops the section in one
  observer step; a cancel it finds refused keeps everything, no panic. Live
  Remove, SOS fallback and Inventory Cancel unchanged.

## Open choices (#472)

Each needs an owner decision before release.

1. Wait words on the In progress row (today `Rebuild`, empty bar, `-`).
2. Whether short credits at execution is a wait (today it waits).

Paths traced that keep links valid with no new rule (the job waits; Cancel
recovers): undock, station without Rebuild or without the part, station
death, live delete or strip of the mount, credits short, ship swap (jobs and
queue stay on the hull), sold or used claimed items, Inventory Cancel of a
labeled step. A destroyed ship drops everything; Load checks every link.

## Agent findings

Current code:

- Stranded: no working thruster (unless the design has none), no working
  flight computer, or no free working docking port
  (`crates/nova_gameplay/src/rescue.rs:59`). The offer is only the Distress
  block in TAB Hull (`crates/nova_interface/src/hull/rescue.rs:84`). The Fee
  row shows the whole bill (`hull/rescue.rs:200`). `NO STATION` shows only
  after a press (`hull/rescue.rs:292`). The call runs 20 game seconds; TAB and
  pause hold it.
- Bill: 200 cr fee plus each chain recipe's credits plus parts the hold
  lacks at reference ask (`rescue.rs:125`). Parts other jobs hold back are not
  free (`crates/nova_ship/src/sections/rescue_call.rs:200`). The answer
  cancels field rebuilds of chain sections
  (`crates/nova_world_base/src/rescue.rs`).
- Craft queue (`crates/nova_ship/src/sections/craft_job.rs`): inputs leave
  at Craft; only the front step runs; Cancel takes a top step and its
  feeders and refunds items, never credits. Rows show `Waiting`, or `Dock`
  for a station step away from a Craft station
  (`crates/nova_interface/src/craft.rs:428`).
- Hull Catalogue Craft block (`hull/catalogue.rs:1308`) and Raw table
  (`craft.rs:1957`: Need, Storage, Craft, Missing). Catalogue Craft queues
  only missing parts; queued output keeps a part from being queued twice.
- Section status: critical at or under 25%, degraded at or under 70%
  (`crates/nova_interface/src/hull/sections.rs:316`). Lost sections are not
  drawn in the Hull view today; they are picked from the Missing table
  (`hull/rebuild.rs:1`).
- Repair spends Hull plates: 20 health and 4 s each
  (`crates/nova_gameplay/src/inventory.rs:1749`). There is no repair pack
  item for the Hull pane; Repair kit is a separate consumable.
- Rebuild today: undocked a field job; docked at a Rebuild station instant,
  recipe credits plus missing parts at the station's ask. Lost mount: `NO
  MOUNT` (`hull/rebuild.rs:540`).
- Speed chip marks: `AP`, `DK` (`crates/nova_hud/src/flight_status.rs:175`).
  A held objective chip leads with the interface key
  (`crates/nova_hud/src/objective_stack.rs:18`). The player ship's
  `NeutralizedMarker` (`crates/nova_gameplay/src/integrity/neutralize.rs:72`)
  follows a combat rule, not the stranded rule.
- A section blowing up plays the Explosion category
  (`crates/nova_sound/src/category.rs:41`). No notice names a lost section.

Mock model (proposed behavior as built, not code):

- Claims run in queue order: each waiting job takes held parts first, then
  queued output. A press counts the free remainder and queues only the
  deficit; inputs leave the hold at queue time.
- Wait chips, in order: `Parts`, `No mount`, `Dock` (parts held, not at a
  station), `No service` (docked where Rebuild is not offered).
- At a valid dock, waiting rebuilds complete at once, a mount first, then the
  section on it.
- A job's crafts are its feeders: no own Cancel. Cancel on the job removes
  its unfinished crafts and refunds their inputs.
- Remove refuses a section that another section in the design mounts on.
  Removing the last thruster clears `NO DRIVE` under today's rule.

Fixture: lost `DOCK-1` (mount `HULL-2`), `HULL-4` (mount `HULL-3`), `TRB-1`
(mount `HULL-4`); `HULL-3` 40%, `CTRL-1` 85%, `PDC-1` 20% (red). Hold: Hull
plate 1, Frame 2, Iron plate 3, Ceramic 2, Graphite 1. An Inventory order
Panel x2 is queued. Balance 1,240 cr. Bill 200 + 412 + 164 + 339 = 1,115 cr.
`DOCK-1` needs a held Frame, a queued Panel and two uncraftable Mechanisms.

## Open

Each needs an owner decision.

1. Red cutoff. The mock uses today's critical status (25% or less).
2. Repair pack: today's Hull plate, or a new pack item.
3. Remove of a section that another section mounts on, and whether Remove
   needs a confirm or a dock.
4. Reservation: claims in queue order and not held for one job (mock), or
   reserved output per job. Whether an Inventory order's output may be
   counted by a job.
5. Cancel and refunds: what Cancel on a job does to finished feeder output;
   what Remove does to a pending job's crafts; a refund that does not fit the
   hold.
6. Revalidation: recheck mount, station service, research for ship recipes
   and credits when the job starts; what happens when a check fails late.
7. Wait chip words and order: `Parts`, `No mount`, `Dock`, `No service`.
8. Repair start: all plates first (mock), or part repair with the plates
   held.
9. Rebuild price at a station: today's recipe credits (mock), and whether the
   station may sell short parts.
10. SOS answer and pending chain jobs: the mock drops the job and keeps its
    crafts as plain crafts.
11. Speed chip mark word (`SOS` in the mock) and trigger: the stranded rule
    or the neutralized rule.
12. SOS objective words while calling and with no station in range.
13. Lost-section sound: category, loudness, repeat limit.
14. Stranded with no station in range now has no field rebuild: which
    fallback the player gets.

## Delivery

Planned after the open items. Expected blast radius (unverified):
`crates/nova_interface/src/hull/{scene,panel,rebuild,repair_jobs,rescue,mod}.rs`,
`crates/nova_interface/src/craft.rs` (shared queue rows),
`crates/nova_ship/src/sections/craft_job.rs` (job entries in the queue),
`crates/nova_gameplay/src/inventory.rs` (field rebuild removed, station-only
rebuild), `crates/nova_hud` (speed chip mark, objective, sound cue), wiki
pages for Hull and SOS, `CHANGELOG.md`.

## Verification

- Mock proof (design only): `proof/drive.mjs` drives both pages in isolated
  headless Chromium over CDP at 1920x1080, with no display and its own
  profile. `proof/results.txt`: 59 of 59 checks pass. They cover the tones,
  the Distress total and hover bill, the recipe tiles and their hover, the
  held / queued / uncraftable job, deficit-only queueing with no double queue,
  `Parts`, `No mount`, `Dock` and `No service` waits, rebuilds at a valid
  dock, instant rebuild with held parts, Cancel refunds, Remove and its open
  refusal, the SOS answer, `NO STATION` before a press, the HUD SOS cue,
  objective and flow, and no page errors.
- Frames in `proof/` were inspected at 1920x1080.
- Game acceptance (2026-12-08, working tree on `6fafd8d14`): isolated
  `xvfb-run -a` at 1920x1080x24, UI scale 1, base-only sandbox; frames and
  logs in `/tmp/claude-1000/473-xvfb/`. `sos_rescue_sandbox`: Distress block
  with `SOS 20 s`, bar and Cancel; answered, paid 1,155 cr, docked, balance
  645 cr. `field_repair_sandbox`: `DOCK-1` selected as `Missing`, no
  Rebuild, Remove disabled; `HULL-1` `Damaged 40%` with a Repair row.
  `speed_chip_sandbox`: red Rescue icon on the chip, from a staged call on a
  ship that is not stranded. A disposable driver (`/tmp`, one temporary
  manifest entry, removed; manifest hash and diff equal to the start) shot
  the rest. Stranded flight HUD, call at 0.2 s: chip `0.0 m/s` with a full
  red SOS ring, no mark word. Pending Rebuild (station stock of Frame and
  Mechanism removed, raw inputs held): the press queued the Frame and
  Mechanism crafts labeled `pdc_a` (4 cr fees); the row reads `PDC-1
  Rebuild`, empty bar, `-`, Cancel; docked chip `DK` with a job icon. On
  completion: one 100 cr Rebuild payment, one `onrebuilt`, no job, no
  queue, empty hold, row gone, `PDC-1` live.
- Pending card fix (owner, 2026-12-08): while a section's Rebuild job is
  pending, its card counted needs against the free hold, which excludes the
  job's own claim, and showed Mechanism x2 red and a Craft chain from ore
  for parts already held or queued. Now `rebuild_card_view` counts the job's
  held claim (`held_claims`, as the executor) and its queued claim
  (`CardPlanner::job_queued`, `claim_parts`), never station stock, with
  craft 0, and hides Craft and Raw only while that job is pending.
  Nonpending cards, wait copy, gates, SOS and payment are unchanged.
  Choice: held from `held_claims` so the card and the executor read one
  claim. Evidence (same fixture, isolated 1920x1080, scale 1;
  `/tmp/claude-1000/473-xvfb/report/index.html`): before press `Frame Have 0
  Craft 1`, `Mechanism Have 1 Craft 1`, `Panel Have 7` with Craft and Raw;
  pending `Frame Have 0 Queued 1`, `Mechanism Have 1 Queued 1`, `Panel
  Have 1`, no Craft or Raw; held Panel sold `Panel Have 0 Missing 1` red;
  Panel back, completion: one 100 cr Rebuild, row gone. `cargo test -p
  nova_interface --lib hull`: 71 passed.
- CALL SOS objective (owner, 2026-12-08): implemented. `CallSosObjective`
  (`crates/nova_hud/src/objective_stack.rs`) puts one red held `CALL SOS`
  chip, led by the interface keycap, on top of the objective stack.
  `show_call_sos_objective` sets it by `rescue_offer`
  (`crates/nova_interface/src/hull/rescue.rs`), the one rule the Distress
  offer also uses: open world, no call, no berth, `rescue_quote`. While it
  shows, `toggle_interface` (`crates/nova_interface/src/pane.rs`) opens the
  Hull pane. It is not a `GameObjectives` entry, never reads and places no
  call; it hides during a call and once docked, berthed or not stranded.
  Choice: the mock clicks the chip, but in flight the cursor is locked
  (`crates/nova_menu/src/pause.rs:370`) and HUD chips ignore the pointer, so
  the chip's own interface key is the route, as the mock's keycap shows; no
  binding changed. Copy: `CALL SOS` in every pre-call state, `NO FIX`
  included; no words during the call (open item 12). Evidence (isolated
  1920x1080, scale 1; `/tmp/claude-1000/473-xvfb/sos-obj/run/`, report
  section 0): stranded HUD with `CALL SOS` over `TAKE A JOB` and no call;
  the key from flight with Map remembered opens Hull; Distress with tags,
  `Total 1,155 cr` and Call SOS; the Total hover bill; the call hides the
  chip in the pane and in flight; answered, paid 1,155 cr, docked, no chip.
  `cargo test -p nova_hud --lib objective_stack` and `cargo test -p
  nova_interface --lib -- terminal hull pane` pass.
- The SOS answer pays 947 cr in the driver flow, not 1,115: two queued Panels
  land during the 20 s call and the bill takes hold parts first.
- Shared queue at the foot (#470, 2026-12-08): implemented per the #469
  decisions. The Sections view's side column is the scrolling detail
  (summary, Distress, held part, selection), then In progress at its foot,
  the Inventory pane's panel (`craft::spawn_job_panel`, `spawn_step_row`)
  with the ship's repair jobs as rows. `hull/repair_jobs.rs` (the separate
  Section / Work / Progress / Left table) is deleted; the owner is
  `crates/nova_interface/src/hull/queue.rs`. Choices: steps no job owns
  first, in run order, then each job in press order with its own steps one
  level deeper (mock b3; a step belongs to a job by its label or by the
  labeled step it feeds); a plate job's Count is plates fitted of queued; a
  Rebuild row keeps an empty Count and bar (open choice 1); no Left column;
  Done in only while a craft step is queued; the panel shows with or
  without a pick, only while it holds a row, and never for a read-only hull;
  it draws only while the pane shows the Sections view, so its row names
  never repeat the Catalogue's In progress and it builds nothing in flight;
  Cancel stays each owner's (`CraftJobCancelRequest`,
  `RepairJobCancelRequest`). Evidence (isolated 1920x1080, scale 1;
  `/tmp/claude-1000/470-xvfb/`, report section "#470 layout"): lost pick,
  live pick, and no pick after Remove of the picked section all show one
  queue at the foot: free Frame, `HULL-1 Repair 0 / 2`, `PDC-1 Rebuild`
  with its Frame and Mechanism; the plate job's Cancel removed it from
  `ShipRepairJobs`. `cargo test -p nova_interface --lib -- hull pane craft
  inventory`: 151 passed. `hull_page_sandbox` smoke (isolated, deadline
  600 s): exit 0, `PASS the repair runs` read under `HULL_QUEUE_PANEL`.
  A delegated review's 3 important and 4 minor findings are fixed.
  Limitations: Inventory's In progress shows no job
  rows; a plate job's seconds left is gone; grouped order can differ from
  run order; with no pick the empty selection box still fills the detail.

## Stranded fallback (#471, dropped)

The current SOS search checks the surrounding 3x3x3 sectors for a living,
non-hostile station. With no candidate, Hull shows `NO STATION` while the
flight HUD can still show `CALL SOS`. Low credits do not block rescue. An
existing save can already contain the stranded state, so loading it is not
a guaranteed fallback.

Options presented for review: (A) keep the current search and show the actual
refusal in the HUD; (B, recommended) search one ring farther if the first
search finds no station, without changing the active window, eligibility,
price, response time or saves, then show the actual refusal; (C) offer a
confirmed Abandon action, which also needs a rule for loading an already
stranded save. Distinguish a sector lookup fault from no eligible station.
The owner dropped this follow-up and accepted the Hull queue layout. No
fallback change was made; the existing SOS search and refusal still apply.

## Done when

- The Open items have owner decisions recorded here.
- An approved design replaces this draft with interfaces, deletions, and
  proof.

## Mock limitations

- The Hull view and the flight ship are flat placeholders for the 3D views.
  HUD positions are approximate.
- Crafting is one level; the hold has no ore.
- No audio. No enemy contact, fleet, saves or wasm build.
