# Ships

<a id="ships"></a>
## Owned and hired ships

<!-- Pane: crates/nova_interface/src/ships/mod.rs; rows: ships/view.rs
     (`ShipsReads`); detail: ships/detail.rs. Deals: crates/nova_interface/src/deals/.
     Orders: crates/nova_world_base/src/fleet_orders.rs. Books and Assign:
     crates/nova_world_base/src/station_ledger.rs. -->

The **Ships** pane lists every ship you own or hire: the ship you control (`PLAYER`), your fleet escorts, owned ships parked at stations, owned stations' workers, and (when docked at a living station) free workers available **For hire**. Columns show **Ship**, **Station**, **Job**, **State**, **Where**, **Cargo**, **Integrity** (red below 50%), and **Fee** (credits per station run or per hire shift). Click column headers to sort, or filter by **Station**, **Job**, and **State**.

Select a row to open its detail panel on the right. **Info** opens that ship read-only in the Hull pane (disabled with `Out of sector` if outside the loaded window).

## Fleet orders and station jobs

| Row | Detail controls |
| --- | --- |
| Fleet ship | **Job**: Mine, Trade, Patrol, Idle, or Fleet (hired ships have only **Fleet**). Picking a station job assigns the ship to your nearest owned station (disabled with `Needs an owned station` if you own none; **Mine** requires an ore asteroid in reach; **Idle** docks and waits for free). **Order**: **Follow** (fly in formation) or **Hold** (brake and wait; saved in Open World). |
| Station-homed ship | **Job**: Mine, Trade, Patrol, Idle, or Fleet. Changing station jobs sends the ship home to start repeating runs paid from the station's credits (trade runs with no trip cost nothing). If the station cannot pay the next fee, the ship switches to **Idle** and posts a HUD notice (`HAULER IDLE: HOME CANNOT PAY 52 CR`); pick a job again to restart. **Fleet** moves the ship into your fleet on Follow (disabled if `Out of sector` or `Fleet is full`). With multiple owned stations, **Station** reassigns the ship to another station for free. **Mine** shows an **Ore** selector (**Nearest** or a specific ore in reach; saved in Open World). **Idle** docks and drops off cargo (if no port is free, State reads **Waiting**). Traders also show **Trade targets** (below). |
| Hired ship | **Hire** block with **Dismiss** (see [Hire a ship](#hiring-a-worker)). |
| Owned ship (not hired) | Rename pen beside its name (see [Rename a ship or station](#naming-a-ship-or-station)). |
| Eligible ship docked to you or at the same station | **Switch**, beside **Info**. |
| Owned ship docked to you or at the same station, unless it works for a station | **Credits** block (see [Move credits between ships](#ship-credits)). |

## Switch ships

<!-- Switch rule and move: crates/nova_scenario/src/objects/switch.rs; the
     panes: crates/nova_interface/src/deals/switch.rs; release:
     crates/nova_ship/src/input/player/control.rs; parked hulls:
     crates/nova_ship/src/sections/parked_hull.rs. -->

**Switch** transfers your control to another eligible hull you own or hire (or an owned living station) that is docked to you or docked at the same station. Switching is free and keeps each hull's cargo and credits separate. Your previous hull returns to its role: stations hold position and defend themselves, station workers resume their jobs, fleet ships rejoin formation, and your previous personal ship becomes an Idle station worker (when switching to a station), parks at the station (when switching to another ship there), or joins your fleet (when switching to a ship docked directly to you). If your fleet is full, **Switch** is unavailable when leaving your current ship would require another fleet slot. Open World saves remember which hull you control.

<a id="ship-credits"></a>
## Move credits between ships

<!-- Rule and move: crates/nova_interface/src/deals/ship_credits.rs; the
     block: crates/nova_interface/src/credits.rs. -->

Each ship has its own credits. To move credits, dock the other ship to yours or dock both at the same station, then select it in **Ships**. The **Credits** block shows that ship's balance.

1. Type an amount, drag the slider, or press **Max**. **Max** selects the larger of the two balances.
2. Press **In** to move credits from the ship you control to the selected ship, or **Out** to move credits from the selected ship to the ship you control.

**In** is disabled if the ship you control does not have the amount. **Out** is disabled if the selected ship does not have it, and the selected ship's balance turns red.

Hired ships have no **Credits** block. Ships that work for a station also have no block, because they give their credits to the station. If you leave a ship at your station with **Switch**, it keeps its credits and its **Credits** block until you give it a job.

<a id="naming-a-ship-or-station"></a>
## Rename a ship or station

<!-- Rule and command: crates/nova_world_base/src/hull_names.rs; the pen
     and the field: crates/nova_interface/src/rename.rs (`rename_title`). -->

Click the rename pen beside any owned ship or station name in **Ships**, **Stations**, or **Hull**. Names must be 1 to 24 characters (leading/trailing spaces trimmed) and unique among your hulls regardless of case. Press <kbd>Enter</kbd> to confirm or <kbd>Esc</kbd> to cancel (clicking outside applies a valid name or reverts an invalid one). Hired ships keep their owner's name. Open World saves preserve custom names, including on destroyed owned stations.

## Trade targets

A trader's detail lists its station's **Trade targets** (shared across all traders at that station). Traders buy and sell only items on this list. Each row shows **Have**, **Target** to keep (type a number and press <kbd>Enter</kbd>; `0` or empty sells all stock), **Next run** (`Sell 3`, `Buy 36`, or `-`), and a remove button. Click **+ Add item** to search and add items (default target `10`). A newly bought station starts with an empty list until you add items. Open World saves keep the list.

<a id="hiring-a-worker"></a>
## Hire a ship

<!-- Rows: crates/nova_interface/src/ships/view.rs. Fees and
     fleet slots: crates/nova_ship/src/sections/escort_hire.rs. Deal:
     crates/nova_interface/src/deals/worker_deal.rs. Join:
     crates/nova_scenario/src/objects/fleet.rs. Shifts:
     crates/nova_world_base/src/hire_shifts.rs. -->

To expand your fleet, [refurbish a wreck](../inventory/#refurbishing-a-wreck) or hire an escort for a shift. When docked at a living station, **Ships** lists its free workers (docked or idle within 8 km with empty cargo) at the bottom with Job `For hire` and their shift fee. Filter by **For hire** to view only offers. You can hire a worker only if the station's faction is your **Ally**. At other stations, **Hire** is disabled and shows `ALLIES ONLY`.

Select an offer to see **Info** and **Hire** (with fee and shift length). Click **Hire** and confirm with the check (or click X to cancel). Hiring pays one shift fee for one hour of play; the worker joins your fleet on your starboard or port side (up to two escorts; if both slots are full, **Hire** shows `FLEET FULL`). Hires renew automatically each shift from your ship's credits; if you cannot pay, the hire ends with a HUD notice (`SHOP HAULER HIRE ENDED: CANNOT PAY 266 CR`) and the worker returns to its station. Use **Dismiss** from anywhere to end a hire immediately without notice. Escorts fly 200 m to your side and 100 m behind while travelling, follow across sectors, and fight attackers. Open World saves preserve escorts and active shifts; an escort that loses its last controller leaves your fleet as a wreck.

**Info** on any ship you do not control opens it read-only in the Hull pane (right-drag to rotate, scroll to zoom, click sections to inspect). Click **Close** to return to Ships.
