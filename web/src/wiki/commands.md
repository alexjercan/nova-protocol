# Commands

Press <kbd>;</kbd> anywhere - the main menu, the editor, mid-flight, on the pause screen, over the [interface](../interface/) - and the ship's CRT monitor opens on **NOVA COMMANDS**: one prompt that can read the run, change your settings, print the flight log, and, once you deliberately arm it, cheat.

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
            >':' over live flight: the monitor, the
            NOVA COMMANDS header, the introduction typing itself out
            against the world it just froze, and 'ships'
            answered from the paused run.</span
        >
    </div>
</figure>

## Getting in and out

<!-- ':' gesture and its guards: crates/nova_menu/src/pause.rs `open_command_shell`
     (not mid-load, not while a settings chip or a ship section is capturing a key).
     Back-out owner (Esc, Start): crates/nova_interface/src/terminal/input.rs
     `close_surface_from_menu_keys`; the `close` command: same file, pending close.
     Return target: `NovaOsCloseTransition::return_to`, set in `open_command_shell`. -->

| You do | What happens |
| --- | --- |
| <kbd>;</kbd> | The monitor opens on the prompt. It needs no ship, so it works in the menu and the editor too. Close it and you are back on exactly what it covered - the menu, the pause screen, the interface pane or your flight. |
| <kbd>Esc</kbd> (or gamepad Start) | Power the monitor off and return to what was underneath. |
| Type `close` | The same animated power-off. |
| Click the **PWR** button | The same again, on the monitor's chin. |
| <kbd>Tab</kbd> | Complete the command. It does not close the monitor. |
| Type `clear` | Wipe the screen back to the introduction, read against the world as it is now. |

<details class="explain">
<summary>Show explanation</summary>

<!-- Freeze: crates/nova_interface/src/pane.rs `add_interface_clock_hold`,
     OnEnter/OnExit(Interface | Commands), `hold_clocks_for_interface`
     (Playing only). -->

Opened over the game, the monitor freezes it: the clocks stop, the cursor is freed, and <kbd>Esc</kbd> belongs to the monitor rather than the pause menu. Opened over the interface, it shares the interface's freeze - the world never runs a frame between the two, and closing the monitor puts you back on the same pane with its camera and selection intact. Opened on the main menu it stops nothing - the backdrop behind it keeps flying, because that is a view and not a game you are being kept out of - but the monitor is still the front-most thing on the screen, so the menu buttons under it wait until you close it.

Two places refuse the key. Mid-load there is nothing yet to inspect. While a ship section or a settings control waits for you to press a key to bind, <kbd>;</kbd> is the key being bound, so it does not open the monitor.

While the monitor is open, nothing you type reaches flight or the pane behind it.

</details>

## The prompt

<!-- Prompt "cmd> ": crates/nova_command/src/terminal/state.rs `PROMPT_PREFIX`.
     History cap 200 (`MAX_HISTORY`) and scrollback cap 500 (`MAX_SCROLLBACK_ROWS`):
     crates/nova_command/src/terminal/state.rs. Completion, ghost and hint line:
     crates/nova_command/src/terminal/{edit,view}.rs. Wheel and PgUp/PgDn:
     crates/nova_interface/src/terminal/input.rs. -->

| Key | At the prompt |
| --- | --- |
| <kbd>Tab</kbd> | Complete the command - repeated presses cycle the matches. |
| <kbd>Enter</kbd> | Run the line. |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Walk the command history (the last 200 lines). |
| <kbd>PgUp</kbd> / <kbd>PgDn</kbd>, or the wheel | Scroll the scrollback (it keeps 500 rows). |
| <kbd>Esc</kbd> | Close the monitor. |

The prompt reads `cmd>`. As you type, a dim ghost continues the line toward the nearest command, and a hint line under the prompt tracks what you have: an unknown word turns the input red and offers a `did you mean` suggestion, and a wrong argument shows the command's usage. <kbd>Tab</kbd> completes command names, the words inside a command, the live ids an argument wants, and `@player` where a hull is wanted. A cheat wears a `[CHEAT]` tag in the list and the ghost; the tag is never part of the line.

## What the introduction tells you

```text
NOVA OS v0.13.0 // COMMANDS
POST ......... command shell / ok
CORE ......... local game runtime / attached
REGISTRY ..... 45 commands / ready
WORLD ........ tutorial / paused
CHEATS ....... disabled / run clean
Hint: type `help` and press Enter.
```

`WORLD` names what you opened over - a scenario id, `main menu`, or `no scenario` - and whether it is running. `CHEATS` is the line that matters: `disabled / run clean` while your run still counts, `enabled / run marked` once it does not. The header carries the same fact in the top right, where `CHEATS: OFF` turns amber and reads `CHEATS: ON`.

## The commands

Every command is in one of two groups. `commands normal` and `commands cheat` list one of them.

| group | what it may do | marks your run |
| --- | --- | --- |
| normal | read the world, change your saved settings, control the shell, load a scenario, start or load a world, do what a pane verb does | no |
| cheat | change the live world; refused until armed | arming does, once |

The same word can start both kinds: `credits` reads a balance, `credits @player add 500` is a cheat. The full form decides which one runs.

A `<ship>` or `<target>` is a live hull's id, ship or station, as `ships` lists it, or one of two keywords: `@player`, the hull you control now, and `@lock`, the hull your [travel lock](../targeting-radar/) is on. Where the argument is `[ship]` or `[target]`, leave it out for `@player`. Both keywords follow a Switch and a Load; they are no ids, and an answer names the hull by its real id. A bare `player` or `lock` is an ordinary id. <kbd>Tab</kbd> completes the keywords beside the live ids, and `section @player <TAB>` offers the sections of the hull you control. With nothing under your control, both are refused; so is `@lock` with no travel lock, or with one on anything but a live ship or station.

### Normal

| command | what it does |
| --- | --- |
| `help [command]` | every command, or one command's usage, arguments and examples |
| `commands [normal\|cheat]` | the whole catalog, or one group of it |
| `clear` | restore the introduction |
| `close` | close the terminal and return to what was underneath |
| `version` | the game version |
| `status` | a compact run and world summary |
| `scenario` | the current scenario, its state and its outcome |
| `scenario load <id>` | abandon this attempt and load a fresh scenario, at once |
| `worlds` | the saved worlds, as the Load list shows them, with each one's state: `ready`, `checking`, `opening` or `refused` and why |
| `world new <seed> <role> [name]` | on the main menu, start a New Game as Create does, e.g. `world new 424242 industrial` |
| `world load <world>` | on the main menu, open a saved world by its name in `worlds`, as Load does |
| `ships` | every live hull, stations included (see [the columns](#the-ships-columns)) |
| `ship <ship>` | one hull: side, integrity, sections, magazines |
| `stations` | every live station |
| `station <station>` | one station: side, integrity, sections, tier, state |
| `sections [ship]` | a hull's sections, with integrity and ammunition |
| `section <ship> <section>` | one section of one hull |
| `inventory [target]` | a hull's items and how much of its hold they fill |
| `credits [target]` | a hull's credits |
| `research [node]` | your tier, the queue and every research node, or one node |
| `where [target]` | a hull's sector, its position in meters and, in the open world, the place `teleport <ship> to` takes back there |
| `objectives` | the open objectives |
| `log` | the flight log: comms, objective updates and ship events |
| `variables [name]` | the scenario's variables, or one of them |
| `bindings [action]` | every registry input action by its qualified name, such as `flight.main_drive`, and what it is bound to, or one of them; dynamic `section.<id>` inputs are not listed |
| `settings` | every current setting |
| `graphics [preset]` | the graphics-quality preset: `low`, `medium` or `high` |
| `volume [channel [value]]` | one mixer channel (`master`, `effects`, `interface` or `music`), from 0 to 1; `volume music 0` silences the songs |
| `window [mode]` | the window mode: `windowed` or `borderless` |
| `bind <action> <input>` | rebind one action by its qualified name, e.g. `bind system.interface_toggle F1` |
| `bind reset <action>` | put an action back on its default |
| `encounters` | the loaded [encounters](../ships/#encounters), and which one is live |
| `cheats status` | whether cheats are armed, and whether the run is marked |

<!-- World commands: crates/nova_console/src/worlds.rs, through
     crates/nova_menu/src/world_setup.rs `run_new_world` (the step Create
     runs) and crates/nova_menu/src/load_screen.rs `run_world_load` and
     `worlds_view` (the open and the list the Load panel runs). -->

`world new` takes the seed and the role the New Game panel takes; the role is its id, and <kbd>Tab</kbd> completes it. With no name, the world gets the next free default name. A taken name, an unknown role and a seed with no start are refused, and nothing is made. `world load` reads the save off the main thread, as Load does, so its answer says only that the open began: the world resumes when the read lands, or `worlds` shows it `refused` with the reason. Both are refused outside the main menu.

`graphics`, `volume` and `window` keep one rule: the command **without** a value prints the setting, the command **with** one changes it. A change here is the same change the settings menu makes, and it is saved the same way.

### Actions

<!-- Commands: crates/nova_console/src/actions.rs. Play gate:
     `refuse_out_of_play`, checked once on the class in dispatch.rs execute.
     Jobs: crates/nova_interface/src/jobs.rs `run_job_command`, through
     `run_job_operation`, the function the Jobs pane runs; a hail row through
     `run_hail_answer`, crates/nova_world_base/src/encounters.rs, the answer
     the pane's hail verbs raise. Trade:
     crates/nova_interface/src/inventory/act.rs `market_view`,
     `listed_goods`, `run_trade`, the function the Buy and Sell confirm runs. -->

These do what a verb in the [Jobs or Inventory pane](../interface/) does, through the same operation, with the same price and the same refusals. They are normal commands: they need no arming and do not mark the run.

| command | what it does |
| --- | --- |
| `jobs` | the job offers you can accept, numbered from 1, and the jobs you hold, by code |
| `job accept <offer>` | accept an offer by its number in `jobs`, e.g. `job accept 2`; a hail offer too, in space |
| `job hand-in <job>` | hand in a held job by its code, e.g. `job hand-in JOB-2`: at its station, or docked with a hail's caller |
| `job drop <job>` | drop a held job, from anywhere, for nothing and with no payout |
| `job refresh <offer>` | pay the fee to replace a board offer with a fresh one, as the offer's paid Drop does |
| `job decline <offer>` | decline the standing hail offer, for no fee; the caller stays where it is |
| `contacts` | list Local map contact codes, names and distances in meters |
| `lock <contact>` | set the travel lock by Local map code. Ambiguous codes and contacts out of sensor sight are refused. |
| `goto` | fly to the current travel lock with ordinary GOTO. A later lock does not reroute the trip until another `goto`. |
| `stop` | brake the controlled hull with ordinary STOP. Repeating the order does not cancel it. A docked hull needs the helm. |
| `flight dock` | capture a real dock with the locked hull. The ports must already be close, facing and within the relative motion limits. Does not move the hulls into place. |
| `flight undock` | release the controlled hull's current dock using normal undocking |
| `fleet <ship> hold` | order a fleet escort to brake and hold position |
| `fleet <ship> follow` | order a fleet escort to resume formation |
| `workers` | list the worker IDs and home stations on your station books |
| `worker <id> <idle\|mine\|trade\|patrol\|release>` | change a worker's job, mine the nearest ore, or release a live worker to the fleet |
| `worker <ship> assign <station>` | put an owned fleet ship on an owned station's books on Idle |
| `worker <id> move <station>` | move a worker to another owned station |
| `recipes` | list the recipe IDs available at the controlled hull's Craft site |
| `craft <recipe> [batches]` | queue the same Craft plan as Inventory. Defaults to one batch and pays inputs, fees and purchases at once. Work runs on the play clock. |
| `research start <node>` | queue the node and its unmet prerequisites, in order |
| `research cancel <node>` | remove the node and its queued dependents, keeping finished units |
| `research move <node> <first\|up\|down>` | move a node without breaking prerequisite order |
| `market` | what you and the docked trader hold, at the trader's buy and sell prices |
| `buy <count> <item>` | buy from the docked trader, e.g. `buy 2 Hull plate` |
| `sell <count> <item>` | sell to the docked trader, e.g. `sell 4 Iron ore` |

An item is its name as the Inventory pane shows it, in any case. An offer number and a job code are read again when the command runs, so run `jobs` again after the list changes. An action runs only in live play: it is refused on the main menu, while the game is paused, while the debug window is open and after the run has ended. Opened over live play, the monitor itself does not stop an action.

The monitor pauses the flight clock. After `flight undock`, close the monitor and let flight resume before you open it again to lock a newly visible contact. A contact in the Local list is not necessarily in sensor sight.

### The ships columns

<!-- `ships` rows: crates/nova_console/src/inspect.rs `ships`. -->

| column | what it reads |
| --- | --- |
| `ID` | the hull's permanent id, the one a command takes |
| `KIND` | `ship` or `station` |
| `SIDE` | the combat side: `player`, `enemy`, `neutral` or `unaligned`; a side, not an owner |
| `INTEGRITY` | hit points left, over the full amount |
| `CONTROL` | `@player` on the hull you control, `owned` on your other hulls, `-` on the rest |

### The flight log

<!-- `log` rows: crates/nova_console/src/inspect.rs `log`. Log model and its
     sources (story feed, objective list, `CombatLockDropped`):
     crates/nova_interface/src/terminal/flight_log.rs. Lock-drop wording:
     `combat_lock_drop_line`. -->

`log` prints the flight log, oldest first. Each row carries its index and a label for its kind:

| Row | Meaning |
| --- | --- |
| `0001 COMMS OKONO > Strip it clean.` | A comms line, with its speaker. |
| `0002 OBJ + Strip it clean.` | An objective posted. |
| `0003 OBJ x Strip it clean.` | An objective completed. |
| `0004 SYS ! Combat lock lost: target out of lock range.` | Your ship's own report. Today that is a dropped combat lock, with its reason: target gone, out of range, behind cover, or no longer an Enemy. |

The log is empty until something happens. It answers the question a player asks afterwards - "why did I lose my lock?" - without putting anything on screen mid-fight.

### Cheats

Every one of these is refused until you run `cheats enable`. That command is the deliberate act, and it marks the run the moment it succeeds - there is no command that unmarks it.

| command | what it does |
| --- | --- |
| `cheats enable` | arm cheats and mark this run, one way |
| `give <target> <item> [count]` | add items to a hull's hold, one when you type no count, e.g. `give @player HullPlate 12` |
| `take <target> <item> [count]` | remove items from a hull's hold, one when you type no count |
| `credits <target> add <amount>` | add a signed amount to a hull's credits, e.g. `credits @player add -500` |
| `credits <target> set <amount>` | set a hull's credits, e.g. `credits @player set 5000` |
| `ammo <ship> refill [section]` | top up every finite magazine on a hull, or one |
| `ammo <ship> infinite <on\|off>` | unlimited ammunition on one hull's weapons |
| `rcs <target> refill` | fill a hull's RCS budget |
| `repair <target> [section]` | restore every surviving section of a hull to full integrity, or one, e.g. `repair @lock` |
| `section <ship> rebuild <lost-section>` | rebuild a lost section on the controlled hull. Uses the ordinary Hull Rebuild site, anchor, parts, station purchase and credit rules. May queue the missing parts instead of fitting immediately. |
| `section <ship> add <section> <socket> <part>` | place a catalogue part in its default orientation on the controlled hull. Requires a valid Refit site, a fitting socket, clear placement, and the normal payment from cargo, owned Storage or purchases. |
| `section <ship> damage <section> <hp>` | apply positive, unattributed HP damage through normal integrity and severing. Refuses a hit that would sever a section or start collapse on the controlled hull. |
| `ship <ship> destroy` | start normal structural collapse. Ordinary destruction, loot and mission rules still apply. Refuses the controlled hull and stations. |
| `research unlock <node\|T2\|T3>` | finish one level of a node and its missing prerequisites |
| `encounter start <id>` | put one [encounter](../ships/#encounters) ahead of your ship at once, e.g. `encounter start base/ambush`. Open world only; refused while an encounter is live or you hold a hail job |
| `teleport <ship> near <target>` | put a ship beside another hull, moving as that hull moves |
| `teleport <ship> to <sector> <x> <y> <z>` | put a ship at rest, meters off a loaded sector's centre, e.g. `teleport @player to sector_1_0_n2 0 -500 12000`. Open world only |
| `dock <ship> <target> [port]` | put a ship at a hull's free docking port, or at the one you name, and clamp it there |
| `undock <ship>` | let a docked ship go |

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

**Why the mark is one-way.** A run that was ever armed was never clean, whether or not you went on to use a cheat. Marking at the moment you ask, rather than at the moment you benefit, is what makes the mark honest - and it gives the refusal something true to say rather than pretending the command does not exist.

**Why a fresh scenario clears it.** A new attempt is a new run. `scenario load <id>` abandons the current attempt without giving it an outcome and without advancing campaign progress, then resets both the arming and the mark.

**What `ammo <ship> infinite off` gives back.** Turning it on suspends the magazine; turning it off restores the authored capacity **full**, and re-seeds the reload from the section's own configuration. It does not try to remember the count you had when you switched it on - a number from before the cheat is not a number the run earned either way, and a full magazine is the state you can reason about.

**The `ammo` cheats do not touch your cargo.** The ordinary idle reload spends matching ammunition from the ship's own inventory (see [Magazines](../combat-weapons/#magazines)); both `ammo` cheats bypass that and act on the magazine directly, spending and returning nothing from stock.

**`give` and `take` change the cargo instead.** The item id is any id in the loaded catalog, in the exact case the content authored it, mod items included - Tab completes it for you. An unknown id lists every id the catalog holds. The count is a whole number above zero, and each item weighs what the loaded catalog says: in base content a hull plate 10 kg, a PDC round 0.2 kg, a rail slug 20 kg, a torpedo 150 kg, and a mod that replaces an item can change its mass. The whole quantity fits the ship's free cargo space or none of it is added: with 280 kg free, 29 base hull plates are refused whole. `take` is the same the other way: a hull that holds fewer than the count loses none. An unknown hull or a bad count changes nothing either. The idle reload then loads from the new stock as usual.

**`credits ... add` and `credits ... set` change the purse.** The amount is a whole number: `add` adds it, and a negative amount takes credits away; `set` replaces the balance. A write that would leave the balance below zero is refused and changes nothing, so `credits @player add -500` on a ship that holds 410 cr leaves it at 410 cr. A non-integer amount, an unknown hull or a hull without a purse changes nothing either. Each change raises `OnCreditsChanged` with `cause: Cheat`, so a scenario that watches the purse sees it.

**`ship destroy` is not direct deletion.** It starts normal collapse. There is no `ship delete` command. Save/Load keeps the resulting game state, not the command line.

**`repair` rebuilds nothing.** It spends no hull plate and works on any live ship or station, away from a dock. A lost section stays lost, and so does one that is breaking off: naming either is refused. A dead hull, such as a derelict, is refused whole.

**`research unlock` completes research without packs or a station.** It finishes the named node and its missing prerequisites. A repeatable node starts at level 1; each later unlock of that node adds one level and lists it. A held prerequisite never gains a level, a finished non-repeatable node stays finished, and start-role grants stay grants. Only completed nodes leave the queue and lose their partial progress. An unlock beyond the supported level or unit limit is refused without changes. `T2` and `T3` name the node that opens the tier, not every node in it. No station changes its tier.

**What `teleport` refuses.** A station, a docked ship and a ship that waits for its berth do not move, and neither does a ship with something in the place it would stand. In the open world every sector the hull would reach into must be loaded; <kbd>Tab</kbd> lists those. `to` counts its meters from the centre of the sector, and an offset that leaves the sector is refused. `near` leaves 200 m between the two hulls, takes the side the ship is on first, and does not dock. A refusal moves nothing.

**`dock` follows the rules of the `DOCK` key.** Both ships must be free to dock, the target must admit the ship, and the ship must fit at a free port: it takes the best port where it stands clear. In the open world it also refuses a pair that no save can keep, such as two ships that are neither yours nor at a station. A refusal moves neither hull. `undock` is the release the `DOCK` key makes.

**This is not the scenario language.** A scenario author has a much larger vocabulary (spawning, despawning, allegiance, forced launches, outcomes). None of it is reachable from this prompt. The tables above are the whole public surface, and a new scenario action does not appear here unless somebody deliberately adds it.

</details>

## The monitor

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

The monitor is a physical one - a NOVACRT 9000, per its brand plate - and its chin controls are real. They are clicked directly (everything above them, on the glass, is clicked *through* the curved picture), and their settings persist across sessions:

| Control | What it does |
| --- | --- |
| **BRIGHT** knob | Four detents of picture brightness, from dim to blazing. |
| **SCAN** knob | Four detents of scanline strength, from clean to heavy. |
| **SND** toggle | Mutes every monitor sound; the indicator bulb goes dark. |
| **PWR** button | Powers the monitor off - the LED flashes orange while the picture collapses. |

<details class="explain">
<summary>Show explanation</summary>

<!-- CRT composite + pointer forwarding: crates/nova_interface/src/terminal/crt.rs.
     Shader physics: assets/shaders/nova_os_crt.wesl (hum bar, mains flicker,
     retrace beam, power collapse, degauss). Casing detail: terminal/casing.rs.
     Sounds: terminal/sound.rs, crates/nova_sound/src/lib.rs. -->

The picture is a real tube, not a flat overlay: the terminal renders offscreen and is shown through one screen shader, so the green glyphs bloom into a phosphor halo, the image bows with barrel curvature under scanlines, grain and an edge vignette, a hum bar drifts, the mains flicker breathes, and a retrace beam sweeps by every few seconds. Your mouse works through all of it: clicks on the glass are mapped through the same curvature, so the control you see under the cursor is the one you hit.

The monitor sounds like it looks, when SND is up: a key tick per character, a heavier clack on Enter, an ok blip when a command runs and an error buzz when it does not, a completion tick per Tab step, the power sweep up and down, and a low ambient bed humming the whole time it is on. Around the glass, the casing carries its bezel, corner screws, a vent grille and the spec line `P22 GREEN PHOSPHOR . 15 IN . TYPE CQ-4`.

</details>

## Driving it from outside

<!-- The wire's command lane: crates/nova_channel/src/protocol.rs, apply.rs.
     Launch lock: crates/nova_gameplay/src/cheats.rs CheatsLockedAtLaunch,
     checked in crates/nova_console/src/dispatch.rs execute.
     Command scope: crates/nova_command/src/scope.rs PlayerScopedCommands,
     applied in crates/nova_console/src/lookup.rs, dispatch.rs, completion.rs. -->

The development process channel carries the same lines. `{"tick":120,"command":"graphics low"}` is the text you would have typed, resolved by the same parser and run by the same dispatcher, and the acknowledgement names the command, its class (`utility`, `readonly`, `setting`, `action` or `cheat`) and its result. Every class but `cheat` is the normal group. There is no separate wire vocabulary to learn or to drift: the input lane named `action` is refused, and `job accept 1` goes on the `command` lane. The line may start with `;`, the key that opens the prompt: `{"tick":120,"command":";graphics low"}` is the same line.

A channel session refuses every cheat, `cheats enable` included, unless the game was launched with `--cheats`. The refusal holds for lines typed into the prompt and for an armed save you load. `--cheats` arms nothing by itself: `cheats enable` still arms and marks the run.

In a channel session, a ship or station ID resolves only a hull you control or own, including your fleet. `ships` and `status` list and count only yours, and <kbd>Tab</kbd> offers only their IDs in ship or station arguments. `contacts` and `lock` use Local map codes, not hull IDs or diagnostic state. `variables`, `encounters` and `encounter start` are refused.
