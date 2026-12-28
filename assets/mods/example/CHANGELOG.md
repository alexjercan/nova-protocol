# Changelog

## Unreleased

- **(breaking)** The bundle and presentation files now use `.nova`.

## 2.0.0

- **(breaking)** Gameplay moves to `example.nova`; `example.content.ron`
  keeps the section and station presentations and the music track. Every id
  takes the `example/` namespace: `example/arena`, `example/outpost`.
- The outpost holds the root research, and its `about` text is gone.
- `example/surveyor` declares `difficulty = 1`, the stars its New Game row
  shows. Needs a base game whose `start_role` requires `difficulty`.
- The `example/survey_core` recipe takes `base/Frame`; base no longer has
  `base/SalvagedParts`.

## 1.10.0

- `example_bounds` is now a one-sector world: `extent: Sectors([(x: 0, y: 0,
  z: 0)])` on seed 1701, so only cell (0, 0, 0) holds bodies.
  `example_survey` writes `extent: Unbounded`. Needs a base game whose
  `Generated` world reads `extent`.
- `example_outpost` drops `services`: every living station now trades,
  stores, rebuilds, refits, crafts and posts jobs. Needs a base game whose
  `Station` design has no `services` field.

## 1.9.0

- Add `example_surveyor`, a `StartRole`: a New Game start on the base
  `light_freighter` with 1,500 cr, ten survey cores and twenty rations.
- `example_prospect` flies the base `mining_tug` beside a `light_freighter`
  trader, because the base block ships it used are gone. Needs a base game
  whose content carries the `StartRole` kind and the new hulls.

## 1.8.0

- Add `example_outpost`, a `Station`: four plates, a bridge and one collar,
  no drive, offering Trade and Storage with four survey cores in its hold.
  Needs a base game whose content carries the `Station` kind.

## 1.7.0

- Add `example_survey`, the fixed-seed world with a survey sphere 64 km out.
  Its `OnEnter` marks the first body in with `ObjectiveMarkerAttach((target_id:
  "$other_id", ..))`, a generated rock or derelict no handler could name, and
  the mark comes back when the body's sector retires and thaws. Needs a base
  game whose marker actions read `$id` / `$other_id`.

## 1.6.0

- Add `example_prospect`, a berth with a trader alongside and an ore rock
  ahead. One objective completes on each hold event: `OnTraded`,
  `OnCreditsChanged`, `OnRepaired`, `OnJettisoned`, `OnPickedUp` and
  `OnMined`. Needs a base game whose vocabulary carries the six.

## 1.5.0

- Add `example_bounds`, a chapter on the base world generator with a fixed
  seed and a 2 km `bounds` sphere. Leaving it raises `OnExit` on the area
  `bounds`, which the scenario answers with a Defeat. Needs a base game whose
  scenarios take a `world` block.

## 1.4.0

- **(breaking)** Add `example_survey_core`, an item this mod defines, and
  start the arena's player ship with two. Needs a base game whose items are
  content; item ids in ship stock are quoted map keys.

## 1.3.0

- Add `example_freighter_hull`, a `Grammar` under a new id: a hull LINE the
  editor's Generate block lists beside the base warship and collapses when it
  is picked. Longer, blunt-nosed, no weapons in the draw, built out of this
  mod's own plated hull.

## 1.2.0

- The example content is authored in METERS, ten times its old numbers, like
  every other mod on this build. Ships in-tree rather than through the portal,
  so the bump is for consistency: nothing downloads this one by version.

## 1.1.0

- Add explicit structural link points to the overlaid and new hull prototypes.
