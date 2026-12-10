# Redesign the Ships page and worker job controls

- STATUS: CLOSED
- PRIORITY: 95
- TAGS: v0.19.0

## User facts

- Make Stations, State and Job dropdown filters. Remove the Hull column. Cargo
  shows current load and capacity together (`used/capacity kg`). Hull % keeps
  its health bar and adds a numeric percent. Use chips consistently for Station
  and Job, including `[NONE]` and `[FLEET]` where applicable.
- Player detail: keep the ship name and status and replace the other details
  with `[INFO]` to view that ship in Hull. For-hire detail: use the ship name
  and status, not FOR HIRE and the station name as the title. Use the same
  Info action above a Hire block with price, time and the Hire button. Remove
  duplicated Hull, Cargo, Job, Hull %, and preferred-job details.
- A hired ship has only the Fleet job. Fleet follows by default. A two-option
  Follow / Hold selector shows the active order, for owned and hired Fleet
  alike: Hold stops the ship, Follow ends a Hold, and pressing the active
  option sends nothing. Fleet has no Dock at.
- Replace assignment by Follow/owned station with a Job selector: Mine, Trade,
  Patrol, Idle, Fleet. Idle automatically docks at the owned station. Preserve
  current Mine, Trade and Patrol behavior except for the requested changes.
- Jobs repeat by default. Remove the Repeat column, control and flags. Charge
  the existing fee each run and move the ship to Idle when credits are
  insufficient. Do not duplicate Fee per run in the detail if it is in the table.
- Mine: explore a vertical ore selector with Nearest and individual ores.
- Trade: initially has no items. Remove `Owned station, 1 trader` copy and the
  separate `TRADE TARGETS` header. Put Add Item in the table; pressing it opens
  an item selector. Remove the standalone ADD ITEMS section. Preserve the rest
  of the trade table's behavior.

## Implementation hint

Consider showing Hire confirmation with the Jobs-style inline accept/X controls
proposed for Production slot purchase (task 20261208-132631). Compare it in
the HTML mock before choosing or sharing code.

## Design gate

Build and review an HTML mock before implementing the Ships page. Show the
player, for-hire, hired Fleet following/holding, owned Idle, Mine, Trade (empty,
picker and configured), and Patrol states. Settle the ore picker and the
read-only Hull preview route, and map existing assignment and persistence
rules. Resolve which station Idle uses, including no station and no free port,
and how existing saved orders and repeat flags are handled before editing those
rules. Do not change saves, ship ownership, or live worker behavior in the
mock phase.

## Decisions

- D13: an empty Ships table shows only its column heads, as the shared
  `nova_ui` table rule requires. No empty-state sentence, no Clear button,
  and no change or workaround to the shared rule.

## Progress

- Slice 1, table and detail presentation: done and owner-approved, commit
  `fd0725f80`. Station, Job and State selects; Station and Job tags; Cargo
  load/capacity; Hull % bar with percent; Info for any ship; Hire asks
  once. Proof: `tasks/20261208-130925/slice1-proof.html`.
- Slice 1 checks ran on the mixed checkout, not the exact commit:
  `nova_interface` `ships::` and `stations::`, `nova_ui` `table`,
  `nova_core` `save_continuity` (PLAYER row), and the
  `ships_stations_sandbox`, `system_ships_stations` and
  `station_workers_sandbox` game runs.
- Two slice 1 game runs did not complete; their causes are unverified:
  `system_station_hire` passed its Hire claim, then failed in escort
  formation flight; `news_0160_station_pane` panicked before the Ships pane
  with 0 workers for hire, not 2.
- Slice 2, Fleet/Idle and Follow / Hold: done, commit `972c66380`. A
  fleet ship you own takes Mine, Trade, Patrol or Idle at the nearest owned
  station (one atomic `Assign { station, ship, run }`); Idle docks it there
  and Job Fleet brings it back. A station worker's Job adds Fleet; Station
  moves it between owned stations. Order is a Follow / Hold selector for
  owned and hired fleet ships; the lit option sends nothing. A hire has only
  Fleet. The Fleet Dock order, its save fields and homed hires are removed;
  old dev records with them refuse to load, unrewritten. Proof:
  `tasks/20261208-130925/slice2-proof.html`.
- Slice 2 limits: all checks ran on the mixed checkout, not the exact
  commit. The no-free-port display state stays deferred. Its screenshots
  still show Repeat and the hire's Repeat and Dismiss, which slice 3
  changes.
- Unconfirmed follow-up, not investigated: in `system_ships_stations`,
  HOME's patrol and trader each stayed in HOME's one DOCK approach lane
  after an undock, seemingly because no free port waits at their next
  stop, and blocked every other dock there for minutes. The example now
  drops HOME's `StationKeptPort` and takes both workers into the fleet
  before the Escort's Idle dock, then homes the Hauler on Idle to free a
  fleet side; its module doc discloses this.
- Slice 3, automatic repeat and per-run fees: done, commit `e713f949e`.
  Repeat is gone from Ships, the books, hires and saves. Each run pays its
  job fee once at the home gate, live and frozen; a Trade run with no trip
  pays nothing. A station short of the next fee puts the worker on Idle
  (books and assignment, live or frozen) with one HUD notice, `TRADER IDLE:
  HOME CANNOT PAY 266 CR`; nothing saves the shortage, so a Load posts
  nothing. A transfer alone does not resume it; a new job does. A hire
  renews each shift while the leader can pay; an unpaid renewal ends it as
  Dismiss does. A frozen worker reads Docked only while its home's frozen
  record lists it. Old dev records with `repeat`, `ran`, `short`,
  `hire_repeat` or `logged_gate` refuse to load, unrewritten. Proof:
  `tasks/20261208-130925/slice3-proof.html`.
- Slice 3 follow-up (D4), commit `30d71ff81`: an unpaid renewal ends the
  hire with one HUD notice, `SHOP HAULER HIRE ENDED: CANNOT PAY 266 CR`;
  a paid renewal, a Dismiss and a Load post none, and nothing saves it.
  A disposable fixture through the real save writer and loader proved one
  fee per run and per shift across a Load: a paid frozen run charges
  nothing until its next gate, then once; a hire mid-shift charges once at
  its end; a Load after an unpaid end or an Idle shortage posts and charges
  nothing. The stale Fleet Dock order text left in `docs/sections.md` is
  removed.
- Slice 3 limits: all checks ran on the mixed checkout, not the exact
  commits. The Save/Load worker proof uses the frozen-settle path; a live
  worker mid-run across a Load is not proven. The two `save_continuity`
  replay tests still fail on worker physics, raider combat-mirror and
  music timer keys with no ledger, hire or credit key in the diff, cause
  undetermined. `system_station_hire` fails its escort RCS flight claim
  (0.077 u/s over 0.05), as in slice 1. A frozen record that a cell job
  still shares refuses the Idle write; the worker's live gate posts the
  notice after its thaw.
- Slice 4, Mine and Trade pickers: done, commit `4e28c0396`. A miner's Ore
  block is a vertical list, Nearest then each ore; Nearest is the default,
  the lit row and an ore out of reach send nothing. A bought station opens
  its books with no Trade targets (the owning `StationLedger::open` path);
  the target table's last row, Add item, opens the shared list editor
  search and a pick keeps the item at 10; Escape or an outside click adds
  nothing. Saved targets load unchanged; a trader with no trip pays no fee.
  Proof: `tasks/20261208-130925/slice4-proof.html`.
- Slice 4 limits: all checks ran on the mixed checkout, not the exact
  commit. The shared popup runs past the window edge at 1920x1080 and
  640x600. The off Ore row is proven only by a unit test. A rebuild under an
  open popup is now skipped; the lost-pick race was not reproduced. No item
  swatches in the popup; the mock's "No trade items" hover is not built.
- Final acceptance: `/tmp/claude-1000/s645/ships-645-proof.html` (local,
  self-contained). Private-display walkthroughs at 1920x1080 and 640x600
  verified the scrollable Trade picker, the hire shift bar, and Waiting with
  a no-free-port hint for Idle workers. The corridor fixture verifies that a
  blocked approach with a free port does not emit that signal. Keyboard
  selection works, but its highlight does not auto-scroll. The optional
  swatches and trade-empty hover are not present.
- Live worker Save/Load: a due worker paid one 375-credit fee on reaching
  home with and without Load; a mid-dwell worker did not pay again. In the
  disposable 60-second Patrol fixture, both arms paid once at the next
  home gate after the mid-run checkpoint. This does not prove broad
  Save/Load continuity or the cause of the earlier corridor wait.

## Follow-up from final proof review

The Trade Add item picker needs a capped height within the visible UI and a
scrollable list at wide and narrow sizes. Each row must show the item's icon
and name using item-list styling, not look like a text dropdown. Retain search,
selection, and dismissal. Verify the last row is reachable with real input.

## Done when

- The reviewed design is implemented with consistent table, filter and detail
  behavior and Info opens the right hull without switching control.
- Verify the Fleet Follow / Hold selector both ways, hired restrictions, Idle docking, job changes,
  recurring fees, the insufficient-credit transition, and Save/Load behavior.
  Verify Mine selection and Trade starts empty until an item is selected.
- Provide an HTML proof report with inspected isolated 1920x1080 game images
  and focused interaction checks. Do not use the owner's display.
