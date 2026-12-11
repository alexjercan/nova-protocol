# Balance public station capacity and ore turnover

- STATUS: CLOSED
- PRIORITY: 50
- TAGS: v0.19.0

## User facts

- A miner should have a useful market for full ore loads. Public stations should not stay clogged with ore from past sales.
- Compare larger capacity with turnover before choosing an economy change. Scheduled for v0.19.0, after the current queue. This task does not authorize a balance change yet.

## Agent findings

- `crates/nova_world_base/src/economy.rs` moves public market stock toward targets on thaw and drains unkept stock. Additions are limited by free hold mass. Audit active markets separately; thaw behavior alone does not prove a repeat-trip recovery rate.

## Delivery and verification

1. Trace public station hold sizing, target stock and ore bids, credits, active traffic and frozen recovery. Establish what limits a full starter-miner sale: room, cash, market demand or price.
2. Use a matched three-trip reference and compare capacity-only with capacity plus bounded ore turnover. Hold seed, ore, load size, route and elapsed play time constant. Record accepted mass, actual credits per trip, leftover ore, remaining station cash and free room. Distinguish active-station behavior from freeze/thaw.
3. Recommend the smallest useful change. Treat refinery conversion as a separate option; check where outputs go rather than replacing an ore glut with a parts glut. Leave owned storage and production unchanged.

## Follow-up candidates and guardrails

- Compare bounded public-station conversion as a turnover candidate: consume a large ore intake for a small useful output. Examples such as 900 Stone Ore for a few Medkits or roughly ten Plates illustrate the intended inefficiency, not approved recipes or ratios. Account for where outputs go and whether they eventually fill the hold again.
- Use longer play sessions to assess mining pace, income and local asteroid depletion before recommending a mining-rate change. Mining destroys asteroid geometry and consumes finite world resources; faster station turnover does not replenish them.
- Track the full-hold Craft queue refusal separately. Test whether enqueue actually releases held input mass, rather than counting reserved or future inputs as free space.

## Done when

A reviewable report identifies the first and repeat-trip limits, compares the matched cases, and recommends a specific balance change or no change. Record limits and review the recommendation before changing shipped defaults.

## Outcome

Research only; the owner accepted the report. No shipped value changed.
At seed 6, three matched full ore trips paid:

| Arm | Trip 1 | Trip 2 | Trip 3 |
| --- | --- | --- | --- |
| Reference | 350 cr | 175 cr | 0 cr, `NoRoom` |
| Cap, at current capacity | 350 cr | 175 cr | 175 cr |

In the cap arm the miner stayed docked with 500 Water Ice. Recommendation: test
a demand-aware sortie before any tuning. Slower mining is exploratory only.
