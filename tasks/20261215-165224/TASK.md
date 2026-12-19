# Design reference-safe hull teardown

- STATUS: CLOSED
- PRIORITY: 60
- TAGS: v0.19.0

## Resolution

Closed as dropped, not implemented. The owner does not need Delete and chose
not to pursue a replacement Despawn command. The destroyed-slot proposal is
also shelved here, without changing ordinary Hull Remove. The findings below
are historical design notes, not an approved contract.

## Decision

The owner deferred direct ship delete from #828 in [Replace Nova Commands and expand cheat tools](../20261207-114814/TASK.md#ship-edit-follow-up). This task does not authorize implementation or a narrower delete command. First establish a reference-safe teardown owner and review its contract.

## Required behavior

- Direct delete is not destruction. Do not emit combat rewards or loot, or report a scenario or mission kill.
- Refuse controlled hulls, stations, docked, owned or assigned hulls, job or mission targets, and hulls with inbound durable references that the teardown owner cannot safely resolve. Refusal must not change the hull or any referring state.
- Preserve ordinary Save/Load. A deleted hull must not return from a frozen sector or a save, and its absence must not break references that survive it.

## Agent findings

- `crates/nova_scenario/src/actions/spawn.rs:42-88` despawns scoped subtrees. It cannot prove the absence of future scenario actions or references in queued closures (`crates/nova_scenario/src/world.rs:191`).
- `crates/nova_world_base/src/jobs.rs:632-698` retires a job's own spawned bodies. `crates/nova_world/src/frozen.rs:180-222` removes matching non-refurbished top-level frozen bodies and ships nested under frozen stations. Neither owns arbitrary inbound references.
- Scenario and mission IDs, queued actions, jobs, station assignments and visits, orders, docks, locks, projectiles, and saved and frozen state all need owner checks. Require the authoritative owners to participate in the same check and removal, or refuse. Do not use a component blacklist or save validation alone as proof.

## Design review

[Reference-safe hull teardown: proposed design and proof matrix](hull-teardown-design.html) records the #932 source evidence and the #933 fail-closed option. The design is open for review. The matrix is planned proof, not a runtime result.

## Verification to require before delivery

Use disposable fixtures to show that blocked targets and inbound references cause mutation-free refusals. For eligible hulls, verify no dangling references or return after sector thaw and Save/Load. Contrast direct delete with normal destruction, including rewards, loot, and scenario and job effects. If no owner can prove these invariants, keep the command unavailable.

## #954: Whole-hull Delete owner and checkpoint audit

Design only. The [current source audit, proposed transaction and disposable proof plan](hull-teardown-design.html#whole-audit) refine the earlier fail-closed option. **Whole-hull Delete stays unavailable.** No owner can certify the full operation today. No implementation or runtime proof is claimed. #953 is unchanged; #955 is not part of this review.

- **Identity and storage:** Resolve a request for one exact incarnation in the current world, not a name, lock, raw entity, or seed. `GeneratedBodyId` names the minting cell, not the current holder (`crates/nova_events/src/generated.rs:342-381`). The sector owner can distinguish live roots, held bodies and visited records and can keep an empty visited cell. `refresh_frozen` prunes stale frozen entries, not fresh generation manifests. Prove the origin cannot remint the ID even if the ship moved, and refuse a consume-to-spawn or partial-retirement gap (`crates/nova_world/src/generation.rs:646-683,1415-1459`; `crates/nova_world/src/streaming.rs:1159-1189,1282-1325`). Existing job retirement is not an admission check.
- **Protection and links:** Control, fleet, ownership/assignment, stations, docks, job/posting and encounter owners can identify concrete blockers in their records, not certify every future binding. Frozen station visitors and owned parked hulls are distinct records with distinct restore paths. Neither is eligible, even if a parked hull is adrift. Both and pending park records can hold inbound references (`crates/nova_world/src/frozen.rs:1079-1208,1329-1427`; `crates/nova_scenario/src/objects/parked_hulls.rs:53-140,333-429`). Scenario queues opaque closures after event dispatch, and current content can bind event payloads. Queue emptiness does not exclude future handlers or `OnResume` (`crates/nova_events/src/engine.rs:396-424`; `crates/nova_scenario/src/world.rs:183-192,502-530`; `assets/base/scenarios/open_world.nova:106-125`). Flight, AI, projectile, physics and presentation owners need to account for live, frozen, prepared and restore-held references, not just saved keys.
- **Check and apply:** Propose a private coordinator at the open-world assembly boundary. Every owner must prove absence or supply a prevalidated, silent local edit in the same exclusive call. A veto or unknown changes nothing, even after another owner prepared an edit. No flush, cancellation, undock, job retirement, or later repair tick to make a target eligible. Removal hooks and queued work must be fenced or shown harmless before the first write. The exact schedule and owner interfaces are open (`crates/nova_world_base/src/lib.rs:450-567`).
- **Save/Load and proof gate:** `Last` captures the live and frozen world, then checks the captured records. Load seeds the ledger before streaming and resolves further runtime references after streaming, including contacts at the first physics boundary. Neither phase is a preflight (`crates/nova_world_base/src/save/session.rs:342-498,558-653,905-1002`; `crates/nova_world_base/src/save/transients.rs:645-781`; `crates/nova_world_base/src/save/contacts.rs:167-212`). Later disposable fixtures must show mutation-free refusal, no dangling links at commit or restore, no reissue through thaw or Load of the actual post-commit generation, and no destruction effects. An older or failed save is not proof of durability. No fixtures ran.
- **Unresolved:** Prove ambient provenance and future scenario exclusion, define request freshness and the exact schedule/queue boundary, obtain owner coverage and audit removal hooks, then decide live-only versus also allowing one top-level visited frozen ship. No public entry point, format change or wider cleanup is approved.

## #953: Delete one destroyed section slot from one hull blueprint

This is a separate design-only review, not the whole-hull Delete above. Delete one already destroyed placement from one hull instance's effective blueprint, so it is no longer a lost slot, a Rebuild target, or a retained input binding. Keep the hull, surviving sections, and shared ship and section prototypes. Do not change damage, ordinary Hull Remove (live salvage or lost-slot cancellation), storage, credits, or rewards.

- **Current behavior:** Ordinary Hull Remove already drops a lost slot. Its observer can first cancel a Rebuild, refund held craft inputs, and relabel shared work. It is not the proposed admission owner. See `crates/nova_interface/src/hull/delete.rs:558-624` and `crates/nova_scenario/src/objects/spaceship.rs:1790-1901`.
- **Recommendation:** Start with one settled, undocked, controlled ship, not a station. Resolve the exact hull incarnation and design-local ID; require positive evidence of settled destruction, not just a missing child. Refuse on pending or active work for the slot, unresolved inbound references, protected topology, or unproven save/thaw ownership. Do not cancel, refund, clear gameplay references, or drain work to admit it. Commit the inline and resolved designs, slot-local binding/code removal and validated derived bookkeeping together, or change nothing.
- **Open decisions:** Target scope and entry point, what counts as destroyed (including across Load or sever), ID reuse, derived-state policy, protection floors, and whether an explicitly requested cancellation variant is worth separate review. No command, format, or implementation is approved.
- **Evidence and delivery gate:** The [#953 source map, proposed contract and disposable proof matrix](hull-teardown-design.html#slot-delete) trace the current owners and Save/Load limits. The missing positive loss and owner-coverage proof blocks delivery, not this design review. No fixtures ran. #954 and #955 remain out of scope.

## #955: Final pre-implementation design review

[Source findings, admission fences and control matrix](hull-teardown-design.html#final-review). Static review of the current checkout only. #953 and #954 remain separate, and their prior identity, topology, owner and checkpoint rows still apply. Neither design is approved for implementation. **Whole-hull Delete stays unavailable.**

- **Destroyed slot:** Forget one certified, settled loss on one hull. Keep the root, standing children, combat history, markets, jobs and the earlier loss's salvage, debris and outcomes. Do not call damage, sever, live Strip, lost Remove, recovery cancellation or refit defeat rebasing. Refuse on pending damage/neutralization/report work, missing provenance, or derived state that changes the next integrity or neutralization result. Lowering pinned max, if approved, is bookkeeping, not a heal. `crates/nova_ship/src/sections/integrity.rs:1046-1204`; `crates/nova_gameplay/src/integrity/neutralize.rs:85-134,187-252,309-419`.
- **Whole hull:** Remove only an owner-certified ambient incarnation and proven silent local state. No destroy or loss event, payout, salvage transfer, faction or goal change, retirement, or loss by disappearance. Veto pending target work and surviving bindings, including attribution on other hulls, unfinished ejection, encounter/visit and scenario work. A pending reward report lost with the root or a later `UnknownShip` is a failure, even with no new payout. `crates/nova_world_base/src/encounters.rs:1146-1252`; `crates/nova_scenario/src/actions/hold.rs:123-202`; `crates/nova_scenario/src/loader/trackers.rs:641-738`.
- **Strengthen the matrices:** A credited kill cannot prove all effects. Plan separate real controls for settled leaf loss; first defeat and root destruction; intact neutralization, surrender and port-loss payout; player/escort attribution, offence stamps, provocation and raid progress; authored damage/kill and adrift despawn; bounty done versus job loss and hand-in; encounter disappearance; and ordinary Strip, Remove and recovery. Each control must show the expected effect with its actual producer and consumer enabled. Compare Delete/refusal to a matched no-request arm at commit and through named producer/consumer boundaries, including first capture and Load. Observe emissions, queues, payload bindings and state, not just net balances or visible canisters. No fixture or runtime claim is complete.
- **Blocking conflict if reused as proposed ingress:** Existing removal/destruction helpers do not implement either silent contract. Lost Remove can cancel/refund work; forced or synthetic loss can cash existing attribution or award a bounty; raw despawn can discard pending work or cause a later loss by absence. There is no conflict between the two contracts kept separate. Delivery is blocked by positive slot-loss provenance and by complete owner coverage and atomicity (including future acquisition/reissue for whole-hull Delete). Empty queues, access to `&mut World` or a successful Save/Load do not close these gaps.
- **Owner decisions remain open:** Slot scope/entry, destruction versus sever and certification lifetime, local ID reuse, HP/RCS and topology floors, and any separate cancel variant. Whole hull: ambient and derelict/cargo scope, live-only versus visited frozen, epoch/freshness, exact coordinator fence and owner APIs, permitted silent edits and how to prove future scenario exclusion and no reissue. Neither lane may broaden semantics, add history/tombstones, or suppress existing effects without separate approval.
