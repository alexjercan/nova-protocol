# Crafting tree: items, intermediates, advancement unlocks

- STATUS: CLOSED
- PRIORITY: 50
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-29: "start a design document on the topic of "items" and
  the crafting aspect I want a more interesting and intuitive "crafting"
  tree designed in a page, disregard the intermediates that we have now,
  I want something kind of like in factorio where you can create iron
  plates from iron ore, maybe something from carbon, maybe something
  combing stone with other things, maybe something from water ice too
  combined with other items, but it needs to be like a tree, then we can
  have some intermediates, and then these intermediates are used to craft
  the consumables and the sections; but start with a page, + also
  advancement level to unlock them and be able to craft them"
- Design first: a page in this folder. No build before approval.
- Earlier owner rules that apply: salvage, not blueprints; technical
  config, no fiction language in content rules; explicit authoring, no
  silent defaults; no backwards compatibility (mods migrate, breaking).
- Owner, 2026-11-29, on the page: "I like the design for items, they look
  very good". The item tree (ores, refined, combined, intermediates,
  products, section parts maps) is approved.
- Owner, 2026-11-30: "yes take recommended and do it in v0.19.0".

## Decisions
All 14 recommended picks on DESIGN-crafting-tree.html are approved:
1. Plain material names, new ids; the 11 old Parts items die (breaking).
2. Water from ice; stone only in Ceramic and Silicon.
3. 2 ore : 1 refined good; T2 adds 1 Armor plate, T3 takes Composite;
   one hull value balance pass after the playable example.
4. Build recipes stay; only section `parts` maps change.
5. The station's advancement holds the tier; no player unlock state.
6. `CraftTierType::{T1, T2, T3}` at 0, 0.25, 0.5, required `tier` on
   every recipe; `Station.advancement` dies (breaking for mods).
7. A recipe above the station tier shows dim with its tier chip, Can
   make "-", Make disabled; the head shows the station tier.
8. Ship recipes are T1 and never take ore; refining, combining, T2 and
   T3 run at stations; Craft at every living station,
   `CRAFT_ADVANCEMENT` dies.
9. A generated station stocks the Material and Parts items of its tier.
10. Prices derived in the builder (bid = 1.25 x input bids, ask = 4/3
    bid), written out as plain numbers; role items keep their prices.
11. `plan_craft` merges steps per recipe; `CRAFT_QUEUE_MAX` 8 -> 12.
12. Rations and Salvaged parts keep no recipe; Strip is salvage.
13. New `ItemCategoryType::Material` between Raw and Repair; Raw stays
    mined ore; build parts must be Parts.
14. Old worlds refuse; the example mod and docs migrate; changelog
    (breaking).

## Delivery
1. Map today's items, recipes, ores, consumables, section recipes,
   stations that craft, and how advancement gates anything (path:line).
2. Design page `DESIGN-crafting-tree.html`: the tree from the four ores
   (iron, carbon, stone, water ice) through refined goods and
   intermediates to consumables and sections, advancement tiers that
   unlock recipes, options with a recommendation per decision.
3. Build in the page's six slices: (1) model, (2) content, (3) stations,
   (4) Craft and Production UI plus planner, (5) playable example
   `crafting_tree`, (6) docs and changelog.

## Verification
- Unit: each new lint rule refuses its case; base content has no
  recipe faults; a T1 station stocks iron plate and no steel, a T2
  station stocks steel; every living station offers Craft.
- ECS: a T1 dock shows Steel dim with Make disabled; a torpedo from ore
  plans 10 merged steps.
- Playable example frames in both themes.

## Done when
- All six slices are on master, content lint is clean, the example mod
  loads, and the playable example passes with frames in both themes.

## Result
- Slices 1+2 9f112c7ba, slice 3 40117786a, slices 4+5 5c624da1e,
  slice 6 301d98576.
- Content lint 0 errors on base, example and the-ledger. crafting_tree
  passes (10 PASS lines); frames at T1 and T2 in both themes checked.
- Section values match the page (light hull 120 -> 264 cr). Whole ships
  rise 1.5x to 1.8x (mining tug 5060 -> 8413 cr).
- Open, owner call: the hull value balance pass (decision 3) after
  play; a selected dim Craft row shows selection colours, not muted.

