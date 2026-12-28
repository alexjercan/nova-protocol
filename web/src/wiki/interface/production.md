# Production

The **Production** tab lists every production slot of every station you own. Use it to choose recipes, stop them, and buy more slots. You can use it from anywhere.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-production.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-production.png</span>
        <span class="figure__placeholder-note">The Production tab with Running, Blocked, and Idle slots, and a running recipe in the details</span>
    </div>
</figure>

<a id="production"></a>
## Production slots

<!-- Pane: crates/nova_interface/src/production/mod.rs (`SLOT_COLUMNS`); rows:
     production/view.rs (`slot_rows`, `SlotStateType`); detail:
     production/detail.rs. Slots: crates/nova_world_base/src/station_ledger.rs
     (`produce_slot`, `ProductionSlot`). -->

A production slot repeats one recipe. Each row in the table is one slot:

| Column | What it shows |
| --- | --- |
| **Station** | The station that owns the slot. |
| **#** | The slot number at that station. |
| **Recipe** | The item the slot makes, or `Empty`. |
| **State** | `Running`, `Blocked`, or `Idle`. A blocked slot shows the reason in red beside its state. |
| **Time left** | The progress of the current batch and the seconds until it ends. |

Select the **Station**, **Recipe**, or **State** column header to sort the table. Use the **Station** list and the **State** buttons above the table to show only some slots.

### Slot states

| State | Meaning |
| --- | --- |
| `Running` | The station's cargo has all inputs for a batch and room for the output. |
| `Blocked` | An input is missing, or the output does not fit. The row shows the first missing item or `Cargo full`. |
| `Idle` | The slot has no recipe. |

A blocked slot starts again by itself when the cargo has the inputs and enough room. If a slot becomes blocked during a batch, the time already spent on that batch is lost.

## Choose a recipe

<!-- production/detail.rs `spawn_recipe_table`; production/view.rs
     `station_recipes`. -->

1. Select an `Empty` slot. The details show a **Recipe** list.
2. Hover over a recipe to see its inputs and what it makes.
3. Select a recipe. The slot starts at once if the station has the inputs.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-production-recipes.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/wiki-interface-production-recipes.png</span>
        <span class="figure__placeholder-note">An empty production slot with the Recipe list open in the details</span>
    </div>
</figure>

The list shows every recipe that the station can make with its own research and yours. It includes recipes with missing inputs. Complete more [research](../../research/) to add recipes to the list.

## Stop or change a recipe

<!-- production/detail.rs `spawn_recipe`; `StationLedgerCommand::Make` and
     `produce_slot` in crates/nova_world_base/src/station_ledger.rs: the inputs
     leave the cargo when the batch ends. -->

Select a slot with a recipe to see its inputs, its output, and its progress. If the slot is blocked, each input shows how many the station has and how many the recipe needs.

Press **Stop** to clear the slot, then choose another recipe. You lose the progress of the current batch. You do not lose materials, because the station uses the inputs only when a batch ends.

Hover over the time above the arrow to see the **Base time** of the recipe and the research bonus. **Crafting time** research makes every recipe faster. **Ammo crafting time** research makes only ammunition faster. See [Bonuses](../../research/#bonuses).

## Cargo and Storage

<!-- crates/nova_world_base/src/station_ledger.rs module docs: production uses the
     station's own hold, for no fee, first slot first. -->

Production takes inputs from the **cargo** of the station and puts finished items back into the same cargo. It does not use **Storage**. Move materials from Storage to the station's cargo before you start a recipe that needs them.

- Production costs no credits.
- If two slots need the same input, the slot with the lower number uses it first when both batches end together.
- One slot can make the input of another slot at the same station. Each station uses only its own cargo.
- Production does not use the [Craft](../inventory/#crafting) queue of your ship.

To supply a station, use **Give** in the [Inventory](../inventory/) tab while you are docked, or give its ships the job **Mine** or **Trade** in the [Ships](../ships/) tab.

## Buy a production slot

<!-- Row: crates/nova_interface/src/slot_buy.rs; prices:
     crates/nova_gameplay/src/market.rs `next_slot_price_cr`. -->

Every station starts with one slot. The `+` rows at the end of the table buy the next slot of each station.

1. Select the `+` row of the station, such as `Buy slot 2`. This does not spend credits.
2. Select the check, or select the row again, to buy the slot. Select the X or press <kbd>Esc</kbd> to cancel.

| Slot | Price |
| --- | --- |
| 2 | 10,000 cr |
| 3 | 15,000 cr |
| 4 | 25,000 cr |
| 5 and later | 10,000 cr more than the slot before it |

The credits come from the ship you control. If you do not have enough, the price is red and you cannot select the row. You can also buy slots in the [Stations](../stations/) tab.

## When production runs

Production continues while you are in another sector and while the Tab interface is open. If **World in Tab** is set to **Stops** in **Settings**, production pauses while the interface is open. Open World saves keep your slots, their recipes, and their progress.
