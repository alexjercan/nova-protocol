# Study Industrial and combat starter progression

- STATUS: OPEN
- PRIORITY: 60
- TAGS: v0.19.0

## Scope

Research and design only. Compare routes from New Game to the first owned station and identify what makes early research feel expensive. Do not change balance, recipes, rewards, combat, or AI. The [starter-role review](../20261209-233619/TASK.md) compared authored roles without matched play; use it as context, not as evidence that the routes work.

## Decisions

- Industrial should be able to turn mining and crafting into an early research lead. A competent combat starter should be able to reach a first owned station through fights, salvage and jobs, paying for ammo and modest repairs without mandatory mining. Less research at station ownership is a valid result on the combat route.
- Treat the owner's roughly two-hour Heavy Railgun run as a reference, not a balance target. Establish whether repetitive gathering, crafting, stock waits or the research timer delays progress before suggesting a speed change.
- Use the linked [NPC ore and starter repair study](../20261214-134231/TASK.md) for stock and repair evidence. The target is a reachable public repair backstop for a still-flyable ship, not a rebuild guarantee. Public miners cut real local asteroids for one ore type per trip, choose by shortage after counting incoming loads, and leave room for player sales. Traders and ordinary restock cover gaps. Keep modeled changes separate from shipped behavior.
- Separate design follow-up: an owned-station Supply mining order should choose local ore by stock and production shortages, count incoming cargo and idle when no useful trip remains. Keep Nearest and specific-ore orders. This study does not implement the order.

## Verification

- Compare matched Military and Pirate starts with Industrial as a mining and repeat-sales comparison. Include a starter area missing a useful local ore. Record build, seeds, route rules, limits and deviations. Keep failed and unfinished runs; do not infer typical results from one seed.
- Track time and credits to first owned station, earnings by source, ammo and repair costs, research at purchase, and any mining, reloads or route failures. Allow mining on Industrial; report any required mining as a failure of the combat route under test.
- For a path that pursues Heavy Railgun, record elapsed time and split progress into active gathering and hauling, crafting and research on the critical path, travel and stock waits without counting overlaps twice. Report the research unlock separately from acquiring and fitting the weapon if the run reaches those steps.
- Reuse the repair study's matched basket of Hull Plates and Repair Kits after a repeatable, still-flyable damage case. Report whether one reachable public station can sell the whole basket, travel and stock wait, and the actual quote versus available credits. Keep stock availability separate from affordability.

## Done when

A report presents attributable baseline runs for both routes, states whether competent combat play can fund a station without mandatory mining, and explains the observed research bottleneck. Recommend the smallest measurable next experiment or explain why evidence is insufficient. No implementation is authorized.

## Disposition: OPEN after #936

[Report](REPORT-936.html) and [measurement handoff](MEASURE-935.md) record the bounded baseline. No route reached station ownership. The paid docked Delivery does not demonstrate a paid repeat combat route, and the neutralization stopped before bounty hand-in. The Industrial comparison has one real sale and no repeat sale. The live Heavy Railgun prefix separates first-pack crafting, research and pack starvation; the supplied model isolates the timer. Neither ranks the full live path's delays or observes a live unlock or fit.

First complete the seed-6 bounty return and hand-in with Pirate, then match Military and record net credits after ammo and repair. Follow it through to station ownership or an attributable stop before judging whether it can fund a station without mining. On the research arm, start with one complete live pack-supply cycle at Belquelpra, timing exclusive blockers before extending to unlock. No balance change follows from these runs.
