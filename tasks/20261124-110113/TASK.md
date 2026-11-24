# Owned stations: a working home port that runs on upkeep

- STATUS: OPEN
- PRIORITY: 45
- TAGS: v0.19.0,stations,economy

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions. Related: station fleets, fleet overview and docking port
tasks: `20261124-110114`, `20261124-110115`, `20261124-110116`.

## User facts
- An owned station must do something for the player: give things for
  free, or make "income". Its own mining runs bring ore, so crafting at
  it is free or cheaper.
- Not an infinite money generator. Restocking costs credits, and the
  player pays the workers who mine. "Some kind of simulation."
- Buying a station is the final goal. After that the game is about
  expanding: more stations, more ships.
- Explore further first: a design page before the build.

## Agent findings
- Today an owned station earns nothing; no income rule exists
  (`crates/nova_ship/src/sections/station_buy.rs:14`,
  `web/src/wiki/interface.md:274`). Price is about 48-61k cr against
  3k for role goal step 1.
- Pieces that exist: timed craft jobs, station storage, restock on thaw
  (`crates/nova_world_base/src/economy.rs:1-21`), computed station prices
  (`crates/nova_gameplay/src/market.rs:1-20`), `OwnedStationMarker`.
- Role goal step 2 is one owned station
  (`crates/nova_authoring/src/base_content/start_roles.rs:39-64`).

## Open questions (for the design page)
- Upkeep model: worker wages, restock fees, what runs while the station
  sector is frozen (catch-up on thaw).
- What the station gives: free or cheaper crafting, stored goods, a home
  berth, SOS anchor.
- Hold caps so stock cannot grow without bound.
- What "expanding" means as a goal after the first station.

## Done when
- The owner approves a design page in this folder.
- An owned station runs its economy in play, with a playable example.

## Agent findings (design pass 2026-11-24)
- Design page: `tasks/20261124-110113/DESIGN-owned-stations.html` (proposed, not approved).
- Owned station restock is free and moves stock both ways on thaw; it is
  not excluded (`crates/nova_world_base/src/economy.rs:40-56`).
- Stations never craft; only ships run `ShipCraftJob`
  (`crates/nova_ship/src/sections/craft_job.rs:222`).
- Owned stations get no NPC visits (`station_visits.rs:256`, `:281`) and
  keep old-civilization ties: job boards, merits, offences
  (`nova_world_base/src/jobs.rs:291`, `stance.rs:233`).
- Money hole: an item a market keeps none of sells at a flat 0.9 bid with
  no glut and no drift (`crates/nova_gameplay/src/market.rs:150-169`). No
  station keeps ore. Automated trade runs would make this a money machine.
- Proposed model: income is capped by market demand per station, wages
  grow per worker, so net per station peaks and then falls (page, Money
  flow). All rates are provisional and not measured.

## Open decisions (page, Owner decisions)
- 1 off-screen model (rec: ledger settled on read), 2 wages (rec:
  retainer), 3 unkept glut (rec: yes), 4 NPC ledger (rec: owned only),
  7 station price with fleet (rec: unchanged), 10 remote credit transfer
  (rec: anywhere), 12 goal after the first station (rec: open expansion).
