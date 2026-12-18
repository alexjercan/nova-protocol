# Make save validity independent of catalog edits

- STATUS: CLOSED
- PRIORITY: 85
- TAGS: v0.19.0

## User facts

A save records world state, not the exact catalog that produced it. Most
catalog edits, including gameplay tuning and future spawn rules, must not
prevent Load. Use current content definitions. Refuse when a saved reference
cannot resolve (for example, an item from a disabled mod) or the state is
incompatible or invalid. Do not use catalog fingerprints as a Load gate.

Use a save schema version independent of the game release (v1, v2, ...).
The first cutover need not support existing release-version saves. No legacy
fallback, alias, or migration for that cutover. Additive features should
normally keep prior saves loadable under the new scheme; research the safe
boundary for absent new state and bump the schema for breaking changes.

## Evidence

Commit `1ec8372b8` changed only wording in the bundled research catalog.
`crates/nova_assets/src/merge.rs:1065` hashes full effective definitions,
including descriptions. `crates/nova_world_base/src/save/mod.rs:2762` refuses
on a catalog fingerprint mismatch even if the save format matches. This is
the likely cause of the reported refusal; the original save was deleted.

## Delivery

Research first. Map the real header, state and restore gates, including saved
references in unloaded sectors. Classify each refusal as unsupported schema,
read/integrity failure, missing saved reference, impossible saved state, or an
unnecessary catalog or tuning check. Audit both preview and full Load. Define
how an additive field can have explicit valid absence without hiding corrupt
or required data. Keep catalog fingerprints only for non-Load consumers that
need exact content identity. No runtime edits in the research pass.

## Design review and scheduling

The owner approved queuing the [save design](save-design.html) after derelict
refurbishment (20261214-115551). Refurbishment #832 is complete on `master`.
Most saves should load, including after ordinary tuning.

- Preserve cargo made overweight by tuning. Free space is zero while
  overweight. Permit unloading; deny additions until they fit. Do not eject
  cargo automatically.
- Honor an in-flight refurbishment's accepted quote and progress under tuning
  if the saved dock, required fit and materials are still valid. Cancel without
  payment for genuine lost readiness, not for a changed quote alone. New work
  uses current terms.
- Refuse a broken required link. Rebuild a derived cache only as a named,
  separately proven exception. There is no blanket permission to discard caches.

The [v1 contract and proof matrix](v1-contract.md) is the #838 handoff for
#839/#840. The integrated .nova baseline is clean `master` at `122b8b0ad`:
continuity 10/10, save validation 99/99, and position/contact carry 5/5.
Evidence: `/tmp/claude-1000/m888-landed-122b8b0ad`. This clears the old
integration blocker, not the v1 release gate.

## Done when

The research handoff lists each refusal to keep, remove, or redesign, with code
citations, examples, and a production proof plan. The later implementation must
show a real save loading after cosmetic and ordinary gameplay tuning edits,
while missing references, unsupported schema and corrupt or impossible state
refuse clearly without rewriting the save.

## Outcome

Closed 2026-12-18; the owner accepted the #840 proof. Saves use schema `v1`
with no catalog fingerprint gate. Changed content loads; a missing saved
reference refuses as a typed reference and leaves the save unchanged.
- v1 cutover: `7d5742ed7`, `e9f8aa2ff`, `daab3663c`, `9d7d54579`.
- #840: `65ea9ea04`, `5871ae0c6`, `65485dffe`, `8a41387be`, `a1975f40b`,
  `00e48e1d9`, `a1b5b7cb1`, `1821e6d0d`, `57120d0ef`, `11f146d3f`,
  `1d239b361`.
- Proof: the "#840 acceptance results" section of
  [v1-contract.md](v1-contract.md). No #840 decision is open.
