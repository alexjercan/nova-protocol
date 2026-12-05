# Allow RCS while the player controls a station

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
Taking control of a station must allow the player to use RCS. This is a priority fix.

## Decisions
Use existing finite RCS resources and player control semantics. Do not grant unlimited reserve or change NPC station behavior merely to enable player input.

## Agent findings
Source audit at 8edac0709, before any run. No static gate denies a player
station RCS:
- Switch gives the station `ShipCapabilities` with `rcs_enabled` from the
  default (`crates/nova_scenario/src/objects/switch.rs:557`), and the marker
  observer inserts `RcsIntent` (`crates/nova_ship/src/flight/mod.rs:301`).
- `on_rcs_modifier_start` gates on suspension, `DockedShip::drives` and
  `rcs_enabled` only (`crates/nova_ship/src/input/player/flight_rig.rs:951`).
  A hub has no `DockedShip`.
- The keeper skips player stations
  (`crates/nova_ship/src/flight/station_keeping.rs:160`).
- `rcs_burn_system` suppresses a hub only when `DockedStation::drives` is
  false (`crates/nova_ship/src/flight/manual.rs:301`). At a living station
  the hub drives (`assembly.rs` driver rule).
- `hold_controlled_station_for_approach` zeroes the player's command while
  any hull is on a final DOCK approach to the station
  (`station_keeping.rs:250`). This is silent: no notice and no hint.
- Switch flushes between the marker removal and the new marker, so the
  flight rig respawns (`switch.rs:405`).
- The existing proofs write `RcsIntent` directly: the ECS test
  `rcs_moves_a_controlled_station_at_the_ship_rcs_rate` and the sandbox
  walk `hold_rcs`. No proof drives SHIFT plus mouse on a station.

Baseline real-input run, unchanged product code, `station_switch_sandbox`
on a private display (artifacts in `/tmp/nova-station-rcs/before*`):
- SHIFT plus mouse on the docked, player-controlled SHOP: RCS mode on, the
  intent reads -0.4 local Z, `applied` 1.0, the magazine drains (30 u/s
  base, SHOP is under 65 sections), the hub drives its group, and SHOP
  reaches 1.26 u/s and coasts after release. The walk passes.
- Empty magazine: RCS mode stays on, `applied` 0, no velocity gain.
- Helm with the mouse and Q: SHOP turns 2.6 rad.
- Approach hold: not reproduced. The worker's forced DOCK approach stayed
  without a plan for 120 s, so no final approach formed.
- Station magazines already scale through
  `RcsBudget::capacity_for_sections`; the `RcsBudget::capacity` doc that
  calls a station a root with no design is wrong.

Result: NOT REPRODUCED. No product code changed. The approach hold is a
hypothesis, not a diagnosis. No station authority or safety edit is
approved. The owner later confirmed that station RCS works; no failing case remains for this input request.

Example kept in the tree, uncommitted: `station_switch_sandbox` renames
through the pen, typed keys and Enter, and pushes SHOP with held SHIFT and
mouse motion instead of a direct `RcsIntent` write. Clean walk, probe-free
file: 1920x1080 at UI scale 100 on a private display, sandboxed profile,
no audio. All nine PASS lines appear and the run ends with "cycle complete,
no panic". RCS: SHOP coasts at 1.27 u/s (frame: 12.7 m/s, SHOP and the
docked tender move together). Rename frames show the typed name in the
open title. The parked-tender check now matches the station name as the
Ships detail shows it (`Harbor`, not upper case). Artifacts:
`/tmp/nova-station-rcs/clean-walk`.

Docs: `RcsBudget::capacity` now says stations take the section-count
magazine; the README row describes the pen, Enter and the SHIFT plus mouse
push.

Gaps, not proven:
- Approach hold: a hypothesis only; no final approach formed in the
  fixture, so no conflict is reproduced.
- Save/load of a controlled station mid-RCS: not exercised. No controller
  state changed, so no save schema is affected.
- An RCS-withheld station under real input: the probe step never ran.

Earlier note: the real-input repro. The disposable probe patch is
`/tmp/nova-station-rcs/repro-probe.patch` (SHIFT plus `MouseMotion`, a
per-tick `RCSPROBE` line, and empty and withheld cases).

## Delivery
Reproduce the failed station-control input. Trace control transfer, station markers, flight authority and RCS capability. Fix the owning gate and update its callers and affected documentation. Coordinate with former-ship assignment work; preserve ownership and docking safety.

## Verification
Preserve before/after evidence for taking control and real RCS input. Check finite reserve accounting, return to ship control and save/load if affected. Use isolated display only; never modify the owner's running game or saves. Run affected checks only.

## Closure
The owner confirmed that station RCS works on 2026-12-02 and approved closure.
The retained real-input walk passed nine checks with finite reserve use and
depleted-reserve behavior. No production control fix was required. The
save/load, approach-hold and withheld-input limits above remain untested.
Plain X finite-RCS STOP is separate unfinished work; this closure does not
claim that STOP was implemented.

## Done when
A capable player-controlled station responds to RCS under existing resource rules. Focused proof distinguishes incapable/depleted states from input rejection. Documentation and changelog match the result, with limits recorded.
