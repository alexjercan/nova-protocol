# Define permissive sandbox authoring and concise editor feedback

- STATUS: OPEN
- PRIORITY: 100
- TAGS: v0.19.0

## Scope

Research and HTML design only. Audit scenario and hand-built hull acceptance, Problems, editor copy, and lessons. No runtime, content, validation, or lesson changes in this phase.

## User direction

Build and fly arbitrary ships and test arbitrary scenarios. Missing optional capabilities, poor handling, unusual dimensions, and overlap are not by themselves reasons to block Play. Keep shipped New Game hulls and generation behavior. Keep genuine required fields and unique IDs. Show useful overlap feedback without blocking experiments. Keep the editor context menu, item descriptions and tooltips; remove unnecessary inline narration. Problems should explain real failures plainly.

## Research handoff

The owner accepted the [design](sandbox-validation-design.html). Research is
complete. Defer implementation until the public modding API work
([20261212-090057](../20261212-090057/TASK.md)) is merged into `master`. Implement
against the new `.nova` API, not the legacy authoring path. The design has no
runtime proof; disconnected hull behavior and the Play-only fallback pilot
remain open design points.

## Done when

A source-cited HTML design classifies current checks and copy as keep, remove, nonblocking feedback, or unresolved. It distinguishes runtime safety, authored sandbox freedom, open-world fitting, and shipped-content quality. It gives concrete accept/refuse fixtures and a proof plan. Save and GOTO are auditable touchpoints, not authorization to change their behavior.
