# Stations detail: name header, Map, real queue and ship rows

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01 (Stations UI polish, from the source audit):
  - Keep the narrow list LEFT and the wide detail RIGHT. The detail scrolls
    vertically when slots, research, ships or inventory overflow; prove a
    real wheel scroll, not a clip.
  - The station NAME at the top is editable through the shared inline header
    from Hull (pen). The old Name form dies. No new rename behavior or API.
  - The header is NOT the Ships three far-apart tracks: compact, fixed,
    tabular, aligned fields near the left; bounded name with a tooltip for a
    long name.
  - Show on Map near the top name/credits, on the real station, through the
    existing Map action and the known id.
  - Remove the raw Sector/Distance lines when Map gives the location. Keep
    the Docked marker in the LEFT list; do not repeat it big in the detail.
    Do not show "Owned" as a station's name.
  - Keep credits, hold capacity, ships, production activity, research
    activity. Keep the Credits Transfer slider and ledger unchanged.
  - Production: no "n slots" count in the heading; compact rows with the
    Inventory table style and gap; item + state, Blocked with its real
    cause. No slot cap (production task owns that); 20 slots must scroll.
  - Research: the real queue rows (name, progress, time left) in place of
    "Queue 2". Remove the "2/24" heading count and the opaque "Recipe time"
    line. No queue capacity or algorithm change.
  - Inventory: no "n items" heading count; keep capacity summary, the top
    rows and Show in Inventory with its docked gate.
  - Ships: compact rows of the real ships (name, status, fee per run) from
    the existing read view; no per-row world scan; no preview camera.
  - Jobs: remove the Jobs block from the Stations detail; the Jobs pane and
    its other entry points stay.
  - All roles: owned/not owned, remote/docked. No info leak, no new hidden
    stock reveal. Do not delete credits, stock caps or jobs mechanics.
- No new permanent tests unless approved; update existing walks only.

## Decisions
- Main, 2026-12-01: shared `rename_title(target, current, place) -> impl
  Bundle` in `rename.rs` (Hull worker builds it): layout-neutral, min-width
  0, flex row, ellipsis name + pen. Stations owns its header container and
  calls it as the left cell. Enter or valid blur commits through
  `HullRenameCommand`; Escape or invalid blur cancels; Enter on invalid
  keeps focus; the first outside click only blurs. `spawn_rename` dies
  after every caller moves. Keep `HULL_RENAME_FIELD` / `HULL_RENAME` names.
- Main, 2026-12-01: H1-H7 and V1 approved; `ResearchLeft` carries the
  station identity (owning interface first, callers by compiler).
  Stations files handed off; production's BuySlot and uncapped UI edits
  stay. Start only when main relays the source budget.
- Research time is not an ETA: the queue total reads "Work time", each
  node "Work left"; a tooltip says packs are assumed on hand and waiting
  for stock is not counted. Never "Time left" on the hub.
- Only the head reads Running or Blocked; other queued nodes read
  "Queued" with no place number. Units done / total stay per row.
- The blocked head's lost partial unit is existing semantics; unchanged.
- The production research bonus stays reachable in production context
  (tooltip); the mechanic is not removed.
- H7 fee is the worker's real ledger fee per run only; no fleet fee.
- H4 keeps the slot number column as row identity.
- Stress fixture: 20 slots, 10 real tree nodes, 10 ships, real IDs.
- File ownership (superseded by the handoff above): production owned `stations/{mod,view,detail,tests}.rs`
  until its checks release them. No Stations source edit before handoff.

## Agent findings
Hunks: /tmp/nova-stations-ui/HUNKS.md (scratch). Research semantics:
queue each node once, head first (`station_ledger.rs:221-224`); queue
time sums units left x authored unit_secs, packs assumed
(`research/view.rs:94-104,147-149`); a short hold banks nothing and drops
the partial unit (`station_ledger.rs:832-835`); no bonus changes research
time (`:35-36`); "Recipe time" is the CraftTime production bonus
(`:344-357`).

## Verification (owner, 2026-12-01)
- Screenshots: full, readable 1920x1080 at UI scale 1.0 only; no 720p.
- Map each frame to a requested difference; keep before/after frames
  (outside git). Passing tests alone never close an outcome.
- Rename: a pen click replaces the header title itself with its editor;
  no separate editing row. A tooltip is no proof of editing; show the
  editor in the head in a frame.
- Stress: 20 slots, 10 research nodes, 10 ships, real wheel scroll.
- A named station that disappears leaves no stale work time.

## Done when
- Owned and docked details match the facts above at 1920x1080, UI scale 1.0, with 20 slots, 10 research rows and 10 ships scrolled
  by a real wheel on an isolated Xvfb.
- research_sandbox and the Stations tests pass with the new words.

## Delivery (source applied 2026-12-01; gate run 2026-12-01)
- `ResearchLeft { station, node }` (`research/mod.rs`): `None` is the
  tab's station; `Some` writes only from that station's books, memoised
  per frame; an unknown id writes nothing.
- Stations: compact head (`rename_title` in a bounded cell, Show on map
  `STATIONS_SHOW_ON_MAP`), Production stat tooltip of non-zero
  CraftTime/AmmoTime bonuses, Production / Research / Ships tables, no
  heading counts, Jobs block and Name block gone. Ships stored as
  (name, state, chip, fee) so a live range does not rebuild the detail.
- `rename.rs`: `spawn_rename`, `RenameButton`, `on_rename`, the Rename
  gate loop and the TODO deleted (Stations was the last caller).
- research_sandbox words, wiki Stations table, CHANGELOG line edited.
- Pending: long-name tooltip needs the title's name cell hoverable
  (`rename.rs`, Hull's title); `station_switch_sandbox` still drives the
  old field + Rename (file holds another worker's RCSPROBE edits); wiki
  "Naming a ship or station" paragraph still describes the Name block.

## Agent findings (gate run 2026-12-01)
- Fixed in the gate: a `Tooltip` on a text node hid its text (the panel
  spawns as a child; a text node with a child lays out at zero size), so
  hints moved to wrappers. The open title folded to one word in a
  content-sized cell; the head cell now has a set 320 px width. Dead
  `OwnedRead.at` and `range_from_player` removed.
- Hull and Ships host `rename_title` in content-sized rows too; their open
  field may fold the same way (Hull-owned, unverified).
- Show on map: the click opens the Map pane; the stress void has no sector
  chart, so the Map refuses the chart request and stays Local. The station
  focus is unproven at runtime here.
- Evidence: disposable walk `/tmp/nova-stations-ui/stations_stress_tmp.rs`
  on HEAD 8edac0709 (before) and the dirty tree at 15:22 plus the two
  detail.rs fixes (after); frames and logs in `/tmp/nova-stations-ui/runs/`.

## Decisions (main, 2026-12-01, after the gate run)
- Pane switch alone is no station-focus proof. Main closed #168 as
  implemented (owner reporting rule, 2026-12-01); the open-world
  station-mark focus assertion and capture is open as #190. It may share
  the Factions known-sector fixture.
- The list heading count ("STATIONS 2") is redundant (open as #192):
  remove it in the next owned source slot and refresh the proof. Keep Ships 10, activity
  values and slot numbers.
- Keep the before/after copies and frames in /tmp/nova-stations-ui until
  the proofs are preserved. No closure.

## Agent findings (gate run 2, 2026-12-01)
- #192: `stations/mod.rs` spawns a fixed `Stations` heading once; the
  per-sync count child is gone. Stress walk (`runs/after-192`): PASS the
  list heading reads Stations with no count; Ships 10, Ships at work 10 / 10
  and slots 1-20 plus Slot 21 stay. Before frame: `runs/after/capture/`.
- #190: disposable open-world walk `/tmp/nova-stations-ui/station_own_focus_tmp.rs`
  (system_station_own cut after the retire; the player is in cell (5,0,0) and the
  owned station is frozen in (1,0,0)). The walk opens Stations, picks the owned
  station, then clicks Show on map. PASS: the Map pane opens on Sectors. Only
  `MapChartMarkSTN-2` is selected. The Map panel reads STN-2, Owned station,
  STATION, OWNED. The station's cell projects 0.00 px from the viewport centre
  (774,558); the player's cell is 630 px off. Run: `runs/own-focus`.
- `system_station_own` claim 7 still waits for the text "OWNED STATION". The
  Map panel now shows separate "Station" and "Owned" tags
  (`map/detail.rs:525`, `:954`), so that predicate can never pass. The full
  walk was not run on master (unverified there).

## Decisions (main, 2026-12-01, after gate run 2)
- #192, #190 and parent #164 checked complete. Keep all frames and logs.
- #196: in a later granted slot, first reproduce the current full
  `system_station_own` walk failure. Then make claim 7 assert the separate
  Station and Owned tags plus the selected station's identity, not a
  text-only substitute.

## Agent findings (#196, 2026-12-01)
- Before: the full `system_station_own` walk on the current tree passes,
  exit 0 (`runs/own-196-before`). Claim 7 is a false pass: "OWNED STATION" is
  the top bar's docked-station tag (`pane.rs:494-495`, the name upper-cased),
  not the Map panel, which draws separate STATION and OWNED tags.
- Change: claim 7 now waits for the Map panel to head the station's code. It
  asserts that only `MapChartMark{code}` is drawn selected, and that the panel
  heads the code with sub line `Owned station` and the tags STATION and
  OWNED (read from `ThemedTag` nodes under `MapPanel`).
- After: exit 0 (`runs/own-196-after`). Same 107 steps and PASS lines as
  before. The panel heads STN-2 / Owned station with tags [OWNED, STATION];
  selected [MapChartMarkSTN-2].

## Closure (2026-12-02)
Closed on owner acceptance and fresh, after-only preserved evidence from an
isolated gate (Xvfb :131, WAYLAND_DISPLAY unset, disposable XDG, no X0
connection in any run). Evidence: `/tmp/claude-1000/nova-jobs-stations/runs/`.
- Stress at 1920x1080, scale 1.0 (`stations-stress`, recreated throwaway
  walk, not in the repo): 20 slots, 10 research rows, 10 ships; a real
  wheel scrolls 0 -> 480 -> 708 of 708; rename to `Kepler Ring Assembly
  Hub` shows on the entity, head and list row; Show on map opens the Map.
- Map focus (`station-own-showmap`): Show on map from the docked owned
  detail selects `MapChartMarkSTN-2` alone; the Map panel heads `STN-2`,
  `Owned station`. The repo `system_station_own` claim 7 now reaches the
  chart through Show on map; the run had one extra log-only step.
- `station_switch_sandbox` (9 PASS), `system_ships_stations` (7 PASS),
  `research_sandbox` (8 PASS) exit 0; `stations::` unit tests 7 passed.
- `research_sandbox` doc now says Work time.
Limits:
- After-only: the old matched before proof exists only in the notes above.
- The focused mark's pixel offset was not measured (no mark rect at the
  click frame); the frame shows STN-2 centred.
- Header layouts differ: Show on map sits after the name (x=686) in
  `ships-stations-remote.png` and `-docked-owned.png`, and right-aligned
  (x=1794) in `research-hub.png` and the stress frames. Cause not checked.
- The final repo `system_station_own` edit is format-checked only; its
  compile waits for the next Cargo grant.
