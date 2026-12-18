# MEASURE-935: starter routes and Heavy Railgun

Measurement handoff for #936, not the comparative report. Clean `master` at `fe20720db6cddb45de4f8054223d7a5c32c9985e` before work. Shipped `base/open_world`, world seeds 6 and 42, gameplay RNG seed 7. Seed 6: Garsol (`sector_0_2_8_cluster_0_1_5_station_0`); seed 42: Belquelpra (`sector_0_6_6_cluster_0_4_4_station_0`). [Task](TASK.md) and [#930](../20261214-134231/REPORT-930.html) define the questions and repair basket.

## First owned station: endpoint not reached

Player-channel runs use the production New Game, commands and input, with no cheats, reloads or staged stock. Same job choice within each seed/role pair. Opening public station quotes: **82,952 cr at Garsol; 81,510 cr at Belquelpra** (`Stations` pane; buy disabled for lack of funds). Combat starters had 1,800 cr, Industrial 2,200 cr. Prices are opening observations, not a cheapest-world-station estimate. No run owned a station, so time, costs and research **at purchase** are unobserved. Military and Pirate started with only the research root; Industrial also had the Mining Beam grant. No additional research was earned in these station attempts.

| Seed / role | Raw run | Stop tick (channel) | Observed outcome |
| --- | --- | ---: | --- |
| 6 Military | `route-6-military-r1` | 4,385 | 6,950 cr bounty accepted. Both late-brake runs switched from GOTO to STOP inside 1.9 km and were defeated before firing. |
| 6 Pirate | `route-6-pirate` | 4,025 | Same bounty and late-brake policy; defeated. |
| 6 Military | `early-stop-6-military` | 4,241 | Earlier braking at 3.8 km threshold; no radar lock and defeated. |
| 6 Pirate | `early-stop-6-pirate` | 4,321 | Combat lock at tick 4,075; bounty marked **Done** by 4,317 (~71.4 channel s after first docked sample). Fired 804 PDC rounds; lost 430 HP. Still undocked, hand-in refused, **0 cr paid**. |
| 42 Military | `route-42-military` | 3,084 | 842 cr Circuit recovery accepted. GOTO parked 581 m from wreck centre (609 m port gap); no capture, recovery or payment. |
| 42 Pirate | `route-42-pirate` | 2,754 | Same Circuit job. Parked 576 m from wreck centre (628 m port gap); no capture, recovery or payment. |
| 6 / 42 Industrial | `route-6-industrial`, `route-42-industrial` | 2,530 / 2,170 | Player-channel GOTO and bounded beam attempts at the nearest Stone rock; no ore in hold. Stopped at approach stage, no return or sale attempted. |

Ticks are 16,667 us each, from menu launch; first docked sample at 31. They include interface/setup ticks, not just active flight. Combat runs in the table all ended at 1,800 cr: no mining, reloads, purchases, repairs or salvage receipts. Only early-stop Pirate fired: both 500-round mounts ended at 98 each while the 3,000 cargo rounds were unchanged; no replacement ammo was bought, no cr cost estimated. Late-brake defeats and failed wreck capture are pilot/route outcomes, not balance verdicts. The Pirate observation proves a live neutralization, not a paid combat loop.

**Docked non-mining control:** `delivery-6-{military,pirate}` each bought eight Water Ice for 100 cr at Garsol and handed in the opening delivery at tick 216. Job paid 346 cr (246 cr trade/job net), then the [first-hand-in scenario bonus](../../assets/base/scenarios/open_world.nova#L119) paid a separate 50 cr. Both ended 1,800 -> 2,096 cr, no travel, mining, ammo or repair spend. This is one stock-backed delivery, not sustained job income and not bounty income.

**Industrial live actuator arm:** Fixture issues shipped [Mine and Dock helm orders](../../crates/nova_ship/src/flight/order.rs#L950) and executes the [live trade](../../crates/nova_interface/src/inventory/act.rs#L1049); no spawn, teleport, cargo, stock or credit injection. This is physical flight/gather/trade with scripted helm authority, not a manual pilot control.

| Raw run | Simulated play from departure | Result |
| --- | --- | --- |
| `mine-actuator-6` | 27.469 s outbound, 75.000 s gathering, 100.000 s return cap | Picked up 8 + 8 Stone Ore. Still undocked, all 16 aboard, 2,200 cr. |
| `mine-actuator-42` | 22.297 s outbound, 75.000 s gathering | No pickup; no return attempted, 2,200 cr. Do not equate no pickup with no carved ore. |
| `mine-retry-6`, `mine-repeat-6` | Trips shared 27.469 + 75.000 + 150.219 = **252.688 s to first sale** under longer return bound | Sold 16 real Stone Ore for 17 cr. Player 2,200 -> 2,217; market 10,285 -> 10,268; Stone 9 -> 25; free mass 7,149,400 -> 6,989,400 g; none left aboard. First retry asserted on repeat departure after the sale. With stale Dock order canceled before release, repeat trip reached Mine hold in 23.328 s but took no ore in 75 s; ended after 351.016 s, one sale total. No third trip or market refusal observed. |

## Gap and repair basket

Live census at Belquelpra repeated the #930 gap: in 18 km, 4 Stone, 2 Iron, 0 Water Ice, 6 Carbon rocks; nearest loaded Ice at 36,327.484 m. Market had 5 Water Ice. This is a local source gap, not global absence or evidence that the gap caused the Stone pickup or salvage stops.

`repair-now-42-{military,pirate}` repeat #930's staged damage: spend the 10 starting Plates and 3 Kits through live repair, chip the same four hull plates by 26 HP each, 104 HP missing. All 33 / 38 sections intact, 3 / 4 drives enabled. At 72.688 play s, one public station, the connected Belquelpra dock, had both items (20 Plates, 8 Kits). **Available:** 0 s stock wait and 0 s travel from that spawned dock. **Affordable:** shown 27 + 95 = 122 cr vs 1,800 cr; executed 28 + 104 = 132 cr; 1,668 cr remained in both runs. Purchased basket restored all four plates. The first 90 s watch attempt hit its wall cap after verifying opening availability but before purchase. No depleted-stock or damaged-flight timing. Seed 6 repair value is prior #930 evidence, not a new run here.

## Heavy Railgun: live opening versus supplied-clock calculation

`rail-opening`, seed 42 Industrial: normal `research start base/heavy_railgun` queues 12 nodes. The opening trader did not sell Research Packs. `craft base/research_pack 6` refused at Iron Ore (12 needed, 9 available); one batch bought its missing inputs and queued for 74 cr. This is a market/craft constraint at this dock, not a measured wait for restock. `fixture-rail` repeats one real craft and the live queue with unchanged opening stock, fixed 64 Hz play time, no injected inputs in this segment. Time zero below is queue/craft acceptance. Checks use count/progress, not the command's acknowledgement alone.

| Exclusive interval (play s) | Critical blocker in observed live prefix |
| --- | --- |
| 0.0000-44.0000 | Recursive crafting of the first pack; parallel queued research could not spend a pack. No travel or gathering because the live craft bought the missing inputs at the starting dock. |
| 44.0000-63.9844 | First PDC Ammo research unit, one pack consumed (20 s authored; sampled at 64 Hz). |
| 63.9844-65.0000 | Head short of next pack at planned stop. 1.0156 s observed idle tail, not time to find or recover supply. |

No node completed in this prefix. Gathering, hauling, travel, stock recovery, and crafting beyond the first pack remain unmeasured on the full unlock path. These times are unknown, not zero. Do not add the separate Stone sale leg to Railgun's path.

`rail-clock`: staged, all-required-packs-supplied calculation over the live-loaded authored tree, calling shipped [`PlayerResearch::settle`](../../crates/nova_gameplay/src/research.rs#L1225) in 1 s model increments, no speed upgrades. Inputs: **188 Basic + 135 Advanced + 50 Expert** supplied up front; no gather, haul, production, market wait or live world stepping in the model. Sequential nodes, parallel supplied cost lines within each node:

```
T3 composites done  5,785 s
Railgun done        6,685 s
Heavy Railgun done  8,485 s  (2 h 21 m 25 s; last node adds 1,800 s)
```

The first model run censored at 7,200 s without Heavy completion; the independent 9,000 s cap reached it. These are **unboosted supply-ready clock** values, not the owner's roughly two-hour player path, not a lower bound with speed research, and not additive to overlapping procurement or craft time. The [node unlocks a recipe](../../assets/base/research/base.nova#L566), not a gun aboard: [assembly](../../assets/base/recipes/base.nova#L488) calls for 3 Capacitors, 2 Composites, 2 Frames and 2 Panels, and fitting needs the hull/refit path. No production unlock, assembly, acquisition, fitting or firing of this weapon was observed. The prefix shows both pack gating and timer work; it does not rank full-route bottlenecks.

## Evidence and limits for #936

- Raw evidence is local and Git-ignored at `probe-runs/research-935/`; this commit does not carry it. It includes `BOUNDS.md`, `ROUTES.md`, `COMMANDS.md`, exact launch JSON and wire input/output, fixture/driver revisions, build logs, game logs, isolated saved profiles and syscall traces. `probe-runs/research-935/archive.sha256` indexes 413 files (manifest SHA-256 `a8eacabd1fc8fa6476f64c7df742722ef94736d2272fed7138606f8eb8baf56d`); compiler binaries are excluded, their hashes retained. `repository-inputs.sha256` binds code/content and build inputs. `verify.py` and `verify.log` cross-check state, receipts, ammo, endpoints and mute. The archive, inputs, and restored source verified.
- Single foreground driver and isolated game under syscall tracing/private namespaces, with `NOVA_MUTE=1` and private ALSA null from startup. No recorder, display (including Xvfb), service or second pilot. 44 traces, including one launcher refusal before game exec: all 43 game/fixture startups logged mute, zero socket `connect` calls and no host audio or display endpoint access (fixture absence checks returned `ENOENT`). Main checkout and normal Cargo cache; no production files changed.
- Match by seed/role and policy; do not aggregate the stopped and extended arms into a throughput estimate. The smallest next discriminating match is to complete the seed-6 Pirate return and bounty hand-in, then repeat with Military under a controlled approach. Record ammo, one modest repair, net cr and post-job price. For Railgun, instrument one complete pack-supply segment with a named recipe and a real restock or trade trip before choosing a timer or gathering change. Do not tune from these partial runs.
