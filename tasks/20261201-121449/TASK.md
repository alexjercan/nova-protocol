# Production page polish: compact detail, chooser only when stopped

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01, Production page polish:
  - Remove the slot count from the Production header.
  - Remove from the detail the slot number and the redundant metadata:
    station and distance, "Slot 2 of 4", Open in.
  - Keep a compact, stable header and the Recipe info. The list keeps
    station, recipe, state, progress and the blocked cause.
  - The recipe chooser shows only while the slot is stopped or has no
    recipe. After a pick: the chosen recipe name and Stop, no dropdown
    until Stop. A Blocked or Running slot shows its recipe and Stop, not an
    editable dropdown.
  - Stop uses the existing owner command and checks. No queue, no craft
    RAW, no automation change, no new autocraft.

## Agent findings
- Stop is `StationLedgerCommand::Make { recipe: None }`
  (`crates/nova_world_base/src/station_ledger.rs:1704-1727`): it clears
  `ProductionSlot::make` and the banked time. A stopped slot has no recipe;
  "stopped" and "no recipe" are one state. No schema change needed.
- Header count: `HeadView::count` (`production/mod.rs:138,356`).
- Detail: `production/detail.rs` head sub "Slot n" (:70), Station/Slot kv
  (:73-90), Open in block (:206-265); `SlotDetail` fields `range`, `slots`,
  `stock` (`production/view.rs`).

## Done when
- The Production header has no count; the detail has no slot number,
  station/distance kv or Open in; the chooser shows only on an empty slot;
  a set slot shows its recipe name and Stop.

## Delivery (source; checks wait on the Cargo gate)
- `production/mod.rs`: `HeadView::count` and its `shown` param gone; head
  is `spawn_block_header(head, "Production", "", ..)`.
- `production/detail.rs`: head = recipe name (or `Empty`), station tag,
  state chip. Recipe block: `row.recipe == None` -> select
  `PRODUCTION_RECIPE` ("Pick recipe" first); `Some` -> text
  `PRODUCTION_RECIPE_NAME` (grow, zero basis) + `PRODUCTION_STOP`
  (`Make { recipe: None }`). Open in, kv and slot sub deleted.
- `production/view.rs`: `SlotDetail::{range, slots, stock}` deleted.
- Proof updates: `production/tests.rs` select test uses the empty slot;
  `production_sandbox` walk asserts name + Stop replace the select after a
  pick, the select returns after Stop, the Blocked slot has no select, and
  stops OUTPOST before its dim-options check; `system_ships_stations`
  stops before each pick.
- Docs: wiki Production detail, CHANGELOG Production entry, README row.

## Verification (2026-12-01)
- Unit `the_station_and_recipe_selects_click_when_they_open` ok.
- Walk `production_sandbox`: "PASS a pick shows the recipe's name and Stop,
  no select", "PASS a recipe pick fills the empty slot and Stop empties it",
  "PASS the Blocked slot's detail holds its name, Stop and the recipe card,
  and no select", "PASS OUTPOST's select lists Steel dim". Frames
  production-game.png (no head count, Blocked name + Stop) and
  production-picker-hardware.png (stopped slot select) inspected.
- Walk `system_ships_stations`: all 7 claims PASS, incl. "HOME's slot took
  two recipe picks" via Stop then pick. Artifacts: /tmp/nova-priority-production/walks.

## Follow-up #186: fixed detail head tracks (implemented and proved, see below)
- Owner, 2026-12-01: the recipe title, the station name and the state must
  hold fixed tracks and not shift between production lines. Bounded recipe
  track with ellipsis and a full-name hover; true station name in the middle
  track; state in the right track; no content-width sizing.
- Finding: `detail_head` is a wrapping flex row, so each item's width moves
  the next one.
- Scratch patch, not applied, held for the Jobs and Stations gate:
  `/tmp/nova-priority-production/scratch/production-head-tracks.patch`.
  Grid `minmax(0,3fr) | minmax(0,2fr) | 80px`. The recipe text uses
  EllipsisText with a full-name Tooltip. The station tag keeps its look,
  is clipped at its track and has a full-name Tooltip. The state chip sits
  in the fixed right track.
- Proof plan: a head round in `production_sandbox` on HOME slots 1-3 plus
  Research pack in slot 3 (Running, Blocked, Idle, long). Each beat asserts
  1920x1080, window scale 1.0, UiScale 1.0, and station and state cell
  min.x equal to the first beat within 0.5 px. Shots
  production-head-{running,blocked,idle,long}.png go to the owner.
- Owner, 2026-12-01: the 3fr/2fr/80px grid is the candidate. Measure the
  visible tag and chip anchors, not only the cells. Check that the pip and
  label fit by layout, not by estimate. No overlap, and no clipping without
  a full-name hover. Both themes, 1920x1080 at scale 1.0 only. #186 stays
  open until the owner inspects the matched frames.
- The walk round now runs in Phosphor, then Hardware, with anchors per
  theme. It checks: station cell, tag, state cell and chip min.x; tag and
  chip max.x inside their tracks; recipe cell max.x <= station min.x; the
  station hover reads "HOME"; the recipe hover reads the full name. Shots:
  production-head-<state>-<theme>.png (8).

## Handoff 2026-12-01: recipe subsection to #188 (hull-catalogue)
- #188 owns the shared recipe renderer and the Production recipe
  subsection: `production/detail.rs` `spawn_recipe` from the
  `recipe_card(RecipeSpec ..)` call to the end of the block, `arrow_words`,
  and `NeedView`/`SlotDetail::needs`/`makes` if its migration needs them.
- This lane keeps: the head (#186: `spawn_detail` head, `head_tracks`,
  `head_cell`, head constants), the Recipe select/name/Stop row, and the
  Idle/Mine draft follow-up.
- The #186 patch touches detail.rs lines 1-4 (module doc), 17-22
  (constants) and 39-59 (head) only, with no hunk in `spawn_recipe`. Before
  applying, rebase it on #188's tree and re-run `git apply --check`. Never
  copy a whole file over theirs.
- Walk overlap: `production_sandbox::assert_the_detail` reads the card
  words "Steel" and "Makes". #188 updates those if the card's words change.

## #186 applied 2026-12-01: implementation-complete per main; owner acceptance not marked
- Applied by hand onto the shared tree, after #188: the head hunks in
  production/detail.rs and the mod.rs prelude. #188's recipe card
  (RecipeOut::count, x1 chips) is kept untouched.
- Checks: cargo check -p nova_interface --tests clean (no warnings);
  production:: + ships:: lib tests 23 passed; rustfmt clean.
- Walk production_sandbox (Xvfb, 1920x1080, scale 1.0, UiScale 1.0) exit 0.
  In Phosphor and Hardware, for Graphite Running, Torpedo Blocked, Empty
  Idle and Research pack Blocked: station cell, tag, state cell and chip
  min.x = [1695, 1695, 1798, 1798] in every beat. The tag is 22 px
  (Phosphor) or 32 px (Hardware) of 95; the chip is 54 px (36 px for Idle)
  of 80. The recipe track ends before the station; the hovers read the full
  names. The first run measured the hidden tooltip panel (width 0); the walk
  now skips TooltipPanel and asserts width > 0.
- Frames: /tmp/nova-priority-production/walks/production_sandbox/capture/production-head-*-{phosphor,hardware}.png;
  stacks: /tmp/nova-priority-production/walks/production_sandbox/head-stack-{phosphor,hardware}.png.
