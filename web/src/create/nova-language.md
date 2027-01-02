# The .nova language

<!-- Grammar: crates/nova_lang/src/lexer.rs, parser.rs (`parse_file` lists the
     declaration words), expr.rs. Checks: crates/nova_lang/src/compile.rs.
     Scenario lowering: crates/nova_assets/src/merge/nova/scenario.rs. Actions:
     crates/nova_scenario/src/actions/mod.rs. The full example passes
     `content lint`. -->

This page lists the complete syntax for `.nova` files and shows a working
example. You or an AI agent can use this page to write a `.nova` file. Each
content kind, such as `item` or `section`, also has its own page with a table of
all fields.

## Mod folder and bundle manifest

A mod is stored in a folder named after the mod ID. Define gameplay content in
`.nova` files. Define meshes, sounds, styles, campaigns, lessons, UI themes, and
music in `.content.nova` files. The bundle manifest `<mod-id>.bundle.nova` lists
every content file and resource in the mod.

`my-mod/my-mod.bundle.nova`:

```nova
bundle {
  content = ["my-mod.nova", "my-mod.content.nova"],
  resources = [],
  meta = {
    name = "My Mod",
    description = "Syntax sample.",
    author = "You",
    version = "0.1.0",
  },
}
```

`my-mod/my-mod.content.nova`:

```nova
section_presentation {
  id = "my_mod/thick_hull",
  kind = hull(render_mesh = "dep://base/gltf/hull-01.glb#Scene0"),
}
```

## Complete .nova example

This example file defines an item, two recipes, a research node, a ship section,
a cargo table, a job, an encounter, an Open World rule, and a scenario.

`my-mod/my-mod.nova`, 115 lines:

```nova
mod "my-mod"

// 1. A new item and the recipe that makes it.
item my_mod/survey_core {
  name = "Survey core"
  description = "A sealed sensor core."
  category = parts
  mass_g = 5_000
  target_price_cr = 52
}

recipe my_mod/survey_core {
  inputs { base/Frame = 1 }
  outputs { item my_mod/survey_core = 1 }
  duration = 12s
}

// 2. A research node that opens the recipe.
research my_mod/survey_cores {
  name = "Survey cores"
  description = "Survey cores crafted on your ship."
  needs = [base/structural_parts]
  cost { 10 x base/ResearchPack duration 20s }
  effects = [unlock_recipe(my_mod/survey_core)]
}

// 3. A new hull section and the recipe that builds it.
section my_mod/thick_hull {
  name = "Thick Hull"
  description = "A heavier hull block."
  integrity = 350
  density = 1.5
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}

recipe my_mod/assemble_thick_hull {
  inputs {
    base/Frame = 2
    base/Panel = 2
  }
  outputs { section my_mod/thick_hull = 1 }
}

// 4. A drop table, a job, and an encounter.
cargo my_mod/crate {
  credits = 60..120
  rolls = 2
  items = [
    { item = base/IronOre, qty = 1..4, weight = 3 },
    { item = base/Rations, qty = 1..3, weight = 1 },
  ]
}

job my_mod/ore_run {
  name = "Ore run"
  kind = delivery
  weight = 2
  category = raw
  reward_cr = 250 + 1.5 * (qty * item_ask_cr)
}

encounter my_mod/supply_call {
  weight = 1
  player_filter = any
  kind = hail(supply, "Our stores are empty. Can you spare some?")
}

// 5. An open-world rule: a survey core also repairs.
world {
  on OnItemUsed {
    filter item(id = my_mod/survey_core)
    consume_item(my_mod/survey_core, 1)
    repair_section(target = most_damaged, health = 40, duration = 5s)
  }
}

// 6. A small scenario: fly to a beacon.
scenario my_mod/first_flight {
  name = "First flight"
  description = "Reach the beacon."
  role = chapter
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [map, hull, comms])

  on OnStart {
    spawn_scenario_object(
      base = {
        id = "player_spaceship",
        name = "Your ship",
        position = (0, 0, 0),
        rotation = (0, 0, 0, 1),
      },
      kind = spaceship(
        design = prototype(id = "base/mining_tug"),
        look = { style = "base/industrial" },
        controller = player(input_mapping = { mining_beam = [mouse(left)] }),
        initial_velocity = (0, 0, 0),
        inventory = {},
        credits = 500,
        lootable = false,
      ),
    )
    spawn_light(id = "sun", dir = (-1, -1, -1), illuminance = 11000, color = "#FFF5E6", shadows = true)
    spawn_zone(id = "beacon_area", radius_m = 200, pos = (0, 0, -2000))
    objective(id = "reach", text = "Fly to the beacon.")
  }

  on OnEnter once reached label "Beacon reached" {
    filter entity(id = "beacon_area", other_id = "player_spaceship")
    objective_complete(id = "reach")
    outcome(kind = victory, message = "Beacon reached.")
  }
}
```

## Basic syntax and value types

The parser ignores spaces, tabs, and line breaks between tokens.

| Value type | Syntax |
|---|---|
| Comment | `// to the end of the line`, `/* block comment, which can nest */` |
| String | `"text"` on one line. Supported escapes: `\n`, `\r`, `\t`, `\"`, `\\`. |
| Number | `5000`, `5_000`, `1.5`. A decimal number must have a digit before and after the dot. |
| Duration | `12s`, `0.5s`. Include the `s` unit for seconds. |
| Percent | `-10%`, `25%` |
| ID | `my_mod/thick_hull`. An ID has a namespace and a name separated by a slash. |
| Word | `hull`, `player`, `victory`, `none`, `true` |
| List | `[a, b]`. A trailing comma after the last item is allowed. |
| Record | `{ name = value, "key" = value }`. Each key in a record must be unique. |
| Vector | `(x, y, z)`. Units are meters in a scenario and cells in a ship layout. |
| Range | `1..4` |
| Call | `hull()`, `entity(id = "beacon_1")` |
| Block field | `name = value`. A comma between block fields is optional. |

## Structure of a .nova file

```nova
mod "<mod-id>"                 // optional; must be the first line of code

<kind> <namespace>/<name> {     // a new ID adds content; a dependency ID replaces it
  field = value
}

world { on <Event> { ... } }    // Open World rules
```

## All .nova declarations

Every block in a `.nova` file starts with one of these keywords. The compiler
reports an error for an unknown field.

| Declaration | Fields | Field reference |
|---|---|---|
| `consts` | Use `consts pricing`, `salvage`, `cargo`, or `refurbishment` to set game-wide values. | [Market pricing](../prices/), [Mod files](../mod-files/#refurbishment-parts) |
| `item` | `name`, `description`, `category`, `mass_g`, `target_price_cr` (optional) | [Items](../items-recipes-rules/#items) |
| `recipe` | `inputs { id = n }`, `outputs { item id = n }` or `outputs { section id = 1 }`, `duration` (for item recipes) | [Recipes](../items-recipes-rules/#recipes) |
| `hull_repair` | A pattern (`*`, `ns/*`, or `ns/name`), then `item`, `health`, `duration` | [Hull repairs](../items-recipes-rules/#hull-repairs) |
| `section` | `name`, `description`, `integrity`, `density`, `collider`, `link_points`, `strip_yield`, `strip_keep`, `kind` | [Ship sections](../sections/) |
| `ship`, `station` | `name`, `sections = [{ id, section, pos, rot }]`. One unit is one 10 m cell. `rot` is in degrees. A `ship` can also have `prop = true`. | [Ships](../ships/), [Stations](../stations/) |
| `research` | `name`, `description`, `needs`, `cost { N x item duration Ts }`, `effects`, `repeats`, `repeat_scale` | [Research](../research/) |
| `cargo` | `credits = a..b`, `rolls`, `items = [{ item, qty = a..b, weight }]` | [Cargo tables](../cargo/) |
| `asteroid` | `kind`. To define ore drops, add an `OnAsteroidMined` handler to `world`. | [Cargo tables](../cargo/) |
| `faction_profile` | `name`, `name_variants`, `roles { role = { colors, style, blueprints, cargo } }` | [Faction palettes](../palettes/) |
| `job` | `name`, `kind`, `weight`, `player_filter`, `category`, `items`, `qty`, `targets`, `reward_cr` | [Jobs](../jobs-encounters/#jobs) |
| `encounter` | `weight`, `player_filter`, `kind` | [Encounters](../jobs-encounters/#encounters) |
| `start_role` | `name`, `icon`, `difficulty`, `description`, `lore`, `ship`, `style`, `cargo { }`, `goal { }`, `grants` | [Start roles](../start-roles/) |
| `scenario` | `name`, `description`, `cubemap`, `world`, optional `role`, `thumbnail`, `skybox_brightness`, `keys`, `watches`, then `on` handlers | [Scenario files](../scenarios/) |
| `world` | A `world` block has no ID. It contains `on` handlers that run in the Open World. | [World rules](../items-recipes-rules/#world-rules) |

## Section kinds

Set a section kind as a call, such as `kind = turret(...)`. Every argument must
be named. See [Ship sections](../sections/) for what each argument does.

| Kind | Arguments |
|---|---|
| `hull` | none |
| `thruster` | `magnitude` |
| `controller` | `torque`, `steering_lag` |
| `turret` | `ammo`, `muzzle_speed_mps`, `range_m`, `damage`, `damage_type`, `magazine`, `pivots = [pivot(role, speed_deg_s, min_deg, max_deg)]`, `muzzles = [muzzle(id, rpm)]` |
| `torpedo` | `ammo`, `rpm`, `launch_speed_mps`, `lifetime`, `acceleration_mps2`, `burn_time`, `arm_time`, `arm_distance_m`, `ignition_delay`, `nav_constant`, `blast_radius_m`, `blast_damage`, `health`, `weave_angle_deg`, `weave_rate_deg_s`, `magazine` |
| `railgun` | `ammo`, `charge`, `speed_mps`, `range_m`, `damage`, `power`, `rake_radius_m` (optional), `recoil`, `magazine` |
| `docking` | `capture_radius_m`, `capture_angle_deg`, `max_speed_mps`, `max_angular_speed_deg_s` |
| `cargo_intake` | `reach_m`, `pull_speed_mps`, `capture_gap_m`, `aperture_width_m`, `aperture_height_m`, `eject_speed_mps` |
| `mining` | `range_m`, `pulse_interval`, `carve_radius_cells` |

You can write `magazine` in three forms: `unlimited`,
`limited(capacity = N, reload = none)`, or
`limited(capacity = N, reload = batch(delay = 2s, amount = N))`.

## Event handlers

```nova
on <Event> [once <id>] [label "text"] [at (x, y)] {
  filter <call>, <call>      // all filters must pass; multiple filter lines are allowed
  <action>(...)              // actions run from top to bottom
}
```

Use a plain name for `once` in a scenario and `namespace/name` in `world`. The
`label` and `at` fields set the block label and position in the Mod Editor and
do not change how the handler runs.

- **Filters:** `entity`, `timer`, `cinematic`, `ship_order`, `expression`,
  `conditional` (with `not`, `and`, `or`). See [Filters](../filters/).
- **Objects for `spawn_scenario_object`:** `anchor`, `asteroid`, `planet`,
  `spaceship`, `station`, `beacon`, `light`. See [Scenario objects](../objects/).
- **Short forms:** `spawn_ship`, `spawn_station`, `spawn_asteroid`, `spawn_zone`,
  `spawn_light`, `start_timer`.

A `world` block supports only five events and a small set of actions. See
[World rules](../items-recipes-rules/#world-rules) for the full table.

### Scenario events

See [Events](../events/) for when each event fires and what payload fields it
provides.

`OnActionRefused` `OnAdded` `OnAutopilotCanceled` `OnCinematicFinished`
`OnCinematicSkipped` `OnCombatLockEnd` `OnCombatLockStart` `OnComponentLock`
`OnControlSwitched` `OnCrafted` `OnCreditsChanged` `OnDamage`
`OnDefeated` `OnDestroyed` `OnDocked` `OnEnter`
`OnEscortHired` `OnExit` `OnFleetOrder` `OnGiven`
`OnGoalStepDone` `OnGoalStepHandedIn` `OnGotoComplete` `OnGotoStart`
`OnHelmReleased` `OnHelmTaken` `OnInterfaceOpened` `OnItemUsed`
`OnJettisoned` `OnJobAccepted` `OnJobDone` `OnJobDropped`
`OnJobHandedIn` `OnMatchComplete` `OnMined` `OnMiningMissed`
`OnNeutralized` `OnOrbitEnd` `OnOrbitLap` `OnOrbitStable`
`OnOrbitStart` `OnOrbitUnstable` `OnOutcome` `OnPickedUp`
`OnPointDefenseBlocked` `OnRebuilt` `OnRefurbished` `OnRelationChanged`
`OnReloaded` `OnRepaired` `OnResearched` `OnResume`
`OnSectionBound` `OnSectorEntered` `OnShipOrderCanceled` `OnShipOrderComplete`
`OnShipOrderFailed` `OnShipOrderInterrupted` `OnShipOrderResumed` `OnStart`
`OnStationBought` `OnStationOrder` `OnStopComplete` `OnStored`
`OnStripped` `OnTaken` `OnTimerEnd` `OnTraded`
`OnTravelLockEnd` `OnTravelLockStart` `OnUndocked` `OnUpdate`
`OnWithdrawn`

### Actions by group

See [Actions](../actions/) for the arguments of each action.

| Group | Actions |
|---|---|
| spawning | `spawn_scenario_object` `spawn_start_role` `scatter_objects` `spawn_canister` `despawn_scenario_object` `create_scenario_area` |
| mission | `objective` `objective_complete` `objective_marker_attach` `objective_marker_detach` `narrative_cue` `hud_readout` `objective_chip_hold` `hint_emphasis_set` `hint_emphasis_clear` |
| sound | `play_sound` `play_music` `stop_music` |
| pacing | `sequence` `cinematic` `pick_one` `cancel_cinematic` `cinematic_title` |
| flow | `outcome` `next_scenario` `backdrop_done` |
| ships | `set_ship_capability_stop` `set_ship_capability_goto` `set_ship_capability_orbit` `set_ship_capability_lock` `set_ship_capability_rcs` `set_ship_capability_point_defense` `set_allegiance` `set_infinite_ammo` `refill_ammo` `zero_ship_motion` `destroy_ship` |
| helm orders | `move_ship_to` `force_align` `stop_ship` `patrol_ship` `orbit_ship` `clear_ship_order` |
| forced fire | `force_railgun_fire` `force_torpedo_fire` |
| AI constraints | `set_ai_leash` `set_ai_engage_range` `set_ai_point_defense_range` |
| trade | `grant_credits` `give_items` `take_items` `post_job` `set_station_price_multiplier` |
| world state | `set_relation` `grant_research` |
| state | `variable_set` `timer_start` `timer_cancel` `debug_message` |
| view | `set_camera` `set_camera_anchor` `release_camera` `screenshot` `set_skybox` |
| control | `suspend_player_control` `resume_player_control` |

`destroy_ship(id = "<ship>")` destroys a ship spawned by the scenario. The ship
explodes the same way as a ship destroyed in combat.

## Math

You can write math formulas in numeric fields such as `reward_cr` and
`repeat_scale`. The table lists operators from lowest to highest precedence
(functions and powers evaluate first, and comparisons evaluate last). Division
by zero causes an error. You cannot use `and` or `or` in these formulas.

| Precedence | Operators |
|---|---|
| Compare | `==` `!=` `<` `<=` `>` `>=` |
| Add | `+` `-` |
| Multiply | `*` `/` |
| Sign | `+x` `-x` |
| Power | `^`, right to left |
| Functions | `ceil` `floor` `round` `abs` (1 value), `min` `max` (2), `clamp` `lerp` (3) |

Each field defines which variable names you can use. See
[The reward](../jobs-encounters/#the-reward) for the variable names available in
`reward_cr`.

## File paths: self:// and dep://

| Path | Meaning |
|---|---|
| `self://` | Points to a file inside your mod. List the file in `resources`. |
| `dep://base/` | Points to a file in the base game. See [Base content catalog](../base-content/). |
| `dep://other-mod/` | Points to a file in another mod. List that mod in `dependencies`. |

## Common mistakes

Check these rules if a mod fails to load or produces an unexpected result.

| Mistake | Rule |
|---|---|
| Wrong folder name | Name the folder after the mod ID and use the same ID in the `mod "..."` header. Replace hyphens with underscores in content IDs (for example, mod `my-mod` uses `my_mod/thick_hull`). |
| Missing presentation | Add a presentation with the same ID in a `.content.nova` file for every `section`, `ship`, `station`, and `asteroid`. Missing one causes an error such as `missing_section_presentation`. |
| Wrong math syntax | Use infix formulas such as `n + 1` in numeric fields like `reward_cr`. Use nested calls such as `add(factor(name("n")), term(factor(literal(number(1)))))` in scenario filters and `variable_set`. See [Variables and expressions](../expressions/). |
| Wrong `controller` value | Use `controller = player` in `spawn_ship`. Use `controller = player(input_mapping = {...})` in `spawn_scenario_object`, and bind each weapon and mining beam. |
| `spawn_ship` with a base game ship | In a mod, `content lint` reports `undeclared mod resource` for base cockpit sounds with `spawn_ship`. Use `spawn_scenario_object` as shown in the complete example. |
| `once` in a `world` handler | Repair and cargo drop handlers reject `once` with `unsupported_global_once`. |
| `on` handler outside a block | Place every `on` handler inside a `world` block or a `scenario` block. |
| Negative powers (`-2 ^ 2`) | The minus sign applies before the power operator, so `-2 ^ 2` evaluates to `4`. Write `-(2 ^ 2)` to get `-4`. |

## Check the file

Run `content lint` from the root of the game repository after each edit:

```sh
nix develop --command cargo run content lint --target path/to/my-mod
```

Fix any reported errors and rerun the command until the output reports
`0 error(s)`. If you use an AI agent, tell the agent to run this command after
edits until it reports `0 error(s)`.

You can also read two example mods in the repository:
`assets/mods/example/example.nova` is a small commented example, and
`webmods/the-ledger/` is a complete campaign.
