# Station docking ports: free ports for the player

- STATUS: CLOSED
- PRIORITY: 42
- TAGS: v0.19.0, stations, docking

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions.

## User facts
- When one ship takes a dock, no dock is left and the player must wait.
- Stations get more docking ports, with 1 or 2 free ports at the start.

## Agent findings
- Berth fit is a runtime pose search; a hull that fits no free port is
  not parked (`hull_buy.rs:258`, `parked_hulls.rs:34-37`). Station
  layouts come from `station_layout.rs`.

## Done when
- A player arriving at any station finds a free port in the common case,
  shown in a playable example.

## Agent findings (design pass 2026-11-24)
- Design page: `tasks/20261124-110113/DESIGN-owned-stations.html` (proposed, not approved).
- Ports are `2 + floor(6a)`; ring-1 stations read at most 0.15, so 2
  ports (`crates/nova_world_base/src/station_layout.rs:404-407`). Sale
  hulls take ports - 1 (`station_hulls.rs:151`); parking keeps one free
  (`crates/nova_scenario/src/objects/parked_hulls.rs:469`).
- Player gets "DOCK OCCUPIED", no queue
  (`crates/nova_ship/src/input/player/hints.rs:258`); AI on a Dock order
  waits (`crates/nova_ship/src/flight/order.rs:741`).
- Proposed rule: `4 + floor(6a)`, 2 free after parking, no AI ship takes
  the last free port. Layout success at 4 ports on small stations is not
  measured.

## Approved decisions (owner approved every page recommendation, 2026-11-24)
- 8 port rule (rec: 4 + floor(6a), 2 free, last port kept for the player).

## Build (slice 1, 2026-11-24, uncommitted on master)
- Rule landed: ports `4 + floor(6a)`; sale hulls `ports - STATION_FREE_PORTS`
  (2, `nova_ship` `hull_buy.rs`); parking keeps 2 free; `check` refuses a
  layout with fewer ports than sales + free. `DockAdmission` refuses an AI
  ship (not parked there) a station's last free port (`station_occupied`).
- Sweep (`generated_stations.rs`, ignored test, 3 archetypes x 12
  advancements x 12 civilizations x 16 seeds = 6912 layouts): before
  (`2 + floor(6a)`) 0 failed, 0 redrawn; after (`4 + floor(6a)`) 0 failed,
  0 redrawn in every cell. No fallback needed.
- Proof: unit test
  `an_ai_ship_is_refused_the_last_free_port_and_the_player_takes_it`;
  station, dock, parked, frozen lib tests pass. Example
  `examples/playable/station_ports_sandbox.rs`: live run (lavapipe) passed the
  staging check (4 ports, 2 for sale, 1 AI visitor docked, 1 free, waiting AI
  visitor refused `StationOccupied`, player admitted).
- OPEN (blocks the example's player-dock step): about one frame after an AI
  visitor docks next to the parked sale hulls, the visitor and a sale hull
  lose their ports and break up; ships near the station are thrown km away.
  Seen in 4 of 4 runs, seed 13, visitor `cluster_0_1_4_hull_1`. The docked
  visitor's design envelope overlaps 0 parked collider pairs, so the berth
  pose is clear; the cause is in the dock dynamics, not measured yet.
- Skipped: workspace tests, clippy, live runs of `system_station_buy`,
  `system_station_orbit`, `news_0160_station_orbit`, `system_station_visits`
  and `shipyard_sandbox` (compiled only).

## Crush (2026-11-24, uncommitted on master)
- Cause: avian 0.8 XPBD joint projection, not Nova forces. Each point and
  angle constraint is projected along its own error with the scalar inverse
  mass `n . W n`, so the bodies move along `W n`. When `W` has a condition
  number above `3 + 2 sqrt(2)` (5.83), one rigid projection leaves a larger
  error than it found. A station (mass 117, inertia 293 about one axis) is a
  light hub: the lever to its ports gives `W` a condition number of 8.5
  (visitor joint) and 6.9 (one sale hull). With 3 hulls on the hub the serial
  pass grows the error each substep; spin e-folds in about 7 ticks and the
  ports break about 1 s after the third dock.
- Evidence: a bare avian replay of the dumped post-dock state (no Nova
  systems) explodes; stable with 2 hulls, with an isotropic hub, or with the
  hub inertia x10; more substeps make it worse. Ruled out: stale contacts,
  the helm wrench, mass churn, the quaternion cover, the gyroscopic step,
  the f32 quantum, `shifted_tensor`, `with_basis`.
- Fix: every docking joint gets point and angle compliance 1e-6
  (`DOCKING_JOINT_COMPLIANCE`, `connection.rs`, set in `connect`, so request
  and restore both get it), with a TODO to delete it when avian solves a
  fixed joint as a 3x3 block. Replay: stable for 3 to 10 hulls, 6 and 24
  substeps, hub inertia down to x0.125.
- Older than slice 1: v0.18.0 builds the same rigid `FixedJoint` star
  (`connection.rs:426` at the tag) on avian 0.8.0, and a 4-port station there
  parks 3 sale hulls. Slice 1 made it reachable at small stations.
- Proof: `a_light_station_holding_three_heavy_hulls_stays_still` (fails at
  tick 25 with compliance 0, passes with the fix); `nova_ship --lib dock`
  110 pass; `nova_scenario --lib parked`, `nova_world --lib dock` pass. Live
  run: visitor docks, staging PASS, assembly holds; frame `frames/ports.jpg`.
  Sweep: 6912 layouts, 0 failed, 0 redrawn.
- OPEN: the player-dock step still fails, for another cause. The player
  starts docked at port 3805 and undocks; the visitor then docks at the next
  port 3807, and its thruster section stands in 3805's DOCK corridor for the
  player's hull. After 300 s the approach ends `NoSafeDockPath`. Admission
  and the sandbox check only the parked hulls, not the corridors of the
  ports left free.
- Skipped: workspace tests, clippy, a live v0.18.0 run.

## Reachable free port (2026-11-24, uncommitted on master)
- Cause: admission counted free ports only (`station_occupied`). An AI ship
  could dock where its hull stands in the DOCK corridor of the last free
  port the player can reach. Seed 13: a visitor at port 3807 put its thruster
  in 3805's corridor; the player's approach held 300 s, then
  `NoSafeDockPath`.
- Fix: `DockCorridors::may_take` (`flight/dock_corridor.rs`). A ship that
  `DockAdmission::kept_off_last_port` names may take a pair only if another
  free port keeps a clear corridor for the player's hull. The check builds
  the planner's own `CorridorSweep` (shared with `plan`), tests it against
  the visitor's berth volume with one parry shape cast, and casts it into the
  world without the player, the visitor and that port.
- Where: port choice plus a backstop. The DOCK approach selects only pairs it
  may take and drops a held pair that turns false; with none, it waits and
  the wait never counts toward the blocked bound. `drive_ship_orders` gates
  the one AI station request on the same answer. Reason: the request
  captures on `best_candidate`, not the selected pair, so the choice alone
  cannot stop a capture at a blocking port.
- Second cause, found live: a waiting approach still held the station's dock
  turn (longest engaged ranks first), so the kept-off visitor starved the
  player's approach. An approach that every free pair keeps off
  (`keeps_off_every_pair`) now takes no turn.
- Seed 13 result: the two free ports stand so close that a visitor at either
  blocks the other for the scavenger hull, so no visitor docks. The sandbox
  stops at the first visitor the station keeps out and asserts either
  `StationOccupied` (1 free) or kept off every free port (more free).
- Proof: `an_ai_visitor_never_docks_where_its_hull_blocks_the_players_last_free_port`
  (docked at the middle port before the fix) and
  `a_visitor_kept_off_every_port_leaves_the_dock_turn_to_the_player` (no
  report in 12000 ticks without the turn rule). Filtered tests pass:
  `nova_ship --lib` dock 112, order 41, station 58, parked 3,
  docking_section 65; `nova_scenario --lib parked` 2, `nova_world --lib dock`
  4, `nova_world_base --lib station` 50. Live run (lavapipe, seed 13): every
  step passes; the player armed 0.4 s after its order and docked in 52 s.
  Frame `frames/player-docked.jpg`.
- Parking: sale hulls stand clear only of each other free port's
  `approach_lane` (1x1x3 cells, `parked_hulls.rs:684`), narrower than the
  corridor (the scavenger sweeps about 9.6 u wide), so a sale hull can block
  a reserved port in principle. Not changed: parking is design-space and the
  corridor geometry reads live colliders. On seed 13 the world cast with the
  sale hulls in place was clear for both free ports.
- Skipped: workspace tests, clippy, other examples live.

## Independent ports (2026-11-24, measured, stopped before the fix)
- Goal: a hull of the largest visiting size, docked at any port, never
  blocks the DOCK corridor of another port.
- Geometry factored out, no behavior change: `PortExtent`, `CorridorSweep`,
  `berth_volume`, `dock_berth_gap` and the corridor constants moved to
  `nova_ship/src/sections/docking_section/berth_room.rs`; the live planner
  (`flight/dock_corridor.rs`) calls them. Design-data side in the same file:
  `PortExtent::of_design` (the `design_envelope` boxes, skin included),
  `DesignPort`, `first_blocked_corridor` (berth volume vs corridor sweep,
  one parry cast per ordered pair). These have no in-tree caller until a
  layout rule is chosen. `nova_ship --lib dock`: 112 pass.
- Visiting hull: generated hulls (every role the band builds, 12
  civilizations, 6 seeds) measured about each of their ports. Generated
  ships open their ports sideways (`ship_layout.rs:10`), so a visitor docks
  broadside: its swept radius is about half its length. The best port of
  each hull gives the same bound as the worst.

  | a | swept radius, generated (u) | station clearance ceiling (u) |
  |---|---|---|
  | 0 | 14.5 | 10 |
  | 0.15 | 18.0 | 13 |
  | 0.25 | 22.8 | 15 |
  | 0.5 | 36.3 | 20 |
  | 1 | 60.4 | 30 |

  Start hulls (authored, end-on ports): salvage_hauler 9.56, raider 7.44,
  light_freighter 7.34, mining_tug 7.03, interceptor 6.53, patrol_picket
  5.90.
- Before (6912 layouts, this bound): every layout of every archetype and
  advancement has at least one blocked corridor (100 %). Ordered pairs
  blocked: 63 to 98 % (ring a 0 1500/2304, yard a 0 1452/2304, spire a 1
  16860/17280). Every layout also has a port whose corridor meets the
  station's own envelope, except ring a 0.15 (132/192) and spire a 0.15
  (156/192).
- Why the layout cannot fix it: ports open level only, on four faces
  (`station_layout.rs:1051`). Two ports on one face need a lateral spacing
  of two swept radii (29 u at a 0) on a station at most 20 u across
  (`station_ceiling`, `station_layout.rs:391`); two ports on adjacent faces
  meet at the corner for any spacing the ceiling allows. So at most the two
  ports of one opposed pair can be independent: 2, against 4 to 10
  required. Stations would have to grow to about 3x their ceiling.
- Stopped after step 1 by the brief's rule. Not built: the `check`
  refusal, the placement filter, parking, the sandbox, the frame. Drafts in
  the session scratchpad only.
- Options:
  1. Grow stations to hold independent ports (ceiling about 3x). Large
     redesign; sector spacing and the 400 m body limit move too.
  2. Dock generated hulls end-on: a bow port gives a swept radius near the
     half-width, close to the start hulls (6 to 10 u). Needs a ship layout
     rule change and a new measurement; independence at 4 ports on a 10 u
     station is still not proven.
  3. Keep one kept port independent of the others only (the others on the
     opposite face), and let visitors use the rest while the live corridor
     rule allows. Sales and visitors on one face still crowd each other.
  4. Keep the live rule as landed (`may_take`) and accept fewer visitor
     docks; widen parking to the same corridor rule
     (`parked_hulls.rs:684` `approach_lane` is 1x1x3 cells, the corridors are
     12 to 29 u wide at a 0).

## Kept port (2026-11-24, uncommitted on master)
- Rule (option 3): every station names one kept port. No AI ship docks
  there, and no AI ship or parked sale hull docks where its hull stands in
  the kept port's DOCK corridor. Other ports need not be independent.
- Content: station designs carry `kept_port` (a Docking section id); lint
  refuses an unknown id. Runtime marker `StationKeptPort`.
- Layout: `station_layout.rs` opens the kept port first on a level face;
  every other port goes where the band's largest visitor
  (`station_visitor`, the measured `STATION_VISITORS` table) docked there
  stands clear of the kept corridor (`DesignPort::blocked_by`). `check`
  refuses `BlockedKeptPort`; the generator redraws. Ports `4 + floor(6a)`.
- Runtime: `may_take` refuses the kept port and any port whose hull would
  block the kept corridor; `DockAdmission::kept_port`; `free_ports` gone.
- Parking: sale hulls `ports - 2`, never at the kept port, fit by
  `blocked_by` with the real sale hull; `approach_lane` deleted.
- Start: a Start berth takes only the kept port, so a fresh game starts
  docked at it.

## Own-hull corridors (2026-11-24, uncommitted on master)
- Owner, after playing `station_ports_sandbox`: "ports placed inwards make
  it not possible to dock certain ships".
- Rule: every port's DOCK corridor, sized from the band's largest visitor,
  meets nothing of the station itself, sections and skin plates
  (`DesignPort::meets_own_hull`, design data, the live planner's cast).
  `check` refuses `PortIntoOwnHull`; port and turret mounts keep it while
  they place (`last_keeps_corridors`). One visitor size serves every port:
  the largest visitor is also the largest hull that docks anywhere.
- Before (kept rule only, 4 civilizations x 4 seeds = 16 layouts a band):
  every layout of every band has a port into its own hull with the full
  visitor (100 %, kept port included). With the visitor's front at 0, ports
  into the hull: ring 32 to 132 of 64 to 160, spire 4 to 32, yard 16 to 44;
  kept port into the hull up to 16 of 16 (ring a 0.75). Half-size visitors
  gave the same counts: the cause is geometry next to the port (a rim or
  deck standing proud of the port face).
- Infeasible as measured: the visitor hulls reach 0.5 to 5.5 u past their
  own port (`front` below 0). Past 0.75 u (berth gap less corridor skin)
  such a hull meets plating flush with the port face, past 1.75 u the
  port's own backing block. With the full table, 144 of 144 layouts fail
  (1 civilization x 4 seeds, every band). The live corridor refuses those
  hulls the same way.
- Choice made, visible: `station_visitor` clamps `front` at 0 (a hull whose
  port is its foremost point), with `TODO(20261124-110116)` in
  `station_layout.rs`. Options:
  A. Generated ships open their ports proud of their hull (front >= 0),
     then measure the table again and remove the clamp. Root fix.
  B. Station ports on booms 1 to 5 cells proud of the face.
  C. The clamp (landed).
- Second cause found by the sweep: rings of civilizations that know a
  truss part (5 of 12) failed every layout from a 0.2 (640 of 6912): a
  strut backs no port, so ports sat inside a strut rim. Fix: the outer
  ring's flat run on each level face is solid (`ring_frame`).
- After (6912 layouts, release sweep): 0 failed, 0 ports into their own
  hull, every kept port clear. Redraws 0 everywhere except ring a 0.5,
  7 of 192 (3.6 %); 0 before.
- Proof: `a_port_whose_dock_corridor_meets_the_station_itself_is_refused`
  (station_layout), `a_port_corridor_meets_its_own_hull_only_where_a_box_stands_in_it`
  (docking_section), the ignored sweep in
  `nova_authoring/tests/generated_stations.rs`.
- Live run (lavapipe, seed 13, `station_ports_sandbox`): FAILS. No AI
  visitor docks at a port that is not the kept one, so no frame was saved.
  - One of the two sale hulls parks ('Maris industrial Mk 1' at
    `dock_0`). The other, 'Maris scavenger Mk 1', is not parked: with its
    real extent, every free port it could take blocks the kept corridor.
  - Visitor approach: every pair it may take is refused by the live
    corridor cast. The first blocker is skin decor (an industrial radiator)
    of the parked hull at about 30 u. Every pair whose corridor is clear is
    the kept port, which `may_take` refuses. The approach holds with no
    pair. After 900 s the visit withdraws, and after 1200 s the step stalls.
  - With no hull parked (a trial rule, reverted), the corridors of all three
    other ports still meet the station's own skin decor (an industrial duct
    or radiator, at about 36.6 u). `design_envelope` contains section boxes
    and skin plates, but no decor, so the layout rule cannot see it.
  - With decor left out of the cast (a debug trial, reverted), the visitor
    still holds with no plan. It was not traced further.
  - Because the other ports are not independent of each other, the sandbox
    now sends visitors until the next one has no clear pair
    (`DockCorridors::has_clear_pair`). It asserts that at least one
    visitor is docked at a port that is not the kept one, so the run now
    fails loudly at that check.
- Open:
  1. Decor in the corridors: the decor solver keeps decor out of the port
     corridors, or `design_envelope` includes decor.
  2. The front clamp (options A/B above).
  3. Parking uses real hull extents, so fewer sale hulls park than
     `ports - 2`.

## Decor and visitor plan (2026-11-24, uncommitted on master)
- Decor rule: the decor solver never puts a piece, or the plate it seats
  on, in a port's DOCK corridor, nor past the bare hull about that port
  (`skin_decor::DecorKeepOut`, judged per port on the shared
  `berth_room.rs` geometry). It is a solver rule: decor that does not fit
  is not placed; no fallback ignores it. Every solve caller passes a
  keep-out (live skin, section preview, skin report, editor, probe
  snapshot, base greeble census, the bench examples).
- Visitor no plan, cause 1: the sale hull parked at `dock_0` stood in the
  `dock_1` and `dock_2` corridors (its decor first). Fixed by the decor
  rule and by parking: a sale hull parks only where one free port that is
  not the kept one stays open to the band's largest visitor
  (`DesignPort::leaves_one_open`, `StationVisitorHull` on the station
  root). A sale that fits nowhere is not parked and is logged at info.
- Visitor no plan, cause 2 (run-dependent): a rock's forecast sphere
  (Metal asteroid, radius 44 u, centre about 70 u from the corridor entry)
  refused all three free ports for a visitor of radius 7.65 u (clearance
  26.73 u); the shape cast found every corridor clear. The kept port was
  clear, so `dock_approach_target` took its "full to this ship" branch:
  the visitor waited off the station without end, unlogged, never counting
  toward `NoSafeDockPath`. Which visitor goes first is the nearest AI ship
  at that moment, so a smaller hull (radius 6.2 u) docked in other runs.
  Fix: the full-wait applies only when no pair was refused; a blocked
  corridor beside a clear kept port holds and fails at the 300 s bound.
  Proof: `a_visitor_whose_free_ports_are_blocked_beside_the_clear_kept_port_holds_then_fails`
  (fails on the old rule with no report; passes now).
- Sales, measured (temporary census, 48 stations per band, sales planned
  `ports - 2`): the old rule fits 96/96 (a 0), 238/240 (a 0.5), 384/384
  (a 1). With the visitor port rule, 0 sales fit at any band, and 0
  stations fit even one sale: every non-kept port's corridor is blocked by
  a band hull docked at another non-kept port. So generated stations sell
  no hulls now. Owner decision needed: port spacing in the layout, or
  sales parked off the ports.
- docked_helm drift: caused by 5b4df9c06. Its compliance on the angle
  constraint let a docked pair bend about 0.2 deg (0.1978 deg against the
  0.2 limit; rigid 0.0685 deg). Point compliance alone (1e-6) still holds
  three hulls on a light station; drift 0.069 to 0.079 deg. Limit
  unchanged.
- Live run (lavapipe, seed 13, `station_ports_sandbox`): PASS. One
  visitor docked at a free port, the next refused, the player docked at
  the kept port. Frame: `frames/visitors-docked.jpg`.
- Sweep (release, 6912 layouts): 0 failed, 0 ports into their own hull;
  redraws 0 everywhere except ring a 0.5, 7 of 192 (3.6 %). Same as
  before this change.
- Open: a refused visitor holding a blocked corridor keeps the station's
  dock turn, so the player's approach waits up to 300 s for it to fail
  (seen before this change too, run 3). The `station_visitor` front clamp
  stays.

## Sale spots (2026-11-25, uncommitted on master)

Owner decision 2026-11-25: hulls for sale wait beside the station, not at a
port.

- Rule: `sale_spots` (`nova_ship/src/sections/hull_buy.rs`) puts the
  `ports - STATION_PORT_SURPLUS` hulls in two rows along station X, even
  hulls above every DOCK corridor rim and station corner, odd hulls below,
  `STATION_OFFER_CLEARANCE` (100 m) apart. Each spot is checked on the live
  berth geometry (`DesignPort::corridor` for `StationVisitorHull`, and
  `section_colliders_overlap` against the station). A refusal
  (`SaleSpotFailure`) or a missing visitor panics in `park_pending_hulls`.
- Hold: `SaleSpot(Transform)` in the station-root frame;
  `hold_sale_spots` (FixedUpdate, before the avian step) writes pose,
  `v + w x arm` and `w` each tick. Rejected: coasting (a station keeps a
  world attitude, so a coasting hull drifts in a well) and a joint (the
  crush instability).
- Buy: the root takes the hull at its spot, undocked, with the spot's
  motion; `shift_chase_cameras` moves the view with it. No port fit, so
  no fit failure. The old hull parks `Owned` where it stood and docks again
  (`dock_parked_hulls`). Board of an `Owned` hull keeps `HullBuyRedock`.
- Removed: `DesignPort::leaves_one_open`, `blocked_by_hull`, the info log,
  port parking for sale hulls. `STATION_FREE_PORTS` is
  `STATION_PORT_SURPLUS`, `HIRE_OFFER_CLEARANCE` is
  `STATION_OFFER_CLEARANCE`. Hires start past the outermost sale spot.
  Admission keeps the `ParkedHull` berth exemption: only `Owned` hulls
  dock now.
- Saves: `FrozenParkedHull.pose` holds the spot. No format change, no
  breaking mark.
- Proof: `every_hull_for_sale_waits_at_a_spot_clear_of_every_port_corridor_and_the_station`
  (nova_ship), `a_hull_bought_at_its_sale_spot_flies_from_there_and_the_old_hull_stays_docked`
  (nova_scenario), `a_station_brings_back_its_hull_for_sale_at_its_spot_and_its_visitor_docked`
  (nova_world, `serde`).
- Sweep (release, 6912 layouts, one sale catalogue per civilization and
  band; per-station catalogues ran past 47 min and were stopped): 0
  failed, 0 spot refusals; redraws 0 except ring a 0.5, 7 of 192 (3.6 %),
  as before. Hulls for sale placed of `2 + floor(6a)` wanted, furthest spot
  from the station root: a 0 1152/1152 364 m, 0.05 1152/1152 390 m, 0.1
  1152/1152 431 m, 0.15 1152/1152 431 m, 0.2 1728/1728 489 m, 0.25
  1728/1728 537 m, 0.34 2304/2304 595 m, 0.5 2880/2880 979 m, 0.67
  3456/3456 1183 m, 0.75 3456/3456 1196 m, 0.84 4032/4032 1387 m, 1.0
  4608/4608 1549 m.
- Live `system_station_buy` (lavapipe): PASS. 4 ports, 4 free, 2 hulls for
  sale at spots 347 m and 320 m from the station root, buy at the spot,
  retire and thaw, board, save and Load. Frame: `frames/sale-spots.jpg`
  (the bought hull flying free at its spot; the station is out of shot).
  The board step closed the interface with the toggle key; the board's
  port swap moves the interface to the Ship pane, where that key opens the
  catalogue. The walk now waits for the dock and closes with Escape.
- Live `station_ports_sandbox` (lavapipe): FAIL, not from this change. The
  first visitor's first-ranked pair is blocked by `rock_0` "0.00 u along
  the corridor"; it holds 300 s and fails (`NoSafeDockPath`). Same failure
  with every parked hull despawned before the visits (temporary
  instrumentation, removed).
- Open: spots far out at high advancement (1.5 km at a 1). The world
  generator places a station clear of rocks by its own clearance only, so
  a spot is not checked against rocks or other bodies; a held hull pushes
  what it meets. A held hull a ship strikes is back at its spot next tick.
  Escorts for hire in a well still coast through port corridors.

## Rock forecast (2026-11-25, uncommitted on master)
- Cause: the corridor forecast refused a pair when a forecast sphere came
  within `radius + clearance + com_radius` of the centre-of-mass line. The
  leg clearance (26.73 u) is an entry distance, not a corridor width. Seed
  13: `rock_0` (radius 44.05 u) stood 68.8 to 69.7 u off the line, inside
  that keep (72.99 u), and refused all 6 non-kept pairs; the live shape cast
  found every one clear. The earlier PASS had a smaller first visitor (85
  plates); which visitor goes first is the nearest AI ship, so the run is
  timing-dependent.
- Fix: `forecast_blocker` (`flight/dock_corridor.rs:104`) casts each field
  body's own solid colliders, moved along its forecast path (offset,
  rotation, spin), against the same swept corridor volume and skin as the
  live cast (`CorridorSweep::first_contact`, `berth_room.rs:278`, parry
  `cast_shapes_nonlinear`, one 1 s step per call; a cheap bound skips steps
  far from the corridor). `clearance` now sets only the entry.
- Turn starvation (seen in the first live run after the fix): a visitor
  holding for a blocked corridor kept the station's dock turn, two AI
  holders ran 300 s each and the player waited 600 s. `dock_turns`
  (`autopilot.rs:1123`) now ranks armed first, then not holding, then
  longest engaged. The earlier "Open" item is fixed.
- Proof: `a_rock_beside_a_clear_corridor_holds_no_dock_approach_and_the_hull_docks_clear_of_it`
  (no dock in 12000 ticks on the old rule; passes now) and
  `a_dock_approach_holding_for_a_clear_corridor_yields_the_stations_turn`
  (`flight/tests/dock.rs:1269`, `:1604`).

## Proud ports (2026-11-25, uncommitted on master)
- Rule (option A): a generated ship opens its docking ports proud of its own
  hull. Docks mount right after the controllers, before weapons and the
  intake (`Draw::fit_dock`, `ship_layout.rs:2238`): a candidate with a
  filled cell on or past the port plane is skipped, then the exact gate
  reads the design envelope with skin (`port_behind_hull`, `:2501`). The
  mounted face planes go into `Grid.port_planes` and `Grid::fits` refuses a
  later cell on or past them. `check` refuses a design with hull past a port
  face (`PortBehindHull`, `:2642`); the generator redraws.
- Removed: the `station_visitor` front clamp and its TODO. `STATION_VISITORS`
  is re-measured (front 0.0 in every row; swept radius 14.5 to 66.4 u).
- Census (12 civilizations x 6 seeds x every role, 576 ports per band):
  ports past their own face before 146 to 472 per band (worst front -0.50 u
  at a 0, -5.50 u at a 1); after 0. Redrawn after: a 0 1, a 0.05 5, other
  bands 0.
- Doctrine sweep (128000 hulls, 32000 wrecks): before 0 fails, redrawn
  11.7 %, most sections 2000; after 0 fails, redrawn 0.1 % (Armored a 1
  0.2 %, Scavenger a 0 1.2 %, all else 0.0), most sections 1999, 0 wreck
  fails. Docks first also removed most redraws.
- Station sweep (6912 layouts, full visitor): 0 failed, 0 ports into their
  own hull; redraws 0 except ring a 0.5, 7 of 192 (3.6 %), as before. Sale
  spots all placed; the furthest spot moved out with the wider visitor
  (a 0 364 m, a 0.5 1029 m, a 1 1598 m; before 364, 979, 1549 m).
- Proof: `every_generated_ship_opens_its_ports_proud_and_check_refuses_a_hull_past_one`
  (`ship_layout.rs:4140`). `a_wreck_whose_seeded_plans_all_fall_short_is_its_cumulative_pass`
  re-pinned to seed 1,078,648,573 (the old seed's plans no longer all fall
  short). `a_pinned_window_generates_the_recorded_bodies` digest re-recorded
  (generator output moved, not the canonical text).
- Frame `frames/proud-ports.jpg`: `faction_doctrines` civilizations 0 (top)
  and 12 (bottom), before (left, `tasks/20261123-093539/frames`) and after
  (right). Civilian and industrial hulls are unchanged; scavenger and
  armored hulls moved their ports and some fittings.
- Harness fixes found by the live runs (examples only):
  `station_ports_sandbox` jumped the player onto a sale spot (both on the
  portless axis; the hulls broke and the player lost its port):
  `wait_spot` (`station_ports_sandbox.rs:347`) pushes the wait out clear of
  every parked hull. `system_station_buy` berthed the player by teleport at
  the most outward free port, inside the docked old hull beside it (296
  contacts, the old hull lost its intake and beam, the board step stalled):
  `clear_berth` (`system_station_buy.rs:751`) takes the first free port
  whose berth meets no other body, and panics if none.
- Live (lavapipe): `station_ports_sandbox` seed 13 PASS (an 81-plate visitor
  docked at a non-kept port, the next one kept off, the player armed 0.5 s
  after its order and docked at the kept port). `system_station_buy` PASS.
  `system_encounters` PASS (dock with a generated caller). `faction_doctrines`
  walk 0, 7, 12, 18: 4 PASS.

## Done when check (2026-11-25)
- "A player arriving at any station finds a free port in the common case,
  shown in a playable example": `station_ports_sandbox` shows it on seed 13
  (kept port free with a visitor docked and another kept off), and the
  sweeps show every generated station keeps a kept port and corridors
  clear of its own hull. Not shown: a sweep over many seeds of live
  arrivals, and arrival at a station whose free ports are all held by
  AI hulls in flight (the kept port carries the common case). Not closed.

## Closed (2026-11-25)
Done when is met by station_ports_sandbox and the sweeps. Known limits,
not tracked: neighbouring ports on a small station are not independent
of each other; sale spots are not checked against rocks and stand up to
1.6 km out at advancement 1; escorts for hire coast through corridors.

## Owner change (2026-11-26): independent ports
- Owner: "dock sections on a station *MUST* allow multiple ships to dock,
  right now you place 3 next to each other which is bad (this is an
  example of what I noticed on the starter station) - if needed make
  stations larger to support multiple dock sections (for example can add
  more arms to the station)".
- Rule: every port of a station holds a ship at the same time. A hull of
  the largest visiting size docked at any port never blocks another
  port's DOCK corridor. `check` refuses a layout that breaks it; the
  sweep proves 0 failures. This takes option 1 of "Independent ports"
  above: stations grow (arms carrying ports) as far as the rule needs.
- Reopened for this change. The closing note's limit "neighbouring ports
  on a small station are not independent" is no longer accepted.

### Result (2026-11-27, uncommitted on master)
- Reading of the owner's words: ports on arms. A mast on the station Y
  axis carries `ceil(ports / 4)` levels. Each level carries at most 4 arms,
  one on each level axis (+X, -X, +Z, -Z). An arm is a run of struts out to
  a block that backs a level port. The port face stands `ARM_MARGIN` (1 u)
  past the swept radius of the largest visitor, and past the core. The
  levels stand 2 swept radii + 1 u apart. Seats shuffle on stream
  `kept_port`; the first is `dock_kept`.
- `check` refuses `BlockedPort { port, berth }` on any blocked ordered
  pair. A port that would be blocked is not placed, so the redraw loop
  takes over.
- Sweep (`every_base_station_lays_out_its_ports_over_a_wide_sweep`, 6912
  layouts, 249,984 ordered port pairs): blocked pairs 178,560 before, 0
  after. 0 failures, 0 redraws (7 before). 1820 s release.
- Largest station clearance per band, before / after: a 0 99 / 166 m,
  a 0.2 132 / 354 m, a 0.5 191 / 594 m, a 0.84 261 / 1380 m, a 1 291 /
  1514 m.
- Furthest sale spot, before / after: a 0 364 / 338 m, a 0.5 1029 /
  1258 m, a 1 1598 / 2578 m. Every hull for sale is still placed.
- Limits moved: station ceiling 100-300 m to 166-1514 m (core stays
  100-300 m); station clearance max 400 m to 2000 m
  (`SECTOR_STATION_CLEARANCE_MAX`, ships keep 400 m); cluster extent max
  8 to 9 km; worker distance 2-4 km to 2.5-4.5 km; escort hauler standoff
  1 to 2 km; escort leg minimum 10 to 12 km.
- Frames: `ports-before.png` (4 ports, 1 visitor docked, 2 free ports
  packed beside it, no room for a hull) and `ports-after.png` (4 arms, a
  hull at every port, one station).
- Open risk, not fixed: the furthest sale spot (2578 m at a 1, before the
  hull's own reach) can reach past the 2.5 km worker minimum. A worker
  that spawns straight above or below the station can meet a hull for
  sale. Before, the gap was 1598 m against 2 km, also without a guard.
- Live runs (lavapipe, Xvfb, sandboxed XDG): station_ports_sandbox exit 0
  (3 visitors + the player docked, 0 of 4 ports free, 0 overlaps);
  escort_sandbox exit 0 with no `fill_the_miners` (2 escorts follow);
  system_new_game_live_menu exit 0 (start docks the player).
  system_station_buy failed once: after Load, the owned parked hull was
  refused 30 frames ("no eligible port pair") and drifted. It passed on
  the next 2 runs, so the failure is intermittent and was not reproduced
  with numbers. Change in `parked_hulls.rs`: a thawed owned hull now gets
  `velocity + spin x arm`, as a hull for sale already did. The give-up
  warning now prints the nearest pair's gap, opposition, speed and spin.

## Closed (2026-11-27)
- Owner accepted the frames. Ports on arms landed in 1ac253ba7.
- The worker gap above is fixed in 9307f6dcc: workers start past the
  farthest point of the station or a hull for sale, plus a 400 m hull
  and the 500 m margin. Test
  `a_station_worker_starts_clear_of_the_station_and_its_hulls_for_sale`.
- system_station_buy passed 3 of 3 on 1ac253ba7; the intermittent
  refusal did not recur.
- SOS docks at a clear port (fb719c88c), test module
  `tests::rescue_berth` and example `system_sos_docked_station`.
