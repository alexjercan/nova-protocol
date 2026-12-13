# Research for mods

<!-- Format and tree rules: crates/nova_gameplay/src/research.rs
     (`ResearchNodeDesign`, `ResearchPackDesign`, `ResearchEffectType`,
     `ResearchStatType`, `ResearchGenerationType`, `research_tree_faults`,
     `research_pack_faults`, `GameResearchTree::layout`, `generated`,
     `scale`, `salvage_recovery`, `REPEAT_STEP_UNITS`, `PlayerResearch`).
     Merged-tree rule and charges: crates/nova_assets/src/items.rs
     (`item_pack_faults`, `research_faults`). Saves:
     crates/nova_world_base/src/save/mod.rs `check_saved_research`. Base:
     crates/nova_authoring/src/base_content/research.rs, generated into
     assets/base/research/base.content.ron. Example:
     assets/mods/example/example.content.ron. -->

Each station holds a set of nodes from one research tree. The nodes decide
which sections the station rebuilds, which recipes above its tier it crafts,
and its bonuses. A station's tier comes from its `advancement` only: `T1`
below 0.25, `T2` from 0.25 and `T3` from 0.5. A station crafts every
`Station` recipe at or below its tier. The player holds one
more set, saved with the world, and adds nodes to it by research, spending
research packs from the cargo of the ship or station the player controls, on
the play clock, with no owned station needed. At a
station the player owns, the player's nodes add their sections, bonuses and
Production recipes to the station's own, but never move its tier or the
recipes of the player's Craft there. The player fits a section at a `Refit`
station only with its exact blueprint: a node the player holds, done or
granted by the start role, opens it. The section's fitting tier is the
`tier` of that node, the higher of the two for `UnlockSectionWith`. A
station the player does not own fits up to its own tier alone; a station
the player owns fits up to the player's research tier (the highest band
marker held) alone. The player side is in
the [wiki](../../wiki/research/).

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
    about: "Advanced research pack",
    category: Research,
    mass_g: 1000,
    market: CraftOnly,
)),
Recipe((
    id: "base/advanced_research_pack",
    inputs: [("Steel", 1), ("Circuit", 1), ("Panel", 1)],
    output: ("AdvancedResearchPack", 1),
    duration_secs: 20.0,
    station_fee_cr: 8,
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
`ResearchPack` (`T1`, opened by no node), `AdvancedResearchPack` (`T2`) and
`ExpertResearchPack` (`T3`, each opened by its band marker).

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
    repeats: false,
    generation: Always(threshold: 0.1),
)),
```

Every field is required. There is no default.

| field | type | meaning |
|---|---|---|
| `id` | string | the node id and the key. Use the recipe style `<namespace>/<name>`. Saves, authored stations and other nodes name it, so an id is a promise |
| `name` | string | what the Research pane shows. Not empty |
| `about` | string | one line on what it gives. Not empty |
| `tier` | `T1`, `T2` or `T3` | the research band the Research pane shows it in: at least the highest band its closure marks (the node and every node it needs, directly or through others), and at least each need's `tier`. Each node of a band other than its marker needs the marker, directly or through others. A band moves no station tier and asks for no station of that tier |
| `needs` | list of node ids | the nodes it needs. Known ids, no repeat, not itself, no cycle. Empty only at the one root, `base/t1_core` |
| `units` | whole number | how many units it takes. Above 0; 0 only at the root |
| `unit_secs` | number | play seconds one unit takes; the queue pays its packs when the unit ends. Finite and above 0; 0.0 only at the root |
| `packs` | map of item id to whole number | the packs one unit spends. Each key has a `ResearchPack` of at most the node's `tier`; each count above 0. Empty only at the root |
| `effects` | list | what the node gives, at least one, see [Effects](#effects) |
| `repeats` | `true` or `false` | whether the player may research it again once done, see [Repeating nodes](#repeating-nodes) |
| `generation` | `Always(threshold: ..)` or `Drawn(threshold: ..)` | how a generated station comes to hold it, see [Generation](#generation) |

### Effects

| effect | what it gives the station | rule |
|---|---|---|
| `ResearchTier(T1)`, `ResearchTier(T2)`, `ResearchTier(T3)` | nothing: it marks the first node of a research band | exactly one node marks each band; only the root marks `T1`. A marker needs only nodes of lower bands, and every other node of its band needs it |
| `UnlockRecipe("<id>")` | a recipe it crafts above its tier. For the player, a recipe the player's ships craft on board with no fee, docked or not, at any tier. A node of the player's opens it at a station only in the Production of a station the player owns whose own tier is lower, never in the player's Craft there | a loaded recipe, opened by at most one node. A recipe that no node opens runs on any ship. One that a node opens runs on board only while the player holds the node, done or granted; until then it runs docked at a station of its tier, or one that holds the node, for its `station_fee_cr`. The base game opens `base/pdc_round` from `base/pdc_ammo`, `base/steel` from `base/steel_smelting`, `base/torpedo` from `base/torpedo_bays`, `base/rail_slug` from `base/railgun`, `base/advanced_research_pack` from `base/t2_metallurgy` and `base/expert_research_pack` from `base/t3_composites`, among others |
| `UnlockSection("<id>")` | a section it rebuilds; for the player, the blueprint to fit it at a `Refit` station | a loaded section |
| `UnlockSectionWith(section: "<id>", with: "<node>")` | a section it rebuilds, and for the player a blueprint, once it also holds `with`, done in either order. Neither node alone opens it. It adds no node and no cost | a loaded section; `with` is a node of the tree, not this node, and not a node this one needs, directly or through others. The threshold is at least the threshold of `with`, and the closure and `tier` checks take both nodes |
| `Bonus(stat: <stat>, percent: <n>)` | a stat moves by `percent` per level held | a stat with a floor: below 0, at least its floor, and only on a node that does not repeat. `StorageCap`: above 0 |
| `Approach(stat: <stat>, percent: <n>)` | each level closes `percent` of the gap between a stat's scale and its floor | a stat with a floor; only on a repeating node; 1 to 99 |
| `SalvageRecovery(percent: <n>)` | for the parts a wreck Strip loses: each level takes `percent` of what the levels before leave lost. Only a whole-hull Strip pays it | 1 to 100 |

Each section is opened by exactly one node, and each recipe by at most one.
A section that `UnlockSectionWith` opens counts as opened by the node that
lists it. The other node, `with`, does not open it. The base game opens
`pdc_twin_pierce_turret_section` from `base/pierce_pdc` with
`base/twin_pdc`.

| stat | what it changes | floor |
|---|---|---|
| `CraftTime` | batch duration in both modes of the player craft queue, from the player's held nodes. In owned-station Production, read the union of the player's and station's nodes | -60 |
| `AmmoTime` | an extra multiplier for batches with an `Ammo` output in Ship and Station Craft, Hull prerequisites and owned-station Production. Multiplies the `CraftTime` scale. Does not change reload or ammo use | -60 |
| `ResearchTime` | the time of one unit of the player's research. Read from the player's held research only, never a station's own | -50 |
| `StorageCap` | the cap of the station's separate Storage compartment, not its cargo. A public station reads only its own nodes. A player-owned station reads the union of both sets, counting a shared node at the player's level | none |
| `RailRecoil` | the recoil impulse of a railgun on the hull the player pilots. Read from the player's held research only | -25 |
| `RailReload` | the time of a railgun reload on the hull the player pilots. Read from the player's held research only | -15 |

A rail stat never changes the slug's impact, and never reaches an NPC ship or
a ship the player owns but does not pilot. When the player takes or leaves the
helm during a reload, the share done stays and the rest runs at the new rate.
The saved reload delay stays as authored.

Every stat but `StorageCap` has a floor. Its scale is 1 plus the sum of its
fixed bonuses. Each `Approach`
level then closes its share of the gap to the floor. The scale never goes
below the floor, also when fixed bonuses add up past it. A floor of -60 is
40% of the authored time. `StorageCap` bonuses add, once per level, with no
limit on the tree.

### Repeating nodes

A done node with `repeats: true` can be queued again. Level `n` takes
`units + 5 * (n - 1)` units, with the same `packs` per unit and the same
`unit_secs`, so its packs and time rise with its units. The player's levels
are saved. A station holds one level of its own. At a station the player
owns, a node the player holds counts at the player's level. A repeating node
cannot be the root, mark a band, or open a recipe or a section.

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
spine is the root, each band marker, and every node a marker needs,
directly or through others. A spine node is `Always`.

An authored station holds the nodes its [`research`](../stations/#the-station-item)
list names, and its tier comes from its `advancement`. No station adds
nodes; only the player's set grows.

## What a mod can do

| a mod wants to | how | what lint checks |
|---|---|---|
| add a node before a band marker | a new node of a lower band, and an override of the marker by id with a longer `needs`. The override restates the whole node | the new node is `Always`, since it is now on the spine, its band is below the marker's, and its threshold is at most the marker's |
| open its own section | a new node with `UnlockSection` of its id | the id is loaded, and exactly one node opens it. A mod section that no node opens is a fault |
| add its own recipe | a `Recipe` with a `tier`; no node | every ship crafts it on board, and every station of that tier or above crafts it |
| lock a recipe behind research | a node with `UnlockRecipe` of the recipe | at most one node opens it, and a station that holds the node crafts every input's recipe |
| add a pack | an `Item` (`Research`, `CraftOnly`), its `Recipe`, a `ResearchPack`, and a node that spends it | the pack tier equals its recipe's tier; no node below that tier spends it |
| change a base node's cost or effects | an override by id that restates the whole node | the whole merged tree again |
| remove a node | no form: the merge only adds or replaces by id. Override the node to move its effects to a node of yours; the old node keeps at least one effect | a node with no effect is a fault |
| author nodes in the mod editor | no: write them in a content file. The editor lists a mod's nodes and keeps them through a save, but does not open or make one. It makes research packs | - |

The example mod does the first two. Its `example/plated_hulls` node opens
its section, and it overrides `base/t2_metallurgy` with
`"example/plated_hulls"` added to `needs`, so every station that holds
the marker holds the plated hulls:

```ron
ResearchNode((
    id: "base/t2_metallurgy",
    name: "T2 metallurgy",
    about: "The first T2 research. Advanced research packs made in Production at every station you own, below T2 too.",
    tier: T2,
    needs: [
        "base/steel_smelting",
        "base/electronics",
        "example/plated_hulls",
    ],
    units: 40,
    unit_secs: 30.0,
    packs: {"ResearchPack": 1},
    effects: [
        ResearchTier(T2),
        UnlockRecipe("base/advanced_research_pack"),
    ],
    repeats: false,
    generation: Always(threshold: 0.25),
)),
```

A node id follows the [item rule](../mod-files/#overlay-behavior): a mod
may define a node id again only when it depends on the mod that defined
it, directly or through others. The base game is a dependency of every
mod, so every mod may override a base node. Two mods that define one id
with no such chain are both refused. So two mods that each put a node
before the `T2` marker both override `base/t2_metallurgy`, and they load
together only when one depends on the other.

## What a mod cannot do

| want | why it is closed |
|---|---|
| a new effect kind | the effects are a closed set, read by game code: the craft gate, the station catalogue, the bonus readers, the Strip payout |
| a new bonus stat | the stats are a closed set. Each has its readers, and each stat but `StorageCap` its floor, in game code |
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
| the root | no root, or more than one node with no need; a root that is not `Always(threshold: 0.0)`, costs units, time or packs, or does not mark `T1` |
| cost | a node other than the root with 0 units, a `unit_secs` that is not finite and above 0, or no pack; a pack that is no research pack; a count of 0; a pack above the node's tier |
| threshold | outside [0, 1]; below a need's threshold; below an opened section's `advancement` or an opened recipe's tier floor |
| bands | a band marked by no node or by two; `T1` marked by a node that is not the root; a `tier` below the highest band its closure marks, or below a need's `tier`; a marker that needs a node of its own band or above; a node of a band that does not need its marker; a spine node that is `Drawn` |
| what it opens | an unknown recipe or section; a `T1` `Station` recipe; a recipe that two nodes open; a section that no node opens, or that two nodes open; an `UnlockSectionWith` whose `with` is unknown, the node itself, or a node it already needs |
| closure | a recipe or a section that takes an item a `Station` recipe makes, when that `Station` recipe is above the highest band the node's closure marks and no node of the closure opens it |
| bonuses | a bonus on a stat with a floor that is not below 0, is below its floor, or sits on a repeating node; a `StorageCap` bonus that is not above 0 |
| other effects | an `Approach` on `StorageCap`, on a node that does not repeat, or outside 1 to 99; a `SalvageRecovery` outside 1 to 100 |
| repeats | a repeating root; a repeating node that marks a band, or opens a recipe or a section |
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
  depth = 1 + the deepest need in the same band
          with no need in the band: 0 for the root and a band
          marker, else 1
row    = merge order inside the column: the base file order, then each
         mod in load order, in its own file order
         an override keeps the row of the node it replaces
links  = one from each need to the node that needs it
```

The columns read left to right: `T1 core`, the `T1` branches, among them
`base/steel_smelting`, `T2 metallurgy`, the `T2` branches, and on. The example mod's
`example/plated_hulls` is `T1`, depth 1, after the last base `T1` branch.
File order is the only row control, and a new mod node goes to the end of
its column.

## Saves

A save names node ids: each station's set, and the player's done set,
grants, queue, units and levels. A save is refused, never changed, when its nodes do not fit the
loaded tree:

| step | what happens |
|---|---|
| catalog | the save header holds a digest of every content entry and the mod that won it. A Load whose loaded mods give another digest is refused before the world is read, and the refusal names the mods it was saved with, see [A refused Load](../../wiki/getting-started/#a-refused-load) |
| node ids | after the digest matches, every station's set must be in the tree, hold the root and hold every node a held node needs. The player's done set holds the root and only known nodes, each with its needs done or granted. The grants are exactly the start role's list, of known nodes not done. The queue holds no unknown or granted node, no node twice, no done node that does not repeat, and no node ahead of a node it needs that is neither held nor ahead of it. Levels are above 0 and only of done repeating nodes. Units are of known nodes that the player does not hold, or done repeating ones, each below what the next level takes; the banked clock is finite and not negative; the settle clock is finite, not negative and not past the saved play clock |
| craft queue | a queued `Ship` step names a recipe the player's saved research runs on board. A queued `Station` step keeps its paid station mode and waits for a station that crafts it |

So a world saved with a mod that adds a node does not load without that
mod. Turn the mod on again to load it. A save checks the same rules before
it writes.

## Base tree

The base tree has 44 nodes: the root `base/t1_core`, the spine
`base/t2_metallurgy` and `base/t3_composites`, and 41 branch nodes. Five
branch nodes repeat. The
[wiki](../../wiki/research/#the-base-tree) tables each node's needs, cost,
effects and threshold. The tree is generated into
`assets/base/research/base.content.ron` from the base content builder;
never hand-edit that file.
