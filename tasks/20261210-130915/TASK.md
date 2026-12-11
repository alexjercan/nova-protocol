# Standardize price and action button layouts

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog

## User facts

- Button and price combinations use inconsistent styles across the game.
- Treat this as a separate task, after the current queue. Do not mix it into
  the Ceasefire payment change.

## Delivery

- Audit representative paid actions across panes, including how they show
  the quote, confirmation, and insufficient funds.
- Compare current states in an HTML report. Propose a shared visual pattern
  and name any exceptions. Get approval before changing the UI.
- Preserve eligibility, affordability checks, confirmation rules, and
  the amount charged when applying the approved design.

## Done when

- Approved paid-action layouts are consistent across the audited panes.
- Isolated screenshots and focused checks show ordinary, confirm, and
  insufficient-funds states, including a narrow layout.

## Outcome

Local commit `9338c6101` delivers the approved pay line and the owner accepted
it. `/tmp/claude-1000/n682/pay-line-682.html` has real-input ordinary, confirm,
short-of-credits and narrow states. Limits:

- At 640 px and 150% scale, a price of seven or more digits is cut.
- Refusal tags, the waived fee, the free Hull Craft and a Rebuild that waits
  for a job have no frame.
- Hardware theme covers Hire confirm, Buy confirm and Place only.
