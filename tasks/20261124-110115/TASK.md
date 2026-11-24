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
- Market trade lives in the Inventory pane today, not the Station pane
  (`web/src/wiki/interface.md:249`); the merged tab's Trade button
  switches to it.

## Decisions
- 2026-11-24, owner: one tab replaces both Station and the proposed Fleet
  tab. The tab row becomes Map / Ship / Inventory / Jobs / <one tab>.
- It lists the docked station first with a DOCKED tag, owned or not; then
  owned stations; then ships on no station roster.
- Docked at a station the player does not own: today's Station pane
  content (sale hulls, Workers with Buy and Hire, Buy station with its
  price); no roster, no Make/Keep, no credit transfer. Buying the station
  turns the same row into full management in place.
- Docked at an owned station: full management, plus trade and Board.
- Undocked: full management for every owned station; Make and Keep are
  editable remotely. Trade, Buy, Hire and Board stay docked-only.

## Approved decisions (owner approved every page recommendation, 2026-11-24)
- 9 tab name: "Management" (owner's idea; rec) or "Holdings".
- 10 remote credit transfer (rec: anywhere).
