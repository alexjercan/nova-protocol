# Mod files

A Nova Protocol mod is a folder. The folder contains one bundle manifest, one or more
content files, and the art and audio files of the mod. Content files can define
campaigns, scenarios, ship sections, ships, stations, ship styles, faction palettes,
lessons, UI themes, items, item uses, start roles, cargo tables, recipes, hull repairs,
jobs, research nodes, encounters and music tracks.

The Mod Editor writes the same folder layout. Select **Sandbox** in the main menu to
make a mod without editing files by hand. The Assets tab shows the items of the mod as
file tiles, with a count for each kind. You can open most kinds there. The Assets tab
only lists lessons and research nodes, and it saves them without changes. You edit ships
and stations in their scenario. **Mod Settings** edits the manifest and the
dependencies. To release the mod, see [Publish a mod](../publish-a-mod/).

Use this page to find the correct file for an item. Then open the reference page of
that item.

## Folder structure

A small mod can use this layout:

```text
my-mod/
|- my-mod.bundle.ron
|- my-mod.nova
|- presentations.content.ron
|- icon.png
|- screenshots/
|  `- mission.png
`- textures/
   `- skybox.png
```

Only the bundle manifest has a fixed purpose. You can choose the names of the content
files and the folder layout. Each content file must end in `.nova` or `.content.ron`,
and the manifest must list it.

The filename of the manifest must start with the mod id: `my-mod.bundle.ron`. Do not
use only `bundle.ron` as the name.

## The bundle manifest

The bundle manifest lists the files that belong to the mod:

```ron
(
    content: [
        "my-mod.nova",
        "presentations.content.ron",
    ],
    resources: [
        "icon.png",
        "screenshots/mission.png",
        "textures/skybox.png",
    ],
    meta: (
        name: "My Mod",
        description: "A short campaign with custom ship parts.",
        author: "Your Name",
        version: "0.1.0",
        dependencies: [],
        icon: Some("icon.png"),
        screenshots: ["screenshots/mission.png"],
    ),
)
```

| field | type | default | meaning |
|---|---|---|---|
| `content` | list of paths | required | Content files loaded from this folder. Paths are relative to the manifest. |
| `resources` | list of paths | `[]` | Images, models, sounds and other binary files of the mod. |
| `meta.name` | string | empty | The mod name that the player sees. Required for portal publishing. |
| `meta.description` | string | empty | The short description that the player sees. |
| `meta.author` | string | empty | Author or team name. |
| `meta.version` | string | empty | The version of the release. It is required for portal publishing. Change it for each release. |
| `meta.dependencies` | list of mod ids | `[]` | Other mods whose content and `dep://<id>/` resources this mod uses. Base is always available. |
| `meta.icon` | `Option` path | `None` | Mod icon relative to this folder. Use `Some("icon.png")`. |
| `meta.screenshots` | list of paths | `[]` | Mod screenshots relative to this folder. |
| `new_game_scenario` | `Option` scenario id | `None` | A setting for the base game only. In other mods, the game shows a warning and ignores it. |
| `training_scenario` | `Option` scenario id | `None` | A setting for the base game only. It names the scenario that Basic Training starts. In other mods, the game shows a warning and ignores it. |
| `rock_designs` | `Option` of `(default, natural)` | `None` | A setting for the base game only. It selects asteroids by design ID. `default` is the standard asteroid of the editor. `natural` is the ordered list of asteroid designs for the world generator and for the asteroid belts of the editor. See [Base content](../base-content/). |

`resources` must list each file separately. It cannot list a folder. If a listed image
has a `.meta` file next to it, the game includes the `.meta` file automatically. Do not
list the `.meta` file.

## The installed catalog

`assets/mods.catalog.ron` lists each mod that the build includes, in load order. The
loader reads only this list and does not search folders. The web build uses the same
file. Each entry names the bundle of a mod. The name, author and version of the mod are
in the `meta` block of its bundle.

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | The mod id. The game uses it to enable the mod, and other mods use it as `<id>` in `dep://<id>/` references. |
| `bundle` | path | required | The path of the `*.bundle.ron` file of the mod, relative to the assets folder. |
| `base` | bool | `false` | Marks the base game. It is enabled by default, and the player cannot disable it in the Mods menu. |

Each mod in the catalog has a row in the Mods menu, so the player can see and disable all
installed content. Do not add test content to the catalog. Keep it in the example or in
the test that uses it.

A new installation enables only `base`. Your mod is installed but disabled. The player
enables it in its row of the Mods menu.

Only `base` is required. The game loads each other mod in the catalog separately when it
starts. If the game cannot read a mod or load its content, it disables the mod and saves
this change. The main menu then shows one `MODS DISABLED` notice with the name of the
mod. The files stay installed. The player can update, remove or enable the mod again in
the Mods menu. A mod with an error does not stop the game. The notice shows only the first
line of the error, so run `content lint` to see all errors before you publish.

The game also runs the section checks of `content lint` on each section of a mod, also
on sections that no ship uses. If one section has an error, the game disables the
complete mod. The notice names the section and the first error. The game also disables
each enabled mod that depends on this mod, because its ships can use the missing
sections. If a mod replaces a base section with a section that has an error, the game
disables the mod and keeps the base section.

These rules are different while a scenario runs. A mod can fail to load or fail these
checks after an update or a download, or it can depend on a mod that was disabled. In
these cases, the game stops with an error that names the mod.

[Publish a mod](../publish-a-mod/) explains how to package, install and publish a mod
and how to add it to the catalog.

<a id="balance-acknowledgments"></a>
## Accept balance lint warnings

`content lint` checks the balance of each combat scenario. A `close-spawn` warning means
that a hostile ship spawns so near the player that its weapons can already hit. This can
be intentional, for example for a boss or an ambush. In this case, add the warning to a
`balance_acks.ron` file next to the manifest. The lint reads this file from the bundle
that it checks:

```ron
[
    (
        scenario: "my_first_mission",
        hostile: "boss_1",
        kind: "close-spawn",
        reason: "The finale entrance. It telegraphs with an 8s engage_delay and a warning line.",
        task: "2026-08-16",
    ),
]
```

This file is optional. Do not list it in `content`. The lint still prints an accepted
warning, with the tag `ACK` and its reason, but does not count it as an open warning.

| field | meaning |
|---|---|
| `scenario` | The id of the scenario that has the warning. |
| `hostile` | The scenario object id of the hostile ship in the warning. |
| `kind` | `close-spawn`. A `spawned-dead` finding is an error, and you cannot accept it. |
| `reason` | The reason why the close spawn is intentional. Write it for a person who reads the file later. |
| `task` | A reference to the decision, such as a ticket id or a date. |

If an entry matches no current warning, the lint reports it as `STALE` and fails. Remove
the entry when the scenario no longer has the warning.

## Content files

A mod defines its gameplay in `*.nova` files and its assets in `*.content.ron` files. The
`content` field of the manifest lists both. Gameplay includes each item, recipe, research
node, hull repair, item use, faction profile, job, start role, encounter, scenario,
section, ship and station. Lint reports an error for gameplay in a RON file, and the game
does not load the mod. To convert an old mod, run `content migrate --target <mod>` one
time. See [Migrate an old mod](#migrate-an-old-mod).

A `.nova` file is a list of declarations. Each id has the form `<namespace>/<name>`. The
namespace comes from the id of your mod:

```nova
section my_mod/hull {
  name = "My Hull"
  description = "A custom armor block."
  integrity = 150
  density = 1
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}

item my_mod/survey_core {
  name = "Survey core"
  description = "A sealed sensor core."
  category = parts
  mass_g = 5000
  target_price_cr = 60
}

recipe my_mod/survey_core {
  inputs {
    base/Frame = 1
  }
  outputs {
    item my_mod/survey_core = 1
  }
  duration = 12s
}

recipe my_mod/assemble_hull {
  inputs {
    base/Frame = 1
    base/Panel = 1
  }
  outputs {
    section my_mod/hull = 1
  }
}

station my_mod/outpost {
  name = "My Outpost"
  sections = [
    { id = "bridge", section = base/basic_controller_section, pos = (0, 0, 0) },
    { id = "collar", section = base/docking_port_section, pos = (-1, 0, 0), rot = (0, 90, 0) },
  ]
}

start_role my_mod/courier {
  name = "Courier"
  icon = container
  difficulty = 1
  description = "A light freighter with no weapons."
  lore = "Couriers carry what stations cannot make."
  ship = base/light_freighter
  style = base/civilian
  cargo {
    credits = 2000
    items = [{ item = base/Rations, qty = 50 }]
  }
  goal {
    title = "Courier runs"
    steps = [freight = 3 x base/freight_delivery]
  }
}

encounter my_mod/survey_call {
  weight = 1
  player_filter = any
  kind = hail(supply, "Survey boat calling any ship. Our stores are empty. Can you spare some?")
}

scenario my_mod/first_mission {
  name = "First Mission"
  description = "Clear the shipping lane."
  role = chapter
  cubemap = "self://textures/skybox.png"
  world = void(interface = [map, hull, inventory])
}
```

A `*.content.ron` file is a RON list of asset items. The kinds are
`SectionPresentation`, `ShipPresentation`, `AsteroidPresentation`, `Campaign`,
`Style`, `Lesson`, `UiTheme` and `MusicTrack`. For any other kind, lint and load report
`` `<Kind>` is not a RON asset kind `` and show the `content migrate` command to run.
Each `.nova` section needs a `SectionPresentation` with the same id for its mesh and
sounds. Each `.nova` ship or station needs a `ShipPresentation` (see
[Sections](../sections/) and [Ships](../ships/)):

```ron
[
    SectionPresentation((
        id: "my_mod/hull",
        kind: Hull((
            render_mesh: Some("dep://base/gltf/hull-01.glb#Scene0"),
        )),
    )),
    Campaign((
        id: "my_campaign",
        name: "My Campaign",
        scenarios: ["my_mod/first_mission"],
    )),
    Style((
        id: "my_look",
        name: "My Look",
        palette: (
            top: (color: Srgba((red: 0.4, green: 0.4, blue: 0.42, alpha: 1.0)), roughness: 0.8, metallic: 0.2),
            wall: (color: Srgba((red: 0.1, green: 0.1, blue: 0.12, alpha: 1.0)), roughness: 0.9, metallic: 0.2),
        ),
        fixtures: [],
        greeble_rules: (link_types: [], greebles: []),
    )),
    UiTheme((
        id: "my-mod/amber",
        name: "Amber CRT",
        inherit: Some("base/phosphor"),
        palette: (
            text: "#ffb84a",
        ),
        metrics: None,
        roles: (),
    )),
    MusicTrack((
        id: "my_mod/drift",
        sound: "self://music/drift.ogg",
        contexts: [Cruise],
        title: "Drift",
        artist: "Jane Doe",
        licence: Own,
        credit: "Drift, made for my_mod by Jane Doe.",
    )),
]
```

An `item` adds an item to the item catalog, or replaces an item of a mod that your mod
depends on. An unknown field is an error. The fields follow these rules:

- `name`, `description`, `category` and `mass_g` are required. `name` and `description`
  must not be blank.
- `category` is one of `raw`, `material`, `repair`, `ammo`, `medical`, `food`, `parts`,
  `contraband` or `research`. A missing or unknown category is an error. Generated
  stock, cargo and jobs do not use `research` items. A supply job for a `medical` item
  uses the text of a rescue job. A lawful market does not buy or sell `contraband`. See
  [Stations](../stations/).
- `mass_g` must be above 0 and at most `1000000`, so that one item fits in a canister.
- `target_price_cr` is the target price in credits and must be above 0. If you omit it,
  the game can calculate a price from a recipe. This recipe must make only this item, and
  all its inputs must have a price. See [Prices](../prices/). An item that has no price
  from either source is an error.

Other content uses items by their ID. A weapon names its ammunition in `ammo`, an
asteroid kind names an [asteroid cargo table](../cargo/), and a hull repair names the
item that it uses. A mod can replace an item of a mod that it depends on. Two mods that
do not depend on each other cannot define the same item ID.

### Hull repairs

A `hull_repair` rule contains a section pattern, an item, the HP that one item restores,
and the time for one item. The game uses the most specific rule that matches: first a
rule for the exact prototype, then a rule for the namespace (`base/*`), then the rule
for all sections (`*`). The base rule uses one hull plate to restore up to 45 HP in 4 s:

```nova
hull_repair * {
  item = base/HullPlate
  health = 45
  duration = 4s
}
```

### Refurbishment parts

`consts refurbishment` names the parts that a refurbishment costs in addition to the
repair. A ship refurbishment needs at least `ship_min_units` items. If the patches and
replacements of the ship need fewer items, the game adds items from `ship_basket`, one of
each in turn, until it has this number. An intact station needs one `station_part`. All fields are
required. Each named item must exist and must have a recipe that makes it. If not, lint
reports an error. If several mods declare it, the game uses the declaration that loads
last. If there is no declaration, the player cannot refurbish ships or stations. The base game declares:

```nova
consts refurbishment {
  ship_min_units = 10
  ship_basket = [base/Frame, base/Panel, base/Mechanism, base/Nozzle]
  station_part = base/Frame
}
```

You can put all content in one file or use several files. In a large mod, you can use
one file for each scenario and list all files in `content`.

### Recipes

A recipe with an item output appears in [Craft](../stations/#craft). A recipe with a
section output sets the parts that the [Hull tab](../sections/#build-recipe) uses to
build that section. This is the base recipe for an iron plate:

```nova
recipe base/iron_plate {
  inputs {
    base/IronOre = 2
  }
  outputs {
    item base/IronPlate = 1
  }
  duration = 6s
}
```

| field | meaning |
|---|---|
| id | the id of the recipe, in your namespace. A base id such as `base/pdc_round` replaces the complete base recipe |
| `inputs` | `item = count` lines for one batch, in the order in which the Craft panel shows them |
| `outputs` | `item <id> = count` for a Craft recipe, or `section <id> = 1` for a section build recipe |
| `duration` | the time for one batch of items. Omit it for a section, because the game builds a section immediately |

Lint reports an error, and the game does not load the mod, if a recipe:

- has a blank id, has no input, lists an input twice, or has an input with a count of
  `0`;
- makes `0` of its output, uses its own output as an input, or names an id that no loaded
  mod defines;
- makes an output that another recipe already makes. Each output can have only one recipe,
  so that Craft can also queue the missing inputs. To change the recipe of an output,
  replace the other recipe by its id;
- makes an item and has no `duration`, or a `duration` that is not above 0, or makes a section and has a `duration`;
- has inputs that cost less than the sale price of the output. The buy price is 4% above
  `target_price_cr` and the sell price is 4% below it. The total buy price of the inputs
  must be at least the sell price of the output. This rule prevents a player from making a
  profit only by buying inputs, crafting and selling;
- makes an output that is heavier than its inputs. This rule makes sure that a batch always
  fits in the cargo.

Lint checks the price and mass rules on the catalog of all loaded mods. A mod that
replaces a recipe or an item and breaks one of these rules does not load.

### Research nodes

<!-- Format and rules: crates/nova_gameplay/src/research.rs
     (`ResearchNodeDesign`, `research_tree_faults`, `GameResearchTree`);
     merged-tree rules: crates/nova_assets/src/items.rs `item_pack_faults`;
     base: assets/base/research/base.nova. -->

A `research` declaration defines one node of the research tree. Each station has a set of
research nodes. A station can rebuild the sections that its nodes unlock. The player can
install the sections that the player's own nodes unlock, at a station that offers
`Refit`. This is the node of the example mod:

```nova
research example/plated_hulls {
  name = "Plated hulls (Example Mod)"
  description = "The plated hull section."
  needs = [base/t1_core]
  cost {
    15 x base/ResearchPack duration 20s
  }
  effects = [
    unlock_recipe(example/assemble_example_plated_hull_section),
  ]
}
```

| field | meaning |
|---|---|
| id | the id of the node. The research of a station uses this id |
| `name`, `description` | the text that the Research tab shows. It must not be empty |
| `needs` | the nodes that the player must research first. Each id must exist and can appear only once. Nodes cannot depend on each other in a cycle. A node can have no prerequisites. |
| `cost` | `<units> x <pack item> duration <time of one unit>`. Omit it for a node that is free from the start |
| `effects` | The recipes that the node unlocks (by recipe ID), stat bonuses, or salvage recovery. See [Effects](../research/#effects). |

See [Repeating nodes](../research/#repeating-nodes) for a node that the player can
research more than one time.

Lint and load report an error for unknown IDs, prerequisites in a cycle, invalid costs and
invalid effects. Several nodes can unlock the same recipe. The player needs only one of
these nodes. A mod can replace a research node of a mod that it depends on, with the same ID.

### Consumables

<!-- Format and rules: crates/nova_lang/src/compile.rs
     (`compile_item_use`, `MAX_ITEM_USE_SECS`); base: assets/base/repairs/base.nova. -->

The game no longer loads the old RON `Consumable` item, and `content migrate` cannot
convert it. Write the item and its use rule in a `.nova` file.

An `OnItemUsed` handler lets the player use an item from the Inventory tab. One use
removes one item and starts the effect of the handler. The player cannot use an item with
a flight key. The base game defines the use of `base/RepairKit` for worlds that take their
seed from New Game or Load:

```nova
world {
  on OnItemUsed {
    filter item(id = base/RepairKit)
    consume_item(base/RepairKit, 1)
    repair_section(target = most_damaged, health = 80, duration = 10s)
  }
}
```

To let the player use an item in a `void` scenario or in a scenario with a fixed seed,
write the handler inside that scenario. If no handler matches an item, the item has no
**Use** button. See [Handler scope](../scenarios/#handler-scope) for the scenarios that
use a `world` handler.

`repair_section` restores the HP in `health` during the time in `duration`. At each step,
it repairs the working section with the lowest percentage of HP. It cannot restore a
destroyed section. The repair ends early if no section is damaged, and the remaining HP is
lost. If you omit `duration`, the repair takes one second. One use removes one item, also
if the handler has no `consume_item` action.

A mod can replace the `world` rule for an item from a mod that it depends on. In a
scenario that takes its seed from New Game or Load, an item cannot have both a `world`
rule and a rule in the scenario. A ship can run only one repair at a time.

Lint reports an error, and the game does not load the mod, if an item use rule:

- names an item that no loaded mod defines;
- has a `duration` that is not above 0 or is more than 60 s;
- has a `health` value that is not finite or not above 0;
- is defined twice in one mod.

The game checks these rules on the catalog of all loaded mods. It disables a mod with an
error and each mod that depends on it.

Station cargo tables set the items that generated stations have in stock. The save stores a
running repair with its ship, and the repair continues after Load. The game does not load
a save if the item of the running repair is no longer usable, or if the saved repair time
is longer than the duration of the repair.

### Encounters

<!-- Format and rules: crates/nova_gameplay/src/encounter.rs
     (`EncounterDesign`, `EncounterType`, `EncounterPlayerType`,
     `HailJobType`, `encounter_faults`, HAIL_LINE_MAX_CHARS 120,
     `plan_encounter_draw`, ENCOUNTER_GAP_S); pack rules:
     crates/nova_assets/src/items.rs `item_pack_faults`; base:
     assets/base/encounters/base.nova. -->

An `encounter` is an event that the open world can place in front of the player during a
long flight. The game decides when an encounter starts and what each kind does. A mod can
change the list of encounters, how often the game selects each one, and the message of a
ship that calls the player. All fields are required:

```nova
encounter base/distress_call {
  weight = 3
  player_filter = any
  kind = hail(distress, "Mayday, mayday. Our drive is dead and we are adrift. Any ship, please dock with us.")
}
```

| field | meaning |
|---|---|
| id | the encounter id, in your namespace |
| `weight` | how often the game selects this encounter, compared with the other encounters that are possible for the player. The game selects a weight of 3 three times as often as a weight of 1 |
| `player_filter` | `any` for each ship, or `armed` for ships that have a weapon |
| `kind` | the kind below |

| kind | meaning |
|---|---|
| `hail(job, line)` | a ship without a working drive calls the player and offers a job. `job` is `distress` (dock with the ship) or `supply` (bring items to the ship and dock with it). `line` is the message of the ship on comms |
| `ambush` | hostile ships that wait in front of the player |
| `derelict` | a derelict ship that drifts in front of the player |

The base game defines `base/distress_call`, `base/supply_call`, `base/ambush` and
`base/derelict_find`. To change the weight or the message of a base encounter, declare an
encounter with the same id. It replaces the complete encounter. A mod cannot add a new
kind of encounter.

The world seed and the number of earlier encounters decide the next encounter. The same
world always has the same encounters in the same order. Sometimes the player's ship cannot
do the selected encounter. For example, a `hail` job needs a docking port, and a supply job
also needs free cargo. Some places also have no civilization that can supply the ships. In these
cases, the game skips this encounter. The [Wiki](../../wiki/ships/#encounters) explains
when an encounter starts, where it appears and how each kind ends. To test a mod, use the
cheat command `encounter start <id>`. It starts the encounter in front of the ship
immediately.

Lint reports an error, and the game does not load the mod, if an encounter:

- has an empty `id`;
- has a `weight` of 0;
- has an empty `line`, a `line` with a line break, or a `line` with more than 120
  characters;
- is defined twice in one mod.

The game disables a mod with an error and each mod that depends on it. A mod does not have
to define an encounter.

### Music tracks

<!-- Format and rules: crates/nova_scenario/src/music/catalog.rs
     (`MusicTrackDesign`, `MusicLicenceType`, `music_track_faults`,
     `music_format_fault`); situations: crates/nova_scenario/src/music/rule.rs
     (`MusicContextType`); pack rules: crates/nova_assets/src/items.rs
     `item_pack_faults`; base: assets/base/music/base.content.ron. -->

A `MusicTrack` adds one song to the playlist of one or more situations. The game selects
the situation. The [Wiki](../../wiki/settings/#music) lists the situations and explains
when each one plays. All fields are required.

```ron
MusicTrack((
    id: "my_mod/drift",
    sound: "self://music/drift.ogg",
    contexts: [Cruise, Docked],
    title: "Drift",
    artist: "Jane Doe",
    licence: CcBy4,
    credit: "\"Drift\" by Jane Doe, CC BY 4.0, https://example.org/drift",
)),
```

| field | meaning |
|---|---|
| `id` | the id of the track. Start it with your mod id |
| `sound` | the song: an `.ogg` file, listed in the manifest's `resources` |
| `contexts` | the situations in which the song plays: `Menu`, `Cruise`, `Threat` (enemies are near), `Combat`, `Docked` |
| `title` | the song's title |
| `artist` | the artist of the song |
| `licence` | `Cc0`, `CcBy3`, `CcBy4`, or `Own` for your own song |
| `credit` | the credit text with the title, the artist, the licence and the source URL |

Music files must use the OGG Vorbis format. Convert other files before you add them to the mod:

```
ffmpeg -i song.wav -c:a libvorbis -q:a 4 song.ogg
```

The base game defines ten tracks: `base/exploration_theme` and nine songs by Type 42, such
as `base/stellar_cruise`. A track with the same id as a track of another mod replaces the
complete track. A scenario can also play its own song with
[`PlayMusic`](../actions/#playmusic).

Lint reports an error, and the game does not load the mod, if a track:

- has an empty `id`, `title` or `artist`;
- has no situation, lists a situation twice, or has a situation that is not one of the
  five;
- uses a file that is not `.ogg`, or a file that the manifest does not list;
- has an empty `credit`, or has a licence other than `Own` and a `credit` without a source
  URL;
- is defined twice in one mod.

## Migrate an old mod

Old mods, from before the `.nova` format, define their gameplay in RON. Convert the mod one time:

```fish
nix develop --command cargo run content migrate --target path/to/my-mod
```

The command does the following:

- It writes a `.nova` file for each RON file that contains supported gameplay.
- It keeps asset items in RON and updates `content` in the manifest.
- It changes ids to the form `<namespace>/<name>` with your namespace, and updates each
  reference to them.
- For a mod that the Mod Editor saved, it keeps each spawn id. The id of the scenario
  becomes `<namespace>/<slug>`, and the id of a design in the scenario becomes
  `<scenario>__<node>`.
- It prints a note for each thing that it removes, such as a palette.

If the mod contains an old RON `Consumable`, the command stops before it writes any files.
Replace the `Consumable` with a `.nova` handler that you write yourself. Read the result and
run `content lint --target` before you publish the mod.

<a id="the-content-chapters"></a>
## Reference pages for each kind of content

<div id="wiki-children"></div>

- A [campaign](../campaigns/) orders scenarios for the Scenarios menu.
- A [scenario](../scenarios/) defines a mission, a menu background or a practice level for a
  lesson. See [roles](../scenarios/#roles). Events, filters, actions, objects and
  expressions are parts of a scenario script.
- A [section](../sections/) defines a reusable hull, thruster, controller, turret, torpedo
  bay, railgun, docking port, cargo intake or mining beam.
- A [ship](../ships/) defines the section layout of a complete ship. Each scenario can
  spawn it by id.
- A [station](../stations/) defines a station with a docking port, a flight computer, its
  services and its stock. Each scenario can spawn it by id.
- A [start role](../start-roles/) defines one start for New Game: a ship from the catalog,
  credits and items.
- A [style](../styles/) defines the look of the cladding of a ship: the two plate surfaces
  and the decoration on them. Weapons can destroy this decoration.
- A [palette](../palettes/) defines the colours of the generated ships and stations of one
  civilization. It has one finish for each ship role and one for stations.
- A [lesson](../lessons/) defines one page of the in-game Training Handbook. It contains a
  picture or video, a short text, the actions of the lesson, and sometimes a practice level.
- A [UI theme](../ui-themes/) defines the look of the interface: the palette, the metrics
  and the look of each control in each state. The player selects a theme in Settings.
- [Market pricing](../prices/) defines the `.nova` constants for the prices of generated traders.
- A [cargo table](../cargo/) defines the items and credits that generated ships, stations and asteroids contain.
- An [item](../objects/#inventory) defines the name, description, mass and price of
  something that a ship, a canister or a station can contain.
- A [recipe](#recipes) makes an item from other items, on the ship or at a station.
- A [consumable](#consumables) lets the player use an item from the Inventory tab, for
  example a repair kit.
- A [research node](../research/) defines one node of the research tree: what it unlocks,
  what it costs and which research packs it uses.
- An [encounter](#encounters) defines an event in the open world during a long flight, such
  as a distress call.

## Paths and dependencies

Content uses these path types for assets:

- `self://textures/skybox.png` is a file from the `resources` list of this mod.
- `dep://base/gltf/hull-01.glb#Scene0` is a file from the base game.
- `dep://art-pack/models/station.glb#Scene0` is a file from a mod that `meta.dependencies`
  lists.

An asset path must start with `self://` or `dep://`. See
[Base content](../base-content/) for the base ids and assets that you can use.

<a id="overlay-behavior"></a>
## Replace content from other mods

The game combines the content of all enabled mods by id:

- A new id adds a new declaration or asset item.
- A `.nova` declaration with an existing id replaces the complete declaration. The
  namespace rule below says which ids you can replace.
- A RON asset item with an existing id replaces the complete asset item.
- If one bundle contains the same RON asset id twice, the game writes an error to the log,
  keeps the first item, and loads the rest of the bundle.

Start new RON asset ids with your mod id, so that they do not replace other content by mistake.

Each `.nova` file follows a namespace rule:

- Your namespace is your mod id with `_` in place of each `-`. The mod `red-run` owns the
  namespace `red_run`.
- If a file has a `mod "<id>"` header, the header must name the mod that lists the file.
- A mod from the Mod Editor owns the namespace of the id that it publishes under. For this
  reason, `editor_red-run` also owns `red_run`. The game reads this from the install record
  of the mod.
- Two enabled mods cannot own the same namespace.
- A declaration `<namespace>/name` in your own namespace defines a new id.
- A declaration `X/name` in another namespace replaces a declaration of the same kind from
  the mod that owns `X`. Your mod must depend on that mod, directly or through another mod.
  You can always replace declarations of `base`.

`content lint` reports these errors, and the game does not load a mod that has one of them:

- `missing_override_target`: `X` has no declaration `X/name` of that kind.
- `wrong_override_kind`: `X/name` exists, but it is a declaration of another kind.
- `foreign_namespace`: `X` is not your mod and is not a dependency of your mod.
- `mod_header_mismatch`: the header names another mod.
- `namespace_collision`: two enabled mods own one namespace.

When the game starts, it compiles the `.nova` files of each enabled mod together with its
dependencies, in the same way as `content lint`. If a mod has an error, the game does not
load that mod or the mods that depend on it. It loads the other mods. An error in `base`
stops the game.

Styles exist only in RON. A `.nova` file has no `style` declaration. If a `.nova`
`faction_profile`, `start_role`, `encounter` or `spawn_ship` names a style, a loaded mod
must define this style in RON. `base/industrial` is an example. If the style does not
exist, the error is `unknown_style`.

A `.nova` section contains only gameplay values. Its meshes, sounds, effects and turret
parts come from a RON `SectionPresentation` with the same id.
[Sections](../sections/#nova-sections) lists the fields and the errors. A `.nova` asteroid
gets its texture and sound from a RON `AsteroidPresentation` with the same id. See
[Asteroid](../objects/#asteroid). A `.nova` ship or station gets its sounds and hull alarm
from a RON `ShipPresentation`. See [Ship presentation](../ships/#the-presentation).

Gameplay must be in `.nova` files. A RON content file must not contain an item, recipe,
research node, hull repair, consumable, palette, job, start role, encounter, scenario,
section, ship or station. If it does, `content lint` reports an error and the game does not
load the mod. The message names the first of these ids and the `content migrate` command.

`content lint` checks more than the game for these conflicts. The game checks only the mods
that you enable together. Lint checks all mods in the repository at the same time. If two
mods in the repository define the same item id, lint reports an error, even if no player
enables both mods. `content lint --target <dir>` also compares your mod with each mod in the
repository. Lint cannot see mods outside the repository. Such a mod can still conflict with
your mod when the game loads both.

## Saved worlds

A save stores the state of the world. It does not store the content catalog. You can change
the catalog and still load an old save if all saved ids still exist and the saved state is
still valid. The game does not load the save in some cases. For example, you removed a recipe
that a station is using, or a section that a saved repair needs.

The save must also use the current save schema (`v1`). The game cannot load or convert a
world from v0.18.0. See [A refused Load](../../wiki/scenarios/#a-refused-load) for the tags
on the Load screen.
