# Investigate floating origin for distant-coordinate jitter

- STATUS: OPEN
- PRIORITY: 100
- TAGS: v0.19.0

## User facts

- At large world coordinates, the scene shakes even at rest. The user sees it on objects and on distance and path gizmos, including docking guides. Investigate whether chunk-based loading permits an invisible coordinate shift.

- Reproduction suggestion: teleport to a position around 90% of the world's extent and observe the scene at rest. This has not been run.
- Record for v0.19.0 only. Do not start or add it to the session queue without a later request.

## Candidate, not approved for implementation

- Compare a render-only rebasing fix with a floating simulation origin. The latter keeps stable sector IDs plus local offsets and shifts the loaded scene by the same amount at a controlled boundary. It does not teleport only the player.
- `crates/nova_events/src/generated.rs:69` derives sector ownership from floating positions and `centre` converts integer sector indices to f32; `crates/nova_world/src/streaming.rs:719` consumes the result. Audit the coordinate boundary before choosing a design.
- Trace transforms, physics bodies and joints, velocity/interpolation, camera and effects, predictions and locks, streaming, Map and Save/Load. Keep world size and authoritative identities unchanged.

## Done when

- Reproduce the reported shake with the same setup near origin and far away; distinguish render jitter from physics or simulation drift.
- Recommend the narrowest fix backed by measurements. For a rebase proposal, specify ownership and timing plus proof through sector crossings, docking, active navigation, and Save/Load without visible discontinuity. Obtain approval before gameplay or schema edits.
