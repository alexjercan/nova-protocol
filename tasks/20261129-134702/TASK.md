# One-sector open world: a bounded generated world

- STATUS: OPEN
- PRIORITY: 36
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-29: record the next things as tatr tasks.
- Owner, 2026-11-28: "open-world" and "scenario" are world types with
  different UI features; a one-sector open world is its own task, not the
  scenario features task (20261128-211858, Decisions).

## Agent findings
- A one-sector world is not expressible today: `GeneratedWorldConfig`
  has no size field. Proposal from the scenario features design (not
  approved): `extent: Option<u8>` on `GeneratedWorldConfig`, where absence
  means the unbounded open world. Needs a design decision before a build.

## Delivery
1. Design note: authoring shape, lint rules, what the Sectors view and
   jobs do at the edge of a bounded world, save shape.
2. Build after approval.

## Done when
- A scenario can author a generated world limited to one sector, and it
  shows every interface feature.
