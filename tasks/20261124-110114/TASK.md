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

## Slice 2a build (2026-11-25)
- Roster: `station_roster` (`crates/nova_gameplay/src/station_fleet.rs:107`)
  gives 1+floor(3a) miners, 1+floor(2a) traders, 1+floor(2a) patrols. The
  cell of a living station plans them 2-4 km out and `assign_workers`
  (`crates/nova_world_base/src/clusters.rs:2164`) gives miner k the k-th
  nearest placed rock of its cluster; a miner with no rock, every trader and
  every patrol run `Idle`. The assignment rides the manifest, the freeze
  record and the save; load refuses an unknown station or site.
- Mining: `ShipOrderDirective::Mine` (`crates/nova_ship/src/flight/order.rs:148`)
  is a helm order like Dock. `drive_mine_orders`
  (`crates/nova_ship/src/flight/mine.rs:88`) flies a GOTO, then holds on the
  RCS beside the rock and holds the beam once aimed and in reach. AI ore goes
  straight into the ship hold (`crates/nova_scenario/src/mining.rs:694`).
- Runs: `drive_worker_runs` (`crates/nova_world_base/src/station_fleet.rs:107`)
  issues Mine and Dock orders only. Full hold, under fire, or cargo with no
  site: Dock home. Docked home: unload every stack that fits, one
  `StationDelivered` per item, leave after 10 s. Failed leg: retry after 30 s
  of play. Gone site: home with cargo, then `Idle`. Station dead, neutralized
  or bought: assignment dropped.
- Kept port: workers dock through the shared DOCK approach, which never takes
  or blocks the kept port.
- Sensors: miner hulls are non-combatant; a non-combatant AI skips the sensor
  pass (`crates/nova_ship/src/input/targeting/sensing.rs:263`) and keeps
  `AIThreat::under_fire` for the run home.
- Frozen sectors: nothing runs off screen. A worker away at freeze keeps its
  hold and assignment; on thaw the run takes its next leg from them.
- Seams for 2b: `WorkerRunType::{Trade, Patrol}` are not flown; traders and
  patrols run `Idle` and station visits treat an `Idle` worker as free
  traffic (`crates/nova_world_base/src/station_visits.rs:523`). Escorts for
  hire are untouched.
- Live proof: `station_fleet_sandbox` (seed 13, 30-unit hold) passed under
  `NOVA_AUTOPILOT=1`: beam held, frame `frames/miner.jpg`, DOCK from 39 u,
  30 WaterIce unloaded, station stock 0 -> 30 at 185 s of play.
- Open problem: in earlier live runs, a DOCK approach armed close to the
  station (25-60 u) by a miner hull overran its deadline 6 times in 5 live
  runs (seeds 10 and 13): the hull turned to burn and back about every 8 s at
  15-30 deg/s and never aligned its port. The final run docked on its first
  armed try, so the cause is not proven fixed. If it comes back, the owner is
  the shared DOCK approach (`crates/nova_ship/src/flight/autopilot.rs:350`,
  deadline and attitude), not the worker run; the worker retries after 30 s.
- Frame-cost gate `stress_many_structures`: skipped. A before set needs a
  HEAD build, and the slice sits uncommitted in the shared checkout (no
  stash, no checkout, no worktree asked). Load during the session was
  5.0-8.7 (1/5/15 min at the end: 2.36 4.32 6.38). Run before and after on a
  quiet host once the slice lands.
