# Research for mods

Research unlocks item and assembly recipes by ID. A recipe with no unlocker
is available at the start. If several nodes unlock it, completing any one
opens it. To require two nodes, add one unlocker that lists both in `needs`.
A section with no assembly recipe cannot be built in Hull.

## The ResearchNode item

```ron
ResearchNode((
    id: "example/plated_hulls",
    name: "Plated hulls",
    about: "Unlocks the plated hull assembly recipe.",
    needs: [],
    units: 15,
    unit_secs: 20.0,
    packs: {"base/ResearchPack": 1},
    effects: [UnlockRecipe("example/assemble_example_plated_hull_section")],
    repeats: false,
))
```

A paid node may have no prerequisites. Players must complete it to unlock
its recipes. A free node has no prerequisites, units, time, or packs and
cannot repeat.

### Effects

- `UnlockRecipe(id)` opens the item or assembly recipe with that ID.
- `Bonus(stat: ..., percent: ...)` changes a stat. Time bonuses are negative;
  storage bonuses are positive.
- `Approach(stat: ..., percent: ...)` closes a percentage of the gap to a
  time stat's floor on each repeating level.
- `SalvageRecovery(percent: ...)` recovers a percentage of the parts wreck
  stripping would lose.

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
