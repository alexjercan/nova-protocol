# Simplify Factions details and neighbor relations

- STATUS: OPEN
- PRIORITY: 0
- TAGS: v0.19.0

## User facts

- Remove station, offence and merit counts from the Factions display. Keep
  Clears for status, advancement percent and Ceasefire.
- Remove the `Contraband refused` text. Do not change contraband behavior.
- Keep the faction name and advancement in the detail title.
- Use `NEIGHBORS` without a count. In this list show only each neighbor's
  relation with the selected civilization. Do not show a second `with you`
  value there; the main Factions table already shows the player's relation.

## Done when

- The table and detail show the requested information without redundant counts
  or contraband copy. Selecting a different civilization updates the neighbor
  relations; verify a case where a neighbor's relation to the selected faction
  differs from its relation to the player. Keep diplomacy behavior unchanged
  and coordinate the label with the player-facing Relation rename (#498).
- Provide an HTML proof report with inspected isolated 1920x1080 game images
  and focused checks. Do not use the owner's display.
