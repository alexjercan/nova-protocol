# Architecture

> New to the codebase? Start with the [Project tour](project-tour.md) for a
> faster orientation, then come back here for the detail.

Nova Protocol is a 3D space shooter built on **Bevy 0.20** with **avian3d** physics.
It is a Cargo workspace: the root `nova-protocol` crate is a thin shell and all the
real code lives under `crates/`.

## Crate map

| Crate           | Responsibility |
|-----------------|----------------|
| `nova-protocol` (root) | `src/main.rs` = clap CLI + entrypoint. `src/lib.rs` re-exports `nova_core`. Runnable examples in `examples/`. |
| `nova_core`     | Thin wiring only: `AppBuilder` assembles every plugin (window/log/asset setup, status UI). No gameplay logic. |
| `nova_achievements` | The achievement catalog (31 `AchievementType`s), the career counts, the gameplay triggers that award them, the `achievements.ron` / localStorage record and the unlock `HudNotice`. Awards only in a `GameMode::NewGame` run and never under a harness env. The `steam` feature mirrors the record to Steam: startup unions both ways, an unlock pushes once. `nova_menu` adds the plugin, earns its write direction and draws the screen. |
| `nova_menu`     | Main menu (owns the `MainMenu` state UI: New Game / Load / Lessons / Scenarios / Sandbox / Achievements / Mods / Settings / Exit) and the ESC pause overlay. Buttons write `GameMode` and hand off to `Playing`. New Game first opens the two-step world setup modal (`world_setup`): a name and a seed drawn from the game's entropy, then a start role picked from `GameStartRoles`; on the desktop build Create first makes the world's folder under `WorldsRoot`, then inserts `WorldSaveSession` and `OpenWorldSession` and hands off. The Load screen (`load_screen`) lists every folder under `WorldsRoot` and resumes the one picked through the same handoff, marking a refused world INVALID on its row and tagging the refusal kind in its details (the reason goes to the log). Its Delete arms a Cancel and a danger Confirm first, then calls `delete_world`, which removes only the files the game writes and refuses a locked, linked or foreign-file folder, and re-reads the list. `save_status` keeps a top-right readout of the open session's last save, and `leave` holds Back to Main Menu, Exit and the window's close button on a leave save, with an overlay offering Try again or Leave without saving on a failed write; the pause Retry in a saved world, and the Defeat the open world shows on the player's death, instead load the last save from disk, writing nothing. After a death the session is spent: a way out writes nothing and waits only for a write in flight, and a spent session is dropped when `Playing` exits; a write still in flight then runs to its end and holds the world's lock until it does. None of this runs on the web build or without a `WorldSaveSession`. The Settings modal (audio volume, graphics preset, UI theme, and the Controls tab that REBINDS every action in `nova_input`, one binding group at a time) is shared by both entry points. Persistence is NOT the menu's: `settings_store` owns `SettingsStorePlugin`, which `nova_core` adds to every app, and it reads the same cross-platform store (RON file / localStorage), keybind overrides included. The two directions are split: every app READS, and only an app that builds the settings panel calls `allow_settings_saves` and earns the write direction. What the player has LEARNED is a second file beside it, `training_store`: opening a lesson reads it, and only a scenario Victory that a lesson's `proven_by` names completes it. Same root, same access split, separate file - deleting `settings.ron` to fix your audio must not erase your progress. |
| `nova_editor`   | The Mod Editor: the Mod Hub, the scene, the block script and the asset benches (`NovaEditorPlugin`). Comes up on entering `Playing`, only in `GameMode::Sandbox`. |
| `nova_gameplay` | The shared gameplay layer under the ship: `integrity/` (health, the two damage readings `erosion` and `carve`, and the debris a carve leaves in `spew`/`chunk`), `damage`, `gravity` (gravity wells), `markers` (the entity markers the ship tags with and this layer reads), `math`, `button_cue` (the press cue and hover tick every button plays), `juice`, `shake`, `settings` (`GraphicsBudget` with its `GraphicsQuality` presets + apply systems, and the harness mute it resolves for `nova_sound`), `bounds` (the collider subtree walks, and `cue_body`/`body_middle`, the body a cue is grouped with and plays from), `clock` (the open world's play-time `WorldClock`), `mesh` (the procedural `TriangleMeshBuilder`, plus the `SignedField` an asteroid is meshed from and carved in - nothing here takes a finished mesh apart), `transform`, `relations`, `beacon`, `objectives` (the `GameObjectives` list, its panel and the conveyance tags), `lifetime` (`TempEntity`/`DespawnEntity`), `cooldown`, `plugin`. Also owns `GameStates`, `PauseStates`, and the `GameMode` resource, wires `nova_sound`'s world freeze to the frozen `PauseStates`, and keeps `SoundListenerAnchor` on the player's ship. Knows nothing about a ship. |
| `nova_sound`    | The audio engine every voice in the game goes through, a leaf over bevy and the rodio decoder bevy plays through: `category` for the one `SoundCategoryType` table (bus, level, reach, voice count, repeat interval, loop priority and loop dB range of every kind of sound) and the distance fade, `play` for the `PlaySound` one-shot and the `SoundLoop` component (the repeat interval and voice count hold per sound and `ChildOf` root, and a `SoundGroupBoundary` such as a sector root stops that walk), `listener` for where the game is heard from (the player's ship marked `SoundListenerAnchor`, else the camera, facing with the camera), `bus` for the Effects, Interface and Music sliders and their dB taper, `master` for `MasterVolume` and the `HarnessMute` output mask, `loudness` for the clip loudness every `AudioSource` is measured to as it loads (BS.1770 on the clip looped to 4 s, streamed through the decoder on the `AsyncComputeTaskPool`, stored as a gain to -23 LUFS in `SoundLoudness`; a voice waits until its clip is measured; `content lint` runs the same measure and refuses an undecodable or silent sound file), `spatial` for the stereo placement (one `SpatialListener` fixed at the origin, and every emitter parked on its bearing in the camera's frame around it), `voice` for the one playback path, the loop release (a `SoundLoop` whose owner writes zero intensity ramps to silence within `LOOP_RELEASE_SECONDS`, 0.12 s; removing the component cuts it), the loop cap and the `SoundFreeze` hook, `music` for the `MusicDeck` (one track at a time on the Music bus: `play` crossfades with at most two voices live, `stop`, `duck`; `status` reports `Ended` from the sink and `NoOutput` with no audio device, and then holds; its voices ignore the one-shot rules and the freeze), `registry` for the `SoundBank`. The deck plays what `nova_scenario::music` asks; it picks no song itself. Interface cues are the `Ui` rows of the same table: no caller passes a gain. It knows no game state: `nova_gameplay` runs `pause_world_voices`/`resume_world_voices` on the frozen `PauseStates` and `stop_world_voices` (Effect voices and loops only) when `Playing` ends, and inserts the resolved `HarnessMute`. `AppBuilder` adds `NovaSoundPlugin` after the assets and before gameplay. |
| `nova_ship`     | The ship and how it is flown: `sections/` (the modular hull, its ammo, and the authored damage looks in `damage_effects`/`damage_cracks`/`damage_sparks`/`damage_plume`), `input/` (player rigs, the AI pilot and gunner, radar targeting with deliberate lock-on, and the flight and camera action DEFAULTS it registers into `nova_input`), `flight/` (the diegetic controller, its autopilot verbs, the AI helm orders, and the RCS puffs a push throws in `rcs_puff`; the `Dock` helm order flies a free port of an AI hull onto a free station port as `AutopilotAction::DockApproach`, only along a corridor one hull shape cast found clear, and the order's `DockingConnectionRequest` captures it; at an orbiting station the approach reads the station's tidal pull, not the whole pull, routes leg A around each field body's forecast path relative to the station (a close planet becomes the ring of its orbit) through searched corners, one or two, held in the station's frame, and refuses a corridor where a body's own colliders, moved along such a path, meet the hull's swept corridor; a hull that starts inside such a path flies out of it under the GOTO arrival law before it routes; leg A flies on the drive and the final close on the RCS, so the magazine lasts against the tidal pull, while a waiting hull and the last 2 u to the entry trim on the RCS; the corridor is cast again on each 1 s forecast refresh, and an approach with no clear corridor holds and casts again, refusing `NoSafeDockPath` after 300 s held in all; inside the corridor the hull holds the velocity of the station's point under it, so a spinning station's port is led by its mean spin over the last forecast refresh; one DOCK approach per station flies at a time, an armed one, else one not holding for a clear corridor, else the longest engaged, and the others hold the station's velocity clear of every forecast path; `nova_world_base` station visits install the order; the `Mine` helm order flies an AI hull to its rock under GOTO with a 20 m standoff, then holds it on the RCS beside the rock, matching the rock's velocity and closing the beam's gap along the ray to the rock's centre, and holds its mining beams on the rock once the beam is aimed and the rock is in reach; it completes on that first held tick and keeps the helm until cancelled, while `nova_scenario` cuts the ore straight into the AI hull's cargo, and it fails a hull with no live beam, computer or engine), `camera/` (the chase-camera controller and the chase/skybox/post/WASD rigs under it), `physics/` (the PD attitude controller) and `ship_audio/` (the soundtrack those five produce). Depends on `nova_gameplay` and never the reverse; `NovaShipPlugin` owns the `SpaceshipSystems` brackets and `nova_core` adds it after `NovaGameplayPlugin`. |
| `nova_wfc`      | Generated hulls: a function from a section catalog and a code-owned `WfcPlan` to a `ShipDesign`, with no `App` and no systems in it. Owns the plan types too (`WfcGrid`, `WfcVacuum`, `WfcKeel`, `WfcPart`), because which sections one generator may reach for is generator policy and not mod content. `TileSet::build` reads the plan against the catalog and builds tiles only for parts `nova_ship::cell_grid_fit` accepts, each read at the 24 cube rotations through `nova_ship::oriented_part`, `hull()` collapses one seed, and every hull is put through the game's own content lint before it is handed back. Each caller builds its own plan from `WfcPlan::standard_hull` and its own UI rows: `nova_editor`'s Generate verb, and the `wfc_*` examples. |
| `nova_hud`      | The flight HUD: one module per widget (crosshairs, target inset, ammo readout, flight status, objective markers, the dialogue box, the keybind dock, the screen-indicator projection they all share). Reads gameplay state and never drives it, so the dependency runs `nova_hud -> nova_gameplay`. `nova_core` adds `NovaHudPlugin` unconditionally, headless runs included - the widgets register their keybindings in `build`, so a gate took those bindings out of the registry. The crate places `NovaHudSystems` between the section and camera sets itself. |
| `nova_command`  | The game command language and the `NOVA COMMANDS` terminal model, with no UI in it: the terminal (`terminal`: prompt, scrollback, completion), the matcher and typo suggestions (`shell`), and the curated catalog, parser and `CommandChannel` (`commands`). |
| `nova_interface` | The TAB interface and the `;` modal. `pane` opens the full-screen interface over the flight with a `map` pane (schematic local space, contacts, GOTO) and a `ship` pane (schematic player ship, repair, rebind, mates); `viewer` is the orbit camera both run on. `terminal` is the retained CRT modal: the casing and shader, the terminal nodes, the keyboard and pointer systems, the one back-out owner for both surfaces, and the flight-log model. `observe` reads back what the shown pane last drew (Jobs, Inventory, Hull, Ships, Stations, Production, Research and Factions in full, and the Map's pick detail and foot) as plain structs for the process channel's player view. A PEER of the flight HUD, not one of its widgets: `nova_core` adds it, and nothing in `nova_hud` reaches into it (it reads `NovaHudAssets` and `NovaHudSystems`, so it sits ABOVE `nova_hud`). |
| `nova_console`  | The command shell's dispatcher: the executor behind the CRT's `cmd>` prompt and the channel's `command` lane. `nova_command` owns the LANGUAGE (catalog metadata, parser, `CommandChannel`) and stays a leaf; this crate owns the half that touches the world - inspection, the flight log, the persisted settings, and the armed cheats. It sits ABOVE `nova_menu` on purpose: a `graphics` or `volume` command writes the very resources the settings screen owns, and one of them has to be downstream. |
| `nova_scenario` | Scenario/modding engine: `events`, `filters`, `actions`, `variables`, `world`, `loader` (installs `ActiveEngineRules` per run; only session-seeded generated scenarios add the `world` rules and spawn dispatched `GlobalEventHandlers`; `SpentGlobalHandlers` skips world `once` handlers already spent), `objects/`, `lint/` (the scenario half of the `content -- lint` checks), `render_scale` (the Low-preset resolution lever: scenario view into a reduced offscreen target, upscaled to the window), `music` (the `MusicTrack` catalog `GameMusicTracks`, the pure context rule `music_context` with the `MusicMood` threat and combat hysteresis, and `MusicDirectorPlugin`: one `direct_music` system in `MusicSystems` (Update) that samples the player's ship, runs `MusicDirector::tick` and hands its cues to `nova_sound`'s `MusicDeck`; the `PlayMusic`/`StopMusic` actions write `ScenarioMusic`, which the scenario teardown clears on an unload and on a load over a live scenario). See [Scenario engine](scenario-system.md). |
| `nova_world`    | The streamed open world's mechanism. It names no content: the four `ShipRoleType` roles live in `nova_gameplay`'s `market` module, and `CivilizationId` (with its seeded `name` and per-aspect `stream`) in its `civilization` module beside `RelationType` and the player's saved `CivilizationRelations`, because pricing, the hire and sale rules and the save read them below this crate; `nova_world_base`'s `relation` module moves the table and writes each civilization's effective relation as the `Allegiance` of its live bodies, and the seeded Enemy edges with its neighbours as their `CivilizationHostility` (also in `civilization`), which `ship_hostility` in `relations` reads so two bodies of hostile civilizations fight whatever their sides. The play-time `WorldClock` lives in `nova_gameplay`'s `clock` module for the same reason - the Jobs pane reads it for a job offer's remaining time; this crate only advances it (`NovaWorldPlugin`'s `Observe` stage), resets it with the frozen ledger, and re-exports it. `AppBuilder` does not add it directly: the game gets `NovaWorldPlugin<NovaLayeredWorld>` through `nova_world_base`. Examples that bring their own game plugins install their own generator - the playable `world_sectors`, `world_features` and `world_clusters`, and the `system_world_sectors` correctness range; the two field pictures (`world_field_slices`, `world_field_clouds`) sample `nova_world_base`'s environment fields directly, and `world_civilizations` paints its civilization field; none of the three streams anything. Nor does the playable `world_sector_inspector`: it prepares one cell at a time with `prepare_sector` and spawns it with `materialize_sector`, with no `WorldObserver`, handing it a bodiless observer point two cell edges past the cell's centre on every axis, so no ship is ever held wherever the free camera stands. An explicit `WorldConfig<G>` (there is no `Default` - a seed, a cell edge and a generator are named or nothing streams) names the `SectorGenerator` TYPE the plugin is generic over; one app installs exactly one. The generator fills a cell from its coordinate alone and returns a BODY-ONLY `SectorManifest` - rocks, planetoids, ships, stations and loose canisters - and `validate_manifest` turns it into the private-field `SectorDescription` that preparation and materialization accept. Each record is its `SectorObjectId`, its placement and the whole scenario spawn config: an `AsteroidConfig`, a `PlanetConfig`, a `SpaceshipConfig` or a `StationConfig` that carries its whole `StationDesign` inline (validation refuses a `Prototype` source); a ship's rotation, clearance, condition, civilization and role sit beside its config, and a station's rotation, clearance and civilization beside its config. A station record is refused when its spawn names another design or shares its cluster stem with another station of the cell, and its hull meets every inline ship design rule. The core enforces materialization contracts only: the requested cell, finite geometry, unique ids prefixed with the cell's slug, shipped asteroid kinds, `PlanetConfig::validate`, a ship rotation that is a finite unit quaternion, a declared ship clearance that is positive and at most `SECTOR_SHIP_CLEARANCE_MAX` (400 m), an inline ship design with sections, unique section ids, prototype references only and finite section poses, every body's clearance sphere wholly inside its cell, no two bodies overlapping, finite `MetersPerSecond3` initial velocities for rocks and ships, a pinned silhouette `seed` on every rock, a rock lock-signature override that `AsteroidConfig::validate_lock_signature` accepts, a stated side on every ship (`allegiance` is `Some`), an inline design and never a catalog one, an asset path and never a runtime handle for a rock's texture and destroy sound and for every design presentation sound, and a controller that is not a player and not an AI on a derelict; an AI route has finite waypoints, one stop per waypoint, each stop and the leash a finite positive number, and a finite engage delay. The canonical description prints a ship's rotation sign-normalized, so `q` and `-q` describe one sector, and prints its civilization, role, design integrity, design presentation and each section's prototype patch through `Debug`, so a non-finite value never prints as `None`. It sets no body count limit; density belongs to the generator. A fresh sector can place a loose canister with a fixed pose, velocity and rolled contents. Its placement id is for validation. Materialization mints the same runtime id that any saved canister uses. Visited sectors preserve the result in their frozen records. Its shared primitives are stateless: `WorldGeometry::require_owning_edge` takes the generator's own placement inset, and `bodies_clear` takes the generator's own margin (the core check passes zero). Where each object stands, its inset, spacing, retries and ids belong to the generator. The uniform baseline lives in the examples' world fixture with its own inset, margin and body count, beside the clustered generator, whose asteroid-rich, rock-only, planet-heavy, derelict-only and low-rock groups are decided on a global lattice from three environment fields and owned body by body by the cell each centre falls in, so a group crosses cell faces. It lays out its hulls through `nova_world_base`'s `plan_ship` from the ship parts of the loaded catalog. `streaming` runs the lifetime in seven ordered `NovaWorldSystems` stages (`Cleanup`, `Observe`, `Request`, `Collect`, `Materialize`, `Adopt`, `Retire`) around ONE live scenario, clearing every cell and every frozen record when the scenario or the config changes, preparing cells off the frame and spawning them through `nova_scenario`'s own object factories. Before a cell's root spawns, every ship's inline design is resolved strictly against the loaded `GameSections`, and any resolver error panics with `SectorFault::InvalidShipDesign`, because the spawn's own resolver skips a broken section. Every mobile rock and ship spawns with its manifest velocity in meters per second, converted at the engine boundary. Every ship spawns from its record's `spawn` config, with its `inventory` in its cargo and its `credits` as its balance, named `<civilization> <role>` or `<civilization> derelict, former <role>`, with a `HullIdentity` (its `CivilizationId` and role; a station's is `Station`) beside the name. Readouts - the selected map contact, the lock lines, the Inventory Target, the Ships Where, the dock notice and `ship` - show `ContactName`, `<civilization> / <Role>`, from that identity and never parse the name; a rename or a station buy removes the identity, and a thaw restores it from the cell's regenerated entry while the body still carries its generated name; a station job's body takes it from its standing posting and its poster's civilization while it carries the name the accept gave it; an encounter's body has no saved civilization and reads its name; a distant map blip shows only its minted contact code, and the map lists no contact before its code is minted. The crew policy is the generator's: `nova_world_base` gives an intact ship an AI crew flying its civilization's own allegiance (Enemy, Player or Neutral) with every system live, on a leash, an Enemy crew holding fire through its `engage_delay` grace, and gives a derelict no controller, the Neutral side and `lootable: true`. An AI crew flies the record's waypoint loop, holding at each stop before the next leg, and chases no farther than its leash. Materialization adds `DerelictShipMarker` to a derelict, so its hull and docking ports stay live, every other section spawns inactive and `detect_neutralized` never neutralizes it; its `lootable` flag gives it `LootableShipMarker`, so a docked ship may Take its stock or its whole credit balance. A ship whose clearance sphere the `WorldObserver`'s body (its `IntegrityEnvelope`, or zero without one) overlaps is held as a `PendingSectorShip` child of the cell's root and spawned unchanged by `materialize_pending_bodies` once the observer is clear; a station held the same way is a `PendingSectorStation`; retiring the cell freezes it with the rest. A generated station spawns through `station_scenario_object` under its cell's root with its typed id, freezes as a `Station` record and thaws from it. `Adopt` moves every persistent body - rock, ship, canister, severed wreck, owed ore - under the root of the cell it stands in now, unless that root is retiring; the `WorldObserver`, the player's fleet (`PlayerFleetMarker`) and authored objects stay top-level. A fleet escort travels with the observer, never freezes into a cell, and is saved in the player's record; a neutralized escort leaves the fleet and its cell adopts the wreck. A body that leaves the window into a cell nobody holds live, and every persistent body of a retiring root, freezes into `FrozenSectors`: typed records from each owner crate's `freeze_*` (mined field and owed ore, surviving sections with health, ammunition and plates, cargo, credits, AI progress, canister id and contents). A body mid-sever, mid-collapse or mid-destruction stays live until it settles, and its retiring root stays live beside it; one unsettled for more than 600 advancing frames panics with its name, entity, cell and reason. Nothing frozen is simulated, and transients outside the window despawn. `WorldClock` counts the seconds of unpaused play while a world is armed: a body freezes with its reading, a thawed body carries `ThawedAfter` (the play time it stood frozen) for its owner's catch-up rule, `Cleanup` resets it with the records and a save carries it. A revisited cell thaws its record and regenerates only its planetoids; a never-generated cell spawns its generated bodies beside the bodies that arrived in it. A plain hull with an id docked at a station with an id freezes inside the station's record as a `FrozenDockedShip` with its ports, helm and joint frames, and a thaw docks it again through `restore_docking_connection`, not a new capture; a Load refuses a docked record whose ports its hulls lack or that shares a station port. Any other docked ship, a duplicate id or an unknown root child panics. Every root is scenario-SCOPED, so unloading the session takes the world with it, and no streamed entity is scenario-ADDRESSABLE. Invalid content refuses with a `SectorFault` instead of materializing a partial cell. |
| `nova_world_base` | The base game's open world over `nova_world`: the complete concrete `NovaLayeredWorld` generator and the stable ids the world and its `base/open_world` bootstrap share. The generator reads three independent global environment fields (material density, volatiles, human activity) and decides, at each node of a 50 km lattice jittered by up to 10 km, one asteroid-rich, rock-only, planet-heavy or derelict-field cluster or none, each reaching at most 9 km from its anchor. A planet-heavy cluster stands two to four worlds at the corners of a pair, a triangle or a tetrahedron, their bodies kept `CLEARANCE_MARGIN` apart while their wells may overlap; a derelict field holds rocks around its hulls. A cell replays every node whose cluster can reach it and owns each body whose centre it holds, so a cluster crosses faces and every cell agrees about it. A cell resolves every cluster's planetoids, then its rocks, then its hulls, then its station, then that station's traffic. The cell of a living station also plans the station's roster (`station_roster` in `nova_gameplay::station_fleet`: 1 + floor(3a) miners, 1 + floor(2a) traders and 1 + floor(2a) patrols at advancement a) in a 2 km band from past the station, by the largest planned hull's clearance and `CLEARANCE_MARGIN` (`station_worker_distance`), after every other body, so no other body moves; a worker belongs to its station's civilization, needs no companion, is skipped like any hull and also past its cluster's extent, and takes a patrol like any intact ship. Each placed worker carries a `StationAssignment` in its manifest entry, its freeze record and the save, and a load refuses one whose station or mining site the manifest lacks: miner k mines the k-th nearest placed rock of its station's cluster, and a miner with no rock, every trader and every patrol fly `Idle`, which station visits treat as free traffic. `station_fleet::drive_worker_runs` flies each Mine run of a settled worker at a settled, living station through helm orders only: a `Mine` order on its site, a `Dock` order home once its cargo is full, the site is gone with cargo aboard or the worker is under fire, an unload of every stack the station's cargo has room for (one `StationDelivered` per item), and a release after 10 s docked. A failed leg waits 30 s of play; a gone site turns the run `Idle`; a station that dies or is neutralized drops the assignment, and so does a bought one whose books do not name the worker. A worker frozen away from home keeps only its cargo and assignment and takes its next leg from them on thaw; nothing of a living station is simulated off screen. A station the player owns keeps `station_ledger::StationLedgers` books instead (saved with the world, settled on read, on thaw in whole `settle_step_seconds` steps and each frame while live, so a live batch lands when its duration ends): free production slots (one at the open, more bought with `BuySlot` at the engine rule `STATION_ECONOMY.slot_prices_cr`, each running one recipe from the one cargo, the first slot first), a target list its traders sell over and buy up to and never trade an item off, and per-worker records whose run fee (`job_fee_cr`, a share of the hull price) the station balance pays at each run start, at home live or by a timetable while frozen (a balance short of the next fee puts the worker on Idle with one HUD notice); `StationLedgerCommand` moves credits, sets the target list (`Keep`, `Ignore`) and a slot's recipe (`Make`), puts a worker on another job (`Job`; Idle waits docked home for free), moves it free to another owned station's books (`Move`) and releases a live one into the fleet (`Release`), from anywhere. `StationFleetPlugin` owns the driver and the loss observer and runs while any worker is live, with or without a streamed world: `NovaWorldBasePlugin` adds it, and the `system_station_trade_dock` and `system_station_trade_trip` ranges add it alone in a void and advance the `WorldClock` themselves. A body whose clearance sphere crosses its cell's face, or that comes within the 500 m `CLEARANCE_MARGIN` of a body placed before it in that cell, is skipped and counted; a planetoid that cannot be placed refuses the cell with `SectorFault::Generation`. A hull is placed only in a cell where its own cluster placed a rock or planetoid; otherwise the cell tries the escort rocks the cluster drew on the anchor side of that hull, places the first that fits and counts each one it tried, or skips the hull as having no companion. Escorts count toward each type's derived extent, the halo and the gap between clusters, and a cell never looks past its faces for one. Overlap retries translate a placed escort and its hull together, keeping them 1,650-2,200 m apart; an impossible retry faults the sector. Every planetoid authors the mass that gives it a sphere of influence of 3.5 outer body radii under the default `GravitySettings`, and remains a static well. A cell that owns no cluster body may draw a background scatter of one to five rocks. The generator refuses an edge wider than 128 km or too narrow for its widest core of planetoids or a scatter, a world spacing or escort distance too short to clear the bodies it separates, bands that derive a cluster past its extent limit, and a planetoid reach whose surface pull passes the default surface gravity cap. `sector_clusters` and `EnvironmentFields` are public so debug examples read the same plan and fields; no streamed entity carries them. `CivilizationField` is the provisional civilization field that ship selection reads; the `world_civilizations` diagnostic reads it too. One civilization stands at each node of a 240 km lattice jittered by up to 40 km per axis. Its identity is the world seed plus the signed node, never its generated name. Its centroid, living or extinct status, advancement, role preference and allegiance (Enemy, Player or Neutral, one chance in three each, independent of the others) each come from their own seeded stream, so they do not depend on visit order. Influence is 1 at the centroid, 0.5 at 160 km and reaches zero only at 320 km, with no border between civilizations. The lattice bound keeps every place within reach of a centroid, and a place with none refuses with `SectorFault::Generation`. A place farther from the origin than a centroid gets up to four times its selection weight. Advancement is a smoothstep of the centroid's distance from the origin, saturating at 4,000 km, times one plus a seeded offset of up to 0.1, so the first four 240 km rings read at most about 0.15 and field small hulls only. `role_weights` gives the four roles' weights before content eligibility. `ShipPartSnapshot` is the provisional part catalog generated ships are built from. The open world builds one from `LoadedSectionPacks` when it arms and pins it in `NovaLayeredWorld` with the catalog digest, and every generated ship is laid out from it. `plan_ship` turns each hull a cell owns into a ship before the cell's spatial checks: a primary civilization per cluster from those in reach of its anchor by selection weight, a 10% chance for each later hull to belong to another civilization in reach by influence, a role from the civilization's role weights at the cluster's environment among the roles its advancement can build, then `generate_ship` for a living civilization or `generate_wreck` for an extinct one. The planned ship carries the civilization's id and the role to its manifest entry. An intact ship also gets a crew carrying its civilization's allegiance; after the cell resolves bodies and relocates overlaps, `plan_patrols` gives each crew a loop of up to four seeded waypoints 1,500 m around the ship in its level plane, each kept only where the ship's whole clearance fits the cell and clears every other placed body by `CLEARANCE_MARGIN` - fewer than two that fit leaves the ship holding its spawn point instead, counted in `SectorClusters::routeless_ships`. A derelict gets no crew. `sector_stations` places the generated stations: a living civilization keeps one station plus one per `STATION_ADVANCEMENT_TIERS` share of its advancement, an extinct one exactly one dead station, each at the hosting cluster nodes nearest its centroid within a 5x5x5 node block, memoized per civilization so the choice is a fact of the seed; a cluster holds one station, the nearer centroid winning a contested node, and a civilization that cannot place its count refuses the cell. Each civilization draws a `station_archetype` (ring, spire or yard, an even draw off its own stream) and `StationClaims` builds and caches one design for it: `generate_station` on the pinned snapshot at its advancement, seeded off its `station_layout` stream, then `generated_station` for storage, stock, credits and research (`GameResearchTree::generated` for the civilization at its advancement; its builds are the sections that set opens), so its stations share one design. The stock holds at least one unit of each ammunition item a reloading weapon the civilization knows draws and no other ammunition; a stock heavier than the hull holds is `StationLayoutConstraintType::StockOverHold`, and the cell fails with `SectorFault::Generation` on `station_stock`. The layout's clearance places it, the station spawns with that design inline (`StationDesignSource::Inline`), and a layout failure fails the cell with `SectorFault::Generation`. No catalog station is placed. A station orbits one lone world of its cluster at body radius plus margin plus clearance when the whole circle fits the owning cell, else stands at rest beside a rock of its cluster that stands whole in the same cell; a station that would be skipped refuses the cell. A dead station is the same design spawned `derelict: true`, Neutral. Every ship's cargo and credit balance come from `ship_stock` and `ship_credits`, each from its own stream keyed like the ship and scaled by the civilization's advancement: a role-specific item mix, keeping an ammunition item only when a weapon the design mounts reloads from it (`SectionKind::reload_item`), toward a seeded share of what its hull sections hold at `HULL_SECTION_CARGO_G` each, a wreck's toward roughly half that share of its remaining hull drawn apart from the intact ship's, and cargo space that cannot fit one unit of the role's lightest item fails the cell; a wreck's credits keep a seeded share of an intact balance at the same advancement, at least one credit. A retired cell comes back with its ships' stock and credits as the session left them, and a saved Open World keeps it across a Load too, on the desktop build; the web build keeps no saved worlds. The generator gives mobile bodies a seeded tangent only for a unique well whose full orbit fits the clear, unfaded band in its owning sector; otherwise it gives an unsafe single-well start an outward escape, free space an explicit zero coast, or fails when an overlap has no safe relocation. An intact ship stands level on its nearest planetoid's outward direction, or on +Y with none, turned by the cluster's seeded yaw; a wreck takes a seeded uniform 3D orientation. Overlap relocation preserves a ship's rotation, even if its nearest well changes. Every draw is keyed by the world seed, the cluster node and the hull's slot, so a ship is the same from every cell. A planned hull reserves `SECTOR_SHIP_CLEARANCE_MAX` in the cluster's extent and halo; the cell's checks use the ship's own root-centred clearance. A layout or content fault fails the cell. With a native save session open, the fault refuses Load before handback, or stops saving and reports the fault during play. Without an open save session, it panics with the sector and cause. The static content lint and the `world_ships` debug example build their own from the same repo bundle packs. It takes the base and mod section packs in any order, sorts packs and ids, and allows a section overlay only along a dependency chain, where the most dependent pack wins. It refuses non-finite or non-positive part stats, an advancement outside 0 to 1, a docking capture angle outside 0 to 90 degrees, a socketed weapon or thruster that fires between two axes, a socketed weapon, thruster, cargo intake or docking port with a socket on the face it fires, opens or docks through, and a missing structural cube hull, controller, thruster, cargo intake or docking port, and reports every fault. It excludes parts without link points and parts that fail `nova_ship::cell_grid_fit` for any other reason, then reads each part's authored `advancement`. A civilization knows the parts its generated research set opens (`ShipPartSnapshot::known`); the set always holds the research root, and the snapshot refuses a root that opens no usable part of a family a civilian or industrial ship needs, no structural cube hull or no turret. `eligible` groups a civilization's known parts for a role by source so each pack weighs the same; civilian and industrial ships get no weapon, and only an industrial ship gets a mining beam. `content_hash` is a versioned FNV-1a 64 of the sorted effective catalog. `generate_ship` is the provisional shape-first ship layout. `world_ships` poses every role at its lowest eligible and full advancement with each drive layout beside four standard-plan WFC hulls, flies each intact ship, stands one `generate_wreck` derelict per role with every active section disabled in place, no controller and Neutral allegiance, checks that commands, a canister and a hit leave it inert but damageable, and reports the snapshot hash, each ship's mass, thrust per cell and hull and weapon parts, and the missing weathered section art. It strips the generated skin so hulls compare bare; `--skin` or `C` restores it, and the harness also shoots the low and high rows clad. Clad WFC hulls name no style and wear the undressed derivation. It builds one `ShipDesign` from a snapshot, a role, an advancement and a hull seed: a mirror-symmetric spine of structural cubes from a one-cell nose to a stern that holds a bank of one drive (a centre column with mirrored pairs, or pairs only), a cross-section that changes along the length, flight computers in centreline cells inside the spine, each mounted on the hull surface instead where no flight computer part fits its cell, the role's weapons, a cargo intake on the hull's top or bottom, and docking ports: a mirrored pair out of the hull's sides where one fits, else one port alone. It wears the derived skin in the style its civilization's palette names for its role (`ShipPartSnapshot::role_style`). Every base palette names the base styles: civilian `base/civilian`, industrial `base/industrial`, scavenger `base/salvage`, armored `base/armoured`, `nova_world_base` constants the style builders share; a `.nova` `faction_profile` names its own per role. A generated station of every archetype wears its palette's station style (`ShipPartSnapshot::station_style`); every palette names one, and every base palette names `base/station`. A profile's `blueprints` and `name_variants` are refused at compile: hulls stay shape-first and names stay seeded. The spine mixes up to three structural cube types in rings, decks or a shell. Each civilization builds by its own `BuildDoctrine` (`build_doctrine.rs`, drawn once from the civilization's `doctrine` stream): the scale centre, the broad and compact shares, the waist or shoulder, the stern taper, the favoured cube pattern and ring width, the drive pair share and the nose length. The role keeps its spine size, aspect, ceiling and section budget; a `ShipSizeType::Budget` hull (an escort raider) reads only the cube pattern. It prefers one source per hull, except for scavengers. Civilian and industrial ships carry no weapon; scavengers get 1 to 4 weapon slots and armored ships 1 to 9, rising with advancement, each slot a centred weapon or a mirrored pair. An eligible industrial request draws 0, 1 or 2 mining beams instead, the chance and the pair threshold both rising with advancement; a drawn count with no legal mount fails the request rather than flying with fewer. Drives draw known parts within 0.25 below the ship's advancement, capped at the highest advancement among the known parts, uniformly without replacement, before weaker parts of the same source; weapons and mining beams draw uniformly with no floor, and each weapon slot then prefers a part not yet mounted. Every ship carries a cargo intake, so it can jettison and take cargo in: it opens up, else down, with structural cubes across its back. Every docking port opens to starboard or port with structural cubes across its back, proud of the whole hull: ports mount before weapons and the intake, and no later section, skin plate or decoration stands past a port's face, so a station plans for a hull whose port is its foremost point. No intake reaches as far out as a port's face (`intake_in_dock_approach`), where a berthed hull parks. A layout whose drives give less than 0.06 thrust per tonne of section mass (collider volume times `density`), or that has fewer than one controller per 50 t, is rebuilt with a larger bank and more controllers. A spine plan shrinks, narrower and flatter first, until its structural cubes leave 100 sections for fittings under `MAX_SHIP_SECTIONS` (2000), the per-ship section budget. Section ids name planned slots. Every layout is checked for the section budget once fitted (`TooManySections`), unique ids, eligible snapshot parts, the role's families, mated contacts, symmetry but for a lone docking port, backed intakes, backed side docking ports, no hull past a port's face (`PortBehindHull`), no intake in a port's approach, one socket graph (`derive_link_point_graph`), clear exit and docking lanes (`blocked_exits`), the thrust and controller floors, a clearance ceiling from 100 m at advancement 0 to 400 m at 1, and one off-centre outer structural cube outside every docking port's back that a wreck could omit alone (`Unruinable`), so every generated ship can be ruined. After 8 failed seeded attempts it returns a `ShipLayoutFailure` with the seed, civilization, role and last constraint. `generate_wreck` ruins the same request's intact design: it keeps the role, style, source, advancement, fittings and cell bounds, and omits seeded breaches of structural cubes, each grown inward from the outer hull, that keep one socket graph, clear lanes, the ceiling and the cubes across every docking port's back. Each of 8 omission plans digs toward a fifth of the cubes (at least 3) off the mirror image, and the first to get there wins. Otherwise the plan with the most wins if it reaches the hull's floor: as many mirror pairs of off-centre outer cubes as can each go alone, capped at that target and at what one deterministic pass in cell order omits together. Every generated hull has at least one. When all 8 plans fall short, that pass is the wreck; a pass that fails a wreck check fails the request, and nothing rerolls or skips it. No weathered or damaged part exists, so holes are its only ruin cue. `NovaWorldBasePlugin`, added by `AppBuilder` on the default game path after the scenario plugin, installs `NovaWorldPlugin<NovaLayeredWorld>` and one exclusive `Update` system ordered before `NovaWorldSystems::Cleanup`: it arms `WorldConfig` and puts `WorldObserver` on the player ship only while an `OpenWorld` scenario is live with exactly one player ship, and removes the config everywhere else. An armed world keeps its generator; two configs compare by catalog digest and snapshot hash only. A missing session, a second player ship, no `LoadedSectionPacks` or `GameStyles`, ship parts that do not build a snapshot, a palette role or station style that no loaded style authors (`ShipPartFault::MissingRoleStyle`, `MissingPaletteStationStyle`; content lint refuses them first), no station hull, controller, docking or weapon part the research root opens (`MissingStationPart`), or a catalog digest that changes under an armed world panics, the last before any config is written. The same build and platform give the same pristine sectors from one seed in any visit order; what a player changes lasts the session, so a retired sector comes back as it was left. |
| `nova_events`   | Game event kinds and entity identity components, shared between gameplay and scenario. Also the world's scale: the `Meters`/`MetersPerSecond`/`MetersPerSecondSquared`/`Meters3`/`MetersPerSecond3` quantity types and `METERS_PER_UNIT` (`units`), and `LOAD_LIMIT` (`scale`). See [Units and scale](#units-and-scale). |
| `nova_events_macros` | Procedural macros behind `nova_events`' derives. |
| `nova_assets`   | `bevy_asset_loader` setup. Loads glb/textures/shaders/sounds, and loads the base game's own generated content (`assets/base/`) through the same bundle machinery as mods. Owns the mod merge (`register_bundles`, `EnabledMods`, `ModCatalog`; `items.rs` refuses item faults per pack and the merge inserts `nova_gameplay`'s `GameItems`) and `LoadedSectionPacks` (effective `.nova` sections credited to the mod whose declaration won the id, ordered by file and position, and the versioned `ContentCatalogDigest` of effective RON content, mod metadata and the effective linked `.nova` gameplay (`nova_lang::gameplay::CompiledGameplay`: no source spans, comments or item/research descriptions), independent of map/merge order; rejects non-finite values and excludes raw resource bytes; absent when the catalog does not load or cannot be hashed, or when `.nova` gameplay fails to load or compile; the `.nova` projection refuses a section with a socket on its exit face or an oblique exit, so the open world never panics on one; it also lowers each `.nova` global handler that `nova_lang::compile::global_handler_runner` gives to the dispatcher into `GlobalEventHandlers`, published and removed with `GameNovaWorld`), safe mode (`safe_mode.rs`: the optional half of the installed set loads outside the boot gate, and a broken mod is disabled, persisted off and reported; the merge runs `lint_section_config` on every section of every enabled bundle before it publishes, so an error in the base bundle inserts `FatalAssetFailure` and ends in `GameAssetsStates::Failed`, and an error in a mod quarantines that mod and every enabled mod that depends on it, except in `GameStates::Playing`, where an invalid mod, a failed mod load, or a dependent of a disabled mod fails the run the same way), the portal client and downloads (`portal/`), and prefs persistence. |
| `nova_lang` | The `.nova` AST, parser and compiler. Links package declarations and validates the effective gameplay catalog and handler scopes before engine code loads them. |
| `nova_modding`  | Bundle, content and catalog asset loaders. A `*.content.nova` file holds `ContentDeclarationType` records. `nova_assets` projects compiled `.nova` gameplay into live registries and provides separate `AssetDraft` values for editor and authoring tools. See [Mod files](https://alexjercan.github.io/nova-protocol/create/mod-files/). |
| `nova_mod_format` | Pure serde types for the mod formats (bundle manifests, catalog declarations, the portal wire schema). Engine-free; re-exported by `nova_modding`. The static mod portal is built by `scripts/gen-portal.py`, not a crate. See [Publish a mod](https://alexjercan.github.io/nova-protocol/create/publish-a-mod/). |
| `nova_training` | The training handbook's DATA, a leaf under everything that teaches: the `Lesson` content type and its catalog ordering, the field notes the menu and both loading screens draw, the progress record, and the pure `validate` both `content lint` and the runtime merge run. It knows nothing about drawing a lesson or loading one - `nova_modding` loads `ContentDeclarationType::Lesson`, `nova_assets` merges the catalog, `nova_menu` draws it, and `nova_authoring` builds the base set. Its only game dependency is `nova_gameplay`, for the `AssetRef<Image>` a lesson's media resolves through. |
| `nova_input`    | The bindings registry, a leaf crate under every rig and every rebind surface: the one table (`InputBindings`) that says which named actions exist, what each is called on screen, and which physical sources it holds, plus the shared capture (`poll::InputSources`) every rebind row reads and the by-name `dispatch`. Owners register their own defaults into it; nothing here knows what an action DOES. |
| `nova_ui`       | Shared UI, a leaf crate everything that renders UI draws from: the UI THEME (`theme::*`: the authored `UiThemeConfig` format, the inheritance resolver, the two base themes the base mod ships as content, and the `GameUiThemes`/`SelectedUiTheme`/`ActiveUiTheme` registry every widget paints from), the themed widgets (`widget`: button, slider, segmented control, list rows, panel chrome), screen-level composition (`screen`: scrollable viewports and the list-beside-details layout the menu screens and the interface share), the flight-HUD chip language (`hud`), player-facing unit formatting (`units`), the shared typeface (`font`), the generic `status_bar` and the keyboard-ownership arbiter (`input_mode`: one app-global `InputMode` resolved from per-frame claims, with `InputModeSystems` as the ordering handle every keyboard consumer gates behind). Consumed by `nova_gameplay`, `nova_hud`, `nova_interface`, `nova_menu`, `nova_editor` and `nova_assets`. |
| `nova_debug`    | Debug-only plugin (inspector, overlays). Compiled only under the `debug` feature. |
| `nova_info`     | Exposes `APP_VERSION`, injected by `build.rs`. |
| `nova_autopilot` | Scripted automation drivers and the run-completion protocol the harness examples share. Engine-facing but game-agnostic; `nova_debug`, `nova_probe` and `nova_probe_cli` all build on it. See [Automation harness](automation-harness.md). |
| `nova_probe`    | Dev tooling (not in the shipped game): the IN-GAME half of the run-harness - the capability plugins an example wires to collect evidence about its own run (`capabilities::` `frametime`, `timeline`, `invariants`, `snapshot`, `census`, `framecost`, all bundled by `NovaProbePlugin`), the `contract` an example declares, and the wire format the host reads. See [Measuring performance](performance.md) and [Building and running](development.md). |
| `nova_report`   | Dev tooling (not in the shipped game): F10 makes a ticket in the clanker-office of this project from a text, a marked picture, the log, the world state and a copy of the save. See [Building and running](development.md) ("Reports from the game"). |
| `nova_channel`  | Dev tooling (not in the shipped game): the process channel a harness drives the running game through - named input holds, aim deltas, text, raw keys, pointer moves and `command` lines read as JSON lines on stdin, with player-view snapshots (`nova_probe::capture_player_view`; the raw world snapshot is added only under `--channel-diagnostics`) and per-line acknowledgements written back on stdout. It depends on `nova_command` for the command LANGUAGE, never on `nova_console`, so the wire cannot pull gameplay into a tool that only wanted to type. See [Automation harness](automation-harness.md). |
| `nova_probe_cli` | Dev tooling: the HOST half of the run-harness - spawns autopilot runs as child processes, grades their artifacts (`evaluation`) and renders the reports (`report`). Owns the `cargo run --features debug probe run/report` CLI. The two halves meet at the filesystem: nothing in `nova_probe` reads a run's output back. |
| `nova_bench` | Dev tooling (not in the shipped game): the agent bench. A referee between an external agent (a scripted baseline, `pi`, any process) and the game over the process channel; it owns the clock, audits every line and scores the run from the raw `diagnostics` snapshots while the agent sees only the player view. The `bench play`/`replay` CLI. Depends on no `nova_*` crate. See [The agent bench](agent-bench.md). |
| `nova_perf_web` | The wasm app `probe run --platform web` boots and measures: the real game started into a scenario with the frame-time capture armed. Dev tooling, never shipped. |
| `nova_authoring` | The OFFLINE half of the content pipeline (never shipped): the Rust builders that define every built-in scenario and section, the `content -- gen` serializer that writes them to the committed `assets/base/**/*.nova` and `*.content.nova`, and the `content -- lint` walk that validates a content tree. |
| `nova_meta_gen` | Binary under `tools/` (web-build tooling, not a game crate): writes default `.meta` sidecars for web assets that lack one (a Trunk `post_build` hook for `AssetMetaCheck::Always`). Boots a headless Bevy app, so it stays Rust. |

The dependency layering the table describes, from top-level shell down to leaf crates:

```mermaid
graph TD
    root["nova-protocol (root)"] --> core["nova_core"]
    core --> menu["nova_menu"]
    menu --> achievements["nova_achievements"]
    core --> editor["nova_editor"]
    core --> gameplay["nova_gameplay"]
    core --> ship["nova_ship"]
    core --> hud["nova_hud"]
    core --> iface["nova_interface"]
    core --> console["nova_console"]
    core --> scenario["nova_scenario"]
    core --> assets["nova_assets"]
    ship --> gameplay
    ship --> events["nova_events"]
    hud --> ship
    hud --> gameplay
    hud --> ui["nova_ui"]
    iface --> hud
    iface --> ship
    iface --> gameplay
    iface --> cmd["nova_command"]
    iface --> ui
    menu --> iface
    console --> menu
    console --> cmd
    console --> scenario
    menu --> ui
    editor --> ship
    editor --> ui
    editor --> wfc["nova_wfc"]
    wfc --> ship
    wfc --> scenario
    gameplay --> events
    gameplay --> ui
    gameplay --> sound["nova_sound"]
    core --> sound
    ship --> input["nova_input"]
    hud --> input
    iface --> input
    menu --> input
    editor --> input
    scenario --> input
    scenario --> events
    scenario --> gameplay
    scenario --> ship
    scenario --> hud
    assets --> modding["nova_modding"]
    assets --> lang["nova_lang"]
    modding --> lang
    scenario --> lang
    assets --> scenario
    assets --> training["nova_training"]
    modding --> modfmt["nova_mod_format"]
    modding --> training
    menu --> training
    training --> gameplay
    core --> worldbase["nova_world_base"]
    menu --> worldbase
    worldbase --> world["nova_world"]
    worldbase --> scenario
    worldbase --> ship
    world --> scenario
    world --> gameplay
    world --> assets
    world --> events
    core --> debug["nova_debug"]
    core --> info["nova_info"]
```

The graph is curated for readability, not exhaustive: `nova_core` and `nova_menu`
depend on nearly every crate below them, and edges implied by the layering (for
example `nova_menu -> nova_ship`) are pruned. The authoritative dependency list
for any crate is its `Cargo.toml`. Two edges people guess wrong:

- **`nova_ui` is not menu-only.** Every crate that renders UI draws on it -
  `nova_gameplay` (which adds `NovaUiPlugin` render-gated), `nova_hud` (the
  chip language and screen-indicator styling), `nova_interface`, `nova_menu`,
  `nova_editor` and `nova_assets`. A `bevy::ui_widgets::Button` is heard and
  lit with no opt-in: `nova_ui` requires `Hovered` on it and draws a hover and
  press ring on a plain one, and `nova_gameplay::button_cue::ButtonCuePlugin` plays
  the press cue and hover tick. `ButtonCueType` lives in `nova_ui` because that
  crate cannot reach the sound bank: absent means Select, `Back` is the back
  voice, and `Owned` marks a button whose handler or outcome plays the cue on
  every press that acts, with `play_menu_deny` or `EditorSays::refuse` for a
  refusal. A selector stays silent on a press of its current choice.
  `ButtonCueMute` is an owner's live mute over that central voice: the NOVA OS
  chin controls write the monitor's SND switch to it.
- **`nova_scenario` reaches up into `nova_ship` and `nova_hud`.** It spawns
  ships and drives HUD-facing surfaces (comms dwell limits, target-inset render
  targets), so it sits beside them, not below them.

`nova_world` names no content, so its edges run downward only. The one game
crate above it is `nova_world_base`, which names base content and is what
`nova_core` adds; `nova_authoring` builds the bootstrap scenario and the
derelict hulls from the ids `nova_world_base` owns. An example that brings its
own game plugins gets no world unless it installs a `NovaWorldPlugin` itself.

The dev-tool crates hang off this graph without joining it: `nova_debug` builds
on `nova_autopilot` plus the game crates it inspects; `nova_probe` wires
`nova_core` + `nova_autopilot` into a measurable app; `nova_report` reads the
game through `nova_probe`, `nova_debug` and `nova_world_base`, and only
`src/main.rs` adds it; `nova_probe_cli` depends
only on `nova_probe`, `nova_autopilot` and `nova_assets` (it is a host process,
not a game plugin); `nova_perf_web` is `nova_core` + `nova_probe`; and
`nova_authoring` reads half the workspace to build and lint content offline.

Every crate exposes a `pub mod prelude`. Import from the prelude
(`use nova_gameplay::prelude::*`), not from inner modules. `nova_core::prelude`
re-exports all sub-crate preludes, so top-level code and examples usually just do
`use nova_protocol::prelude::*`.

### Generic helpers live here too

The generic, non-Nova Bevy helpers (WASD/chase cameras, skybox, post-processing,
the mesh builder and the signed field, PD controller, health, status bar, the generic game-event queue
`GameEventsPlugin`/`EventWorld`) are nova's own: the camera and transform rigs,
the mesh toolkit in `nova_gameplay`, the camera rigs and the PD controller in
`nova_ship`, the status bar and
tween in `nova_ui`, the event engine in `nova_events`, the inspector and
wireframe layers in `nova_debug`. They live in nova crates on purpose:
splitting a generic layer out before the game is done produces generic-looking
code shaped by one game's needs. Whether any of it deserves extracting is a
question for after the game ships.

`nova_ui::status_bar` is the shape that line is drawn on. It is a generic
readout - a row of value/colour closures over any `Any` subject - and it stays
in the leaf crate. Nova's own damage readout is NOT built on it: it is
diegetic, and every section fractures its own material as its `DamageLevel`
rises (`nova_ship::sections::damage_cracks`), from a vocabulary each section
AUTHORS (`damage_effects`). That readout keys on Nova's section graph, its
authored vocabulary and an extended material, so it is game-specific and is not
a promotion candidate. A generic widget and a diegetic one are different things
at different layers, and the test is whether another game could take it as it
stands.

Boundary policy, from most game-agnostic to most game-specific:

1. The generic-leaning modules named above - reusable Bevy primitives that
   happen to live in a nova crate; keep them free of game-specific types.
2. `nova_gameplay` - the shared gameplay layer, ship-agnostic.
3. `nova_ship` - the ship above that layer.
4. `nova_hud` and `nova_interface` - consumers of the ship and of gameplay, above
   both. `nova_interface` is above `nova_hud` in turn: it orders itself against
   `NovaHudSystems`.
5. `nova_core` - wiring only.

### The UI layout kit

The layout kit (`crates/nova_ui/src/widget/layout.rs`, re-exported from
`nova_ui::widget`) owns every size, padding and gap a screen uses, in
`widget::metrics`; the border width is `nova_ui::theme::BORDER_W`. The theme owns paint and corners only, so
two themes lay a screen out to the same rects. Every gap and padding is one
step of the spacing scale:

| Token | px | Use |
|---|---|---|
| `GAP_S` | 4 | inside a control (icon to label), tab to tab, chip to chip, list row to list row |
| `GAP` | 8 | button to button in a stack and in a row, row to row in a block, a heading to its content |
| `GAP_L` | 12 | group to group, panel to panel, card and side-panel padding, an actions row to the content over it |
| `GAP_XL` | 16 | a list pane to its details pane, the interface root padding, the HUD's inset from the screen edge |
| `PANEL_PAD_MENU` | 20 | menu window and dialog padding |

The gap between two siblings belongs to their container. A control carries no
margin. `button_stack` (a column `GAP` apart), `action_row` (a wrapping row
`GAP` apart) and `group_stack` (a column `GAP_L` apart) are the containers
with the gap built in. A HUD chip (`nova_ui::hud::chip_node`) pads `PAD_X` (8)
at the sides and `GAP_S` (4) above and below.

Corners are not on this scale. A corner is the theme's `UiMetrics` (phosphor
0, hardware 2). A hand-built box takes it with `ThemedRadius::control()` (a
frame, a chip, a well, a tag) or `ThemedRadius::panel()` (a card, a window, a
modal); a system that writes a whole `Node` reads
`theme.metric(UiMetric::Radius)` itself. No screen writes a radius literal on
a box. A shape that is round by nature (a dot, a pip, a ring) keeps its own
radius, and so does the CRT casing of the `;` command monitor.

## Units and scale

**Nova reasons in meters; the engine underneath does not.** Authored metric
quantities, including vector velocities, and player-facing readouts use SI;
selected engine-side parameters such as gravity's `mu` are exceptions below.
Bevy transforms and meshes, avian colliders and velocities, shaders and the
build grid all count in engine WORLD UNITS, and one world unit is
`METERS_PER_UNIT` = 10 m - so a build-grid cell is one world unit and 10 m on a
side.

The seam is the quantity types in `crates/nova_events/src/units.rs` - `Meters`,
`MetersPerSecond`, `MetersPerSecondSquared`, the `Meters3` displacement, and
`MetersPerSecond3` velocity, exported through that crate's prelude. They carry
no `Deref` to `f32`, so an SI quantity cannot reach an engine API by accident,
and they cross in exactly two
directions: `to_engine()` on the way out to Bevy, avian, a mesh or a shader,
`from_engine()` on the way back. Every call site of either IS the boundary and
says so locally. `AsteroidConfig::initial_velocity` stays in meters per second
until its spawn path calls `to_engine()` for avian. Serialization is
`#[serde(transparent)]`, so a content file
still reads `blast_radius: 300.0` - the TYPE documents the unit, not a wrapper
in the file. `LOAD_LIMIT` (`crates/nova_events/src/scale.rs`) is the other half
of the world's scale and is likewise SI, and `nova_ui::units` formats the
player-facing strings without converting anything, so a readout cannot pick up a
second factor of ten on its way to the screen.

Three kinds of number stay engine-side on purpose, and each says so where it is
defined:

- **Geometry the engine owns** - a collider half extent, a signed-field cell, a
  build-grid position, the answer `structural_arm` reads off posed colliders.
  These come out of avian or a mesh, so they are world units until something
  crosses them.
- **Quantities that are not a plain length.** A gravitational parameter `mu` is
  L^3/T^2, so an SI one would be a THOUSAND times the world-unit one;
  `DAMAGE_PER_UNIT_VOLUME` is hit points per cubic world unit, an INVERSE
  volume. Neither is "times ten", and a silent conversion of one is a worse
  defect than leaving it engine-side - so they stay engine-side and quote the
  metric figure a reader actually wants beside them.
- **Dimensionless ratios** - a fire-gate cone, a closing-speed multiplier, an
  angular acceleration in rad/s^2 - which the scale does not touch at all.

The rest of this book quotes a world unit only where one of those three
applies, and says "world unit" out loud when it does.

## App assembly

`AppBuilder` (in `crates/nova_core/src/lib.rs`) is the single place the app is wired:

```rust
AppBuilder::new()                 // Bevy DefaultPlugins + window/log/asset/render setup
    .with_game_plugins(my_plugin) // optional: your own systems/observers
    .build()                      // adds the plugin stack, returns App
```

`AppBuilder::headless()` is the same builder with no wgpu device, no window, no
winit event loop and none of the visual game plugins the `render` flag gates. Rendering is fixed by the
CONSTRUCTOR rather than by a setter, because `DefaultPlugins` bakes the wgpu and
window settings the moment the builder starts - a later setter could not reach
them. It is one switch and not two because the halves cannot be separated:
`bevy_hanabi` panics without a render sub-app, so dropping the device forces
dropping the plugins that need it.

`build()` inits `GameStates` + `PauseStates`, then adds, in order:
`EnhancedInputPlugin`, `NovaInputPlugin` (the bindings registry is a leaf: it
holds the table every rig is built from, so it lands before any plugin that
registers an action), `GameAssetsPlugin`, `LoadingScreenPlugin`,
`NovaGameplayPlugin`, `NovaShipPlugin` (the ship orders its sets inside
gameplay's `SpaceshipSystems` brackets, so it comes after), `NovaScenarioPlugin`,
then `NovaHudPlugin` and `InterfacePlugin` (HUD first: the interface orders itself
against `NovaHudSystems`). Those two are NOT render-gated - a headless run
assembles both. Each registers its bindings inside `build`, and under a gate a
headless run kept only 15 of the 33 registry actions; everything GPU-side in
them is already guarded by bevy (`UiMaterialPlugin` and friends no-op without a
render sub-app). The price is that a headless measurement run carries HUD and
interface CPU systems. Then `NovaEditorPlugin`, then `SettingsStorePlugin` (EVERY
app, menu or not, and READING only: a settings panel is where a value is edited,
not what makes it apply, so an example that never builds a menu still flies on
the player's own sensitivities, keybinds, volumes and quality preset - while an
app with nowhere to edit one cannot write that player's file back. `from_env`
makes it inert under a scripted run, and the menu below is what grants the write
direction), then `NovaMenuPlugin` (the editor and the menu only
when no custom game plugins were supplied - the menu fronts the default app and
nothing else, so an example that brings its own game plugins goes straight
`Loading -> Playing`), then `NovaConsolePlugin` (the Command shell's dispatcher,
unconditional and after the menu: a `graphics` or `volume` command writes the
very resources the settings screen owns, and an example with no menu still has a
CRT to answer `status` and `ships` on), and finally `DebugPlugin` under the
`debug` feature. On `OnEnter(GameAssetsStates::Loaded)` it hands off to
`MainMenu` (or straight to `Playing` when the menu is off) and spawns the
status UI. That handoff runs on
every pass through `Loaded`, boot and content restart alike, so what separates
them is the `--scenario` launch request: `boot_into_the_game` TAKES it, and a
restart therefore finds nothing to open and lands in the menu. The status bar is
taken down again on `OnExit(Loaded)` - its FPS icon is a handle out of the
collection the restart is about to re-read, and `insert_status_bar_item` hangs
every item off a `Single` root, so a second root would silence the new items
rather than draw a second bar.

`NovaGameplayPlugin` pulls in avian3d `PhysicsPlugins` (zero gravity, projectile
collision hooks) and `ContactModelPlugin` (speculative contacts on every body,
no swept CCD, no contact recycling; ram damage is tuned on that model),
`PositionCarryPlugin` (keeps the part of each step's motion that f32 rounding
drops far from the origin, so a slow close still moves a hull there),
`bevy_rand`, `bevy_hanabi` particles (on wasm via the WebGPU
backend), `NovaUiPlugin` (render-gated), the transform/lifetime/mesh rigs, and
the shared gameplay sub-plugins: integrity, damage, gravity, relations, audio,
juice, settings. The ship stack (input, sections, flight, camera, physics) is
`NovaShipPlugin`'s, and the HUD is `NovaHudPlugin`'s - both added by
`nova_core`, not by gameplay.

Gravity is one-way: planet roots are static wells, while mobile asteroids and
all ship roots are gravity-affected. Physical debris joins when its kinematic
collision grace ends. `PlanetConfig::mass` is required; asteroids have no
`AsteroidConfig::mass`. `NovaLayeredWorld` seeds a tangent only for a unique
well whose whole orbit fits its unfaded, collision-clear band and its owning
sector; inside an unsafe single-well band it seeds outward escape, and in free
space it seeds an explicit zero-velocity coast. A candidate inside overlapping
wells is repositioned deterministically within its cluster and owning cell,
first in a checked unique-well orbit band, then in well-free space. If no
candidate fits, `SectorFault::Generation` names the seed, sector and body;
streaming still panics on that fault. Seeded tangents do not guarantee lasting
orbits. A mobile body moves under the root of the cell it stands in. A
retired cell freezes its bodies with their position, velocity and damage, and a
revisit thaws them where they froze; a frozen body is not simulated, so its
orbit phase waits while its cell is off-window. Removing a well
clears its `DominantWell` references. If an ORBIT target disappears before the maneuver
reaches Hold, the autopilot disengages and the order fails; a completed held
ORBIT retires its execution and helm authority when its well disappears. A later
engage starts with fresh autopilot phase and plan state.

`bevy_rand` is added THERE and nowhere else, so the whole app holds exactly one
seeded `GlobalRng` (`NOVA_SEED` picks the seed, see
[Environment variables](environment-variables.md)). A gameplay system that needs
randomness takes it as `Option<Single<&mut WyRand, With<GlobalRng>>>` and builds
no fallback of its own: a second entropy plugin anywhere in the assembly does not
make two RNGs, it makes every one of those systems find none. Each of them logs
the broken contract once and then does its non-random work anyway - a destroyed
section still loses its collider, it just bursts no debris. `nova_gameplay`'s
plugin test pins the count at one.

## States

- `GameStates { Loading, MainMenu, Playing }` (`nova_gameplay`) - top-level
  lifecycle. `MainMenu` only occurs when `NovaMenuPlugin` fronts the app (the
  default editor app); examples with custom game plugins go straight
  `Loading -> Playing`. The `GameMode` resource (`Sandbox` default | `NewGame`)
  records what the menu handed off to.
- Leaving `Playing` goes back through `Loading`, not straight to the menu.
  `nova_menu` writes `ReloadContent` on `OnExit(Playing)` - the Wesnoth rule:
  the front door is where the game catches up with what is on disk, so a
  scenario just played, a ship just saved or a mod just installed is merged
  before the Scenarios picker, the campaign list or the ship catalog is read
  again. `restart_through_loading` rewrites the pending `MainMenu` into
  `Loading` in the `StateTransition` schedule, before
  `StateTransitionSystems::DependentTransitions`, so the menu, its UI camera and
  its ambience backdrop are never built for the one frame the
  restart would have thrown them away in. Every exit path gets this - the pause
  overlay's Back, the editor's File menu, the outcome frame, a scenario's own
  `ExitToMenu` - because the redirect is on the transition rather than on the
  four call sites, and `OnExit(Playing)` is also where the scenario is torn down
  (`end_gameplay_scenario`) rather than on whichever screen comes next. Menu
  ENTRY owes the same debt on its own account: `load_menu_ambience` triggers
  `UnloadScenario` before it draws anything, so the branch that finds no clean
  backdrop - a mod set with nothing flagged, or nothing the content gate lets
  through - puts its bare camera over an empty world instead of over whatever
  was last running. An app with no content pipeline (no `GameAssets`) is
  exempt: it has no restart to come back from.
- `PauseStates { Unpaused, Paused, Interface, Commands }` - which surface has
  the player's hands. Every state but `Unpaused` turns the flight and weapon
  keys off (`PauseStates::blocks_flight`). `Paused` and `Commands` stop the
  world; `Interface` does so only when the player picks it
  (`InterfaceTimeType`, Settings > Interface > World in Tab, default `Runs`).
  Gate gameplay on `world_runs`, and the helm on `Unpaused`.
  `Paused` is the ESC pause overlay; `Interface` is the TAB pane (Map, Hull
  or Inventory, `InterfacePaneType`, a resource that outlives the state);
  `Commands` is the `NOVA COMMANDS` CRT modal (cursor freed, no pause menu).
  The live transitions are `Unpaused <-> Paused`, `Unpaused <-> Interface`,
  and `Commands` to and from each of `Unpaused`, `Paused` and `Interface`:
  the modal is a surface OVER what was there, so
  `NovaOsCloseTransition::return_to` records the state it covered and closing
  restores it. `nova_gameplay` owns the enum and gates
  the spaceship sets; `nova_menu` owns the toggles and the pause overlay UI.
  The two keys are gated differently. Tab needs a player ship and so runs
  `in_state(Playing)`; Tab and the pane arrow keys refuse while a ship section rebind waits
  for its key, so the capture is not dropped. `;` is a GLOBAL gesture over the
  main menu, the editor and flight alike - gated only on no armed rebind (a
  settings chip or a ship section waiting for its key) and not mid-load, where
  there is nothing yet to inspect. `Escape` has ONE owner for both surfaces
  (`close_surface_from_menu_keys`): an armed rebind keeps the key, then the
  modal closes, then the interface closes, then the pause menu may act, so one
  press never closes two layers. On the main menu the open shell is still the active modal, because
  its full-screen backdrop takes every pick and the menu buttons under it are
  unreachable until it closes.
- The pause PANEL is reconciled, not spawned on the way in
  (`reconcile_pause_overlay`): `Paused` is a freeze axis three surfaces share,
  and the outcome frame and the FAILED TO START report each hold it while
  drawing a modal of their own. The panel exists exactly while `Paused` is the
  pause MENU's, so an outcome landing behind it takes the screen, and an outcome
  clearing into a pause the player still owns hands it back. Exactly one modal,
  whichever arrived last.
- Losing the window pauses interactive play when the player opts in
  (`pause_on_focus_loss`, Settings > Graphics > Pause when unfocused,
  `FocusPauseSetting`, default off so alt-tab keeps the run going): an unpaused
  run over a live scenario takes the ordinary pause the moment the window is not
  focused, and regaining focus never resumes - Resume is the player's. A run
  already paused stays as it is, so an open interface, an open command modal or a shown outcome remains
  the active modal, and the editor's build mode (no live scenario) never pauses
  at all. `FocusPause` carries the policy, derived from the setting by
  `apply_focus_pause_setting` when the setting moves, and stays OFF under a
  harness (`harness_env_active`) whatever the setting says: a probe drives an X display nobody is looking at, and
  a `--norender` run has no window to lose. An authored `auto_advance_secs`
  keeps running on the wall clock while unfocused, and the chapter it advances
  into gets no unpaused frame - the outcome's pause is TRANSFERRED to the pause
  menu rather than released (`examples/systems/bug_outcome_pause.rs`).
- The freeze itself is a NAMED hold, not a boolean: `ClockFreeze` counts
  `FreezeOwner::{PauseMenu, Interface, ScenarioLoad, WorldResume, DebugHud,
  Report}` and stops
  `Time<Virtual>` + `Time<Physics>` while any owner holds, `WorldResume` held
  by a saved world's Load from the moment it arms until every saved sector is
  live, its transients are back, and no loading cover stands. See
  [Save and Load continuity](save-continuity.md)
  for the resume contract. The hold has to be named because the
  surfaces stack - `;` opens the modal over an already-paused game - and the
  handover is a state transition: `OnExit(Paused)` releases the `PauseMenu` hold
  before `OnEnter(Commands)` takes the `Interface` one, and the way back re-takes
  it. Naming the owners is what stops one surface's release from unfreezing the
  other's world. `Interface` and `Commands` share the one `Interface` owner, and
  `release_clocks_for_interface` skips the release when the transition enters
  the other of the two, which settles the hold itself
  (`settle_interface_clock_hold`): the modal always takes it, and the interface
  takes it only when the player has it stop time.
  `InterfacePlugin` registers the hold (`add_interface_clock_hold`), so an
  app without the menu holds its clocks the same way. As the interface opens
  over a world that runs, `let_go_of_the_controls` (`nova_ship`) zeroes what
  the player held, so the ship does not burn on with no hand on it.
  The hold is SCOPED to `Playing` (`settle_interface_clock_hold`): what
  runs behind the main menu is the ambience backdrop, a cinematic the modal is
  drawn over rather than a game the player is being kept out of, and stopping
  it would leave the front door on a still frame for as long as the modal is up
  (`examples/systems/system_command_shell.rs`).
- Every full-screen surface takes its `GlobalZIndex` from one table,
  `nova_ui::layer`: HUD, the menu's own panels, the editor's ceiling, the report
  frames (outcome, FAILED TO START, MODS DISABLED), the pause menu, its Settings
  panel, the command modal's backdrop and monitor, the diagnostics exempt from its
  dim, the scenario loading screen, the fatal asset report. The TAB interface
  root sits on the menu-panel layer: above the flight HUD, below the modal. Two
  modals sharing a number are ordered by whatever the UI stack's traversal
  produces that frame, which is not a decision - the pause Settings panel and
  the open command modal shared 11 until the table was written, and only
  survived it because the pause overlay is `DespawnOnExit(Paused)` and is gone
  before the modal draws. The editor keeps its own ladder (`nova_editor::ui::layer`) for chrome
  the two tables cannot see across; that ladder lives entirely under
  `EDITOR_CEILING_Z`, pinned by a test, so a pause or an outcome covers editor
  chrome instead of losing to its foot bar.
- The window a native run opens is BORDERLESS by default and has a floor.
  `WindowModeSetting` defaults to `Borderless`, and the store's field carries
  `#[serde(default)]`, so a fresh install and an older store with no field both
  open full-screen while a player who explicitly saved `Windowed` keeps it;
  `apply_window_mode` is registered only for a READING store, so a harnessed run
  (inert store) never touches the window it was given. `window_plugin` hands the
  window manager `MIN_WINDOW_WIDTH` x `MIN_WINDOW_HEIGHT` (640x600) as resize
  constraints. The floor is not what makes the layouts safe: the Settings panel
  (the widest modal, and the same one from the menu and from pause) sizes itself
  at `SETTINGS_PANEL_WIDTH_PCT` of the window capped at `SETTINGS_PANEL_MAX_W`,
  because a canvas in a narrow page column obeys no native constraint. A fixed
  width there did not overflow - the panel is a flex ITEM, so at 500 px the
  620 px panel measured 500, squeezed edge to edge with the keybind rows' label
  column paying for it (`examples/systems/system_pause_settings.rs`).
- `GameAssetsStates { Boot, Loading, Processing, Loaded, Failed }`
  (`nova_assets`) - asset pipeline. `Boot` loads the UI font the loading screen
  itself draws with; `Loading` loads the rest of the MANDATORY set (the shared
  art and the catalog, whose only loaded dependency is the base game's bundle);
  `Processing` kicks the OPTIONAL cataloged mods, waits for them to settle, and
  merges. Scenario setup hooks `OnEnter(GameAssetsStates::Loaded)` - see
  `examples/systems/system_scenario_grammar.rs`.
  `Failed` is the MANDATORY failure and is terminal: `nova_core`'s loading
  screen replaces its animation with a report that offers Quit on native and
  browser instructions on the web, and draws in the default font when the boot
  font is what failed. An OPTIONAL mod never reaches it - `safe_mode` disables
  that mod, persists the choice, and the front door owes one `MODS DISABLED`
  report per recovery episode (`examples/systems/bug_failed_assets.rs`).

The top-level lifecycle, the pause overlay nested inside `Playing`, and the asset
pipeline that gates entry:

```mermaid
stateDiagram-v2
    state "GameStates" as GS {
        [*] --> Loading
        Loading --> MainMenu: menu app
        Loading --> Playing: custom game plugins
        MainMenu --> Playing: New Game Create / Sandbox
        Playing --> Loading: leaving gameplay (content restart)
        state "Playing" as Playing {
            [*] --> Unpaused
            Unpaused --> Paused: ESC / focus lost / outcome
            Paused --> Unpaused: ESC
            Unpaused --> Interface: Tab
            Interface --> Unpaused: Tab / ESC
            Unpaused --> Commands: :
            Commands --> Unpaused: ESC
            Paused --> Commands: :
            Commands --> Paused: ESC
            Interface --> Commands: :
            Commands --> Interface: ESC
        }
    }

    state "GameAssetsStates" as AS {
        [*] --> Boot
        Boot --> AsLoading: Loading
        AsLoading --> Processing
        Processing --> Loaded
        Boot --> Failed: mandatory asset failure
        AsLoading --> Failed: mandatory asset failure
    }

    AS --> GS: OnEnter(Loaded) hands off to MainMenu / Playing
```

Leaving `Playing` resets `PauseStates` back to `Unpaused`.

## Frame flow

Gameplay systems run in an explicit chain, configured identically in `Update` and
`FixedUpdate`. `nova_ship::NovaShipPlugin` declares the brackets and the ship
sets; `nova_hud` slots `NovaHudSystems` into the gap itself:

```
SpaceshipSystems::First -> SpaceshipInputSystems -> SpaceshipSectionSystems
    -> NovaHudSystems -> NovaCameraSystems -> SpaceshipSystems::Last
```

- Physics (avian3d) runs in `FixedPostUpdate` on a fixed timestep. Rigid bodies get
  `TransformInterpolation` so rendering stays smooth between physics ticks.
  `EasingEndpointPlugin` settles a body whose two eased ends are equal at exactly
  that end and clears the end. Upstream would write its `Transform` on every
  frame, which propagates and extracts the whole subtree again, and its lerp
  misses the end by one `f32` quantum (0.3 m at 3,600 km).
  It also holds a body whose new pose is less than a tenth of a pixel from the
  shown one, up to 0.5 m: the `Transform` keeps the shown pose, unmarked, until
  the motion can be seen. Each fixed step starts from the exact pose, so the
  trail never reaches the physics, and a Load resumes the hold. Read `Position`
  and `Rotation` where a pose must be exact, and move a body through them or its
  velocity.
- `StepPosesPlugin` replaces avian's two walks before each fixed step with one
  over a kept list of the parts that a step reads. It leaves drawn parts to
  `PostUpdate`: in a fixed step, the `GlobalTransform` of a mesh that is no body
  or collider, and has only such meshes below it, is the one last drawn.
- avian writes the two bodies of a contact pair once. `ContactDropPlugin` drops
  the pairs of a collider that changes body, as a section does when its hull
  breaks, and the next broad phase makes them again with the right bodies.
- A pair with a rock in it keeps at most 8 contact patches: the deepest, then
  the deep ones furthest from those kept (`ProjectileHooks::modify_contacts`).
  Two rough surfaces make dozens, and the solver runs what its colours cannot
  hold serially on the main thread. A pair that overlaps by more than 0.3 m
  keeps them all, because it needs them to come apart. A new rock collider needs
  `ActiveCollisionHooks::MODIFY_CONTACTS` at spawn: avian reads it once.
- `AsteroidField` keeps the marks its grid already holds, so a hit carves only
  new or grown ones.
- One changed `Transform` makes Bevy visit its whole tree, and every ship of a
  sector is in one tree. A system that poses a part writes it only when the
  pose differs.
- `PostUpdate` hosts the chase camera's final move and the HUD's world-to-screen
  projection, ordered after it.
- While `Paused`, the input and section sets are gated off and the clocks freeze.
- `PreUpdate` hosts `nova_ui`'s `InputModeSystems`, which resolves that frame's
  `ClaimKeyboard` messages into the one `InputMode` every keyboard system then
  gates on. A claimant writes its claim `.before(InputModeSystems)`; a consumer
  reads the resolved mode with `in_input_mode`, `in_input_mode_at_most` or
  `owns_or_enters`.

The render-rate chain (run in both `Update` and `FixedUpdate`) versus the
fixed-timestep physics step and the interpolation that smooths rendering between
ticks:

```mermaid
flowchart LR
    subgraph render["Update / FixedUpdate chain"]
        first["Spaceship First"] --> input["Spaceship Input"]
        input --> section["Spaceship Section"]
        section --> hud["Nova HUD"]
        hud --> cam["Nova Camera"]
        cam --> last["Spaceship Last"]
    end

    subgraph fixed["FixedPostUpdate"]
        phys["avian3d physics (fixed step)"]
        phys --> interp["TransformInterpolation"]
    end

    subgraph post["PostUpdate"]
        chase["chase camera final move"] --> worldscreen["HUD world-to-screen"]
    end

    render --> fixed --> post
```

### Update vs FixedUpdate - which schedule does my system go in?

The chain above is configured IDENTICALLY in `Update` and `FixedUpdate`
(`nova_ship::NovaShipPlugin`, two `configure_sets` calls with the same set order),
so a gameplay set can host systems in either schedule. The split is not
cosmetic: since every dynamic body opted into avian's `TransformInterpolation`,
the game carries two pose representations on two clocks:

- **Raw physics pose** -- avian `Position`/`Rotation`, advanced on the 64 Hz
  `FixedUpdate` tick. This is the truth the simulation integrates.
- **Render pose** -- `Transform`, eased between the previous and current physics
  states, with `GlobalTransform` propagated from it in `PostUpdate`.

Which schedule:

- Put a system in **FixedUpdate** when it feeds the physics sim -- forces and
  impulses, spawns whose motion the fixed clock advances (torpedoes, which
  physics integrates; gun rounds, which `nova_gameplay::rounds` sweeps by hand
  after the physics step), guidance. It
  MUST read the raw `Position`/`Rotation` (or compose the root's raw pose with a
  local mount offset). During `FixedUpdate` of frame N, `GlobalTransform` still
  holds the eased pose propagated in frame N-1's `PostUpdate`, so it is stale
  render state here; the avian child-collider pose is one tick stale too.
- Put a system in **Update** (or `PostUpdate`) when it consumes the rendered
  frame -- camera, HUD world-to-screen projection, effects. It reads the eased
  `Transform`/`GlobalTransform`, and every pose in one on-screen computation must
  come from the same frame. A consumer of `PostUpdate`-written state must be
  ordered after its producer.
- Put a system in **FixedUpdate** when what it computes DECIDES a fixed-step
  consequence, **even when the same value is also drawn**. This is the rule that
  is easiest to get wrong, because such a system looks like render-rate work: it
  has an on-screen output, so it reads as belonging beside the camera and the
  HUD. Ask instead whether anything on the fixed clock BRANCHES on what it
  writes. If it does, the state that branch samples advances once per FRAME
  while the branch is taken once per STEP, and the outcome is a function of the
  host's frame rate.

Why gameplay is split across both: the chain runs in `Update` for
render-rate work and in `FixedUpdate` for sim-rate work; the same set order in
both keeps ordering consistent wherever a system lands.

The fixed loop, `Update` and `PostUpdate` run on the SINGLE-THREADED executor
(`AppBuilder::assemble`), so a system there gets no parallelism from its
neighbours - only from its own `par_iter`. That is a deliberate trade for the
schedules' size; the number
behind it is in [Measuring performance](performance.md#the-small-schedules-are-single-threaded-on-purpose).
The same method caps the compute task pool at `nova_core::MAX_COMPUTE_WORKERS`
threads, so the parallelism a `par_iter` can reach is bounded too ([why](performance.md#the-compute-pool-is-capped-at-eight-workers)).

What breaks if a system lands in the wrong schedule -- worked example: a
`FixedUpdate` system reading `GlobalTransform`. `thruster_impulse_system` used to
apply its impulse at the thruster child's `GlobalTransform`, i.e. the previous
frame's eased pose, up to ~2 ticks of ship motion behind the raw physics it was
pushing, while taking thrust DIRECTION from the raw `Rotation` -- mixing both
clocks in one impulse. The application-point error is proportional to velocity;
at speed a COM-centered engine developed an uncompensated lever arm the throttle
balancer could not see, and the measured failure was a zero-true-torque lateral
engine spinning the hull to 7.1 rad/s in 15 frames (0 rad/s after reading the raw
pose). The fix (`thruster_section.rs`, see the comment above `apply_linear_impulse_at_point`)
composes both application point and thrust direction from the root's raw
`Position`/`Rotation`. The same footgun produced the bullet-spew, HUD-jitter and
crosshair-twitch bugs in that family; all were error proportional to velocity,
which is why they only showed at high speed.

Worked example for the third rule -- a DRAWN value that gates a fixed-step
branch. A turret's aim chain solved the intercept, drove the hinges and wrote
the joint pose in `PostUpdate`, which is where a thing you can see belongs. But
`shoot_spawn_projectile` runs in `FixedUpdate` and asks, per tick, whether the
muzzle is inside a 0.92 deg cone of that aim point. The barrel's pose was
therefore a staircase with one step per FRAME, its tracking residual scaled with
the frame period, and the cone is narrower than the residual's span: measured on
`stress_point_defense`, the battery held its trigger 9.7% of the time at 20 fps
and 60.6% at 106 fps -- same scene, same seed, a six-fold difference in how
strong point defence was. Moving the whole chain (solve, hinge controller, joint
sync) onto the fixed clock made the trigger duty 0.811-0.817 across the same
span. Nothing about the aim chain looked like sim work; the tell was that a
`FixedUpdate` system branched on its output. Unlocked player-manual PDC fire
skips the cone check, not the aim chain or the muzzle-pose sample. A player
combat lock requires a finite intercept within round lifetime for the current
lock target and fixed tick. Only that solution gets the faster damped hinge
command. A fallback point can still steer the mount, but cannot open the
fire gate. The hinge controller and per-muzzle cone are unchanged.

Cross-system communication goes through events and observers (Bevy `On<...>`
observers, e.g. the integrity/destruction chain) rather than direct calls. Prefer
adding an event/observer over coupling two systems.

## Assets

`assets/` is **runtime-only** - everything the game actually loads: `shaders/`
(WESL, `.wesl`), `icons/`, `sounds/` (UI chrome: menu clicks + objective chimes),
and the `base/`/`mods/` data (`.nova`). The base game's own art and world audio
live UNDER `assets/base/` (exported `gltf/` models `.glb`, `textures/`,
`sounds/` `.wav` world cues, `banner.png`), referenced by base content with
`self://` and by mods with `dep://base/<path>`. It is the whole directory the
web (Trunk `copy-dir`) and native (`release.yaml`) builds ship, so non-runtime
files must not live here. The Blender SOURCES the `gltf/` models are exported
from live OUT of the shipped tree, in top-level `art/blender/`, because nothing
loads them at runtime. The built-in sections, ships, styles, scenarios and training
lessons ARE data: the Rust builders under
`crates/nova_authoring/src/base_content/` (`sections/`, `ships/`, `styles.rs`,
`scenarios/`, `lessons/`, `assets.rs`) are the single source, and
`cargo run content gen` serializes them to the committed
`assets/base/**/*.nova` (gameplay) and `assets/base/**/*.content.nova`
(presentations and other assets) the game loads like any other bundle.
Never hand-edit the generated files; edit the builders and re-run `gen`.

## Find it in the code

- App assembly, plugin order: `AppBuilder` - `crates/nova_core/src/lib.rs`;
  game binary and CLI flags - `src/main.rs`.
- States: `GameStates`, `PauseStates`, `GameMode` -
  `crates/nova_gameplay/src/lib.rs`; ESC overlay and clock freeze -
  `crates/nova_menu/src/pause.rs`.
- The command modal and the TAB interface: the terminal model -
  `crates/nova_command/src/terminal/state.rs`; the command catalog, parser and
  `CommandChannel` - `crates/nova_command/src/commands.rs`; the dispatcher that
  runs them against the world - `crates/nova_console/src/dispatch.rs`; the `;`
  gesture - `open_command_shell` in `crates/nova_menu/src/pause.rs`; the
  interface's open, close and pane switch - `crates/nova_interface/src/pane.rs`;
  the shared back-out owner - `crates/nova_interface/src/terminal/input.rs`.
- Frame-flow sets: `SpaceshipSystems` - `crates/nova_gameplay/src/plugin.rs`;
  chained in `Update` + `FixedUpdate` by `NovaShipPlugin` -
  `crates/nova_ship/src/lib.rs`.
- Who owns the keyboard: `InputMode`, `ClaimKeyboard` and `InputModeSystems` -
  `crates/nova_ui/src/input_mode.rs`; the editor's claimant -
  `declare_editor_keyboard_owner` in `crates/nova_editor/src/lib.rs`.
- The two damage readings: `DamageLevel` -
  `crates/nova_gameplay/src/integrity/erosion.rs`; `DamageMarks` and the carve
  cost model - `crates/nova_gameplay/src/integrity/carve.rs`.
- Asset gate and mod merge: `GameAssetsPlugin` -
  `crates/nova_assets/src/plugin.rs`; `register_bundles` -
  `crates/nova_assets/src/merge.rs`.
- The training handbook: the lesson format and catalog ordering -
  `crates/nova_training/src/catalog.rs`; the validation both `content lint` and
  the merge run - `crates/nova_training/src/validate.rs`; the screen -
  `crates/nova_menu/src/training.rs`; the progress record and what a won
  scenario proves - `crates/nova_menu/src/training_store.rs`; the base lessons,
  their practice ranges and what each one is `proven_by` -
  `crates/nova_authoring/src/base_content/lessons/`, one file per chapter, and
  `.../scenarios/practice/`; The Long Way Home campaign - `.../scenarios/mainline/`.
  A lesson's `wiki_path` points into the web manual
  under `web/src/`, and `crates/nova_authoring/tests/lesson_wiki_links.rs`
  fails if a page or heading it names stops existing.
- API detail: `cargo doc --open -p nova_core` (any crate from the map works).
