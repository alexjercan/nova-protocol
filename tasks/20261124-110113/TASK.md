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
  player pays the workers who mine. "Some kind of simulation." The cost
  model is now the 2026-11-24 decision below.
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

## Open questions (answered on the design page)
- Upkeep model: settled by the 2026-11-24 decision (job fee per run).
  Still open: what runs while the station sector is frozen (catch-up on
  thaw).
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
- Proposed model: income is capped by market demand per station and
  every run pays its fee, so a station with Repeat on earns a bounded,
  passive rate: 3,672 cr/h hold full for 2 miners, 1 trader, 1 patrol at
  10 cr ore and a 2 % fee. Low-value runs (1-2 cr ore) let the fee eat
  the margin. Extra miners pay only while the hold fills; extra traders
  and patrols pay every run (page, Money flow). All rates are
  provisional and not measured.

## Decisions
- 2026-11-24, owner: everything in an owned station's stock is free to
  the owner: crafting inputs, goods taken into the ship, production. Buy
  at bid ends for owned stations.
- 2026-11-24, owner: the only cost is a worker job fee, paid once when a
  job starts. A job is one run: one mining load (until the worker's hold
  is full, then unload), one trade trip, or one patrol shift of a set
  length. Repeat queues the same run and pays the fee again for each run.
  A short balance stops the next run from starting; the row shows it by
  state.
- 2026-11-24, owner: no hourly wages, no restock fee, no settle-time wage
  deduction, no unpaid state, no stand-down for unpaid workers. Workers
  restock: miners bring ore, traders buy the KEEP shortfall at markets
  with station credits.
- The fee scales with the hull: `StationEconomyRule.fee_share_per_run` x
  hull price, every field required. The share is provisional (2 %).

## Approved decisions (owner approved every page recommendation, 2026-11-24)
- 1 off-screen model (rec: ledger settled on read), 3 unkept glut (rec:
  yes), 4 NPC ledger (rec: owned only), 7 station price with fleet (rec:
  unchanged), 10 remote credit transfer (rec: anywhere), 12 goal after
  the first station (rec: open expansion), 13 job fee payer (rec: station
  balance).

## Slice 3 build (ledger)
2026-11-26, agent. Unstaged on master. Statuses unchanged.

Claims:
- Owned stations keep books (`StationLedgers`), settled on read: on thaw,
  on a live read and on a command. There is no per-frame tick
  (`crates/nova_world_base/src/station_ledger.rs:65`, `:373`, `:809`,
  `:851`). The ledger systems run only when content is loaded (`:767`).
- A run pays `fee_share_per_run` x hull price from the station balance when
  it starts. Repeat is per worker. A short balance holds the next run
  (`station_ledger.rs:305`, `crates/nova_world_base/src/station_fleet.rs:840`,
  `crates/nova_gameplay/src/market.rs:575`, rounded to the nearest credit).
- Traders buy the KEEP shortfall with station credits on a sell visit
  (`station_fleet.rs:1020`, `crates/nova_gameplay/src/station_fleet.rs:255`).
  Frozen trade runs do the same (`station_ledger.rs:602`). MAKE runs one
  batch line, free (`station_ledger.rs:427`).
- Owner stock and the station recipe fee are free at an owned station
  (`crates/nova_gameplay/src/inventory.rs:997`,
  `crates/nova_gameplay/src/crafting.rs:103`). Owned stations do not
  restock (`crates/nova_world_base/src/economy.rs:69`).
- An unkept item gets glut past `unkept_target` and drifts out
  (`market.rs:307`, `:556`; demand at `nova_gameplay/src/station_fleet.rs:273`).
- Credits move between the player and a station from anywhere
  (`StationLedgerCommand::Transfer`, `station_ledger.rs:893`, `:1032`).
- The books save and load with no shim. A ledger with no owned station,
  an unknown item or recipe, or a future clock is refused
  (`crates/nova_world_base/src/save/mod.rs:332`, `:980`).
- Every new `stations` field is required; lint fails first
  (`market.rs:857`). Base content regenerated, lint 0 errors.

Tests: nova_world_base save/station/economy/jobs 164 (ledger 12, fleet 6;
rerun after the content gate: 87 ledger/fleet/save); nova_gameplay market/
fleet/inventory/crafting 68, trade_profile 2; nova_interface 77; nova_ship
craft 7; nova_assets mod_binary_resources 18, example_scenario 7, plugin 9;
nova_probe_cli catalog_drift 2.

Examples (lavapipe, Xvfb, sandboxed XDG, wall time):
- `system_station_ledger_fee`: 69 s, 3 PASS, fee 152 cr.
- `system_station_ledger_keep`: 182 s, 2 PASS, sold 6 for 678 cr, bought
  5 Rations for 45 cr.
- `owned_station_ledger_sandbox` smoke: 51 s, PASS for 152 cr.

Live-run defect fixed: the ledger systems ran in the menu before the price
table loaded and failed parameter validation. They now gate on loaded
content (`station_ledger.rs:767`).

Open limits: a KEEP buy happens only on a sell visit; the abstract market
has unlimited credits; a frozen write is refused while its record is
shared; a run in flight at thaw yields at once and the pose does not
snap; owned stations get no visitors; transfers have no player UI (command
and sandbox keys only); recipes read an optional `GameRecipes`.
