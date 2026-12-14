# Design starter charter difficulty ratings in New Game

- STATUS: OPEN
- PRIORITY: 100
- TAGS: v0.19.0

## Approved design decisions

- Design intent (not player-facing copy): Rate the experience needed to complete each starter charter, not how quickly the role earns credits.
- The owner approved the picker except for the generic difficulty explanation. Keep all roles selectable and keep the fixed Difficulty column in this exact order: 1 star Industrial, Transport, Scavenger; 2 stars Bounty Hunter, Military; 3 stars Pirate. Give each row only its short accessible difficulty count: `Difficulty: N star(s) out of 3`, with singular or plural as appropriate.
- The owner approved one brief practical sentence about authored starting gear or charter objectives after the selected role's identity text, in the same About description. Do not show a generic difficulty explanation in the picker, accessible descriptions, or a tooltip. The Military detail refers to the two torpedoes in the starting kit, not to bay contents.
- Keep this presentation-only. Do not change role names, starting gear, research, rewards, charter goals, or repair and replacement rules.

## Delivery

- Delivered [`starter-difficulty-design.html`](starter-difficulty-design.html) with the fixed picker and selected-role About excerpt. The mock puts the excerpt beside the picker on wide screens and below it on narrow screens. Historical runtime evidence is separate.
- Game implementation is deferred. This design pass made no game changes.
