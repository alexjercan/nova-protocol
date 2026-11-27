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

## Rework (2026-11-26, owner feedback)

Owner: "on the left tab we should only show stations, not ships; ... the
MAKE is really ugly, KEEP what does it even do ... ROSTER maybe use a
different name ... like ships?? stop role playing, and make it more useful
and more UI/UX friendly".

End state:
- List: stations only. The docked station first (`DOCKED`), then owned
  stations, each with ships at work / ships, hold fill % and balance
  (`crates/nova_interface/src/management/detail.rs:865`).
- Owned station detail, two columns (`detail.rs:1156`):
  - Credits: balance, step picker 1,000 / 10,000 / 100,000, In, Out
    (`detail.rs:1195`; step in `ManagementRuntime::transfer_step`,
    `management/mod.rs:135`).
  - Ships table: ship, job, live state, cargo, fee, Repeat
    (`detail.rs:1277`). State words: Docked, Flying out, Mining, Selling,
    Returning, Patrolling, Waiting; frozen ships read On run or Docked.
  - Production: one recipe select or None, batch time, a progress bar
    moved in place each frame, inputs (batch vs held) and output
    (`detail.rs:1371`; `StationLedger::line_progress`,
    `crates/nova_world_base/src/station_ledger.rs:174`).
  - Stock: load / hold in t, held, keep with - and +, sell and buy counts
    dim at 0, Add item select (`detail.rs:1499`).
- Docked-only verbs (Trade, Buy, Hire, Board) hide away from the dock.
- Fleet orders move to a Fleet block at the foot of the Ship pane
  (`crates/nova_interface/src/ship/fleet.rs:310`, `:329`, row `:386`):
  Follow, Hold, Dock at select, Assign to select with the fee, hired
  escort Repeat and Dismiss, parked hulls with their station.

Decisions:
- `StationLedger::make` is one `Option<RecipeDesignId>`, not a list
  (`station_ledger.rs:144`; command `:755`). The format is unshipped, so
  no migration. One line, one recipe: the list read as a mystery toggle
  wall.
- KEEP is named in the Stock table as the keep target beside the sell and
  buy counts it drives, so the rule reads from the numbers.
- Fleet goes to the Ship pane: there are no HUD fleet slots, Inventory
  shows own ships only while docked together, and the Map contacts file
  belongs to task 110117.
- Docked verbs hide, not disable: the Ship pane rule is that a verb that
  cannot work here hides.
- Selects open popups on a new `MENU_POPUP_Z` layer
  (`crates/nova_ui/src/layer.rs:42`); the pane closes them on the edge
  where it hides (`management/mod.rs:313`).
- Assign lists only runs `roster_run` allows and omits a station short of
  the fee, so no dead option shows.
- No income or expense counter: it needs new ledger state at four seams.
- A live worker with no active leg reads Waiting, not Flying.
- The fixture books HOME with a recipe, keep targets, a loaded Trade
  hauler and a Patrol lighter, so the frames show real data
  (`examples/playable/shared/management_void.rs:354`).

Tests: nova_interface lib `management` + `ship` filters 77 passed, incl.
the rewritten live-tree test
`the_list_pins_the_docked_station_and_a_bought_one_turns_owned_in_place`
(`crates/nova_interface/src/management/tests.rs:407`) and the new
`the_ship_pane_fleet_block_orders_and_assigns_a_fleet_escort` (`:554`);
nova_world_base station_ledger + save 87; nova_ui layer order 1.

Examples (lavapipe, Xvfb, sandboxed XDG, wall time):
- `system_management_tab`: 90 s, 7 PASS (list pins docked; HOME took
  10000 cr from 4 km; a keep edit and two recipe picks; Escort held and
  followed; Escort joined HOME's roster for 152 cr; bought SHOP shows its
  books on the same row; undocked list leads with owned stations).
- `management_tab_sandbox` smoke: 19 s, PASS SHOP leads the list, docked.
- Frames replaced: `frames/management-{docked-unowned,station-remote,
  fleet,docked-owned,undocked}.jpg`, `frames/management-tab-sandbox.jpg`;
  `management-ship.jpg` removed (the fleet frame replaces it).

Open limits: fleet orders are still not saved; Mine and Patrol Assign
need a peer on that run; no income or expense rate; a trader sells a
production input over its keep target (keep 0 sells all), shown as the
Sell count; the Fleet block sits under the selected section's blocks, so
a long selection pushes it down the panel.

## Interface overhaul (2026-11-26, owner feedback)
- Reopened. The owner found the panes inconsistent and clunky and asked
  for a design page for a new interface across all pages before more
  pane work: `tasks/20261126-124741/DESIGN-ui-overhaul.html` (moved
  with the build task 20261126-124741).
- Owner facts: keep the top tab row; Ships as a full-page table with
  filters and actions; the Ship page shows only the flown ship (the
  Fleet block goes); credits move by slider or typed amount; one
  crafting look in Inventory and station production; plain names
  (Sectors, not Chart).

## Closed (2026-11-27)
- Delivered by the interface overhaul (20261126-124741) slices 2 and 3:
  the Ships and Stations pages manage owned ships and stations from
  anywhere, and the Production page runs station slots. Playable
  examples `ships_stations_sandbox` and `production_sandbox`. Owner
  accepted the frames.
