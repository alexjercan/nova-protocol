# Improve Inventory hover cards and unify tooltip styling

- STATUS: CLOSED
- PRIORITY: 10
- TAGS: v0.19.0

## Delivery
After unified Inventory acceptance, audit gameplay and menu tooltips for inconsistent style, missing information and duplicate copy. Mock up compact Inventory item cards with icons and useful facts. Use those cards to review one shared tooltip style before migration. Keep simple hints short.

## Done when
The reviewed style is used consistently, keeps the necessary detail, and is readable in both themes and across UI scales, including screen edges. Hover and pointer input still work.

## Outcome

Local commit `d165da3ce` delivers it and the owner accepted the proof. It
covered both themes, 75% to 150% UI scale, long names, screen edges, undocked
and no-quote cards, a 0.2 kg item, click-through and dismissal. Limit: no
wreck proof.
