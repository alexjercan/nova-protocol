# Call owned ships back to dock at a station

- STATUS: CLOSED
- PRIORITY: 34
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-30: "the idea is to be able to call ships back to the
  station, dock them to the station, switch to them and modify them in the
  catalog editor!"

## Decisions
- Proposed, not approved: decision 32 of
  `tasks/20261130-091537/DESIGN-research-and-station-switch.html`
  (version 7) reuses the fleet "Dock at" order and the worker Assignment
  from the Ships detail panel.
- Owner, 2026-11-30: "this was just an idea of how it works, we already
  have this feature with the "idle" thing, so no need to implement this".
- Closed with no change: an owned ship assigned to an owned station with
  run Idle flies home, docks and hands in its hold
  (`nova_world_base/src/station_fleet.rs:557-570`, `:744-746`); the Ships
  detail has Assignment, Hold and the Dock at list
  (`nova_interface/src/ships/detail.rs:502-560`).

## Delivery
1. Confirm what the fleet "Dock at" order and the worker assignment do
   today; close the gap so any owned ship can be sent to dock at a chosen
   owned station and stays docked there.
2. The verb lives in the Ships detail panel.
3. The order saves exactly.

## Verification
- An ECS test: a recalled ship docks at the chosen station and stays.
- A playable example step; frames in both themes.

## Done when
- From the Ships tab the player sends an owned ship to a station, it docks,
  and Switch to it works there.
