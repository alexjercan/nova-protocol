# Base content catalog

This page lists the ids and assets shipped in the base game so your mod can reference them directly. Six registries are relevant to mod authors:

- **Section prototype ids** for `source = prototype(id = "<id>")` and ship blueprints.
- **Ship ids** for `design = prototype(id = "<id>")`, listed in [Ships](../ships/#base-ships).
- **Style ids** for `look = { style = "<id>" }`, start roles, and faction profiles.
- **Scenario ids** for `NextScenario` and campaigns.
- **UI theme ids** for `inherit:` in UI themes.
- **Base asset paths** for `dep://base/<path>`.

The base catalog is generated from Rust builders by `cargo run content gen` into `assets/base/**/*.nova` (items, sections, recipes, research, repairs, ships, stations, faction palettes, jobs, start roles, encounters, ship and station cargo, and global handlers) and `assets/base/**/*.content.nova` (presentations, styles, campaigns, lessons, UI themes, and music tracks). `content -- lint` validates your references against those generated files.

`base` is an implicit dependency of every mod. You can reference base ids and `dep://base/` assets without listing `base` in `meta.dependencies` (listing it explicitly is also allowed).

## Section prototypes

Lengths are in meters and speeds are in meters per second. The one exception is the ship build grid, where one cell is 10 m on a side. A section's `collider`, `link_points`, `position` in a ship's `sections` list, and thruster exhaust cone are authored in grid cells.

You can use a section prototype id in three ways:

1. Place it in a `ship` or `station` blueprint (`{ id = "plate_0", section = base/light_hull_section, pos = (0, 0, -5) }`).
2. Reference it in a scenario inline hull (`source = prototype(id = "<id>")`, with an optional `patch`).
3. Declare a `section` with the same id in your mod to replace that part everywhere. See [Ship sections for mods](../sections/).

Base section ids use lowercase snake_case in the form `<variant>_<kind>_section`. The nine section kinds are `hull`, `thruster`, `controller`, `turret`, `torpedo`, `railgun`, `docking`, `cargo_intake`, and `mining`.

<a id="core-sections-the-editor-palette"></a>
### Core section prototypes

| id | kind | display name | `integrity` | notes |
|---|---|---|---|---|
| `base/reinforced_hull_section` | Hull | Reinforced Hull Section | 200 | Standard reinforced structural hull cell. |
| `base/basic_thruster_section` | Thruster | Basic Thruster Section | 70 | Magnitude 1.0, 1×1 bell, one `-Z` mounting socket. Exhaust cone starts at `Z = 0.51` with radius 0.24 and exits `+Z`. |
| `base/vector_thruster_section` | Thruster | Vector Thruster Section | 480 | 3×3×2 collider and footprint, magnitude 9, nine `-Z` mounting sockets, one vectoring bell and plume. |
| `base/capital_thruster_section` | Thruster | Capital Thruster Section | 1250 | 5×5×3 collider and footprint, magnitude 75, 25 `-Z` mounting sockets, one capital bell and plume. |
| `base/basic_controller_section` | Controller | Basic Controller Section | 100 | Steering lag 0.5 s, max torque 9760.0. The ship's turn rate is derived from torque, inertia, and hull length. |
| `base/armoured_controller_section` | Controller | Armoured Controller Section | 160 | Armoured controller with steering lag 0.7 s, max torque 11000.0, and one `ArmorPlate` in its recipe. |
| `base/light_hull_section` | Hull | Light Hull Section | 60 | Lightweight hull cell. |
| `base/cargo_hull_section` | Hull | Cargo Hull Section | 200 | Same stats as `reinforced_hull_section`, with caged cargo appearance. |
| `base/tank_hull_section` | Hull | Tank Hull Section | 200 | Same stats as `reinforced_hull_section`, with a pressure tank in frame rails. |
| `base/truss_hull_section` | Hull | Truss Section | 120 | Open girder cell for station spokes and rings. Connects only on its two Z ends. |
| `base/capital_bulkhead_section` | Hull | Capital Bulkhead | 300 | Uses `density` 1.5 (1.5 t). Every other base section has `density` 1.0. |
| `base/solar_panel_section` | Hull | Solar Panel Section | 40 | 1×0.1×1 panel that connects only side to side along X. |
| `base/bent_truss_section` | Hull | Bent Truss Section | 60 | Buckled girder cell for derelict structures. Connects on its two Z ends. No recipe. |
| `base/cut_truss_section` | Hull | Cut Truss Section | 50 | Cut end of a girder. Connects only on its `+Z` end. No recipe. |
| `base/torn_solar_panel_section` | Hull | Torn Solar Panel Section | 20 | 1×0.1×1 solar panel with torn sheets. Connects side to side along X. No recipe. |
| `base/cut_solar_panel_section` | Hull | Cut Solar Panel Section | 15 | 1×0.1×1 broken end of a row of panels. Connects only on its `-X` side. No recipe. |
| `base/beacon_light_section` | Hull | Beacon Light Section | 30 | Amber warning light in a cage. Connects only on its `-Y` end. No recipe. |
| `base/work_light_section` | Hull | Work Light Section | 30 | Two floodlight heads on a mast. Faces `-Z`. Connects only on its `-Y` end. No recipe. |
| `base/light_bar_section` | Hull | Light Bar Section | 30 | 0.4×0.4×1 beam with amber lamps on all sides. Connects on its two Z ends. No recipe. |
| `base/direction_sign_section` | Hull | Direction Sign Section | 30 | Plate with lit arrows. Faces `-Z`, and the arrows point to `+Y`. Connects only on its `+Z` side. No recipe. |
| `base/mining_drill_section` | Hull | Mining Drill Section | 120 | Rock drill for looks. It does not mine. The bit points to `-Z`. Connects only on its `+Z` end. No recipe. |
| `base/robotic_arm_section` | Hull | Robotic Arm Section | 80 | 0.5×0.8×2 jointed arm with a three-finger hand, for looks. It does not move. Points to `-Z`. Connects only on its `+Z` end. No recipe. |
| `base/pump_section` | Hull | Pump Section | 80 | Pump on a pipe. Connects on its two Z ends. No recipe. |
| `base/work_rack_section` | Hull | Work Rack Section | 40 | Shelves with drums, gas bottles, and tools, clamped in place. Connects only on its `-Y` side. No recipe. |
| `base/pdc_kinetic_turret_section` | Turret | PDC Turret (Kinetic) | 130 | Gatling turret on a 0.5 mount box. Kinetic 4.0 damage per hit at 100 rounds/s, 500 ammo, refills +200 after 3 s idle. |
| `base/pdc_pierce_turret_section` | Turret | PDC Turret (Pierce) | 130 | Same 500-round gatling (+200 after 3 s idle) firing penetrators: Pierce 2.0 damage per hit to every section it passes through. |
| `base/pdc_twin_kinetic_turret_section` | Turret | Twin PDC Turret (Kinetic) | 130 | Two-barrel kinetic mount. Each barrel fires at half the gatling rate for the same combined fire rate and ammo draw. |
| `base/pdc_twin_pierce_turret_section` | Turret | Twin PDC Turret (Pierce) | 130 | Two-barrel pierce mount. Fires penetrators across two offset streams at the same combined rate. |
| `base/torpedo_section` | Torpedo | Torpedo Bay (Serpent) | 100 | Blast 750 damage over 300 m radius, 10 HP ordnance, 6 ammo (+1 after 10 s idle). Fires weaving Serpent torpedoes (110 m/s² acceleration, 11.5 s of fuel at full thrust). |
| `base/lance_torpedo_section` | Torpedo | Torpedo Bay (Lance) | 100 | Same 6-round bay (+1 after 10 s idle) and warhead, firing straight-running Lance torpedoes (125 m/s² acceleration, 11.5 s of fuel at full thrust). |
| `base/dart_torpedo_section` | Torpedo | Torpedo Bay (Dart) | 100 | Same 6-round bay (+1 after 10 s idle) and warhead, firing straight-running Dart torpedoes (140 m/s² acceleration, 11.5 s of fuel at full thrust). Recipe requires one `ArmorPlate`. |
| `base/railgun_lance_section` | Railgun | Railgun Lance | 180 | Fixed spinal railgun aimed with the hull. 1.5 s charge, Pierce 300 per layer up to 1800 slug power, 15,000 m/s slug for 1.2 s, 10 m rake radius, 45 recoil, 1 round with 12 s reload. |
| `base/heavy_railgun_section` | Railgun | Heavy Lance | 180 | Fixed spinal railgun with 2 s charge and Pierce 450 per layer up to 2700 slug power. Same slug speed, rake, recoil, and 12 s reload. |
| `base/docking_port_section` | Docking | Docking Port Section | 90 | Sealed docking port. Engages within 10 m gap, 15 deg alignment, and 5 m/s closing speed. Sleeve extends 5 m visually once docked. Crewed base hulls carry one on the port side, and the Patrol Picket and Line Warship carry a second on the starboard side. |
| `base/wide_docking_port_section` | Docking | Wide-Gate Docking Port Section | 110 | Docking port with wider tolerances: 15 m gap, 25 deg alignment, 8 m/s closing speed, and 8 deg/s spin. |
| `base/cargo_intake_section` | Cargo intake | Cargo Intake Section | 90 | 3×2×1 cargo intake on its `-Z` face. Pulls matching canisters within 120 m at 8 m/s, opens its door, and takes fitting items at any speed across a 1 m deep trigger in front of its 22.2×15.3 m opening. Jettisoned canisters eject at 3 m/s. Carried on the Mining Tug, Salvage Hauler, and Line Warship. |
| `base/wide_intake_section` | Cargo intake | Wide Intake Section | 120 | Same 3×2×1 intake with longer pull and a wider trigger: pulls canisters within 160 m at 10 m/s, opens its door within 60 m, and takes items across a 1.5 m deep trigger over a 28×18 m opening. |
| `base/mining_beam_section` | Mining | Mining Beam Section | 90 | 1×1×1 emitter behind sliding doors on its `-Z` face. While its `input_mapping` key is held, it cuts a 1.5-cell sphere from the nearest asteroid within 100 m once per second without a target lock. Carried on the Mining Tug bow boom. |
| `base/long_mining_beam_section` | Mining | Long Mining Beam Section | 110 | Longer, faster mining emitter: cuts a 1.5-cell sphere within 160 m every 0.8 s. |

Every base prototype sets its [damage effects](../sections/#damage-effects) by kind: Hull uses `([Cracks])` (the default, omitted in files), Controller, Turret, Torpedo, Railgun, Docking, Cargo intake, and Mining use `([Cracks, Sparks])`, and Thruster uses `([Cracks, Sparks, Plume])`.

<a id="cladding-not-a-prototype"></a>
### Cladding (derived at spawn)

A ship's outer cladding is derived automatically from its section structure when the ship or station spawns. Cladding has no prototype id and is not saved separately.

Each cladding plate has its own health and mass, breaks off when destroyed, and leaves the hull section behind it exposed. Cladding is derived from unit-cell grid sections; custom modelled parts from a mod are not on that lattice.

The appearance of cladding is controlled by a [skin style](../styles/), which does have an id.

### Skin styles

| id | description |
|---|---|
| `base/industrial` | Exposed services, corrugation, radiators, and safety-yellow edge bands. |
| `base/armoured` | Flat plate, edge belts, and sensor blisters. |
| `base/civilian` | Pale satin plates, cobalt stripe, and lit cabin windows. |
| `base/salvage` | Rusted plates, mismatched patches, weld seams, a drum, and a whip antenna. |
| `base/scrap` | Dark red-brown plates, steel patches, chains, armour tiles, and tally marks built from `base/salvage` and `base/armoured` fixtures. Used on the Raider. |
| `base/patrol` | Slate plates, cobalt stripe, belt, sensor blister, and red beacons built from `base/armoured`, `base/civilian`, and `base/station` fixtures. Used on the Patrol Picket. |
| `base/station` | Pale habitat plating with navigation red, antennas, lit windows, radiators, beacons, hatches, and approach chevrons. Used on the ring station. |

Ship and station blueprints do not name a style. Set a style in a spawn's `look = { style = "base/industrial" }`, in a start role, or in a faction profile role. Declaring a `style` with a base id replaces that style everywhere, and a new id adds a new style. See [Ship skin styles](../styles/).

Open-world ships use the style named by their faction profile role (`base/civilian`, `base/industrial`, `base/salvage`, `base/armoured`, and `base/station` in base profiles). Override a base style id to restyle those ships. Open World will not start if a faction profile names an undefined style.

<a id="modelled-ship-parts-not-base-content"></a>
### Modelled ship parts

The base game does not ship per-craft custom part meshes. Every base ship is built from the generic section prototypes above on the build grid and wrapped in derived cladding.

A mod that adds custom modelled ships declares its own section prototypes and ships its own `.glb` meshes under `gltf/parts/`. Turret mounts are also not separate prototypes: a ship mounts `base/pdc_kinetic_turret_section` on a hull face and can apply a `patch = { integrity = 60 }` for lighter craft.

## Scenario ids

These ids can be targeted by `next_scenario(scenario_id = ...)`, a `campaign` member list, and the Scenarios picker. Only scenarios with [`role = chapter`](../scenarios/#roles) appear in the Scenarios picker; menu backdrops and practice levels stay hidden from the picker but can still be launched by id.

| id | display name | in picker | description |
|---|---|---|---|
| `base/open_world` | Open World | no | New Game start (`world = generated(seed = none, bounds = none, extent = unbounded, interface = [..])`). Spawns the chosen [start role](../start-roles/)'s ship via `spawn_start_role`, docked at the allied station nearest the origin. |
| `base/main_01_wake_up` | Cold start | yes | Wake up on a damaged ship and fly it out of an asteroid belt. |
| `base/main_02_scrapyard` | Spare parts | yes | Repair your ship and salvage supplies while using rocks as cover from the yard sentries. |
| `base/main_03_first_contact` | Close call | yes | Slip past a raider patrol, rebuild your ship at a station, and escape. |
| `base/menu_waystation` | Waystation Traffic | no | Menu backdrop: hauler convoy with a 150 s rotation limit. |
| `base/menu_gauntlet` | Torpedo Gauntlet | no | Menu backdrop: point-defense stand that ends when the defending ship is destroyed. |
| `base/menu_weave` | Asteroid Weave | no | Menu backdrop: waypoint flight through an asteroid belt with a 150 s rotation limit. |
| `base/menu_duel` | Duel Cycle | no | Menu backdrop: ship duel ended by a siege torpedo. |

The base bundle also ships 51 practice levels, each opened from the Practice button of its corresponding [lesson](../lessons/):

| id | display name | what the player does |
|---|---|---|
| `base/practice_camera` | Camera | Turn the ship, look around with Free Look, and use combat mode. |
| `base/practice_thrusters` | Thrusters | Fly a course of three beacons with the thruster and nothing else. |
| `base/practice_stop` | STOP | Use STOP to brake, then park at three bays. |
| `base/practice_goto` | GOTO | Lock a place that is far away and let the ship fly there. |
| `base/practice_orbit` | ORBIT | Fly close to a planet and orbit around it. |
| `base/practice_roll` | Roll | Roll a wide ship to fit through three narrow slots. |
| `base/practice_rcs` | RCS | Move a long tug through a cargo rack. There is no room to turn. |
| `base/practice_match` | Match speed | Match the speed of a ship that leaves, then of one that comes from the other way. |
| `base/practice_cancel` | Cancel autopilot | Start a GOTO to a faraway relay and cancel it on the way. |
| `base/practice_dock` | Docking | Dock with a supply ship, then undock. |
| `base/practice_helm` | HELM | Dock with a ship that cannot fly and tow it to the repair yard. |
| `base/practice_cut` | Mining ore | Bring a mining tug close to a rock and hold the beam on it. |
| `base/practice_pickup` | Picking up | Collect three loose canisters with the cargo intake of a mining tug. |
| `base/practice_ores` | Asteroid ore types | Find the ice and the carbon among four rocks, and pick up both. |
| `base/practice_fire` | First shots | Enter combat mode and destroy three drones. |
| `base/practice_lock` | Lock and shoot | Get a combat lock on a moving barge and let the turrets lead it. |
| `base/practice_radar` | Big and small | Lock a warship from far away, then fly closer to lock a small buoy beside it. |
| `base/practice_neutral` | Watch your fire | Destroy two raider drones and leave the freighter between them alone. |
| `base/practice_turrets` | Blind spots | One gun on the back of a hauler, and a target it cannot see. |
| `base/practice_reload` | Reloading | A gun with a short magazine: shoot, wait, shoot again. |
| `base/practice_duel` | Your first fight | Fight one light raider that shoots back. |
| `base/practice_damage` | Kinetic and Pierce | Compare Kinetic and Pierce rounds on two targets. |
| `base/practice_parts` | Pick a part | Lock and destroy a turret on a hijacked ship. |
| `base/practice_cover` | Hide behind a rock | Use rocks as cover while crossing the platform's firing line. |
| `base/practice_torpedo` | Torpedoes | Give a torpedo room to arm before it reaches a wreck. |
| `base/practice_warheads` | Serpent and Lance | Use a Lance for a direct strike and Serpents against point defense. |
| `base/practice_hands_off` | Point defense | Use point defense to stop incoming torpedoes. |
| `base/practice_railgun` | Railgun | Aim a railgun with the whole ship, then hit two targets with one slug. |
| `base/practice_collapse` | When a ship comes apart | Neutralize an uncrewed ship before destroying its hull. |
| `base/practice_heavy` | Heavy ships | Deliver a heavy ship with one thruster. |
| `base/practice_long` | Long ships | Fly a 400-meter ship to three gates. |
| `base/practice_test_flight` | Test flight | Test how a new ship speeds up, stops and turns. |
| `base/practice_map` | Flying from the Map | The radar is off. Find the Daisy on the Map and fly to it. |
| `base/practice_visit` | Visiting a station | Fly to a station, find a free port, and dock. |
| `base/practice_delivery` | Your first job | Accept a job at a station and hand in your cargo for credits. |
| `base/practice_jettison` | Jettison | Jettison stone ore from your cargo hold while keeping your rations. |
| `base/practice_loot` | Looting a wreck | Dock with a derelict freighter and transfer its cargo to your ship. |
| `base/practice_strip` | Taking a wreck apart | Dock with an empty wreck and strip sections from its hull. |
| `base/practice_market` | Buying and selling | Dock at a station, sell your iron plates, and buy an item. |
| `base/practice_craft` | Making things | Craft a medkit from water ice and carbon ore in your cargo hold. |
| `base/practice_repair` | Fixing your ship | Take damage from an old sentry, then repair your ship. |
| `base/practice_rebind` | A key for your gun | Give a gun a key, then fire it with that key. |
| `base/practice_refit` | Adding a part at a station | Put a second docking port on your ship at a station. |
| `base/practice_rescue` | Call SOS | A torpedo destroys all your thrusters. Call for rescue. |
| `base/practice_research` | Your first research | Start a research and keep flying while it runs. |
| `base/practice_refurbish` | A ship for free | Refurbish a dead freighter and keep it. |
| `base/practice_hire` | Hiring a ship | Hire one of a station's ships to fly with you. |
| `base/practice_orders` | Fleet orders | Tell a hired ship to wait, then call it back. |
| `base/practice_owner` | Buying a station | Dock with a station and buy it. |
| `base/practice_production` | Putting a station to work | Buy a station and choose what it makes. |
| `base/practice_peace` | Ceasefire | The faction ahead is your Enemy. Pay for a ceasefire, then fly to its station. |

The base bundle defines the campaign in `assets/base/campaigns/base.content.nova`:

| id | header | chapters |
|---|---|---|
| `main` | The Long Way Home | `base/main_01_wake_up`, `base/main_02_scrapyard`, `base/main_03_first_contact` |

A campaign groups chapters in order under a header on the Scenarios screen while each chapter remains launchable on its own. A mod can add new campaigns or replace `main` by reusing its id. See [Campaigns](../campaigns/).

`*.nova` files hold gameplay declarations (listed in [Mod files](../mod-files/#content-files)). `*.content.nova` files hold `section_presentation`, `asteroid_presentation`, `ship_presentation`, `station_presentation`, `style`, `campaign`, `lesson`, `ui_theme`, and `music_track` declarations. Base songs are listed in [Mod files](../mod-files/#music-tracks), research fields in [Research for mods](../research/#the-research-declaration), and the base tree in the [Research wiki](../../wiki/research/#the-base-tree). Factions, impact audio, comms channels, and generated hull tables are engine-owned. Base ship ids are in [Ships](../ships/#base-ships), start role ids in [Start roles](../start-roles/#base-start-roles), style ids [above](#skin-styles), and theme ids [below](#ui-theme-ids).

`new_game_scenario = "base/open_world"` and `training_scenario = "base/main_01_wake_up"` in `assets/base/base.bundle.nova` are base-owned. If another mod declares either field, the game logs a warning and ignores it.

Asteroid selection is also base-owned. `rock_designs.default` sets the editor's stock asteroid. `rock_designs.natural` is an ordered list of entries, each with a `design` id, positive `weight`, non-negative `boost`, `influence`, and `belt_weight`. Open World picks from this list with weight `weight + boost * a * b`, where `DryMaterial` uses material density and `1 - volatiles`, `QuietVolatiles` uses volatiles and `1 - human activity`, and `VolatileMaterial` uses volatiles and material density. Editor range belts use `belt_weight`.

Each asteroid design id must resolve to a compiled `.nova` asteroid. Look presets do not restrict pool membership, and multiple designs can share a preset. A mod can add designs for explicit spawns or override a selected base design under normal overlay rules. Another mod's own `rock_designs` selection block is ignored.

## UI theme ids

Both base UI themes are root themes that a custom [UI theme](../ui-themes/) can inherit from or replace by reusing the id:

| id | display name | description |
|---|---|---|
| `base/phosphor` | Phosphor | Default terminal style with flat phosphor-on-black fills, square corners, block-meter sliders, and bare tags. |
| `base/hardware` | Hardware | Moulded casing style with gradient faces, drop shadows, amber selection, 2 px corners, solid slider fills, and chip tags. |

If a player's selected theme stops resolving (for example, when they disable the mod that provided it), the game falls back to `base/phosphor`.

<a id="assets-what-depbase-can-reach"></a>
## Base asset paths (`dep://base/`)

`dep://base/<path>` resolves to `assets/base/<path>` when `<path>` is listed in the base bundle's `resources`. An undeclared path is a lint and merge error. A gltf scene label such as `#Scene0` is stripped before the membership check, so `dep://base/gltf/hull-01.glb#Scene0` is valid.

Every declared audio file (`wav`, `ogg`, `oga`, `spx`, `flac`, `mp3`) is decoded and checked during lint. An unreadable or silent audio file is a lint error.

The Mod Editor reads the declared resource lists from installed bundles and provides a file picker for images, sounds, and models, adding `#Scene0` automatically for meshes and flagging missing `dep://` paths.

### Meshes (39 glb)

All meshes use the `#Scene0` scene label.

Thruster bells:

- `gltf/shell_bell.glb`, `gltf/shell_vector.glb`, `gltf/shell_capital.glb`

Generated section parts (`scripts/gen-section-parts.py`):

- `gltf/hull_personnel.glb`, `gltf/hull_cargo.glb`, `gltf/hull_tank.glb` — reinforced, cargo, and tank hull cells
- `gltf/hull_truss.glb`, `gltf/hull_solar_panel.glb` — open truss frame and solar panel
- `gltf/hull_truss_bent.glb`, `gltf/hull_truss_cut.glb`, `gltf/hull_solar_panel_torn.glb`, `gltf/hull_solar_panel_cut.glb` — broken truss and solar panel parts for derelict structures
- `gltf/light_beacon.glb`, `gltf/light_work.glb`, `gltf/light_bar.glb`, `gltf/sign_direction.glb` — warning light, floodlights, light bar, and direction sign
- `gltf/work_drill.glb`, `gltf/work_arm.glb`, `gltf/work_pump.glb`, `gltf/work_rack.glb` — drill, robotic arm, pump, and work rack
- `gltf/core_wires.glb` — controller core
- `gltf/pdc_gatling_yaw.glb`, `gltf/pdc_gatling_pitch.glb`, `gltf/pdc_gatling_barrel.glb` — gatling PDC joint meshes
- `gltf/pdc_twin_yaw.glb`, `gltf/pdc_twin_pitch.glb`, `gltf/pdc_twin_barrel.glb` — twin PDC joint meshes
- `gltf/pdc_housing.glb` — PDC stow housing with animatable `stow_lid_*` nodes
- `gltf/bay_tube.glb` — two-cell torpedo bay with animatable `door_petal_*` iris nodes
- `gltf/railgun_lance.glb` — three-cell spinal railgun with animatable `charge_bolt` node
- `gltf/dock_flush.glb` — docking port with animatable `dock_tube` sleeve
- `gltf/intake_accordion_3x2x1.glb` — cargo intake with animatable `intake_slat_*` door nodes
- `gltf/cargo_canister_cuboid.glb` — cargo canister
- `gltf/mining_beam_compact.glb` — mining beam with animatable `stow_lid_*` doors and `beam_tip`

Legacy first-pass meshes kept in the bundle so older references still resolve (no base section uses them): `gltf/hull-01.glb`, `gltf/turret-yaw-01.glb`, `gltf/turret-pitch-01.glb`, `gltf/turret-barrel-01.glb`, `gltf/torpedo-bay-01.glb`.

Base does not ship per-craft part meshes or cladding meshes. Cladding is generated at run time from the ship's structure (see [Cladding](#cladding-not-a-prototype)).

### Greebles (60 glb)

Decoration meshes placed by base [styles](../styles/) live under `dep://base/gltf/greebles/` and follow `<kit>_<piece>.glb`: `armoured_*` (10), `civilian_*` (12), `industrial_*` (14), `salvage_*` (14), `station_*` (6), plus four magenta `placeholder_*` meshes not used by any base style. They are generated from JSON recipes (`scripts/gen-greebles.py`, `scripts/greeble-recipes/`).

<a id="sounds-41-wav"></a>
### Sounds (47 wav)

All under `dep://base/sounds/`: `ammo_dry.wav`, `bay_door.wav`, `cargo_eject.wav`, `destroy_rock.wav`, `destroy_ship.wav`, `dock_clamp.wav`, `dock_release.wav`, `dry_fire.wav`, `explosion.wav`, `impact.wav`, `impact_explosive.wav`, `impact_pierce.wav`, `impact_rock.wav`, `kill_confirm.wav`, `lock_off.wav`, `lock_on.wav`, `mining_door_close.wav`, `mining_door_open.wav`, `mining_pulse.wav`, `pdc_stow_close.wav`, `pdc_stow_open.wav`, `pdc_twin_fire.wav`, `radar_deny.wav`, `radar_retarget.wav`, `railgun_charge.wav`, `railgun_fire.wav`, `railgun_impact.wav`, `railgun_reload.wav`, `rcs_loop.wav`, `safety_on.wav`, `salvage_pickup.wav`, `ship_alert.wav`, `ship_scan.wav`, `station_hack.wav`, `thruster_capital_loop.wav`, `thruster_loop.wav`, `thruster_vector_loop.wav`, `torpedo_closing.wav`, `torpedo_detonate.wav`, `torpedo_dud.wav`, `torpedo_ignite.wav`, `torpedo_intercept.wav`, `torpedo_launch.wav`, `torpedo_rack.wav`, `turret_fire.wav`, `warn_hull.wav`, `warn_lock.wav`.

UI sounds such as menu clicks and objective chimes are engine assets and cannot be referenced with `dep://base/`.

<a id="images-7"></a>
### Images

- `textures/cubemap.png` — default skybox used by the training range.
- `textures/cubemap_alt.png` — alternate skybox used by `SetSkybox` and the editor sandbox.
- `textures/asteroid.png` — asteroid surface texture.
- `thumbnails/*.png` — scenario picker thumbnails.
- `banner.png` — base mod banner.
- `portraits/*.png` — portraits for [`NarrativeCue`](../actions/#narrativecue): `player.png`, `range-control.png`, `adler.png`, `wick.png`, `ines.png`, `marlow.png`, `sade.png`, `jonah.png`, `leila.png`, `tomas.png`, `rina.png`, `samir.png`, `nadia.png`, and `elena.png`. Any mod can reuse these portraits or ship its own.

Skybox `.png.meta` sidecar files load alongside their image and are not listed in `resources`. Copy `assets/mods/example/textures/nebula.png.meta` when authoring a custom skybox. `array_layout: Some(RowCount(rows: 6))` slices the vertical strip into six cube layers before GPU upload. `asset_usage: ("MAIN_WORLD | RENDER_WORLD")` keeps decoded pixels in main memory as well as GPU memory. Without a `.png.meta` sidecar, the image uploads as one tall 2D texture, and 4096 px faces stack to 24576 px, which exceeds the 16384 px texture limit on smaller GPUs.

## The overlay rule

A mod overrides a base gameplay declaration by declaring the same `base/<name>` id and kind in `.nova`. The override replaces the entire declaration, so include every field you want to keep. A new id in your own namespace adds a new entry. See [Mod files](../mod-files/#overlay-behavior) (`compile_world` in `crates/nova_lang`, run by `crates/nova_assets/src/merge.rs`).

A `*.content.nova` declaration (presentation, style, campaign, lesson, UI theme, or music track) with a base id replaces that entire declaration. Presentations resolve in dependency order (`crates/nova_assets/src/merge/overrides.rs`).

## See the source

The Rust builders for base content live under `crates/nova_authoring/src/base_content/`:

- `sections/` — section prototypes (`hull`, `controller`, `thruster`, `turret`, `torpedo_bay`, `railgun`, `docking_port`, `cargo_intake`, `mining_beam`), generated into `assets/base/sections/base.nova` and `assets/base/sections/base.content.nova`.
- `styles.rs` — skin styles.
- `ships/` — ship blueprints.
- `scenarios/` — training chapters and menu backdrops, generated into `assets/base/scenarios/*.nova`.
- `lessons/` — in-game lessons, one module per chapter.
- `start_roles.rs` — New Game start roles, generated into `assets/base/roles/base.nova`.
- `items.rs` — item catalog, generated into `assets/base/items/base.nova`.
- `events.rs` — global handlers, generated into `assets/base/events/base.nova`.
- Recipes, research tree, Hull pane repair, and repair kit generate into `assets/base/{recipes,research,repairs}/base.nova`.
- The two base UI themes are defined in `crates/nova_ui/src/theme/base.rs`.

If this page and the generated files disagree, the generated files are authoritative (`content_parity` checks them against the builders).
