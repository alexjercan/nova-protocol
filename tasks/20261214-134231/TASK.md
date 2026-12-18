# Study NPC ore deliveries and starter repair supply

- STATUS: CLOSED
- PRIORITY: 65
- TAGS: v0.19.0

## Scope

Research and design only. Establish a matched baseline and model the approved direction before proposing reserve sizes, rates, or delivery caps. Do not change shipped balance or gameplay. Player-owned mining orders, combat difficulty, and guaranteed rebuild parts are out of scope.

## Approved design direction

- Aim for at least one reachable public station near each starter area that normally stocks usable supplies for modest repairs and some common ores. Other stations can specialize or run dry. Ordinary restock is the starter-area backstop when mining and trade leave gaps, not an instant refill or unlimited supply.
- Public-station NPC miners mine a real asteroid for one ore per trip. Pick the most undersupplied local ore, account for incoming loads, cap planned cargo to demand, and preserve room for player sales. Do not launch an unnecessary trip.
- Recheck demand and capacity at hand-in. Unload only what fits and is needed. Offer surplus to a reachable public buyer with demand; otherwise retain it onboard and retry on a schedule while clear of the port. No dumping, deletion, or another mining trip while holding that surplus.
- On actual docking, NPC traders may abstractly exchange eligible surplus for undersupplied repair goods at roughly equal reference value. Cap the exchange and use randomness only among useful swaps. Do not export protected stock.
- NPC stock changes settle only on actual arrivals. Do not simulate visits in unloaded sectors. Preserve orders and cargo through freeze/thaw. Ordinary restock remains separate.

## Evidence and study

- Start from the [prior ore turnover study](../20261208-171337/TASK.md): its seed-6 cap arm kept room for a third player sale, but stranded the miner with 500 Water Ice. This is bounded evidence, not a balance result.
- Match Military and Pirate cases by seed and damage rule. Use a still-flyable starter with repeatable damage, no lost sections, and starting repair spares spent. Include an area without a needed local ore. Use Industrial as a repeat-ore-sales control.
- Derive the smallest useful basket of Hull Plates and Repair Kits from the damage fixture. Count success only when the full basket can be bought at one reachable public station. Compare baseline and modeled candidate for travel time, stock wait, actual quotes and affordability, ore availability by item, and room for repeat player sales. Report availability and affordability separately; raw ores do not substitute for usable repair supplies.
- Keep fixture seeds, damage, routes, time windows and prices attributable. Distinguish observed runs from modeled behavior. Show surplus handling, trade and ordinary restock separately when attributing any improvement.

## Done when

A reviewable report gives the matched baseline, candidate results and limits, and recommends measured reserve sizes, delivery caps and tuning ranges or explains why the evidence is insufficient. No implementation is authorized by this task.

## Outcome

Research complete. See the [comparative report](REPORT-930.html) and the [measurement handoff](MEASURE-929.md). Both matched starter pairs could buy the full basket at their starting docks; seed 42 had no mineable Water Ice in range. The staged Industrial control accepted all three loads and did not reproduce the prior capacity failure. The separate model shows trade, restock and retained-cargo counterexamples; it does not establish a recovery rate or a safe capacity limit.

No reserve size, delivery cap, or tuning range is recommended. Before tuning, measure one depleted repair route with matched active and thaw watches, then one real near-capacity three-trip ore route. These are unrun follow-ups, not implementation authorization.

Verified the arithmetic against the raw run logs and model arms, checked report citations, and inspected standalone Chromium renders at 1,440 and 320 CSS px with scripts disabled, no external requests and no horizontal overflow. Browser evidence is local to `probe-runs/research-930/`. No new game runs or balance changes.
