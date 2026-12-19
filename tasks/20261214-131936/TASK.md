# Compare save_continuity flight drift to a pre-#737 baseline

- STATUS: CLOSED
- PRIORITY: 50
- TAGS: v0.19.0

## User facts

- The owner accepted #737 (Tatr `20261212-090057`) as bounded and asked to track the remaining `save_continuity` drift separately.
- Needed: a controlled pre-#737 baseline comparison of the flight drift keys that do not match.

## Agent findings

- `nova_core --test save_continuity` in the `modding-api` Sprout, after C5u (`591f51ed5`), fails in two places:
  - The main test fails at the first-tick assertion (`crates/nova_core/tests/save_continuity.rs:1936`): 402 of 241216 keys differ.
  - The station test fails at `crates/nova_core/tests/save_continuity.rs:2199`.
- The only reference is leftover master artifacts in `target/tmp/save_continuity/`:
  - `first-tick.txt` dated 2026-12-12 11:38: 417 keys.
  - `station-31.1s-*.txt` dated 2026-12-11 21:48.
  - Their commit and tree state are not recorded. They predate `98e4b44bc`, which changed the test after the 2026-12-11 files, and the Sprout has since changed the test (`0ad172645`, `389bbf635`, `baf11c547`).
- Copies of both sets of files and the computed key sets are in the Sprout at `target/c5x-logs/`: `sprout/`, `master/`, `*.keys`.
- First-tick key comparison by exact `entity :: component` string: 339 keys shared, 63 only in the Sprout, 78 only on master.
  - Most unshared keys come from different generated hulls or entity indices, not from different drift:
    - `station_worker_0` skin plate and decor names: the `ColliderAabb` / `EnlargedAabb` pairs, 29 Sprout-only and 30 master-only.
    - `'Cargo Intake Trigger'#7` vs `#9`.
    - The `MusicDirector` resource key differs only in TypeId.
  - Master-only, with no Sprout counterpart:
    - Targeting state on `station_job_1_0_raider_0` and `station_job_2_0_raider_0`: `WeaponsRaised`, `AITarget`, `SensorContacts`, `CombatLock`, `WeaponsHot`.
    - On `station_worker_0/drive_x1_y1`: `ThrusterSectionInput` and `SoundLoop`.
    - `'Sound Loop'#52` `SoundVoice`.
  - Sprout-only, after normalization: no unmatched component class.
- So "same classes" is not parity. The raider and worker-drive differences are unexplained: they can come from a changed seed, a changed layout or a changed scenario.
- Station test: the same 3 keys (one tick past the save) and 2 keys (at the compare) as the master files, with the same music values. Only TypeIds differ.

## Delivery

- Record a baseline at the pre-#737 parent `2bcc61c75` (the `0ad172645` parent) in a separate worktree with its own `CARGO_TARGET_DIR`. Use the same headless muted setup and record the commit hash with the files.
- Compare that baseline with the Sprout run. Normalize entity indices and TypeIds, and map the hull-dependent skin names, or compare by role.
- Explain every key that does not match after normalization: either a regression caused by #737 or #738, or behavior that was already there.
- Do not fix drift inside this task without an owner decision. Report the cause and repair options first.

## Verification

- Each class that does not match must have a named cause, with `path:line` or a matched repeat set.
- Use recorded runs from known commits, not leftover files.

## Done when

- A baseline at a known pre-#737 commit is recorded next to the Sprout run.
- Every key that does not match after normalization is either assigned to a cause or confirmed as existing before #737.
- The result and any repair decision are recorded here.

## Accepted disposition

The owner accepted the bounded result instead of a new exact historical rerun. The pinned pre-#737 baseline `2bcc61c75` already failed the flight, docked, and controlled-station cases. Later comparisons reproduced the same failure classes, but did not use the exact C5u candidate `591f51ed5`. Recovery found the older 417-key report pinned to `70fc27701`, not `2bcc61c75`, and no raw exact C5u report. The unmatched historical raider-targeting and worker-drive keys remain unattributed; this is neither proof of a #737 regression nor proof of historical parity.

The original flight and station assertions passed after the Load ordering, music, section-code, and prior-collider repairs. The landed `.nova` build `122b8b0ad` and Save v1 build `9d7d54579` each passed all 10 continuity cases using their own writer and reader. See the [cutover evidence](../20261212-090057/TASK.md) and [Save v1 contract and proof](../20261213-150425/v1-contract.md). This is same-revision proof, not cross-revision replay or migration proof. No rerun or save-policy change was made for this task.
