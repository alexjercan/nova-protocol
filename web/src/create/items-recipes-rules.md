# Items, recipes & world rules

<!-- Parser: crates/nova_lang/src/parser.rs (`parse_item`, `parse_recipe`,
     `parse_hull_repair`, `parse_world`). Checks: crates/nova_lang/src/compile.rs
     (`compile_item_use`, `global_handler_errors`, GLOBAL_HANDLER_EVENTS,
     GLOBAL_DISPATCH_ACTIONS, MAX_ITEM_USE_SECS). Base files: assets/base/items,
     recipes, repairs, asteroids, events. The full example passes
     `content lint`. -->

This page explains how to define items, crafting recipes, hull repair rules, and
Open World handlers in your mod's `.nova` files. See
[Mod files](../mod-files/#content-files) for all validation errors that
`content lint` can report.

## Item, recipe, and hull repair example

This example adds an item named "Hull sealant". The player can craft it, use it
from Inventory, or spend it to repair a docking port.

```nova
mod "my-kit"

// The item.
item my_kit/sealant {
  name = "Hull sealant"
  description = "Fast foam for small holes."
  category = repair
  mass_g = 5_000
  target_price_cr = 52
}

// How a ship crafts it.
recipe my_kit/sealant {
  inputs { base/Frame = 1 }
  outputs { item my_kit/sealant = 1 }
  duration = 12s
}

// Base docking ports take sealant in place of hull plates.
hull_repair base/docking_port_section {
  item = my_kit/sealant
  health = 30
  duration = 2s
}

// Use it from the Inventory: it repairs the most damaged part.
world {
  on OnItemUsed {
    filter item(id = my_kit/sealant)
    consume_item(my_kit/sealant, 1)
    repair_section(target = most_damaged, health = 40, duration = 5s)
  }
}
```

## Items

| Field | Value |
|---|---|
| `name`, `description` | Nonempty text shown to the player. Both fields are required. |
| `category` | `raw`, `material`, `repair`, `ammo`, `medical`, `food`, `parts`, `contraband`, or `research` |
| `mass_g` | Mass of one unit in grams, from 1 to 1000000. |
| `target_price_cr` | Normal market price in credits. You can omit this field if one recipe produces only this item and all of its inputs have prices; the game then calculates the price. See [Market pricing](../prices/). |

To let players obtain or use a new item, reference its ID in at least one place:

- A [recipe](#recipes) produces the item.
- A [cargo table](../cargo/) places the item in canisters or station stock.
- A weapon lists the item in its `ammo` field.
- A [job](../jobs-encounters/) requests the item.
- A [world rule](#world-rules) defines what happens when the player uses the item.

To replace a base game item, declare an `item` with its existing ID (such as
`base/Rations`) and include every required field.

## Recipes

A recipe produces an item or a ship section:

| Output | Syntax | `duration` |
|---|---|---|
| An item | `outputs { item my_kit/sealant = 1 }` | Required, such as `12s` |
| A section | `outputs { section my_mod/thick_hull = 1 }` | Omit `duration` because section assembly is instant |

- Each item or section can have only one recipe. To change a base game recipe,
  declare a replacement using the same recipe ID.
- The total output mass must not exceed the total input mass.
- The input cost must be at least the output sale value. If the inputs cost less
  than the output, `content lint` reports a pricing error to prevent unlimited
  crafting profit. Increase the inputs or lower `target_price_cr`.
- Recipes are available by default from the start of the game. To lock a recipe
  behind research, add `unlock_recipe(...)` to a [research node](../research/).
- If a section has no recipe, the player cannot build it in the Hull pane.

See [Mod files: Recipes](../mod-files/#recipes) for all recipe validation rules.

## Hull repairs

A `hull_repair` block sets which item repairs a section, how much health one
item restores, and how long the repair takes. The pattern after `hull_repair`
selects the matching sections:

| Pattern | Matches |
|---|---|
| `base/docking_port_section` | That section only |
| `base/*` | Every section in one namespace |
| `*` | Every section |

If more than one pattern matches a section, the game uses the most specific
pattern. The base game defines one rule (`*`), where one hull plate restores 45
health in 4 seconds.

## World rules

A `world { }` block contains `on` handlers that run in the Open World whenever a
player starts a New Game or loads a saved world. Scenarios with a void world or
a fixed seed do not run `world` handlers; place those handlers inside the
`scenario` block instead. See [Handler scope](../scenarios/#handler-scope).

A `world` block supports five events: `OnItemUsed`, `OnAsteroidMined`,
`OnDestroyed`, `OnNeutralized`, and `OnDamage`. There are two types of world
handlers.

### Rules that repair sections or drop cargo

These handlers can use only the event, filter, and action combinations shown in
this table:

| Purpose | Event | Filter | Actions |
|---|---|---|---|
| Let the player use an item | `OnItemUsed` | `item(id = <item>)` | `repair_section(target = most_damaged, health = N, duration = Ns)` and `consume_item(<item>, 1)` |
| Set the ore an asteroid drops | `OnAsteroidMined` | `asteroid(id = <asteroid>)`, or omit the filter for all asteroids | `spawn_canister(cargo = <cargo table>)` |
| Drop cargo from a destroyed ship | `OnDestroyed` | `entity(type = ship)`, `entity(id = "...")`, or both | `spawn_canister(cargo = entity.cargo)` |

Set `duration` in `repair_section` above 0 and at most 60 seconds (the default
is 1 second). Using the item consumes one unit even if you omit `consume_item`.
You cannot use `once` in repair or cargo drop handlers.

The base game defines ore drop rules for its asteroids and a cargo drop rule for
destroyed ships. This is the base rule for iron ore from metal asteroids:

```nova
world {
  on OnAsteroidMined {
    filter asteroid(id = base/metal)
    spawn_canister(cargo = base/metal_ore)
  }
}
```

### Rules that run scenario actions

These handlers can use only these scenario actions: `narrative_cue`,
`objective`, `objective_complete`, `outcome`, `set_skybox`, `start_timer`, and
`destroy_ship`.

| Filter | Supported events |
|---|---|
| `entity(...)`, `id(...)` | All five events |
| `item(id = ...)` | `OnItemUsed` |
| `asteroid(id = ...)` | `OnAsteroidMined` |
| `expr(hp_fraction < N)` | `OnDamage` |

If you use `destroy_ship` in an `OnDamage` handler, pass the same ship ID to
both `filter entity(id = "<ship>")` and `destroy_ship(id = "<ship>")`.

Add `once <namespace>/<name>` to run a handler one time. Do not mix repair or
cargo drop actions with scenario actions in the same handler; write two separate
handlers for the same event instead.

## Check a mod with content lint

Run `content lint` before testing the mod in the game. See
[The .nova language](../nova-language/#check-the-file) for the command and
common mistakes.
