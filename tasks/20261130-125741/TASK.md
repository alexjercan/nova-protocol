# Rename ships and stations

- STATUS: CLOSED
- PRIORITY: 33
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-30: "also being able to rename ships would be nice + also
  stations obviously".

## Decisions
- Proposed, not approved: decision 34 of
  `tasks/20261130-091537/DESIGN-research-and-station-switch.html`
  (version 7): Rename in the Ships and Stations detail panels and the pane
  head, kit `text_field`, 1 to 24 characters, unique among the player's
  ships and stations, owned hulls only.

- Approved 2026-11-30 by the owner: "switch hands over full control
  sounds good", "the rest sounds good" - decisions 23 to 34 of spec
  version 7, with 27 as the owner decided (one flight path) and 32 as an
  existing feature.

## Agent findings
- `dead_station_name` panics when a station's name is not a generated name
  or "Owned station" (`nova_world/src/streaming.rs:446-462`). Any rename
  hits this; it must change here.

## Delivery
1. Rename verb and kit text field for ships and stations.
2. Every name reader follows the new name; the dead-station path accepts
   any name.
3. The name saves exactly.

## Verification
- Unit tests for the name rules; `save_continuity` keeps a renamed ship and
  station; frames in both themes.

## Done when
- The player renames a ship and a station, the new names show everywhere,
  survive a Load, and a renamed station can die without a panic.
