# Factions detail: no duplicates, clear neighbour labels, Ceasefire reason

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01 (Factions UI): source investigation first; no change
  to diplomacy mechanics.
  - Remove detail statistics the table already shows (offences, merits,
    station count, duplicate standing). Keep advancement in a stable head;
    changing text never moves the faction name.
  - Keep neighbour relations; explain Edge vs Standing (user reads Ally and
    Enemy at once): whose relation each column is, direction, defect or
    label. No forced symmetry; no merging unrelated values.
  - Disabled Pay fine / Ceasefire: find which, show a precise reason.
    Payment: keep the actionable price; drop Have / shortfall and the
    player's credits (HUD shows them). Refusal checks and economy stay.
  - Remove the vague Open in row. A "Show known sectors" Map action only
    if source supports discovery-safe faction territory; never reveal
    unknown sectors or stations, never invent a home sector; else omit and
    document why.
  - Contraband policy row: may hide until a station refuses; UI-only if
    so. Authored policy, trade refusal feedback and persistence unchanged.
- Mechanical duplication / head cleanup approved after the build freeze.
  New Map behaviour or diplomacy semantics need a grounded design first.

## Decisions
- Main, 2026-12-01:
  - Head: bounded name left, `Adv n %` right; no standing tags.
  - Drop Clears, Offences, Merits, Stations kv and the public Contraband
    row; market refusal unchanged.
  - Neighbour headers `With {faction}` / `With you`; values unchanged.
  - Ceasefire: keep Price (red while short) and the At seller row; drop
    You have. A disabled Ceasefire carries a tooltip of the current cause,
    in the view gate's order (`view.rs:203-207`): not docked at a seller
    -> `Dock at {nearest charted seller}`, or `No known seller` with none
    charted; docked at a seller but short -> `Requires {price} cr`.
    Explanation only; the apply checks (`ceasefire.rs:89-114`) stay. No
    Ceasefire block without a table Enemy, as today.
  - Omit Show known sectors (no discovery-safe territory mark). Remove the
    Open in row, and `FACTIONS_OPEN_MAP` / `OPEN_COLUMNS` only if no
    other consumer remains.
  - factions_sandbox / tests: assert the removed parts are absent and keep
    the real Ceasefire purchase and refusal checks.
  - Order: after Research and Stations; writes wait for the freeze.

## Verification (owner, 2026-12-01)
- Screenshots: full, readable 1920x1080 at UI scale 1.0 only; no 720p.
- Map each frame to a requested difference; keep before/after frames
  (outside git). Passing tests alone never close an outcome.
- Frames: Enemy undocked (Dock at / No known seller), docked short
  (Requires n cr), docked ready; neighbours with both headers.

## Done when
- The detail shows no table duplicate, a stable head with advancement,
  clear neighbour labels, a precise Ceasefire disabled reason, and no
  Open in row; behaviour and economy unchanged.

## Agent findings (source audit, dirty tree on 8edac0709, nothing run)
- Detail (`factions/detail.rs:72-98`): head = name + standing tags +
  `Adv n %` sub (tags vary, so Adv moves); kv Clears, Offences n/step,
  Merits n/step, Stations, `Contraband Refused` when lawful; Neighbours;
  Enemy only: Ceasefire block (Price, At, You have, button) and Open in
  "Ceasefire at" + Map. Table columns (`mod.rs:81-91`): Name, Standing,
  Clears, Offences, Merits, Stations, Adv, Ceasefire.
- Edge (`view.rs:273-275`) = `CivilizationField::edge(picked, neighbour)`,
  the seeded relation BETWEEN the two civilizations, symmetric by design
  (`civilizations.rs:322-335`). Standing (`view.rs:276-282`) = the
  neighbour's table stance TOWARD THE PLAYER (`stance.rs:176-204`). Ally
  edge + Enemy standing = the neighbour is the picked faction's ally and
  the player's enemy: two relations, not a defect; the labels mislead.
- No Pay fine verb exists (CHANGELOG: Pay fine became Ceasefire; only a
  Map test asserts its absence, `map/tests.rs:1407-1431`). The disabled
  button is Ceasefire: `VerbGate::Disabled` unless docked at a taker with
  the price (`view.rs:203-207`); no tag or tooltip says which.
  Refusals re-checked at apply (`ceasefire.rs:89-114`).
- Takers: charted, living, unowned stations whose keeper is not Enemy and
  has the target as a table-Enemy neighbour (`view.rs:155-172`). Open in
  targets the nearest taker, a station of ANOTHER faction
  (`detail.rs:215-266`, `MapChartMarkType::Station`).
- Map marks are Cell, Station, Jobs only (`map/chart.rs:100-107`); no
  faction territory mark. Discovery-safe faction data: charted stations
  by keeper (`view.rs:228-235`).
- Contraband: the detail row (`detail.rs:89-91`) is the only public
  statement; trade enforcement is in Inventory (`inventory/act.rs:289-300`,
  `LawfulStationMarker`, `market_deals_in`). Removing the row is UI-only.
- Proof in place: `examples/playable/factions_sandbox.rs` (clicks
  `FACTIONS_OPEN_MAP` at :555, reads Offences/Merits in its doc);
  `factions/tests.rs`.

## Findings (implementation, 2026-12-01, uncommitted)
- Main, after the audit: keep the Contraband row (only pre-dock statement;
  the market omits contraband silently, no refusal event). No sentence on
  the verb (kit `VerbGate` rule): `DOCK` away from a charted seller,
  `NO SELLER` with none charted (the `NO <thing>` tag convention), red
  Price and Disabled docked at a seller but short. Static neighbour
  headers `With them` (seeded edge with the picked civilization) and
  `With you` (the neighbour's standing toward the player); no kit change.
- Removed with the Open in row: `CeasefireView::nearest` and the
  distance read (no other consumer). Show known sectors omitted: Map marks
  are Cell, Station and Jobs only (`map/chart.rs:100-107`).
- Head proof covers generated names only (3 syllables of at most 4
  letters); it does not bound mod-authored names. Before, `Adv` x moved
  with the tags (1630 / 1702 / 1631 px); after, it holds 1836..1878 for
  Enemy, Hostile Neutral and Ally picks.
- The factions_sandbox Map leg is dropped; `map/tests.rs:1409` keeps the
  Map's no-diplomacy and Faction back-link proof. The before build
  stalled at the old Open in Map click.

## Closure (2026-12-02)
- Owner approved the current Factions changes on 2026-12-02, as recorded in
  `/tmp/nova-ui-proof.html`.
- Retained proof, 1920x1080 scale 1.0:
  `/tmp/nova-206-209/rerun-after/factions_sandbox/capture/` (undocked
  DOCK with Ceasefire disabled, docked short with red price, docked ready,
  ceasefire), its `run.log` (PASS for the three gate states and the 1227 cr
  purchase), and `/tmp/nova-206-209/logs/test-factions.log`.
- Limits: after-only. No before frame is retained; the before head x values
  above come from the task notes. The `No known seller` case has no frame.
  Head bounds cover generated names only.
