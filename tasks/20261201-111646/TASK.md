# Switch to a station leaves the old ship assignable

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01: switching control to a station must leave the old
  owned ship visible and assignable like any other normal ship.
- Ship ownership stays. Job UI, assignment target identity, save and freeze
  stay consistent. The narrow worker decision below replaces the earlier
  requirement to keep `OwnedShipMarker` on this path.
- A separate station RCS worker owns control authority and the ship
  transition; coordinate before editing shared files.

## Agent findings
- `crates/nova_scenario/src/objects/switch.rs:664` `leave_ship`:
  `FlownTermsType::Own` docked at a station calls `park` (:745), which
  removes `EntityId` and `GeneratedBodyId` and makes it a `ParkedHull`.
- Ships pane: a parked hull is a `ShipRowKindType::Parked` row with no
  Assignment (`crates/nova_interface/src/ships/view.rs:378,1296`).
- Assignment to a station: `StationLedgerCommand::Assign` needs a live
  fleet ship under a generated id (`station_ledger.rs:1774`), so a parked
  hull cannot be assigned.

## Decisions
- Owner 2026-12-01: narrow path only. A Switch from an own ship to the
  station it is docked at leaves the ship as a worker of that station on
  Idle, through the existing Assign representation (StationAssignment,
  Allegiance::Player, WorkerRecord; OwnedShipMarker removed as Assign
  does), under the station-worker controller. No fleet slot, no follow.
  Other ParkedHull uses stay.
- Identity: mint lazily only for a hull without `GeneratedBodyId`, keep
  existing IDs, and reserve the `owned_hull` stem. Use a monotonic allocator,
  not a first-free scan. Register the worker in `nova_world_base` before the
  worker tick.
- Save policy approved: `WorldSaveState::owned_hull_ids_next: u32` is
  required. Save and restore the monotonic counter; initialize new worlds at
  zero. Refuse earlier v0.19 dev saves missing the field. Do not default,
  migrate, or rewrite them; keep `WORLD_SAVE_VERSION` at v0.19.0.
- Switch must preserve the former hull's cargo and credits until the player
  explicitly assigns work. Do not trigger normal Idle hand-in on Switch or
  weaken the documented Switch promise.

## Agent findings (2)
- An Own hull is always id-less: the start ship has EntityId "player"
  and no GeneratedBodyId (start_role.rs); a re-taken parked hull gets
  "player-N" (switch.rs `unique_player_id`). Assign and the cell freeze
  key on GeneratedBodyId, so the narrow path needs the mint.
- The rejected first-free scan had no single owner for GeneratedBodyId. References
  live in 77 non-test files (jobs, visits, chart, rescue, encounters,
  ledgers, interface save, locks, contacts, ship legs, marks), and 14 files
  parse ids from EntityId text. A first-free scan cannot be proven to see
  every reference to a dead hull's id. Missing owner: a durable id
  allocator. The approved saved counter replaces that scan.

## Done when
- After Switch from an owned ship to its station, the ship shows in the
  Ships pane and its Assignment works like a fleet ship, through save and
  Load.

## Delivery: owned hull id allocator
Precedent: cargo canister ids. `CargoCanisterIdAllocator`
(`crates/nova_gameplay/src/inventory.rs:1666-1677`, `next_unminted`,
`resume_after`), saved as `WorldSaveState::canister_ids_next`
(`crates/nova_world_base/src/save/mod.rs:351`, written
`save/session.rs:679`, resumed `session.rs:364`), validated at Load
(`save/mod.rs:2059`, `SavedIdFault::CanisterUnminted`).

- Reserved stem: `OWNED_HULL_STEM = "owned_hull"` in `nova_events`
  beside `GeneratedBodyId` (lowest shared crate). The cell manifest check
  (`crates/nova_world/src/generation.rs:713`, the `own` closure) refuses a
  generated body with that stem, so no generator can mint into it.
- Allocator: `OwnedHullIdAllocator` resource in `nova_scenario` beside the
  Switch (its only minter), shaped like the canister allocator:
  `mint(origin) -> Option<GeneratedBodyId>` (`None` on `u32` exhaustion via
  `checked_add`), `next_unminted() -> u32`, `resume_after(u32)` keeping the
  higher value. Never reuses: the counter only grows, so an id still held
  by a job, lock, receipt, mark or frozen record is never minted again.
- Id: `GeneratedBodyId { origin: <the station's id origin>, stem:
  OWNED_HULL_STEM, index: <counter> }`; the origin follows the worker
  convention (a worker's origin is its station's cell). Uniqueness comes
  from the counter alone.
- Mint point: `switch_control`, leave path `FlownTermsType::Own` with the
  target a station it is docked at, only when the hull has no
  `GeneratedBodyId`; an existing id is always kept. The hull takes the id
  and `EntityId(id.to_string())`, then the Assign representation.
- Exhaustion: `SwitchTargets::plan` refuses the Switch with a new
  `SwitchRefusalType::IdsExhausted` before any change; `switch_control`
  panics if the mint still fails (a pane only raises an allowed Switch).
- Save: new required `WorldSaveState::owned_hull_ids_next: u32`, written
  from the allocator, resumed on Load, 0 on New Game. Load validator: every
  saved `GeneratedBodyId` with the reserved stem (frozen bodies, ledger
  worker keys, fleet escorts, controlled ship) has index below it, else
  `SavedIdFault::OwnedHullUnminted`. `WORLD_SAVE_VERSION` stays "v0.19.0"
  (same release cycle); per its doc a dev save without the field no longer
  reads and is refused, never migrated. An id-less hull in a save that does
  read gets its id at its next leave, as at runtime.
- Blast radius: `nova_events` (stem const), `nova_world` (manifest check),
  `nova_scenario` (allocator, switch.rs, refusal), `nova_world_base` (save
  field, session write/resume, validator, New Game init), Ships/Stations
  pane Switch gate text for the new refusal, `station_switch` ECS tests,
  `station_switch_sandbox`, wiki "Controlling a station", CHANGELOG.
- Tests proposed (owner approval needed): allocator never mints below a
  resumed counter (unit); a saved reserved-stem id at or past the counter
  is refused (unit); Switch from the start ship to its station leaves a
  worker on Idle under a minted id, assignable, and a save/Load keeps it a
  worker (ECS + one save round trip, disposable unless approved).
## Pre-implementation handoff notes

- `Switch` lives in `nova_scenario`; `WorkerRecord` and its ledger live in
  `nova_world_base`, which depends on `nova_scenario`. Switch commands have
  no ordering edge to the ledger or worker tick. A polling registration can
  miss that frame, and the worker tick drops unregistered assignments.
- Normal Idle hands cargo and credits to the home station
  (`crates/nova_world_base/src/station_fleet.rs:558`). No existing worker
  record or progress field suppresses hand-in until the first Job command.
  A foreign ship order suppresses the tick, but Job does not clear it. A
  non-AI controller also suppresses the tick, but Job does not install AI.
- Alternatives for review: persist a worker-record flag cleared by explicit
  work assignment, or add a distinct saved waiting-for-assignment run state.
  The flag is smaller and leaves ordinary Idle behavior unchanged. The run
  state is explicit but affects more consumers. Neither is approved. The
  exact worker AI configuration and registration handoff also remain open.

## Verification

- Implemented in `9b396f6f9`. Verified on `4bc61158e`: an isolated
  Ships walk showed the former hull as Idle after Switch, then a real Patrol
  click changed its job and its row to Patrol (16 checks passed).
- A separate run verified that Idle preserves the former hull's cargo and
  credits until assignment. Save/Load and retake kept the same ship ID,
  Patrol assignment and Worker terms without a second ledger entry.
- Save/Load was tested by command, not on screen. Saving during the brief
  reparenting interval after Switch back and retaking while undocked were
  not tested.
- Local proof: `/tmp/claude-1000/p141/html/proof-141.html` and
  `/tmp/claude-1000/p141/assign-retake.txt`.

## Original verification plan

- Disposable proof: Switch to the actual dock partner, verify no fleet slot,
  an Idle ledger entry before the worker tick, and a stable worker ID after
  save and Load. Verify reuse of an existing ID and a higher next mint.
- Refuse a reserved ID at the saved counter and refuse a save with that
  field missing; verify neither refusal rewrites the save. Run affected
  checks only, at two Cargo jobs, with no owner display or profile.
