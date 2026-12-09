# Unify Inventory and Crafting in one Inventory view

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

The unified view and follow-up slices are implemented. Final acceptance is open.

## Next: acceptance audit

- Start at `c98573e3d` (unified view) and `d4518d0db` (Strip Cargo). Review
  the current build against the final decisions, not the original mock alone.
  The later quick moves are double-click for one and Shift+click for maximum;
  Hull retains its queue view; narrow Inventory can show one list at a time.
- Reuse the accepted isolated proofs for transfers, Strip Cargo and RAW quotes.
  Check remaining differences against the current view, especially narrow
  layout, obsolete paths, docs and changelog. Verify only uncovered behavior.
- Expanded tooltip design is tracked separately in `20261209-233600`.
  Do not block this task on choosing a shared tooltip implementation.

### Later decisions over the mock

These replace the older bullets below where they conflict.

- Inventory and target rows: a double-click moves 1 by the detail's verb and
  a Shift+click moves the most that verb allows. A refused verb, no verb or
  Jettison only picks. This replaces the mock's pick-only double-click.
- Craft rows: double-click queues 1 batch; Shift+click queues the most.
- Hull keeps its own In progress queue view; Inventory mounts one queue.
- A narrow window shows one list behind a `Ship` / `Target` / `Craft`
  switch; narrower still, one part (list or detail) at a time.
- The 2026-12-08 feedback replaces the mock's no-pick hold summary, the
  Craft head's site chip, the detail and move layout and the queue header.
- The changelog follows the `AGENTS.md` changelog policy: one entry per
  released change, not one entry for the task.

### Checked proof (2026-12-09 audit)

Proof lives under `/tmp/claude-1000/` and is not durable. No proof was rerun.

- Row gestures: `nova-target-meter/report.html` (section `#487-#490`),
  `quick-100.txt` and `quick-150.txt`. Isolated Xvfb 1920x1080 at UI scale
  100 % and 150 %; 14 asserted world snapshots PASS in each, the two files
  identical. Covers Sell 1 and most, Buy 1 and room-bound most, Give and
  Take 1 and most at Storage, no room, a stale partner balance, a read-only
  station away, and Craft double-click and Shift+click. Limits: run on the
  2026-12-08 working tree before `c98573e3d`; `on_inventory_row` has no
  change since `c98573e3d`. Not covered: an own ship or a docked owned
  station as partner, wreck Take, and the Jettison exclusion.
- Strip Cargo: `strip-cargo-600/index.html`. 398 PASS, 0 FAIL, wreck
  fixture, 1920x1080 and 1280x720 at 150 %, phosphor and hardware.
- Wreck loot block: `inv-582/index.html`. 239 PASS, wreck and void
  fixtures, 1920x1080 and 1280x720 at 150 %.
- RAW quotes: `inv-579/index.html` (Raw Credits row, wide and narrow) and
  `inv-572/index.html`; detail boxes and shared RAW: `inv-511/index.html`.
  Limit: `inv-579` records that at 1280x720 and 150 % a queued step leaves
  no view of Cost or Raw until the detail scrolls. The later Cost and fee
  rules (`6e628888f` to `02030a713`) have unit proof in
  `crates/nova_interface/src/craft/tests.rs`, not frames.
- Narrow layout: unit tests in `inventory/layout.rs` and
  `inventory/tests.rs` plus the narrow runs above.

Mock: [inventory-craft-mock.html](inventory-craft-mock.html). Open it from this
checkout: it loads Iosevka from `../../assets/fonts`. Proof frames and the
interaction run are in [proof/](proof/).

## 2026-12-08 Inventory feedback (delivery reference)

Screenshots supplied by the owner: [122058](feedback/20261208_122058.png)
and [122423](feedback/20261208_122423.png). This follow-up supersedes older
layout and copy decisions below where they conflict. The quick actions are
separate queued work (#487); reuse the target-capacity work (#484).

- **No item selected:** show current mass and capacity for the selected target
  in the Target header, matching Ship. Keep the ship name as the detail title.
  Below it, keep only the category table. Remove the `HOLD` chip, duplicate
  mass row and slider, `Items ...`, `Value ...`, and `CATEGORIES 8` header.
- **Item selected:** use the same top details box for Inventory, Storage,
  Market, and Craft. Keep item name as title, ship name, and item-type chip.
  Explore an item icon, description, per-item mass and reference price in
  this shared box. Separate it visually from the action in a second box,
  with distinct backgrounds and a visible divider or gap.
- **Transfer box:** keep the existing amount slider and quantity, price and
  mass readouts. Use only the verb as the heading (`SELL`, `GIVE`, `BUY`,
  `TAKE`, etc.). Do not repeat the station or ship name, partner credits,
  or player credits. Remove redundant `Have 1` / `Stock 1` lines; where
  quantity wording remains elsewhere, use one term for the same meaning.
- **Craft box:** use the same item details box above it. Put crafting time
  and cost in the action box; remove `2 cr each` from the top row. Remove
  `STATION T1` from the Craft column. Show credit cost in the RAW table.
- **Shared recipe UI:** “Makes” becomes “Craft” everywhere it is a
  player-facing recipe label. Show credit cost in every RAW table, including
  Inventory, Hull Catalogue and Repair/Rebuild. Audit shared renderers and
  consumers rather than patching only the Inventory table.
- **Craft queue:** keep its separate box and `Done in 10 s`-style timing.
  Remove the redundant `Item Count Run` table header. Explore showing each
  item's time left next to its Run progress bar.
- **Item lists:** evaluate useful compact inline facts where the rows have
  room. This is exploratory; do not make lists denser or duplicate detail
  without reviewing it up front.

### Follow-up proof

Check no selection with and without a storage target, item selection in all
four contexts, transfer and craft action boxes, and a running queue. Verify
RAW credits against actual quotes/fees and check corresponding Hull views.
Use isolated 1920x1080 game captures and an HTML report. Resolve layout and
copy questions up front; do not start implementation in this tracking step.

## User facts

- One Inventory tab. Remove the Items and Craft switch.
- The main list area gives equal thirds to ship items, target items and
  crafting. The detail panel stays separate, in the existing style.
- Inventory rows are dense: icon, name and `xN`. Weight, value and
  price/reference move to hover, as applicable.
- Craft rows show the output and the craftable count (`xN`, greyed at `x0`).
  Hover shows recipe, time, tier and cost.
- One shared detail panel follows the selection:
  - own item: description, then Give, Sell or Jettison as applicable;
  - target item: Buy or Take;
  - craft item: recipe, RAW table, the existing details and Craft.
- Craft row: double-click queues one; Shift+click queues the most.
- Inventory and target rows: double-click does not move items. The existing
  action confirmation (amount row plus verb) stays. Replaced: see `Later
  decisions over the mock`.
- The shared crafting queue stays a meaningful part of the design.
- Show the no-target state.
- Match the real game: chrome, density, type, palette, spacing, layout, icons.
  Visual baseline: the two 2026-12-07 screenshots of Inventory Items and Craft.

## Decisions

- 2026-12-07: the owner approved the mock exactly, with the copy rules below.
  The approved design is `Approved design` plus the mock's layout and
  interactions. Mock arithmetic and fixture data are not approved behavior
  (see `Mock limitations`).
- Copy rules:
  - No gesture or shortcut copy in game chrome or hover cards (removed:
    `Dbl-click +1  Shift+click Max` in the craft column head and
    `Double-click: queue 1. Shift+click: queue max.` in the craft hover).
  - No explanatory copy that repeats a state a chip already shows (removed:
    `Halden Rest is not docked: its stock reads only.` in the read-only
    target detail). Keep the `READ ONLY` chip.
  - The same rule applies to the queue and the no-target state (removed:
    `Game clock held while the interface is open.` under In progress, and
    the no-target lines about docking, owned stations and Jettison). The
    queue panel stays. The no-target empty state reads `No target.` only.
    Own rows keep the Jettison verb while undocked with a live intake.
  - Behavior and all other layout stay as in the mock.

## Agent findings

Historical: these describe the code before `c98573e3d`.

- Today the pane has two views behind a switch: Items
  (`crates/nova_interface/src/inventory/mod.rs:1`) and Craft
  (`crates/nova_interface/src/craft.rs:1`). Esc returns from Craft to Items
  (`craft.rs:5`).
- Conflict: today a double click on an inventory row moves the whole stack,
  or one unit with Shift (`inventory/mod.rs:50`). The user fact "keep
  inventory/target double-click non-mutating" removes that behavior. The mock
  follows the user fact.
- Today a craft double click presses Craft for the amount row's count
  (`craft.rs:19`). The request changes it to queue one.
- A click on a selected row does nothing (`inventory/items.rs:1904`). A click
  under the rows clears the pick (`inventory/items.rs:575`). The mock does the
  same.
- One verb per row, by ownership (`inventory/verbs.rs:64`): Sell/Buy with a
  market the player does not own; Give/Take with an owned partner, Storage or
  a wreck; Jettison only undocked with a live cargo intake; a remote owned
  station reads only.
- The craft queue is `ShipCraftQueue` in `nova_ship`. It runs on the game
  clock, which the interface holds, so it does not move while the pane is
  open (`craft.rs:66`). Today the In progress panel mounts twice (Items detail
  foot and Craft side column) and once in the Hull catalogue
  (`craft.rs:22`).
- `Tooltip` holds one text string (`crates/nova_ui/src/widget/tooltip.rs`).
  The mock's key-value hover card needs either multi-line text or a
  `nova_ui` widget change.
- Item icons are procedural category masks (`crates/nova_interface/src/icons.rs:715`),
  not image assets. The mock ports the same coverage functions to canvas.
- Theme in the screenshots is `base/hardware`
  (`assets/base/ui_themes/base.content.ron:1023`). Text sizes and spacing
  come from `crates/nova_ui/src/widget/layout.rs:74`.

## Approved design

- Head: one category filter (All plus the eight categories) for all three
  lists. Craft rows filter by output category.
- Column heads: `YOUR SHIP` with the hold meter; `TARGET` with the source
  select (plus `READ ONLY` tag or the partner balance); `CRAFT` with the site
  chip (`SHIP` or `STATION T<n>`). The 2026-12-08 feedback removes the site
  chip.
- Hover cards:
  - own: Weight, Value at the reference bid, Ref bid, and the partner's pay
    while docked at a market;
  - target: Weight, Price and `vs Ref` at a market; else Price `-` and Ref
    price;
  - craft: inputs, Time, Tier chip, Cost.
- Detail: hold summary with no pick (unchanged). The own and target details
  are the existing item detail and move section. The craft detail is the
  existing Craft panel (Total time, Cost, amount row, chain, Raw), with the
  item description, Have and Each added.
- In progress: one queue panel at the foot of the side column. It shows
  under every detail, at most half the column height, only while the queue
  holds a step.
- No target: the target column shows `No target.` and nothing else. Craft
  and the queue stay usable. Own rows offer Jettison when the intake is live.
- A refused craft gesture (`x0`) flashes the row in the danger tone and
  queues nothing.
- Inventory or target double-click: picks the row only. The whole-stack move
  and the Shift single-unit move are deleted. Replaced: a double-click moves
  1 and a Shift+click moves the most (see `Later decisions over the mock`).
- Craft Shift+click queues the most at once, with no confirmation; Cancel
  returns what the chain holds.
- `xN` stands inline after the name. Lists sort by name only.
- A click on a picked row keeps it; a click under the rows clears the pick.

## Original mock questions

Historical context only. Use the current acceptance audit above for closure.

1. Hover card mechanism: extend `nova_ui` `Tooltip` to key-value rows, or
   format the same facts as multi-line text. The approved look is the
   key-value card.
2. Does the Hull catalogue keep its own In progress mount?
3. Narrow windows: the thirds give 476 px each at 1920x1080. Define the
   minimum width or the fallback layout.

## Delivery

- End state: `InventoryPane` builds one view with three list columns and one
  detail panel; `crate::craft` supplies the craft column, craft detail and the
  queue panel to it.
- Delete: the Items/Craft switch (`spawn_view_switch`,
  `INVENTORY_VIEW_PREFIX`), the Craft page (`CRAFT_PAGE`) and its separate
  head and filter (`CRAFT_FILTER_PREFIX`), the second In progress mount, the
  inventory whole-stack double-click move and its tests, and docs for the two
  views.
- Blast radius: `crates/nova_interface/src/{inventory,craft}`, `nova_ui`
  tooltip presentation, interface tests that use the removed names,
  `nova-bench` flows that switch to Craft, `web/src/wiki/interface.md` and
  related wiki pages, `CHANGELOG.md`.
- Verify the final view, replaced paths, docs and changelog as described in the acceptance audit.

## Verification

- Mock proof (done, design only): `proof/drive.mjs` drives the mock in
  isolated headless Chromium over CDP at 1920x1080. `proof/results.txt`:
  52 checks pass, including the copy rules (no shortcut or explanatory copy
  in the screen or hover, `READ ONLY` chip kept, no-target state reads `No
  target.`, no queue clock line) and a Jettison that moves one unit with no
  target. These cover equal thirds, dense rows, hover facts, the
  verb per scenario, double-click with no move, craft double-click (+1),
  Shift+click (max), refusal at `x0`, the shared queue advancing, the
  no-target state and the filter across all lists. Frames: `proof/*.png`.
- Implementation proof: the craft gesture test
  `a_double_click_queues_one_batch_a_shift_click_the_most_and_x0_neither`
  (`crates/nova_interface/src/craft/tests.rs`) and the isolated proofs in
  `Checked proof`. Inventory row gestures have no permanent test; the
  isolated `nova-target-meter` run is their proof.

## Done when

- Final differences from the original mock are accounted for against later
  decisions (see `Later decisions over the mock`).
- The game shows one Inventory view that matches the approved mock as
  changed by those decisions at 1920x1080, with no Items/Craft switch, and
  follows the copy rules.
- The replaced paths, tests and docs are deleted. The changelog follows the
  `AGENTS.md` changelog policy.

## Mock limitations

- Fixture data: hold additions (ores, ice), Kessler Yard and its quotes,
  stock and balance, the name Halden Rest, the unlocked recipe set and the
  initial queue. Items and recipes come from `assets/base` at the time of
  writing.
- The craft plan, batch max, room and buy costs are a JS approximation of the
  documented `plan_craft` rule, not production output.
- Cancel refunds what the chain holds; its room gate is approximate.
- Mass and lot formatting, and hover placement, are approximations.
