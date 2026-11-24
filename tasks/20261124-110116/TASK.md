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
