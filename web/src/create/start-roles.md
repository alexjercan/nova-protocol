# Start roles for mods

A `start_role` is one New Game start: the icon and difficulty its row
shows, the catalog
hull the player flies, the kit it starts with, a sum of credits and cargo,
and its goal, a finite chain of steps that each pay a reward. Roles are
`.nova` declarations like ships and stations. Declare a new id to add a
role, or a base id to replace that role. The New Game wizard lists the roles
in merge order.

This page is the field-by-field start role reference. See
[Mod files](../mod-files/#content-files) for the `.nova` file.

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

Every field is required, except `grants`.

| field | type | meaning |
|---|---|---|
| id | `<namespace>/<name>` | the id the role is picked by. A mod reusing a base id REPLACES that role |
| `name` | string | the name a picker shows |
| `icon` | `drill`, `claw`, `container`, `star`, `shield` or `blades` | the shape drawn beside the name in the New Game role list and on the Load list. Any other value fails |
| `difficulty` | `1`, `2` or `3` | the filled stars the New Game role list shows for the role, out of three: how much experience its goal takes. Only the list reads it. Any other value fails |
| `description` | string | how the role plays, for a reader |
| `lore` | string | background text for the role |
| `ship` | ship id | the [ship design](../ships/) the player starts in: a base ship id, one of your mod's own, or one from a mod you depend on |
| `style` | style id | the [style](../styles/) the start ship wears, `base/industrial`. A hull names no style of its own. Each base role names the style of its hull |
| `cargo` | block | what the ship starts with, see below |
| `goal` | block | the role's goal, a chain of steps, see [The goal](#the-goal) |
| `grants` | list | `grant_research(<node>)` for each [research node](../research/) the player holds from the New Game on, see [Research grants](#research-grants). Leave it out to grant nothing |

A `cargo` block has two fields:

| field | type | meaning |
|---|---|---|
| `credits` | whole number | the credits the ship starts with |
| `items` | list | `{ item = <id>, qty = <count> }` for each item the cargo starts with. It must fit the hull's cargo (100 kg per hull section) |

## The goal

A `goal` is a finite chain of steps the role plays toward, read off the
saved world. The first step not yet paid is the current step. Once its line
is met, the HUD notice reads `GOAL-n done: hand in` and its row in the Jobs
pane enables **Hand in**, from anywhere: docked or in flight. The hand-in
pays the referenced job's `reward_cr` formula to the player, from no station, and the next
step is current. The last paid step meets the goal. It is not an ending:
the world is an endless sandbox, a met goal stamps the save and nothing
else, and there is no completion screen. A goal has two fields, both
required:

| field | type | meaning |
|---|---|---|
| `title` | string | the name the New Game role step, the Jobs pane and the Load screen show |
| `steps` | list of steps | the steps in the order they are handed in. At least one |

A step is `<id> = <count> x <job>`: a local id, the number of hand-ins or
milestone units needed (a positive whole number), and the exact job definition
that supplies the step and its reward. For example,
`steps = [ore = 3 x base/ore_delivery, station = 1 x base/first_station]`.
The id is a local name and must be unique in the goal. The save records a paid
step by its id, not by its position. You can insert or reorder steps and the
saved progress still holds. If a save names a step id that the goal no longer
has, the game refuses to load that save.
A board step counts only hand-ins of that exact definition. A scripted job, trader
visit, or hail does not count. An `own_station` step counts currently owned
stations, including stations in frozen sectors. A `raid_ships` step counts saved
player or fleet takedowns of non-player, non-station ships. Both milestone kinds
have weight zero and never appear on station boards.

When a board step is met, its reward formula reads the cargo and target facts of
the hand-in that reached the threshold. `count` is the required number of
hand-ins or milestone units. Milestone formulas can also read `owned_stations`
and `hulls_taken`.

Progress is derived from the saved world each frame: the jobs you handed
in, the ships you raided, a count the save keeps, and the
stations you own. A count reached before its step is current counts: a
station bought before step 1 is handed in readies step 2 the moment step 1
is paid. The save records the play time of each hand-in; the goal is met at
the last one, and a Load brings them back. The world does not change on a
met goal. Two scenario events follow the chain,
[`OnGoalStepDone` and `OnGoalStepHandedIn`](../events/), and a reward fires
`OnCreditsChanged` with cause `GoalReward`.

## Research grants

A grant gives the player one research node from the New Game on, alone.
The node's effects apply at every station the player owns, as a researched
node's do, and it never changes a station's tier. A grant is not done
research: the player does not hold the node's prerequisites, and they stay
to research. A node that needs the granted node can use it as a
prerequisite. The save keeps the grants apart from the done research, and
a Load refuses a save whose grants are not exactly its role's list. A
granted [repeating node](../research/#repeating-nodes) holds one level and
cannot be researched again. Three base roles grant research: Industrial
holds `base/mining_beam`, Bounty Hunter holds `base/pdc_ammo` and Scavenger
holds `base/refit_cost_1` (Salvage Recovery I).
The other base roles grant none.

## Overlay and lint

Overlay is last-wins by id, as for every content kind: a mod that declares a
`start_role` with a base id replaces it whole. Roles keep their load order, so
a replaced role keeps its place in the list and a new role comes after the
base roles.

A `start_role` without a `difficulty`, or with one other than `1`, `2` or
`3`, fails `content lint`, and the game disables the mod at load.

`content lint` and the content check at load both report an error for a
role that:

- names a `ship` no visible ship design has (the base ships, your own, and
  those of the mods you depend on);
- names a `ship` with no cargo intake section: an open-world ship jettisons
  and takes cargo in through one;
- names a `ship` whose cargo intake reaches as far out as a docking port's
  face, where a berthed ship parks;
- names a `style` no loaded style authors;
- seeds its `cargo` with an unknown item;
- seeds a kit heavier than the hull's cargo;
- gives its `goal` no step, a duplicate step id, a step a count of zero or a job with a `reward_cr` of 0;
- grants a research node the merged tree does not hold, the research root,
  which every run holds, or one node twice.

## In the game

The second step of the New Game wizard lists the roles and selects the
first. Each row shows the role's `icon`, its `name` and its `difficulty`
as filled stars out of three, in a fixed Difficulty column. A screen reader
reads the stars as `Difficulty: 1 star out of 3`. The details pane shows
the selected role's `name`, `description`, the hull's design name, the kit,
the goal's `title` as its milestone, and the
`lore`. In the game the Jobs pane lists every step of the goal under Goal, after
the held jobs; the current step shows its Hand in once its line is met. **Create** starts
the base `base/open_world` scenario, whose
[`SpawnStartRole`](../actions/#spawnstartrole) action spawns the role's hull
with its kit and binds its weapons, docked at the starting station: the
nearest station of a civilization that begins as the player's Ally.

The world save records the role id. A Load refuses a world whose role id
the loaded content does not define, with
`its start role '<id>' is not in the loaded content`. The content check runs
first, so a role that a mod change removed shows `content changed`.

## Base start roles

<!-- Kits: crates/nova_authoring/src/base_content/start_roles.rs
     `start_role_catalog`; prices: assets/base/items/base.nova. -->

A kit's worth at ask is its credits plus its items at their `ask_cr` per
`lot`. An unarmed role starts with 2,200 cr, an armed one with
1,800 cr and the scavenger, whose hull is the dearest, with 1,500 cr. A
PDC-armed hull also carries 3,000 `base/PdcRound` in its shared cargo, not per
mount: 30 whole lots of 100 at 10 cr each, so 300 cr at ask. Every kit also
carries 3 `base/RepairKit`, 360 cr at ask, and 1 `base/Frame` and 2 `base/Panel`, 268 cr
at ask, so each start can rebuild one light hull section before it can craft
a frame or a panel.

The base roles are listed in the order the wizard shows them.

| id | difficulty | hull | kit |
|---|---|---|---|
| `base/industrial` | `1` | `base/mining_tug` | 2,200 cr, 15 `base/HullPlate`, 25 `base/Rations`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/transport` | `1` | `base/light_freighter` | 2,200 cr, 50 `base/Rations`, 50 `base/WaterIce`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/scavenger` | `1` | `base/salvage_hauler` | 1,500 cr, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/bounty_hunter` | `2` | `base/interceptor` | 1,800 cr, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/military` | `2` | `base/patrol_picket` | 1,800 cr, 2 `base/Torpedo`, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |
| `base/pirate` | `3` | `base/raider` | 1,800 cr, 3,000 `base/PdcRound`, 10 `base/HullPlate`, 1 `base/Frame`, 2 `base/Panel`, 3 `base/RepairKit` |

The base roles are `.nova` `start_role`s, generated into
`assets/base/roles/base.nova`; each holds its kit as exact inline `cargo`.

The proof is `system_start_roles`: for each base role, New Game spawns the
role's hull with its kit and its weapons bound, the hull passes the post-build
checks, docks at a generated station and jettisons an item through its cargo
intake and takes it back in, and Load last save brings the role,
the hull and the kit back from disk. The `base/military` walk of `start_role_sandbox`
(`NOVA_AUTOPILOT=1`) proves the fitted perk: its start station, at T1,
refuses a second Serpent bay at every free socket with no blueprint, still
refuses it once the station holds Torpedo bays, and once the player holds
Torpedo bays refuses it above the T1 station's tier. With the station at T2,
a walk fixture, the same add places one.
