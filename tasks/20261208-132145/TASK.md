# Simplify Stations UI and remove station service gating

- STATUS: CLOSED
- PRIORITY: 85
- TAGS: v0.19.0

## User facts

- All stations provide the same services. Remove service flags and the logic
  that enables or disables features by station service. This does not by itself
  remove distinct rules for ownership, docking, research tier, or payment.
- Left list: show only owned stations and the station the player is docked at.
  Keep name, Docked and Owned as applicable. Remove Totals and row summaries
  for ships, hold use and credits.
- Before purchase: remove Services, the duplicate Station price, Comes with,
  You have, and Open in. Show Buy Station with the price beside it; show the
  price in red if the player cannot afford it. Replace the `Buy Station?`
  prompt with a cleaner confirmation layout, with Cancel red and Confirm green.
- After purchase: keep rename, Show on map and Switch. Remove duplicate header
  summaries for credits, hold, ships and production, plus Craft tier. Keep the
  Credits, Inventory and Ships sections.
- Make the Production section look like the Production page. Use `#`, `Recipe`
  and `State` headers plus an unlabeled continuation for missing items on
  blocked rows. Put the slot purchase in a table row instead of a standalone
  Buy slot button.

## Implementation hint

Consider reusing the Jobs-style inline accept/X confirmation proposed for
Production slot purchase (task 20261208-132631) for Buy Station. Keep the
Stations Cancel/Confirm color treatment. Review fit before sharing code.

## Upfront review

- Map service flags through content, load/lint, saves, UI, and authoritative
  callers. In particular, coordinate removal of the Rebuild service gate with
  SOS/Hull recovery: removing that flag does not authorize undocked Rebuild.
  Identify which other gates must remain, what data dies, and the save and mod
  compatibility impact before changing any format.
- Review a compact purchase confirmation and Production row layout before
  implementation. Preserve final affordability and payment checks.

## Implementation and proof

The station `services` field is removed. Bundled content and authoring docs
are updated. Living stations use the same service rules, with docking,
ownership, tier and payment checks intact. Rebuild still requires a real
dock link. Incompatible mod content and saves refuse without rewriting.
Root themes must now declare `button_nominal`.

Local proof: `/tmp/claude-1000/s647/proof-647.html`. The private-display
walks cover station states, purchase confirmation, and running, blocked
and purchase rows. The workspace compile and content lint passed. The
world-base Craft queue round-trip test also fails on the previous HEAD;
this work does not fix that failure. Old mod lint reports a parse panic;
normal startup disables the incompatible mod through safe mode.

## Done when

- Stations no longer differ by service flags, with authoritative actions and
  their UI in agreement. Verify surviving docking, ownership, tier and payment
  rules and the reviewed save/content policy.
- Verify docked public, owned docked, owned remote and no qualifying station
  states, plus affordable and unaffordable purchase, cancel and confirm.
- Verify Production rows for running, blocked and slot purchase states. Provide
  an HTML proof report with inspected isolated 1920x1080 game images and focused
  checks. Do not use the owner's display.
