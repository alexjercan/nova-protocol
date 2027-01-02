# Changelog

All notable changes to this project are documented here.

The format is loosely based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
but groups each release by subsystem (Gameplay & Flight, Combat & Weapons,
Ships & Sections, Scenarios & Objectives, Modding & Mod Portal, Interface & HUD,
Web & Platform, Audio & Visuals, Performance, Fixes, Internals & Tooling) rather
than by Added/Changed/Fixed. This project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

**Before editing this file, read the Changelog section of `AGENTS.md`.**
It owns the rules - the release baseline, the 200-character limit, and what
does NOT get an entry. Another page that states a different rule is wrong.

## [Unreleased]

### Gameplay & Flight

- A cloud blocks radar locks on everything behind it, yours and the enemy's, until the target is within 200 m. Shots and ships pass through it.
- GOTO flies up to beacons with zero standoff. Solid targets keep their normal surface clearance.
- Torpedoes inherit the launch ship's velocity, reduce thrust on long chases to save fuel, and coast after burnout. Dart accelerates fastest, followed by Lance and Serpent.
- Torpedoes use lateral thrust to correct for a moving target, so a single RCS burn is less likely to evade one.
- Torpedoes that are shot down no longer leave fast-moving hull pieces that can ram the target.
- Research uses packs from any ship or station you own, Storage included. A station you own can make packs in Production for it while you are far away.
- Achievements: 31 to earn in New Game, Load, Lessons and Scenarios play, not the Sandbox editor. Each unlocks once, posts an amber HUD notice and is kept in a local record across restarts.
- Crashes are much harsher. Damage goes past the plating into the sections behind it and grows steeply with speed, so a fast crash wrecks a ship. A contact under 10 m/s stays free.
- A ship is neutralized only when it has no working weapon and no working thruster. An armed ship that loses its weapons flees, and the loss of the flight computer no longer ends a fight.
- **Go to** steers around the place where a moving ship will be when the two pass. Before, it could fly into a ship that crossed its path.
- Ships bound for one station all fly there at once and wait for a turn to dock only when they are near it. Before, one ship far away could hold up all the others.
- Cargo now adds its weight to your ship, so a loaded ship accelerates more slowly. A full hold takes 6% to 7% off a base ship's acceleration. RCS and turn rate do not change.
- A turret with no key stays on point defense when the player raises weapons or locks a target.
- The chase camera pulls forward for stations, planets, and bodies larger than your ship. It ignores wrecks and eases back when the view clears.

### Scenarios & Objectives

- Dust clouds stand at some asteroid fields and gas clouds beside some planets, in the open world and in all three story chapters. Ships fly through them.
- The Open World can contain loose cargo near wrecks, asteroid fields, and station approaches. A cargo intake can collect it.
- Scenarios can change a station's trade prices and make parts for Refit and Rebuild free.
- Enemies need 3 seconds of clear sight to detect you, in every mode. Scenarios can change the time. Before, they attacked at once.
- A yellow `?` bar above an enemy fills in the open and drains in cover. A full bar is a red `!`, drains slower, and one look fills it again.
- Scenarios can give a ship a start spin with `initial_spin_degrees`, so a wreck can tumble.
- Helm orders such as `StopShip` and `ForceAlign` work on the player's ship while a scene holds the controls.
- The Long Way Home has three chapters. Learn to fly, salvage, repair, and fight with WICK aboard the Slow Morning.
- In the second and third chapter of The Long Way Home, the ship flies in and stops during the opening scene. You cannot skip these scenes.
- **(breaking)** The Long Way Home replaces Basic Training (`base/tutorial`) and Season One (`season_one`, `base/season_one_chapter_one`). Update mods that reference those IDs.
- All lessons are new and stand in learning order, from the first look around to the game settings. Each teaches one thing, and an instructor talks you through it.
- Every lesson with something to fly has a practice level of its own, won by doing what it teaches. Before, all of them shared 4 levels.
- In a lesson level the key row at the bottom stays on screen and shows only the keys of that lesson.
- After you skip a scene, its title card and last message leave the screen at once, so the first instruction comes up without a wait.
- In story openings, the first line of dialogue now comes after the title card and the skip prompt are gone.
- When your ship is destroyed, the camera stays where it is. Before, it became a free camera that the mouse and the flight keys moved.

### Modding & Mod Portal

- New scenario object `Cloud`: dust or gas with a radius, a shape seed and a color of its own or from what is near. The Mod Editor places it from the Objects list.
- A generated scenario can name a cargo table with `loot_table`. The table rolls the contents of loose canisters in fresh sectors.
- **(breaking)** Torpedo declarations use `acceleration_mps2`, `burn_time`, and `lifetime` in place of speed, drag, and range.
- **(breaking)** The asteroid kind `plain` and the design `base/plain` are removed. Use `rock`, `metal`, `ice` or `carbon`; a mod that names `plain` does not load.
- **(breaking)** Mod content, bundle manifests, the installed catalog, and balance acknowledgments now use `.nova`. The Mod Editor requires `.nova` project files.
- **(breaking)** Each station needs a `station_presentation` with its id. A `ship_presentation` no longer covers a station with the same id.
- Scenarios can react to more player actions: a matched speed, a canceled autopilot, a missed mining beam, a taken helm, a component lock, trade, repair, crafting, research, hiring and more.
- New scenario action `GrantResearch` finishes a research node for the player, with all nodes that it needs, so its sections can be fitted at once.
- `SetCameraAnchor` can look at one part of a ship: `look_at = offset(x, y, z)` is a point that stays in the frame as the ship turns.
- New scenario action `PickOne` runs one action from a list at random, so a repeated line can vary. The picks follow the game's seed and a saved game keeps them.
- New ship designs for scenarios: `base/derelict_solar_array` and `base/derelict_station_frame`, two large wrecks to fly through, with four new broken truss and solar panel sections.
- A ship design with `prop = true` is an object, such as a buoy: no team triangle, no radar contact or lock, and no Map contact.
- Seven new props for scenarios: lights, buoys, a direction sign, a work mast, a drill rig and a pump line. They use eight new light, sign and work sections.
- New scenario action `SpawnCanister` puts a loose cargo canister with items in space, for a ship to collect.
- New scenario object `IceField` (`spawn_ice_field` in `.nova` and Mod Editor) renders dense GPU-batched non-physics ice shards with smooth distance shrink, reserving physics bodies for large icebergs.
- Scenario handlers of one event always run in the order they are written. Before, a `once` handler could run out of turn, and a step that relied on the order could be missed.
- Message and lesson text can hold a key: `{key:free_look}` draws the icon of the live binding, and `{look}` names the mouse or the stick, whichever is in use.
- **(breaking)** A `role = lesson` scenario must list its key row chips in `keys`. Any other scenario may; its key row then stays on screen.
- **(breaking)** Lesson categories follow the new chapters: `Flight`, `Interface`, `OpenWorld` and `Advanced` are gone. The Lessons modding page lists the fourteen that are left.
- **(breaking)** A skippable `Cinematic` with steps that change the scenario needs an `OnCinematicSkipped` handler. Without one, players cannot skip it and lint warns.
- **(breaking)** The first `Outcome` of a scenario is final, with its next scenario. Before, a later one replaced it.
- A `void` world can list `refit`, so players can add and remove sections at a station that the scenario spawns.
- A ship spawn can start with damaged or destroyed sections: `section_damage`. The player can repair and rebuild them.
- New action `ScreenEffect` pulses an alert glow over the screen, with a sound if you name one. The base sound `ship_alert.wav` fits it.
- New action `ShipScan` sends pulses out from a ship, which light up and bracket each hull they reach. The base sound `ship_scan.wav` fits one pulse, in the new category `scan`.
- Messages, objectives and notices now show in one place, at the bottom of the screen, one at a time. The objective stack at the top is gone.
- A message can give an objective: name it in `objective` and put its words between `{goal}` and `{/goal}`. They show in gold with a diamond, and the Comms tab lists them.
- A message can have a `hint` that says which keys to press. It shows in a darker strip under the words and leaves with the message.
- New action `EndTalk` removes the lines of dialogue that still wait. A completed objective does the same.
- **(breaking)** The action `ObjectiveChipHold` is gone. The Comms tab keeps each objective until it is complete.
- Objective markers with `next = true` are a small empty diamond, for the target after the current one. A beacon with an empty label is only a light.
- An empty `keys` list shows no key row in a scenario.
- Hulls without an allegiance have no triangle in the HUD, so wrecks and junk do not fill the screen with marks.
- **(breaking)** The work on a docked wreck is its own interface feature, `strip`. A scenario that lists `inventory` and wants Strip and Refurbish must also list `strip`.
- **(breaking)** AI ships without `detection_seconds` now need 3 seconds to detect a ship. Use `0` for an AI that attacks at once.
- Point lights can have a `model`, such as a station signal light, so that a lamp on a hull is visible.
- New action `ClearScreenEffect` ends the glow of a `ScreenEffect` and its sound early.
- New event `OnGotoStart` fires when the player starts a GOTO, or gives a running one another target.
- New event `OnOutcome` lets a scenario play a cinematic behind the VICTORY or DEFEAT screen. The game stops when it ends, or at once without one.
- New event `OnPointDefenseBlocked` fires when no point-defense turret of a ship can aim at the torpedo that arrives first.
- Scenarios can read the camera view, whether a message is up, a body's turn rate, a ship's hull left, the torpedoes aimed at it, and how far AI ships have detected it.
- The `bank` property reads how far a ship is rolled from level, so a scenario can ask for a roll.
- **(breaking)** `NarrativeCue` has no `accent`: all messages look the same. Delete the field from a mod that sets it. Without `dwell`, a line stays for its reading time.

### Interface & HUD

- Campaign chapters show the keybind ribbon at selected objectives. Scenario authors can change the visible keys during play.
- The HUD no longer shows `DOCKED` or `UNDOCKED` pop-ups.
- After defeat in a saved open world, press Enter to load the last save. The button shows the key.
- The flight HUD hides the FPS and game version by default. Turn on Status bar in Interface settings to show them.
- **(breaking)** GOTO keeps the predicted path and removes the braking-turn ring. World saves now use schema v2 and v1 saves cannot load.
- The velocity and gravity indicators lose their cone. Streaks on the sphere meet at your direction of travel or pull, and get longer and brighter as it grows.
- Move credits between your own ships: dock them together or at one station, select the other ship in **Ships**, and use the new **Credits** block.
- The Left and Right arrow keys now change the pane of the Tab screen instead of `M`. Gamepad `Y` still goes to the next pane.
- Key hints on bright buttons, such as `G` on **Go to**, are now easy to read.
- The icon of the Mining sections now shows its casing.
- The detail panels of the Tab screen show a scrollbar at their edge when they hold more than fits. You can drag it.
- Hardware theme: the scrollbar thumb is now brighter than its track, so you can see your scroll position.
- The Craft panel in **Inventory** scrolls when it does not fit. Before, a running craft queue in a small window could hide Quantity, Max and the **Craft** button.
- In **Inventory**, a newly selected item or recipe now opens at the top of its panel. Before, the panel kept the scroll position of the last one.
- An amount typed past its maximum no longer crashes the game on the next key. This was true for crafting, moving items, repair and credits.
- The **Credits** amount in **Stations** keeps the keyboard while you type, also when the station makes an item.
- **Lessons** keeps the lesson text readable at 1280x720 with a large UI scale. Before, the picture hid it.
- **Lessons** has one mark, **done**: for winning the practice, or for reading a lesson that has none. The **read** mark and the counter are gone.
- **Lessons** opens on Start Here, the Up and Down arrow keys go through the list, and Enter starts **Practice**. Basic Training is in **Scenarios** and on the new pilot card.
- After a practice, **Lessons** opens again on the same lesson.
- Lesson text can have paragraphs, lists and words that stand out, up to 120 words. The lint refuses other Markdown.
- In a small window with a large UI scale, every tab of the Tab screen shows and every page fits: the detail stands below its list, and long tables show fewer columns. Before, both were cut off.
- In **Map**, a click in the gap between two buttons over the map now selects the sector under it. Before, nothing happened.
- The arrow of a recipe keeps a whole head at every UI scale. At 150% it broke into four bars.
- During a radar search, the distance stands to the right of the box and no longer covers the name of a beacon or waypoint.
- Messages come in a new dialogue box: a large face and large words, one at a time, held as long as they take to read. Enter goes to the next one.
- New Settings row Next message: Auto goes on by itself, On key waits for Enter.
- The "Main Drive" is now called "Thruster" everywhere.
- A ship that calls for help now wears a gold `DISTRESS CALL` marker and posts a `DISTRESS CALL: <NAME>` notice. Before, both said `HAIL`.
- The Victory screen waits until the last message is read, so it no longer cuts a story off.
- The world plays on for a moment behind the VICTORY and DEFEAT screens, so you see your ship break up when you lose it.
- Intro title cards sit in the top third, Victory and Defeat screens sit in the lower third with fixed right-stacked buttons and new audio cues, and the skip prompt fades out after its opening cue.
- The keybind ribbon, the flight instruments and the ship markers are hidden during a cutscene and come back when it ends. The VICTORY and DEFEAT screens keep the instruments.
- To skip a scene, hold the key. A short press goes to the next message. Hiding the HUD with `~` now hides the skip prompt too.
- **The world goes on while the Tab screen is open**, and messages show there too. A red strip warns when your ship is shot at. To stop time as before, set World in Tab to Stops in Settings.
- New Comms tab on the Tab screen: open and completed objectives, and every message of the run with its time, kept in saves. A scenario can turn it off in its `interface` list.
- **(breaking)** A `generated` world must list its Tab pages in `interface`, as a void world does. Chapters and lessons now show only the pages they use.
- In a small window with a large UI scale, the target viewfinder is less tall and no longer covers your ship.
- New main menu: large entries with icons at the right edge, over the scene and without a box. **Load** shows only when you have a saved world. It fits small windows at 150% UI scale.
- The main menu works with the keyboard: Up and Down pick an entry, and Enter opens it.
- Main menu Achievements screen: the unlocked count and share, every achievement with its state or count toward it, and a details pane.
- Item and research descriptions no longer name T2 or T3 stations or limit Craft Speed to Production slots: your ship can craft them too, and the bonus applies there.

### Web & Platform

- Steam builds (`steam` feature) mirror achievements to Steam: startup merges both records with no notice, and an unlock reaches Steam once. Other builds need no Steam SDK or client.
- Landing loops and wiki figures show the current game: faceted asteroids, nebula sky, ice planet, styled hulls, a skinned editor hull, and a hero duel whose torpedo hits the enemy.
- The landing page opens on the full-window duel with no top bar. Scrolling moves one slide at a time, and the logo and buttons move into the header. All pages show the game logo.
- The wiki Interface manual has a page for each of the ten tabs, with controls and instructions for each action.
- The wiki Items page lists every item by category with a search box; select one to see its price, recipe, and uses. It replaces the Crafting page.
- The wiki Research Tree page shows the game's Research tree. Select research to see its cost, time, effects, and prerequisites.
- The HUD page's interactive list uses the game's current HUD names, and the
  site's animated diagrams no longer stop with an error when you press **PLAY**.
- Links to a section of a Wiki or Create page show its heading below the site header, also on a phone.
- The wiki HUD manual lists flight and combat indicators, keybind ribbon settings, and docking and pickup sight limits.

### Audio & Visuals

- Planets can have a flat ring in their own colours, with `ring` in a scenario. In the open world some gas giants have one, with a few real asteroids in it. Places you already visited do not change.
- UI ticks, HUD notices, and comms use softer sounds. Rapid fire and impacts share voice limits across ships. Engine beds dip for warnings and comms. Objective handoffs play one cue.
- Docking sleeves come halfway out when you can dock, go back in if the ports move out of line, and extend fully once docked. After an undock they retract fully.
- Scenarios clear the previous music on start or retry. Automatic music waits until the opening ends. Authors can set ordered or shuffled playlists, or choose silence.
- **(breaking)** Ship speed gently widens the chase camera's view. Thrust no longer pulls the camera back, and the free-fly camera keeps its field of view. World saves use the new chase lens state.
- Autopilot thrust corrections blend the exhaust and drive hum to reduce flicker and abrupt sound changes.
- Fire cuts real holes into faceted asteroids: craters, tunnels, undercuts and clean cuts with fresh, darkening walls. Rock that was not hit keeps its facets. Rounds fly into the hole you see.
- A mining beam breaks flat-sided holes out of a rock, like gunfire but without the scorch. Before, a mined rock turned into smooth lumps.
- An asteroid remembers 2,048 separate craters, up from 24, so many holes stay many holes and do not melt into one pit.
- Settings > Audio has a Sound switch: Off silences the whole game at once, and On brings every slider's level back.
- The small crane on industrial hulls is a folded robotic arm now.

### Performance

- Parked and docked ships cost almost nothing per frame: a hull is updated only when it moves far enough to see. Docked, about 15,000 fewer parts are recalculated each frame.
- Game systems spend less time on scheduling: per-frame logic runs on one thread, and only long passes are split. Open World frames are about 10% shorter.
- New effects no longer freeze the game while their shaders compile. They appear a moment later instead.
- Crossing a sector is smoother: ships load and unload one at a time, and an autosave takes about a third of the time and waits for the old sectors to go.
- A new sector's asteroids go to the graphics card over several frames, the nearest first, not all in one long frame.
- Asteroids draw together, not one by one, so a scene with many asteroids takes much less time per frame.
- A physics step poses only what physics reads and leaves drawn detail to the frame: Open World frames are about 6% shorter.
- Ship plating is worked out about 2.5 times faster when a ship appears, and HUD markers measure each ship once per physics step.
- Flying back to asteroids you carved or mined no longer freezes the game for about a second, and loading a world with them freezes it for about 0.4 s, not over 2 s.
- Asteroids packed against each other or a hull touch in at most 8 patches unless they overlap deeply, so a pile takes less physics time per step.
- Distant planetoids and asteroids step through angular-size detail levels and shared far pools, cutting Open World GPU memory >5x and trimming heavy asteroid field geometry.

### Fixes

- Cargo intakes process nearby canisters in the same order before and after Load. Ties between intakes use the ship and section IDs.
- Boot, scenario loading, and asset failure screens follow the selected UI theme.
- The wheel zooms the Hull view only over its 3D viewport. Touchpad scrolling zooms Hull and Map in small steps.
- Locking a beacon no longer shows a faint image of the previous target in the viewfinder.
- Tab no longer opens the interface during a cutscene, title card, or cinematic HUD mode.
- The blue stripes, fin tips and vents of civilian ships no longer flicker. Small parts of the armoured, salvage and industrial styles are fixed the same way.
- The camera cuts directly between cinematic views and to the new ship position after a teleport.
- The cinematic camera keeps moving ships steady in the frame while it changes its angle.
- The red arrows at the screen edge hide during cinematics, like the other flight instruments.
- Hired escorts check their formation flight speed against nearby asteroids and brake in time to steer around them.
- Every mining pulse that hits an ore asteroid now lets out a canister. Before, canisters waited until the space at the cut was clear, and the first pulse on an untouched asteroid cut nothing.
- Combat practice lessons now introduce targets when needed and offer a retry if you take a target out before its required lock.
- Railgun slugs pierce loose wreckage. A loose section costs one quarter of the penetration power of an intact section.
- Breaking a severed wreck fragment produces no salvage.
- Leaving or loading a world right after a Load no longer crashes the game.
- Losing your ship while the sectors around it still load no longer crashes the game.
- A single hit that destroys a ship nobody hit before no longer crashes the game.
- A ship that dies as its cargo intake starts up no longer stops every later save of the world.
- Saving in the middle of a fight no longer fails while a shell that shot off a plate still flies.
- Saving no longer fails while the engine sound of a torpedo in flight plays.
- Leaving a world right after you open it saves it, instead of failing on a station that was not in place yet.
- A wreck that a scenario or a mod places with `lootable = true` and no pilot is now a real derelict: dock to it and you have the helm, and Refurbish is offered.
- A stranded ship can call SOS in any scenario with a generated world. Before, only New Game showed the sign and the Hull button.
- Loose wreckage keeps its armor plates after a second save and Load, and a loaded piece takes crash damage again. The plates on a piece no longer add to its weight.
- A Load puts the saved contacts back from the pause menu and after a fight, so touching ships and rocks carry on as they were saved.
- Pressing a menu row in the same frame that removes it no longer crashes the game.
- Closing a page in the frame its scrollbar or item hint appears no longer crashes the game.
- Selling a huge count in the terminal no longer freezes the game for minutes.
- Ships that break apart against each other no longer crash the game, and a broken-off part no longer pushes the hull it came from.
- A key the game points at keeps a readable word while it is lit. Before, it was gold on bright green.
- The gold diamond of an objective stays in view over a near, large target, for example a station. Before, it disappeared above the screen.
- The ORBIT and GOTO key labels stay on screen when you are close to a planet. Before, they left the bottom of the screen just when you needed them.
- Lock brackets keep thin lines on a near planet or station, and the white one hides while you are docked to its target. Before, they drew thick bars across the screen.
- The ship no longer keeps turning when you hold free look or raise weapons while the mouse is moving.
- An engine you cut goes fully out. Before, its throttle kept a tiny value for a long time.
- Ore cut on the wall of a narrow hole now comes out of the rock. Before, its canister could wait inside for good.
- Ore cut from a rock inside a scenario trigger area now comes out as canisters. Before, it stayed in the rock for good.
- A New Game no longer throws the docked ship and its station into a wild spin at frame rates above 64 FPS.
- The command screen fits its display at every UI scale. Above 100%, its right and lower parts were cut off.
- Rows of a long Scenarios list keep their full height at every UI scale. Above 100%, they were drawn over each other.
- The Map's key hints no longer cover its legend at a large UI scale: they move to a line below it.
- Research boxes show the whole name. Names over 15 characters lost their end.
- A mod you name on its first save still loads after you reopen and save it, copy it or package it. To repair one already broken, open and save it.
- Basic Training: the drones can no longer shoot the trainer's gun off. Only the mount was armoured, not the hull blocks that hold it on.
- A scenario's own song ends when you retry it or go on to the next chapter. Before, a looping song played on into the new run.
- Switching scenarios before one has finished loading no longer runs the next one's opening twice. In an open world that made two player ships and crashed the game.
- A ship that loses a section on the very frame it appears now breaks only where that section was. Before, the whole ship fell apart into single sections.
- A camera move between two shots of a scene starts at the first shot. Before, it jumped back to the view behind your ship at each move.
- An objective label on a small target now stands above the ship marker. The marker triangle no longer covers the text.
- A railgun shot that breaks a big hull shakes the camera once. Before, it shook it once for each plate on the pieces that broke off.
- Play in the editor starts scenarios with ready-made ships again: it refused any that spawn a ship with a light hull, basic thruster or mining beam, such as a copy of Basic Training.

### Internals & Tooling

- Debug builds: F10 sends a ticket through the Clanker Office bridge with inline screenshots, the log, the world state, and a save.
- `npm run serve` shows Markdown, page, picture and manifest edits in the open tab without a manual restart, and no longer redraws the comics on every save.

## [0.19.0] - 2026-12-22

### Gameplay & Flight

- Hull pane repairs are now timed jobs: one hull plate every 4 s of game time, spent as it is fitted. Jobs on several sections run side by side; Tab and pause hold them; Cancel keeps fitted plates.
- A ship with no drive, computer or free port can call SOS from the Hull pane. After 20 s of game time the nearest station that admits you bills 200 cr plus parts, rebuilds them and docks you.
- A saved Open World now keeps running repair jobs, pending rebuilds, an SOS call, the craft queue and running repair kits, and a Load resumes them.
- Load keeps exact Hull section codes, even on inactive hulls, and restores child collider poses and query bounds on the first tick.
- Docked, Rebuild short of parts a craft here makes starts a job: it queues the missing parts and rebuilds once docked with the parts and price. Cancel drops crafts no other job needs.
- **(breaking)** Open World saves use schema `v1`, apart from the game version; other tags, v0.18.0 included, are refused. Changed content or mods load unless a saved id or asset file is missing.
- Crafting: Craft queues steps on the game clock, no cap, one per recipe, missing inputs crafted first. Ship steps run in flight; Station steps wait for a docked living station. Cancel refunds items.
- **(breaking)** Crafting tree: ore refines into 7 materials; ships assemble parts, ammo and kits. A station crafts every recipe its research opens.
- Your ship refines iron plate, graphite, water, ceramic and silicon from ore, anywhere, with no research or fee.
- Repair kit: Use in the Inventory pane restores 80 integrity over 10 s, most damaged section first. A refused use keeps the item; a second kit while one runs is refused.
- Generated stations sell repair kits. Start kits add 3 repair kits, a frame and 2 panels; the transport's also adds 10 hull plates.
- Refine is replaced by Craft: steel, carbon fibre, armor plate, composite, torpedoes and rail slugs need their node or a station with it. Stations craft them and sell materials and parts they make.
- A board job pays its job's formula: base jobs add goods at the ask, 30 cr a km or 250 cr a bounty target section. A hail sums base, goods and range, up to 3x at an advanced station.
- Escorts draw a leg of 12 to 16 km, distress calls and supply runs 6 to 16 km, up from a fixed 10 km. An escort pays a quarter of its cargo, down from half.
- Open World encounters: after 5 to 15 minutes of travel away from stations, a distress or supply hail, an ambush or a derelict find stands ahead. The seed fixes their order; a save keeps them.
- A hailing hull offers a job in space: accept or decline it under Available on the Jobs pane with no dock, or dock with the caller to take it. That dock pays at once; Hand in works while it holds.
- A living generated station that paid out regains credits while its sector is unloaded, to its start balance in 30 minutes of play. Before, a drained one never paid again. Owned stations gain none.
- A station job hand-in pays the whole reward whatever the station holds and no longer debits it: one `OnCreditsChanged`, on your ship. Before, a station short of the reward refused it.
- Job boards draw from one list of jobs by weight for every start role; bounty and escort jobs post only for an armed hull. Before, each role drew from its own mix.
- A Salvage or Bounty job with no wreck or enemy near the station now names its own: a derelict or one raider up to 16 km out, put there on Accept. Before, it posted as a Delivery job.
- Your starting station's board now posts three jobs your start hull can do and lists every one. Before, it hid a job the hull could not do and could list fewer than three.
- A role goal is a chain of paid steps: three of the role's own job, paid as that job pays, then one owned station for 10,000 cr. The pirate counts any ship it neutralizes, 1,000 cr each.
- Salvage now needs cargo room for its whole stack as well as a docking section: Accept is disabled on a hull too small, its hover `Cargo too small`. Before, it asked for the docking section alone.
- A Delivery or Salvage job is done once its stack is in cargo, by Take or Strip: it reads Done, posts its HUD notice and fires `OnJobDone`. Before, Delivery never did and Salvage waited for undock.
- A kill is an offence only when your ship or a fleet escort landed the last hit no more than 30 s before the hull went dead. Before, one old hit made a later kill by anything yours.
- Start credits are 2,200 cr for the industrial and the transport, 1,800 cr for the bounty hunter, the military and the pirate, and 1,500 cr for the scavenger. Before, 1,000 to 2,200 cr.
- A station board asks for raw material by the lot of four: 8 to 32 units of an ore, up from 2 to 8, so an ore run pays about what another job pays for its time.
- RCS input with Shift held now ends a MATCH and flies at once: a wheel step or a deliberate mouse move, not a settling hand. Before, the mouse did nothing until MATCH ended or Shift + X again.
- Shift + X with no travel lock now does what X does: STOP. Before, it posted `MATCH: NO TARGET` and flew nothing. With a lock it is still MATCH.
- A ship with no live flight computer, undocked, now settles its tumble: the spin halves every 8 s, under the 5 deg/s dock limit in about 30 s. Its drift stays. Before, a wreck kept its spin.
- The 5 m/s dock limit is now measured between the two port faces, spin included. Before, it compared the hull centres, so a port a turning hull swung could dock too fast.
- Generated stations have 2 more docking ports, 4 to 10, each at the tip of its own arm, so every port holds a ship at once. One is kept for you; a new game starts docked at it.
- Generated stations grow to fit their port arms, reaching up to 1.5 km from the centre at the most advanced. An escort's hauler waits 2 km off its station, up from 1 km.
- **(breaking)** Stations no longer sell ships. Hire a station worker or refurbish a docked wreck to add a ship to your fleet.
- **(breaking)** Switch hands you a ship or station of yours docked with you or at your station: fly it, fire its guns, refit, craft. X brakes a station on its RCS. The hull you leave keeps its job.
- Switch onto the station your ship is docked at leaves that ship as the station's Idle worker, assignable in the Ships pane. It keeps its cargo and credits until you give it a job.
- Living stations keep miners, traders and patrols. A miner flies to a nearby rock, cuts ore into its cargo and brings it home to the station's cargo; you can watch it work.
- A station's trader loads the surplus a market within 100 km buys, sells it there and brings the credits home. A patrol flies its loop for an hour of play, then docks home.
- A station's free workers are on offer: Hire one for a shift's fee; it renews while you can pay, else ends with a HUD notice; Hire asks once. Before, escorts coasted beside it at 3/2 the hull price.
- A station you own keeps books: move credits to or from it from anywhere. Each worker run costs 2% of its hull price, paid as it starts; a short balance puts the worker on Idle with one HUD notice.
- Owned stations craft from their cargo for free. Extra slots cost more each time. Traders sell stock above Trade targets and buy shortfalls. Frozen workers keep running.
- Stock at a station you own moves free both ways, by Give and Take. Before, its cargo sold to you at bid.
- Buying a station hands you its workers on its books and your side. It leaves its civilization: no merit or offence there. A worker you hired from it is yours.
- The Ships pane orders your escorts from anywhere: Follow, Hold, and Dismiss for a hired escort. A save keeps each Hold.
- A market buys at most 150 of an item it keeps none of, its price falling past 50. A living station resells such stock while its sector is unloaded.
- Player Craft at a station uses the station's own recipes, even an owned one; your research runs its recipes on board instead. Owned Production still uses your research grants.
- Research is yours: one saved queue runs anywhere on the play clock, paid in packs from the controlled hull's cargo; done nodes give owned stations sections, Production recipes and bonuses.
- III+ research repeats: each level costs half the first level's packs more, so more time too. A save keeps your levels, and the pane shows them. A generated station holds one level.
- Research Speed I, II and III+ cut your research unit time, to no less than 50%.
- Craft Speed cuts batch time in Ship and Station Craft, Hull prerequisites and owned-station Production. Its duration scale stops at 40%.
- Ammo Craft Speed gives Ammo batches an extra duration multiplier in Ship and Station Craft, Hull prerequisites, and owned-station Production. Its scale stops at 40%.
- Your Storage I and II add 25% each to base Storage at stations you own; Storage III+ adds 5% per level. Public stations use their own research.
- Salvage Recovery I, II and III+ join the research tree; the Scavenger starts with I. A wreck Strip returns that share of its lost parts, rounded once per part over the hull.
- No recipe is station-only. One no node opens runs free on board, docked too; a gated one does once you hold a node that opens it, else a station that holds one crafts it.
- New nodes: Point Defence, Structural parts, Gear parts, Electronics, Mining Beam, Hull Repair. PDC and beam mounts leave Core engineering. Industrial holds Mining Beam, Bounty Hunter Point Defence.
- Steel, Armor plate, Carbon fibre and Composite open their recipes in Production at every station you own; Advanced metallurgy and Expert composites the packs. Armor plate needs the first.
- Torpedo bays research opens torpedoes; Torpedo Bays II opens the Dart bay. Generated ships mount a part once their advancement reaches its research depth over the deepest node's.
- Twin PDC Turret (Pierce) opens with the Twin Pierce PDC node, which needs both Pierce PDC and Twin PDC. PDC Turret (Pierce) still needs Pierce PDC only.
- Military starts with its Serpent torpedo bay. A new bay needs your Torpedo bays research, then a Refit at a station.
- Rail focus cuts railgun recoil 25% and Rail battery cuts railgun reload time 15%, only on the hull you pilot. Leaving the helm mid-reload keeps the share done.
- GOTO, AI legs, DOCK approaches and escorts now route round ships, stations and wrecks with the 200 m margin; head-on ships pass on their right. Before, only rocks and planets were avoided.
- A cargo canister can now be travel-locked from 2 km, up from about 100 m. It still never takes the combat lock.

### Combat & Weapons

- With weapons raised and no combat lock, held PDC fire follows the actual muzzle even while the turret slews. Locked and Flight Computer fire still wait for alignment.
- Player-locked PDCs track valid leads with less lag and hold fire when no intercept fits round lifetime. Hinge speed and the firing cone are unchanged.
- Overlapping ship sections no longer shield each other from a blast when the shock wave enters both at the same point.
- A neutralized enemy with no working docking port jettisons its cargo in canisters for your intake. Its credits and sections stay aboard; one with a port keeps its cargo until the port is lost.
- **(breaking)** A section shot off drops nothing; its parts wait on the hull. A neutralize, kill or strip pays them; a ship's drops share 3 canisters, close together.
- PDC-armed start roles (scavenger, bounty hunter, military, pirate) carry 3,000 PDC rounds, up from 1,000.
- A generated station that sells PDC rounds opens with at least 4,000, up from 2,000, and restocks back to it.
- Both radar locks (Ctrl) take the nearest body under the screen centre. Before, an 18-degree cone round the look picked, so a centred target could miss.
- Releasing RMB while Ctrl holds a combat sweep turns it to a travel sweep with its own dwell; the combat lock stays. Before, it kept writing combat locks.
- Open World: ships and stations of two neighbouring civilizations seeded Enemy to each other fight on contact, whatever their relation with you. Ally and Neutral pairs do not.

### Ships & Sections

- Refurbish a docked wreck with parts at 3 s per unit. Ships cost at least 10 units and join your fleet. Claimed stations give owner services. Cargo and optional damage stay; work resumes on Load.
- Hull refit can remove the last weapon, flight computer, drive, or unused port without counting it as a combat defeat. Occupied ports and removals that split the hull are refused.
- A whole light hull, basic thruster or mining beam gives back 1 panel, nozzle or capacitor when removed, stripped or shot off. Section field `strip_keep` names the part; without it, no minimum.
- Capital hulls research opens the Capital Bulkhead, a hull cell with 300 integrity and 1.5 t against the Reinforced Hull's 200 and 1 t. Generated ships can mount it.
- The Interceptor flies five drives, up from three: the fastest armed start. The Patrol Picket gains a third drive and six hull cells, and stays the lightest armed start.
- New look for the six start hulls, each in its own style and colour: a pusher tug with a bow boom, a fork-bowed hauler, a necked freighter, a dart interceptor, a hammerhead raider and a tower picket.
- The new start hull shapes reach further from their centre and turn slower. Sustained deg/s: hauler 71 to 59, freighter 75 to 67, interceptor 86 to 76, raider 82 to 73, picket 78 to 76, tug 64 to 63.
- Industrial plating is now ochre, armoured plating dark blue-grey and salvage plating rust, on every ship, wreck and station in those styles.
- A cargo intake's tractor beam pulls a canister its cargo has room for through any hull: 120 m, up to 8 m/s (wide: 160 m, 10 m/s). Outrun it and it lags out of reach. A tag and line mark each.
- Each civilization paints its generated ships, wrecks and stations in one of 15 palettes, reds included; the role sets the tone. Neighbours never share one.
- A civilization's palette also names the style its ship roles and stations wear. Civilian stripes, fins and doors match their hull; every base station wears the station style.
- Each civilization builds its generated ships its own way: longer or stouter hulls, a waist or a shoulder, a pointed or a blunt bow, its own plating pattern. Smaller escort raiders keep their shape.
- Generated ships open their docking ports on the outermost flank, so no part of the hull stands past a port. Before, up to 55 m of a hull stood past its port, toward what it docked at.

### Scenarios & Objectives

- Load keeps active and waiting comms cards without replaying expired cards or cues for cards already shown.
- A save names spent `once` handlers and paid goal steps by id, so new or reordered ones keep progress. Load refuses an id the content lacks.
- Basic Training now ends by pointing you at New Game for your first posting. Before, it pointed at the Scenarios board.
- A new world's Take a job chip now shows the interface key beside it and leaves on your first interface open, also after a Load. Before, it stayed until your first accepted job.
- New `OnInterfaceOpened` scenario event fires when the player opens the interface from flight. An `ObjectiveChipHold` chip now shows the interface key in place of its diamond.
- **(breaking)** A `Generated` world needs `extent`: `Unbounded`, or `Sectors([cells])` for a fixed-seed world where only the listed cells hold bodies, jobs and encounters.

### Modding & Mod Portal

- The base manifest names the ordered `rock_designs.natural` pool and the editor's `rock_designs.default`, both by asteroid design ID. `training_scenario` selects Basic Training.
- **(breaking)** Item `base/SalvagedParts` is removed; ship holds and station goods use `base/Frame` in its place.
- **(breaking)** `SetStance(body, stance)` is now `SetRelation(body, relation)`, and the event `OnStanceChanged` is `OnRelationChanged`. A mod with an old name does not load.
- **(breaking)** Stations hold research nodes: a station's `research` set decides the sections it builds and the recipes it crafts. A section is built only from a `Section` recipe.
- **(breaking)** An `OnResume` handler must be `once`: lint refuses one that is not. A Load fires it once, so a handler left after it made the loaded world differ.
- Each item has at most one recipe: lint, then load, refuse a mod recipe for an output another recipe makes. Replace a base recipe by its id.
- **(breaking)** A `.nova` `cargo_intake` takes `reach_m`, `pull_speed_mps` and `capture_gap_m`. Lint requires the gap to be less than the reach.
- `OnRepaired` now fires when a repair job ends, with every plate it fitted.
- `OnCreditsChanged` gains cause `Rescue`: an SOS rescue takes its charge in one change at the answer. Its `OnRebuilt` events carry the parts taken from cargo and each section's share.
- New base styles `scrap` and `patrol`, worn by the Raider and the Patrol Picket. Each lists fixtures of other base kits under its own palette and greeble rules.
- New content kind `Palette`: finishes and a style per ship role and for stations. Lint refuses a hue near magenta, unknown styles, under 8 palettes. The editor makes them.
- **(breaking)** A style fixture needs `tint: Hull` or `tint: Baked`. A `Hull` piece paints its magenta key in the hull's top finish; lint refuses a key with no tint, or a tint with no key.
- Generated hulls keep their style and faction palette on each spawn. Lint refuses an unknown id and a palette with no style.
- **(breaking)** Start hull section ids moved: `plate_N` names new cells on all six, the tug, hauler, freighter and raider renamed drives, and the raider's mounts are `pdc_port` and `pdc_starboard`.
- **(breaking)** `.nova` recipes declare `inputs` and `outputs`: one item output with a `duration`, or one section output with no duration. The item `refine` field is gone.
- **(breaking)** New item category `Material`; the 11 old part ids are gone.
- **(breaking)** A station spawn carries `advancement` in [0, 1], `inventory` and `credits`, checked against its hull's hold. A station design holds only `hull` and `research`.
- **(breaking)** The `OnCreditsChanged` cause `Refine` is now `Craft`. Crafting no longer charges a batch fee.
- **(breaking)** Station designs lose `services` and `storage_cap_g`: every living station trades, stores, rebuilds, refits, crafts and posts jobs. Its storage follows its Hull sections.
- **(breaking)** UI themes gain the role `button_nominal`, the green go-ahead button. A root theme must declare it; a derived one inherits it.
- **(breaking)** The `OnCreditsChanged` cause `Settle` is now `Ceasefire`: one on your ship when you buy a Ceasefire with an Enemy civilization.
- New content kind `Encounter`: `id`, `weight`, `player` (`Any` or `Armed`) and `kind` (`Hail` with `job` and `line`, `Ambush` or `Derelict`). A mod adds one or replaces a base one by id.
- A job hailed in space fires no job events: `OnJobAccepted`, `OnJobDone`, `OnJobHandedIn` and `OnJobDropped` follow station board and `PostJob` jobs only.
- `OnDestroyed` carries `controlled`: true when the player controlled the destroyed ship or station. The Open World's Defeat reads it, so it follows the hull you control after a Switch.
- `OnJobHandedIn` carries `other_id`, and `GrantCredits` takes `$other_id` there: it pays the hull that handed the job in, after a Switch too. The Open World pays its first-delivery bonus so.
- **(breaking)** A start role drops `jobs`. Boards draw from new content kind `Job`: `kind`, draw `weight`, `player_filter`, item and target pools and a `reward_cr` formula.
- **(breaking)** A start role can list `grant_research(...)` in `grants`. New worlds get those nodes, not their prerequisites. Lint refuses unknown nodes, the root and duplicates.
- **(breaking)** A role `goal` is `steps = [id = count x job]`: each step has an id unique in its goal and pays its job's `reward_cr`. `OwnStation` and `RaidShips` count stations and ships raided.
- New events `OnGoalStepDone` and `OnGoalStepHandedIn` carry `step` and `reward_cr`; a goal step's pay fires `OnCreditsChanged` with cause `GoalReward`.
- **(breaking)** `OnEscortHired` now fires per paid shift with `price_cr` the job fee. Event `OnShipBought` and `OnCreditsChanged` cause `ShipBuy` are removed: no station sells a ship.
- A UiTheme's `segmented` border colour is no longer painted: the options draw the control's only line. A box takes its corner from the theme's `radius` or `panel_radius`.
- New content kind `MusicTrack` adds an `.ogg` song to a situation's playlist with its licence. Actions `PlayMusic` and `StopMusic` play a scenario's own song.
- A scenario planet with a blank `name` is a lint error and refuses the load: the target inset and the Map show that name.
- **(breaking)** Content kinds `PriceTable` and `TradeProfile` are gone: station economy numbers are engine constants. New kind `Cargo` holds rolled item and credit tables.
- A lesson may carry a `cue` (`shown_on`, `done_on`): the signals that show it on a card in the open world and complete it. Lessons gain a seventh category, `OpenWorld`.
- **(breaking)** Every scenario needs `world`. A void lists its interface tabs, `Void((interface: [Map, Hull, Inventory, Craft]))` or fewer; it hides the rest. A generated world shows all.
- **(breaking)** An `Item` states `target_price_cr` in place of `price_lot`, `ask_cr` and `bid_cr`: a station's bid and ask move round it with scarcity.
- New content kind `ResearchNode`: needs, `costs` (item, count, time), effects, repeats, `repeat_scale`. Lint checks the merged tree; a recipe opens once any node is held. A save needs its mod.
- `ResearchNode` effects: `Bonus`, `Approach` on `CraftTime`, `AmmoTime`, `ResearchTime`, `StorageCap`, `RailRecoil`, `RailReload`; `SalvageRecovery`. A repeating node opens nothing.
- **(breaking)** UiTheme palettes add `research`, the violet of research packs. A root theme sets it.
- **(breaking)** Each section `base` needs `density`, in t per cubic cell: mass is collider volume times it. Lint and load refuse a bad value or mass. `density: 1.0` keeps a part's old mass.
- **(breaking)** The Hull Catalogue drops Swap; Remove a section, then Place the new part. The `OnSwapped` event and the `Swap` credit cause are gone.
- **(breaking)** `SpawnStartRole` takes no `id`: write `SpawnStartRole(())`. The start ship gets a generated id at New Game and keeps it through every Switch and Load.
- **(breaking)** Lint and the editor's id field refuse the object ids `@player` and `@lock`: the terminal reserves them.
- **(breaking)** A ship design drops `integrity`: a ship collapses at 10% of its built integrity, a station at 50%.
- Invalid `.nova` content prevents its mod and dependent mods from loading.
- **(breaking)** A `.nova` `item` needs a `category` and a price: `target_price_cr` or one recipe of priced inputs. The Mod Editor writes `.nova` gameplay kinds as `<namespace>/<name>`.
- A `.nova` `ship` or `station` blueprint is a name and its sections. Style, cargo, controller and position come from the spawn or the start role.
- **(breaking)** `.nova` catalog handlers use `world { ... }`, only for session-seeded generated worlds. Root `on` and overlapping world and scenario engine rules are refused.
- A `.nova` `scenario` takes every filter and action as a snake-case call, with `{}` records, tuples and `none`. A handler may carry `label` and `at` for the editor graph.
- **(breaking)** A `once` handler needs an id: `once <name>` unique in its scenario, `once <mod>/<name>` for a global one. Lint and load refuse a missing or shared id.
- **(breaking)** The Mod Editor saves scenarios and ships as `.nova`. A ship a scenario made is `<scenario>__<node>`. A station is saved whole in its spawn.
- New `OnItemUsed` event fires when an item use starts its effect. `.nova` global `OnItemUsed` and `OnAsteroidMined` handlers may also run comms, objective, outcome, timer and destroy actions.
- **(breaking)** `OnMined` carries `asteroid`, the rock's `.nova` design, and no `item`. It fires once per pulse that cuts the rock, with `count` the corners cut.
- A `.nova` `faction_profile` names a RON style and cargo tables per ship role and for stations, for its generated hulls. `.nova` declares no styles. Role `blueprints` and `name_variants` are refused.
- A mod owns the `.nova` namespace of its id, `-` as `_`; an editor mod owns its publish id's. Another namespace may only override a dependency's same-kind id. Lint and load refuse the rest.
- **(breaking)** `.nova` sections build generated ships, credited to the mod that wins the id. Each socket needs an `id` unique in its section. Load refuses a socket on the exit face.
- A `.nova` section declares per-kind gameplay, turret arcs and rates by rig role; a RON `SectionPresentation` of its id gives meshes, sounds and rig. Lint and load refuse misfits.
- A `.nova` asteroid declares only its kind; a RON `AsteroidPresentation` of its id gives its texture and destroy sound. Lint and load refuse a missing or orphan one.
- **(breaking)** A scenario `asteroid` needs `design`, a `.nova` asteroid of its `kind`. `ScatterObjects` takes `asteroid_designs`, (design, kind, weight), in place of `asteroid_kinds`.
- Mining cuts any asteroid in reach and reports the cut. Matching `.nova` `OnAsteroidMined` reward rules roll their cargo tables per corner; no rule means no cargo.
- **(breaking)** Ship and station spawns may name a style; no style means no decoration. Lint and load refuse an unknown style. Start roles still require one.
- A `.nova` `job` may name an item `category` (`category = raw`) its requested items must have. Base jobs, start roles and encounters are `.nova`.
- A `.nova` ship or station needs a RON `ShipPresentation` for its voice, with a hull alarm threshold and optional cues. A dependent mod replaces the whole voice.
- **(breaking)** `content migrate --target <mod>` refuses legacy RON `Consumable` without writing files. Replace it with an authored `.nova` handler.
- **(breaking)** The example mod, Gauntlet and The Ledger ship `.nova` gameplay under their namespace, such as `example/arena`. The Mod Editor no longer opens a save from before the `.nova` layout.
- **(breaking)** Lint and load refuse gameplay in a RON content file and name `content migrate`. RON keeps presentations, styles, campaigns, lessons, UI themes and music.
- **(breaking)** Base items, sections, ships, styles, the waystation, start roles, palettes and scenarios take `base/` ids (`base/HullPlate`). Lint refuses a bare reference; overrides need `base/`.
- A `.nova` `start_role` needs `difficulty = 1`, `2` or `3`, the filled stars its New Game row shows. Lint, then load, refuse a role without it.
- `consts refurbishment` names the parts a refurbishment charges past its real repair. Each part needs a recipe; with none declared, no refurbishment is offered.
- **(breaking)** A section's hit point pool is authored `integrity`, not `health`: in a `section` block, a `config` or `patch` override and an inline `base`. Lint and load refuse `health`.
- Mod Editor Play keeps every part and pose on rough ships, including overlaps, disconnected sections, blocked exits and missing flight systems. Package and standalone load checks stay strict.
- Mod Editor Play checks the void range it flies before it leaves the editor. A block the void cannot run stops Play on the status line, and the document stays open.

### Interface & HUD

- The ship's HUD speed chip shows Refurbish progress and resumes it after Load.
- Ship and section hit points read Integrity: Hull, Catalogue and Ships panes, editor readout and part card, terminal `ships`, `stations`, `ship`, `station`. Armor names plates and armored ships.
- Hire, Buy station and Ceasefire show the price beside the button, red while credits are short. Production lists the slot price under State.
- Hull shows a lost section's authored parts separately from its recovery actions. Place uses owned Storage and owned station cargo without buying those parts.
- Recipe hovers show authored batches. A live step's time hovers Crafting time: its base time, the craft-time modifier and the result.
- New Game: the chart has a legend. Roles show cargo tiles, bonuses with hover details and shorter objectives without payouts. Expand the ship preview to see its fitted parts.
- New Game rates each role in a Difficulty column of one to three stars and lists the roles by it, Transport before Scavenger. Each description adds one practical line on gear or goals.
- New Game: Up and Down select the role above or below. Only Create starts the world.
- Ships and stations name what they carry Cargo, not Hold, in panes, tooltips, jobs, roles and lessons. A station's Storage stays apart; the fleet Hold order keeps its name.
- The key row's DRIVE chip reads THRUST with the Space keycap; W still burns. Main Drive bound without Space shows its own key. Scenarios still pulse it as `DRIVE`.
- The Ship tab is now Hull, so it no longer reads like Ships. Its keys are `hull_*` and its Controls group HULL; a rebind saved under `ship_*` carries over.
- Lessons: a click on Basic Training selects it and shows the course; its Start button launches it. Before, one click on the row started the course.
- The Jobs pane lists every goal step, `GOAL-1`, `GOAL-2`, with meter, reward and Hand in, docked or in flight. The HUD notice posts `GOAL-1 done: hand in`, then `GOAL-1 PAID 3,000 CR`.
- Hull > Sections shows Repair progress and pending Rebuild with Cancel on the affected section. In progress lists only craft steps, including Rebuild parts. The flight HUD tracks jobs.
- Craft completion and sector entry no longer post HUD notices or play their beeps.
- Stranded, a red CALL SOS chip leads the objectives; its key opens Hull, where the red Distress block shows why, the Total with its bill on hover, and the call. The speed chip shows the call.
- Low-ammo warning: when cargo has under one magazine of an ammo item, a notice (`PDC ROUND LOW: 400`, then `PDC ROUND DRY`) and one cue play; the weapon gauge flashes once at LOW.
- Inventory details and hovers share item facts and original batches. Craft shows one live recipe, Quantity, totals and a CRAFTING PLAN. A refused move shows the room or balance in red.
- Inventory: Total weight, Total cost or income and Craft's Total time and Total cost hover their calculation; Weight and Price hover what they mean. Long names end in ... and hover whole.
- Price shows what an item is dealt at here, then a quote's reference and change, `128 cr (120 cr +6.85%)`; it hovers them and its factors. Owned stations show none. Total cost hovers use it.
- Every recipe item, purchase, refund and section hovers its card. A unit the plan buys reads amber, `0/1`; a craft that cannot run shows red counts and no CRAFTING PLAN.
- Inventory: one pick and one filter across your ship, Target and Craft, each list sorted by name. A double click moves 1 by the row's verb, Shift+click the most; a recipe queues 1 batch or the most.
- Inventory: the Target head shows the shown list's balance, if it has one, and its mass and capacity on a meter: a market, wreck, storage, own ship or owned station read away.
- Inventory: Strip, Take all and Take credits share an action column beside equal-width meters. The Credits row stays in place when empty. Without the block, the available actions sit over the lists.
- Inventory: the Strip Cargo meter stacks Onboard, Target cargo and Salvage est. to a capacity mark, with Free after and Over by. Strip's refusal and a held strip's need are hovers.
- The speed chip shows a kit icon while a repair kit runs. The Inventory item detail gains Use; it is disabled while a use would be refused.
- The Map, Hull, Jobs and Inventory panes drop lines and counts that repeat a row, badge or bar, such as a job's cargo count, its hand-in rule and the Inventory result line.
- Craft and Hull queues, SOS, Research and Production share one time-left bar: the bar with its time at its end, `45 s` or `6:15`, dim with `-` while it waits. A tree chip shows the bar alone.
- One speed chip shows ship status: cyan with `AP` on autopilot, `DK` docked off the helm, red on a helm fault, an RCS bar under it, a job icon in a ring with `+n`. The mode and RCS chips are gone.
- The target inset's two lock lines hold the lock: name, status and a combat integrity bar, then range, closing speed and TTI or a GOTO's ETA. The reticle readout, GOTO readout and FLIP chip are gone.
- The keybind ribbon hides by itself: it shows at a scenario start, 3 s after Tab, for a spotlight, and until a new world's first Tab. Settings > Interface: Auto, Shown, Off. A Q E ROLL chip joins it.
- The keybind dock along the bottom of the flight HUD is centred on the screen, one gap between chips. On a narrow screen each wrapped line is centred too.
- HUD notices stack under the objective stack, three at most, oldest on top, each held 4 s. A completed objective posts a struck-through line.
- Pickup notices show the latest amount taken, item icon and name, and hold total. A new take replaces the same item's visible notice. At the cap, the oldest pickup goes first.
- Floating HUD labels (objective, beacon, waypoint and cargo chips, readouts, verb cues, edge arrows) keep clear of panels and each other; the target inset draws on top and pushes them inward.
- Objective, beacon and waypoint chips are tighter. A gold objective chip in view settles to its diamond after 4 s; a new label or 1 s off screen shows it again. Off screen it replaces a red arrow.
- Cargo canister tags are smaller, and three or more close on screen share one list tag: a row per item with the summed count, five rows at most, the last `+3` for the kinds left.
- The keybind dock is a tighter row: half the side padding and chip gap, and the mouse keycap no longer stands taller than the row. Keycaps and words keep their size.
- Tab panes share one layout: a head with the pane tabs, mode tags, balance, clock and Close, then sortable tables beside a detail panel that holds the verbs. The interface fills the screen.
- A verb that cannot work here is hidden, a short balance disables its verb and paints the number red, and a hidden cause shows one tag word. Refusal sentences and notice lines are gone.
- A hail shows a comms line, a `HAIL <NAME>` notice and a `HAIL` chip with its range; a derelict find wears `SIGNAL`. `encounters` lists them; the cheat `encounter start <id>` fires one.
- A HUD chip on a target near the screen edge stays whole in view; before, the edge cut its first characters.
- Hull Sections shows a section's facts with hovers, Keybind, Repair with Quantity and Total time and cost, Assembly for Rebuild and Disassembly for its refund. Full-width Repair and Remove.
- Selecting a lost section in Hull centers the view on its design position without changing zoom.
- Hull pane, open world: Remove takes a lost section out of your design, docked or not, no refund. Refused while an SOS, a lost mount or your last thruster, controller or port needs it.
- Hull Catalogue lists only parts you have researched. Place needs your blueprint and a Refit at a station.
- Hull Catalogue shows a 3D preview, Status and facts with hovers, an Assembly recipe with Total time and cost and a full-width Place, then a CRAFTING PLAN whose Craft queues the prerequisites.
- Section mass reads in tonnes, 1 t per 1x1x1 cell at density 1, and size in cells as `3 × 2 × 1`: Hull page, Catalogue and editor. The editor inspector read kg before.
- Hardware primary buttons such as Buy station and Hire are dark keys with a green legend and rim. Before, a glowing green face made the label hard to read.
- Repair shows the time and predicted integrity below the plate amount. With no free plates it reads 0 / 0 and Repair is disabled.
- A ghost button such as Cancel, Max or Close has a brighter frame in both themes, so it no longer reads as a disabled one.
- Jobs pane: Available, Assigned, Goal tables. Types: Delivery, Salvage, Escort, Distress, Bounty, Supply. Rows open their sector or station on the Map, refused Accept hovers why, Hand in is green.
- Jobs pane: an X hovers `Discard`, with its price when it has one. It asks first: Back takes the verb's place and a red X confirms where you clicked. Before, it asked `Drop job?`.
- A job hand-in plays its own payout sound, counts the pane head balance up with `+1,460` over the docked tags, and posts a silent `JOB-1 PAID 1,460 CR` HUD notice.
- Phosphor draws every box square: buttons, fields, panels, windows, HUD chips and toggles. Hardware draws one 2 px corner on every box, down from 5 to 11 px, and its toggle is no longer a pill.
- One spacing scale of 4, 8, 12, 16 and 20 px runs through menus, Tab panes, HUD and editor: buttons 8 px apart, groups 12 px, windows pad 20 px, HUD blocks sit 16 px from the screen edge.
- A menu window (Settings, Lessons, Load, Scenarios, Mods, New Game) hides the menu card and the corner cards, so no window lies half over them. Subtitles that only explained a screen are gone.
- Menus drop their hint, empty-list and reason lines. A world that cannot load wears a tag such as `MISSING` and the full reason goes to the log. Load is greyed until a world is saved.
- Load list rows drop the open objectives count: a row shows the world, play time and save age. `CHECKING` and `INVALID` sit under the world name.
- Controls: a refused key plays a deny buzz and turns its holder's chip red, and that group's tab when it is another. A failed UI theme is a greyed red choice. Reset Defaults greys until a row moves.
- Reset Defaults, mod Uninstall and Load's Delete arm a Cancel in place beside a red Confirm and no sentence; Reset's reads `Reset 3`. Hardware danger buttons are red at rest.
- New Game: the seed field takes digits only, and a seed with no start outlines it red and greys Next. Mods: an unreachable portal reads `OFFLINE`, and Install and Update grey.
- New Game roles show cargo as item tiles, distinguish starting research from fitted equipment, and list objectives in order with rewards. Redundant ship stats and preview lore are gone.
- HUD text draws in the same UI face as the menus and panes. Before, it drew in the engine default font.
- Small UI text keeps its stems sharp: a glyph whose stems fall across pixel edges is drawn half a pixel over. Before, the 12 px `m` of "km" and "Home" was a solid block.
- **(breaking)** UiTheme slider `meter: Fill` is `Fill(min_width: 4.0)`: any value above the start draws at least that wide. Before, a small credit transfer showed no hardware fill.
- Mod editor: top bar buttons stand 4 px apart, list and inspector rows 4 px apart, and modals pad 12 px with their answers 8 px apart and 12 px under the content.
- Mod editor: Play holds the centre of the top bar in every view with the stage tools right of it, choice rows fit one line, and text fields grow to show every line.
- Mod editor: Events blocks take the theme corner, square on phosphor and 2 px on hardware, and redraw on a theme change. Before, hats had a round top and values round ends.
- Mod editor: the right mouse drag orbits the viewport camera, as in the Hull pane. Middle drag no longer orbits and the right drag no longer looks about; Shift+middle drag still pans.
- **(breaking)** UiTheme drops `metrics.border_width`, the slider `height` and the badge `bracketed`, `padding_x` and `border_width`. Lint refuses a disabled button state that looks live.
- While Ctrl is held, a translucent white lock-on square at the screen centre shows where the radar picks. It closes in on the press and breathes while held.
- **(breaking)** The lock dwell ring keeps one 39 px size on any target and draws smooth edges. A root UiTheme now sets `progress_ring`: its `color` and `stroke` width.
- The HUD and Map GOTO line is the predicted flight to the leg's arrival, for a helmed docked pair or a beacon too, and the Map zooms out to its end. Before, it ended 30 s out, then a straight guide.
- Map chart GOTO: fly to a charted station or sector outside your window. A nav chip shows its code and range, the leg hands over to the station when it streams in, and saves keep it.
- Map: Local and Sectors views share one 3D scene, with a layer stepper in Sectors. A short detail heads a pick with its icon, name and code, then key values; Go to and Stop sit at its foot.
- The Map drops the discovery log, the SECTOR block's contents, prices and jobs, and Pay fine.
- Map Sectors draws stations in their relation tone and one job mark per sector with jobs you hold; the mark selects its sector. Wreck, `JOB-n` and `STN-1 (3)` marks go.
- Map Sectors: a sector pick reads its coordinates, class and Distance and lists the jobs you hold there. With nothing picked the panel is empty: the Objectives and Relation blocks go.
- Map Sectors fills a visited sector as Planets (two or more planets), Asteroids or Sparse. Before, it drew a texture per cluster type. The Local/Sectors key hint keeps one width.
- Map: a planet, and a sector of Planets on Sectors and the Load preview, is violet, apart from an Ally's blue. A planet cell on the New Game preview is violet too.
- Generated planets have names, as `Quelcorgar II`, on the target inset, HUD labels and Map: the cluster's seeded name and a numeral, the same after a Load. Before, they showed their id.
- The Map detail panel names a body as the target inset does: a generated asteroid by its kind, as `Ice asteroid`, and a planet by its name.
- The Map detail panel shows a picture of the picked ship, station, asteroid or planet under its head, seen as the target inset sees it. A sector, beacon or far station shows its icon.
- Map: a body a held job marks reads `JOB-n`; its detail keeps its name over a Job block: code, kind, state, objective, reward, hand-in. Sector job rows read the code; Show on map lights the row.
- A generated ship or station reads `Faction / Ship` or `Faction / Station`, as `Halurmar / Scavenger`, on Map, lock lines, `DOCKED`, Inventory and Ships, not `Halurmar derelict, former scavenger`.
- Map: a ship or station detail reads Status, Live or Wreck. A loaded pick, wreck or rock too, reads Closing or Opening speed, `+0.0` at rest. No Wreck badge or relation word; relation is a color.
- Map Sectors: a sector pick lists the stations you charted there above its jobs, `STN-n` and the known name. A row selects the station as its label does; only Go to flies.
- Map Sectors: a loaded station picked by its label or sector row reads Status and Closing or Opening as on Local. A station outside the loaded sectors reads Distance alone.
- Map Reframe (T) clears the pick and centres the ship or station you control at the opening zoom. Before, it centred the pick.
- **(breaking)** A save keeps the interface: a Load gives the same pane and each pane's picks, filters, sorts, views and drafts, but the Map opens fresh. A save without this record is refused.
- **(breaking)** The Station tab is replaced by Ships, Stations and Production, shown after Jobs. The channel context `viewer:station` is `viewer:ships`, `viewer:stations` or `viewer:production`.
- The Load preview's chart fills sectors like Map Sectors and marks stations and one unlabelled job mark per sector. Before, it labelled each wreck `WRK-n` and each job `JOB-n`.
- Ships pane: one table of every ship you own or hire, the one you fly once as PLAYER, with Station, Job and State selects. Docked, the station's ships for hire end the list. Info shows a ship's hull.
- Ships pane: Job picks Mine, Trade, Patrol, Idle or Fleet. Your fleet ship works at the nearest owned station; Idle docks there. A hire has only Fleet. Order picks Follow or Hold.
- Ships pane: a trader sets its station's Trade targets, empty when the station is bought. Add item opens a ten-row scrolling search of items with icons. A removed item is never traded.
- **(breaking)** Ships pane: Mine starts on Nearest; the Ore list picks Nearest or one ore in reach, each in its own colour. A picked ore is the only one cut, and none left idles it. Saves keep Ore.
- A new job or Move sends a station ship home to start its run and pay the fee there. Mine uses the station's nearest rock; Patrol circles the station. Neither needs a ship already on that job.
- Stations pane: the docked station, then yours, by name and tags. An owned one moves credits In or Out, buys a slot from its `+` row, lists slots, stock and ships, and Shows on map.
- Stations pane: the docked station you do not own shows Buy station and its price. The first press puts a green Confirm in its place and a red Cancel beside it.
- Production pane: every slot of your stations on one table: state with any missing input beside it, a time-left bar. An empty slot lists its recipes; a set one, its item's description and Stop.
- Production and Stations panes: a `+` row arms a slot buy with a check and X; the check or a second click buys if slot, price and balance still match. X, Esc, another button or leaving cancels it.
- Research pane: your tree, a line per need, panned by drag or scrollbar; a Queue overlay. Research or double-click queues a node and its needs; Cancel or double-click in the Queue; First, Up, Down.
- Research: a picked node's full-width Research, or red Cancel, sits under its packs, its work time on the first pack row, and progress. A Done node lists its packs and a full bar in the Done colour.
- Research: a bonus effect hovers a titled sheet: its name over the node's description.
- Research effects show the icon of the item or section they open and hover its card and recipe; other effects hover the node's description. A pack hovers its item card and recipe.
- Research: each node or level that completes posts one `RESEARCHED <NAME>` HUD notice.
- The target inset reads `ENEMY`, not `HOSTILE`, and `WRECK` for a neutralized or derelict hull, not `NEUTRALIZED`. Map enemies read `ENEMY-n`, not `HOST-n`.
- Factions pane, the 9th tab: each civilization you have met with relation, Clears, Adv and neighbours' relations with it. Pay fine is now its Ceasefire, paid anywhere with the price in hand.
- Inventory: Your ship, Target and Craft lists side by side; Target is a Market, Storage, own ship or owned station. Sell and Buy only with a partner you do not own, else Give and Take.
- Inventory rows read icon, name and count. A hover is one item card in every list: category, mass, description, Price and, in Craft, the recipe.
- Inventory: a narrow window shows one list at a time behind a Ship / Target / Craft switch. No pick shows the cargo.
- Every tooltip wears one opaque framed panel that stays on screen, the editor's hints too.
- The Lessons handbook adds Open World lessons for jobs, the role goal, Ships, hiring, the fleet, relations, SOS, crafting, stripping and docking.
- **(breaking)** UiTheme palettes add `nav`, the cyan of owned assets. Ammo draws in info blue; red marks only short, enemy and damaged. Detail panels are 360 px wide.
- **(breaking)** UiTheme alphas are CSS coverage: the game blends them as a web page does, so faint washes draw fainter. Amount fields read right-aligned with thousands commas.
- **(breaking)** UiTheme `checkbox` owns its size, frame, corner, mark shape and hover. New roles paint state chips, recipe cards, cards, rules, icon buttons, rings, bars and scrims.
- UiTheme glows and shadows draw at the width a web page draws the same `blur`; they drew twice as wide, a halo round lit buttons.
- New Game draws the seed chart on a worker thread, so the menu and its backdrop keep running through Randomize and Create. Next stays greyed until the typed seed's chart lands.
- A distress or supply caller is named `Vell civilian`, not `Vell civilian, adrift`, on the HUD, Map, Jobs pane and notices. Its state chip already shows the wreck.
- Rename a ship or station you own with the pen by its name in the Ships, Stations or Hull head: Enter renames, Esc keeps the old name. 1 to 24 characters, unique among yours.
- Ships detail head: the ship's name, a `Hired` tag on a hire and its state. Switch ends the Info row. Stations: Switch by Show on map.
- Map: the view tilts from straight below to straight overhead and turns all the way round at any tilt. Before, it stayed above the plane, short of overhead.
- Map: with nothing picked, the Local detail panel is empty, not `Click a contact to select it.`; the `Pan` key hint reads `Move`.
- Map Local detail reads Distance, not Bearing, and `WRECK` on a neutralized or derelict hull, a job target included. Key hints list Turn, Tilt and Reframe from your bindings.
- Terminal ship commands take `@player` for the hull you control and `@lock` for its travel-lock target, e.g. `give @player base/HullPlate 12`. Tab completes both; the answer names the real id.
- **(breaking)** New Terminal forms replace the old: `credits <target> add 500`, `ammo <ship> refill`, `give <target> <item> [count]`. `bind` takes `flight.main_drive`, not `main_drive`.
- Terminal: new reads `stations`, `station`, `inventory`, `credits`, `research`, `where` and `encounters`, for your hull by default; `ships` has column headers and marks your hull.
- Terminal: new cheats `take`, `rcs <target> refill` and `research unlock <node>`. Unlock finishes missing prerequisites and adds one level to the named repeatable. Cheats wear `[CHEAT]`.
- Terminal cheats `teleport <ship> near <target>` or `to <sector> <x> <y> <z>`, `dock <ship> <target> [port]` and `undock <ship>` place ships. A blocked place is refused; `where` prints a place.
- Terminal cheat `repair <target> [section]` restores a hull's surviving sections, or one, to full integrity. It rebuilds no lost section.
- Terminal actions `jobs`, `job accept|hand-in|drop|refresh|decline`, `market`, `buy` and `sell` do what Jobs and Inventory pane verbs do, hails too, in live unpaused play. No arming, no mark.
- Terminal on the main menu: `world new <seed> <role> [name]` starts a New Game as Create does; `world load <world>` opens a save as Load does; `worlds` lists saves and refusals.
- `contacts`, `lock`, `goto` and `stop` let the controlled hull fly to Local map contacts and brake from the terminal or process channel.
- `flight dock` and `flight undock` capture and release normal docking joints from the terminal without teleporting.
- `fleet <ship> hold` and `fleet <ship> follow` give an escort the same orders as the Ships pane.
- `workers` and `worker` list owned station workers and apply Ships pane job, assignment, move and release orders.
- `recipes`, `craft` and the research queue commands use the same production rules as Inventory and Research.
- Cheat commands `section damage` and `ship destroy` use normal integrity and destruction. They protect the controlled hull from severing and collapse.
- Cheat commands `section rebuild` and `section add` use normal Hull Rebuild and Refit costs and rules for the controlled hull.

### Audio & Visuals

- Stock asteroids are drawn faceted, with seeded kind paint. The plain kind and custom textures still use their images. Rock shape, collision, mass, ore and carving are unchanged.
- The six planet types with ground use faceted surfaces, with distinct craters, ice, dust, lava, seas, or haze. Collision and gravity are unchanged.
- Gas giants are a new planet type, `gas_giant`: belted cloud tops with storms. New worlds place them among their largest planets.
- Asteroid damage draws craters with fresh colour and a scorch rim where it carved, and throws chips in the rock's colour. Hits carve the rock exactly as before.
- Background music: 10 songs play by situation (menu, cruise, enemies near, combat, docked) with fades and gaps. Pause ducks it. A Load plays on the saved song from its place.
- Settings gain a Music slider, and `volume music` sets it. A v0.17 settings file loads its `music_volume` into the slider again.
- The RCS hiss is 6 dB quieter: about half as loud, and 10 dB under the guns.
- A section breaking off and a hull collapsing have new, darker sounds: a low concussion, a hull groan and dull debris in place of the hissing crunch.
- Explosions are 9 dB quieter, a hull collapse and the railgun 5 dB, the drive hum 6 dB. No world sound now drowns out a hull alarm, and the drive sits closer to the music.

### Fixes

- A hit on an asteroid throws its sparks at the contact point. Before, they burst at the rock's centre, however far off it the round landed. Ship hit sparks are unchanged.
- New Game: the role step keeps one size for every role, so Create stays in place. The role details scroll on their own bar. Before, a role's text resized the window and moved Create.
- A text field types only keys pressed while it has the caret. Before, keys pressed with the interface open typed into the next field you clicked.
- A Load resumes the moment you saved: a GOTO's detour corner, who last hit each hull, kill credit, Neutral grudges, the cheat mark, AI lance and bay cooldowns. Before, each reset on Load.
- A Load also resumes a turret's wait to its next shot, the point-defence release grace, a follower's formation pace, a running hull strip and a hauler's flight leg. Before, each reset on Load.
- A Load also keeps what each AI ship and turret aims at, a deployed mining beam, worker Dock and Mine orders, a pending berth, engine throttles, camera looks and random draws. Before, each reset.
- A save mid-script keeps each sequence and cinematic at its step, script helm orders, AI range retunes, orbit laps, locks, area occupants, held chips and a held helm. Before, each waited or reset.
- A save as a railgun slug rakes a hull keeps its rake, and a save keeps a scripted camera shot and its blend at its age. Before, the save waited for the slug and the shot reset on Load.
- **(breaking)** A save keeps the camera's blend back from autopilot, and a Load resumes it on the same tick. Before, a Load snapped the view to the mouse look.
- A save is the frame on screen: it is taken at the end of the frame, after the camera and every eased body moved. Before, it could hold the camera or a body a frame behind.
- Save & Quit saves the world where the pause stopped it, also while an earlier save still writes. Before, the world ran on while the leave save waited.
- Save & Quit shows its own save failure even while an earlier save writes. An earlier save can no longer make the game quit after Save & Quit fails.
- A Load holds the restored world until the loading screen is gone, and a key pressed under it does nothing. Before, the world could run under the loading screen.
- A Load keeps the name of the ship you fly. Before, after a Switch the ship took back the start ship's name on Load.
- A Load puts a hull you left parked at a station back on its saved dock, with the same ports and joint. Before, it docked again and stood up to 2 cm off its saved place.
- A Load also keeps a rock mid-carve, hum levels, the chase camera's exact place and burn lean and a shed plate's drift, and plays no lock, hull or objective cue the save had already sounded.
- A Load also keeps the predicted path, objective notices, HUD pulses and each world sound's repeat gap, which now counts play time and holds in the pause menu.
- A Load also keeps HUD grows and spheres mid-ease, objective chip timers, map contact codes, reserve flashes, the camera-kick gap, each body's shown pose and world sounds mid-clip.
- **(breaking)** A Load also keeps the HUD notice lines in their order at their age, the radar sight and a half-charged lock dwell on its target. Before, each was lost.
- A Load keeps physics contacts: a hull resting on or scraping a rock or hull moves on exactly as it would have. Before, the contact restarted cold and the bodies drifted apart.
- A Load made while docked shows the docked key dock on its first frame, with the comms cards and skip prompt in place. Before, that frame showed the undocked keys and the cards 2 px low.
- A GOTO at a moving ship now arrives beside it at its speed. Before, a ship orbiting a planet was trailed 550 to 800 m back and never reached, so the GOTO never ended.
- A neutralized player ship that is repaired is back in the fight: enemies target it again. Before, it stayed neutralized and was never targeted again. AI ships stay neutralized.
- A section destroyed in the same frame its ship's section graph was built no longer stops the game with an "Entity despawned" command error.
- A job you drop, and a job whose board slot renews, now takes its hauler, raiders, caller or wreck out of a sector you have left too. Before, they came back with no job when you returned.
- A Salvage job counts only what you take off its wreck while docked and still carry. Before, items already in cargo or bought elsewhere counted toward it.
- A tapped burn key no longer leaves the drive hum on for about a second: the hum ends with the plume. The RCS hiss stops within 0.12 s of the last push.
- World sounds no longer crackle or jump in level when the camera turns or moves fast, as in a hard turn or a burn. Before, the drive hum and RCS hiss stepped by several dB a frame.
- The menu duel no longer ends half a second after the first hit: the interceptor breaks the raider in view on its first pass, and the siege torpedo still fires at a winner that has lost its guns.
- The menu asteroid weave no longer stops at its second mark: the tug flies marks above and below the rock band and dives through it on every leg.
- Jobs, Inventory, Scenarios and Load lists: a hovered row on the list's top or bottom edge shows its whole outline. Before, the list's edge cut that line.
- The Map panel names a GOTO on a body it does not plot, such as a scenario beacon, and its range. Before, it read `GOTO target lost` while the ship flew there.
- The RCS magazine now refills while you hold Shift with your hand resting on the mouse. Before, each one-count tick of a resting mouse pushed the ship and restarted the 2 s refill delay.
- Generated ships stay inside the 2,000-section limit. Before, a few large armored and industrial hulls at high advancement carried more.
- Escort raiders stay inside their band's section budget. Before, a few raiders from advancement 0.5 carried up to 110 sections against a budget of 108.
- A ship on a dock order no longer holds and gives up when a rock only passes near its approach. Only a body whose own shape will cross the approach holds it.
- A ship holding at a station for a blocked approach no longer makes other ships wait: one with a clear port flies in first. Before, each hold could stall them for 5 minutes.
- Three or more hulls docked at one station no longer shake apart. Before, about a second after the third dock the ports broke and the station and nearby ships were thrown up to 57 km.
- A ship on a dock order keeps its port on at the approach entry. Before, a hull with its port far from its centre turned it away there to burn, flew out and back, and could fail every try.
- Ships far from the start now make slow moves. Before, past about 650 km a move under 2.5 m/s (10 m/s at 4,000 km) was lost to rounding, so a DOCK hung short of the port and never captured.
- A body at rest far from the start is drawn exactly where physics holds it. Before, at 3,600 km its drawn place shook up to 0.3 m a frame and the chase view shook with it.
- Gravity pulls a hull at its centre of mass, and a station holds its centre of mass on its post. Before, a rammed station that turned was pushed off its orbit and burned RCS to return.
- Mod editor: an Inspector hint stays on screen at 125% and 150% UI scale. Before, it hung past the right edge of the window.
- Mod editor: Play adds no placeholder ship when the scenario script spawns a player-flown ship. Before, the flown scenario had two player ships.
- A sector fault or a saved asset file that does not load now refuses Load, or ends an active saved world with a menu report of the world, sector and cause. No snapshot is taken after it.

### Internals & Tooling

- A `--channel` session refuses every cheat, `cheats enable` and typed prompt lines included, unless launched with `--cheats`. A `command` line may start with `;`. Agent Bench opts in.
- A `--channel` session's commands answer only about hulls you own: any other id reads as unknown, Tab offers owned ids only, and `variables`, `encounters` and `encounter start` are refused.
- **(breaking)** `--channel` snapshot lines are schema 2: a `player` view of what the HUD and Map show. The raw world snapshot moved to `diagnostics`, only under `--channel-diagnostics`.
- **(breaking)** Raw probe snapshots use schema 3: a player-locked turret is not `on_target` without a fresh, lifetime-valid intercept.
- A `--channel` player view shows the open CRT's scrollback and Tab pane: Jobs, Inventory, Hull, Ships, Stations, Production, Research, Factions and Map list rows, verbs, gates and quotes by name.
- A `--channel` command ack names the new class `action` for a pane-verb command. The `action` input lane stays refused.

## [0.18.0] - 2026-11-15

### Gameplay & Flight

- Stations that offer Refine turn 2 iron ore, 1 carbon ore and a 30 cr fee into an alloy plate from the Inventory pane. The waystation refines; generated stations do from advancement 0.25.
- New Supply job: dock with a stranded caller with the goods it asks for in your hold. Medkits make it a rescue, rations a resupply, ammo a rearm, plates a repair. A short hold says what is missing.
- Half the civilizations of a generated world are lawful: their station markets buy and sell no Contraband, and the trade form says so. They still dock you. Scavengers deal unmarked cores.
- Escort raiders grow with the poster's advancement: one small raider near the start, up to three full scavengers far out, +150 cr each. The hauler carries a spare drive pair by its flight computer.
- Gamepad: L3 + Y docks and L3 + A takes the helm, two caps on the key row. New hulls put torpedoes on LB, the railgun on View and mining on RT; hot weapons turn off pad free look and HUD toggle.

### Combat & Weapons

- Turrets now lead a target's acceleration as well as its course, so their rounds land on a ship that is burning or turning, not only on one flying straight.

### Ships & Sections

- Five second-tier sections swap in at a shipyard: wide intake, long mining beam, armoured controller, wide-gate docking port and heavy lance. Each recipe spends one new `AlloyPlate` part.
- `dart_torpedo_section` loads the Dart, a third torpedo type: the Lance's straight run at a 450 m/s cruise. It opens at advancement 0.25 and its recipe spends one `AlloyPlate`.

### Scenarios & Objectives

- Station Control now speaks in the open world: it sends you back to hand in your first finished job, pays a 50 cr bonus on your first delivery and tells you when a contract is lost.

### Modding & Mod Portal

- `Item` gains optional `refine: Some((inputs, fee_cr))` and station `services` take `Refine`; lint refuses a recipe cheaper than its output's bid. `OnCreditsChanged` gains cause `Refine`.
- **(breaking)** `Medkit` is now a base role item (`Repair`, 2 kg, 60/45 cr) that a Supply job asks for as a rescue. A mod item with the id `Medkit` replaces it and must keep category `Repair`.
- Item `category` takes `Contraband`: a lawful generated station's market does not buy or sell it. Base adds `UnmarkedCores` (10 kg, 300/240 cr) and a `Scavenger` `Contraband` price rule.
- `DockingSectionConfig` gains optional `clamp_sound` and `release_sound`, played once at the port that captured or let go; the base port authors `dock_clamp.wav` and `dock_release.wav`.
- `RailgunSectionConfig` gains optional `impact_sound`, played where the slug meets its first body in place of the impact table's Pierce row; the base lance authors `railgun_impact.wav`.
- Scenario expressions read the firing event's payload as `event.<field>` (`event.price_cr > 100`), in a handler's filters and its own `VariableSet` and `TimerStart`; lint refuses an unknown field.
- New scenario events `OnJobDone`, `OnJobHandedIn` and `OnJobDropped` (`cause`: `Lost` or `Abandoned`) follow a held job. All job events carry `id`, `kind`, `station`, `reward_cr` and `post_key`.
- **(breaking)** A scenario with no generated `world` that names a job event (`OnJobAccepted` included) is now a lint error and does not load: no station there posts a job board.
- New scenario event `OnStanceChanged` fires once per step of a civilization's stance toward the player, with `civilization`, `from` and `to`. Lint refuses it on a scenario with no generated `world`.
- Lint now decodes and measures every sound file a bundle declares in `resources`: one the game cannot decode, or a silent one, is an error.
- Scenario expressions gain `entity("id").credits`, `entity("id").items("Item")` and `scenario.sector` (generated worlds only); the editor Query block picks every query from lists.
- The `GrantCredits` action grants or charges a ship's credits (`OnCreditsChanged` cause `Scenario`); an action that cannot run changes nothing and raises the new `OnActionRefused` event.
- The `GiveItems` and `TakeItems` actions put items into a ship's hold or take them out, all or nothing; a full hold or a short stack raises `OnActionRefused` and changes nothing.
- The `PostJob` action posts a procurement on a generated station's board under a `key`; the job events carry it as `post_key`. The job has no time limit and a world save keeps it.
- The `SetStance` action puts the civilization of a body bound from the event (`$id`, `$other_id`) on `Ally`, `Neutral` or `Enemy`; `OnStanceChanged` fires. Generated worlds only.
- New scenario event `OnSectorEntered` fires when the player crosses into another sector, with `sector`, `x`, `y`, `z` and `from`. Lint refuses it on a scenario with no generated `world`.
- **(breaking)** A player `input_mapping` source the flight or camera rig holds is now a lint error, not a warning. A thruster on Space or RB and a torpedo bay on LB are shared defaults and pass.
- The editor now binds a new torpedo bay to LB and a railgun to View on a gamepad, in place of LT (raise weapons) and R3 (interface), and a ship's first mining beam to RT as well as `V`.
- **(breaking)** `PlaySound` drops `route` and `volume`. It takes a sound `category` and `at`: `Ui`, or `Body("<id>")` with `$id` or `$other_id`. Lint refuses a category that cannot play there.

### Interface & HUD

- Crossing into another sector of a generated world now posts `SECTOR (x, y, z)` on the HUD notice, with `- FIRST VISIT` for a sector your chart had not recorded. A New Game or a Load posts nothing.
- A canister take prints a pickup tick above the key row, one `+<COUNT> <ITEM>` line per stack for 1.5 s (three at most), and the intake blinks warm. Another hull's take shows nothing.
- The flight key row now shows only the chips that apply: INTERFACE, DRIVE, STOP, RCS and RADAR always; GOTO, ORBIT, CANCEL, DOCK, HELM, MINE, AIM, FIRE, TORPEDO and RAILGUN as they apply.

### Audio & Visuals

- Every docking port of a station now wears a beacon: a cold light breathing on a 3 s pulse, amber while a ship holds the port, dark on a dead station. Flash lights Off (the Low preset) lights none.
- A docking clamp now latches audibly, blinks a cold light on the collar and posts `DOCKED <NAME>` on the HUD; letting go plays the release and posts `UNDOCKED`. A Load or damage stays quiet.
- A railgun slug landing now flashes steel blue at the entry face, throws a dense spall burst and plays its own impact sound, once per shot however many cells the corridor crosses.
- The kill stinger and jolt now confirm any hull the player's own fire defeated - PDC rounds, a railgun slug, a torpedo blast or a ram - not only a torpedo kill.
- Your own ship's sounds now play in the world like every other ship's: they pan with the camera and fade from your ship, so a hit on your plate is heard where it landed.
- Sounds are evened out: every clip is measured to one loudness, and each kind of sound - guns, doors, alarms, menu clicks - has one level, reach and repeat rate. The interface sits under the world.
- The torpedo bay door no longer blasts over the guns: it is a quiet machinery sound, and one ship's doors share one voice however many bays open at once.
- The volume sliders now fade evenly in decibels over their whole travel, so a slider no longer does most of its work in the last few notches.
- The World volume slider is now Effects and the unused Music slider is gone; saved levels carry over. The console takes `volume effects`.

### Fixes

- Turrets no longer hold fire on a small target at long range, such as one turret of a raider 2 km out: a barrel settled on its aim now fires, however small the mark looks.
- The RCS chip now draws dark while the RCS magazine is empty, as the MATCH chord already did.
- The mod editor's Problems tab now checks a scenario on the world its file states. A generated-world scenario no longer lists `SpawnStartRole` as an error or `OnResume` as a warning.
- The railgun wake, PDC muzzle flash, torpedo launch puff and mining sparks now follow the weapon on every heading, and a railgun slug is drawn from the muzzle, not a step ahead of it.
- A job, objective or beacon chip pinned to the bottom edge now stands above the key row and the notice box, not over the RCS, RADAR and AIM keys.

## [0.17.0] - 2026-11-09

### Gameplay & Flight

- The base PDC round now prices 10 cr ask / 7 cr bid per 100 rounds. A Buy rounds its lot share up, a Sell rounds down, and a Sell that would earn 0 cr is refused.
- A newly generated station that stocks PDC rounds now opens with at least 2,000 of them; its other stock is unchanged.
- Cargo canisters now hold up to 1,000 kg. A wreck packs its drop into mixed canisters, and an intake takes the whole items that fit your hold, leaving the rest in the canister.
- A neutralized ship now drops its patrol, escort slot or order and brakes to a stop on its own RCS. With no flight computer or RCS, an empty magazine, a dock or a strong well, it drifts on.
- GOTO now flies around rocks and planetoids on its leg, 200 m off your hull by default, for the player, AI patrols and scripted orders alike; the predicted path and map route show the bend.
- Q and E now roll your ship about its nose through the controller section, view and hull together, with no RCS cost. No gamepad binding; mods cannot bind Q or E to sections.
- Shift + X is now MATCH, not STOP: it matches your travel lock's velocity on RCS alone, keeps the hull's attitude, never docks, and says why when it has no target, RCS or magazine.
- The autopilot now waits for a refilling RCS magazine to reach half before it uses RCS again, so a hold against a steady pull no longer swaps between drive and RCS each tick.
- Generated traders now fly to a station within 20 km, dock, trade real cargo and credits, post their jobs, undock after 60 s and fly 1 km clear. A station takes one visitor at a time.
- A visitor also docks at a station that orbits a planet or spins, and waits up to 5 minutes for a clear approach before it gives up.
- Each living station now has two generated ships of its own civilization 2 to 4 km from it, so most new worlds have a trader in visit range of the start station.
- A visitor posts up to 3 extra jobs beside a station's 3 slots. An open one goes at the next slot expiry or after 20 minutes; an accepted one stays until you finish or lose it.
- **(breaking)** World saves now carry station visits and visitor jobs, so a docked visitor stays docked and never trades twice. Older world saves are refused.

### Scenarios & Objectives

- A fresh New Game world now posts a Take a job objective with the interface key under it. The chip stays up until your first accepted job, also across a Load.
- New `OnJobAccepted` scenario event fires when the Jobs pane accepts a board offer, with the job's id as `id`.
- New `ObjectiveChipHold` action keeps one objective's HUD chip up until it leaves. It is not saved: run it from `OnResume` too. An id no Objective posts fails lint.
- New `SetTradeProfile` action gives a generated AI trader a trade profile or clears it. An unknown profile or a non-AI target fails lint.
- **(breaking)** An `ObjectiveComplete` id that no `Objective` in the same scenario posts now fails lint and load. It was a warning.

### Modding & Mod Portal

- Editor Mod Settings edits the manifest and dependencies. A remove that content still needs and a cycle are refused; picking from an undeclared mod adds the dependency in the same undo step.
- Editor New Asset (+, right click, Add) offers only kinds it can make: a blank with a new id. A section asks its kind in a modal. Save, Play and Package wait until the blank is filled.
- Editor New Asset > Section builds a section in the mod: sockets on the gizmo, .glb import, live Problems. Ships can carry it, and Play flies it.
- Editor Assets opens styles, start roles, items, price tables, trade profiles, UI themes and campaigns as undoable forms. Ids are picked, numbers keep to lint ranges, and Problems shows merge rules.
- Editor UI theme palettes show the same swatch rows for every theme, with a picker: a square, a hue strip and a hex field. The pick shows live, is one undo step, and Esc takes it back.
- Editor File > Package opens a window: version bump, lint check, files, name. It writes `<id>-<version>.zip` and shows its path and size. Hub Import refuses unsafe paths. Desktop only.
- **(breaking)** A `UiTheme` palette is now one fixed set of job-named colours, such as `text`, `surface` and `accent`, in every theme. A root theme sets all; an unknown name fails to parse.
- **(breaking)** `Item` content now requires `price_lot`, the item count one `ask_cr`/`bid_cr` prices: 100 for a PDC round, 1 for other base items. An item without it fails lint, then load.
- New `TradeProfile` content gives generated ship roles weighted buy/sell lists, with quantity and per-unit price limit, and Procure jobs for their station visits.
- **(breaking)** A section with `health` 0 or less now fails lint, and so does a mining section or cargo intake sound or mesh ref that names no file.
- New optional sounds: torpedo bay `ignition_sound`, `dud_sound`, `intercept_sound` and `reload_sound`; ship presentation `torpedo_closing_sound` and `kill_confirm_sound`.

### Interface & HUD

- Sandbox opens a Mod Hub: a recent-first list of mods with New, Import, Duplicate and Delete.
- The editor works on a whole mod: Assets shows its items and folder files as tiles with a kind filter and +, scenario switches keep edits, one Ctrl+Z history covers it, and Play tests a scenario.
- Editor assets open alone: a scenario on Scene and Events, any ship in the Ship editor (Esc goes back), a section on Section, others on Form. Drag a ship design in to place it.
- The editor has one top bar, a Hierarchy tree, an Inspector with folding groups, and a strip: Assets, Problems, Ship, and a Log. Log and Problems rows copy out with Ctrl+C.
- The editor now has undo and redo: Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y, and Edit rows that name the step. An UNSAVED mark shows, and leaving or closing with unsaved work asks first.
- The editor viewport has its own camera: RMB looks about, MMB or Alt+LMB orbits, Alt+RMB or the wheel dollies, Shift+MMB pans. WASD no longer flies it.
- Editor tools: Q select, W move, E turn, R scale. X swaps world and local axes; Snap or Ctrl snaps. The Ship view hides them: Q picks a part, R and Shift+R roll it.
- The editor selects many nodes: Ctrl or Shift click, a box drag, Ctrl+A. A group moves, turns and deletes as one undo step. Ctrl+D, Ctrl+C and Ctrl+V copy nodes.
- The editor Add menu groups what the document takes in submenus, with a search: ships and designs, objects, lights, markers, parts, section parts, new assets. Shift+A opens it on the stage.
- Editor right-click menus: the stage offers Add, Paste, Frame and Delete; the canvas Paste, Clean Up, Duplicate and Delete; an Assets file Rename and Delete; empty Assets New Asset and Import File.
- Editor Events is a block canvas beside a palette grouped by role, with a rail that filters to one group. Drag blocks into the slots that fit and fill values on the block. Each drop is one undo step.
- An unfinished condition in the editor now shows as a Problem that blocks Save, Play and Package instead of vanishing on save.
- The lock readout now moves to the free side of the reticle to stay on screen and clear of the target inset, and the inset caption sits on a darker slab clear of its corner brackets.
- The lock readout now shows TTI, the seconds until your soonest lit torpedo reaches the locked hull. The line hides while no torpedo of yours is closing on the lock.
- At an interface scale other than 100%, the lock bracket, the target and objective markers and the flight chips now sit where they belong. They drew away, or off the screen, before.
- The speed, autopilot and RCS chips beside your ship no longer overlap in a burn. In a small or scaled window they stay on screen and move clear of the target inset.
- Holding the RCS key lights the RCS chip and turns the dock row's STOP chip into MATCH. The chip goes dark when MATCH would refuse. With Shift up it reads STOP, also over a flying match.
- A DOCK press that does nothing now says why in the HUD notice: no lock, no free port, too far, not facing or too fast. Targets that refuse you and asteroid or planet locks stay silent.
- Ammo gauges now show only with weapons raised or a combat lock held. A low or reloading magazine no longer brings them up in normal flight; it still pulses while they show.
- Unavailable dock chips and small instruction lines are easier to read.
- Key hints now follow the device you pressed last: the flight dock row, the TAB card and its footer, objectives and the outcome screen show pad buttons after a pad press and keys after a key press.
- The TAB card now has a Close button and a Next hint with the live keys. Esc backs out one level first: a held part, a Jobs confirm, hull Info, a trade draft or an armed buy.
- Ship pane Rebind now takes Left Mouse. The click that arms it is not captured, and the click that binds reaches no button, tab or blip under it.
- The Hull plate description now says Ship pane repairs spend it and a destroyed section needs a station rebuild.
- The Jobs pane lists now scroll, long titles end in an ellipsis, rows wrap at narrow widths instead of clipping their buttons, and an empty list or an undocked board says what to do next.
- The chart's OBJECTIVES heading now reads `LAYER 2`, not `Y2`, and a selected job's panel drops its repeated JOB and Cell lines.
- The main menu groups its buttons, lights one action (Continue, else New Game) and scrolls in a small window. New Game shows its step, fits a small window and says why Create is disabled.
- Esc or pad B now backs out of the open main-menu screen one level and closes the pause menu's Settings; Esc then resumes. Back buttons show Esc, or B after a pad press.
- Buy station, Reset Defaults and mod Uninstall now ask twice: the first press puts Cancel where the button was, beside a red Confirm and a sentence that says what it does. Esc also cancels.
- Menus and modals now dim and block the screen behind them, tooltips flip to stay inside the window, and the TAB panes pick their narrow layout from the interface scale as well as the window.
- Panels, cards and chips in the Phosphor theme now share one sharp 2 px corner, and pill bars are rectangles. Reticles, map blips and status dots stay round.

### Audio & Visuals

- A torpedo launch now throws a cold light from the bay, and the drive lights with its own ignition sound and a short flare.
- A lit torpedo now leaves a faint cold trail: 1.5 s of path on High, 0.75 s on Medium, none on Low. A Custom mix follows Particles: 0.75 s on, none off.
- A torpedo that dies unfired now says how: a grey puff and dull clank on contact, a small pop and crack when shot down. Neither plays the warhead sound. Low keeps the sounds.
- A warhead blast now opens with a faint shell that expands to its blast radius.
- The cockpit now ticks from 8 s out, faster as it closes, while your soonest torpedo runs in on your combat lock.
- A hull your torpedo blast defeats now confirms with a cockpit stinger and, with camera shake on, a camera jolt at any range.
- Each batch a reload lands in a torpedo bay now plays a rack clunk. A railgun with a magazine above one round now plays its reload sound per batch, not once when full.
- Buttons in the panes, catalogue and editor now tick on hover, light under the pointer and click on a press. Most refused presses buzz, in the menus too. Disabled buttons stay silent.

### Fixes

- Editor saves no longer collide on a ship id: saved ships now carry the mod's namespace. An older `editor_` save opens and converts on its next save.
- Pressing F1 just after the editor's Play no longer crashes the game.
- The editor's axis rose now holds its corner while the camera moves. It drew from the last frame's camera pose and flickered.
- When a slot on your starting station's board renews, the board keeps one job your hull can do, so an unarmed start no longer runs out. A board of only hidden jobs now says so.
- A GOTO or ORBIT cue now moves aside while a HUD notice would cover it, and returns when the notice ends.
- **(breaking)** An escort for hire keeps its place and motion beside its station, in flat space or a well, after a Load or a sector stream, instead of moving to the other side after a hire.
- **(breaking)** A ship that streams back in or loads with a world keeps its RCS magazine instead of a free full one; an idle one refills for the time away. Older world saves are refused.
- A torpedo warhead's `detonation_sound` now plays at the blast. A real detonation never played it.
- Destroyed thrusters, on ships and shot-down torpedoes, no longer leave a glowing exhaust cone on their wreck.

### Internals & Tooling

- **(breaking)** `bench play`, `probe scenario` and `--scenario-file` take a loose `.nova` scenario file. The bench fixtures are `.nova`, with ids `bench/<name>`.
- The game now runs on Bevy 0.20, avian3d 0.8 and bevy_hanabi 0.20. Its built-in shaders moved from WGSL to WESL (`assets/shaders/*.wesl`).
- `probe scenario` now opens its frame-time window once the scenario is built instead of refusing every capture at the loader's clock hold.
- New `NOVA_CAPTURE_SIZE` and `NOVA_CAPTURE_UI_SCALE` set a scripted run's window size and interface scale, and harness clicks now land at any interface scale. New `screenshot_key_hints` example.

## [0.16.0] - 2026-10-28

### Gameplay & Flight

- STOP now stays engaged when you press X with the main drive already held; a fresh drive press still returns control to you.
- Docking with a neutralized ship or station now gives you the helm at once,
  as a derelict does, instead of waiting for HELM; a neutralized station also
  admits the dock on any side.
- Open-world sectors you leave now freeze as you left them and come back that
  way: mined rocks, owed ore, damaged and looted ships, canisters and wrecks.
  A docked partner is no longer lost.
- On desktop, New Game names its world and saves it on each sector crossing
  and on leaving. Load resumes it as saved: shots in flight, docks, autopilot,
  locks and RCS reserve. Death keeps the last save.
- A save whose lock, order or dock target cannot be kept fails and keeps the
  last good save; a Load that cannot restore one is refused and shows why.
- World saves mark release version v0.16.0 and refuse incompatible saves.
- Dying in New Game shows DEFEAT with Main Menu. On desktop it also offers
  Load last save, which reopens the world from its last save.
- New Game asks for a name and seed, then a start role beside its hull card:
  length, sections, weapons, drives and kit. The default name counts past saved
  worlds. Create spawns the role's hull and kit.
- New Game starts you docked at your starting station, the nearest station
  of an Ally civilization; a seed with none in reach is refused. The save
  keeps the station.
- Open-world ships now grow slowly with distance: the first four civilization
  rings field small hulls only, medium hulls appear near 2,000 km out and the
  largest past 3,000 km.
- A contact under 10 m/s of closing speed, up from 5 m/s, costs nothing, so a
  glancing scrape or a drift out of STOP no longer damages what it touches.
- A mouse moving as the pause menu or a pane opens no longer keeps turning
  the camera behind it while it moves.
- Two docked hulls no longer collide, so skin plates and greebles past a
  port face no longer wear both hulls down while they sit docked, and
  undocking no longer shoves them apart.
- **(breaking)** Stations post three seeded jobs: bring, recover, escort,
  neutral-only distress, neutralize. Drop held jobs free; pay 100 cr to replace
  an unheld offer.
- An escort's hauler waits 1 km off its station until you are within 1 km,
  then runs at 100 m/s to its mark; its raiders spring from 2.5 km off the
  leg, hunt it and turn on whoever shoots them.
- **(breaking)** Generated stations and ships now price each item by their
  stock, cluster type and civilization; the Inventory pane shows the factors.
  `PriceTable` content sets them.
- A saved world now keeps a play-time clock that runs only while you fly
  unpaused, and each sector you leave records when it froze. Restock reads
  it on a thaw.
- **(breaking)** Unheld escort offers last 60 min of play; other offers
  20 min. Held jobs never expire. `PriceTable` adds `escort_offer_seconds`.
- Generated traders restock toward spawn stock by play time their sector
  stood unloaded.
- **(breaking)** Every start role's milestone opens with one owned station,
  then ore deliveries, recoveries, a station network, a kill list, patrols or
  an outlaw's name.
- **(breaking)** Each civilization holds a stance to you, Ally, Neutral or
  Enemy, seeded and moved by your kills and hand-ins; a flip drags allies
  down and warms rivals, one hop.
- An Enemy civilization's stations refuse your dock and its ships fight you.
  Firing on a Neutral or Ally hull past its patience turns its civilization
  Enemy for 15 min of play.
- Generated crews hold fire for 8 s after streaming in, including a
  civilization you turned Enemy.
- Only an Ally civilization's station sells itself or hires out escorts.
  Settle with an Enemy neighbour at an admitting station for a fine by its
  advancement; an Enemy you made thaws after 2 h of play.
- A GOTO's target takes your empty travel lock the moment it comes into
  sight, with no dwell, so a Map GOTO set out of range is locked for DOCK as
  you arrive.

### Combat & Weapons

- A living station aims its turrets: Enemy and Player stations fire on hostile
  sides, a Neutral one only fires back. Guns hold on a docked ship and point
  defense never fires through it.
- A Neutral ship answers a ship only after it deals 30 hit points in quick
  succession, fire and rams alike: one PDC burst provokes it, a stray round or
  scrape does not.
- A station's PDC turrets reload from a private 10,000-round reserve, never its
  market hold; a living station refills it over 30 minutes of play, a dead one
  never.

### Ships & Sections

- **(breaking)** New base hulls: `mining_tug`, `salvage_hauler`,
  `light_freighter`, `freighter_derelict`, `interceptor`, `raider`,
  `patrol_picket`, `training_picket`, `line_warship` and `debris_plate`.
- The six start hulls are built from advancement-0 parts, so the starting
  station rebuilds any section they lose.
- `salvage_hauler` and `light_freighter` now have five stern drives each,
  down from eight and nine, with a simpler aft silhouette.
- Every open-world ship carries a cargo intake to jettison and take cargo:
  the six start hulls and every generated ship, whose intake sits on top or
  below, clear of its docking ports.
- Generated ships are longer and thinner, cap at 2,000 sections and fly
  capital drives that push 75, up from 25.
- A cargo intake's door now stays shut for a canister the hold has no room
  for. A canister that fits still opens it.
- A mining beam now cuts the nearest asteroid ahead of its emitter without a
  travel lock; a nearer barren rock blocks ore behind it.
- A destroyed ship drops its hold as cargo canisters, and a destroyed section
  drops its `strip_yield` share of each recipe part, rounded down. Both freeze
  and save.
- Station parts: `truss_hull_section` and `solar_panel_section` hulls and a
  `station` style with six `station_*` greebles.
- The hull skin is rebuilt: flat plates at half or a whole cell with chamfered
  rims, folds and skirts at hull corners, and stairs clad as one ramp. A plate
  under a greeble flattens to fit it.
- A link point can set `skin: Bare`: it still mates, but left open it gets no
  skin plate or greeble. Truss and solar panel ends are `Bare`, so spokes and
  wing tips stop clean.
- Docked at a station with `Refit`, the Ship pane swaps a section for a part
  of the same kind and size, paid by recipe, keeping its code and key, and
  fires `OnSwapped`.
- At a `Refit` station the Ship pane's Catalogue opens the parts gallery,
  priced. Click a part's ghost on a free socket to add it; the view eases onto
  it. It takes its kind's key and fires `OnAdded`.
- A `Refit` station parks a hull for sale at each port but one, its card
  turning the hull. A buy at full price hands you its helm (`OnShipBought`);
  your old ship stays parked, yours to Board free.
- **(breaking)** A hull parked or started at a station port stands one cell
  off it, the skin clads the cells round every port, and a dock holds 0.6 m
  past capture distance.
- Info on a Station pane card shows that hull or escort in the Ship view,
  read-only: turn, zoom and select a section; Close goes back to the Station.
- A generated `Refit` station hires out one to three armed escorts that coast
  beside it (`OnEscortHired`). A hire follows on its own drive across sectors,
  holds for a dock and saves; a dead one leaves.
- Buy a living generated station on the Station pane for twice its worth at
  ask (`OnStationBought`). It leaves its civilization for your side, admits you
  on any side and sells its hold at bid.
- Inventory Strip loots a wreck, late cargo too, then strips it, port last
  (`OnStripped`). No room, your station or your ship parked there disables it.
  Take all loots what fits; both loot storage.
- **(breaking)** Torpedo bays are rare and railgun lances need mid
  advancement. Ships hold only ammo their weapons reload; stations stock a
  recipe of every part they build and the ammo to reload them.
- **(breaking)** A station design lists the sections it `builds`; swap, add
  and rebuild refuse others. The Catalogue dims those and short parts, with
  the reason on hover.
- Catalogue tiles put the price right of the name, and an All/Available
  switch lists only placeable parts. A card's recipe rows read `1/2` with the
  bought total; hover shows the split.

### Scenarios & Objectives

- Your starting station's board lists only the jobs your hull can do: a
  hold for the stack, a docking section, or a weapon. Other boards list all
  and grey Accept with the reason.
- **(breaking)** `role: OpenWorld` is gone. A scenario declares `world:
  Generated((seed: None))` for the New Game seed or a fixed seed the picker
  lists; no line is a void. It spawns one player ship.
- A fixed-seed chapter from Scenarios saves no world: Retry reloads it, no
  Load last save. New Game refuses a start that takes no session; a backdrop
  or lesson may not take `seed: None`.
- A generated world's `bounds` spawns the scenario area `bounds` at load.
  Leaving it raises `OnExit` for the authored outcome; the world streams on
  past the edge. Lint warns when no `OnExit` reads it.
- **(breaking)** `SpawnStartRole` takes only `id`; the ship spawns beside the
  starting station and docks there. `position` and `rotation` fail at lint.
- Hold events `OnMined`, `OnPickedUp`, `OnJettisoned`, `OnTraded`,
  `OnCreditsChanged` and `OnRepaired` fire once per occurrence; the example
  mod's `example_prospect` berth runs all six.
- A stance fine fires `OnCreditsChanged` with cause `Settle`.
- `ObjectiveMarkerAttach`/`Detach` take `$id` or `$other_id` from the event,
  so a handler marks a generated rock or derelict; the mark outlives a
  retire and thaw. A written generated id fails lint.
- **(breaking)** A world save carries its scenario: objectives, variables,
  story, readouts, timers, fired once handlers and marks. Load fires
  `OnResume`, not `OnStart`; `seed: None` needs it.
- The menu duel ends fast: the rival comes apart once a fifth of its hull is
  gone and its guns hit for less, the victor's PDCs hit for more, and the
  siege torpedo kills the victor in one hit.
- `OnDocked` and `OnUndocked` carry the docked-with hull's `type_name`; a
  station reads `living_station` or `derelict_station`, so a filter can ask
  for a living station.

### Modding & Mod Portal

- Generated worlds place stations: each civilization builds a ring, spire or
  yard sized, armed and stocked by its advancement, solar panels from mid
  level. An extinct one leaves a dead lootable station.
- **(breaking)** A ship or station design must name a style the catalog
  holds. An unknown style fails at lint and stops the game at spawn instead of
  leaving the hull bare.
- **(breaking)** A scenario object id or a ship section id may not contain
  '/', and two sections of one ship may not share an id. Both fail at lint and
  at load.
- **(breaking)** Items are content: mods add `Item` entries that ships carry,
  trade and jettison. Stock keys are quoted, `{"HullPlate": 8}`; unknown ids
  fail at lint and at load.
- **(breaking)** Two mods that define one item id are both refused unless one
  depends on the other, which replaces it whole. Base must define the ten
  item ids the game uses, each in a fixed category.
- **(breaking)** An asteroid `lock_signature` override must be finite and above
  zero. Any other value fails at lint and at load.
- **(breaking)** `Station` content holds its hull, services, stock and credits
  under `design` and spawns from `Prototype(id)` or `Inline`, with a side.
  Older saves are refused.
- A station is a dynamic body: gravity and rams move it, its bridge levels it
  and it orbits in a well. At its `collapse_threshold` share of hull it
  collapses like a ship and drops its hold and storage.
- **(breaking)** A living station holds its post: shoved off its orbit or spot
  it rides back on RCS with its docked hulls. `initial_velocity` must be
  circular in a well or zero outside. Saves refused.
- A living station that loses its last turret or flight computer turns dead:
  services stop, its hold opens to Take and a docked player gets the helm. Its
  stock stays.
- A station docks one ship per port and turns with them as one body. An Enemy
  station refuses with a `<NAME> REFUSES DOCKING` HUD notice; a living one
  holds the helm, a dead one hands it to the player.
- **(breaking)** Every section needs a `build` recipe of credits and `Parts`
  items. Docked at a station with `Rebuild`, the Ship pane rebuilds a lost
  section with its old code and key.
- At a living station the Inventory pane trades with `Trade` and stores
  items with `Storage`, kept through retire and save, firing `OnStored` and
  `OnWithdrawn`. Stock scales with advancement.
- A `StartRole` content kind names a New Game start: icon, hull and kit.
  Lint refuses an unknown hull or item, an overweight kit, a missing or
  blocked intake, or a part above advancement 0.
- **(breaking)** Section `base` now authors `advancement` and `draw_weight`;
  every civilization builds the parts at advancement 0 and knows a seeded
  subset of those above it, drawn by weight.
- **(breaking)** A style places greebles by `greeble_rules`: link types,
  greebles with four link points, `near` terms and caps. `placement` is gone;
  bad rules or fixtures over a cell wide fail lint.
- **(breaking)** `StartRole`'s `goal` kind is `OreDeliveries`, `Recoveries`,
  `StationNetwork`, `KillList`, `Patrols` or `Outlaw`. A zero count fails
  lint.

### Interface & HUD

- Chart Z/X steps the focused Y layer; Reframe returns to your layer.
  The OBJECTIVES heading shows the layer, and an empty chart hides its
  unused detail rows.
- `;` opens NOVA COMMANDS, with no Shift on US layouts; `:` no longer does.
- In windows under 800 px wide the Map and Ship footer puts its key hints on
  a second row, so the legend, the hints and Catalogue, Fit and Reset all
  show whole at 640x600.
- A Jobs pane: Your jobs with a `have / need` meter and HAND IN HERE; docked,
  Jobs posted here with reward, time left and Accept; an empty list shows
  EMPTY. A refused button greys with the reason.
- Your jobs gain X to drop a job: Free away from the poster, or Paid 100 cr
  there, which skips the repost wait. A refusal greys with the reason.
- Clicking a job row opens it in the pane's inspector: what to do, target,
  hand-in station, reward, time left or progress, and Show on Map, which
  opens the Map's chart view on the job's mark.
- The Inventory inspector is a fixed 300 px, as the Map, Ship and Jobs side
  panels. Under 1200 px Storage stacks under the station's column, and a
  column scrolls with the wheel.
- Job rows carry a kind icon: crate, hook, chevrons, beacon or reticle.
- In flight, a held job's wreck, hauler, caller or hull wears a gold `JOB-n`
  chip with its distance; a done job's chip moves to the station that pays it.
- A Map contact that wears an objective chip is one gold contact with its own
  icon and name; its note shows the chip and each held job that sends you
  there. Your own ship stays SELF.
- Inventory rows at a trader show the Price of one with a Deal badge of the
  percent off the reference, green when it favours you, amber when not; the
  inspector reads Reference, Pays and Asks.
- Buy all and Sell all beside Confirm trade the whole stack in one click,
  disabled while that trade would be refused.
- A MARKET strip under the Inventory columns names what a trader buys for
  most and sells cheapest under Buys and Sells, Empty when bare, with a
  compact restock gap and REFUSED with minutes left.
- Inventory Take, Give, Buy, Sell and Take credits notes are compact, as
  `TOOK x3 Hull plate` or `BOUGHT x5 Stone ore -20 cr`; the trade form reads
  `Price 20 cr  Balance 1,980 cr`.
- The interface title row shows the play clock while a world runs.
- The Map's chart view draws each entered cell as a textured tile per cluster
  type, outlines cells you never entered and rings the selected mark's cell
  in the accent.
- Chart station marks show their state: dead marks fade, an Enemy or hostile
  station wears a red ring, and one with open jobs adds their count to its
  code, as `STN-1 (3)`.
- Selecting a chart cell or mark opens a SECTOR block of icon rows: contents,
  entered time, finds, the stock and services seen at your last dock there
  and the jobs posted there.
- A chart selection centres the view on its cell; click it again or press
  Reframe to clear it and return to the overview.
- The chart's discovery log lists finds as icon rows with relative times
  (`just now`, `4 min ago`) and hides while a selection stands; the legend is
  an icon row.
- GOTO's predicted path now curves for a coasting or tumbling target, gravity
  included. It hides while the target changes course or spin; the guide stays.
- Create names worlds; New World is the default. Load lists saved worlds with
  role and date, marks one it cannot open INVALID with the reason, and
  deletes on confirm.
- New Game's first step draws the seed's sectors round your starting station
  as a 3D chart to turn and zoom, with YOU at the start, before the world
  exists.
- New Game's role rows draw each role's icon. The step turns the role's hull
  in 3D, plated and greebled as it flies, and lists the role's goal.
- Load rows show the role icon, play time, saved-ago and open objectives.
  Details draw the save's chart with Map mark codes, YOU, a FLEET block and
  open objectives: jobs, then the goal's next milestone.
- The main menu offers Continue when a save stands: it opens the newest
  world, named under the button with how long ago it was saved.
- Save notices show progress, success or failure; `~` hides them. Leaving
  offers a retry.
- The Map's chart view (`C`) draws the cells you entered by cluster type, the
  stations and wrecks you found by code, and a discovery log of every find
  with its play time; click any to read it.
- The Map's chart view lists your OBJECTIVES: each job you took with have /
  need and its hand-in station, and the role's next unmet milestone. Click a
  job to select its mark.
- The Jobs pane shows the start role's next unmet milestone with have / need
  over your held jobs, or the play time the goal was reached.
- Alt-tab no longer pauses play by default. Settings > Graphics > Pause when
  unfocused turns the focus pause back on.
- A Sandbox ship's Station box spawns it as a station. Station Check names
  the first fault and Play refuses a hull with a thruster, no port or no
  controller. Save writes a `Station` item.
- New armed cheats `credits give <ship-id> <amount>` (signed) and `credits set
  <ship-id> <amount>` change a ship's credits, never below zero. Each change
  fires `OnCreditsChanged` with cause `Cheat`.
- Docked at a living station, a Station tab lists the station, ships for sale
  and escorts for hire with your fleet slots. A refused buy or hire is greyed
  with its reason. M steps to it while docked.
- A Station action's result shows on a notice line above the lists for 4 s,
  green or red, with one sound: a click for a result, a buzz for a refusal.
  Buy, Board, Hire and Pay fine are silent on press.
- A Jobs result shows for 4 s, green or red, with one sound; a hand-in names
  the payout, new balance and stance step. A job done in flight posts a HUD
  notice naming its hand-in station.
- The chart view lists STANCES with badges, seeded ADV percentage and compact
  hover-coded detail; a station's Enemy neighbours have fine and Pay fine.
  Results use a notice line.
- The Map's side panel scrolls with the wheel while the pointer is over it;
  the wheel zooms the view only away from the panel.
- On the Ship pane a gun, torpedo bay, railgun or mining beam with no key
  reads UNBOUND, and B or Rebind gives it one.
- Ship pane Rebind takes a key or a pad button and sets that device's half
  only. A thruster shows its Main Drive keys until it gets its own, which fire
  it alone; Backspace puts it back.
- With a part in hand on the Ship pane, R rolls it a quarter turn and F mates
  it by its next socket, as in the editor; the ghost, fit and price follow.
- The Ship pane uses the editor's controls: Q picks the part under the
  pointer or, over empty space, puts it away, as Esc does; right-drag turns
  the view. Q, E, R, F no longer turn it; the D-pad does.
- With a part in hand, the Ship pane draws the section it aims at solid, lights
  the face the part mounts on and hides that section's badge and Delete.
- With a part in hand, the Ship panel shows it under Placing in place of the
  selection: its icon, name, price, parts from the hold, socket and roll; the
  footer adds Q/Esc Put away.
- At a refit dock, Delete takes a selected section off and Salvage shows its
  yield. A refusal mutes it with the reason on hover; a split paints red. An
  armed ship keeps one gun. `OnStripped` fires.
- The Ship pane shows the docked station and ships at its docks as dim
  outlines and refuses a part that would hit them. The add callout counts the
  parts bought at the station.
- Double-click an Inventory item to sell, store, withdraw or buy its whole
  stack, Shift for one. Your own ships docked at the station list their holds
  as storage sections.
- The Map's mouse wheel no longer zooms the Ship pane when you switch to it.
- An armed Ship pane rebind lights Rebind and names the section in a banner.
  The captured key binds and does nothing else.
- The keybind dock keeps a fixed slot per main verb; a verb you cannot press
  draws dim. HELM shows right of the row only while docked, hot while held. A
  HUD notice with a sound reports a dock refusal.
- The keybind dock drops its COMPONENT chip; ] and [ and the wheel (weapons
  raised) still step the component lock.
- Settings: Graphics has a Low/Medium/High/Custom preset over particle,
  resolution, flash-light and shake levers (a moved lever reads Custom), plus
  VSync, UI scale and Invert Y. Panels share one look.
- Map GOTO while docked now waits and flies once you undock, instead of
  refusing until you take the helm; your docking partner is still refused.
  G cancels a waiting GOTO.
- Map GOTO on the contact you fly to cancels it, on another retargets; a
  CANCEL button ends any GOTO, even one whose target is gone, and clears its
  travel lock.
- The target inset names a generated asteroid by its kind, as `Rock asteroid`,
  not its internal id.
- The interface title row shows your credit balance beside the play clock on
  every pane. Inventory prices, Jobs rewards and balances show a credit mark
  and grouped digits.
- Inventory: Take credits moves from the docked ship's title row to its
  Credits row, beside Take all, so the whole ship name shows at 1024 px.
- Ship pane prices, the Escort job title and the menu's Credits lines group
  thousands, as `1,200 cr`.
- Greyed buttons read clearer in both themes: a refused button's label and
  Phosphor outline are brighter, still dimmer than a live button.

### Web & Platform

- The web build keeps no saved worlds: New Game stays a one-off session
  there, with no Load button or world name field.

### Audio & Visuals

- **(breaking)** A refused mining pulse plays the section's new required
  `refusal_sound` at the emitter, once per pulse. Base content uses
  `radar_deny.wav`.
- Every RCS push throws gas puffs off the hull. Another ship's RCS hiss is
  louder and carries at any push, and generated ships now voice their RCS and
  cockpit cues.

### Fixes

- The editor's planet hit box matches the drawn planet. It was far larger, so
  F framed a scenario with a planet from too far away to see its ships.
- A mouse click on an editor breadcrumb chip now goes to that step. The chips
  used the wrong button marker, so a click did nothing.
- A click or hover under a scrolled list no longer reaches a row hidden past
  the list's edge, so a hidden row cannot take the click or show its tooltip.

### Internals & Tooling

- The world header carries play time, the hull name, fleet and
  station counts, the open objectives and a chart summary for the Load screen.
- Debug builds: F11 opens the Nova Debug window and freezes flight. It has
  overlay checkboxes (F3 diagnostics too), cheats, a command prompt, entities
  by sector and by type, and the raw inspector.
- `screenshot_station_showcase` parks every catalog station design and a
  generated ring, spire and yard in a row and shoots the row and each, framed
  by its own hull.
- `wfc_arena` fighters lose infinite ammo. Holds carry up to two spare
  magazines per mounted ammo, PDC/torpedo/slug at 50/40/10% of hold. Old
  infinite-ammo perf baselines are not directly comparable.
- Debug log: an autopilot maneuver that keeps ending the same way on one hull
  (a wreck its AI re-engages) logs at the first ending and at every tenfold
  (x10, x100), not once per engagement.

## [0.15.0] - 2026-10-06

### Gameplay & Flight

- A docked pair flies as one body. A dock starts NEUTRAL, with the partner
  flying; HELM (H) takes and hands back the pair's drive, RCS, helm, G/O/X and
  Map GOTO.
- The ship off the helm pauses its orders until the helm comes back. A
  maneuver flies the pair and no longer ends the dock; only DOCK or damage do.
- The mouse wheel zooms the chase camera in normal flight and free look. With
  weapons raised it steps the component lock. Keys ] and [ step it in any
  stance.
- The chase camera eases back a fixed share of its distance from the first
  tick of a main-drive burn, holds through gaps under half a second and then
  eases home. A tap leans it only slightly.
- RCS replaces the 100 m/s speed cap with a refillable magazine: 300 m/s on
  start hulls, +5 m/s per section above 65. It refills after 2 s idle; ten
  violet pips show its fill.
- Every ship, asteroid and landed physical fragment now feels planet and
  anchor gravity; unpiloted hulls no longer float.
- DOCK and the dock request refuse a target that is Hostile, Enemy, answering
  anyone's fire, or fighting; a calm ally or Neutral is admitted, and a
  neutralized ship always admits a boarding.
- The player hitting a docked, AI-flown Neutral ends the dock at once; another
  ship's fire on it does not.

### Combat & Weapons

- Idle reload loads each batch from matching inventory ammo: PDC rounds, rail
  slugs or torpedoes. A short reserve loads part of a batch; none loads nothing.
  The free Reload Section key (L) is gone.
- AI raiders and tutorial drones carry no reserve: once their magazines are
  spent they stay dry. The ammo gauge previews only what the reserve can load.
- An armed Neutral ship answers whoever last hit it: the pair and their
  torpedoes read Hostile to each other until the target is lost or
  neutralized, the ship changes side, or either leaves its leash.
- An unarmed ship of any side is now neutralized when it loses the last
  working thruster it had; a hull that never had one is still only destroyed.
  The armed (weapons/computer) rule is unchanged.
- AI turrets shoot at ships without a burst pause but keep 20% of each magazine
  for point defense; point defense fires through that reserve.
- AI ships launch one torpedo per frame, up to one in flight per working bay
  against each target. Hits, interceptions and expiry reopen slots.

### Ships & Sections

- Generated ship prototypes gain backed side docking ports and industrial
  intakes, varied hull parts, stronger drives and high-tier combat weapons.
- New `block_line_warship` Line Warship: six PDCs on the trigger, a bow railgun
  on R, two torpedo bays on F, a collar per shoulder, a dorsal cargo intake and
  a bow mining beam on V.
- New `mining_beam_section`: hold its own key near a travel-locked rock and
  the emitter, within 100 m, cuts it once a second with a beam, sparks and a
  pulse sound. Ore leaves as canisters.
- New `cargo_intake_section`: its door opens for a canister within 40 m. A
  canister touching its 1 m trigger is taken whole, at any speed, if the hold
  has room.
- Some generated industrial ships carry one or two real mining beams, chance
  and pair count rising with advancement; a derelict keeps any beam mounted
  but inert.

### Scenarios & Objectives

- New Game opens a world setup modal with a seed field. Create flies a line
  warship into an open world generated from the seed and streamed around it.
  Retry keeps the seed.
- The open-world warship starts with 12 hull plates, 6000 PDC rounds, 20 rail
  slugs, 12 torpedoes and 2000 cr. Stock resets when the scenario loads.
- Open-world ships come from nearby civilizations, each Enemy, ally or
  Neutral: intact ships fly a patrolling AI crew, derelicts are lootable. All
  carry goods and credits; an unloaded sector restocks.
- Basic Training starts from the first-launch card, the top Lessons row and
  the Scenarios list. The base `new_game_scenario` is now `open_world`, a new
  `role: OpenWorld` scenario kept off the picker.
- Generated rocks and unpiloted ships start with an orbit tangent, outward
  escape, or free-space coast. Overlapping placements retry outside the overlap
  or fail with a named sector fault.
- The Ledger's six chapters move scattered rocks outside planet wells, so
  mobile rocks no longer spawn inside planetary surfaces or fall from rest.
- The editor range and Arena keep their rock fields outside planet wells while
  preserving seeded belt and ring counts.
- Waystation cargo keeps its 18 seeded rocks and starts each on a tangent orbit
  instead of dropping the menu freight lane into its planet.

### Modding & Mod Portal

- New AI `patrol_stops`: seconds held at each patrol waypoint on arrival, one
  per waypoint, empty for none. A mismatched length or a negative or
  non-finite stop fails lint and panics at spawn.
- **(breaking)** Lesson category `NovaOs` is now `Interface`; content that still
  uses `NovaOs` fails lint and load. Six interface and command lessons replace
  the NOVA OS lessons.
- **(breaking)** Asteroids and planets drop `invulnerable`: every asteroid can
  be destroyed, no planet can. Both reject unknown keys: a stale or
  misspelled field fails to load, not ignored.
- **(breaking)** `OrbitShip` `well` and AI `orbit` take `Authored("id")` or
  `NearestToShip`: the owning, else nearest, orbitable well. Bare ids fail to
  load; unknown AI `orbit` ids fail lint.
- **(breaking)** Asteroids drop `mass`; only planets and anchors source wells.
  Planets require positive `mass`; ships and rocks require finite
  `initial_velocity` in m/s, including intentional zero.
- **(breaking)** Spaceships require `inventory: {HullPlate: 12, PdcRound: 500}`
  of `HullPlate`, `PdcRound`, `RailSlug`, `Torpedo`. Each hull section holds
  100 kg; overstock fails lint, then load.
- New `CargoIntake` section kind with required door, eject and take sounds,
  `IntakeDoor` cue and `Fold` motion. Lint rejects bad ranges, gaps, apertures
  and a missing door track.
- **(breaking)** Mining sections require distinct authored player keys. Lint/load
  reject missing/shared keys, bad beam stats, collider or tracks; invalid live
  mods end the run.
- **(breaking)** Lint rejects bad section health/collider/thrust/torque/damage,
  a section id shared by unrelated mods, a missing part family, and an oblique
  or socket-blocked exit.
- Editor Generate names and refuses a plan part that fires between two axes,
  instead of leaving it off the hull or placing it with no clear firing lane.
- **(breaking)** Spaceships require `lootable: true` or `false`; a ship without
  it fails lint and load. A docked player may Take from a `lootable: true`
  ship that was never neutralized.
- **(breaking)** Spaceships require `credits`, the balance Buy and Sell pay
  from; a ship without it fails lint and load. Base live ships hold 2000 and
  the derelict 0.
- **(breaking)** The `SalvageCrate` object is removed; content that spawns one
  fails to load. Use a `Beacon` with `area_radius` for a reach-this-location
  trigger. Entering it moves no cargo.
- An open world pins its ship parts to the loaded mod catalog. It panics at
  arming if the catalog has a non-finite value, and if the catalog changes
  under an armed world.
- **(breaking)** A `role: Backdrop` scenario must author `BackdropDone(())` and
  no `NextScenario`; the menu picks the next backdrop. `BackdropDone` outside a
  backdrop fails lint and load too.

### Interface & HUD

- **(breaking)** TAB opens a themed interface with Map, Ship and Inventory
  panes; M or pad Y steps through them. GOTO and mates are pane keys; Repair
  and keyed-section Rebind are keys and buttons.
- The Inventory pane lists your and a docked ship's cargo, load, credits and
  weights; [ ] step, I shows full text. Docked, Give, or Take if neutralized
  or lootable.
- Ship Repair spends 1 to All hull plates set by typed field, slider or All.
  Invalid counts disable it; no plates shows it disabled with the refusal;
  full, destroyed or unrestorable sections hide it.
- Docked with a lootable or neutralized ship, Take credits moves its full
  balance at once; an overflow or ineligible partner changes nothing.
- Docked with a live ship, Buy at a fixed ask or Sell at a fixed bid; your
  items open on Sell. Items and credits move together from real stock and
  balances, or a refusal moves nothing.
- Inventory Confirm is disabled when a draft has no valid quantity or its
  transfer or trade preflight refuses against live stock, room or credits.
- Undocked, Jettison queues canisters of up to 200 kg that the intake drops in
  order. Canisters have 20 HP, lose their contents on destruction, and accept
  travel but not combat locks.
- Nearby canisters show an amber cargo tag with mass. A canister within 200 m
  gets a cyan intake sight with no lock needed; a travel-locked one goes first.
- The TAB interface blips on open and close like the pause menu, and clicks
  when a tab, filter, item, contact or section pick changes, and on Reframe,
  Fit, Reset, Repair and Rebind.
- **(breaking)** `:` opens NOVA COMMANDS on the CRT over any screen; Escape
  returns there. The `nova>` prompt and app verbs are gone. New `log` prints
  comms, objectives and lock drops.
- New armed cheat `item give <ship-id> <item-id> <quantity>` adds any known
  item to one ship when the whole quantity fits its hold.
- Keybinds saved under `novaos_*` IDs load onto `interface_toggle` and
  `viewer_*`.
- Console `bindings` lists actions by qualified name, such as
  `flight.main_drive`, and shows each action's bare `bind` name. Lookups accept
  either name.
- The Map labels an asteroid only while it is selected, so a belt of rocks no
  longer buries ship and planet labels. Every blip stays clickable.
- Map GOTO sets the travel lock by G or the panel button. It draws up to 30 s
  of predicted flight, then a dim guide to the target; its GOTO tag and
  destination track the target. Refusals change nothing.
- Objective notification rebuilding now survives same-frame ship teardown.
- The GOTO and STOP path curves along the autopilot's predicted flight,
  gravity included, up to 30 s ahead; GOTO adds a dim guide to the target. The
  GOTO FLIP gate and chip go at first brake.
- A HELM chip reads TAKE HELM, RELEASE HELM or HELM FAULT while docked. Off a
  measured helm, blocked verbs stay on the dock dark. The mode chip reads
  NEUTRAL or HELM FAULT.
- The Ship pane gives mining beams their own icon and legend entry instead of
  marking them as hull. Docking and mining remain visible in the section key.
- The Ship pane shows cargo intakes with a separate amber door icon and legend
  entry instead of marking them as hull.
- The target inset shows the travel lock when no combat lock is held. Its
  caption adds range and signed closing speed. A combat kill cam plays before
  the travel view.
- Basic Training adds four lessons with captured footage: MINE, Picking up
  canisters, Take and give, and Jettisoning cargo.
- New Lessons "Generated ships" and "Looting a wreck" teach open-world ship
  identity and a docked Take and Give from a derelict, with captured footage.
- Turrets no longer draw lead pips, the small squares at each intercept point.
  Turrets still lead their targets, and the aim and firing reticles are
  unchanged.
- The menu plays its backdrops in a shuffled rotation instead of a fixed ring:
  each plays once before any repeats, and none plays twice in a row.

### Web & Platform

- The site header carries Home, Wiki, Create, News and Play; Create opens on
  mods or engine work and Wiki on Story and Lore. The landing hero and its
  four-column directory link GitHub and itch.io.
- New wiki pages for the mining beam and cargo intake, with source-backed
  diagrams, loops and stills. Getting Started routes mining and cargo; Docking gains an
  envelope diagram and loop.

### Audio & Visuals

- Open-world ships and wrecks wear the derived skin in their role's style:
  civilian, industrial, salvage for scavengers, armoured for armored.
- The base sky uses a new 1024 px cubemap with diffuse nebulae instead of the old point-star texture.

### Performance

- `world_clusters` probes capture mid-fill and steady 125-cell windows; worker spans separate sector generation from geometry preparation.

### Fixes

- The Map and Ship panes turn, pan and ease at one speed at any frame rate, and
  their notes last 2.5 s. They stepped per frame, so 60 Hz moved at a quarter
  of 240 Hz.
- The Map codes planets `PLN-n` and side-less ships `NEU-n`, with their own
  readouts. Both used to read as asteroids (`AST-n`, `Asteroid mass.`).
- A ship holding a completed `OrbitShip` ring no longer keeps its helm forever
  after the well is despawned or destroyed. The order retires and its AI flies
  again.
- A second editor ship no longer drifts off along the row and crashes the game
  when frames outrun physics steps; the row measures hull shapes, not the last
  step's bounds.
- DOCK between hulls at different attitudes, such as belly-up against a yawed
  partner, no longer swings the partner into the hull; the joint holds the pose
  they met in.

### Internals & Tooling

- Cargo canisters gain app-lifetime runtime IDs; Probe snapshots and Agent Bench views expose IDs and contents to track canisters across frames.
- Channel recording keeps zero-based PNGs, sampled SFX and PCM, encodes an Opus WebM, and muxes audio into Agent Bench's action-rail MP4; capture and encode failures fail the run.
- Agent Bench can play New Game through its menu, verify the chosen world seed, exclude menu ships from scoring, and replay the open-world session.
- Agent Bench views carry `me.cargo` (hold grams, credits, items) and the Tab interface's UI targets.
- New `trade_loop` playable example docks with a demo-only trader and checks Buy, Sell and refusal through the Inventory pane, with rendered checkpoints.
- New `mine_and_sell` playable example mines ore, takes a canister through the intake and sells its ore to a docked demo trader, checking the ore and credit ledger.
- New `world_sector_inspector` playable example shows one generated sector at a time: step cells with the arrow keys, orbit each object with [ and ], or fly free with WASD.
- World streaming logs per-cell work at TRACE and summarizes retirements and live windows at DEBUG. PDC mount ownership logs each transition at TRACE and summarizes changes per ship at DEBUG.
- **(breaking)** Crates `nova_os` and `nova_os_ui` are now `nova_command` and
  `nova_interface`.
- Asteroid kind and ship design ids are typed `AsteroidKindId` and
  `ShipDesignId` in every owning lookup. Authored RON is unchanged.
- Agent Bench enforces post-run grace on persistent clients and rejects
  shared-key gestures that conflict with actions held from prior acts.
- Agent Bench has a warship-tender docking sandbox: the catalog Line Warship
  and an inert damaged frame tender, collars 115 m apart, for captures between
  multi-section hulls.
- Probe snapshot bodies and Agent Bench body records drop `invulnerable`. The
  body `kind` decides it: an `Asteroid` can be destroyed, a `Planet` cannot.
- PR and master-push CI run seven curated probe examples. Five release shards run 24 examples, not the full catalog. Other examples remain cataloged and compile in the all-target check.
- New opt-in `nova_world` crate: a plugin streams a 5x5x5 window of 32 km cells
  over one live scenario, filled by a sector generator whose bodies it checks
  before they spawn.
- New `nova_world_base` crate grows rock, 2-4 planetoid and rocky wreck
  clusters from three fields, never a lone wreck in a cell, and arms
  `nova_world` only while an open world has one player ship.
- Two debug examples draw the world's environment fields: a CPU-sampled heatmap
  of one field on one plane, and a 3D cloud of where each field reads high with
  the clusters ringed.
- New `world_clusters` example streams five kinds of asteroid, planetoid and
  derelict groups that cross sector faces, drawn from three noise fields, with
  a field heatmap and seam markers.
- New `system_open_world_identity` range checks on a pinned seed that a
  generated ship's name shows in the HUD target inset and the Map panel, and
  never on a map blip.
- Capture loops write `<loop>.webm` with a stereo Opus track from the engine's
  per-voice mix and pan, PCM peak cut to -1 dBFS before Opus, plus a v1
  `<loop>.jsonl` SFX sidecar and its samples.

## [0.14.0] - 2026-09-19

### Gameplay & Flight
- **(breaking)** Manual flight is Newtonian: no speed cap, so the drive always
  answers and a held throttle keeps building. `speed_cap` and `SetSpeedCap` are
  gone and a file using either is refused.
- **(breaking)** Ship-root `capabilities` replace controller `DisableVerb`.
  Losing every flight computer removes steering, not radar, point defence or
  permissions.
- An enemy flies its fight on the flight computer: it holds a velocity and
  keeps its nose on you while it circles, and lights only the engines that
  burn for it instead of every thruster at once.
- An enemy circles at 1 km of clear space between the two HULLS, not the two
  centres, so a carrier is fought at the distance a skiff is. An authored
  `standoff_clearance` overrides it; 0 m is contact.
- An enemy closes and circles at the speed its own live drive and nose can
  hold, not at two fixed caps, so it brakes once instead of pumping the
  throttle all fight.
- An enemy flies its whole fight in YOUR frame: it matches your velocity and
  circles on top of it, so a ship that runs is followed instead of left
  holding a ring you have already left.
- An enemy's three jink legs each carry its whole hull clear of your line. A
  carrier weaves like a carrier, while a hull with no drive left fights on.
- A patrolling ship's 200 m rock clearance is measured from its skin, not its
  centre. Ships can override it with `avoid_margin`.
- A flight computer carries 9760 torque, not 1501. An intact carrier reaches
  0.40 rad/s2, up from 0.07, but becomes a barge when its bridge is shot up.
- DOCK (D) holds two hulls together: the nearest free port pair on your ship
  and the ship you have locked, joined at the pose they met in.
- A dock is modal: a docked hull's drive, helm and RCS stay dead until DOCK is
  pressed again, from either hull. An engaged maneuver takes the dock apart
  before it flies.
- A dock is only offered inside its envelope: 1 cell of face gap, axes opposed
  within 15 deg, under 5 m/s of closing speed. Roll about the axis is ignored,
  so two ports meet at any twist.
- A docked hull keeps the drift it arrived with. Nothing is zeroed on capture,
  so a pair that met while moving sails on together.
- A ship says whether it may dock at all: the new `dock` capability, on by
  default and withheld on the tutorial range.

### Combat & Weapons
- Cover takes both lock slots, not just the weapons one: a rock crossing the
  line drops the travel designation too, and neither slot re-locks on its own.
- An engaged GOTO survives losing its designation: the computer owns the
  destination from the press, so only a tap-clear ends the trip.
- Player and AI see through one sensor pass: the same range, sight and relation
  rules, collected once per ship per frame.
- A combat lock no longer times out after thirty idle seconds, and the reticle
  wind-down goes with it: only the world or your own tap takes a lock.
- Lock range comes off the target's own return, not its class: a ship from its
  live hull and machinery (9 km bare, 22 km skiff, 60 km carrier), a rock or
  world from its size, a torpedo from its speed.
- Unsigned bodies are point-blank, which now includes a bare gravity anchor; an
  asteroid and a planet default their signature from their true surface.
- A lock remembers the range it was taken at, so shooting a ship quieter never
  drops the lock already held on it. A fresh lock uses what it returns now.
- An AI ship takes an authored `sensor_range`; `Some(0 m)` sees nothing at all.
- A gun fires inside its target's own angular size, not one 0.92 deg cone: 11
  deg on a carrier at 1 km, 2.7 on a skiff, 0.7 on a torpedo. A crosshair with
  nothing under it keeps the fixed cone.
- An AI railgun commits only on a bore that would land the slug, so it no longer
  spends its one shell 1.5 km wide of a hull it swept past.
- A pierce round is bounded by its power alone; the six-layer ceiling is gone,
  so cheap plating no longer stops a rake it did not pay for. A layer costing
  no power ends the round.
- A torpedo also has to clear the hull that fired it plus its own blast before
  it arms: about 324 m off a boat, 494 m off a carrier. Inside that it is inert,
  so a torpedo is a standoff weapon.
- Torpedo thrust eases off over the last 15 percent of the type's own cruise,
  not a flat 50 m/s, so a slow warhead is no longer stranded inside its taper.
- An AI hull keeps its 900 m torpedo margin between the two HULLS, not the two
  origins, so a carrier holds ordnance out to 1,290 m where a skiff launches at
  1,000.
- Two hulls may come alongside for free: a contact under 5 m/s costs nothing,
  and above it only the excess is spent, so a carrier pair no longer shreds
  itself while it parks.
- A pierce round no longer crosses a dense debris cloud untouched: it steps
  past the near misses it has already counted, so it reaches what is standing
  behind them.

### Ships & Sections
- Two civilian industrial hulls join the base catalog: `block_workship`, an
  open work cradle over two bell drives, and `block_frame_tender`, a keel under
  two gantry arches. Both carry a flank collar.
- The frame tender has a raided sister, `block_frame_tender_damaged`: no main
  drive, its transom and service stack torn off along a ragged edge.
  Everything forward of the hit, cab and collar, is whole.
- **(breaking)** A ship is a DESIGN: `Ship`'s `hull` field is now `design`,
  its `collapse_threshold` moves under `integrity`, and its skin, style and
  sounds under `presentation`.
- **(breaking)** A prototype reference carries a typed `patch` instead of a
  `modifications` list: health and the kind's own values, inherited where the
  patch says nothing, kind-checked at lint.
- **(breaking)** A weapon says which magazine it has: `ammunition: Unlimited` /
  `Limited(n)` and `reload: Disabled` / `Batch((delay, amount))`. A `Batch` on
  an unlimited gun is a lint error.
- **(breaking)** Every turret muzzle carries an `id` - `main`, or `left` and
  `right` on a twin - which is what a patch and an editor row address a barrel
  by. Two muzzles sharing an id is a lint error.
- **(breaking)** The cockpit voice is the design's, not its flight computer's:
  a hull that loses every controller section still calls its own locks, its dry
  magazines and its failing structure.
- A severed wreck leaves at the speed its own size asks for: two halves are
  clear of each other in about two seconds whatever the hull, where a carrier's
  ground on for twenty. Under 20 m nothing moves.
- A wreck piece is thrown out of what buried it: a section deep in a capital
  leaves at over 100 m/s and stays a ghost until it is outside, where it used
  to go solid still standing in the hull.
- A torpedo bay must author a positive, finite `fire_rate` **(breaking)**:
  lint rejects anything else, and a bay that still reaches the game is built
  with no launcher rather than firing every tick.
- **(breaking)** A new `Docking` section kind, authored with a capture
  distance, a capture angle and speed ceilings. Its `dock_flush` sleeve reaches
  out once the dock holds and never grows a collider.
- **(breaking)** The base catalog drops the hulls no shipped scenario flies:
  raider, carrier, warship, skiff, tug, claw, cleanup leader and the three
  carrier wrecks. A mod that names one must ship it.
- **(breaking)** The siege railgun, Breaker torpedo bay and `placeholder` style
  leave base content. The menu duel now owns its Breaker.

### Scenarios & Objectives
- The base game ships a story campaign. Season 1, chapter one - A Useful Job:
  thread a working lane on RCS, come about on a stranded ship, and dock to take
  three people off. Nothing is armed.
- The Scenarios list groups a campaign under its own header, so Season 1 folds
  over its chapters and Basic Training stays a row of its own.
- A scenario reacts to docking: `OnDocked` / `OnUndocked` carry the hull docked
  with as `id` and the asking hull as `other_id`. Undock covers every ending,
  a lost port or ship among them.
- `ZeroShipMotion` takes a ship's velocity away outright, a PLAYER hull
  included - the cinematic counterpart to `StopShip`, for a scene that cuts
  away and must not leave you coasting.
- **(breaking)** Six `SetShipCapability*` actions replace `SetControllerVerb`,
  one per capability (stop, goto, orbit, lock, rcs, point defence), each
  flipping it on the ship root.
- The menu duel keeps both ships on mirrored center patrols while AI aims and
  fires, and its doomed raider breaks apart below half health.
- **(breaking)** A scenario declares a `role` - `Chapter`, `Backdrop` or
  `Lesson` - in place of `menu_backdrop`. The picker lists chapters, a campaign
  names chapters, a lesson practises in a `Lesson`.
- **(breaking)** A scenario's `hidden` flag is gone. The Scenarios list shows
  every installed chapter, so chained chapters are one click away; a file still
  authoring `hidden` is refused.
- A campaign member must be a chapter the player can launch: naming a backdrop
  or a practice range is a content-lint error.
- Four practice ranges ship with the handbook: momentum, the flight computer's
  STOP, its GOTO and ORBIT, and turret gunnery. Each is reached from its
  lesson, not from the Scenarios list.
- A range hands over only the verbs its lesson teaches, says why on the comms
  channel, lights the chip for the verb in hand, and ends in a banner or a
  Retry.
- Scenario lint and the editor share one object table. Actions such as
  `SetInfiniteAmmo` and `RefillAmmo` can no longer name a ship that nothing
  spawns.
- A scenario opens complete: the world is held still while its objects spawn
  and its art loads, so the first frame you fly is a finished scene at mission
  time zero, not one that pops in around you.
- A load that fails, or that stops moving for ten seconds, says FAILED TO START
  and names the art it could not get. A load that is still arriving is never
  cut off, however long it takes.
- A chapter that cannot start ends the one it replaces: the report is what is
  left on screen, with the pointer back and Main Menu working, instead of the
  old chapter still flying behind it.
- A scenario's camera opens behind the player's own hull wherever it spawns: a
  carrier no longer starts inside its own plate, and a player 5 km out no
  longer opens on empty space.
- A scattered field keeps its bodies clear of each other by their real size, so
  a belt of mixed rocks no longer opens by shoving itself apart.
  `min_separation` is now spacing ON TOP of that.
- A planet is meshed at a 20 m facet whatever its size: a 200 m planetoid stops
  spending a big world's triangles, and a kilometre-wide one is round.
- **(breaking)** A scatter `Ring` names its `center`. The field is no longer
  optional, and a scenario file omitting it is refused.

### Modding & Mod Portal
- A mod can ship a `UiTheme`: a palette, three metrics and every widget role.
  A new id adds one; `base/phosphor` restyles the default.
- A theme may inherit: `inherit: Some("base/phosphor")` takes every role it
  omits, so a recolour is a palette and nothing else. A role it does declare
  replaces the inherited one whole, states and all.
- **(breaking)** Impact rows, narrative channels and ship grammars are code,
  not content. A style takes a `palette` and a three-word placement, an
  asteroid `kind` not `material`, a cue an `accent`.
- A mod can teach: a `Lesson` content item adds a handbook lesson, or overlays
  one by id - category, order, a still or a sprite-sheet loop, body, the
  actions it names, a wiki path, a practice range.
- **(breaking)** A spawn tunes a catalog design through `section_patches`,
  keyed by the design's own section ids, instead of a `modifications` list. The
  Ledger and the example mod ship migrated.
- **(breaking)** The Ledger becomes six replayable Field Trials with new ids,
  denser fields, traffic, lighter hulls, tighter cues and convoy blockers.
- **(breaking)** An installed mod's catalog `hidden` flag is gone. Every
  installed mod has a row in the Mods screen the player can switch off, and a
  catalog still declaring `hidden` is refused.
- **(breaking)** An installed mod's catalog `enabled_by_default` flag is gone.
  A fresh install enables the base game and nothing else, and a catalog still
  declaring the flag is refused.
- Editor asset pickers omit files from a sideloaded mod whose bundle id loses
  to a shipped bundle, matching what the game will load.
- A mod whose content will not load is switched off automatically and named in
  one MODS DISABLED notice on the menu. Its files stay installed, so the Mods
  screen can update, remove or re-enable it.
- Only the base game has to load at boot: one broken installed mod can no longer
  fail the whole launch before the game has asked whether that mod was even
  enabled.

### Interface & HUD
- **(breaking)** Interface settings select content theme ids. Phosphor,
  Hardware and enabled-mod themes share one row; an old `ui_skin` store opens
  on `base/phosphor`.
- **(breaking)** A root theme palette requires `nominal`, the healthy, online
  and passed tone. It is separate from `primary`, so non-green ink can still
  light a green lamp.
- Theme changes repaint the live screen. Menu, pause, editor and HUD widgets
  resolve their paint from the current theme instead of keeping their initial
  look.
- A selected theme whose mod is switched off falls back to `base/phosphor` and
  says so under the theme row. The selection is kept, so re-enabling the mod
  restores the look.
- Hardware uses its own semantic palette throughout, so labels, body copy, mod
  previews and lesson previews use casing ink instead of phosphor green.
- Picking a lesson or scenario moves its highlight without rebuilding the
  list, losing scroll position or restarting a loading thumbnail.
- The menu opens a handbook with 62 lessons in six categories. Each lesson has
  a demonstration, current bindings, a wiki link and optional practice range.
- A first launch is offered Basic Training from the menu's corner. Taking it or
  answering `Not now` puts the card away for good; Settings > Interface brings
  it back.
- The handbook keeps what you have done, in its own file beside your settings: a
  lesson you open reads `read`, one reads `done` only once you win a scenario
  that teaches it.
- Field notes: a two-line fact from the handbook on the menu's corner, its
  lesson a click away, and in each loading screen's slot. `Don't show again`,
  or Settings > Interface, switches the card.
- A docking sight draws the approach in the world: a cross over each port face,
  a line between them, and a tick per cell of capture distance. Each half turns
  green when its half of the envelope holds.
- The comms backlog holds 24 waiting lines, what three cards can reach while a
  line is still worth reading. A scenario posting faster drops the oldest cue,
  not the line about the fight you are in.
- Season one's seven voices have faces on the comms panel, taking their skin,
  hair and coat from the story's own character palettes. A radio caller
  carries a blue channel chip, the cabin a green one.
- NOVA OS and the Commands shell now show the same aligned subcommands and
  identify a bad subcommand under the caret before Enter.
- One wheel notch moves the NOVA OS drawer as far as every other scrolling
  pane, instead of one third as far.
- The desktop build opens borderless fullscreen on a fresh install. Windowed is
  one row away on the Graphics tab, and an install that already chose keeps its
  choice.
- A desktop window will not be dragged below 640x600, the size the game's widest
  panel is laid out for.
- The Settings panel takes 92% of the window up to its 620 px maximum, so its
  keybind rows and Back button stay readable in a narrow browser column, which
  no desktop minimum reaches.
- A game file the game cannot do without now ends in a report instead of an
  endless loading animation: Quit on the desktop build, reload-and-report
  instructions in the browser.
- A part placed in the editor NAMES the catalog part it came from instead of
  copying it, so a later change to that part reaches every ship built out of
  it.
- Tuning one of its fields saves the delta as that part's patch, so the build
  keeps the reference rather than becoming a copy of what the part said on the
  day it was placed.
- A tuned row wears a mark and a reset control that DROPS the field from the
  patch rather than pasting today's value back, and a twin gun lists its
  barrels as one group of rows per muzzle id.
- The editor's stage camera covers the same ground at any frame rate, and a
  held direction builds it from 60 m/s to 32 times that over two seconds, with
  the lens widening as it goes.
- Entering a ship in the editor frames the whole hull, and the scenario view
  frames the whole document, so a 30-cell carrier is framed instead of flown
  into.
- A new ship stands 20 m clear of the last one and shuffles as the hulls grow,
  until you move one by hand - after that it stays where you put it.
- An editor preview is the size the thing will fly at: a fixed hull merges its
  sections' real bounds, and a rock is drawn at the reach its own seed gives
  it.
- A placed object lands at the distance the camera is framing, and a position
  drag steps at that same scale, so one gesture works inside a hull and across
  a 7 km range.
- The parts gallery fills the window, up to 8 by 5 tiles, and its stage stands
  clear of whatever the document holds. Paging and the arrow keys follow the
  same grid.
- The sandbox locks beacons out to the furthest one you authored, so dragging a
  beacon out no longer drops it off the list.
- The velocity and gravity spheres enclose the hull at any size: both are drawn
  5 m and 11 m outside the live hull about its centre of mass, and the speed and
  mode chips park off the outer one.
- The chase, combat and free-look cameras clear the live hull: the carrier no
  longer opens its turret view inside its own shoulders, and the survey dolly
  and burn push scale with the rig.
- World-anchored labels stand off the target's projected edge rather than a
  fixed pixel offset, so allegiance triangles, objective and beacon chips and
  verb cues clear a carrier or a planetoid.
- The flip gate encloses the hull it belongs to, and the dwell ring, unlatch
  ghost and component markers take their size from the reticle or the section
  they mark.
- Crowded ammo gauges cluster in screen space, showing the mount count and the
  lowest feed, and separate again when there is room.
- The objective stack and the target inset measure the readout strip and the
  status bar above them, so a scenario with three readouts no longer stacks
  chips on the run clock.
- The bore sight traces as deep as the shot's power buys, and the cinematic
  prompt hugs its binding label instead of clipping a long one in a fixed
  pill.
- NOVA OS plots map bodies at their physical size with a minimum pick target,
  ranges its rings from the live contact spread, and labels only the section
  the inspector is pointing at.
- Interactive play pauses when the window loses focus, and never resumes by
  itself: coming back leaves the pause menu up for you to dismiss. A scripted
  run is exempt.
- One overlay at a time: an outcome or a start refusal takes the screen from
  the pause menu, and a timed outcome that advances unfocused hands its pause
  to the menu rather than dropping a live frame.
- The verb row carries a DOCK chip. It lights while a port pair on the two
  locked hulls is eligible, and stays lit for as long as the dock holds.

### Audio & Visuals
- A hull dies at its own size: the fireball, its debris and its flash are drawn
  from the ship's live structure, so a carrier's death reaches 479 m instead of
  ending 58 m inside its own wreck.
- A collapse burns across the whole wreck: the chain of fires grows with what
  the frame condemned, up to 48, and is spread over the dead sections instead
  of lighting the first six the hull shed.
- A ship coming apart is ONE event: a hit or a death is grouped by the hull,
  wreck, rock or torpedo it landed on, not by 60 m of space. A carrier collapse
  is one kick from its middle, not 25.

### Performance
- Bullet chips are GPU particles. A hit no longer spawns kinematic bodies that
  the solver, every ship's sensor sweep and the renderer carried for 2.5 s; a
  busy 4v4 held eight thousand of them.
- A frame chips at most 64 craters of each material, seven chips to a wide
  one. The 0.13.0 ceiling counted 128 chips and gave the last crater a short
  carve; a crater past the pool now throws nothing.
- Gun rounds confirm hits against the selected collider without a second
  spatial-tree search. Firing and damage rules are unchanged.
- The game runs at most eight parallel worker threads. Above 16 hardware
  threads the extra ones only waited on each other, so a busy 4v4 fight gains
  about 28% of its frame time, 33% at its worst.

### Internals & Tooling
- New `docking_approach` example: a tender with a port on its nose, a drifting
  spar to dock with, and nothing else to do - the verb flown by hand.
- Section parts can carry a sliding sleeve. `gen-section-parts.py` grades a
  `dock` frame retracted and extended, and the section gallery shows
  `dock_flush` in both poses.
- `system_docking_ports` grades what the solver does with a dock: one joint per
  command, the pose it holds under tow, the throttle it swallows while docked,
  and the ways it ends.
- `system_chapter_one` walks the shipped chapter end to end on the autopilot:
  every card it posts and completes, in order, the banner it ends on, and the
  clamp-and-let-go cases the panel has to survive.
- Spawn, content lint, preload, editor preview and balance audit share one ship
  resolver, so audits quote the sections the ship flies with.
- The agent bench reads `withheld_capabilities` off the ship record instead of
  digging through each section for a `DisableVerb`.
- Four bench fixtures use the new design format. Their revisions changed, so
  older performance sets need a new matched baseline.
- `--scenario editor_sandbox` no longer resolves. The editor's Play range is
  the open document rather than installed content, so nothing registers it and
  the only way to it is Play in the editor.
- A probe capability that was armed but wrote nothing now reads `armed and
  silent`, distinct from a run with no manifest.
- `frametime.csv` is read at one schema only. A capture written before the run
  metadata, build profile and cluster-shape columns is refused with
  `unexpected CSV header` instead of half-read.
- `probe sweep --baseline <dir>` now requires a commit directory under `<dir>`.
  It skips FPS comparison when none exists. `probe run` still accepts a capture
  directory.
- Agent work defaults to Pair, with code-backed proposals and a required Verify
  workflow for bugs and features. Claude shares the same instructions and skills.
- The retired code-navigation benchmark tools are removed. The gameplay agent
  bench and probe harness are unchanged.
- The agent bench has loose slingshot and mixed-weapon sandboxes plus reusable
  goals for gravity, carving, NOVA OS, cheats, protocol abuse, and other
  red-team runs.
- A recorded bench run is a movie of what the agent did: a header naming the
  scenario, agent, seed and clock, over a fading transcript of its goal,
  thinking, prose, gestures, shell lines and refusals.
- `bench movie <audit> --frames <dir>` remakes that movie from frames already on
  disk, `--plain` skips the rail, and the rail is composited in the bench with
  ffmpeg left as the codec.
- A movie of a run the game marked as cheated says CHEATED in amber across its
  header from the tick of the mark, so no clip of it can be lifted out of the
  run looking clean.
- `scripts/bench-plays.sh` runs any of the bench's twelve named plays with its
  fixture, goal, seed, budgets and recording set, and holds the one copy of
  the goal deck the docs point at.
- The agent bench flies the docking approach: a `docking` fixture and a `dock`
  play, a `me.docking` readout in the hull frame, DOCK and the RCS in the
  pilot manual, and the dock in the score's end row.
- Debug section gizmos are measured: a barrel line runs the mount's authored
  reach, and round and drive stubs one interval of their own flight or burn.
- The app holds exactly one seeded global RNG, pinned by an assembly test: a
  system that cannot find it logs once and drops its randomness, never its
  cleanup.
- Every full-screen surface takes its stacking order from one table
  (`nova_ui::layer`), so two modals can no longer share a z and be ordered by
  whatever the UI stack happens to traverse first.
- Every seeded look draws from one FNV-1a derivation - sparks, asteroid shapes,
  planet palettes. The two spark sites disagreed on which bits aim them; the
  well-mixed half now does.
- Section prototypes are one module per family - hull, thruster, controller,
  turret, torpedo bay, railgun and docking port - each owning its own art
  helpers, prototypes and tests.
- Examples own the fixtures they fly: `examples/shared/dev_fixtures` registers
  the fixture hulls, sections and style, so base content carries only shipped
  content.
- The arsenal bench owns its player hull: one railgun, two bays and two mounts
  on five keys. Its changed revision requires a new matched baseline.

### Fixes
- The macOS release bundle names the `nova-protocol` executable it ships, so
  Finder no longer looks for the retired `bevy_protocol` binary.
- The game starts while another app owns fullscreen. UI layout waits through
  transient zero-area window frames instead of crashing during menu startup.
- A ship built in the editor flies with the cockpit's voice: the lock cues,
  the alarms and the RCS hiss. Only its collapse was authored, so a hull you
  drew or rolled flew a silent panel.
- A torpedo blast spends its volume in physics ticks, so a heavy frame cannot
  sweep it away before resolving what it caught.
- A travel order given the moment a ship appears is actually flown. The
  computer read the hull's mass one tick before the physics published it, and
  reported the trip complete without moving.
- Rock you shot loose is still cover: a severed island blocks a lock the way
  the rock it came off does. Only the parent hull stopped radio, so a lock read
  straight through the piece.
- An enemy that loses sight of you mid-jink keeps its evade clock. Any exit
  from a weave used to spend the window, so a hostile skimming a rock edge
  burned it on a flicker and could not jink again.
- Rebinding a section from the SHIP app keeps its controller trigger. The
  captured key took over the whole trigger, so one rebind at the desk left a
  thruster or a tube that no pad button could fire.
- `bind` refuses an input another action already holds, and says which. It
  used to accept the bind, work for the session, and drop it at the next
  launch with nothing said.
- The command shell on the main menu leaves the backdrop flying: only a shell
  opened over the game freezes it. The monitor still holds the front of the
  screen, so the menu waits behind it.
- Pausing in the editor covers the editor: the pause menu no longer draws under
  the foot bar, an open parts gallery or a floating window.
- A menu with no valid backdrop still ends the prior game instead of leaving
  its scenario simulating behind the menu.
- Leaving a scenario goes straight to the loading screen: the return no longer
  builds a whole main menu and loads an ambience backdrop for one frame before
  throwing both away.
- `--scenario` opens its scenario once. Back to Main Menu reaches the MENU
  instead of dropping the player back into the launch scenario every time.
- The flight status bar is rebuilt on a content restart instead of stacked, so
  the FPS and version readouts still work after a return to the menu.
- Screen markers land where they belong under a scripted camera: photo mode,
  cinematics and capture scripts pose the camera last, and the indicators were
  projected through the pose it replaced.
- A hull with nothing live left on it stops reporting a size, so a surviving
  flight computer is no longer tuned to the whole ship it came off.
- A sever that cannot be applied expires: one naming a body already gone is
  dropped at once, one that never gets mass data retries once, and scenario
  teardown clears the rest.
- A thruster authored on a degenerate rotation is skipped instead of filling
  the burn with NaN, and a ship whose only engine is directionless disengages.
- Railgun wake emission is capped at 512 particles per emitter per frame, so a
  hitch mid-flight no longer asks for tens of thousands at once.
- A voice, a lifetime mark, a neutralized hull or a re-parented section torn
  down in the same flush no longer crashes or leaves a stale command.
- A scenario still building no longer takes the game down: its key light could
  reach the renderer a step ahead of the shadow cascades it needs, and the
  render thread died behind the loading screen.

## [0.13.2] - 2026-09-10

### Modding & Mod Portal
- A content file that fails to load names the mod and the file it came from, and
  says that a downloaded mod which no longer parses was built for an older game
  version and wants an update.

### Performance
- The skybox cubemaps ship at 1024 px faces, not 4096. The sky costs 24 MB of
  video memory instead of 384 MB, and as much again of browser heap, so the web
  build loads on a nearly full GPU.

### Fixes
- The editor's Generate never hands back a hull with no drive: a bare transom
  no longer erodes the deck the seeded thruster is bolted to, which stranded the
  drive and left the ship unable to move.

## [0.13.1] - 2026-09-10

### Web & Platform
- Complete comic episode one, "A useful job": eighteen illustrated pages follow
  Kaveri's replacement pickup, rescue, and return. Released-only Story builds
  now include it.
- Illustration art exports at the precision its drawn size can show: episode-one
  panel art falls from 11.7 MB to 10.5 MB and the committed lore design sheets
  by 10%, with no visible change.

### Fixes
- A GOTO engaged while already drifting at the target no longer turns the ship
  tail-first and coasts with the drive cold: the leg commits to its brake only
  once it is past the flip point.
- The frame that recovers from a long stall no longer sheds sixteen ticks' worth
  of plating at once: the shed cap bounds the FRAME again, and the plates it
  holds back come off on the next one.
- A STOP no longer pirouettes the hull for the last 7.5 m/s it is allowed to
  accept: a brake owed less than the settle band is the crumb the deadband
  documents, and the ship is handed back.
- A GOTO at a rock or a well parks off the origin its size was measured from,
  not off its centre of mass: a tumbling, carved rock no longer sweeps the park
  point around itself once a turn.
- An AI patrol turns onto its next leg where the arrival actually parks the
  hull. A tight waypoint slack on a hull whose origin is off its centre of mass
  no longer strands the route on its first mark.
- A spent hull plate comes off in the same step as the round that killed it
  again, instead of staying visibly bolted on for one more.
- The death-fireball warm-up runs as soon as the graphics tier has settled and
  a camera is up, including a tier raised mid-run off a particle-less preset, so
  menu-backdrop deaths no longer hitch.
- The v0.13.0 news post's chip-budget scope spends the frame's allowance in
  chips the way a carve does, so it no longer calls one crater too many
  unchipped.
- The v0.13.0 news post's hull-zone scope counts placements on the starboard
  half the collapse actually runs on, and offers the one zone a part may carry.
- The news-post widget tests read the game's constants and sound-cue filenames
  out of the Rust source, so a change on that side fails them by name.
- A comic balloon with a side tail draws a clean outline at any height. One- and
  two-line balloons, most of an episode, used to double the path back and stroke
  a spur across the balloon.
- A comic speaker is checked against the episode's cast, and lettering that runs
  off its own panel fails the build instead of overdrawing the next panel or
  being clipped away.
- A comic link to a page that no longer exists says so and corrects the address
  bar, instead of quietly opening page one under the old page's fragment.
- A process-channel `section` stop lifts the trigger the start pushed even when
  the mount was shot off between the two lines, instead of being refused and
  leaving it held.

### Internals & Tooling
- A `web` CI job runs `npm run ci` - format, lint, fourteen suites, the
  released-only build - plus the Python illustration and episode-art tests. None
  of it ran in any workflow before.
- The generated-art gate now covers every generator that carries `--check`, not
  just greebles and thruster shells, and diffs two comic builds made under
  different Python hash seeds.
- A comic tag runs `npm run test:deploy` before it publishes, so a story built
  under the wrong `publicPath` fails on the tag instead of shipping 404s. The
  workflow test asserted the opposite.
- The comic reader is covered against a stand-in document: paging, fragments,
  the contents pane, the panel dialog, and the wheel, keyboard and touch
  gestures.
- A comic that names a scene the art modules do not register fails with the ids
  it could not find and the ids on offer, instead of a bare Python KeyError.
- The four episode-art modules that had no test have one: 43 art tests hold
  Gantry whole at Aquila, its crew heard and not seen until the ships join, and
  every interior view a marked pressure window.
- `NOVA_COLLAPSE_LOOP=0` now turns the collapse loop off instead of arming it.
  It parses `0`/`1` and panics on anything else, like the wake and sight
  switches beside it.
- A hand-composed news split is held to 1280x720 like a staged loop. Nothing can
  restage an import, so an off-spec cut used to ship with a success line.
- The four bench frames the news figures are cut from are named by a producer
  again, so a re-cut sweep runs them. It used to capture none of them and still
  exit 0.
- A screenshot sweep refuses to start when a producer column names something
  that is no longer a workspace example, and stops on an empty producer list
  instead of repackaging what shipped.
- `docs/environment-variables.md` indexes every `NOVA_*` name again: the three
  `*_LOOP` switches, `NOVA_STANDOFF_TRACE`, `NOVA_UNFREEZE`, `NOVA_REUSE_STAGE`
  and the retired `NOVA_MENU_PATH`.
- A capture deadline counts rendered frames from plugin build, not from
  `loop_start`: the harness book and `loops.rs` had an author budget a pre-loop
  beat in wall seconds.
- The bench targeting page separates the lock dwell (0.645 s at 1 km, 0.7125 s
  at 2500 m) from the 15-tick search window it used to fold into the same
  figure.

## [0.13.0] - 2026-09-09

### Gameplay & Flight
- RCS reaches 100 m/s at a mass-independent 5 G, one speed budget and one
  acceleration budget for every direction; STOP below that speed brakes on RCS
  without turning the ship.
- GOTO parks a margin off the target's SURFACE, measured from the ship's own
  hull: a warship and a shuttle sent to one mark now stop the same distance
  clear of it.
- GOTO sizes every target it can. A beacon's orb and another ship's hull push
  the park point out the way an asteroid's geometry already did; a bare
  position still has no size.
- A GOTO at a planetoid arrives on a ring ORBIT accepts, so the parking handoff
  no longer burns the ship back outward to reach a legal orbit.
- GOTO holds its margin: the leg flies from the hull's centre of mass, the
  flip is budgeted with its settle onto the brake attitude, and the RCS settle
  brakes full. A light hull parks where it was sent.
- The ORBIT park and the AI patrol's advance gate read the ship's own arrival
  standoff instead of the global one, so a hull authored to park close is
  flown that way throughout.

### Combat & Weapons
- A PDC out of combat sinks into a housed pit and two lids slide shut over it;
  it deploys on weapons hot, a tracked target or a point-defense assignment,
  and cannot track or fire until fully up.
- A twin PDC mount ships in kinetic and pierce beside the gatling: two muzzles,
  each at half the single mount's rate, so either choice spends ammo at the
  same total rate.
- A torpedo leaves through the bay's muzzle iris: the petals wind open before
  ejection, the round slides its whole length out of the tube, and held fire
  keeps the doors gaping.
- A spinal railgun joins the catalog: no traverse, so the ship aims it.
  Tapping the trigger commits, the bolt walks the bore, and the shot leaves
  whether or not the nose is still on the target.
- A railgun slug rakes a corridor three cells wide through everything in line,
  gutting hull sections and crippling the big drives. Power, not a layer count
  or the bore, bounds what one shot takes.
- Firing a railgun shoves the ship that fired. The impulse lands at the muzzle,
  so a railgun mounted off the ship's axis yaws it as well as pushing it back.
- A railgun holds one shell and gets it back on a twelve-second idle reload.
- A charging railgun lights its own bore: a bolt climbs the rails behind a glow
  that brightens sharply as the shot nears, and the discharge throws sparks off
  the brake and kicks the camera.
- A fired slug leaves an ionized wake: cyan haze along its path, violet
  filaments through it, gone in half a second. A blue light rides the slug and
  lights the hulls it passes; Low draws neither.
- A lock is a radio link and rock stops radio: a contact behind an asteroid or
  a planetoid cannot be locked, and cover drifting across a held lock breaks
  it. Hostiles lose you the same way.

### Ships & Sections
- The 8 G turn limit is now a limit: holding the stick pins a ship at the
  hardest turn its hull survives, and a ship that loses its nose speeds up to
  the sharper turn its shorter body allows.
- Every section wears an authored model at the thruster's standard: the hull
  cells, the controller core, the PDC mounts and the torpedo bay replace their
  placeholder cubes.
- **(breaking)** The torpedo bay is a 1x1x2 tube with an unlinkable muzzle
  face; an authored ship seats a bay with a half-cell shift to sit on the
  section grid.
- The hull ships in three same-stat builds - personnel, cargo and tank - so a
  flank can say what the ship carries.
- Generated hulls carry multi-cell parts: the WFC solver collapses a torpedo
  bay or a 5x5x3 capital drive as one block of tiles, mated and cleared whole,
  instead of skipping anything wider than a cell.
- A grammar can say WHERE a part stands, not just which way it points: `zone`
  pins a prototype to the bow, amidships, stern, dorsal, ventral or flank third
  of a hull, for every cell of it.
- A grammar seats a spinal gun with `bow_gun`: it stands on the bow of the keel
  and the mirror makes a pair, so the lance the arena used to bolt on after the
  collapse is a role the editor can ask for.
- Eleven block ships join the catalog - a cutter, a hauler, a gunship, a
  raider, an industrial carrier, a stolen warship and five cleanup craft - plus
  four wreck fragments of the carrier.
- A siege railgun lance joins the catalog beside the standard one: the same gun
  at capital grade, 500 damage through 360,000 power and a 30 m rake.
- **(breaking)** The base game ships BLOCK hulls only: the modelled Racer,
  CargoA and CargoB fleet and its part prototypes move into The Ledger. A mod
  that named one of them must depend on The Ledger.
- Cladding shot off a hull FLIES. A spent skin plate comes away where it
  stood, takes its greebles and tumbles clear on the ship's own motion,
  instead of vanishing the frame it died.

### Scenarios & Objectives
- Nav beacons are radar-acquirable within 12 km by default, up from 6 km.
- A scenario's spawn queue may take a fifth of each frame, so a machine drawing
  slow frames lands its scatter in a few frames instead of one object a frame.
- **(breaking)** A scenario places a `Planet`: a type and a seed draw a world
  with terrain, biomes and a cap. A planetoid authored as a big `Asteroid` is
  now a rock - re-author it at its true radius.
- A `Planet` must author `invulnerable: true`. A destructible one is a lint
  error and refuses to load: nothing carves a planet, so it would sit there
  taking hits and never break.
- New Game starts Basic Training: a Fleet gunnery range where Range Control
  talks a cadet through the helm verbs, GOTO and ORBIT out to a planetoid, the
  gun, five hulks and two live drones.
- **(breaking)** The game ships no campaign: `nova_protocol` and its
  `shakedown_run`, `broadside`, `broadside_gunship`, `lifeline` and
  `final_tally` chapters are gone. Retarget a mod that named one.
- The sandbox's farthest picket mounts a railgun. It wakes like the others, but
  a shot that lines up on you crosses your whole ship.
- Every main-menu backdrop flies the block fleet now: the waystation's
  freighters, the weave's runner, the gauntlet's stand and both duellists. No
  backdrop needs a modelled ship.
- A menu duellist that leaves the arena forfeits: it goes neutral, and the
  survivor drops the chase and comes back to the middle of the shot instead of
  trading fire past the frame edge.
- A COMPLETED helm order gives back the `arrival_standoff` it staged, as a
  canceled or interrupted one already did, so tight staging cannot retune every
  later GOTO the hull flies.
- **(breaking)** An asteroid's `material` names its KIND and is now required:
  `rock`, `metal`, `ice`, `carbon` or `plain`. A rock without one fails to
  load, and an id nobody ships is a lint error.
- **(breaking)** `ScatterObjects` takes `asteroid_kinds`, a weighted mix from
  the scatter's seed. Every scatter must carry the field - write
  `asteroid_kinds: []` on one that scatters anything else.

### Modding & Mod Portal
- A catalog entry can set `enabled_by_default`: a fresh install with no saved
  enabled set switches that mod on. A saved set is left as the player chose it.
- The editor writes as many mods as you name ranges, each an `editor_`-prefixed
  bundle of its own, instead of the one `editor_save` slot every save replaced.
- The Ledger brings its own fleet - modelled craft, their section prototypes
  and their GLBs - while still borrowing base's guns, sounds and skyboxes
  through `dep://base/`.
- The Gauntlet's course ship is the base cutter, so the time trial no longer
  depends on a fleet that shipped with a campaign mod.
- `SuspendPlayerControl` and `ResumePlayerControl` give cinematics explicit,
  teardown-safe authority without coupling control to camera actions.
- `OnGotoComplete` and `OnStopComplete` let scenarios react when the player's
  real autopilot reaches its target or comes to rest.
- `OnOrbitLap` fires on each net revolution of an ORBIT ring, so a scenario
  gates on angular travel, not time. Counting starts at the ring and survives a
  correction; five seconds off it restarts.
- **(breaking)** Content is authored in meters: a 300 m blast is
  `blast_radius: 300`, so every world distance and speed is x10. Build-grid
  geometry - colliders, links, mounts, poses - stays in cells.
- An AI ship's `arrival_standoff: Some(0.0)` is honored - its hull's face on
  the mark - instead of being dropped, and is linted like the `MoveShipTo`
  field it mirrors.
- A section declares animation tracks on its base config: a cue, nodes by name
  prefix, a motion and travel times. Kind systems steer cues; tracks move art
  only, never colliders.
- **(breaking)** A section's and an asteroid's `impact_sound` is gone. Each
  names a `material`, and `Impact` rows pair a damage type with a material, so
  a mod can voice one round against one surface.
- A `Channel` content item is where a line was heard: its tone, its tag, how
  faintly it is drawn. A `NarrativeCue` names one by id, so a mod authors its
  own band instead of borrowing the base three.
- A `Railgun` section kind: charge seconds, slug damage, power, speed and
  lifetime, muzzle recoil, and an optional `rake_radius` trailing a widening
  sphere behind the slug's tip. Omit it for a needle.
- Two actions reach a live ship's magazines: `SetInfiniteAmmo` suspends them
  and gives back the authored capacity, full; `RefillAmmo` tops up one section
  or every weapon.
- **(breaking)** `ForceTorpedoLaunch` is now `ForceTorpedoFire` and names ONE
  bay by section id instead of firing every bay. Rename it, rename `id:` to
  `ship:`, and add `section:`.
- Six actions take a ship's helm: `MoveShipTo`, `ForceAlign`, `StopShip`,
  `PatrolShip`, `OrbitShip` and `ClearShipOrder`. One order at a time, under a
  named key, on a `None`- or an AI-controller ship.
- An order on an AI ship outranks the bot: the AI stops flying and keeps
  shooting. `order_interruption` lets it break off for contact or damage, then
  resume the same order where it left it.
- `OnShipOrderComplete`, `OnShipOrderInterrupted`, `OnShipOrderResumed`,
  `OnShipOrderCanceled` and `OnShipOrderFailed` report an order by key, ship
  and kind through one `ShipOrder` filter.
- `SetAILeash`, `SetAIEngageRange` and `SetAIPointDefenseRange` retune an AI
  ship's tether, detection reach and point-defense reach at runtime; omit the
  payload to restore the engine default.
- `ForceRailgunFire` fires one named railgun section. It and `ForceTorpedoFire`
  still refuse a player- or AI-driven ship; a helm order refuses only the
  player's.
- `SetCameraAnchor` rides the camera on an object at a local or world offset,
  facing a point or another object, so a cinematic keeps the player's ship in
  frame; `ReleaseCamera` hands the view back.
- `SetCamera` and `SetCameraAnchor` take an optional `blend`: seconds and an
  easing turn a cut into a move that keeps tracking its anchor. Omitted is
  still a cut, and a cut cancels a running blend.
- `Cinematic` plays a beat chain as a scene the player may leave, reporting
  `OnCinematicFinished` on every path out and `OnCinematicSkipped` first on a
  skip. `CancelCinematic` ends one early.
- A `Cinematic` filter matches an ending by its scene key, so a scenario with
  two scenes answers the right one. An unplayed key is a lint error.
- `CinematicTitle` posts a shot's title card in an authored screen corner -
  location, stamp and one line - and expires on the scenario clock, so no
  handler has to take it down.
- **(breaking)** `StoryMessage` is `NarrativeCue`, and every line authors a
  `channel` id: `"comms"` for traffic sent to you, `"crew"` for the cabin,
  `"guard"` for overheard. Rename and add the field.
- `PlaySound` plays one authored cue in the cockpit, on the `Interface` or
  `Hull` route, with an optional gain between 0 and 1. Positional sound stays
  on the object that makes it.
- `content lint` checks a helm order's ship and key, an empty patrol route, an
  orbit's well, an AI constraint's ship, and a forced shot's section id and
  class.
- An armed AI ship can stand down: `non_combatant: true` flies its routine and
  never acquires or fires. An `engage_delay` or a narrow `engage_range` only
  postpones it.
- **(breaking)** A player controller's `infinite_ammo` is gone. Delete the
  field: a gun that should never run dry omits its `ammo_capacity`, and
  content grants the rest with `SetInfiniteAmmo`.
- `content lint` reports each scenario's creative map - the world-injecting
  actions it runs. It is context on the report, never a finding, and never
  changes the exit code.
- The Ledger (1.28.0) and Gauntlet Run (1.12.0) are republished in meters.
  Update both: a portal mod installed on 0.12.0 carries the old numbers, and
  this build reads them as meters.
- A `Grammar` the collapse cannot run - a grid too big, too thin, or too small
  for its own seeds, a negative weight, nothing priced above zero - is refused
  by id at lint AND at load.
- A `Grammar` authors the hull generator's draw table: grid, vacuum weights,
  keel roles, each part's weight and aim. A new id adds a hull LINE the editor
  picks; `standard_hull` retunes the shipped one.
- The editor's Generate block picks a HULL LINE: a row per grammar in the merged
  content, and the draw list re-ticks to the picked one. The example mod ships a
  freighter line beside the warship.

### Interface & HUD
- Base content ships two comms portraits, the player's own label and Range
  Control's face, reachable by any mod as `dep://base/portraits/<name>.png`.
- A comms card is drawn in its channel: work traffic in transmission blue, the
  crew in phosphor, and a guard-channel catch faint, amber and tagged GUARD.
- Comms use screen-relative cards with 20 px text and distinct speaker headers.
  A new line fades in without growing across the screen edge or the transcript,
  and objective guidance reads over clutter.
- A completed objective no longer ghosts green down the right of the screen.
  Its chip leaving the top of the stack, under the completion chime, is the
  whole cue.
- A railgun carries the same ammo gauge as a turret or a bay, drawn in the
  slug's pierce blue, so a spent shell and its long reload read at a glance.
- With weapons hot, a railgun draws its line of fire: a pierce-blue thread down
  the bore ringing every section the shot would destroy, dimmed but still there
  through the twelve-second reload.
- File > New Scenario asks which world to start from: the free-flight range,
  a duelling arena of rock rings around an empty middle, or nothing at all.
- The editor generates a HULL into the ship you are inside: name a seed, tick
  which sections the collapse draws from, and it replaces what that ship holds.
- The biggest drive you tick is seeded as the generated hull's main engine and
  the biggest railgun as its bow gun, and the grid grows to hold both. A HULL
  PLAN line names what the ticks chose.
- A ticked row carries a zone chip: press it to cycle where the collapse may
  stand that section - anywhere, bow, mid, stern, dorsal, ventral or flank.
  A hull the game's lint refuses never lands.
- A weapon takes its own key when it is placed or generated - Space thrusts,
  LMB the PDCs, `F` the torpedoes, `R` the railgun - so a generated ship set to
  Player flies without rebinding a thing.
- File > Save As names the file. Type a name, and the window says which slot it
  derives and whether a range you already saved is there. File > Open lists
  what there is, and a row opens it.
- A document remembers its file: the first Save asks for a name, every later
  one writes back to it, and New Scenario forgets it so a fresh range cannot
  land on the last one.
- The editor places a rock by KIND. The inspector's Material row is a pick list
  of the shipped kinds, and the body on the stage is rebuilt in whichever one
  you pick.
- The editor's inspector and gallery read and write lengths and speeds in
  meters, the unit the file itself now holds, and a section's own mesh rows
  read in build-grid cells.
- Press `:` anywhere - menu, editor, flight, pause screen - and the ship
  computer opens on a second shell. One CRT, two languages: `commands`
  switches, and each keeps its own transcript and history.
- The command shell reads the run and writes your settings: 27 commands in
  four classes. `help` and Tab completion come from one registry, and Tab
  offers the ship and section ids the world holds now.
- Cheats are refused until you run `cheats enable`, which marks the run one
  way and turns the header amber. A fresh scenario is a fresh run and clears
  the mark.
- Settings > Controls gains a MOUSE group: separate look, RCS and free-camera
  sensitivity sliders that reach a ship already flying. Mouse look now defaults
  to two-thirds of its old gain.

### Web & Platform
- The `/lore/` encyclopedia adds illustrated world articles, named places,
  companies, eight ships, two workship crews, and Clearwell's co-founder, with
  reusable portraits and ship-design proposals.
- Story lists each episode once under its season, with full-color SVG exports
  and transcript modals. TS scripts and Python art share one home; local drafts
  stay out of deployable builds.
- The wiki gets a Railgun page - the commit and its one way out, what a slug
  rakes through, the recoil and the tempo - and the dev book gets the railgun's
  charge cycle, its sight and its AI envelope.
- The Railgun page carries a corridor scope: pick a rake radius, a power
  budget, a cell and a block and watch one shot spend it. The combat page ranks
  PDC, railgun and torpedoes on one range ladder.
- The wiki reads as a book - Start here, World, Ship sections, Interface,
  Reference - with the sections chapter open in the sidebar under its own
  overview, and weapon detail on the section pages.
- Every wiki figure reads in meters, scopes and catalogs included.
- The seven authored sound fields reach the modding docs: a bay's iris, a
  turret's stow lids, the three cockpit warnings and the hull's own collapse.
- The wiki's first flight walks Basic Training beat by beat, and the
  scenario list, glossary and gravity figures read off the shipped scenarios.
- The wiki gets a Commands page: the `:` shell, what its introduction reports,
  and the whole catalog by class - utility, read-only, settings, and the
  cheats that mark a run.
- The site is mainline only: its widgets, catalogs and figures read base hulls
  and base sections, and The Ledger's modelled craft are named only where the
  modding docs discuss a mod.
- Every living still and loop is re-shot from a clean install: section-built
  ships throughout, new railgun figures, and the menu, the arrival and the
  damage sequence re-framed onto their subjects.
- The section pages show the mechanism close up: a PDC deploying and stowing, a
  railgun loop that runs on into the wreck, a bay shot from abeam through one
  launch, and a torpedo run-in shot broadside.
- The landing loops are gun fights: the hulls stand 1.5 km apart, inside
  point-defence reach, so tracer streams answer every salvo, and only the
  framed ship carries a lance.
- The Railgun page runs the same shot twice: the slowed cut that separates the
  flash from the corridor, and a second loop at real speed, where the hull is
  open in the frame after the muzzle flash.
- Comic tags publish only `/story/`, without rebuilding the game or other site
  pages. Full-site deployments preserve the comic; both publishers record exact
  revisions and share a deployment lock.

### Audio & Visuals
- The sound set is re-recorded and twice the size: guns, ordnance, impacts,
  destruction, drives, cockpit, menus and editor, all synthesised from scratch.
  Only the ship computer's family is untouched.
- Sound is positional. A cue out in the world falls off with distance and pans
  with bearing, so the menu backdrop's traffic is heard passing the camera
  instead of sitting mute behind it.
- Your own ship is heard through its hull - its guns, its drives and the damage
  landing on it never attenuate or pan - while everything else is out there
  across the gap.
- A hit is named by the round as well as by what it struck: a slug, a
  penetrator and a warhead each land differently, and each lands differently
  again on stone.
- The cockpit talks: a lock taken or lost, a denied or retargeted radar, the
  safety, a dry magazine, a hostile's lock arriving, and the hull dropping past
  thirty percent.
- Machinery has a voice - a PDC's housing rising and folding away, a bay's iris
  winding open and shut, and a railgun's capacitor bank filling, discharging and
  re-chambering.
- A ship coming apart has its own sound, separate from the last section on it
  failing.
- The menus answer you: a tick as focus moves, a note for stepping back, and a
  sound for losing.
- Four volume sliders - master, interface, world and music - saved with the
  rest of the settings. Music is reserved: nothing routes to it yet.
- An asteroid wears its kind: rock, metal, ice and carbon each get their own
  palette, strata and specular over a triplanar surface, so a belt reads as
  several materials instead of one repeated rock.
- A death burns: a white flash, then incandescent fragments that outlive it and
  keep travelling, and light on the hulls nearby. A section going up is a
  compartment; a hull letting go covers the wreck.
- A torpedo's detonation is twice the size and burns three times as long: a
  bigger core, ejecta thrown out past 100 m, and a flash that reaches 1.4 km.

### Performance
- A collapsing hull measures its pre-cut centre of mass once per frame, not
  once per destroyed section. A siege railgun through a capital hull spent
  55 ms of one impact on that walk; now under 1 ms.
- A frame throws at most 128 carve chips however many craters opened in it. One
  crater is untouched; a capital hull raked open threw about 10 000 chips and
  now throws about 2 000.
- Wreck pieces go physical two dozen a frame instead of all at once, so a hull
  shedding 700 sections in one instant no longer grows 700 colliders and their
  contacts on a single frame.
- The editor stops re-walking the document each frame: the duplicate-id scan
  runs only when an id or a parent moves, the tree walks a ship's sections once,
  and the probe snapshot is a debug build's.

### Fixes
- Only the pane under the pointer scrolls. Every scrolling pane on screen was
  moving on one wheel notch, because no viewport reported hover in the first
  place.
- A ship's speed cap governs its TOTAL speed, so turning to a fresh heading and
  burning again no longer stacks a second cap's worth on top of the first.
- A trigger volume reports a ship LEAVING again. A damaged ship despawns
  section colliders inside the volume, and the occupancy count that never saw
  those colliders end held it inside forever.
- A flight computer severed onto a wreck aims at the wreck. It kept targeting
  the hull it left, so the attitude loop errored every tick once that hull
  died, and would have twisted the wrong body.
- A GOTO that ends at a planetoid reports its arrival, and parks itself in
  orbit only where the ship's computer grants ORBIT - one withholding the verb
  hands the ship back at the standoff instead.
- Debris turns about its own shape. A piece cut off a hull spun about the
  section's origin until its collider landed, so an off-centre part swung wide
  and then snapped straight.
- Shooting a rock throws rock. An asteroid states its material on the body
  while a crater is cut into the mesh beneath it, so every chip came off as the
  white-hot ship plate a hull sheds.

### Internals & Tooling
- One TABLE declares the action vocabulary. A row generates the enum arm, the
  dispatch, the RON name, the menu label, the id stem and the injection class,
  so a new action is five edits, not fifteen.
- A `stress_hull_collapse` range fires one siege slug into a 1296-cell hull,
  asserts the corridor it destroyed and every piece it shed, and records what
  the collapse frame cost.
- A `system_cinematic` range plays a scene live: the prompt and card it puts on
  the HUD, a skip pressed against the pause menu and refused, the skip that
  lands, and both endings in dispatch order.
- Ramming and destruction report one line per FRAME - contacts, damage, and
  what died by type - instead of one line per contact and three per section.
  The per-event detail moved to `trace`.
- `wfc_arena` rolls a fresh seed head per hand-run and logs it, so a launch
  fields a new matchup; `--seed` replays one and a scripted run stays pinned.
- Under capture only, `wfc_arena` stages its strike: the pair closes slowly
  from 1.5 km, the subject's lance is cued a beat before two salvos while every
  rival stands down, and the result screen is off.
- The ring loops now stand where the world is: the cockpit view frames the ice
  planet and re-aims for the climb, and the GOTO arrival montage shoots back
  down the track instead of at empty sky.
- Every example flies on your saved settings - mouse sensitivity, keybinds,
  volumes, quality, skin - and only the settings panel can write them back. A
  scripted run reads and writes none of them.
- The `wfc_arena` bench names a spinal railgun as its `bow_gun`, so the collapse
  seeds the pair rather than the bench bolting one on, and binds it to `R` for a
  player slot.
- New `railgun_wake_bench` example: the slug's ionized wake at three speeds
  under three lifetime policies, every knob live and in slow motion, driving
  the weapon's own tuning.
- `loop_vfx_range` parks a lance above the shooter and fires it over the
  target once per pass, so the cycle measures the wake; `NOVA_VFX_RANGE_BARE_SLUG=1`
  runs the same cycle with a bare slug.
- A driven range waits on what it changed rather than on a frame count: a
  resize, a DPI change, a shell command and a pointer each have a landing, and
  two thirds of the fleet's frame waits are gone.
- A stalled "the widget is up" beat says which way it failed - no such name,
  hidden by its ancestry, or laid out to nothing - instead of only naming the
  step it died on.
- One `click_named` beat builder replaces the four spellings of a widget click:
  it holds until the pointer really picks the widget, and its release beat
  carries what the click was FOR, not a settle.
- `AutopilotPlugin::hold` is gone: a timed beat spells its own `elapsed` step,
  and `each` receives the in-step frame index, so a multi-frame gesture needs no
  counter of its own.
- The five headless spike ranges run on the scripted driver: 56 numbered step
  arms become named beats waiting on the pointer, the widget and the registry,
  so a stall names the beat, not a number.
- `scripts/capture-web-shots.sh` drives the site's stills as
  `capture-web-media.sh` drives its loops. Both stamp a base-only mod set
  before each producer, so no range dresses the next one's shot.
- An autopilot deadline counts real seconds, so a beat behind the pause overlay
  or the ship computer - where the game clock stops - aborts named instead of
  holding the run open forever.
- The process channel gains a `command` lane carrying the exact text a player
  would type, answered with the same result the screen prints. `action` is
  refused for good and points at it.
- **(breaking)** An input ack is an ECHO of what a frame consumed - `line`,
  `input`, `phase`, `tick`, no verdict. Read the effect off the world;
  `schema` is `2`, which tells the two shapes apart.
- A `stop` sent while the action's context is lowered now lifts the key. The
  release used to be swallowed with the press, so a drive pressed in flight and
  released with NOVA OS open came back nailed on.
- A snapshot's `input` block lists `shared`: the pairs of actions that read one
  physical key, from the bindings themselves, so a driver can avoid sending
  both without keeping a table of its own.
- A `--features debug` build shows the commit it was built from on the status
  bar, and restamps it on the next commit. The feature never reached the crate
  that asks git, so the hash was missing.
- A `bench play` subcommand seats an agent at the process channel - a scripted
  baseline, `pi` with any model, or any process on a unix socket - and scores
  the run from the game's own state.
- The bench condenses each snapshot into a pilot's view in meters - bearings
  from the nose, contacts, beacons, mounts - and logs every line both ways to
  an `audit.jsonl` beside `score.json`.
- The view is a pilot's view, not a census: near and in-the-way bodies carry
  in full, the rest is one line per band and quarter, and `observe {"expand"}`
  reopens a group, naming what opened.
- The bench manual splits into a protocol page and five game pages - targeting,
  weapons, travel, orbit, fighting - read on demand through a `page` tool
  instead of riding in every prompt.
- The bench scores a run that armed NOVA OS's cheats as cheated, counts
  unparsable wire lines instead of refusals, and credits from the flight log
  an objective completed between two samples.
- `bench replay` feeds an audit's wire lines to a fresh game and grades the
  end: `match`, `close` (how many rounds land drifts between processes) or
  `mismatch`.
- `--record <dir>` on a bench play or replay draws every tick offscreen with
  the full HUD and stitches `<dir>.mp4` at 60 frames per second: the agent's
  run as a real-time movie, however long it thought.
- The world snapshot carries a `beacons` list and a `mission` block:
  objectives, outcome, comms, the objective log, the scene playing and whether
  it is skippable, and the cheat mark.
- The world snapshot lists every asteroid and planet under `bodies` - kind,
  position, the radius a carve shrinks - plus the ship's autopilot, gravity
  well and radar dwell, null while nothing charges.
- A `range` bench fixture with no objective: a planetoid, two rocks, a beacon
  and an unarmed derelict, for goals given on the command line - orbit, park,
  destroy - graded from the score's `end` block.

## [0.12.0] - 2026-08-31

### Combat & Weapons
- A torpedo is dropped, then lit. The bay kicks it clear inert and the motor
  catches a few body lengths out; until it does it can neither be shot down nor
  damage anything.
- A bay authors `ignition_delay`: the seconds its torpedo coasts before the
  drive lights. Zero keeps the old launch-under-power behavior.

### Ships & Sections
- The placeholder thruster nozzle glows. It called itself a hot red and had
  albedo only, so the side away from the key light read as painted plastic.
- The basic thruster now wears an authored exposed bell with its exhaust fitted
  to the nozzle instead of the placeholder barrel and plume.
- Real 3x3x2 vector and 5x5x3 capital drives join the editor, with full-size
  mass, mounting faces, thrust, skin footprints and exhaust clearance.
- Large WFC arena ships fly with a seeded stern stamp: one capital drive or a
  bank of two to three vector drives.
- Sections keep a stable name for as long as they exist, so a ship read back
  after a trip out to flight is the ship that was built.

### Scenarios & Objectives
- A handler can say `once: true` and retire itself the first time its filters
  pass, so a beat that happens one time no longer needs a latch variable, a
  filter reading it and an action writing it.
- A `Sequence` action runs ordered beats, each behind its own delay or event
  gate, and the engine holds the cursor - a paced chain costs one action
  instead of a handler and a step counter per beat.
- The `OnUpdate` pulse sleeps: it fires only when a variable its filters read
  is written, or when the clock crosses a threshold they compare against. A
  value-gated scenario wakes on 2% of frames.
- A scenario says how bright its sky comes up: `skybox_brightness`, in lux,
  defaulted so that a file authoring none still comes up at the shipped 1000.

### Modding & Mod Portal
- The Ledger (1.25.0 -> 1.26.0): all five chapters rewritten onto `once`, keyed
  timers and `Sequence` - 74 handlers down to 65, and half the latch variables
  gone, 51 to 25.
- A range saved in the editor is an ordinary mod: each built ship a design, the
  range a scenario naming them. Editing a design moves every instance of it.
- A saved range carries its script: every handler the editor wrote survives
  Save and Open on the ids it was authored with, objectives and outcome
  included.
- F5 reads every content file off disk behind a loading screen, as does leaving
  the editor or the mods panel: a range saved in the editor reaches the
  Scenarios list without a restart.

### Interface & HUD
- The editor holds a scenario of ships under a real scene tree: a click picks a
  node and two enter one, entering isolates that ship in the tree and on the
  stage, and Play compiles the scenario root.
- Add Ship starts a blank ship - a pad marker shows where the first armed part
  founds it - and dragging a ship at the scenario node slides it on the ground
  plane.
- The sandbox range is part of the document: its planetoid, hulks, pickets,
  beacons and lights come up as scene-tree nodes, and Play flies the range the
  tree holds rather than a fixed one.
- The top bar's Add menu places anchors, asteroids, beacons, salvage crates and
  lights in front of the camera, and dragging or deleting a world object works
  exactly as it does for a ship.
- A click in the world selects: a section inside a ship, a ship outside; two on
  a world object frame it. Rebinding a section's key is Ship > Rebind Key, on
  the selection.
- The selected ship or object carries move and turn handles: drag an arrow to
  slide it along one axis, a ring to spin it about one - so a node can go
  somewhere other than the ground plane.
- The stage stands on a world grid - cells stepping by decades as the camera
  pulls back, the origin's own X and Z lines, a plumb line under the selection.
  View > World Grid turns it off.
- Objects draw what they have no body to show: a beacon's or a crate's trigger
  sphere, a lamp's reach, a sun's direction, each in its own colour. View >
  Object Volumes turns them off.
- Play flies the whole document: every ship stands where it was dragged and
  faces where it was turned, and every non-empty AI design spawns as a neutral
  AI ship beside the player's.
- The stage camera snaps to what you edit - the entered ship, or the whole
  scenario back at the root.
- F, View > Frame Selection and a click on a scene-tree row all put the camera
  on that node, framing its whole size rather than the point it was founded on.
- The top bar reads the context back on its right - SCENARIO or SHIP, the path,
  the selection - and the footer legend matches the level.
- File, Edit, View, Add and Ship drop real menus, with Play dead centre. Ship
  holds what used to crowd the top right: the parts gallery and Rebind Key.
  Escape closes an open menu.
- Scene tree rows step in by depth and print a section as its part name, with
  the ordinal in a column the rail cannot clip, so six alike hulls stay apart.
- Every tree row wears an icon for what it is, and resting on one reveals the
  kind that icon stands for and the whole id the row had to clip.
- The Inspector lists a node's own fields - a thruster's, a rock's, a ship's
  driver - read off its config by reflection; typing into one writes it back,
  so a placed object keeps what you set.
- Inspector rows are typed to what they hold: a colour paints a swatch beside
  its hex, and an enum of bare names becomes a row of choices you can switch
  rather than a readout you cannot.
- The Inspector opens on what a kind is authored through - a turret's fire rate
  and ammunition, not its joint offsets - and View > All Fields brings the
  whole config back.
- The Inspector says a node's id under its title, and View > Ids reads the
  whole tree as ids rather than names: what an event's filter will name them
  by.
- SCENE and EVENTS are two modes of one screen: the world beside the Inspector,
  or the whole window given to the script - the scenario, its handlers, and
  their filters, actions, steps and gates.
- The Inspector edits a handler like a rock: what it fires on, whether it
  retires, and every field of every filter and action, read off the config by
  reflection.
- A filter or an action is switched to any other kind from its own row, and
  keeps the operands the new kind can hold.
- An expression filter opens its condition as one page: every operator and
  every leaf on its own row, offered the kinds the grammar allows there. A leaf
  takes text, or one of the scenario's variables.
- A `Variable Set` action builds the value it writes on that same page, and its
  tree row reads as the assignment - `beat = beat + 1` - rather than as the
  name of a kind.
- A handler can be named, and the tree reads both - `On Enter - picket warden
  wakes` - so six handlers on one trigger are six different rows.
- Add builds the script: Handler, Filter, Action, Sequence, Step and Gate land
  under the marked node, Delete removes any of them, and the menu offers only
  what the mode you are in can place.
- Every Inspector row says what it is for on hover - its whole name, then the
  sentence the config author wrote beside that field - so the panel is what
  gets read rather than the docs.
- A choice too long to wear as chips - a handler's trigger, an action's kind -
  opens as a picker window, and the row reads back the one it stands on.
- Units stand in a column of their own, so every box, chip and checkbox down
  the panel ends on the same line.
- A row that names an object opens a picker of the ids the document actually
  spawns, and reads `unknown` beside one that names nothing - the handler a
  save would drop.
- A row that names a FILE picks from what the installed bundles declare -
  images, sounds and models, written as the `dep://` ref that resolves - and
  reads `unknown` beside a path no bundle ships.
- The script opens where you are working: containers arrive shut, two clicks
  open one, and a caret says which way each goes - a shipped scenario no longer
  fills the rail four times over.
- A seeded spacecraft IS a ship: it wears the driver's mark, opens on a double
  click like any other, and its panel reads the hull it flies, who flies it and
  which side it is on.
- Backspace leaves the node you are inside, and so does one click on any rung
  above it: going up stopped needing a double click on the root.
- Every vector is three axis-tinted boxes: a node's position, its rotation in
  yaw/pitch/roll degrees, and every offset in a config. There is no scale row -
  Nova sections mate, they do not stretch.
- The Inspector reaches into a node's lists - a turret's fire rate lives on a
  muzzle inside its joint tree - and draws them as an indented tree of ruled
  headings, not a column of long paths.
- Both side panels are wider and scroll: a bar beside each says how far down
  the list runs and can be dragged, and a wheel notch moves three lines of the
  list rather than one.
- Pressing a colour's swatch opens a picker: four channel sliders over a live
  preview, dragged by its bar and closed by pressing the swatch again. It
  belongs to that row and goes away with it.
- Back to Main Menu ends the session and deletes the scenario draft; Play
  round-trips still return to it.
- File > Save writes the whole document, ships and range together, and File >
  Open reads it back on the same ids and poses. Ctrl+S saves; the rail's line
  reports what happened.
- Every menu row shows the key that runs it, and the footer legend is cut to
  the gestures no other surface can carry. A row that is not built yet reads
  `soon`.
- What is selected is what Delete deletes, at any depth: a trash on the tree
  row, the Del key, or Edit > Delete. The delete brush that had to be armed is
  gone.
- Add obeys where you are: the world palette greys inside a ship, and Add
  offers that ship's own parts instead.
- Every refusal answers on the editor's own line - a rebind conflict names the
  action already holding the key - instead of only in a log nobody is reading.
- Nothing throws a document away without asking: File > New Scenario and Back
  to Main Menu both put the question up first.
- The selected node wears a phosphor outline in every context, and resting on a
  tree row lights the thing on the stage - and the other way round.
- A field knows what it holds: a unit, a floor and the step it drags by. A
  number is scrubbed by pulling its row's name, the pointer wrapping at the
  screen edge; a typed negative radius is refused.
- A ship carries a name of its own, and the tree shows it with the minted id on
  hover. The Key row is the button that arms the rebind.
- The scenario node reports what the document holds - ships, objects, the ship
  the player flies - and authors what the range is: its name, its blurb, its
  sky and how bright that sky burns.
- The placement verdict is said beside the ghost rather than at the window
  edge, and every refusal names the key that resolves it.
- Link points read at any distance, the socket the ghost would take is marked
  apart from the rest, and a part's keybind chip stands off it on a leader.
- The parts gallery is framed to its parts: each thumbnail fitted to the part's
  own bounds, sockets drawn on the focus preview, and the filter visible while
  it is set.
- The rail reads the ship back: turn rate, mass, thrust, hull and part count,
  and it names what holds the turn down - shorten the hull, or fit another
  computer.
- The path in the top bar is a control: press a rung to go there. View holds
  front, side, top and iso presets, and an axis rose in the corner says which
  way is up.
- Hulls carry their name on the stage, and anything else takes one while it is
  selected or under the pointer, so five derelicts stop being five identical
  grey shapes.
- Labels pinned to something in the world - a keybind chip, a NOVA OS blip -
  sat a label's height off target on a HiDPI screen. They point where they mean
  at any scale and landscape size.
- The Controls list reads the bindings the game flies with, so a key it prints
  is the key that fires. It also names what it used to omit: RCS, the wheel's
  lock cycle, and the scenario advance.
- The Settings panel is sized for a binding row and holds that size, and its
  body scrolls, so a longer list cannot push Back off the bottom of the card.
- The comms stack drops its V and B keys. Dismissing the oldest card and
  skipping the backlog were near-identical shortcuts, and the paced window
  already flows on its own.
- Tab and the HUD cycle key are named actions: the Controls list prints them,
  the settings file remembers a move, and both answer a rebind like every
  flight key already did.
- A ship flown under a manual speed cap reads `current / rated` on the speed
  chip, so a held burn levelling off reads as the cap it is against rather than
  as a drive that quit pulling.
- The targeting reds are three named families - inbound, lock, hot metal - one
  hue at whatever opacity a widget wants. Five that had drifted snap back onto
  the family they meant.
- A combat lock that lets go says why in the NOVA OS log - target gone, out of
  range, no longer hostile, or the idle clock running out - instead of just
  vanishing.
- The NOVA OS prompt edits like a shell: Home and End, Ctrl+A/E/U/K, and the
  first deliberate key finishes the boot banner rather than making you wait the
  reveal out.
- Every key in the NOVA OS map and ship viewers is a named action - orbit, pan,
  cycle, GOTO, reload, repair, rebind - and the monitor's footer prints the key
  each one is bound to now.
- The NOVA OS viewers answer a pad: orbit, pan, cycle, GOTO and reload reuse
  the flight rig's buttons, which the context rule keeps from ever being live
  beside them.
- The pad's left stick translates under RCS: a held deflection is full
  authority in that direction, where the mouse only nudges per frame.
- Settings opens on tabs - Audio, Graphics, Controls, Interface - and Controls
  lists one binding group at a time, from the main menu and the pause overlay
  alike.
- A Controls row draws the button it is bound to as a picture, keycap or pad
  glyph, and a key that cannot move, like Escape, wears the same chip greyed
  rather than plain text.
- A binding moves by pressing its chip and then the key or pad button. A source
  another action or a live ship section already holds is refused by name, and
  Reset Defaults puts the whole table back.
- A rebind made in flight reaches everything that answers it: the flight,
  camera and scenario rigs rebuild on the spot, and the HUD dock redraws on the
  new key instead of the one it shipped with.
- Radar hold and tap are one row. Rebinding the gesture moves both halves, so
  the tap can no longer end up on a different key from the hold.
- Graphics offers Windowed or Borderless fullscreen, applied at once and
  remembered, so the window is no longer stuck at the size it was created with.
- The OBJECTIVES affordance draws the key the NOVA OS is bound to now, not the
  Tab it ships with.

### Audio & Visuals
- A torpedo's drive lights with a flash on the bay it just left, so a launch is
  two events - the drop and the burn - instead of one.
- A launch puff rides the ship that fired it, instead of hanging at the point
  in space the bay had been at.
- A PDC burst reads as a stream. Each round is stretched along its own travel,
  so the gap the eye was seeing between them closes at any frame rate. It was a
  dotted line at every fire rate.
- The muzzle flash is a real object at the barrel: a ball of burning gas with a
  cone leaving it, sized in metres. It was 100 dots three pixels across at any
  range, so a distant gun was confetti.
- A muzzle flash rides the ship that fired it, instead of hanging at the point
  in space the shot left from.
- The gizmo impact rings are gone. A hit throws a burst of incandescent sparks
  where it landed instead, thinned by distance the way the camera shake is. A
  ring was a diagram of a hit.
- A chip carved off a hull leaves near-white and cools to gunmetal in under a
  second. It was just cut out of a ship; it was never cold.
- A body says what it is made of, so a shot rock spalls rock: dusty, slower,
  more of it, and not glowing. Every rock in the game used to throw the hull's
  gunmetal chips.
- A torpedo detonation lights the hulls around it. Nothing in combat cast light
  before: the fireball was the only thing in the frame that knew the warhead
  had gone off.
- The number of brief lights that may burn at once is a graphics-tier budget -
  six on High, three on Medium, none on Low - and a salvo asking for more is
  refused rather than dimmed.
- A blast carries the torpedo's velocity, so an intercept throws its fireball
  along the closing course instead of expanding about a point the warhead was
  only passing through.
- A detonation has a core: a white-hot flash that cools through amber while the
  ejecta leaves through it.
- Glowing particles are drawn through a round mask. Close to the camera an
  untextured one is a square, and no colour gradient fixes a corner.

### Performance
- The target inset renders at the size of the panel it fills. It drew the whole
  scene a second time at 512 px into a 256 px panel and threw three quarters of
  those pixels away in the downscale.

### Fixes
- A launched torpedo is pointed the way it is thrown. It was born in the bay's
  own frame, which laid its nose at a right angle to the way it was travelling
  whatever the bay authored.
- A torpedo bay fires out of its bow face, the one face that cannot take a
  section. It ejected sideways out of its own roof instead, across whatever was
  mounted above it.
- The gamepad shortcuts outside the flight rig fire again: pause, the HUD
  cycle, the NOVA OS, and the editor's place and Sandbox-return chords. Every
  one read a resource bevy no longer has.
- RCS fine adjust moves off the pad's left trigger onto the left stick click:
  it shared the trigger with Raise Weapons, so one pull did both at once.
- The editor reads in the game's own typeface. Its text went out unmarked and
  rendered in bevy's built-in face, which has none of the panel's line art:
  every picker chip was an empty box.
- Destroyed sections keep burnt damage on detached wreckage instead of
  reverting to pristine, and wreck meshes no longer retain dead grading
  references.
- Editor section key chips no longer carry Bevy's 4 px default text shadow.
- Typing a backquote at the NOVA OS prompt no longer cycles the HUD behind the
  monitor: the cycle key answers in flight only, so the instruments are the
  ones you left.

### Internals & Tooling
- A VFX range stands a shooter and a parked target and fires muzzle, impact,
  launch and blast on a fixed cycle, three passes to a run. It records the docs
  loop and claims the frame-time number.
- A `--correctness-only` run no longer claims it armed a frame-time capture it
  never planned. An example wiring `nova_frametime()` graded `armed and silent`
  on a pass the operator had declined.
- Loop capture takes a `LoopProfile` - window size, encoded size, fps, CRF and
  frame cap in one value - so a recorder can film a 1080x1920 60 fps master
  instead of the docs fleet's 720p30.
- `--channel` (debug, with `--norender`) plays the real game over stdin/stdout:
  five input lanes by name in, snapshots with the screen as data out, and in
  step mode the clock waits on the driver.
- `--record <dir>` films a channel run without a window: the GPU draws every
  tick offscreen into a PNG, and ffmpeg stitches them into a real-time 60 FPS
  movie however slowly the driver stepped.
- `nix run` launches the game: the flake packages the binary with its assets,
  the libraries Bevy opens by hand, a desktop entry and an icon, so `nix
  profile install` puts it in the application menu.
- `nix flake check` stops building the world. The flake wired a package, a doc
  build and an all-features clippy run for each of the 24 library crates, and
  nothing at all for the game.
- Every named action declares WHEN it can fire, so the three actions bound to G
  never listen at once, and one check across the whole table catches two that
  can.
- One vocabulary names a physical input everywhere: content bindings, the
  weapon components and every rebind surface speak `nova_input`'s source type.
  The scenario format's private copy of it is gone.
- A config's string field declares what it NAMES - `#[reflect(@Names::Object)]`
  - so a surface walking it by reflection offers the ids in scope instead of
  keeping a list of its own.
- The editor publishes its build state - armed tool, placement, gallery, edited
  ship, inspector rows, the status line - as read-only data the driven ranges
  wait on instead of counting frames.
- Editor previews carry mesh and collider only: the behaviour half of a ship
  section is no longer inserted on something that will never fly.
- Autopilot scripts can wait on a UI node laying out, on the picking pointer
  registering a press or a release, and on either of two conditions (`or`).
- Autopilot scripts can press a widget twice as one gesture, so a driven walk
  can spell a double-click.
- One arbiter owns the keyboard: a verb answers in normal mode alone, and a
  mode - a focused field, the parts gallery, a keybind capture - takes every
  key from the verbs, which never hear of it.
- A driven range presses an action by NAME - `press_action("radar_hold")` - and
  the registry decides which key that is. Twenty-six hardcoded copies of the
  binding table are gone from the fleet.
- A pad-only action can be pressed by name too: the dispatcher connects a pad
  and writes both halves of it, so a rig's hold condition runs on a synthesized
  press.
- The editor's section-key chip and the NOVA OS ship viewer's read the LIVE
  binding table rather than the shipped defaults, so a moved verb takes its
  conflict warning with it.
- A news post's images and loops are frozen under its own `news-` name: a
  capture run refuses to overwrite one, a post may show nothing else, and no
  living page may show one.
- The menu tests read a scratch config root. The fixture was loading the
  developer's own `settings.ron`, so a keybind saved by playing the game
  rewrote what they asserted on.

## [0.11.0] - 2026-08-23

### Gameplay & Flight

- **(breaking)** Make an asteroid's remaining material its only durability.
- Let sustained fire grow one crater without remeshing sub-cell hits.
- Asteroids CARVE: a hit takes a real crater out of the rock, mesh and collider
  both, so a shot rock is physically the shape it looks. Craters persist and a
  rock's published radius only ever shrinks.
- **(breaking)** Rocks use a ROCK generator, not the planet one: signed, per-seed
  stretched displacement makes a rock an irregular chunk instead of a sphere with
  growths. Same size, new silhouette.
- Rocks are textured by POSITION, not by mesh UVs. No more per-triangle quilting,
  and a carved rock wears exactly the surface an uncarved one does.
- Fixed: a rock whose seed landed near `u32::MAX` overflowed the noise generator.
  Seeds come from hashing a scenario id, so an unlucky name could hit it.
- Every rock is meshed from its own carve field, so a hit changes the crater and
  nothing else; the field is dropped after meshing and rebuilt on the first hit.
- Carve a rock apart and the piece FLIES OFF: anything a crater cuts free
  becomes a rigid body of its own, carrying the drift and spin it had.
- A carve throws DUST, however big the bite: only geometry a cut really severed
  becomes a body. Debris drifts clear before it collides, so nothing kicks its
  own wreckage.
- **(breaking)** No body ever bursts into generic grey cubes. A wreck wears what
  it was already wearing, and a range asserts the burst never happens.
- A damaged section fractures where it is failing and glows through the cracks,
  instead of the whole body turning red.
- Wreck debris leaves with the wreck: a body's pieces inherit its drift and spin
  instead of hanging where it died.
- **(breaking)** How hard a ship turns is physics now: the lower of its
  computers' torque over its inertia and an 8 G hull limit over its length.
  Small craft turn 2-3x sharper; capitals are barges.
- **(breaking)** Controller `max_torque` is rescaled to 1501. Computers stack
  LINEARLY up to the hull's structural limit, so a small ship is already at
  that limit and gains nothing from more.
- A damaged hull turns sharper: losing sections shortens the arm the structural
  limit is measured over.
- Losing one computer on a stacked hull degrades handling to the smaller stack
  instead of casting the ship adrift; autopilot and neutralization key on "no
  computer LEFT".
- The build screen shows the hull's turn ceiling and which limit sets it while
  sections are being placed.
- Wreck fragments despawn after 30 seconds instead of persisting until scenario
  teardown.
- AI patrol legs steer around sized bodies: a leg blocked by an asteroid's
  geometric radius detours past it instead of flying the GOTO straight
  through the rock.
- AI ships gain an authorable `engage_range` (default 800): the
  hostile-detection distance a passive ship leaves its routine for.
- AI ships gain an authorable `pd_range` (default 400): the distance point
  defense starts engaging inbound torpedoes.
- AI ships gain authorable `waypoint_slack` (default 25) and `arrival_standoff`
  (default 50): how close a patrol presses to its waypoints.
- New `SetAmmo` section modification: a hard magazine (rounds overridden,
  auto-reload stripped) for ships whose ammunition is the scene's clock.

### Combat & Weapons

- **(breaking)** Torpedoes fuze 3 u from the locked body's nearest skin, not half
  a blast radius from its centre: near-full pressure, hull-side craters, and no
  contact duds.
- Rock is its own material, ten times softer than cladding: a radius-3 asteroid
  takes 2.4 minutes of held PDC fire instead of 24, and a torpedo bowls out every
  shipped rock size instead of nothing.
- A crater captures a following hit only within a unit of itself, so the hole
  follows the aim instead of the first place the rock was shot.
- The turret catalog is the two PDC mounts. The Better, the Light and the ten per-craft turret prototypes are gone; every craft mounts the kinetic PDC. **(breaking)**
- Make ship sections shield against blast pressure. **(breaking)**
- Weapon reloads require a quiet interval: PDCs recover partial batches, torpedo launches restart rearming, and incoming rounds pulse on a persistent ammo gauge. **(breaking)**
- Turrets fire only when the barrel is ON its aim point (0.92 deg, derived from
  what still hits a hull at 1 km), so a mount that cannot bear holds fire and
  the ones that can keep shooting.
- Rounds leave the muzzle inside a 0.1 deg cone, so a stream reads as a gun
  rather than a laser line. Nine times narrower than the fire gate, so it moves
  no hit rate.
- Point defense is assigned PER TURRET: each mount holds the most imminent
  torpedo it can bear on, so a battery no longer dogpiles one torpedo.
- Turrets lead on a FILTERED track of the target's course instead of the
  velocity of one step, and a mount handed a different target starts its track
  over.
- The Flight Computer works your IDLE PDCs against inbound torpedoes, drawing a
  thin line to each pick. Lock or raise and every mount is yours instantly.
- Torpedo bays regrow one torpedo every 10 s, up from every 4 s, so a bay
  refills like every other weapon and a ship is never left with nothing.
- Torpedoes fly a TERMINAL WEAVE: an armed torpedo corkscrews off its guidance
  solution until the fuze, breaking the point-defense lead solution. Authorable
  per bay.
- **(breaking)** A bay loads a torpedo TYPE - name, tint, cruise cap and weave
  in one authored value - replacing loose `weave_angle`/`weave_rate`/`max_speed`.
  Mods author their own.
- Two shipped torpedoes: the fast, straight-running Lance and the slower,
  weaving Serpent. Same warhead, same rack, own colour in flight.
- Evasion costs speed: the Serpent cruises 32 u/s against the Lance's 35, so it
  arrives ~7% later and gains on a runner half as fast.
- The campaign's first torpedo fight (Broadside part two) now throws Lances,
  which point defense can answer; the Final Tally flagship escalates to
  Serpents.
- Gunfights happen at 1-2 km instead of 4-5: shorter round lifetimes
  (PDC 2.0 s, scavenger 3.0 s) and AI ranges to match. No weapon's damage moved.
- **(breaking)** The per-section damage-resistance table is GONE. Damage is one
  number, and a damage type's identity is how the round TRAVELS.
- **(breaking)** The damage roster is cut to `Kinetic`, `Pierce` and
  `Explosive`. `Emp` is removed and `ArmorPiercing` is renamed `Pierce`. No
  aliases.
- **(breaking)** The two bullet types are a punch and a rake: Kinetic carries
  on only through what it DESTROYS, Pierce deals full damage to every section
  it crosses.
- **(breaking)** Both bullet types read the round's CLOSING SPEED, anchored at
  100 u/s: Kinetic turns it into damage per hit, Pierce into raking POWER.
- **(breaking)** A Pierce round pays for travel out of a separate power budget,
  spent on each layer's FULL health rating, under a hard six-layer cap.
- **(breaking)** `SectionDamageClass` is renamed `SectionClass`: with the table
  gone it is the ship computer's section LABEL, not a damage key.
- **(breaking)** `pdc_turret_section` splits into `pdc_kinetic_turret_section`
  and `pdc_pierce_turret_section`: the same mount, punch versus rake.
- **(breaking)** Fixes a live double-damage bug: a round reported its contact
  twice and paid out on both. Real turret damage halves at unchanged authored
  values.
- **(breaking)** Torpedo ordnance stops dying to one bullet: default
  `projectile_health` 1.0 -> 10.0, authorable per bay. The siege bay is
  unchanged at 5000.
- **(breaking)** Standard torpedoes hit like torpedoes: blast damage 100 -> 750
  everywhere, for every bay but the capital-grade siege one. The counter is
  point defense.
- Turrets no longer aim into the hull they stand on: the pitch hinge's
  depression floor tightens from 30 to 10 degrees below level.
- **(breaking)** Neutralization is "no weapons OR no flight computer" now, was
  "no weapons AND no thrusters". Bare emplacements still neutralize on their
  guns alone.
- Retires the "guns and thrusters gone" defeat copy: every neutralized-defeat
  banner now reads "Nothing left to fight with".
- New `heavy_torpedo_section` prototype: an experimental, deliberately
  overpowered siege bay with armored Breakers and a six-round rearming rack.
- New `ForceTorpedoLaunch` event action: script a controller-less ship's
  torpedo bays to launch at a named target on timers.
- **(breaking)** Unlimited player ammunition is a DEBUG-ONLY cheat:
  `infinite_ammo` is honored only under the `debug` feature, so every scenario
  plays real magazines.

### Ships & Sections

- **(breaking)** Sections lose `base.mass`. A section is solid ship: its mass IS
  its collider volume. Delete the field from mod content, and resize the collider
  to change what a part weighs.
- **(breaking)** Hits are REMEMBERED where they land: a ship stores each one as
  a sphere in its own frame, so an effect can read WHERE it was hit and not only
  how much it cost.
- The plate that stopped the round dies and comes off, leaving a hole in the
  cladding onto the hull underneath.
- Ships do not CARVE. Sections and cladding keep their authored shape and show
  damage through cracks and lost plates. Only asteroids change shape.
- Damage is TWO readings now: how far gone a body is (cracks, sparks) and where
  it was hit (the chips a round knocks off it). Nothing on a ship loses geometry.
- Sections AUTHOR the damage looks they wear (`base.damage_effects`): `Cracks`,
  `Sparks`, `Plume`. Omitted means `[Cracks]`, so a section shows damage without
  saying anything; author `[]` to opt out.
- New PLUME effect: a damaged drive's exhaust guts and flickers without ever
  reading as shut down, and delivers exactly the thrust it authored.
- Bullets CHIP what they hit: a kinetic or pierce round throws chips off ships
  and rocks alike, more of them for a bigger hit. A torpedo throws none - its
  fireball is the cue.
- **(breaking)** Ships collapse structurally: a hull below a fraction of its
  as-built health (0.05 by default) comes apart. Authorable as
  `collapse_threshold`.
- Ships can wear a DERIVED skin: `skin: true` clads the whole hull at spawn
  from the structure alone. Cladding is destructible and never counts toward
  ship health.
- Generated `wfc_ships` hulls have a BACK: the stern is seeded with a drive
  deck, so nozzles all point one way. Design note in
  `docs/ship-layout-sense.md`.
- The derived skin plates around a drive or a gun: only the one cell a part
  FIRES into is left bare, its four flanks are ordinary plating. Exit clearance
  is unchanged.
- `basic_thruster_section` carries ONE socket now, on the forward face it bolts
  by, so nothing mounts on the drive or plates over its exhaust.
- A collapsing ship TEARS ITSELF APART: the outermost sections blow off first
  and the wreck peels inward until the root dies with it.
- A ship coming apart keeps fighting until the sections carrying its guns blow
  off, and its sections fire their own `OnDestroyed`. `OnDefeated` still fires
  exactly once.
- The hull cast swapped: the cargoa is the campaign's armed corvette, the racer
  flies unarmed as the civilian.
- The editor places parts by MATING link points instead of stepping one unit
  along the surface it hit. A placement that cannot mate is refused, and the
  status line says why.
- The semantic Racer, CargoA and CargoB parts join the editor palette - they
  were hidden while placement was a grid step.
- A part now mates the same way up on ANY socket, so parts from different craft
  fit each other: socket FRAMES are mated and authored normals snap to an axis.
- New `pdc_turret_section` ("PDC Turret"): one compact point-defense mount that
  fits any hull face, replacing ten per-craft copies in the editor's Weapons
  tab.
- A turret's base stands on the face of the section it mounts through; the
  joint tree hardcoded the unit cube's -0.5 and sank a small mount's gun into
  its hull.
- `render_mesh_transform` takes a `scale` alongside position and rotation, so
  art resizes without touching the collider, the sockets or the mass.
- The shared PDC is assembled at HALF a section, one number driving its
  collider, its sockets and its art.
- Semantic parts are named for the craft they came off - `CargoB // Nose`
  rather than a third part called `Nose`.
- A clad ship can wear a STYLE: `style: Some("<id>")` beside `skin: true` gives
  its cladding authored plate materials plus destructible decoration.
- Decoration is placed from what the derivation already works out about each
  plate - relief, facing, run, fill, depth, fitting proximity - and claims
  cells on a lattice.
- The scatter is DETERMINISTIC: no RNG, just a hash of the cell, so a ship
  always wears the same greebles and the build view never flickers.
- The base game ships FOUR authored looks - `industrial`, `armoured`,
  `civilian` and `salvage` - with 23 greebles between them. `placeholder` stays
  as scaffolding.
- A ship picks its look in the EDITOR: the cladding toggle lists every loaded
  style. `wfc_ships` cycles them with `L` or takes `--style <id>`.
- Decoration LIES DOWN on the plate it stands on instead of standing upright in
  its cell, and only lands on a plate with a whole flat top. `seat: Any` is the
  high-ground exception.

### Scenarios & Objectives

- The **Asteroid Field** sandbox and its Next relay leave the Scenarios
  picker. The editor's Sandbox button is unaffected.
- Chapters play an outro: a win posts its beat, then two timer-paced comms
  beats over the live world before the overlay. The win locks the instant it
  lands.
- New `Anchor` scenario object: an invisible authored gravity well (radius +
  optional mass, no mesh or collider) for orbit targets and bodiless gravity.
- **(breaking)** Menu backdrops pose their own camera: a `SetCamera` in OnStart
  is the contract, a lint Error without one.
- The main menu is a backdrop CAROUSEL: four scenes hand off Factorio-style.
  Torpedo Gauntlet, Asteroid Weave and Duel Cycle are new; Menu Ambience and
  Scrapyard Drift retire.
- Asteroids gain an optional `seed` pinning the generated silhouette across
  runs; `ScatterObjects` fills it deterministically from the scatter seed.
- **(breaking)** A carvable asteroid grids in WORLD units - a half-unit cell, 16
  to 64 cells - so a PDC round's hole shows on any rock. Small rocks carve 5-8x
  cheaper; rocks past radius 2.4 cost 3-5x.
- The editor's Play sandbox becomes a RANGE: two seeded rock belts, five target
  hulks, three dormant pickets and two skybox beacons. Dying now offers a
  Retry.

### Modding & Mod Portal

- **(breaking)** The mod portal and cache take the `NOVA_MODDING_*` prefix: `NOVA_MOD_CACHE_ROOT` is `NOVA_MODDING_CACHE_ROOT` and `NOVA_PORTAL_URL` is `NOVA_MODDING_PORTAL_URL`.
- **(breaking)** A mod declares its own balance acknowledgments in a
  `balance_acks.ron` beside its manifest; the linter reads them from the bundle
  it lints. No list in this repository names a mod.
- **(breaking)** A new content kind: `Ship`. A scenario spawns a hull by id and overrides sections per spawn; base scenario RON drops 36%.
- A new content kind: `Style`. A mod can author the look a ship's derived
  cladding wears, and a scenario picks one per ship by id. Documented in the
  modding wiki.
- A mod can ship its own greeble `.glb` files and reference them with
  `self://`. The base placeholders are `dep://base/gltf/greebles/<id>.glb`.
- A style's scatter rules speak a wider vocabulary: `Rim` splits into `Bevel`,
  `Brink` and `Spur`, and `align` grew from a flag into `Free` / `Run` /
  `Outward`.
- A scatter rule can state its density in CELLS OF SHIP: `patch: N` guarantees
  a piece in every block of N cubed cells the rule can stand on. Still no RNG.
- `near_fitting` counts steps across the surface instead of rings, so `Some(1)`
  is the four cells beside a nozzle rather than the eight around it.
- The skin log tells a STARVED rule from an IMPOSSIBLE one: each fixture
  reports `taken of reach`, and the build view logs the hull's relief
  histogram.

### Interface & HUD

- Keep WFC arena combat frozen while its NOVA OS is open.
- Let several ship sections share one input when rebinding through NOVA OS.
- Keep the mouse visible and free while NOVA OS and WFC arena result screens are open.
- Add a configurable WFC arena lobby, match pause and result screens, reusable text fields, dynamic ammunition scores, and live NOVA OS section rebinding.
- A scenario swap draws an animated LOADING SCENARIO panel over the stall, and
  rocks build 25x faster: a chapter load was 11 s in one frozen frame, now
  ~0.3 s.
- The editor SHOWS the ship's derived skin while you build it: **Ship Skin**
  clads the build and re-derives as the structure moves. The toggle rides Play.
- The editor grows a **parts gallery**: a full-screen catalog browser with a
  live 3D preview per tile, a category row, a text filter and a focus card.
- **(breaking)** The Components drawer is gone; the parts gallery replaces it.
- The focus card takes direction: drag to turn the part, wheel to zoom, and the
  turntable picks up again from wherever you left it once you stop.
- Link points are visible while a part is armed: every free socket draws a ring
  and a stub, the one under the pointer draws bright, and the mating socket
  draws on the ghost.
- Placement pose control is reversible: the wheel rolls the ghost and
  Shift+wheel cycles its socket. `R` and `F` still step forward.
- `Q` picks up whatever part is under the cursor, Factorio-style, and the
  editor's bottom-left legend lists the keys that apply to what you are holding.
- `Tab` opens and closes the parts gallery from the build view, and `Q` over a
  tile takes that part and hands you back to placing it.
- The gallery's search takes the keyboard only once the field has the caret
  (`/`, or click it), so letters stay shortcuts; `Enter` opens the top hit.
- The socket cycle moved from Shift+wheel to **Ctrl**+wheel: Shift is the
  free-fly rig's descend key, so cycling a socket also sank the camera.
- The preview ship draws its forward direction, which a pile of boxes otherwise
  has no way to show.
- The editor lights its scene with a key and a rim, and a gallery tile is
  fitted to what it DRAWS rather than to its collider.

### Audio & Visuals

- Torpedo detonations are brief white-hot ejecta in vacuum, without the orange
  sphere that drew their damage radius.
- The civilian kit grows to twelve pieces: faired vent, flush door, tank
  blister, comms radome, skylight strip, advert panel and a registry mark
  that lies on any facet a thin hull offers.
- The armoured kit grows 4 to 10: stub mast, shuttered intake, magazine, chaff
  tube, applique tiles and white rounds-count stripes beside every gun well -
  low, bolted, gunmetal plus one stencil white.
- Every skin style now dresses hand-built hulls: the windows, sensor and
  radiator signature pieces reach real builds, and each kit carries one
  cone-friendly piece for one-cell-thick shapes.
- The industrial skin doubles its kit to 14: crane, plate stock, battery
  rack, umbilical row, winch, floodlight and a stencil placard that reaches
  one-cell-thick builds.
- A second skin bench at ship scale: `block_bench` stands eight hand-placed
  building block ships - destroyer wedge, spine freighter, carrier deck -
  clad, labelled and reported like `shape_bench`.
- The salvage kit doubles to 14 pieces: a bent-slat grille, a sagging hose, a
  kill tally, a cog patch, a cargo net, a stolen cobalt dish and a tow chain -
  accumulation, still one hue of ham.
- Turret rounds are modelled per DAMAGE TYPE: a stubby Kinetic tracer, a thin
  Pierce needle, a squat Explosive shell, each in the type's own HUD colour.
- Torpedoes fly nose-first: the warhead is a coned body instead of a
  flat-ended pipe, and one shared mesh serves every launch.
- Camera shake is scoped to the player camera - the free-fly WASD camera never
  shakes - and the default shake is roughly halved, with the rotational kick
  cut hardest.

### Performance

- A gun round is swept math, not a physics body. A saturated point-defence step
  drops 2221 dynamic bodies to 340, and its worst step 17.4 ms to 11.8 - back
  inside the fixed tick.
- The fixed loop runs single-threaded: its schedules are too small to pay for
  the executor's fan-out. A 1v1 arena fight's per-step median drops 7.9 ms to
  6.1 and its 1% low rises 27 fps to 48.
- A section's placeholder body and its exhaust flames are built ONCE and
  shared, not minted per entity. Three WFC hulls introduce 83 distinct meshes
  instead of 242, and the frame drops 37%.
- A drive's exhaust plume draws from 16 SHARED materials per nozzle shape
  instead of one written every frame: a 12-bay point-defence range prepares
  1.3 ms of material a frame instead of 12.7.
- A launched torpedo shares its warhead material by ordnance TYPE instead of
  minting one per shot: the same range draws 17 distinct materials instead of
  105, and 16 crack buckets instead of 149.
- Damage cracks draw from eight SHARED materials per source, and an undamaged section keeps its own so a pristine fleet draws through one pipeline: a 4v4 arena doubles, driven combat gains 8.6%.
- Every particle effect sizes its buffer to the burst it fires: 2048, 512 and 512 instead of 32768 each, so a barrel, a warhead and a launch tube allocate 16 to 64 times less GPU memory.
- A piece of debris takes its collider from at most 64 strided points instead
  of every vertex of an unwelded triangle soup: the same shape for a fifth of
  the price, and slightly more come back usable.
- One blast cuts ONE crater per body however many colliders it overlaps, so
  peak live debris in the WFC arena drops from ~3700 bodies to ~1450.
- A scenario swap never blocks the main thread: queued spawns drain under a
  3 ms per-frame budget and the scenario is held until they land, so the
  LOADING panel animates across the whole transition.
- A load warms every hull the scenario can spawn, so a ship that first appears
  mid-mission arrives dressed instead of flying in placeholder art while its
  glTF loads.
- Held fire on a big rock runs at 47 fps instead of 25: its carve field caps at
  40 cells a side, the seed and remesh run off the main thread, and nothing
  rescans the grid to learn it has not changed.
- A destroyed section DETACHES and tumbles away whole, keeping the art and the
  collider it already had. Nothing computes geometry when something dies: the
  death path drops from 46 ms a run to 2.5 ms.
- An untouched rock costs collision almost nothing: it collides as its hull
  until something puts a hole in it, so a 64-rock field's physics step drops
  from 22 ms to 0.4 and stops outrunning the tick.
- Trigger volumes and salvage crates listen on their own colliders, not on
  every collision in the world: a point-defence range's 22,241 wasted observer
  calls vanish and its p99 drops 8.4 ms to 6.9.
- A scenario samples entity speeds only when a watch or an expression reads
  one, instead of walking every authored entity every frame.

### Fixes

- A missing or renamed asset now says so and stops, instead of leaving the
  loading screen turning forever with nothing logged.
- Treat a torpedo outliving its launch bay as a missing optional effect.
- Fixed: a crater captured hits by its own accumulated size, so every merge
  widened it and one hole ate the rock. Shooting a fresh place now opens a
  fresh hole; a held burst still digs one.
- Fixed: a hit carved what it ASKED for, not what it destroyed, so an overkill
  round bought material twice and a spent plate still threw debris.
- Fixed: closing NOVA OS in the WFC arena resumes combat instead of leaving the match clocks paused.
- Fixed: every ship section burst eight generic gray cubes instead of its own
  art - destruction looked for a mesh on the entity that dies, never on the
  descendants that draw it.
- Fixed: a dying section came apart into slivers - every cut plane ran through
  the world origin, so a piece off to one side was cut by a plane outside
  itself. Sections come off whole now.
- Fixed: a piece the cut missed hung motionless where the section died, because
  it was carried forward with no direction to leave in.
- Fixed: section death drew from the thread RNG and never played the same way
  twice. The kick and the tumble come off the seeded stream.
- Asteroids stop logging "no mass or inertia": a rock builds its collider in
  the same command batch as its body, so no physics tick sees it massless.
- A shot-down torpedo and a broken rock go on rails the moment they die,
  instead of drifting one frame as bodies with no mass left. The physics log
  is quiet.
- **(breaking)** An asteroid without an authored `seed` derives its silhouette
  from its object id: one rock per id still, but the same rock on every load
  instead of a fresh draw.
- `bug_neutralized_quiet` no longer flakes: its control half latches the first
  defending mount instead of re-reading a trigger that drops for a frame while
  the barrel slews.
- A freshly spawned ship no longer swings off its spawn attitude before flying:
  the helm command now initializes from the hull's spawn rotation instead of
  identity.
- A torpedo blast no longer survives Retry and destroys the reloaded scenario's
  rocks: a scenario now owns every transient it spawns, ordnance and cosmetics
  included.
- A sound effect no longer plays into the next scenario: the SFX one-shot's
  audio entity is scenario-scoped, so Retry and scenario switches silence it
  with the teardown.
- A neutralized hull stops shooting down torpedoes. Point defense was the one
  AI behaviour that never read the stand-down, so a wreck with nobody aboard
  kept working its mounts.
- The inside angle of an L is CLAD: a cell whose every outward direction was
  already plated used to be refused, leaving the corner section bare. Plates
  cannot be in each other's way.
- **(breaking)** A ship's HP bar no longer FILLS UP as the ship is shot apart:
  a root's maximum health is pinned to the hull it was built with.
- Weapons no longer offer a mating surface where their business end is: the
  shared PDC sockets its base plate only, and both torpedo bays drop the face
  they fire through.
- **(breaking)** Turret rounds deal their authored damage once, not twice: a
  collision event per event-enabled collider had the hit observer paying out on
  both sides.
- The editor sandbox no longer spawns you on top of the planetoid: it is a
  smaller, seed-pinned body far outside its own gravity reach of the spawn.
- ESC in the editor backs out (closing the parts gallery, then putting the
  armed part down) instead of stacking the pause overlay on top of it.
- TAB no longer arms the NOVA OS where there is no ship to fly: the editor's
  build mode is inside `Playing`, so a TAB there set the freeze state
  invisibly.
- The section keybind chips no longer hang over the parts gallery: they were
  positioned by a system keyed on the free-fly camera controller the gallery
  removes.
- A gallery rebuild no longer flashes its parts across the middle of the
  screen: the preview bundle's `Visibility` overwrote the tile's own hidden
  one.
- Two editor sections can share one keybind - two turrets on one trigger, two
  thrusters together. Only a key the flight rig already drives is refused.

- A mid-menu backdrop reload no longer crashes the UI layout: the menu
  interface renders through its OWN camera, so a camera swap cannot yank its
  render target.
- The menu's interface camera no longer re-renders world-space particle effects
  over the finished frame: the overlay draws on a UI-only render layer.
- Turret aim smoothing decays per second, not per frame: tracking lag no longer
  grows at low framerate, so a PDC on a struggling machine still reaches the
  fire gate.

### Internals & Tooling

- The dev book indexes every environment variable on one page: what each gates, which crate owns it, and whether it is harness-only, tooling or player-facing.
- Every environment variable the game reads is a declared constant with one home, and `tests/env_contract.rs` names the whole set - a new one off the roster fails a test instead of arming nothing.
- `--mute` zeroes the audio output, the other half of the outputs-off pair with `--norender`. `NOVA_MUTE` is its environment twin, and a muted run now says so once at startup.
- New probe capability: `NOVA_PROBE_STEPDIAG` writes a per-fixed-step CSV of avian's own phase timers and body counts; `NOVA_PROBE_STEPDIAG_BODIES` picks the body-count regime its summary covers.
- **(breaking)** Every `NOVA_PERF_*` environment variable is now `NOVA_PROBE_*`, and `NOVA_PERF` is `NOVA_PROBE` - finishing the crate's rename to `nova_probe`. No aliases.
- **(breaking)** `NOVA_SHOT` and its screenshot driver are gone. A range's one settled picture is `nova_screenshot(script)`, a beat on its own autopilot, armed by `NOVA_CAPTURE` like every shot.
- **(breaking)** `NOVA_SHOT_DIR` is now `NOVA_CAPTURE_DIR`: one name for the directory every still, loop and scenario `Screenshot` action stages under.
- A `--features debug` boot prints 62 lines instead of 360: per-item spawn and setup lines are `trace!`, batch lines carry counts, and one `nova=` prefix directive covers all 22 crates, not nine.
- A headless run no longer opens with a bevy ERROR and three WARNs it provokes by construction; the clamp is headless-only, so a rendering run keeps those targets at their normal level.
- A capture breaks its frame down by name: main-world schedules, render phases with `PrepareAssets`, `Prepare`'s sub-sets and submit/present split out, and GPU passes under `NOVA_PROBE_RENDER_DIAG`.
- A capture is measured, not paced: it sizes its window before winit creates it, runs continuously, and REFUSES a run the WM re-sized or the update mode throttled.
- A display cap is the repeat SET's call, never one window's: a period is a constant, so captures that agree on one are refused and a lone steady window is recorded as a suspicion.
- A measured run wears `WM_CLASS` `nova-measure`, so `for_window [class="nova-measure"] move container to workspace 3` keeps captures off the desk. A hidden workspace measures the same as a visible one.
- A capture counts the world it measured - entities per component, archetypes, and mesh instances against DISTINCT mesh handles - beside the frame-time stats.
- `NOVA_PROBE_PRESENT` names the presentation mode instead of requesting it; `wfc_ships --ships 0` stands the empty row, and a measured row holds its capture until the ships have finished spawning.
- The profile table counts deferred command flushes, where observers actually run, and the run report leads its frame section with worst frame, mean and the implied FPS, flagged under 60.
- `probe run --repeat <n>` gates each capture on its mean and median before reading the worst frame, and a capture records fixed steps per frame plus a `NOVA_PROBE_MAX_DELTA` ceiling knob.
- A capture REFUSES a window it cannot measure - a stopped simulation, or a scene the example says is over - with no stats and a named failing check; a scene that can end declares its own window.
- The run report STREAMS trace.json instead of reading it whole: a 2.6 GB trace costs 70 MB of host memory instead of 11 GB, and a trace cut short still ranks what it did record.
- Each `screenshots/` producer captures ONE thing in at most three frames, and its name says what it makes: `screenshot_*` stills, `loop_*` video.
- Make the asteroid gate hold real PDC fire on a shipped-size rock.
- The `system_destruction_finale` range kills a gltf section, a procedural one, a multi-part turret and an asteroid, asserting each breaks into its own art on one per-body budget.
- Controller mods author `steering_lag` in seconds instead of internal PD frequency and damping fields; mixed stacks use the fastest live computer. **(breaking)**
- A driven run turns the wheel (`scroll_lines` / `scroll_pixels`), so a scripted beat reaches a row past the fold instead of skipping it.
- `bug_menu_picker` scrolls the picker and now measures every scenario row, none skipped.
- The `system_nova_os` range opens the ship computer with Tab and clicks a widget THROUGH the CRT glass, asserting the whole forwarded-pointer chain live.
- Fixed: a synthesized click never reached the NOVA OS screen - the forwarded pointer read a button stream `bevy_picking` does not write.
- Fixed: the NOVA OS glass was measured in physical pixels against a logical cursor, so every click missed by the display's scale factor.
- `probe scenario <id|file.ron>` measures a scenario through the game binary - no example, no `[[example]]` block. A loose content file works whether or not it ships.
- `--scenario-file <path>` boots the game into a loose `*.content.ron` without installing it, and `--scenario editor_sandbox` now resolves.
- `--norender` boots with no GPU device, no window and no event loop, so a run measures the simulation alone. `NOVA_NORENDER=1` does the same to any example. Both need a driver to ever end.
- `probe run --norender` takes every pass headless and starts no Xvfb. A speed option: with no device it cannot see a render-side panic, so it runs beside a rendered pass, never instead of one.
- Probe parses with clap: `--help` is generated per verb instead of one hand-kept usage block, and `--render`/`--norender` refuse each other. Same flags, same defaults, same exit codes.
- The bug-to-range doctrine is written down (`AGENTS.md`): reproduce a bug
  as a `systems/` range before the fix, and name every claim on the invariant
  roster.
- Every `systems/` range is named for the KIND of check it is: `system_`
  functionality, `bug_` a regression range, `stress_` load.
  `examples/systems/README.md` is the rule. **(breaking)**
- No `systems/` range asserts a millisecond. `bug_sandbox_soak` holds the
  unshot rock field to colliding as HULLS and records its physics cost instead
  of gating on it.
- Four single-file stress ranges replace the `many_*` sweeps: a thousand rounds,
  a thousand torpedoes, a thousand sections on one hull, a hundred hulls - each
  with exact counts and a drain to zero.
- Examples are filed by WHO they are for: `playable/` a person works,
  `systems/` asserts, `screenshots/` captures. Every autopilot-only example
  now says so in its `--help`. **(breaking)**
- Every `systems/` range names its invariants as `outcome:` markers on the
  `catalog_drift` roster, so a deleted assertion fails a test instead of
  passing green.
- `nova-protocol --scenario <id>` boots straight into that scenario, past the
  main menu; an unknown id refuses the launch and lists every registered id.
- `wfc_arena` opens cold - lines spawn ~305 u out, weapons free at gun range -
  follows look over their ship at the enemy mean, team chevrons mark the
  sides, and small wreckage fragments form junk blobs.
- `wfc_arena` takes a `:player` roster slot: fly a drafted hull with the
  game's own controller and HUD while the example's cameras stand down.
  Refused under the driven walk.
- `wfc_arena` takes a repeatable `--ship TEAM[:STYLE[:SEED]]` roster, loads half
  of every hull's bays with Lances, draws both PDC mounts, and remaps the
  cameras: Q orbit, E overview, 1-4 follows.
- New `greeble_catalog` example: every fixture model the merged styles own in
  named rows on style-tinted pedestals, with idle orbit, focus turntable and
  per-style captures.
- `wfc_arena` grows number-row camera poses (frame, broadside, shoulders,
  top-down) and the shared idle orbit; grave/tilde hides the readout in
  hand-runs of all three bench examples.
- New `screenshot_thruster_gallery` example: the shipped drive, the proposed
  thruster shell size family and the CC0 candidate models in one named row, in
  the fleet capture idiom.
- Seven recipe-generated thruster shells - five 1x1 plus 3x3x1 and 5x5x3 - in
  one mechanical voice (`scripts/gen-thruster-shells.py`, deterministic
  `--check`), judged in `screenshot_thruster_gallery`.
- New `wfc_arena` example: two collapsed hulls drafted from the seed stream
  fight under the campaign AI, clad, over a dressed arena; a scoreboard logs
  shots and damage both ways. `R` re-rolls.
- New `shape_bench` example: a fixed roster of hand-placed structures, clad,
  named and held still, with the skin report printed per subject and style so a
  render is judged next to its numbers.
- The `wfc_ships` row holds still and turns on a slow orbit while nobody flies
  it. The subjects were drifting on their own spawn impulse, not on input.
- Engine tests stopped reading installed mods: seven rigs over `webmods/` are
  rebuilt as four synthetic-scenario rigs with generic ids, so no mod can block
  an engine change.
- New probe capability: `NOVA_PROBE_SNAPSHOT` dumps world state as JSONL - ships,
  sections, fixtures, weapons, ordnance - sorted and rounded so two snapshots of
  one frame diff clean.
- A snapshot carries the DERIVED SKIN: per plate the eight boundary samples, the
  relief and the zone facts, per ship the shape statistics and every cell the
  derivation refused to clad, with the reason.
- The base mod generates its own decoration art: `scripts/gen-greebles.py`
  builds one `.glb` per JSON recipe in `scripts/greeble-recipes/`, gated by
  `--check`.
- The three mesh scripts share one stdlib-only glTF writer,
  `scripts/nova_glb.py`; the 21 shipped ship-part meshes re-cut byte-identical.
- New `wfc_ships` example: wave function collapse over the section
  catalog, where the adjacency rules ARE the link points. Every hull goes
  through `lint_scenario`.
- `wfc_ships` collapses STRUCTURE and nothing else - it builds no skin and
  names no plate. `--bare`, and `C` in a hand-run, turn the skin flag off on
  the same seeds.
- `wfc_ships` states its rule as: a socket may never press into a face that has
  none. Two blank faces may touch. It does NOT model CLEARANCE - the content
  owns that.
- `wfc_ships` no longer masks a face off the drive: the thruster stopped
  calling its own nozzle a mating surface, so the generator only reads link
  points.
- `NOVA_MENU_BACKDROP=<scenario id>` pins the menu's backdrop draw for
  capture and authoring runs; unknown ids fall back to the random pick.
- The autopilot gains a `type_text` gesture: a driven run can type into a text
  field, which `press_key` cannot do.
- `cut-obj-into-parts.py` proposes link-point candidates from recipe seams, one
  socket per shared face; a recipe part can author its own list instead.
- Built-in authoring content gains an explicit `base_content` inventory of
  chapters, backdrops, sandboxes, section prototypes and semantic parts;
  generated RON is unchanged.
- Developer docs are an mdbook published at `/dev/`, sourced from `docs/`;
  the ephemeral-docs scratchpad model is retired.

## [0.10.0] - 2026-08-13

### Gameplay & Flight

- **(breaking)** Gravity wells are authored by MASS:
  `AsteroidConfig::surface_gravity` becomes `mass`, with reach set by
  `GravitySettings::soi_cutoff_accel`.
- The chase camera takes the SHORT way around the rear (-Z) seam: an orbit that
  crossed it used to swing the long way round as the angle wrapped.

### Combat & Weapons

- Neutralized wrecks leave threat tracking and AI acquisition but stay
  combat-lockable: a hollow wreck chevron and a `NEUTRALIZED` readout.
  Destruction shows a ribbon.
- AI burst cadence ticks on the fixed clock, so AI damage output no longer
  varies with framerate.

### Ships & Sections

- **(breaking)** Ship integrity uses explicit section link-point mates;
  collider contact and centre spacing no longer make structural edges. `G`
  toggles a MATES overlay.
- **(breaking)** Racer, CargoA and CargoB use semantic parts (`fuselage`,
  `engine_port`, `turret_starboard`); coordinate-named cube prototypes are
  removed.

### Scenarios & Objectives

- **(breaking)** Scenario world reads use typed queries and declared watched
  variables: `Scenario(Elapsed)` and `Entity(... Speed)` replace the implicit
  values.
- Rust scenario authors gain one public `nova_authoring::scenario_helpers`
  catalog for common expression, filter, watch and action constructors.
- Scenario handlers gain `OnDefeated`, an exact-once ship outcome edge shared
  by neutralization and destruction; it precedes `OnNeutralized` or
  `OnDestroyed`.
- **(breaking)** Scenario lighting is authored content: a new `Light` object
  replaces the engine's hardcoded key light, so a scenario with no light
  renders black.

- Shakedown Run is dressed: the planetoid moves in to ~760u of the spawn and a
  78-rock slalom belt bends around it, every knot clear of the beat pockets.
- `ScatterRegion::Ring` gains an optional `center`, so a belt can circle a body
  that does not sit at the world origin. Omitted, it is the origin as before.
- `ScatterObjects` gains an optional `min_separation`: scattered bodies are
  kept that far from every body scattered so far, across sibling scatters.

### Modding & Mod Portal

- **(breaking)** Recurring `OnOrbit` and `orbit_hold_secs` are replaced by
  one-shot `OnOrbitStart`, `OnOrbitStable`, `OnOrbitUnstable` and `OnOrbitEnd`
  edges.
- **(breaking)** Recurring `OnTravelLock` / `OnCombatLock` and per-player
  `lock_refire_secs` are replaced by one-shot start/end lock lifecycle edges.
- Scenarios gain keyed, pause-frozen timers: `TimerStart`, `TimerCancel`, and a
  one-shot `OnTimerEnd` event with a timer-key filter.
- The scenario lint warns on a zero delay written as a value:
  `auto_advance_secs: Some(0.0)` and a `NextScenario` `delay: Some(0.0)` both
  mean `None`.
- Portal republish so installed copies get the relit scenarios and
  mass-authored wells: Gauntlet Run 1.3.0 -> 1.5.0, The Ledger 1.14.0 ->
  1.16.0.

### Interface & HUD

- Setting buttons commit on RELEASE over the button, not on mouse-down: press
  a wrong option, drag off and release, and nothing changes.
- Every button variant has its own pressed face on BOTH skins: `Ghost` and
  `Primary` had no press feedback, and the hardware Exit/Danger face gains a
  sunk one.
- The phosphor slider track drops its 2px inset, so the lit edge lands on the
  value the click actually commits instead of ~3px off it.
- The block meter no longer rounds a near-full value to full or a near-empty
  one to empty: 98% reads as 98%, 2% reads as 2%.

### Internals & Tooling

- The dev CLIs are subcommands of the game binary: `cargo run content gen|lint`
  and `cargo run --features debug probe run|report` replace the standalone
  bins.
- Probe runs declared frame-time capture and native tracing automatically;
  `--fps` and `--profile` are removed, while slow `--samply` stays opt-in.
- All probe examples use the unified `NovaProbePlugin`; `probe run --correctness-only` keeps behavioral evidence while omitting frame-time and profiling passes, and is the CI windowed gate.
- **(breaking)** `ScenarioConfig` no longer derives `Default`; build one with
  `ScenarioConfig::new(id, name, cubemap)` plus struct-update syntax. A
  defaulted `cubemap` was never a valid scenario.
- `examples/sections/`: five ranges, one per section family, each walking a
  named roster of invariants; `sections_assert_their_invariant_roster` pins all
  27 names.
- `scripts/serve-web.sh`: one-command live web preview - site, game and mod
  portal on free 7XXX ports, proxied onto one origin, all watched.
- `scripts/serve-mods.sh`: builds and serves the mod portal, regenerating on
  every `webmods/` edit.
- Web dev server picks a free port in 7000-7999 instead of `:8090`, and proxies
  `/mods` alongside `/play`.
- `Trunk.toml`: the dev `[[proxy]]` moved to `TRUNK_SERVE_PROXY_BACKEND`; a
  config-file entry conflicts with the env one and panics Trunk.
- Dev shell: added `watchexec`.
- New `nova_autopilot` crate: the automation drivers, the `capture` primitive
  and the run-completion protocol, depending on `bevy` alone.
- Harness environment variables renamed `BCS_* -> NOVA_*`; the deadline's stem
  moved too (`BCS_HARNESS_DEADLINE -> NOVA_AUTOPILOT_DEADLINE`), so it is not a
  pure prefix swap. **(breaking)**
- One capture idiom: the screenshot reel is deleted; a capturing example is an
  ordinary autopilot script whose steps call `nova_debug::harness::shoot`.
  **(breaking)**
- Every shot ACKS: `capture_window` records the path in a `CaptureLog` once the
  PNG is on disk, so a shot step holds on `until(shot_written(name))`.
- Dev wiki: "Automation harness" page for the `nova_autopilot` drivers.
- `nova_autopilot`: curated prelude, crate-level env contract table, and a
  `completion` doc example.
- `nova_autopilot` is predicate-driven: a script is a list of NAMED STEPS, each
  advancing when its predicate over the world holds. A stall error-exits naming
  the step. **(breaking)**
- `nova_autopilot::input`: synthesized keyboard and pointer gestures that leave
  the world in the state a real device would.
- `nova_debug::harness`: Nova-typed predicates `scenario_variable_is`,
  `section_gone` and `player_ship_present`, so a script waits on what the game
  agreed happened.
- **(breaking)** Probe coverage is a HANDSHAKE, not a table: every probe plugin
  declares its capability into `probe-contract.json`, and each check resolves
  against that.
- New `examples/systems/` category: code-built `ScenarioConfig` fixtures for
  cross-cutting systems. `scenario` -> `systems/scenario_grammar`, `playable`
  -> `systems/player_path`. **(breaking)**
- `nova_probe` invariants: a registered monotonic is one-way within a SCENARIO
  LIFE, not for the process - the memory is forgotten on `ScenarioLoaded`.
- `examples/ui/` rebuilt around real pointer input: four of the five runs DRIVE
  the interface and check the live tree after every rebuild. `hud_range` stays
  predicate-driven.
- `nova_autopilot::input`: `click_named` / `hover_named` / `ui_node_centre` /
  `ui_node_rect` resolve a click target by `Name`, so a layout move is
  survivable.
- `nova_debug::harness::REACHED_PLAYING`: the smoke sentinel is a const, named
  by its two emitters.
- **(breaking)** `tests/examples_smoke.rs` is deleted; CI's windowed smoke step
  becomes the probe correctness sweep (`probe run --all` under Xvfb).
- One camera-authority chain (`CameraAuthority { Solve, Additive, Override }`)
  declares who writes the camera `Transform` and in what order.
- Nova owns its health pool, damage typing and destruction pipeline
  (`nova_gameplay::integrity`) rather than importing them; ram damage routes
  through the typed path.
- One persistence store (`nova_assets::persist`) replaces the two hand-rolled
  copies behind the mod set and the settings menu. Storage locations are
  unchanged.
- `AppBuilder::with_main_menu` and `nova_ui`'s `debug` feature are deleted; the
  menu fronts the default app and nothing else. **(breaking)**

## [0.9.1] - 2026-08-02

### Web & Platform

- Web release builds compile after the pause-menu split stopped importing the native-only Exit handler on wasm.

## [0.9.0] - 2026-08-01

### Scenarios & Objectives

- Scenarios tab groups campaigns under collapsible `[-]`/`[+]` headers listing each campaign's ordered chapters - including hidden mid-story chapters - so any chapter is launchable directly for replay.
- Ships are combat-dead when out of the fight: an armed ship that loses ALL
  weapons AND thrusters is NEUTRALIZED, a drifting-wreck state firing a new
  `OnNeutralized` event.

### Modding & Mod Portal

- New `Campaign` content kind: a bundle declares an ordered campaign->scenario
  mapping loaded into `GameCampaigns`; the lint flags a member scenario no
  bundle provides.
- The Ledger (1.12.0 -> 1.13.0): its six chapters group under a "The Ledger"
  header, the hidden reward finale is replayed from it, and titles drop their
  prefixes.

### Interface & HUD

- Objectives post as a **notification stack** at the top of the flight HUD: one
  amber chip per posting, leaving after a dwell or when NOVA OS opens.
- The flight HUD becomes CONTEXTUAL: elements surface only while their
  situation is live, and the `~` cycle collapses from All/Minimal/None to **On
  / Cinematic** (breaking).
- The flight HUD adopts the phosphor chip language: the `[KEY] VERB` cluster
  becomes a bottom-centre **icon dock** of the verbs you can use now, and every
  readout is a chip.
- Scenarios picker holds its layout: the list pane keeps a fixed share of the
  screen, and a campaign's chapters are indented under their `[-]` header.
- The menus and editor chrome adopt the NOVA OS visual language: the navy/cyan
  theme retires for green phosphor, with a persisted Phosphor / Hardware `UI
  skin` setting.
- Player-facing distances and speeds read at 1 world unit = 10 m everywhere;
  the `u`/`u/s` unit retires from the HUD, the map and the wiki. Display-only.
- Comms panel becomes a bottom-left stacked chat surface with optional authored speaker icons, timeout/dismiss controls and skip-to-next backlog control.
- Tab ship-computer drawer: one inset NOVA OS monitor opens on Tab, pauses the
  game and frees the cursor, with a green phosphor terminal screen and CRT
  treatment.
- NOVA OS screen is a real CRT: the terminal renders to an offscreen image
  through one sampling shader, so glyphs bloom and the screen bows with barrel
  curvature.
- NOVA OS terminal readability pass: bright phosphor text on a near-black CRT,
  a dark input strip, fish-style inline completion and the Iosevka terminal
  font.
- NOVA OS terminal prompt: Tab completes commands, Esc closes, and the shell
  has `help`, `log`, `objectives`, `ship`, `clear` and `exit`, with history and
  suggestions.
- NOVA OS help/usage reads like a real shell: a `Usage:` synopsis, an aligned
  `Subcommands:` section, and `command: reason` on a wrong argument.
- Flight objective surface: the always-on compact objectives panel is gone; a posting is a chip in the objective stack and the detailed objective output lives in the NOVA OS `objectives` command.
- NOVA OS command output prints the combined Flight Log, active objectives and live player-ship section status without restoring permanent drawer panes.
- Allegiance markers: a small filled triangle floats above every ship, coloured
  by side (green ally, red threat, grey neutral); your own ship shows none.
- Startup shows a phosphor NOVA OS loading screen while assets preload, instead
  of a blank native window, and hands off to the menu once loading finishes.

### Web & Platform

- The website adopts NOVA OS: the navy/cyan palette retires for green phosphor
  and the site wears the game's PHOSPHOR skin, typeset in JetBrains Mono. `npm
  test` guards drift.
- New `scripts/shoot-web-pages.sh`: builds and serves the site, then
  headless-captures the six page kinds at desktop and mobile widths. `npm run
  ci` runs `npm test` too.

### Fixes

- The combat lock no longer lets go mid-fight: FIRING counts as combat activity
  for the 30 s idle decay, the decay is now visible, and every automatic drop
  names its cause.
- World-anchored nav chips show a full background: fill and border wrap the
  whole label instead of collapsing to a slab in its top-left corner.
- Clicks inside NOVA OS land where the picture is: the pointer was mapped
  through the barrel warp's inverse rather than the warp itself, and skipped
  its overscan.
- Tab drawer scrolling now clamps at the content bottom, so wheel-up responds immediately after reaching the end.
- Web build: NOVA OS text is visible. The UI font shipped with no `.meta`
  sidecar, so under `AssetMetaCheck::Always` every glyph rendered invisible;
  the generator emits it now.

### Internals & Tooling

- `nova_probe` runs are profile-sandboxed: each native child run gets an empty,
  probe-owned profile under its run dir, so a local mod or setting cannot
  decide a result.
- The Iosevka Term terminal font is now credited in `credits/` under its SIL Open Font License 1.1 (copyright and full license text bundled with every build, as the OFL requires).
- Input-prompt key glyphs (JulioCacko's FREE Input Prompts, CC0) move to
  `assets/input-prompts/keyboard/Alt/` and are credited; only the Alt style
  ships.
- Static assets preload through `bevy_asset_loader` collections and are
  load-gated before gameplay. The UI font ships as one Iosevka Term `.ttf` cut
  from the 66 MB `.ttc`.

## [0.8.1] - 2026-07-24

### Web & Platform

- Landing hero gains per-OS download buttons (Windows/macOS/Linux) that deep-link the matching release asset, with a fallback to the releases page.

## [0.8.0] - 2026-07-23

### Gameplay & Flight

- Unarmed AI ships are now non-combatants: no target, no chase, no fire - still targetable, so an escort/convoy must be defended.
- Gravity wells pull only PILOTED ships; an unpiloted bystander floats where it sits instead of being dragged in.
- Lifeline's convoy haulers now fly (unarmed non-combatant AI) instead of drifting off when shoved.

### Scenarios & Objectives

- Base-campaign pacing pass: an objective posts a beat AFTER its comms line, never on the same frame, with a breather between objectives (shared scenario-pacing toolbox).
- Shakedown Run opens slower: Capt. Halloran briefs you over comms (~40s) before objective 1; objective texts shrank to the bare goal.
- New scenario **Lifeline** (ch3 pt1): screen a two-hauler convoy through three raider waves to a live `RELIEF mm:ss` countdown - the first shipped ally content.
- New scenario **Final Tally** (ch3 pt2, finale): survey + orbital picket +
  capital-escort fight in the base chain's first combat gravity well. New Game
  arc is five scenarios.
- Broadside found its voice: story moved to the comms panel, objectives shrank to imperative goals, Victory banners track the Ceres Queen's fate.
- The **Asteroid Field** sandbox is back in the Scenarios picker (it had been wrongly hidden as unreachable).
- New `HudReadout` action: show a scenario variable on the HUD (`Number`/`Integer`/`Time`), an Instrument-tier readout, pause- and teardown-safe.
- New `SetAllegiance` action: flip a ship's allegiance mid-scenario - the neutral-until-provoked primitive.
- New reserved `player_speed` variable: the player's live speed, engine-written and read-only, to gate beats on how fast you fly.

### Modding & Mod Portal

- Gauntlet Run is now a TIME-TRIAL (1.3.0): a live `mm:ss.s` clock and a clean-run bonus, built on `HudReadout`.
- The Ledger grew 1.5.0 -> 1.12.0: a campaign-wide pacing pass, a ch3 stealth
  run, a forking ch4 finale and a fifth reward chapter; re-published to the
  portal.

### Interface & HUD

- The Scenarios picker groups the base storyline as a campaign: scenarios declare an optional `campaign` (name + order); mods can group their own chapters the same way.

### Fixes

- Destroying a sectioned ship no longer crashes: the damage-tint tolerates a section the explosion destroyed the same frame.
- The mouse cursor is hidden while flying, dev builds too; the `--features debug` layer now boots OFF and F11 toggles all of it as one.

### Internals & Tooling

- A pre-commit `cargo fmt --check` hook makes rustfmt drift impossible to LAND (arm once with `scripts/setup-hooks.sh`).
- `content lint` is the single content command: `audit` folded in, plus a
  flight-rig input-overlap check; `--target <mod> --report <path>` writes a
  per-mod report.
- The `nova_perf` crate became `nova_probe`, the run-harness crate (bin names, `NOVA_PERF_*` env vars and output formats unchanged).
- One front door: `probe run <example>` runs a clean pass plus optional trace
  and flamegraph, then a self-contained `report.html` and `checks.json` with a
  verdict.
- New run-timeline recorder (`NOVA_PERF_TIMELINE`): ordered JSONL of state transitions, fired events, variable changes and beat markers, flushed per entry.
- Continuous invariant checks (`NOVA_PERF_INVARIANTS`): per-frame health/velocity/variable/entity-count assertions that land on the timeline.
- Probe timelines emit outcome markers at their assertion sites, so the timeline shows the FEATURE working, not just the process surviving.
- The whole example fleet is probe-evaluable: every cataloged example carries the recorder, invariants and frame-time capture (all inert without probe's env).
- Fleet runs: `probe run <list|category|--all>` run sequentially with an aggregated `index.html`/`index.json` status index and worst-row verdict.
- `--fps` is a dedicated capture-only pass; narrative one-shots are fps-EXEMPT via `Cargo.toml` metadata; the capture window and completion deadline are sized to the request.
- `--baseline` works across a group: regression-check a whole fleet against a prior `--all` run (missing captures are SKIPPED, not errors).
- Harness runs are silent: any bcs harness env zeroes the audio output (`NOVA_MUTE` overrides); the volume setting and menu are untouched.
- Examples moved into purpose directories (`sections|gameplay|ui|screenshots|perf/`) with the root `Cargo.toml` `[[example]]` catalog as the single source of truth; per-category smoke tests.
- Profiled pass renders a top-N costliest-systems table (Perfetto chrome trace via a new `trace` feature); `--samply` adds a flamegraph on a dedicated profile.
- Frame-time rows record run metadata (backend, GPU, resolution, preset, git SHA, host) and build profile; pre-metadata files still load.
- Run-harness hardened for unattended use: a cleaned run dir + `probe-run.json` manifest, so a hung or crashed run still produces a FAILing report.
- bevy_common_systems 0.19.1 -> 0.19.2: `GameEvent` gained public `name()`/`info()` read accessors for external observers.
- `docs/` wipes to only its README at a release (guard-enforced).

## [0.7.0] - 2026-07-18

### Gameplay & Flight

- RCS fine docking thrusters: hold SHIFT to translate along the ship's own axes under a ~2 u/s cap (no rotation) - a per-ship controller verb, withheld in the mainline.
- GOTO/STOP autopilot now settle their arrival on RCS, easing to a stop instead of pulsing on the spot.

### Combat & Weapons

- Turrets fire and aim every muzzle they have: twin-barrel PDCs throw two streams at once, sharing one magazine.
- Hostiles respect line of fire: hold fire (and torpedoes) when hard cover blocks the shot; intangible volumes and PDC-vs-torpedo exempt.
- Weapons auto-reload: a dry magazine refills on its own, so magazine size is a fire-pacing beat and finite ammo is on by default.
- Locking is no longer instant: a lock-on dwell (longer at range) you must hold the target through before it commits.

### Ships & Sections

- Enemy ships show battle damage: a destroyed hostile section reads burnt-black (no intermediate red on the enemy hull).

### Scenarios & Objectives

- Scenarios can declare a win/lose: new `Outcome` action shows a VICTORY/DEFEAT overlay with real buttons and freezes the sim behind it.
- **Broadside**, chapter two of the base storyline: a distress call, a two-corvette ambush, then screen a gunship's torpedoes - chained from Shakedown's victory.
- Broadside plays as two scenarios (checkpoint after the ambush; the gunship retries itself); invulnerable boulders anchor the big fights.
- Campaign + Ledger storytelling pass: fights announce themselves on an arrival
  grace, comms beats spaced on the scenario clock, closing lines moved into the
  banner.
- Scenario transitions got a middle gear: `NextScenario` gained a `delay` and Outcome banners an `auto_advance_secs`; lint warns on pairing an Outcome with a non-lingering switch.
- The Ledger chapter two rebuilt around fair fights (single lane, mook guns, a cover field) and split into two checkpointed acts.
- The Ledger finale's Auditor traded its top-tier turret for the light mook gun on both ending branches.
- Every combat scenario now flies real auto-reloading ammo (unlimited stays an authoring/testing option).
- Ships in scenario RON can author an `allegiance` (e.g. `Some(Neutral)` for bystanders).
- The Asteroid Field sandbox joined the outcome frame (Victory on arrival, Defeat + Retry on death).
- The ship-less Demo Scenario was removed; the example mod's arena is the worked hand-authored RON example now.

### Modding & Mod Portal

- Turret mounts are an arbitrary joint tree **(breaking)**: `root` + recursive
  `children` replace the fixed yaw/pitch/barrel fields; `fire_rate` is
  per-muzzle.
- Scenarios can tell time **(breaking)**: reserved `scenario_elapsed` variable (live unpaused seconds) readable from any filter; writing it is a lint error.
- `orbit_hold_secs` / `lock_refire_secs` are author-tunable per ship (default 5s; a non-positive value is a lint error).
- Mods can ship their own art: a `resources` list + `self://` paths that resolve against the mod's own folder.
- Asset paths always carry a scheme **(breaking)**: `self://`, `dep://<id>/`, `dep://base/`; the base game is a normal mod now and a bare path is an error.
- One `example` mod is the single copy-me tutorial (section overlay, new section, arena, shipped art, comms, Outcomes, menu backdrop).
- New `menu_backdrop` flag: the menu picks a flagged scenario at random; New Game moved to the base bundle's `new_game_scenario`.
- Two new menu backdrops: Waystation Traffic and Scrapyard Drift.
- New `StoryMessage` action: speaker-attributed dialog in a HUD comms panel.
- Broken mod content fails loud: reference errors give a FAILED TO START report; the backdrop rotation skips them.
- `content -- lint` lints every scenario for reference bugs (CI-enforced); `--target <mod>` scopes to one mod.
- **The Ledger**, the first campaign mod on the portal: a four-chapter salvage arc with a two-ending finale. Install from Mods > Explore online.
- Every world sound is content-owned: weapon/controller/thruster/crate sound fields and per-target `impact_sound`/`destroy_sound` are authorable refs; base sounds ship under `assets/base/sounds/`.

### Interface & HUD

- Comms chatter is readable: lines queue in arrival order, fade in, hold a dwell and yield; newly posted objectives flash gold.
- The diegetic ammo gauge shows reload as a dimmer sweep filling the pips back up.
- The pause menu gained a Retry button (offered only while a scenario is live).
- The Settings menu is real: a master volume slider, a Low/Medium/High graphics preset, and a keybind reference, remembered across restarts.

### Performance

- Low/Medium presets skip heavy visuals for weak machines: Low is spawn-less (no particle bursts), Medium keeps particles.
- Low also renders the world at ~70% internal resolution and upscales (HUD stays crisp); Medium/High untouched.

### Fixes

- The Rust Tally's side mounts now roll to seat against the spine and face outboard (firing arcs fixed, port/starboard ids un-swapped).
- The Ledger Auditor's torpedo bay comes out of the hull (flush on the bow); a new overlap lint catches the whole class at build time.
- Skybox `.meta` sidecars are honored for every asset (base and mod, shipped or downloaded), fixing the WebGL2 oversized-upload crash.
- Retry no longer blanks the objectives panel (the objectives HUD resets on teardown).
- A ship that loses its last section off the damage path no longer lingers as a 0-HP ghost (structural death backstop).
- Scenario `OnUpdate` handlers now freeze while the game is paused.

### Internals & Tooling

- Content tools are one CLI: `content -- <gen|lint|audit>` replaces the three former binaries.
- The content lint checks mount seating (a base face must seat against an occupied neighbor cell), at build time and in the in-game gate.
- The two 5s scenario-event windows now measure against `scenario_elapsed` (one place freezes and resets them on pause/teardown/retry).
- The balance audit learned acknowledgments (`balance_acks.ron`): intended drama acked with a reason + task; errors can't be acked, a stale ack fails CI.
- `content -- audit` grades each combat scenario's fairness sheet and fails CI on an armed hostile that spawns inside its own range of the player.
- Firing no longer spams an avian "no mass or inertia" warning (bullets carry an explicit angular inertia).
- Debug builds bind F12 to a screenshot saved to Downloads.

## [0.6.0] - 2026-07-16

### Scenarios & Objectives

- Scenarios picker on the main menu: two-pane overlay listing every base and mod-added scenario, with a details pane and Play button; scenarios gained optional `thumbnail` and `hidden` fields.
- New `SetSkybox` action swaps the skybox cubemap mid-scenario, deferred until the image loads so a bad path leaves the sky unchanged.

### Modding & Mod Portal

- Mod dependencies resolve end to end: installs auto-pull missing deps,
  enabling a mod enables its transitive deps, and merge order is
  dependency-respecting topological.
- Static mod portal now publishes on every deploy: validated, sha256-hashed bundles under `/mods/<id>/<version>/` with a generated `catalog.json` (first mod: Gauntlet Run).
- Local mod cache foundation: a `mods://` asset source, a RON installed index, and downloaded bundles that load and merge through the same pipeline as shipped ones.
- Portal client fetches `catalog.json` and installs/uninstalls over the wire on native and web, staged installs verified against size + sha256 and committed only once every file checks out.
- Explore online tab is real: browse the portal in-game and install/update/uninstall on native and web, with per-file progress, offline catalog fallback, and enabled-state-preserving updates.
- Mods menu is a two-pane Factorio-style screen: `Installed` | `Explore online` tabs over the scrollable list with per-row enable checkboxes and a details panel from bundle meta.
- Mods menu hides dev/tooling mods: `hidden: true` entries stay installed and code-enableable by id but drop out of the player list.
- **(breaking)** Mod metadata moved into each `*.bundle.ron` as a `meta` block; `assets/mods.catalog.ron` slimmed to a thin pointer list (catalog and out-of-tree bundle format break).

### Web & Platform

- Particle effects (muzzle flash, projectile trail, torpedo launch/detonation bursts) now render in the web build after moving from WebGL2 to WebGPU.
- Browsers without WebGPU get a clear "WebGPU required" message instead of a black canvas, plus a heads-up under the landing page's "Play in browser" button.

### Performance

- Modding event dispatch is indexed by event name (upstreamed to bevy-common-systems rev 4c81117): 17-24% faster under bursts of 500-5000 handlers, neutral at the realistic one-event-per-frame rate.
- Added a criterion benchmark for the scenario-dispatch hot path (`cargo bench
  -p nova_scenario --bench scenario_dispatch`); the measure-first gate is
  documented in its task.
- Sibling filter-key-interning and condition-eval-compile optimizations were measured and deferred: at realistic event rates their per-handler cost is noise, kept as documented insurance.

### Fixes

- Scenarios picker no longer crashes the renderer on a non-2D thumbnail: such thumbnails are skipped with a warning, and images mount only once loaded.
- Local mod-portal web testing no longer needs a cross-origin `?portal=` override: `scripts/preview-web.sh` serves the portal same-origin as the game, matching production.

### Internals & Tooling

- Screenshot Reel capture set no longer ships in the game assets: its scenario moved into the example that films it, so players and the web build stop downloading a capture tool.

## [0.5.2] - 2026-07-14

### Gameplay & Flight

- Enemies can be authored to ARRIVE instead of appearing: a ship with an
  `engage_delay` grace flies its patrol and holds fire until it is shot at or
  the grace ends.
- Gamepad bindings rounded out: ORBIT -> South, scenario-advance confirm -> DPadDown, and HUD cycle / pause / back-to-editor gained buttons.

### Web & Platform

- The site grew a full wiki (gameplay, ship sections, keybinds, world and meta pages), two new devlogs, and a tutorial trimmed to first-scenario onboarding.

### Fixes

- Thruster hum now attenuates with distance per ship, so another ship's or torpedo's burn no longer plays at full volume from anywhere (your own ship stays exempt).
- Scenario teardown no longer logs an "Entity despawned" command error when a
  ship despawns with autopilot engaged; pinned by regression tests.
- Debug inspector's window-camera placement fix moved upstream into bevy-common-systems (rev 4a743b2), deleting nova's local workaround.

### Internals & Tooling

- CI's example smoke suite is BLOCKING again: the GitHub-runner-only taffy panic is gone, so the 12-example suite gates every push.
- Examples are a testable curriculum: twelve numbered examples from controller
  PD through the boot flow, each self-driving with behavior assertions, all on
  the CI smoke list.
- Example smoke now fails on ANY logged command error, closing the gap where handled remove/despawn warnings (the stale-entity teardown race) sailed past the panic gate.
- Weapon test ranges fire again: the weapons safety had silently disarmed both, so their scripts raise the stance first, with new assertions pinning the fire -> hit chain.

## [0.5.1] - 2026-07-13

### Fixes

- Web build no longer quits with a fatal render validation error on New Game / editor Play: the target inset dropped its `view_formats` override (unsupported on WebGL2) for a plain sRGB target.
- Skybox cubemap's `.meta` loader settings now apply in the shipped app:
  `AssetMetaCheck::Never` had silently ignored them, resurrecting the
  oversized-upload race.

## [0.5.0] - 2026-07-13

### Gameplay & Flight

- Diegetic flight readouts replace the bottom-left status text: speed and engaged-mode chips beside the velocity sphere, an ORBIT radius spoke, and a nav-cyan tint while the autopilot flies.
- Keybind cluster is contextual: rows appear only while their verb can act; scenario-emphasized keys show early, pulsing gold.

### Combat & Weapons

- Deliberate radar locking replaces all passive targeting: hold CTRL to sweep
  and live-lock what you look at; locks stick until the target dies, leaves
  range or goes cold.
- Typed damage (Kinetic / AP / EMP / Explosive) against per-section resistance tables; each turret carries a loaded-ammo slot setting its rounds' type, with a color-coded ammo readout.
- Lock language is slot-colored: RED bracket = combat lock, WHITE = nav lock; relation tint and reticle pips retired, turrets hold the combat lock even during manual aim.
- Turret rounds curve through gravity wells, like ships and torpedoes.
- PDC retuned to point defense: per-hit damage 20 -> 4, so the stream chips targets down over a visible burst instead of one-shotting them.

### Ships & Sections

- Editor: placed sections show their bound key as a chip and can be clicked to rebind (keys or mouse buttons); the build panel scrolls.
- Editor play-test ship is now a passive target instead of an AI combatant.

### Scenarios & Objectives

- Shakedown Run: New Game starts a ~12-beat tutorial (burn, freelook, stop,
  salvage, GOTO, gravity coast, ORBIT, radar lock, live-fire rehearsal,
  scavenger fight).
- Objective conveyance: gold marker chip with live distance to the current target, salvage-crate glow and brackets, keybind emphasis pulses, completion chime and posting blip.
- Scenario primitives: nav beacons and salvage crates with authorable radar
  signatures, despawn-by-id, and new events and actions (OnOrbit, lock edges,
  SetSpeedCap, markers).

### Interface & HUD

- Target viewfinder: a corner inset renders a live magnified 3D view of the
  combat lock, with a red armed frame while hot and a ~2 s freeze-frame kill
  cam on death.
- Main menu (live ambient scene: an AI ship flying a thruster-driven orbit) and ESC pause menu; the game now boots into the menu (new `nova_menu` crate).
- HUD visibility levels: grave/tilde cycles ALL -> MINIMAL -> NONE.

### Web & Platform

- Web landing site (`web/`: TypeScript + Webpack + Tailwind); the Pages deploy serves it at the root with the game under `/play/`.

### Fixes

- Debug builds no longer crash when a scenario advances (the smoke assertion now covers only the boot load), and teardown no longer warns about despawned entities.
- Asteroid kills emit OnDestroyed under the scenario id so scripts can react (this had soft-locked the derelict beat).
- Target inset zooms combat bodies only (ships, torpedoes, asteroids), not beacons, and frames section-less bodies by collider bounds.
- Debug inspector stays on a window camera instead of leaking into render-to-texture cameras.
- HUD apparent-size elements (reticles, brackets) measure real colliders, not invisible trigger volumes.
- Turret bullets are sensor projectiles: same damage, no physical shove, expended on first contact.
- Many Shakedown playtest fixes: beacon trigger park points, orbit-hold
  completion, scavenger spawn timing and leash, invulnerable planetoids,
  objective text and sound pacing.
- F1 back-to-editor is sandbox-only; the debug ammo readout no longer lingers when debug mode is off.

## [0.4.1] - 2026-07-10

### Internals & Tooling

- release-flow: install the `x86_64-apple-darwin` std for the pinned nightly, fixing the macOS universal build.
- CI: one `--features debug` feature set across clippy/tests/examples (one Bevy build), cache saved on failure, windowed examples smoke as a separate non-blocking step.

## [0.4.0] - 2026-07-10

### Gameplay & Flight

- Flight-assist overhaul: assisted velocity-hold mode (WASDQE nudges, X brake latch, soft cap), Z direct Newtonian mode, RCS budget, FA/speed readout.
- Flight computer balances thrust through the live center of mass: differential throttle nulls burn torque, off-axis thrusters recruited for counter-torque.
- Mass-legible handling: turn rate derived from the torque budget and live inertia (stripped ships snap, heavy builds lumber); max_torque 100 -> 40.
- Chase camera: smoothing on all gameplay modes plus a burn push-back lean.

### Combat & Weapons

- Torpedo guidance: proportional navigation, angular lock-on aim-assist, arming gate, blast-radius visual, launch particle burst.
- Player targeting arc: signature auto-acquisition (550 m), focus dwell, per-section fine-lock with aim-snap and cycling, HUD lock markers and focus meter.
- Turret auto-aim with true intercept lead, fed by fine-locked section, else live structure, else camera ray.
- Faction/relation model (hostile/neutral/own) drives acquisition, projectile allegiance, and reticle tint.
- AI combat wave: behavior state machine (Idle/Patrol/Engage/Evade/Retreat),
  fire discipline, point-defense priority, standoff orbit/strafe, patrol
  routes, threat memory.
- Player lock range 2 km -> 20 km (AI sensor scan unchanged).

### Interface & HUD

- HUD substrate: screen-projected indicators (entity/point anchors, apparent-size sizing, clamp-to-edge arrows), turret lead pips, and a locked-target readout (range, closing speed, health).

### Audio & Visuals

- First audio: placeholder SFX (explosions, impacts, turret fire, torpedo launch, throttle-tracking thruster loop) with distance attenuation and throttling.
- Combat juice: trauma-model camera shake and expanding hit/impact flash rings, distance-attenuated and throttled.
- The SFX/juice listener is an explicit marker on the gameplay camera, not "any Camera3d".

### Fixes

- Skybox cubemap reinterpreted into a 6-layer array at load time; the raw 24576 px image exceeded smaller GPUs' texture limit and killed the app.
- Blast damage reaches every body overlapping the blast, not just one.
- Ships, asteroids and torpedoes interpolate between physics ticks (no camera twitch); the chase camera anchors on the live center of mass.
- Projectiles no longer collide with their shooter; shot-down torpedoes die whole and blast-free; destroyed asteroids no longer leave rigid-body husks.
- Section overkill is absorbed instead of propagated; a disabled controller stops torquing the hull.
- Bullet lead solved in the shooter's frame so a moving shooter's rounds land; the AI helm writes slewed absolute rotation commands.
- One hit plays one cue: audio/juice observers ignore propagation re-entry.
- Misc: editor preview controller made inert, turret resting position, one-frame origin snap on camera-mode switch.

### Internals & Tooling

- Example test ranges (`06_torpedo_range`, `08_turret_range`, `10_gameplay`,
  `11_com_range`) with live tuning sliders and a headless autopilot +
  screenshot smoke harness.
- CI workflow: fmt, clippy, and the workspace test suite (windowed examples under Xvfb) on every PR and push to master.
- Integrity, health, blast and mesh-slicer systems consumed from `bevy-common-systems` instead of in-tree copies; torpedo section split into its own module.

## [0.3.1] - 2026-07-07

### Audio & Visuals

- Post-processing camera component.

### Internals & Tooling

- **(breaking)** Upgrade to Bevy 0.19 (avian3d 0.7, bevy_rand 0.15, bevy_enhanced_input 0.26, rand 0.10); anything built against nova, including from-source mods, must move to the matching versions.
- `bevy_common_systems` externalized as a git dependency; vendored copy removed.
- Added `AGENTS.md` and a `docs/` folder (architecture, scenario system, sections, development, migration notes).

## [0.3.0] - 2025-11-29

### Combat & Weapons

- Torpedo bay section and blast damage.

### Ships & Sections

- Per-section health system.

### Scenarios & Objectives

- OnEnter/OnExit zone events.

### Audio & Visuals

- Improved directional and thruster shaders.

## [0.2.1] - 2025-11-15

### Modding & Mod Portal

- Modding documentation and examples; event system refactor.

## [0.2.0] - 2025-11-08

### Scenarios & Objectives

- Asteroids with procedural mesh and dynamic destruction.

### Modding & Mod Portal

- Game events and a queue system; scenario and modding capabilities.

## [0.1.0] - 2025-10-21

### Ships & Sections

- Basic spaceship sections.

### Scenarios & Objectives

- Editor and simulation scenes.

[unreleased]: https://github.com/alexjercan/nova-protocol/compare/v0.19.0...HEAD
[0.19.0]: https://github.com/alexjercan/nova-protocol/compare/v0.18.0...v0.19.0
[0.18.0]: https://github.com/alexjercan/nova-protocol/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/alexjercan/nova-protocol/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/alexjercan/nova-protocol/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/alexjercan/nova-protocol/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/alexjercan/nova-protocol/compare/v0.13.2...v0.14.0
[0.13.2]: https://github.com/alexjercan/nova-protocol/compare/v0.13.1...v0.13.2
[0.13.1]: https://github.com/alexjercan/nova-protocol/compare/v0.13.0...v0.13.1
[0.13.0]: https://github.com/alexjercan/nova-protocol/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/alexjercan/nova-protocol/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/alexjercan/nova-protocol/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/alexjercan/nova-protocol/compare/v0.9.1...v0.10.0
[0.9.1]: https://github.com/alexjercan/nova-protocol/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/alexjercan/nova-protocol/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/alexjercan/nova-protocol/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/alexjercan/nova-protocol/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/alexjercan/nova-protocol/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/alexjercan/nova-protocol/compare/v0.5.2...v0.6.0
[0.5.2]: https://github.com/alexjercan/nova-protocol/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/alexjercan/nova-protocol/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/alexjercan/nova-protocol/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/alexjercan/nova-protocol/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/alexjercan/nova-protocol/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/alexjercan/nova-protocol/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/alexjercan/nova-protocol/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/alexjercan/nova-protocol/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/alexjercan/nova-protocol/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/alexjercan/nova-protocol/releases/tag/v0.1.0
