# Scenarios

A scenario places objects in a world and defines objectives using events, filters, actions, and variables. Every scenario uses the same system, from short tutorials to Open World.

<a id="what-a-scenario-places"></a>

## Objects a scenario can place

A scenario can place these object types:

- **Asteroids** are movable rocks with a radar signature. They are pulled by [gravity wells](../gravity-wells/) but do not have gravity of their own. Weapons and mining beams carve asteroids away until they are destroyed (see [Shooting rock](../combat-weapons/#shooting-rock)).
- **Planets** are large indestructible bodies with terrain and a [gravity well](../gravity-wells/). Their type and seed set the terrain, biomes, and polar cap.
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
- **Three tutorial stories** teach the game in three chapters each. You can launch any chapter directly from the Scenarios list, and you can retry if your ship is destroyed.
    - **The Cadet:** Fly Trainer Seven. _Basic Training_ teaches flight controls, target locks, and turret fire, ending with two drones. _The Grey Mule_ teaches speed matching, docking, towing, and stripping or refurbishing a wreck. _The Old Watch_ teaches refurbishing, operating, and defending a derelict station.
    - **The Castaway:** Start on a damaged cargo ship with Wick. _Adrift_ teaches rebinding a turret, mining iron ore, crafting a hull plate, and repairing the hull. _The Harbour_ teaches trading, jobs, refitting sections, and research. _The Reckoning_ teaches combat against raiders using all weapons on a warship.
    - **The Trader:** Start with a freighter and 400 credits. _First Cargo_ teaches buying, selling, deliveries, and orbiting a planet. _The Salt Road_ teaches escorting an unarmed freighter through two ambushes. _Your Own Flag_ teaches buying a Ceasefire, hiring a ship, and buying a station.
- **Menu backdrops** are live simulation scenarios that play in random order behind the main menu: **Torpedo Gauntlet**, **Asteroid Weave**, **Duel Cycle**, and **Waystation Traffic**. Mods can add backdrops by declaring a scenario with `role: Backdrop`.

You can read the campaign stories as comics on the [Story](../../story/) page.

## Basic Training, task by task

Basic Training starts in **Trainer Seven** at the Fleet gunnery range, with instructions from Range Control and Chief Adler. Most autopilot controls start locked and unlock as you complete each task:

1. **Fly to ALPHA.** Turn toward the marker ahead on the left and hold <kbd>W</kbd> to fire the thruster.
2. **STOP.** Press <kbd>X</kbd> once and release <kbd>W</kbd> so the autopilot brakes to zero speed. Firing the thruster or pressing <kbd>Z</kbd> cancels STOP.
3. **Roll.** Hold <kbd>Q</kbd> or <kbd>E</kbd> to roll the ship on its side, then roll back level.
4. **Move to BRAVO with RCS.** Hold <kbd>Shift</kbd> and move the mouse to slide sideways, and scroll the mouse wheel to move up or down. The bar under the speed readout shows remaining RCS.
5. **Lock the planetoid.** Stay outside combat mode, point at the planetoid, and hold <kbd>Ctrl</kbd> until the white travel lock completes. GOTO uses the white travel lock.
6. **GOTO.** Press <kbd>G</kbd>. The autopilot flies to the planetoid and stops 500 m away.
7. **ORBIT.** Inside the planetoid's gravity well, press <kbd>O</kbd> and wait until the orbit stabilizes.
8. **Return to CHARLIE.** Get a travel lock on the nav beacon and press <kbd>G</kbd>, or fly there manually.
9. **Lock Target 1.** Hold the right mouse button to enter combat mode, then hold <kbd>Ctrl</kbd> on Target 1 for a red combat lock.
10. **Destroy Target 1.** Hold the left mouse button to fire. The turret aims at the locked target.
11. **Destroy Target 2 and Target 3.** Fly closer if your rounds do not reach them.
12. **Defeat two drones.** Destroy or neutralize both drones. A damaged drone that drifts out of the range also counts.

<figure class="figure">
    <!-- Capture: assets/tutorial-radar-lock.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/tutorial-radar-lock.png</span>
        <span class="figure__placeholder-note">The white travel-lock bracket on a WAYPOINT 8 km ahead, taken outside combat mode, with the G GOTO hint under it.</span>
    </div>
    <figcaption class="figure__caption">Hold Ctrl to lock the object you point at. Outside combat mode you get a white travel lock. In combat mode you get a red combat lock.</figcaption>
</figure>

Tap <kbd>Ctrl</kbd> to clear a target lock at any time.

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
            >The Scenarios tab on a base install: Season 1
            and its first chapter at the top, the tutorial
            stories below it, Basic Training selected and its
            description in the detail pane.</span
        >
    </div>
    <figcaption class="figure__caption">The Scenarios menu lists every playable installed scenario. Without mods, it shows the three tutorial stories and the first chapter of Season 1.</figcaption>
</figure>

Open **Scenarios** in the main menu to start or replay any playable scenario, including mod scenarios. Menu backdrops are not listed here.

Click `[-]` or `[+]` to collapse or expand a campaign. Chapters appear in play order and can be launched directly. Standalone scenarios appear below the campaigns. A base install includes three tutorial stories (three chapters each) and **Season 1** (one chapter).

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
