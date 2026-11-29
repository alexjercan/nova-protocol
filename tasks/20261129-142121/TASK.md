# Inventory: hold summary when nothing is picked

- STATUS: CLOSED
- PRIORITY: 37
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-29: "the inventory tab, when empty it looks kind of
  weird; but IDK what to do about it, maybe you can propose some things".
- Owner, 2026-11-29, on design page version 30
  (`tasks/20261126-124741/DESIGN-ui-overhaul.html`, Inventory: empty
  hold): "inventory screen makes sense with recommended option on the
  details side panel".

## Decisions
- Decision 35 A, approved: with nothing picked, the Inventory detail
  panel shows the hold: the ship name, Hold (used / capacity) with the
  bar at panel width, Items and Value, then a Categories table
  (Category, Items, Weight, Value), one row per filter category in
  filter order, zeros dim. The first-row auto pick dies; the view opens
  with nothing picked. A pick lasts until its row leaves the shown rows;
  a click on the table area under the rows clears it.
- Decision 36 (dim filters with no items) is not approved yet; do not
  build it.

## Delivery
Slice 10 of section 8 of the design page, decision 35 only.

## Verification
- Frames in both themes from a small xvfb example: empty with nothing
  picked, full with nothing picked, full with a pick.
- Unit tests: the per-category tally; the pick returns to the summary
  when its row leaves.
- The no-pick state saves and loads exactly (save_continuity passes).

## Delivered
- Hold summary with nothing picked; the first-row auto pick died.

## Done when
- The Inventory detail panel shows the hold summary whenever nothing is
  picked, in both themes, with no first-row auto pick.
