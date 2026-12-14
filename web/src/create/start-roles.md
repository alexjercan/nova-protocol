# Start roles for mods

A `StartRole` is one New Game start: the icon and difficulty its row
shows, the catalog
hull the player flies, the kit it starts with, a sum of credits and cargo,
the job mix its station boards lean to, and its goal, a finite chain of
steps that each pay a reward. Roles are content like ships and stations. Create a new id to
add a role, or reuse a base id to replace that role. The New Game wizard
lists the roles in merge order.

This page is the field-by-field start role reference. For general RON
spelling rules, see
[RON spelling rules](../reference/#how-ron-content-is-written).

## The StartRole item

```ron
[
    StartRole((
        id: "my_courier",
        name: "Courier",
        icon: Container,
        difficulty: One,
        about: "A light freighter with no weapons. Carry cargo between stations.",
        hull: "light_freighter",
        kit: (
            credits: 2000,
            stock: {
                "Rations": 50,
                "WaterIce": 50,
            },
        ),
        jobs: Trade,
        goal: (
            title: "Courier runs",
            steps: [
                (kind: CargoRuns(jobs: 3), reward_cr: 3000),
                (kind: StationsOwned(stations: 1), reward_cr: 10000),
            ],
        ),
        research_grants: [],
        fitted_section_perks: [],
        lore: "Stations need what they cannot make. Couriers carry it.",
    )),
]
```

Every field is required.

| field | type | meaning |
|---|---|---|
| `id` | string | the id the role is picked by. A mod reusing a base id REPLACES that role |
| `name` | string | the name a picker shows |
| `icon` | `Drill`, `Claw`, `Container`, `Star`, `Shield` or `Blades` | the shape drawn beside the name in the New Game role list and on the Load list. Lint refuses any other value |
| `difficulty` | `One`, `Two` or `Three` | the stars the New Game role list shows for the role, out of three: how much experience its goal takes. Only the list reads it |
| `about` | string | how the role plays, for a reader |
| `hull` | string | the id of a [ship design](../ships/) the player starts in: a base ship id, one of your mod's own, or one from a mod you depend on |
| `kit` | kit | what the ship starts with, see below |
| `jobs` | `Mining`, `Salvage`, `Trade`, `Bounty`, `Patrol` or `Raid` | the job mix every station board leans to for this start, see [Jobs](../stations/#jobs) |
| `goal` | goal | the role's goal, a chain of steps, see [The goal](#the-goal) |
| `research_grants` | list of research node ids | the [research nodes](../research/) the player holds from the New Game on, see [Research grants](#research-grants). `[]` grants nothing |
| `fitted_section_perks` | list of section ids | the sections above advancement 0 that the starting hull may carry, see [Fitted section perks](#fitted-section-perks). `[]` allows none |
| `lore` | string | background text for the role |

A `kit` has two fields, both required:

| field | type | meaning |
|---|---|---|
| `credits` | whole number | the credits the ship starts with |
| `stock` | stock | the items the cargo starts with, in the [stock format](../objects/#inventory). It must fit the hull's cargo (100 kg per hull section) |

## The goal

A `goal` is a finite chain of steps the role plays toward, read off the
saved world. The first step not yet paid is the current step. Once its line
is met, the HUD notice reads `GOAL-n done: hand in` and its row in the Jobs
pane enables **Hand in**, from anywhere: docked or in flight. The hand-in
pays the step's `reward_cr` to the player, from no station, and the next
step is current. The last paid step meets the goal. It is not an ending:
the world is an endless sandbox, a met goal stamps the save and nothing
else, and there is no completion screen. A goal has two fields, both
required:

| field | type | meaning |
|---|---|---|
| `title` | string | the name the New Game role step, the Jobs pane and the Load screen show |
| `steps` | list of steps | the steps in the order they are handed in. At least one |

A step has two fields, both required:

| field | type | meaning |
|---|---|---|
| `kind` | step kind | what the save must show, one of the kinds below |
| `reward_cr` | whole number | the credits its hand-in pays, above zero |

| kind | fields | met when |
|---|---|---|
| `OreDeliveries` | `jobs` | the player handed in `jobs` Procure jobs whose item is in the `Raw` category: ore and ice |
| `Recoveries` | `jobs` | the player handed in `jobs` Recover jobs |
| `CargoRuns` | `jobs` | the player handed in `jobs` Procure, Supply or Escort jobs |
| `KillList` | `hulls` | the player handed in Neutralize jobs naming `hulls` distinct hulls |
| `Patrols` | `jobs` | the player handed in `jobs` Distress, Supply or Escort jobs |
| `Outlaw` | `hulls` | the player or a fleet escort raided `hulls` ships: neutralized them, the last hit theirs and no more than 30 s old (the rule an [offence](../stations/#civilization-relations) is recorded by). Any ship counts, on any side, of any civilization or none: a trader, a patrol, a raider a job put in the world. A station does not count, and neither does a ship of the player's own: a fleet escort, an owned ship, a worker of an owned station |
| `StationsOwned` | `stations` | the player owns `stations` stations, live or kept in a sector left behind |

Every count is a whole number above zero. Each base role has two steps:
its own line, three of its kind, for 3,000 cr, then `StationsOwned(stations:
1)` for 10,000 cr. The own lines are `industrial` three ore deliveries,
`scavenger` three recoveries, `transport` three cargo runs, `bounty_hunter`
a kill list of three hulls, `military` a patrol record of three jobs and
`pirate` three hulls taken (`Outlaw`).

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

## Fitted section perks

A start hull carries sections of `advancement` 0 only, but for its fitted
perks. A perk lets the first fit of the hull carry that section. It grants
no research and no build access: a new one is placed only at a station that
builds it, as for every other role. Such a station holds the research that
opens the section, or the player owns it and holds that research. Military,
the one base role with a perk, starts with a `torpedo_section` Serpent
bay. The other base roles list none.

## Overlay and lint

Overlay is last-wins by id, as for every content kind: a mod that defines a
`StartRole` with a base id replaces it whole. Roles keep their load order, so
a replaced role keeps its place in the list and a new role comes after the
base roles.

A role without a `difficulty` does not parse: `content lint` stops with
``Unexpected missing field named `difficulty` in `StartRole` ``, and the
game disables the mod at load.

`content lint` and the content check at load both report an error for a
role that:

- names a `hull` no visible ship design has (the base ships, your own, and
  those of the mods you depend on);
- names a `hull` with no cargo intake section: an open-world ship jettisons
  and takes cargo in through one;
- names a `hull` whose cargo intake reaches as far out as a docking port's
  face, where a berthed ship parks;
- names a `hull` with a section above `advancement` 0 that its
  `fitted_section_perks` does not list;
- lists a fitted perk that is no known section, that is not on the hull,
  or that it lists twice;
- seeds its kit `stock` with an unknown item;
- seeds a kit heavier than the hull's cargo;
- gives its `goal` no step, a step a count of zero or a `reward_cr` of 0;
- grants a research node the merged tree does not hold, the research root,
  which every run holds, or one node twice.

## In the game

The second step of the New Game wizard lists the roles and selects the
first. Each row shows the role's `icon`, its `name` and its `difficulty`
as filled stars out of three, in a fixed Difficulty column. A screen reader
reads the stars as `Difficulty: 1 star out of 3`. The details pane shows
the selected role's `name`, `about`, the hull's design name, the kit, the
goal's `title` as its milestone, and the
`lore`. In the game the Jobs pane lists every step of the goal under Goal, after
the held jobs; the current step shows its Hand in once its line is met. **Create** starts
the base `open_world` scenario, whose
[`SpawnStartRole`](../actions/#spawnstartrole) action spawns the role's hull
with its kit and binds its weapons, docked at the starting station: the
nearest station of a civilization that begins as the player's Ally.

The world save records the role id. A Load refuses a world whose role id
the loaded content does not define, with
`its start role '<id>' is not in the loaded content`. The content check runs
first, so a role that a mod change removed shows `content changed`.

## Base start roles

<!-- Kits: crates/nova_authoring/src/base_content/start_roles.rs
     `start_role_catalog`; prices: assets/base/items/base.content.ron. -->

A kit's worth at ask is its credits plus its items at their `ask_cr` per
`lot`. An unarmed role starts with 2,200 cr, an armed one with
1,800 cr and the scavenger, whose hull is the dearest, with 1,500 cr. A
PDC-armed hull also carries 3,000 `PdcRound` in its shared cargo, not per
mount: 30 whole lots of 100 at 10 cr each, so 300 cr at ask. Every kit also
carries 3 `RepairKit`, 360 cr at ask, and 1 `Frame` and 2 `Panel`, 268 cr
at ask, so each start can rebuild one light hull section before it can craft
a frame or a panel.

The base roles are listed in the order the wizard shows them.

| id | difficulty | hull | kit |
|---|---|---|---|
| `industrial` | `One` | `mining_tug` | 2,200 cr, 15 `HullPlate`, 25 `Rations`, 1 `Frame`, 2 `Panel`, 3 `RepairKit` |
| `transport` | `One` | `light_freighter` | 2,200 cr, 50 `Rations`, 50 `WaterIce`, 10 `HullPlate`, 1 `Frame`, 2 `Panel`, 3 `RepairKit` |
| `scavenger` | `One` | `salvage_hauler` | 1,500 cr, 3,000 `PdcRound`, 10 `HullPlate`, 1 `Frame`, 2 `Panel`, 3 `RepairKit` |
| `bounty_hunter` | `Two` | `interceptor` | 1,800 cr, 3,000 `PdcRound`, 10 `HullPlate`, 1 `Frame`, 2 `Panel`, 3 `RepairKit` |
| `military` | `Two` | `patrol_picket` | 1,800 cr, 2 `Torpedo`, 3,000 `PdcRound`, 10 `HullPlate`, 1 `Frame`, 2 `Panel`, 3 `RepairKit` |
| `pirate` | `Three` | `raider` | 1,800 cr, 3,000 `PdcRound`, 10 `HullPlate`, 1 `Frame`, 2 `Panel`, 3 `RepairKit` |

The roles are generated into `assets/base/roles/base.content.ron`.

The proof is `system_start_roles`: for each base role, New Game spawns the
role's hull with its kit and its weapons bound, the hull passes the post-build
checks, docks at a generated station and jettisons an item through its cargo
intake and takes it back in, and Load last save brings the role,
the hull and the kit back from disk. The `military` walk of `start_role_sandbox`
(`NOVA_AUTOPILOT=1`) proves the fitted perk: its start station, at T1,
refuses a second Serpent bay at every free socket with no blueprint, still
refuses it once the station holds Torpedo bays, and once the player holds
Torpedo bays refuses it above the T1 station's tier. With the station at T2,
a walk fixture, the same add places one.
