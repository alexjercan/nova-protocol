# Investigate PDC no-fire on fast approaches

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: v0.19.0

## Outcome
Closed after the investigation and the locked-PDC fix in `7e3811d9b`. The matched offset fixture fired on the first valid tick rather than waiting through the valid firing window, and the fix suppressed fallback shots. The exact reported engagement did not reproduce. The head-on and Flight Computer handoff cases below are limits, not pending work for this task.

## Initial investigation
Matched fast and slow runs did not reproduce first-burst silence. The off-axis bursts fired on all 12 held ticks at 300 and 30 m/s. Dead-ahead silence in the fixtures was explained by muzzle alignment or reload. No firing logic changed.

## Source audit: Flight Computer handoff

A fresh fire press can set the mount's trigger latch before the FixedUpdate ownership pass. If the Flight Computer is still marked as firing and yields the mount to the player in that pass, its release clears the same latch before the firing system reads it. Holding the button does not emit another Start. See `crates/nova_ship/src/input/player/weapons.rs:224-288`, `crates/nova_ship/src/input/point_defense/ownership.rs:138-149,193-223,303-340`, and `crates/nova_ship/src/sections/turret_section/firing.rs:128-159`.

This is a source-backed candidate, not a reproduction of the reported approach or evidence of a speed threshold. The prior task summary was recovered, but not its raw traces. No new run or firing change was made.

## Matched high-speed fixture

At 2,000 m/s (200 engine units/s), a combat-locked PDC fired on all 47 sampled held ticks head-on. A pass offset by 300 m with the hull already at speed and fire starting at 808 m waited 17 fixed ticks (266 ms) before the first shot and fired on 2 of 23 held ticks, against 90 of 90 at 500 m/s. At the same initial range, the fast muzzle was 5.17 degrees off a valid lead with a 3.65 degree cone; the slow muzzle was 0.62 degrees off within a 2.07 degree cone. The damped aim demand lagged first, then yaw slew also lagged. Lock, trigger, safety, deployment, ammo and cadence remained open. See `crates/nova_ship/src/sections/turret_section/aim.rs:638-765` and `firing.rs:225-259` in that directory.

The lead stayed finite and agreed with an independent f64 reference within 0.000069 engine units. At 583 m the fast pass had no positive intercept and used a finite fallback. Four shots during fallback missed the target sphere in an analytic check; no damage was measured. The scripted fixture advanced the hull at constant linear velocity without thrust or turn. The repeat trace was byte-identical. This establishes muzzle alignment as the first refusal gate for this fixture, not a floating-point fault or a reproduction of the reported engagement. It does not explain a truly head-on failure. Evidence and commands are in `/tmp/claude-1000/nova-pdc-speed-20261219/`. Unlocked manual fire is a separate [sprint task](../20261219-122530/TASK.md); no firing logic changed.

## Combat-locked PDC tracking trial

The preserved fixture omitted the point-defense ownership plugin. The trial added it with rendering off. Its baseline matched all 812 preserved rows on all original fields. The trial ran the original 64 Hz paths with private, silent startup on CPUs 22 and 23.

At 2,000 m/s with a 300 m offset and fire pressed at 808 m:

| Variant | Valid firing ticks / valid ticks | First valid shot | Valid rounds / sphere misses | Fallback firing ticks | Press error / cone |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 0 / 8 | none | 0 / 0 | 2 | 5.169 / 3.651 deg |
| Validity only | 0 / 8 | none | 0 / 0 | 0 | 5.169 / 3.651 deg |
| Validity and doubled correction rate | 3 / 8 | 0 | 5 / 0 | 0 | 2.242 / 3.651 deg |

The baseline's four fallback rounds missed the analytic sphere. Both gated variants suppressed fire and readiness on all 15 invalid ticks. The combined run matched its repeat and the final-source run byte for byte. Across matched cases it retained 47/47 fast head-on and 90/90 slow late-offset firing ticks. The early fast offset improved from 3 to 17 valid firing ticks without preroll and from 18 to 27 with preroll. No valid emitted round missed the analytic sphere. Maximum combined lead delta versus the independent f64 solve was 0.000046 engine units. Maximum measured yaw step was 2.81251 degrees (authored cap 2.8125, rounded trace).

Gatling and twin controls held both hinges still for 96 settled ticks with +/-0.02 m lateral sample jitter. Acquire, switch, target loss, reacquire, and clear replaced or invalidated the status. Unlocked manual fired two off-cone rounds on the first held tick. The cold Flight Computer assigned and fired 108 rounds in each matched control. These are fixture results, not full-game hit or damage measurements.

`crates/nova_ship/src/sections/turret_section/aim.rs` stamps the valid solution for the target and fixed tick and raises only that lock's correction rate. `firing.rs` holds invalid locked shots before the unchanged muzzle cone. `crates/nova_probe/src/capabilities/snapshot.rs` reports invalid locked lead as not on target. The solver still uses the existing model, and the hinges still saturate. This does not explain an actual head-on failure or the separate trigger-handoff candidate above.

Artifacts: `/tmp/claude-1000/nova-pdc-977-trial/fixture.rs`, `baseline.csv`, `validity.csv`, `combined.csv`, `combined-repeat.csv`, `*-control-*.log`, and `production/trace.csv` and control logs. The original fixture and traces are unchanged.

The affected Rust test targets type-checked. The separate targeted unit-test build exceeded its 155 s budget, so those unit tests were not run. The dev book and web build passed. Full web CI stopped on a formatting warning in the unchanged `web/src/docs-manifest.js`.

## Evidence to collect if the issue recurs

Capture a failed burst from just before the press through release or first shot. Record fire edges, weapon safety and lock, mount authority, the computer firing bit, the trigger latch before and after the ownership pass, and muzzle-attributed `RoundFired`. If the latch stays set, record deployment, cadence, ammo and reload, muzzle-to-lead angle versus the cone, and both hulls' poses and velocities. A shot that misses is not a no-fire event. If the latch clears on handoff, compare two runs that vary only press timing across that handoff. Otherwise, use the actual failing setup and a matched slower run. Identify the gate before changing behavior or refusal copy.
