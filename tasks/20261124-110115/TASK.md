# Fleet overview: manage owned ships and stations from anywhere

- STATUS: CLOSED
- PRIORITY: 43
- TAGS: v0.19.0, interface, fleet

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

## Slice 5 build (Management tab)
2026-11-26, agent. Unstaged on master. Statuses unchanged.

Claims:
- `InterfacePaneType::Station` is `Management`, always shown after Jobs;
  the docked-only hide is gone (`crates/nova_interface/src/pane.rs:78`,
  `:98`, `:109`). Binding context `station` is `management`. The pane
  module is `crates/nova_interface/src/management/` with
  `ManagementPanePlugin` (`mod.rs:315`). The pane head drops its title
  under 1100 px so five tabs fit (`pane.rs:645`, `:651`).
- List: the docked station with `DOCKED`, then owned stations with roster
  size and balance, then owned or hired ships on no roster
  (`management/detail.rs:1-33`, view `:231`, `:771`).
- Detail: an unowned docked station keeps today's content; an owned one
  shows Credits In/Out (`:1092`, `:1102`), Hold, MAKE, KEEP and the roster
  with run and Repeat (`:1208`). Not docked, Trade/Buy/Hire/Board show
  disabled (`:1049`). A bought docked station turns to its books in place.
- Ships: Follow and Hold (`FleetOrderCommand`, `:1254`;
  `crates/nova_world_base/src/fleet_orders.rs:42`, `:76`), Dock at a live
  owned station (`:1297`), escort Repeat and Dismiss, and Assign per run
  with its fee (`:1319`; `crates/nova_world_base/src/station_ledger.rs:1149`).
  Assign takes the ship out of the fleet onto the roster.
- Ledger settles on read: each command settles live or frozen books
  first (`station_ledger.rs:1045`); the pane raises `Settle` per ledger on
  open and on a new pick (`detail.rs:806`).

Tests: nova_interface lib 275 (management/tests incl. live-tree
`the_list_pins_the_docked_station_and_a_bought_one_turns_owned_in_place`,
pane/tests `the_management_tab_shows_docked_or_not_and_a_click_opens_it`,
`the_next_tab_key_steps_through_every_pane_with_management_after_jobs`);
nova_world_base station_ledger + fleet_orders 17; nova_ship flight::order
16; nova_probe_cli catalog_drift 2.

Examples (lavapipe, Xvfb, sandboxed XDG, wall time):
- `system_management_tab`: 67 s, 6 PASS (list pins docked; remote
  transfer 1000 cr from 4 km; Escort hold/follow; Assign 152 cr once;
  bought SHOP turns owned in place; undocked list leads with owned).
- `management_tab_sandbox` smoke: 17 s, PASS SHOP leads the list, docked.
- `station_workers_sandbox` smoke: 12 s, PASS (hint text changed).
- 21 changed full-game examples: `cargo check --features debug` only.
- Frames: `frames/management-{docked-unowned,station-remote,ship,
  docked-owned,undocked}.jpg`, `frames/management-tab-sandbox.jpg`.
  Square corners, verbs spaced, disabled verbs dimmed.

Open limits: Hold and Dock orders are not saved; a Dock is lost when the
station leaves the live window; frozen ships take no orders; Mine and
Patrol Assign need a roster peer with that run; KEEP edits only existing
entries; In/Out move a fixed 1,000 cr; no net income per hour; an assigned
ship leaves the owned-ships count. The void fixture waits 30 frames
before the Escort join: a join in the AI's first frames panics on its
queued `CombatLock` insert (`crates/nova_ship/src/input/ai/acquisition.rs:71`);
a real Buy never hits it. Next proof: a nova-bench walk of the tab.
