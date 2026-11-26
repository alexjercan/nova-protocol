# Pirate goal: raid any ship

- STATUS: CLOSED
- PRIORITY: 40
- TAGS: v0.19.0, roles, progression

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions.

## User facts
- The pirate goal counts raids on any ship: neutral, enemy and others,
  not only friendly traders.

## Agent findings
- Step 1 counts trading hulls the player neutralizes, and each such kill
  is an offence (`crates/nova_gameplay/src/civilization.rs:135-140`,
  `crates/nova_world_base/src/stance.rs:232-255`).
- Step 2 needs an Ally station; a civilization that is not an Ally sells
  to nobody (`crates/nova_ship/src/sections/station_buy.rs:3`, `:90`).
  The census marked the pirate goal out of reach
  (`tasks/20261116-132143/CENSUS-AFTER.md`). Check step 2 again after
  the step 1 change.

## Done when
- A pirate start can finish its goal from play, measured like the other
  roles.

## Build (2026-11-26)

Step 1 of the pirate goal counts a raid on any ship. Step 2 needed no rule.
The census now holds all six roles in band.

### Decisions
- A raid is a neutralize, not a destroy. Reason: the take moment is the
  `NeutralizedMarker` the offence rule already keys on, and the hull stays
  to loot. Rule: `count_hull_taken`
  (`crates/nova_world_base/src/goal.rs:165`), the same window as an offence
  (`PlayerTakedown`, last hit by the player or a fleet escort, at most 30 s
  old).
- Any side counts, with a market or none. Reason: the owner fact. A job's
  own raider and a Neutralize target now count.
- A station does not count. Reason: the goal's step 2 owns a station; a
  station kill stays an offence and is no raid.
- A ship of the player's own does not count: the player ship, a fleet
  escort, an owned ship, a worker of an owned station (by its ledger).
  Reason: the Ally civilization's crews fly `Allegiance::Player`, so the
  side cannot tell them apart; ownership can.
- Offences do not change (`record_offence`,
  `crates/nova_world_base/src/stance.rs:260`). A raid on a hull with no
  market is no offence and moves no stance.
- The field `GoalRecord::hulls_taken` and the label `Hulls taken` stay. No
  save or content format changes, so nothing is breaking and the example
  mod needs no migration. Content RON is unchanged (only a builder doc
  comment moved).
- Step 2 (own one station): in reach, no rule added. Options were (a) no
  change, (b) let a Neutral civilization sell to the pirate, (c) sell from
  any civilization the player is not Enemy with. Recommended and taken:
  (a). Reason: the start civilization is always Ally
  (`crates/nova_world_base/src/start.rs:160`) and only an Ally sells
  (`crates/nova_ship/src/sections/station_buy.rs:3`). A job's own raider
  carries no market, so raids from the board are no offence. Three home
  trader kills step the home civilization to Neutral; three hand-ins step
  it back to Ally. The price is the same 10,000 cr late step as every role.
- Census: every job hull counts (`ships_raided`,
  `crates/nova_authoring/tests/start_role_census.rs:1166`: a Neutralize 1,
  an Escort its raiders). The pirate is measured by the greedy board run,
  as every role. The split run is deleted: it stood in for the old
  market-only rule. The hunt-only run stays as side information.
- Balance: the count change alone put the goal at 2 of 3 but the pirate
  gain at 1.38 times the median (OUT, limit 1.33), because step 1 paid on
  40.8% of seeds. Options were (a) move one Raid weight from Neutralize to
  Recover, (b) ask 4 raids for step 1, (c) lower the step reward. Taken:
  (a), `JobMixType::Raid` `[1, 4, 0, 1, 5, 1]` to `[1, 5, 0, 1, 4, 1]`
  (`crates/nova_gameplay/src/jobs.rs:1105`). Reason: (b) and (c) break the
  design rule that every role's step 1 is three of its kind for 3,000 cr;
  the Raid mix is unshipped, so no changelog entry.
- Changelog: v0.18.0 shipped a different pirate goal (turn a civilization
  Enemy, take 6 hulls while Enemy, own a station). The unreachable
  trading-hull count never shipped, so there is no Fixes entry. The two
  unreleased entries now read "any ship".

### Census
`tasks/20261124-110118/CENSUS.md`. Pirate: gain median 5,171 cr (1.13),
first payout 225 s, goal 2 of 3 (quartiles 1 / 2 / 3), step 1 paid by
15 min on 26.7% of seeds. All bands ok for all six roles.

### Proof
- Unit and ECS test `any_ship_the_player_neutralizes_counts_one_raid`
  (`crates/nova_world_base/src/goal.rs:584`).
- `examples/systems/system_pirate_raids.rs`: a Neutral trader, an Enemy
  raider with no market and a friendly ship each count one; three meet
  step 1.
- `examples/playable/pirate_goal_sandbox.rs`, README row.
- Both examples build their app with `pirate_goal_void::app()`, which adds
  `NovaWorldBasePlugin` after `build`, as the default game path does. An
  app with its own game plugins lacks the base world, so without it no raid
  counted (first live run: `raids counted 0`). No world streams: no
  generated-world scenario is live.

### Verification
- `cargo test -p nova_world_base --lib goal::` 10 passed, with the save
  test of the raid mix's own wreck and raider: 11 passed.
- `cargo test -p nova_gameplay --lib jobs::`: 49 passed (the pinned mix
  weights).
- Census: 549.6 s, band check all ok.
- `content gen`: no asset change. `content lint`: 0 errors, 0 warnings.
- `system_pirate_raids` live (lavapipe, Xvfb): exit 0 in 9 s wall, four
  PASS lines and `autopilot: cycle complete, no panic`.
- `pirate_goal_sandbox` live: exit 0 in 9 s wall,
  `PASS the goal line reads Hulls taken 0 / 3`; the frame shows the goal
  line and the three targets on the panel.
- `catalog_drift`: the pirate roster and the invariant count (695) pass.
  The test fails on `system_management_tab`, whose markers changed in
  `d46564ebd` without a roster update (the Management tab lane).

### Open limits
- A raid on a ship of a frozen sector cannot happen: a frozen ship takes
  no hits. A thawed wreck counts nothing.
- The census models no hunt off the board; a pirate that hunts traders
  reaches the count sooner, at the price of offences.
