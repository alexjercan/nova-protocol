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

## Recommended first slice (proposed)

Allow one unmated collider overlap on a connected, finite ordinary hull with
clear exits. Keep the same IDs and poses through preview, commit, file round
trip and spawn. Give local nonblocking overlap feedback. Keep meaningful snap
refusals and hard field, reference, ID and representability checks. Do not
change stations, disconnected or ambiguous graph policy, the fallback pilot,
live refit, generator quality, compiler rules, Save, world persistence or GOTO.
Broader copy and lesson changes are separate.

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

Review the source-cited post-merge design and proof plan. Confirm the first
slice and non-goals before any production work. The design classifies checks
and copy as keep, remove, nonblocking feedback, or unresolved; distinguishes
runtime safety, sandbox freedom, open-world fitting, and shipped quality; and
specifies accept/refuse fixtures. Save and GOTO remain audit touchpoints, not
authorization to change behavior.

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
