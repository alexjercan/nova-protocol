# #838 handoff: Save v1 contract and proof for #839 / #840

The original source audit used `master` at `57b927936` and the isolated `modding-api` ref. See the [design review](save-design.html) and [research](research.md). The contract records the later owner decisions. The original citations are historical; see the landed boundary map below.

## Approved rules

1. A save holds world state, not the exact catalog that produced it. Use current effective content. Cosmetic edits, ordinary gameplay tuning and valid future spawn changes must normally load under the same schema. Adding or removing a mod is not itself a gate; a saved required ID that no longer resolves is.
2. Version the save schema independently of game releases. The first independent tag is `v1`. Do not read, alias, migrate or fall back from release-version saves at cutover. Additions normally keep older `v1` data readable when absence has a valid meaning. Bump schema for breaking changes. Do not promise that older readers accept newer additions or that a future `v2` will read `v1`.
3. Refuse an unsupported schema, broken data, missing required reference or incompatible saved state clearly. Do not rewrite the save on refusal or silently start a new world. A successful Load with a warning is not a refusal. A lock, permission error or invalid live setup is not evidence that the file is corrupt.
4. Do not treat a new generation rule as a reason to lose already-saved world state. Loading with identical inputs must retain the exact continuity checkpoints accepted for #738. Matching replay after changing the rules is not the requirement: prove the saved facts survive and the new rules take effect where intended.
5. Keep cargo aboard when tuning makes it overweight. Report zero free space while overweight, permit unloading, and deny additions until they fit. No automatic ejection.
6. Honor an in-flight refurbishment's accepted quote and progress under tuning if the saved dock, required fit and materials are still valid. Cancel without payment for genuine lost readiness, not for tuning alone. New work uses current terms.
7. Refuse broken required links. A derived cache can rebuild only as a named and separately proven exception. None is granted here.

## #839: Proposed disk and reference slice

**Original audit.** `list_worlds` reads the header; the menu checks readable rows with an async `check_world`. `open_world` locks, rereads, rechecks and sweeps unreferenced files before live resume. Load and Continue use the menu task; Retry waits for the writer, drops its own lock, then opens directly. `WORLD_SAVE_VERSION` is `v0.19.0`; `read_header` checks hash then role. `read_state` checks the matching generation but maps most state faults to `Unreadable`. `write_world` commits the state first, then `world.ron`, then retires the previous state. `crates/nova_world_base/src/save/mod.rs:149-157,621-795,797-888,2373-2404,2740-2825`; `crates/nova_menu/src/load_screen.rs:165-225,403-489,620-694`; `crates/nova_menu/src/leave.rs:135-211`.

**Contract at the boundary.** Use one schema discriminator on both `WorldSaveHeader` and `WorldSaveState`. Keep `game_version` for display. A well-formed unsupported header tag refuses before typed read; malformed or missing tag and mismatch in the committed pair are bad data. Read only the state named by the header. Require saved clocks, play RNG, allocators and active payloads. An omitted new UI selection may mean no selection; omission does not make an active job inactive, zero a clock or seed a fresh stream. When a feature is active, require its payload, including any required checkpoint rows. Do not default the whole record. If two files have identical bytes, a decoder cannot tell valid omission from deletion.

```text
Menu preview -> read tag + pair -> validate saved records/current references -> preview result
Load / Continue / Retry -> lock -> same read and validation -> checked resume under cover
  -> bind live prerequisites -> restore before first consumer -> hand back control
  -> ordinary save can write; refusal never replaces the committed pair
```

`read_header` need not take `LoadedSectionPacks`; remove saved `catalog` and `mods`, `WorldRefusal::Catalog` and its menu consumer at cutover. Keep required role lookup and applicable scenario ID checks. Retain the digest in `NovaLayeredWorld` for in-process identity while armed, not as disk data or another Load fingerprint. Asset lint and quarantine still run. `crates/nova_world_base/src/save/mod.rs:171-209,880-887,2785-2816`; `crates/nova_world_base/src/save/session.rs:341-432,746-757,851-872`; `crates/nova_menu/src/load_screen.rs:1543-1556`; `crates/nova_world_base/src/lib.rs:741-773`; `crates/nova_assets/src/merge.rs:987-1099`.

**Keep three checks separate.** Decode and pair integrity; intrinsic state (valid clocks, counters, unique IDs, dock occupancy, job/ledger relations); and owner-resolved references (typed IDs plus required kind/shape, not the current admission rules). Reference validation must walk all saved cells without preparing meshes, including docked visitors, parked hulls, pending descriptors and their contents. An unloaded required owner is not exempt, but an intentionally absent AI target or historical label is not a required reference. Check runtime-only referents under cover when live geometry/assets are available; distinguish actual waiting from a known bad link. Never accept a syntactically valid generated ID as proof it identifies the same saved body. `crates/nova_world_base/src/save/mod.rs:896-1003,1099-1515,1522-1592,2117-2363`; `crates/nova_scenario/src/objects/ship_design.rs:539-625`; `crates/nova_world_base/src/save/transients.rs:803-1165`.

**Refusal and writes.** At early or late refusal, keep the original `world.ron` and its named state file byte-for-byte, release this attempt's lock/clock hold and cancel queued saving. Neither fall back to another generation nor retry as `OnStart`. A failed ordinary save also must not replace the last committed pair. `world.lock` is not payload. Recommended cleanup order: no orphan sweep before successful handback; clean on success or normal write. At the original audit, `open_world` could sweep before live refusal, the wrong-scenario loader can log and start fresh, and first-physics contact failures can log after apply. Route known invalid saved data to refusal rather than a panic, timeout or logged loss. `crates/nova_world_base/src/save/mod.rs:699-719,2383-2404,2740-2755,2825-2844`; `crates/nova_world_base/src/save/transients.rs:1365-1385`; `crates/nova_menu/src/load_screen.rs:702-771`; `crates/nova_scenario/src/loader/lifecycle.rs:481-501`; `crates/nova_world_base/src/save/contacts.rs:196-214`.

## #840: Proposed world and tuning slice

### Visited state and lazy thaw

- **Saved visited cells:** retain the bodies that remain, removals, materialized planetoids, original pending spawn descriptors and required identity facts. A saved descriptor says what was already selected; it is not permission to keep a now-missing content reference alive. Current definitions still resolve the required IDs. Persist enough to restore without drawing the visited manifest again; do not make a catalog snapshot. Today `prepare_cell` calls generation before choosing `Visited` or `Arrivals`, and pending IDs are searched in the result. A removed slot panics; a reused slot can bind the wrong ship. A matching name is also not a durable identity. `crates/nova_world/src/generation.rs:1258-1329`; `crates/nova_world/src/frozen.rs:549-637,910-942`.
- **Pristine cells:** use the saved world seed and current generation rules. A cell with arrivals is still pristine for generation; retain the arrivals and reserve all durable saved IDs, including movers no longer at their origin. Do not respawn a removed body in a visited cell. Prove removal and ID reuse with a changed generator, not just a density edit that happens to keep the tested slot. The gameplay `WyRand` checkpoint is separate; it cannot recreate a previous manifest. `crates/nova_world/src/frozen.rs:61-71,129-154`; `crates/nova_world_base/src/save/session.rs:782-790`; `crates/nova_world_base/src/save/transients.rs:684-694`.
- **Later thaw:** validate the entire saved reference domain in preview and reopen, not just the first window. If a data issue can only be detected during later materialization, propagate a structured cell/body fault rather than panic, substitute a new manifest or save a partially restored cell. Keep a current generator failure distinct from bad saved data. Initial window and later travel use the same worker preparation; `streaming` currently panics on a worker error. `crates/nova_world/src/streaming.rs:815-838,1016-1050,1192-1205`. Record contents, ID reservation and the handoff of a late fault are design requirements, not approved new Rust types.

### Exact continuity on unchanged inputs

| Checkpoint | Required behavior for the implementation and proof |
| --- | --- |
| Last settled save frame | Take one coherent checkpoint of controlled body/side, fleet, clocks, scenario, RNG, docks, jobs, active-window and frozen state. Do not independently sample a field after its writer has advanced. `crates/nova_world_base/src/save/session.rs:553-711,851-950`; `crates/nova_world/src/frozen.rs:1769`.
| Restore under cover | Install saved world and scenario before streaming from it. Restore live docks, orders, transients, UI/control, AI and music without advancing or clearing held decisions. Restore held Hull codes, including inactive edited hulls, before their first consumer. No `OnStart` or new-work charge. `crates/nova_world_base/src/save/session.rs:341-497`; `crates/nova_world_base/src/save/transients.rs:205-250,597-737`; Sprout `4d691850e`, `c21918ca8`, `8fc13c8b7`.
| First resumed physics query | For the previously live collider domain, restore the actual prior query child pose, effective scale when needed and proxy envelope after thaw placement and before the first consumer. No fallback for required missing rows. A freshly generated collider outside that saved domain has no prior row. Consume the data once; let normal sync take over in its old order. Do not conflate first query state with a contact graph or with the later solved root pose. Sprout `f5ad08739` / `1ab973b68`: `crates/nova_world_base/src/save/collider_queries.rs:28-53,215`, `crates/nova_gameplay/src/position_carry.rs:93-101,556-591`.
| First fixed tick and matched later tick | Compare uninterrupted A against saved/reopened B at the same simulation ticks. Cover the prior collider/ray case, controlled station and player ship, live dock, fleet, transients, research/jobs, AI/music, HUD and RNG through named observations and state diffs. The existing suite compares at the first tick and again after matched play; a first-tick mismatch is a failure even if it later converges. `crates/nova_core/tests/save_continuity.rs:1838-1947,2204-2240`.
| Later stream and re-save | Cross the window boundary and return; observe the frozen state, identity, retained commitments and any resolution fault. Normal current-schema save/reopen preserves the result. First-window success alone does not prove this.

### Tuning policies and remaining proof

Rules against current mass and RCS limits, current grant lists, role step counts, recipe/consumable duration, queue eligibility and encounter template shape cannot stand in for proof of intrinsic state. Keep valid values and accepted or earned state distinct from today's admission checks. Do not remove those checks without fixing the consuming arithmetic and progress logic. `crates/nova_world_base/src/save/mod.rs:839-877,1606-1731,1815-2042`; `crates/nova_ship/src/sections/craft_job.rs:251-344,507`; `crates/nova_gameplay/src/research.rs:1087-1195`.

1. **Approved: preserve overweight stock.** Six units at 15 kg weigh 90 kg in the saved 70 kg hold. Keep all six, with zero free capacity. After unloading two, 60 kg remains and 10 kg is free. Compute used mass with checked wide arithmetic, and saturate free space at zero. Apply the same rule to storage and other holders where applicable, including off-window records. Thaw restores the saved hold cap. Runtime computes the mass from current item definitions. At the original audit, both hold and storage narrowed used mass and subtracted to get free space (`crates/nova_world_base/src/save/mod.rs:1657-1727`; `crates/nova_gameplay/src/inventory.rs:547-556,663-672`; `crates/nova_scenario/src/objects/spaceship.rs:2152-2164`). Notified, recoverable ejection was considered and not selected. Do not spawn overflow canisters or move stock as a side effect of Load, Retry, or thaw.
2. **Approved: honor accepted refurbishment terms when still valid.** The unpaid `RefurbishmentJob` keeps the dock, fit (including materials) and remaining time. Main restores and advances only if the current quote still equals the saved fit. Replace tuning-only quote equality with a check of the saved job: same valid dock, resolvable and applicable fit, and readiness and sufficient materials measured against the accepted terms. Restore remaining progress without spending cover time or debiting materials; on normal completion debit the accepted bill once. New work quotes current terms. Loss of readiness such as insufficient stock with valid material IDs cancels without payment; malformed state or a broken required saved port, section or item ID still refuses. Do not conceal a failed reference as a job cancellation. `crates/nova_world_base/src/save/controls.rs:85-89,585-622,1560-1567`; `crates/nova_world_base/src/save/mod.rs:1768-1797`; `crates/nova_world_base/src/refurbishment.rs:123-180,225-233`. The HUD quote, affordability check, active-job validation and completion must all use the same accepted work. If seconds-per-unit can change, keep the agreed total time as well as remaining time; do not recompute the progress denominator or the read bound from a current constant (`crates/nova_gameplay/src/refurbishment.rs:22-35,70-84`; `crates/nova_world_base/src/refurbishment.rs:93-119,142-155`; `crates/nova_world_base/src/save/controls.rs:597-600`). The same accepted-terms approach is a design baseline for evaluating craft/repair and other work, not an approval of every subsystem's treatment of changed terms.
3. **Required topology is not optional.** Missing required active port/section/joint anchor and wrong kind refuse; an unused construction socket or history string is not a required live link. A cache exception must name the cache, state when it may be invalidated, and prove safe rebuild without relaxing unchanged-input continuity. Contact and dock forecast are not approved exceptions. #738's required prior query rows are not disposable. The asteroid worker's proposed visual-cache comparator exclusions do not set a Save policy.

## Proof matrix and release gate

These are release acceptance criteria, not results from an independent v1 writer. Keep fixtures from the real writer, committed bytes, before/after state and the first divergent checkpoint. Use unit tests for pure validation, focused save integration for actual menu/writer/Retry and a deterministic crossing fixture for thaw. Do not count a test exit code, unchanged header alone or a successful open without handback as proof.

| Lane | Production proof | Pass condition |
| --- | --- | --- |
| #839 schema | Real `v1` writer, reload, game version metadata change; old release tag, unsupported future tag, bad tag, mismatched generation, missing RNG/clock, truncated data; optional additive absent/valid/invalid and active payload missing. | Correct reason and phase; additive old data loads only with defined absence. No alternate generation, migration or fresh start. |
| #839 references | Text edit, valid same-ID overlay and unused mod removal; cut an active recipe, saved role, port, transient style or item in an off-window parked/docked hull. Add duplicate IDs, wrong port kind and dangling stock/job/ledger controls. | Preview and locked reopen agree on preflight; required owner + ID/path appear in refusals; current content used for positive cases. A removed posting template with a self-contained held job is a positive control. |
| #839 refusal | Load, Continue and paused Retry; lock/access failure, invalid late dock or collider, work queued for re-arm, failed write. | On Load refusal no advance into play, original committed pair byte-identical, clock and this attempt's lock released, no follow-up save. Error class is distinct from a successful warning. Adjacent orphan handling is not fallback. Closest: `crates/nova_core/tests/world_resume_refusal.rs:156-400,560-631`; `crates/nova_world_base/src/save/tests.rs:432,700,6124,8113`. |
| #840 continuity | On the integrated baseline and on the v1 candidate, run unchanged A/B from saved tick, first query/tick and later fixed checkpoint. Include inactive Hull codes, station-60 ray, and missing required live collider row. Include loaded and frozen parts of a docked #832 job. | Zero semantic diffs on unchanged inputs at named checkpoints, no lost held state during cover, missing row refuses at saved play time, no change to normal query sync. No matching guarantee across changed tuning. |
| #840 visited / future spawn | Current-sector and off-window visited records, pending ship/station, changed planetoid rules, moved hull and pristine arrival. Force slot disappearance and reuse. | Existing IDs, poses and mutations remain, no regenerated destroyed object or swapped referent; fresh population follows current definitions. Enter the distant cell and re-save/reopen. |
| #840 approved overweight policy | Save a full hold and station storage, including distant records. Raise item mass across capacity without removing the ID. Load, try pickup/transfer/add, unload below capacity, try additions that do and do not fit, cross into the distant cell, re-save and reopen. | Keep the exact counts until player action; used mass reflects current definitions and free space is zero while over. Outbound moves work; inbound moves fail until they fit. No underflow, lost stock, overflow canister, or automatic cargo move at Load, Retry or thaw. |
| #840 approved refurbishment policy | Checkpoint a running unpaid #832 job after progress. Tune its new quote (material counts, then seconds-per-unit independently) but keep the saved dock, required fit and accepted materials usable. Restore and complete, then start a new job. Separately test insufficient stock of valid material IDs, and a removed required port, section or item ID. | At handback, saved fit, bill, remaining time and displayed progress match and no materials or play time were spent under cover. Completion pays the accepted bill exactly once and restores the intended target. New work takes the current quote. Genuine lost readiness cancels without payment; unresolved required refs refuse with the pair unchanged. |
| #840 other tuning and topology | Change a current cap where it applies, recipe/effect terms, research/grants and new posting rules; test a broken required link separately. For any proposed cache exception, build a named affected-cache fixture and an unchanged-input control. | Preserve valid state and earned progress; use current rules for new commitments. Required link faults refuse clearly. No cache omission without its own positive rebuild proof and unchanged-input continuity check. |

**Do not release or present #839 alone as a completed v1 writer.** Removing the blanket gate first would expose current tuning refusals, delayed reference faults and regeneration panics. The #839/#840 split above is a proposed delivery boundary, not a queue change: disk/reference and proof plumbing can be designed first, but the first supported writer needs the frozen-state and continuity fields. Adding required records right after shipping v1 would either invalidate early v1 saves or force an unsafe default.

## Landed integration baseline and boundary map

The isolated-Sprout integration blocker is superseded. The exact landed .nova
baseline is clean `master` at `122b8b0adb638b5395115da31b8e5cd8ebd0eae2`.
Under `/tmp/claude-1000/m888-landed-122b8b0ad`, `repo-preflight.log` records
that revision and a clean tree. `save-continuity.log` records 10/10 (including
the edited inactive Hull and the missing live collider row refusal),
`save-worldbase.log` records 99/99, and `save-gameplay.log` and
`save-gameplay-contact.log` record 4/4 position and 1/1 contact carry. This is
integrated baseline proof, not v1 proof.

Landed ownership and ordering (line numbers at `122b8b0ad`):

- **Disk/check:** `nova_world_base` owns `WorldSaveHeader`, `WorldSaveState`,
  and the committed pair. Menu listing reads the tag, catalog and role, then
  previews the named state off-thread. Load/Continue and paused Retry use
  locked `open_world`, which calls the same `read_state` as preview. It checks
  the pair, saved state and references before handing the lock and records to
  resume. `crates/nova_world_base/src/save/mod.rs:665-941,2809-2841`;
  `crates/nova_menu/src/load_screen.rs:181-225,409-445,625-694,870-903`;
  `crates/nova_menu/src/leave.rs:135-211`.
- **Checkpoint/restore:** `snapshot_world` waits behind the resume hold,
  takes live and frozen state in one checkpoint, then queues the disk writer.
  The writer publishes the state before its header. `resume_world` installs
  the pending scenario, ledger and live checkpoints before streaming. Under
  cover `restore_resumed_transients` binds live references and validates prior
  query rows before handback, or stops saving and releases the hold on refusal.
  `crates/nova_world_base/src/save/session.rs:342-497,556-665,851-1005`;
  `crates/nova_world_base/src/save/mod.rs:2397-2427`;
  `crates/nova_world_base/src/save/transients.rs:207-254,611-769,1395-1416`.
- **Stream:** `nova_world` owns the all-cell `FrozenSectors` ledger and
  worker preparation. `each_body` includes nested visitors; parked hulls are
  in the station payload. `prepare_cell` still generates before applying the
  visited/arrivals rule, rebinds pending slots by generated ID, and returns to
  a caller that panics on a worker fault. Materialized station docks then
  require free live ports when rejoined. `crates/nova_world/src/frozen.rs:61-87,492-499,559-637,1406-1466`;
  `crates/nova_world/src/generation.rs:1258-1329`;
  `crates/nova_world/src/streaming.rs:815-838,1016-1050`.

## #839 initial slice on the landed baseline

- **Reference preflight:** Preview and locked reopen use `read_state` to check
  saved dock endpoints against the effective ship and section design resolver.
  This covers nested visitor and docked parked hull records in every saved
  cell, not just live cells. Existing survival and occupancy checks still run.
  No meshes or current docking admission checks are used. See
  `crates/nova_world_base/src/save/mod.rs:848-861,2388-2453`.
- **Refusal/commit:** Locked open leaves the folder payload alone. Clean only
  recognized regular orphan save/temp files after the next successful commit;
  keep the named state, header, lock and foreign files. No schema, catalog
  gate, handback order, or tuning policy change. See
  `crates/nova_world_base/src/save/mod.rs:726-768,2463-2483,2907-2931`.
- **Repro and proof:** At `122b8b0ad` with only the new assertions, preview
  accepted a distant dock whose saved section resolved to a hull, and opening
  deleted orphan and foreign files before handback (`repro.log`, 97/99).
  On the slice, the off-window visitor fixture verifies preview/open agreement,
  byte-identical committed files on refusal, and lock release. It fixes the
  fixture digest to test behind the current gate; it is not evidence that an
  actual catalog edit passes that gate. The cleanup fixture verifies no
  sweep on open and cleanup after commit, with a foreign file kept. Logs in
  `/tmp/claude-1000/m839-122b8b0ad`: save validation 99/99, headless continuity
  10/10 and menu/Retry refusal 1/1, position/contact carry 5/5.

## #839 overweight stock prerequisites

- **Live stock:** Holds and station storage use checked `u64` used mass at
  current item weights. Free space stops at zero. Stock counts and saved caps
  are not reset, shrunk, or repacked by validation or thaw. The strict
  authored stock constructor still rejects stock that does not fit.
- **Admission:** Transfers, trade, storage, pickup, refunds, and salvage
  still check the receiving holder. Production subtracts its planned inputs
  from actual held mass before testing projected output. A refused abstract
  sale leaves stock in the home hold, rather than trying to put the stock back
  into an overweight hold. Waiting canisters keep their existing load; a
  manual jettison cannot add to an overweight canister.
- **Frozen stock:** Preview, locked open, and saving no longer compare held
  mass to an admission cap. They still refuse unknown item IDs, zero counts,
  or an unrepresentable total. This applies to live checkpoints, unloaded
  sector records, docked visitors, parked hulls, station storage, remembered
  market stock, and loose and queued canisters. Pending bodies do not yet
  carry inventory records; their newly generated stock uses content rules.
- **Proof boundary:** The existing disk tag and catalog gate are unchanged.
  Owner tests use current item masses directly or existing-format fixtures.
  True changed-catalog Load, Retry, late thaw, save, and reopen are #840 proof,
  not implied by this slice.
- **Focused checks at `122b8b0ad` plus both #839 slices:** Gameplay inventory
  39/39, save and station ledger 136/136, ship pickup/craft/repair 19/19, and
  interface craft/inventory 63/63. The probe dependency check and affected
  formatting passed. Logs: `/tmp/claude-1000/m839-overweight-122b8b0ad`.

## #839 accepted terms, looks and rock designs

- **Accepted refurbishment terms:** The running job keeps its fit, bill,
  `total` and `remaining` seconds. Progress uses the saved total. Read
  refuses a broken section, item or design reference. Under cover, a fit that
  no longer applies or lost readiness cancels without payment. Completion
  pays the accepted bill once. New work quotes current terms. The new `total`
  field refuses unshipped dev saves that hold a running job.
- **Looks:** Preview and locked open refuse an unknown style or palette on the
  player ship, escorts, ships, stations, docked visitors, parked hulls, wreck
  fragments, shed fixtures and detached pieces, in every saved cell. The
  under-cover check keeps only the missing-resource case.
- **Rock designs:** Preview and locked open refuse a saved rock whose
  `.nova` asteroid is not loaded, or whose saved kind is not that asteroid's
  kind, in every visited cell. A known asteroid that no `OnAsteroidMined`
  handler names stays a valid barren rock. An unknown design no longer opens
  barren.
- **Proof:** Off-window fixtures check that preview and open agree, and that
  refusal names the owner and ID and leaves `world.ron` and the named state
  byte-identical. Logs: `/tmp/claude-1000/m839-refurb-terms`,
  `/tmp/claude-1000/m839-looks`, `/tmp/claude-1000/m839-asteroids`. These run
  behind the unchanged tag and catalog gate.

## #839 remaining reference audit (status)

**Admission vs diagnostics.** The `format` tag and the `catalog` digest admit
or refuse in `read_header`. `mods` only adds refusal text, `game_version` is
display, and the `NovaLayeredWorld` digest is in-process identity.

**Checked at read without the digest:** items and stock, ship designs and
RCS, dock ports and section kinds, section codes, recipes and jobs, research,
ledgers, encounters, consumables, refurbishment, scenario ID, start role,
looks and rock designs.

**Self-contained, not positional against content:** a sequence run saves its
own `steps` and indexes them. Comms indexes the saved `story`. Both stay
valid if the content changes.

**Positional against current content:** none remains for handlers and goal
steps. The owner selected stable authored IDs; see "#839 stable handler and
goal step IDs" below. The scoped-fingerprint option was not selected.

**Other open items:** superseded by "#839 typed reference coverage and
refusal routing" below.

**Remaining cutover blockers:** #839 still needs the independent schema and
strict old-tag refusal, complete typed saved-reference validation, and the
remaining refusal/error routing and production proof. The first supported v1
writer also needs visited and pending identity and ID reservation, controlled
late-thaw faults, and the approved in-flight work rules. Keep the existing tag,
catalog gate and writer active until the required state and #840 proof are
ready together. No cache-drop exception is granted.

## #839 stable handler and goal step IDs (approved)

**Policy.** A spent one-shot handler and a paid goal step are saved by a
stable authored ID, not by position or fingerprint.

- **Global handler:** `on <Event> once <mod>/<name>`. The namespace is the
  declaring mod's own. The ID is unique across the compiled world. Compile
  refuses a foreign or bare namespace (`global_once_id_namespace`) and a
  duplicate (`duplicate_handler_id`).
- **Scenario handler:** `on <Event> once <name>`, a local name unique in its
  scenario. Lint refuses a non-local name and a shared ID, then load does.
  `OnResume` must be `once`, but a run never records it as spent.
- **Goal step:** `steps = [<id> = <count> x <job>, ...]`, a local name
  unique in its goal. Compile and lint refuse a duplicate.
- A repeating handler has no ID. `once` with no ID does not parse.

**Saved form.** `SavedScenario.spent_handlers` and `spent_global_handlers` are
lists of IDs. `GoalRecord.paid` is a list of `(step, at)` in hand-in order.
The old `paid_at` and `met_at` shapes are refused, not migrated.

**Goal timing.** The current step is the first unpaid step in the current
goal order. `met_at` is the latest stamp once every current step is paid. A
step's progress counts all matching completed jobs, not only jobs after the
previous step, so a reorder pays no step twice and skips none. Read refuses a
paid ID the role's goal lacks, an ID paid twice, and stamps out of hand-in
order or outside the saved clock.

**Read checks (preview and open share one path).** A spent scenario ID must
name a spendable `once` handler of the saved scenario. A spent global ID must
name a loaded global `once` handler. Any miss refuses the save as an
unresolved reference and leaves its bytes as they are. There is no rewrite
and no fallback.

**Examples, with spent `{a}` and paid `{haul}`:**

- Reorder or insert handlers or steps: the saved IDs still name the same
  ones. A new `once` handler fires; a new step becomes current if it is the
  first unpaid one.
- Remove handler `a` or step `haul`, or turn `a` repeating: Load refuses.
- Edit `a` in place under the same ID: it stays spent. Keeping the ID is the
  author's claim that it is the same handler.

**Unchanged.** Sequence runs keep their own saved `steps` and index them.
Comms index the saved `story`. Both stay self-contained.

**Still in place.** The `format` tag and the catalog digest gate still admit
or refuse at `read_header`. This slice does not change the writer version.

**Proof.** `crates/nova_gameplay/src/goal.rs` (paid steps survive an
inserted or reordered step); `crates/nova_scenario/src/loader/lifecycle.rs`
(resumed load skips spent handlers after insert and reorder; global once
handlers stay spent across a load); `crates/nova_scenario/src/lint`
(duplicate and non-local IDs); `crates/nova_lang/tests/nova_spec.rs`
(global ID scope, duplicates, missing ID); `crates/nova_world_base/src/save/tests.rs`
(`a_saved_spent_handler_id_must_name_a_loaded_once_handler`,
`paid_goal_steps_and_the_met_stamp_survive_a_load_and_a_forged_record_is_refused`).

## #839 typed reference coverage and refusal routing

**Read content.** `check_world` (preview) and `open_world` (locked open) take
one `SaveContent`: every catalog a saved reference must resolve in. The menu
builds it with `SaveContentParam`; tests and examples use
`SaveContent::of(world)`. Preview and open run the same `read_state`.

**Refusal routing.** Every read check returns one `ReadFault`, which
`read_state` maps in one place:

```text
check -> ReadFault::Reference(UnresolvedReference { family, id, holder })
           -> WorldRefusal::Reference   (menu tag "Missing")
      -> ReadFault::Scenario(id)        -> WorldRefusal::Scenario
      -> ReadFault::Invalid(text)       -> WorldRefusal::Unreadable
```

A refusal writes nothing. `SavedReferenceType` is the closed family list.

**Coverage by saved reference family.** "Typed" refuses as
`WorldRefusal::Reference`; "Text" refuses as `Unreadable` through a check
that another crate owns.

| Family | Saved in | Check | Refusal |
| --- | --- | --- | --- |
| Item | holds, storage, canisters, wreck fragments, ore drops, rocks, chart, jobs, postings, pickup notices, ledgers, hull strip | `check_saved_items`, `check_saved_ledger_catalogs` | Typed |
| Item (interface) | Inventory pane picks and draft | `interface::validate_interface_designs` | Typed |
| Recipe | ledger slots | `check_saved_ledger_catalogs` | Typed |
| Recipe | craft queues, Inventory pick | `check_saved_jobs` (`ShipCraftQueue::faults`), `interface::validate_interface_designs` | Typed |
| Consumable | running effects | `check_saved_jobs` | Typed |
| Ship design | every saved hull | `references::check_saved_ship_designs` | Typed |
| Section prototype | every saved hull, every section | `references::check_saved_ship_designs` | Typed |
| Style, faction palette | hulls, wreck fragments, shed fixtures, detached pieces | `check_saved_looks` | Typed |
| Asteroid design | rocks | `check_saved_asteroids` | Typed |
| Job design | held, completed and posted jobs | `references::check_saved_job_designs` | Typed |
| Music track | director current, leaving and playlists | `references::check_saved_music` | Typed |
| Scenario handler, global handler | spent handler lists | `check_saved_spent_handlers` | Typed |
| Scenario | run | scenario lookup | `Scenario` |
| Start role | header | `read_header` | `Role` |
| Goal step | paid steps | `check_state` (`GoalRecord::validate`) | Typed |
| Encounter design | live encounters | `check_state` (`Encounters::validate`) | Typed |
| Research node | station sets, player research (done, levels, queue, progress), grants | `check_saved_research` | Typed |
| Research node (interface) | Research pick | `interface::validate_interface_designs` | Typed |
| Item (refurbishment) | running job fit parts | `check_saved_refurbishment` | Typed |
| Design section | repair jobs, rescue calls, refurbishment fit systems on a catalog design | `missing_design_section` | Typed |
| Design section (inline) | the same records on an inline design | `missing_design_section` | Text |
| Asset file | every `AssetRef` path a record serializes (inline designs and patches, fixtures, rounds, torpedo configs, rock and story images), detached piece scene and decor nodes, world one-shots, sound budget, music clips | `assets::check_saved_asset_files` | Typed |

**Not content references.** Sequence steps, comms, objectives, readouts,
chips, hint verbs and story lines are saved whole. Civilization IDs are seed
identities. Body, canister, bay and section references inside the save are
checked by `check_saved_ids`, `check_saved_controls` and the dock checks.

**Remaining gaps before the tag and gate cutover:**

- **Pending ships and stations.** `FrozenBodyType::PendingShip` and
  `PendingStation` hold only a generated ID. `PreparedFrozenBody::prepare`
  panics when the regenerated cell lacks it, and `thaw_identities` drops a
  name mismatch to no identity (`crates/nova_world/src/frozen.rs:549-637`).
  Only the digest pins the generator today. This is the #840 visited and
  pending identity work; read cannot check it without generating the cell.
- **Asset loads under cover.** Read refuses a file its source lacks (see
  the gap (a) section). Saved music clips refuse under cover on a terminal
  fault (see the under-cover section). One-shots, sound budget clips,
  detached-piece scenes and section `AssetRef` meshes are not tracked by
  covered readiness. Their label, decode and non-not-found read faults still
  fail at asset load, after handback. Open decision: covered readiness
  waits for these handles to reach `Loaded` or `Failed`, or they stay late
  faults for #840.
- **Area occupants.** `SavedScenario.areas` names runtime area and body IDs.
  Areas spawn from scenario actions, so read cannot resolve them. A pair
  whose area never spawns stays in `ResumedAreaOccupants` with no error
  (`crates/nova_scenario/src/objects/area.rs:123-145`).
- **Text-routed families.** None for content IDs. A section an inline
  design lacks stays `Unreadable`: the save holds that design whole, so the
  miss is a record no session wrote, not current content.
- **Late thaw.** A fault found while a cell thaws still panics or logs
  (`crates/nova_world/src/streaming.rs:815-838,1016-1050`). #840 owns it.
- **Schema.** The `format` tag, catalog digest gate and writer version are
  unchanged.

**Proof.** `crates/nova_world_base/src/save/tests.rs`:
`preview_and_open_refuse_a_saved_job_whose_design_is_not_loaded`,
`preview_and_open_refuse_saved_music_whose_track_is_not_loaded`, the ship
design and section prototype cases in
`preview_and_open_refuse_an_off_window_dock_without_its_required_port`, and
the typed assertions in the item, look, rock, ledger, consumable and spent
handler tests. Each case reads with preview and open, expects the same typed
refusal, and checks that `world.ron` and the named state are unchanged. These
run behind the unchanged tag and digest gate with a fixed fixture digest.

## #839 typed research nodes (D5, landed)

- **Owner:** `nova_gameplay` research validators return
  `HeldResearchFault`: `Unknown(id)` for a node the tree lacks, `Invalid`
  for every other fault. `GameResearchTree::set_fault`,
  `PlayerResearch::fault` and `research_queue_fault` return it. Lint reads
  the same text as before.
- **Read:** `check_saved_research` maps `Unknown` to
  `UnresolvedReference { ResearchNode, id, holder }`, holder "the station
  '<id>'" or "the player's research". Needs-not-held, no root, grant
  equality and the settle clock stay `Invalid` with the same text. The
  writer reports the fault as text, as it does for items.
- **Not covered:** held pending descriptors (they carry no research until
  cutover). The interface Research pick is typed with gap (b).
- **Proof:** `crates/nova_world_base/src/save/tests.rs`:
  `a_frozen_station_research_set_round_trips_and_a_missing_mod_node_is_refused`
  (preview and open agree on the typed refusal; `world.ron` and the named
  state are byte-identical), `the_player_research_round_trips_and_invalid_saved_research_is_refused`
  (done, levels, queue and progress each typed),
  `a_saved_start_grant_is_held_alone_and_must_be_the_start_role_grant`
  (grant typed). Runs behind the unchanged tag and digest gate.

## #839 typed gap (b) references (landed)

- **Owner:** each validator returns a typed fault whose `Display` keeps the
  old text, so lint and the writer read the same text as before.
  `GoalRecord::validate` returns `GoalRecordFault::UnknownStep(step)`,
  `Encounters::validate` returns `EncountersFault::UnknownDesign(design)` and
  `ShipCraftQueue::faults` returns `CraftQueueFault::UnknownRecipe { step,
  recipe }`. Every other fault is `Invalid` with the same text.
- **Read:** `SavedReferenceType` adds `GoalStep`, `EncounterDesign` and
  `DesignSection`. Holders:
  - goal step: "the goal record of role '<role>'";
  - encounter design: "the live encounter";
  - craft recipe: "craft step <n> of <owner>";
  - Inventory item: "the Inventory pane"; Inventory recipe: "the Inventory
    pick"; Research pick: "the Research pick";
  - refurbishment item: "the refurbishment fit";
  - design section: "repair job <code> of <owner>", "the rescue call of
    <owner>" or "the refurbishment of '<target>'", each followed by ",
    design '<id>'".
- **Rule:** a section miss is typed only on a catalog design
  (`ShipDesignSource::Prototype`). An inline design keeps `Invalid`.
- **Not changed:** save schema, `format` tag, digest gate and pending
  identities.
- **Proof:** `crates/nova_world_base/src/save/tests.rs`:
  `paid_goal_steps_and_the_met_stamp_survive_a_load_and_a_forged_record_is_refused`,
  `a_pending_hail_offer_and_its_live_encounter_resume_and_a_bad_record_is_refused`,
  `a_saved_job_on_a_section_the_design_lacks_or_of_an_unknown_recipe_is_refused_on_open`
  (recipe, repair job and rescue call sections on a catalog design; inline
  cases stay unreadable),
  `a_world_whose_interface_record_names_what_it_does_not_keep_is_refused_on_open`
  (item, recipe and Research pick) and
  `a_saved_refurbishment_of_an_item_the_catalog_lacks_is_refused_as_missing`.
  Each typed case reads with preview and open, expects the same refusal,
  and checks that `world.ron` and the named state are byte-identical. Owner
  tests: `a_paid_step_the_goal_lacks_or_paid_twice_refuses_the_save`, the
  encounter unknown-design test and `a_queue_a_make_could_not_push_has_faults`.

## #839 saved asset files (gap (a), landed)

- **Policy:** the saved music refusal policy applies to every explicit asset
  path a save holds: refuse a known missing path at preview and open; no
  rewrite and no silent skip.
- **Resolution:** the same as a load. `SaveContent.assets` holds the running
  `AssetServer`. A path parses as an `AssetPath`. An empty or unapproved path
  (`UnapprovedPathMode::Forbid`, the `assets_plugin` default) refuses as
  `Unreadable`, as a load refuses it. Its source is the default asset folder
  or `mods://` (`register_mods_source`); a source the server lacks is a
  missing file. The source's own reader reads the file part, as a load does
  first: `NotFound` is a missing file, other read faults are not a known
  miss. Saves are native only, so the reader is the file reader and the
  sandboxed `mods://` reader. The label is not checked at read.
- **Read:** `assets::check_saved_asset_files` runs last in `check_state`, so
  a missing content ID refuses first. A miss refuses as
  `UnresolvedReference { AssetFile, path, holder }`. The holder is the first
  record that names the path: "the player ship '<id>'", "the escort '<id>'",
  "'<body id>'" or "a body in sector <coord>", "transient <n>", "the scenario
  '<id>'", "a world one-shot", "the world sound budget", "the music
  director", else "the saved world".
- **Inventory:** `AssetRef` paths are collected by
  `nova_gameplay::serialized_asset_paths` while the state serializes to no
  output, so every field is covered, including fields reflection ignores.
  String paths come from their owners: `FrozenDetachedPiece::asset_paths`,
  `SavedOneShot.sound`, `SavedSoundRepeat.sound` and `SavedMusic::clips`.
- **Disabled mod (owner decision):** a disabled mod does not make a file
  missing if the runtime can still resolve it. The read check stays as it
  is: it asks the running sources, not the mod list. A required catalog ID
  that does not resolve still refuses on its own, through the typed
  reference checks that run before the file check.
- **Not changed:** save schema, `format` tag, digest gate, pending
  identities and the writer.
- **Proof:** `crates/nova_world_base/src/save/tests.rs`
  `a_saved_asset_path_the_sources_lack_is_refused_as_a_missing_file`: an
  asset folder file and a `mods://` file open; a story icon and a world
  one-shot the sources lack refuse in preview and open alike with path and
  holder; `world.ron` and the state file are byte-identical. The fixture
  sources are memory sources behind a real `AssetServer`. Collector proof:
  `crates/nova_gameplay/src/asset_ref.rs`
  `serialized_asset_paths_reports_only_asset_refs`.

## #839 saved music clips under cover (landed)

- **Route:** `restore_resumed_transients` already waits for every saved
  music clip it holds (`ResumedTransients.music_clips`) to be measured.
  `unmeasured_music` now returns `Err` for a clip that will never measure,
  and the Load refuses through `refuse()`: `WorldResumeRefused { slug,
  reason }`, `stop_saving`, `end_resume` (drops the resume resources and
  releases `FreezeOwner::WorldResume`). The menu's `refuse_resumed_world`
  leaves to the menu and marks the row `Unrestored(reason)`. The check runs
  before the window check, so a fault refuses at once.
- **Terminal:** the clip's `LoadState::Failed` or
  `RecursiveDependencyLoadState::Failed` (a missing label, a read fault, no
  loader), or a measure fault kept by `SoundLoudness::fault` (bevy's
  `AudioLoader` only reads bytes, so decode faults show in the measure).
  `Loading` and a running measure only wait. No new wait and no new limit:
  the existing `WORLD_RESUME_SECONDS_MAX` is unchanged.
- **Reason:** "the music director's clip '<path>' did not load: <fault>" or
  "... did not measure: <fault>".
- **Measure owner:** `nova_sound::SoundLoudnessPlugin` holds
  `SoundLoudness` and `measure_loaded_sounds`; `NovaSoundPlugin` adds it.
- **Not covered:** see "Asset loads under cover" above.
- **Proof:** `crates/nova_world_base/src/save/tests.rs`
  `a_saved_music_clip_that_cannot_load_or_decode_refuses_the_load_under_cover`:
  a memory asset folder behind a real `AssetServer`, bevy's `AudioLoader`
  and the measure. `music/good.wav#Nope` refuses with "did not load",
  `music/garbage.wav` with "did not measure: cannot be decoded", both before
  the time limit. No apply state, no `ResumedInterface`, the clocks are
  released, the session is spent and idle, and `world.ron` and the state
  file are byte-identical. `music/good.wav` resumes once measured and plays
  the saved music. With the refusal disabled the test fails: "the Load
  neither resumed nor refused".
