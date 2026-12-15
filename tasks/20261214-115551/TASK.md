# Design refurbishment and ownership of derelict ships and stations

- STATUS: OPEN
- PRIORITY: 90
- TAGS: v0.19.0

## Approved design decisions

- Natural derelicts and any unowned combat wreck may be refurbished, including a wreck neutralized by someone else. The attack retains its existing offence; claiming an eligible wreck adds none. No capture-credit requirement.
- A wreck remains unowned until real repair items bring it to the minimum functional fit. At that point it becomes owned and provides full service for its existing fit. Optional damage and missing sections remain for later normal refit.
- Refurbishment consumes items, not credits. Tune typical examples toward about 2% of equivalent asset value as a materials-value benchmark, not a fee or cap. Required work depends on actual damage and missing systems.
- Strip dismantles the hull into items, not a refurbishment payment or capture reward. After cancelling a partial strip, the wreck remains eligible; charge real materials for any required sections that were stripped and must be replaced. Do not respawn removed items or reset cargo, credits, or salvage state.

- Refurbishment requires an actual dock link to the wreck. No remote repair, port-install workaround, or extra explanation for an undockable wreck.

- Refurbishment does not cancel a job. Claiming a job target makes it permanent and prevents job cleanup from despawning it. Job completion and payment still require the original objective; claiming is not a substitute.

- Present Strip and Refurbish as alternatives in the same UI style. Show the complete list of required ingredients. One Refurbish action starts timed work, with ownership only on completion.
- Track the required items during work without adding lock or reservation copy. Cancel if the player loses the materials, undocks, or either hull is destroyed. No partial repair or debit on cancellation. At completion, revalidate and consume the items as part of the same operation as repair and claim.

- A refurbished station offers the same owner services as a bought station and counts as owned for progression. Preserve its existing cargo and credits; do not generate workers, supplies, or a public market.

- Weapons are optional for both ships and stations. Do not repair or replace them as a condition of ownership.

- Minimum fit: a working controller and enough thrust to fly for ships; a working controller and the hardware needed for normal owner services for stations. Derive required parts from the target's actual fit and damage. Do not repair optional sections.
- Release live and frozen workers to their original faction. Clear their former station assignment without transferring worker hulls or cargo to the player.

- Preserve in-progress work and remaining time across Save/Load when the same dock and materials remain valid. Resume without a repeated payment or claim. Use stable hull identities and revalidate the saved work; do not identify targets by name or runtime entity handle.

## Approved follow-up criteria (#855-#858)

- A claimed ship is an ordinary owned fleet ship, as a hull a Switch leaves: Follow/Hold, the normal owned controls, and Assign through the existing rules when an owned station exists. No hire expiry, fee or contract, and no parallel fleet. It needs a free fleet slot to start or finish.
- A claimed station is an ordinary owned station, named and serviced as a bought one, and counts for progression.
- Keep stable identities and references through Save/Load and freeze/thaw.
- A claimed job body loses its job chip and map job mark and presents as an owned hull. Its job keeps the original objective, reward and hand-in; no automatic completion or reward, and no despawn.
- Work time is proportional to the actual required material quantities: 3 game seconds per required item unit (`REFURBISHMENT_SECONDS_PER_UNIT` times the summed counts). A plan always debits at least one unit, so no baseline. Preview, live progress and saved remaining time use this one rule.
- Preserve atomic debit/repair/claim, cargo and credits, prior stripping, optional damage, cancellation, and no station workers, supplies or market grants.

## Design handoff

- [Interactive HTML design](refurbishment-design.html): worked ship and station plans, claim and refusal states, conservation rules, and candidate Jobs adoption, Save/Load, and freeze/thaw rules.
- Offline Chromium verified both flows at 1440 px and 360 px, with an additional overflow check at 320 px. This is mock evidence, not game validation.
- Owner approved the design. Implementation is deferred within v0.19.0 and requires a separate start request. Keep this Tatr task open.
