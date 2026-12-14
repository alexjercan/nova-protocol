# Design starter charter difficulty ratings in New Game

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## Approved design decisions

- Design intent (not player-facing copy): Rate the experience needed to complete each starter charter, not how quickly the role earns credits.
- The owner approved the picker except for the generic difficulty explanation. Keep all roles selectable and keep the fixed Difficulty column in this exact order: 1 star Industrial, Transport, Scavenger; 2 stars Bounty Hunter, Military; 3 stars Pirate. Give each row only its short accessible difficulty count: `Difficulty: N star(s) out of 3`, with singular or plural as appropriate.
- The owner approved one brief practical sentence about authored starting gear or charter objectives after the selected role's identity text, in the same About description. Do not show a generic difficulty explanation in the picker, accessible descriptions, or a tooltip. The Military detail refers to the two torpedoes in the starting kit, not to bay contents.
- Keep this presentation-only. Do not change role names, starting gear, research, rewards, charter goals, or repair and replacement rules.

## Delivery

- Delivered [`starter-difficulty-design.html`](starter-difficulty-design.html) with the fixed picker and selected-role About excerpt. The mock puts the excerpt beside the picker on wide screens and below it on narrow screens. Historical runtime evidence is separate.
- Implemented the picker order, role-specific About text and required Difficulty ratings in local commits `b6e00eca8` and `249b0ac68`.

## Accepted evidence

- The owner approved [`starter-difficulty-proof.html`](starter-difficulty-proof.html). The report shows the wide and narrow picker, the bundled mod role, and unchanged starter behavior in the role probe. The probe's log-cleanliness check failed on host Vulkan loader warnings.
- Commit `9221b751e` adds Up and Down role selection. Real keyboard input selected all six base roles at 1600x900 and 640x800 without starting a world. Mouse selection still works, and all 248 `nova_menu` library tests passed. The proof report includes these checks.
- Tab navigation and keyboard activation of Create are outside this slice. Rating labels were verified in UI data, not through a screen reader.
