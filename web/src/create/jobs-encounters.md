# Jobs & encounters

<!-- Job parser and checks: crates/nova_lang/src/parser.rs (`parse_job`),
     crates/nova_lang/src/compile.rs, crates/nova_gameplay/src/job_design.rs
     (`JobDesign`, `matches_player`, `faults`, `reward`). Board draw and reward
     facts: crates/nova_gameplay/src/jobs.rs (`station_job_offers`,
     `BoardPool::posting`, `reward_facts`, `job_goods`). Encounters:
     crates/nova_gameplay/src/encounter.rs (`EncounterDesign`,
     HAIL_LINE_MAX_CHARS 120) and compile.rs step 9b. Base files:
     assets/base/jobs/base.nova, assets/base/encounters/base.nova. The full
     example passes `content lint`. -->

A **job** is an offer posted on a station job board. An **encounter** is a ship
the player can meet while flying in the Open World. A mod can add new jobs and
encounters or replace base game definitions by ID.

## Job and encounter examples

```nova
mod "my-work"

// A board job: bring 5 to 12 iron or stone.
job my_work/smelter_order {
  name = "Smelter order"
  kind = delivery
  weight = 3
  items = [base/IronOre, base/StoneOre]
  qty = 5..12
  reward_cr = 300 + 1.6 * (qty * item_ask_cr)
}

// Only a ship with a weapon gets this one.
job my_work/hard_bounty {
  name = "Hard bounty"
  kind = bounty
  weight = 1
  player_filter = armed
  reward_cr = 1500 + target_sections * 300
}

// A stranded ship that asks for goods.
encounter my_work/cold_ship {
  weight = 1
  player_filter = any
  kind = hail(supply, "Our heaters are out and the stores are empty. Can you help?")
}

// Raiders in a ship that you choose.
encounter my_work/tug_raiders {
  weight = 1
  player_filter = armed
  kind = ambush(ship = base/mining_tug)
}
```

## Jobs

| Field | Required | Value |
|---|---|---|
| `name` | yes | Display name of the job. |
| `kind` | yes | One kind from [Job kinds](#job-kinds). |
| `weight` | yes | Relative chance that a job board selects this job. Weight 4 appears twice as often as weight 2. Use 0 to exclude the job from job boards. |
| `reward_cr` | yes | Formula for the reward in credits. See [The reward](#the-reward). |
| `player_filter` | no | Limits which player ships can receive the job: `any`, `armed`, `has_section(cargo_intake)`, or `has_section(docking_port)`. The default is `any`. |
| `items` | no | Eligible item IDs the job can request. If omitted, the job board selects an item. |
| `category` | no | One [item category](../items-recipes-rules/#items) the job can request. |
| `qty` | no | Quantity range, such as `5..12`. The minimum is 1. If omitted, the job kind supplies its default quantity. |
| `targets` | no | Ship IDs for a bounty job. **This field currently has no effect in the game.** `content lint` validates the IDs, but the job board does not read them when choosing a target. |

Use `items`, `category`, and `qty` with `delivery`, `salvage`, and `supply`
jobs. Job boards exclude `contraband` and `research` items even if a job lists
them. If no eligible item matches a job, the board selects a different job.

### Job kinds

| Kind | Objective |
|---|---|
| `delivery` | Deliver the requested items to the station. |
| `salvage` | Dock with the named wreck and take the requested items into cargo. |
| `escort` | Stay near the escorted cargo ship until it arrives. |
| `distress` | Dock with the ship that cannot fly. |
| `supply` | Deliver the requested items to the ship that cannot fly and dock with it. |
| `bounty` | Neutralize or destroy the target ship. |
| `own_station` | Own the required number of stations for a start role goal. |
| `raid_ships` | Neutralize the required number of ships for a start role goal. |

Use `own_station` and `raid_ships` only as goal steps for a
[start role](../start-roles/), with `weight = 0`.

### The reward

The job board evaluates the [math formula](../nova-language/#math) in
`reward_cr` when it posts the job, and pays that amount when the player hands it
in. The result is rounded to whole credits with a minimum of 1 cr.

| Variable | Meaning | Job kinds |
|---|---|---|
| `qty` | Number of requested items | `delivery`, `salvage`, `supply` |
| `item_ask_cr` | Price to buy one item in credits | `delivery`, `salvage`, `supply` |
| `distance_m` | Distance to the job target in meters | Every board job kind except `delivery` |
| `threat` | Number of enemy weapons | `bounty`, `escort` |
| `target_sections` | Number of sections on the target ship | `bounty` |
| `cargo_cr` | Value of the escorted ship's cargo in credits | `escort` |
| `raiders` | Number of enemy ships attacking the escorted ship | `escort` |
| `count` | Required count for the goal step | Goal steps |
| `owned_stations`, `hulls_taken` | Number of stations owned or hulls neutralized so far | Goal steps |

If a valid variable is not set for a job kind, it defaults to 0 (`count`
defaults to 1 on board jobs). An unknown variable name causes a lint error.

### Post a job from a scenario

Job boards select from `job` declarations. To give the player one specific job
from a scenario script, use the [`post_job`](../actions/#postjob) action. To run
a handler when the player accepts or finishes a job, use the
[job events](../events/#job-events).

## Encounters

An `encounter` block requires all three fields:

| Field | Value |
|---|---|
| `weight` | Relative chance that the encounter appears. Must be 1 or more. |
| `player_filter` | `any` for all player ships, or `armed` for ships with a weapon. |
| `kind` | One of the encounter kinds below. |

| Kind | Description |
|---|---|
| `hail(distress, "...")`, `hail(supply, "...")` | A stranded ship sends a distress call and offers a job. The game shows a `DISTRESS CALL` marker on the ship for both jobs. The message must be one line of 1 to 120 characters. |
| `ambush()` | The player encounters hostile raider ships. |
| `derelict()` | The player encounters a derelict wreck. |

You can specify optional fields on `ambush` and `derelict`:
`ambush(ship = <ship>, style = <style>, cargo = <cargo table>)`. Any omitted
field is chosen by the game.

To replace a base game encounter, use its existing ID (`base/distress_call`,
`base/supply_call`, `base/ambush`, or `base/derelict_find`). Your block replaces
the entire encounter.

To test an encounter immediately, run `encounter start my_work/cold_ship` in the
[command console](../../wiki/commands/) (requires cheats enabled). See
[Encounters](../../wiki/ships/#encounters) in the wiki for how encounters work,
and [Mod files: Encounters](../mod-files/#encounters) for all validation checks.

## Check a mod with content lint

Run `content lint` before testing the mod in the game. See
[The .nova language](../nova-language/#check-the-file) for the command and
common mistakes.
