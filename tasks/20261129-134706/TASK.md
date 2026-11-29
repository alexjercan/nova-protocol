# Probe capture under the load gate, and turret fixture debt

- STATUS: OPEN
- PRIORITY: 34
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-29: record the next things as tatr tasks.

## Agent findings (from session memory, unverified on current master)
- 2026-09-14 probe sweep: master probe captures aborted under the
  scenario-load clock hold; the note says to make the probe capture wait
  for the `ScenarioLoadGate` release before another sweep, then look at a
  mass-0 panic, then resume the carve arena work from that task's
  REVIEW.md candidates.
- Eight freeze-test fixtures were said to lack `SmoothLookRotationPlugin`
  ("carries no angles" panic when armed).

## Delivery
1. Verify each finding on master; close the item that no longer holds.
2. Fix what still holds, with a reproduced failure first.

## Done when
- A probe capture sweep runs to the end on master, and every listed
  fixture either has the plugin or is shown not to need it.
