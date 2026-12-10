# Simplify Production status, recipes, and slot purchase

- STATUS: CLOSED
- PRIORITY: 80
- TAGS: v0.19.0

## User facts

- Remove the `Missing` column label. Move blocked-item text left to read as
  a continuation of State, matching the Stations Production table.
- Remove the `[OWNED STATION]` chip from the upper-right detail panel. Keep
  the selected recipe's existing title treatment. Put `Idle`, `Blocked`,
  and other status marks flush with the right edge of that same title row.
- List only recipes the station can produce. Do not list higher-tier recipes
  it cannot run; use actual recipe eligibility rather than a hard-coded T2
  exclusion. Preserve temporary shortage states for supported recipes.
- Confirm slot purchases in the table row itself, using the Jobs-style
  accept/X controls. Do not repeat the displayed price or player balance in
  the confirmation. Preserve the final price and affordability checks.

## Implementation hint

Consider sharing the inline confirmation pattern with Buy Station and Hire.
Review fit in those contexts before reusing it. It is an implementation hint,
not a requirement to add a common widget or replace their other UI rules.

## Implementation and proof

Production shows missing items as a continuation of State, right-aligns the
status chip, lists only station-supported recipes, and confirms slot purchase
in the price row. The separate Stations pane is unchanged.

Local proof: `/tmp/claude-1000/s648/proof-648.html`. Two private-display
walks verified both themes and the purchase flow, including unaffordable and
stale quotes in a disposable fixture. Twelve focused tests passed. Workspace
tests and Clippy were not run.

## Done when

- State and any blocked-item text read as one unit. The status reaches the
  detail header's right edge. The recipe picker agrees with station support.
- In-row Cancel leaves credits and slots unchanged. Confirm buys once at the
  displayed price if still eligible, and refuses a stale or unaffordable quote.
- Provide an HTML proof report with inspected isolated 1920x1080 game images
  and focused checks. Do not use the owner's display.
