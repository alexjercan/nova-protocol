# Research for mods

<!-- Format and tree rules: crates/nova_gameplay/src/research.rs
     (`ResearchNodeDesign`, `ResearchPackDesign`, `ResearchEffectType`,
     `ResearchStatType`, `ResearchGenerationType`, `research_tree_faults`,
     `research_pack_faults`, `GameResearchTree::layout`, `generated`).
     Merged-tree rule and charges: crates/nova_assets/src/items.rs
     (`item_pack_faults`, `research_faults`). Saves:
     crates/nova_world_base/src/save/mod.rs `check_saved_research`. Base:
     crates/nova_authoring/src/base_content/research.rs, generated into
     assets/base/research/base.content.ron. Example:
     assets/mods/example/example.content.ron. -->

Each station holds a set of nodes from one research tree. The nodes decide
which sections the station builds, which `Station` recipes it crafts, its
tier and its bonuses. A station the player owns adds nodes by research: it
spends research packs from its hold. The player side is in the
[wiki](../../wiki/research/).

A mod authors the tree with two content kinds, as it authors items:

- `ResearchNode` is one node of the tree, keyed by `id`.
- `ResearchPack` makes a `Research` item a research pack, keyed by `item`.

Both go in any `*.content.ron` file of any bundle. Lint and load judge the
tree that all enabled mods make together, not one file. For general RON
spelling rules, see
[RON spelling rules](../reference/#how-ron-content-is-written).

## The ResearchPack item

A pack is three entries: a craft-only `Item`, the `Recipe` that makes it,
and its `ResearchPack`. The base T2 pack:

```ron
Item((
    id: "AdvancedResearchPack",
    name: "Advanced research pack",
    about: "Steel, circuit and panel packed for a station's research. Crafted at a T2 station, never traded.",
    category: Research,
    mass_g: 70000,
    market: CraftOnly,
)),
Recipe((
    id: "base/advanced_research_pack",
    inputs: [("Steel", 1), ("Circuit", 1), ("Panel", 1)],
    output: ("AdvancedResearchPack", 1),
    duration_secs: 20.0,
    site: Station(fee_cr: 8),
    tier: T2,
)),
ResearchPack((
    item: "AdvancedResearchPack",
    tier: T2,
)),
```

| field | type | meaning |
|---|---|---|
| `item` | item id | the pack item and the key. A `Research` item that is `market: CraftOnly` |
| `tier` | `T1`, `T2` or `T3` | the research tier the pack serves. It equals the tier of the recipe that makes the item. A node below this tier does not spend the pack |

Every field is required. For the `Item` and `Recipe` fields, see
[Content files](../mod-files/#content-files) and
[Recipes](../mod-files/#recipes). The base game ships three packs:
`ResearchPack` (`T1`, a `Ship` recipe), `AdvancedResearchPack` (`T2`) and
`ExpertResearchPack` (`T3`, both `Station` recipes).

## The ResearchNode item

The example mod's node:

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
    generation: Always(threshold: 0.1),
)),
```

Every field is required. There is no default.

| field | type | meaning |
|---|---|---|
| `id` | string | the node id and the key. Use the recipe style `<namespace>/<name>`. Saves, authored stations and other nodes name it, so an id is a promise |
| `name` | string | what the Research pane shows. Not empty |
| `about` | string | one line on what it gives. Not empty |
| `tier` | `T1`, `T2` or `T3` | the band the Research pane shows it in: the highest tier its closure opens (the node and every node it needs, directly or through others) |
| `needs` | list of node ids | the nodes it needs. Known ids, no repeat, not itself, no cycle. Empty only at the one root, `base/t1_core` |
| `units` | whole number | how many units it takes. Above 0; 0 only at the root |
| `unit_secs` | number | game seconds one unit takes on the station's research clock. Finite and above 0; 0.0 only at the root |
| `packs` | map of item id to whole number | the packs one unit spends. Each key has a `ResearchPack` of at most the node's `tier`; each count above 0. Empty only at the root |
| `effects` | list | what the node gives, at least one, see [Effects](#effects) |
| `generation` | `Always(threshold: ..)` or `Drawn(threshold: ..)` | how a generated station comes to hold it, see [Generation](#generation) |

### Effects

| effect | what it gives the station | rule |
|---|---|---|
| `UnlockTier(T2)`, `UnlockTier(T3)` | the craft tier | each tier is opened by exactly one node; only the root opens `T1` |
| `UnlockRecipe("<id>")` | a `Station` recipe it crafts | a loaded `Station` recipe. No node opens a `Ship` recipe: it runs on any ship |
| `UnlockSection("<id>")` | a section it builds | a loaded section |
| `Bonus(stat: <stat>, percent: <n>)` | a station stat moves by `percent` | not 0, the sign of the stat's cap, and the tree's sum of each stat within its cap |

Each `Station` recipe and each section is opened by exactly one node.

| stat | what it changes at the station | cap |
|---|---|---|
| `CraftTime` | the time of a `Station` recipe batch in its Production slots | -50 |
| `AmmoTime` | the time of a batch whose output is an `Ammo` item, in its Production slots | -60 |
| `RefitCost` | the credits a section costs there | -50 |
| `StorageCap` | the cap of the player's storage there | +100 |

No stat changes research time.

### Generation

A generated station holds a node when its advancement is at or above the
`threshold` and it holds every node the node needs. An `Always` node then
joins every such station. A `Drawn` node joins with chance 0.5, drawn once
per civilization and node id, so a civilization knows it or not at every
advancement that reaches it. The parts a civilization builds are the
sections its set opens.

The threshold is in [0, 1]. It is at least the threshold of each need, the
`advancement` of each section the node opens and the tier floor (0, 0.25
or 0.5) of each recipe it opens. The root is `Always(threshold: 0.0)`. The
spine is the root, each node that opens a tier, and every node such a node
needs, directly or through others. A spine node is `Always`.

An authored station holds the nodes its [`research`](../stations/#the-station-item)
list names. A station the player owns adds nodes by research; no other
station adds any.

## What a mod can do

| a mod wants to | how | what lint checks |
|---|---|---|
| add a node between tiers | a new node, and an override of the tier node by id with a longer `needs`. The override restates the whole node | the new node is `Always`, since it is now on the spine, and its threshold is at most the tier node's |
| open its own section or station recipe | a new node with `UnlockSection` or `UnlockRecipe` of its own id | the id is loaded, and exactly one node opens it. A mod section or station recipe that no node opens is a fault |
| add a pack | an `Item` (`Research`, `CraftOnly`), its `Recipe`, a `ResearchPack`, and a node that spends it | the pack tier equals its recipe's tier; no node below that tier spends it |
| change a base node's cost or effects | an override by id that restates the whole node | the whole merged tree again |
| remove a node | no form: the merge only adds or replaces by id. Override the node to move its effects to a node of yours; the old node keeps at least one effect | a node with no effect is a fault |
| author nodes in the mod editor | no: write them in a content file. The editor lists a mod's nodes and keeps them through a save, but does not open or make one. It makes research packs | - |

The example mod does the first two. Its `example/plated_hulls` node opens
its section, and it overrides `base/t2_metallurgy` with
`"example/plated_hulls"` added to `needs`, so every T2 station holds the
plated hulls:

```ron
ResearchNode((
    id: "base/t2_metallurgy",
    name: "T2 metallurgy",
    about: "Steel and armor plate, and with them the Advanced research pack. The station reaches T2.",
    tier: T2,
    needs: [
        "base/twin_pdc",
        "base/torpedo_bays",
        "base/line_speed_1",
        "example/plated_hulls",
    ],
    units: 40,
    unit_secs: 30.0,
    packs: {"ResearchPack": 1},
    effects: [
        UnlockTier(T2),
        UnlockRecipe("base/steel"),
        UnlockRecipe("base/armor_plate"),
        UnlockRecipe("base/advanced_research_pack"),
    ],
    generation: Always(threshold: 0.25),
)),
```

A node id follows the [item rule](../mod-files/#overlay-behavior): a mod
may define a node id again only when it depends on the mod that defined
it, directly or through others. The base game is a dependency of every
mod, so every mod may override a base node. Two mods that define one id
with no such chain are both refused. So two mods that each put a node
between `T1` and `T2` both override `base/t2_metallurgy`, and they load
together only when one depends on the other.

## What a mod cannot do

| want | why it is closed |
|---|---|
| a new effect kind | the effects are a closed set. Each has a reader in game code: the craft gate, the station catalogue, the bonus readers |
| a new bonus stat | the stats are a closed set. Each has its readers and one cap in game code |
| a tier above `T3` | the tiers are a closed set: recipes, the input-tier rule, the tier chips and the pack tiers read them |
| a second root, or another draw | one root holds every station's first parts, and the draw chance is fixed at 0.5 |
| make a station research that the player does not own | no other station researches |

A change to any of these is a game-code change, see the
[developer book](../../dev/).

## Lint on the merged tree

Lint, then load, judge the tree of the base game and every enabled mod,
after overrides, in merge order. Lint and the load run the same check,
the one that judges items. The game judges the mods you enable together.
`content lint` judges every mod in the repository together, and
`content lint --target <dir>` judges your mod against them.

| rule | a fault |
|---|---|
| a node | an empty `id`, `name` or `about`; no effect; a need that is unknown, repeated or itself; a cycle |
| the root | no root, or more than one node with no need; a root that is not `Always(threshold: 0.0)`, costs units, time or packs, or does not open `T1` |
| cost | a node other than the root with 0 units, a `unit_secs` that is not finite and above 0, or no pack; a pack that is no research pack; a count of 0; a pack above the node's tier |
| threshold | outside [0, 1]; below a need's threshold; below an opened section's `advancement` or an opened recipe's tier floor |
| tiers | a tier opened by no node or by two; `T1` opened by a node that is not the root; a `tier` that is not the highest its closure opens; a spine node that is `Drawn` |
| what it opens | an unknown recipe or section; a `Ship` recipe; a `Station` recipe or a section that no node opens, or that two nodes open |
| closure | a recipe whose tier node is not in the closure of the node that opens it; a recipe or a section that takes an item a `Station` recipe makes, when the node that opens that `Station` recipe is not in the closure of its own node |
| bonuses | a bonus of 0, of the wrong sign or past its cap; a stat whose sum over the tree is past its cap |
| node ids | a node id one mod defines twice; one id that two mods define with no dependency chain between them |
| packs | a `ResearchPack` on no item or on an item that is not `Research`; a pack no recipe makes; a pack whose `tier` is not its recipe's tier; a pack one mod defines twice, or two mods define with no chain |
| items | a `Research` item with no `ResearchPack`; a `Research` item that is not `CraftOnly`; a `CraftOnly` item that is not `Research`; a `CraftOnly` item as a recipe input or a section build part |

A fault refuses the mod that set what it names: the node, the section or
the recipe. A fault that names things several mods set refuses each of
them that no other of them depends on, so a mod that breaks a base node by
an override is refused and the base game stays. A fault that names nothing,
such as a tree with no root, refuses the base game. A refused mod is
switched off with every mod that depends on it, and a fault in the base
game stops the game.

## Tree layout

The Research pane draws the tree from data. A node has no coordinates.

```text
column = tier band, then depth inside the band
  depth = 0 for the root and a node that opens a tier
          else 1 + the deepest need in the same band (1 when none is)
row    = merge order inside the column: the base file order, then each
         mod in load order, in its own file order
         an override keeps the row of the node it replaces
links  = one from each need to the node that needs it
```

The columns read left to right: `T1 core`, the `T1` branches, `T2
metallurgy`, the `T2` branches, and on. The example mod's
`example/plated_hulls` is `T1`, depth 1, after the last base `T1` branch.
File order is the only row control, and a new mod node goes to the end of
its column.

## Saves

A save names node ids: each station's set, and each owned station's queue
and units. A save is refused, never changed, when its nodes do not fit the
loaded tree:

| step | what happens |
|---|---|
| catalog | the save header holds a digest of every content entry and the mod that won it. A Load whose loaded mods give another digest is refused before the world is read, and the refusal names the mods it was saved with, see [A refused Load](../../wiki/getting-started/#a-refused-load) |
| node ids | after the digest matches, every station's set must be in the tree, hold the root and hold every node a held node needs. Each owned station's queue holds no unknown, held or repeated node, and no node ahead of a node it needs that is neither held nor ahead of it. Its units are of known nodes it does not hold, each below the node's `units`, and its clock is finite and not negative |

So a world saved with a mod that adds a node does not load without that
mod. Turn the mod on again to load it. A save checks the same rules before
it writes.

## Base tree

The base tree has 24 nodes: the root `base/t1_core`, the spine
`base/t2_metallurgy` and `base/t3_composites`, and 21 branch nodes. The
[wiki](../../wiki/research/#the-base-tree) tables each node's needs, cost,
effects and threshold. The tree is generated into
`assets/base/research/base.content.ron` from the base content builder;
never hand-edit that file.
