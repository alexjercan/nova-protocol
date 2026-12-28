# Research for mods

Research unlocks item and assembly recipes by ID. Recipes with no unlocker are available at the start. If several nodes unlock a recipe, completing any one unlocks it. To require two nodes, create one unlocker that lists both in `needs`. A section without an assembly recipe cannot be built in Hull.

## The research declaration

```nova
research example/plated_hulls {
  name = "Plated hulls"
  description = "Unlocks the plated hull assembly recipe."
  needs = [base/t1_core]
  cost {
    15 x base/ResearchPack duration 20s
  }
  effects = [
    unlock_recipe(example/assemble_example_plated_hull_section),
  ]
}
```

A paid node can have no prerequisites, and players must complete it to unlock its recipes. A free node has an empty `cost {}` and cannot repeat.

Write each `cost` line as `<units> x <pack item> duration <time of one unit>`.

### Effects

- `unlock_recipe(id)` unlocks the item or assembly recipe with that ID.
- `mod_stat(stat, percent)` modifies a stat. Use a negative percentage for a time reduction and a positive percentage for more storage.
- `approach_stat(stat, percent)` closes a percentage of the remaining gap to a time stat's floor on each repeat level.
- `salvage_recovery(percent)` recovers a percentage of the parts otherwise lost when stripping a wreck.

| stat | what it changes | floor |
|---|---|---|
| `craft_time` | Batch time in both modes of the player Craft queue using the player's nodes. Owned-station Production uses the union of the player's and the station's nodes. | -60% |
| `ammo_time` | Extra time multiplier on top of `craft_time` for batches with an ammo output in Ship Craft, Station Craft, Hull prerequisites, and owned-station Production. Does not change reload or ammo use. | -60% |
| `research_time` | Time per unit of the player's research, using only the player's nodes. | -50% |
| `storage_cap` | Capacity of a station's separate Storage compartment (not its cargo). Public stations use only their own nodes; player-owned stations use both sets, using the player's level for shared nodes. | none |
| `rail_recoil` | Recoil impulse of railguns on the hull the player pilots. | -25% |
| `rail_reload` | Reload time of railguns on the hull the player pilots. | -15% |

### Repeating nodes

Set `repeats = true` to let players research the node again after completion. `repeat_scale` is the cost multiplier expression using completed levels as `level` (starting at 0; for example, `1 + 0.5 * level` gives multipliers of 1, 1.5, and 2). Pack counts are multiplied by the scale and rounded up, with a minimum of 1.

<a id="generation"></a>
### Research and world generation

A node's advancement is its longest prerequisite path divided by the longest path in the full graph (root nodes have advancement 0). Generated stations hold every node at or below their civilization advancement. The earliest unlocker's advancement sets an assembly recipe's generation threshold.

<a id="tree-layout"></a>
## Research tree layout

Raw items have crafting complexity 0. A crafted item has 1 plus the maximum complexity of its ingredients (using the lowest result across producer recipes). A research node's complexity band is the maximum complexity of the packs it spends. Within each band, nodes sort by prerequisite depth and then ID.
