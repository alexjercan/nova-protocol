# Keep saves loadable after presentation-only catalog edits

- STATUS: OPEN
- PRIORITY: 0
- TAGS: backlog

## User facts

Editing an item or research description must not invalidate an otherwise
compatible save. Load should use the current description. Do not remove
checks for genuinely incompatible save data.

## Evidence

Commit `1ec8372b8` changed only wording in the bundled research catalog.
`crates/nova_assets/src/merge.rs:1065` hashes full effective definitions,
including descriptions. `crates/nova_world_base/src/save/mod.rs:2762` refuses
on a catalog fingerprint mismatch even if the save format matches. This is
the likely cause of the reported refusal; the original save was deleted.

## Delivery

Separate save compatibility from the full content fingerprint. Audit what saved
state references by ID and which changes affect deserialization, reference
resolution, or runtime invariants. Exclude presentation-only fields from the
compatibility decision. Define how to handle existing saves that carry the old
fingerprint before changing the format or validation. Do not bypass missing IDs,
schema checks, or other incompatible state to admit cosmetic updates.

## Done when

A real save made before an item or research description edit loads after the
edit, retains its state, and displays the new description. A missing referenced
ID and an incompatible save format still refuse clearly without rewriting the
save. Document the compatibility rule and the policy for existing saves.
