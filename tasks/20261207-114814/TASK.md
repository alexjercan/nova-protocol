# Replace Nova Commands and expand cheat tools

- STATUS: CLOSED
- PRIORITY: 60
- TAGS: v0.19.0

## User facts
- Replace the in-game command language, not the scenario scripting language. Remove superseded syntax instead of maintaining two command sets.
- Short verbs for common actions; target before operation for state groups such as `credits @player set 5000` and `ammo @player refill`.
- A process-channel acknowledgement keeps the exact class labels `utility`, `readonly`, `setting` and `cheat` (owner decision). Help and the catalog list every non-cheat as Normal.
- `repair <target> [section]` is a top-level cheat that restores surviving sections only and never rebuilds (owner decision).
- `@lock` names the hull on the travel lock of the hull the player controls (owner decision). Bare `lock` stays a legal exact ID. `@player` is unchanged.
- The five ship candidates below (rebuild, add, damage, destroy, delete) are not approved and not in this delivery. They do not block acceptance (owner decision).
- `teleport <ship> to` counts meters from the sector center and takes the one-word sector slug (owner decision). It refuses an offset outside that sector and every fixed scene. `where` keeps the world position and adds a reusable teleport place in a generated world.
- `teleport` may refuse a station or a ship with a pending berth, and `dock` a pair no save can keep (owner accepted as safety bounds).
- Show a small `[CHEAT]` tag in help, autocomplete and catalog for cheat operations only. Keep explicit `cheats enable` and the irreversible run mark.
- The command list below was accepted as the design basis. Additional ship editing and destructive commands are candidates, not approved interfaces.

## Normal command surface

```text
help [command]
commands [normal|cheat]
clear
close
version
status
scenario
scenario load <id>
ships
ship <ship>
stations
station <station>
sections [ship]
section <ship> <section>
inventory [target]
credits [target]
research [node]
where [target]
objectives
log
variables [name]
bindings [action]
settings
graphics [preset]
volume [channel [value]]
window [mode]
bind <action> <input>
bind reset <action>
encounters
cheats status
```

- `scenario load <id>` loads directly, with no confirmation and no new state (owner decision). It replaces the earlier confirmation rule and keeps the existing load eligibility. `bindings` and `bind` use the same qualified action names.
- Optional live targets default to `@player` where listed: the currently controlled hull, including a station when valid for the operation. `@lock` resolves to that hull's travel-lock target. Otherwise use a typed exact ID. Complete valid IDs and refuse missing, ambiguous or ineligible targets without mutation.

## Cheat command surface

```text
cheats enable
give <target> <item> [count]
take <target> <item> [count]
credits <target> add <amount>
credits <target> set <amount>
ammo <ship> refill [section]
ammo <ship> infinite <on|off>
rcs <target> refill
research unlock <node|T2|T3>
teleport <ship> near <target>
teleport <ship> to <sector> <x> <y> <z>
dock <ship> <target> [port]
undock <ship>
repair <target> [section]
encounter start <id>
```

- Give/take default to one; respect hold capacity and available stock. Signed `credits add` can subtract; refuse negative resulting balances and overflow. Ammo operations affect magazines, not cargo.
- Research unlock is global, works without a station, grants the node and its transitive prerequisites, and lists what changed. T2/T3 select the band marker, not every branch; no repeat levels or station-tier change. Reconcile any queued/progress state through the research owner.
- Use meters for explicit coordinates. Refuse blocked/unloaded destinations and teleport of a docked ship. `near` matches target velocity without docking. `dock` requires a compatible free port and clear final pose and creates a real joint. Refusal must not move either hull. `undock` uses normal release. Retain encounter and hail-job guards.

## Ship command candidates, not in this delivery
- Consider separate commands to rebuild missing sections, add a section at a named socket, and damage a section. Decide parts/credits, fit and overlap constraints, and whether damage follows ordinary severing, loot and mission events.
- Decide whether to offer both destruction through the normal game path and direct deletion. Define effects on jobs, loot, docking, controlled hulls, durable references and saved state before adding either. Names, defaults and refusals for these candidates are not final.

## Stable ship IDs and readable output
- In commands, `@player` is a reserved keyword for the currently controlled
  hull. Offer it in Tab completion at ship-target arguments. Bare `player`
  remains a legal authored ID and resolves by exact match. Switch must not
  rename either hull. Verify keyword and exact-ID targeting before and after
  Switch, retake and Save/Load. If no eligible hull is controlled, `@player`
  must refuse rather than target another hull.
- Audit command output for unclear fields and status values. Give `ships` a clear header and explain each column. Verify the terminal output before and after Switch.

## Baseline findings

Local report: `/tmp/claude-1000/nova-652-report/report.html`. A headless
Switch to the starting station changed the starting hull ID from `player`
to `sector_0_6_6_owned_hull_0`. Retake and real Save/Load retained the new
ID. The current exact ID resolved throughout; the old ID stopped resolving.
`me` and `lock` are not implemented. This is a reproduced failure, not a fix.

The `ships` output has no headers, lists loaded hulls including stations,
and has no controlled-hull marker. Its `player` value is a combat side, not
an ownership label. The report proposes `ID KIND SIDE HULL CONTROL`.
Use permanent ship IDs as station worker ledger keys. Do not retain a second
worker identity. Mint the starter's permanent ID once at New Game with the
existing allocator. Remove the authored `id` field from `SpawnStartRole`
without an adapter. Parked hulls retain their IDs. Reserve `@player` for
command lookup, not as an authored or saved hull ID. Keep existing assignment
eligibility. Do not support or migrate the old development-save schema. The
report's section 8 maps the docking, worker and save effects; its former
proposal to keep `player` as the literal ID is superseded.

## Verified identity slice

Local commit `3f8d5401a` preserves permanent IDs across Switch and parking,
uses those IDs for workers, and adds `@player` lookup and Tab completion.
The real-app proofs cover Switch, retake, and Save/Load, including a parked
hull that remains docked and keeps its ID. Old development saves tested
were refused by the existing content-digest check without changing their
files. See section 11 of `/tmp/claude-1000/nova-652-report/report.html` for
current keyword proof and section 10 for the parked-hull Load proof.

The `ships` column audit and redesign scope are complete.
The craft-queue round-trip test and broader docked-save music parity check
were not green in the mixed checkout.

## Verified command slice

Scope: 30 normal commands and 10 cheats replace the old set. The slice adds
the read commands, `give`, `take`, `credits`, `ammo`, `rcs <target> refill`,
`research unlock` and `encounter start`. `bind` and `bind reset` take the
qualified action name. The wiki, web widget, examples and changelog agree.
The v0.13.0 widget keeps its displayed rows, which are not the exact catalog
of that tag.

Proof:
- One gate in `crates/nova_console/src/dispatch.rs` refuses each unarmed
  cheat except `cheats enable`. In a headless game the nine refused cheats
  changed no credits, cargo or research. Once armed, eight of them ran there;
  `encounter start` ran in `system_encounters`. Retired lines return errors.
- `research unlock` finishes every prerequisite, keeps the queue valid, leaves
  grants alone and adds no repeat level.
- Tests pass for `nova_command`, `nova_console`, `nova_input`,
  `nova_channel`, `nova_debug`, `nova_menu`, `nova_interface` and the web.
  The `system_command_shell` example passes.

Baseline limits: two failures are in the pre-slice commit `7ff79d437`, and
this slice does not repair them.
- `crafting::tests::a_recipe_that_takes_a_craft_only_item_is_refused`:
  `ccd1de157` cut the test ResearchPack to 1 kg, so the mass rule also fires.
  Shown by unchanged source, not by a baseline build.
- `system_encounters`, the Load check: `look_seconds` is 1.0 after Load and
  0.0 before. It fails the same way in two baseline runs and two slice runs.

## Verified movement slice

Scope: `teleport near`, `teleport to`, `dock` and `undock`, on top of
`d7475eeca`. The catalog has 30 normal commands and 14 cheats. Help, Tab
(loaded sectors, docking ports), the wiki, the live widget and the changelog
agree. The v0.13.0 widget is unchanged.

- Commands: `crates/nova_console/src/movement.rs`.
- Berth and joint: `dock_at_clear_port` in `nova_ship` judges every berth
  before it writes, then builds the joint with the `DOCK` key's own capture
  code (`DockCapture`).
- Sector guard: `sector_spot` in `nova_world`. It and `loaded_sectors` are
  additions; streaming itself is unchanged.
- Save guard: `new_dock_is_kept` shares the hull rule of `station_dock`,
  whose answers are unchanged. It does not check that the ports have ids.
- Camera: `point_rigs` moved unchanged from `nova_world_base` to `nova_ship`.

Agent choices:
- `to` arrives at rest. Both teleports keep the ship's rotation.
- `near` leaves the 200 m formation gap, tries the ship's side first, then
  the six world axes, and copies the target's linear and angular velocity.
- `dock` takes the best-ranked pair of free ports with a clear berth, under
  normal admission and the port a station keeps for the player.

Limits:
- A teleport does not end an autopilot leg or a ship order.
- `dock` on a ship with a pending berth replaces that berth.
- The dock's berth is tested against live bodies, not against a body the
  streamer holds back.
- No rendered check was made.
- The wasm build was checked for `nova_ship`, `nova_world` and
  `nova_command` only. `nova_world_base` does not build there: the first
  errors are in its untouched `lib.rs` and `station_ledger.rs`.

Proof:
- `save_continuity` drives typed lines in the real headless game: unarmed,
  docked, station, pending-berth, unsavable-pair, boundary, unloaded and
  blocked refusals, each leaving every ship's pose, velocity and dock as it
  was; `@player` and exact IDs; two non-origin sectors; `where` back to the
  same meter; matched motion; and a real station joint with the same port
  IDs through Load, then a normal undock.
- `nova_ship` tests the named port, the matched motion of a turning target
  and a blocked berth. `nova_console` tests the fixed-scene refusal and Tab.
- Tests pass for `nova_ship`, `nova_world` (also with `serde`),
  `nova_console`, `nova_command`, `nova_events` and the web.

Baseline differences: four tests fail the same way at `d7475eeca`, run with
the slice reversed. This slice does not repair them.
- `nova_world_base`
  `a_craft_queue_round_trips_a_save_and_a_station_step_finishes_after_load`:
  panics, `fixture/root` is not in the research tree.
- `save_continuity`, one tick past the save. The differing keys are the same
  with and without the slice:
  - `a_loaded_docked_save_...`: 2 keys, `MusicDeck` and `MusicDirector`.
  - `a_loaded_save_keeps_the_controlled_station_...`: 3 keys, those two and
    the unregistered components of `sector_0_6_6_owned_hull_0`.
  - `a_loaded_save_plays_on_...`: 417 keys, mostly the collider boxes of
    `sector_0_6_6_cluster_0_4_4_station_worker_0`.

The encounter and crafting limits of the command slice were not run again.

## Verified repair and lock slice

Scope: the `repair <target> [section]` cheat and the `@lock` keyword, on top
of `068123ec5`. The catalog has 30 normal commands and 15 cheats. Help, Tab,
the wiki, the live widget and the changelog agree. The v0.13.0 widget is
unchanged.

- Repair: `crates/nova_console/src/cheats.rs`. It fills the health of each
  live section that is enabled and above zero, the rule plate repair uses.
  The hull total follows by the existing per-frame sum.
- Refusals: a dead hull, a lost or disabled section, and a hull with no
  surviving section. An unknown ID is the normal lookup error. Full health
  answers that nothing is damaged.
- `@lock`: `crates/nova_console/src/lookup.rs`, for every ship and station
  argument. It errors with no controlled hull, with no lock, and on a lock
  that is not on a live hull (a rock, a planet or a beacon).
- Reservation: content lint and the editor refuse `@player` and `@lock` as an
  object ID. Bare `player` and `lock` stay legal.
- Tab offers `@lock` only while the lock is on a live hull, with that hull's
  sections and ports after it.

Limits:
- Repair fills section health only. It does not restore lost cladding plates
  or carve marks, does not end a running plate repair, and does not undo an
  AI ship's neutralized state.
- No rendered check was made.

Proof:
- A temporary probe in the real headless game, now removed: unarmed lines
  changed nothing; the lost section was refused and no health changed; `repair
  @player` filled the rest, kept the loss and left the hold alone; `repair
  @lock` repaired the locked station; `ship lock` did not resolve. After
  Save/Load the pools and the loss were the same and `@lock` named the same
  station. The probe set the lock and the damage directly, and it removed the
  debris before the save, because a headless game cannot load debris.
- Tests pass for `nova_console`, `nova_command`, `nova_events`, scenario lint,
  the editor inspector and the web site and widgets.

Scope check before closure:
- `repair` checks everything before its first write: the hull, the dead
  marker, the named section, then the surviving set. Its survival rule is
  that of `plan_plate_repair`: health above zero and not disabled.
- `lookup::ship` and `lookup::station` are the only readers of the keywords
  that resolve a hull, so each ship argument takes both and nothing else
  does. The other callers are Tab, content lint, the editor id field and the
  `ships` CONTROL column. Scenario scripting reads neither keyword.

Bounded at closure: the baseline failures above (the recipe test, the
`system_encounters` Load check, the craft-queue round trip and three
`save_continuity` tests) were not run again for this slice and stay
unrepaired.

## Delivery and verification
- Map catalog/parser/help in `crates/nova_command/src/commands.rs`, dispatch and completions in `crates/nova_console/src/`, terminal UI and all adapters, callers, docs and web examples before replacing syntax.
- Deliver syntax, inspection and research operations first. The ship candidates are not in this delivery.
- Done when normal and cheat operations under the same noun resolve to the correct permission; an unarmed run cannot mutate through any cheat route; catalog, help and completion agree; old syntax is retired; and tests prove prerequisite closure, clear refusal without partial mutation, and real dock/undock through Save/Load. Update command docs and changelog.
