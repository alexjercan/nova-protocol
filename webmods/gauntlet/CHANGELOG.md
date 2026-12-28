# Changelog

All notable changes to the Gauntlet Run mod. Versions are the `meta.version`
in `gauntlet.bundle.nova`. The portal keeps every published version.

## 2.0.1

- **(breaking)** The mod manifest uses `.bundle.nova`.

## 2.0.0

- **(breaking)** The course moves to `gauntlet.nova` as `gauntlet/run`. Needs
  a base game that loads `.nova` gameplay.

## 1.15.0

- The course is now flown in the base game's `light_freighter`. Required: the
  base game removed `block_cutter`, so a gauntlet built on it would spawn
  nothing. The freighter is unarmed and reinforced like the cutter, with one
  vectoring drive and a longer hull.

## 1.14.0

- The act-3 gravity well is a 100 m barren `Planet` now, at the same place and
  mass, and every course rock can be carved and destroyed. Required: the base
  game dropped `invulnerable`, and a file still authoring it is refused at
  load. The smaller body caps the well's pull, so it reaches about 670 m
  instead of 870 m.

## 1.13.0

- Drops the cutter's 250 m/s manual speed governor. Required: the base game has
  no manual speed cap any more, and a file still authoring `speed_cap` is
  refused at load. The course layout is unchanged; nothing holds the cutter
  back now, so a held burn keeps building speed down the straights and the
  gates arrive sooner.

## 1.12.0

- The course is now flown in the base game's `block_cutter`, not the Racer.
  Required: the Racer and its parts left the base game for The Ledger, so a
  gauntlet built on them would spawn nothing. The cutter is the same thing the
  course wanted - unarmed, reinforced, all verbs free - in a hull about twice
  the beam, so the slaloms read a little tighter.

## 1.11.0

- The course is authored in METERS. Every gate, slalom, gravity well and start
  offset is ten times the number it was. Required: the base game now reads a
  mod's distances and speeds as meters, so 1.10.0's course would lay itself out
  at a tenth of its size - gates two meters wide and a well you cannot escape.
  The course flies exactly as it did; only the numbers in the file changed.

## 1.10.0

- Drops the leftover `infinite_ammo` grant from the course racer. The racer was
  disarmed in 1.9.0, so the flag bought nothing; it is a debug-only cheat the
  shipped game ignores now, and a time trial should not claim a combat
  allowance. No change to how the course flies.

## 1.9.0

- Disarms the course racer: the base game now flies the Racer as its unarmed
  civilian hull, and the gauntlet is a time trial with no combat, so the two
  turret sections and their fire bindings are gone.

## 1.8.0

- Migrates the player ship from removed coordinate-named cube sections to the
  base game's semantic Racer parts.

## 1.7.0

- Declares a typed `Scenario(Elapsed)` watch for the run timer. Required by the
  read-only scenario query format; the implicit `scenario_elapsed` engine
  variable no longer exists.

## 1.6.0

- The mod ships its OWN picker thumbnail instead of borrowing base's asteroid
  texture, so the Scenarios picker shows the course rather than a rock every
  other scenario also showed. Placeholder art for now: real art overwrites the
  same path.

## 1.5.0

- The act-3 gravity well is authored by MASS, matching the base game's new
  gravity rules: one number now sets both how hard the well pulls and how far
  it reaches. The well pulls as hard as it did, over a shorter range - so the
  sling is a tighter, later commitment than it was, and the racing line past it
  is more forgiving. Required: the old `surface_gravity` field no longer
  exists, and a copy still authoring it would race past a dead well.

## 1.2.0

- Re-skin onto the base-game racer/cargo prototypes now that ships are reusable
  prototypes shared by mods and menus.
- Drop the `demo` dependency: depend on `base` alone. v1.0.0's `demo` dep
  silently overrode `reinforced_hull_section` health (200 -> 400) and forced
  players to enable the demo arena. The crash tolerance is now base's honest
  200-health hull, and the mod no longer rides a scenario slated for removal.

## 1.1.0 - Gauntlet Run 2.0

- Rebuilt from a thin four-gate slalom into a real parkour course: six ordered
  gates across three escalating acts (warmup / slalom / hazard).
- Invulnerable asteroids crowding the racing line; an act-3 gravity well to
  sling or avoid.
- Per-act `SetSkybox`; crossing FINISH declares Victory, wrecking your hull
  declares Defeat with a Retry.
- Reference base art via `self://` + `dep://base` after base art moved under
  `assets/base/`.

## 1.0.0

- First PORTAL mod: published to the static mod portal by `nova_portal_gen`,
  not shipped inside the game's `assets/`.
- One scenario, `gauntlet_run` - a playable sequential slalom race and a worked
  example of the data-driven scenario vocabulary (`ScatterObjects`, `Asteroid`,
  ordered `OnEnter` gates, `SetSkybox`, `Outcome`).
