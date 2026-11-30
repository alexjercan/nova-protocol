# Call owned ships back to dock at a station

- STATUS: OPEN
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
