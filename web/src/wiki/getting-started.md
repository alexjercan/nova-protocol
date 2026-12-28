# Your first flight

Nova Protocol is a build-and-fly space shooter. You take a modular ship into a scenario with asteroids, salvage, enemy ships, and planets that provide static gravity wells. Everything moves under real Newtonian physics - momentum persists and nothing dampens you, so you fly the ship, not a cursor. The flight computer can fly for you through real thrusters, but a fresh manual burn press or RCS input hands control back to you. This page is the whole first flight: how to launch, the core gestures, Basic Training beat by beat, and where to go next.

## Launch and start

The game boots into a main menu. On a first launch a card in the bottom-left corner offers you **Basic Training** straight away, with **Open lessons** beside it and **Not now** to put the card away for good. **Start Basic Training** puts you on the Fleet gunnery range in a ready-made armed trainer, so there is nothing to build first. The other doors can wait.

The card is a one-time offer, not the entrance: the menu's **Lessons** row always opens the handbook, whose first row is **Basic Training**, and **Settings > Interface > Training prompt** switches the corner back on if you want it.

Under it sits a **field note** - one short fact taken from the handbook, with **Open lesson** to read the page it came from and **Don't show again** to stop the notes appearing on the menu. It changes each time you come back to the menu, and the same notes fill the slot at the bottom of every loading screen, which that switch does not touch. While a practice range loads, the note is about what that range teaches. **Settings > Interface > Field notes** switches the menu card back on.

While a menu window is open - Settings, Lessons, Load, Scenarios, Mods, the New Game setup or the MODS DISABLED report - the menu buttons and both corner cards hide, and the window stands alone over the backdrop. Close the window and they come back.

<details class="explain">
<summary>Show the full menu rundown</summary>

- **Continue** - desktop build only, once a save stands: heads the menu, names the newest saved world and how long ago it was saved, and opens it as **Load** would.
- **New Game** - opens the world setup in two steps. The first step takes a name for the world (desktop build only) and a seed (a fresh one each time, or type your own), with **Randomize**, **Next** and **Cancel**. Under the seed a 3D chart shows the seed's sectors round your starting station before the world exists: right-drag turns it, the wheel zooms, and the legend identifies chart marks. The second step lists the start roles, each rated one to three stars for difficulty. Select one with the mouse, or with <kbd>Up</kbd> and <kbd>Down</kbd>, to see its ship, starting credits and cargo, bonuses, and objectives in order. Hover a bonus for its description. Press **Expand** for a larger ship view with callouts for fitted parts. Press **Create** to start, or **Back** to change the seed. The step keeps one size for every role, so **Create** stays in place; details that do not fit scroll on their own bar. The name opens on **New World**, or the next free **New World 2**, **New World 3**, ... when that world exists. **Create** puts you in the role's ship, docked at your **starting station** - the nearest station of a civilization that begins as your Ally - in an open world of sparse asteroid clusters, planetoids and [generated ships](../ships/#generated-ships), generated from the seed and streamed in around you as you fly. Press <kbd>Tab</kbd> for the [interface](../interface/): its **Jobs** tab lists the station's board, its **Inventory** tab trades with the station and its **Ships** tab hires the station's workers and its **Stations** tab sells the station, while you sit there. A fresh world posts one objective, **Take a job**, with the interface key beside it; the chip stays up until you first open the interface, and nothing waits on it. A seed whose nearby civilizations keep no allied station is refused on the seed field, so pick another. The role's charter, a finite sequence of objectives and not an ending, stands under **Goal** on the [Jobs](../interface/jobs/) pane as you play. The same seed gives the same world on the same build. On the desktop build the world saves itself as you play, and the pause menu's Retry becomes **Load last save**; see [Saved worlds](../scenarios/#saved-worlds). The web build keeps no saved worlds.
- **Load** - desktop build only, and greyed until a world is saved: lists your saved world folders and resumes the one you pick, or marks one that cannot load. Each row reads the world's name and start role, its play time and how long ago it was saved. The details draw the save's chart in 3D, then its **FLEET** - the ship you fly, and the owned ships, escorts and owned stations when it has any - and its open objectives: each held job, then your start role's goal with its next unmet milestone only, not every milestone line. **Delete** removes the one you pick after you confirm.
- **Sandbox** - opens the Mod Hub. Create or open a mod, build ships and scenarios in it, and test-fly them.
- **Lessons** - opens the training handbook. Its first row is **Basic Training**: click it, then **Start**. Under it the lessons stand in learning order, from the units and the screen to the settings. Each one teaches one thing, with a demonstration, a few lines that show the keys of your own bindings, and a link into this manual. A lesson with something to fly has a **Practice** button: it opens a short level of its own, where an instructor talks you through it and the key row shows only the keys you need. The handbook keeps track of what you have done: a lesson you open is marked **read**, and one is marked **done** when you win its practice level. Both are kept between sessions, in their own file beside your settings.
- **Scenarios** - opens the complete scenario picker, every scenario your enabled mods ship included.
- **Mods** - opens the installed-mod and online-catalog browser. A mod whose content will not load or fails its checks is switched off for you and named in one **MODS DISABLED** notice on the front door; its files stay installed, so you can update, remove or switch it back on from this screen.
- **Settings** - adjusts volume, graphics quality, window mode and the UI theme, and shows the control reference. The desktop build opens borderless fullscreen; **Windowed** is one click away. Alt-tab leaves the game running; **Settings > Graphics > Pause when unfocused** pauses it instead.
- **Exit** - quits (hidden in the browser build).

</details>

<figure class="figure">
    <!-- Capture: assets/tutorial-menu.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/tutorial-menu.png</span>
        <span class="figure__placeholder-note">The main menu over its live backdrop: a section-built gunship holding station in a rock band, with the New Game / Sandbox / Scenarios / Mods / Settings / Exit options beside it.</span>
    </div>
    <figcaption class="figure__caption">The game boots into a main menu; New Game opens the world setup.</figcaption>
</figure>

In any scenario, <kbd>Esc</kbd> pauses the game and gives you Resume / Retry (restart the current scenario) / Settings / Back to Main Menu / Exit.

For your first flight, pick **Start Basic Training** on the card, **Start** on the **Basic Training** row at the top of **Lessons**, or **Basic Training** in **Scenarios**. It teaches one thing at a time and unlocks each verb of the flight computer with the task that needs it, so a key that answers with a deny buzz early on is not unlocked yet. Each task is done as soon as the range sees you do it.

## The first two minutes

Distances read in meters and kilometers and speeds in meters per second (`m/s`); see the [glossary](../glossary/).

- **Burn.** Hold <kbd>W</kbd> (or <kbd>Space</kbd>) for the thruster burn and aim with the mouse. You point the hull, then thrust where the nose looks. The velocity sphere beside your ship shows where you are actually going.
- **Lock a target.** Put it in the middle of the screen and hold <kbd>Ctrl</kbd> to sweep the radar; the radar picks what is under the screen centre, and the hollow box shows what you are about to lock. Settle on it and hold steady for a moment - a short lock-on dwell has to fill (longer the farther the target is) before the lock latches, and sweeping off before then cancels it. A white crosshair is a travel (nav) lock; raise weapons first (see below) and it lands as a red combat lock instead.
- **GOTO.** With a lock, tap <kbd>G</kbd> and the autopilot flies you there - it burns over, flips, and coasts to a stop just off the target. <kbd>Z</kbd>, a fresh press of <kbd>W</kbd> or <kbd>G</kbd> again hands the ship straight back to you; the mouse does not, because while the computer flies your look input only swings the camera.
- **Raise weapons and fire.** Hold the right mouse button to raise weapons (combat stance); your reticle goes red and the ship is now "hot". Left mouse fires the turrets and launches torpedoes. A torpedo only launches while you hold a red combat lock.

That is the core loop: burn, lock, GOTO, shoot. Basic Training covers all of it on an armed trainer, ORBIT included.

## Three stories to learn the game

Basic Training is the first chapter of one of three tutorial stories. Each story teaches the whole game, but in another order, so pick the one that sounds like you. All nine chapters are in **Scenarios**, and you can start any of them directly.

| Story | You are | You learn first | Then |
|---|---|---|---|
| **The Cadet** | a cadet in a rusty military trainer | to fly and to shoot | to dock with a wreck, tow it, strip or refurbish it, then to wake, run and defend a station |
| **The Castaway** | alone on a broken hauler, with the machine that runs it | to rebind a gun, mine, craft and repair | to trade, take a job, fit a part and research, then to use every weapon of a warship |
| **The Trader** | the new owner of an old freighter | to dock, sell, buy and deliver | to escort a convoy, then to buy a ceasefire, hire a ship and own a station |

One short task stands at the top of the screen, and a gold marker shows where to go. The person who speaks tells you how to do it. A line stays as long as it takes to read; <kbd>Enter</kbd> goes to the next one, and every line stays in the **Comms** tab of the interface. The world does not stop while the interface is open, and you still hear the story there. If the ship is lost, **Retry** starts the same chapter again.

## The free-flight range

<figure class="figure">
    <!-- Capture: assets/wiki-sandbox-range.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-sandbox-range.png</span>
        <span class="figure__placeholder-note">The sandbox free-flight range from the player ship: the rock belts ahead and target hulks to port.</span>
    </div>
    <figcaption class="figure__caption">The sandbox range: nothing to win, nothing to lose but the ship.</figcaption>
</figure>

**Sandbox** opens the Mod Hub. Press **New**, name a mod, keep the **Free-Flight Range** template and press **Create**. Build a hull, press **Play**, and you launch into a range with nothing to win and nothing to lose but the ship:

- **Rock belts**: a shallow one off to starboard, and a deeper wall of bigger rocks straight ahead.
- **Target hulks** off to port - inert bare-hull wrecks that never shoot back. Practice fire.
- **Pickets** further out. They sit neutral and ignore you until you paint one with a combat lock or fly too close, and then they fight. There is no way to un-wake one.
- **Beacons** that swap the sky as you pass through them - one out, one back.
- A **planetoid** off to port with a real gravity well. It is far enough that you have to go looking for it.

Nothing here ends. The objective on your HUD just names the way out: <kbd>F1</kbd> returns to the editor at any time, and if you die the overlay offers **Retry** on the same range with the same ship.

## Mining and cargo

<!-- Route verified against crates/nova_authoring/src/base_content/start_roles.rs (the start roles and their kits), crates/nova_authoring/src/base_content/ships/block.rs (each start hull's collar, intake and mining beam), crates/nova_world_base/src/sector_ships.rs (`ship_stock`, `ship_credits`; every generated ship starts with goods and credits), crates/nova_world_base/src/clusters.rs (a living station gets a `trader_market`) and crates/nova_world/src/streaming.rs `spawn_sector_ship` (derelicts are lootable; a living generated ship trades its own stock and credits). -->

Every start hull carries a docking port on its port flank and a cargo intake. The mining tug and the salvage hauler also carry a mining beam. The cargo is what keeps a ship fighting: a [repair](../interface/hull/) spends hull plates, and every idle [reload](../combat-weapons/#magazines) spends ammunition. Press <kbd>Tab</kbd> and step to the **Inventory** pane to see what you carry.

1. **Take from a wreck.** Each generated derelict wreck carries its own mixed goods - it may hold no hull plates at all - and a share of its credits. Travel-lock one, line one of your ports up with one of its ports and press <kbd>D</kbd> to [dock](../sections/docking/#flying-the-approach). In the Inventory pane, click an item and **Take** to [take](../interface/inventory/#take-and-give) it, or click **Take credits** to take its whole balance in one click. <kbd>D</kbd> again lets go.
2. **Mine a rock.** Point the emitter at a rock inside 100 m and hold <kbd>V</kbd>. No travel lock is needed. The [mining beam](../sections/mining-beam/#cutting-ore) cuts the nearest rock it meets once a second, and the ore drifts off in canisters.
3. **Pick up a canister.** Turn the door of your [cargo intake](../sections/cargo-intake/#taking-a-canister-in) toward a canister within 120 m, and the intake pulls it in. Every whole item your cargo has room for goes in; the rest stays in the canister.
4. **Drop cargo.** Undocked, click an item in the Inventory pane and press [**Jettison**](../interface/inventory/#jettison-and-pickup). Close the pane and the intake drops it as canisters, which you can pick up again.

Ore sells to a docked partner that trades: a living station or a living generated ship, each with its own goods and credits. Buy and Sell work once you dock with a calm one you have not neutralized. A station's job board may also ask for ore in a [Bring job](../interface/jobs/). Mined ore stays in your cargo until you sell it or hand it in.

## Where to go next

That is everything you need to get off the launch pad. The rest of the wiki is the full reference:

- [Flight & autopilot](../flight-autopilot/) - how ships move and what GOTO, ORBIT and STOP each do.
- [Gravity wells](../gravity-wells/) - how static wells on planets and anchors affect mobile asteroids, ships, rounds, and torpedoes.
- [Ships & damage](../ships/) - what a hull is made of and how it comes apart.
- [Targeting & radar](../targeting-radar/) - deliberate locking, stances, and per-section fine-lock.
- [Combat](../combat-weapons/) - the engagement ladder and the rules every weapon shares.
- [Ship sections](../sections/) - what each part of a ship does, one page per part.
- [Keybinds](../keybinds/) - the complete control reference for keyboard and gamepad.
- [Glossary](../glossary/) - the recurring terms and units in one place.

<p style="margin-top: 2.5em"><a href="../../play/" class="btn btn--primary">Launch the game</a></p>
