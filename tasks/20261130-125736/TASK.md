# Docked save loads the exact state

- STATUS: CLOSED
- PRIORITY: 40
- TAGS: v0.19.0

## User facts
- Owner rule: a Load gives the EXACT state; everything saves, no
  exceptions; `save_continuity` proves it.

## Agent findings
- Found by the station Switch lane (landed 492b73ce2): a save made while
  DOCKED does not load back exactly. First tick: the dock joint's
  `JointComponentId` (634 vs 633), `MusicDirector`'s wait and one
  `ViewVisibility` on a speed HUD element differ; at the compare step the
  joint id and `MusicDirector` still differ. A control run with no station
  helm differs in 7 keys. The old continuity test undocks before it saves,
  so it never saw this.
- `a_loaded_save_keeps_the_station_helm` asserts only the helm keys
  because of this gap.

## Delivery
1. Reproduce with a docked-save continuity case; keep the failing diff.
2. Classify each key: real state is saved and restored; a pure storage id
   is compared by meaning only with a written reason and a proof that the
   joint round-trips; render artifacts follow the rule undocked saves use.
3. Make `save_continuity` assert a zero full diff for a docked save.

## Verification
- `save_continuity`: zero full diff for a docked save, at the first tick
  and at the compare step.

## Done when
- A docked save loads with a zero full-world diff, proven in
  `save_continuity`; a changelog entry if v0.18.0 had the bug.
