# Stations

The **Stations** tab lists the stations you own. Use it to manage a station's credits, production slots, cargo, and ships from anywhere. When you dock at a station you do not own, use this tab to buy it.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-stations.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-stations.png</span>
        <span class="figure__placeholder-note">The Stations tab with an owned station selected: Credits, Production, Inventory, and Ships</span>
    </div>
</figure>

<a id="stations"></a>
## Station list

<!-- Pane: crates/nova_interface/src/stations/mod.rs (`row_tags`,
     `update_stations_view`); reads: stations/view.rs (`StationsReads::rows`);
     detail: stations/detail.rs. Books: crates/nova_world_base/src/station_ledger.rs. -->

The list on the left shows the station you are docked at first, then every other station you own. Select a station to see its details on the right.

| Tag | Meaning |
| --- | --- |
| `Docked` | Your ship is docked at this station. |
| `Owned` | You own this station. |

The list is empty if you own no station and are not docked at one. A destroyed station leaves the list.

You can manage an owned station at any distance. Its production and its ships continue to work while you are in another sector.

## Manage an owned station

The top of the details shows the station's name and these controls:

- The pen beside the name renames the station. See [Rename a ship or station](../ships/#naming-a-ship-or-station) for the rules.
- **Show on map** opens the [Map](../map/) in the **Sectors** view with the station selected.
- **Switch** gives you control of the station. It appears only when you can [control the station](#controlling-a-station).

Below the name are four blocks: **Credits**, **Production**, **Inventory**, and **Ships**.

### Credits

<!-- crates/nova_interface/src/stations/credits.rs `CreditPicker`;
     `StationLedgerCommand::Transfer`. -->

Each station has its own credits. The station uses them to pay the fees of its ships and to buy items on trade runs. The block shows the station's balance.

1. Type an amount, drag the slider, or press **Max**. **Max** selects the larger of the two balances, yours or the station's.
2. Press **In** to move credits from your ship to the station, or **Out** to move credits from the station to your ship.

**In** is disabled if your ship does not have the amount. **Out** is disabled if the station does not have it, and the station's balance turns red. You can move credits from anywhere.

### Production

<!-- crates/nova_interface/src/stations/detail.rs `spawn_production`,
     `running_line`, `production_bonus_tip`; crates/nova_interface/src/slot_buy.rs;
     prices: crates/nova_gameplay/src/market.rs `next_slot_price_cr`. -->

This block lists the station's production slots. Each row shows the slot number (`#`), the **Recipe**, and the **State**. A `Blocked` slot also shows the missing item or `Cargo full` in red.

- The count, such as `1 / 2 running`, shows how many slots are running. Hover over it to see the research bonuses that change the station's **Crafting time** and **Ammo crafting time**.
- **Show in Production** opens the [Production](../production/) tab and shows only this station's slots. Choose and stop recipes there.
- The `+` row at the end buys another slot. See [Buy a production slot](../production/#buy-a-production-slot) for the prices.

### Inventory

<!-- crates/nova_interface/src/stations/view.rs `HEAVIEST`;
     stations/detail.rs `fill_line`, `show_inventory_gate`. -->

This block shows how full the station's cargo is, in tonnes, and the three heaviest items in it. **Show in Inventory** opens the [Inventory](../inventory/) tab. The button is enabled only while you are docked at this station.

### Ships

<!-- crates/nova_interface/src/stations/detail.rs `spawn_ships`, `worker_fee`;
     unpaid worker: crates/nova_world_base/src/station_ledger.rs `idle_unpaid`. -->

This block lists the ships that work for the station, with the **State** and **Fee** of each ship. The station pays the fee each time the ship starts a run of its job. A `-` means that the ship has no job, and a red fee means that the station does not have enough credits to pay it.

If the station cannot pay when a run starts, the ship becomes `Idle` and the HUD shows a notice. Add credits to the station, then choose the ship's job again.

**Show in Ships** opens the [Ships](../ships/) tab and shows only this station's ships. Choose their jobs there.

<a id="buying-a-station"></a>
## Buy a station

<!-- Block: crates/nova_interface/src/stations/detail.rs `spawn_docked`; action
     and gate: crates/nova_interface/src/deals/station_buy.rs `station_gate`.
     Price and result: crates/nova_ship/src/sections/station_buy.rs.
     Job board of an owned station: crates/nova_world_base/src/jobs.rs
     (`an_owned_station_keeps_its_board_and_renews_it`). -->

You can buy a station in Open World if its faction is your **Ally**. See [Factions](../factions/) to learn how relations change.

1. Dock at the station and open the **Stations** tab. The details show the station's name, its faction, and your relation with that faction.
2. Check the price. It is twice the total value of the station's sections, cargo, and credits.
3. Press **Buy station**, then **Confirm**. Press **Cancel** or <kbd>Esc</kbd> to stop.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-stations-buy.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-stations-buy.png</span>
        <span class="figure__placeholder-note">The Stations tab while docked at an Ally station, with its price and the Buy station button</span>
    </div>
</figure>

| What you see | Reason |
| --- | --- |
| `ALLIES ONLY` | The faction is not your Ally. |
| Red price and a disabled button | Your ship does not have enough credits. |
| No price and no button | The station is not for sale. Stations that a scenario places are never for sale. |

After you buy a station:

- It is named `Owned station` until you rename it.
- It joins your side, and its turrets defend you.
- You own its cargo and its credits.
- Its ships work for you. If you hired one of them, that ship stays in your fleet as your own ship.
- It has one empty production slot and an empty **Trade targets** list.
- Its job board continues to offer jobs. Those jobs no longer change your relation with the faction that sold the station.

Open World saves keep your stations, with their credits, cargo, ships, and production.

<a id="controlling-a-station"></a>
## Control a station

<!-- Rule and move: crates/nova_scenario/src/objects/switch.rs
     (`SwitchTargets`, `FlownTerms`); button:
     crates/nova_interface/src/stations/detail.rs `spawn_owned_head`; refit site:
     crates/nova_interface/src/hull/rebuild.rs (`StationSite`, `StationSiteType`);
     no cost at an owned site: crates/nova_gameplay/src/inventory.rs
     `plan_place_payment`. -->

Dock at a station you own, select it in the **Stations** tab, and press **Switch**. You now control the station in place of your ship.

While you control a station, you can:

- rotate it and move it slowly with RCS. Stations cannot have thrusters.
- fire its turrets.
- use its **Craft** list.
- add and remove its sections in the [Hull](../hull/) tab. New sections use the station's own parts and cost no credits.

You cannot undock while you control a station.

The ship you left stays docked. If it is your own ship and has no other job, it becomes an `Idle` ship of the station and keeps its cargo and credits until you give it a job.

To fly again, open the [Ships](../ships/) tab, select a ship docked at the station, and press **Switch**.
