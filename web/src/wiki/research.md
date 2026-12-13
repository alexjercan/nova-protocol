# Research

Research nodes come from one research tree. Each station holds its own nodes: the world gives them. A station's tier comes from its advancement, never from research. You hold your own nodes too: one set and one queue for all the stations you own. Your nodes apply at every station you own. Your queue spends research packs from the cargo of the ship or station you control, one unit at a time, in the order you give it. It needs no station you own and no dock. Research changes what a station can do, never how it looks. You run it from the [Research pane](../interface/#research).

A start role can grant nodes: you hold each from the New Game on, as if you had researched it, but you do not hold the nodes it needs. Those stay to research. Industrial starts with **Mining Beam**, Bounty Hunter with **Point Defence** and Scavenger with **Salvage Recovery I**; the other roles start with none.

## What research decides at a station

<!-- Sets: crates/nova_gameplay/src/research.rs (`StationResearch`,
     `PlayerResearch::at_station`, `GameResearchTree::sections`, `recipes`,
     `bonus`, `scale`); tier: `CraftTierType::at_advancement`. Catalogue: crates/nova_world_base/src/station_ledger.rs
     `derive_researched_builds`; craft gate:
     crates/nova_gameplay/src/crafting.rs `CraftStationAt`. -->

| What | At a station you do not own | At a station you own |
| --- | --- | --- |
| Sections it rebuilds | The sections its nodes open. | The sections its nodes and your nodes open. |
| Sections you fit at its Refit | The sections your nodes open, up to its tier, whatever your research tier. | The sections your nodes open, up to your research tier, whatever its tier. |
| Recipes it crafts for you | Every recipe at or below its tier, and each one its nodes open, in the [Craft list](../interface/#crafting), for its station fee. A recipe your nodes open runs on your ship instead, with no fee. | The same in the Craft list, with no fee: your nodes add no recipe there. Its own [Production](../interface/#production) slots also make each recipe your nodes open, above its tier too. |
| Its tier | From its advancement: T1 below 0.25, T2 from 0.25, T3 from 0.5. | The same: no research changes its tier. |
| Bonuses | Its nodes' bonuses, see [Bonuses](#bonuses). | Its nodes' and your nodes' bonuses. A node that both hold counts once, at your level. |

Every station holds the root, **T1 core**. So every station rebuilds a hull, a drive, a flight computer, a docking port and a cargo intake, and refines ore. Every generated station also holds the six T1 nodes below that it reaches at advancement 0, so it rebuilds a PDC turret and a mining beam too.

Your research also decides what your ship crafts on board. A recipe that a node opens, such as PDC rounds from **Point Defence** or steel from **Steel**, runs on your ship with no fee, docked or not, while you hold that node, whatever its tier. Until then a docked station that crafts it crafts it for its fee, see [Crafting](../crafting/#tiers).

<details class="explain">
<summary>Show explanation</summary>

<!-- crates/nova_gameplay/src/research.rs `GameResearchTree::generated`,
     KNOWN_CHANCE 0.5. -->

A generated station starts with the set its civilization holds at its advancement, and advancement grows with the distance from the world origin. A node marked **always** below joins every station at or above its threshold. A node marked **half** joins about half the civilizations at or above its threshold: the draw is fixed per civilization and node. A node joins only when the station holds every node it needs. A station never researches: its set stays as the world made it. A station you buy keeps its set, and your nodes apply at it from then on. A station holds one level of a [repeating node](#repeating-nodes) of its own.

</details>

## Research packs

<!-- Items: assets/base/items/base.content.ron; recipes:
     assets/base/recipes/base.content.ron; pack tiers:
     assets/base/research/base.content.ron. -->

A node costs research packs. A pack is craft-only: no market buys, sells or stocks it, no job asks for it, and it shows no price. Craft it and keep it in the cargo of the ship or station you control. Take packs on board in the [Inventory pane](../interface/#take-and-give), or let a station you own craft the advanced and expert packs in its Production slots.

| Pack | Tier | One batch takes | Where | Time |
| --- | --- | --- | --- | --- |
| Research pack | T1 | 1 iron plate, 1 ceramic, 1 silicon | Ship | 12 s |
| Advanced research pack | T2 | 1 steel, 1 circuit, 1 panel | Station, T2 | 20 s |
| Expert research pack | T3 | 1 composite, 1 circuit, 1 capacitor | Station, T3 | 30 s |

A node never costs a pack above its own tier. A T1 node costs research packs only.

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

<!-- assets/base/research/base.content.ron, from
     crates/nova_authoring/src/base_content/research.rs. Packs are per unit:
     P1 Research pack, P2 Advanced, P3 Expert. -->

The tree has a spine: **T1 core**, then **T2 metallurgy**, then **T3 composites**. Each is the first node of its research tier: every other node of the tier needs it, and it needs only nodes of lower tiers. Branch nodes hang between them. A research tier is not a station tier: a station's tier comes from its advancement, and gives every recipe of that tier and below, see [Crafting](../crafting/#tiers). **Steel**, **T2 metallurgy**, **Armor plate**, **Torpedo bays**, **Carbon fibre**, **Composite**, **T3 composites** and **Railgun** also give their recipe to the Production slots of every station you own, also at a station of a lower tier. They do not add it to the Craft list there. Steel is T1 research, so a T1 station you own makes steel in Production before T2 metallurgy. T2 metallurgy needs Steel and Electronics and gives the advanced research pack; Armor plate needs T2 metallurgy and takes steel. T3 composites gives the expert research pack. No research changes a station's tier. Packs are per unit: P1 is a research pack, P2 an advanced one and P3 an expert one. For a [repeating node](#repeating-nodes), the units are those of level 1.

| Node | Tier | Needs | Units, packs per unit | Gives | Generated stations |
| --- | --- | --- | --- | --- | --- |
| T1 core | T1 | | | Marks T1; Light Hull, Basic Thruster, Basic Controller, Docking Port, Cargo Intake | always |
| Point Defence | T1 | T1 core | 8 x 20 s, 1 P1 | PDC round on board; PDC Turret (Kinetic) | always |
| Structural parts | T1 | T1 core | 8 x 20 s, 1 P1 | Frame and panel on board | always |
| Gear parts | T1 | T1 core | 10 x 20 s, 1 P1 | Mechanism and nozzle on board | always |
| Electronics | T1 | Structural parts, Gear parts | 12 x 20 s, 1 P1 | Circuit and capacitor on board | always |
| Mining Beam | T1 | Electronics | 10 x 25 s, 1 P1 | Mining Beam | always |
| Hull Repair | T1 | Structural parts | 10 x 20 s, 1 P1 | Hull plate and repair kit on board | always |
| Twin PDC | T1 | Point Defence | 10 x 20 s, 1 P1 | Twin PDC Turret (Kinetic) | always, from 0.04 |
| Craft Speed I | T1 | T1 core | 20 x 20 s, 1 P1 | 10% faster crafting | always, from 0.10 |
| Research Speed I | T1 | T1 core | 20 x 20 s, 1 P1 | Research time -10% | always, from 0.10 |
| Ammo Craft Speed I | T1 | Point Defence | 15 x 20 s, 1 P1 | 20% faster ammo crafting | half, from 0.12 |
| Truss frames | T1 | Structural parts | 20 x 20 s, 1 P1 | Truss | half, from 0.20 |
| Steel | T1 | T1 core | 15 x 25 s, 1 P1 | Steel recipe | always, from 0.25 |
| T2 metallurgy | T2 | Steel, Electronics | 40 x 30 s, 1 P1 | Marks T2; Advanced research pack recipe | always, from 0.25 |
| Armor plate | T2 | T2 metallurgy | 15 x 25 s, 1 P1 | Armor plate recipe | always, from 0.25 |
| Pierce PDC | T2 | T2 metallurgy, Point Defence | 10 x 30 s, 2 P1 + 1 P2 | PDC Turret (Pierce); Twin PDC Turret (Pierce) once Twin PDC is also done, in either order | half, from 0.25 |
| Vector thrust | T2 | T2 metallurgy | 10 x 30 s, 2 P1 + 1 P2 | Vector Thruster | half, from 0.25 |
| Torpedo bays | T2 | T2 metallurgy | 20 x 35 s, 1 P1 + 1 P2 | Torpedo recipe; Torpedo Bay (Serpent), Torpedo Bay (Lance) | always, from 0.25 |
| Carbon fibre | T2 | T2 metallurgy | 15 x 30 s, 1 P1 + 1 P2 | Carbon fibre recipe | always, from 0.50 |
| Composite | T2 | Carbon fibre | 20 x 30 s, 1 P1 + 1 P2 | Composite recipe | always, from 0.50 |
| Armored hulls | T2 | Armor plate | 20 x 30 s, 1 P1 + 1 P2 | Reinforced Hull, Armoured Controller | always, from 0.30 |
| Freight hulls | T2 | T2 metallurgy | 20 x 30 s, 1 P1 + 1 P2 | Cargo Hull, Tank Hull, Wide-Gate Docking Port | always, from 0.30 |
| Deep mining | T2 | T2 metallurgy, Mining Beam | 15 x 30 s, 1 P1 + 1 P2 | Wide Intake, Long Mining Beam | half, from 0.30 |
| Craft Speed II | T2 | T2 metallurgy, Craft Speed I | 30 x 30 s, 1 P1 + 1 P2 | 10% faster crafting | always, from 0.35 |
| Research Speed II | T2 | T2 metallurgy, Research Speed I | 25 x 30 s, 1 P2 | Research time -10% | always, from 0.35 |
| Salvage Recovery I | T2 | T2 metallurgy | 25 x 30 s, 1 P2 | Salvage Recovery 10% | half, from 0.35 |
| Storage I | T2 | T2 metallurgy | 25 x 30 s, 1 P2 | Storage cap +25% | half, from 0.40 |
| T3 composites | T3 | Composite | 40 x 45 s, 1 P1 + 1 P2 | Marks T3; Expert research pack recipe | always, from 0.50 |
| Railgun | T3 | T3 composites, Pierce PDC | 20 x 45 s, 1 P2 + 1 P3 | Rail slug recipe; Railgun Lance | half, from 0.50 |
| Capital thrust | T3 | T3 composites, Vector thrust | 20 x 45 s, 1 P2 + 1 P3 | Capital Thruster | half, from 0.50 |
| Capital hulls | T3 | Capital thrust | 25 x 48 s, 1 P2 + 1 P3 | Capital Bulkhead | half, from 0.60 |
| Solar panels | T3 | T3 composites | 15 x 45 s, 1 P2 + 1 P3 | Solar Panel | half, from 0.50 |
| Ammo Craft Speed II | T3 | T3 composites, Ammo Craft Speed I | 25 x 45 s, 1 P3 | 20% faster ammo crafting | half, from 0.55 |
| Craft Speed III+ | T3 | T3 composites, Craft Speed II | 30 x 60 s, 1 P1 + 1 P2 + 1 P3 | Recipe time: 10% of the gap per level | half, from 0.60 |
| Salvage Recovery II | T3 | T3 composites, Salvage Recovery I | 30 x 45 s, 1 P3 | Salvage Recovery 10% | half, from 0.60 |
| Research Speed III+ | T3 | T3 composites, Research Speed II | 30 x 60 s, 1 P3 | Research time: 5% of the gap per level | half, from 0.60 |
| Salvage Recovery III+ | T3 | Salvage Recovery II | 30 x 60 s, 1 P3 | Salvage Recovery 5% per level | half, from 0.60 |
| Ammo Craft Speed III+ | T3 | Ammo Craft Speed II | 30 x 60 s, 1 P3 | Ammo crafting time: 5% of the gap per level | half, from 0.60 |
| Storage II | T3 | T3 composites, Storage I | 25 x 45 s, 1 P3 | Storage cap +25% | half, from 0.55 |
| Storage III+ | T3 | Storage II | 30 x 60 s, 1 P3 | Storage cap +5% per level | half, from 0.60 |
| Torpedo Bays II | T3 | Torpedo bays, T3 composites | 25 x 48 s, 1 P3 | Torpedo Bay (Dart) | half, from 0.50 |
| Rail focus | T3 | Railgun | 15 x 40 s, 1 P3 | Rail recoil -25% | half, from 0.50 |
| Rail battery | T3 | Railgun | 20 x 45 s, 1 P3 | Rail reload -15% | half, from 0.50 |
| Heavy railgun | T3 | Railgun | 30 x 60 s, 1 P2 + 1 P3 | Heavy Lance | half, from 0.60 |

A mod can add nodes and packs, and change the base ones; see [Research for mods](../../create/research/).

## Fly your station

<!-- crates/nova_scenario/src/objects/switch.rs; rename:
     crates/nova_world_base/src/hull_names.rs. -->

A station is a hull that cannot carry thrusters. Docked at a station you own, **Switch** on its Stations detail hands your control to it. You turn it and move it with RCS, fire its guns, refit it from its own Catalogue, and craft on it. Its parts and credits come from its own cargo and balance. **Switch** on one of your ships docked at it takes you back. See [Controlling a station](../interface/#controlling-a-station).

A ship or station you own takes a new name with **Rename**: 1 to 24 characters, and no other hull of yours may carry it. See [Naming a ship or station](../interface/#naming-a-ship-or-station).
