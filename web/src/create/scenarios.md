# Scenario files

A scenario defines one playable mission, continuation, or menu backdrop. Its
`events` list is the script: events decide when a handler runs, filters decide
whether it applies, and actions change the world.

For a guided first mission, start with
[Create your first scenario](../author-a-scenario/). This page is the scenario
file reference.

## File shape

A scenario is a `.nova` `scenario` declaration. A mod may keep each scenario
in its own `.nova` file. The base scenarios are in `assets/base/scenarios/`:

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

List the file in the bundle manifest. See [Mod files](../mod-files/) for the
folder and bundle shape.

The optional scenario fields are `role`, `thumbnail`, `skybox_brightness` and
`watches = [...]`. A handler is `on <Event> [once <id>] [label "..."] [at (x, y)]`;
`label` and `at` place it in the Mod Editor graph. Each `filter` line and each
action is one call.

Every filter and action in this page takes the snake-case variant name as its
call and the RON fields as named arguments. Leading arguments may be
positional: they fill the fields in RON order, so
`outcome(victory, message = "...")` is `outcome(kind = victory, ...)`. The
values follow the RON shapes:

| RON | `.nova` |
|---|---|
| `Victory`, `Map` | `victory`, `map` |
| `Some(x)` / `None` | `x` / `none` |
| `(x: 1, y: 2)` struct, `{"a": 1}` map | `{ x = 1, y = 2 }`, `{ "a" = 1 }` |
| `[a, b]` | `[a, b]` |
| `(1.0, 2.0, 3.0)`, `(a, b)` tuples | `(1, 2, 3)`, `(a, b)` |
| `Spaceship((...))`, `Limited(600)` | `spaceship(...)`, `limited(600)` |

Some fields read better under another name:

| call | `.nova` argument | RON field |
|---|---|---|
| `objective` | `text` | `message` |
| `outcome` | `kind`, `auto_advance` (duration, such as `5s`) | `outcome`, `auto_advance_secs` |
| `narrative_cue` | `speaker` may be left out; `dwell` is a duration | `speaker: ""`, `dwell` |
| `entity` filter | `type`, `other_type`; `ship` is a spaceship | `type_name`, `other_type_name` |

A short form exists for common spawns. Its ids are `.nova` designs:
`spawn_ship(id, ship, style, cargo, controller, pos, rot)`,
`spawn_station(id, station, style, cargo, pos, rot)`,
`spawn_asteroid(id, asteroid, radius_m, pos)`, `spawn_zone(id, radius_m, pos)`,
`spawn_light(id, dir, illuminance, color, shadows)` and
`start_timer(key, duration)`. `spawn_scenario_object(base = {...}, kind = ...)`
takes the full object form. An unknown call, argument or field is a load error.

## Fields

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | Stable scenario key used by campaigns and `NextScenario`. Prefix new ids with your mod id. |
| `name` | string | required | Name shown in the Scenarios menu. |
| `description` | string | required | Details shown for the selected scenario. |
| `cubemap` | asset ref | required | Skybox image, such as `dep://base/textures/cubemap.png` or `self://textures/sky.png`. |
| `thumbnail` | asset ref | none | Plain 2D menu image, such as `"self://thumbnails/x.png"`. Do not use a cubemap. |
| `role` | role | `chapter` | What the scenario IS - see [Roles](#roles). `chapter` is a level and the only role the Scenarios list shows. |
| `world` | world | required | Which world the scenario runs on, and which interface tabs it shows - see [World](#world). |
| `watches` | list | `[]` | Read-only queries sampled into auto-updating variables, entries of `{ variable = "...", query = ... }`. See [Queries and watched variables](../expressions/#queries-and-watched-variables). |
| `on` blocks | handlers | none | Scenario script. None is valid but does nothing. See [Handler shape](#handler-shape). |

A skybox is six square faces stacked vertically in one PNG, with a `.png.meta`
sidecar that cuts the stack into six layers (see
[Base content](../base-content/)). Size the faces for the memory they cost, not
for the detail the source can give: every face is uploaded uncompressed, and the
sidecar keeps the decoded pixels in main memory as well, so 1024 px faces cost
24 MB of video memory AND 24 MB of main memory, and 4096 px faces cost 384 MB of
each. On the web build both halves come out of the same budget. The base skies
ship at 1024.

## Roles

`role` says what kind of thing the scenario is. It decides where the game offers
it, and it is checked: a campaign may only list `chapter`s, and a lesson may only
practise in a `lesson`.

| role | what it is | where it is offered |
|---|---|---|
| `chapter` | A level. The default, and what you want unless you are writing menu scenery or a training range. | The Scenarios list, and campaigns. |
| `backdrop` | Menu scenery: it poses its own camera, hands the player no ship, and reports when its act is done. | The main-menu backdrop rotation, and nowhere else. |
| `lesson` | A focused practice range for one handbook [lesson](../lessons/). | That lesson's Practice button, and nowhere else. |

Omit `role` and the scenario is a `chapter`.

A menu backdrop POSES ITS OWN CAMERA: author a
[`SetCamera`](../actions/#setcamera) in its `OnStart` (the reference shot is
`position: (0, 570, 1920)` in meters, looking at the origin, which frames
about 1,060 m either side of the origin in a 4:3 window). A backdrop without
one is a content Error and never enters the menu rotation - the menu derives
no pose of its own.

A menu backdrop REPORTS WHEN ITS ACT IS DONE: author a
[`BackdropDone`](../actions/#backdropdone) where the act ends (a scene with no
natural ending times itself out). The menu then picks the next backdrop. A
backdrop without one, or with a `NextScenario`, is a content Error.

A practice range TEACHES ONE THING, and owes the player four things the four
ranges in the handbook show:

- It hands over only the verbs its lesson names. Withhold the rest in the
  player ship's [`capabilities`](../objects/#capabilities) block, so the
  momentum range carries no flight computer at all and the keybind chip for a
  verb the player must not press is never drawn.
- It posts ONE objective at a time, one short imperative line, completed before
  the next is posted. The objective chip is a notification that leaves once it
  has been read ([`ObjectiveChipHold`](../actions/#objectivechiphold) is the
  one exception), so the REASON goes to the comms stack in a
  [`NarrativeCue`](../actions/#narrativecue) from the range's own voice, not
  onto the board.
- It lights the verb in hand with
  [`HintEmphasisSet`](../actions/#hintemphasisset), and clears it with
  [`HintEmphasisClear`](../actions/#hintemphasisclear) when that beat is done.
- It ENDS. Every path reaches an [`Outcome`](../actions/#outcome): a Victory
  with nothing queued, so the overlay sends the player back to the handbook,
  and a Defeat that [`NextScenario`](../actions/#nextscenario)s the range
  itself, so the overlay offers Retry.

## World

`world` says which world the scenario runs on, and with it which parts of the
TAB interface the player gets. It is independent of `role`. Every scenario
writes it; a scenario with no `world` line does not load.

| world | what it is | who starts it |
|---|---|---|
| `void(interface = [map, hull, inventory])` | No streamed world: the objects your handlers spawn are the whole scene. `interface` lists the interface parts it shows - see [Interface](#interface). | Whatever the role says. |
| `generated(seed = none, bounds = none, extent = unbounded)` | The generated open world, streamed around the one player ship your `OnStart` spawns, from the seed the player typed on New Game. Only this world may use [`SpawnStartRole`](../actions/#spawnstartrole), which spawns the start role the player picked beside the seed's starting station, the nearest allied one, where the world docks it. | New Game and Load only: the Scenarios list hides it, a campaign may not list it, and `--scenario` refuses it. The base `base/open_world` start. |
| `generated(seed = 42, bounds = {..}, extent = sectors([{ x = 0, y = 0, z = 0 }]))` | The same generator on a fixed seed: a bounded world that always comes up the same. Session-only: it makes no saved world, Retry reloads it, and Load last save is not offered. | The Scenarios list and campaigns, like any chapter. |

A generated world shows every interface part and writes no `interface` list.

Every `generated` world writes `extent`; a world with no `extent` does not
load. `extent = unbounded` fills every cell, as the open world does.
`extent = sectors([{ x = 0, y = 0, z = 0 }, ..])` lists the 32 km cells that
generate. A listed cell holds exactly what the open world puts there on that
seed. Every other cell is empty space: no body, no job leg, no encounter.
The Map's Sectors view draws only the listed cells.
The edge stays open, so author `bounds` and its `OnExit` to say what
happens when the player flies out.

Rules the content lint checks for `extent`:

- `sectors([])`, a cell listed twice, and a cell not joined face to face to
  the first are Errors.
- `sectors(..)` needs a fixed seed (Error) and should have `bounds`
  (Warning).
- The `bounds` sphere must stay inside the listed cells, and the `OnStart`
  player ship must spawn in one (Errors). Another object outside them is a
  Warning.

A generated world must spawn EXACTLY ONE player ship in `OnStart`; zero or
two is a content Error. Only a chapter may take `seed = none`: a `role =
backdrop` or `role = lesson` scenario with it is a content Error, because the
menu and the handbook start those with no seed.

`generated` also takes an optional `bounds = { position = (0, 0, 0),
radius = 20000 }`, a sphere in meters the player is meant to stay in. The
loader spawns it as a scenario area with the id `bounds` before `OnStart`
runs, so leaving it is an ordinary [`OnExit`](../events/#onexit) with `id =
"bounds"`, and what happens then is yours to author: the engine ends
nothing on its own, and the world keeps streaming sectors past the edge.

```nova
world = generated(
  seed = 1701,
  bounds = { position = (0, 0, 0), radius = 2000 },
  extent = sectors([{ x = 0, y = 0, z = 0 }]),
)
// ... OnStart spawns the one player ship ...
on OnExit {
  filter entity(id = "bounds", other_id = "player_spaceship")
  outcome(kind = defeat, message = "You crossed the line.")
}
```

Rules the content lint checks: the radius may not exceed 80,000 m, the half
edge of the streamed window (Error); no handler may spawn its own object or
area named `bounds` (Error); a `bounds` that no `OnExit` handler reads does
nothing and is a Warning. The example mod's `example/bounds` is the copyable
instance: one sector, cell (0, 0, 0).

### Interface

A void world lists the parts of the TAB interface the player gets. A part it
leaves out is gone: no tab, no <kbd>M</kbd> stop, no link or hint to it.

| id | what it shows |
|---|---|
| `Map` | The Map tab, Local view. |
| `Hull` | The Hull tab: repair, rebind, and rebuild of a lost section in its own slot. |
| `Inventory` | The Inventory tab: the ship and Target lists and the item detail. |
| `Craft` | The Inventory tab's Craft list and Craft panel. |

The other parts read sectors, stations, jobs or civilizations, which only a
generated world has, so only a generated world shows them: the Map's Sectors
view, the Hull tab's Catalogue (Refit), and the Jobs, Ships, Stations,
Production, Research and Factions tabs. Their ids are `Sectors`, `Refit`, `Jobs`,
`Ships`, `Stations`, `Production`, `Research` and `Factions`.

`interface: []` shows nothing: <kbd>Tab</kbd> does nothing, and the flight
hints and the objective list do not name it. A menu backdrop writes `[]`.

```nova
world = void(interface = [map, hull, inventory, craft])
```

Rules the content lint checks, each an Error that also stops the scenario at
load: an id only a generated world shows (`interface lists Jobs; Jobs needs a
generated world`); an id listed twice; a non-empty list without `Map`, where
the interface opens; `Craft` without `Inventory`; a `role: Backdrop` with a
non-empty list. The parse refuses an unknown id, a `Void` with no `interface`
and a `Generated` world with one.

## Handler scope

Put an `on` handler inside a `scenario` to run it only there. Put a catalog
handler in `world { ... }` to run it only in generated scenarios that take
their seed from the session (New Game and Load). Void and fixed-seed scenarios
do not get catalog handlers. A file can contain multiple `world` blocks;
their handlers merge in dependency, file, block and handler order. A handler
directly at the file root is an error.

The engine forms are `OnAsteroidMined` with `spawn_canister`, `OnItemUsed`
with `repair_section`, and `OnDestroyed` with `spawn_canister(cargo = entity.cargo)`.
They can be local or in `world`. Lint and load refuse a local engine rule
that overlaps a `world` rule in a session-seeded scenario. Rules overlap if
they match the same asteroid design, item or destroyed ship. An unfiltered
drop rule covers every target of that type. A report handler such as `OnMined`
can listen without changing the engine rule. Local engine rules need a linked
bundle. A loose scenario file cannot use these rules; edit them in `.nova` text,
not in the Mod Editor's event graph.

## Handler shape

Each `on` block is one handler: `on <Event> [once <id>] [label "..."] [at (x, y)] { ... }`.

| part | default | meaning |
|---|---|---|
| event | required | Trigger such as `OnStart`, `OnUpdate`, or `OnDestroyed`. |
| `once <id>` | off | Retire this handler the first time its filters pass. The id is required. |
| `filter ...` lines | none | Every filter must pass. No filter always passes. |
| action calls | none | Commands run in written order after the filters pass. |
| `label`, `at` | none | The editor's heading and graph position for the handler. |

```nova
on OnDestroyed once lane_cleared {
  filter entity(id = "lane_blocker")
  objective_complete(id = "clear_lane")
  outcome(kind = victory, message = "The shipping lane is open.")
}
```

### `once` - a beat that happens one time

A beat that can only happen once says so, and the engine holds the fact.
Without `once` the same handler needs a flag of its own: a `VariableSet` in
`OnStart` to seed it, a filter reading it, and an action writing it - three
lines of ceremony that are about the machine, not about the game.

`once` retires the handler the first time its filters PASS, not the first time
its event fires. A refused event leaves it live, so a beat waiting on a
condition still gets every later chance at it.

`once` takes a stable id: `on OnDestroyed once lane_cleared { ... }`. A
handler with no `once` repeats and has no id. Inside a scenario the id is a
local name (`[A-Za-z_][A-Za-z0-9_]*`) and must be unique in that scenario. A
handler in a `world` block uses `<mod>/<name>`, for example
`once example/raider_collapse`, and the id must be unique across the mod.

A save records a spent handler by its id, not by its position. You can insert
or reorder handlers and the saved progress still holds. If a save names an id
that the content no longer has, the game refuses to load that save.

<details class="explain">
<summary>Show explanation</summary>

Use it for anything with a single occurrence: a story line, an objective post,
a one-time spawn, an act transition, an outcome. Leave it OFF for anything
that genuinely repeats - a per-frame HUD readout, a re-armable warning, a
cycle a player can ride more than once.

Keep a variable only where it is a SIGNAL another handler reads ("wave two is
on the board", "the convoy lost a ship"). Delete it where its only reader was
its own filter - that is what `once` replaces.

A retired handler is gone: it stops being walked every frame, and it cannot
fire again even if the same event repeats in the same frame.

</details>

### `Sequence` - beats that follow each other

A run of beats that only wait for LATER is one
[`Sequence`](../actions/#sequence) action holding the ordered steps. The
engine holds the cursor, so the chain needs no step counter, no stamped
deadline, and no handler per beat.

```nova
sequence(key = "opening", steps = [{ after = 2 }, { after = 8.4 }])
```

Keep a HANDLER where the beat must still ASK something when it lands - which
of two lines to speak, whether the fight is still live. A step runs when its
wait ends; only a handler re-checks.

## Scenario scripting chapters

- [Events](../events/) - when handlers run and what entity data they carry.
- [Filters](../filters/) - entity matching, expression conditions, and logic.
- [Actions](../actions/) - objectives, spawning, story, flow, and state changes.
- [Scenario objects](../objects/) - asteroids, planets, ships, beacons, and
  lights.
- [Variables and expressions](../expressions/) - counters, conditions, clocks,
  and state machines.

These constructs apply only inside a scenario's `events` list. Campaign and
section items do not use them.

## Lifecycle

1. The game tears down the previous scenario and loads the selected scenario.
2. All handlers are registered, then `OnStart` fires.
3. Events fire while the scenario is active. Filters gate actions, and a
   `once` handler retires the first time its filters pass. The save records
   it by id.
4. A switch or retry removes all scenario-scoped objects and clears variables,
   objectives, story messages, HUD readouts, and pending transitions.

Nothing persists automatically between scenarios. Put shared progression in
separate content or design each scenario to start from a complete state.

## Add or replace a scenario

A new id adds a scenario. Reusing an existing id replaces the whole scenario;
it is not a field-level patch. Names and filenames do not affect matching.

Every scenario you add is a row in the Scenarios list, unless it declares a
`role` other than `chapter`. A continuation chapter is a row too: use a campaign
to group the chapters under one header, and `NextScenario` to play on into the
next one.

## Check it

```sh
nix develop --command cargo run content lint --target path/to/your-mod
nix develop --command cargo run --features dev
```

The lint checks target ids, duplicate object ids, prototype references, ship
geometry, reserved variables, and other errors that the parse alone cannot
find. In the game, enable the mod, open Scenarios, and play the visible entry.

## Common mistakes

- A scenario with no `Light` object renders black.
- Unknown fields and misspelled enum variants are parse errors.
- Every scenario writes `world`. A void writes its `interface` list, even
  when it is `[]`.
- An optional value is the value itself, or `none`.
- Initialize variables before filters read them.
- Spawn an object before an action targets its id.
- `role = backdrop` is menu scenery, not a level. It is left out of the
  Scenarios list, it must pose its own camera with `SetCamera` and report its
  finished act with `BackdropDone`, and a campaign that names one is a lint
  error.
- `role = lesson` is a practice range, reachable only from the
  [lesson](../lessons/) whose Practice button names it. A campaign that names
  one is a lint error too, and a range no lesson practises in is a warning.
- A mod cannot replace the base New Game selection. Use the Scenarios menu,
  campaigns, or `NextScenario`.
