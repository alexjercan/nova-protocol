# Civilizations fight on contact

- STATUS: OPEN
- PRIORITY: 41
- TAGS: v0.19.0,factions,combat

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions.

## User facts
- Ships of civilizations that are hostile to each other fight when they
  meet, with the normal combat of today.
- No wars yet: no war state, campaigns or fronts.

## Agent findings
- The stance graph only steers each civilization's side toward the
  player. Sides stay Player, Enemy and Neutral, and Enemy vs Enemy reads
  as Own (`crates/nova_gameplay/src/relations.rs:64-72`).
  `sync_civilization_sides` writes only the side toward the player
  (`crates/nova_world_base/src/stance.rs:332-353`). Civilization edges
  only spread stance steps (`stance.rs:96-104`).
- Every reader of `Allegiance` and the authored scenarios depend on the
  three sides.

## Done when
- Two hostile civilizations' ships fight on contact in the open world,
  shown in a playable example; friendly and neutral pairs do not.
