# Soak drills

Autopilot runs that abuse the shipped app. Each one plays for at least
five minutes of real time, logs every frame, takes a census of the world once a
second, and fails when a position, velocity or health stops being finite or when
one of its own checks does not hold. Frame times are recorded and never
asserted.

Build the drills, then play them strictly one at a time:

```fish
nix develop --command cargo build --profile drill --features debug --examples
nix develop --command python3 scripts/run-drills.py run
python3 scripts/run-drills.py report --sort p99
```

`run` takes names to play only those, and skips a drill that already has a
result. It plays on a private Xvfb, so nothing opens on the desktop. Results go
to `target/drills/<name>/`: `frames.csv`, `census.csv`, `summary.json` and
`run.log`. For a before and after, keep the first set of binaries, play it with
`--bin DIR --out DIR`, and play the new set with another `--out`.

Before each drill the runner waits until no compiler runs and other programs use
fewer than three cores. Its result says how many they used beside the drill
(`cores_busy_beside`): do not compare a pair where that is high. `--patience SECS`
ends the wait after that long, for the checks and crashes of a drill and never
for its times.

The engine is `examples/shared/drill/mod.rs`. It refuses a drill whose acts add
up to less than 300 seconds.

| Drill | What it does |
|-|-|
| `drill_achievements` | Achievements earned by doing what each of them asks. |
| `drill_ai_panic` | Pilots whose world changes under every decision. |
| `drill_armor_range` | Each damage type on each hull and plating type. |
| `drill_asteroid_grinder` | Rocks driven into each other and kept there. |
| `drill_autopilot_minefield` | Autopilot legs through rocks that move. |
| `drill_autopilot_tour` | Every autopilot verb, over and over. |
| `drill_blast_chain` | Every hull that dies sets off the next one. |
| `drill_bullet_ocean` | More gun rounds in the air than any fight will hold. |
| `drill_canister_harvest` | Cargo canisters by the hundred, counted in and out. |
| `drill_capital_collapse` | One body of hundreds of sections, built and broken. |
| `drill_carve_angles` | The same spot shot straight on, slanted and grazing, and then pictures drawn in holes. |
| `drill_carve_orbit` | Gunships circle a rock and fire at it all the way round. |
| `drill_carve_swiss_cheese` | Rocks shot so full of separate holes that they are mostly hole. |
| `drill_carve_tumbling_rock` | Still guns on rocks that turn under them. |
| `drill_carve_tunnels` | Holes bored right through rocks, and rocks sawn in half with point defense guns. |
| `drill_command_fuzz` | Thousands of shell lines, good, half good and garbage. |
| `drill_comms_cinematics` | Radio lines, title cards, scenes and music cues, one by one, over each other, and cut short. |
| `drill_contraband_run` | Unmarked cores bought, carried past everybody and sold, at every station in reach. |
| `drill_core_miner` | Rocks mined down to nothing, into holds that fill up. |
| `drill_craft_ammo_war` | Rounds and torpedoes crafted, loaded and shot off. |
| `drill_craft_chain` | Ore crafted up through every level to finished goods. |
| `drill_custom_torpedo_swarm` | Mixed salvos from all sides at a ship that moves. |
| `drill_custom_torpedoes` | Torpedo designs no catalog has, one after another against the same guns. |
| `drill_derelict_graveyard` | 160 dead hulls and nothing else. |
| `drill_distress_calls` | The player calls for help, and answers those who do. |
| `drill_docking_frenzy` | Docks made and broken as fast as the game takes them. |
| `drill_editor_long_ship` | A ship of over 100 sections, built by hand. |
| `drill_editor_marathon` | The ship editor opened, built in, undone, played from and left, again and again. |
| `drill_editor_station` | A scenario with stations in it, made in the editor and played. |
| `drill_encounter_carousel` | The four encounters back to back, abandoned halfway and fired again. |
| `drill_engine_roar` | Every engine in the scene at full burn. |
| `drill_every_role` | Each of the six start roles started, undocked, flown and fought in turn. |
| `drill_faction_war` | The relations of a whole neighbourhood of civilizations driven up and down, and who shoots whom because of it. |
| `drill_far_lands` | A fight carried out to where the numbers run out. |
| `drill_field_repairs` | A hull mended in flight while it is shot at. |
| `drill_fleet_admiral` | As many ships under the player's flag as the game takes, ordered about and flown across sectors. |
| `drill_flight_school` | Every manual flight control, alone and together. |
| `drill_gravity_slalom` | A planet of every type, and what its pull does. |
| `drill_hire_crew` | Station workers hired as escorts, put to use and sent home, at one station after the other. |
| `drill_hoarder` | A hold a hundred times too full, long craft queues and a cloud of canisters, with the panes that list them open. |
| `drill_hud_everything` | Every element of the flight HUD, on and off again. |
| `drill_hud_swarm` | Signs for hundreds of bodies, each on its own body. |
| `drill_idle_forever` | Nothing at all, for seven minutes. |
| `drill_interface_tabs` | The TAB interface opened, cycled and closed at speed. |
| `drill_job_spam` | The job board refreshed, taken and dropped without pause. |
| `drill_jobs_combat` | Bounties, escorts and calls, done, failed and dropped. |
| `drill_jobs_delivery` | Goods brought, recovered and supplied for pay. |
| `drill_key_masher` | Every registered player action, in combinations nobody has fingers for. |
| `drill_knife_fight` | Ten ships in a space a hull or two wide. |
| `drill_knife_fight_capitals` | Warships broadside to broadside around a station. |
| `drill_light_show` | Every light the game will take, and then the switch. |
| `drill_load_churn` | One world saved, left and loaded again and again. |
| `drill_lock_ladder` | Every lock the radar gives, taken by the pilot's keys. |
| `drill_lock_roulette` | Two locks that never rest on one body. |
| `drill_lock_shadow` | The line of sight of the radar, broken and restored. |
| `drill_long_haul` | A saved New Game flown across forty sector faces. |
| `drill_long_snake` | A hundred sections bolted on one after another. |
| `drill_map_abuse` | The map zoomed, panned, re-layered and told to go everywhere, while the world under it moves. |
| `drill_map_waypoints` | Waypoints set on the Sectors view, flown, changed on the way and cleared, over many sectors. |
| `drill_market_crash` | Bulk trade with purses at zero and at the maximum. |
| `drill_menu_mash` | Every main menu screen opened, closed and clicked fast. |
| `drill_mine_the_belt` | A belt cut away without a pause. |
| `drill_mining_kinds` | Every kind of rock under the mining beams. |
| `drill_mod_toggle` | Mods switched on and off, in chains and against each other. |
| `drill_new_game_carousel` | Menu, New Game on a new seed, menu, without end. |
| `drill_objective_ladder` | Forty objectives in a chain, done and failed. |
| `drill_orbit_keeper` | Many ships that hold orbits at several radii. |
| `drill_overlap_spawn` | Tens of hulls spawned in one spot. |
| `drill_patrol_ring` | Four patrols on their rings, drawn off and let go. |
| `drill_pause_brawl` | A fight that is stopped and started all the time. |
| `drill_planet_pinball` | Gravity wells that overlap, and bodies thrown in. |
| `drill_point_defense_wall` | Rows of guns that decide for themselves. |
| `drill_railgun_range` | Both lances at growing ranges and target depths. |
| `drill_railgun_rock_core` | Lances against rocks with a hull hidden behind. |
| `drill_railgun_shredder` | Spinal lances that never stop raking. |
| `drill_ram_everything` | Hulls fired nose first into whatever is there. |
| `drill_rebind_keys` | Every key of the controls moved, tried and put back. |
| `drill_refit_frenzy` | The player's hull damaged, cut, rebuilt and added to without pause. |
| `drill_reinforcement_waves` | A brawl that is never allowed to end. |
| `drill_repair_yard` | A docked hull damaged and mended, section by section, again and again. |
| `drill_research_by_play` | Research paid for with packs the player crafts. |
| `drill_research_rush` | Research queued, cancelled, reordered and unlocked wholesale. |
| `drill_resize_storm` | The window resized without pause, to sizes no player would pick. |
| `drill_retry_loop` | The player destroyed and restarted, over and over. |
| `drill_rock_spawn_storm` | Every rock is new, and none stays. |
| `drill_role_goals` | The charter of each start role, from zero to met. |
| `drill_save_carved_belt` | Rocks of the open world shot, mined and sawn apart, then saved and loaded over and over. |
| `drill_save_hammer` | A saved world asked to save without pause. |
| `drill_save_mid_fight` | A fight saved with rounds in the air, loaded, and read against what it was. |
| `drill_save_slots` | Four saved worlds played side by side, each left and come back to in turn. |
| `drill_scenario_author` | A scenario written here, with every word it can use. |
| `drill_scenario_shuffle` | Every shipped scenario loaded for a few seconds, in shuffled order, some of them dropped while they load. |
| `drill_section_confetti` | A fleet that loses sections all the time. |
| `drill_section_shuffle` | Sections of every kind bolted on, taken off, moved and swapped, round after round. |
| `drill_sector_jitter` | One sector face crossed back and forth, then a corner. |
| `drill_settings_thrash` | Graphics, render scale, UI scale and volumes changed every few frames. |
| `drill_snake_snaps` | Long thin hulls broken in every way there is. |
| `drill_spin_to_win` | The player's hull turned faster than it can be drawn. |
| `drill_station_builder` | A station the player owns, built out, shot up, mended and stripped back. |
| `drill_station_owner` | Stations bought and run as a business. |
| `drill_station_siege` | Four stations under attack from all sides. |
| `drill_teleport_storm` | The player jumped to a new sector before the last one has streamed in. |
| `drill_thousand_rocks` | One thousand rocks and the guns that work through them. |
| `drill_thousand_rocks_flythrough` | A wing flown and fought through a field of a thousand rocks. |
| `drill_time_warp` | A fight whose clock is bent. |
| `drill_torpedo_monsoon` | Torpedoes from every side, all the time. |
| `drill_trade_arbitrage` | Buy low, sell high, and be refused in between. |
| `drill_trade_circuit` | A round of stations, with many goods dealt at each. |
| `drill_training_full` | Every lesson read, then the first mission and three practice levels won from the handbook. |
| `drill_turret_gallery` | Every turret and every round, on targets that stand, cross, and come and go. |
| `drill_ui_scale_tour` | Every screen at every UI scale, and nothing off it. |
| `drill_wing_orders` | Two escorts under every order a fleet knows. |
| `drill_wreck_salvage` | Twenty ships broken up, and the wrecks turned to parts. |
