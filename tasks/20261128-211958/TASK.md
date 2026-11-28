# Miners: choose the ore to mine

- STATUS: CLOSED
- PRIORITY: 40
- TAGS: v0.19.0, interface, economy

## User facts
- Owner, 2026-11-28: when a ship is assigned to mining, the player
  chooses which resource it mines, like Trade targets let the player
  choose items to trade.
- Owner, 2026-11-28: the choice shows all the available ores in their
  normal order (alphabetical).

## Decisions
- Owner, 2026-11-28, on the proposal in chat:
  - The Ships detail shows an Ore select under Job while Job is Mine.
  - It lists each ore with a rock in reach of the home station
    (`STATION_ROCK_REACH`), alphabetical by item name, each with its
    item icon. An ore with no rock in reach is not listed.
  - The first option is Nearest: today's rule, the nearest ore-bearing
    rock.
  - The choice is per ship, not per station.
  - The rock pick becomes the nearest rock of the chosen ore. When the
    chosen ore's last rock in reach is gone, the ship idles; it never
    changes ore by itself.
  - The choice saves in the worker record and the frozen run, and a
    Load gives the exact state **(breaking)**.

## Agent findings
- Site pick: `mine_site` and `StationSites::mine_site`
  (crates/nova_world_base/src/station_ledger.rs:2209, :2250).
- Ore per rock kind: `ore_for_asteroid_kind`
  (crates/nova_scenario/src/mining.rs:164): stone, iron, water ice,
  carbon.
- The frozen settle already counts one ore per run:
  `AbstractWorkType::Mine { ore, load }` (station_ledger.rs:410).
- Unverified: how many stations have more than one rock kind in reach.
  Count it in the base world first.

## Delivery
1. Count ore kinds in reach per station in the base world.
2. Add the ore choice to the worker run. Change the site pick, the live
   and frozen paths, and the save.
3. Add the Ore select in the Ships detail, a playable example change,
   the wiki lines and one changelog entry.

## Verification
- Unit tests for the site pick by ore and the idle rule.
- A save round trip for the choice; save_continuity.
- Frames of the Ore select in both themes from a small xvfb example,
  silent.

## Done when
- A miner set to an ore cuts only that ore, live and frozen.
- The choice survives save and Load.
