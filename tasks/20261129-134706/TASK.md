# Probe capture under the load gate, and turret fixture debt

- STATUS: CLOSED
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

## Delivered
- Capture vs load hold: held on master (system_hull_damage capture
  ABORTED simulation_stopped in warm-up, inside the hold). Fixed in
  0ae2152a2: the warm-up restarts while the gate reads Loading; a
  capture skips held frames and the release frame.
- Mass-0 panic: was in stress_one_structure, fixed earlier by 86b33b2f1;
  a correctness-only run passes.
- Turret fixtures: no fixture freezes a live turret with joints, so none
  needs SmoothLookRotationPlugin. No change.
- Sweep on 143921e48 (curated 25, 11 scenarios, 35 capture examples,
  lavapipe dev build): no capture refused for the load hold. Fixed in
  ab3703cc5: severing and blast exit inside the window, training
  journey / ui scale / hud indicators resize the window (opt out),
  `entity_count_sanity` read allocated slots, not live entities.
- Fixed after the sweep (d7b2f9555..0b633a9bb): station_orbit waited on
  speed, not a fixed step; station_body read the virtual clock (thaw is
  exact); visits and damage_levels force the shot size only when
  capturing; probe honours CARGO_TARGET_DIR; cinematic takes no
  frame-time capture.
- system_station_orbit strayed 3.264 u off its post (bound 1.25 u) after
  the kick. Cause: gravity, station keeping and the example all used the
  root, not the centre of mass the body turns about. Fixed in 73ba6cd41;
  the run holds 0.72 u. Two new tests fail before the fix.
- Not fixed here: stress_torpedoes hits a parry3d debug_assert
  (upstream, debug builds only).

## Done when
- A probe capture sweep runs to the end on master, and every listed
  fixture either has the plugin or is shown not to need it.
