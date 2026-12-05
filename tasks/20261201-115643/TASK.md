# Inventory Craft: item detail above, queue at most half below

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01: keep the Inventory crafting mechanics and look; change
  the layout only.
- The selected item detail goes ABOVE the queue. The item title (such as
  Water) is larger, with stronger hierarchy, on the existing type scale.
- The queue sits at the BOTTOM. Its height grows only up to half of the
  usable Inventory pane height (after tabs and headers), then it scrolls
  inside. The detail never moves its origin when the queue changes and never
  shrinks below half the usable height.
- Flex min-height 0 and proper bounds; no fixed large pixel sizes. List,
  detail and queue each have one scroll owner. Long item lists and recipes
  scroll, never clip or overflow the body. A long recipe stays reachable by
  scroll as a last resort.
- Empty list space is expected; no filler. No redesign of other Craft UI.
- "Unlimited" queue (no count cap) is wanted. Audit existing count, quantity
  and capacity limits FIRST and report them. No new queue cap; no unbounded
  per-frame loop. Do not remove an existing cap blind.
- Proof: 1280x720 scale 1.5 and 1920x1080 scale 1.0, long list, long recipes,
  long queue: screenshots, node geometry, real wheel scroll of list and queue
  separately, detail origin stable while the queue grows.
- Docs and changelog under the proper headings. Preserve the companion web
  widgets and media.

## Agent findings (source audit at 8edac0709, nothing run)
- Layout: `craft_body` (`crates/nova_interface/src/craft.rs:1065`). The side
  column holds `CraftProgressPanel` (queue, on top) then `CraftCardPanel`
  (detail, grows). Both shrink to their heads; `JobRows` and `CardSteps`
  scroll. `RecipesScroll` scrolls the recipe list.
- Detail title: `spawn_card` (`craft.rs:1449`) is a block header "Craft"
  with the item name as its count label; other detail panels use
  `detail_head` (title size).
- Limits:
  - `CRAFT_BATCHES_MAX` = 999 batches per step
    (`crates/nova_gameplay/src/crafting.rs:58`), checked by the planner and
    the save check (`crates/nova_ship/src/sections/craft_job.rs:219`).
  - No queue step cap (owner 2026-11-30, `craft_job.rs:1019`).
  - A Make is capped by hold weight (`batch_max`, `craft.rs:759`), stocks,
    market and balance. One Make per frame (`apply_craft_start_commands`).
  - `ShipCraftQueue::push` adds step ids with an unchecked `u32` add
    (`craft_job.rs:151`): about 4e9 steps to overflow. Not reachable in
    play; reported, not changed.

## Delivery plan (layout only)
- Swap the side column: detail panel first (grows, min height 0), queue
  panel last inside a bound of at most 50% of the column, its rows scroll.
- Detail head: `detail_head` with the item name, the site tag and fee.

## Verification
- AppBuilder fixture on Xvfb at both sizes with long content; node rects,
  wheel scroll per viewport, detail top constant across queue growth.

## Done when
- Detail above, queue at most half and scrolling, detail top fixed, frames
  judged at both sizes, docs and changelog updated.

## Closure (2026-12-03)
Closed on owner approval of the measured proof. Gate: Xvfb :131,
WAYLAND_DISPLAY unset, disposable XDG, no X0 connection in any run.
Evidence: `/tmp/claude-1000/nova-243/` (README.md, fix/AUDIT-249-250.md).
- Change: `craft.rs` `spawn_card` uses `detail_head` (item name at
  TEXT_TITLE 14 px, site tag at the right, fee after it); `CraftCardPanel`
  takes `min_height: percent(50)`. Changelog line rewritten (Interface).
  docs/sections.md and concept-index.md name no Craft layout: unchanged.
- Before (runs/craft-2): title 'CRAFT' 11 px; card 481, queue 493 of a
  986 px column.
- After (runs/craft-3, 1920x1080 UI scale 1.0, 39-step queue): column 986;
  detail 65..558 h 493 (half); queue 570..1051 h 481, rows scroll (max
  689); gap 12. Detail top 65 and title top 82 at 0, 3 and 39 steps. A
  wheel over list, queue and detail moved only that viewport (list 240 ->
  328, queue 0 -> 689, detail 0 -> 82); each last row lies inside its
  viewport. Title 'Repair kit' is DetailName at 14 px.
- Regressions on the patched copy: craft_sandbox smoke, inventory_sandbox,
  crafting_tree exit 0, all PASS lines; `craft::` units 14 passed. Live
  tree: rustfmt --check and `cargo check -p nova_interface --lib --tests`
  pass; live `craft.rs` is token-identical to the copy that passed (rustfmt
  split one call line; the copy was synced).
Limits:
- 1920x1080 scale 1.0 only. 1280x720 scale 1.5 was superseded by main
  (2026-12-02); no 720 frame exists.
- Setup is a disposable fixture in a /tmp tree copy: 24 copies of the hull
  plate recipe for a long list, 36 seeded queue steps. Walks ran on the
  copy; the live tree had fmt and check only.
- The half floor is asserted with a long queue only; with 0 or 3 steps the
  detail fills the rest (986, 812). The head fee text was not exercised
  (repair kit has no fee).
- No queue cap added or removed; the limits audit above stands.
