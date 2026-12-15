# Make save validity independent of catalog edits

- STATUS: OPEN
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
refurbishment (20261214-115551). Do not start implementation before that work
is complete. Most saves should load, including after ordinary tuning.

For cargo made overweight by tuning, ejecting the overflow is an option, not
an approved rule. Compare it with keeping the cargo aboard and refusing further
intake. If ejection is selected, define how cargo stays recoverable and how the
player sees what happened. The owner suggested a bottom-right text notice like
the save error. A successful Load with a warning is not a refusal.

## Done when

The research handoff lists each refusal to keep, remove, or redesign, with code
citations, examples, and a production proof plan. The later implementation must
show a real save loading after cosmetic and ordinary gameplay tuning edits,
while missing references, unsupported schema and corrupt or impossible state
refuse clearly without rewriting the save.
