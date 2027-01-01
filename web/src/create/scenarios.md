# Scenario files

A scenario defines one mission, one part of a longer story, or one menu background. Its
`on` blocks are the script. An event starts a handler, filters decide if the handler runs,
and actions change the world.

To make your first scenario, start with
[Create your first scenario](../author-a-scenario/). This page is the reference for the
scenario file.

## File shape

A scenario is a `scenario` declaration in a `.nova` file. You can use one `.nova` file for
each scenario. The base scenarios are in `assets/base/scenarios/`:

```nova
scenario freight_wars/arrival {
  name = "Freight Wars: Arrival"
  description = "Clear the shipping lane."
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [map, hull, inventory])
  on OnStart once start label "Opening" at (0, 120) {
    objective(id = "clear_lane", text = "Clear the shipping lane.")
  }
  on OnDestroyed once lane_cleared {
    filter entity(id = "lane_blocker")
    objective_complete(id = "clear_lane")
    outcome(kind = victory, message = "The shipping lane is open.")
  }
}
```

List the file in the bundle manifest. See [Mod files](../mod-files/) for the folder layout
and the manifest.

The optional fields of a scenario are listed below. A handler has the form
`on <Event> [once <id>] [label "..."] [at (x, y)]`. `label` and `at` set the name and the
position of the handler in the Mod Editor graph. Write each `filter` and each action as one
call.

This page and the other reference pages sometimes show the type name of a filter or an
action, such as `ObjectiveComplete`. In a handler, write this name in snake case, such as
`objective_complete`, and write the fields as named arguments. You can omit the names of
the first arguments if you write them in the order of the field table. For example,
`outcome(victory, message = "...")` is the same as `outcome(kind = victory, ...)`. This table
shows how to write each kind of value:

| value | how to write it |
|---|---|
| one of several names | `victory`, `map` |
| optional value | the value directly, or `none` |
| record, map | `{ x = 1, y = 2 }`, `{ "a" = 1 }` |
| list | `[a, b]` |
| position, tuple | `(1, 2, 3)`, `(a, b)` |
| one of several forms | `spaceship(...)`, `limited(600)` |

Some arguments have a different name from the field in the Rust type, which some error messages
show:

| call | argument | field in the Rust type |
|---|---|---|
| `objective` | `text` | `message` |
| `outcome` | `kind`, `auto_advance` (duration, such as `5s`) | `outcome`, `auto_advance_secs` |
| `narrative_cue` | `speaker` is optional; `dwell` is a duration | `speaker: ""`, `dwell` |
| `entity` filter | `type`, `other_type`; use `ship` for a spaceship | `type_name`, `other_type_name` |

Common spawns have a short form. The ids in these calls are ids of `.nova` designs:
`spawn_ship(id, ship, style, cargo, controller, pos, rot)`,
`spawn_station(id, station, style, cargo, pos, rot)`,
`spawn_asteroid(id, asteroid, radius_m, pos)`, `spawn_zone(id, radius_m, pos)`,
`spawn_light(id, dir, illuminance, color, shadows)` and
`start_timer(key, duration)`. Use `spawn_scenario_object(base = {...}, kind = ...)` to write
all fields of an object. An unknown call, argument or field is a load error.

## Fields

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | The id of the scenario. Campaigns and `NextScenario` use it. Start new ids with your mod id. |
| `name` | string | required | Name shown in the Scenarios menu. |
| `description` | string | required | Details shown for the selected scenario. |
| `cubemap` | asset ref | required | Skybox image, such as `dep://base/textures/cubemap.png` or `self://textures/sky.png`. |
| `thumbnail` | asset ref | none | A 2D image for the menu, such as `"self://thumbnails/x.png"`. Do not use a cubemap. |
| `role` | role | `chapter` | The type of the scenario. See [Roles](#roles). `chapter` is a playable level. The Scenarios menu lists chapters that do not require a session seed. |
| `world` | world | required | The world of the scenario and the interface tabs that it shows. See [World](#world). |
| `watches` | list | `[]` | Queries that update variables automatically. Each entry is `{ variable = "...", query = ... }`. See [Queries and watched variables](../expressions/#queries-and-watched-variables). |
| `keys` | optional list of strings | `none` | The names of the keys in the keybind ribbon: `["LOOK", "DRIVE", "STOP"]`. If you set it, the ribbon shows only these keys until an action sets a different list. It is required for `role = lesson`. An empty list, `[]`, shows no keybind ribbon. If you omit it, the keybind ribbon appears and disappears as in normal flight. See [Key row](#key-row). |
| `music` | `playlist(...)` | dynamic music | Plays a scenario playlist or keeps silence. See [Scenario music](#scenario-music). |
| `on` blocks | handlers | none | The script of the scenario. A scenario without handlers is valid, but nothing happens in it. See [Handler shape](#handler-shape). |

### Scenario music

Omit `music` to let the game choose tracks as the situation changes. Set a playlist to
start music after the opening. The tracks repeat without a pause between them.

```nova
music = playlist(tracks = ["base/the_hunter", "base/unseen"], order = shuffled, in_combat = keep)
```

| Argument | Meaning |
|---|---|
| `tracks` | Required list of [music track IDs](../mod-files/#music-tracks). An empty list keeps silence. Each ID must exist and appear only once. |
| `order` | `ordered` plays the tracks in list order. This is the default. `shuffled` plays each track once per shuffle. |
| `in_combat` | `yield` lets the combat music take over and returns to the playlist or silence after combat. This is the default. `keep` applies the scenario's choice through combat. |

A menu background uses the menu music, so `role = backdrop` cannot declare `music`.
[PlayMusic](../actions/#playmusic) can play a track over the scenario policy.
Starting or retrying a scenario clears the current music. Automatic music waits for
the first second of the scenario and for any cinematic or title card that starts
during that second to finish.

### Key row

The `keys` field sets the keybind ribbon of the scenario. It can contain these names: `INTERFACE`, `LOOK`, `FREE LOOK`, `DRIVE`,
`ROLL`, `STOP`, `RCS`, `RADAR`, `GOTO`, `ORBIT`, `CANCEL`, `DOCK`, `HELM`,
`MINE`, `AIM`, `FIRE`, `TORPEDO` and `RAILGUN`. The keybind ribbon always shows them in this order.
Use [SetRibbonKeys](../actions/#setribbonkeys) to show a different list during
an objective. An empty list hides the ribbon. Cutscenes and title cards hide
it until play resumes.

A name in the row is darker while its key has no effect. `LOOK` and `FREE LOOK` appear only
if the current list includes them. Lint reports an error for an unknown name, a name that appears twice,
and a `lesson` with an empty list or without one.

A skybox is one PNG with six square images, one below the other. A `.png.meta` file next to
the PNG divides it into six layers (see [Base content](../base-content/)). Choose the image
size by the memory that it needs. The game keeps each image uncompressed in video memory and
also in main memory. Images of 1024 px need 24 MB of video memory and 24 MB of main memory.
Images of 4096 px need 384 MB of each. The web build has one memory limit for both. The base
skyboxes use 1024 px.

## Roles

`role` is the type of the scenario. It decides where the player can start the scenario. Lint
also checks it: a campaign can list only `chapter` scenarios, and a lesson can use only a
`lesson` scenario for practice.

| role | meaning | where the player finds it |
|---|---|---|
| `chapter` | A playable level. This is the default. Use it for each normal mission. | The Scenarios menu and campaigns. |
| `backdrop` | A background for the main menu. It sets its own camera, has no player ship, and reports when it is finished. | Only behind the main menu. |
| `lesson` | A practice level for one [lesson](../lessons/) of the Training Handbook. | Only the Practice button of that lesson. |

If you omit `role`, the scenario is a `chapter`.

A menu background must set its own camera. Add a [`SetCamera`](../actions/#setcamera) action
to its `OnStart` handler. The standard position is `(0, 570, 1920)` in meters, and the camera
looks at the origin. In a 4:3 window, this shows about 1,060 m on each side of the origin. If
a `backdrop` has no `SetCamera`, lint reports an error and the main menu does not show it.

A menu background must also report when it is finished. Add a
[`BackdropDone`](../actions/#backdropdone) action at the end of the scene. If the scene has no
natural end, use a timer. The main menu then shows the next background. A `backdrop` without
`BackdropDone`, or with a `NextScenario`, is an error.

A practice level teaches one thing. Follow these four rules, as the practice levels of the
base game do:

- Allow only the controls that the lesson teaches. Disable the other controls in the
  [`capabilities`](../objects/#capabilities) block of the player ship. The keybind ribbon does not
  show a key for a disabled control. For example, the ship in the momentum practice level has no flight
  computer.
- Show only one objective at a time. Write it as one short instruction, and complete it
  before you show the next one. Give it inside a line of dialogue, with the `objective` field of
  [`NarrativeCue`](../actions/#narrativecue), and explain the reason in the same message. The
  message disappears after its reading time. The Comms tab keeps the objective.
- Highlight the key that the player must use with
  [`HintEmphasisSet`](../actions/#hintemphasisset). Remove the highlight with
  [`HintEmphasisClear`](../actions/#hintemphasisclear) when the player finishes that step.
- Make sure that the practice level always ends with an
  [`Outcome`](../actions/#outcome). For a victory, do not add a next scenario, so that the
  player returns to the Training Handbook. For a defeat, use
  [`NextScenario`](../actions/#nextscenario) with the id of the same practice level, so that
  the player can select Retry.

## World

`world` sets the world of the scenario and the parts of the TAB interface that the player can
open. It does not depend on `role`. `world` is required. A scenario without `world` does not
load.

| world | meaning | how the player starts it |
|---|---|---|
| `void(interface = [map, hull, inventory])` | An empty world. It contains only the objects that your handlers spawn. `interface` lists the parts of the interface that it shows. See [Interface](#interface). | This depends on the `role`. |
| `generated(seed = none, bounds = none, extent = unbounded, interface = [map, ..])` | The generated open world. The game loads it around the one player ship that your `OnStart` handler spawns. It uses the seed that the player enters in New Game. Only this world can use [`SpawnStartRole`](../actions/#spawnstartrole). This action spawns the start role of the player, docked at the starting station. The starting station is the nearest allied station. | Only New Game and Load. The Scenarios menu does not show it, a campaign cannot list it, and `--scenario` does not start it. The base game uses it for `base/open_world`. |
| `generated(seed = 42, bounds = {..}, extent = sectors([{ x = 0, y = 0, z = 0 }]), interface = [map, ..])` | A generated world with a fixed seed. It is always the same and has a limited size. The game does not save it. Retry loads it again, and the player cannot use Load last save. | The Scenarios menu and campaigns, as for each `chapter`. |

Both kinds of world list the interface parts that they show. List only the parts that the
scenario uses. For example, omit the Factions tab if the player does not need it.

`extent` is required for each `generated` world. `extent = unbounded` generates all sectors,
as in the open world. `extent = sectors([{ x = 0, y = 0, z = 0 }, ..])` lists the sectors that
the game generates. A sector is a cube with edges of 32 km. A listed sector has the same content as the same
sector of the open world with that seed. All other sectors are empty and have no asteroids,
planets, stations, job targets or encounters. The Sectors view of the Map shows only the
listed sectors. The player can still fly out of the listed sectors. Use `bounds` and an
`OnExit` handler to decide what happens then.

Lint checks these rules for `extent`:

- `sectors([])`, a sector that is listed twice, and a sector that is not connected to the
  first sector through shared faces are errors.
- `sectors(..)` needs a fixed seed (error if it is missing) and should have `bounds` (warning
  if it is missing).
- The `bounds` sphere must be inside the listed sectors, and the player ship of `OnStart` must
  spawn in one of them. If not, lint reports an error. For another object outside these
  sectors, lint reports a warning.

In a `generated` world, `OnStart` must spawn one player ship. No player ship, or two player
ships, is an error. Only a `chapter` can use `seed = none`. A scenario with `role = backdrop`
or `role = lesson` needs a fixed seed, because the menu and the Training Handbook start it
without a seed.

A `generated` world can also have `bounds`, for example `bounds = { position = (0, 0, 0),
radius = 20000 }`. This is a sphere in meters, and the player should stay inside it. The game
creates it as a scenario area with the id `bounds` before `OnStart` runs. When the player leaves
it, the game fires [`OnExit`](../events/#onexit) with `id = "bounds"`. Your handler decides
what happens then. Without a handler, the scenario continues and the game keeps loading
sectors outside the sphere.

```nova
world = generated(
  seed = 1701,
  bounds = { position = (0, 0, 0), radius = 2000 },
  extent = sectors([{ x = 0, y = 0, z = 0 }]),
  interface = [map, hull, inventory, comms],
)
// ... OnStart spawns the one player ship ...
on OnExit {
  filter entity(id = "bounds", other_id = "player_spaceship")
  outcome(kind = defeat, message = "You crossed the line.")
}
```

Lint checks these rules for `bounds`. The radius must be at most 80,000 m, which is half of the
edge of the loaded area (error). A handler must not spawn an object or an area with the name `bounds`
(error). If no `OnExit` handler uses `bounds`, it has no effect (warning). You can copy the
scenario `example/bounds` from the example mod. It has one sector, (0, 0, 0).

### Loose cargo in a generated world

Set `loot_table = "base/open_world_loot"` in `generated(...)` to add loose
cargo near wrecks, asteroid fields and station traffic. Omit the field for a
world without generated loose cargo. The base Open World uses this table.

A loot table uses the [cargo declaration](../cargo/). Give it
one roll, at least one weighted item and no credit payout. Each entry must
have a positive weight and a positive quantity range. Its heaviest stack
must fit in one 1,000 kg canister. The game uses these quantities directly.
Both content lint and the Mod Editor report a missing table or an invalid
entry. The Mod Editor exposes the table ID in the scenario inspector for
generated worlds. You can edit the table itself as a Cargo asset.

The seed decides which fresh sectors contain loot and what the canisters
hold. A visit or save records canisters with the other sector bodies.
Collected cargo stays gone when you return.

For placed loot in a scenario, use a seeded [`PickOne`](../actions/#pickone)
with [`SpawnCanister`](../actions/#spawncanister) choices.

### Interface

Each world lists the parts of the TAB interface that the player can open. If the list omits a
part, the game does not show its tab, its links or its hints, and the arrow keys and
gamepad <kbd>Y</kbd> skip it. Use these ids in the `interface` list:

| id | what it shows |
|---|---|
| `map` | The Map tab, Local view. |
| `hull` | The Hull tab: repair, change key bindings, and rebuild a destroyed section in its original position. |
| `refit` | The Catalogue (Refit) in the Hull tab: add and remove sections at a station. In a `void` world, the scenario must spawn the station. |
| `inventory` | The Inventory tab: the item lists of the ship and of the target, and the details of an item. |
| `strip` | The work on a docked wreck in the Inventory tab: **Strip** and **Refurbish**. Without it, the player can still take the cargo of the wreck. |
| `craft` | The Craft list and the Craft panel in the Inventory tab. |
| `comms` | The Comms tab: open and completed objectives, and all earlier `narrative_cue` messages with the portrait of the speaker. |

The other parts need sectors, owned stations, jobs or civilizations. Only a generated world has
these, so only a generated world can list these parts. They are the Sectors view of the Map,
and the Jobs, Ships, Stations, Production, Research and Factions tabs. Their ids are `sectors`,
`jobs`, `ships`, `stations`, `production`, `research` and `factions`.

With `interface = []`, the player cannot open the interface. <kbd>Tab</kbd> has no effect, and
the flight hints and the objective list do not mention it. A menu background uses `[]`.

```nova
world = void(interface = [map, hull, inventory, craft, comms])
world = generated(
  seed = 7,
  bounds = none,
  extent = unbounded,
  interface = [map, sectors, inventory, jobs, comms],
)
```

Lint reports an error, and the scenario does not load, in these cases:

- The list of a `void` world contains an id that needs a generated world. The message is
  `interface lists Jobs; Jobs needs a generated world`.
- The list contains an id twice.
- The list is not empty and does not contain `map`. The interface opens on the Map.
- The list contains `craft` or `strip` without `inventory`, or `refit` without `hull`.
- A scenario with `role = backdrop` has a list that is not empty.

An unknown id and a world without `interface` are also load errors.

## Handler scope

Write an `on` handler inside a `scenario` to run it only in that scenario. Write a handler
inside `world { ... }` to run it in all generated scenarios that get their seed from New Game
or Load. Scenarios with a `void` world or a fixed seed do not run `world` handlers. A file can
contain several `world` blocks. The game combines their handlers in the order of the
dependencies, the files, the blocks and the handlers. A handler outside a `scenario` or `world`
block is an error.

Some handlers change a rule of the game engine. These are `OnAsteroidMined` with
`spawn_canister`, `OnItemUsed` with `repair_section`, and `OnDestroyed` with
`spawn_canister(cargo = entity.cargo)`. You can write them in a scenario or in `world`. In a
scenario that gets its seed from New Game or Load, a rule in the scenario must not overlap a
`world` rule. If it does, lint and load report an error. Two rules overlap if they match the
same asteroid design, item or destroyed ship. A drop rule without a filter matches all targets
of that type. A handler for a report event, such as `OnMined`, does not change the engine
rule. An engine rule in a scenario works only if the scenario is part of a mod bundle. A
scenario file outside a bundle cannot use it. Edit these rules in the `.nova` text, because
the event graph of the Mod Editor does not support them.

<a id="handler-shape"></a>
## Handler syntax

Each `on` block is one handler: `on <Event> [once <id>] [label "..."] [at (x, y)] { ... }`.

| part | default | meaning |
|---|---|---|
| event | required | The event that starts the handler, such as `OnStart`, `OnUpdate` or `OnDestroyed`. |
| `once <id>` | off | The handler runs only one time: the first time that all its filters pass. The id is required. |
| `filter ...` lines | none | All filters must pass. A handler without filters always runs. |
| action calls | none | The actions run in the order in which you write them, after the filters pass. |
| `label`, `at` | none | The title and the position of the handler in the Mod Editor graph. |

```nova
on OnDestroyed once lane_cleared {
  filter entity(id = "lane_blocker")
  objective_complete(id = "clear_lane")
  outcome(kind = victory, message = "The shipping lane is open.")
}
```

<a id="once---a-beat-that-happens-one-time"></a>
### `once`: run a handler one time

Use `once` for a handler that must run only one time. The game remembers that the handler has
run. Without `once`, you need a variable for this: a `VariableSet` in `OnStart`, a filter that
reads the variable, and an action that changes it.

The game disables a `once` handler the first time that all its filters pass. If the event
fires and a filter does not pass, the handler stays active and can run later.

`once` needs an id: `on OnDestroyed once lane_cleared { ... }`. A handler without `once` can run
many times and has no id. In a scenario, the id is a local name (`[A-Za-z_][A-Za-z0-9_]*`) and
must be unique in that scenario. A handler in a `world` block uses the form `<mod>/<name>`, for
example `once example/raider_collapse`, and the id must be unique in the mod.

A save stores the id of each `once` handler that has run. You can add handlers or change their
order, and the saved progress stays correct. If a save contains an id that the content no longer
has, the game does not load that save.

<details class="explain">
<summary>Show explanation</summary>

Use `once` for things that happen one time: a story message, a new objective, a single spawn, a
change to the next part of the story, or an outcome. An [`OnOutcome`](../events/#onoutcome)
handler fires only one time without it. Do not use `once` for things that repeat,
such as a HUD readout that updates each frame or a warning that can appear again.

Keep a variable if another handler reads it, for example to know that the second wave has
spawned or that the convoy has lost a ship. If only the handler's own filter reads the variable,
delete the variable and use `once`.

After a `once` handler has run, the game does not check it again. It cannot run a second time,
even if the same event fires again in the same frame.

</details>

<a id="sequence---beats-that-follow-each-other"></a>
### `Sequence`: run steps in order

Use one [`Sequence`](../actions/#sequence) action for steps that only wait for a time. It
contains the steps in order, and the game remembers the current step. You do not need a step
counter, a saved time or a separate handler for each step.

```nova
sequence(key = "opening", steps = [{ after = 2 }, { after = 8.4 }])
```

A step runs when its wait time ends. It does not check a condition again. If a step must check
something first, such as whether the fight is still active, use a separate handler with a filter.

<a id="scenario-scripting-chapters"></a>
## Reference pages for scenario scripts

- [Events](../events/): when handlers run and which data each event has.
- [Filters](../filters/): match entities, check expressions and combine conditions.
- [Actions](../actions/): change objectives, objects, story messages, scenarios and state.
- [Scenario objects](../objects/): anchors, asteroids, planets, ships, stations, beacons and
  lights.
- [Variables and expressions](../expressions/): counters, conditions, timers and states.

Use these only in the `on` blocks of a scenario or a `world` block. Campaigns and sections do
not use them.

<a id="lifecycle"></a>
## Scenario lifecycle

1. The game removes the previous scenario's scoped objects and loads the selected scenario.
2. On a new run, the game registers all handlers and fires `OnStart`. On Load, it restores saved scenario state and fires `OnResume`.
3. Events fire while the scenario is active. The actions of a handler run only if its filters
   pass. A `once` handler runs one time, and the save stores its id.
4. When the player changes the scenario or selects Retry, the game removes all objects of the
   scenario. It also clears variables, objectives, story messages, HUD readouts and planned
   scenario changes.

The game does not keep data from one scenario to the next. Design each scenario so that it can
start without data from an earlier scenario.

## Add or replace a scenario

A new id adds a scenario. An existing id replaces the complete scenario, so write all its fields
again. The game does not use the name or the filename to find the scenario.

Each scenario that you add has a row in the Scenarios menu, unless its `role` is not `chapter`.
The later chapters of a story also have a row. Use a campaign to show the chapters under one
title, and use `NextScenario` to start the next chapter.

<a id="check-it"></a>
## Check the scenario with lint

```sh
nix develop --command cargo run content lint --target path/to/your-mod
nix develop --command cargo run --features dev
```

Lint checks target ids, duplicate object ids, prototype references, ship geometry, reserved
variables and other errors. In the game, enable the mod, open the Scenarios menu, and play the scenario.

<a id="common-mistakes"></a>
## Common mistakes with scenarios

- A scenario without a `Light` object is completely dark.
- An unknown field name or a misspelled value is a load error.
- `world` is required in each scenario. `interface` is also required in a `void` world, even if
  the list is `[]`.
- For an optional value, write the value directly or write `none`.
- Set the start value of a variable before a filter reads it.
- Spawn an object before an action uses its id.
- A [`Cinematic`](../actions/#cinematic) with `skippable = true` and steps that change the scenario
  needs an [`OnCinematicSkipped`](../events/#cinematic-endings) handler. Without it, the player
  cannot skip the cinematic, and lint reports a warning.
- `role = backdrop` is for a menu background. The Scenarios menu does not show it. It must set
  its camera with `SetCamera` and report its end with `BackdropDone`. If a campaign lists it, lint
  reports an error.
- `role = lesson` is for a practice level. The player can start it only with the Practice button
  of the [lesson](../lessons/) that names it. If a campaign lists it, lint reports an error. If no
  lesson uses it, lint reports a warning.
- A mod cannot change the scenario that New Game starts. Use the Scenarios menu, a campaign or
  `NextScenario` to start your scenario.
