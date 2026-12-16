# Research for mods

Research unlocks item and assembly recipes by ID. A recipe with no unlocker
is available at the start. If several nodes unlock it, completing any one
opens it. To require two nodes, add one unlocker that lists both in `needs`.
A section with no assembly recipe cannot be built in Hull.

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

A paid node may have no prerequisites. Players must complete it to unlock
its recipes. A free node has an empty `cost {}` and cannot repeat.

Each `cost` line is `<units> x <pack item> duration <time of one unit>`.

### Effects

- `unlock_recipe(id)` opens the item or assembly recipe with that ID.
- `mod_stat(stat, percent)` changes a stat. Time bonuses are negative;
  storage bonuses are positive.
- `approach_stat(stat, percent)` closes a percentage of the gap to a time
  stat's floor on each repeating level.
- `salvage_recovery(percent)` recovers a percentage of the parts wreck
  stripping would lose.

| stat | what it changes | floor |
|---|---|---|
| `craft_time` | batch time in both modes of the player craft queue, from the player's held nodes. Owned-station Production reads the union of the player's and the station's nodes | -60% |
| `ammo_time` | an extra multiplier on batches with an ammo output in Ship and Station Craft, Hull prerequisites and owned-station Production, on top of `craft_time`. It does not change reload or ammo use | -60% |
| `research_time` | the time of one unit of the player's research, from the player's held nodes only | -50% |
| `storage_cap` | the cap of a station's separate Storage compartment, not its cargo. A public station reads only its own nodes. A player-owned station reads the union of both sets, a shared node at the player's level | none |
| `rail_recoil` | the recoil impulse of a railgun on the hull the player pilots | -25% |
| `rail_reload` | the time of a railgun reload on the hull the player pilots | -15% |

### Repeating nodes

`repeats = true` lets the player research the node again once done.
`repeat_scale` is the cost multiplier of each level, an expression of
`level`, such as `1 + 0.5 * level`.

### Generation

A node's advancement is its longest prerequisite path divided by the
longest such path in the full graph. Roots start at zero. Generated stations
hold every node at or below their civilization advancement. The earliest
unlocker's advancement sets the assembly recipe's generation threshold.

## Tree layout

Raw items have crafting complexity zero. A crafted item has one plus the
maximum complexity of its ingredients, using the lowest result across
producer recipes. A research node's band is the maximum complexity of the
items it spends. Within a band, nodes sort by prerequisite depth and then ID.
