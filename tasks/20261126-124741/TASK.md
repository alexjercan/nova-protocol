# Interface overhaul: build the approved design

- STATUS: OPEN
- PRIORITY: 44
- TAGS: v0.19.0, interface

Build the approved interface overhaul in the game. The design page in this
folder is the spec: `DESIGN-ui-overhaul.html` (moved here from task
`20261124-110115`; Artifact https://claude.ai/artifact/JG9P5shxHNqAaHS9gDJ5q9,
version 27).

## User facts
- 2026-11-26, owner approved the page: "now looks good, go ahead".
- The game must look like the HTML draft: same structure, layout, kit
  parts, spacing and colour roles. Adjust only where Bevy UI needs it.
- The draft's squares and symbols stand in for game art. Use the game's
  own icons and images (item icons, hull art, map marks) and keep them as
  they are in the game. Change the design and structure, not the art.
- Earlier owner rules still apply: UI implies state with no prose; plain
  labels; theme corners; dense layout, no big buttons.

## Decisions
- Every recommendation and owner answer in section 7 of the design page
  is approved, 2026-11-26.
- Seven tabs: Map, Ship, Inventory, Jobs, Ships, Stations, Production.
  Management dies. Tab only closes the interface.
- A filter changes a table's rows, never its columns. Verbs live in the
  detail panel, not in row buttons.
- One recipe card everywhere (Catalogue Build look). Repair and Craft add
  the amount row under it; a Production slot puts the recipe select and
  Stop above it.
- Credit transfer stays wireless, from the Stations tab.

## Delivery
Slices, in order, from section 8 of the design page:
1. Kit: data_table, detail_panel, recipe_card, state_chip, amount row,
   pane head, panel width 360, colour roles.
2. Ships page and Stations hub replace Management; Ship page loses Fleet.
3. Production page; bought slots (save format break).
4. Inventory Items / Craft views.
5. Ship Sections / Catalogue views; Repair as a recipe card.
6. Map Local / Sectors and the short detail panel.
7. Jobs restyle.
8. Names pass, wiki, changelog.

Each slice ships its playable example change, its wiki lines and one
changelog entry.

## Verification
- Per slice: frames from a small Xvfb example under lavapipe, put beside
  a headless render of the matching mockup, kept in `frames/`.
- Logic changes (ledger slots, credit picker, filters) get unit tests.
- No full-game runs.

## Done when
- Every page in section 5 of the design page renders in game with the
  mockup's structure and the game's own art, proven by side-by-side frames.
- Management, the Ship page Fleet block and the old craft and catalogue
  looks are deleted.
