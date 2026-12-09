# Explain Hull Rebuild refusal and focus missing sections

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: v0.19.0

Follow-up to Hull/SOS task 20261207-124341. Queued behind the active Inventory work.

- When Rebuild is unavailable, keep the Rebuild button disabled and explain the actual blocker on hover, including insufficient credits. Keep the recipe useful without implying that the action is available. Replace the standalone NO MOUNT chip with a disabled-button reason. Derive refusal from the authoritative gate.
- Audit lost-section Remove's Holds a lost mount and the existing Splits ship refusal. Reuse the connectivity check and wording where they describe the same condition; do not broaden removal or weaken either gate.
- Selecting a missing/destroyed section must move and fit the Hull camera as selecting a live section does.
- Verify affordability, unanchored Rebuild, lost/live Remove and missing/live selection. Provide focused checks and an HTML report with inspected isolated 1920x1080 game images. Never capture on the user's display.

## Acceptance

The owner accepted the isolated report at
`/tmp/claude-1000/hull-followup/report/index.html`. The approved missing-section
behavior centers the section without changing zoom, superseding the request
to fit it. Disabled Rebuild shows the planner's refusal on hover, including
No mount and credit shortfall. Lost-mount and live-split refusals remain
separate because they answer different questions. The reported checks were
63 focused Hull tests and the isolated 1920x1080 walkthrough. The code still
awaits a scoped local commit; task closure records acceptance, not shipment.
