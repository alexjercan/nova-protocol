# Replace Nova Commands and expand cheat tools

- STATUS: OPEN
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Replace the in-game command language, not the scenario scripting language. Remove superseded syntax instead of maintaining two command sets.
- Short verbs for common actions; target before operation for state groups such as `credits me set 5000` and `ammo me refill`.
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

- Confirm `scenario load` before abandoning an active run. `bindings` and `bind` use the same qualified action names.
- Optional live targets default to `me` where listed. `me` resolves to the currently controlled hull, including a station when valid for the operation; `lock` resolves to the current travel lock. Otherwise use a typed exact ID. Complete valid IDs and refuse missing, ambiguous or ineligible targets without mutation.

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

## Ship command candidates to decide before implementation
- Group live ship changes under `ship <ship> <action>`, e.g. `ship me repair [section]` instead of top-level `repair`. The basic repair action restores surviving sections only.
- Consider separate commands to rebuild missing sections, add a section at a named socket, and damage a section. Decide parts/credits, fit and overlap constraints, and whether damage follows ordinary severing, loot and mission events.
- Decide whether to offer both destruction through the normal game path and direct deletion. Define effects on jobs, loot, docking, controlled hulls, durable references and saved state before adding either. Names, defaults and refusals for these candidates are not final.

## Stable ship IDs and readable output
- A control switch must not change the original ship's ID. `me` follows control. Verify exact-ID targeting before and after Switch, retake, and Save/Load.
- Audit command output for unclear fields and status values. Give `ships` a clear header and explain each column. Verify the terminal output before and after Switch.

## Delivery and verification
- Map catalog/parser/help in `crates/nova_command/src/commands.rs`, dispatch and completions in `crates/nova_console/src/`, terminal UI and all adapters, callers, docs and web examples before replacing syntax.
- Deliver syntax, inspection and research operations first. Verify movement and docking against their owning game systems in a separate slice. Resolve ship candidates before implementation, without silently adding them to the initial set.
- Done when normal and cheat operations under the same noun resolve to the correct permission; an unarmed run cannot mutate through any cheat route; catalog, help and completion agree; old syntax is retired; and tests prove prerequisite closure, clear refusal without partial mutation, and real dock/undock through Save/Load. Update command docs and changelog.
