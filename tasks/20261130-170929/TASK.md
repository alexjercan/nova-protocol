# Craft view: recipe chain, no queue cap, hold-limited amount

- STATUS: CLOSED
- PRIORITY: 35
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-30, on the Craft view (Inventory > Craft):
  - "Can make" column is "a bit meh probably useless"; remove it.
  - The amount slider is useful, "though it shouldn't let you exceed the
    maximum weight".
  - "Needs" column: "more like a "table" where you also see the "icon" of
    the item, and maybe it's called "Recipe" not "Needs"; "use "Recipe"
    all the way".
  - "TAKES 1 craft first is so bullshit and ugly, that is useless".
  - "why do we see a `IN PROGRESS 0/12`?? is there a limit on the crafting
    queue?? remove that limit!!"
  - The detail panel recipe "should contain also the prerequesites; like
    for Hull plate it should include Iron ore -> Iron plates". Top line
    "Iron plate x<amount>" -> (time on the arrow) "Hull plate x<amount>",
    "instead of the "make" "need" "have" and "have" is useless don't add
    it"; below it the intermediate steps, "Iron ore x<amount>" -> (time)
    "Iron plate x<amount>".
  - Stats: "Total time" (was "Time"); "Weight after" goes (the slider
    cannot exceed the weight); "Cost" stays with its fees and buy
    breakdown; "You have" goes (the top bar shows credits).
  - The Takes table: keep it with Make and Buy ("the nice ones") and the
    held counts, Ship renamed Hull ("maybe hull is better") and Storage:
    "basically showing the "raw" costs".

- Owner, 2026-11-30, round 2 (on the slice 3 Craft frame):
  - No separate "RECIPE" title: "the recipe is part of the CRAFT". The
    chain scales with the selected amount.
  - "TAKES" becomes "RAW", and it also shows the final item (Hull plate,
    Make 1).
  - Cost: show the non-zero parts of the split ("fees 2 cr") even when
    only one part is non-zero; skip zero parts.
  - "we don't want to show the uncraftable (due to tier T3 > T2 > T1)
    items".
  - "IN PROGRESS 2": remove the count, "no point in counting".
  - The Cancel button in the queue is cut off on its left edge.
- Owner, 2026-12-01, round 3: the RAW lines "*MUST* be in order ... from
  the base elements to the one that gets crafted" (today: Hull plate, Iron
  ore, Iron plate). Asked what "the RAW table hides at 0 / 0" means.

## Agent findings
- The queue cap is `CRAFT_QUEUE_MAX = 12`
  (`crates/nova_gameplay/src/crafting.rs:60`); the head shows `n / 12`.
- The recipe card is the kit recipe widget
  (`crates/nova_ui/src/widget/recipe.rs`), fed from
  `crates/nova_interface/src/craft.rs` (~:1310-1345).

## Decisions
- Defaults taken by the coordinator, from the owner's words: the Takes
  table keeps its "Takes" head with no note; its columns are Item, Hull,
  Storage, Make, Buy. The In progress head shows the step count with no
  total. Recipe chain rows run from the final step down to the first.

## Delivery
1. Recipes table: drop Can make; Needs becomes Recipe, drawn as item icon
   plus count per input.
2. Remove the queue cap and the "/ 12" total.
3. Slider and Max stop at what the controlled hull's hold can take.
4. Detail panel: "Recipe" section with the chain, one row per craft step,
   "<input> x<n>" -> time -> "<output> x<n>"; no need/have/make labels.
5. Stats: Total time, Cost with breakdown; drop Weight after and You have.
6. Takes table: Item, Hull, Storage, Make, Buy; drop "N craft first".
7. Rename Needs to Recipe in docs and wiki.

8. Round 2: the chain sits in the CRAFT block with no RECIPE head; RAW
   (was Takes) with the final item row; Cost lists every non-zero part;
   the Recipes table lists only what the station's research opens; no
   count on the In progress head; Cancel drawn whole.
9. Round 3: RAW rows run from the base items to the crafted item, last.
   When the station cannot make one (amount 0 / 0), RAW still shows what
   one craft takes, with the short items in the danger colour.

## Verification
- Unit test: the batch maximum stops at the hold's free weight.
- Unit test: a queue holds more than 12 steps.
- Frames of the Craft view for a two-step craft (Hull plate from ore)
  in phosphor and hardware.

## Done when
- The Craft view matches the list above in both themes; docs updated.
