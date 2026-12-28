# Commands

Press <kbd>;</kbd> to open the **NOVA COMMANDS** console from the main menu, Mod Editor, pause menu, [Tab interface](../interface/), or flight. Use the console to inspect the game state, change settings, read the flight log, and run cheat commands after enabling cheats with `cheats enable`.

<figure class="figure">
    <!-- Capture: assets/loops/command-shell-open.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/command-shell-open.webm</span
        >
        <span class="figure__placeholder-note"
            >Press ; during flight: the command console opens with
            the NOVA COMMANDS header, prints the startup text, and
            runs 'ships' while paused.</span
        >
    </div>
</figure>

<a id="getting-in-and-out"></a>

## Open and close the command console

<!-- ';' gesture and its guards: crates/nova_menu/src/pause.rs `open_command_shell`
     (not mid-load, not while a settings chip or a ship section is capturing a key).
     Back-out owner (Esc, Start): crates/nova_interface/src/terminal/input.rs
     `close_surface_from_menu_keys`; the `close` command: same file, pending close.
     Return target: `NovaOsCloseTransition::return_to`, set in `open_command_shell`. -->

| Action                                  | Result                                                                                                            |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| Press <kbd>;</kbd>                      | Opens the command console. Works in flight, the main menu, the pause menu, the Tab interface, and the Mod Editor. |
| Press <kbd>Esc</kbd> (or gamepad Start) | Closes the console and returns to the previous screen.                                                            |
| Type `close`                            | Closes the console.                                                                                               |
| Click **PWR**                           | Closes the console using the button below the display.                                                            |
| Press <kbd>Tab</kbd>                    | Completes the command at the prompt without closing the console.                                                  |
| Type `clear`                            | Clears the screen and prints the startup text again.                                                              |

<details class="explain">
<summary>Show explanation</summary>

<!-- Freeze: crates/nova_interface/src/pane.rs `add_interface_clock_hold`,
     OnEnter/OnExit(Interface | Commands), `settle_interface_clock_hold`
     (Playing only). -->

Opening the console during flight or over the Tab interface pauses game time and frees the cursor. <kbd>Esc</kbd> closes the console instead of opening the pause menu. Closing the console returns you to the same screen or interface pane with your camera and selection unchanged. On the main menu, the background scene keeps playing while menu buttons wait until you close the console.

You cannot open the console while the game is loading or while Controls or the Hull pane is waiting for a keybind (pressing <kbd>;</kbd> binds that key instead).

While the console is open, keyboard input goes only to the console.

</details>

## Command prompt and completion

<!-- Prompt "cmd> ": crates/nova_command/src/terminal/state.rs `PROMPT_PREFIX`.
     History cap 200 (`MAX_HISTORY`) and scrollback cap 500 (`MAX_SCROLLBACK_ROWS`):
     crates/nova_command/src/terminal/state.rs. Completion, ghost and hint line:
     crates/nova_command/src/terminal/{edit,view}.rs. Wheel and PgUp/PgDn:
     crates/nova_interface/src/terminal/input.rs. -->

| Key                                               | Function                                                  |
| ------------------------------------------------- | --------------------------------------------------------- |
| <kbd>Tab</kbd>                                    | Completes the command. Press repeatedly to cycle matches. |
| <kbd>Enter</kbd>                                  | Runs the command.                                         |
| <kbd>Up</kbd> / <kbd>Down</kbd>                   | Cycles through the last 200 commands in history.          |
| <kbd>PgUp</kbd> / <kbd>PgDn</kbd>, or mouse wheel | Scrolls through up to 500 rows of console output.         |
| <kbd>Esc</kbd>                                    | Closes the console.                                       |

Type commands at the `cmd>` prompt. Dim text shows a suggested completion, and the hint line below shows usage or a `did you mean` suggestion if a word turns red. Press <kbd>Tab</kbd> to complete command names, subcommands, live IDs, and `@player`. Cheat commands display a `[CHEAT]` label in suggestions; type only the command itself.

## Console startup text

```text
NOVA OS v0.19.0 // COMMANDS
POST ......... command shell / ok
CORE ......... local game runtime / attached
REGISTRY ..... 78 commands / ready
WORLD ........ tutorial / paused
CHEATS ....... disabled / run clean
Hint: type `help` and press Enter.
```

`WORLD` shows the current scenario ID (or `main menu` / `no scenario`) and whether the game is running or paused. `CHEATS` shows `disabled / run clean` or `enabled / run marked`. The top-right corner of the console header displays the same status as `CHEATS: OFF` or an amber `CHEATS: ON`.

<a id="the-commands"></a>
## Command catalog

<!-- wiki-data:count -->
<!-- Generated by web/generate-wiki-data.mjs -->

The console has 78 commands, including 19 cheats.
<!-- /wiki-data:count -->

Commands are divided into normal commands and cheats. Run `commands normal` or `commands cheat` to list either group.

| Group  | What the commands do                                                                                              | Marks run as cheated                          |
| ------ | ----------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| Normal | Inspect the world, change settings, control the console, load scenarios or worlds, and run Tab interface actions. | No                                            |
| Cheat  | Modify the live world directly. Requires running `cheats enable` first.                                           | Yes, permanently when you run `cheats enable` |

The full command determines whether it is normal or a cheat. For example, `credits` displays your balance, while `credits @player add 500` is a cheat that changes it.

For `<ship>` or `<target>`, enter a live ship or station ID from `ships`, `@player` for the ship or station you currently control, or `@lock` for the live ship or station in your [travel lock](../targeting-radar/). Optional `[ship]` and `[target]` arguments default to `@player`. `@player` and `@lock` always resolve to your current hull and travel lock, including after a Switch or Load. Bare `player` or `lock` without `@` are treated as ordinary IDs. Press <kbd>Tab</kbd> to complete live IDs, keywords, and section names (for example, `section @player <TAB>`). Both keywords require controlling a hull, and `@lock` requires a travel lock on a live ship or station.

### Normal commands

<!-- wiki-data:normal -->
<!-- Generated by web/generate-wiki-data.mjs -->

| Command | Description |
| --- | --- |
| `help [command]` | Show every command, or explain one |
| `commands [normal\|cheat]` | List every command, or one group |
| `clear` | Restore this shell's introduction |
| `close` | Close the terminal and return to what was underneath |
| `version` | Show the game version |
| `status` | Show a compact run and world summary |
| `scenario` | Show the current scenario, state and outcome |
| `scenario load <id>` | Abandon this attempt and load a fresh scenario |
| `worlds` | List the saved worlds, as the Load list shows them |
| `world new <seed> <role> [name]` | Starts a New Game from the main menu, e.g. `world new 424242 industrial`                                                                 |
| `world load <world>` | Load a saved world from the main menu, as Load does |
| `ships` | List live hulls, stations included |
| `ship <ship>` | Inspect one hull |
| `stations` | List live stations |
| `station <station>` | Inspect one station |
| `sections [ship]` | List a hull's sections |
| `section <ship> <section>` | Inspect one section of one hull |
| `inventory [target]` | List a hull's items and load |
| `credits [target]` | Show a hull's credits |
| `research [node]` | Show the research tree, or inspect one node |
| `where [target]` | Show the sector and position of a hull |
| `objectives` | List the open objectives |
| `log` | Print comms, objective updates and ship events |
| `variables [name]` | List scenario variables, or read one |
| `bindings [action]` | List input actions, or inspect one |
| `settings` | Show all current settings |
| `contacts` | List Local map contact codes and ranges |
| `recipes` | List recipes at the controlled hull's Craft site |
| `workers` | List workers on owned station books |
| `jobs` | List the job offers and held jobs, as the Jobs pane does |
| `market` | List the docked trader's prices and your hold's |
| `graphics [preset]` | Print or change the graphics quality preset |
| `volume [channel [value]]` | Print or change a mixer channel's volume |
| `window [mode]` | Print or change the window mode |
| `bind <action> <input>` | Rebind one input action |
| `bind reset <action>` | Restore one action's registered default |
| `encounters` | List the loaded encounters and the live one |
| `cheats status` | Report arming and run-mark state |
<!-- /wiki-data:normal -->

<!-- World commands: crates/nova_console/src/worlds.rs, through
     crates/nova_menu/src/world_setup.rs `run_new_world` (the step Create
     runs) and crates/nova_menu/src/load_screen.rs `run_world_load` and
     `worlds_view` (the open and the list the Load panel runs). -->

Run `world new` and `world load` from the main menu. `world new` takes a seed, a start role ID (<kbd>Tab</kbd> completes roles), and an optional world name (omitting the name picks the next default name). Creation fails if the name is already taken, the role is unknown, or the seed has no valid start. `world load` loads a saved world in the background and resumes when loading finishes; run `worlds` to check if loading failed and why.

Run `graphics`, `volume`, or `window` without a value to print the current setting, or pass a value to change and save it through the same settings system as the Settings menu.

### Flight, job, and inventory actions

<!-- Commands: crates/nova_console/src/actions.rs. Play gate:
     `refuse_out_of_play`, checked once on the class in dispatch.rs execute.
     Jobs: crates/nova_interface/src/jobs.rs `run_job_command`, through
     `run_job_operation`, the function the Jobs pane runs; a hail row through
     `run_hail_answer`, crates/nova_world_base/src/encounters.rs, the answer
     the pane's hail verbs raise. Trade:
     crates/nova_interface/src/inventory/act.rs `market_view`,
     `listed_goods`, `run_trade`, the function the Buy and Sell confirm runs. -->

These normal commands perform the same operations, at the same prices and rules, as their controls in the [Jobs and Inventory panes](../interface/). They do not require cheats and do not mark the run.

<!-- wiki-data:actions -->
<!-- Generated by web/generate-wiki-data.mjs -->

| Command | Description |
| --- | --- |
| `lock <contact>` | Set the travel lock on a contact in sensor sight |
| `goto` | Fly to the current travel lock with ordinary GOTO |
| `stop` | Brake the controlled hull with ordinary STOP |
| `flight dock` | Capture a dock with the locked hull at the current pose |
| `flight undock` | Release the controlled hull's dock |
| `fleet <ship> hold` | Order a fleet escort to brake and hold position |
| `fleet <ship> follow` | Order a fleet escort back into formation |
| `craft <recipe> [batches]` | Pay the live Craft plan and queue its work |
| `research start <node>` | Queue a research node with its unmet prerequisites |
| `research cancel <node>` | Cancel a node and its queued dependents, keeping completed units |
| `research move <node> <first\|up\|down>` | Move a queued node without breaking prerequisite order |
| `worker <id> <idle\|mine\|trade\|patrol\|release>` | Change a worker's role, mine nearby ore, or release the worker to your fleet                                                                         |
| `worker <ship> assign <station>` | Assign an owned fleet ship to an owned station on Idle |
| `worker <id> move <station>` | Move a worker to another owned station |
| `job accept <offer>` | Accept an offer by the number `jobs` lists it under |
| `job hand-in <job>` | Hand a held job in at the docked station |
| `job drop <job>` | Drop a held job, with no payout |
| `job refresh <offer>` | Pay the station's fee to swap a board offer for a fresh one |
| `job decline <offer>` | Decline the standing hail offer, for no fee |
| `buy <count> <item>` | Buy items from the docked trader at its price now |
| `sell <count> <item>` | Sell items from your hold to the docked trader at its price now |
<!-- /wiki-data:actions -->

Use the item name shown in Inventory (case-insensitive). Run `jobs` again after offers change, because offer numbers and job codes are resolved when the command runs. Action commands require live play and are unavailable on the main menu, on the pause menu, with the debug window open, or after a run ends.

After `flight undock`, close the console and let flight resume before opening it again to lock a newly visible contact. A contact must be within sensor sight to lock, even if it appears on the Local map.

### The ships columns

<!-- `ships` rows: crates/nova_console/src/inspect.rs `ships`. -->

| Column      | Meaning                                                                                 |
| ----------- | --------------------------------------------------------------------------------------- |
| `ID`        | Permanent hull ID used by commands                                                      |
| `KIND`      | `ship` or `station`                                                                     |
| `SIDE`      | Combat side: `player`, `enemy`, `neutral`, or `unaligned` (see `CONTROL` for ownership) |
| `INTEGRITY` | Remaining HP out of maximum HP                                                          |
| `CONTROL`   | `@player` for the hull you control, `owned` for your other hulls, `-` for all others    |

### The flight log

<!-- `log` rows: crates/nova_console/src/inspect.rs `log`. Log model and its
     sources (story feed, objective list, `CombatLockDropped`):
     crates/nova_interface/src/terminal/flight_log.rs. Lock-drop wording:
     `combat_lock_drop_line`. -->

`log` prints the flight log from oldest to newest. Each row shows an index and a category label:

| Row                                                      | Meaning                                                                                                              |
| -------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `0001 COMMS OKONO > Strip it clean.`                     | Comms message with its speaker                                                                                       |
| `0002 OBJ + Strip it clean.`                             | Objective added                                                                                                      |
| `0003 OBJ x Strip it clean.`                             | Objective completed                                                                                                  |
| `0004 SYS ! Combat lock lost: target out of lock range.` | Ship system report, such as why a combat lock ended (target lost, out of range, behind cover, or no longer an Enemy) |

Use `log` after combat to check why a combat lock ended.

### Cheats

Run `cheats enable` before using any cheat command. Enabling cheats permanently marks the current run as using cheats.

<!-- wiki-data:cheats -->
<!-- Generated by web/generate-wiki-data.mjs -->

| Command | Description |
| --- | --- |
| `cheats enable` | Arm cheats and mark this run, one way |
| `give <target> <item> [count]` | Add items to a hull's hold |
| `take <target> <item> [count]` | Remove items from a hull's hold |
| `credits <target> add <amount>` | Add a signed amount to a hull's credits |
| `credits <target> set <amount>` | Set a hull's credits |
| `ammo <ship> refill [section]` | Refill every finite magazine, or one |
| `ammo <ship> infinite <on\|off>` | Turn unlimited ammunition on or off |
| `rcs <target> refill` | Refill a hull's RCS budget |
| `repair <target> [section]` | Restore a hull's surviving sections, or one |
| `research unlock <node>` | Finish one level of a node and its missing prerequisites |
| `section <ship> rebuild <lost-section>` | Pay the ordinary Rebuild cost for a lost section on the controlled hull |
| `section <ship> add <section> <socket> <part>` | Attach a catalogue part on the controlled hull using normal Refit site, socket, and payment rules                                    |
| `section <ship> damage <section> <hp>` | Apply normal integrity damage to a live section |
| `ship <ship> destroy` | Start ordinary structural collapse on a non-controlled ship |
| `encounter start <id>` | Fire one encounter ahead of the player ship |
| `teleport <ship> near <target>` | Put a ship beside another hull |
| `teleport <ship> to <sector> <x> <y> <z>` | Put a ship meters off a sector's centre |
| `dock <ship> <target> [port]` | Dock a ship at a hull's free port |
| `undock <ship>` | Let a docked ship go |
<!-- /wiki-data:cheats -->

<details class="explain">
<summary>Show explanation</summary>

<!-- The mark: crates/nova_gameplay/src/cheats.rs:43-63 (arm() is one-way, begin_new_run clears).
     Arming checked once, on the class: crates/nova_console/src/dispatch.rs.
     Restoration rule: SuspendedSectionAmmo, crates/nova_ship/src/sections/ammo.rs:98.
     `give`, `take`: crates/nova_console/src/cheats.rs `hold_change` (mass from the
     loaded `GameItems`); base item masses: crates/nova_authoring/src/
     base_content/items.rs `item_catalog`; Tab
     completion from the loaded catalog: crates/nova_console/src/completion.rs
     (`GameItems`). `credits add` / `credits set`: crates/nova_console/src/
     cheats.rs `credits_write`, through `ShipInventoryReports::change_credits`
     (crates/nova_gameplay/src/inventory.rs), cause `Cheat`. `research unlock`:
     `PlayerResearch::unlock`, crates/nova_gameplay/src/research.rs. `repair`:
     crates/nova_console/src/cheats.rs. `teleport`,
     `dock`, `undock`: crates/nova_console/src/movement.rs; the sector guard:
     `sector_spot`, crates/nova_world/src/streaming.rs; the berth search:
     `dock_at_clear_port`, crates/nova_ship/src/sections/docking_section/
     clear_dock.rs. -->

**Cheat mark and new scenarios.** Running `cheats enable` permanently marks the current run, even if you do not run another cheat command. Loading a fresh scenario with `scenario load <id>` starts a new run and resets both cheat status and the mark.

**`ammo` cheats.** Turning `ammo <ship> infinite on` suspends the weapon magazine; turning it `off` restores the magazine to full capacity. Neither `ammo` cheat consumes or returns ammunition in cargo (unlike normal idle reloads, see [Magazines](../combat-weapons/#magazines)).

**`give` and `take`.** Use an exact item ID from the loaded catalog (mod items included; <kbd>Tab</kbd> completes IDs) and a positive integer count. `give` adds the full quantity only if free cargo space fits its total mass; `take` removes the full quantity only if the hull holds enough.

**`credits ... add` and `credits ... set`.** Pass a whole number. Negative balances are refused without changing credits. Each change fires `OnCreditsChanged` with `cause: Cheat`.

**`ship destroy` and `repair`.** `ship destroy` triggers normal structural collapse; there is no direct delete command. `repair` restores surviving sections to full HP without spending hull plates and works away from a dock, but cannot rebuild lost sections or repair derelicts.

**`research unlock`.** Completes the named node and any missing prerequisites without spending research packs. Repeating nodes start at level 1 and gain one level per call.

**`teleport`, `dock`, and `undock`.** `teleport` refuses stations, docked ships, obstructed destinations, and unloaded sectors (`to` uses meter offsets from the sector center; `near` places the ship 200 m away without docking). `dock` follows the same port-fit and save rules as normal docking.

**Scope of console commands.** Scenario authoring actions (spawning, despawning, allegiance changes, forced outcomes) are available only in scenario scripts.

</details>

## Monitor controls

<figure class="figure">
    <!-- Capture: assets/wiki-command-shell.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-command-shell.png</span
        >
        <span class="figure__placeholder-note"
            >The whole NOVACRT 9000 at the prompt: casing,
            vents, chin controls, a lit scrollback with the
            introduction, a command answer and a did-you-mean
            suggestion.</span
        >
    </div>
</figure>

<!-- Chin controls: crates/nova_interface/src/terminal/casing.rs. Detents:
     terminal/style.rs. SND mute gate: terminal/sound.rs, dark bulb casing.rs.
     PWR close + orange LED: terminal/shell.rs. Settings persist via the menu
     settings store: terminal/components.rs `NovaOsMonitorSettings`,
     crates/nova_menu/src/settings_store.rs. -->

The controls along the bottom edge of the console monitor save their settings between sessions:

| Control         | Function                                     |
| --------------- | -------------------------------------------- |
| **BRIGHT** knob | Adjusts display brightness across four steps |
| **SCAN** knob   | Adjusts scanline strength across four steps  |
| **SND** toggle  | Mutes or unmutes console sound effects       |
| **PWR** button  | Closes the command console                   |

<details class="explain">
<summary>Show explanation</summary>

<!-- CRT composite + pointer forwarding: crates/nova_interface/src/terminal/crt.rs.
     Shader physics: assets/shaders/nova_os_crt.wesl (hum bar, mains flicker,
     retrace beam, power collapse, degauss). Casing detail: terminal/casing.rs.
     Sounds: terminal/sound.rs, crates/nova_sound/src/lib.rs. -->

The console renders to an offscreen texture and displays it through a CRT shader with scanlines, barrel curvature, and phosphor glow. Mouse clicks on the glass are mapped through the same curvature so clicks land where the cursor points. When **SND** is enabled, the console plays key clicks, command feedback sounds, and ambient hum.

</details>

## Automation channel commands

<!-- The wire's command lane: crates/nova_channel/src/protocol.rs, apply.rs.
     Launch lock: crates/nova_gameplay/src/cheats.rs CheatsLockedAtLaunch,
     checked in crates/nova_console/src/dispatch.rs execute.
     Command scope: crates/nova_command/src/scope.rs PlayerScopedCommands,
     applied in crates/nova_console/src/lookup.rs, dispatch.rs, completion.rs. -->

The development process channel accepts the same commands on its `command` lane (for example, `{"tick":120,"command":"graphics low"}`; a leading `;` is optional). Responses report the command, its class (`utility`, `readonly`, `setting`, `action`, or `cheat`), and its result.

Channel sessions refuse all cheats (including `cheats enable`) unless the game was launched with `--cheats`. Even with `--cheats`, you must still run `cheats enable` to enable cheats and mark the run.

In a channel session, ship and station IDs resolve only hulls you control or own, `ships` and `status` list only your hulls, `contacts` and `lock` use Local map codes, and `variables`, `encounters`, and `encounter start` are disabled.

## Make mods

For the mod editor, content formats, and authoring tools, see [Create](../../create/).
