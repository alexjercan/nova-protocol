# Polish Research details and set research pack mass

- STATUS: CLOSED
- PRIORITY: 75
- TAGS: v0.19.0

## User facts

- Use Tier, not Band, in player-facing Research copy, including T1 Core.
- Remove `Units X/Y` from every Research detail; the recipe already shows
  quantities. Remove the separate T1/T2/T3 title chips. Keep tier where it is
  part of the node's name. Put Done, Ready, Locked and other status marks flush
  with the right edge of the title row, with space rather than a separator.
- Explore item and section icons in Effects so recipe and section unlocks
  are easy to tell apart. Review the design before implementation.
- Double-clicking an entry in the Research queue cancels that entry. Use the
  existing Cancel rules; do not change queue timing, costs or refunds.
- Remove the `Short, have 0` / `Have 20` ownership text from Research pack
  tooltips. Keep useful item information and existing shortage indications.
- Set Basic, Advanced and Expert research packs to 1 kg each for now. This is
  a gameplay change. Do not rebalance other items or research costs.

- Show a HUD notification when research completes, using the same notice
  pattern as Craft.

## Verified delivery

Local proof: `/tmp/claude-1000/nova-649/report.html`. Isolated game frames
show the updated detail, pack tooltips, queue gesture and completion notice.
All three authored packs are 1 kg; the Basic pack was also checked in game.
The real save writer and Load path emitted one notice when Structural Parts
completed and none after loading the completed node and advancing play.
Repeat-level Load was not exercised. Effects icons remain a design proposal.

## Delivery and proof

- Audit Research labels, details, effects and queue gestures. Review icon
  placement and queue double-click behavior up front.
- Change the pack masses in the authored item builders, regenerate and lint
  content, and identify any save catalog or capacity effects before rollout.
- Verify several node states, effect types and pack tooltips in-game. Check
  that a single click does not cancel, a double-click cancels the intended
  queued entry, and the node's existing double-click behavior is unchanged.
- Match Craft's completion notice timing and presentation. Verify a completed
  research order shows one notice naming the research. Partial progress,
  cancellation and loading completed research must not replay it.
- Verify all three authored packs weigh 1 kg and that hold accounting uses
  the new mass. Provide an HTML report with inspected isolated 1920x1080 game
  images and focused checks. Do not use the owner's display.
