# Design reference-safe hull teardown

- STATUS: OPEN
- PRIORITY: 60
- TAGS: v0.19.0

## Decision

The owner deferred direct ship delete from #828 in [Replace Nova Commands and expand cheat tools](../20261207-114814/TASK.md#ship-edit-follow-up). This task does not authorize implementation or a narrower delete command. First establish a reference-safe teardown owner and review its contract.

## Required behavior

- Direct delete is not destruction. Do not emit combat rewards or loot, or report a scenario or mission kill.
- Refuse controlled hulls, stations, docked, owned or assigned hulls, job or mission targets, and hulls with inbound durable references that the teardown owner cannot safely resolve. Refusal must not change the hull or any referring state.
- Preserve ordinary Save/Load. A deleted hull must not return from a frozen sector or a save, and its absence must not break references that survive it.

## Agent findings

- `crates/nova_scenario/src/actions/spawn.rs:29` despawns a subtree. It cannot prove the absence of future scenario actions or references in queued closures (`crates/nova_scenario/src/world.rs:191`).
- `crates/nova_world_base/src/jobs.rs:638` retires a job's own bodies. `crates/nova_world/src/frozen.rs:191` removes top-level frozen records only. Neither owns arbitrary inbound references.
- Audit scenario and mission IDs, queued actions, jobs, station assignments and visits, orders, docks, locks, projectiles, and saved and frozen state. Require the authoritative owners to participate in the same check and removal, or refuse. Do not use a component blacklist or save validation alone as proof.

## Verification to require before delivery

Use disposable fixtures to show that blocked targets and inbound references cause mutation-free refusals. For eligible hulls, verify no dangling references or return after sector thaw and Save/Load. Contrast direct delete with normal destruction, including rewards, loot, and scenario and job effects. If no owner can prove these invariants, keep the command unavailable.
