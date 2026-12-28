# Inventory

<a id="the-inventory"></a>
## Inventory lists and filters

<figure class="figure">
    <!-- Capture: assets/wiki-interface-inventory.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-interface-inventory.png</span
        >
        <span class="figure__placeholder-note"
            >The Inventory pane docked at a station: your ship's
            list, the station's Target list, and the item detail
            with its amount and the Sell button.</span
        >
    </div>
</figure>

<!-- Items and categories: crates/nova_gameplay/src/inventory.rs (`ItemDesign`,
     `ItemCategoryType`, `GameItems`, `ShipInventory`, required by
     `SpaceshipRootMarker`).
     Page: crates/nova_interface/src/inventory/items.rs `inventory_body`,
     `update_inventory_view` (partner through `DockedShip` ->
     `DockingConnection`), `detail_view`, cargo summary `hold_tally`,
     `spawn_hold`, `inventory_keys`, filter order
     `FILTER_ORDER`; remote owned stations: `read_owned_stocks`. The verb
     rule: crates/nova_interface/src/inventory/verbs.rs `partner_sources`,
     `offered_action`, `action_word`. Open-world stock:
     crates/nova_authoring/src/base_content/scenarios/open_world.rs `player`;
     generated stock and credits: crates/nova_world_base/src/sector_ships.rs
     `ship_stock`, `ship_credits`, spawned lootable by
     crates/nova_world/src/streaming.rs `spawn_sector_ship`. Hull pane repair
     jobs fit hull plates: crates/nova_ship/src/sections/repair_jobs.rs
     `advance_ship_repair_jobs`.
     Cargo: `HULL_SECTION_CARGO_G` and `ResolvedShipDesign::cargo_capacity_g`
     in crates/nova_scenario/src/objects/ship_design.rs.
     Take and Give: crates/nova_gameplay/src/inventory.rs `plan_item_transfer`;
     Take credits: `plan_credit_take`, applied by
     `apply_credit_take_commands`; Take all: `apply_take_all_commands`; Buy and Sell: `plan_item_trade` (a lawful market: `market_deals_in`), prices
     `ItemPrice::buy_cr` and `ItemPrice::sell_cr` of `ItemDesign::reference_price`, balance `ShipCredits` from
     `SpaceshipConfig::credits`; Jettison: `plan_item_jettison`; all but Take
     credits applied by crates/nova_interface/src/inventory/act.rs
     `apply_inventory_action_commands`. The fit of the lists:
     crates/nova_interface/src/inventory/layout.rs `inventory_layout`. The
     intake's door, drop and pickup live on wiki/sections/cargo-intake.md. -->

The **Inventory** pane shows three lists next to the detail panel. **Your ship** shows your cargo, **Target** shows the selected cargo source, and [Craft](#crafting) shows recipes. In a narrow window, switch between the lists with **Ship**, **Target**, and **Craft**. Each row shows icon, name, and count (`Iron plate x8`); hover for item details, weight, and price. **Your ship** and **Target** headers show cargo load meters (a ship's cargo capacity is 100 kg per hull section) and the target's credit balance. Storage holds items. Your own credit balance appears in the top title bar on every pane. Click **Item** to sort alphabetically.

The **Target** selector lists these locations in order:

| Target | Shows | When |
| --- | --- | --- |
| `<name> Market` | Docked ship or station stock with prices. | Docked with a partner that trades. |
| Owned station name | Cargo of the owned station you are docked at. | Docked at a station you own. |
| Wreck name | Cargo of the docked wreck or neutralized ship. | Docked with a wreck or neutralized ship. |
| `<name> Storage` | Items stored for you at this station. | Docked at a living station offering storage. |
| A ship's name | Cargo of that owned ship. | Another ship you own is docked at the same station or docked directly to you. |
| A station's name | Read-only stock of a remote owned station. | You own a station you are not docked at. |

In Open World, your ship starts with your [start role](../../scenarios/#the-shipped-scenarios)'s credits and cargo (ships with PDC turrets start with 3,000 PDC rounds). Generated ships and wrecks also carry role-specific stock and credits (see [Generated ships](../../ships/#generated-ships)). Open World desktop saves persist all inventory and credit changes; other scenarios reset on reload. With cheats enabled, [`give`, `take`, and `credits`](../../commands/#cheats) modify cargo and credits.

| Filter | Shows |
| --- | --- |
| **All** | Every item. |
| **Raw** | Mined or salvaged raw material. |
| **Material** | Refined materials such as iron plate. |
| **Repair** | Hull plates and repair kits. |
| **Medical** | Medical supplies for rescue jobs. |
| **Parts** | Section build parts and scenario/trade items. |
| **Ammo** | Weapon ammunition. |
| **Food** | Trade provisions. |
| **Contraband** | Goods that lawful station markets do not trade (see [Buy and sell](#buy-and-sell)). |
| **Research** | Research packs (not stocked by markets, though markets buy them). |

Category filters apply to all three lists. With nothing selected, the detail panel summarizes your cargo by category. Click an item (or cycle with <kbd>[</kbd> / <kbd>]</kbd>) to inspect its icon, name, owner, category, description, **Weight** per unit, and **Price** (showing market price plus reference price and percent change, such as `93 cr (89 cr +4.5%)`; hover for breakdown). Double-click an item to **Buy**, **Sell**, **Give**, or **Take** 1 unit; <kbd>Shift</kbd>+click to move the maximum allowed (these shortcuts do not trigger **Jettison**). Use **Quantity** (type, drag slider, scroll wheel, or **Max**), check **Total weight** and **Total cost** / **Total income**, and click the action button. Insufficient space or credits turn the blocking figure red. When your craft queue is active, **In progress** appears below the detail panel.

<a id="take-and-give"></a>
## Take and give items

When docked, the available action depends on who owns the partner:

| Partner | Item in your ship | Item in the partner |
| --- | --- | --- |
| Ship or station that trades | **Sell** | **Buy** |
| Owned station or owned ship | **Give** | **Take** |
| Station Storage | **Give** | **Take** |
| Wreck or neutralized ship | **Give** | **Take** |

Transfers with owned partners, Storage, and wrecks cost no credits. Transfers move the full selected quantity at once and never split to fit; if cargo space or stock is insufficient, the blocking number turns red and the button disables. Items left in other ships or wrecks persist across sector streaming.

When docked with a lootable wreck or neutralized ship, **Take all** (takes as much of every stack, dead-station storage, and credits as fits) and **Take credits** (transfers the wreck's entire credit balance in one click) appear under **Strip** (or above the lists if Strip is hidden).

## Buy and sell

Any live, unowned docked ship or station that trades sells items from its cargo and pays from its own credits. Generated traders restock toward their starting inventory while their sector is unloaded (generated stations that sell PDC rounds start with at least 4,000); authored scenario ships never restock.

<!-- Reference prices: crates/nova_authoring/src/base_content/items.rs
     `item_catalog` (authored rows) and `derived_price` (crafted materials
     and parts), generated into assets/base/items/base.nova. -->

Every item has a reference price. Without a live market, Buy (ask) is 4% above reference and Sell (bid) is 4% below, rounded to whole credits. Crafted materials, parts, and research packs derive their reference price from their inputs.

See [Items](../../items/) for base prices. Check the market quote before confirming a trade.

Live markets adjust prices based on stock relative to target levels (scarce items cost and pay more; surplus items cost and pay less). Bulk trades total quotes across successive stock levels. A Sell earning 0 cr is refused, and trades never split to fit. A trader whose civilization refuses you shows a red **Refused** chip in the **Target** header.

About half of generated civilizations are **lawful**: their living stations do not buy or sell **Contraband**, though you can still dock with contraband and store it in [Storage](#storage-and-your-ships). Sell contraband at non-lawful stations. Owned stations, dead stations, and scenario stations are not lawful.

<a id="storage-and-your-ships"></a>
## Storage and transfers between your ships

Docked at a living station offering storage, choose `<name> Storage` in **Target** to **Give** items into storage or **Take** them back for free (within the station's storage cap).

Each of your own ships docked at the same station, or docked directly to you, also appears in **Target** by name for free **Give** / **Take** transfers.

## Use consumables

<!-- Button: crates/nova_interface/src/inventory/use_item.rs
     (`spawn_inventory_use_button`, `on_inventory_use_button`); the use
     itself: crates/nova_ship/src/sections/consumables.rs `use_consumables`. -->

Select a consumable in **Your ship** and click **Use**. The item and scenario determine whether **Use** is available. For the repair-kit procedure, see [Use a repair kit](../hull/#using-a-repair-kit). See [Repair a damaged section](../../health-repair/#repair-a-damaged-section) for its effect.

<a id="jettison-and-pickup"></a>
## Jettison items and pick up canisters

While undocked with a working [cargo intake](../../sections/cargo-intake/), selecting an item in **Your ship** offers **Jettison**. Confirming immediately removes the items from cargo and queues them in canisters on your intake (up to 1,000 kg per canister, topping up the last queued canister where whole items fit).

The intake door opens and releases one canister at a time, also while the interface is open. If **World in Tab** is set to **Stops**, the canisters leave after you close the interface. To collect canisters, including overflow ore from a [mining beam](../../sections/mining-beam/), point the intake door toward them. The Cargo Intake pulls from up to 120 m away. The Wide Intake pulls from up to 160 m away. A canister you jettison must drift outside the intake range before the intake can pull it back. See [Cargo intake](../../sections/cargo-intake/).

## Crafting

The **Craft** list turns ore into materials and materials into parts, ammunition, and repair kits (docked or in flight). Each row shows the item and `xN` (maximum craftable batches now; `x0` appears dim). Hover any row for its one-batch recipe, time, and output. You can craft a recipe on your ship if it requires no research or you have completed its research. Other recipes appear while docked at a living station with the required research. The station charges for purchased ingredients. Crafting has no station fee.

Click a recipe to open the **Craft** panel (double-click to queue 1 batch; <kbd>Shift</kbd>+click to queue maximum batches). **RECIPE** scales inputs to your chosen **Quantity** (red for uncovered shortages, amber when a sub-craft or market buy covers them). Below **Quantity**, **Total time** and **Total cost** show the full plan's duration and market purchase cost (hover for step-by-step breakdown), followed by **Craft** and (when sub-steps or buys are needed) **CRAFTING PLAN**.

Clicking **Craft** immediately reserves inputs from your ship, Storage, and docked owned ships, plans prerequisite recipes, and purchases missing ingredients from the docked market (you pay only for purchased ingredients). Each recipe in the chain queues as its own step, prerequisites first (for example, crafting one torpedo from raw ore can queue 10 steps). The queue has no size limit.

**In progress** below the panel lists queued craft steps in run order (including Rebuild prerequisites) with **Done in** and **Cancel**. Only the front step runs; steps requiring a station show **Dock** while away from a qualifying station, and steps whose output does not fit cargo wait until space opens. In flight, a HUD chip displays active crafting progress (`CRAFT PDC ROUND 40%`). **Cancel** removes a step and its prerequisite steps, returning held inputs to cargo (already completed batches stay; market purchases are not refunded; disabled if returned items would overflow cargo). Craft queues are saved with your ship.

See [Items](../../items/) for base recipes and [How crafting works](../../items/#how-crafting-works) for recipe unlocks.

<!-- View: crates/nova_interface/src/craft.rs (`spawn_craft_column`,
     `spawn_craft_card`, `update_craft_view`, `sync_craft_view`,
     `apply_craft_start_commands`). Checks and batch plan:
     crates/nova_gameplay/src/crafting.rs `plan_craft`; crates/nova_interface/src/craft.rs
     `craft_most`, `craft_fits`.
     Queue: crates/nova_ship/src/sections/craft_job.rs
     `advance_ship_craft_queues`, `cancel_craft_step`.
     HUD: crates/nova_hud/src/flight_status.rs `drive_repair_chip`. Base recipes:
     crates/nova_authoring/src/base_content/recipes.rs `recipe_catalog`.
     Craft at
     every living station: crates/nova_ship/src/sections/craft_job.rs
     `CraftStations::site`. -->

<a id="stripping-a-wreck"></a>
## Strip a wreck

<!-- Block, timer and action: crates/nova_interface/src/inventory/strip/mod.rs.
     Rule: crates/nova_gameplay/src/inventory.rs `plan_hull_strip`,
     `plan_strip_step`, `StripRecovery`. Order and removal:
     crates/nova_ship/src/sections/section_strip.rs. -->

When docked with a derelict wreck or neutralized ship, the Inventory pane displays the **Strip** block above its lists (over **Target** in narrow single-list mode): **Strip** plus four meters (**Total**, **Step**, **Sections**, and **Cargo** showing onboard load, target cargo, salvage estimate, and **Free after** or **Over by**). Below **Sections**, tiles track recovered vs. planned parts (such as `2/23 Section panel`) based on current section integrity.

**Strip** first transfers all wreck cargo, any items stored at a dead station, and all wreck credits into your ship. **Strip** is disabled if the items exceed your free cargo space or the credits exceed your remaining balance capacity. After the transfer, Strip dismantles the wreck one section at a time, farthest from your docking port first and the docked port last. Each section takes 1 s per recipe part (minimum 3 s) of game time and runs even after you close the interface (tracked on the HUD speed readout).

As each section comes off, its salvage parts enter your cargo (recipe parts multiplied by strip yield and remaining integrity share, rounded down). A whole light hull, basic thruster, or mining beam returns one panel, nozzle, or capacitor, respectively. The final port also returns salvage from sections the wreck lost earlier. [Salvage Recovery](../../research/#salvage-recovery) research recovers an additional share of lost parts per type across the strip. When the docked port is stripped, the wreck disappears and your ship floats free.

If cargo fills mid-strip, the strip pauses at that section with an amber speed-chip icon and `Cargo full` (hover for required vs. free mass) until you make room. Undocking stops the strip while keeping everything already salvaged (persisted across streaming and Open World saves). **Strip** is unavailable at living stations, while a strip is already running, on your own dead station (`OWN STATION`), or while one of your ships is parked at a dead station (`OWN SHIP PARKED`).

<a id="refurbishing-a-wreck"></a>
## Refurbish a wreck

While docked to an eligible unowned wreck, choose **Refurbish** in the Inventory pane instead of **Strip**. The quote lists all required parts: a ship needs a free fleet slot and costs at least 10 parts (if repairs need fewer, the quote adds Frame, Panel, Mechanism, and Nozzle in turn up to 10). An intact station costs 1 Frame; a damaged station costs the parts needed for its repairs.

Work takes 3 game seconds per part and shows an up-arrow progress ring on the HUD speed readout (or counts in `+n`). Materials are spent only on completion, when ownership transfers to you. Undocking or losing required materials cancels the work without payment. Open World saves resume valid work after Load. The refurbished hull keeps its cargo, credits, and optional damage. Claiming a job wreck does not complete or pay that job.
