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
|- campaign.content.ron
|- scenarios.content.ron
|- sections.content.ron
|- icon.png
|- screenshots/
|  `- mission.png
`- textures/
   `- skybox.png
```

Only the bundle manifest has a fixed role. The content filenames and folder
layout are your choice, but every content file must end in `.content.ron` and be
listed by the manifest.

The manifest filename must use the mod id as its stem:
`my-mod.bundle.ron`. Do not name it only `bundle.ron`.

## The bundle manifest

The bundle tells the loader which files belong to the mod:

```ron
(
    content: [
        "campaign.content.ron",
        "scenarios.content.ron",
        "sections.content.ron",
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

Every `*.content.ron` file is a RON list. One file may contain any mix of the
nineteen item kinds:

```ron
[
    Campaign((
        id: "my_campaign",
        name: "My Campaign",
        scenarios: ["my_first_mission"],
    )),
    Scenario((
        id: "my_first_mission",
        name: "First Mission",
        description: "Clear the shipping lane.",
        cubemap: "self://textures/skybox.png",
        events: [],
    )),
    Section((
        base: (
            id: "my_mod_hull",
            name: "My Hull",
            description: "A custom armor block.",
            health: 150.0,
            density: 1.0,
            strip_keep: Some("base/Panel"),
        ),
        kind: Hull((
            render_mesh: Some("dep://base/gltf/hull-01.glb#Scene0"),
        )),
    )),
    Recipe((
        id: "my_mod/assemble_hull",
        inputs: [("base/Frame", 1), ("base/Panel", 1)],
        output: Section("my_mod_hull"),
        duration_secs: None,
    )),
    Ship((
        id: "my_corvette",
        name: "My Corvette",
        design: (sections: []),
    )),
    Station((
        id: "my_outpost",
        name: "My Outpost",
        about: "A collar, a bridge and a plate.",
        design: (hull: (sections: []), research: ["base/t1_core"]),
    )),
    StartRole((
        id: "my_courier",
        name: "Courier",
        icon: Container,
        about: "A light freighter with no weapons.",
        hull: "base/light_freighter",
        kit: (credits: 2000, stock: {"base/Rations": 50}),

        goal: (
            title: "Courier runs",
            steps: [(job: "base/freight_delivery", count: 3)],
        ),
        research_grants: [],
        lore: "Couriers carry what stations cannot make.",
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
    Item((
        id: "my_mod/survey_core",
        name: "Survey core",
        about: "A sealed sensor core.",
        category: Parts,
        mass_g: 5000,
        target_price_cr: Some(60),
        craft_only: false,
    )),
    Recipe((
        id: "my_mod/survey_core",
        inputs: [("base/SalvagedParts", 1)],
        output: Item("my_mod/survey_core", 1),
        duration_secs: Some(12.0),
    )),
    Consumable((
        item: "base/RepairKit",
        effect: Repair(
            health: 120.0,
            duration_secs: 12.0,
        ),
    )),
    Encounter((
        id: "my_mod/survey_call",
        weight: 1,
        player: Any,
        kind: Hail(
            job: Supply,
            line: "Survey boat calling any ship. Our stores are empty. Can you spare some?",
        ),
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

An `Item` adds a new entry to the item catalog, or replaces one your mod
depends on. Every field is required: `id`, `name` and `about` are not blank;
`category` is one of `Raw`, `Material`, `Repair`, `Ammo`, `Medical`, `Food`,
`Parts`, or `Contraband`. A supply job for `Medical` stock reads as a rescue.
A lawful market does not deal in `Contraband`; see [Stations](../stations/).
`mass_g` must be above 0 and no greater than `1000000`, so one item fits a
canister. `target_price_cr` is a positive credit anchor or `None` for an item
that is not traded. `craft_only` is `true` for an item no market deals in; it
then must have no price.

A `.nova` `item` takes the same fields: `name`, `description`, `category` in
lower case (`raw` to `contraband`), `mass_g`, an optional
`target_price_cr` and an optional `craft_only = true`. Every field but these
two is required, so a missing or unknown `category` fails to parse. With no
price, an item that one single-output recipe makes takes a derived price
(see [Prices](../prices/)); `craft_only = true` stops that. The base items are `.nova`, and the Mod
Editor writes a new item to the mod's `.nova` file.

```nova
item my_mod/survey_core {
  name = "Survey core"
  description = "A sealed sensor core."
  category = parts
  mass_g = 5000
  target_price_cr = 60
}
```

Content references item IDs directly. A weapon authors its `ammo` ID, a RON
asteroid kind names an [asteroid cargo table](../cargo/), and a hull repair
names the item to consume. A dependent mod may replace an item definition.
Two unrelated packs cannot define the same ID.

### Hull repairs

A RON `HullRepair` rule gives a section pattern, an item, health restored per
item, and the time per item in seconds. The matching exact prototype rule
wins over the matching namespace rule, then the global rule. The base rule
consumes one hull plate to restore up to 45 HP in 4 s.

Splitting these into `campaign.content.ron`, `scenarios.content.ron`, and
`sections.content.ron` is a readability convention, not a loader requirement.
Large mods can use one scenario per file and list all of them in `content`.

### Recipes

Item outputs go to [Craft](../stations/#craft); section outputs supply
instant assembly costs to [Hull](../sections/#build-recipe). The base iron plate:

```ron
Recipe((
    id: "base/iron_plate",
    inputs: [("base/IronOre", 2)],
    output: Item("base/IronPlate", 1),
    duration_secs: Some(6.0),
)),
```

| field | meaning |
|---|---|
| `id` | what the recipe is known by. Prefix it with your mod id. A base id such as `base/pdc_round` replaces that recipe whole |
| `inputs` | `(item, count)` pairs one batch takes, in the order the pane shows them |
| `output` | `Item(id, count)` for Craft, or `Section(id)` for Hull |
| `duration_secs` | `Some(seconds)` for timed item batches; `None` for instant section assembly |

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
  at least the output's `bid_cr`, as a recipe may run on board with no fee, each price as the share of its
  `lot`. Otherwise a player buys the inputs, crafts and sells at a profit
  from reference prices alone. A `CraftOnly` output has no bid, so this rule
  does not judge it;
- takes a `CraftOnly` item as an input;
- makes an output heavier than its inputs, so a batch always fits the cargo;
The price and mass rules read the merged catalog. A mod that breaks a rule
by replacing a recipe or item is refused.

### Research nodes

<!-- Format and rules: crates/nova_gameplay/src/research.rs
     (`ResearchNodeDesign`, `research_tree_faults`, `GameResearchTree`);
     merged-tree rules: crates/nova_assets/src/items.rs `item_pack_faults`;
     base: assets/base/research/base.nova. -->

A `ResearchNode` is one node of the station research tree. A station holds a
set of nodes; the sections those nodes open are what it rebuilds, and the player's nodes are the player's blueprints to fit at a `Refit` station. Its key is
`id`. Every field is required. The example mod's node:

```ron
ResearchNode((
    id: "example/plated_hulls",
    name: "Plated hulls (Example Mod)",
    about: "The plated hull section.",
    needs: ["base/t1_core"],
    units: 15,
    unit_secs: 20.0,
    packs: {"base/ResearchPack": 1},
    effects: [UnlockRecipe("example/assemble_example_plated_hull_section")],
    repeats: false,
)),
```

| field | meaning |
|---|---|
| `id` | the node id; a station's `research` names it |
| `name`, `about` | what the Research pane shows. Not empty |
| `needs` | the nodes it needs: known ids, no repeats, no cycle. A node may have no prerequisites. |
| `units`, `unit_secs` | how many units it takes and the game seconds of one. Positive for paid nodes; zero for free starting nodes |
| `packs` | the items one unit spends, by item ID. Each ID must exist, and each count must be above 0. Empty only for free starting nodes |
| `effects` | Recipe unlocks by recipe ID, stat bonuses or salvage recovery. See [Effects](../research/#effects). |
| `repeats` | whether the player may research it again once done; each level takes 5 units more. See [Repeating nodes](../research/#repeating-nodes) |

Lint and load reject unknown IDs, cyclic prerequisites, invalid costs and
invalid effects. Multiple nodes may unlock the same recipe; any one is
enough. A mod may replace a research node from a dependency by ID.

### Consumables

<!-- Format and rules: crates/nova_gameplay/src/consumable.rs
     (`ConsumableDesign`, `ConsumableType`, `consumable_faults`,
     CONSUMABLE_DURATION_MAX_SECS 60); merged-catalog rules:
     crates/nova_assets/src/items.rs `item_pack_faults`; base:
     assets/base/repairs/base.nova. -->

A `Consumable` makes an item usable from the Inventory pane's **Use** button:
one use takes one item and starts its effect. There is no flight key. Its key
is `item`. Every field is required.

| field | meaning |
|---|---|
| `item` | the item id a use takes one of |
| `effect` | the effect below |

| effect | fields | does |
|---|---|---|
| `Repair` | `health`, `duration_secs` | heals `health` over `duration_secs` on the game clock, each tick to the live, enabled section with the lowest health share. Never a lost section. Ends early when nothing is damaged, and the rest is lost |

The base game makes `base/RepairKit` usable:
`Consumable((item: "base/RepairKit", effect: Repair(health: 80.0, duration_secs: 10.0)))`.
A consumable for an item another pack already made usable replaces it whole,
as the example above does. A mod may make several items repair consumables;
a ship runs one repair at a time.

Lint, then load, refuse a pack whose consumable:

- names an item no loaded pack defines;
- runs a `duration_secs` that is not above 0 and at most 60;
- heals a `health` that is not finite or not above 0;
- is defined twice in one pack.

The rules run on the merged catalog, so a refused pack is switched off with
every pack that depends on it, as for an item error.

Generated stations stock every consumable item as a trade good where the
market deals in it, mod consumables included: a lawful station does not
stock a `Contraband` item. A running repair is saved with the ship by item,
and resumes on Load. Load refuses a save whose running repair names an item
the catalog does not make usable, or whose clock is outside its duration.

### Encounters

<!-- Format and rules: crates/nova_gameplay/src/encounter.rs
     (`EncounterDesign`, `EncounterType`, `EncounterPlayerType`,
     `HailJobType`, `encounter_faults`, HAIL_LINE_MAX_CHARS 120,
     `plan_encounter_draw`, ENCOUNTER_GAP_S); pack rules:
     crates/nova_assets/src/items.rs `item_pack_faults`; base:
     assets/base/encounters/base.content.ron. -->

An `Encounter` is one thing the open world may put ahead of the player on a
long flight. The game owns the director: it decides when an encounter is due
and what each kind does. A mod changes which encounters exist, how often each
one is drawn and what a hailing crew says. Its key is `id`. Every field is
required.

| field | meaning |
|---|---|
| `id` | the encounter id, prefixed with your mod id |
| `weight` | its share of the draw among the encounters the player qualifies for: a weight of 3 is drawn three times as often as a weight of 1 |
| `player` | `Any` for every hull, or `Armed` for a hull that carries a weapon only |
| `kind` | the kind below |

| kind | fields | is |
|---|---|---|
| `Hail` | `job`, `line` | a stranded hull that calls the player and offers a job. `job` is `Distress` (dock with the caller) or `Supply` (bring the caller goods and dock with it). `line` is what the caller says on comms |
| `Ambush` | none | hostile hulls that wait ahead |
| `Derelict` | none | a derelict hull that drifts ahead |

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

- A new id adds a campaign, scenario, section, ship, style, lesson, recipe,
  consumable, encounter, or theme.
- An id that already exists replaces that whole entry.
- A duplicate id inside one bundle is a conflict: the load logs it, keeps the
  first entry, and loads the rest of the bundle.

For sections, the key is `base.id`. For campaigns, scenarios, ships, styles,
lessons, recipes, research nodes, encounters, and UI themes, the key is `id`.
For consumables, the key is `item`. Prefix new ids with your mod id to avoid accidental collisions.

An item id follows a stricter rule: a new id adds, but an id another pack
already defines is replaced only when your mod depends on that pack, directly
or through others (base counts as a dependency of every mod). Two packs that
share an id with no such one-way chain between them are BOTH refused, in
either load order. A pack that defines one item id twice is refused too. Any
item error refuses the WHOLE pack, not only the item: a mod is switched off
with every mod that depends on it, as for a failing section, and an error in
`base` stops the game. Research nodes follow this item rule
too.

A `.nova` file follows a namespace rule. Its `mod "<id>"` header, when it has
one, must name the mod that lists the file. Your namespace is your mod id with
each `-` written `_`: mod `red-run` owns `red_run`. A mod from the Mod Editor
owns the namespace of the id it publishes under, so `editor_red-run` owns
`red_run` too; the game reads that from its install record, never from the
mod's files. Two enabled mods may not own one namespace. A declaration in your
namespace, `<namespace>/name`, defines that id. A declaration `X/name` in
another namespace overrides a declaration of the same kind that the mod owning
`X` makes, in `.nova` or in RON, and that mod must be a dependency of yours,
directly or through others (base counts). A RON bare id such as `HullPlate` is
not `base/HullPlate`. These fail `content lint` and refuse your mod at load:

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

One id in RON and in `.nova` resolves in dependency order. A `.nova`
declaration replaces the RON declaration of a mod that yours depends on, and
the game uses the `.nova` one everywhere, generated ship parts included. Only
`.nova` may override `.nova`. These pairs also fail `content lint` and refuse
the mods that declare them at load:

- `cross_format_duplicate`: one mod declares the id in RON and in `.nova`.
- `ron_overrides_nova`: a RON declaration in a mod that depends on yours
  replaces your `.nova` one.
- `id_collision`: the other mod is not your dependency and does not depend on
  yours.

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
