# Research

Each station has its own research: a set of nodes from one research tree. The nodes a station holds decide what it builds and crafts. Research changes what a station can do, never how it looks. A station you own adds nodes to its set: it spends research packs from its own hold, one unit at a time, in the order you give it. You run it from the [Research pane](../interface/#research).

## What a station's research decides

<!-- Set: crates/nova_gameplay/src/research.rs (`StationResearch`,
     `GameResearchTree::sections`, `recipes`, `tier`, `bonus`). Catalogue
     from the set: crates/nova_scenario/src/objects/station.rs; craft gate:
     crates/nova_gameplay/src/crafting.rs `CraftStationAt`. -->

| What | From the station's research |
| --- | --- |
| Sections it builds | The sections its nodes open. It rebuilds, swaps in and adds only these. |
| Station recipes it crafts | The station recipes its nodes open, for you in the [Craft view](../interface/#crafting) and in its own [Production](../interface/#production) slots. A ship recipe runs on any ship and no node opens it. |
| Its tier | The highest tier its nodes open: T1, T2 or T3. The Craft view chip reads it, as `STATION T2`. |
| Bonuses | The sum of its nodes' bonuses, see [Bonuses](#bonuses). |

Every station holds the root, **T1 core**. So every station builds a hull, a drive, a flight computer, a PDC turret, a docking port, a cargo intake and a mining beam, and refines ore.

<details class="explain">
<summary>Show explanation</summary>

<!-- crates/nova_gameplay/src/research.rs `GameResearchTree::generated`,
     KNOWN_CHANCE 0.5. -->

A generated station starts with the set its civilization holds at its advancement, and advancement grows with the distance from the world origin. A node marked **always** below joins every station at or above its threshold. A node marked **half** joins about half the civilizations at or above its threshold: the draw is fixed per civilization and node. A node joins only when the station holds every node it needs. A station that you do not own never researches: its set stays as the world made it. A station you buy keeps its set.

</details>

## Research packs

<!-- Items: assets/base/items/base.content.ron; recipes:
     assets/base/recipes/base.content.ron; pack tiers:
     assets/base/research/base.content.ron. -->

A node costs research packs. A pack is craft-only: no market buys, sells or stocks it, no job asks for it, and it shows no price. Craft it, then put it in the hold of the station that researches. Give it from your ship in the [Inventory pane](../interface/#take-and-give), or let the station's Production slots craft the advanced and expert packs.

| Pack | Tier | One batch takes | Where | Time |
| --- | --- | --- | --- | --- |
| Research pack | T1 | 1 iron plate, 1 ceramic, 1 silicon | Ship | 12 s |
| Advanced research pack | T2 | 1 steel, 1 circuit, 1 panel | Station, T2 | 20 s |
| Expert research pack | T3 | 1 composite, 1 circuit, 1 capacitor | Station, T3 | 30 s |

A node never costs a pack above its own tier. A T1 node costs research packs only.

## The research queue

<!-- crates/nova_world_base/src/station_ledger.rs: `settle_ledger`
     (`research` after `produce`), StationLedgerCommand::Research, Cancel,
     Move; crates/nova_gameplay/src/research.rs `research_queue_adds`,
     `research_queue_cancel`, `research_queue_move`. -->

Each station you own has one research queue. It has no limit, and it takes no production slot.

- The head of the queue runs one unit at a time on the station's own clock, live or while you are far away. When a unit ends, it takes its packs from the station's hold.
- While the hold has fewer packs than one unit takes, the head waits and its clock does not count.
- When the last unit ends, the node joins the station's research at once.
- **Research** adds a node to the end of the queue. A `Locked` node adds each node it needs first.
- **Cancel** takes a node out, with each queued node that needs it. Its units stay.
- **First**, **Up** and **Down** change the order. A node never moves ahead of a node it needs.

The [Research pane](../interface/#research) shows the tree, the node states, the queue and the buttons.

## Bonuses

<!-- Readers: crates/nova_world_base/src/station_ledger.rs `batch_seconds`
     (CraftTime, AmmoTime); crates/nova_interface/src/hull/rebuild.rs
     (RefitCost); crates/nova_scenario/src/objects/station.rs
     `queue_station_storage` (StorageCap). Caps: research.rs
     `ResearchStatType::cap_percent`. -->

| Bonus | What it changes | Nodes |
| --- | --- | --- |
| Recipe time | The time of a station recipe batch in this station's Production slots. | Line speed I, II, III: -10% each |
| Ammo recipe time | The time of a PDC round, torpedo or rail slug batch in this station's Production slots. | Ammo time I, II: -20% each |
| Refit credits | The credits a section costs at this station. | Refit cost I, II: -15% each |
| Storage cap | The size of your storage at this station. | Storage I: +25% |

No bonus changes research time. Recipe time and ammo recipe time do not change a craft you queue on your ship.

## The base tree

<!-- assets/base/research/base.content.ron, from
     crates/nova_authoring/src/base_content/research.rs. Packs are per unit:
     P1 Research pack, P2 Advanced, P3 Expert. -->

The tree has a spine: **T1 core**, then **T2 metallurgy**, then **T3 composites**. Branch nodes hang between them. Packs are per unit: P1 is a research pack, P2 an advanced one and P3 an expert one.

| Node | Tier | Needs | Units, packs per unit | Gives | Generated stations |
| --- | --- | --- | --- | --- | --- |
| T1 core | T1 | | | T1; iron plate, graphite, water, ceramic, silicon; Light Hull, Basic Thruster, Basic Controller, PDC Turret (Kinetic), Docking Port, Cargo Intake, Mining Beam | always |
| Twin PDC | T1 | T1 core | 10 x 20 s, 1 P1 | Twin PDC Turret (Kinetic) | always, from 0.04 |
| Torpedo bays | T1 | T1 core | 15 x 20 s, 1 P1 | Torpedo Bay (Serpent), Torpedo Bay (Lance) | always, from 0.08 |
| Line speed I | T1 | T1 core | 20 x 20 s, 1 P1 | Recipe time -10% | always, from 0.10 |
| Ammo time I | T1 | T1 core | 15 x 20 s, 1 P1 | Ammo recipe time -20% | half, from 0.12 |
| Truss frames | T1 | T1 core | 20 x 20 s, 1 P1 | Truss | half, from 0.20 |
| T2 metallurgy | T2 | Twin PDC, Torpedo bays, Line speed I | 40 x 30 s, 1 P1 | T2; steel, armor plate, advanced research pack | always, from 0.25 |
| Pierce PDC | T2 | T2 metallurgy | 10 x 30 s, 2 P1 + 1 P2 | PDC Turret (Pierce), Twin PDC Turret (Pierce) | half, from 0.25 |
| Vector thrust | T2 | T2 metallurgy | 10 x 30 s, 2 P1 + 1 P2 | Vector Thruster | half, from 0.25 |
| Torpedoes | T2 | T2 metallurgy, Torpedo bays | 15 x 30 s, 1 P1 + 1 P2 | torpedo; Torpedo Bay (Dart) | half, from 0.27 |
| Armored hulls | T2 | T2 metallurgy | 20 x 30 s, 1 P1 + 1 P2 | Reinforced Hull, Armoured Controller | always, from 0.30 |
| Freight hulls | T2 | T2 metallurgy | 20 x 30 s, 1 P1 + 1 P2 | Cargo Hull, Tank Hull, Wide-Gate Docking Port | always, from 0.30 |
| Deep mining | T2 | T2 metallurgy | 15 x 30 s, 1 P1 + 1 P2 | Wide Intake, Long Mining Beam | half, from 0.30 |
| Line speed II | T2 | T2 metallurgy, Line speed I | 30 x 30 s, 1 P1 + 1 P2 | Recipe time -10% | always, from 0.35 |
| Refit cost I | T2 | T2 metallurgy | 25 x 30 s, 1 P2 | Refit credits -15% | half, from 0.35 |
| Storage I | T2 | T2 metallurgy | 25 x 30 s, 1 P2 | Storage cap +25% | half, from 0.40 |
| T3 composites | T3 | Armored hulls, Freight hulls, Line speed II | 40 x 45 s, 1 P1 + 1 P2 | T3; carbon fibre, composite, expert research pack | always, from 0.50 |
| Railgun | T3 | T3 composites, Pierce PDC | 20 x 45 s, 1 P2 + 1 P3 | rail slug; Railgun Lance | half, from 0.50 |
| Capital thrust | T3 | T3 composites, Vector thrust | 20 x 45 s, 1 P2 + 1 P3 | Capital Thruster | half, from 0.50 |
| Solar panels | T3 | T3 composites | 15 x 45 s, 1 P2 + 1 P3 | Solar Panel | half, from 0.50 |
| Ammo time II | T3 | T3 composites, Ammo time I, Torpedoes | 25 x 45 s, 1 P3 | Ammo recipe time -20% | half, from 0.55 |
| Line speed III | T3 | T3 composites, Line speed II | 30 x 60 s, 1 P1 + 1 P2 + 1 P3 | Recipe time -10% | half, from 0.60 |
| Refit cost II | T3 | T3 composites, Refit cost I | 30 x 45 s, 1 P3 | Refit credits -15% | half, from 0.60 |
| Heavy railgun | T3 | Railgun | 30 x 60 s, 1 P2 + 1 P3 | Heavy Lance | half, from 0.60 |

A mod can add nodes and packs, and change the base ones; see [Research for mods](../../create/research/).

## Fly your station

<!-- crates/nova_scenario/src/objects/switch.rs; rename:
     crates/nova_world_base/src/hull_names.rs. -->

A station is a hull that cannot carry thrusters. Docked at a station you own, **Switch** on its Stations detail hands your control to it. You turn it and move it with RCS, fire its guns, refit it from its own Catalogue, and craft on it. Its parts and credits come from its own hold and balance. **Switch** on one of your ships docked at it takes you back. See [Controlling a station](../interface/#controlling-a-station).

A ship or station you own takes a new name with **Rename**: 1 to 24 characters, and no other hull of yours may carry it. See [Naming a ship or station](../interface/#naming-a-ship-or-station).
