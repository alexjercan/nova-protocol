# Scenario objects

Everything a scenario can place in the world. An object is spawned by
[`SpawnScenarioObject`](../actions/#spawnscenarioobject) (or in bulk by
[`ScatterObjects`](../actions/#scatterobjects)): a shared `base` block plus a
`kind` that picks one of the SEVEN kinds below. Every object gets the base's
id, name and pose, is scenario-scoped (teardown removes it), and carries a
type name the `type` filters match:

| kind | type name | body | what it is |
|---|---|---|---|
| [`Anchor`](#anchor) | `"anchor"` | static | invisible authored gravity well (framing/orbit target) |
| [`Asteroid`](#asteroid) | `"asteroid"` | dynamic | destructible rock, always mobile and gravity-affected |
| [`Planet`](#planet) | `"planet"` | static | a seeded WORLD: biomes, terrain, always a gravity well |
| [`Spaceship`](#spaceship) | `"spaceship"` | dynamic | a multi-section ship, player- or AI-flown |
| [`Station`](#station) | `"station"` | dynamic | a parked [station](../stations/) hull nobody flies, spawned by id |
| [`Beacon`](#beacon) | `"beacon"` | static | lockable nav marker with a HUD chip |
| [`Light`](#light) | `"light"` | static | the scene's own lighting |

(Trigger AREAS are spawned by the
[`CreateScenarioArea`](../actions/#createscenarioarea) action rather than as
an object kind - and a beacon can be its own area, below.)

## Anchor

An invisible authored point that publishes a [gravity
well](../../wiki/gravity-wells/) with an AUTHORED radius: no mesh, no
collider, and no geometric extent for AI [obstacle avoidance](#the-controller)
to steer around. Use it where a contract needs a position plus well geometry
but the scene does not want a rock there - an orbit directive's target, or a
real gravity source with no body. Because the radius is authored (a planet's
is derived from its generated mesh), everything reading the well sees the
same geometry on every load. An anchor is a STATIC well source, same as a
[planet](#planet): nothing moves it, and nothing but a planet or an anchor
raises a well at all - every asteroid and ship is mobile and only ever
responds to one.

| field | type | default | meaning |
|---|---|---|---|
| `body_radius` | number | required | the well's published body radius, meters |
| `mass` | `Option` number | `None` | well STRENGTH: the gravitational parameter mu, same dial as a [planet](#planet)'s `mass`. NOT an SI mass and not a length - it carries a length cubed over a time squared, so it stays an engine number while the radius beside it is metric. What comes out of the pair IS metric: `soi = 20 * sqrt(mass)` meters of reach. `None` = a zero-strength well: it frames and anchors but never pulls |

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

An anchor is indestructible (there is nothing to hit) and static; it never
fires destruction events.

## Asteroid

In `.nova`, `spawn_asteroid` names both a placed object (`id`) and an
asteroid blueprint (`asteroid`). An `OnAsteroidMined` filter for
`asteroid(id = mod/blueprint)` matches the blueprint, not the placed name.

A `.nova` asteroid declares only its `kind`. Its `texture` and
`destroy_sound` come from a RON `AsteroidPresentation` with the same id:

```ron
AsteroidPresentation((
    id: "my_mod/iron_rock",
    texture: "dep://base/textures/asteroid.png",
    destroy_sound: Some("dep://base/sounds/destroy_rock.wav"),
)),
```

It resolves in dependency order like a
[section presentation](../sections/#nova-sections), and the same faults with
`asteroid` in the code refuse the mod at lint and at load:
`missing_asteroid_presentation`, `orphan_asteroid_presentation`,
`duplicate_asteroid_presentation`, `foreign_asteroid_presentation` and
`asteroid_presentation_collision`.

A noise-generated destructible rock. `radius` drives the mesh, collider
and radar signature together. Every asteroid can be carved and
destroyed. An asteroid never sources a gravity well - only a [planet](#planet)
or an [anchor](#anchor) does - but it is always a mobile, dynamic body, so it
always FEELS one it is near. A body that must last the whole scenario is a
[planet](#planet).

| field | type | default | meaning |
|---|---|---|---|
| `design` | string | required | the `.nova` asteroid this rock is, such as `"base/rock"`. Applicable `OnAsteroidMined` rules pay for a cut, and `filter asteroid(id = ..)` matches this design. See [asteroid drops](../cargo/#asteroid-drops). A design that no `.nova` file declares is a `content lint` error and refuses the start |
| `radius` | number | required | nominal radius in meters, and the rock's DURABILITY - see below. The true mesh extent reaches up to 6x this (matters for [`min_separation`](../actions/#scatterobjects)) |
| `initial_velocity` | 3-tuple | required | explicit initial motion in meters per second, `(x, y, z)`. `(0.0, 0.0, 0.0)` is an authored stationary start, not immunity to gravity - a rock with no velocity inside a well's reach falls in like anything else |
| `texture` | asset ref | required | `dep://base/textures/asteroid.png` selects the stock look. Other keys keep their authored image; `"plain"` always samples the image. |
| `kind` | string | required | surface look preset: `"rock"`, `"metal"`, `"ice"`, `"carbon"` or `"plain"`. It must match the preset on `design`. There is no default. It does not change mining behavior |
| `destroy_sound` | `Option` asset ref | `None` | played on destruction (`"dep://base/sounds/destroy_rock.wav"`); omitted = silent |
| `lock_signature` | `Option` number | `None` | radar signature override, meters, finite and above zero (any other value is a `content lint` error and refuses the load); `None` = 100 m plus half the rock's TRUE geometric radius (the meshed extent, not the nominal `radius` above), so a pebble is a close-range contact and a belt body a landmark. Lock range is thirty times the signature. Separately, and whatever the signature says, EVERY asteroid blocks radar: nothing behind it can be locked or detected while it is on the line - see [line of sight](#radar-line-of-sight) |
| `seed` | `Option` number | `None` | silhouette seed. `Some` pins the generated shape (and the derived geometric extent) across runs; `None` derives one from the object's own `id`, so a rock differs from its neighbours but keeps its shape on every load. [`ScatterObjects`](../actions/#scatterobjects) fills it deterministically from its own seed |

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

The base game declares `base/rock`, `base/metal`, `base/ice` and
`base/carbon`, each paying one ore per cut corner, and `base/plain`, which
carves but has no reward rule. The base manifest authors the natural pool and
editor default by design ID; neither uses the look preset as a gameplay type
(see [Base content](../base-content/)).

### What a rock is made of

`kind` selects the surface shading. It does not set ore or impact audio.
The design ID selects the reward rule. All asteroids use the same impact
surface.

| kind | reads as |
|---|---|
| `"rock"` | ordinary stone: warm tan banded with cool slate |
| `"metal"` | nickel-iron: cold, metallic, bright seams |
| `"ice"` | water ice: pale blue, glossy, crackled through |
| `"carbon"` | carbonaceous: near-black and matte |
| `"plain"` | the control - the texture with nothing done to it |

Stock `"rock"`, `"metal"`, `"ice"`, and `"carbon"` use seeded colour bands and
flat lighting instead of sampling the stock image. The choice uses the full
resolved asset key, not the filename. A mod can keep its own image with kind
shading, or use `"plain"` to show the image without kind colouring.

**There is no default and no fallback.** A rock that does not say what it is
made of fails to load, and one that names a kind nobody ships is a `content
lint` error, and the scenario refuses to start. A body this big in the frame
does not get to be a shrug.

**Migrating an older file:** the field was called `material:` in 0.13.x - rename
it to `kind:`, and nothing else about it changed. A file written for 0.12.0 or
earlier has no such line at all and needs one on every `asteroid(..)`;
`kind: "rock"` is what those files were drawn as, so it is the mechanical
migration, and picking a kind per rock is the point of the field. A field
scattered by [`ScatterObjects`](../actions/#scatterobjects) states its designs
and kinds once, in `asteroid_designs`, and the scatter writes them into every
copy.

A normal asteroid has no health pool. Hits remove signed geometry and severed
pieces become debris. When no viable connected solid remains, destruction fires
[`OnDestroyed`](../events/#ondestroyed) with the rock's id and `"asteroid"`.

### Sizing a rock you want shot

`radius` IS the durability, so it is the only knob, and it is CUBIC. Material
costs 8 hit points per 1,000 m3 - 125 m3 to the hit point - absolutely, on every
body, whatever its size, so doubling a radius multiplies the time to break it by
about eight. Read that price as a VOLUME and never as a length: it says how much
material one hit point takes off, and it is the one figure here that does not
scale the way a distance does.

The stock kinetic PDC deals 4.0 per round at 100 rounds a second, so held fire
eats 50,000 m3 a second. A rock authored at `radius: 30` is about 2.4 minutes of
that, one at `radius: 3` a couple of seconds. Both read against the MESH rather
than the nominal figure - the noise silhouette reaches several times the
authored radius, and that swell is the solid the guns have to chew.

Author the size you want the fight to take. The shipped tutorial targets are
`radius = 2.5` and `3` for exactly this reason: small size, not hidden health,
is what keeps a target brief now that there is no `health` field to turn down.

<!-- Numbers verified against crates/nova_gameplay/src/integrity/carve.rs (DAMAGE_PER_UNIT_VOLUME 8.0 per cubic world unit :83, mark_radius :264-277) and crates/nova_authoring/src/base_content/sections/turret.rs (KINETIC_PDC_BULLET_DAMAGE 4.0, GATLING_FIRE_RATE 100.0). Tutorial radii from assets/mods/example/example.nova (:229, :244). -->

## Planet

A world. Pick a TYPE and a SEED and you get a body with its own terrain,
palette and polar cap - mountains, basins, seas where the type has them.
Nothing is textured and nothing is authored band by band: the type decides
what kinds of ground the world can have, and the seed decides which of them it
got and where.

Use this for anything meant to read as somewhere. An [asteroid](#asteroid)
with a big radius is a rock the size of a planet, and it looks like one.

A planet can never be destroyed. Weapons fire leaves it alone, and its gravity
well lasts the whole scenario.

The base `name` is what the target inset and the Map show for the planet. It
is required, and a blank one is a `content lint` error and refuses the load.

| field | type | default | meaning |
|---|---|---|---|
| `planet_type` | type name | required | `barren_rock`, `dust_world`, `ice_world`, `volcanic`, `greenhouse`, `temperate` or `gas_giant`. A name outside that list is a LOAD ERROR, not a fallback |
| `radius` | number | required | MEAN radius in meters, and the body's real size. Unlike a rock's nominal radius, the surface stands only `1 + relief` off this - a few percent - so this is very nearly what everything measures from |
| `seed` | number | required | which world of that type: the biome in every band, the cap latitude, the palette tint and the terrain itself. Required on purpose - a landmark cannot be a body the engine picked for you |
| `mass` | number | required | well STRENGTH, exactly as on an [anchor](#anchor): `mass = (soi / 20)^2` for an `soi` in meters. REQUIRED: every planet is a static gravity well, at any radius - there is no size threshold and no default to fall back to |
| `relief` | `Option` number | `None` | how far the highest ground stands above the mean radius, in meters. `None` = the type's own (2% of the radius on a hazy greenhouse or a gas giant, 6% on a volcanic world). Must be positive and smaller than the radius |
| `sea_level` | `Option` number | `None` | height of the flat surface as a fraction from 0 to 1. A positive value sets the water level on `temperate`, the lava level on `volcanic`, and the terrain floor on other types. `0` drains the sea or removes the floor. `None` keeps the type's own treatment. `gas_giant` has no ground, so any level on one is a `content lint` error and refuses the load |
| `lock_signature` | `Option` number | `None` | radar signature override in meters, finite and above zero (any other value is a `content lint` error and refuses the load); `None` = ten times the outer surface radius (`radius * (1 + relief)`), which makes any world a landmark from anywhere a scanner reaches. A planet also blocks radar over its whole sphere - the largest piece of cover you can place - see [line of sight](#radar-line-of-sight) |

```nova
spawn_scenario_object(
  base = { id = "planetoid", name = "Planetoid", position = (2500, 0, 0), rotation = (0, 0, 0, 1) },
  kind = planet(radius = 950, planet_type = dust_world, seed = 7, mass = 27000),
)
```

### Sizing a planet

Author the size you want the body to BE. A rock's `radius` is a designation
its noise mesh reaches three to six times past; a planet's is the real thing,
and the geometric surface every rule reads - the gravity well's clamp, the
sphere of influence, the ring [`OrbitShip`](../actions/#orbitship) flies, a
[GOTO](../actions/#moveshipto) standoff - is `radius * (1 + relief)`.

That also means porting old content is not a copy of the number. An asteroid with `radius: 200.0` draws a body about 1 km across; written
as a planet it wants `radius: 950.0`, not `200.0`, or every distance around it
collapses by about five.

The mesh targets 20 m facets (smooth cloud tops on a `gas_giant`), with a cap that makes detail coarser on bodies
past about 1.4 km of radius. The editor uses a coarser preview of the same
seeded visual. Craters, water, lava, clouds and atmosphere do not change the collision
sphere or make a landing surface.

### Picking a type

Each type is a palette and a terrain character, not a single look - a seed
moves the biomes, the cap and the tint, so two `dust_world`s are two worlds.

| type | default look |
|---|---|
| `barren_rock` | grey stone, seeded craters, dark maria and terraced highlands |
| `dust_world` | ochre dunes and rust mesas, with thin polar frost |
| `ice_world` | blue fissures, raised glacial shelves and flat ice basins |
| `volcanic` | dark basalt, glowing lava channels and cooling crust |
| `greenhouse` | subdued sulphur and cream bands with low relief |
| `temperate` | deep water, stepped shallows, green continents, ice caps and a thin atmosphere |
| `gas_giant` | smooth cloud tops in tilted mauve, rose and cream belts, with three storms and no ground |

<!-- Fields verified against crates/nova_scenario/src/objects/planet_type.rs (PlanetConfig :279, PlanetType::relief :206, sea_level :230) and the lint in crates/nova_scenario/src/lint/scenario.rs (check_planet). -->

## Spaceship

A spawn of a SHIP: where it sits, who flies it, which side it is on. What it
IS - its section layout, its cladding - is a [ship](../ships/), named here by
id or authored inline.

| field | type | default | meaning |
|---|---|---|---|
| `design` | design source | required | `prototype(id = "base/interceptor")` names a [ship design](../ships/) by id, with this spawn's own `section_patches` over it; `inline(..)` carries a one-off design (below) |
| `controller` | controller | required | who flies it (below) |
| `initial_velocity` | 3-tuple | required | explicit initial motion in meters per second, `(x, y, z)`. `(0.0, 0.0, 0.0)` is an authored stationary start, not immunity to gravity - a ship with no velocity inside a well's reach falls in like anything else |
| `allegiance` | `Option` side | `None` | side override, such as `neutral`. Omitted = the controller default: Player ships fight for the player, AI ships are hostile |
| `capabilities` | capability set | all on | what this spawn is PERMITTED to do (below). Omit it for a ship that can do everything |
| `inventory` | stock | required | what the ship carries at spawn (below) |
| `lootable` | bool | required | `true` lets a ship docked to this one Take from its inventory although it was never neutralized: a derelict. `false` allows Take only once it is neutralized. Give is always allowed |
| `credits` | whole number | required | the credits the ship holds at spawn. A docked player Buys from and Sells to any ship that is neither neutralized nor lootable, paid from these real credits. Base content gives a live ship `2000` and a derelict `0` |

`design = inline(..)` carries the section list and required `voice` for a
[one-off hull](../ships/#one-off-designs). It takes no `section_patches`.
The optional `look` goes on the spawn, not the design. Omit it for a bare
hull, or set `look = { style = "base/armoured" }` next to `design`.

### Capabilities

What the ship may do, on the SHIP, not on its flight computer. Every field is
`true` when omitted, and the whole block is omitted for a ship that can do
everything. Losing the controller section takes the hull's steering, never its
permissions.

| field | default | meaning |
|---|---|---|
| `stop_enabled` | `true` | STOP: flip retrograde and burn to rest |
| `goto_enabled` | `true` | GOTO: fly to the nav lock and come to rest off it |
| `orbit_enabled` | `true` | ORBIT: circularize inside a gravity well |
| `lock_enabled` | `true` | LOCK: the radar gesture and the combat lock it makes |
| `rcs_enabled` | `true` | RCS: the torque-free fine-adjust push |
| `point_defense_enabled` | `true` | the turrets engaging incoming ordnance on their own |
| `dock_enabled` | `true` | DOCK: clamping the hull to the ship it has locked, port to port |

```nova
// A cadet trainer: guns on the mount, nothing else handed over yet.
capabilities = {
  stop_enabled = false,
  goto_enabled = false,
  orbit_enabled = false,
  lock_enabled = false,
  rcs_enabled = false,
},
```

Runtime mirror: the
[`SetShipCapability*`](../actions/#ship-capabilities) actions, which is how a
tutorial hands them over one lesson at a time. `dock_enabled` is authored at
spawn only; it has no runtime action yet.

### Inventory

What the ship carries at spawn: a map from item id to stack count, with
quoted keys (`inventory: {"base/HullPlate": 8}`; a bare key fails to load). The
field is required; write `inventory: {}` for no cargo. A count of `0` or
the same item listed twice fails lint and load. An item id no loaded mod
defines fails lint, then load. The design sets the cargo: 100 kg per
hull section. Stock heavier than the cargo fails lint, then load. Stock shows
in the TAB interface's Inventory pane. A Hull pane repair spends hull plates,
and every weapon's idle reload draws its matching round from this same stock
- see [Turret `reload`](../sections/#turret). A docked player can
Give items to any ship and Take them from a neutralized or `lootable: true`
one, never past the receiving ship's cargo. The player can also Buy items from
any other docked ship at the item's ask and Sell to it at the item's bid,
moving `credits` between the two ships at once. A trade takes only stock the
seller carries and credits the buyer holds; nothing restocks. A scenario
moves stock with [`GiveItems`](../actions/#giveitems) and
[`TakeItems`](../actions/#takeitems). An undocked player with a
[cargo intake](../sections/#cargo-intake) can Jettison items in canisters and
take canisters back in. Outside a saved Open World (desktop build only), nothing is
saved: stock and credits return to their authored values when the scenario loads again.

The table below is the base catalog; a mod adds its own items under its own
ids, and any ship's stock, a canister or a trade may carry them the same way.
The base content references these items in repair rules, weapon ammo fields,
[asteroid cargo tables](../cargo/), recipes, or stock tables. A dependent mod
may replace the definitions. See [Content files](../mod-files/#content-files).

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

Ask and Bid are credits for one lot of items, the same on every ship. A
trade of a count that is not a whole lot pays its share, rounded up for a
Buy and down for a Sell; a Sell whose share rounds to 0 cr is refused. A
lot of 1 prices each item, like every item but the PDC round.

Base also ships seven `Material` items and eight `Parts` items. A ship
refines or combines five of the `Material` items from ore with no research;
the player's ship makes the rest once a node opens their recipe, else a
station of the recipe's tier does. A ship assembles the `Parts`
from materials, and section build recipes spend them (see
[Build recipe](../sections/#build-recipe)). They are not role ids: a mod may
replace or skip them, and its own recipes may name its own items. Every one
has a lot of 1. The tier is the tier of the base recipe that makes the item,
see [Recipes](../mod-files/#recipes) for the format.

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

A generated station stocks the `Material` and `Parts` items whose recipe
its advancement reaches, see [Craft](../stations/#craft).

Base ships one [consumable](../mod-files/#consumables) item. It is not a
role id: a mod may replace it, or replace its consumable. It has a lot of 1.

| Item | Mass | Category | Ask | Bid | Use |
| --- | --- | --- | --- | --- | --- |
| `base/RepairKit` | 20 kg | Repair | 120 | 90 | `Repair`, the Inventory **Use** button |

Base ships one `Contraband` item. It is not a role id either: a mod may add
its own `Contraband` items, and a lawful market refuses every one the same
way.

| Item | Mass | Category | Ask | Bid |
| --- | --- | --- | --- | --- |
| `base/UnmarkedCores` | 10 kg | Contraband | 300 | 240 |

The market of a living generated station of a lawful civilization does not
buy or sell a `Contraband` item; the station still docks the ship that
carries one and stores the item. A station that is not lawful trades it like
any other item. No station stocks one and no job board asks for one. The
`base/salvage_broker` profile sells them, and an intact generated scavenger
carries one unit in half of them.

`base/PdcRound` feeds both Kinetic and Pierce turret mounts - the mount decides the
round's damage type, not the item. `base/Torpedo` feeds every torpedo bay type,
Serpent, Lance and Dart alike - the bay decides the flight.

```nova
// The open world's derelict: nobody aboard, free to loot.
controller = none,
allegiance = neutral,
inventory = { "base/HullPlate" = 8 },
lootable = true,
credits = 0,
```

<!-- Fields: crates/nova_scenario/src/objects/spaceship.rs (`SpaceshipConfig::inventory`,
     `SpaceshipConfig::lootable`, which inserts `LootableShipMarker` at spawn in
     crates/nova_scenario/src/actions/spawn.rs, and `SpaceshipConfig::credits`,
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

`section_patches` tunes named sections of a catalog design for THIS spawn,
keyed by the design's own section ids. A section id the design does not carry
is a lint error, and so is a patch that argues with the section's kind.

| field | type | default | meaning |
|---|---|---|---|
| `position` | 3-tuple | inherit | move the section to this mount cell |
| `rotation` | 4-tuple | inherit | turn the section to this mount rotation |
| `config` | section patch | inherit | what this spawn changes about the section's config ([the patch](#the-sections-list)) |

An abbreviated player ship:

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

A one-off design, authored inline:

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

An abbreviated AI ship:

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

A ship id nothing authored spawns an empty root and logs an error rather than
crashing, so a missing dependency is visible instead of fatal.

### The controller

| variant | meaning |
|---|---|
| `None` | nobody drives; the ship station-keeps |
| `player(..)` | human-driven |
| `AI((..))` | bot-driven |

`player(..)` fields:

| field | type | default | meaning |
|---|---|---|---|
| `input_mapping` | map | `{}` | per-SECTION bindings, keyed by section id: `{ "turret_port": [ mouse(left) ] }`. Values are `keyboard(<key_code>)` / `mouse(<mouse_button>)` / `gamepad(<gamepad_button>)` - modifier-free buttons only. Every `Mining` section on the ship needs its own non-empty entry, and no two of them may share a button: lint and load refuse the ship |

A `.nova` `spawn_ship` with `controller = player` assigns the standard
weapon and mining bindings to the blueprint's sections.

`player(..)` is STRICT: a key that is not in that table is a load error
naming the key, not a key quietly dropped.

`AI((..))` fields:

| field | type | default | meaning |
|---|---|---|---|
| `patrol` | list of 3-tuples | `[]` | waypoint loop in world METERS while nothing hostile is detected; empty = station-keep. The autopilot routes every GOTO/GotoPos leg this ship flies - patrol legs and helm orders alike - around a solid body, ship, station or wreck blocking it; the clearance is the body's geometric radius (a hull's live envelope) plus this ship's own live hull radius plus `avoid_margin`, so routes need not measure every rock. Nav beacons are never obstacles, so a route can be its own beacons; nor are the leg's target, hulls docked to it, this ship's leader or its escorts |
| `patrol_stops` | list of numbers | `[]` | seconds this ship station-keeps at each `patrol` waypoint on arrival, before flying the next leg, in waypoint order; `[]` = no stops. A list of another length than `patrol`, or a stop that is negative or not finite, is a lint error and a spawn panic |
| `orbit` | `Option` well target | `None` | gravity well to orbit passively: `authored("planetoid")` names a well this scenario spawned (a dangling id is a lint Error), `nearest_to_ship` takes, among loaded wells with a stable ring, the one whose gravity owns the ship when the orbit engages, else the nearest, and picks again when the ship comes back from a fight. With no match the ship drifts and tries again until one loads. Precedence: orbit > patrol > idle |
| `sensor_range` | `Option` number | `None` | scanner-reach override in meters: how far this ship can hear anything at all, instead of the default 20,000 m. It is a CEILING over the [signature model](../../wiki/targeting-radar/#lock-ranges), not a replacement for it - a target is seen inside `min(this, its own signature x 30)` - so authoring it wide does not make a quiet target loud. `0` is a ship that sees nothing (a decoy, a derelict that must never react), and so is any hull whose last flight computer is dead, whatever is authored here. Not `engage_range`: this decides whether the ship CAN see something, that one decides whether it leaves its routine for it |
| `engage_range` | `Option` number | `None` | hostile-detection override in meters: a passive ship leaves its routine for a hostile inside this range instead of the default 4,000 m. Wide = a long-watch emplacement that wakes for targets nothing else detects; short = a ship that ignores a nearby brawl. Range is the CEILING, not the guarantee: detection is line-of-sight gated, so a wide emplacement parked behind a planetoid never wakes - see [line of sight](#radar-line-of-sight) |
| `standoff_clearance` | `Option` number | `None` | combat standoff override in meters: the clear space this ship wants between its own hull and its target's while it fights, instead of the default 1,000 m. A FACE distance - the engine adds both ships' live hull radii to it - so the same number means the same thing whether the fight is two skiffs or two carriers. Author what a player should SEE between the two skins. `0` is legal and closes until the hulls meet: a boarder, a rammer. Not where the guns open, which is the weapon's own reach, and not `arrival_standoff`, which is navigation |
| `pd_range` | `Option` number | `None` | point-defense override in meters: the guns hold fire until an inbound hostile torpedo is inside this range instead of the default 1,500 m. Short = staged close-in intercepts; past the turret's ~1,800 m reach it just wastes the opening shots |
| `waypoint_slack` | `Option` number | `None` | patrol arrival slack override in meters on top of where the leg comes to rest (hull + arrival standoff); the default is 250 m. Small = the ship turns onto the next leg closer to each waypoint. The gate is measured from the same point the leg parks, so the slack has only the arrival's own terminal drift left to cover - author small, not zero |
| `avoid_margin` | `Option` number | `None` | avoidance margin override in meters, applied to every GOTO/GotoPos leg this ship's autopilot flies (patrol, helm orders, player GOTO): the daylight this ship wants between its own hull and a sized body's or another hull's, instead of the default 200 m. A FACE distance - the engine adds this ship's live hull radius - so the same number is the same visible gap for a skiff and for a carrier. `0` is legal and passes on the hull's own skin: a miner who knows the belt |
| `arrival_standoff` | `Option` number | `None` | the navigation margin in meters between this ship's own hull and a GOTO goal's surface, instead of the engine's default 500 m. `0` is legal and parks the hull's face on the mark. Pair a small margin with a small `waypoint_slack` so a nav ship visibly REACHES its marks (the patrol turns at `hull + margin + slack`) |
| `leash` | `Option` number | `None` | territorial tether radius in meters; combat breaks off beyond it; `None` = chases freely |
| `engage_delay` | `Option` number | `None` | arrival grace in seconds: flies its passive routine and refuses to engage until it elapses; being SHOT ends the grace instantly and permanently. The telegraphed-arrival tool |
| `non_combatant` | bool | `false` | this ARMED ship flies itself but never fights: it patrols, orbits, avoids and station-keeps as any AI ship does, and never acquires a target or pulls a trigger |
| `order_interruption` | `Option` policy | `None` | when a scenario [helm order](../actions/#helm-orders) may be broken off to fight: `on_hostile_contact` while a hostile is acquired, `on_damage` while it is being shot. Omitted = never - the order runs to its end |

An UNARMED AI ship (no turret or torpedo section) is automatically a
NON-COMBATANT: it flies its routine and never acquires, chases or shoots -
no field to set. Keep its `allegiance` on the side you want hunted and it
becomes something to defend (a convoy you have to keep alive).

`non_combatant: true` asks for the same standing-down on an ARMED hull - a
military escort holding formation through a scene it takes no part in. Do not
try to fake it with a long `engage_delay` or a tiny `engage_range`: both are
timers and distances that eventually expire or are crossed, so the ship opens
fire in the middle of a beat that assumed it would not. This is a standing
statement about the hull.

For a ship the SCENARIO drives shot by shot, author `None` and use the
[helm orders](../actions/#helm-orders) and
[forced fire](../actions/#forced-fire) actions. The two ends cover the whole
space between them: a non-combatant flies itself and never shoots, a `None`
ship does exactly and only what it is told.

The helm orders also work on an AI ship, which is the MIDDLE of that space: a
bot that thinks for itself until a mission tells it where to be, then thinks
for itself again. `order_interruption` is how much the fighting is allowed to
interrupt the errand - and the default is not at all, so an order given to an
AI ship lands exactly as it would on a `None` hull unless the author says
otherwise.

Allegiance values: `Player` / `Enemy` / `Neutral`. Player and Enemy are
mutually hostile; Neutral relates neutrally to everyone (stray blast damage
still hurts it). Runtime flip:
[`SetAllegiance`](../actions/#setallegiance).

### The sections list

Each entry places one section in continuous ship-root space:

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | scenario-local section id; keys `input_mapping` (shipped hulls name their specials, such as `"pdc_forward_port"`) |
| `position` | 3-tuple | required | continuous offset from the ship root, in BUILD CELLS (one cell is 10 m) - the one authored position that is not metric |
| `rotation` | 4-tuple | required | rotation relative to the root; structural link points rotate with the section |
| `source` | source | required | `prototype(id = "<id>")` - a [catalog id](../base-content/#section-prototypes), the compact reusable form, with an optional `patch` over it - or `inline(..)` with a full section config ([Ship sections for mods](../sections/)) |

A `Prototype` reference may carry a `patch`: a typed, curated delta over the
section it resolves to. An omitted field INHERITS the prototype's value,
`value` replaces it, and for a nullable field `none` clears it. An
`Inline` source takes no patch - it is the config, so anything a patch would
say it simply says.

| field | type | default | meaning |
|---|---|---|---|
| `integrity` | `Option` number | inherit | the section's starting integrity (current and max) |
| `kind` | `Option` kind patch | inherit | the kind-specific delta, tagged with the section's own kind: `turret(..)`, `torpedo(..)`, `railgun(..)`, `thruster(..)`, `controller(..)`, `hull()`. A kind that argues with the prototype is a lint error |

What each kind patch reaches:

| kind | fields |
|---|---|
| `Thruster` | `magnitude` |
| `Controller` | `steering_lag`, `max_torque` |
| `Turret` | `muzzle_speed`, `projectile_lifetime`, `bullet_damage`, `bullet_kind`, `ammunition`, `reload`, `muzzles` (per-barrel `fire_rate`, keyed by muzzle id) |
| `Torpedo` | `fire_rate`, `spawner_speed`, `projectile_lifetime`, `arm_time`, `arm_distance`, `nav_constant`, `blast_radius`, `blast_damage`, `ammunition`, `reload` |
| `Railgun` | `charge_seconds`, `slug_speed`, `slug_damage`, `slug_power`, `rake_radius`, `slug_lifetime`, `recoil_impulse`, `ammunition`, `reload` |
| `Hull` | nothing of its own - a hull's integrity is the common `integrity` above |

Art, colliders, sockets, link points, the turret joint tree, the section kind
and the source itself stay the prototype's. A patch that could move them would
make the prototype meaningless.

The editor writes these patches for you. A part placed from the parts gallery
names the catalog part it came from, and tuning a field on it marks the row:
the build keeps the reference plus the delta, not a copy. The mark carries a reset control that DROPS that field from the
patch, so the part's own value reaches the ship again - and a later change to
the part reaches every ship that did not tune the field. A gun with more than
one barrel shows a group of rows per muzzle id, which is what `muzzles` is
keyed by. An edit no patch can say falls back to an `Inline` copy.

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

Ship structure is linted from authoritative link-point mates. A multi-section
ship must form one graph. Collider AABB overlap is an Error unless the two
sections directly mate, which permits intentional interlocking parts while
still catching accidental embedding.

## Station

A spawn of a STATION: a hull that never flies, parked where the scenario put
it. What it IS - its hull, what it offers, what it holds - is a
[station](../stations/), named here by id or carried inline. The spawn builds the same root a
ship gets (a dock, a trade and a sever all find it), with an AI that aims its
turrets but never maneuvers, and every capability off but docking and, while
it lives, point defense.

| field | type | default | meaning |
|---|---|---|---|
| `design` | source | required | `prototype("<id>")` names a [station design](../stations/) by id; an id no loaded content declares fails at lint and at load. `inline(..)` carries the station's `design` fields whole, linted as a `Station` item |
| `advancement` | number | required | the station's advancement, in [0, 1]. Its tier and credit refill read it: `T1` below 0.25, `T2` from 0.25, `T3` from 0.5 (see [Craft](../stations/#craft)). A generated station takes its civilization's advancement |
| `inventory` | stock | required | what the hull's own cargo opens with, in the [stock format](#inventory). It must fit the hull's cargo (100 kg per hull section) and list only priced items |
| `credits` | whole number | required | the credits the station trades with at spawn |
| `allegiance` | side | required | which side the station is on: `Player`, `Enemy` or `Neutral`. Player and Enemy stations fire on hostile sides; a Neutral station fires only back at a side that hit it |
| `derelict` | bool | required | `true` spawns a dead station: its systems inactive, its cargo open to Take |
| `initial_velocity` | 3-tuple | required | explicit initial motion in meters per second. It must define the station's post (see [How a station behaves](../stations/#how-a-station-behaves)): in a planet's or anchor's well the circular orbit speed on the tangent, `station_orbit_velocity`, within 5 percent; out of every well `(0.0, 0.0, 0.0)`. Anything else fails at lint and at load. The well must be up when the station spawns, in the same event or an earlier one: the lint checks the whole script and does not order triggers, so a station spawned before its planet passes the lint and fails at load |

The cargo opens with the spawn's `inventory` and `credits`; the storage opens
empty. A station takes no `controller`, `capabilities` or `lootable`: those
are fixed by what a station is.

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

A static, lockable, blinking nav marker with an automatic HUD chip (label,
live distance, edge-clamped direction cue).

| field | type | default | meaning |
|---|---|---|---|
| `label` | string | required | HUD chip text ("BEACON 1") |
| `radius` | number | required | visual orb radius, meters |
| `color` | color | required | orb + emissive tint, tagged: `srgba(red = 0.3, green = 0.9, blue = 1, alpha = 1)` |
| `area_radius` | `Option` number | `None` | when set, the beacon IS its own trigger area of this radius in meters - [`OnEnter`](../events/#onenter)/`OnExit` fire under the beacon's id, no `CreateScenarioArea` needed. Entering it moves no cargo |
| `lock_signature` | `Option` number | `None` | radar signature override in meters; the default 400 m gives a lock range of about 12 km - author bigger for longer GOTO legs |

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

The scene's own lighting - and it is load-bearing: the engine spawns NO
default light, so **a scenario with no `Light` object renders black.**
`Light` takes one of two methods as an inner enum with NAMED fields in
single parens (not the newtype double-paren shape).

`Directional` - a sun: parallel rays, direction only. The key/rim/fill
workhorse.

| field | type | default | meaning |
|---|---|---|---|
| `illuminance` | number | required | lux (the shipped key lights run ~11000) |
| `color` | color | required | tagged `srgba(..)` |
| `shadows` | bool | required | shadow casting; convention: exactly ONE caster per scene |
| `aim` | `Option` 3-tuple | `None` | point the light AT this world position in meters, ignoring `base.rotation` (hand-authoring an aim quaternion is impractical); `None` uses the rotation |

`Point` - a positional lamp with falloff: a star, a floodlight, a nebula
glow.

| field | type | default | meaning |
|---|---|---|---|
| `intensity` | number | required | lumens; needs tuning by eye against your scene scale (~2.5M for a yard lamp 2 km out) |
| `range` | number | required | contribution cutoff distance, meters (the shipped lamps run 4,000) |
| `radius` | number | required | source radius in meters (softens the terminator; the shipped lamps run 120) |
| `color` | color | required | tagged `srgba(..)` |
| `shadows` | bool | required | shadow casting |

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

The shipped scenes all use the same three-point rig - an 11000 lux warm key
(the only shadow caster), a 16000 lux cold rim from behind, and a 2600 lux cool
fill from the shadow side. Copy the full light blocks from
`assets/mods/example/example.nova`.

## Radar line of sight

Asteroids and planets are the two object kinds that block radar. While one sits
on the line between a sensor and a body, that body is not there: it cannot be
locked, it does not raise a threat arrow, and an AI ship does not detect it.
Nothing else in the catalog occludes - beacons, lights, trigger areas
and other ships are all transparent to the sweep.

This makes cover a thing you PLACE, and it has consequences a range number does
not warn you about:

- A picket with a wide `engage_range` still needs the line. Parked behind a
  planetoid, it watches nothing.
- A belt scattered across an approach lane will make a hostile engage, lose the
  pick and go passive, then engage again as the geometry opens and closes. If a
  ship looks indecisive, look at what is between it and its target.
- A rock carves as it is shot, so cover a scene depends on can be shot away.
- Range is a ceiling on top of sight, not an alternative to it. Both have to
  pass.

A lock is a radio link, so cover takes the ones already held too: a rock
crossing the line drops BOTH of the player's slots, the white travel
designation as well as the red combat lock, and neither re-locks by itself when
the line clears. A trip the player has already ENGAGED is the exception - the
autopilot owns its destination once it is flying - so a rock is still not a way
to cancel someone's burn. Separately, an empty travel slot takes an engaged
GOTO's target whenever that target is in sight, with no dwell.

## Traps for the unwary

- A despawned object fires no `OnExit` for itself, and a beacon area dies
  with its object.
- Dynamic bodies (asteroids, ships) spawned overlapping shove apart
  violently on the first physics step - keep spawns separated (see
  `min_separation` under
  [`ScatterObjects`](../actions/#scatterobjects)).
- Every object id must be unique among live scoped entities; duplicate
  spawn ids in one handler are a lint Error.
- Ships are verbose; scatter is seeded. If you are typing a 400-line ship
  by hand, stop and reference [prototypes](../base-content/) instead.
