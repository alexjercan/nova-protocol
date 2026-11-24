# Station fleets: assigned ships that mine, trade and patrol

- STATUS: OPEN
- PRIORITY: 44
- TAGS: v0.19.0,stations,ai,world

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions. Pairs with the owned station task `20261124-110113`.

## User facts
- Most ships are assigned to a station. The station manages them even
  when they are far away. They fly trade, mining and patrol runs for it.
- Miners go to asteroids and near planets, mine, and deliver ore to
  their station. The player can see ships mining and trading; more
  ships, trade and travel around the world.
- A station is the "heart" of a civilization; a civilization can have
  several stations.
- The escort ships parked at stations today become station workers
  (mining, travel). The player can buy one when it is free to take over,
  or hire one so it comes back ("workers hired by the station").
- Buying a station gives the player all of its assigned ships.
- Ammo crafting stays as is: buy a mining section, or buy ore or ammo.
- Factions at war are not part of this task.

## Agent findings
- Parked hulls and escort slots: `crates/nova_scenario/src/objects/parked_hulls.rs`,
  two escort slots (`web/src/wiki/interface.md:249-274`).
- Sector ships are generated per sector (`sector_ships.rs`); frozen
  sectors hold no live AI.
- Cost risk: the sensor pass is ships x rigid bodies per frame with a
  ray each (`crates/nova_ship/src/input/targeting/sensing.rs:162-198`).
  More ships raise it; measure before and after.

## Done when
- Station workers fly mining and trade runs that change station stock.
- A bought station hands its ships to the player.
- A playable example shows a station's fleet at work.

## Agent findings (design pass 2026-11-24)
- Design page: `tasks/20261124-110113/DESIGN-owned-stations.html` (proposed, not approved).
- No AI mining exists; only player input holds a beam
  (`crates/nova_ship/src/input/player/mod.rs:167-169`). No A-to-B trade
  run exists; visits dock at the nearest station only
  (`crates/nova_world_base/src/station_visits.rs:81-92`).
- Per station today: 2 traffic hulls + 1-3 escorts for hire
  (`clusters.rs:280`, `station_hulls.rs:36`). Proposed roster is 3 at
  ring 1, 6 at a=0.5, 10 at a=1.0.
- Sensor reference: 100 AI hulls, 4.47 ms mean frame, v0.13.2, hardware
  (`tasks/20260913-090620/PROBE-SWEEP.md:117-118`). Not re-measured; a
  lavapipe run cannot isolate the sensor pass.

## Approved decisions (owner approved every page recommendation, 2026-11-24)
- 5 AI miner ore (rec: straight to its hold), 6 hire terms (rec: job fee
  per escort shift from player credits, Repeat for more), 11 sensor
  mitigation (rec: non-combatant workers skip).
- Worker cost follows the owner's 2026-11-24 job-fee rule recorded in
  `20261124-110113` (Decisions): a fee per run, no hourly wage.
