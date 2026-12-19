# Define permissive sandbox authoring and concise editor feedback

- STATUS: CLOSED
- PRIORITY: 80
- TAGS: v0.19.0

## Scope

Research and HTML design only. Audit scenario and hand-built hull acceptance, Problems, editor copy, and lessons. No production, compiler, persistence, content, validation, or lesson changes in this phase.

## User direction

Build and fly arbitrary ships and test arbitrary scenarios. Missing optional capabilities, poor handling, unusual dimensions, and overlap are not by themselves reasons to block Play. Keep shipped New Game hulls and generation behavior. Keep genuine required fields and unique IDs. Show useful overlap feedback without blocking experiments. Keep the editor context menu, item descriptions and tooltips; remove unnecessary inline narration. Problems should explain real failures plainly.

## Research handoff

The owner accepted the initial research design. The public modding API work
([20261212-090057](../20261212-090057/TASK.md)) is now on `master`. The
[post-merge design and proof plan](sandbox-validation-design.html) are ready
for design review. The audit is pinned to master `37d654850`. The page keeps
the earlier research as historical evidence. No new runtime or game UI proof
was produced. Production work is not authorized.

## Owner decision: sandbox Play is permissive

Let players play with the ship they made, even if it is broken or unusable.
Do not require a connected hull, clear exits, flight capability, or a limit on
collider overlaps as a condition of Play. Show useful feedback without making
players fix their design first. Keep the authored parts, IDs, and poses; do not
silently fix the ship or omit parts. Keep genuine required fields and unique
IDs. If the engine cannot represent a submitted hull, identify that boundary
and design support for it instead of treating it as a hull quality rule.
Shipped New Game hulls and generation quality gates are unchanged.

This supersedes the earlier one-overlap slice in the linked design. Revise the
design and proof plan before production work. Broader copy and lesson changes
remain separate.

## Proof order (proposed)

1. Record each boundary separately. Prove the runtime hull, shell and damage
   consumers with a connected overlap fixture before relaxing policy.
2. Keep file-world diagnostics distinct from preflight of the actual Void Play
   payload. Keep the loader's final safety check. Verify concise refusal before
   transition for a genuine preview blocker and no silent loss on refusal.
3. Check `.nova` plus presentation round trip, installed bundle compile/lint and
   run, and loose scenario-only startup separately. A loose run does not prove
   bundle admission. Compare the matched New Game baseline and inspect editor
   frames; no proof is claimed until these gates run.

## Done when

Review a revised design and proof plan for permissive sandbox Play. Cover
multiple overlaps, disconnected sections, blocked exits, and missing flight
capabilities. Separate genuine format and runtime representation limits from
quality checks. Specify proof that the submitted ship spawns without losing
or moving parts and that shipped New Game and generation remain unchanged.
Save and GOTO remain audit touchpoints, not authorization to change behavior.

## Delivery and verification

The owner subsequently authorized implementation on master. The research
scope and proposed proof order above are historical. Editor Play now admits
ordinary rough hulls without moving or dropping parts. Placement warns about
overlaps and blocked exits. Preview lint still rejects invalid IDs and
references. Station, Package, and standalone hull lint remain strict.

- Before: focused overlap tests reproduced refusal for multiple overlaps, a
  disconnected hull, and a blocked exit.
- After: the headless Play-click fixture preserved five section IDs and exact
  local poses after physics settled. It retained only the unambiguous joint,
  kept the port blocked, and added no controller or thruster sections.
- Loader tests accepted the rough hull only in Editor Play and separately
  rejected a duplicate section ID and a missing prototype. Separate Retry
  tests verified that Retry keeps the launch admission mode.
- Passed focused ship lint, link topology and integrity, editor placement and
  generation, New Game entry and shipped base merge, Package-to-installed
  merge, and loose-file parser controls.
- Not run: a rendered Play/Retry session, a full New Game run, loose CLI
  startup, a rough-hull `.nova` and presentation round trip, or live refit
  and save runtime regressions. No visual or end-to-end Retry claim.
