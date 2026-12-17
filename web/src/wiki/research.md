# Research

Research nodes come from one research tree. Each station holds its own nodes: the world gives them. You hold your own nodes too: one set and one queue for all the stations you own. Your nodes apply at every station you own. Your queue spends research packs from the cargo of the ship or station you control, one unit at a time, in the order you give it. It needs no station you own and no dock. Research changes what a station can do, never how it looks. You run it from the [Research pane](../interface/#research).

A start role can grant nodes: you hold each from the New Game on, as if you had researched it, but you do not hold the nodes it needs. Those stay to research. Industrial starts with **Mining Beam**, Bounty Hunter with **Point Defence** and Scavenger with **Salvage Recovery I**; the other roles start with none.

## What research decides at a station

Any one completed unlocker opens the item or assembly recipe it names.
Recipes with no unlockers are available at the start. For Production and
Rebuild at a station you own, your research adds to the station's own.
In Hull, your research unlocks assembly recipes for Refit.

## Research packs

<!-- Items: assets/base/items/base.nova; recipes:
     assets/base/recipes/base.nova; pack tiers:
     assets/base/research/base.nova. -->

A node costs research packs. No market stocks a pack and no job asks for one, so craft it and keep it in the cargo of the ship or station you control. A pack has a price from its recipe, and a market buys one you hold. Take packs on board in the [Inventory pane](../interface/#take-and-give), or let a station you own craft the advanced and expert packs in its Production slots.

| Pack | One batch takes | Where | Time |
| --- | --- | --- | --- | --- |
| Research pack | 1 iron plate, 1 ceramic, 1 silicon | Ship | 12 s |
| Advanced research pack | 1 steel, 1 circuit, 1 panel | Requires Advanced metallurgy | 20 s |
| Expert research pack | 1 composite, 1 circuit, 1 capacitor | Requires Expert composites | 30 s |

The research node lists which packs it consumes.

## The research queue

<!-- crates/nova_world_base/src/player_research.rs:
     `settle_player_research`, `ResearchCommand`;
     crates/nova_gameplay/src/research.rs `PlayerResearch::settle`,
     `research_unit_fits`, `research_queue_adds`, `research_queue_cancel`,
     `research_queue_move`. -->

You have one research queue. It has no limit, and it takes no production slot. It runs wherever you are, docked or in flight, with or without a station you own.

- The head of the queue runs one unit at a time on the play clock. The clock stops while the game is paused or the interface is open, so research does too.
- When a unit ends, it takes its packs from the cargo of the ship or station you control at that moment. Nothing is paid before a unit ends, and nothing comes back.
- While that cargo has fewer packs than one unit takes, the head waits. The time it ran toward its unit stays, and the wait adds none.
- A [Switch](../interface/#ships) keeps the queue, its order and its units. The next unit takes its packs from the hull you switched to.
- When the last unit ends, the node joins your research at once, at every station you own. A [repeating node](#repeating-nodes) that you already have gains a level. Each node or level done posts one [HUD notice](../hud/#flight-readouts), such as `RESEARCHED STEEL`; a unit, a Cancel or a Load posts none.
- **Research** adds a node to the end of the queue. A `Locked` node adds each node it needs first.
- **Cancel** takes a node out, with each queued node that needs it. Its units stay.
- **First**, **Up** and **Down** change the order. A node never moves ahead of a node it needs.

The [Research pane](../interface/#research) shows the tree, the node states, the queue and the buttons.

## Repeating nodes

<!-- crates/nova_gameplay/src/research.rs: `REPEAT_STEP_UNITS` 5,
     `ResearchNodeDesign::units_at`, `PlayerResearch::levels`, `level`,
     `researchable`, `settle`. -->

A node with **III+** in its name repeats: you can research it again after it is done, one level at a time.

- A done repeating node reads `Ready`. **Research** queues its next level.
- Each level takes 5 units more than the level before. The packs per unit and the unit time stay the same, so each level costs more packs and more time. For a node of 30 units, level 1 takes 30, level 2 takes 35 and level 3 takes 40.
- The levels you have stay in effect while the next one runs.
- The detail of the node shows its **Level** once you have one.
- A node that needs a repeating node needs only its first level.
- A saved Open World keeps your levels.

## Bonuses

<!-- Readers: crates/nova_gameplay/src/crafting.rs `CraftSpeed` (CraftTime,
     AmmoTime); crates/nova_gameplay/src/research.rs `PlayerResearch::unit_secs`
     (ResearchTime);
     crates/nova_scenario/src/objects/station.rs `queue_station_storage` and
     crates/nova_world_base/src/station_ledger.rs `StationBooks::settle` (StorageCap);
     crates/nova_ship/src/sections/railgun_section/firing.rs (RailRecoil) and
     crates/nova_ship/src/sections/ammo.rs `tick_section_reload`
     (RailReload). Floors: research.rs
     `ResearchStatType::floor_percent`; math: `GameResearchTree::scale`. -->

| Bonus | What it changes | Nodes | Limit |
| --- | --- | --- | --- |
| Crafting time | Batch time in Ship and Station Craft, Hull prerequisites and owned-station Production. | Craft Speed I, II: -10% each. III+: 10% of the gap per level | 40% of the base time |
| Ammo crafting time | An extra multiplier for Ammo outputs in the same crafting paths. It does not change reload or ammo use. | Ammo Craft Speed I, II: -20% each. III+: 5% of the gap per level | 40% of the base time |
| Research time | The time of one unit of your research. Only your nodes count, not the station's own. | Research Speed I, II: -10% each. III+: 5% of the gap per level | 50% of the base time |
| Storage cap | The separate **Storage** compartment at a station, not its cargo. Your nodes apply at every station you own. | Storage I, II: +25% each. III+: +5% per level | none |
| Rail recoil | The recoil shove of a railgun on the hull you pilot. It never changes the slug. | Rail focus: -25% | 75% of the base shove |
| Rail reload | The time of a railgun reload on the hull you pilot. It never changes the charge, the damage or the magazine. | Rail battery: -15% | 85% of the base time |

Craft uses your research. Owned-station Production also uses the station's research; a node both hold counts once. An ammo batch uses both time scales. For example, Craft Speed I and Ammo Craft Speed I multiply to 0.90 x 0.80 = 0.72. The floor applies to each scale before they multiply.

Fixed bonuses for the same stat add. A **gap** level then closes its share of what is left between that scale and its floor. With Craft Speed I and II the scale is 80%; level 1 of Craft Speed III+ closes a tenth of the 40 points to the floor, so the scale is 76%.

Rail recoil and rail reload come from your nodes only, and apply only to the hull you pilot at that moment. Another ship of yours that you do not pilot, and every NPC ship, gets none. When you leave the helm during a reload, the share done stays and the rest runs at the base rate. When you take the helm, the bonus applies to the rest.

**Storage cap** in the Research panel shows only your research bonus, not a station's total bonus. A public station uses only its own nodes for Storage. An owned station uses both sets, counting a shared node once at your level. The bonus adds to the base Storage capacity and never changes cargo capacity, even when you switch control to the station or another ship.

The Research panel shows each time and rail bonus as the percent in effect, such as `-24 %`. The Stations panel shows the two duration bonuses that Production uses.

### Salvage Recovery

<!-- crates/nova_gameplay/src/research.rs
     `ResearchEffectType::SalvageRecovery`,
     `GameResearchTree::salvage_recovery`; paid by
     crates/nova_gameplay/src/inventory.rs `StripRecovery`. -->

**Salvage Recovery I**, **II** and **III+** are for the parts a wreck Strip loses: 10%, 10% and 5% per level of what the levels before leave lost. With I and II, a Strip recovers 19% of what it would lose. Only a [whole-wreck Strip](../interface/#stripping-a-wreck) pays it: **Remove** at a station and the canisters a ship drops give the same parts with or without these nodes. A Strip counts the loss of every section it takes per part type and rounds down once, so a wreck whose sections each lose less than a whole part still pays.

## The base tree

Research groups nodes by the crafting complexity of their cost items.
Within each band, nodes with shorter prerequisite paths appear first.
## Fly your station

<!-- crates/nova_scenario/src/objects/switch.rs; rename:
     crates/nova_world_base/src/hull_names.rs. -->

A station is a hull that cannot carry thrusters. Docked at a station you own, **Switch** on its Stations detail hands your control to it. You turn it and move it with RCS, fire its guns, refit it from its own Catalogue, and craft on it. Its parts and credits come from its own cargo and balance. **Switch** on one of your ships docked at it takes you back. See [Controlling a station](../interface/#controlling-a-station).

A ship or station you own takes a new name with **Rename**: 1 to 24 characters, and no other hull of yours may carry it. See [Naming a ship or station](../interface/#naming-a-ship-or-station).
