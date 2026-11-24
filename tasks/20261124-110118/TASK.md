# Pirate goal: raid any ship

- STATUS: OPEN
- PRIORITY: 40
- TAGS: v0.19.0,roles,progression

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions.

## User facts
- The pirate goal counts raids on any ship: neutral, enemy and others,
  not only friendly traders.

## Agent findings
- Step 1 counts trading hulls the player neutralizes, and each such kill
  is an offence (`crates/nova_gameplay/src/civilization.rs:135-140`,
  `crates/nova_world_base/src/stance.rs:232-255`).
- Step 2 needs an Ally station; a civilization that is not an Ally sells
  to nobody (`crates/nova_ship/src/sections/station_buy.rs:3`, `:90`).
  The census marked the pirate goal out of reach
  (`tasks/20261116-132143/CENSUS-AFTER.md`). Check step 2 again after
  the step 1 change.

## Done when
- A pirate start can finish its goal from play, measured like the other
  roles.
