# Stations for mods

A `Station` is a hull that never flies, authored once and parked by id. It
owns a [ship design](../ships/) for its hull, the services a docked ship may
use, a storage cap, the stock its hold opens with and the credits it trades
with. A [Station](../objects/#station) spawn names it and adds what differs
per spawn: where it sits, which side it is on, whether it is a derelict.

Stations are content like ships and sections. Create a new id to add a
station, or reuse a base id to rebuild the base waystation everywhere it is
parked.

This page is the field-by-field station reference. For general RON spelling
rules such as double parentheses, `Some(...)`, and asset schemes, see
[RON spelling rules](../reference/#how-ron-content-is-written).

## Why a station is its own kind

A station is not a ship with the thrusters left off. It has no pilot, it is
never ordered anywhere, and it keeps a store beside its own hold. Giving it
its own kind lets the lint refuse a station that could fly, lets a save
freeze it as a station, and keeps a ship's spawn fields (a controller, a
capability set) off it.

## The Station item

```ron
[
    Station((
        id: "my_outpost",
        name: "My Outpost",
        about: "A collar, a bridge and four plates. Dock to trade.",
        design: (
            hull: (
                sections: [
                    (
                        id: "collar",
                        position: (-1.0, 0.0, 0.0),
                        rotation: (0.0, 0.70710677, 0.0, 0.70710677),
                        source: Prototype(id: "docking_port_section"),
                    ),
                    (
                        id: "bridge",
                        position: (0.0, 1.0, 0.0),
                        rotation: (0.0, 0.0, 0.0, 1.0),
                        source: Prototype(id: "basic_controller_section"),
                    ),
                    // ... hull plates ...
                ],
                integrity: (collapse_threshold: Some(0.5)),
            ),
            services: [Trade, Storage],
            research: ["base/t1_core"],
            advancement: 0.0,
            storage_cap_g: 50000,
            stock: {"HullPlate": 4},
            credits: 1000,
            kept_port: "collar",
        ),
    )),
]
```

Every field is required. `id`, `name` and `about` name the catalog entry;
`design` holds the station.

| field | type | meaning |
|---|---|---|
| `id` | string | what a spawn names this design by. A mod reusing a base id REPLACES that station everywhere |
| `name` | string | the name a picker shows. A parked station is named by the scenario object that placed it |
| `about` | string | what this station is, for a reader |
| `design` | station | the station itself: the eight fields below. A spawn can also carry one inline, see [Spawning one](#spawning-one) |
| `hull` | design | the same fields a [ship design](../ships/#the-design) takes: `sections`, `integrity`, `presentation`. It must hold a `Docking` section and a `Controller` section and no `Thruster` section, and author `integrity.collapse_threshold`: the share of its hull a station collapses at, see below |
| `services` | list | what a docked ship may do here, from the closed set `Rebuild`, `Refit`, `Trade`, `Storage`, `Craft`, `Jobs`, `Roster`. At least one |
| `research` | list | the [research nodes](../research/) this station holds, each listed once: the root `base/t1_core` and every node a held one needs. The sections those nodes open are what it builds, and the `Station` recipes they open are what it crafts (see [Craft](#craft)) |
| `advancement` | number | the station's advancement, in [0, 1]. Its stock and credit refill read it; no craft gate does. A generated station takes its civilization's advancement; the base waystation is 0.25 |
| `storage_cap_g` | whole number | how many grams the station's storage takes. Above zero exactly when `services` lists `Storage` |
| `stock` | stock | what the hull's own hold opens with, in the [stock format](../objects/#inventory). It must fit the hull's hold (100 kg per hull section) and list no `Research` item |
| `credits` | whole number | the credits the station trades with at spawn |
| `kept_port` | string | the id of the hull's `Docking` section the station keeps for the player. No AI ship docks there, or where its hull would stand in that port's DOCK corridor, so the player always finds a way in. Lint refuses an id that names no `Docking` section |

The `Docking` section is what a ship docks to. The `Controller` section is
what levels the station, see below.

A docked ship trades with a living station that offers `Trade` as it trades
with a ship, and keeps items in the storage of one that offers `Storage` (see
[Trade and storage](#trade-and-storage)). `Craft` runs the `Station`
recipes for their fee (see [Craft](#craft)). `Rebuild` and `Refit` are in play
too (see [Rebuild](#rebuild), [Swap](#swap), [Add](#add), [Switch](#switch) and [Hire a worker](#hire-a-worker)). `Jobs` posts the
station's job board (see [Jobs](#jobs)); `Roster` is checked and carried, and
the Stations pane lists it as **Ships**.

## How a station behaves

A station is a dynamic body, never a fixed one. Gravity pulls it and a ram
shoves it, and a living station holds its post: the place its spawn gave it,
derived on its first physics tick from its position and `initial_velocity`
and kept across a freeze, a thaw and a world save. Moved off it, the station
rides back on gentle RCS and pushes every hull docked at it along. A dead
station keeps its post but nothing reads it: where a hit leaves it is where it
stays, and a docked player tows it freely.

| behaviour | rule |
|---|---|
| self-levelling | the `Controller` section parks its target attitude on the spawn rotation and drives the hull with torque alone. Spun by a hit, the hull comes to rest within `STATION_LEVEL_TOLERANCE_RAD` (0.03 rad, about 1.7 degrees) of that attitude. No main-drive thrust is ever applied: only a `Thruster` section writes thrust, and the lint refuses one |
| the post | a living station's RCS flies it back onto its post: toward the post at up to 5 m/s, slowing on a 1 m/s^2 curve, torque-free at each hull's centre of mass so the attitude hold and the dock joints see nothing. It idles inside 5 m of the post and 0.5 m/s of the post's motion, so a settled station spends nothing and its RCS magazine refills. A station under a scenario order, a dead station, a station you [control](#switch) and a hub whose docked ship holds the helm are left to whoever moves them |
| damage and collapse | a station takes damage, collapses and is destroyed as a ship is. At or below `collapse_threshold` of the pool it was built with (0.5 on every base station) it is peeled apart section by section and its root is destroyed, a dead station included. A sever counts: the pieces cut away leave its pool, so a cut that leaves the kept half at or below the threshold collapses it. A destroyed station drops its hold and the player's storage as cargo canisters, releases a docked ship and is gone for good: its cell's record no longer holds it |
| turning dead | a living station whose last turret or last `Controller` section is lost (an unarmed station: its last `Controller`) turns into a dead station on the spot: services stop, it goes Neutral and lootable, its sections other than structure and docking ports switch off, and a docked player gets the helm. Hold and storage stay. See [Dead stations](#dead-stations) |
| the guns | a living station is AI-driven. Its turrets aim, its point defense covers it, and it answers fire; with no thruster the AI never moves it. An `Enemy` or `Player` station fires on hostile sides; a `Neutral` one only answers a ship that has dealt it 30 hit points in quick succession, so a scrape or a stray round does not provoke it. Primary fire holds while a ship is docked, and point defense never fires through the docked hull |
| the PDC reserve | a station's PDC turrets reload only from its private reserve of 10,000 rounds, never from its hold, so selling out its `PdcRound` stock never disarms it and an empty reserve never falls back to the hold. A station spawns with it full. A living station refills it at 10,000 rounds per 1,800 s of play, live and on a thaw for the time it stood frozen; a dead or neutralized one never does. Its other weapons draw on the hold as a ship's do. The frozen record and the save carry it; a Load refuses a reserve above 10,000 rounds or a part-round outside [0, 1) |
| severed pieces | a piece cut off a station leaves at the separation speed while the station keeps its own velocity, so a cut never puts a station on a new orbit |
| orbit | a station spawned in a planet's well rides a circular orbit: its `initial_velocity` is `sqrt(mass / r)` on the tangent of its radial with +Y (with +X when the radial is near +Y), in engine units, the speed the gravity pull integrates. The generator sets it. Its post is that orbit - the well's centre, the radius and the plane - and the station holds the ring against the kick and against the integrator (the pull is held constant over each physics step, so an unheld orbit widens a little every step) |
| the post rule | the post is the one a station's authored motion defines, or the scenario fails at lint and the spawn panics: in the well that pulls on it hardest (the rule the force layer applies to a body with no well yet) the velocity is the circular speed on the tangent within `STATION_POST_CIRCULAR_TOLERANCE` (5 percent) in magnitude and radial component; out of every well it is `(0.0, 0.0, 0.0)`. A station at rest in a well would fall, and a station drifting in flat space would never stand anywhere |

The proofs are `system_station_body` (a nudged station in a void) and
`system_station_orbit` (a generated yard: a hit that damages it without
collapsing it, a shove and three orbits of a small planet).

## Docking at a station

A ship docks with a station through its `Docking` section as it docks with a
ship: a free port on each hull, inside the capture envelope, and `DOCK`. What
differs is who the station lets in and who flies the pair.

| rule | what happens |
|---|---|
| admission | a living station reads its `allegiance`: `Enemy` refuses every dock, and any side refuses a ship it is hostile to (a `Player` station and an Enemy-flagged ship, or a station answering that ship's fire). A generated station's side is its civilization's [stance](#civilization-stances) to you, so an Enemy civilization's stations refuse you. No station reads the hold of the ship that asks. A derelict admits whatever its side; it is a hull to loot. A station you [own](#buy-the-station) admits you whatever your side |
| the refusal | while the travel lock is on a station that refuses, the HUD posts a notice (`<NAME> REFUSES DOCKING`, with the station object's `name`) once; the DOCK chip draws dim in its slot, and `DOCK` builds nothing |
| one ship per port | a ship holds one connection; a station holds one per docking port. A ship docks while any port is free; once every port is held the next ship meets `<NAME> DOCK OCCUPIED` until one lets go. The station and every ship docked at it move as one body |
| a living station's helm | the station owns the helm of everything docked at it. `HELM` is refused, the HUD speed chip shows a quiet `DK`, and each docked ship's drive, RCS and maneuvers are held. The station has no thruster, so the assembly never moves; its bridge holds it level on the station's parked attitude. A station you [control](#switch) moves the assembly with its RCS |
| a dead station's helm | the docked player holds the helm from the capture, as after `HELM` on a ship, because the dead station's bridge is inactive (derelict or neutralized alike), and gets it the moment a living station it is docked to turns dead. The player's burn tows the station and every ship docked at it |
| losing the port | a docking port destroyed while a ship is docked to it releases the dock |
| leaving | `DOCK` again, from the ship, as always |

The proof is `system_station_docking`: a living station holds the helm under
a held burn, a dead station hands it over, and an Enemy station refuses -
the HUD notice shows the refusal and the DOCK chip draws dim.

## Trade and storage

A ship docked to a living station uses the station from the Inventory pane.
Every service below reads one gate: the partner is the docked station, it is
not a derelict, and its `services` list the service.

| rule | what happens |
|---|---|
| trade | with `Trade`, the Inventory pane's Target select offers the station's market: its hold, with Buy and Sell against both purses. A station a scenario places deals at the item's reference `ask_cr` and `bid_cr`; a generated one at its computed price, see [Price tables](../prices/). No market deals in a `CraftOnly` item. Without `Trade`, the select offers no market |
| a lawful market | the seed draws half the civilizations of a generated world lawful. The market of a living generated station of a lawful civilization does not deal in an item of category `Contraband`: Buy and Sell are disabled and the item shows no price, the station stocks none, and a visiting trader trades none there and posts no job for it. Storage takes the item. A station a scenario places, a derelict and a station you own are never lawful |
| storage | with `Storage`, the Target select offers **Storage**: the station's storage and its used mass against `storage_cap_g`. **Give** stores an item, **Take** withdraws one. No credits move |
| one store | a station keeps one storage, for the player alone. Nothing else stores or takes from it |
| refusals | a move that does not fit, storage full for a Give or hold full for a Take, disables the verb and shows the weight red, as the room left over the weight |
| persistence | the storage freezes with the station when its cell retires, thaws with it, and is in the world save; a save checks it against `storage_cap_g`. A destroyed station drops it as cargo canisters with its hold. A Take all or a strip at a dead station takes it |
| events | `OnTraded` for a trade; `OnStored` and `OnWithdrawn` for a store or withdraw, the station as `id` and the player as `other_id`, see [Hold events](../events/#hold-events) |
| a derelict | a dead station offers no service. Its hold is loot: Take and Give, as for a derelict ship. Your storage there is loot too: the **Storage** target is hidden, and Take all and Strip take it after the hold, what fits for a Take all and whole or nothing for a strip. Strip refuses at your own dead station and while a ship you own is parked there |

The proof is `system_station_storage`: on a generated world, the player docks
at a living waystation, buys, sells and stores through the pane, leaves until
the station's cell retires, comes back, withdraws the same stacks, meets the
over-cap refusal, and finds the storage in the leave save and after a Load.

## Craft

A ship runs recipes from the **Craft** view of the TAB interface's Inventory
pane. A recipe is content, see [Content files](../mod-files/#recipes). A
`Ship` recipe runs anywhere, in flight too. A `Station` recipe runs only while
the ship is docked to a living station whose `services` list `Craft` and whose
`research` holds the node that opens the recipe, and pays that station its fee
a batch. A station you own crafts by its own `research` the same way. A station recipe takes ore or a material; a `Ship` recipe is
`T1` and takes no `Raw` item, so ore always refines at a station. The Craft
view lists only the recipes that run there, and its head chip reads `STATION
T1` to `STATION T3`, the highest tier the docked station's research opens, or
`SHIP`. A station recipe its research does not open, or any station recipe
undocked, is not listed. The Production slot select lists the recipes the station's research
does not open the same way, after the live ones, and they cannot be picked.

| base node | opens | base station recipes | base fee a batch |
|---|---|---|---|
| `base/t1_core` | `T1` | `IronPlate`, `Graphite`, `Water`, `Ceramic`, `Silicon` | 2 cr |
| `base/t2_metallurgy` | `T2` | `Steel`, `ArmorPlate`, `AdvancedResearchPack` | 8 cr |
| `base/torpedoes` | | `Torpedo` | 8 cr |
| `base/t3_composites` | `T3` | `CarbonFibre`, `Composite`, `ExpertResearchPack` | 20 cr |
| `base/railgun` | | `RailSlug` | 20 cr |

The base game authors 21 recipes. Its ten ship recipes assemble `Frame`,
`Panel`, `Mechanism`, `Circuit`, `Nozzle` and `Capacitor` from materials, and
`HullPlate`, `PdcRound`, `RepairKit` and `Medkit` for field supply. See
[Crafting](../../wiki/crafting/#recipes) for every recipe.

A generated station stocks every `Material` and `Parts` item that a `Ship`
recipe, or a `Station` recipe its research opens, makes, at least one of each,
so a `Craft` there can buy a short input. A `T1` station sells `IronPlate` and
no `Steel`.

| rule | what happens |
|---|---|
| a Craft | the pane plans the chain and checks, in this order: batches outside 1 to 999, a `Station` recipe not docked at a Craft station whose research opens it, an input no stock, recipe or market covers, too few credits for the fees and the buys. A refused Craft is disabled. A Craft takes every input and pays every fee and buy at once |
| sources | each input comes first from the ship's hold, the docked station's Storage, the hold of a docked station you own and own ships docked there, in that order; then from the one recipe that makes it where the ship is, queued first; then bought from the docked market at its quote. The chain holds one step per recipe, so one torpedo from ore at a station that holds `base/torpedoes` is 10 steps |
| the queue | any number of steps a ship. It runs on the game clock, so it stands still while the TAB interface or the menu is open. Only the front step runs. The flight HUD shows `CRAFT <output> <share>%` |
| a batch | at the end of each batch the step turns its held inputs into its output. The output feeds the step that asked for it; the rest enters the hold. A batch whose output does not fit the hold waits at its end |
| a Station step | it waits while the ship is not docked at a Craft station whose research opens it |
| a cancel | Cancel on a step the player asked for removes it and the steps that feed it, keeps finished batches and refunds the items they hold, not the fees or the buys |
| hold use | inputs that running repair jobs hold back are not counted |
| events | a fee raises one `OnCreditsChanged` per party with `cause: Craft`, see [Hold events](../events/#hold-events) |
| a saved world | the queue is saved with the ship and resumes on load. A save whose queue names a recipe the catalog lacks or holds counts no session wrote is refused on open |

The proofs are `system_ship_craft`, where a `Ship` recipe crafts in flight and
a `Station` recipe is refused undocked and its step waits, and the
`craft_sandbox` walk, where one Craft queues a repair kit's chain.

## Rebuild

A ship docked to a living station that offers `Rebuild` can rebuild a section
it lost. The Hull pane lists each lost section under its old code (`PDC-1`)
with a price or the reason it cannot be built. A lost section is one the
ship's design places and the ship no longer has. A station crafts only the
sections its `research` opens, whatever its hold carries: a generated station
holds every `Always` node its advancement reaches and a seeded half of the
`Drawn` ones, and the base waystation holds the `T2` spine. Every station
holds the root, so any station rebuilds a start hull's parts.

| rule | what happens |
|---|---|
| the gate | docked to a living station whose `services` list `Rebuild`. A dead station and a ship offer no rebuild |
| the recipe | the section's [build recipe](../sections/#build-recipe): its `credits` plus every part |
| parts | taken from the ship's hold first; the rest are bought from the station's stock at ask |
| credits | the ship pays the recipe's `credits` plus the bought parts. The station receives all of it |
| refusals | in this order: no `Rebuild` service, the station does not build the section, section not lost, no live section to attach to where the design places it, a part neither hold can cover, too few credits |
| the result | the section spawns where the design places it, at full health, with the key binding it had when it was lost |
| events | `OnRebuilt` and one `OnCreditsChanged` per party with `cause: Rebuild`, see [Hold events](../events/#hold-events) |

Undocked, a ship rebuilds a lost section in the field instead. A field
rebuild needs no station and no credits: it is a timed job that takes the
recipe's parts from the ship's hold alone when its time is up, 5 s of game
time per part and at least 20 s. It refuses a section that is not lost, one
with no live section to attach to, and a part the hold does not carry free of
other jobs, and checks the same again at its end. It fires `OnRebuilt` with a
price of 0 and no `OnCreditsChanged`. The proof is the scenario test
`a_field_rebuild_restores_a_lost_docking_port_and_takes_the_recipe_parts`, and
`field_repair_sandbox` plays it by hand.

A section code reads the ship's design, not its live sections, so a lost
section keeps its code and a rebuilt one gets it back. A key binding the
player set on a section is kept when the section is lost and across a save.

The proof is `system_station_rebuild`: a ship loses a rebound PDC, docks,
rebuilds it from hold and bought parts, and keeps it with its binding across
a freeze and thaw.

## Swap

A ship docked to a living station that offers `Refit` can swap a live
section for another part of the same family. Select the section in the Hull
pane: the panel lists each part it can take, with a price or the reason it
cannot be paid.

| rule | what happens |
|---|---|
| the gate | docked to a living station whose `services` list `Refit`. A dead station and a ship offer no swap |
| the family | the same kind of section (a turret for a turret) that fills the same cells, read from its `collider`, and not the part the section already is. Parts marked `hide_in_editor`, or that the station does not build, are not offered |
| the recipe | the new part's [build recipe](../sections/#build-recipe): its `credits` plus every part, paid as a rebuild pays it |
| the old part | it is removed. Nothing is refunded |
| the build checks | the ship the swap leaves must still join into one ship, keep every firing and exhaust lane clear, and keep enough thrust and flight computers for its mass. A swap is refused only for a check it breaks, not for one the ship already failed |
| refusals | in this order: not docked, no `Refit` service, the station does not build the part, another kind of section, another size, the part the section already is, a part neither hold can cover, too few credits, a build check |
| the result | the new part spawns where the old one stood, at full health, under the same code and with the old part's key binding. The ship keeps the new part across a save |
| events | `OnSwapped` and one `OnCreditsChanged` per party with `cause: Swap`, see [Hold events](../events/#hold-events) |

The proof is `system_station_swap`: a ship docks, a thruster swap for a PDC is
refused, a damaged and rebound PDC is swapped for the twin kinetic PDC, and
the new part keeps its binding and its health across a freeze and thaw.

## Add

A ship docked to a living station that offers `Refit` can add a part at a
free attachment point. A free point is any socket of a live section that no
section of the ship's design mates, so every hull has them and no content
marks them. Select the section in the Hull pane: the panel shows its free
points as buttons, the first one chosen, and lists each part that fits at the
chosen point with a price or the reason it cannot be added.

| rule | what happens |
|---|---|
| the gate | docked to a living station whose `services` list `Refit` |
| the point | a socket no design section mates. A lost section's socket stays reserved for its rebuild |
| the fit | the part mates the point with the socket that keeps it as drawn, and must not overlap a section it does not mate. Parts marked `hide_in_editor` are not offered. The catalogue lists a part the station does not build, or that neither hold can cover, dimmed and with Place off |
| the recipe | the part's [build recipe](../sections/#build-recipe), paid as a rebuild pays it |
| the build checks | the ship the add leaves must still join into one ship, keep every firing and exhaust lane clear, and keep enough thrust and flight computers for its mass. Only a check the add breaks refuses it |
| the binding | the key of the first live section of its kind that has one. With none, a weapon takes an empty binding to set with Rebind and a thruster none. A mining emitter takes the first free key of `V`, `B`, `N`, `C`, refused when all are held |
| refusals | in this order: not docked, no `Refit` service, the station does not build the part, a taken point, a part with no socket, an overlap, a build check, no free mining key, a part neither hold can cover, too few credits |
| the result | the part spawns at full health under the next code of its kind. The ship keeps it across a save |
| events | `OnAdded` and one `OnCreditsChanged` per party with `cause: Add`, see [Hold events](../events/#hold-events) |

The proof is `system_station_add`: an add at a taken socket is refused, a
kinetic PDC is added to a base hull through the pane and to a generated hull,
and each keeps its binding and its health across a freeze and thaw.

## Switch

<!-- Rule and move: crates/nova_scenario/src/objects/switch.rs
     (`plan_switch`, `SwitchTargets`, `FlownTermsType`, `switch_control`);
     parked hulls: crates/nova_ship/src/sections/parked_hull.rs. -->

No station sells a ship. A [hire](#hire-a-worker) is the one way a ship
joins your fleet, and a Switch is the one way you control another hull. The
player controls one hull at a time, ship or station. A Switch moves that
control, whole, to another hull of yours, and the hull left keeps none of
it. It shows in the Ships pane detail of a ship and the Stations pane detail
of a station. No `services` entry is needed.

| rule | what happens |
|---|---|
| the target | yours: a ship you own (in the fleet, parked at a station, or a worker of one of your stations), a ship you hire, or a living station you own |
| together | the two hulls are docked to each other, a station being the hub of every dock at it, or both are docked at one station |
| refusals | in this order: the hull you control, not yours, dead, apart (not together), and a full fleet when the ship left would need a fleet slot |
| the hull you take | it gets the player's control, side and capabilities, and the start-role keys for its sections: turrets the trigger, railguns `R`, torpedoes `F`, mining emitters `V` then `B`, `N`, `C`. No old binding carries over. Your escorts follow it |
| a station you take | you turn it and move it with RCS at the ship rate and fire its guns. It refits at itself, from its own hold and balance, and a Thruster is refused. Undock does nothing |
| the hull you leave | a station gets its AI back and holds a fixed post where it stands. A station's worker flies its run again. A fleet ship goes back to its fleet slot and follows you, under its hire if it has one. A ship you own parks where it lies at the station it is docked at, or joins the fleet when it is docked to the ship you take |
| a parked hull | inert: nobody flies it, it is Neutral, every capability is off, and it cannot be looted. It freezes, thaws and despawns with its station. A Switch to it takes it off the station's parked list |
| what stays | each hull keeps its id, its name, its hold and its balance. A Switch moves no credits, parts or ships, and fires no `OnCreditsChanged` |
| the result | a save keeps the hull you control, the fleet and the parked hulls across a Load |

The proofs are `crates/nova_scenario/src/tests/station_switch.rs`: a Switch
onto a station moves the control and leaves the ship no input, RCS moves the
controlled station at the ship rate, a station left holds a fixed post, a
worker left takes up its job, and a ship left docked to its target joins the
fleet. The refusal order is proved in `switch.rs`.

## Hire a worker

A living station that a generated world places offers its own workers for
hire: the miners, traders and patrols on its roster that are free right
now. A worker is free while it is not in your fleet, its hold and balance
are empty, and it is docked at the station or flies no order within 8 km of
it. A miner at its rock or a trader with a load is not free. A station a
scenario places keeps no workers, and a station you own offers none: its
workers are yours. The Ships pane lists them at the end of its table, with
Job `For hire` and the shift fee under Fee. A picked one shows **Hire** with
the fee per shift, the shift, **Repeat** and an **Info** button that shows
the hull in the Hull pane, read-only. Hire is hidden at a station with no
`Refit`, greyed behind an `ALLIES ONLY` or `FLEET FULL` tag, and greyed with
the fee red while the balance is short.

| rule | what happens |
|---|---|
| the gate | docked to a living station whose `services` list `Refit`, that has a free worker, and that flies your side: an Ally civilization's station, see [Civilization stances](#civilization-stances) |
| hire | one shift's job fee: `fee_share_per_run` times the hull's price, for `patrol_shift_seconds` of play, see [Prices](../prices/#the-pricetable-item). The ship pays it to no one. The worker stays on the station's roster |
| Repeat | a hired escort's Ships pane detail shows **Repeat** and **Dismiss**. With Repeat on, each shift's end pays the next fee from your ship; a short balance ends the hire. With Repeat off the hire ends with its shift. Dismiss ends it at once. A hire that ends sends the worker back to its run |
| the fleet | two slots, starboard then port. A third escort is refused |
| refusals | in this order: not docked, no `Refit` service, not an ally, a full fleet, too few credits |
| the result | the worker joins your fleet where it stood, under its own name and id. It flies on its own drive to its place off your side and behind your travel, matches your speed, holds where it is while you stop, and fights what attacks you |
| sectors and saves | an escort flies with you across sectors and the world save keeps it in your fleet, a hired one with its shift. A neutralized escort leaves the fleet and stays in its sector as a wreck |
| events | a hire, and each next shift, `OnEscortHired` and one `OnCreditsChanged` for your ship with `cause: EscortHire`, see [Hold events](../events/#hold-events) |

The proofs are `system_station_workers`, in a void: a hire, a Repeat shift,
the hire's end and a station buy with a worker hired; and
`system_station_hire`: on a New Game, the player hires two of a station's
workers through the pane, crosses sectors with them, sees them fly formation
through a turn and finds them beside the ship after a save and a Load; a
killed escort is gone from the fleet after the next save and Load. The
playable `station_workers_sandbox` lets you try each deal.

## Buy the station

A living station that a generated world places is for sale to the ship docked
with it. The Stations pane shows it on the docked station's row: its price
and a **Buy station** button, greyed while refused: behind an `ALLIES ONLY`
tag for a station that sells to allies only, with the price red while the
balance is short. A station a
scenario places and a derelict are not for sale.

| rule | what happens |
|---|---|
| the gate | docked to a living station a generated world placed, whose civilization is your Ally, see [Civilization stances](#civilization-stances). No `services` entry is needed |
| the price | twice what the station is worth at ask: every live section's [build recipe](../sections/#build-recipe), every stack of its hold at the item's ask, rounded up per lot, and its credits. Your storage there is already yours and is not priced |
| the credits | the ship pays the price to the civilization. The station keeps its own credits, stock and services |
| refusals | in this order: not docked, not for sale, already yours, not an ally, too few credits |
| what becomes yours | the station leaves its civilization: it takes the Player side, so its guns fire on your foes, and it is named `Owned station` until you rename it; it keeps its name when it dies. It admits you whatever your side. Its hold is yours: a trade with it is free on both sides, and a station recipe crafted there pays no fee. Storage withdraw stays free. Its other services still price at ask. Its credits move only by a transfer, see [Owned station books](#owned-station-books) |
| what stays | the station keeps its stock, credits and services. It opens its books with its market's target as its Trade targets |
| its workers | every worker of the station joins its books with Repeat on, takes your side and leaves its civilization's market. A worker of it you hired stays in your fleet as your own ship, with no fee |
| its civilization | a job handed in there earns its old civilization no merit, and taking it out is no offence. Its job board posts, renews and refreshes as any living station's does |
| the Map | the chart holds it as yours: its Map detail wears the `Owned` tag and its **Open in** rows offer **Station** |
| sectors and saves | the station stays yours, on your side and under its new name, when its sector retires and thaws, and the world save keeps it so |
| events | `OnStationBought` and one `OnCreditsChanged` for your ship with `cause: StationBuy`, see [Hold events](../events/#hold-events) |

The proof is `system_station_own`: on a New Game, the player docks at an
Ally civilization's generated station, buys it through the pane and sees it take the
Player side and the owned name, leaves its sector and comes back, saves and
Loads, and finds it still the player's, on the chart and the Map too. An
Enemy-flagged ship, which its Player side would refuse, is admitted.

## Owned station books

A station you own keeps books: a ledger saved with the world. While the
station is live its line settles each frame, so each batch lands when its
recipe's duration ends. A frozen station's books settle when they are read
and when its sector thaws, in whole `stations.settle_step_seconds` steps; a
part step waits for the next settle. Over the same stretch from the same
hold both make the same batches. See [Prices](../prices/#the-pricetable-item) for every number below.

| rule | what happens |
|---|---|
| opening | the books open when the station turns yours, at the play clock, with a target list of its market's targets plus each other item it holds at 0, no recipe on its line and every worker it kept, Repeat on |
| stock | the station does not restock and gains no credits on a thaw. Its stock and balance move only by its line, its workers and you |
| production | each production slot runs one station recipe, or none, one batch at a time from the hold, for free, picked on the **Production** pane. The books open with one slot; more are bought. While the hold lacks the inputs or the output room a slot waits; idle time is not banked. A new pick starts its batch from zero. A slot's batch time follows the station's `CraftTime` and `AmmoTime` bonuses |
| research | one research queue, after production on the same stretch. The head runs one unit at a time on its own clock from the hold; a unit takes its packs when it ends, and while the hold is short of them the clock banks nothing. A done node joins the station's research. Units stay per node through a Cancel or a move. See [Research for mods](../research/) |
| keep | a target list: a count per item on it, from the opening. A trader loads what the hold holds over the target and, at its market, buys the shortfall under it with the station's credits. A target of 0 sells all of it. An item off the list is never sold or bought; the player takes an item off in the Ships pane's Trade targets |
| workers | only a worker the books name flies for an owned station. Each run costs `fee_share_per_run` times the worker's hull price, paid from the station's balance when the run starts. A short balance holds the worker docked until the balance covers the fee. With Repeat off a worker stops after one run. There are no wages and no debt |
| frozen | while the sector is frozen, the books count each worker's runs by a timetable: a miner's two legs at `worker_cruise_mps`, `mine_seconds` and `unload_seconds`, a trader's two legs and a stay at each end, a patrol's shift. A miner brings each load home; a trader sells the surplus at the market it last used and buys the keep shortfall there |
| thaw | a run still in flight at the thaw ends at once with its yield, and the worker flies live from there |
| transfer | you move credits between your ship and the station from anywhere, in either direction, with the Stations pane's **In** and **Out**, by a typed amount; **Max** fills it to the larger balance. A transfer larger than the paying balance is refused whole |
| assign | an owned ship in your fleet joins the station's books from its Ships pane detail, on a Mine, Trade or Patrol run with Repeat off. The station pays one run's fee at once; a short balance refuses it. A Mine or Patrol run copies its route from a worker already on that run |
| reading | opening the Stations pane, or picking another row in it, settles every owned station's books, frozen ones too |
| loss | a destroyed station closes its books; a destroyed worker leaves them |

The proofs are `system_station_ledger_fee`, `system_station_ledger_keep`,
`system_station_workers` for the opening, `system_ships_stations` for the
transfer and production edits from the Stations pane and the assign from the
Ships pane, and the playable
`owned_station_ledger_sandbox` and `ships_stations_sandbox`.

## Spawning one

A scenario parks a station with a [Station](../objects/#station) object.
Its `design` names a catalog station with `Prototype(id)`:

```ron
SpawnScenarioObject((
    base: (id: "outpost", name: "OUTPOST", position: (0.0, 0.0, -1500.0), rotation: (0.0, 0.0, 0.0, 1.0)),
    kind: Station((
        design: Prototype("my_outpost"),
        allegiance: Neutral,
        derelict: false,
        initial_velocity: (0.0, 0.0, 0.0),
    )),
)),
```

Or it carries a one-off station whole with `Inline((hull: .., services: ..,
storage_cap_g: .., stock: .., credits: ..))`, the fields of `design` above.
The lint checks an inline station as it checks a `Station` item. A station
spawn takes no section patches.

The editor writes the same pair. A ship marked **Station** in its
inspector saves as a `Station` item under the ship's node id and a `Station`
object that spawns it. The editor writes the hull and its side and fills the
rest: the four services, a 100 kg storage cap, 5000 credits, and the base
waystation's hull plates, rations and salvaged parts cut to fit the hull's
hold. Driver **None** saves `derelict: true`. The content lint checks the
saved station like any other.

## Overlay and lint

Overlay is last-wins by id, as for every content kind: a mod that defines a
`Station` with a base id replaces it whole.

The static lint and the load gate both refuse a station that:

- names a section prototype no loaded content declares, or gives two
  sections one id, or a reserved id;
- has no `Docking` section (nothing could dock with it);
- has any `Thruster` section (a station never flies);
- has no `Controller` section (nothing would hold its attitude);
- authors no `integrity.collapse_threshold`, or one outside `0..=1` (a
  station states the share it collapses at);
- lists no service;
- has a `research` entry that no loaded node declares or that repeats, lacks
  the root `base/t1_core`, or holds a node without one it needs;
- lists `Storage` with `storage_cap_g: 0`, or sets `storage_cap_g` above zero
  without `Storage`;
- seeds its `stock` with an unknown item, or more than the hull's hold takes.

A service listed twice is a warning. A spawn naming a station id no loaded
content declares is an error, like an unknown ship design.

## Generated-world stations

The open world places stations itself. Every civilization keeps its stations
at the clusters nearest its centroid: a living one keeps one, plus one per
half of its advancement (one to three), and an extinct one left exactly one.
A cluster holds at most one station; when two civilizations want one, the
nearer centroid keeps it. The choice is a function of the world seed and the
civilization alone, so a cluster holds the same station from every cell and
in any visit order.

Where it stands follows the cluster. In a cluster with a planetoid the
station rides a circular orbit around one world, at that world's radius plus
the 500 m clearance margin plus the station's own clearance, with the orbit
velocity the [behaviour table](#how-a-station-behaves) names. In a cluster
without one it stands at rest beside one of the cluster's rocks, 500 m
clear of it, on the anchor-facing side when that side is free. A station is
never placed inside another body, never across a cell face, and never
where its cluster placed no rock or planetoid in its cell.

The generator builds every station from the loaded parts; no catalog
station is placed. Each civilization draws one archetype, with an even
chance each, and builds one design from it at its advancement `a`. All of
its stations share that design, so a cluster shows the same station from
every cell.

| archetype | shape | style |
|---|---|---|
| ring | a solid hub, one to three rings round it and four spokes, eight from `a` 0.5 | `station` |
| spire | two to five solid decks on columns, with wings: struts below `a` 0.5, solar panels from it | `armoured` |
| yard | a spine between two end blocks, with rows of arms: struts below `a` 0.5, solar panels from it | `industrial` |

| what | at `a` 0 | at `a` 1 |
|---|---|---|
| core clearance radius, at most | 100 m | 300 m |
| clearance radius with the port arms, at most | 166 m | 1514 m |
| docking ports, `4 + floor(6a)` | 4 | 10 |
| turrets, `4 + floor(12a)` | 4 | 16 |
| storage cap | 1 t | 4 t |
| credits | 10000 | 40000 |
| opening stock, share of the hold, at least | 4% | 8% |
| parts floor | one recipe of each built part | one recipe of each built part |

Every port holds a ship at once: the largest hull the station's
civilization sends, docked broadside at any port, stands clear of every
other port's DOCK corridor. That hull's swept radius about its port grows
from 145 m at `a` 0 to 664 m at `a` 1, wider than the core, so each port
opens level at the tip of its own arm. A mast runs up and down through the
core, and on each level of it up to four arms run out along the level
axes, one each, to a block that backs the port. Each port's face stands
past the core and 10 m past the swept radius from the mast. Levels stand
two swept radii and 10 m apart, as few as hold the ports: one at `a` 0,
three at `a` 1. One port is the kept port. Every port also opens only where
nothing of the station, no rim, deck, turret or hull plate, stands in that
hull's way in: no port sits in a recess. A layout that breaks either rule
is drawn again.

Every generated station offers Rebuild, Refit, Trade, Storage, Jobs and
Craft. Its stock is half goods and half parts: the recipe parts of every
section its civilization builds, and every `Material` and `Parts` item that a
`Ship` recipe, or a `Station` recipe its research set opens, makes. It builds the sections and crafts the
`Station` recipes its research set opens: every `Always` node whose threshold its advancement reaches, and
each `Drawn` one with chance 0.5 keyed to the civilization and the node id,
when every node it needs is held. The parts hold at least one
recipe of every section it builds: for each item, the largest count any one
of those recipes asks, so the Catalogue can sell every part it lists from the
station's own stock. Each of those made items has at least one unit. Its goods are hull
plates, medkits, rations, salvaged parts and ammunition, by fixed weights. They hold
ammunition only for the reloading weapons its civilization knows
(`PdcRound`, `RailSlug`, `Torpedo`): at least 4,000 `PdcRound` when one of
those weapons reloads from it, and at least one unit of each other such
item. It draws the parts its civilization knows at its advancement, by draw
weight, those within 0.25 below its advancement first, and carries
flight computers for its mass, as a generated ship does. A dead station keeps the same stock
and credits as loot. A living generated station whose balance stands under its spawn
credits regains them on a thaw by the [restock rule](../prices/#how-a-trader-restocks): the spawn
credits per `recovery_seconds` of the play time it stood frozen, never past
them. A balance over them is left alone, and a station the player owns
regains none. A station a scenario places regains none either: only a
generated station's spawn credits follow from its advancement.

The open world refuses to arm when no loaded style authors an archetype's
style, or when no station hull, flight computer, docking port or turret part
is open at advancement 0. A station that no layout fits fails its sector
with the seed, civilization, archetype, advancement and failed constraint.
A station whose opening stock, PDC floor included, weighs more than its
hull holds fails its sector with a `station_stock` fault.
`block_waystation` is for scenarios; the generator never places it. A
mod's `Station` items are for its scenarios too.

A generated station spawns with a typed generated id and no scenario
address, freezes as a station record when its cell retires, and thaws from
that record: what a docked ship bought or stored is kept for the session,
and across a save on the desktop build.

## Civilization stances

Every living civilization holds one stance toward the player, `Ally`,
`Neutral` or `Enemy`, and one toward each living neighbour. Never a number.
The world seed draws both; the player's deeds move the first. A generated
station or ship flies its civilization's stance as its side (`Ally` is the
`Player` side), so [admission](#docking-at-a-station), the AI and the HUD
read the side alone.

| rule | what happens |
|---|---|
| the seed | each civilization's stance to the player is an even draw of `Enemy`, `Ally` or `Neutral`, the same for every start role. Two living civilizations whose centroids lie under 340 km apart are neighbours; their edge is drawn `Ally` / `Neutral` / `Enemy` at 25 / 50 / 25, and a civilization with no `Enemy` edge designates one neighbour its rival, so every neighbourhood holds a rival |
| an offence | neutralizing an intact generated hull or station of a civilization, your ship or a fleet escort dealing the last hit no more than 30 s before it goes dead. A hull you hit and left, taken out later by something else, is no offence. Three offences inside 3600 s of play step the civilization one down; the first two are a grace count, and an offence older than the window is forgotten |
| a merit | handing in a job one of its stations posted. Three merits step it one up |
| propagation | a step DOWN an offence makes reaches the civilization's living neighbours once, by their edge: an `Ally` edge follows one step down, an `Enemy` edge warms one step up, a `Neutral` edge moves nothing. Nothing reaches a neighbour's neighbour, and a merit, a Ceasefire or the decay moves the one civilization alone |
| a provocation | your fire or ram on a `Neutral` or `Ally` hull past its patience (30 hit points in quick succession, the same tally that makes a Neutral ship answer) makes its whole civilization read `Enemy` for 900 s of play; a later provocation restarts the window |
| what the side does | an `Enemy` civilization's stations refuse your dock and its ships fight you; only an `Ally` civilization's station [sells itself](#buy-the-station) or [hires out its workers](#hire-a-worker); a `Neutral` one trades and posts jobs |
| ceasefire | an `Enemy` picked on the [Factions](../../wiki/interface/#factions) pane shows its **Ceasefire** price and the charted stations that take it: each living station of a neighbour of it that does not stand `Enemy` to you. **Ceasefire** works only while docked at one: 1,000 cr at advancement 0 up to 10,000 cr at 1, so a backwater asks about 1,090 cr. Buying it returns that civilization to `Neutral`, clears its offences and provocation, and moves no neighbour. The price goes to the station |
| decay | a civilization your deeds made `Enemy` returns to `Neutral` after 7200 s of play with no new offence; a seeded `Enemy` never decays |
| merchandise | a station you own, an escort in your fleet and a neutralized hull keep their side: a bought station flies yours, a dead hull is loot |
| arrival | a generated crew holds fire for 8 s after its cell streams in, whatever its side, so a civilization you turned `Enemy` arrives with the grace a seeded `Enemy` gets; a `Neutral` or `Ally` crew provoked inside that window answers once it passes |
| the charter | the base `pirate` role's goal counts every ship you neutralize, on any side; only a civilization's generated hull is also an offence, so a raider a job put in the world counts and moves no stance; a station is an offence and no hull taken, see [Start roles](../start-roles/#the-goal) |
| sectors and saves | the stances live on your save, not the station: an offence counts across a retire, a thaw and a Load, and a Load restores the table on its arming frame. A table stamped ahead of the saved play clock refuses the Load |
| events | a Ceasefire fires one `OnCreditsChanged` per party with `cause: Ceasefire`, see [Hold events](../events/#hold-events) |

<div class="widget" data-widget="stance-ledger">
<p>Take three neighbours: A Ally to you, B on an Ally edge to A, and C on an Enemy edge to both and Enemy by its seed. Neutralize three A hulls inside an hour: A steps to Neutral, B follows to Neutral and C warms to Neutral, and B's own step reaches nobody. Three more and A and B stand Enemy by your deeds; two hours of play with no new offence thaw both to Neutral. Hand in three jobs at a station and only its civilization steps up. A provocation makes a civilization read Enemy for 15 minutes without moving its table stance. A seeded Enemy never thaws; a Ceasefire returns it to Neutral and moves no neighbour.</p>
</div>

The proof is `system_civilization_stance`: on a New Game as the pirate, the
player docks at a civilization's station, neutralizes three of its other
hulls, sees the station refuse the dock and the charter count the three
hulls, finds its rival warmed to `Ally` with every hull on the Player
side, reads the stances back from the leave save and after a Load with a
remote civilization untouched, and docks again once the Enemy decayed.

## Dead stations

An extinct civilization's station is the SAME design spawned dead: its
`Station` spawn carries `derelict: true`, so its hull spawns inactive and
lootable, with `DerelictShipMarker` and `LootableShipMarker`, and no service
is offered on it. There is no second catalogue entry for a dead station; the
strip is the spawn flag, the same one a scenario's own `Station` object
sets. A dead station keeps the Neutral side, and admits a dock on any side:
see [Docking at a station](#docking-at-a-station).

A living station fought down to its last turret or last flight computer
turns into the same dead station in place (see the
[behaviour table](#how-a-station-behaves)), and freezes, thaws and saves as
one.

## Jobs

<!-- Board and postings: crates/nova_gameplay/src/jobs.rs (`station_job_offers`, `JobPostings`). Renewal: crates/nova_world_base/src/jobs.rs. -->

A living station that offers `Jobs` posts a board of three jobs
(`JOBS_PER_BOARD`), put on its root as `JobBoard` once every sector in the
cube of 27 around its own is live and settled. The station the player began
docked at - the session's starting station, the nearest station of a
civilization whose seeded stance is Ally, kept in the world save's `start`
field - also wears `StarterBoardMarker` beside its board, for every posting
of the session; it is the one board that draws for the player's hull, and no
other board ever carries the marker. Every slot that posts there posts a job
the player's current hull can do: a slot whose drawn kind the hull is refused
for draws again, by the mix's weights and off the same slot stream, among the
kinds the hull can do, and a procurement too heavy for the hold is cut to it.
The board waits for the player's ship to stand before it draws. A held slot,
and a slot that does not renew, stays as it is. Each
board slot carries a posting number, the play-time stamp it was posted at and
the offer it posted (`SlotPosting`, kept per station in the `JobPostings`
session resource, saved with the world). A slot's offer is drawn once, when
the slot posts, from the world seed, the station's generated id, the slot, the
posting number, the cluster types of its sector, the advancement of the
station's civilization, the start role's job mix, the board's standing offers, the field around the station and, on the starting
station's board, the player's hull, off its own `WyRand` seeded from FNV-64 of
`(seed, "station_jobs", station id, slot, posting)`. The offer then stands as drawn until its slot renews: a
looted wreck, a job held elsewhere, a thaw or a Load never changes it. A job's
id is the posting station's id, its board slot and its posting number
(`<station>#<slot>.<posting>`).

A slot renews - moves to its next posting, stamped now - when its job is
handed in, when a player pays to delete a current unheld offer at the posting station, or when an
unheld offer stands past the price table's `jobs.offer_seconds`
(`jobs.escort_offer_seconds` for an escort). The bodies the old posting
could have put in the world (a hauler, its raiders, a caller, a wreck, each named
`<station stem>_job_<slot>_<posting>_<part>`) are despawned before the
slot posts again under the next posting number, with fresh body ids.
Stations draw in id order. A job you hold is pinned: its slot never renews
under it, so a held job never expires. A free drop, including loss of the
hauler, wreck, caller or poster, retires the job and its bodies at
once. Its slot waits until the original offer window expires before it
renews; the old offer's Accept is refused as expired.

Each slot draws its kind by the start role's `jobs` mix (see
[start roles](../start-roles/)), as weights over `Procure`, `Recover`,
`Escort`, `Distress`, `Neutralize` and `Supply`:

| mix | roles | Procure | Recover | Escort | Distress | Neutralize | Supply |
|---|---|---|---|---|---|---|---|
| `Mining` | industrial | 5 | 1 | 0 | 2 | 0 | 4 |
| `Salvage` | scavenger | 1 | 6 | 1 | 2 | 1 | 1 |
| `Trade` | transport; no session | 3 | 1 | 1 | 2 | 0 | 5 |
| `Bounty` | bounty hunter | 2 | 2 | 2 | 2 | 4 | 0 |
| `Patrol` | military | 2 | 0 | 4 | 1 | 3 | 2 |
| `Raid` | pirate | 1 | 5 | 0 | 1 | 4 | 1 |

A weight of 0 never draws its kind.

| kind | title | what it asks | reward |
|---|---|---|---|
| `Procure` | `Bring 8 Iron ore` | bring that many units of the item to the poster | goods: the stack at the ask plus half |
| `Recover` | `Recover 2 Hull plate from <wreck>` | take that many off the named derelict into the hold, by Take or Strip. The board names a derelict standing in the cube; with none left to name, the job names a wreck of its own, a derelict civilian hull of the poster's civilization that the accept spawns at the end of the job's leg, and one stack of its hold | base 100; goods: half the stack at the ask, at most 2,000 cr; range: the metres from the poster to the wreck at the posting, or the drawn leg of its own wreck |
| `Escort` | `Escort a hauler carrying 1200 cr` | a working-hull hauler spawns 2 km off the poster, clear of the largest station, on the job's leg and leaves at 100 m/s once you are undocked and within 1 km of it; see it reach its mark. Raiders lie in wait 2.5 km off the leg, 75 % along it, and engage within 3 km; they hunt the hauler and turn on a ship that shoots them for as long as it keeps shooting. The posting draws their count once from its civilization's advancement: 1 below 0.25, 1 or 2 below 0.5, 2 or 3 below 0.75, then 3. Each raider is a scavenger held to a size budget by the same bands: about 40 sections and one turret below 0.25, 68 and two turrets below 0.5, 108 and three below 0.75, with no torpedo bay or lance; then the full hull. The hauler mounts a mirrored pair of its bank's drive, firing aft, as near its primary flight computer as the hull allows, so a split keeps a drive on the piece that keeps the computer | base 200; goods: a quarter of the cargo value; range: the leg; threat: the raiders times the weapons of one raider, which is its band's turret count, or a full scavenger hull's weapon slots in the top band (3 at 0.75, 4 at 1) |
| `Distress` | `Answer a distress call` | a neutral drifting caller spawns at the end of the job's leg: dock with the caller | base 200; range: the leg |
| `Neutralize` | `Neutralize <hull>` | neutralize the named Enemy hull. The board names one standing in the cube; with none left to name, the job names a raider of its own, one scavenger of the escort raiders' size band that the accept spawns at the end of the job's leg, Enemy, lying in wait there and engaging within 3 km | base 300; range: the metres from the poster to the hull at the posting, or the drawn leg of its own raider; threat: the hull's live turrets, torpedo bays and railguns at the posting, or the weapons of one raider of the band |
| `Supply` | `Rescue a stranded crew with 3 Medkit` | a neutral drifting caller spawns at the end of the job's leg, with none of the asked item aboard: dock with the caller with the whole stack in the hold. The dock takes the stack. With the hold short the dock takes nothing, the job stays open and the HUD posts `JOB-1: SHORT 2 MEDKIT` | base 200; goods: the stack at the ask plus half; range: the leg |

A reward is the sum of four terms, kept on the job as `base_cr`, `goods_cr`,
`range_cr` and `threat_cr`. With `A = 1 + 2 x advancement` of the poster:

| term | credits |
|---|---|
| base | the kind's base times `A`, rounded to the nearest credit, plus a drawn fee of 50 to 250 cr in steps of 50. The fee is not scaled |
| goods | the kind's share of its goods at the item's ask, rounded down. Not scaled |
| range | 30 cr times `A` per km of the job's `leg_m`, rounded to the nearest credit |
| threat | 300 cr per weapon of the job's `threat`. Not scaled |

An `Escort`, a `Distress` and a `Supply` draw their leg per posting, in steps
of 2,000 m: a `Distress` and a `Supply` 6,000 to 16,000 m, an `Escort` 12,000
to 16,000 m. A raider chases within 6,000 m of where it lay in wait, and on a
shorter escort leg that reaches the waiting hauler. A `Recover`
and a `Neutralize` that name a body of the cube read theirs off the world at
the posting, to 100 m; one that names its own target draws its leg like the
others, a `Recover` 6,000 to 16,000 m and a `Neutralize` 8,000 to 16,000 m,
so its raider's chase ends short of the poster. A `Procure` has no leg. A job posted by a [trade profile](../trade-profiles/) or
a scenario's `PostJob` pays its authored `reward_cr` as its base alone, with
no leg and no threat.

A `Supply` draws its item from its own pool: every `Food`, `Ammo` and
`Repair` item, and a `Raw` or `Parts` item that asks at most 20 cr a unit,
never `Contraband` or `Research`. It draws the framing first and then an item of that
framing, so a cheap raw item never crowds out a rescue. The count is 2 to 8
lots of the item's `lot`, capped at the units that fit in 200 kg, the
smallest start hold, and at least one. The item frames the title and the
task:

| item | frame | title | task |
|---|---|---|---|
| the `Medkit` role | rescue | `Rescue a stranded crew with <n> <item>` | dock with the stranded caller with the stack aboard for its injured crew |
| `Food` | resupply | `Resupply a stranded ship with <n> <item>` | ... to feed its crew |
| `Ammo` | rearm | `Rearm a stranded ship with <n> <item>` | ... to refill its magazines |
| other `Repair` | repair | `Repair a stranded ship with <n> <item>` | ... to patch its breached hull |
| `Raw`, `Parts` | supply run | `Supply a stranded ship with <n> <item>` | ... to get it under way |

The fee is 50 to 250 cr. The sector's clusters pick the item categories a
`Procure` or `Recover` asks for:

| clusters | asks for |
|---|---|
| `AsteroidRich`, `RockOnly` | `Raw` |
| `PlanetHeavy` | `Food`, `Raw` |
| `DerelictField` | `Parts`, `Repair` |
| none | every category but `Ammo` |

A `Procure` draws a distinct item from those categories while the pool
allows (a catalog with none of them draws from every item a lawful market
deals in, so never a `Contraband` or `CraftOnly` item) and a count of 2
to 8 units, or 2 to 8 lots of four units for a `Raw` item: 8 to 32. A `Recover` names a derelict with a non-empty hold in the cube and one
of its stacks; a `Neutralize` names an intact, un-neutralized Enemy hull in
the cube. A new offer never names a wreck or hull that a held job, a body a
held job spawned, or an unexpired offer on any board already names, so two
boards never pay for one target; a slot with no candidate left names its
own target, which the accept spawns. A `Supply` drawn while its item pool is
empty posts a `Procure` instead.

The player accepts and hands in only while docked at a living station that
offers `Jobs` (`plan_job_accept`, `plan_job_hand_in`). An accept is refused
while the job is held or completed, while its offer's window has passed
(`Expired`: the station no longer offers it), and for a `Recover` or
`Neutralize` whose target is gone. An accept raises `JobAccepted`: an `Escort`
spawns its hauler and its raiders, and the hauler waits with no helm order
until the player stands undocked from the poster and within 1 km of the
hauler, then flies a `Move` to its mark under a 100 m/s cruise cap; a
`Distress` or a `Supply` spawns its caller, and a `Recover` or a `Neutralize`
that names its own target spawns it, with no refusal for a target that does
not stand yet. A job is DONE when the open world sees its
completion over the shipped event kinds: `onundocked` naming the wreck with
the stack aboard and the wreck's stack gone (`Recover`), `onshipordercomplete`
for the hauler's `Move` (`Escort`; the hauler neutralized or destroyed, or its
`Move` failed because it lost its drives or its flight computer, drops the job
and its bodies), `ondocked` with the caller (`Distress`; a `Supply` with the whole stack in
the hold, which the dock removes), `onneutralized` or
`ondestroyed` naming the hull (`Neutralize`). A hand-in needs the posting
station, the job done (a `Procure` is done with the goods in the hold), and a
station balance that covers the reward; it removes a `Procure`'s goods, pays
`OnCreditsChanged` with cause `JobReward` on both sides and lists the job
completed. A scenario hears each step as a [job event](../events/#job-events):
`OnJobAccepted`, `OnJobDone` (never for a `Procure`), `OnJobHandedIn`, and
`OnJobDropped` with cause `Lost` for a job the world took or `Abandoned` for
the pane's Drop. Held, done and completed jobs are the `Jobs` session resource, and
every board's slot postings and offers are the `JobPostings` session resource;
both save in the world state's `jobs` and `postings` fields and are checked on
load: a job held twice, held and completed, held or completed and dropped,
done but not held, an undone escort with no leg or a leg with no undone
escort, with a zero count or reward, or naming an item the catalog lacks
refuses the world, as does a board with the wrong slot count, a posting stamp
ahead of the clock, or an offer that is not its slot's posting or that no
board could post. A held job is checked by its own rules, not against its
slot. A frozen sector keeps a spawned hauler, caller, wreck or raider as any ship,
but not the hauler's helm order or its cruise cap: the jobs keep the hauler's
mark and whether it left, so a thawed or loaded hauler that left flies to its
mark again under the same cap. Authored `Station` content with `Jobs` in its
services posts no board: only generated stations have the id and sector the
board is seeded from.

## Base stations

| id | what it is |
|---|---|
| `block_waystation` | Waystation - a plated two-deck block about 40 m across, unarmed, with a bridge set into the top deck, a second flight computer (`lower_bridge`) in the far corner of the lower deck and a docking collar off the port flank (`port_collar`). Offers Rebuild, Refit, Trade, Storage and Craft; its hold opens with hull plates, medkits, rations, salvaged parts and a few of each hull, drive, controller and PDC part |

The waystation collapses at half its hull pool, as every generated station
does.
