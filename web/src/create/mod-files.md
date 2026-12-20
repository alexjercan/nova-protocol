# Mod files

A Nova Protocol mod is a folder that contains one bundle manifest, one or more
content files, and any art or audio that the mod owns. Content files can define
nineteen kinds of reusable item: campaigns, scenarios, ship sections, whole
ships, stations, ship skin styles, faction palettes, training lessons, UI
themes, items, start roles, cargo tables, recipes,
consumables, research nodes, encounters, and music tracks.

The editor writes this same layout. Open **Sandbox** on the main menu to
make a mod without hand-editing a file. Its Assets tab shows the items as file
tiles with a count per kind, and opens each kind but lessons and research
nodes, which it lists and keeps as written; ships and stations are edited in
their scenario. **Mod Settings** edits the manifest and the
dependencies. To release
the result, see [Publish a mod](../publish-a-mod/).

Use this page to choose the right file. Then open the detailed reference for the
item you want to author.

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

Only the bundle manifest has a fixed role. The content filenames and folder
layout are your choice, but every content file must end in `.nova` or
`.content.ron` and be listed by the manifest.

The manifest filename must use the mod id as its stem:
`my-mod.bundle.ron`. Do not name it only `bundle.ron`.

## The bundle manifest

The bundle tells the loader which files belong to the mod:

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
| `resources` | list of paths | `[]` | Images, models, sounds, and other binary files owned by the mod. |
| `meta.name` | string | empty | Player-facing mod name. Required for portal publishing. |
| `meta.description` | string | empty | Player-facing summary. |
| `meta.author` | string | empty | Author or team name. |
| `meta.version` | string | empty | Release identifier. Required for portal publishing; change it for each release. |
| `meta.dependencies` | list of mod ids | `[]` | Other mods whose content and `dep://<id>/` resources this mod uses. Base is always available. |
| `meta.icon` | `Option` path | `None` | Mod icon relative to this folder. Use `Some("icon.png")`. |
| `meta.screenshots` | list of paths | `[]` | Mod screenshots relative to this folder. |
| `new_game_scenario` | `Option` scenario id | `None` | Base-game-only setting. The game warns and ignores it in ordinary mods. |
| `training_scenario` | `Option` scenario id | `None` | Base-game-only setting: the scenario Basic Training starts. The game warns and ignores it in ordinary mods. |
| `rock_designs` | `Option` of `(default, natural)` | `None` | Base-only selection by asteroid design ID. `default` is the editor's stock asteroid; `natural` is the ordered pool for the generator and editor range belts. See [Base content](../base-content/). |

`resources` lists files, not folders. A `.meta` sidecar next to a listed image
travels with that image automatically and is not listed separately.

## The installed catalog

`assets/mods.catalog.ron` lists every mod the build ships, in load order, and
is the only index the loader reads: there is no directory scan, so the web
build works from the same file. Each entry is a thin pointer; the mod's
metadata stays in its own bundle's `meta` block.

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | The enable key and overlay namespace, and the `<id>` in another mod's `dep://<id>/` refs. |
| `bundle` | path | required | The mod's `*.bundle.ron`, relative to the assets root. |
| `base` | bool | `false` | The base game: enabled by default and locked on in the Mods menu. |

Every cataloged mod gets a row in the Mods menu: there is no way to install
content the player can neither see nor switch off. A tooling or test rig
belongs in the example or test that owns it, not in the catalog.

A fresh install enables `base` and nothing else. Your mod ships installed and
switched off, and the player turns it on from its own row.

Only `base` is mandatory. The game loads every other cataloged mod on its own,
beside the boot load: if one of them will not parse or its content will not
load, that mod is switched off, written off in the saved enabled set, and named
in one `MODS DISABLED` notice on the main menu. The files stay installed, and
the Mods screen is where the player updates, removes or re-enables it. So a mod
you ship broken costs that mod, not the player's game - but nothing tells them
more than the loader's own first line, which is what `content lint` is for.

The load also runs the section checks `content lint` runs, on every section a
mod carries, used or not. One failing section switches off the WHOLE mod, and
the notice names the section and the first fault. Every enabled mod that
depends on it is switched off with it, because its ships name sections that are
no longer there. A mod that overrides a base section with a broken one is
switched off, and the base section stays.

During a scenario, a mod that fails to load, fails these checks, or depends on
a mod that was switched off (after an update or a download, for example) is not
switched off: the game stops with an error that names the mod.

The full packaging, catalog, local installation, and publishing flow is in
[Publish a mod](../publish-a-mod/).

## Balance acknowledgments

`content lint` grades every combat scenario for fairness. A `close-spawn`
warning says a hostile arrives inside its own weapon envelope of the player
spawn. When that is the point - a boss entrance, a scripted ambush - declare it
in a `balance_acks.ron` beside the manifest. The linter reads the file from the
bundle it lints, so the justification travels with the mod:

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

The file is optional and is not listed in `content`. An acknowledged finding
still prints, tagged `ACK` with its reason, but stops counting as an open
warning.

| field | meaning |
|---|---|
| `scenario` | The scenario id the finding sits in. |
| `hostile` | The scenario object id of the hostile the finding names. |
| `kind` | `close-spawn`. A `spawned-dead` finding is an ERROR and can never be acknowledged. |
| `reason` | Why this one is intended. Written for the next reader, not for the linter. |
| `task` | Whatever records the decision - a ticket id, a date. |

An ack that matches no live finding is STALE and fails the lint: once the
content is rebalanced, prune the entry.

## Content files

A mod declares its gameplay in `*.nova` files and its assets in
`*.content.ron` files, and lists both in the manifest's `content`. Gameplay is
every item, recipe, research node, hull repair, item use, faction profile,
job, start role, encounter, scenario, section, ship and station. Lint and load
refuse gameplay in a RON file; `content migrate --target <mod>` moves an old
mod once (see [Migrate an old mod](#migrate-an-old-mod)).

A `.nova` file is a list of declarations. Each id is
`<namespace>/<name>`, and your mod owns the namespace of its id:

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
`Style`, `Lesson`, `UiTheme` and `MusicTrack`. Any other tag fails lint and
load with `` `<Kind>` is not a RON asset kind `` and the `content migrate`
command to run. A `.nova`
section needs a `SectionPresentation` of its id for its mesh and sounds, and
a `.nova` ship or station needs a `ShipPresentation` (see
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

An `item` adds a new entry to the item catalog, or replaces one your mod
depends on. `name`, `description`, `category` and `mass_g` are required, and
`name` and `description` are not blank. `category` is one of `raw`,
`material`, `repair`, `ammo`, `medical`, `food`, `parts`, `contraband` or
`research`; a missing or unknown one fails to parse. No generated stock,
cargo or job pool draws a `research` item. A supply job for `medical` stock reads
as a rescue. A lawful market does not deal in `contraband`; see
[Stations](../stations/). `mass_g` must be above 0 and no greater than
`1000000`, so one item fits a canister. `target_price_cr` is a positive
credit anchor. With no price, an item that one single-output recipe of
priced inputs makes takes a derived price (see [Prices](../prices/)); an
item that resolves neither is an error. An unknown field fails to parse.

Content references item IDs directly. A weapon authors its `ammo` ID, an
asteroid kind names an [asteroid cargo table](../cargo/), and a hull repair
names the item to consume. A dependent mod may replace an item definition.
Two unrelated packs cannot define the same ID.

### Hull repairs

A `hull_repair` rule gives a section pattern, an item, health restored per
item, and the time per item. The matching exact prototype rule wins over the
matching namespace rule (`base/*`), then the global rule (`*`). The base rule
consumes one hull plate to restore up to 45 HP in 4 s:

```nova
hull_repair * {
  item = base/HullPlate
  health = 45
  duration = 4s
}
```

### Refurbishment parts

`consts refurbishment` names the parts a refurbishment charges on top of
its real repair. A ship whose patches and replacements come to fewer than
`ship_min_units` items is topped up from `ship_basket`, one item each in
turn. An intact station takes one `station_part`. Every field is required.
Each named item must exist and have an item recipe that makes it, or lint
refuses the world. The last loaded declaration wins. A world with no
declaration offers no refurbishment. The base game declares:

```nova
consts refurbishment {
  ship_min_units = 10
  ship_basket = [base/Frame, base/Panel, base/Mechanism, base/Nozzle]
  station_part = base/Frame
}
```

Splitting content into several files is a readability convention, not a
loader requirement. Large mods can use one scenario per file and list all of
them in `content`.

### Recipes

Item outputs go to [Craft](../stations/#craft); section outputs supply
instant assembly costs to [Hull](../sections/#build-recipe). The base iron plate:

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
| id | what the recipe is known by, in your namespace. A base id such as `base/pdc_round` replaces that recipe whole |
| `inputs` | `item = count` lines one batch takes, in the order the pane shows them |
| `outputs` | `item <id> = count` for Craft, or `section <id> = 1` for Hull |
| `duration` | the time of one item batch; none for instant section assembly |

Lint, then load, refuse a recipe that:

- has a blank id, lists no input, lists an input twice, or lists one with a
  count of `0`;
- makes `0` of its output, takes its own output, or names an id no loaded
  mod defines;
- makes an output another recipe already makes: one recipe per output, so a
  Craft can queue the craft of an input it lacks. Replace the other recipe by
  its id instead;
- has a nonpositive, nonfinite or absent item craft time, or a duration on a section assembly;
- costs less than its output sells for: the inputs at their `ask_cr` must be
  at least the output's `bid_cr`, as a recipe may run on board. Otherwise a player buys the inputs, crafts and sells at a profit
  from reference prices alone;
- makes an output heavier than its inputs, so a batch always fits the cargo;
The price and mass rules read the merged catalog. A mod that breaks a rule
by replacing a recipe or item is refused.

### Research nodes

<!-- Format and rules: crates/nova_gameplay/src/research.rs
     (`ResearchNodeDesign`, `research_tree_faults`, `GameResearchTree`);
     merged-tree rules: crates/nova_assets/src/items.rs `item_pack_faults`;
     base: assets/base/research/base.nova. -->

A `research` node is one node of the station research tree. A station holds a
set of nodes; the sections those nodes open are what it rebuilds, and the player's nodes are the player's blueprints to fit at a `Refit` station. Its key is
id. The example mod's node:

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
| id | the node id; a station's research names it |
| `name`, `description` | what the Research pane shows. Not empty |
| `needs` | the nodes it needs: known ids, no repeats, no cycle. A node may have no prerequisites. |
| `cost` | `<units> x <pack item> duration <time of one unit>`. Leave it out for a free starting node |
| `effects` | Recipe unlocks by recipe ID, stat bonuses or salvage recovery. See [Effects](../research/#effects). |

See [Repeating nodes](../research/#repeating-nodes) for a node the player may
research again.

Lint and load reject unknown IDs, cyclic prerequisites, invalid costs and
invalid effects. Multiple nodes may unlock the same recipe; any one is
enough. A mod may replace a research node from a dependency by ID.

### Consumables

<!-- Format and rules: crates/nova_lang/src/compile.rs
     (`compile_item_use`, `MAX_ITEM_USE_SECS`); base: assets/base/repairs/base.nova. -->

Legacy RON `Consumable` is refused at load and by `content migrate`. Author
an item and its `.nova` use rule directly.

An engine `OnItemUsed` handler makes an item usable from Inventory in its
scope. One use takes one item and starts its effect. There is no flight key.
The base game makes `base/RepairKit` usable in session-seeded worlds:

```nova
world {
  on OnItemUsed {
    filter item(id = base/RepairKit)
    consume_item(base/RepairKit, 1)
    repair_section(target = most_damaged, health = 80, duration = 10s)
  }
}
```

To make an item usable in a void or fixed-seed mission, author the handler
inside that scenario. If no rule applies, the item has no Use action. See
[Handler scope](../scenarios/#handler-scope) for when `world` applies.

`repair_section` heals `health` over `duration` on the game clock, each tick
to the live, enabled section with the lowest health share. Never a lost
section. It ends early when nothing is damaged, and the rest is lost.
If you omit `duration`, the compiler uses one second. A use takes one item
with or without the explicit `consume_item` action.

A world consumable from a dependent pack can replace another pack's world
rule for the same item. Two rules for the same item cannot coexist across
world and local scopes in a session-seeded scenario. A ship runs one repair
at a time.

Lint, then load, refuse a pack whose consumable:

- names an item no loaded pack defines;
- runs a `duration` that is not above 0 and at most 60 s;
- heals a `health` that is not finite or not above 0;
- is defined twice in one pack.

The rules run on the merged catalog, so a refused pack is switched off with
every pack that depends on it, as for an item error.

Station cargo tables still decide what generated stations stock. A running
repair is saved with the ship by item and resumes on Load. Load refuses a save whose running repair names an item
the catalog does not make usable, or whose clock is outside its duration.

### Encounters

<!-- Format and rules: crates/nova_gameplay/src/encounter.rs
     (`EncounterDesign`, `EncounterType`, `EncounterPlayerType`,
     `HailJobType`, `encounter_faults`, HAIL_LINE_MAX_CHARS 120,
     `plan_encounter_draw`, ENCOUNTER_GAP_S); pack rules:
     crates/nova_assets/src/items.rs `item_pack_faults`; base:
     assets/base/encounters/base.nova. -->

An `encounter` is one thing the open world may put ahead of the player on a
long flight. The game owns the director: it decides when an encounter is due
and what each kind does. A mod changes which encounters exist, how often each
one is drawn and what a hailing crew says. Every field is required:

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
| `weight` | its share of the draw among the encounters the player qualifies for: a weight of 3 is drawn three times as often as a weight of 1 |
| `player_filter` | `any` for every hull, or `armed` for a hull that carries a weapon only |
| `kind` | the kind below |

| kind | is |
|---|---|
| `hail(job, line)` | a stranded hull that calls the player and offers a job. `job` is `distress` (dock with the caller) or `supply` (bring the caller goods and dock with it). `line` is what the caller says on comms |
| `ambush` | hostile hulls that wait ahead |
| `derelict` | a derelict hull that drifts ahead |

The base game defines `base/distress_call`, `base/supply_call`, `base/ambush`
and `base/derelict_find`. An encounter with the id of one another pack defines
replaces it whole, so a mod retunes a base weight or rewrites a base line by
reusing its id. The kinds are a closed set: a mod cannot add one.

The draw is fixed by the world seed and the count of encounters the world has
had, so one world meets the same encounters in the same order. A draw the
player's hull cannot take is spent with no encounter: a hail whose job the
hull cannot do (no docking section, or no cargo room for a supply stack), or a
place where no civilization builds the hulls. The
[wiki](../../wiki/ships/#encounters) says when an encounter comes, where it
stands and how each kind ends. The cheat command `encounter start <id>` puts
one ahead of the ship at once, to test a pack.

Lint, then load, refuse a pack whose encounter:

- has an empty `id`;
- has a `weight` of 0;
- hails with an empty `line`, a `line` of more than one line, or a `line` of
  more than 120 characters;
- is defined twice in one pack.

A refused pack is switched off with every pack that depends on it, as for an
item error. A mod with no encounter is valid.

### Music tracks

<!-- Format and rules: crates/nova_scenario/src/music/catalog.rs
     (`MusicTrackDesign`, `MusicLicenceType`, `music_track_faults`,
     `music_format_fault`); situations: crates/nova_scenario/src/music/rule.rs
     (`MusicContextType`); pack rules: crates/nova_assets/src/items.rs
     `item_pack_faults`; base: assets/base/music/base.content.ron. -->

A `MusicTrack` adds one song to the playlist of one or more situations. The
game picks the situation; the [wiki](../../wiki/settings/#music) lists them
and when each one plays. Its key is `id`. Every field is required.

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
| `id` | the track id, prefixed with your mod id |
| `sound` | the song: an `.ogg` file, listed in the manifest's `resources` |
| `contexts` | the situations it plays in: `Menu`, `Cruise`, `Threat` (enemies near), `Combat`, `Docked` |
| `title` | the song's title |
| `artist` | who made it |
| `licence` | `Cc0`, `CcBy3`, `CcBy4`, or `Own` for a song you made |
| `credit` | the licence record: title, artist, licence and the source URL |

Music must be OGG Vorbis. Convert any other file before you ship it:

```
ffmpeg -i song.wav -c:a libvorbis -q:a 4 song.ogg
```

The base game defines ten tracks, `base/exploration_theme` and nine Type 42
songs (`base/stellar_cruise` and so on). A track with the id of one another
pack defines replaces it whole. A scenario can also play its own song with
[`PlayMusic`](../actions/#playmusic).

Lint, then load, refuse a pack whose track:

- has an empty `id`, `title` or `artist`;
- names no situation, a situation twice, or a situation that is not one of the
  five;
- names a file that is not `.ogg`, or a file the manifest does not list;
- has an empty `credit`, or a `credit` with no source URL for a licence other
  than `Own`;
- is defined twice in one pack.

## Migrate an old mod

A mod made before `.nova` declares its gameplay in RON. Convert it once:

```fish
nix develop --command cargo run content migrate --target path/to/my-mod
```

The command writes a `.nova` file for each RON file that holds supported
gameplay, keeps asset items in RON, and updates the manifest's `content`.
A legacy RON `Consumable` stops the command before it writes any files.
Replace that record with a hand-authored `.nova` handler. The command
renames ids into your namespace, `<namespace>/<name>`, and updates every
reference to them. A Mod Editor save keeps each spawn id; its scenario is
`<namespace>/<slug>` and a design it owns is `<scenario>__<node>`. The
command prints a note for each thing it drops, such as a palette. Read the
result and run `content lint --target` before you publish.

## The content chapters

<div id="wiki-children"></div>

- A [campaign](../campaigns/) orders scenarios for the Scenarios menu.
- A [scenario](../scenarios/) defines a playable mission, a menu backdrop or a
  handbook practice range - see [roles](../scenarios/#roles). Events,
  filters, actions, objects, and expressions belong to scenario scripting.
- A [section](../sections/) defines a reusable hull, thruster, controller,
  turret, or torpedo bay.
- A [ship](../ships/) defines a whole hull - its section layout and cladding -
  that any scenario can spawn by id.
- A [station](../stations/) defines a hull that never flies - a docking port,
  a flight computer, what it offers and holds - that any scenario can park by
  id.
- A [start role](../start-roles/) defines one New Game start: a catalog hull
  and a kit of credits and items.
- A [style](../styles/) defines the look a ship's derived cladding wears: the
  two plate surfaces, and the destructible decoration placed on them.
- A [palette](../palettes/) is the colours one civilization paints its
  generated hulls in, a finish per role and for stations, and its greeble
  habit.
- A [lesson](../lessons/) is one screen of the in-game training handbook: a
  demonstration, a few lines, the actions it names, and sometimes a focused
  range to fly.
- A [UI theme](../ui-themes/) is the look the whole interface paints in: the
  palette, the metrics, and the paint of every control in every state. The
  player picks one in Settings.
- [Market pricing](../prices/) uses `.nova` pricing constants for generated traders.
- A [cargo table](../cargo/) gives generated bodies starting items and credits.
- An [item](../objects/#inventory) is one entry in the catalog a ship's stock,
  a cargo canister, or a trade can carry - what it is called, what it is for,
  what it weighs, and what a trader pays for it.
- A [recipe](#recipes) turns cargo items into another item, on the ship or at
  a station.
- A [consumable](#consumables) makes an item usable from the Inventory pane,
  such as a repair kit.
- A [research node](../research/) makes the station
  research tree: what each node opens, what it costs, and the packs it spends.
- An [encounter](#encounters) is one thing the open world may put ahead of the
  player on a long flight, such as a distress call.

## Paths and dependencies

Content uses explicit asset schemes:

- `self://textures/skybox.png` reads a file from this mod's `resources` list.
- `dep://base/gltf/hull-01.glb#Scene0` uses a base-game resource.
- `dep://art-pack/models/station.glb#Scene0` uses a resource from a mod listed
  in `meta.dependencies`.

A plain path without `self://` or `dep://` is not a valid asset reference. See
the [base content catalog](../base-content/) for reusable base ids and assets.

## Overlay behavior

Content merges by id:

- A new id adds a declaration or an asset item.
- A `.nova` declaration replaces an existing one whole, only through the
  namespace rule below.
- An existing RON asset id is replaced whole.
- A duplicate RON asset id inside one bundle is a conflict: the load logs it,
  keeps the first entry, and loads the rest of the bundle.

Prefix new RON asset ids with your mod id to avoid accidental collisions.

A `.nova` file follows a namespace rule. Its `mod "<id>"` header, when it has
one, must name the mod that lists the file. Your namespace is your mod id with
each `-` written `_`: mod `red-run` owns `red_run`. A mod from the Mod Editor
owns the namespace of the id it publishes under, so `editor_red-run` owns
`red_run` too; the game reads that from its install record, never from the
mod's files. Two enabled mods may not own one namespace. A declaration in your
namespace, `<namespace>/name`, defines that id. A declaration `X/name` in
another namespace overrides a declaration of the same kind that the mod owning
`X` makes, and that mod must be a dependency of yours, directly or through
others (base counts). These fail `content lint` and refuse your mod at load:

- `missing_override_target`: `X` declares no `X/name` of that kind.
- `wrong_override_kind`: `X` declares `X/name` as another kind.
- `foreign_namespace`: `X` is neither your mod nor a dependency.
- `mod_header_mismatch`: the header names another mod.
- `namespace_collision`: two enabled mods own one namespace.

At load, each enabled mod's `.nova` files compile with its dependencies, as
`content lint` does. A fault refuses that mod and every mod that depends on
it; the other mods load. A fault in `base` stops the game.

Styles are RON only: `.nova` has no `style` declaration. A style id that a
`.nova` `faction_profile`, `start_role`, `encounter` or `spawn_ship` names must
be a loaded RON style such as `base/industrial`, else it fails as
`unknown_style`.

A `.nova` section declares gameplay only. Its meshes, sounds, effects and
turret rig come from a RON `SectionPresentation` with the same id, which
resolves in dependency order. [Sections](../sections/#nova-sections) lists
the fields and the faults that refuse a mod. A `.nova` asteroid
takes its texture and sound from a RON `AsteroidPresentation` the same way;
see [Asteroid](../objects/#asteroid). A `.nova` ship or station takes its
sounds and hull alarm from a RON `ShipPresentation`; see
[Ships](../ships/#nova-ships-and-stations).

Gameplay is `.nova` only. A RON content file that holds an item, recipe,
research node, hull repair, consumable, palette, job, start role, encounter,
scenario, section, ship or station fails `content lint` and refuses the mod
at load. The message names the first such id and `content migrate`.

`content lint` is stricter than the game here. The game checks only the mods
you enable together. Lint checks every mod in the repository at once, so two
repository mods that share an item id fail lint even when no one enables
both. `content lint --target <dir>` checks your mod against every repository
mod the same way. Lint cannot see mods from outside the repository, so such a
mod can still conflict with yours when the game loads them together.

## Saved worlds

A saved world is pinned to the content catalog it was played on. Load refuses
the world when the catalog changed, and leaves its files as they were. These
changes refuse it:

- a change to the effective RON entry of any id, or to the mod that won it;
- a change to any mod's manifest metadata;
- a change to an effective `.nova` value, such as a price, a mass, a recipe,
  a handler, or the order of a handler's actions;
- a change to the mod that wins a `.nova` section id, because generated ships
  prefer parts from one mod.

These changes keep it:

- `.nova` formatting, whitespace, and comments;
- an item or research `description` in `.nova`;
- a `.nova` declaration that a dependent mod replaces.

A world saved before `.nova` gameplay joined the catalog is refused. There is
no migration.
