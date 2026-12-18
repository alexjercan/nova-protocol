# #929 measurement handoff: starter supply and ore sales

Research only. Baseline revision: `1c00fdf149ae91d7107b8948bd85fbed7e5878b3` on `master`. The candidate is an offline model, not an edited game. The final comparison, tuning judgment, and task disposition are #930.

## Observed: shipped sandbox with disposable instrumentation

Harness RNG seed 7 throughout. Each Military/Pirate pair started docked at the same public market for its world seed. That is not independent geographic coverage by role: the [station selector](../../crates/nova_world_base/src/start.rs#L152) takes the seed, not the role. At seed 6, all three starts were at Garsol (`sector_0_2_8_cluster_0_1_5_station_0`). There was no second public market in the loaded window in those runs.

Military and Pirate used the same staged damage rule, not combat fire. Use the original 10 Hull Plates one at a time after a 26 HP chip. Use the original three Repair Kits one at a time after chipping three plates by 26 HP each. Then chip `plate_0`, `plate_1`, `plate_10`, and `plate_11` by 26 HP each, from 60 to 34 HP. All sections remained present and live; the damage left 104 HP missing. The live repair job and consumable systems spent the spares and later restored all four sections with the purchased basket. A Hull Plate patches one section (45 HP, 4 s); a Repair Kit patches the most damaged sections (80 HP, 10 s). Neither one item can finish the fixture; one plate and one kit can. This is the smallest mixed basket, not the only two-item repair (two kits are another option).

| Seed / role | Station | Live sections / drives | Travel / wait | Display ask (plate + kit) | Paid (plate + kit) | Player cr before -> after |
| --- | --- | --- | --- | --- | --- | --- |
| 6 Military | Garsol | 33/33; 3 | 0 s / 0 s | 25 + 82 = 107 | 26 + 88 = 114 | 1,800 -> 1,686 |
| 6 Pirate | Garsol | 38/38; 4 | 0 s / 0 s | 25 + 82 = 107 | 26 + 88 = 114 | 1,800 -> 1,686 |
| 42 Military | Belquelpra | 33/33; 3 | 0 s / 0 s | 27 + 95 = 122 | 28 + 104 = 132 | 1,800 -> 1,668 |
| 42 Pirate | Belquelpra | 38/38; 4 | 0 s / 0 s | 27 + 95 = 122 | 28 + 104 = 132 | 1,800 -> 1,668 |

All four baskets were available in full at one station and affordable. Zero travel is the starting dock, not a flight-time result. Neither seed had a second public market in the loaded window at route selection. Repair stock did not change during the 90 s active watch (seed 6: 72.641 to 162.641 play s; seed 42: 72.688 to 162.688 s). The purchases executed at window end. Display asks use pre-trade stock; the [executed bulk buy](../../crates/nova_gameplay/src/market.rs#L355) prices each unit at post-removal stock.

Garsol had 10,285 cr and 7,149,400 g free before buying. Belquelpra (`sector_0_6_6_cluster_0_4_4_station_0`) had 10,470 cr and 7,436,600 g free. Stock, target, visible unit quotes and rock count match by role within a seed:

| Item | Garsol stock/target; ask/bid (cr); local rocks | Belquelpra stock/target; ask/bid (cr); local rocks |
| --- | --- | --- |
| HullPlate | 23/18; 25/23; - | 20/18; 27/25; - |
| RepairKit | 10/7; 82/76; - | 8/7; 95/88; - |
| StoneOre | 9/7; 3/2; 1 | 5/7; 4/3; 4 |
| IronOre | 10/13; 17/16; 2 | 9/7; 12/11; 2 |
| WaterIce | 11/8; 8/7; 5 | 5/8; 14/13; **0** |
| CarbonOre | 5/7; 9/8; 5 | 4/7; 10/9; 6 |

**Local gap:** Seed 42 had no WaterIce rock within the shipped [18 km mining reach](../../crates/nova_world_base/src/clusters.rs#L187). The loaded census and the generator survey of the 12 cells covering the radius agreed. Nearest loaded Ice: `sector_0_5_7_cluster_0_3_4_rock_4`, 36,327.484 m away. That is not global absence. See the raw logs for all source IDs and distances. The recipe chain needs IronOre for IronPlate and HullPlate, and StoneOre plus WaterIce for the Ceramic in the Repair Kit's Panel. Belquelpra still held 5 WaterIce and a full repair basket. The run did not establish the history of either stock. Ore is not a substitute for the finished basket.

### Industrial repeat-sale control

The fixture staged one full starter hold of StoneOre (175 units, 1,750,000 g) before each actual sale at the same dock. The ships did not mine or fly these loads. `t` is play seconds since first sale, not real travel. Opening player balance was 2,200 cr. Station stock, cash, and free mass below are observed pre/post values; player balances are reconstructed from the observed receipts. The market stayed loaded for this control.

| t (s) | Accepted / left aboard | Paid (cr) | Player cr after | Station StoneOre before -> after | Station cr before -> after | Station free g before -> after |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 175 / 0 | 176 | 2,376 | 9 -> 184 | 10,285 -> 10,109 | 7,149,400 -> 5,399,400 |
| 60 | 175 / 0 | 175 | 2,551 | 184 -> 359 | 10,109 -> 9,934 | 5,399,400 -> 3,649,400 |
| 120 | 175 / 0 | 175 | 2,726 | 359 -> 534 | 9,934 -> 9,759 | 3,649,400 -> 1,899,400 |

The [prior study](../20261208-171337/TASK.md#outcome) reported `350/175/0 cr (NoRoom)` in its seed-6 reference and `350/175/175 cr` in its cap arm, which left the miner docked with 500 WaterIce. Its exact route, cadence, load, and station ledger were not recovered. The new control is not a replication and did not reproduce that third-sale refusal.

## Modeled: matched inputs, then labeled stresses

The model replays the matched stock and quotes at both starts (114 and 132 cr; 0 s travel and stock wait) and the Industrial receipts, cash and free room at the same cadence. These opening-stock controls add no unobserved visits. The actual purchases prove that the goods fit; the opening-stock simulation does not infer a player's free hold mass from a station's free mass. The no-new-policy arm is a comparison fixture, not a simulator of the shipped fleet.

Both matched pairs also have a synthetic depleted overlay. Remove the finished repairs from the one measured market; keep the basket, seed, damage and observed ore stock. The overlays do not supply a full basket by 90 s, even with the modeled backstop. At seed 42 the WaterIce gap is observed, not part of the depletion edit. The simulated miner can deliver 2 StoneOre at 30 s, but supplies no finished repairs. At seed 6 the absent IronOre source is synthetic. No alternate station or arriving trader is assumed in these overlays.

- **Repair mechanisms, synthetic depleted home:** Keep the 104 HP damage, 1 + 1 basket, and 1,800 cr. Assume a 25 s route, no local IronOre, two partly stocked or ineligible alternatives, and 260 s total. No-new-policy, demand-only, trader-only, and restock-only each fail to supply a complete basket at one reachable station. With all mechanisms, the model quotes 73 + 260 = 333 cr at `t=181 s` (156 s since nominal earliest dock). The assumed trader brings a Kit at `t=100 s` in exchange for 14 surplus CarbonOre (98 vs 100 cr reference value). The additive ordinary backstop supplies the Plate at `t=181 s`. Removing either trader or backstop prevents the whole basket in this window. The modeled backstop is not shipped [thaw restock](../../crates/nova_world_base/src/economy.rs#L41), and this is not a measured wait.
- **Surplus handling, same stress:** The assumed 80 WaterIce arrival unloads 10. The other 70 stay onboard clear of the port. With no diversion they remain held. With a buyer, they sell at its modeled dock at `t=110 s`; no new mining with retained cargo. Two StoneOre plans split the shortage 18 + 7 because the second counts incoming ore. Mining does not make finished repairs. No trade settles at the unloaded home's `t=50 s` opportunity; pending legs resume after reload. Complete stock at an unreachable station or partial stock split between stations does not count. In a separate low-credit control the full basket costs 193 cr and the player has 100 cr: available, not affordable.
- **Industrial overlay, synthetic arrival:** Keep the observed StoneOre sales, cadence and opening ledger, but inject an already assigned 500 WaterIce load at `t=30 s` and assume demand for it. Reserving one 175-unit load footprint lets the second sale through but leaves only 9,400 g for the third. Payouts are `176/175/0 cr`, player keeps 175 StoneOre, and the miner keeps 136 WaterIce clear of the port. Reserving two footprints yields `176/175/175 cr` with 9,400 g left after sale three and 311 WaterIce retained by the miner. There is no modeled alternate buyer in this overlay. These footprints and the stress timings are inputs, not tuning results.

## Evidence and bounds

Local evidence: `probe-runs/research-929/` (ignored, no binaries). `actual/` contains the exact successful disposable Rust fixtures, build and run commands, raw logs, syscall traces, and content/source hashes. `model/` contains the Python sources, raw data, explicit assumptions, traces per arm, and replay commands. `archive.sha256` covers 87 files; its SHA-256 is `acd9d5720ae8bcdca0e03ef94f048436a357ca4cf653354b3e9f048e050ac944`. Verified the archive and repository input hashes, byte-for-byte normalized/model replay, and the restored test source. The first Military fixture rejected an oversized 90 HP chip before changing the section; the failed log and reconstructed input are retained. The original build log for that failed fixture was overwritten.

Every game or survey process started headless with `NOVA_MUTE=1`, private runtime/config/save paths, a private device namespace, and ALSA null. Each startup log confirmed mute. The seven traces show no host audio or display endpoint access. No Xvfb or host display was used.

The observed window covers opening stock and immediate purchase, not a depleted market, travel from combat, or a full ore flight. Model durations, routes, trades, and recovery are assumptions and counterexamples, not player measurements. No reserve size, cap, or tuning range is selected here.
