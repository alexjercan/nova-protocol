# Research and crafting balance reference page

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog

## User facts
- Owner wants a standalone research and crafting balance reference page
  (`research-crafting-balance.html`), not game code or base content changes.
- Composite and Carbon Fibre are distinct paid T2 nodes; Carbon Fibre is
  proposed if not authored. T3 Composites unlocks Expert packs and needs
  T2 Metallurgy, Steel and T2 Composite.
- T2 Metallurgy unlocks Advanced packs and needs Steel, Circuit and Panel,
  all reachable with Basic packs first, with no cycle.
- Basic station ore processing is native. Native stations craft through
  their tier; research adds recipes at lower-tier owned stations and to ship
  Craft. Undocked ships otherwise need research.
- All research costs packs; unknown quantities show TBD. Section components
  have explicit paid research.
- T1 PDC Ammo opens Twin PDC (leaf) and Pierce PDC independently. T2 Torpedo
  Bays and T2 Torpedoes; Torpedo ammo needs Bay, Steel, Nozzle, Mechanism,
  and Circuit via upstream sourcing.
- Proposed Salvage Recovery replaces the refit-credit bonus; scope and
  amount TBD. Former T4 to T6 merge into T3+ with branch depth kept.
- Ammo Time, Salvage Recovery, Line Speed and Storage III+ repeat without
  cap at rising pack cost; curve TBD.
- Follow-up: T1 has internal depth. Processing nodes first, then component
  and electronics nodes, then consumers; all subcolumns stay T1. Edges
  follow real recipe inputs; an unsupported requested edge is a proposed
  research prerequisite. The transitive path from ship processing to the
  Advanced pack gate is shown explicitly. Line Speed stays independent of
  ore processing.
- Follow-up (2026-12-06, #388): Ammo Time I requires PDC Ammo; this
  supersedes keeping Ammo Time independent of ore processing. Ammo Time I
  sits in a T1 subcolumn after PDC Ammo. Ammo Time II and III+ edges are
  unchanged.

## Agent findings
- Recipes on the page match `crates/nova_authoring/src/base_content/recipes.rs`.
- Authored component recipes (Frame, Panel, Mechanism, Nozzle, Circuit,
  Capacitor) are ship-only T1 with no native station; the page gates them
  with proposed research for ship Craft. Unconfirmed by the owner.
- Authored needs that differ from the page (Metallurgy needs Twin PDC,
  Torpedo Bays, Line Speed I; T3 Composites needs Armored and Freight hulls,
  Line Speed II; Torpedo Bays is authored T1) are marked proposed or dropped.
- Processing prerequisites also apply to Steel, Carbon fibre and Armor
  plate, so processing is upstream of Metallurgy through Steel too.

## Verification
- Headless Chromium 158 at 1920x1080 through DevTools protocol: no cycle
  (45 nodes, 71 edges); Metallurgy ancestors pay Basic packs only; each
  pack type used only downstream of its unlock; every node has packs;
  every edge points right; no overlaps; Line Speed I has no processing
  ancestor; both graphs scroll horizontally.
- #388 recheck, same setup: 72 edges all point right, no cycle, no
  overlaps; PDC ammo -> Ammo time I is a visible proposed edge into T1
  depth 2; Ammo Time II and III+ needs unchanged; no console errors.
- Composite and Carbon Fibre show T2 labels and open their Crafting items.
- Not checked: manual wheel scrolling, other viewport sizes.

## Baseline revision
- Basic ore processing is available to ships and stations without research.
  Basic pack crafting remains available to ships without research. There is
  no Basic Pack Automation node or ore-processing research branch.
- Paid component research remains. Truss Frames follows Structural Parts
  because a Truss Section takes two Frames.
- Headless Chromium at 1920x1080 verified the rendered Truss prerequisite,
  both baseline Craft details, valid left-to-right edges, pack gates and an
  ungated ship crafting path for all Basic pack inputs.

## Point Defence revision
- T1 Point Defence replaces the PDC Ammo node and unlocks both the Single
  PDC section and PDC round crafting. It does not gate use of existing
  turrets. Twin PDC still follows it and unlocks only the twin section.

## Speed revision
- Line Speed I, II and III+ are displayed as Craft Speed. The existing
  effects, costs and dependencies stay unchanged.
- Proposed Research Speed I (T1, Basic packs) leads to II (T2,
  Advanced packs, after T2 Metallurgy), then III+ (T3+, Expert packs,
  after T3 Composites). Only III+ repeats without a cap. Pack quantities,
  escalation and research time reduction are TBD.

## Pierce PDC revision
- Pierce PDC grants piercing ammunition capability. The Single PDC gets
  its pierce variant. The twin variant requires both Pierce PDC and Twin
  PDC, in either order. Twin PDC is not a prerequisite for Pierce PDC.
- The Research effects and Crafting section uses show this condition. The
  concept does not add a separate ammunition recipe.

## NPC Torpedo Bay availability
- Approved: NPC civilizations need at least T2 advancement to field
  Torpedo Bays. T2 makes the section eligible; it does not guarantee
  installation. Player research does not change NPC eligibility.
- This is a design decision. No NPC generation rule changed here.

## Torpedo branch revision
- Electronics is T1, payable with Basic packs, after Structural Parts
  and Gear Parts. These are progression gates, not recipe inputs.
  Electronics precedes T2 Metallurgy because Advanced packs need Circuit.
- T2 Metallurgy inherits Structural Parts through Electronics. T2
  Torpedo Bays requires Metallurgy. It inherits Steel, Electronics and
  both parts prerequisites through Metallurgy.
  It unlocks the Serpent and Lance bays and shared Torpedo ammunition;
  the standalone Torpedoes node is removed.
- T3 Torpedo Bays II follows Torpedo Bays and T3 Composites and unlocks
  the faster Dart bay. Costs for the revised nodes are TBD.

## Crafting section graph
- Crafting displays all 26 sections tracked by this reference as build
  outputs, with a SECTION marker. Selecting one shows its inputs and
  station placement unlock. Item uses and Research effects link to it.
- Browser check: Frame links to Truss Section, selecting it highlights
  the build edge, and its Research link returns to the section.

## Research graph cleanup
- Show only direct prerequisites that are not already inherited through
  another prerequisite. Removing redundant links does not change which
  research must be completed before any node.

## T1 Mining Beam and starter perk candidates
- The five baseline sections are Light Hull, Basic Thruster, Basic
  Controller, Docking Port and Cargo Intake. T1 Mining Beam research
  follows Electronics and unlocks new beam installation. Electronics
  covers Capacitor and inherits the Mechanism and Panel unlocks. Deep
  Mining follows Mining Beam. A fitted beam still works without the
  unlock. Research cost is TBD.
- Starter perk candidates, based on the six authored start roles in
  `crates/nova_authoring/src/base_content/start_roles.rs`:
  - Industrial: start with the Mining Beam unlock only, not its
    prerequisite research.
  - Scavenger: start with the Salvage Recovery I effect.
  - Transport: candidate, start with the Storage I effect.
  - Bounty Hunter: start with Point Defence research for PDC resupply.
  - Military: its fitted Torpedo Bay is the perk. No extra unlock or ammo.
  - Pirate: no added perk, for a harder start.
- Perks are design candidates, not game rules. Scavenger and Transport
  get only the level I effect, not its T2 prerequisites or later levels.

## Station and ship crafting access
- Stations can craft everything their tier permits plus any recipe the
  player can craft on the ship. Player research does not gate native
  station recipes. T1 stations can craft Medkits, Basic packs, all
  Mining Beam ingredients, Hull plates and Repair kits.
- T1 Hull Repair gates Hull plate and Repair kit crafting on the ship
  only. Medkits and Basic packs are available at both sites from the start.
- A starter-role unlock is an explicit exception for that unlock alone.
  Industrial can install the Mining Beam using parts made at a T1 station,
  but does not receive Electronics or any other prerequisite research.

## T3+ specialization
- Capital Hulls unlocks new structural section types. Capital Thrust
  already unlocks the capital thruster, and T3 Composites marks the first
  T3 research. Remove the Capital Drives and Capital Yards placeholders.
- Rail Focus reduces firing-ship recoil. Rail Battery shortens railgun
  reloads. Both follow Railgun; neither requires the other. The
  repeatable branches are unchanged.
- Approved design values: Rail Focus costs 15 Expert packs and 10 min
  for 25% less firing-ship recoil. Rail Battery costs 20 Expert packs
  and 15 min for 15% shorter railgun reloads before modifiers.
- Capital Hulls costs 25 Advanced and 25 Expert packs and 20 min. Its
  Capital Bulkhead has 50% more health and mass than an equal-size
  Reinforced Hull Section. It costs 2 Armor Plates, 2 Frames and
  3 Panels to build. No extra storage or thrust.

## Approved tuning values
- The balance reference is the numeric design record. All research nodes
  have pack counts, units and durations. Recipes have a station fee;
  recipes previously ship-only cost 2 cr per batch at a station.
- Repeatable research adds 5 units per level. Pack cost and total time
  scale with units. Time bonuses approach a floor; storage adds 5% of
  base capacity per repeat. Active stripping recovers a fraction of parts
  otherwise lost, never more than the original inputs.
- Approval is for the design values, not a claim that they shipped or
  that they were tuned through gameplay. No game code or content changed.

## Research band revision (2026-12-07)
- Owner: no station-tier unlock or upgrade. T2 Metallurgy and T3
  Composites mark the first nodes of research T2 and T3. They unlock
  Advanced and Expert research-pack crafting at every owned station,
  lower tiers too. The earlier "Grants Station T2/T3" notes were wrong.
- A station's tier comes from its advancement only: T2 from 0.25, T3
  from 0.5. Native NPC tiers and station recipe access do not depend on
  player milestones.
- Steel and Electronics are T1 research; T2 Metallurgy needs both
  directly. Armor Plate follows T2 Metallurgy, not Steel directly; Steel
  stays its recipe input. Armored Hulls needs Armor Plate only.
- Every other node of a band needs its marker, and a marker needs only
  lower bands. T3 Composites needs only Composite (T2).
- Page data check: 43 nodes, 51 edges, no band fault. Headless Chromium
  at 1920x1080: Steel in T1 feeds T2 Metallurgy; no console errors.

## Done when
- The page in this directory shows the rules above in the graph, node
  details and Crafting links, and the browser checks pass.
