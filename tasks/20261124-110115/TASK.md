# Fleet overview: manage owned ships and stations from anywhere

- STATUS: OPEN
- PRIORITY: 43
- TAGS: v0.19.0,interface,fleet

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions. Needs the station fleets task `20261124-110114`.

## User facts
- A tab lists the player's owned ships and stations: in the Station tab
  or a new overview tab.
- From it the player sees what a station has and orders ships (mine ore,
  follow me, and so on) without docking at the station.
- Today the escort and owned-ship UI is basic and needs more options.
- UI implies state with no prose; corners follow the theme.

## Done when
- The player manages owned ships and stations from anywhere through the
  tab, and a playable example covers it.

## Agent findings (design pass 2026-11-24)
- Design page: `tasks/20261124-110113/DESIGN-owned-stations.html` (proposed, not approved).
- Panes are a closed enum and match arms, no registry
  (`crates/nova_interface/src/pane.rs:66-112`, `:1239`). The Station tab
  is skipped unless docked.
- Escorts have no orders beyond follow and auto-engage
  (`crates/nova_ship/src/input/ai/follow.rs:132`). Frozen owned hulls are
  only reachable through `FrozenSectors`
  (`crates/nova_world_base/src/save/session.rs:738-760`).
- Page has ASCII mockups of the tab and the order set.

## Open decisions (page, Owner decisions)
- 9 where the overview lives (rec: new Fleet tab), 10 remote credit
  transfer (rec: anywhere).
