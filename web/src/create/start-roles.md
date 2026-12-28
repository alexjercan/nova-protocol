# Start roles for mods

A `start_role` defines one New Game start: its icon, difficulty rating, starting ship design, starting credits and cargo, optional starting research grants, and a goal with rewarded steps. Roles are `.nova` declarations—declare a new ID to add a role, or reuse a base ID to replace it. The New Game wizard lists roles in merge order.

See [Mod files](../mod-files/#content-files) for how `.nova` files fit into a mod bundle.

## The start_role declaration

```nova
start_role my_mod/courier {
  name = "Courier"
  icon = container
  difficulty = 1
  description = "A light freighter with no weapons. Carry cargo between stations."
  lore = "Stations need what they cannot make. Couriers carry it."
  ship = base/light_freighter
  style = base/civilian
  cargo {
    credits = 2000
    items = [
      { item = base/Rations, qty = 50 },
      { item = base/WaterIce, qty = 50 },
    ]
  }
  goal {
    title = "Courier runs"
    steps = [freight = 3 x base/freight_delivery, station = 1 x base/first_station]
  }
}
```

Every field is required except `grants`.

| field | type | meaning |
|---|---|---|
| id | `<namespace>/<name>` | Role ID selected in New Game. Reusing a base ID replaces that role. |
| `name` | string | Display name in the New Game role list. |
| `icon` | `drill`, `claw`, `container`, `star`, `shield`, or `blades` | Icon shown beside the role in New Game and Load lists. |
| `difficulty` | `1`, `2`, or `3` | Difficulty rating shown as filled stars out of three in the New Game role list. |
| `description` | string | Gameplay description shown in the role details panel. |
| `lore` | string | Background text for the role. |
| `ship` | ship id | Starting [ship design](../ships/) from base content, your mod, or a dependency. |
| `style` | style id | [Style](../styles/) applied to the starting ship (such as `base/industrial`). |
| `cargo` | block | Starting credits and items (see below). |
| `goal` | block | Ordered chain of goal steps (see [Start role goal steps](#the-goal)). |
| `grants` | list | Optional `grant_research(<node>)` entries granted at New Game (see [Research grants](#research-grants)). |

The `cargo` block has two fields:

| field | type | meaning |
|---|---|---|
| `credits` | whole number | Starting credits on the player ship. |
| `items` | list | `{ item = <id>, qty = <count> }` entries; total mass must fit the ship's cargo capacity (100 kg per hull section). |

<a id="the-goal"></a>
## Start role goal steps

A `goal` is an ordered list of steps tracked against the saved world. The first unpaid step is the current step. Once its target is met, the HUD posts `GOAL-n done: hand in` and the Jobs pane enables **Hand in** (usable docked or in flight). Handing in pays the referenced job's `reward_cr` formula and advances to the next step. Completing the final step records goal completion in the save without ending the sandbox.

| field | type | meaning |
|---|---|---|
| `title` | string | Goal title shown in New Game, Jobs, and Load screens. |
| `steps` | list of steps | At least one step, in hand-in order. |

Write each step as `<id> = <count> x <job>`: a unique local ID, the required positive count, and the job definition supplying the rule and reward (for example, `steps = [ore = 3 x base/ore_delivery, station = 1 x base/first_station]`). Saves record paid steps by ID rather than position, so inserting or reordering steps preserves progress, while removing a step ID that a save already paid prevents that save from loading.

A board step counts hand-ins of that exact job definition (scripted jobs and distress calls do not count). `own_station` counts currently owned stations (including in unloaded sectors), and `raid_ships` counts saved player or fleet takedowns of non-player, non-station ships. Milestone jobs use weight `0` so they never appear on station boards.

When a board step completes, its `reward_cr` formula reads the cargo and target facts of the qualifying hand-in (`count` is the required count; milestone formulas can also read `owned_stations` and `hulls_taken`).

Progress is evaluated each frame from saved counters, so earlier progress can immediately satisfy a later step once it becomes current. Goal events fire [`OnGoalStepDone` and `OnGoalStepHandedIn`](../events/), and payouts fire `OnCreditsChanged` with cause `GoalReward`.

## Research grants

Each `grant_research(<node>)` entry gives the player that research node at New Game without granting its prerequisites. Granted nodes apply at all owned stations and satisfy prerequisites for later nodes. Saves store grants separately from completed research (all granted nodes must still exist on load). A granted [repeating node](../research/#repeating-nodes) grants one level and cannot be researched again.

Three base roles grant starting research: Industrial (`base/mining_beam`), Bounty Hunter (`base/pdc_ammo`), and Scavenger (`base/refit_cost_1`, Salvage Recovery I). The other base roles grant none.

## Overlay and lint

Reusing a base `start_role` ID replaces that role in place; new roles appear after base roles in load order.

`content lint` and load validation report an error if a role:

- omits `difficulty` or sets a value other than `1`, `2`, or `3`;
- references an unknown `ship` or `style`;
- uses a `ship` with no cargo intake, or whose cargo intake extends as far as a docking port face;
- includes an unknown item in `cargo` or exceeds the ship's cargo capacity;
- has no goal steps, duplicate step IDs, a step count of `0`, or a job with `reward_cr` of `0`;
- grants an unknown research node, the research root, or the same node twice.

## In the game

Step 2 of the New Game wizard lists all roles with their `icon`, `name`, and `difficulty` stars (`Difficulty: 1 star out of 3` for screen readers). Selecting a role shows its `name`, `description`, ship name, starting kit, goal `title`, and `lore`. Clicking **Create** starts `base/open_world`, where [`SpawnStartRole`](../actions/#spawnstartrole) spawns your ship with its kit and bound weapons, docked at the nearest Allied station.

Saves record the role ID; loading fails with `its start role '<id>' is not in the loaded content` if a mod change removed that role.

## Base start roles

<!-- Kits: crates/nova_authoring/src/base_content/start_roles.rs
     `start_role_catalog`; prices: assets/base/items/base.nova. -->

Unarmed roles start with 2,200 cr, armed roles with 1,800 cr, and Scavenger with 1,500 cr. Ships with PDC turrets start with 3,000 `base/PdcRound` in cargo. Every base kit includes 3 `base/RepairKit`, 1 `base/Frame`, and 2 `base/Panel` (enough to rebuild one light hull section). Base roles are generated into `assets/base/roles/base.nova`.

| id | difficulty | hull | kit |
|---|---|---|---|
| `base/industrial` | `1` | `base/mining_tug` | 2,200 cr, 15 `base/HullPlate`, 25 `base/Rations`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/transport` | `1` | `base/light_freighter` | 2,200 cr, 50 `base/Rations`, 50 `base/WaterIce`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/scavenger` | `1` | `base/salvage_hauler` | 1,500 cr, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/bounty_hunter` | `2` | `base/interceptor` | 1,800 cr, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/military` | `2` | `base/patrol_picket` | 1,800 cr, 2 `base/Torpedo`, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/pirate` | `3` | `base/raider` | 1,800 cr, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
