# Stations for mods

A `station` declaration in `.nova` defines a station. It contains the section layout. A station
does not fly. At each active station, the player can trade, store items, rebuild and refit the
ship, and craft items. These services are always on. Stations that the world generator places also
post jobs. A [Station](../objects/#station) spawn names the station by its id. The spawn sets the
position, the side, the advancement, the items and credits in the cargo, and if the station is a
derelict.

Use a new id to add a station. Use a base id to replace that base station in all scenarios that
spawn it.

This page is the reference for all fields of a station.

<a id="why-a-station-is-its-own-kind"></a>
## Difference between a station and a ship

A station has no pilot and no thrusters, and it has a storage in addition to its cargo. For this
reason, `station` is a separate declaration. Lint can report an error for a station with a thruster,
and a station spawn has no fields for a controller or for capabilities.

## The station declaration

```nova
station my_mod/outpost {
  name = "My Outpost"
  sections = [
    { id = "plate_0", section = base/reinforced_hull_section, pos = (0, 0, 0) },
    { id = "plate_1", section = base/reinforced_hull_section, pos = (1, 0, 0) },
    { id = "bridge", section = base/basic_controller_section, pos = (0, 1, 0) },
    { id = "collar", section = base/docking_port_section, pos = (-1, 0, 0), rot = (0, 90, 0) },
  ]
}
```

| field | type | meaning |
|---|---|---|
| id | `<namespace>/<name>` | the id that a spawn uses. If a mod uses a base id, it replaces that station everywhere |
| `name` | string | the name in selection lists. In the world, a station has the name of the scenario object that spawned it |
| `sections` | list | the section layout, in the same format as for a [ship](../ships/#the-ship-declaration). It must have a `Docking` section and a `Controller` section. It must not have a `Thruster` section |

Both fields are required. The sounds of a station come from a RON `ShipPresentation` with the same id,
as for a [ship](../ships/#the-presentation). A station from a `.nova` file has all research nodes that
have no `needs`. It can rebuild the sections that these nodes unlock, and the player can craft the
item recipes that they unlock at this station (see [Craft](#craft)). The spawn sets the style. A generated station uses
the station style of its faction profile.

The game reserves the first `Docking` section of the station for the player. The `Controller` section
keeps the station level (see below).

All active stations have the same services, and a derelict station has none:

- Trade with the station and keep items in its storage. See
  [Trade and storage](#trade-and-storage).
- Craft the item recipes that the station has unlocked. See [Craft](#craft).
- Rebuild sections, refit the ship and change the ship that you control. See
  [Rebuild](#rebuild), [Add](#add) and [Switch](#switch).

A generated station also has workers for hire and a job board. See
[Hire a worker](#hire-a-worker) and [Jobs](#jobs). The Stations tab lists the ships of a station under
**Ships**.

## How a station behaves

A station is a dynamic body. Gravity pulls it, and a collision can move it. An active station returns
to its position, which is called its post. The game calculates the post when the station spawns, from
its position and its `initial_velocity`. The post does not change when the sector unloads or when the
player saves the world. If something moves the station, it moves back slowly with RCS, together with all
docked ships. A derelict station does not move back, and a docked player can tow it.

| behaviour | description |
|---|---|
| levelling | the `Controller` section turns the station back to its spawn rotation. After a hit, the station stops within 0.03 rad (about 1.7 degrees) of this rotation (`STATION_LEVEL_TOLERANCE_RAD`). It uses only torque. A station has no thrusters |
| return to the post | an active station moves back to its post with RCS at up to 5 m/s and slows down at 1 m/s^2. This does not turn the station or the docked ships. RCS stops when the station is within 5 m of the post and its speed differs by less than 0.5 m/s. These stations do not move back: a station with a scenario order, a derelict, a station that you [control](#switch), and a station with a docked ship that has the helm |
| damage and collapse | a station takes damage in the same way as a ship. It collapses when it has half of its original HP or less. A ship collapses at 10%. The station then loses its sections one after the other and is destroyed. This also applies to a derelict. Sections that are cut off also reduce the HP, so a large cut can start the collapse. A destroyed station drops its cargo and the storage of the player in canisters, and releases the docked ships. It does not come back |
| becoming a derelict | an active station becomes a derelict when it loses its last turret or its last `Controller` section. A station without turrets becomes a derelict when it loses its last `Controller`. Its services stop, its side becomes Neutral, and the player can take its items. Only its structure and its docking ports still work, and a docked player gets the helm. The cargo and the storage stay in the station. See [Derelict stations](#dead-stations) |
| turrets | the AI controls the turrets of an active station. They use point defense and fire at attackers. An `Enemy` or `Player` station fires at hostile sides. A `Neutral` station fires only at a ship that dealt 30 HP of damage to it in a short time. The station does not use its main weapons while a ship is docked, and point defense does not fire through the docked ship |
| PDC ammunition reserve | the PDC turrets of a station use a private reserve of 10,000 rounds. They do not use the `base/PdcRound` items in the cargo, so you can buy these items without an effect on the turrets. The reserve is full at spawn. An active station refills it at a rate of 10,000 rounds in 1,800 s of play time, also while its sector is unloaded. A derelict does not refill it. The other weapons of the station use its cargo. The save contains the reserve. The game does not load a save with a reserve above 10,000 rounds or with an invalid part of a round |
| pieces that are cut off | a piece that is cut off moves away from the station. The velocity of the station does not change, so it stays in its orbit |
| orbit | a station that spawns in the gravity well of a planet moves in a circular orbit. Its `initial_velocity` must be `sqrt(mass / r)` in engine units, at a right angle to the line from the planet to the station. The game uses +Y to find the direction, or +X if that line is near +Y. The world generator sets this value for its stations. The post is this orbit, and RCS keeps the station on it |
| rule for the post | `initial_velocity` must match the post. In a gravity well, it must be the speed of the circular orbit, with a tolerance of 5 percent (`STATION_POST_CIRCULAR_TOLERANCE`). If several gravity wells reach the station, the strongest one counts. Outside all gravity wells, it must be `(0.0, 0.0, 0.0)`. For other values, lint reports an error and the spawn fails |

## Docking at a station

A ship docks at a station in the same way as at another ship. Both need a free docking port, the ports
must be near each other and aligned, and the player uses `DOCK`. The rules for access and for the helm
are different:

| rule | description |
|---|---|
| access | an active station checks its `allegiance`. An `Enemy` station refuses all ships. Each other station refuses a ship that it is hostile to. The side of a generated station is the [relation](#civilization-relations) of its civilization to you, so the stations of an Enemy civilization refuse you. Stations do not check the cargo of the ship. A derelict lets all ships dock. A station that you [own](#buy-the-station) always lets you dock |
| refused docking | if you lock a station that refuses you, the HUD shows the notice `<NAME> REFUSES DOCKING` once, with the `name` of the station object. The DOCK key in the keybind ribbon is dim, and `DOCK` has no effect |
| one ship for each port | a ship can have one dock connection. A station can have one for each docking port. If all ports are in use, the next ship sees `<NAME> DOCK OCCUPIED` until a port is free. The station and all docked ships move as one body |
| helm at an active station | the station has the helm of all docked ships. You cannot use `HELM`, and the HUD shows `DK` for the speed. The thrusters, RCS and maneuvers of the docked ships are off. The station has no thrusters, so it stays at its position and keeps its rotation. If you [control](#switch) the station, you can move it and the docked ships with its RCS |
| helm at a derelict station | the docked player has the helm immediately, because the flight computer of the derelict does not work. If an active station becomes a derelict, a docked player gets the helm at that moment. The thrusters of the player tow the station and all docked ships |
| destroyed docking port | if a docking port is destroyed while a ship is docked to it, the ship is released |
| undocking | use `DOCK` again from the ship |

## Trade and storage

A ship that is docked to an active station uses the station from the Inventory tab. All rules in this
table apply only while the ship is docked and the station is not a derelict.

| rule | description |
|---|---|
| trade | select the market of the station as the target in the Inventory tab. You can Buy and Sell, and the credits move between the ship and the station. A station from a scenario uses the `ask_cr` and `bid_cr` prices of the item. A generated station calculates its prices. See [Market pricing](../prices/). A station that you own has no market. You use Give and Take there |
| lawful market | half of the civilizations of a generated world are lawful. The world seed selects them. The generated stations of a lawful civilization do not buy or sell items of the category `Contraband`. The Buy and Sell buttons are disabled, and the item shows no price. These stations have no contraband in stock and post no jobs for it, and visiting traders do not trade it there. You can put contraband in the storage. Stations from a scenario, derelict stations and stations that you own are not lawful |
| storage | select **Storage** as the target. It shows the used mass and the maximum mass, including the [`storage_cap`](../research/#effects) bonus. **Give** puts an item in the storage, and **Take** takes it out. Storage is free |
| one storage | each station has one storage, and only the player uses it |
| not enough space | if an item does not fit in the storage or in the cargo, the button is disabled. The weight is red and shows the free space and the weight of the item |
| saving | the storage stays with the station when its sector unloads, and the world save contains it. On Load, the game checks that the storage is not above its maximum. A destroyed station drops the storage and the cargo in canisters. Take all and Strip at a derelict station also take the storage |
| events | `OnTraded` for a trade, `OnStored` and `OnWithdrawn` for the storage. The station is `id` and the player is `other_id`. See [Hold events](../events/#hold-events) |
| derelict station | a derelict has no services. You can Take items from its cargo and Give items to it, as with a derelict ship. **Storage** is not in the target list. Take all takes the items from the cargo first and then from your storage, as far as they fit. Strip takes all items or none. You cannot Strip a derelict station that you own, or a station where a ship that you own is parked |

## Craft

A ship can use an item recipe in **Craft** if the recipe needs no research, or if the player has one of
the research nodes that unlock it. If not, the ship can use the recipe while it is docked at an active
station that has such a node. Crafting at a station has no fee. The game can buy missing inputs from
the market of this station. At a station that you own, your research also counts for its production.

Generated stations have the materials and parts in stock that they can craft. They also have the parts
for the sections that they can build.

| rule | description |
|---|---|
| start a craft | Craft adds the recipe and the recipes of its missing inputs to the queue. All these recipes must be available here, all inputs must come from the inventory, from crafting or from the market, and the player must have enough credits |
| sources of the inputs | the game takes each input from the cargo of the ship, then the Storage of the docked station, then the cargo of the station if you own it, and then your own ships that are docked there. If an input is still missing, the game crafts it first, or buys it from the market. The queue has one step for each recipe. For example, a torpedo that you make from ore at a station with `base/torpedo_bays` needs 10 steps |
| queue | a ship can have any number of steps in its queue. Only the first step runs. The queue advances with the game clock: with **World in Tab** set to **Runs**, crafting continues in Tab; with **Stops**, it waits for Tab to close. The HUD shows `CRAFT <output> <share>%` |
| batch | at the end of a batch, the game changes the inputs into the output. A later step uses the output if it needs it. If not, the output goes to the cargo. If the output does not fit in the cargo, the batch waits |
| step at a station | a step that needs a station waits until the ship is docked at an active station that can craft it. This does not change if the player later unlocks the recipe |
| cancel | Cancel removes a step and the steps that make its inputs. You keep the finished batches and get the unused inputs back. You do not get back the credits for inputs that the game bought |
| reserved items | the game does not use items that a running repair needs |
| saving | the save contains the queue, and the queue continues after Load. The game does not load a save if the queue has a recipe that no longer exists, or has invalid counts |

## Rebuild

A ship that is docked to an active station can rebuild a section that it lost. A lost section is part of
the design of the ship, but the ship no longer has it. The Hull tab shows each lost section. Select
one to see its code (for example `PDC-1`) and its price, or the reason why the station cannot build it.

A station can build only the sections that its `research` unlocks. The items in its cargo do not change
this. A generated station holds the research nodes up to its civilization's advancement. A station from
a `.nova` file, such as the base waystation, starts with advancement-zero research (nodes that need no
other node). Because every station has the root research nodes, any station can rebuild the sections of
a start ship.

| rule | description |
|---|---|
| where | the ship must be docked to an active station. A derelict station or another ship cannot rebuild sections. A station that you control cannot rebuild its own sections |
| recipe | the station needs all parts of the [build recipe](../sections/#build-recipe) of the section |
| parts | the game takes the parts from the cargo of the ship first. It buys the missing parts from the station at the ask price |
| credits | the ship pays only for the parts that it buys. The station receives these credits |
| reasons for a refusal | the game checks in this order: the station is not active, the station cannot build the section, the section is not lost, no section is left to attach it to, a part is missing in the cargo and at the station, not enough credits |
| result | the section appears at its original position with full HP and with its old key binding |
| events | `OnRebuilt`, and one `OnCreditsChanged` for the ship and one for the station with `cause: Rebuild`. See [Hold events](../events/#hold-events) |

A ship that is not docked to an active station cannot rebuild sections, and the Hull tab does not show
Rebuild. This also applies to a station that you own and control. `OnRebuilt` also fires after an SOS
rescue.

The code of a section stays the same when the section is lost and rebuilt. After a Load, or when a sector
loads again, the game numbers the sections again in the order of the design. The key binding of a lost
section also stays, and the save contains it.

## Add

A ship that is docked to an active station can add a new section at a free attachment point. A free
attachment point is a socket that no section of the ship design uses. You do not have to define these
points in the content. Select a section in the Hull tab. The panel shows its free points as buttons and
selects the first one. It lists each section that fits there, with a price or with the reason why you
cannot add it.

| rule | description |
|---|---|
| where | the ship must be docked to an active station. You can also refit a station that you own and control. The scenario must show Refit |
| blueprint | the player needs a research node that unlocks the section. The `tier` of this node must not be higher than the tier of the station. At a station that the player owns, the research tier of the player counts |
| attachment point | a socket that no section of the design uses. The socket of a lost section is reserved for its rebuild |
| position | the section connects with the socket that keeps its preview rotation. It must not overlap a section that it does not connect to. The list shows only sections that the player has unlocked, without sections that have `hide_in_editor`. A section is dim and Place is disabled if its tier is too high or if parts are missing |
| recipe | the [build recipe](../sections/#build-recipe) of the section. You pay in the same way as for a rebuild |
| ship checks | after the change, all sections must be connected, nothing may block weapons and thruster exhaust, and the ship must have enough thrust and flight computers for its mass. The game refuses the new section only if this section causes the problem |
| key binding | the new section gets the key of the first working section of the same kind. If there is none, a weapon has no key, and you set one with Rebind. A thruster needs no key. A mining emitter gets the first free key of `V`, `B`, `N` and `C`. If all four are in use, you cannot add it |
| reasons for a refusal | the game checks in this order: not docked at an active station or Refit is hidden, no blueprint (`NO BLUEPRINT`), a thruster on a station, the point is in use, the section has no socket, an overlap, a ship check, no free mining key, a missing part, not enough credits |
| result | the section appears with full HP and gets the next code of its kind. The save contains it |
| events | `OnAdded`, and one `OnCreditsChanged` for the ship and one for the station with `cause: Add`. See [Hold events](../events/#hold-events) |

## Switch

<!-- Rule and move: crates/nova_scenario/src/objects/switch.rs
     (`plan_switch`, `SwitchTargets`, `FlownTermsType`, `switch_control`);
     parked hulls: crates/nova_ship/src/sections/parked_hull.rs. -->

Stations do not sell ships. You get more ships for your fleet if you [hire a worker](#hire-a-worker) or
buy a station with workers. Use Switch to control another ship or station. The player controls one ship
or station at a time. Switch gives the control to the new ship and removes it from the old one. The
button is in the details of a ship in the Ships tab, and in the details of a station in the Stations tab.

| rule | description |
|---|---|
| target | a ship that you own (in the fleet, parked at a station, or a worker of your station), a ship that you hired, or an active station that you own |
| connection | the ship that you control and the target must be docked to each other or docked at the same station |
| reasons for a refusal | the game checks in this order: you already control the target, the target is not yours, it is neutralized, it is not connected, or the fleet has no free place for the ship that you leave |
| the ship that you control now | it gets your side, your capabilities and the standard keys: the trigger for turrets, `R` for railguns, `F` for torpedoes, and `V`, `B`, `N` and `C` for mining emitters. The old key bindings are removed. Your escorts follow the new ship |
| a station that you control | you can turn it, move it with RCS like a ship, and fire its turrets. You can refit it with parts and credits from its own cargo, but you cannot add a Thruster. Undock has no effect |
| the ship or station that you leave | the AI controls a station again, and the station stays at its current position. A worker of a station continues its job. A ship of the fleet returns to the fleet and follows you, and a hired ship stays hired. Another ship that you own parks at the station where it is docked. If it is docked to the ship that you control now, it joins the fleet |
| parked ship | nobody controls a parked ship. It is Neutral, all its capabilities are off, and other ships cannot take its items. It loads and unloads together with its station. After a Switch to it, it is no longer parked |
| no change | each ship keeps its id, name, cargo and credits. Switch does not fire `OnCreditsChanged` |
| saving | the save contains the ship that you control, the fleet and the parked ships |

## Hire a worker

You can hire the workers of an active generated station. Workers are the miners, traders and patrols of
the station. You can hire a worker if it is free. A free worker has no cargo and no credits, is not in
your fleet, and is docked at the station or has no order within 8 km of it. A miner at an asteroid or a
trader with cargo is not free. A station from a scenario has no workers. The workers of a station that you
own are already yours.

The Ships tab lists the free workers at the end of its table, with the job `For hire` and the fee for one
shift. Select a worker to see **Hire** with the fee and the length of the shift. **Info** shows the ship in
the Hull tab, where you cannot change it. If the scenario hides Refit, it also hides Hire. Hire is disabled
with the tag `ALLIES ONLY` or `FLEET FULL`, or with a red fee if you do not have enough credits.

| rule | description |
|---|---|
| where | the ship must be docked to an active station with a free worker, and the scenario must show Refit. The civilization of the station must be your Ally. See [Civilization relations](#civilization-relations) |
| hire | you pay the fee for one shift: `fee_share_per_run` times the price of the worker's ship, for `patrol_shift_seconds` of play time. See [Station economy](../prices/#station-economy). The credits do not go to the station. The worker stays on the list of the station |
| renewal | at the end of each shift, the game takes the next fee from your ship. If you do not have enough credits, the hire ends and the HUD shows a notice, such as `SHOP HAULER HIRE ENDED: CANNOT PAY 266 CR`. You can also end the hire with **Dismiss** in the details of the escort in the Ships tab. This shows no notice. After the hire, the worker returns to its job |
| fleet | the fleet has two places: first on the right side of your ship, then on the left side. You cannot hire a third escort |
| reasons for a refusal | the game checks in this order: not docked at an active station or Refit is hidden, the civilization is not your Ally, the fleet is full, not enough credits |
| result | the worker joins your fleet from its current position and keeps its name and id. It flies to its place beside and behind your ship and matches your speed. When you stop, it stays at its position. It attacks ships that attack you |
| sectors and saves | an escort follows you to other sectors. The save contains your escorts and the shift of a hired escort. An escort that is neutralized leaves the fleet and stays in its sector as a derelict |
| events | each hire and each new shift fire `OnEscortHired` and one `OnCreditsChanged` for your ship with `cause: EscortHire`. See [Hold events](../events/#hold-events) |

## Buy the station

You can buy an active generated station while you are docked to it. The Stations tab shows the price and
the **Buy station** button in the row of this station. The button is disabled with the tag `ALLIES ONLY`
if the civilization is not your Ally, or with a red price if you do not have enough credits. You cannot
buy a station from a scenario or a derelict station.

| rule | description |
|---|---|
| where | the ship must be docked to an active generated station, and its civilization must be your Ally. See [Civilization relations](#civilization-relations) |
| price | two times the value of the station. The value is the [build recipes](../sections/#build-recipe) of all its working sections, all items in its cargo at the ask price (rounded up for each lot), and its credits. Your storage in the station is not part of the price |
| credits | you pay the price to the civilization. The station keeps its own credits and items |
| reasons for a refusal | the game checks in this order: not docked, not for sale, already yours, not your Ally, not enough credits |
| what you get | the station leaves its civilization and is on the Player side, so its turrets fire at your enemies. Its name is `Owned station` until you change it. It always lets you dock. Give, Take, crafting and storage are free. Rebuild and Refit still cost the ask price of the parts. The credits of the station change only by its workers and by your transfers. See [Owned stations](#owned-station-books) |
| target list | the station keeps its items and credits. Its list of trade targets is empty at the start. Add items to it in the Trade details of a trader |
| workers | all workers of the station are now yours and are on your side. They no longer supply the market of the civilization. If you had hired one of them, it stays in your fleet as your own ship without a fee |
| old civilization | jobs that you hand in at this station no longer improve your relation with the civilization. If you destroy the station, it does not count as an offence. The job board works as before |
| Map | the Map shows the station in your colour |
| sectors and saves | the station stays yours and keeps its new name when its sector unloads and loads again. The save contains this |
| events | `OnStationBought`, and one `OnCreditsChanged` for your ship with `cause: StationBuy`. See [Hold events](../events/#hold-events) |

<a id="owned-station-books"></a>
## Owned stations: production, workers and credits

The game keeps a record of the production, the workers and the credits of each station that you own. The
save contains this record. While the sector of the station is loaded, each batch is complete when the time
of its recipe ends. While the sector is not loaded, the game calculates the results later: when you open
the Stations tab or when the sector loads again. It uses steps of `stations.settle_step_seconds`. Both
methods make the same number of batches. See
[Station economy](../prices/#station-economy) for the values that a mod can change.

| rule | description |
|---|---|
| start | the record starts when you get the station. The target list is empty, no recipe is selected, and the station keeps its workers |
| items and credits | the station no longer gets new items or credits automatically. Only its production, its workers and you change them |
| production | each production slot makes one recipe that the station can craft, one batch at a time, with inputs from the cargo. Production is free. Select the recipe in the **Production** tab. A station starts with one slot, and you can buy more. If inputs or cargo space are missing, the slot waits. If you select a new recipe, its batch starts from zero. The research of the station and of the player both reduce the batch time. `CraftTime` applies to all recipes, and `AmmoTime` also applies to recipes that make `Ammo` |
| target list | the list contains a target quantity for each item. Add items in the Trade details of a trader, and remove them in the Trade targets of the Ships tab. If the cargo has more than the target quantity, a trader sells the rest. If the cargo has less, the trader buys the missing items with the credits of the station. With a target of 0, traders sell all of this item. Traders do not buy or sell items that are not on the list |
| workers | each run of a worker costs `fee_share_per_run` times the price of its ship. The station pays the fee when the run starts. The worker repeats its job automatically. A trader without a possible trade does not pay. If the station cannot pay the next fee, the job changes to Idle and the worker stays at the station. The HUD then shows a notice, such as `HAULER IDLE: HOME CANNOT PAY 52 CR` (ship, station, fee). The worker does not start again by itself, also after you transfer credits. Select a job for it again. The same rules apply while the sector is not loaded. After a Load, an idle worker shows no notice |
| sector not loaded | the game calculates the runs of each worker from fixed times. A miner uses two flights at `worker_cruise_mps`, `mine_seconds` and `unload_seconds`. A trader uses two flights and a stop at each end. A patrol uses the length of its shift. A miner brings its ore to the station. A trader sells and buys at the market that it used last |
| sector loads again | a run that is not complete ends immediately with its result. After that, the worker flies normally |
| transfer | you can move credits between your ship and the station from any position. Enter an amount in the Stations tab and use **In** or **Out**. **Max** enters the larger of the two balances. If the balance is too small for the amount, the game moves no credits |
| assign a ship | you can give an owned ship from your fleet to the station in the details of the ship in the Ships tab. Select Mine, Trade, Patrol or Idle. The ship leaves your fleet immediately and flies to the station first. This is free. The first run then costs the normal fee. You cannot select Mine if the station has no asteroid with ore in range. You cannot assign a hired ship. A miner uses the nearest asteroid, and a patrol flies a route around the station |
| update | the game updates all your stations when you open the Stations tab or select another row in it |
| loss | if a station is destroyed, its record ends. If a worker is destroyed, the game removes it from the record |

<a id="spawning-one"></a>
## Spawn a station

A handler in a scenario spawns a station with `spawn_station`:

```nova
spawn_station(
  id = "outpost",
  station = my_mod/outpost,
  style = base/station,
  cargo = my_mod/outpost_stock,
  pos = (0, 0, -15000),
)
```

| argument | meaning |
|---|---|
| `id` | the id of the scenario object |
| `station` | the id of the station declaration |
| `style` | the [style](../styles/) of the station |
| `cargo` | the [cargo table](../cargo/) for the items and credits at the start |
| `pos`, `rot` | the position in meters and the rotation. `rot` is optional |

A station from `spawn_station` is neutral and active and has the advancement 0. To set another side, a
derelict or a fixed inventory, use `spawn_scenario_object(kind = station(..))`. See
[Station](../objects/#station). A station spawn does not accept section patches.

In the Mod Editor, set **Station** in the Inspector to save a ship as a station. The editor writes a
`station(..)` object with an inline design into the scenario. It sets the layout and the side. It also sets
the advancement 1, 5000 credits, and as many hull plates, rations and frames as fit in the cargo. With
the driver **None**, the station is a derelict. `content lint` checks this station like all other stations.

<a id="overlay-and-lint"></a>
## Replace a base station and check it with lint

If a mod declares a `station` with a base id, it replaces the complete base station.

Lint reports an error, and the game does not load the mod, if a station:

- uses a section prototype that no loaded content declares, uses one id for two sections, or uses a
  reserved id;
- has no `Docking` section, because ships could not dock at it;
- has a `Thruster` section, because a station does not fly;
- has no `Controller` section, because this section keeps the station level;
- is spawned inline with a `research` entry that does not exist or appears twice, without the first node
  `base/t1_core`, or with a node whose `needs` are missing;
- is spawned with an `advancement` outside `0..=1`, with an `inventory` that has an unknown item, or with
  more items than fit in the cargo.

A spawn with a station id that no loaded content declares is also an error.

<a id="generated-world-stations"></a>
## Generated stations in the open world

The world generator places stations in the open world. Each civilization has its stations in the clusters
nearest to its center. An active civilization has one to three stations: one, and one more for each 0.5 of
its advancement. An extinct civilization has one derelict station. A cluster has at most one station. If
two civilizations want the same cluster, the civilization with the nearer center gets it. The positions
depend only on the world seed, so they are the same on each visit.

The position in the cluster depends on its bodies. If the cluster has a planet, the station moves in a
circular orbit around it. The distance is the radius of the planet, plus 500 m, plus the radius of the
station. The [behaviour table](#how-a-station-behaves) explains the orbit speed. If the cluster has no
planet, the station does not move and is 500 m away from an asteroid. The generator does not place a station
inside another body, across the border of a sector, or in a sector where the cluster has no asteroid or
planet.

The generator builds each station from the loaded sections. It does not use the station declarations. Each
civilization gets one of three shapes, with the same chance for each shape. The generator makes one design
for the civilization from this shape and from its advancement `a`. All stations of the civilization use this
design.

| archetype | shape |
|---|---|
| ring | a hub with one to three rings and four spokes, or eight spokes from `a` 0.5 |
| spire | two to five decks on columns, with wings. The wings are struts below `a` 0.5 and solar panels from `a` 0.5 |
| yard | a long center part between two end blocks, with rows of arms. The arms are struts below `a` 0.5 and solar panels from `a` 0.5 |

All shapes use the station style from the [palette](../palettes/#role-styles) of the civilization. The base
palettes use `base/station`.

| value | at `a` 0 | at `a` 1 |
|---|---|---|
| maximum radius of the center part | 100 m | 300 m |
| maximum radius with the docking arms | 166 m | 1514 m |
| docking ports, `4 + floor(6a)` | 4 | 10 |
| turrets, `4 + floor(12a)` | 4 | 16 |
| storage cap | 1 t | 4 t |
| credits | 10000 | 40000 |
| minimum stock at the start, as a share of the cargo | 4% | 8% |
| minimum parts in stock | the parts for one of each section that it can build | the parts for one of each section that it can build |

All docking ports can be in use at the same time. The generator leaves enough space at each port for the
largest ship of the civilization. This ship needs a radius of 145 m at `a` 0 and 664 m at `a` 1. For this
reason, each port is at the end of its own arm. The arms start at a mast through the center of the station.
Each level of the mast has up to four arms. The levels are two ship radii and 10 m apart. A station with `a`
0 has one level, and a station with `a` 1 has three.

One port is reserved for the player. Rings, decks, turrets and hull sections do not block the way to a port.
If a layout breaks one of these rules, the generator makes a new layout.

Each active generated station has trade, storage, rebuild, refit, crafting and jobs. A generated station has
the research nodes up to the advancement of its civilization, and it can build all sections that these nodes
unlock.

These rules set its stock:

- Half of the stock is goods, and half is parts.
- The parts are the recipe parts of all sections that the civilization builds, and all `Material` and `Parts`
  items that the station can craft.
- The station has enough parts to rebuild one of each section that it can build. It has at least one of
  each item that it can craft.
- The goods are hull plates, medkits, rations, frames and ammunition.
- The station has ammunition only for weapons that its civilization knows (`base/PdcRound`,
  `base/RailSlug`, `base/Torpedo`). It has at least 4,000 `base/PdcRound` if one of these weapons uses it,
  and at least one of each other ammunition item.

The generator selects the sections of the station from the sections that the civilization knows. It prefers
sections with a tier value less than 0.25 below the advancement of the civilization. The station has enough flight
computers for its mass. A derelict station has the same items and credits, and the player can take them.

An active generated station can have fewer credits than at its spawn. It then gets credits back while its
sector is not loaded, up to the start value. The [stock recovery rules](../prices/#station-economy) set the
speed with `recovery_seconds`. A station that the player owns or that a scenario spawned does not get
credits back.

The open world does not start in two cases: no loaded style has the id of the station style of a palette, or
the loaded content has no hull, flight computer, docking port or turret for advancement 0. If the generator
cannot find a layout for a station, it reports an error with the seed, the civilization, the shape, the
advancement and the failed rule. If the stock at the start is too heavy for the cargo, the error is `station_stock`.
The generator does not use `base/block_waystation` or the `Station` items of a mod. These stations are only for
scenarios.

A generated station has a generated id. You cannot use this id in a scenario. When the sector unloads, the game
stores the state of the station, and it restores this state when the sector loads again. The desktop version
also saves it.

## Civilization relations

Each active civilization has a relation with the player: `Ally`, `Neutral` or `Enemy`. It also has a relation with
each active neighbour civilization. The world seed sets both relations at the start. The actions of the player change
the relation with the player. The ships and stations of a civilization use this relation as their side (`Ally` is
the `Player` side). [Docking](#docking-at-a-station), the AI and the HUD all use this side.

| rule | description |
|---|---|
| relations at the start | the relation with the player is `Enemy`, `Ally` or `Neutral`, with the same chance for each. It does not depend on the start role. Two active civilizations are neighbours if their centers are less than 340 km apart. Their relation is `Ally` (25%), `Neutral` (50%) or `Enemy` (25%). If a civilization has no `Enemy` neighbour, one of its neighbours becomes its enemy |
| offence | you neutralize an active generated ship or station of a civilization. It counts if you or one of your escorts hit the target in the last 30 s before it was neutralized. After three offences in 3600 s of play time, the relation goes one step down. An offence that is older than 3600 s no longer counts |
| merit | you hand in a job from a station of the civilization. After three merits, the relation goes one step up |
| effect on neighbours | when offences lower a relation by one step, the active neighbours of this civilization also react one time. An `Ally` of the civilization goes one step down with you. An `Enemy` of the civilization goes one step up with you. A `Neutral` neighbour does not change. The change does not continue to the next neighbours. Merits, a Ceasefire and the return to `Neutral` over time have no effect on neighbours |
| provocation | you deal 30 HP of damage in a short time to a `Neutral` or `Ally` ship or station, with weapons or by a collision. The complete civilization is then `Enemy` for 900 s of play time. A new provocation starts this time again |
| effect of the relation | stations of an `Enemy` civilization refuse docking, and its ships attack you. Only at a station of an `Ally` civilization can you [buy the station](#buy-the-station) or [hire a worker](#hire-a-worker). A `Neutral` station trades with you and posts jobs |
| ceasefire | select an `Enemy` civilization in the [Factions](../../wiki/interface/factions/) tab to see the price of a **Ceasefire**. The price is 1,000 cr at advancement 0 and up to 10,000 cr at advancement 1. You can buy it from any position if you have enough credits. The relation becomes `Neutral`, and the offences and the provocation are removed. Neighbours do not change |
| return to neutral | if your actions made a civilization your `Enemy`, it becomes `Neutral` after 7200 s of play time without a new offence. A civilization that was your `Enemy` from the start stays your `Enemy` |
| fixed sides | a station that you own, an escort in your fleet and a neutralized ship do not change their side with the relation |
| delay after a sector loads | the ships of a generated sector do not fire for 8 s after the sector loads. If you provoke a `Neutral` or `Ally` ship in this time, it attacks after the 8 s |
| goal of the pirate | the goal of the base start role `base/pirate` counts each ship that you neutralize, on each side. Only a generated ship or station of a civilization is also an offence, so a raider from a job does not change a relation. A station is an offence but does not count for the goal. See [Start roles](../start-roles/#the-goal) |
| sectors and saves | the save contains the relations and the offences. They stay when a sector unloads and after a Load. The game does not load a save if a time in the relations is later than the saved play time |
| events | a Ceasefire fires one `OnCreditsChanged` for your ship with `cause: Ceasefire`. See [Hold events](../events/#hold-events) |

<div class="widget" data-widget="relation-ledger">
<p>This example has three neighbours. A is your Ally. B is an Ally of A. C is an Enemy of A and B, and it is also your Enemy from the start. You neutralize three ships of A in one hour. A becomes Neutral, B also becomes Neutral, and C becomes Neutral. The change of B has no effect on other civilizations. After three more offences, A and B are your Enemy. After two hours of play time without a new offence, A and B become Neutral. If you hand in three jobs at a station, only the relation with its civilization goes one step up. A provocation makes a civilization your Enemy for 15 minutes and does not change its stored relation. A civilization that is your Enemy from the start stays your Enemy until you buy a Ceasefire. A Ceasefire makes it Neutral and does not change the neighbours.</p>
</div>

<a id="dead-stations"></a>
## Derelict stations

The station of an extinct civilization uses the normal design of this civilization, but it spawns with
`derelict: true`. Its systems do not work, it has no services, and the player can take its items. A scenario
can set the same field in a `Station` object. A derelict station is Neutral and lets all ships dock. See
[Docking at a station](#docking-at-a-station).

An active station also becomes a derelict when it loses its last turret or its last flight computer. See the
[behaviour table](#how-a-station-behaves). It stays a derelict after its sector loads again and after a Load.

## Jobs

<!-- Board and postings: crates/nova_gameplay/src/jobs.rs (`station_job_offers`, `JobPostings`). Renewal: crates/nova_world_base/src/jobs.rs. -->

Each active generated station has a job board with three jobs. The board appears when the 27 sectors around the
station are loaded. The generator uses these sectors to find targets for the jobs.

The starting station has a special board. It is the station where the player is docked at the start of a New
Game. This board offers only jobs that the current ship of the player can do. If the ship cannot do a job, the
board selects another job. If a `Delivery` or `Supply` job is too heavy for the cargo, the board lowers the
number of items. Other boards do not check the ship of the player.

The game selects each job from the world seed, the station, the board slot, the number of earlier jobs in this
slot, the clusters of the sector, the advancement of the civilization and the loaded `job` declarations. After
that, the job does not change until the slot gets a new job. The id of a job has the form
`<station>#<slot>.<posting>`.

A slot gets a new job in these cases:

- The player hands in the job.
- The player pays to delete a job that nobody has accepted, at the station that posted it.
- Nobody accepts the job before its time limit. An escort job has its own time limit.

Before the slot shows the new job, the game removes the ships that the old job spawned, such as a hauler, raiders
or a wreck. A job that you have accepted has no time limit, and its slot does not change. You can drop an
accepted job for free. The game also ends the job if its hauler, wreck, caller or station is lost. The ships of
the job are then removed. The slot stays empty until the original time limit ends.

Each slot selects a job from the loaded `job` declarations. The job must match the `player_filter`, and a higher
`weight` makes a job more likely. The slot calculates the reward from `reward_cr` with the number of items, the
ask price of the station, the target and the distance. The reward of a posted job does not change.

A job with a `weight` of 0 does not appear.

| kind | title | task | reward |
|---|---|---|---|
| `Delivery` | `Bring 8 Iron ore` | bring this number of items to the station that posted the job | goods: the value of the items at the ask price plus 50% |
| `Salvage` | `Recover 2 Hull plate from <wreck>` | take this number of items from the named wreck with Take or Strip. The board uses a derelict in the sectors around the station. If there is none, the game spawns a wreck with these items when the player accepts the job | base 100; goods: half of the value of the items at the ask price, at most 2,000 cr; range: the distance from the station to the wreck |
| `Escort` | `Escort a hauler carrying 1200 cr` | protect a hauler until it reaches its destination. The hauler spawns 2 km from the station. It starts at 100 m/s when you are undocked and within 1 km of it. Raiders wait 2.5 km beside the route, after 75% of the distance, and attack within 3 km. They attack the hauler. If a ship shoots at them, they attack that ship while it continues to shoot. The number and size of the raiders depend on the advancement of the civilization. Below 0.25: 1 raider with about 40 sections and one turret. Below 0.5: 1 or 2 raiders with about 68 sections and two turrets. Below 0.75: 2 or 3 raiders with about 108 sections and three turrets. From 0.75: 3 raiders of full size. Only raiders of full size can have torpedo bays or a lance | base 200; goods: 25% of the cargo value; range: the length of the route; threat: the number of raiders times the weapons of one raider (from 0.75, this is 3 to 4 weapons) |
| `Distress` | `Answer a distress call` | dock with a neutral ship that sent a distress call. It spawns at the end of the route | base 200; range: the length of the route |
| `Bounty` | `Neutralize <hull>` | neutralize the named Enemy ship. The board uses an Enemy ship in the sectors around the station. If there is none, the game spawns a raider when the player accepts the job. The raider has the same size as in an escort job, waits at the end of the route and attacks within 3 km | base 300; range: the distance from the station to the ship; threat: the working turrets, torpedo bays and railguns of the ship |
| `Supply` | `Rescue a stranded crew with 3 Medkit` | bring the items to a neutral ship that cannot move, and dock with it. It spawns at the end of the route. When you dock, the ship takes all items. If you have too few items, it takes none, the job stays open, and the HUD shows `JOB-1: SHORT 2 MEDKIT` | base 200; goods: the value of the items at the ask price plus 50%; range: the length of the route |

A reward is the sum of four parts: `base_cr`, `goods_cr`, `range_cr` and `threat_cr`. In this table,
`A = 1 + 2 x advancement` of the station that posted the job:

| part | credits |
|---|---|
| base | the base value of the kind times `A`, rounded to the nearest credit, plus a random fee of 50 to 250 cr in steps of 50. The fee does not depend on `A` |
| goods | the share of the item value for this kind, rounded down. It does not depend on `A` |
| range | 30 cr times `A` for each km of `leg_m`, rounded to the nearest credit |
| threat | 300 cr for each weapon in `threat`. It does not depend on `A` |

The game selects the length of the route for each job in steps of 2,000 m:

- `Distress` and `Supply`: 6,000 to 16,000 m.
- `Escort`: 12,000 to 16,000 m. A raider follows a target up to 6,000 m from its start position, so a shorter
  route would let it attack the hauler at its start.
- `Salvage` with a wreck of its own: 6,000 to 16,000 m.
- `Bounty` with a raider of its own: 8,000 to 16,000 m, so that the raider does not reach the station.

If a `Salvage` or `Bounty` job uses an existing ship, the length is the real distance, rounded to 100 m. A
`Delivery` has no route. A job from the `PostJob` action of a scenario pays its `reward_cr` as the base part. It
has no range part and no threat part.

A `Supply` job can ask for each `Medical`, `Food`, `Ammo` or `Repair` item. It can also ask for a `Raw`,
`Material` or `Parts` item with an ask price of at most 20 cr. It does not ask for `Contraband` or `Research`
items. The game first selects one of the job types in the table below and then an item for it. The number of items
is 2 to 8, with a maximum total mass of 200 kg and a minimum of one item. This is the smallest cargo of a start
ship. The item sets the title and the task:
|---|---|---|---|
| `Medical` | rescue | `Rescue a stranded crew with <n> <item>` | dock with the ship and bring the items for its injured crew |
| `Food` | resupply | `Resupply a stranded ship with <n> <item>` | dock with the ship and bring food for its crew |
| `Ammo` | rearm | `Rearm a stranded ship with <n> <item>` | dock with the ship and bring ammunition |
| other `Repair` | repair | `Repair a stranded ship with <n> <item>` | dock with the ship and bring items to repair its hull |
| `Raw`, `Material`, `Parts` | supply run | `Supply a stranded ship with <n> <item>` | dock with the ship and bring the items that it needs to continue |

The random fee is 50 to 250 cr. The clusters of the sector set the item categories for `Delivery` and `Salvage`
jobs:

| clusters | item categories |
|---|---|
| `AsteroidRich`, `RockOnly` | `Raw` |
| `PlanetHeavy` | `Food`, `Raw` |
| `DerelictField` | `Parts`, `Repair` |
| none of these | all categories except `Ammo` |

The three `Delivery` jobs of a board ask for different items if there are enough items. If no item has one of these
categories, the board can use each item that a lawful market trades. It does not use `Contraband` or `Research`
items. The number of items is 2 to 8. For `Raw` items it is 8 to 32, in steps of four.

A `Salvage` job uses a derelict with cargo in the sectors around the station and asks for one of its items. It does
not ask for `Research` items. A `Bounty` job uses an active Enemy ship in these sectors. Two jobs do not use the
same target. If no target is free, the job gets its own target, which spawns when the player accepts the job. If no
item is possible for a `Supply` job, the board posts a `Delivery` job.

The player must be docked at an active station to accept or hand in a job. The game refuses to accept a job that you
already accepted or completed, a job after its time limit (`Expired`), and a `Salvage` or `Bounty` job if its target
no longer exists.

When you accept a job, the game spawns its ships. A hauler waits until you are undocked and within 1 km of it. It then
flies to its destination at up to 100 m/s.

A job is done in these cases:

| kind | the job is done when |
|---|---|
| `Delivery` | the items are in your cargo |
| `Salvage` | you undock from the wreck with the items in your cargo |
| `Escort` | the hauler reaches its destination |
| `Distress` | you dock with the ship |
| `Supply` | you dock with the ship and have all items in your cargo |
| `Bounty` | the ship is neutralized or destroyed |

An `Escort` job is lost if the hauler is neutralized or destroyed, or if it loses its thrusters or its flight computer.

Hand in the job at the station that posted it. The game removes the items of a `Delivery` and pays the full reward. The
credits do not come from the station, so the station can always pay. The payment fires `OnCreditsChanged` with the cause
`JobReward` for the ship of the player.

A scenario can react to each step with a [job event](../events/#job-events): `OnJobAccepted`, `OnJobDone`,
`OnJobHandedIn` and `OnJobDropped`. The cause of `OnJobDropped` is `Lost` if the job failed, or `Abandoned` if the
player selected Drop.

The save contains your jobs and the jobs on all boards. On Load, the game checks this data and does not load a save with
invalid jobs. If a sector unloads during an escort job, the hauler continues to its destination when the sector loads
again.

Stations from a `.nova` declaration have no job board. Only generated stations post jobs.

## Base stations

| id | description |
|---|---|
| `base/block_waystation` | Waystation: a station with two decks, about 40 m wide, without weapons. It has a flight computer in the top deck, a second flight computer (`lower_bridge`) in the lower deck and a docking port on the port side (`port_collar`). It has Rebuild, Refit, Trade, Storage and Craft. It is a `.nova` station in `assets/base/stations/base.nova` and has the research nodes that need no other node. The spawn sets its style |

The waystation collapses when it has half of its HP or less, as all stations do.
