# Scenarios

A scenario places objects in a world and defines objectives using events, filters, actions, and variables. Every scenario uses the same system, from short tutorials to Open World.

<a id="what-a-scenario-places"></a>

## Objects a scenario can place

A scenario can place these object types:

- **Asteroids** are movable rocks with a radar signature. They are pulled by [gravity wells](../gravity-wells/) but do not have gravity of their own. Weapons and mining beams carve asteroids away until they are destroyed (see [Shooting rock](../combat-weapons/#shooting-rock)).
- **Planets** are large indestructible bodies with terrain and a [gravity well](../gravity-wells/). Their type and seed set the terrain, biomes, and polar cap.
- **Clouds** of dust or gas have no solid parts. Ships and shots pass through them, and they hide everything behind them from [radar](../targeting-radar/#line-of-sight).
- **Ships** are built from [ship sections](../sections/) and use a player or AI controller. The scenario sets which controls each ship can use.
- **Nav beacons** are waypoints that you can lock with a travel lock. Radar detects them within 12 km by default, and a scenario can change that range or attach a trigger area.
- **Lights** illuminate the scene. A scenario with no lights renders black.

A scenario action creates each **trigger area**. A trigger area is an invisible volume that fires events when a ship enters or leaves it.

## How scenario objectives work

Scenario objectives run on **events**, **filters**, **actions**, and **variables**. An **event** fires when a condition happens, a **filter** checks whether the handler applies, and an **action** updates the game, such as posting a new objective. Handlers can read and write typed **variables** (numbers, strings, and booleans).

For example, an objective can complete when you enter a trigger area, neutralize a target ship, or dock with a ship. Completed chapters can play final Comms messages before the victory screen appears.

See the [Create docs](../../create/scenarios/) for scenario authoring and the full list of events, filters, and actions.

<a id="the-shipped-scenarios"></a>

## Scenarios included in the game

- **Open World** is the scenario started by **New Game**. The seed generates the star system, and your start role sets your ship, starting cargo, and credits. You start docked at the nearest Allied station.
    - **Weapons:** Default controls bind point-defense turrets to fire, railguns to <kbd>R</kbd>, torpedo bays to <kbd>F</kbd>, and mining beams to <kbd>V</kbd>.
    - **Ships and stations:** Civilizations populate sectors with AI patrol ships, traders (which dock at nearby stations and trade), and ring, spire, or yard stations. More advanced civilizations have larger, better-armed, better-stocked stations. Extinct civilizations leave derelict ships and one dead station.
    - **Loot and trade:** Dock with a derelict or neutralized ship and use **Take** or **Take credits** in the [Inventory pane](../interface/inventory/#take-and-give). Calm Ally and Neutral ships trade instead. Enemy ships and ships in combat refuse docking.
    - **Relations and Ceasefire:** Neutralizing three intact ships of a civilization within one hour of play lowers its relation by one step (and shifts its allies down and rivals up by one step). Completing three jobs at its stations raises its relation by one step. Enemy stations refuse docking (`<NAME> REFUSES DOCKING`), and only Ally stations sell stations or workers. Attacking a Neutral or Ally ship triggers 15 minutes of hostility. Buy a **Ceasefire** in the [Factions pane](../interface/factions/), or wait two hours of play without a new offense for an Enemy you provoked to return to Neutral. See [Rival civilizations](../factions/#rival-civilizations).
    - **Persistence:** Destroyed asteroids and looted wrecks stay as you left them when sectors unload. Stations and traders restock over play time (not from reloading).
    - **Objectives and saves:** Open World has no fixed scenario objective; accepted jobs and your start role goal appear in the [Map](../interface/map/) Sectors view under **Objectives**. On desktop, progress saves automatically (see [Saved worlds](#saved-worlds)); the web build does not keep saved worlds.
- **The Long Way Home** is the three-chapter campaign. You fly the Slow Morning, a damaged ship from a civilian convoy, with help from its computer, WICK.
- **Menu backdrops** are live simulation scenarios that play in random order behind the main menu: **Torpedo Gauntlet**, **Asteroid Weave**, **Duel Cycle**, and **Waystation Traffic**. Mods can add backdrops by declaring a scenario with `role: Backdrop`.

The [Story](../../story/) page has standalone comics set in the same universe.

## The Long Way Home

1. **Cold start.** Learn to turn, thrust, brake, roll, and use RCS. Get a travel lock on open space and use GOTO to leave the asteroid belt.
2. **Spare parts.** Take hull plates and PDC rounds from a wreck, then repair your ship. Cross the scrapyard from asteroid to asteroid past two sentries, and salvage supplies from a second wreck. Then undock and fly off towards Service Depot 12.
3. **Close call.** Cross open space from asteroid to asteroid while raiders patrol on both sides. Dock at a station, rebuild the missing sections and place a PDC. Then escape from the raiders.

If your ship is destroyed, select **Retry** to restart the chapter. After a victory, select **Continue** to start the next chapter when one is available.

## How to start or replay a scenario

<figure class="figure">
    <!-- Capture: assets/wiki-scenarios-picker.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-scenarios-picker.png</span
        >
        <span class="figure__placeholder-note"
            >The Scenarios menu with The Long Way Home expanded and Wake up selected.</span
        >
    </div>
    <figcaption class="figure__caption">The Scenarios menu lists every playable installed scenario. The base game includes The Long Way Home.</figcaption>
</figure>

Open **Scenarios** in the main menu to start or replay any playable scenario, including mod scenarios. Menu backdrops are not listed here.

Click `[-]` or `[+]` to collapse or expand a campaign. Chapters appear in play order and can be launched directly. Standalone scenarios appear below the campaigns.

You can create your own scenarios and mods using the Mod Editor or `.nova` files. See the [Create docs](../../create/).

## Saved worlds

<!-- Route: crates/nova_world_base/src/save/mod.rs (`create_world`, `open_world`,
     `list_worlds`, `delete_world`, `world_slug`, `WorldRefusal`), save/session.rs
     (`WorldSaveSession`, `SaveReason`, death at :316-347), save/transients.rs
     (`FrozenTransient`, `WORLD_RESUME_SECONDS_MAX` 240 s); crates/nova_menu/src/
     world_setup.rs (Create), load_screen.rs (Load), save_status.rs (save
     notice), leave.rs (leave overlay, Retry), outcome.rs (Defeat Load last
     save); crates/nova_authoring/src/base_content/scenarios/open_world.rs
     (the death Defeat); crates/nova_assets/src/storage.rs
     `worlds_root`; crates/nova_core/src/loading_screen.rs (resume progress
     line). -->

The desktop build saves your New Game worlds automatically. The web build does not keep saved worlds and has no **Load** button on the main menu.

Each saved world is stored in its own folder under `nova-protocol/worlds` in your system data directory (`~/.local/share/nova-protocol/worlds` on Linux, `~/Library/Application Support/nova-protocol/worlds` on macOS, or `%APPDATA%\nova-protocol\worlds` on Windows).

The default world name is `New World`. You can enter 1 to 32 letters, digits, spaces, `_`, or `-`, select a seed and start role, and press **Create**. If the name is already taken or invalid for your filesystem, the game shows the reason under the name field and does not start. The first save runs as soon as the world loads.

The game saves when you enter a new sector and when you leave through **Back to Main Menu**, **Exit**, or the window close button. While saving, the HUD shows `Saving world...` at the bottom right, then `World saved` for three seconds, or `SAVE FAILED: <reason>` if saving fails. The HUD toggle key (<kbd>~</kbd>) also hides these notices. If a save fails while leaving, select **Try again** or **Leave without saving** (which keeps your last successful save).

If your ship is destroyed, the **DEFEAT** panel shows "Your ship was destroyed." On desktop, select **Load last save** or press <kbd>Enter</kbd> to resume from your last save. You can also select **Main Menu**. If no save is available, including on web, <kbd>Enter</kbd> returns to the main menu. The game does not overwrite your save after destruction. In a saved world, **Load last save** also replaces **Retry** in the pause menu.

### What Load restores

When you load a saved world, the game restores:

- Your ship: position, velocity, sections, damage, hull plates, ammo, reloads, cargo, credits, key bindings, and chase-camera zoom.
- Your [Map](../interface/map/) of visited sectors, stations, and wrecks, plus active and completed [jobs](../interface/jobs/).
- All visited sectors and active objects near your ship, including turret rounds, torpedoes, asteroid fragments, and detached sections with their remaining lifetimes.
- Your docking partner and port, active STOP, GOTO, or ORBIT order, travel, combat, and component locks, and RCS reserve.
- Scenario objectives, markers, story log, variables, and active timers. One-shot events that already ran do not fire again.

Some visual effects, such as sparks, are not restored on Load (a known issue). If a saved lock, order, or dock target is missing, or the saved docking port is occupied, Load refuses the save and shows the reason on its row.

While restoring the world, the loading screen shows `RESTORING SECTORS <live> / <desired>`. If restoration takes longer than 240 seconds, Load fails.

<a id="a-refused-load"></a>

### Why a saved world does not load

The Load screen lists each saved world folder and its start role. While the game checks a save in the background, the row shows `CHECKING` and **Load** is disabled. A world that cannot be opened is marked `INVALID`. Pressing **Load** checks the world again before starting. Select the row to see its refusal tag; the game log records the full reason.

| Reason                                                                                       | Tag          |
| -------------------------------------------------------------------------------------------- | ------------ |
| The world is open in another instance of the game                                            | `LOCKED`     |
| The save uses a different save schema (this version uses `v1`, not v0.18.0 saves)            | `FORMAT`     |
| The scenario named in the save is not in the game or enabled mods                            | `SCENARIO`   |
| The start role named in the save is not in the game or enabled mods                          | `ROLE`       |
| A save file is missing, damaged, or mismatched                                               | `UNREADABLE` |
| The save references an item, ID, or asset file not found in current content                  | `MISSING`    |
| A file read or write failed                                                                  | `IO`         |
| Sectors and active objects did not finish restoring within 240 seconds                       | `UNRESTORED` |
| Two objects match the same saved ID, or a saved asset file fails to load (fails immediately) | `UNRESTORED` |

You can change or disable a mod and still load a saved world as long as the save does not reference missing content from that mod. If a saved item or content reference is missing, the row shows `MISSING`.

### Delete a saved world

Select a world on the Load screen and press **Delete**, then press **Confirm** to permanently delete it or **Cancel** to keep it. You can also delete an `INVALID` world. Deletion cannot be undone. The game removes only its own save files (`world.ron`, `world.lock`, `state.<n>.ron`, and temporary save files) and then the empty folder.

Delete plays an error sound and removes nothing if another game instance has the world open, the folder is missing, invalid, or a symlink, or the folder contains unrelated files (move those out first). If deletion stops partway through, the world becomes unreadable; press **Delete** again to remove the remaining files.
