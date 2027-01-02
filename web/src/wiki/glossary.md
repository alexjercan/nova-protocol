# Glossary

Short definitions for terms and units used across the wiki, grouped by topic.

## Units

- **m / km:** Distance units. Distances below 1 km appear in meters (m) and distances above 1 km appear in kilometers (km) on the HUD and interface.
- **m/s:** Speed in meters per second, used for ship speed and target closing speed.
- **World unit:** One build grid cell equals 10 m. All distances shown in the game, wiki, and `.nova` files are in meters.
- **HP:** Hit points, the measure of a ship section's [integrity](#ships) and a torpedo's health. A section breaks off at 0 HP.

## Flight

- **Newtonian flight:** Ships keep their momentum in space and do not slow down automatically. Turning the ship does not change your direction of travel; fire thrusters in the opposite direction or press **STOP** to brake. See [Flight and autopilot](../flight-autopilot/).
- **Prograde / retrograde:** Prograde is your direction of travel; retrograde is the opposite direction.
- **Burn:** Firing forward thrusters by holding <kbd>W</kbd> or <kbd>Space</kbd>. See [Manual flight](../flight-autopilot/#manual-flight).
- **GOTO / ORBIT / STOP:** Autopilot modes that fly your ship using its real controller and thrusters. GOTO flies to your travel lock and stops at standoff distance; ORBIT maintains a circular orbit around the dominant gravity well; STOP brakes to a halt. See [Autopilot modes](../flight-autopilot/#the-autopilot-flies-the-hull).
- **MATCH:** <kbd>Shift</kbd> + <kbd>X</kbd>. Matches your travel lock's velocity using RCS without turning the ship, ending at 0.5 m/s relative speed or less.
- **Arrival envelope:** The speed limit GOTO uses so your ship always has enough room to flip and brake before reaching standoff distance.
- **Flip:** Turning retrograde before braking. Autopilot starts the flip early to account for turn time.
- **Predicted path:** The cyan line showing the path GOTO or STOP will fly, including obstacle detours.
- **Standoff:** The clearance GOTO leaves at rest. The default is 500 m from a solid target's surface. Beacons have zero standoff.
- **RCS:** Reaction-control thrusters for fine docking movement without rotation. Hold <kbd>Shift</kbd> and use the mouse and scroll wheel. See [RCS docking thrusters](../flight-autopilot/#rcs-fine-docking-thrusters).
- **DOCK:** Clamps your ship's docking port to a travel-locked ship or station port. Both hulls fly as one pair until you undock with <kbd>D</kbd>. See [Docking port](../sections/docking/).
- **Center of mass:** The balance point through which the flight computer balances thrust. Moves automatically as sections are added or destroyed. See [Balancing thrust](../sections/thruster/#balancing-thrust-through-the-hull).
- **Gravity well:** Created only by planets and authored gravity anchors. Pulls ships, asteroids, and projectiles. See [Gravity wells](../gravity-wells/).
- **Sphere of influence:** The outer distance where a [gravity well](../gravity-wells/#sphere-of-influence) fades to zero.
- **Dominant well:** The strongest gravity well at your ship's position, used by ORBIT and STOP. See [Dominant gravity well](../gravity-wells/#the-dominant-well).
- **Hysteresis:** A small margin that prevents locks, fine-lock sections, and dominant gravity wells from flickering at their boundaries.

## Ships

- **Section:** One modular block of a ship: hull, controller, thruster, turret, torpedo bay, railgun, docking port, cargo intake, or mining beam. See [Ship sections](../sections/).
- **Integrity (HP):** Remaining hit points of a section or ship. A section at 0 HP breaks off. See [Health and repair](../health-repair/) and the [ship section catalog](../sections/#the-catalog-at-a-glance).
- **Cell:** One 10 m cube of the ship build grid (1 t at base density; 1.5 t for a Capital Bulkhead).
- **Hull section:** Structural block that connects other ship sections. See [Hull](../sections/hull/).
- **Controller:** Flight computer section that turns the ship, runs autopilot, and runs automatic point defense. See [Controller](../sections/controller/).
- **Socket:** Attachment face on a section where another section can mount. See [Thruster](../sections/thruster/).
- **Variant:** A specific model of a section kind listed in the [ship section catalog](../sections/#the-catalog-at-a-glance).
- **Cladding:** Decorative armor plates and fixtures mounted over hull sections. Cladding breaks off when destroyed and does not block blast pressure. See [What damage looks like](../ships/#what-damage-looks-like).
- **Structural depth:** How far an explosive blast penetrates into a ship. Surviving sections stop the blast; destroyed sections pass 65% through. See [Torpedo bay](../sections/torpedo-bay/#what-a-warhead-does-to-a-hull).
- **Wreck:** A disconnected hull piece or a neutralized/derelict ship with no working crew. See [Ships and damage](../ships/#taking-a-ship-apart).
- **Neutralized:** A ship that combat damage left with no working weapon and no working thruster. Enemy ships stay out of combat permanently; your own ship can return to combat after rebuilding lost sections or calling SOS.
- **Material:** A refined item (such as iron plate, graphite, or steel) used to craft ship parts. See [Material](../items/#category-material).
- **Recipe unlock:** A research node required before a ship or station can craft a recipe. See [How crafting works](../items/#how-crafting-works).
- **Consumable:** An inventory item you activate with **Use** (in the base game, the Repair kit). See [Repair a damaged section](../health-repair/#repair-a-damaged-section).

## Targeting

- **Radar sweep:** Holding <kbd>Ctrl</kbd> to scan the object at the center of your screen. See [How to acquire a target lock](../targeting-radar/#holding-to-sweep).
- **Lock-on dwell:** The short hold time required to complete a target lock (0.6 s to 1.5 s by distance).
- **Travel lock / combat lock:** White brackets for GOTO, MATCH, and DOCK (outside combat mode); red reticle for weapons and fine-lock (in combat mode). See [Travel lock and combat lock](../targeting-radar/#stances-and-slots).
- **Combat mode:** The mode for aiming your turrets while you hold the right mouse button. The key is named **Raise Weapons** in the settings.
- **Fine-lock:** Focusing a combat lock onto a specific [ship section](../sections/). See [Section fine-lock](../targeting-radar/#per-section-fine-lock).
- **Hot weapons:** Weapons that are ready to fire because you are in combat mode or have a combat lock.
- **Weapons safety:** Prevents accidental firing while you are outside combat mode and have no combat lock.
- **Lock range:** Maximum distance at which radar can acquire a target based on its radar signature. See [Radar lock ranges](../targeting-radar/#lock-ranges).
- **Clearing locks:** Tapping <kbd>Ctrl</kbd> briefly to drop locks in stages. See [Clear a target lock](../targeting-radar/#clearing-locks).

## Combat

- **Range (reach):** Distance a projectile can travel before expiry. PDC rounds reach 2 km and railgun slugs reach 18 km. Torpedo range depends on launch velocity and motor burn. See [Weapon range](../combat-weapons/#three-reaches).
- **Closing speed:** Rate at which shooter and target converge along the shot's path; scales Kinetic damage and Pierce depth. See [Closing speed](../combat-weapons/#closing-speed).
- **Cover:** Solid asteroids or planets blocking projectiles and radar line of sight. A cloud blocks only the radar. See [Cover and line of fire](../combat-weapons/#cover-line-of-fire).
- **Kinetic / Pierce:** Bullet damage types. Kinetic deals higher single-hit damage and stops at the first surviving section; Pierce damages every section it passes through until its power budget ends. See [Damage types](../combat-weapons/#damage-types).
- **Explosive:** Torpedo blast damage radiating from detonation.
- **Power:** Penetration budget of a Pierce round (1,800 on a Railgun Lance slug). See [Turret](../sections/turret/#how-far-a-round-travels).
- **Intercept lead:** Aiming ahead of a moving target based on its velocity and acceleration. See [Turret](../sections/turret/#aiming-with-lead).
- **Barrel discipline:** Locked and autopilot turret fire waits for the barrel to align with the aim point. See [Turret](../sections/turret/#barrel-discipline).
- **Blind cone:** The area more than 10 degrees below a turret's base that it cannot aim into. See [Turret](../sections/turret/#what-it-can-bear-on).
- **Point defense:** Automatic turret fire against incoming torpedoes. See [Point defense](../combat-weapons/#point-defense).
- **Saturation:** Launching more torpedoes at one side of a ship than its turrets can intercept.
- **Magazine:** Ammo held inside a weapon that refills automatically from ship cargo after a pause in firing. See [Magazines](../combat-weapons/#magazines).
- **Serpent / Lance / Dart / Breaker:** [Torpedo](../sections/torpedo-bay/#the-two-run-ins) types. Serpent weaves to evade point defense, Lance flies straight and fast, Dart is the fastest base torpedo, and Breaker is a heavy siege warhead used in menu backdrops.
- **Weave:** The Serpent torpedo's corkscrew flight path.
- **Arming gate:** Short delay after launch before a torpedo's guidance and fuze activate.
- **Fuze:** Proximity trigger that detonates a torpedo about 30 m from the target's surface. See [Torpedo bay](../sections/torpedo-bay/#how-a-torpedo-runs-in).
- **Blast:** Expanding explosive pressure wave from a torpedo warhead.
- **Iris:** Six-petal door on a torpedo bay that opens when launching.
- **Railgun:** Fixed forward [weapon](../sections/railgun/) aimed by turning the ship, firing a 15,000 m/s penetrating slug after a 1.5 s charge.
- **Charge:** 1.5 s railgun wind-up after pressing fire. See [Railgun](../sections/railgun/#committing-the-shot).
- **Bore sight:** Blue [HUD](../hud/#bore-sight) aim line showing a railgun slug's path and predicted section kills.
- **Corridor / rake:** The three-cell-wide damage tunnel cut by a railgun slug. See [Railgun](../sections/railgun/#what-one-shot-takes-out).
- **Recoil:** Backward force applied at the railgun muzzle when firing. See [Railgun](../sections/railgun/#the-recoil).
- **Carve / crater:** Real geometric holes cut into asteroids by weapons or mining beams. See [Asteroids](../asteroids/) and [Shooting asteroids](../combat-weapons/#shooting-rock).

## Interface

- **HUD:** Heads-up display showing the speed readout, velocity indicator, locks, and contextual alerts. See [HUD](../hud/).
- **Diegetic:** World-integrated UI instruments that reflect your ship's real physical state.
- **Velocity indicator:** 3D indicator around your ship showing your direction of travel. Blue is manual flight, cyan is autopilot, and violet is RCS. See [Flight readouts](../hud/#flight-readouts).
- **Viewfinder:** Corner magnified view of your locked target showing name, status, distance, and closing speed. See [Target viewfinder](../hud/#target-viewfinder).
- **Team indicators:** Colored triangles above other ships in view (green Ally, red Enemy, grey Neutral). See [Team indicators](../hud/#allegiance-markers).
- **Keybind ribbon:** Row at the bottom of the screen that shows the current controls. See [Keybind ribbon](../hud/#keybind-dock).
- **Interface:** The <kbd>Tab</kbd> full-screen panel (Map, Hull, Inventory, Jobs, Ships, Stations, Production, Research, Factions, Comms). Respects the **World in Tab** setting (`Runs` or `Stops`). See [Interface](../interface/).
- **NOVA COMMANDS:** The <kbd>;</kbd> command console for inspection, settings, flight log, and cheats. See [Commands](../commands/).
- **Comms:** Dialogue box and Comms tab showing scenario messages and objectives. See [Comms and objectives](../hud/#comms-and-objectives).

## World

- **Allegiance:** Combat side (`Player`, `Enemy`, or `Neutral`). See [Factions](../factions/).
- **Raider:** Enemy combat ship. See [Turret](../sections/turret/#variants).
- **Scenario:** A playable world with placed objects and scripted objectives. See [Scenarios](../scenarios/).
- **Objective:** Current goal. It comes up as gold text in a message and stays in the Comms tab.
- **Cold start:** The first chapter of [The Long Way Home](../scenarios/#the-long-way-home). WICK teaches basic flight, travel locks, and GOTO.
- **Cloud:** Dust or gas that you fly through. It hides everything behind it from radar. See [Line of sight and cover](../targeting-radar/#line-of-sight).
- **Asteroid (rock):** Movable, carvable space body that provides cover and ore; does not create a gravity well. See [Asteroids](../asteroids/).
- **Seed:** Number that determines Open World generation. See [World generation](../world-generation/).
- **Base price:** Reference value of an item in credits before station market pricing. See [Items and recipes](../items/).
- **Research node:** Unlock or bonus funded with research packs. See [Research Tree](../research-nodes/).
