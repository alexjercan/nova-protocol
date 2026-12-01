# Station research tree

- STATUS: CLOSED
- PRIORITY: 38
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-30: "how can we "increase" the advancement of a faction?
  maybe we can do something like "research" and have research packs being
  craftable and consumed to increase advancement? but what I don't want is
  modifying the station or the ships, that should probably be done manually
  or stay the same; start this idea of can we have a consumable crafted
  (probably from all base resources / or like from plates + ceramic +
  silicon let's say that increases the advacement, now this doesn't have
  to modify how the station looks like, only the fact that it will be able
  to craft more things"
- Owner, same message: "I haven't checked yet, but you should be able to
  "swap" to a different ship when you "own" it, I would say that let's do
  the same with a station, you should be able to "swap" to a station if
  you own it; that way you should be able to "refit" with catalog items a
  station (e.g add sections to it)"
- Owner, 2026-11-30, page comments: research packs are craft-only, never
  in a market; T2 -> T3 needs an "advanced" pack with T2 prerequisites;
  a pack is a plain authored item that carries research data, so a mod
  can add packs.
- Owner, 2026-11-30, new direction: "something more interesting like a
  "skill" tree similar to factorio" - a tree with a T1 -> T2 -> T3 spine
  and nodes between, branches for crafting sections, ammo, better ammo,
  bonuses; "it needs to be made such that it's station specific and not
  global"; "when you buy a station you buy it with the advancements done,
  so if it's a 5% maybe it has some things researched already from T1,
  but not T2 yet"; "research packs unlock these T's and skills". Same
  design document.
- Design first: a page in this folder. No build before approval.
- Owner, 2026-11-30, on design page version 3: "yes, the design looks
  good I agree with it".
- A raised advancement changes only what a station can craft. It does not
  change the station's look, sections or ships; those change by hand or
  stay.
- Earlier owner rules that apply: salvage, not blueprints; no ship Buy,
  ships join by Hire and the player flies another by dock Switch; UI
  implies state with no prose; save/load gives the exact state; explicit
  authoring, no silent defaults; no backwards compatibility.

## Decisions
- Approved 2026-11-30: all 14 recommendations in section 8 of
  `DESIGN-research-and-station-switch.html` (version 3). The page is the
  spec: a per-station research tree that replaces the advancement craft
  gate, three craft-only tier packs, research in Production slots, four
  bonus stats, no AI research, station Switch as a helm subject, station
  refit paid from the station's books, break-and-migrate formats.
- Owner revisions, 2026-11-30, on the interface page: research runs in a
  per-station queue on its own clock, not in Production slots ("there are
  no slots, you should be able to just queue them in whatever order you
  want"); Research queues, Cancel keeps progress; the queue has no limit.
- Owner, 2026-11-30: "also the research items should be moddable, like
  the things between tiers, there should be a way to define them the same
  way we define items" -> `ResearchNode` and `ResearchPack` content kinds.
- Approved 2026-11-30 ("Yes approved"): spec version 6 decisions 1 to 22,
  with 6 and 15 as revised (own clock, free order) and 16 to 22 (no bonus
  on research time, node and pack content forms, layout from data, item
  duplicate rule, refuse a Load with a missing mod node, no ship recipes
  in the tree); interface page decisions 37 to 49 (Research tab after
  Production, station select, queue with Research, Cancel, First, Up,
  Down, Effects section, prerequisites move with a node).
- Split 2026-11-30 (owner: "these are 2 thing IMO"): this task owns the
  research tree only - slices 1 to 4, 7 and 8 of the page. Slice 5 (station
  Switch, landed 492b73ce2 as a helm) and slice 6 (station refit) moved to
  20261130-125739 (full control swap), which replaces the helm. Also split
  out: 20261130-125738 (Ship tab name), 20261130-125740 (call ships back),
  20261130-125741 (rename ships and stations).
- Build order: the research slices in section 7 of the page. The Research tab is
  interface slice 11 (`tasks/20261126-124741/DESIGN-ui-overhaul.html`)
  and lands with slice 4.

## Delivery
1. Map today: civilization advancement (source, saved or derived), what
   reads it (craft tiers, station stock, known parts, generation), owned
   stations, the dock Switch for owned ships, and the Refit/Add path.
   Verify whether Switch to an owned ship works today.
2. Design page `DESIGN-research-and-station-switch.html`:
   - Research packs: recipe(s) from the crafting tree, where they are
     consumed, whose advancement rises (owned station, civilization or
     player), by how much, caps, and how this stays separate from the
     advancement that drives generation and looks.
   - Switch to an owned station and refit it from the catalog (add
     sections), reusing the ship Switch and Refit paths.
   - Options with a recommendation per decision; what dies, what may
     break, what fails loudly; save impact.
3. Build after approval.

## Done when
- The owner approves the page (done 2026-11-30).
- Research slices 1 to 4, 7 and 8 land with their proofs; the playable
  example runs in both themes; docs and changelog ship with the code.

## Result
- Landed: slice 2 ba581b78e, slice 3 09966c225, slice 4 690f91532, tree
  links 93f562f98, example and docs 58f26438b.
- Example `station_research_refit` deviates from page row 7: the docked
  tender plays the called-back ship (AI ships did not dock at a port that a
  refit adds; fixed separately), the twin PDC goes on the tender, and SHOP
  first gets a plain PDC because the waystation has no weapon.
