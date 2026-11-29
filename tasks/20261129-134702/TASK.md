# One-sector open world: a bounded generated world

- STATUS: CLOSED
- PRIORITY: 36
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-29: record the next things as tatr tasks.
- Owner, 2026-11-28: "open-world" and "scenario" are world types with
  different UI features; a one-sector open world is its own task, not the
  scenario features task (20261128-211858, Decisions).

## Decisions
- Owner, 2026-11-29, approved `DESIGN-one-sector-world.html` version 1
  as recommended: "A generated world can stop at a list of sectors. Cells
  in the list generate as today. Cells outside it stream empty. The world
  stays a scenario: a fixed seed, every interface feature, no save. The
  player can fly past the edge into empty space; the scenario's own bounds
  and OnExit say what happens there."
- Decisions 1-8 of the page: required `extent: WorldExtentType::{Unbounded,
  Sectors([SectorCoord])}` **(breaking)**; the base generator returns an
  empty cell outside; open edge; job marks and encounters keep to the
  extent; the Sectors view draws only extent cells; no save (`seed: None`
  with `Sectors` is an Error); `example_bounds` becomes the one-sector
  reference; no station rule.

## Delivery
Slices 1-6 of section 11 of the design page: content and lint,
generator, placement, interface, playable example, docs.

## Delivered
- 73487eebf: `extent: WorldExtentType` (required, breaking), empty cells
  outside it, jobs and encounters kept inside, Sectors draws only extent
  cells (`ChartExtent`), example `one_sector_world`.
- d89464070: Reframe keeps one top-right place in Local, Sectors and a
  void scenario; the layer stepper sits left of it (owner, 2026-11-29).
- Where the build differs from the design page:
  - A slot whose job would leave the extent posts a procurement, not
    nothing: boards have fixed slots and the leg is drawn at accept.
  - The lint that needs the cell edge lives in nova_authoring.
  - `manage_map_chart` is proven by pure tests and the example assert,
    not an ECS test.

## Done when
- A scenario can author a generated world limited to one sector, and it
  shows every interface feature.
