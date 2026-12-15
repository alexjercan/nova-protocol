# Mod files

A Nova Protocol mod is a folder that contains one bundle manifest, one or more
content files, and any art or audio that the mod owns. Content files can define
nineteen kinds of reusable item: campaigns, scenarios, ship sections, whole
ships, stations, ship skin styles, faction palettes, training lessons, UI
themes, items, start roles, price tables, trade profiles, recipes,
consumables, research packs, research nodes, encounters, and music tracks.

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
            advancement: 0.0,
            draw_weight: 1.0,
            build: (
                credits: 80,
                parts: {"Frame": 1, "Panel": 1},
                strip_yield: 0.5,
                // Optional: a whole section gives back at least one.
                strip_keep: Some("Panel"),
            ),
        ),
        kind: Hull((
            render_mesh: Some("dep://base/gltf/hull-01.glb#Scene0"),
        )),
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
        hull: (sections: [], integrity: (collapse_threshold: Some(0.5))),
        storage_cap_g: 50000,
        stock: {},
        credits: 500,
    )),
    StartRole((
        id: "my_courier",
        name: "Courier",
        icon: Container,
        difficulty: One,
        about: "A light freighter with no weapons.",
        hull: "light_freighter",
        kit: (credits: 2000, stock: {"Rations": 50}),
        jobs: Trade,
        goal: (
            title: "Courier runs",
            steps: [
                (kind: CargoRuns(jobs: 3), reward_cr: 3000),
            ],
        ),
        research_grants: [],
        fitted_section_perks: [],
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
        market: Traded(lot: 1, ask_cr: 60, bid_cr: 45),
    )),
    Recipe((
        id: "my_mod/survey_core",
        inputs: [("Frame", 1)],
        output: ("my_mod/survey_core", 1),
        duration_secs: 12.0,
        station_fee_cr: 2,
        tier: T1,
    )),
    Consumable((
        item: "RepairKit",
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
`category` is one of `Raw`, `Material`, `Repair`, `Ammo`, `Food`, `Parts`,
`Contraband`, `Research`. `Raw` is mined ore; a `Material` is what a recipe
refines or combines, and a section build takes only `Parts`, never a
`Material`. The market of a living lawful station does not buy or sell a
`Contraband` item, see [Stations](../stations/). `mass_g` is above 0.

`market` is `Traded(lot, ask_cr, bid_cr)` or `CraftOnly`. For `Traded`,
`lot` is above 0 and `bid_cr` is at most `ask_cr`. `ask_cr` and `bid_cr`
price one lot of `lot` items, not one item: a trade pays its share, rounded
up for a Buy and down for a Sell, see
[Reference price](../prices/#how-a-trader-prices). A `CraftOnly` item has no
price: no market buys, sells or stocks it, a job never asks for it, and the
Inventory pane shows no price for it. Only a `Research` item is
`CraftOnly`, and every `Research` item is: it is a research pack, made by a
recipe and named by a `ResearchPack` design, see
[Research packs](#research-packs). A recipe input, a section build part, a
trade profile and a station stock never name a `CraftOnly` item. Any ship's stock, a cargo
canister, or a trade may carry the id, mod items included. The base game
must define fourteen role ids that the game itself uses: `HullPlate` feeds a
repair, the ammunition feeds a weapon's reload, the ores are mining yield,
generated ships draw the two trade goods `Rations` and `Frame`, a supply
job that asks for `Medkit` reads as a rescue, and refurbishment charges
`Frame`, `Panel`, `Mechanism` and `Nozzle`. Those four parts must also
keep a recipe that makes them. A role id keeps its category: `HullPlate`
and `Medkit` are `Repair`; `PdcRound`, `RailSlug` and `Torpedo` are `Ammo`;
`StoneOre`, `IronOre`, `WaterIce` and `CarbonOre` are `Raw`; `Rations` is
`Food`; `Frame`, `Panel`, `Mechanism` and `Nozzle` are `Parts`. Every item fits one cargo canister, so its `mass_g` is at most
`1000000`. A mod that depends on the base game may replace a role id whole,
with its own `name`, `about`, `mass_g` and `market`, but not another
`category`. A replacement that breaks either rule is an
error. An id two unrelated packs both define is refused in both, whatever
load order; a pack that depends on the id's owner may replace it whole. See
[Scenario objects](../objects/#inventory) for the item table and the stock
format.

Splitting these into `campaign.content.ron`, `scenarios.content.ron`, and
`sections.content.ron` is a readability convention, not a loader requirement.
Large mods can use one scenario per file and list all of them in `content`.

### Recipes

A `Recipe` is one row of the Craft list, see [Craft](../stations/#craft).
Every field is required. The base iron plate:

```ron
Recipe((
    id: "base/iron_plate",
    inputs: [("IronOre", 2)],
    output: ("IronPlate", 1),
    duration_secs: 6.0,
    station_fee_cr: 2,
    tier: T1,
)),
```

| field | meaning |
|---|---|
| `id` | what the recipe is known by. Prefix it with your mod id. A base id such as `base/pdc_round` replaces that recipe whole |
| `inputs` | `(item, count)` pairs one batch takes, in the order the pane shows them |
| `output` | the `(item, count)` one batch makes |
| `duration_secs` | game seconds one batch runs |
| `station_fee_cr` | credits a batch the recipe pays a station that crafts it for the player. It runs on board, anywhere and in flight too, with no fee, while no [node](#research-nodes) opens it or the player holds the node that does, docked or not. Else it runs only docked at a living station whose tier, from its `advancement`, is at least the recipe's `tier`, or whose `research` [nodes](#research-nodes) open the recipe, and pays this fee. A station the player owns takes no fee |
| `tier` | `T1`, `T2` or `T3`: the recipe's band, which a Craft list row shows on hover. The node that opens a recipe generates no lower than the tier's floor: 0, 0.25 or 0.5. The Craft list lists only the recipes that run where the ship is: a recipe the player cannot run on board and that is above the docked station's tier is not listed unless the station's research opens it there |

Lint, then load, refuse a recipe that:

- has a blank id, lists no input, lists an input twice, or lists one with a
  count of `0`;
- makes `0` of its output, takes its own output, or names an id no loaded
  mod defines;
- makes an output another recipe already makes: one recipe per output, so a
  Craft can queue the craft of an input it lacks. Replace the other recipe by
  its id instead;
- runs `0` seconds, a negative time, or a time that is not finite;
- costs less than its output sells for: the inputs at their `ask_cr` must be
  at least the output's `bid_cr`, as a recipe may run on board with no fee, each price as the share of its
  `lot`. Otherwise a player buys the inputs, crafts and sells at a profit
  from reference prices alone. A `CraftOnly` output has no bid, so this rule
  does not judge it;
- takes a `CraftOnly` item as an input;
- makes an output heavier than its inputs, so a batch always fits the cargo;
- has a tier below the tier of the recipe that makes one of its inputs, so a
  station that crafts a recipe can craft its whole chain. The base steel is
  `T2`, so armor plate, torpedoes and rail slugs, which take it, are `T2` or
  more;
- has a tier floor below the lowest `advancement` of a
  section that reloads its output from the cargo. A station that cannot
  build a railgun must not make rail slugs: the base rail slug is `T3`, with
  the railgun lance at 0.5.

A section whose `advancement` is below the floor of a part's recipe tier is
refused too, see [Build recipe](../sections/#build-recipe).

The price, mass and tier rules read the merged catalog. When a mod replaces
an input, the output, an input's recipe or a section that fires the output and
breaks a rule, that mod is refused, not the pack it depends on.

### Research packs

<!-- Format and rules: crates/nova_gameplay/src/research.rs
     (`ResearchPackDesign`, `research_pack_faults`); merged-catalog rules:
     crates/nova_assets/src/items.rs `item_pack_faults`; base:
     assets/base/research/base.content.ron. -->

A `ResearchPack` names a `Research` item and the research tier it serves.
Its key is `item`. Every field is required. The base research pack:

```ron
ResearchPack((
    item: "ResearchPack",
    tier: T1,
)),
```

| field | meaning |
|---|---|
| `item` | the `Research` item this design describes |
| `tier` | `T1`, `T2` or `T3`: the tier of the recipe that makes the pack |

Lint, then load, refuse a research pack whose `item` names no item or an
item that is not `Research`, a pack no recipe makes, a pack whose `tier`
differs from its recipe's tier, and a `Research` item with no research
pack. Two mods define one research pack only along a dependency chain, as an
item; the mod that depends on the other replaces the whole entry.
The base game ships three: `ResearchPack` (T1, opened by no node),
`AdvancedResearchPack` (T2) and `ExpertResearchPack` (T3, each opened by its
band marker). See [Research for mods](../research/) for the whole rule set.

### Research nodes

<!-- Format and rules: crates/nova_gameplay/src/research.rs
     (`ResearchNodeDesign`, `research_tree_faults`, `GameResearchTree`);
     merged-tree rules: crates/nova_assets/src/items.rs `item_pack_faults`;
     base: assets/base/research/base.content.ron. -->

A `ResearchNode` is one node of the station research tree. A station holds a
set of nodes; the sections those nodes open are what it rebuilds, and the player's nodes are the player's blueprints to fit at a `Refit` station. Its key is
`id`. Every field is required. The example mod's node:

```ron
ResearchNode((
    id: "example/plated_hulls",
    name: "Plated hulls (Example Mod)",
    about: "The plated hull section.",
    tier: T1,
    needs: ["base/t1_core"],
    units: 15,
    unit_secs: 20.0,
    packs: {"ResearchPack": 1},
    effects: [UnlockSection("example_plated_hull_section")],
    repeats: false,
    generation: Always(threshold: 0.1),
)),
```

| field | meaning |
|---|---|
| `id` | the node id; a station's `research` names it |
| `name`, `about` | what the Research pane shows. Not empty |
| `tier` | `T1`, `T2` or `T3`: the research band it shows in, at least the highest band its closure marks and each need's `tier`. Each node of a band other than its marker needs the marker |
| `needs` | the nodes it needs: known ids, no repeats, no cycle. Empty only at the one root, `base/t1_core` |
| `units`, `unit_secs` | how many units it takes and the game seconds of one. Above 0; 0 only at the root |
| `packs` | the research packs one unit spends, by pack item. Each a known research pack of at most the node's tier, each count above 0. Empty only at the root |
| `effects` | at least one: `ResearchTier(T2)` or `ResearchTier(T3)`, which marks the first node of a research band and opens nothing (one node marks each band, the root marks `T1`, and a marker needs only lower bands), `UnlockRecipe(id)` of a recipe, which the player's ships then craft on board with no fee, a station that holds the node crafts above its tier, and every station the player owns then crafts, `UnlockSection(id)`, `UnlockSectionWith(section: id, with: node)`, which opens the section once the holder also holds `with`, in either order, `Bonus(stat: .., percent: ..)` of `CraftTime`, `AmmoTime`, `ResearchTime`, `StorageCap`, `RailRecoil` or `RailReload`, `Approach(stat: .., percent: ..)` of any of these but `StorageCap`, or `SalvageRecovery(percent: ..)`, which a wreck Strip pays. Rules: [Effects](../research/#effects) |
| `repeats` | whether the player may research it again once done; each level takes 5 units more. See [Repeating nodes](../research/#repeating-nodes) |
| `generation` | `Always(threshold: ..)`: every generated station at or above the threshold holds it. `Drawn(threshold: ..)`: a seeded half of them do. The threshold is in [0, 1], at least each need's, each opened section's advancement and each opened recipe's tier floor |

Lint, then load, refuse a tree with no root or two, a band marked by no node
or by two, a marker that needs a node of its own band or above, a node of a
band that does not need its marker, a node of the root or a marker's needs
that is `Drawn`, a
section that no node opens or two nodes open, a recipe that two nodes
open, a `T1` `Station` recipe a node opens, an effect outside its rule, a
repeating root and a repeating node that marks a band, or opens a recipe or
a section. Two mods define one node only along a dependency chain, as an item; the mod that depends on
the other replaces the whole node, and the node keeps its row on the
Research pane. A mod that adds a section adds the node that opens it. See
[Research for mods](../research/) for every lint fault, the tree layout and
how saves name nodes.

### Consumables

<!-- Format and rules: crates/nova_gameplay/src/consumable.rs
     (`ConsumableDesign`, `ConsumableType`, `consumable_faults`,
     CONSUMABLE_DURATION_MAX_SECS 60); merged-catalog rules:
     crates/nova_assets/src/items.rs `item_pack_faults`; base:
     assets/base/consumables/base.content.ron. -->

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

The base game makes `RepairKit` usable:
`Consumable((item: "RepairKit", effect: Repair(health: 80.0, duration_secs: 10.0)))`.
A consumable for an item another pack already made usable replaces it whole,
as the example above does. A mod may make several items repair consumables;
a ship runs one repair at a time.

Lint, then load, refuse a pack whose consumable:

- names an item no loaded pack defines;
- names a role id the game spends itself, such as `HullPlate` or `Torpedo`
  (see [Content files](#content-files));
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
- A [price table](../prices/) holds the factors a generated trader prices
  every item by. One table: a mod that states one replaces it.
- A [trade profile](../trade-profiles/) says what a visiting ship trades with a
  station and which jobs it posts on the station's board.
- An [item](../objects/#inventory) is one entry in the catalog a ship's stock,
  a cargo canister, or a trade can carry - what it is called, what it is for,
  what it weighs, and what a trader pays for it.
- A [recipe](#recipes) turns cargo items into another item, on the ship or at
  a station.
- A [consumable](#consumables) makes an item usable from the Inventory pane,
  such as a repair kit.
- A [research node and a research pack](../research/) make the station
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
For consumables and research packs, the key is `item`. Prefix new ids with your mod id to avoid accidental collisions.

An item id follows a stricter rule: a new id adds, but an id another pack
already defines is replaced only when your mod depends on that pack, directly
or through others (base counts as a dependency of every mod). Two packs that
share an id with no such one-way chain between them are BOTH refused, in
either load order. A pack that defines one item id twice is refused too. Any
item error refuses the WHOLE pack, not only the item: a mod is switched off
with every mod that depends on it, as for a failing section, and an error in
`base` stops the game. Research packs and research nodes follow this item rule
too.

`content lint` is stricter than the game here. The game checks only the mods
you enable together. Lint checks every mod in the repository at once, so two
repository mods that share an item id fail lint even when no one enables
both. `content lint --target <dir>` checks your mod against every repository
mod the same way. Lint cannot see mods from outside the repository, so such a
mod can still conflict with yours when the game loads them together.
