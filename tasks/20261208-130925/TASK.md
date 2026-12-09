# Redesign the Ships page and worker job controls

- STATUS: OPEN
- PRIORITY: 0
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
- Open: Fleet/Idle assignment (in progress), automatic repeat and fee
  handling, the Mine and Trade pickers, and the final layout and Save/Load
  proof.

## Done when

- The reviewed design is implemented with consistent table, filter and detail
  behavior and Info opens the right hull without switching control.
- Verify the Fleet Follow / Hold selector both ways, hired restrictions, Idle docking, job changes,
  recurring fees, the insufficient-credit transition, and Save/Load behavior.
  Verify Mine selection and Trade starts empty until an item is selected.
- Provide an HTML proof report with inspected isolated 1920x1080 game images
  and focused interaction checks. Do not use the owner's display.
