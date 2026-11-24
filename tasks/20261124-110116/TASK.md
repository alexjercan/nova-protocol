# Station docking ports: free ports for the player

- STATUS: OPEN
- PRIORITY: 42
- TAGS: v0.19.0,stations,docking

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
