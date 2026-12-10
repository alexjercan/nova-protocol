# Simplify Jobs boards, hand-in actions, and Map links

- STATUS: OPEN
- PRIORITY: 90
- TAGS: v0.19.0

## User facts

- Use tables without a side detail panel throughout Jobs: Available, Assigned,
  and Goal. Keep the table header in Available and show headers in Assigned and
  Goal. Remove the Role label from Goal.
- Available: remove the Ship needs column. Keep Accept disabled when the ship
  is ineligible; its hover explains the refusal. Enabled Accept has no hover
  and does not repeat the reward shown in the table.
- Available discard: show `Discard 100 cr` on X hover. On first press, show
  `<-` then `X`, with confirming X under the original pointer so a second click
  at the same spot confirms. Preserve cancellation and charge only on confirm.
- Assigned and Goal: remove the Hand in column. Show a distinct celebratory
  completion action only when hand-in is ready, with the same treatment in both
  tables and no reward hover. Preserve existing claim eligibility and rewards.

## Upfront decisions

- Audit every current job kind against the starter ship roles. Bring the full
  list, the actual role fits, and naming options for owner review together.
  `Procure` to `Industry` and `Recover` to `Salvage` are suggestions, not
  approved names. Do not select or implement any rename without owner review.
- Validate the proposed row Map icon (`Show on map` on hover). It should open
  Map/Sectors and select the sector containing the job, not the job marker.
  Coordinate with Map task 20261208-115829. Resolve which rows have a usable
  destination and keep it distinct from the issuing or hand-in station.
- Decide how Assigned rows display `Hand in at` without a dedicated column.
  Review the proposal to use a station Map action in the completion slot until
  the objective is complete and the player is docked at the required station.
  Settle action wording, states, and celebratory treatment before implementation.

## Research for the naming review (#513)

| Current | Job objective and role fit | Candidate, not approved |
| --- | --- | --- |
| Procure | Bring goods to the posting station. Only Raw deliveries count for Industrial's goal; Procure also counts for Transport. | Delivery; Industry is narrower than the job. |
| Recover | Dock with a named wreck and retrieve its cargo. Counts for Scavenger and is common on Pirate boards. | Salvage; keep the wreck name in the title to distinguish it from general salvage or Strip. |
| Escort | Stay with a hauler until arrival. Counts for Military and Transport. | Escort |
| Distress | Dock with a stranded caller, with no goods required. Counts for Military. | Rescue |
| Neutralize | Disable or destroy a named hostile hull. Counts for Bounty Hunter. | Bounty |
| Supply | Bring requested items to a stranded caller. Counts for Transport and Military. | Supply |

Evidence: `crates/nova_gameplay/src/jobs.rs` (`JobType`, posting goods,
requirements); `crates/nova_authoring/src/base_content/start_roles.rs`
(start roles and job mixes); `crates/nova_scenario/src/objects/start_role.rs`
(goal filters). The Type column currently reads `JobType::name()`, also used
by scenario event filters. If approved, change display labels only; preserve
`JobType` variants, event kind strings, authored IDs, eligibility and rewards.

The naming review is complete. Local report: `/tmp/claude-1000/n646/report/index.html`.
It proposes Delivery, Salvage, Escort, Distress, Bounty, and Supply;
Recover is the alternative if Salvage should remain specific to Strip.
Transport's goal counts Escort, but its starting hull cannot accept it.
The report uses authored draw weights, not a census of generated boards.
The owner approved these display names. Implementation is queued; scenario
kind strings, durable IDs and save data must stay unchanged.

## Accepted interaction proof

The owner accepted `/tmp/claude-1000/n517/report/index.html`. The isolated
fixture verified different Map destinations for the job sector and hand-in
station, plus a disabled Accept refusal hover. Local commit `11fddb55b`
contains the UI change. The isolated fixture staged distinct destinations
that normal posting rules would not produce in that form. It proves link
routing, not that such an offer can occur. The `Cargo too small` refusal
hover was not captured. The approved display labels are not implemented yet.

## Follow-up: job balance after Research

Audit posted offers and starter goals against player research and faction.
Transport should not be pushed into Escort by a starter goal or forced
starter offer. Check mining access against Mining Beam research, bounty
access against PDC Turret research or a Pirate exception, and whether
Distress, Supply and Salvage should remain broadly available. Separate ore
deliveries from mining requirements and account for fitted equipment and
role grants in the proposal. Supply requests must not depend on items the
player cannot craft at that stage; audit recipe and station inputs as well.
Compare representative early-game boards before implementing new rules.

The owner approved the split in `/tmp/claude-1000/n660/report/index.html`:
check whether the player is capable of doing the job separately from whether
its requested goods are obtainable. This confirms the split, not the exact
research, fitted equipment, faction, stock or recipe rules for either check.

## Done when

- All three tables work without a detail panel. Disabled Accept has a reason;
  enabled Accept and ready completion actions do not repeat rewards on hover.
- Confirming discard needs no pointer movement, Back cancels without payment,
  and a confirmed discard charges once. Existing eligibility and rewards are
  unchanged.
- Approved job names, hand-in states, and Map links match the reviewed design.
  Show that a job destination selects its sector and that a hand-in station link
  points to the correct station when the destinations differ.
- Provide an HTML proof report with inspected isolated 1920x1080 game images
  and focused interaction checks. Do not use the owner's display.
