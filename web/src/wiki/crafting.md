# Crafting and consumables

Your ship refines four ores into materials and assembles the materials into parts, ammunition and repair stock, anywhere. A recipe runs on your ship once you hold the research node that opens it, and some need no node. Until then a station can craft it if its own research opens it. Parts build and rebuild sections. Each recipe has a tier, T1 to T3, and a station crafts every recipe at or below its own tier, with no research. A station's tier comes from its advancement.

<figure class="figure">
    <!-- Capture: assets/wiki-crafting-loop.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-crafting-loop.png</span
        >
        <span class="figure__placeholder-note"
            >In flight with a damaged hull: the speed chip
            with the kit icon in its draining ring.</span
        >
    </div>
</figure>

## The tree

<!-- Widget data: web/src/widgets.ts CRAFT_RECIPES and CRAFT_ITEMS, checked
     against assets/base/recipes/base.nova and
     assets/base/items/base.nova by web/tests/widgets.test.ts. -->

<div class="widget" data-widget="crafting-tree">
<p>Ore refines on the ship or at a station into iron plate, graphite and water. Stone ore combines with water into ceramic and with graphite into silicon. Steel is iron plate with graphite, and carbon fibre is graphite again. The ship assembles frames, panels, mechanisms, circuits, nozzles and capacitors from those materials. Armor plate and composite go into heavier parts. A torpedo from ore is 10 steps: torpedo, steel, nozzle, circuit, mechanism, iron plate, graphite, ceramic, silicon and water.</p>
</div>

## The loop

| Step | Where | How |
| --- | --- | --- |
| Get ore | anywhere | Cut it with a [mining beam](../sections/mining-beam/), [buy](../interface/#buy-and-sell) it, or [take](../interface/#take-and-give) it from a wreck. |
| Refine | anywhere, in flight too | Recipes in the [Craft list](../interface/#crafting): ore to iron plate, graphite, water, ceramic and silicon. No fee and no research. |
| Assemble | anywhere, in flight too | Materials to parts, steel, hull plates, ammunition, repair kits and medkits. No fee on board; most need their [research node](../research/#the-base-tree) first. |
| Station work | docked at a living station of the tier | A recipe whose node you do not hold, such as steel before **Steel**, for a fee a batch; none at a station you own. |
| Use | the Inventory pane, docked or not | Select your repair kit row and press **Use**. |
| Repair and rebuild | repair in flight or docked; rebuild docked at a station that rebuilds | Hull plates and repair kits fix a damaged section; a [rebuild](../interface/#the-hull) puts a lost one back. |

A craft queues the whole chain of what you lack, one step for each recipe in it. The steps run one at a time on the game clock. Craft Speed applies to Ship and Station steps, including parts queued from Hull. Ammo Craft Speed adds a multiplier only to steps with an Ammo output. Research changes the time left, not the work already done. Hover a live time for the calculation. The authored recipe still shows the base batch.

| Ore | Mined from | Ask / bid |
| --- | --- | --- |
| Iron ore | metal asteroids | 16 / 12 cr |
| Carbon ore | carbon asteroids | 8 / 6 cr |
| Stone ore | rock asteroids | 4 / 3 cr |
| Water ice | ice asteroids | 12 / 9 cr |

## Recipe unlocks

Recipes with no research unlocker are available from the start. Otherwise
any one completed unlocker opens the recipe. A ship can use its player's
unlocked item recipes in Craft, or use those of the living station it is
docked at. Assembly recipes appear in Hull once the player unlocks them.

## Recipes

<!-- assets/base/recipes/base.nova, from
     crates/nova_authoring/src/base_content/recipes.rs `recipe_catalog`.
     "From ore" sums each chain down to ore for one batch, as
     web/src/widgets.ts `craftChain` does. -->

### Materials

Iron plate, graphite, water, ceramic and silicon need no research. A station you own can also run them in its Production slots. Steel and carbon fibre run on your ship after their nodes, else at a station of their tier. Stone ore enters the tree only in ceramic and silicon.

| Recipe | One batch takes | Craft | Time | Tier | From ore |
| --- | --- | --- | --- | --- | --- |
| Iron plate | 2 iron ore | 1 iron plate | 6 s | 2 iron |
| Graphite | 2 carbon ore | 1 graphite | 6 s | 2 carbon |
| Water | 1 water ice | 1 water | 4 s | 1 ice |
| Ceramic | 2 stone ore, 1 water | 1 ceramic | 8 s | 2 stone, 1 ice |
| Silicon | 2 stone ore, 1 graphite | 1 silicon | 8 s | 2 stone, 2 carbon |
| Steel | 2 iron plates, 1 graphite | 1 steel | 12 s | 4 iron, 2 carbon |
| Carbon fibre | 3 graphite | 1 carbon fibre | 16 s | 6 carbon |

### Parts

The ship assembles six basic parts anywhere once you hold their nodes. Heavier sections use armor plate or composite.

| Recipe | One batch takes | Craft | Time | Tier | From ore |
| --- | --- | --- | --- | --- | --- |
| Frame | 2 iron plates | 1 frame | 8 s | 4 iron |
| Panel | 1 iron plate, 1 ceramic | 1 panel | 8 s | 2 iron, 2 stone, 1 ice |
| Mechanism | 2 iron plates, 1 graphite | 1 mechanism | 10 s | 4 iron, 2 carbon |
| Circuit | 1 silicon, 1 iron plate | 1 circuit | 10 s | 2 iron, 2 carbon, 2 stone |
| Nozzle | 2 ceramic, 1 graphite | 1 nozzle | 10 s | 2 carbon, 4 stone, 2 ice |
| Capacitor | 2 graphite, 1 ceramic | 1 capacitor | 10 s | 4 carbon, 2 stone, 1 ice |
| Armor plate | 1 steel, 1 ceramic | 1 armor plate | 15 s | 4 iron, 2 carbon, 2 stone, 1 ice |
| Composite | 2 carbon fibre, 1 steel | 1 composite | 20 s | 4 iron, 14 carbon |

### Supply

| Recipe | One batch takes | Craft | Time | Tier | From ore |
| --- | --- | --- | --- | --- | --- |
| Hull plate | 1 iron plate | 1 hull plate | 4 s | 2 iron |
| PDC round | 1 iron plate, 1 graphite | 40 PDC rounds | 8 s | 2 iron, 2 carbon |
| Repair kit | 2 hull plates, 1 panel | 1 repair kit | 12 s | 6 iron, 2 stone, 1 ice |
| Medkit | 2 water, 1 graphite | 1 medkit | 8 s | 2 carbon, 2 ice |
| Torpedo | 2 steel, 1 nozzle, 1 circuit, 1 mechanism | 1 torpedo | 30 s | 14 iron, 10 carbon, 6 stone, 2 ice |
| Rail slug | 1 steel | 2 rail slugs | 10 s | 4 iron, 2 carbon |

Rations have no recipe: buy them, or take them from a wreck.

### Research

No market stocks a research pack and no job asks for one: craft it from parts you carry or buy. A pack has a price from its recipe, and a market buys one you hold.

| Recipe | One batch takes | Craft | Time | Tier | From ore |
| --- | --- | --- | --- | --- | --- |
| Research pack | 1 iron plate, 1 ceramic, 1 silicon | 1 research pack | 12 s | 2 iron, 2 carbon, 4 stone, 1 ice |
| Advanced research pack | 1 steel, 1 circuit, 1 panel | 1 advanced research pack | 20 s | 8 iron, 4 carbon, 4 stone, 1 ice |
| Expert research pack | 1 composite, 1 circuit, 1 capacitor | 1 expert research pack | 30 s | 6 iron, 20 carbon, 4 stone, 1 ice |

## What sections take

<!-- Section-output rows in assets/base/recipes/base.nova,
     from crates/nova_authoring/src/base_content/sections/recipes.rs. -->

A section's parts are what a rebuild or an add spends, and what a strip gives back. The first-tier row of each family takes only ship-made parts.

| Family | First tier | Higher tiers |
| --- | --- | --- |
| Hull | light hull: 1 frame, 1 panel | reinforced, cargo and tank hull (0.3): 1 frame, 2 panels, 1 armor plate; capital bulkhead (0.6): 2 frames, 3 panels, 2 armor plates |
| Truss | truss (0.2): 2 frames | |
| Solar panel | | solar panel (0.5): 2 circuits, 1 frame, 1 composite |
| Thruster | basic: 1 nozzle, 1 frame, 1 panel | vector (0.25): 4 nozzles, 2 frames, 2 panels, 1 armor plate; capital (0.5): 10 nozzles, 6 frames, 4 panels, 2 composite |
| Controller | basic: 2 circuits, 1 panel | armoured (0.3): adds 1 armor plate |
| PDC turret | Kinetic: 2 mechanisms, 1 frame, 1 panel; twin: 3 mechanisms | Pierce and twin Pierce (0.25): add 1 armor plate |
| Torpedo bay | Serpent and Lance: 1 mechanism, 1 circuit, 2 frames, 2 panels | Dart (0.25): adds 1 armor plate |
| Railgun | | lance (0.5): 3 capacitors, 2 frames, 2 panels, 1 composite; heavy lance (0.6): the same with 2 composite |
| Docking port | 2 mechanisms, 1 frame, 1 panel | wide-gate (0.3): adds 1 armor plate |
| Cargo intake | 2 mechanisms, 1 frame, 2 panels | wide (0.3): adds 1 armor plate |
| Mining beam | 1 capacitor, 1 mechanism, 1 panel | long (0.3): adds 1 armor plate |

## Consumables

These repair kit instructions apply in Open World. Other scenarios need their own
item-use rule to offer **Use**.

<!-- Numbers: assets/base/repairs/base.nova (repair_section health 80
     duration 10s) and assets/base/items/base.nova (RepairKit
     20 kg Repair 120/90). Refusals: crates/nova_gameplay/src/consumable.rs
     `plan_consumable_use`. Use: crates/nova_ship/src/sections/consumables.rs
     `use_consumables`. -->

| Item | Effect | **Use** greyed when | Mass | Ask / bid |
| --- | --- | --- | --- | --- |
| Repair kit | Restores 80 integrity over 10 s, always on the most damaged live section. | none held; a kit runs; no live section is damaged | 20 kg | 120 / 90 cr |

| Rule | What happens |
| --- | --- |
| How to use | Inventory pane, your own kit row, **Use**. No flight key. |
| One use | takes one kit at once. There is no cancel. |
| None held | kits held back by a running repair job do not count. |
| A refusal | keeps the kit and plays the cockpit deny cue. |
| Clock | the kit heals on the game clock: Tab and pause hold it, so a kit started with **Use** runs when you close the interface. |
| Save | a running kit is saved with your ship and resumes on Load. Buy another hull and it ends with the old one. |

<details class="explain">
<summary>Show explanation</summary>

<!-- crates/nova_ship/src/sections/consumables.rs `advance_consumable_effects`
     with crates/nova_gameplay/src/consumable.rs `plan_repair_split`. -->

The kit gives its integrity evenly over its 10 s. Each moment's share goes to the live, enabled section with the lowest share of its integrity, fills it, and passes the rest to the next. It never brings back a lost section. When nothing is left to heal the kit ends early, and the rest is lost.

</details>

## Fixing the ship

<!-- Plates: HULL_PLATE_HEALTH 20, PLATE_REPAIR_SECS 4, in
     crates/nova_gameplay/src/inventory.rs. Rebuild site:
     crates/nova_interface/src/hull/rebuild.rs. Stranded rule:
     crates/nova_gameplay/src/rescue.rs `stranded_reasons`. -->

| Fix | Takes | Speed | Where |
| --- | --- | --- | --- |
| Plate repair | 1 hull plate for up to 45 integrity on the section you pick | 1 plate every 4 s | [Hull pane](../interface/#the-hull), anywhere |
| Repair kit | 1 kit for 80 integrity, spread to the most damaged sections | 10 s | **Use** in the Inventory pane, anywhere |
| Station rebuild | the recipe's parts | at once | Hull pane, docked at a station that rebuilds |
| SOS | a station's bill | 20 s | Hull pane, when stranded |

A lost section cannot be repaired, and no job rebuilds it away from a station. A ship with no free docking port cannot dock to rebuild: in the open world it counts as stranded and can [call SOS](../interface/#the-hull).

## Where repair kits come from

<!-- Start kits: crates/nova_authoring/src/base_content/start_roles.rs.
     Station stock: CONSUMABLE_GOODS_WEIGHT in
     crates/nova_world_base/src/station_layout.rs. -->

| Source | Repair kits |
| --- | --- |
| Start kit: every base role | 3, with 1 frame and 2 panels |
| Generated station | stocked where its market deals in them |
| Craft | 2 hull plates and 1 panel, on board after **Hull Repair** |

A bought-out station restocks while its sector is unloaded. A dead station keeps its stock as loot. A mod consumable is stocked the same way.
