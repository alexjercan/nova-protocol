# Interface overhaul: build the approved design

- STATUS: CLOSED
- PRIORITY: 44
- TAGS: v0.19.0, interface

Build the approved interface overhaul in the game. The design page in this
folder is the spec: `DESIGN-ui-overhaul.html` (moved here from task
`20261124-110115`; Artifact https://claude.ai/artifact/JG9P5shxHNqAaHS9gDJ5q9,
version 28).

## User facts
- 2026-11-26, owner approved the page: "now looks good, go ahead".
- The game must look like the HTML draft: same structure, layout, kit
  parts, spacing and colour roles. Adjust only where Bevy UI needs it.
- The draft's squares and symbols stand in for game art. Use the game's
  own icons and images (item icons, hull art, map marks) and keep them as
  they are in the game. Change the design and structure, not the art.
- 2026-11-26, owner: buying and hiring a ship are the same thing. A
  bought ship joins the fleet the way a hired ship does; Buy never swaps
  the player into it. To fly another ship the player docks with it and
  Switches, or Switches to an owned ship docked at the same station.
- 2026-11-26, owner: an owned ship has no Sell or Buy in the Inventory
  tab, only Give.
- 2026-11-26, owner: an owned station keeps its job board, unchanged
  (paid reset as before).
- Earlier owner rules still apply: UI implies state with no prose; plain
  labels; theme corners; dense layout, no big buttons.

## Decisions
- 2026-11-30, owner approved decisions 37 to 49 (Research tab, version 33
  and later edits). Slice 11 is built by task 20261130-091537, slice 4.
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
- Buy = Hire without the shift fee: the bought ship joins the fleet as an
  owned ship, under the same fleet cap. Board dies; Switch replaces it.
  Switch shows in the Ships detail of an owned ship that is docked to
  the player's ship, or docked at the same station. The old ship stays
  owned, docked where it was, on the Ships table. Owner, 2026-11-26:
  "any ship you *own* should be switchable to as long as you dock to it";
  a hired ship is not owned, so it is never a Switch target.
- Inventory with an owned partner (own ship, owned station): Give and
  Take only, never Sell or Buy; Store and Withdraw fold into Give and
  Take. Sell and Buy show only with a partner the player does not own.
  Delivered in slice 4 (Inventory).
- Owner, 2026-11-26: "the known switch makes no sense you can only see
  the owned stations + docked one". The Stations list shows the docked
  station and owned stations only; the Known switch dies. Prices seen
  has no Stations home; the Map links "Show in Stations" only for a
  docked or owned station.
- Owner, 2026-11-26, on Trade targets: "you should be able to "remove"
  items from that list ... I want to be able to "ignore certain
  items"". A trader keeps only the items on its station's target list;
  an item off the list is ignored, never bought or sold. Remove takes
  an item off; Add item puts it back.
- Owner, 2026-11-26: the pane top bar is "still broken" after the head
  row reorder (bf959bc58); fix it against the design head in a real
  game window.

- Owner, 2026-11-27: design page version 28 decisions 20-25 approved as
  recommended: one Target select (20); Give/Take for all owned holders,
  Store/Withdraw die (21); craft sources own stocks, then sub-crafts,
  then buys from the docked market, no confirm (22); inputs leave at
  Make, Cancel refunds items not credits (23); queue of 8 on the game
  clock, a station step waits undocked (24); lint refuses two recipes
  for one output (25). Slice 4 splits into 4a, 4b, 4c (4c breaks the
  save format).

- Owner, 2026-11-27: design page version 29/30 decisions 26-34
  approved as recommended: Factions is the 8th tab after Production
  (26); met civilizations only (27); the verb is Ceasefire (28); price
  and broker gate as built (29); the Map keeps Standing read-only with
  an Open in Faction row (30); the Map Fines block and Pay fine die and
  fine/settle become ceasefire in code, payload `Settle` ->
  `Ceasefire` **(breaking)** (31); the saved stance fields stay and a
  Load restores them exactly, proven by a round-trip test (32); no new
  HUD notice (33); Ceasefire disabled, not hidden, when docked
  elsewhere, with At listing the stations (34). Slice 9 builds it.

## Owner feedback (2026-11-27)
- A filter only filters: it never changes a row's content (the For hire
  filter made the FOR HIRE chip accent). Rows look the same under every
  filter.
- Ships legend: no "0 + 3 for hire" count text.
- Stations credit slider makes no sound: use the kit widgets, so their
  required components (sound, focus) come with them. No ad-hoc sliders.
- Inventory: clicking Sell or Store makes the slider flicker full.
- Craft: a recipe the player cannot make shows 0 and is disabled, never
  1/1 with a full slider.
- Inventory needs a design pass before the build. One way to pick the
  other side, not two (the Market/Storage buttons and the Sell/Store
  verbs). Owner ideas: Storage as a third view beside Items and Craft,
  since storage moves items to any owned ship or owned station; or a
  target dropdown (Market of a station, Storage, an owned station, a
  docked owned ship). The verb button sits next to the amount it acts
  on, and the station credits line moves next to it.
- Craft draws inputs from the ship, storage and the docked station;
  station items the player does not own cost credits. The player sees a
  craft queue, and a craft queues its craftable prerequisites
  automatically, as in Factorio.
- Craft lists only recipes the player can run where they are: "if a
  station cannot refine why the fuck does it show the refine recipes in
  crafting? make it simple". A missing capability hides the recipe; a
  missing input shows it at 0, disabled.
- Jobs: a rescue job turns green before it is done, so the player
  cannot tell when it is done. Green means done only. The Jobs tab shows
  a done job as Done while undocked, not only as Hand in at the dock.
- Jobs page is not built yet (slice 7): the draft separates Goal from
  Assigned.

## Owner feedback (2026-11-27, after slices 5-8)
- Map: no "Pay fine" and no diplomacy verbs on the Map: "you shouldn't be
  able to do "diplomacy" related things from the map". The word "fine" is
  not good either. Owner, same day: the verb is "Ceasefire" ("Make
  peace" also works); it moves to a new Factions tab, designed first on
  the design page before any build. The Map keeps Standing as read-only.
- Sectors view shows only stations and jobs; wrecks go. Jobs stack: one
  mark per sector that has one or more jobs; a click on it shows the
  jobs' details.
- Map detail panel shows the game icon for a picked ship, planet or
  asteroid, as it does for stations.
- Jobs: "Accept" sits far from its row and "Drop 100 cr" is bad. Bring
  back accept and drop icon buttons, with a hover that tells the price,
  or a better way.
- Ships: *again*, no Buy. A ship joins the fleet only by Hire. To fly
  another fleet ship the player docks with it and Switches. This
  replaces "Buy = Hire without the shift fee" in Decisions.

## Owner feedback (2026-11-28)
- Hardware theme: Buy station glows green and is unreadable on the first
  open of the Stations tab.
- Section mass: show size and the real mass, e.g. "3x3x1 9 t". One mass
  unit is one tonne; the physics mass does not change.
- No Save in scenarios or tutorials; only the open world saves.
- Ships detail (queued): "Release" is confusing. Assignment comes first:
  a choice of a home station (each owned station) or Follow (the
  player's fleet). Below it, only while the ship has a home station, Job
  as a list Mine | Trade | Patrol | Idle. A ship that follows shows no
  Job. Release and the separate Move die into the Assignment choice.
- Jobs: Hand in is an icon button in the row, like Accept, not a detail
  panel button.
- Map detail panel (queued): an image at the top for a picked objective,
  asteroid, planet, ship, station and the rest; an objective links to
  its job, so the player knows which job it is.
  Moved to task 20261128-194530 with its design page.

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

## Delivered
1. Kit: 31a068e20, c95748d57, 7c5e6e33b, 46792ea23.
2. Ships and Stations: 632f9c6c4, bf959bc58, f18dd6fc2, 46264ceff,
   a9fb9e675; pane head c82db7751.
3. Production: 7b9040e1f, be68e09f2.
4. Inventory Items / Craft views: aafc9581f; craft queue 7c5d468aa.
5. Ship: b4ab9c61c, 5a13b2d44.
6. Map: 1a2e47ce9; Sectors job marks and head icons a65ab5341.
7. Jobs: 5dcecd5ca; Accept and Drop icons 7bb7a08bc.
8. Names, wiki, ui_gallery and changelog: d93c92329.
9. Factions with Ceasefire: 6dda1aa5e. No ship Buy: b0428eb18.
10. 2026-11-28 feedback: section size and tonnes, Hardware primary key
    9d058c322; Ships Assignment ef0ca77a6; Hand in row icon 068c873d5.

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
