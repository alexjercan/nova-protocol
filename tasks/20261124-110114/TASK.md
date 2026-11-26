# Station fleets: assigned ships that mine, trade and patrol

- STATUS: CLOSED
- PRIORITY: 44
- TAGS: v0.19.0, stations, ai, world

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

## Dock approach oscillation (2026-11-25)

- Claim: fixed. A DOCK approach whose hull turns its port on at the corridor
  entry keeps the RCS and the port hold, and docks.
- Cause: the RCS gate measured the entry distance from the port face
  (`crates/nova_ship/src/flight/autopilot.rs:2382`, before:
  `entry_face.distance(pair.first.face) <= DOCK_CLOSING_SWITCH`). The hull
  turns about its centre of mass, so the turn onto the axis swings the face
  by up to twice its lever (4.5 u on the miner's stern port). The face left
  the tube and the 2 u gate, `rcs_permitted` fell, the error grew over the
  0.4 u/s crumb band, and the port hold
  (`crates/nova_ship/src/flight/autopilot.rs:2847`, `fine || use_rcs`)
  gave way to the drive, which turned the aligned port up to 178 deg away to
  burn. The hull flew about 9 u out and back every 15 s until the deadline.
  Live trace, seed 10 before the fix: 62 u from the station, 134 s left,
  overran with the axes 161 deg apart.
- Delta: the gate is measured from the centre of mass with radius
  lever + `DOCK_CLOSING_SWITCH`. It contains the old region and does not
  change with attitude. Regression test
  `a_stern_port_miner_turning_its_port_on_at_the_corridor_entry_keeps_it_on_and_docks`
  (`crates/nova_ship/src/flight/tests/dock.rs:2168`): miner turn rate
  (1.5 rad/s^2), stern port 4.5 u from the centre, placed at the entry 30 u
  out with the port 90 deg off. Old gate: port turned 20.3 deg off after it
  was on, tick 503. New gate: passes, port held, docks.
- Verified: `cargo test -p nova_ship --lib` filters `dock` (119, includes
  `docking_section`), `mine_order` (3), `autopilot` (16): all pass. Live,
  lavapipe, `NOVA_AUTOPILOT=1`, HEAD plus this fix in a scratch tree (the
  shared checkout panicked at start on in-progress escort hire code, B0001):
  `station_fleet_sandbox` seed 10 PASS (30 IronOre, 0 overruns) and seed 13
  PASS (30 WaterIce, 0 overruns); `station_ports_sandbox` PASS both checks;
  `system_encounters` PASS all five.
- Open problem: `system_station_buy` panics in `berth and dock again`
  (`examples/systems/system_station_buy.rs:806`, every free port's berth
  meets another body). HEAD without this fix fails the same way, so it is
  not this change; owner is the berth search against the parked hulls.
- Open problem: the `SANDBOX_SEED` doc comment in `station_fleet_sandbox`
  still says seed 10 overran; seed 10 now passes.

## Slice 2b build (2026-11-25)
- Trade: `drive_worker_runs`
  (`crates/nova_world_base/src/station_fleet.rs:196`) flies one trip per
  run. Docked home: hand in the balance (`hand_in`, :569), then load the
  station's surplus that the best market in reach takes (`plan_trip`,
  :654). Undocked with cargo: Dock at that market. Docked there: sell into
  `market_demand` at its price, once a stay (`sell`, :720). Then home.
  Empty and broke with no trip: no order, the crew flies its own patrol
  beside the station, and it looks again after `WORKER_RETRY`.
- KEEP shortfall seam: `TODO(20261124-110114)` at the end of `sell`
  (:775). Slice 3 buys the home station's shortfall there.
- Repeat seam: `next_run_starts` (:110) returns true for every run. Slice 3
  gates it on the job fee and the station's Repeat.
- `TRADE_REACH` is 100 km (:104). A civilization's stations stand on
  nearby 50 km lattice nodes with up to 10 km jitter per axis: an axis
  neighbour is 30-70 km off, a face diagonal up to about 101 km. 75 km
  missed a real 77 km pair. Civilizations stand at least 160 km apart, so
  a market is always a station of the trader's own civilization.
- Station geography: a living civilization keeps 1 + floor(2a) stations
  (`station_count`, `crates/nova_world_base/src/sector_stations.rs:116`),
  and advancement reaches 0.5 only about 1,750 km out. Near the start
  every civilization keeps one station, so traders near the start find no
  trip and wait. Seed 10: one station within +-176 km; the nearest
  two-station civilization is [1, 8, 2], 1,749 km out.
- Demand: `market_demand` (`crates/nova_gameplay/src/station_fleet.rs:240`)
  is a stock cap, floor(target x glut_share) - stock, not a rate. The
  design's 200 units/h per market maps to how fast the market's stock falls
  back under that cap: visitor and player buys, and restock drift only at
  thaw. Live stock does not drift, so a market a trader filled buys again
  only after it sells stock.
- Patrol: undocked, no order, so the crew flies the planned loop round the
  station. The shift counts from the first undocked frame; after
  `patrol_shift_seconds` of play (base 3600) it docks home (:493), and
  after the dwell a new shift starts. `PriceTable.stations` is required;
  lint refuses a value that is not finite and above 0.
- Hire migration: escort slots are gone (`station_hulls.rs`,
  `parked_hulls.rs`, `clusters.rs`). Workers for hire are a station's own
  workers that stand by: docked there, or flying no order within
  `HIRE_REACH` (8 km), with an empty hold and balance
  (`StationWorkersForHire`, `crates/nova_ship/src/sections/escort_hire.rs:85`).
  The price is 3/2 of the hull price (`ESCORT_HIRE_FACTOR`, :25). A hire
  freezes the worker and spawns it again where it stood, off the roster,
  under its own id (`crates/nova_scenario/src/objects/fleet.rs:185`). No
  escort coasts beside the station, so none crosses a port corridor.
- B0001: `apply_station_escort_hire_commands` read worker balances and
  wrote the payment in two queries. They are one `ParamSet`
  (`crates/nova_interface/src/station/escorts.rs`); the test
  `the_escort_hire_handler_reads_the_hire_list_and_pays_without_a_conflict`
  initializes the system.
- Freeze, thaw, save: only the assignment, hold and balance persist. A
  thawed or loaded worker derives its leg again from them. A trader may
  freeze in its market's cell (`check_saved_assignments`,
  `crates/nova_world_base/src/save/mod.rs:934`).
- Tests: `a_trader_loads_its_station_surplus_and_sells_it_at_a_market`,
  `a_trader_with_no_surplus_takes_no_order`,
  `a_patrol_shift_ends_after_the_patrol_shift_seconds_and_a_new_one_starts`
  (`station_fleet.rs`),
  `a_hire_takes_a_station_worker_into_the_fleet_and_off_its_roster`
  (`crates/nova_scenario/src/tests/station_hires.rs`). Filtered runs pass:
  `nova_world_base` station_fleet+save (76), `nova_scenario`
  station_hires+station_sales+fleet (2), `nova_interface` station (23),
  `nova_ship` escort_hire+hull_buy (14), `nova_world` frozen (16). Content
  lint: 0 errors, 0 warnings.
- Live, lavapipe, `NOVA_AUTOPILOT=1`, sandboxed XDG:
  - `system_station_hire` PASS (462 s, cycle complete). The walk now
    wants 2 workers; the seed 10 station near the origin keeps a miner and
    a trader (its civilization builds no patrol hull yet). The walk turns
    the miner into a trader with an empty hold first (disclosed fixture):
    a miner out on its run is never for hire. The kill damages every
    flight computer and thruster: a lost computer neutralizes only an
    armed hull, and hired miners and traders are unarmed.
  - `system_station_buy` PASS (219 s), both berths found. The HEAD failure
    at `berth and dock again` is not reproduced in this tree. Likely
    cause: the escorts for hire that coasted beside the station, which
    this slice deletes. Not verified at HEAD (no worktree).
  - `station_trade_sandbox`: FAIL, no `frames/trader.jpg`. Two runs jumped
    1,749 km to civilization [1, 8, 2] and landed the fixture (4020
    PdcRound, keeping 4000; the market buys 8000). In both, a station
    visitor armed its DOCK approach to the home station first (594 u out)
    and never docked; the trader held about 1 km off at 0 m/s with its
    Dock order live, behind the station's turn. Both runs log repeated
    contacts between hulls at the station (up to 8,483 damage in one
    tick; a docking port and a parked hull for sale lost in the second
    run). The second run ran to the 2400 s harness deadline.
- Open problem: positions far from the origin. At 1,749 km a position is
  near 190,000 engine units, one f32 step about 0.016 units. Unproven
  cause of the stall and the contacts above: a slow DOCK close and resting
  contacts cannot resolve at that step. A world origin that moves with the
  player, or two-station civilizations nearer the origin, would unblock
  the live trade proof.
- Pre-existing failure: `nova_probe_cli` test `catalog_drift`
  (`systems_ranges_assert_their_invariant_roster`) wants a roster for
  `system_catalogue_keys`, which has none. Not this slice.
- Done when: mining runs change station stock (2a, live). Trade runs
  change stock in the ECS test only; no live proof. A bought station
  handing its ships over is not built. `station_fleet_sandbox` shows a
  miner at work. The task stays open.
- Seams for slice 3: KEEP shortfall buy in `sell`; Repeat and job fee in
  `next_run_starts`; trade only flies inside the window.

## Far-out docking (2026-11-25)
- Cause of the live stall: f32 rounding in avian's write-back. avian3d 0.8
  `writeback_solver_bodies` adds the step's delta to `Position` once per
  step; a delta under half the position quantum is lost. At the trader's
  station (25816, 189759, 44939) u the quantum is 0.015625 u, and the DOCK
  final close at 0.2 u/s is 0.0031 u a 64 Hz tick: the hull did not move
  for 9,494 ticks and never captured in 12,000. Every velocity under
  0.5 u/s (5 m/s) was lost there; 1 u/s at the 400,000 u edge.
- Fix: `PositionCarryPlugin`
  (`crates/nova_gameplay/src/position_carry.rs:35`). Each step keeps the
  motion the write-back rounded away (`carry_out_of_the_step`, :115) and
  adds it to the solver body's delta the next step (`carry_into_the_step`,
  :78), so contacts and joints see it. A pose write drops the carry; a
  remainder past one quantum on an axis is no rounding and is dropped.
- Farthest distance: proven at the 400,000 u advancement saturation
  (`ADVANCEMENT_SATURATION`, 4,000 km). Temporary runs of the same slab
  test also captured at 1M, 2M, 4M, 8M and 16M u. A floating origin is not
  built; it is the next step only if f32 render or collider error shows
  past 400,000 u.
- Tests: `a_dock_order_at_a_far_market_closes_to_capture` and
  `a_dock_order_at_the_advancement_edge_closes_to_capture`
  (`crates/nova_ship/src/flight/tests/dock.rs:733,740`) fail without the
  plugin and pass with it; `a_slow_body_far_from_the_origin_moves_as_its_velocity_says`
  (`position_carry.rs:175`) moved 0.0 of 2.0 u before.
- Station damage, cause 1: the market's own patrol rammed its station at
  12.46 u/s (impulse 6,395) and threw it to 8-10 u/s. `plan_patrol` drops
  waypoints that do not fit, and a loop of three closed across the
  station's centre; a GOTO leg does not route round a station. Fix:
  `station_patrol_route` (`crates/nova_world_base/src/clusters.rs:2339`)
  flies the longest clear run out and back. Test
  `a_station_patrol_that_lost_a_waypoint_flies_its_arc_out_and_back`.
- Station damage, cause 2: `hold_sale_spots` wrote each sale hull's pose
  every tick, so a spinning station swung the hulls into a rock (6 u deep,
  impulses up to 4,733), and the contacts broke ports. The hold is now a
  bounded velocity hold (1 u/s, 0.1 rad/s return; 10 u/s^2, 1 rad/s^2)
  that never writes the pose (`crates/nova_scenario/src/objects/parked_hulls.rs:490`).
  Test `a_hull_for_sale_carried_into_a_body_rests_against_it_and_never_sinks_in`:
  sank 1.488 u before, under 0.25 u after.
- `catalog_drift`: none of the station sandboxes caused it (they are
  playable examples, not systems ranges). The drift came from
  `system_catalogue_keys` (2d0bbd800), c86311920 and 9ac2029b5. Rosters
  updated, `SYSTEMS_INVARIANTS` 663; the test passes.

## Trade proof (2026-11-25)

No full-game run. Causes read from the earlier sandbox log
(`scratchpad/trader/runs/diag1/run.log`); proof is two void ranges.

- Sale price, not a bug: the log line `trader ... sells 20 'PdcRound' for
  1 cr` is the lot price. PdcRound is priced per lot of 100 (bid 7 cr), and
  `ItemPrice::sell_cr` (`crates/nova_gameplay/src/market.rs:381`) pays
  count x bid / lot, rounded down: 20 x 7 / 100 = 1.4, so 1 cr. The test
  `a_market_factor_prices_the_whole_lot` (`market.rs:1054`) already holds
  the rule. The fixture moved only 20 rounds (stock 4,020, keeps 4,000).
  The 10 Rations for 60 cr are 6 cr each, the reference bid.
- Home dock in 68 min, not a code bug: one DOCK approach per station at a
  time (`dock_turns`, `crates/nova_ship/src/flight/autopilot.rs:1121`;
  test `a_second_dock_approach_to_a_station_waits_until_the_first_ends`,
  `crates/nova_ship/src/flight/tests/dock.rs:525`). A visitor armed its
  approach 594.9 u out at 13:40:29 and docked at 14:21:24; the trader held
  about 1 km off for its turn, then 68.7 s for a clear corridor (body
  20939v1 and the docked visitor), then flew its own 99 u approach and
  loaded at 14:51:04. That is about 512 s of play: about 288 s behind the
  visitor, 66 s corridor hold and 158 s own approach. The world ran at
  about 0.126 of real time, so 512 s of play took 68 min. Design option
  for the owner, not built: a turn taken only near the corridor entry, so
  a far-armed approach at 20 m/s does not hold the station's turn for its
  whole leg.
- Change: `StationFleetPlugin` and `StationFleetSystems`
  (`crates/nova_world_base/src/station_fleet.rs:191,201`) own
  `drive_worker_runs` and `unassign_workers_on_loss`, run while any
  `StationAssignment` is live, and no longer need a `WorldConfig`.
  `NovaWorldBasePlugin` adds the plugin and orders the set after
  `drive_station_visits` and before `post_station_boards`
  (`crates/nova_world_base/src/lib.rs:278`). No behavior changes in the
  game.
- `system_station_trade_dock`: an empty trader 400 m off its home collar
  docks and loads the surplus a market 3 km off buys. Live run under
  Xvfb + lavapipe: 43 s wall.
  `PASS the empty trader docks home (400 m out)`,
  `PASS the trader loaded 6 'SalvagedParts' at home, 37.1 s of play after its order 400 m out`.
- `system_station_trade_trip`: a trader loaded with 6 SalvagedParts flies
  to a market 1.5 km off, sells, docks home and hands the price in. Live
  run: 244 s wall (302 s at 2 km, so the market moved in).
  `PASS the loaded trader docks at its market`,
  `PASS the trader sold 6 'SalvagedParts' at its market for 678 cr`,
  `PASS the trader handed 678 cr in at home: 112.2 s of play out to the sale, 125.2 s back to the hand-in`.
  Frame: `frames/trader.jpg` (the freighter berthed on the market's
  collar).
- Both ranges remove `StationKeptPort` from their stations (disclosed): the
  waystation's one collar is the kept port, and an AI never takes it.

## Done when check (2026-11-26, slice 4)
Every Done when line is now met. Status not changed; the owner closes it.
- Workers change station stock: mining live (Slice 2a); trade live in
  `system_station_trade_dock` (loaded 6 SalvagedParts at home) and
  `system_station_trade_trip` (sold for 678 cr, handed in at home).
- A bought station hands its ships over: `open_owned_ledgers` and
  `own_station_workers`
  (`crates/nova_world_base/src/station_ledger.rs:819`, `:897`); test
  `a_bought_station_hands_its_workers_to_its_books_and_the_player`
  (`station_ledger/tests.rs:576`); live `system_station_workers`
  `PASS the bought station handed its workers over`.
- A playable example shows the fleet at work: `station_fleet_sandbox`;
  `station_workers_sandbox` adds buy and hire.
- Names above in Slice 2b (`HIRE_REACH`, `StationWorkersForHire`) are now
  `OFFER_REACH` and `StationWorkersOnOffer`.
