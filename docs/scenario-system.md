# Scenario / modding system

> How-to companions: [Create your first scenario](https://alexjercan.github.io/nova-protocol/create/author-a-scenario/) to write one
> in `.nova` with existing primitives, or [Extend the scenario engine](guide-extend-scenarios.md)
> to add new event, filter, action, or object kinds in Rust. The exhaustive
> construct-by-construct catalog for authors is the
> [modding reference](https://alexjercan.github.io/nova-protocol/create/reference/); this page is the engine's
> internals.

`crates/nova_scenario` is the data-driven scenario engine, the layer for
missions, objectives, and reactive world behavior. A scenario is a list of
event handlers; each pairs an event with filters (all must pass) and actions
(run in order). It builds on `GameEventsPlugin`/`EventWorld` from
`nova_events`; nova_scenario provides `NovaEventWorld` and the enums below.

Three surfaces write that list: a `.nova` file, a Rust builder under
`nova_authoring`, and the editor's EVENTS mode, which lifts a handler into nodes
and lowers them back on save (`crates/nova_editor/src/event.rs`). All three
produce the same `ScenarioEventConfig`, so nothing below cares which one wrote
it. The editor reads its TOOLTIPS off these configs too: a field's doc comment
is what the field's row says about it, through `bevy/reflect_documentation`.

EVENTS draws those nodes as interlocking blocks, and the canvas is a view: it
holds no second document (`crates/nova_editor/src/ui/canvas/`). A handler is a
hat with no notch, an action a stack block, a sequence or cinematic a C-block
whose steps are C-blocks of their own, a filter a hexagonal boolean, and a value
a reporter with flat ends. Every block box takes the theme's control corner
(square on phosphor, 2 px on hardware); the group colour, the notch and tab, the
C-block bar and the boolean's points tell the kinds apart. The rules of what
fits where live in `event/blocks.rs`: `refusal` answers every drop, and the
palette, the slot lighting and the drop itself all read it. Only a handler
stands alone, because a block outside a handler has no lowering. A handler's
optional `position` is the one thing the canvas adds to the file; the runtime
ignores it, and absence means auto-layout.

A condition with an empty socket has no lowering either. It raises an error in
Problems, which blocks Play, Save and Package until the author fills or removes
it, because a save would otherwise drop the half-built block without a word.

## Scenario structure

- `ScenarioConfig` - `id`, `name`, `description`, `cubemap` (skybox),
  `skybox_brightness` (lux, defaults to `DEFAULT_SKYBOX_BRIGHTNESS`), `role`,
  `world` (which world the scenario runs on, see below), `events`.
- `ScenarioEventConfig` - one handler: `label` (optional, what the handler is
  for in the author's words - the editor's tree reads it beside the trigger),
  `name: EventConfig`, `once` (an authored id, or none for a repeating handler), `filters`, `actions`. `once` retires the handler the first time its filters PASS (not
  the first time its event fires): the loader-spawned entity is despawned, and
  `ScenarioEventConfig::build_handler` is the single place a config becomes a
  runtime handler, so the loader and every headless rig honour the same fields.
- `GameScenarios(HashMap<ScenarioId, ScenarioConfig>)` - all known scenarios,
  populated by `nova_assets` (ready at `GameAssetsStates::Loaded`).
- `CampaignConfig` - `id`, `name`, `scenarios` (ordered member scenario ids,
  each a launchable chapter - naming a non-`Chapter` scenario is a lint
  Error); a first-class content kind (`Campaign((..))`).
- `GameCampaigns(HashMap<CampaignId, CampaignConfig>)` - all known campaigns, the
  ordered campaign->scenario mapping the Scenarios picker groups/launches by,
  populated by `nova_assets` alongside `GameScenarios`.
- `CurrentScenario(Option<ScenarioConfig>)` - the loaded scenario, if any. The
  `scenario_is_live` run condition gates the ship input/section sets on it.

### Which world a scenario runs on

`ScenarioConfig::world` is a `ScenarioWorldType`, one field independent of
`role`:

- `Void((interface: [..]))`: the authored objects are the whole scene, as in
  every backdrop. The field is required; the list
  names the TAB interface parts the run shows, from Map, Hull, Refit,
  Inventory, Strip, Craft and Comms (`InterfaceFeatureType::VOID_WORLD`).
- `Generated((seed: Option<u32>, bounds: Option<(position, radius)>, extent:
  WorldExtentType, interface: [..]))`: the list is required too and may name
  any of the 14 parts. The
  base generator streams sectors around the ONE player ship the scenario spawns
  in `OnStart` (lint refuses zero or two). `seed = none` takes the seed the
  player typed on New Game, carried by `nova_scenario::OpenWorldSession`
  with the start role the player picked and the `StartingStation` New Game
  chose (the nearest living Ally station to the origin; a seed without one is
  refused), which only such a scenario may spawn through `SpawnStartRole`
  (lint Error elsewhere) at that station's berth standoff, where
  `nova_world_base` docks it on a fresh start; it also authors an `OnResume` handler spawning that one player ship and the
  lights (lint Error without one; one player exactly), because a Load fires
  `OnResume` instead of `OnStart`. The open world builds one spawn list and
  hangs it on both;
  only New Game and Load may start such a scenario, so the picker renders no
  row for it, a campaign may not list it, and `--scenario <id>` refuses it at
  boot. `seed = n` is a fixed seed: the scenario is a bounded world the
  picker lists and launches with no session, and it is session-only on every
  build: no world folder, no `WorldSaveSession`, so the pause Retry reloads
  the scenario and Load last save is never offered. Only a chapter may take
  `seed = none`; a backdrop or a lesson range with it is a lint Error, since
  the menu and the handbook start them with no session.

`bounds = (position, radius)` is a sphere in metres the player is meant
to stay in. `configure_scenario_shape` (`loader/wake.rs`) queues it as ONE
scenario area through `ScenarioAreaConfig::bounds` and the same `queue` path
`CreateScenarioArea` uses, under the id `BOUNDS_AREA_ID` (`"bounds"`), before
`OnStart` fires, so the player ship lands inside it and leaving it is an
ordinary `OnExit` with `id: "bounds"`. The outcome is authored, never
hard-coded: the engine ends nothing and clamps nothing, and the world keeps
streaming sectors past the edge. Lint: the radius is at most
`nova_world_base::OPEN_WORLD_BOUNDS_RADIUS_MAX` (the active window's half
edge, Error); a handler spawning its own `bounds` object doubles the id
(Error); a `bounds` no `OnExit` handler or `Sequence` gate filters on is a
sensor with no outcome (Warn). A `Void` scenario cannot carry `bounds`
structurally. The example mod's `example/bounds` is the shipped instance, and
`system_world_bounds` the asserted range.

`extent` is required, with no default: `Unbounded` or `Sectors([cells])`
(`nova_events::WorldExtentType`, beside `SectorCoord`). It says which cells
generate. `NovaLayeredWorld` carries it, and its `generate` returns an empty
manifest for a cell outside the list, so a listed cell holds exactly what the
open world puts there on that seed, and every other cell streams an empty
root. The streaming window does not change. The extent is part of the
generator's equality, so a scenario with another extent re-arms the world.
`bounds` says where the player should stay; `extent` says what exists. The
edge stays open: nothing stops the player at a face.

In a bounded world nothing the world places leaves the extent. A board posts
a job that lays bodies on a leg only when a draw of its leg keeps every body
in a listed cell (`leg_fits_extent` in `nova_world_base/src/jobs.rs`). Else
the slot posts a procurement and logs a warning. An encounter places only in
live cells of the extent, and with none it waits and retries. `clear_chart`
keeps `ChartExtent` (`nova_gameplay`) beside `ChartSectorEdge`. The Sectors
view draws and picks only the extent's cells, hides the layer stepper with
one Y layer, and frames the extent at the centre. A crossing into a cell
outside the extent charts no visit.

Lint for `extent`:

- `Sectors([])`, a cell listed twice, and cells not joined face to face to
  the first are Errors, at lint and at load.
- `sectors(..)` with `seed = none` is an Error, at lint and at load: only the
  open world saves, and it is `Unbounded`.
- `Sectors(..)` with no `bounds` is a Warn.
- In `nova_authoring` (it knows the cell edge), lint only: the `bounds`
  sphere must stay inside the listed cells (Error), the `OnStart` player
  spawn must stand in a listed cell (Error), and another spawned object or
  area outside is a Warn. The base `new_game_scenario` must be `Unbounded`
  (Error).

The example mod's `example/bounds` is the one-sector reference, on cell
(0, 0, 0), and `one_sector_world` its playable example.

Some vocabulary only a generated world can serve: a `Void` has no station
that posts a job board, no civilization and no sector. `GENERATED_WORLD_ONLY`
(`lint/scenario.rs`) is the one list of it, each row with its reason, and a
`Void` scenario that names a row - as a handler's event, a step's `until`
gate, a query or an action - is a lint Error, because the handler could never
run or the action is refused on every run. Today the rows are the four job
events, `OnRelationChanged`, `OnSectorEntered`, the `scenario.sector` query and
the `SetRelation` and `PostJob` actions.

`nova_world_base::sync_open_world` arms `WorldConfig` from this block and the
player ship, and disarms it under a `Void` scenario or none. The base bundle's
`new_game_scenario` must name a scenario whose world is
`Generated((seed: None, extent: Unbounded))`; the content lint checks it, and
`nova_menu::start_new_game_scenario` checks it again on the way into Playing:
a start that takes no session, a start or pick nobody registered, and a
session-seeded scenario reached with no `OpenWorldSession` each log a
`NewGameStartFault` and end the app with an error exit. There is no fallback
to another scenario.

## Loading / unloading (`loader/`)

- `LoadScenario(ScenarioConfig, HullAdmissionType)` - trigger to load: look
  one up in `GameScenarios`, `commands.trigger(LoadScenario::strict(cfg.clone()))`
  (see `examples/systems/system_scenario_grammar.rs`). Only Mod Editor Play
  sends `HullAdmissionType::EditorPlay`; every other load is `Strict`. The
  loader records the load's admission in `LaunchAdmission`, and pause Retry and
  a `NextScenario` switch reload with it. Load tears down the previous
  scenario, spawns the camera, input context, one handler per event (each
  wearing its `ScenarioHandlerIndex`), fires `OnStart`. The camera opens on the
  authored PLAYER spawn, in the chase rig's
  own pose for that hull's envelope (`chase_camera_opening_pose`), so the first
  frame is already the shot the live rig will hold; a scenario with no player
  falls back to 100 m up and 200 m back from the origin. No engine
  light: a scene is lit by the `Light` objects it authors, and one that authors
  none renders black.
- `spawn_scenario_handlers` installs `ActiveEngineRules` before `OnStart` or
  `OnResume`. Every run gets its local rules. Only a generated scenario with
  no fixed seed also gets `world` rules and dispatched world handlers.
  Compilation refuses an engine rule whose target overlaps across these scopes;
  lint and bundle loading use that compiler. Teardown despawns the run's
  entities before removing its rules.
- `ScenarioLoaded` - fired after a load; carries `scenario_id`,
  `handler_count`, `object_count` for smoke-test assertions.
- `ResumedScenario(SavedScenario)` - a world Load's saved scenario state,
  inserted by `nova_world_base::resume_world` before the load. The load whose
  id it names takes it: `open_scenario_run` (`loader/lifecycle.rs`) skips the
  handlers `spent_handlers` lists (the `once` handlers that fired in the saved
  run, named by their authored ids and recorded by `SpentHandlers` from the
  engine's `HandlerRetired` trigger), calls `NovaEventWorld::restore` (clock, variables, objectives,
  story, readouts, timers rebased from their REMAINING seconds), mirrors the
  objectives into `GameObjectives`, restores the story feed and its comms
  display checkpoint together, seeds `SpentHandlers` and `GeneratedMarks`,
  and fires `OnResume` instead of `OnStart`. Global `.nova` `once` handlers
  spend per run in `SpentGlobalHandlers`, by their `<mod>/<name>` id: only the dispatcher runs one, and it records a retired one.
  A global `OnDamage` `destroy_ship` is dispatched too; the compiler requires
  its target to be the filtered ship. `spent_global_handlers` saves the set, a resume
  seeds it before building the global handlers, and a fresh run and teardown
  empty it. Load refuses a world `once` id unless that rule is available
  to the saved scenario. A resumed id that does not match
  the loading scenario is dropped with an error log and `OnStart` fires. A
  save naming a scenario that is not in `GameScenarios` is refused at Load
  (`WorldRefusal::Scenario`). A save on any frame keeps every `Sequence` and
  cinematic at its step with the seconds it waited there, the title card, the
  emphasized dock chips, `PlayerControlSuspended` and
  the area occupants; a Load resumes each mid-step and fires no second
  `OnEnter` for a body saved inside an area. The
  `test_support::open_scenario_run` rig helper opens a fresh or resumed run
  headlessly.
- `UnloadScenario` - tears everything down and clears `CurrentScenario`.
- `ScenarioScopedMarker` - any entity carrying it is despawned (recursively)
  on load/unload. Teardown also runs `NovaEventWorld::clear()` and clears all
  HUD hint emphasis.

Cleanup contract: every entity spawned while a scenario is live must (1) carry
`ScenarioScopedMarker` (all scenario objects do), (2) carry a lifetime
component - `register_scenario_scoping` tags every transient with
`ScenarioScopedMarker` the moment it declares one (`TempEntity` for countdown
transients, `SfxAudioMarker` for SFX one-shots), so projectiles, blasts,
debris, blast cosmetics and still-playing sounds all die with their scenario,
(3) be a child of a scoped entity, or
(4) be torn down by a `Remove` observer (the HUDs on `PlayerSpaceshipMarker`).
Anything else leaks.

A `TempEntity` does NOT clean itself up reliably: its countdown runs on
`Time<Virtual>`, which the pause menu and the outcome overlay STOP. A torpedo
blast that fuzes on the frame the player dies therefore outlives the whole
Defeat overlay and survives Retry, arriving in the reloaded scenario with its
damage intact. Scoping ON the lifetime component, rather than trusting the
lifetime to run out, is what closes that.

### The load warms every hull the scenario can spawn

A section's glTF is resolved by the render observer that builds its mesh child,
so the FIRST ship wearing a hull paid for that hull's art. A hull no `OnStart`
event spawns is therefore cold when its beat arrives: both of `base/menu_duel`'s
corvettes appeared in placeholder art and dressed themselves a moment later.

`preload::scenario_render_meshes` walks the loaded config for `SpawnScenarioObject`
and `ScatterObjects` actions, resolves each ship's `ShipDesignSource` and every
section's `SectionSource` against the two catalogs, and collects the render
meshes. That walk is possible at all because a spawn action carries its object's
WHOLE config inline rather than an id looked up at spawn time, so what a
scenario can spawn is readable before it spawns anything.

Three parts make it work:

- `AssetRef::resolve` is idempotent, so the spawn site is unchanged - it asks
  the `AssetServer` for the same path and gets back a handle that is already
  warm.
- `ScenarioPreload` HOLDS the handles for the scenario's lifetime. Without a
  strong handle bevy frees the mesh again long before the mid-mission spawn.
- The load WAITS: `scenario_has_settled` and the LOADING panel both hold while
  the warm-up is pending. The budget is a NO-PROGRESS one
  (`PRELOAD_STALL_SECS`, 10 s): every handle that settles buys the whole budget
  again, so a big catalog on a cold disk takes as long as it takes, and what
  the budget catches is an asset source that has gone silent. A handle that
  fails, or a load that stops moving, fails the load CLOSED - see below.

Ships are the only object kind involved. A beacon builds primitives, an
asteroid meshes itself on a worker, and a light and an anchor have no mesh at
all. The warm-up is also registered only when
`NovaScenarioPlugin::render` is set: a headless rig builds no mesh children, so
there is nothing to warm and nothing to wait for.

### The load is atomic (`loader/gate.rs`)

A scenario used to start the moment its config landed: its objects arrived over
the following frames, its art after that, and the player had the helm through
all of it. Rocks popped in around a ship already flying, mission time had
already run, and a collision could happen against a body still spawning.

`ScenarioLoadGate` closes that. From `ScenarioLoaded` until the frame the
scenario is built it is `Loading`, and while it is:

- the simulation is HELD - `Clocks::hold(FreezeOwner::ScenarioLoad)` pauses
  `Time<Virtual>` and `Time<Physics>`, so the scenario clock, physics, timers
  and every `Time`-driven system stand still;
- gameplay input and both camera rigs are gated off (`scenario_play_is_free`
  on `SpaceshipInputSystems`, `SpaceshipSectionSystems`, `NovaCameraSystems`
  and `WASDCameraSystems::Sync`) - holding the clocks alone is not enough,
  because a chase camera reads the mouse and a free-fly camera reads held keys
  on REAL time;
- `Time<Real>` keeps running, so the LOADING panel animates.

The release is `scenario_has_settled` PIPED into
`release_when_scenario_is_built`, which is the same condition the panel's own
dismissal reads: the panel cannot come down over a held world, and the world
cannot start behind a panel. The frame that releases is the last frozen one -
its delta was taken while the clocks were held - so the first frame the player
is given is a complete scene at scenario time zero.

A load that FAILS never releases. An explicitly failed handle, or a load that
stops making progress, calls `fail_scenario_load`: the gate goes to `Failed`,
the hold STAYS, and the paths are reported through `ScenarioStartFailure` -
the same `FAILED TO START` overlay the content gate uses, which offers Main
Menu and nothing else. Continuing with placeholder art would hand the player a
scene that is not the one the author wrote, with no way to know it. Leaving
through `UnloadScenario` is the one path out of `Failed`, and it drops the
hold with the scenario that took it.

A load the content GATE refuses never takes a hold at all - `on_load_scenario`
lints the config in hand under the load's admission (`start_errors`) and
returns before `ScenarioLoaded`
fires. A refusal ENDS the scenario it was asked to replace: the teardown runs
and `CurrentScenario` is cleared BEFORE the report is published, the LOADING
panel comes down on the spot, and the report is drawn on a 2D camera of its
own, with the cursor freed for the one button on it. Nothing is left to
simulate behind the modal, which is the point - the report is a dead end, and
the scenario it interrupted is not a fallback the player can be handed back.
The campaign case is a chapter whose next chapter a mod removed.

Mod Editor Play preflights the actual Void payload before leaving the editor.
Its loader still validates required data, IDs and references, including ships
from the editor's session catalog. Hull overlap and inferred topology faults
warn instead of blocking ordinary ships. Retry keeps that launch admission.
File Problems checks the authored world. Package and installed bundle lint
check the project or bundle; loose scenario startup does not compile a bundle
and still uses the strict loader. Editor admission cannot start a generated
world and does not change saves.

## The vocabulary, and who documents it

Three closed enums are the whole authored language, one dispatch match each:

| Enum | File | Trait it dispatches to | Creator reference |
| --- | --- | --- | --- |
| `EventConfig` | `events.rs` | `EventHandler<NovaEventWorld>` (via `From`) | `/create/events/` |
| `EventFilterConfig` | `filters.rs` | `EventFilter<NovaEventWorld>` | `/create/filters/` |
| `EventActionConfig` | `actions/mod.rs` | `EventAction<NovaEventWorld>` | `/create/actions/` |

**The construct-by-construct catalog is `/create/`, not this page.** Every
event's exact firing condition, every filter field, every action's syntax and
defaults are the authored CONTRACT and have to be exact; a second copy here
would be nobody's job to update, and a reader would have no way to tell which
one was true. This chapter covers what the enums do not show.

A config is held together by STRINGS, and to the type system every one of them
is a `String`: `SetAllegiance` names a ship, `TimerCancel` names a timer,
`NextScenario` names a scenario. `Names` (`names.rs`) puts the difference on the
field as a reflect attribute - `#[reflect(@Names::Object)]` and its
`NewObject` / `Variable` / `Timer` / `Objective` / `Scenario` / `Order` /
`Section` siblings - so
anything walking a config by reflection can offer the ids in scope and mark one
that resolves against nothing. The editor's inspector is the reader that exists;
a surface keeping its own list of which field names what goes stale the day an
action is added, which is the failure the attribute removes. A new string field
that refers to something declares what, or it is a blank box.

### Generated bodies: reached by typed id, never by name

A streamed body - a rock, a planetoid, a derelict the world generator placed -
is scenario-SCOPED but deliberately not `ScenarioAddressableMarker`:
`nova_world` reads that marker's absence as "mine to adopt and freeze"
(`frozen.rs::adopt_moving_bodies`, and the save refuses an addressable
persistent body as `UnownedBody`). So no authored id reaches one, and the
`scoped_entities` family never returns one. Instead every streamed body wears
`GeneratedBodyId` (`nova_events::generated`) beside its `EntityId`, at spawn
and at thaw: the cell it was generated in, the generator's stem and an index.
`Display` spells it as the `EntityId` string the body always had
(`sector_n2_0_0_background_rock_3`) and `FromStr` reads exactly that back,
so a payload string that names a generated body is the typed id and nothing
written by hand is.

A fleet escort keeps the `GeneratedBodyId` it wore as its station's worker,
but it is not a cell's body: `PlayerFleetMarker` keeps it out of `adopt_moving_bodies`
and the freeze, `freeze_fleet` (`nova_scenario/src/objects/fleet.rs`) writes
it into `SavedPlayer.fleet`, and the player's spawn thaws it beside the
player, following it. The save refuses a fleet escort on a slot outside
`FLEET_SIDES` or on a slot another escort holds. A neutralized escort loses
the marker and its `AIFollow`, so the next `Adopt` gives the wreck to the cell
it stands in.

Three consequences, each with its owner:

- **Lint refuses the literal.** A `Names::Object` or `Names::NewObject` field,
  or an `Entity` filter id, that parses as a `GeneratedBodyId` is an Error
  naming the field (`lint/scenario.rs::check_object_names`). Such a body exists
  only at runtime, on a seed.
- **A handler binds it from the event.** `ObjectiveMarkerAttach` and
  `ObjectiveMarkerDetach` take `target_id: "$id"` or `"$other_id"`, read from
  the firing event's payload (`actions/mod.rs::bind_object_reference`); the
  bound string parses as a `GeneratedBodyId` and resolves through
  `generated_entity`, the one lookup for streamed bodies. No other reference
  field reads a binding, and lint refuses a `$` spelling anywhere else.
- **The mark outlives the body.** `GeneratedMarks` (`marks.rs`) remembers each
  mark by typed id; `reapply_generated_marks` puts it back on
  `Added<GeneratedBodyId>`, which a thaw is. The map clears with the scenario.
  The world save lists the map (`SavedScenario::marks`) and a resumed load
  puts it back before the first cell streams in.

`system_generated_marks` is the proof: the example mod's `example/survey`
chapter marks a rock through `$other_id`, a one-cell jump retires its sector,
and the thawed body wears the same id and the same chip with the `once`
handler still at one firing.

Events carry identity, not payload-by-position: entities wear
`EntityId(String)` and `EntityTypeName(String)`, and every PAIR event has the
same filter shape - a subject `id` plus an `other_id` / `other_type_name`.
Which entity is the subject is per-event (area against body, well against ship,
target against locker, the hull docked with against the hull that asked), which
is why the filter is one struct rather than one
per event. Lock, orbit, docking and player STOP/GOTO completion events are
one-shot EDGES with no hidden timer behind them: a target switch queues end-old
then start-new, a successful GOTO reports only after physical settle, and a
scenario that needs a continuous hold composes the edges with a keyed timer.

Filters read and never mutate; they take `&NovaEventWorld` and the fired
`GameEventInfo` and return a bool, and every filter on a handler must pass.
Actions take `&mut NovaEventWorld` and run in order. Neither touches the Bevy
`World` directly - see the seam below.

```mermaid
flowchart LR
  Event["Event fires"] --> Filters["Filters gate"]
  Filters -->|all pass| Actions["Actions run"]
  Filters -->|any fail| Stop["No-op"]
  Actions --> Vars["Mutate variables"]
  Actions --> World["Mutate event world"]
  Actions --> Objects["Spawn / affect objects"]
  Filters -->|"all pass + once"| Retire["Handler despawns"]
```

A `once` handler retires on the PASS edge, so a refused event leaves it live
and a beat waiting on a condition keeps every later chance at it. Retirement
is a despawn, which `maintain_handler_index` turns into an index removal
before the next dispatch; the dispatcher also holds a pass-local spent set,
because one drain pass walks the whole queue against a single index snapshot
and two queued events of the same name would otherwise reach the same handler
twice.

### What an action does that its syntax cannot show

Most actions are a straight write into `NovaEventWorld`. Six are not, and the
difference is engine behaviour rather than authored syntax:

- **`Outcome`** is not just an overlay. Setting one puts the app into
  `PauseStates::Paused` for as long as it is set, so physics, AI, weapons and
  timers stop behind the banner while the overlay's own buttons stay live.
  A `Victory` is held in `NovaEventWorld::waiting_win` until `CommsQueue` has
  nothing more to say; the scenario clock runs on. A `Defeat` is set at once.
  Scenario teardown clears it, which also releases the pause.
- **`SetCamera`** has to WIN every frame. It drops `WASDCameraController` and
  pins a `ScriptedCameraPose` that is re-enforced in
  `CameraAuthoritySystems::Override`, because both camera controllers keep
  writing the camera `Transform` otherwise - the same swap the
  player-ship-spawn observer does.
- **No player ship, no camera rig.** When the player's ship is destroyed, the
  chase rig comes off and the camera holds its last pose. Only an app with the
  `ScenarioFreeCamera` resource gets the free-fly `WASDCameraController` there:
  `AppBuilder::with_game_plugins` inserts it for the examples, the game does not.
- **`SetCameraAnchor`** is the same override, SOLVED every frame instead of
  once: `ScriptedCameraAnchor` names an entity, an offset in its local or the
  world frame, and what to look at, and `track_scripted_camera_anchor` rebuilds
  the pose from wherever that entity now is. `ScriptedCameraTransform` is the
  one thing `Override` enforces, so the two pose kinds compose - swapping one
  for the other never drops the camera. Losing the anchor entity releases the
  override rather than freezing the shot, and a `look_at` entity that dies
  falls back to the anchor. It is camera authority ONLY: it issues no helm
  order and does not change input authority.
  `ReleaseCamera` removes both pose kinds. There is nothing to restore because
  the scenario camera IS the player's chase camera - the chase sync keeps
  writing in `CameraAuthoritySystems::Solve` the whole time the override is up,
  so dropping the override hands the view straight back.
- **`SuspendPlayerControl`** sets the shared `PlayerControlSuspended` gate and
  immediately clears held burn, RCS, rotation, radar, combat stance, and weapon
  intent. Player input observers also read that gate because observers bypass
  system-set run conditions. `ResumePlayerControl` lowers it. Both are
  idempotent, and scenario teardown always resumes control. The flight context
  is lowered while suspended; `Always` remains live for pause, menu, and an
  explicitly always-live cinematic-skip binding. Physics, timers, AI, scripted
  orders, and the cinematic do not use the player gate. While control is
  suspended the player's own ship takes helm orders too; `ResumePlayerControl`
  cancels the one that still runs.
- **`SetSkybox`** installs DEFERRED. The skybox setup observer reads the image
  immediately and would panic on a handle that has not loaded, so the action
  only tags the scenario camera with `PendingSkyboxSwap` and
  `apply_pending_skybox_swaps` inserts the real `SkyboxConfig` once the image
  is in. A failed load warns and leaves the sky alone.
- **`NextScenario`** with `linger: true` does not switch on its own: it parks
  the request until something clears the flag. That something is the
  scenario-advance input or an outcome-overlay button, which is how Continue
  and Retry ride a queued switch.

`HintEmphasisSet` is worth one line for the same reason: the keybind dock draws
verbs the ship cannot use dim, so an emphasis on an unavailable verb pulses its
chip in the dim band rather than doing nothing. That is how a tutorial points
at a key before it lights up.

Actions fan out to one submodule per family beside `actions/mod.rs` -
`audio`, `cinematic`, `flow`, `hold`, `jobs`, `mission`, `pick_one`, `sequence`, `ship`,
`spawn`, `relation`, `timer`, `view` - plus `registry`, which is the macro and the table rather than a family.
Adding one is [Extend the scenario engine](guide-extend-scenarios.md).

### A beat chain keeps its cursor in the engine

A BEAT CHAIN is an authored LITERAL key plus an ordered list of
`SequenceStepConfig`s, and its state does not live in the action. Running one
files a `SequenceRun` - key, steps, cursor, the time the step became current -
in the event world beside the keyed timers. The config is immutable and shared
(`Arc<Vec<SequenceStepConfig>>`), so the same chain can be authored once and
started from several handlers.

Two actions are chains. `Sequence` calls `NovaEventWorld::start_sequence`;
`Cinematic` calls `start_cinematic`, which files the same run through the same
`start_run` and adds the ending it owes - whether the player may leave early,
and the events the scene reports when it finishes or is skipped. Name the
mechanism after the CHAIN, not after `Sequence`: an arm that nests steps is
declared in exactly one place, `EventActionConfig::step_chain`, and every
walker in the tree reads it. Add a third chain there and nothing else has to
learn about it.

The cursor CANNOT live in the action: handlers are dispatched from an index
snapshot and an action config is read-only during a pass, so a step counter
held there would be per-fire, not per-run. Keying it by an authored literal
also keeps `content lint` whole-program - no id in authored content is
computed, so the linter still resolves every reference statically.

Three pieces move a chain forward:

- `advance_scenario_sequences` runs in `Update`, chained after
  `sample_scenario_queries` and before `tick_scenario_timers` and
  `fire_on_update`. It drains `take_ready_sequence_step` and runs the actions
  the step returns. Queries are sampled first so a gate filter reads this
  frame's values.
- A step's `until` gate is a real handler. `sequence_gate_handlers` walks a
  handler's actions and spawns one extra `EventHandler` per gated step,
  carrying a private `SequenceGateAction { key, step }`. It is inert unless
  the cursor stands on exactly that step, so a gate cannot open a chain it
  does not belong to, and the gate opens the run rather than running the beat.
  That costs one frame of latency between the gate event and the beat.
- `take_ready_sequence_step` stamps `since = now` on the step it hands back,
  so ONE clock jump delivers at most one step of any one chain. Steps with no
  delay still collapse into a single pass, because the driver loops.

Both waits on a step apply together, and the semantics are WAIT, never SKIP.
That makes a shut gate a soft-lock, which is why a gated step carries a
`deadline`: expiry stops the run and logs an `error!` naming the key, the step
and the event it waited for. `start_sequence` holds the other loud half - a
restart on a live key is refused and logged, because one key is one cursor.

Because a step's action list is a FRAME of its own, every walker that reasons
about frames has to recurse into it: `inline_queries`, `object_count`, the
lint's `collect_declared` / `check_action`, and the per-event spawn-id pass.
The shared helpers are `EventActionConfig::walk` (and `walk_mut`, for a pass
that rewrites) and `ScenarioEventConfig::action_groups`, which returns a
handler's own actions plus one group per step of every chain it starts, however
deeply nested. Any new rule that reasons about "one frame" reads
`action_groups`, not `actions`.

### A pick draws from a stream of its own

`PickOne` runs one of its choices in place, with the event of the handler that
holds it. The draw comes from `NovaEventWorld::pick_rng`. The loader forks that
stream from the seeded `GlobalRng` when a scenario with a `PickOne` opens
(`arm_picks` in `loader/lifecycle.rs`); a scenario without one takes no draw, so
its gameplay stream does not move. `SavedScenario` keeps the stream, and a Load
goes on from the saved draw.

Two choices of one pick never run together. A rule that reads one frame passes
each group through `pick_variants`, which returns the group once per choice.

## Variables and the event world (`world.rs`, `variables.rs`)

`NovaEventWorld` holds the scenario state: variables, objectives,
`next_scenario`, and a queue of deferred command closures. Filters and actions
mutate only this resource, never the Bevy `World`; world access goes through
`world.push_command(|commands| ...)`. Each frame `state_to_world_system` syncs
objectives into `GameObjectives` (write-on-diff), runs a queued non-lingering
`NextScenario` switch, and drains the command queue.

The drain is CHUNKED, not one flush. A chapter's `OnStart` queues a closure per
object, and applying them together cost one ~300 ms frame - a frame nothing can
be drawn on, so the LOADING panel froze on the exact frames it exists to cover.
Commands are applied one at a time until the frame's budget is spent:
`SPAWN_DRAIN_BUDGET` (3 ms), or a fifth of the previous frame's wall time when
that is more (`SPAWN_DRAIN_FRAME_SHARE`). A big scene arrives over several
frames, a slower machine takes MORE FRAMES, and a frame never gives the drain
more than the fifth of itself a 60 Hz frame does - without the share, a machine
drawing a frame a second landed one object a frame and kept a chapter's ships a
wall-clock minute behind its scatter. One command per apply is also what
keeps each object atomic: a ship's sections all land inside one apply, so the
`Added<SectionLinkPoints>` batch the integrity graph and the derived skin key
off is complete the first time they see it.

While commands remain, the scenario is SETTLING (`EventWorld::is_settling`).
The dispatcher holds every handler, and a handler that queues world work stops
the current pass, so no handler ever runs against a world known to be
incomplete. The scenario clock stops, keyed timers do not expire, watches are
not sampled, the `OnUpdate` pulse does not fire, and the LOADING panel stays up.
The world is not yet LIVE, rather than briefly inconsistent. Held events are not
dropped: they dispatch in order on the frame the world goes live.

`scenario_has_settled` - the run condition the clock and the pulse read - holds
for one more reason: the glTF warm-up above. Dispatch is not, so `OnStart`
still fires and the scene still builds while the art arrives; what waits is the
scenario CLOCK, so no mission time passes behind a panel the player cannot see
past. It is also what the load gate releases on, so the panel, the clock and
the simulation hold all come down on one frame and one condition.

Variables are typed literals (`String`, `Number`, `Boolean`) with a small
expression tree: `VariableExpressionNode` (add/subtract), `VariableTermNode`
(multiply/divide), `VariableFactorNode` (literal/name/query/event/parens);
`VariableConditionNode` (less/greater/equal) yields booleans for filters.

`evaluate` takes the event world and the `GameEventInfo` of the event being
handled. The `Event(field)` factor reads one scalar payload field through
`GameEventInfo::field` (text, number, boolean; a map such as `parts` is not
a value). It sees a payload in a handler's filters, a handler's own actions
and a step's `until` filters (the gate's event). A step's actions get an
empty payload from `advance_scenario_sequences`, so lint refuses the factor
there (`lint/scenario.rs::check_payload_reads`). The legal field names come
from `EventConfig::payload_fields`, read off each row's default payload. A
missing field is `VariableError::MissingEventField`: a filter fails closed
and an action logs an error and does nothing.

The tree has a TEXT form (`syntax.rs`): `Display` renders it as
`scenario.elapsed > 90` and `FromStr` parses that back. The authored form is
still the nested calls - the text is what one editor row can hold, and what a tree
row reads as when it is shut. Round trip is the contract in both directions,
parse-of-render and render-of-parse, which is what lets a panel own a condition
without a save quietly rewriting it. The syntax spells the grammar and nothing
more: no operator the crate cannot evaluate, and `a - b - c` parses rightward
because `Subtract(Term, Expression)` nests that way.

The editor takes a condition APART along the same grammar: each operator is one
document node with its two sides as children, and a leaf holds whatever fits one
row of the text form. Those nodes are NOT part of the tree - the Hierarchy shows
the filter and stops - and the canvas draws them as reporters in the filter's
sockets, while the Inspector keeps the whole condition as a page, one row per
node, each writing to its own entity. `Parens` is dropped on the way
in - the nesting says what the brackets said - and put back on the way out
wherever the position needs it, so a sum under a product lowers as `(a + b) * 2`.
What a switched operator cannot hold it does not keep: an operand a value has no
place for is dropped rather than left hanging where no row would show it.

### Two clocks pace a transition

`/create/actions/` documents the three gears a scenario switch has - hard cut,
delayed cut and modal hold. The engine fact underneath them is that they do not
all run on the same clock, which is the only part that is not obvious from the
authored fields:

- A `NextScenario` **delay** ticks on `Time<Virtual>`, the pause-frozen
  scenario clock, so a player who pauses holds the cut. The menu's one-second
  cut after a backdrop's `BackdropDone` (`nova_menu::ambience::
  advance_menu_backdrop`) ticks on the same clock. The scenario raises the flag
  in the `PostUpdate` event drain, and the menu reads it in the next `Update`.
- An `Outcome`'s **`auto_advance_secs`** cannot, because the overlay it belongs
  to STOPS `Time<Virtual>`. It runs on the wall clock instead. A timed banner
  that used the scenario clock would never fire.

Anything that has to keep counting behind a frozen overlay is in the same
position and has the same answer.

### Story pacing is a QUEUE, not a slot

`NarrativeCue` writes into the story log, and the dialogue box says the log one
line at a time: arrival order, each line held for as long as its words and its
hint take to read (`comms_line_secs`), with a bounded queue behind it. That is why a burst
of lines is survivable - but a burst also takes a while to say, so a beat says
one or two short lines. 24 lines wait at most; past that the OLDEST waiting
line is dropped and the overrun is logged once. The log keeps every line, and
the Comms tab shows it.

`Enter` (`message_next`) goes on early: the first press finishes the typing, the
next one goes to the next line. The `Next message` setting picks whether a line
also goes on by itself. In a skippable scene the same key, held for
`CINEMATIC_SKIP_HOLD_SECS`, ends the scene. Lines in a skippable scene also go
on by themselves.

A press past the last queued line sends its story index in `MessagePassed`.
The sequence or cinematic that said the line can start its next beat early.
The beat and any steps that run with it may contain dialogue without
objectives and camera cuts. At least one line must follow. Event gates, keyed
timers, gameplay actions, blended shots, and cinematic endings keep their
waits. The scenario clock keeps its normal rate, and the next step waits for
its full authored delay.

Base scenarios write a talk with `pacing::talk`, which gives each line the
reading time of the one before it.

Two consequences for anything that fires story lines:

- **The box is a HUD surface `nova_scenario` reaches up into.** The reading time
  and its limits live with the HUD, not with the action, which is one of the two
  edges [Architecture](architecture.md) calls out as running the "wrong" way on
  purpose.
- **It is scenario-scoped**, so teardown clears the log and nothing bleeds into
  the next scenario or the menu - the same rule as objectives, HUD readouts and
  hint emphasis.

Field-level detail (`hint`, `dwell` and its clamp, `icon`, the two lint warnings) is
the authored contract and lives in `/create/actions/`.

### Typed queries and watched variables

The engine exposes read-only world state through typed QUERIES, and a scenario
samples one into a WATCHED variable. `/create/expressions/` is the authored
reference for both - the query kinds, their properties, and the beat and wave
shapes built on them. Three mechanism facts sit under it:

- **The watch owns the name.** A watched variable is written by the sampler
  each live, unpaused update, so `VariableSet` on that name is REJECTED while
  ordinary reads - `Name("...")` expressions, `HudReadout` - work normally. A
  variable is therefore either authored or watched, never both.
- **The clock is not created by exposing it.** `nova_scenario` keeps an
  internal scenario clock for keyed timers whether or not any content asks;
  `Scenario(Elapsed)` only publishes it. Both stop together under pause and
  behind the outcome overlay, and both restart on a retry - which is what makes
  a run timer show the FINAL time behind a Victory banner instead of counting
  on under it.
- **`Entity` is strict-single, and unavailability propagates.** Zero matches,
  several matches, or a match missing the property leaves the query
  unavailable, and an expression over an unavailable value fails CLOSED. Missing
  is not zero, which is the difference between a gate that never opens and a
  gate that opens immediately.
- **The entity sampler answers only what something reads.** Sampling walks
  every `EntityId` in the world, so its cost scales with the WORLD - a duel
  carries about 1,800 ids, most of them ship sections - and not with the
  scenario. `ScenarioConfig::entity_queries` lists the distinct entity queries
  at load, over the watches AND the inline expression factors together,
  because an inline query has to be answerable the first time its action runs.
  The sampler skips every id no listed query names and does not run when the
  list is empty. Anything that adds a new place an expression can be authored
  has to be added to `ScenarioConfig::inline_queries` with it.
- **`Bank` is the lean of the wings, not a roll counter.** It is the angle in
  degrees between the ship's own right axis (`+X`) and the world's horizontal
  plane, from 0 to 90. A level ship reads 0 and so does a level ship that is
  upside down; a ship on its side reads 90. A turn with pitch and yaw can lean
  the wings too, so content that teaches a roll asks for a clear bank first
  (over 60) and for level wings after it (under 15). Lint accepts it on a ship
  or a station only.
- **The sector query is published by the world's owner.** `nova_world` knows
  the cell the player stands in, so its `sample_current_sector`
  (`streaming.rs`) writes `Scenario(Sector)` through
  `NovaEventWorld::sample_sector`. It runs in `NovaWorldSystems::Observe`
  after `track_current_sector` and before `ScenarioPulseSystems`, the set
  that holds the sampler-to-`fire_on_update` chain, so an `OnUpdate` handler
  reads the cell of this frame. A `Void` world publishes nothing and lint
  refuses the query there.

Watches freeze under pause and clear at teardown, like every other piece of
scenario-scoped state.

### The `OnUpdate` pulse SLEEPS (`loader/wake.rs`)

`fire_on_update` used to queue an event every frame, and the dispatcher then
walked the whole bucket re-evaluating filters that could not have changed their
answer. It now runs behind a gate, and a scenario with nothing to react to
queues nothing. The rigidbody analogy is exact: the scenario sleeps until
something wakes it.

Two things wake it, both derived at load by `wake.rs` and held in a
`WakeProfile`:

- **A write.** `NovaEventWorld::insert_variable` is the single write path, so
  every write joins a dirty set; the pulse fires when that set meets a variable
  an `OnUpdate` filter reads. What an `OnUpdate` handler WRITES joins what it
  reads, or a counter it advances itself would freeze the moment nothing else
  in the scenario writes.
- **A scheduled time.** `GreaterThan(scenario_elapsed, 95.0)` is known at load,
  so the crossing is scheduled rather than polled. Only a bare clock read
  against a literal schedules; `scenario_elapsed * 2` is arithmetic.

Three properties are worth knowing before reading the code:

- **Nothing is authored.** The filters already declare all of it. An authored
  wake list would be a second source of truth that can disagree with them -
  name two variables, read three, and the handler silently never fires on the
  third. `/create/` does not grow.
- **The default is `EveryFrame`, and it is the fail-safe.** A filterless
  `OnUpdate`, an `Entity` or `Timer` filter, an inline `Query(..)`, a watch fed
  by a per-frame sample, or a clock compared against a variable all fall back to
  the old behaviour. A case the analyser does not understand is SLOW, never
  wrong.
- **The decision is per SCENARIO, not per handler.** The gate either queues the
  event or does not; per-handler gating would mean changing the `nova_events`
  dispatcher. One per-frame handler therefore holds the whole scenario awake,
  and that is sometimes correct - a speed ladder and a HUD countdown are both
  continuous questions.

A `Sequence` step's `until` gate is a real handler the loader spawns, so it is
scanned with the authored ones. A gate waiting on `OnUpdate` that was not a
reason to wake would stall its chain forever.

The Ledger's field trials show both patterns. In
`webmods/the-ledger/ledger_05_freight_lane.nova`, the victory gate reads
`arrived` and `stage`. In `ledger_03_blue_survey.nova`, an active scan
writes `scan_left` for its HUD countdown. That write keeps the pulse awake
until the scan ends or the player leaves its area. Neither pattern needs
an authored wake list.

## Scenario patterns

The engine holds three facts for content - `once`, keyed timers, and a
`Sequence` cursor - and everything past those is one numeric variable plus
`Expression` filters. Two variable idioms recur; both are worked end to end in
the [Gauntlet worked example](#the-gauntlet-worked-example) below. Excerpts
here are verbatim from `webmods/gauntlet/gauntlet.nova`.

`once` and `Sequence` are what a variable is NOT for. A flag whose only reader
is its own filter - seeded in `OnStart`, read by one gate, written by that
gate's own action - is the engine's fact, and `once` carries it. A step
counter whose only job is to keep paced beats in order is the engine's fact
too, and a `Sequence` cursor carries it. Keep a variable where another handler
reads it: an ORDERING counter like `gate` below, driven by where the PLAYER
is, or a signal like "the convoy lost a ship".

### The gate-counter ordering pattern

A single numeric variable acts as a state machine that enforces ORDERED entry:
each stage's handler is guarded on the counter holding that stage's value, and
the last thing the handler does is bump the counter to arm the NEXT stage only.
An event that arrives out of order finds the counter on a different value and
does nothing.

Gauntlet's variable is `gate` (the index of the gate to thread next, `1..=7`).
`OnStart` seeds it:

```text
variable_set(key = "gate", expression = term(factor(literal(number(1)))))
```

Each gate's `OnEnter` handler carries two filters - an `entity` filter that
matches the area/body, and an `expression` filter that pins the counter - so
only the in-order entry fires:

```text
on OnEnter {
  filter entity(id = "gauntlet_gate_1", other_id = "player_spaceship"),
         expression(equal(term(factor(name("gate"))), term(factor(literal(number(1))))))
  objective_complete(id = "gate_1")
  variable_set(key = "gate", expression = term(factor(literal(number(2)))))
  objective_marker_detach(target_id = "gauntlet_gate_1")
  objective_marker_attach(target_id = "gauntlet_gate_2", label = "GATE 2")
  ...
}
```

Because gate 2's handler filters `gate == 2`, flying through gate 3
early - or back through gate 1 again - matches no live handler and is inert. The
`scenario_gate_course` rig's
`gates_advance_only_in_order_and_only_for_the_named_ship` test pins exactly
this on a synthetic course: an out-of-order entry does not advance `gate`.

Use it whenever stages must be visited in sequence (a gate run, a guided tour, a
tutorial's step chain). The campaign uses a `beat` counter for the same purpose.
See [Built-in scenarios](#built-in-scenarios).

### The act-gating pattern

A post-decision event can otherwise flip an already-decided outcome: in Gauntlet
a wreck normally means Defeat, but a wreck that drifts into a rock AFTER the win
must not overwrite the earned Victory. The fix is to guard the Defeat handler on
the same counter, past a terminal value the winning handler sets.

The FINISH handler bumps `gate` one past the last real gate (to `8`, the
terminal done-state). No gate handler matches `8`, and the Victory handlers
are keyed on it:

```text
on OnEnter {
  filter entity(id = "gauntlet_finish", other_id = "player_spaceship"),
         expression(equal(term(factor(name("gate"))), term(factor(literal(number(7))))))
  objective_complete(id = "finish")
  ...
  variable_set(key = "gate", expression = term(factor(literal(number(8)))))
  objective(id = "course_done", text = "Course complete - check your time.")
}
```

The `OnDestroyed` Defeat handler is then guarded `gate < 8`, so a death blast
after the course is finished declares nothing:

```text
on OnDestroyed {
  filter entity(id = "player_spaceship"),
         expression(less_than(term(factor(name("gate"))), term(factor(literal(number(8))))))
  outcome(
    kind = defeat,
    message = "You wore your hull down to nothing on the belt. Line it up and run it again.",
  )
  next_scenario(scenario_id = "gauntlet/run", linger = true)
}
```

The rig's `a_wreck_after_the_finish_declares_nothing` test seeds `gate` to
`8.0`, fires the death, and asserts no outcome and no retry (its sibling
`a_wreck_before_the_finish_declares_defeat_with_a_retry` pins the other half).
Use this whenever a lethal
event can still fire after the scenario is decided (a boss's death explosion
catching the player, a wreck sliding into a hazard): pick a terminal counter
value the winning handler sets, and guard every outcome handler against it.

### The Gauntlet worked example

`webmods/gauntlet` is the reference implementation for both patterns. Trace it
end to end:

- The content file `webmods/gauntlet/gauntlet.nova` - one NEW scenario,
  `gauntlet/run`, with no base overrides; the gate-counter and act-gating
  idioms above live here.
- The time-trial wiring: `OnStart` fires one `HudReadout` on `scenario_elapsed`
  (`Time` format) for a live `mm:ss.s` clock, and seeds a `crash` counter that
  hazard-zone `OnEnter` handlers bump on each graze. Crossing FINISH bumps `gate`
  to its terminal `8`, then TWO `crash`-gated `outcome(kind = victory)` handlers
  keyed on `gate == 8` fire in the same pulse (exactly one matches):
  `crash == 0` earns the CLEAN RUN banner, `crash > 0` the plain finish. The final time is shown by the frozen
  readout behind the banner (the clock stops on the outcome pause), so the banner
  text only has to vary the clean-run line - no message interpolation needed.
- The test rig `crates/nova_assets/tests/integration/scenario_gate_course.rs` - authors a
  synthetic course as a RON string, drives the real handlers, and pins the
  ordered-gate sequencing, the repeatable penalty zone, the two counter-keyed
  win banners, the act-gating and the readout wiring. Run it with
  `cargo test -p nova_assets --test integration scenario_gate_course`. `content lint`
  checks the bundle schema, ids, references and shared balance rules. The
  Gauntlet geometry invariants - non-overlapping gate areas and racing-line
  clearance past each rock's worst-case body - remain manual checks.
- The [first-scenario guide's completed flow](https://alexjercan.github.io/nova-protocol/create/author-a-scenario/#3-plan-one-short-story)
  is the gentler, single-counter cousin of the gate-counter pattern.

## Scenario objects (`objects/`, `ScenarioObjectKind`)

One module per kind under `objects/`, one arm in the `ScenarioObjectKind` match
in `actions/spawn.rs`. The authored fields of each kind - and every trap in
them - are `/create/objects/`; what follows is what the modules have in common.

All share `BaseScenarioObjectConfig` (id, name, position, rotation) and spawn
scoped entities via `base_scenario_object`, which deliberately carries NO body:
each kind declares its own `RigidBody`, and only the asteroid and the planet
opt into `Dynamic` + `TransformInterpolation`. A carved rock also emits new
dynamic bodies at runtime - every piece a crater severs (`CarvedChunkMarker`,
`integrity/chunk.rs`) - so the spawn kinds are not the whole population of a
live scene.

Four engine facts the object configs do not show:

- **`BodyRadius` is DERIVED from the mesh, not read from the config.** Both
  ground kinds publish `radius * unit_extent`, and the two extents are nothing
  alike: an asteroid's noise mesh puts it in `[3.5, 6.0]`, a planet's is
  `1 + relief`, about 1.05. Everything measured off a body - the gravity well's
  clamp, the sphere of influence, an orbit ring, a GOTO standoff - reads that
  derived number, so moving content between the two kinds means carrying the
  DERIVED radius across, not the authored one.

- **Nothing supplies a light.** `Light` is an ordinary spawned kind
  (`objects/light.rs`) and the engine adds none of its own, so a scenario that
  authors no `Light` renders black. This catches every new backdrop.
- **What a rock is MADE of is required, and it decides how it looks.**
  `AsteroidConfig::kind` names a KIND - `rock`, `metal`, `ice` or
  `carbon` - and selects shading and ore yield. A rock's impact
  audio is always `ImpactSurface::Rock`. `objects/asteroid_surface.rs` owns
  the material. The resolved key `base/textures/asteroid.png` selects stock
  paint. Other image keys retain their
  triplanar texture shading. There is no default kind: a missing field fails
  to deserialize, and an unknown ID fails lint and cannot render.
  `ScatterObjects` picks a kind for each copy from an authored weighted mix.
- **A rock has no `health` field, and that is not an omission.** What an
  asteroid is made of IS its durability; the mechanism is
  [below](#how-an-asteroid-carves). It has no `mass` field either: an asteroid
  never SOURCES a gravity well - only a `Planet` or an `Anchor` does - it only
  ever FEELS one, as a plain dynamic body. What it requires instead is an
  explicit `initial_velocity` (`MetersPerSecond3`), same as a `Spaceship`'s:
  checked finite at lint and again at load, with `MetersPerSecond3::ZERO` an authored
  stationary start, not an exemption from gravity. The base-world generator seeds a
  circular orbit only when its full path stays clear of other wells and within
  the well's owning sector. Otherwise it seeds an outward escape inside one
  well or a zero-velocity coast in free space, by the body's position
  (`nova_world_base/clusters.rs::generated_initial_velocity`); a body reachable
  by two wells at once fails generation outright rather than blending them.
  `mass` moved to `Planet` (now REQUIRED) and stayed optional on `Anchor`
  (`None` is a zero-strength well, pure geometry). Both still carry the same
  `mu`, an L^3/T^2 quantity - an SI one would be a THOUSAND times the
  world-unit one - so it stays engine-side in u^3/s^2 with the
  `GravitySettings` cutoff it is measured against. It sets both the pull
  `a = mu / r^2` and the sphere of influence, the distance where that decays to
  `GravitySettings::soi_cutoff_accel` (0.25 u/s^2, which is 2.5 m/s^2), so a
  well is authored by the SOI it should have: `mu = soi_cutoff_accel * soi^2`,
  both terms engine-side. The inspection planetoid's 27 000 buys a 328.6 u
  sphere of influence, and 328.6 u is the 3.29 km the HUD reads. A negative or
  non-finite mass is a `content lint` error and a spawn refusal.
- **Ship section geometry is linted, not clamped.** Unmated collider overlaps
  and broken socket topology are errors in strict content lanes. Mod Editor
  Play (`HullAdmissionType::EditorPlay`) treats those findings as warnings on
  ordinary ships and keeps their sections in place. Station hulls stay strict.
  See [Ship section internals](sections.md).

### How an asteroid carves

An asteroid is the one body in the game with nothing to hide behind. A ship
carves through its cladding and stops at the structure underneath, because a
plate is one cell thick and the hull it is bolted to is a glTF model nothing can
cut. A rock is solid all the way down, so a carve here goes as deep as the hit
deserves.

**One surface, and the marks cut it.** `apply_damage` and `apply_blast_damage`
record `DamageMarks` on the rock node (priced by what the hit absorbed, merged,
budgeted, a blast capped at its own reach). `AsteroidBody::cut`
(`asteroid_solid.rs`) fills the volume under the rock's own facets with
tetrahedra and cuts a hollow out of it for every mark: an icosahedron of the
mark's volume, turned its own way, so a hole is as flat-sided as the rock. What
is left is the ONE surface the rock is drawn with, collided with and weighed by. A hole may be a
dent, a tunnel, an undercut or a cut through the middle, and a facet no crater
touches keeps its exact corners. Where a crater breaks the surface its rim is
raised a little and burnt. Skin keeps its kind paint; a hole's wall wears the
kind's fresh colour, darker with depth.

**Many holes stay many holes.** A rock carries `MarkBudget::ROCK`, 2,048 marks,
where a hull carries 24. At the budget two settled craters that already open
into each other become one (`DamageMarks::dig`), so a tunnel gets wider and the
walls between separate holes stand. A small budget would turn holes into one
pit.

**The field is the ledger.** `pristine_field(seed, radius)` samples the seeded
`RockHeight` into a signed grid. The pristine hull, `BodyRadius` and the facets
come off its mesh: the facets take their corners by a ray from outside, so each
is a chord of that mesh and lies inside the hull. They do not sample
`RockHeight` itself: on a 200 m rock a grid cell is 54 m, and the analytic
surface stands up to 50 m off the field. Mining counts the grid's corners as
ore, and every mark is subtracted from it too, so ore that was shot away cannot
be mined. A mining pulse is cut as the same flat-sided hollow a crater is, from
the sphere the field keeps for it, without a rim or a scorch. What the grid lost
to nothing on record - a piece that came off, or what a v0.19.0 save had mined -
is cut from the solid by the grid's own shape.

**Chips.** Every `CarveSpew` on a rock throws 2 chips (a warhead's 20) in the
kind's fresh colour (`asteroid_impact.rs`, render only), beside
`nova_gameplay`'s dust; sparks burst at the round's contact.

**Saves keep the marks, the mining spheres, the field and the landed surface.**
The facets are rebuilt from the seed and kind. The surface is saved as it stands
with the marks it was cut by, because later marks can be in the field already. A v0.19.0 save
holds a surface this version does not draw; its rock is cut again when it
thaws.

**The grid is kept only while it is needed.** 140 KB on an arena rock and 275 KB
on the biggest the cap allows, and a scenario scatters a hundred rocks most of
which are never touched - so the spawn path meshes the field and DROPS it. The
first hit pays to build it again (tens to hundreds of thousands of noise
samples); from then on nothing resamples.

**The cost model.** The field is engine geometry: every figure in this paragraph is in world units, and the
authored `Meters` radius crosses once on the way in (`pristine_field`).
`FIELD_CELL_WORLD` is 0.5 WORLD units - a 5 m cell - and the cell COUNT is
derived from it, the opposite way round from how this started. A crater is a
world-sized thing (a 4-damage PDC round carves 0.62 u, a 6.2 m sphere, whatever
it lands on), so a grid whose cells grew with the rock could not draw that
round's hole on anything big: 32 cells across a 30 m rock is a 1.02 u cell, four
times the round being fired at it. Cell size sets the ore count and how finely
mining cuts. `FIELD_RESOLUTION_MIN` is 16 and
`FIELD_RESOLUTION_MAX` is 40; the cap BINDS above an authored radius of about
18 m, and what it costs there is the cell (a 30 m rock is gridded at 0.82 u).
A crater's drawn shape does not depend on it. `41^3` corners is 275 KB per carved rock, paid only by
rocks that are hit. `FIELD_MARGIN` is 1.08, only just over 1 because carving
never ADDS material.

**Nothing happens in the frame that asked for it.** The seed and the whole carve
- the cut, the collider, and the geometry of every piece it freed - run on the
async compute pool, at most one job in flight per rock, and the rock keeps the
collider it already had until one lands. What the main thread pays is the sphere
subtraction the mark itself reaches, and then PLACEMENT: one transform and one
spawn per piece. A remesh lands 3 simulated steps after it starts, one more for
every 5,000 triangles of the rock's surface, and one more for every 200 craters
(`remesh_steps`). A rock under held fire takes one new surface in that time
however many rounds land. Those rounds meet the old surface, but dig where the
solid is: a hit flies on along its path through the craters that are not cut yet
(`SolidThrough`, `DamageMarks`). A hit that flies out of the far side digs
nothing. So the wait changes when a hole shows and not its shape. Steps and not
frames: the game waits for a job that is late, and at 200 frames a second a few
frames are too short for it.

`CarveApplyReport` is what holds that line, and it counts GRIDS rather than
milliseconds because a count reads the same on every box. One grid per rock is
its own new solid; one per PIECE means the main thread is holding a
quarter-megabyte field to ask it questions each of which is a scan of all of it.
`bug_carve_apply` cuts a rock in two and holds the count; its swap takes 0.23
ms.

**Severing and death.** The cut finds what no longer hangs together, keeps the
biggest part as the rock and takes the rest out of the field. A piece past
`CHUNK_MIN_VOLUME` becomes a rigid body of its own, with exactly the surface it
had on the rock, carrying `v + omega x r`; anything smaller is announced as a carve and goes out
as dust. Both decisions are the worker's: the threshold is a WORLD volume and the
grid is in the rock's own unit space, so the job is told the scale it cannot see.
When the remaining solid falls under `CHUNK_MIN_VOLUME`, or the surface
comes back empty, the rock inserts `IntegrityDestroyMarker`, fires
`OnDestroyedEvent` itself and despawns its root - so a rock's `OnDestroyed` comes
from `nova_scenario`, not from `nova_gameplay`'s integrity stack.

**`BodyRadius` only ever SHRINKS.** Everything sized off a rock's surface -
standoff distances, orbit clearances, the sphere of influence - was authored
against the pristine radius, so shrinking keeps every one of those valid and
growing would silently invalidate them. The collider density rides along
unchanged, so avian re-derives mass from the volume that is left: a carved rock
is a lighter rock.

**Paint.** Stock kinds on the stock image take per-face vertex paint from
`RockStyle`: seeded tone patches, strata bands, stains and veins, darker
hollows, the fresh colour where a bowl exposed the interior and a dark scorch
ring at its rim. The shader's
`painted` flag then skips the image. Custom images keep triplanar
sampling in the body's own frame. A severed piece is painted the same way and
uses its own origin.

## Built-in scenarios

The builders live under `crates/nova_authoring/src/base_content/scenarios/`.
`main_menu/` gives each menu backdrop its own file. `open_world.rs` builds the
New Game scenario. `mainline/` builds The Long Way Home and `practice/` builds
the lesson scenarios. Each campaign chapter uses `Chapter`, `Level`, and
`Beat` to stage the steps in order. Most beats give only a hint on a line of
WICK (`Beat::new`). A beat starts an objective only with `.goal(..)`, for the
large task that several beats share. `content gen` writes the builders' output
to the committed `assets/base/scenarios/*.nova`, the bundle manifest lists them,
and `crates/nova_assets/src/merge/nova.rs` (`project`, `scenario`) lowers the
compiled `.nova` into `GameScenarios` like any mod's. `content_parity`
pins builders == committed files.

The orbit tracker derives lifecycle edges from live autopilot state. Once the
ship first reaches `Hold` it also sums signed radial-angle changes around the
sticky orbit plane, and each net revolution fires `OnOrbitLap`. Counting starts
at the RING, not at the verb, because the insertion approach curves around the
well and would otherwise bank most of a lap for free. It then survives every
phase the autopilot flies there - `Align` and `Burn` during ORBIT are the
correction that puts the ship back on the ring, not a departure from it - and
is written off only by an absence from `Hold` longer than
`ORBIT_LAP_GRACE_SECS`. So authored lap objectives need no guessed timer, and
one nudge does not silently cost the player three quarters of a revolution.

The docking tracker reads its two edges off the CONNECTION entity rather than
off either hull. `DOCK` builds exactly one connection per pair and every way
out of a dock - either pilot's verb, a shot-off port, a dead ship - despawns that one entity, so comparing a live
connection against the `DockEcho` BOTH hulls carry reports one `OnDocked` and
one `OnUndocked` on every path, with no branch per ending and nothing in
`nova_ship` knowing what a scenario event is. The echo retains the payload, not
the two entities, because the release edge has to name a partner that may
already be gone - which is also why both hulls carry it: a pair whose asking
hull is destroyed still reports through the survivor, and the two echoes are
deduplicated into one release. Only a pair that dies whole falls silent, the
way orbit end and area exit do for a despawned body.

The docking tracker also reads who flies the pair: `OnHelmTaken` and
`OnHelmReleased` come from the player's helm on that connection, and a derelict
gives it at capture. `OnComponentLock` has a tracker of its own in
`loader/trackers.rs`, over the component lock's section. One tracker reports the
player's maneuvers: `OnGotoStart`, the completions, and `OnAutopilotCanceled`
for an autopilot that is gone with no completion.

The hold events cross the crate line the same way ship orders do: a queue
component. `ShipInventoryReports` (`nova_gameplay`) is required by every
spaceship root, and the owning system pushes one report per occurrence - the
cargo intake for a taken or dropped stack, the inventory pane for a confirmed
trade and each purse it moved or a station store or withdraw, the ship pane for a repair, a rebuild, an add, an escort hire, a station buy or a finished strip. Credits have one
choke point, `ShipInventoryReports::change_credits`, which is the only
post-spawn writer and reports nothing for a no-op. `track_ship_inventory_reports`
drains the queue in `FixedUpdate` after `SpaceshipSectionSystems` and fires
`OnPickedUp`, `OnJettisoned`, `OnTraded`, `OnCreditsChanged`, `OnRepaired`,
`OnRebuilt`, `OnAdded`, `OnEscortHired`, `OnStationBought`, `OnStripped`, `OnStored` and `OnWithdrawn`;
a pane report arrives on the next fixed tick, and on the first tick after the
pane closes when the "World in Tab" setting (`InterfaceTimeType::Stops`) holds
the world behind the interface. `OnMined` has no queue: `pulse_mining_beams` (`mining.rs`)
fires it per pulse that flips at least one corner, with the rock as `id` and
the miner as `other_id`, because the pulse is already a scenario-crate system.
The report names the rock's design ID as `asteroid` and omits `item`. Manual
mining always edits the field before it looks up the reward. A missing engine
`.nova` `OnAsteroidMined` handler skips cargo rolls but does not suppress the
cut or its report. Dispatched handlers observe the cut; they do not pay it.

`OnTaken`, `OnGiven`, `OnReloaded`, `OnCrafted`, `OnSectionBound`,
`OnControlSwitched`, `OnRefurbished`, `OnResearched`, `OnStationOrder` and
`OnFleetOrder` cross by OBSERVER: the system that did the work triggers a
gameplay event, and `loader/bridges.rs` fires the scenario event from it. None
of them is a poll, so a Load that restores the state fires none.

The job events cross by OBSERVER, not by queue, because their owners already
raise a gameplay event at each step: the Jobs pane (`nova_interface`) raises
`JobAccepted`, `JobHandedIn` and `JobDropped` with cause `Abandoned`, and the
open world (`nova_world_base`) raises `JobDone` and `JobDropped` with cause
`Lost`. `loader/bridges.rs` observes the four and fires `OnJobAccepted`,
`OnJobDone`, `OnJobHandedIn` and `OnJobDropped` from the `Job` each carries,
through one payload builder, so neither owner names a scenario event and the
four payloads cannot drift. The payload's `kind` is `JobType::name`, one of
`Delivery`, `Salvage`, `Escort`, `Distress`, `Bounty` or `Supply`; a new
job kind reaches scenarios through that name with no bridge change. The
Jobs pane and the Map show the same name, so a renamed kind also renames
the `kind` a scenario filter must match. Only a
board slot posts a `Supply`: `PostJob` and a visit post procurements. Each fires in the command flush of the system
that moved the job. A Load restores `Jobs` in place and raises none of the
gameplay events, so it fires none of these.

`OnRelationChanged` crosses the same way. Every site that steps a civilization's
table relation raises the gameplay event `RelationChanged(RelationStep)` once per
step: `record_offence` and `expire_relations` (`nova_world_base/src/relation.rs`),
the hand-in's merit (`nova_interface/src/jobs.rs`) and the bought Ceasefire
(`nova_interface/src/factions/ceasefire.rs`). `loader/bridges.rs` observes it and
fires `OnRelationChanged` with the civilization's id text and both relation names.
A provocation moves no table relation and a Load restores the table in place, so
neither raises it.

`SetRelation` crosses the other way, by a request. The seed's draw of a relation
(`seeded_relation`) lives in `nova_world_base`, above `nova_scenario`, so the
action cannot write the table. It binds its `body` from the payload, finds
the body and its `TraderMarket`, refuses `unknown_body` or `no_civilization`
through `refuse_action`, and raises the gameplay event
`SetRelationRequest { civilization, relation }`. `apply_relation_request`
(`nova_world_base/src/relation.rs`) calls `CivilizationRelations::set` and raises
`RelationChanged` when the relation moved, so `OnRelationChanged` fires through the
same bridge. An action that binds a payload reference joins
`reads_payload_binding` in `lint/scenario.rs`.

`PostJob` needs no request: the board's state is all in `nova_gameplay`.
The action binds its `station`, refuses `unknown_station`, `no_job_board` or
`duplicate_job`, and calls `JobPostings::post_scenario` with a procurement
under `JobSourceType::Scenario { key }`. From there the job takes the paths
every job takes. `post_station_boards` puts it on the station's `JobBoard`
and retires it after the hand-in or the drop, the Jobs pane accepts it and
hands it in, and the world save carries `JobPostings`. The bridge reads the
key off the `JobId` into `post_key`. A scenario posting has no offer window,
so `JobPostings::offers` answers for it where a slot or a visit posting
reads `remaining`.

`OnSectorEntered` is fired by `nova_world`, the owner of the crossing:
`fire_sector_entered` (`streaming.rs`) reads the `SectorCrossed` messages in
`NovaWorldSystems::Observe`, after `track_current_sector` posts them, and fires
one event per message on the frame the cell changed. The tracker posts no
message on the frame a `WorldConfig` is armed, so the cell a New Game, a Load
or a Retry starts in fires nothing.

`OnItemUsed` crosses by message. `use_consumables` (`nova_ship`) writes one
`ConsumableUsed` per use request, and `fire_item_used` (`loader/bridges.rs`)
reads them after `ConsumableSystems`. Only a `Started` use, which took the item
and started its effect, fires the event; a refusal fires none. A ship root
with no `EntityId` or `EntityTypeName` still uses the item and fires nothing.
Every ship spawned from a scenario object has both, so only a code-built rig
lacks them. An engine `.nova` `OnItemUsed` handler makes the item usable
(`CompiledWorld::usable_items`); a dispatched one only runs after the use.

`OnInterfaceOpened` is fired by `fire_interface_opened` (`loader/bridges.rs`)
on the `PauseStates` transition from `Unpaused` to `Interface`, so a return to
the interface from the command modal and a Load fire nothing. The open world
completes its held `take_a_job` objective there.

### Writing campaign and dialogue text

These rules are for all text that a character says and for all mission text in
the built-in scenarios.

- **WICK is a machine.** WICK reports facts, numbers and instructions: "Oxygen
  is at 2.5 percent. We need ten hull plates". WICK has no feelings, no jokes
  and no opinions. The next rule is for the people.
- **Sound like a person who talks.** Use the active voice and name who acts:
  "We can use the construction bay to rebuild our missing sections", not "Its
  construction bay can rebuild sections". Join short thoughts into one natural
  sentence. A row of three-word sentences sounds like a machine.
- **Do not explain the obvious.** Do not say what the player sees on the
  screen. "The station is ahead, and it is neutral" loses the second half: the
  marker already shows its side.
- **No tagline on an intro card.** A card has the campaign, the chapter title,
  the location and the time, such as "Location: Scrapyard outskirts" and "3
  hours later". It has no third line for mood.
- **Characters do not know the markers.** A beacon or an objective marker is
  there for the player. A character names the real place or thing: "Get behind
  the big asteroid", not "Fly to the beacon".
- **No spoilers.** A line, an objective or a menu text does not tell what
  happens later.
- **Leave room.** Quiet flight is part of a mission. Do not queue one line
  behind the other, and delete an exchange that tells the player nothing.
- **Hints are for steps, objectives for tasks.** An objective makes a sound and
  shows a popup. Put the small step, and its key, in the hint of a line.
- **Size a beacon for its distance.** A beacon of a near path, with an area up
  to 60 m, has a radius of 4 m. An area up to 200 m gets 10 m, and a far
  destination gets 20 m.
- **Name a key one time.** After the first mission, name a key only in the line
  that introduces it. Write it as `{key:...}`, so the text shows the binding
  that the player uses.

## Adding new pieces

- Event: event + info structs in `nova_events/src/lib.rs`, an `EventConfig`
  variant in `events.rs`, and something that fires it (engine-driven events
  live in `loader/` - `OnStart` in `lifecycle.rs`, `OnUpdate` in `clock.rs`,
  the orbit/lock/docking trackers in `trackers.rs`; area events in
  `objects/area.rs`;
  `OnNeutralized` fires from `nova_gameplay`'s integrity stack, a rock's
  `OnDestroyed` from `objects/asteroid_carve.rs` when its field is exhausted,
  the hold events from `track_ship_inventory_reports` in `trackers.rs`,
  `OnMined` from `mining.rs`, the job events and `OnRelationChanged` from the
  observers in `loader/bridges.rs`, `OnItemUsed` from `fire_item_used` there,
  and `OnSectorEntered` from `nova_world`'s
  `fire_sector_entered`). An event only a generated world can raise also gets a
  row in `GENERATED_WORLD_ONLY`. A new occurrence below `nova_scenario` pushes a
  `ShipInventoryReport` variant; it does not get a second queue.
- Action: config struct + `EventAction<NovaEventWorld>` impl in the right
  `actions/` submodule (`audio`/`cinematic`/`flow`/`hold`/`jobs`/`mission`/
  `sequence`/`ship`/`spawn`/`relation`/`timer`/`view`), plus a row in the `registry::scenario_actions!`
  table in `actions/mod.rs`. The `EventActionConfig` variant is GENERATED from
  that row - writing one by hand collides with the macro. An action that can
  be impossible at run time checks before it writes and calls `refuse_action`
  (`actions/hold.rs`) with an `ActionRefusalType`: it logs the error and
  fires `OnActionRefused`. A new reason is a new variant there.
- Filter: same pattern in `filters.rs` (`EventFilterConfig`).
- Object: a module under `objects/` (config + bundle function, plugin in
  `objects/mod.rs`) plus a `ScenarioObjectKind` variant/match in
  `actions/spawn.rs`. Its `*_TYPE_NAME` const goes in `nova_events`, beside
  `EntityTypeName`, so readers below `nova_scenario` can match on it.

## Find it in the code

- Engine plugin: `NovaScenarioPlugin` - `crates/nova_scenario/src/lib.rs`;
  generic dispatch: `EventHandler` - `crates/nova_events/src/engine.rs`.
- Vocabulary enums: `EventConfig` - `crates/nova_scenario/src/events.rs`;
  `EventFilterConfig` - `crates/nova_scenario/src/filters.rs`;
  `EventActionConfig` - `crates/nova_scenario/src/actions/mod.rs`.
- The state seam: `NovaEventWorld` - `crates/nova_scenario/src/world.rs`;
  variables and expressions - `crates/nova_scenario/src/variables.rs`; their
  text form: `crates/nova_scenario/src/syntax.rs`.
- What an authored string names: `Names` -
  `crates/nova_scenario/src/names.rs`; the editor that reads it -
  `crates/nova_editor/src/event.rs` (the script as nodes).
- Loading and scoping: `ScenarioLoaderPlugin`, `ScenarioScopedMarker`,
  `scenario_is_live` - `crates/nova_scenario/src/loader/mod.rs`; the glTF
  warm-up: `ScenarioPreload`, `scenario_render_meshes` -
  `crates/nova_scenario/src/loader/preload.rs`; the load hold and its failure:
  `ScenarioLoadGate`, `scenario_play_is_free` -
  `crates/nova_scenario/src/loader/gate.rs`; what the pulse wakes for:
  `WakeProfile`, `configure_scenario_shape` -
  `crates/nova_scenario/src/loader/wake.rs`.
- Objects: `ScenarioObjectsPlugin` - `crates/nova_scenario/src/objects/mod.rs`;
  kind dispatch: `ScenarioObjectKind` -
  `crates/nova_scenario/src/actions/spawn.rs`.
- Asteroid carving: `AsteroidField`, `carve_asteroid_fields`, `pristine_field` -
  `crates/nova_scenario/src/objects/asteroid_carve.rs`; the mesher underneath:
  `SignedField` - `crates/nova_gameplay/src/mesh/field.rs`; the cost of the
  material itself: `DAMAGE_PER_UNIT_VOLUME` -
  `crates/nova_gameplay/src/integrity/carve.rs`.
- Asteroid kinds: `AsteroidKindId`, `AsteroidKind`, `asteroid_kind_look`,
  `ASTEROID_KINDS` -
  `crates/nova_scenario/src/objects/asteroid_kind.rs`; the surface they drive:
  `AsteroidSurfaceMaterial` - `crates/nova_scenario/src/objects/`
  `asteroid_surface.rs` and `assets/shaders/asteroid_surface.wesl`.
- API detail: `cargo doc --open -p nova_scenario` (event engine:
  `-p nova_events`).
