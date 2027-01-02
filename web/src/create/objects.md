# Scenario objects

A scenario places objects in the world with
[`SpawnScenarioObject`](../actions/#spawnscenarioobject). It can also place many asteroids with
[`ScatterObjects`](../actions/#scatterobjects). Each object has a `base` block and a `kind`. The
`base` block sets the id, name, position and rotation. The `kind` is one of the nine kinds in
the table. The game removes all these objects when the scenario ends. The `type` filters use
the type name of the kind:

| kind | type name | body | meaning |
|---|---|---|---|
| [`Anchor`](#anchor) | `"anchor"` | static | an invisible point with a gravity well, for orbits and as a target |
| [`Asteroid`](#asteroid) | `"asteroid"` | dynamic | an asteroid that weapons can destroy and gravity can move |
| [`Planet`](#planet) | `"planet"` | static | a planet with terrain that comes from a seed, always with a gravity well |
| [`Spaceship`](#spaceship) | `"spaceship"` | dynamic | a ship with one or more sections, with a player, AI or no controller |
| [`Station`](#station) | `"station"` | dynamic | a [station](../stations/) that does not fly, spawned by id |
| [`Beacon`](#beacon) | `"beacon"` | static | a navigation marker that the player can lock, with a label in the HUD |
| [`IceField`](#icefield) | `"ice_field"` | none | a dense GPU-batched field of small decorative ice shards with no physics or radar signature |
| [`Cloud`](#cloud) | `"cloud"` | static | a cloud of dust or gas that ships fly through, and that blocks the radar |
| [`Light`](#light) | `"light"` | static | a light source for the scene |

Trigger areas are not a kind of object. Create them with the
[`CreateScenarioArea`](../actions/#createscenarioarea) action. A beacon can also have its own
trigger area. See [Beacon](#beacon).

## Anchor

An anchor is an invisible point with a [gravity well](../../wiki/gravity-wells/). You set the
radius of the well. An anchor has no mesh and no collider, and the AI
[obstacle avoidance](#the-controller) ignores it. Use an anchor as the target of an orbit
directive, or as a source of gravity where you do not want a visible body. The radius of an
anchor is the same each time the scenario loads. The radius of a [planet](#planet) comes from
its generated mesh.

An anchor does not move. Only planets and anchors have a gravity well. Asteroids and ships have
no gravity well, but the gravity of planets and anchors moves them.

| field | type | default | meaning |
|---|---|---|---|
| `body_radius` | number | required | the body radius of the gravity well, in meters |
| `mass` | optional number | `none` | the strength of the gravity well, the same value as the `mass` of a [planet](#planet). It is an engine value and does not use kilograms. The gravity well reaches `soi = 20 * sqrt(mass)` meters. With `none`, the anchor has no gravity |

```nova
spawn_scenario_object(
  base = {
    id = "patrol_anchor",
    name = "Patrol Anchor",
    position = (0, 0, 0),
    rotation = (0, 0, 0, 1),
  },
  kind = anchor(body_radius = 800, mass = 30000),
)
```

Weapons cannot hit or destroy an anchor. It does not move, and it does not fire destruction
events.

## Asteroid

In `.nova`, `spawn_asteroid` uses two ids. `id` is the name of the spawned object, and `asteroid`
is the asteroid design. For the event `OnAsteroidMined`, the filter
`asteroid(id = mod/blueprint)` compares the id of the asteroid design.

An `asteroid` declaration contains only its `kind`. Its `texture` and `destroy_sound`
come from an `asteroid_presentation` with the same id in a `*.content.nova` file:

```nova
asteroid_presentation {
  id = "my_mod/iron_rock",
  texture = "dep://base/textures/asteroid.png",
  destroy_sound = "dep://base/sounds/destroy_rock.wav",
}
```

The game finds it in dependency order, in the same way as a
[section presentation](../sections/#nova-sections). Lint and load report these errors:
`missing_asteroid_presentation`, `orphan_asteroid_presentation`,
`duplicate_asteroid_presentation`, `foreign_asteroid_presentation` and
`asteroid_presentation_collision`.

An asteroid gets its shape from generated noise. `radius` sets the size of the mesh, of the
collider and of the radar signature. Weapons and mining beams can cut and destroy each asteroid.
An asteroid is a dynamic body. It has no gravity well, but the gravity of a [planet](#planet) or
an [anchor](#anchor) moves it. If a body must stay for the complete scenario, use a
[planet](#planet).

| field | type | default | meaning |
|---|---|---|---|
| `design` | string | required | the id of the `.nova` asteroid design, such as `"base/rock"`. `OnAsteroidMined` rules use this id to select the mined ore, and `filter asteroid(id = ..)` compares it. See [asteroid drops](../cargo/#asteroid-drops). If no `.nova` file declares the design, `content lint` reports an error and the scenario does not start |
| `radius` | number | required | the nominal radius in meters. It also sets how much damage the asteroid can take. See [Choose the size of an asteroid target](#choose-the-size-of-an-asteroid-target). The real mesh can reach up to 6x this radius, which is important for [`min_separation`](../actions/#scatterobjects) |
| `initial_velocity` | 3-tuple | required | the start velocity in meters per second, `(x, y, z)`. With `(0.0, 0.0, 0.0)` the asteroid starts without movement. A gravity well in range still pulls it |
| `texture` | asset ref | required | `dep://base/textures/asteroid.png` selects the standard look. With another texture, the asteroid shows the light and dark detail of that image in the colours of its kind. |
| `kind` | string | required | the surface look: `"rock"`, `"metal"`, `"ice"` or `"carbon"`. It must be the same as the kind of the `design`. It has no default value and does not change mining |
| `destroy_sound` | optional asset ref | `none` | the sound when the asteroid is destroyed (`"dep://base/sounds/destroy_rock.wav"`). If you omit it, there is no sound |
| `lock_signature` | optional number | `none` | the radar signature in meters. It must be finite and above zero, or `content lint` reports an error and the scenario does not load. With `none`, it is 100 m plus half of the real mesh radius, so large asteroids have a longer lock range. The lock range is 30 times the signature. Each asteroid also blocks radar for objects behind it. See [line of sight](#radar-line-of-sight) |
| `seed` | optional number | `none` | the seed of the shape. The same seed always gives the same shape. With `none`, the game makes the seed from the `id` of the object, so the shape is also the same on each load. [`ScatterObjects`](../actions/#scatterobjects) sets this seed from its own seed |

```nova
spawn_scenario_object(
  base = { id = "boulder", name = "Boulder", position = (2500, 0, 0), rotation = (0, 0, 0, 1) },
  kind = asteroid(
    design = "base/rock",
    radius = 200,
    initial_velocity = (0, 0, 0),
    texture = "dep://base/textures/asteroid.png",
    kind = "rock",
  ),
)
```

The base game declares the asteroid designs `base/rock`, `base/metal`, `base/ice` and
`base/carbon`. Each gives one ore for each corner that the player cuts off. The base manifest lists the design ids for generated
asteroids and the default design of the editor. See [Base content](../base-content/).

<a id="what-a-rock-is-made-of"></a>
### Asteroid kinds and surface look

`kind` sets only the look of the surface. The `design` sets which ore the asteroid gives. The
impact sound is the same for all asteroids.

| kind | look |
|---|---|
| `"rock"` | stone with bands of warm brown and cool grey |
| `"metal"` | nickel-iron: grey metal with bright lines |
| `"ice"` | water ice: pale blue and glossy, with cracks |
| `"carbon"` | carbon: almost black and matte |

With the standard texture, all kinds show colour bands from the
seed and flat lighting. They do not show the texture image. The game compares the full asset
path to find the standard texture. A mod can use its own image. The image then gives the light
and dark detail, and the kind gives most of the colour.

`kind` is required. An asteroid without a `kind` does not load. If the `kind` does not exist,
`content lint` reports an error and the scenario does not start.

[`ScatterObjects`](../actions/#scatterobjects) lists its designs and kinds one time, in
`asteroid_designs`, and uses them for all asteroids that it spawns.

An asteroid has no HP value. Each hit removes some material, and pieces that break off become
debris. When no connected piece is large enough, the asteroid is destroyed. The game then fires
[`OnDestroyed`](../events/#ondestroyed) with the id of the asteroid and the type `"asteroid"`.

<a id="sizing-a-rock-you-want-shot"></a>
### Choose the size of an asteroid target

Only `radius` sets how much damage an asteroid can take. One HP of damage removes 125 m3 of
material, on each asteroid. This is 8 HP for 1,000 m3. The volume grows with the cube of the
radius. If you double the radius, the player needs about eight times as long to destroy the
asteroid.

The base Kinetic PDC turret deals 4.0 damage per round and fires 100 rounds per second. This removes
50,000 m3 per second. An asteroid with `radius = 30` needs about 2.4 minutes of continuous fire. An asteroid
with `radius = 3` needs less than one second. These times use the real mesh, which reaches
several times the nominal radius.

Choose the radius for the time that you want the fight to take. The two targets of the Example Mod
use `radius = 2.5` and `radius = 3`, so the player can destroy them quickly.

<!-- Numbers verified against crates/nova_gameplay/src/integrity/carve.rs (DAMAGE_PER_UNIT_VOLUME 8.0 per cubic world unit :83, mark_radius :264-277) and crates/nova_authoring/src/base_content/sections/turret.rs (KINETIC_PDC_BULLET_DAMAGE 4.0, GATLING_FIRE_RATE 100.0). Tutorial radii from assets/mods/example/example.nova (:229, :244). -->

## Planet

A planet gets its terrain, colours and polar cap from its type and its seed. The type decides
which kinds of ground are possible, such as mountains, basins and seas. The seed decides which of
them the planet has and where they are. You do not need textures.

Use a planet for each large body. An [asteroid](#asteroid) with a very large radius still looks
like an asteroid.

Weapons cannot damage or destroy a planet. Its gravity well stays for the complete scenario.

The target viewfinder and the Map show the `name` from `base`. The name is required. If it is blank,
`content lint` reports an error and the scenario does not load.

| field | type | default | meaning |
|---|---|---|---|
| `planet_type` | type name | required | `barren_rock`, `dust_world`, `ice_world`, `volcanic`, `greenhouse`, `temperate` or `gas_giant`. Another name is a load error |
| `radius` | number | required | the average radius in meters. The outer body radius is `radius` plus the relief height (`radius * (1 + relief_fraction)` when `relief` is omitted). |
| `seed` | number | required | the seed for the biomes, the polar cap, the colours and the terrain. The same type and seed always give the same planet |
| `mass` | number | required | the strength of the gravity well, as for an [anchor](#anchor): `mass = (soi / 20)^2` for a reach `soi` in meters. Each planet has a gravity well, also a small planet |
| `relief` | optional number | `none` | the height of the highest ground above the average radius, in meters. With `none`, the type sets it: 2% of the radius for `greenhouse` and `gas_giant`, and 6% for `volcanic`, for example. It must be above 0 and smaller than the radius |
| `sea_level` | optional number | `none` | the height of the flat surface, from 0 to 1. A value above 0 sets the water level on `temperate`, the lava level on `volcanic`, and the lowest ground on other types. `0` removes the water, the lava or the flat ground. With `none`, the type sets it. A `gas_giant` has no ground, so a value for it is a `content lint` error and the scenario does not load |
| `lock_signature` | optional number | `none` | the radar signature in meters. It must be finite and above zero, or `content lint` reports an error and the scenario does not load. With `none`, it is ten times the outer radius (`radius` plus relief height), so the player can lock a planet from very far away. A planet also blocks radar for objects behind it. See [line of sight](#radar-line-of-sight) |
| `ring` | optional group | `none` | a flat ring around the planet. It needs `inner_radius` and `outer_radius`, both in meters from the centre of the planet. See [Planet rings](#planet-rings) |

```nova
spawn_scenario_object(
  base = { id = "planetoid", name = "Planetoid", position = (2500, 0, 0), rotation = (0, 0, 0, 1) },
  kind = planet(radius = 950, planet_type = dust_world, seed = 7, mass = 27000),
)
```

<a id="sizing-a-planet"></a>
### Choose the size of a planet

Set `radius` to the mean radius in meters and `relief` to the maximum height above it in meters.
The mesh of an asteroid reaches three to six times its nominal radius, while a planet's outer
body radius is `radius` plus its relief height (`radius * (1 + relief_fraction)` when `relief`
is omitted). The game uses this outer radius for the gravity well, the sphere of influence, the
orbit of [`OrbitShip`](../actions/#orbitship), and the stop distance of
[GOTO](../actions/#moveshipto).

If you replace an asteroid with a planet, do not copy the radius. An asteroid with a `radius` of
200 has a body with a diameter of about 1 km or more. A planet that replaces it needs a larger
`radius`, for example 950. With 200, the planet is much smaller, and the distances around it
change too.

The mesh of a planet uses facets of about 20 m. A `gas_giant` has a smooth surface. For a radius
above about 1.4 km, the facets are larger. The editor shows a preview with less detail.
Craters, water, lava, clouds and atmosphere do not change the collision sphere, and ships cannot
land on them.

<a id="planet-rings"></a>
### Planet rings

Any planet can have a ring:

```nova
kind = planet(radius = 1400, planet_type = gas_giant, seed = 12, mass = 60000, ring = { inner_radius = 1900, outer_radius = 3200 }),
```

`inner_radius` must be larger than the outer radius of the planet (`radius` plus relief height), and
`outer_radius` must be larger than `inner_radius`. If not, `content lint` reports an error and the
scenario does not load.

The seed of the planet sets the tilt of the ring, and the ring takes its colours from the planet. On a
`gas_giant` the ring is in line with the cloud bands. The planet puts its shadow on the ring.

From far away the ring is a flat disc. Near the camera the disc fades out, and many small pieces of
rock and ice appear in the same colours. The disc and the pieces are only a picture: they have no
collision, and ships, shots and radar go through them.

In the open world, some gas giants have a ring, with a few real asteroids in it that you can mine.

<a id="picking-a-type"></a>
### Planet types

Each type has its own colours and terrain. The seed changes the biomes, the polar cap and the
colours, so two planets of the same type can look different.

| type | default look |
|---|---|
| `barren_rock` | grey stone with craters, dark plains and stepped highlands |
| `dust_world` | yellow-brown dunes and red-brown flat hills, with thin ice at the poles |
| `ice_world` | blue cracks, raised ice shelves and flat ice basins |
| `volcanic` | dark basalt with glowing lava channels |
| `greenhouse` | pale yellow and cream bands with low relief |
| `temperate` | deep and shallow water, green continents, ice caps and a thin atmosphere |
| `gas_giant` | smooth clouds in tilted bands of purple, pink and cream, with three storms and no ground |

<!-- Fields verified against crates/nova_scenario/src/objects/planet_type.rs (PlanetConfig, PlanetRing, PlanetType::relief, sea_level) and the lint in crates/nova_scenario/src/lint/scenario.rs (check_planet). -->

## Spaceship

A `spaceship` object spawns one ship. The object sets the position, the controller and the
allegiance. The [ship design](../ships/) sets the section layout. You can name a design by its id or
write it inline.

| field | type | default | meaning |
|---|---|---|---|
| `design` | design source | required | `prototype(id = "base/interceptor")` uses a [ship design](../ships/) by id. It can also have `section_patches` for this spawn. `inline(..)` contains a design for only this spawn (below) |
| `section_damage` | map | `{}` | the sections that are damaged or lost when the ship spawns, by section id. See [Section damage](#section-damage) |
| `controller` | controller | required | who controls the ship: the player, the AI or nobody. See [The controller](#the-controller) |
| `initial_velocity` | 3-tuple | required | the start velocity in meters per second, `(x, y, z)`. With `(0.0, 0.0, 0.0)` the ship starts without movement. A gravity well in range still pulls it |
| `initial_spin_degrees` | 3-tuple | `(0.0, 0.0, 0.0)` | the start spin in degrees per second about the world axes, `(x, y, z)`. A wreck with no docking port keeps its spin. The spin of a wreck with a port decreases to zero, so that a ship can dock with it |
| `allegiance` | optional side | `none` | the side of the ship, such as `neutral`. If you omit it, a player ship is on the side of the player and an AI ship is hostile |
| `capabilities` | capability set | all on | the controls and systems that this ship can use (below). If you omit it, the ship can use all of them |
| `inventory` | stock | required | the items in the cargo of the ship when it spawns (below) |
| `lootable` | bool | required | with `true`, a docked ship can Take items from this ship, even if this ship was not neutralized. If it also has `controller = none`, the ship is a derelict. Only its hull and docking ports work, a docked player controls both ships together, and the player can Strip or Refurbish it. With `false`, a docked ship can Take items only after this ship is neutralized. Give is always possible |
| `credits` | whole number | required | the credits of the ship when it spawns. A docked player can Buy from and Sell to each ship that is not neutralized and not lootable. The ship pays with these credits. Base content gives `2000` to a ship with a crew and `0` to a derelict |

`design = inline(..)` contains the section list and the required `voice` for a
[one-off design](../ships/#one-off-designs). It does not accept `section_patches`. The optional
`look` is a field of the spawn, next to `design`, for example
`look = { style = "base/armoured" }`. If you omit `look`, the ship has the default plate colours
and no decoration.

### Capabilities

`capabilities` sets which controls and systems the ship can use. Each field is `true` if you omit
it. Omit the complete block for a ship that can use all of them. A destroyed controller section
stops the steering of the ship, but it does not change the capabilities.

| field | default | meaning |
|---|---|---|
| `stop_enabled` | `true` | STOP: turn against the direction of flight and use the thrusters until the ship stops |
| `goto_enabled` | `true` | GOTO: fly to the locked navigation target and stop near it |
| `orbit_enabled` | `true` | ORBIT: fly a circular orbit in a gravity well |
| `lock_enabled` | `true` | LOCK: use radar and lock a combat target |
| `rcs_enabled` | `true` | RCS: move the ship slowly without turning it |
| `point_defense_enabled` | `true` | point defense: turrets shoot at incoming torpedoes automatically. On the player ship, a raised weapon or a combat lock takes the turrets that have a key. A turret with no key in `input_mapping` stays on point defense |
| `dock_enabled` | `true` | DOCK: connect a docking port to a docking port of the locked ship |

```nova
// A ship with flight and targeting commands disabled.
capabilities = {
  stop_enabled = false,
  goto_enabled = false,
  orbit_enabled = false,
  lock_enabled = false,
  rcs_enabled = false,
},
```

The [`SetShipCapability*`](../actions/#ship-capabilities) actions change these values while the
scenario runs. A tutorial can use them to enable one control at a time. `dock_enabled` has no
action, so you can set it only at spawn.

### Inventory

`inventory` sets the items that the ship carries when it spawns. It is a map from the item id to
the number of items. In `.nova`, write `inventory = { "base/HullPlate" = 8 }` with quotes around the id. The field
is required. For an empty cargo, write `inventory = {}`.

Lint and load report an error for a count of `0`, for an item that appears twice, for an item
that no loaded mod defines, and for items that are too heavy for the cargo. The cargo of a ship
is 100 kg for each hull section.

The player can use the items in these ways:

- The Inventory tab shows the items.
- A repair in the Hull tab uses hull plates.
- Each weapon that is not firing reloads with its ammunition item from this inventory. See
  [Turret `reload`](../sections/#turret).
- A docked player can Give items to each ship, and can Take items from a neutralized or
  `lootable` ship. The items must fit in the cargo of the ship that receives them.
- A docked player can Buy items from each other ship at the ask price and Sell items at the bid
  price. The credits move between the two ships immediately. A ship can sell only the items
  that it carries, and a buyer can spend only the credits that it has. The stock of a ship does
  not refill.
- A player who is not docked and has a [cargo intake](../sections/#cargo-intake) can Jettison
  items in canisters and collect canisters.

A scenario adds and removes items with [`GiveItems`](../actions/#giveitems) and
[`TakeItems`](../actions/#takeitems). Only the Open World in the desktop version saves the items
and credits. In all other scenarios, they return to their start values when the scenario loads
again.

This table shows the items of the base game. A mod can add items with its own ids, and ships,
canisters and trades can use them in the same way. Base content uses these items in repair rules,
weapon ammunition, [asteroid cargo tables](../cargo/), recipes and stock tables. A mod that
depends on `base` can replace these items. See [Content files](../mod-files/#content-files).

| Item | Mass | Category | Lot | Ask | Bid |
| --- | --- | --- | --- | --- | --- |
| `base/HullPlate` | 10 kg | Repair | 1 | 40 | 30 |
| `base/PdcRound` | 0.2 kg | Ammo | 100 | 10 | 7 |
| `base/RailSlug` | 20 kg | Ammo | 1 | 40 | 30 |
| `base/Torpedo` | 150 kg | Ammo | 1 | 400 | 300 |
| `base/StoneOre` | 10 kg | Raw | 1 | 4 | 3 |
| `base/IronOre` | 10 kg | Raw | 1 | 16 | 12 |
| `base/WaterIce` | 10 kg | Raw | 1 | 12 | 9 |
| `base/CarbonOre` | 10 kg | Raw | 1 | 8 | 6 |
| `base/Rations` | 2 kg | Food | 1 | 8 | 6 |
| `base/Medkit` | 2 kg | Medical | 1 | 60 | 45 |

Ask and Bid are the prices in credits for one lot of items. They are the same on each ship. If
the player trades a part of a lot, the price is the same part of the lot price. The game rounds it
up for a Buy and down for a Sell. The player cannot Sell a number of items with a price that
rounds down to 0 cr. All items in this table except the PDC round have a lot of 1.

The base game also has seven `Material` items and eight `Parts` items. A ship can make five of the
`Material` items from ore without research. For the other two, the player must unlock the recipe
with a research node, or use a station of the correct tier. `Parts` are made from materials, and
the build recipes of sections use them (see [Build recipe](../sections/#build-recipe)). A mod can
replace these items or use its own items in its recipes. All these items have a lot of 1. The tier
in the table is the tier of the base recipe. See [Recipes](../mod-files/#recipes) for the format.

| Item | Mass | Category | Ask | Bid | Made by |
| --- | --- | --- | --- | --- | --- |
| `base/IronPlate` | 16 kg | Material | 40 | 30 | 2 `base/IronOre`, T1 |
| `base/Graphite` | 16 kg | Material | 20 | 15 | 2 `base/CarbonOre`, T1 |
| `base/Water` | 10 kg | Material | 15 | 11 | 1 `base/WaterIce`, T1 |
| `base/Ceramic` | 20 kg | Material | 28 | 21 | 2 `base/StoneOre`, 1 `base/Water`, T1 |
| `base/Silicon` | 12 kg | Material | 35 | 26 | 2 `base/StoneOre`, 1 `base/Graphite`, T1 |
| `base/Steel` | 40 kg | Material | 124 | 93 | 2 `base/IronPlate`, 1 `base/Graphite`, T2 |
| `base/CarbonFibre` | 20 kg | Material | 75 | 56 | 3 `base/Graphite`, T3 |
| `base/Frame` | 30 kg | Parts | 100 | 75 | 2 `base/IronPlate`, T1 |
| `base/Panel` | 30 kg | Parts | 84 | 63 | 1 `base/IronPlate`, 1 `base/Ceramic`, T1 |
| `base/Mechanism` | 40 kg | Parts | 124 | 93 | 2 `base/IronPlate`, 1 `base/Graphite`, T1 |
| `base/Circuit` | 10 kg | Parts | 94 | 70 | 1 `base/Silicon`, 1 `base/IronPlate`, T1 |
| `base/Nozzle` | 50 kg | Parts | 95 | 71 | 2 `base/Ceramic`, 1 `base/Graphite`, T1 |
| `base/Capacitor` | 40 kg | Parts | 84 | 63 | 2 `base/Graphite`, 1 `base/Ceramic`, T1 |
| `base/ArmorPlate` | 50 kg | Parts | 190 | 142 | 1 `base/Steel`, 1 `base/Ceramic`, T2 |
| `base/Composite` | 60 kg | Parts | 342 | 256 | 2 `base/CarbonFibre`, 1 `base/Steel`, T3 |

A generated station has the `Material` and `Parts` items in stock that its advancement allows. See
[Craft](../stations/#craft).

The base game has one [consumable](../mod-files/#consumables) item. A mod can replace the item or
its use rule. It has a lot of 1.

| Item | Mass | Category | Ask | Bid | Use |
| --- | --- | --- | --- | --- | --- |
| `base/RepairKit` | 20 kg | Repair | 120 | 90 | `Repair`, the Inventory **Use** button |

The base game has one `Contraband` item. A mod can add more `Contraband` items. A lawful market
does not buy or sell any of them.

| Item | Mass | Category | Ask | Bid |
| --- | --- | --- | --- | --- |
| `base/UnmarkedCores` | 10 kg | Contraband | 300 | 240 |

The market of a generated station of a lawful civilization does not buy or sell `Contraband`
items. A ship that carries one can still dock at the station, and the station can store the item.
Stations that are not lawful buy and sell it like other items. No station has it in stock at the
start, and no job asks for it. Ships with the `base/salvage_broker` profile sell it. Half of the
intact generated scavenger ships carry one unit.

Kinetic and Pierce turrets both use `base/PdcRound`. The turret sets the damage type of the round.
The Serpent, Lance and Dart torpedo bays all use `base/Torpedo`. The torpedo bay sets how the
torpedo flies.

```nova
// The open world's derelict: nobody aboard, free to loot.
controller = none,
allegiance = neutral,
inventory = { "base/HullPlate" = 8 },
lootable = true,
credits = 0,
```

<!-- Fields: crates/nova_scenario/src/objects/spaceship.rs (`SpaceshipConfig::inventory`,
     `SpaceshipConfig::lootable`, which inserts `LootableShipMarker`, and `DerelictShipMarker` on a ship
     nobody flies, in `insert_spaceship_sections`, and `SpaceshipConfig::credits`,
     which `spaceship_scenario_object` inserts as `ShipCredits`).
     Trade: crates/nova_gameplay/src/inventory.rs `plan_item_trade`.
     Parse: crates/nova_gameplay/src/inventory.rs (`ShipInventoryStock` Deserialize).
     Cargo: crates/nova_scenario/src/objects/ship_design.rs
     (`ResolvedShipDesign::cargo_capacity_g` :402, `HULL_SECTION_CARGO_G` :393);
     overstock lint in crates/nova_scenario/src/lint/ship.rs
     `check_object_prototypes`. Item catalog: crates/nova_gameplay/src/inventory.rs
     `ItemDesign` (`mass_g`, `category`, `market`: `ItemMarketType`);
     recipes: crates/nova_gameplay/src/crafting.rs `RecipeDesign`; the base
     catalog's values: crates/nova_authoring/src/base_content/items.rs
     `item_catalog`. Lot pricing: crates/nova_gameplay/src/market.rs
     `ItemPrice::buy_cr`, `ItemPrice::sell_cr`. -->

### Section patches

`section_patches` changes sections of a catalog design for only this spawn. The keys are the
section ids of the design. Lint reports an error if the design has no section with this id, or if
the patch is for another kind of section.

| field | type | default | meaning |
|---|---|---|---|
| `position` | 3-tuple | inherit | the new position of the section |
| `rotation` | 4-tuple | inherit | the new rotation of the section |
| `config` | section patch | inherit | the changes to the config of the section ([the patch](#the-sections-list)) |

### Section damage

`section_damage` spawns a ship that already took damage. The keys are the section ids of the
design:

```nova
section_damage = {
  "hull_port" = destroyed,
  "hull_bow" = damaged(health = 0.4),
},
```

| value | meaning |
|---|---|
| `damaged(health = ..)` | the section spawns with this share of its full health, more than `0` and less than `1`. The player can repair it |
| `destroyed` | the section does not spawn. The ship keeps it in its design, so the player can rebuild it on the Hull page. There is no explosion and no debris, and no event fires |

A damaged section shows cracks and sparks where the skin plates of the ship do not cover it.

Lint reports an error in these cases:

- The design has no section with the id.
- `health` is not between `0` and `1`.
- A ship with a player or AI controller has no flight computer left.
- The sections that are left are not all connected.
- The sections that are left have 10 % of the full health of the ship or less. Such a ship falls
  apart at once.

This is a short example of a player ship:

```nova
spawn_scenario_object(
  base = {
    id = "player_spaceship",
    name = "Player Ship",
    position = (0, 0, 0),
    rotation = (0, 0, 0, 1),
  },
  kind = spaceship(
    // The shipped interceptor, by id, with this spawn's own flight
    // computer hardened; every other interceptor is untouched.
    design = prototype(
      id = "base/interceptor",
      section_patches = { bridge = { config = { integrity = 500 } } },
    ),
    controller = player(input_mapping = { pdc_port = [mouse(left)] }),
    initial_velocity = (0, 0, 0),
    inventory = {},
    lootable = false,
    credits = 2000,
  ),
)
```

This is a design for only one spawn, written inline:

```nova
kind = spaceship(
  design = inline(
    sections = [
      {
        id = "bay",
        position = (0, 0, 0),
        rotation = (0, 0, 0, 1),
        source = prototype(id = "base/torpedo_section"),
      },
    ],
    voice = { warn_hull_fraction = 0.0 },
  ),
  controller = none,
  initial_velocity = (0, 0, 0),
  inventory = {},
  lootable = false,
  credits = 2000,
),
```

This is a short example of an AI ship:

```nova
spawn_scenario_object(
  base = { id = "raider_1", name = "Picket", position = (0, 0, -3000), rotation = (0, 0, 0, 1) },
  kind = spaceship(
    design = prototype(id = "base/patrol_picket"),
    controller = ai(patrol = [(0, 0, -3000), (800, 0, -2200)], engage_delay = 8),
    initial_velocity = (0, 0, 0),
    inventory = {},
    lootable = false,
    credits = 2000,
  ),
)
```

If the ship id does not exist, the game writes an error to the log and spawns an object without
sections. The game does not stop.

### The controller

| variant | meaning |
|---|---|
| `none` | nobody controls the ship, and it stays at its position |
| `player(..)` | the player controls the ship |
| `ai(..)` | the AI controls the ship |

`player(..)` fields:

| field | type | default | meaning |
|---|---|---|---|
| `input_mapping` | map | `{}` | the keys and buttons of each section, by section id: `{ "turret_port": [ mouse(left) ] }`. The values are `keyboard(<key_code>)`, `mouse(<mouse_button>)` or `gamepad(<gamepad_button>)`. You cannot use modifier keys. Each `Mining` section of the ship needs its own entry, and two `Mining` sections cannot use the same button. If not, lint reports an error and the ship does not load |

A `.nova` `spawn_ship` with `controller = player` gives the sections of the ship the standard keys
for weapons and mining beams.

If `player(..)` contains a field that is not in this table, the game reports a load error with the
name of the field.

`ai(..)` fields:

| field | type | default | meaning |
|---|---|---|---|
| `patrol` | list of 3-tuples | `[]` | the positions in meters that the ship visits in a loop while it detects no hostile target. With an empty list, the ship stays at its position. The autopilot flies around solid bodies, ships and stations on the way, for patrol routes and for helm orders. The clearance is the radius of the body, plus the radius of this ship, plus `avoid_margin`. The autopilot does not avoid beacons, the target of the flight, ships docked to the target, the leader of this ship, or its escorts |
| `patrol_stops` | list of numbers | `[]` | the time in seconds that the ship waits at each `patrol` position, in the same order. With `[]`, the ship does not wait. The list must have the same length as `patrol`, and the values must be finite and not negative. If not, lint reports an error and the spawn fails |
| `orbit` | optional well target | `none` | the gravity well that the ship orbits when it does not fight. `authored("planetoid")` names a planet or an anchor of this scenario. Lint reports an error if the id does not exist. `nearest_to_ship` selects the loaded gravity well that has the strongest effect on the ship, or the nearest one, if a stable orbit is possible. It selects again after each fight. If there is no such gravity well, the ship drifts and tries again. If you set both `orbit` and `patrol`, the ship uses `orbit` |
| `sensor_range` | optional number | `none` | the maximum radar range of the ship in meters. The default is 20,000 m. The ship detects a target inside `min(sensor_range, target signature x 30)`, so a larger value does not help with a target that has a small [signature](../../wiki/targeting-radar/#lock-ranges). With `0`, the ship detects nothing. A ship without a working flight computer also detects nothing. `sensor_range` sets what the ship can detect, and `engage_range` sets when it attacks |
| `engage_range` | optional number | `none` | the distance in meters at which the ship stops its patrol or orbit and attacks a hostile target. The default is 4,000 m. The ship also needs a clear line of sight. Behind a planet, it does not detect the target. See [line of sight](#radar-line-of-sight) |
| `standoff_clearance` | optional number | `none` | the distance in meters that the ship keeps between its hull and the hull of its target during a fight. The default is 1,000 m. The game adds the radius of both ships, so the visible distance is the same for small and large ships. With `0`, the ship flies until the hulls touch. This field does not change the weapon range. For navigation, use `arrival_standoff` |
| `pd_range` | optional number | `none` | the distance in meters at which the turrets start to shoot at an incoming hostile torpedo. The default is 1,500 m. The turrets reach about 1,800 m, so a larger value only wastes ammunition |
| `waypoint_slack` | optional number | `none` | how near the ship must come to the stop point of a patrol position before it flies to the next one, in meters. The default is 250 m. The ship drifts a little when it stops, so use a small value above zero for an exact route |
| `avoid_margin` | optional number | `none` | the distance in meters that the autopilot keeps between this ship and bodies or other ships on its route. The default is 200 m. It applies to patrols, helm orders and GOTO of the player. The game adds the radius of this ship, so the visible distance is the same for small and large ships. With `0`, the ship passes very near the surface |
| `arrival_standoff` | optional number | `none` | the distance in meters between the hull of this ship and the surface of the GOTO target when it stops. The default is 500 m. With `0`, the hull stops at the target. If the ship must fly very near its patrol positions, use a small value here and a small `waypoint_slack`. The ship turns to the next position at `hull + margin + slack` |
| `leash` | optional number | `none` | the radius in meters of the area in which the ship fights. The ship stops the fight when it is outside this radius. With `none`, there is no limit |
| `engage_delay` | optional number | `none` | the time in seconds after the spawn in which the ship does not attack. It follows its patrol or orbit during this time. If the ship takes damage, the delay ends immediately. Use it to give the player time to see an enemy that arrives |
| `detection_seconds` | optional number | `none` | the seconds of clear sight needed to detect a hostile ship within engage range. The default is 3 s. Use `0` for instant detection. Out of sight, suspicion drains 2 times slower than it builds. After a full detection the observer stays alert and searches: the alert drains 5 times slower than it builds, and one clear look at any hostile fills it again. A target more than 25% beyond engage range counts as out of sight. The observer does not fire while sight is blocked |
| `non_combatant` | bool | `false` | with `true`, a ship with weapons does not fight. It still patrols, orbits, avoids obstacles and keeps its position, but it does not select a target or fire |
| `order_interruption` | optional policy | `none` | when the ship can stop a [helm order](../actions/#helm-orders) to fight: `on_hostile_contact` when it has a hostile target, or `on_damage` when it takes damage. If you omit it, the ship always completes the order |

The HUD shows a bar over each AI ship, unless its `detection_seconds` is `0`: yellow with `?` while
it is suspicious, red with `!` after it has detected the player. A sentry that takes
a hit can defend itself immediately. Point defense also works while a sentry is suspicious.

An AI ship without a turret, torpedo or railgun section does not fight. It follows its patrol or
orbit and does not attack. You do not need to set a field for this. Its `allegiance` still decides
which ships attack it. For example, you can use it as a convoy that the player must defend.

Set `non_combatant = true` for a ship that has weapons but must not fight, such as a military
escort in a story scene. Do not use a long `engage_delay` or a small `engage_range` for this. The
delay ends, or a target comes into range, and then the ship attacks.

If the scenario must control each move and shot of a ship, use `controller = none` with the
[helm orders](../actions/#helm-orders) and [forced fire](../actions/#forced-fire) actions. Such a
ship does only what these actions tell it.

Helm orders also work on an AI ship. The ship follows its AI until it gets an order, completes the
order, and then follows its AI again. By default, the ship does not stop an order to fight. Use
`order_interruption` to change this.

The values of `allegiance` are `player`, `enemy` and `neutral`. The sides `player` and `enemy` are
hostile to each other. A `neutral` ship is not hostile to any side, but explosions can still damage
it. To change the side while the scenario runs, use [`SetAllegiance`](../actions/#setallegiance).

### The sections list

Each entry places one section relative to the root of the ship:

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | the id of the section in this ship. `input_mapping` uses it. Base ships have ids such as `"pdc_forward_port"` |
| `position` | 3-tuple | required | the offset from the root of the ship in build cells. One cell is 10 m. All other positions on this page are in meters |
| `rotation` | 4-tuple | required | the rotation relative to the root of the ship. The link points turn with the section |
| `source` | source | required | `prototype(id = "<id>")` uses a section from the [catalog](../base-content/#section-prototypes) and can have a `patch`. `inline(..)` contains a complete section config. See [Ship sections for mods](../sections/) |

A `prototype` can have a `patch`. The patch changes some values of the catalog section. If you omit a
field, the section keeps the value of the prototype. A new value replaces it. For an
optional field, `none` removes the value. An `inline` source has no patch, because you write all its
values directly.

| field | type | default | meaning |
|---|---|---|---|
| `integrity` | optional number | inherit | the current and maximum HP of the section at the start |
| `kind` | optional kind patch | inherit | the changes for one kind of section: `turret(..)`, `torpedo(..)`, `railgun(..)`, `thruster(..)`, `controller(..)`, `hull()`. The kind must be the same as the kind of the prototype, or lint reports an error |

A patch can change these fields of each kind:

| kind | fields |
|---|---|
| `Thruster` | `magnitude` |
| `Controller` | `steering_lag`, `max_torque` |
| `Turret` | `muzzle_speed`, `projectile_lifetime`, `bullet_damage`, `bullet_kind`, `ammunition`, `reload`, `muzzles` (per-barrel `fire_rate`, keyed by muzzle id) |
| `Torpedo` | `fire_rate`, `spawner_speed`, `projectile_lifetime`, `arm_time`, `arm_distance`, `nav_constant`, `blast_radius`, `blast_damage`, `ammunition`, `reload` |
| `Railgun` | `charge_seconds`, `slug_speed`, `slug_damage`, `slug_power`, `rake_radius`, `slug_lifetime`, `recoil_impulse`, `ammunition`, `reload` |
| `Hull` | no special fields. Use the common field `integrity` |

A patch cannot change the art, the colliders, the sockets, the link points, the turret joints, the
kind or the source of the section. These always come from the prototype.

The Mod Editor writes these patches for you. A part from the parts gallery keeps a reference to its
catalog part. When you change a field, the editor marks this field and stores only the change. The
mark has a reset button that removes the field from the patch. The ship then uses the value of the
catalog part again. If the catalog part changes later, each ship without a change to that field gets
the new value. A turret with more than one barrel shows a group of fields for each muzzle id. The
keys of `muzzles` are these ids. If a patch cannot store a change, the editor saves a complete
`inline` copy of the section.

```nova
// A catalog mount that carries one dry magazine on this build.
{
  id = "turret_port",
  position = (1.2, 0.7, 0.5),
  rotation = (0, 0, 0, 1),
  source = prototype(
    id = "base/pdc_kinetic_turret_section",
    patch = {
      integrity = 90,
      kind = turret(
        ammunition = limited(200),
        reload = disabled,
        muzzles = { main = { fire_rate = 80 } },
      ),
    },
  ),
},
```

Lint checks the structure of each ship. All sections of a ship must connect through their link
points. Two sections must not overlap unless they connect directly to each other. If they
overlap, lint reports an error.

## Station

A `station` object spawns one station. A station does not fly and stays at its position. The
[station design](../stations/) sets its sections, its services and its stock. You can name a design by
its id or write it inline. Players can dock at a station, trade with it and shoot off its sections,
as with a ship. Its AI aims the turrets but does not move the station. Its only capabilities are
docking and, while the station is active, point defense.

| field | type | default | meaning |
|---|---|---|---|
| `design` | source | required | `prototype("<id>")` uses a [station design](../stations/) by id. If no loaded content has this id, lint and load report an error. `inline(..)` contains all `design` fields of the station, and lint checks them in the same way as a `Station` item |
| `advancement` | number | required | the advancement of the station, from 0 to 1. It sets the tier and the credit refill of the station: `T1` below 0.25, `T2` from 0.25, `T3` from 0.5 (see [Craft](../stations/#craft)). A generated station uses the advancement of its civilization |
| `inventory` | stock | required | the items in the cargo of the station when it spawns, in the [inventory format](#inventory). They must fit in the cargo (100 kg for each hull section), and each item must have a price |
| `credits` | whole number | required | the credits of the station when it spawns. It uses them for trade |
| `allegiance` | side | required | the side of the station: `player`, `enemy` or `neutral`. Player and enemy stations fire at hostile sides. A neutral station fires only at a side that hit it first |
| `derelict` | bool | required | with `true`, the station is a derelict. Its systems do not work, and the player can Take items from its cargo |
| `initial_velocity` | 3-tuple | required | the start velocity in meters per second. In the gravity well of a planet or an anchor, it must be the speed of a circular orbit (`station_orbit_velocity`), with a tolerance of 5 percent. Outside all gravity wells, it must be `(0.0, 0.0, 0.0)`. Another value is an error at lint and at load. See [How a station behaves](../stations/#how-a-station-behaves). Spawn the planet or anchor before the station, in the same event or in an earlier event. Lint does not check this order, so a wrong order passes lint and fails at load |

At spawn, the cargo contains the `inventory` and the `credits`, and the storage is empty. A station
has no `controller`, `capabilities` or `lootable` field, because these values are the same for all
stations.

```nova
spawn_scenario_object(
  base = {
    id = "waystation",
    name = "WAYSTATION",
    position = (0, 0, -1500),
    rotation = (0, 0, 0, 1),
  },
  kind = station(
    design = prototype("base/block_waystation"),
    advancement = 0.25,
    inventory = { "base/HullPlate" = 8, "base/Rations" = 20 },
    credits = 5000,
    allegiance = neutral,
    derelict = false,
    initial_velocity = (0, 0, 0),
  ),
)
```

## Beacon

A beacon is a navigation marker that does not move. It blinks, and the player can lock it. The HUD
shows its label, its distance and its direction. If the beacon is not on the screen, the marker stays
at the edge of the screen.

| field | type | default | meaning |
|---|---|---|---|
| `label` | string | required | the text in the HUD, such as "BEACON 1" |
| `radius` | number | required | the radius of the visible sphere, in meters |
| `color` | color | required | the colour of the sphere and its light: `srgba(red = 0.3, green = 0.9, blue = 1, alpha = 1)` |
| `area_radius` | optional number | `none` | if you set it, the beacon also has a trigger area with this radius in meters. [`OnEnter`](../events/#onenter) and `OnExit` fire with the id of the beacon, and you do not need `CreateScenarioArea`. Items do not move when a ship enters this area |
| `lock_signature` | optional number | `none` | the radar signature in meters. The default is 400 m, which gives a lock range of about 12 km. Use a larger value for longer GOTO flights |

```nova
spawn_scenario_object(
  base = { id = "beacon_1", name = "BEACON 1", position = (0, 0, -3500), rotation = (0, 0, 0, 1) },
  kind = beacon(
    label = "BEACON 1",
    radius = 20,
    color = srgba(red = 0.3, green = 0.9, blue = 1, alpha = 1),
    area_radius = 700,
  ),
)
```

## Light

A `light` object adds light to the scene. The game does not add a default light, so **a scenario
without a `Light` object is completely dark.** A `light` is `directional(..)` or `point(..)`.

`Directional` is light from one direction, like the light of a sun. Use it for the main lights of a
scene.

| field | type | default | meaning |
|---|---|---|---|
| `illuminance` | number | required | the brightness in lux (the main lights of the base scenes use about 11000) |
| `color` | color | required | the colour as `srgba(..)` |
| `shadows` | bool | required | whether the light makes shadows. Use shadows for only one light in each scene |
| `aim` | optional 3-tuple | `none` | the position in meters that the light points at. If you set it, the light ignores `base.rotation`. With `none`, the light uses the rotation |

`Point` is a light at one position. It gets weaker with the distance. Use it for a star, a lamp or a
bright area in a nebula.

| field | type | default | meaning |
|---|---|---|---|
| `intensity` | number | required | the brightness in lumens. Test the value in your scene. A lamp at a distance of 2 km needs about 2.5 million |
| `range` | number | required | the maximum distance of the light in meters (the base lamps use 4,000) |
| `radius` | number | required | the radius of the light source in meters. A larger radius makes softer light (the base lamps use 120) |
| `color` | color | required | the colour as `srgba(..)` |
| `shadows` | bool | required | whether the light makes shadows |
| `model` | asset path | none | the lamp that the player sees: a glTF scene, such as `"self://gltf/greebles/station_signal_light_red.glb#Scene0"`. Its mounting plate is at `position`, and its +Y axis points away from the hull, so turn it with `rotation`. If you omit it, only the light shows |

```nova
spawn_scenario_object(
  base = { id = "key", name = "Key Light", position = (-600, 500, 600), rotation = (0, 0, 0, 1) },
  kind = light(
    directional(
      illuminance = 11000,
      color = srgba(red = 1, green = 0.96, blue = 0.9, alpha = 1),
      shadows = true,
      aim = (0, 0, 0),
    ),
  ),
)
```

The base scenes use three lights: a warm main light with 11000 lux, a cold light from behind with 16000
lux, and a cool light from the shadow side with 2600 lux. Only the main light makes shadows. You
can copy the complete light blocks from `assets/mods/example/example.nova`.

## IceField

An ice field draws hundreds or thousands of small, glossy faceted ice shards in one GPU-batched
pass with **no physics body, no collider, no damage, no radar signature, and no shadows**. Use an
`IceField` for dense crystalline atmosphere, and pair it with a few real physics
[`Asteroid`](#asteroid) (`kind = "ice"`) objects for the large solid icebergs ships can mine or
collide with. Ships fly through the shards, so keep them small.

Every shard is placed deterministically from `seed` inside `volume` in the object's local frame
(rotating the object tilts the field). Distant shards shrink smoothly to zero across
`[fade_start, fade_end]` in the vertex shader so there is no alpha-blending overdraw.

| field | type | default | meaning |
|---|---|---|---|
| `seed` | integer | required | deterministic placement seed; identical shards across save and load |
| `volume` | `Box`, `Ellipsoid`, or `Ring` | required | local-space volume in meters (`half_extents`, `radii`, or `inner_radius` / `outer_radius` / `thickness`) |
| `count` | integer (`1..=25000`) | required | number of decorative shards in the field (or within `fade_end` for large rings) |
| `min_piece_radius` | number | required | minimum shard radius in meters (`> 0`) |
| `max_piece_radius` | number | required | maximum shard radius in meters (`>= min_piece_radius`) |
| `fade_start` | number | required | camera distance in meters where shards begin shrinking (`>= 0`) |
| `fade_end` | number | required | camera distance in meters where shards cull completely (`> fade_start`) |

In `.nova` scenarios, `spawn_ice_field` builds an `IceField` directly:

```nova
spawn_ice_field(
  id = "north_ice",
  pos = (0, 0, -500),
  seed = 7,
  count = 2000,
  radii_m = (420, 140, 420),
  min_piece_radius_m = 1.0,
  max_piece_radius_m = 4.0,
  fade_start_m = 900,
  fade_end_m = 1700,
)
```

Use `half_extents_m = (x, y, z)` for a box volume or `inner_radius_m`, `outer_radius_m`, and
`thickness_m` for a ring volume.

## Cloud

A cloud is a heap of see-through facets, made of dust or gas. Ships, rounds and torpedoes fly
through it, and it does no damage. From inside, far objects fade into the cloud.

A cloud hides **every object** behind it from the radar: ships, torpedoes, stations, beacons,
asteroids and planets. This is true for the player and for AI ships, so a cloud is cover for both.
The radar finds an object through the cloud when its surface is less than 200 m away. The thin edge
of a cloud and its small parts hide nothing. Do not put a cloud between the player and an object
that the player has to lock.

| field | type | default | meaning |
|---|---|---|---|
| `radius` | number | required | the distance from the middle to the far ends, in meters (`> 0`). The cloud is flatter than it is long |
| `cloud_type` | `Dust` or `Gas` | required | `Dust` is dense and dull, with many small pieces in it. `Gas` is thinner and brighter |
| `seed` | integer | required | the shape of the cloud. The same seed gives the same shape |
| `color` | `Nearby` or `Fixed(color)` | required | `Nearby` takes the color from the asteroids and planets near the cloud. `Fixed` uses your color |

```nova
spawn_scenario_object(
  base = {
    id = "ambush_dust",
    name = "Cloud",
    position = (900, 40, -1200),
    rotation = (0, 0, 0, 1),
  },
  kind = cloud(radius = 400, cloud_type = dust, seed = 7, color = nearby),
)
```

Keep a cloud beside the route, not on a marker or a dock: inside it the player sees less. Use a
radius of 300 m to 900 m. Many clouds that overlap in the view cost frame rate.

## Radar line of sight

Asteroids, planets and [clouds](#cloud) block radar. If one of them is on the line between a sensor and a target, the
player cannot lock the target, the target shows no threat arrow, and an AI ship does not detect it.
Beacons, lights, trigger areas and ships do not block radar.

You can use asteroids and planets as cover in a scenario. Remember these effects:

- A ship with a large `engage_range` also needs a clear line of sight. Behind a planet, it does not
  detect targets on the other side.
- An asteroid belt between a hostile ship and its target can block and open the line of sight again
  and again. The ship then starts and stops its attack many times.
- Weapons remove material from an asteroid, so the player can destroy an asteroid that you use as
  cover.
- A target must be in range and in line of sight. One of the two is not enough.

Cover also removes existing locks. If an asteroid comes between the player and the target, the player
loses the white travel lock and the red combat lock. The locks do not return automatically when the
line of sight is clear again. If the player has already started GOTO, the autopilot continues to the
target. When the target of GOTO is in sight and the player has no travel lock, the game locks this
target again immediately.

<a id="traps-for-the-unwary"></a>
## Common mistakes with objects

- When you despawn an object, it does not fire `OnExit`. If a beacon is removed, its trigger area is
  removed too.
- If dynamic bodies such as asteroids and ships overlap when they spawn, the physics engine pushes them
  apart with high speed. Leave enough distance between them. See `min_separation` in
  [`ScatterObjects`](../actions/#scatterobjects).
- Each object id must be unique in the running scenario. Lint reports an error if one handler spawns
  the same id twice.
- Do not write long ship designs by hand in a scenario. Use [prototypes](../base-content/).
