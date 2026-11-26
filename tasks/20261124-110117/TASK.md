# Civilizations fight on contact

- STATUS: CLOSED
- PRIORITY: 41
- TAGS: v0.19.0, factions, combat

Planned 2026-11-24 from the owner's answer to the post-v0.19.0 review
directions.

## User facts
- Ships of civilizations that are hostile to each other fight when they
  meet, with the normal combat of today.
- No wars yet: no war state, campaigns or fronts.

## Agent findings
- The stance graph only steers each civilization's side toward the
  player. Sides stay Player, Enemy and Neutral, and Enemy vs Enemy reads
  as Own (`crates/nova_gameplay/src/relations.rs:64-72`).
  `sync_civilization_sides` writes only the side toward the player
  (`crates/nova_world_base/src/stance.rs:332-353`). Civilization edges
  only spread stance steps (`stance.rs:96-104`).
- Every reader of `Allegiance` and the authored scenarios depend on the
  three sides.

## Done when
- Two hostile civilizations' ships fight on contact in the open world,
  shown in a playable example; friendly and neutral pairs do not.

## Build (2026-11-26)

### Decisions
- The hostility is a per-body component, `CivilizationHostility`
  (`crates/nova_gameplay/src/civilization.rs:151`): the body's
  civilization and its seeded Enemy neighbours. `hostile_to` is symmetric
  (`:162`). It lives in `nova_gameplay`, the lowest crate that owns
  `CivilizationId` and `Allegiance`. Reason: every relation reader already
  sits on `nova_gameplay`, and the type needs no world crate.
- The edge only adds hostility. `ship_relation` reads Hostile when both
  bodies carry a civilization and the edge is Enemy, after the retaliation
  check and before the sides (`crates/nova_gameplay/src/relations.rs:109-122`).
  Sides decide every other pair, so Player vs Enemy still fights on an Ally
  edge. Reason: the three player-facing sides and every authored scenario
  keep today's rules.
- No content field. The edges are seeded by `CivilizationField::edge`
  (`crates/nova_world_base/src/civilizations.rs:327`) over its
  `neighbours` (`:298`) and never authored, and they never move. No
  **(breaking)** mark and no mod migration.
- The writer `sync_civilization_hostility`
  (`crates/nova_world_base/src/stance.rs:398`) derives the component from
  the seed (`civilization_hostility`, `:84`) on the same bodies
  `sync_civilization_sides` sides (`:360`): bodies with a `TraderMarket`,
  except owned stations, player fleet and neutralized hulls; it also skips
  the player's ship. It runs right after the side writer in the open-world
  chain (`crates/nova_world_base/src/lib.rs:400-403`). It is derived, never
  saved, and it removes the component when a body leaves its civilization.
- One query alias, `RelationTerms`, and one helper, `ship_party`
  (`relations.rs:128`, `:149`), carry both exceptions to every AI reader:
  sensing (`crates/nova_ship/src/input/targeting/sensing.rs:240`), point
  defense acquisition and assignment, threat memory
  (`crates/nova_ship/src/input/ai/threat.rs:496`), dock admission
  (`crates/nova_ship/src/sections/docking_section/admission.rs:240`), the
  threat-lock cue and the music hit counter. A station of a rival
  civilization refuses a dock with `HostileStation` (`admission.rs:110`).
- Player-viewer sites (allegiance markers, target inset, map contacts,
  music facts) pass `civilization: None`. Reason: the player's ship never
  carries one, so an edge never decides a pair with it.
- The AI picks targets unchanged: `update_ai_target` takes any contact
  `is_hostile()` (`crates/nova_ship/src/input/ai/acquisition.rs:200`), and
  non-combatant AI still skips the sensor pass (`sensing.rs:263`).
- The example ships fly the Neutral side, so only the civilization edge
  can make them fight, and the sandbox player stays out of it.

### Tests
- `cargo test -p nova_gameplay --lib relations civilization`: 12 passed,
  new `hostile_civilizations_are_hostile_whatever_their_sides`
  (`relations.rs:238`) and
  `civilizations_are_hostile_only_across_an_enemy_edge`
  (`civilization.rs:889`).
- `cargo test -p nova_world_base --lib stance::`: 9 passed, new ECS test
  `bodies_of_enemy_civilizations_read_hostile_and_lose_it_outside_their_civilization`
  (`stance.rs:603`).
- `cargo test -p nova_ship --lib` filtered to `input::ai`,
  `input::targeting`, `input::point_defense`, `admission`,
  `ship_audio::cues`: 273 passed. `nova_hud` filters: 38 passed.
- `cargo test -p nova_probe_cli --test catalog_drift`: 2 passed (roster
  and invariants 690).
- `cargo check` of the six changed crates (`--lib --tests`) and, with
  `--features debug`, of `world_encounters`, `station_own_sandbox` and
  `system_station_own`: clean. Those three were not run.

### Examples (lavapipe, Xvfb, sandboxed XDG)
- `system_civilization_fights`: 8 s wall, 4.1 s autopilot. PASS the hostile
  pair targets each other; PASS a hit lands between the hostile pair; PASS
  the friendly and the neutral pairs hold their fire. RECORD: both targets
  0.13 s and the first hit 3.2 s after the fixture landed.
- `civilization_fights_sandbox`: 20 s wall, 7.3 s autopilot. PASS the
  hostile pair fights and the calm pairs hold. A longer run showed the two
  pickets neutralize each other about 4 s after the first hits; the
  writer then drops their civilization.
- Frame: `frames/fight.jpg`, tracers and chips between the two pickets,
  panel `hostile pair: Hostile`, both `target partner`; the calm pairs read
  Neutral with no target.

### Open limits
- A projectile whose owner is gone loses the owner's civilization and
  relates by its own side.
- Armed ships also attack unarmed traders and miners of a rival
  civilization: today's normal combat.
- A cluster's 10% secondary civilization can be a rival of the primary;
  those ships now fight each other where they spawn.
- The calm-pair claim covers the 3.5 s the range runs; the hostile pair
  targets within 0.13 s, so a wrong relation would show inside it.
