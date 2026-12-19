# Study Industrial and combat starter progression

- STATUS: CLOSED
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

## Disposition: closed with bounded evidence

[Report](REPORT-936.html) and [measurement handoff](MEASURE-935.md) record the baseline. The resumed #943 run proved one paid Pirate loop. No repeat combat income, station purchase, or live Heavy Railgun unlock or fit was observed. The Industrial comparison has one real sale and no repeat sale. The supplied model isolates the timer, not the full path's main delay.

- **Seed-6 Pirate:** After the first return missed capture, yaw and roll aligned the side collar and RCS matched the port. Normal Dock and JOB-1 hand-in at Garsol took 160.320 play s from departure to pay. Credits rose from 1,800 to 8,800: 6,950 bounty and 50 first-hand-in bonus. The Pirate fired 800 rounds and reloaded from cargo. Damage was 430 HP; no ammo purchase or repair. The station still quoted 82,952 cr. Military was not rerun in this follow-up.
- **Belquelpra:** The second pack again needed two Stone Ore and the market held one. The local miner carried 143 at refusal and reached 440 of 530, but never took a home Dock leg before the 420.008 play-s watch cap. Its site remained live, and it did not unload. No stock increase, player travel, second craft or second research spend. A longer unchanged docked watch is not proof of recovery.
- **Bounded trade follow-up:** Confirmed four Stone Ore aboard allied trader ALLY-1 at 38.040 km before undocking. The contact listed but normal lock refused because it was not in sensor sight; GOTO refused without a lock. Stopped 0.033 play s after the shortage, with no powered travel. First pack inputs cost 74 cr. No follow-up debit or stock change; credits held at 2,126 cr. Neither organic restock nor trade sourcing occurred, and no second craft or spend was observed. This tests that departure, not whether all normal approaches fail. See the [trade evidence](REPORT-936.html#evidence-943-trade).

Original #943 evidence is local at `probe-runs/research-943/`. The resumed drivers, bounds, raw wire, game logs, isolation traces and manifest are at `/tmp/claude-1000/nova-943-resume-03bc5b37d/`; see the [report evidence index](REPORT-936.html#evidence-943-resume). The owner accepted closure without a completed pack-supply recovery. No balance change follows.
