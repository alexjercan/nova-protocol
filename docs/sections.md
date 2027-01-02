# Spaceship sections and integrity

> To add a new section kind, follow the guide
> [Add a ship section](guide-add-section.md).

Ships are assembled from modular **sections**. Each section is a child entity of
the ship root with its own collider, mass, and health, and contributes one
behavior (structure, thrust, steering, guns). The **integrity** system tracks
how sections connect and handles damage, disabling, and cascading destruction.

## Sections (`nova_ship::sections`)

A section is a `SectionConfig { base: BaseSectionConfig, kind: SectionKind }`.
`BaseSectionConfig` is shared by all kinds: `id`, `name`, `description`,
`health`, a required `density`, optional salvage overrides, optional `destroy_sound`, optional
`collider`, structural `link_points`, `hide_in_editor`, and `damage_effects` -
the authored list of looks this section wears as it is damaged (see [Damage is
two readings](#damage-is-two-readings)).

`GameRecipes` owns assembly inputs. A `RecipeDesign` with a `Section` output
names the prototype, takes positive counts of priced parts, and has no
`duration_secs`. A section without a recipe has no station build or recipe
salvage. Base rows live in `crates/nova_authoring/src/base_content/sections/recipes.rs`.

A section can override the world's `default_strip_yield` with `strip_yield` in
`(0, 1]`. An optional `strip_keep` sets a one-unit minimum for one assembly
input before the health share is applied. Lint and load reject an unknown
kept item, a kept item outside the assembly inputs, a kept item on a section
without assembly, or a full strip worth at least the input cost.

A destroyed section drops no canister. Its `section_strip_parts_at` at full health,
`floor(strip_yield * count)` of each part and at least one unit of the
`strip_keep` part, go into the `ShipSalvage` pool
(`nova_gameplay::inventory`) of its ship. The frozen ship saves that pool.
Clearing a severed wreck fragment produces no salvage. A ship pays out its
whole pool in three cases. A destroyed ship root drops its cargo, its pool, and for a station its
`StationStorage`, in one drop. A neutralized AI ship (not a station) with a
section standing drops its pool once, off its top, and gets
`SalvageReleasedMarker`; an Enemy one with no live docking port also
surrenders its whole cargo into that drop (`release_salvage`), and a port lost
later surrenders the cargo then. A hull neutralized with no section standing
is mid-kill and pays only in its destruction drop. The emptied hold and the
saved marker keep a Load from paying twice. Sections lost after that wait in
the pool for the destruction or the strip. A whole-hull
strip puts the pool in the stripping cargo with the berth's parts
(`plan_strip_step`). A ship's drops share one budget of
`SHIP_DROP_MAX_CANISTERS` (3): the pool counts the canisters each neutralize
drop packed, saved with it, and the next drop gets what is left, at least one
(`ShipSalvage::canister_budget`), so a ship drops at most 3 canisters, or 4
when a heavy surrender spent the budget before the kill.
`CargoCanister::pack_wreck` packs one drop into mixed canisters of whole items
in item id order: up to `CARGO_CANISTER_MAX_MASS_G` (1,000 kg) each while that
fits the budget, else exactly the budget's count, sharing the mass, each
possibly over the cap. The drop
is a `MinedOreDrop` that the mining ejector drains one canister at a time from
one birth point, so the canisters leave in a short line, and it freezes, thaws
and saves like mined ore (`nova_scenario/src/wreck_cargo.rs`).

### Lost sections and the rebuild

The section spawn of an authored ship inserts `ShipDesignSections`
(`design_sections.rs`) on the root: every design section with its pose and
patched config, live or not. A lost section is a design section with no live
child of that id.

The Hull pane assigns section codes (`PDC-1`). `ShipSectionCodes` in
`nova_ship` holds one per design section id on the hull root, live or lost.
A code holds while its section is lost, after a rebuild and after another
section leaves the design. A section with no code takes the lowest free index
of its class. A save keeps existing maps by hull and section id, including
on an inactive hull. Load restores them before the Hull pane labels child
sections. A fresh hull with no held map still codes its design in id order;
a root with no design codes its live sections. Ordinary sector retirement
and thaw still discard held maps.

A job row shows its section's current code. Repair jobs and SOS calls keep
the label they recorded for events and reports. After a sector thaw and
recode, that recorded label can name a different badge. Jobs and SOS still
act by section id.

`remember_lost_section_binding` copies a lost section's live input binding
into the root's `input_mapping` before it despawns, so a rebind the player made
survives the loss and a save.

A thruster with no `SpaceshipThrusterInputBinding` fires on the Thruster:
`manual_burn_system` (`nova_ship/src/flight/manual.rs`) balances only thrusters
without one. The Hull pane's control row shows the `main_drive` keys from
`InputBindings` as keycaps (`HullSectionView::binding_chips`). Rebind gives the thruster
its own key or pad button, which fires it alone and takes it off the balance;
reserved flight sources, keys and pad buttons alike, are refused. Backspace
while rebinding a thruster removes the component (`apply_hull_rebind`), and
`on_thruster_input_binding_removed` despawns its action and zeroes its
throttle. The save reads live components (`live_input_mapping`), so a load
keeps an own key, and keeps the Thruster for a thruster with none.
The autopilot still flies every thruster.

`apply_hull_rebind` captures a key or mouse button first
(`InputSources::captured_desk`), else a pad button (`captured_pad`), and
`captured_binds` replaces only the half of that device: a key keeps the pad
half, a pad button keeps the key. Every common pad button but Right Trigger 2
(the guns' trigger, which sections may share) belongs to a Flight or Always
action and is refused.

The Hull pane draws each lost section as a dark, see-through block at its design pose
(`nova_interface/src/hull/scene.rs`). Picking one shows its head, and
`hull_input` eases the orbit pivot onto its design pose at the same radius,
as for a live pick: `HullOrbit::centered_on` holds the pick as a
`HullPickType`, a lost one by its design section id. The Rebuild offer
(`nova_interface/src/hull/rebuild.rs`) shows only while the ship is docked
with a living station, the `StationSiteType::Docked` site. Undocked or
docked at a derelict, there is no offer and no part is planned. A
controlled owned station has no site of its own for Rebuild, only for Refit.

The block is Rebuild, then the recipe card with the price. It plans the
rebuild by `plan_section_rebuild` (`nova_gameplay::inventory`) over
`lost_section_facts` (`design_sections.rs`): the section must be lost, and
`rebuild_anchored` must find a live mate for its sockets. A lost section whose
prototype is not in the station's `StationBuilds` (read through
`StationPartner.builds`) is refused before payment, knowledge rather than
materials. Parts in cargo that no repair job holds back go first, the rest are
bought at ask, refused when the station lacks stock or the ship lacks credits.
A confirmed rebuild moves parts and credits (cause `Rebuild` on both parties),
pushes `ShipInventoryReport::Rebuilt` (`OnRebuilt`), and triggers
`SectionRebuildRequest` at once.

Repair and Rebuild presses join one ordered stream of
`SectionRecoveryCommand`s (`nova_interface/src/hull/recovery.rs`).
`apply_hull_recovery_commands` applies them in write order and flushes each
press before the next, so a Repair and a Rebuild in one frame see each
other's claims in press order. A Rebuild refused only for missing parts plans
the craft of what the job's claim and the station's stock do not cover
(`CardPlanner::rebuild_parts_plan`). When it plans, the press takes the craft
inputs and fees, queues the steps with the section id as their top steps' job
label (`CraftQueueStep::job`) and pushes a `RepairWorkType::Rebuild` job. When
it refuses, nothing changes and the deny cue plays. Nothing at the station is
reserved. `rebuild_pending_sections`
(`nova_ship/src/sections/station_rebuild.rs`, `SpaceshipSectionPlugin`, in
`Update` after `RepairJobSystems` and `CraftJobSystems`) checks the rebuild
jobs every frame in press order: dock at a living station, build list, lost section,
mount, and payment from the job's held claim and the live station stock. The
first that passes rebuilds as a press does; its labels clear, so crafts left
in the queue feed the cargo. The others wait. The press, the Rebuild card and
this executor plan and pay through one resolver, `RebuildSite`; the Hull pane
applies presses before it and lost-section Removes after it.

Any refusal of `RebuildSite`'s plan but short parts disables Rebuild with
its cause in the tooltip (`rebuild_refusal`): short credits as `Not enough
credits` with have and need, no live mate as `No mount`. Short parts keep
Rebuild ready when their craft plans, as the press starts a job; a craft that
cannot plan disables it with its own cause. The planner checks parts before
credits, so the job also waits for the price. The price at the left of Rebuild
is red when only credits are short, and `-` for any other refusal; a short part
tile is yellow or red. A part the station does not build has no Rebuild. While
the section's Rebuild job is pending, the card hides Rebuild and its Craft and Raw
blocks, and each part counts only the job's claim: its held units and the
queued output it relies on (`CardPlanner::job_queued`), never the station's
stock. A part the claim leaves short is red with its missing count.

`rebuild_design_section` (`nova_scenario`) observes the request and spawns
the section again at full health through the same per-section spawn the ship
was built with. An answered SOS rescue raises the same request.

### Repair jobs

`ShipRepairJobs` (`nova_ship/src/sections/repair_jobs.rs`) sits on a ship root
and holds its jobs in press order, at most one per section. A plate job
repairs a section the ship still has; a rebuild job waits for a station
rebuild of a lost one (see above). Each job claims its parts in press order
(`claim_parts`): held units, then its own labeled craft output, then any
other step's unowed output. `free_hold` is the cargo less every held claim.
`advance_ship_repair_jobs` (`RepairJobSystems`, `Update`) runs plate jobs on
`Time<Virtual>`, so whatever
stops it, such as the pause menu, holds every job. A plate job
(`RepairWorkType::Plates`) is started by the Hull pane's repair against the
plates no other job has queued, spends nothing at the start, and at the end of
each `PLATE_REPAIR_SECS` interval fits one plate by `plan_plate_step`: one
plate leaves the cargo, `HULL_PLATE_HEALTH` is added. It stops when the section
is destroyed or disabled, full, or the cargo has no plate. Every end writes one
`RepairJobEnded` and, for a plate job that fitted a
plate, one `ShipInventoryReport::Repaired` naming every plate (`OnRepaired`).
Hull > Sections reads the selected section's job from `ShipRepairJobs`.
A live section matches by entity; a lost section matches by design id, even
when undocked. The repair bar reads `RepairJob::progress` and `remaining_secs`;
a pending Rebuild has no timer. The craft panels read only `ShipCraftQueue`,
including the craft steps a Rebuild queued.

The selected section's Cancel action sends `RepairJobCancelRequest`. Fitted
plates stay fitted. A cancelled rebuild job (`plan_rebuild_cancel`, shared with a lost-section
Remove) ranks its own steps last in `claim_parts`; a labeled
group another job claims is relabeled to it, and the rest leave the queue
with their held inputs back in the cargo, never their fees. A world
save keeps each job as a `SavedRepairJob` on the ship's frozen state: its
code, the section by design id (never an `Entity`) and its work: a plate
job's plates and elapsed time, or `Rebuild`. A craft step keeps its job
label. A
Load restores it on the thawed sections. A save is refused when a job names
a section the design lacks, a plate job one that is lost, a rebuild job one
that is kept, a craft label no rebuild job of the ship, or a work kind this
build does not have. The job fields are required; a v0.18.0
save is refused at its schema tag before they are read. The HUD speed
chip (`nova_hud/src/flight_status.rs`, `pick_ship_job` in
`nova_hud/src/ship_jobs.rs`) shows the first plate job in flight as an icon in a
progress ring, with `+n` for the other plate jobs.

### SOS rescue

The Hull pane offers an SOS call (`nova_interface/src/hull/rescue.rs`) to an
undocked player of a generated world, New Game's or a scenario's, with no
`StationBerth` that `rescue_quote` finds
stranded: no working thruster, flight computer or free docking port
(`stranded_reasons`, `nova_gameplay/src/rescue.rs`). A ship that lost only
its guns flies and docks, so neutralized is no reason. A hull whose design
carries no thruster, as a station's, never flies, so no drive strands it. The quote plans the
rebuild chain `rescue_rebuild_chain` finds: the shortest chain of lost
sections to each of a docking port, a thruster and a flight computer the ship
lacks. A reason the chain does not reach is `unfixed`: the only such section
is live but `SectionInactiveMarker`. A player ship gets that marker only from
a derelict design or a frozen inactive flag; integrity destroys a depleted
section and severs a cut-off one into a wreck, so both are lost and the
chain reaches them. Call SOS is tagged `NO FIX` for an unfixed quote,
because the rescue rebuilds only lost sections and must not dock a ship that
still cannot fly. Otherwise the click asks `find_rescue_station`
(`nova_world_base/src/rescue.rs`) for the nearest living station whose
civilization is not Enemy to the player (with none, Call SOS is tagged
`NO STATION` until the block leaves the offer), and inserts a `ShipRescueCall`
(`nova_ship/src/sections/rescue_call.rs`) naming it and the chain.
`rescue_offer` is the one rule for the offer: a generated world, no call, no
berth and a `rescue_quote`. By the same rule, `show_call_sos_objective`
sets `CallSosObjective` (`nova_hud/src/hud_notice.rs`): one HUD notice at the
bottom of the screen names the interface key, and
`toggle_interface` (`nova_interface/src/pane.rs`) then opens the Hull pane.
It is not a `GameObjectives` entry and places no call. It
clears while a call runs and once the ship docks, berths or is no longer
stranded.
`advance_ship_rescue_call` (`RescueSystems`) runs it for `RESCUE_SECS` on
`Time<Virtual>`; `RescueCallCancelRequest` ends it for free, and
`end_rescue_call_on_dock` ends it as `Docked` when the ship docks anywhere.
When it is due, `answer_rescue_calls` (after `RescueSystems` and
`RepairJobSystems`, as both take from the cargo) first
asks whether the station would still admit the ship: alive, its
civilization's effective relation not Enemy (a provocation counts), and, while
it is in play, `DockAdmission::turns_away` false. A refusal (`Refused`) takes
nothing. Then it takes the bill `plan_rescue_bill` prices for the chain
sections still lost (the `RESCUE_FEE_CR` fee plus each recipe, cargo parts
first, the rest at reference ask, credits floored at zero): the cargo parts,
then one `CreditChangeCauseType::Rescue` change. In the same exclusive step it ends the
pending rebuild job of each such section, with no report, and clears that
job's labels, so its crafts stay queued as plain crafts; other jobs and
labels stay. The bill was planned from the free cargo, so the parts the ended
job held stay in the cargo. It rebuilds those sections
through `SectionRebuildRequest`, each with a `Rebuilt` report of its cargo
parts and its share of the charge after the fee, moves the player to the
station's spawn point at rest with the chase camera (`shift_chase_cameras`),
puts each undocked fleet escort at a clear slot on its `AIFollow::side`, and
inserts `StationBerth` (`Rescue { frames_left }`). Every end writes one
`RescueCallEnded`. The save keeps a running call on the ship's frozen state.
The save also records a pending berth and its remaining rescue frames in
`SavedControls`; Load restores the pending berth rather than treating
it as a completed dock. See [Save and Load continuity](save-continuity.md).

### Craft queue

A `.nova` recipe projects to a `RecipeDesign` (in
`nova_gameplay/src/crafting.rs`), merged into `GameRecipes` by id and linted
against the merged item catalog by `item_pack_faults`
(`nova_assets/src/items.rs`), which refuses the pack that owns a broken
recipe, the pack that last priced an item until a recipe pays, and the pack
of a second recipe for an output another recipe makes
(`recipe_output_faults`). Research unlocks both item and section recipes.
A recipe with no unlocker is available at the start; otherwise any one
completed unlocker makes it available. The Craft list
(`nova_interface/src/craft.rs`) lists only recipes that can run where the
ship is. It queues a chain: `apply_craft_start_commands` plans it by `plan_craft`
against the live stocks (the cargo less what repair jobs hold back, the
docked station's Storage, the cargo of a docked station the player owns, own
ships docked with it, then the docked market at its quote), takes every
input out at Craft, pays for bought inputs to the docked partner, and
pushes the steps onto the `ShipCraftQueue`
(`nova_ship/src/sections/craft_job.rs`) on the ship root. An input no stock
covers is made by the one recipe that outputs it where the ship is
(`RecipeDesign::mode_at`: `Ship` mode first, docked too, for a recipe in
`ship_recipes`, the ones no node opens and the ones a node the player
holds opens; else `Station` mode where `RecipeDesign::runs_at` passes,
using the docked station's own research read through
`CraftStationAt::new` with no grant. The player's `PlayerResearch` adds no
recipe here, even at a station the player owns: only owned-station
Production (`make_fault` and the Production rows) passes it as the grant. Each step keeps its `CraftModeType`; a
queued `Ship` step runs on even when its recipe leaves `ship_recipes`, after
a Load too, because the research opened it at Craft, while a `Station` step
of a recipe the player now holds still waits for a station), one step per recipe in the chain, child steps
first; the queue holds any number of steps. Each step keeps
`CraftQueueStep::terms`, the per-batch inputs and output the plan read from
the recipe at Craft. Every batch of that step takes and pays those terms,
also after content changes the recipe; a new step takes the current recipe.
The batch duration is always the recipe's current one.
`advance_ship_craft_queues` (`CraftJobSystems`, after
`RepairJobSystems`, `Update`) runs only the front step on `Time<Virtual>`,
so the pause menu holds it. `CraftSpeed` reads the player's held research
in either mode. It compounds `CraftTime` with `AmmoTime` only for Ammo outputs.
A batch saves `elapsed_secs` as unmodified recipe seconds of work. Research
changes the rate of future work, not the work already done. The view converts
the remaining work with the current scale. `settle_player_research` runs after
the craft tick, so a completion changes the rate from the next tick.
Owned-station Production uses the same calculation with the union of station
and player research and still compares its banked game seconds with the current
duration. A step turns its held inputs into output per
batch; the output gives each step it feeds (`CraftQueueStep::feeds`) the
units it owes, the earliest queued first, and the rest enters the cargo. A
batch whose output does not fit waits at its end. A `Station` step waits
while the ship has no dock at a living station that crafts its recipe
(`CraftStations::site`); a Load thaws the ship before it rebuilds the
dock, so a waiting step resumes. The step the player asked for writes one
`CraftJobEnded`; `CraftJobCancelRequest` names a top step, removes it and
every step that feeds it, keeps finished batches and refunds the items they
hold. The queue is saved as is on
the ship's frozen state; a save is refused when its queue fails
`ShipCraftQueue::faults` (`check_saved_jobs`). Every hull runs its queue,
ship or station: its craft site (`CraftStations::site`) is the station it is
docked at, or the hull itself while it is a station. A Switch moves no queue:
each hull keeps its own.

### Adding a section

The catalogue lists each part that is not `hide_in_editor`. A host that
carries a `GalleryListing` (the Hull pane; the editor's gallery carries none)
also shows one Available chip after the filter box
(`GalleryState.available_only`, `GalleryAction::Available`,
`catalog::browsable`'s `available_only` argument): lit, it keeps only the
listed parts that are ready (`GalleryEntry::ready`: placeable and paid
for) and resets the selection to the first
tile; a second click brings every listed part back, and `Open`/`Browse` turn
it off, while the Hull pane's toggle and Catalogue button resume the last
browse (`GalleryState::resumed`) with the chip, category, filter and page as
they were; the count reads `N of M parts` whenever the chip or the filter
narrows the grid. The header draws its own Close only when
`GalleryHost.close_verb` is set (the editor); under the Tab interface Esc and
the toggle key close it, and the top bar's Close closes the interface. The
hint row is key chips with one verb each, keyed by `GalleryHost.close_keys`,
which `manage_ship_gallery` rewrites from the live binding. The wheel over
the grid (`GalleryGrid`'s `Hovered`) pages it (`page_gallery_by_wheel`). A part
whose recipe the player's cargo and the station's stock together cannot carry
(`plan_recipe_payment` finds a missing part), has `placeable: false`: its
tile text, border and focus card title are muted, a theme surface veil greys
its 3D preview, it has no `tile` line, Place on its card is disabled with the
`note` as its tooltip (`PARTS` for a missing part), the tile
itself carries that same `note` as its hover tooltip, and Enter and Q do not
take it. Credits do not mute: a part the ship cannot pay for keeps its full
ink with the credits it needs (`400 cr`) on its tile and as its note, both in
Danger (`GalleryEntry.short`), and Place on its card is disabled
(`VerbGate::Disabled`), so Enter and Q do not take it either
(`GalleryEntry::ready`). A section the player's research opens that
`GameSections` lacks panics when the Hull Catalogue opens; the research tree
lint refuses it first. Every tile's label
strip is a fixed height (`LABEL_H`): the name sits left on one clipped line,
with the `GalleryEntry.tile` line (a price, or the credits a short ship
needs, such as `300 cr`) right-aligned beside it when the part has one, and the category sits
alone on the line below. A placeable `GalleryEntry` carries a short `tile`
line, its price (`180 cr`) or the credits it needs, and the same as the
focus card's `note`. Its `recipe` packs one `GalleryRecipeItem`
row per item, with no gap, at the top of the card's clipping details: the
item's icon, a quantity cell reading `covered/count` (covered is held plus
bought, e.g. `1/2`, Danger-coloured when the item is short and Primary
otherwise), the item's name, and, only when something was bought, a right
cell with the bought items' total cost (`GalleryRecipeSupply::total_cr`,
e.g. `40 cr`).
`GalleryRecipeItem::supply` is a `GalleryRecipeSupply` that splits the count
into held, bought and short, with the item's ask, the price
`plan_recipe_payment` charges per `ItemPrice::buy_cr` for the bought
share; its `new` panics when the
split does not sum to the count. Its tooltip, pointer-only and shown only for
an item the station sells, lines up `Required N`, then only the sources that
apply: `From cargo N`, `Bought N at <ask> cr, <total> cr`, and
`Missing N` (a short part is not placeable but its row stays at full alpha).
`supply: None` is a part the station does not sell: the row is muted, with
the plain required count, no price and no tooltip. The split is
pointer-only; a keyboard user reads the quantity and total cells and the
note's tag word. Place on the focus
card puts a part in hand (`HeldPart`, shared with the editor).
While a part is in hand, the placement ghost
(`nova_interface/src/hull/ghost.rs`) casts the pointer's ray into the Hull
view, takes the nearest block it enters
(`pick_hull_block`), and snaps to the target of that section nearest the hit
(`nearest_link_point` over `ghost_targets`). A target is a free socket whose
outward lane leaves the ship without entering another block and where
`section_add_clear` finds the part clear, so a section inside the hull or a
socket a part covers is never a target, and a block with none shows no ghost.
`free_link_points` (`section_add.rs`) is every socket no design section mates,
live or lost, so a lost section's socket stays reserved for its rebuild. No
content marks an attachment point; every hull, base, generated or modded, has
them. `section_add_pose` places the part by the player's `MountPose`
(`HullRuntime::mount`) through `MountPose::snap`: the mating socket is
`MountPose::source` steps on from the part's `natural_link_point` (the socket
facing most nearly opposite) and the roll is `MountPose::roll` quarter turns
(`snap_placement`), using `link_point_pose`. The editor's `snap.rs` solver
and `PlacementPose` use the same `MountPose`, so R (`hull_part_roll`) and F
(`hull_part_socket`) step it alike; in the Hull pane those actions follow the
tilt keys and act only while a part is in hand, and the pose resets when the
part in hand changes. Targets are chosen at the default pose, so a step never
moves the ghost to another point. It refuses an occupied point and a part
with no socket. `section_add_clear` adds the refusal for a collider overlap
with a design section it does not mate (`section_colliders_overlap`), and
`section_add_fit` adds a post-build fault the add makes (`add_build_fault`:
the generator's post-build checks through `refit_build_fault`: one socket
graph, clear exit lanes (`placement_blocks_an_exit`) and the thrust floor
(`ShipMeasure::of_working`, `ship_measure.rs`, shared with
`nova_world_base::ship_layout`; a collapse-disabled drive pushes nothing, and
the flight computer count binds authored hulls and the generator only)) and
refuses `Obstructed` when the part's collider overlaps a
collider outside the ship. It also refuses `Berth` when the add leaves a
docking port that cannot hold `largest_visitor` (`add_blocks_a_berth`), the
largest hull any civilization sends: the part stands in a port's corridor, or
an added port faces into its own hull or blocks another port either way, by
the station layout's `PortIntoOwnHull` and `BlockedPort` rules
(`DesignPort`). One rule judges every hull, ship or station: a hired escort,
a switched hull or a worker of any band may dock at any hull. A port mounted
as drawn faces along the hull, so on a small hull only a mount facing out
fits; an AI ship sent to a port along the hull waited off the station for
good. A ship kept off every free pair logs the wait once
(`autopilot_system`). The Hull pane passes the docked station's
(`StationSite::partner_colliders`: the direct child sections of the partner
root and of every other ship docked to it, such as its parked hulls, in
ship-root space, within `PARTNER_REACH_MARGIN` cells of the ship's reach),
and `sync_hull_station_blocks` draws the same boxes as dim outlines in the
Hull view, not selectable. The ghost block
shows at the pose with a Nominal outline for a valid add and a Danger outline
for a refusal, and its callout beside the pointer shows the price, or the
refusal's tag word (`add_refusal_tag`: `TAKEN`, `BLOCKED`, `OVERLAP`,
`BERTH`, ...).
The Placing block gives the parts the cargo gives and the parts bought at the
station's ask (`RecipePayment`): the click buys exactly those, so it is the
quick buy. A click with a valid ghost raises
`SectionAddCommand`; a click with a refused ghost buzzes and changes nothing. A click on a section badge commits the same way (`commit_placement`),
since the badge stops the click. The part stays in hand for the next add. With
no part in hand, a click on a block selects its section. While a part is in
hand, the Hull panel shows the Placing block (`hull/held.rs`) in place of the
selection: the part's icon and name, its price (the aimed placement's
`RecipePayment`, else `plan_recipe_payment` of its recipe), the socket and
roll of `HullRuntime::mount`; Delete is hidden.
Q over empty space or Esc (`close_surface_from_menu_keys`, before it closes
anything) puts the part away, and the footer names `Q/Esc Put away`.
`plan_section_add` checks the gate, the fit, the binding and the payment (`plan_recipe_payment`,
the full recipe). The new section's binding is `added_section_binds`: the
first live bound section of its class by id lends its binding; with none, a
weapon takes an empty binding for Rebind, a thruster none (it fires on the
Thruster), and a mining emitter its `section_default_bindings`: the first of
`MINING_KEYS` no emitter holds (the ship's first emitter the pad trigger too),
refused when all are held. Its id is `added_section_id`: the greatest
id of its class plus `+`, so it sorts last and takes the next code without
moving another. A confirmed add moves parts and credits (cause `Add`), pushes
`ShipInventoryReport::Added` (`OnAdded`), and triggers `SectionAddRequest`;
`add_design_section` (`nova_scenario/src/objects/spaceship.rs`) makes the
design inline with the section appended, writes the binding into the player's
`input_mapping`, grows the root's pinned health by the part's pool, and spawns
the section at full health. `reselect_placed_section` selects the new section
once it is live, and `hull_input` eases the orbit pivot onto it at the same
radius. `hull_input` consumes a selection only when the section is in the pane
list, because an added section is selected before `HullSections` lists it.
The Hull side panel scrolls under the wheel while hovered
(`scroll_hull_panel`), and the camera zoom yields to it. The pane footer names
only the keys that apply now (`show_pane_input_hints`).

### Deleting a section

While docked to a living station or controlling an owned, living station,
the Hull pane's `hull_delete` key (Delete) and the panel's Remove button
raise `SectionDeleteCommand` for the selected live section
(`nova_interface/src/hull/delete.rs`).
`ResolvedSite::plan_delete` refuses, in order: no site, a site with no
Refit, a port holding a dock, a new socket fault found by
`remove_build_fault`, and too little cargo room for the parts. Remove can
leave the hull unarmed, without attitude control, or underpowered. It does
not run Place's thrust-floor or blocked-exit checks.
`StationSite` reads the controlled ship's dock from `DockedShip`, or the
controlled station's visitor docks from `StationDocks`. Both read the
actual port from each `DockingConnection`. The kept berth is not a dock.
The parts are the strip rule's: `plan_section_yield` at the section's health
share. `plan_hull_delete` is the one rule the button and the act share. A confirmed delete puts them in the cargo, pushes
`ShipInventoryReport::Stripped` with the player ship's own id as `hull`
(`OnStripped`), clears the selection and triggers `SectionRemoveRequest`.
`remove_design_section` (`nova_scenario/src/objects/spaceship.rs`) makes the
design inline without the section and drops its `input_mapping` entry
(`remember_lost_section_binding` keeps no binding for an id the design no
longer holds), then triggers `SectionStripRequest` with cause `Refit`.
The strip prunes the section's mates, lowers the root's pinned health by its
pool and despawns it. At despawn `rebase_defeat_for_refit` clears the combat
history stamp for each last working capability voluntarily removed. If the
removal leaves no working weapon and no working thruster, both stamps go, so
the kind that combat damage took earlier does not cause a defeat. Inactive spares do not restore these stamps; working
replacements do. Combat damage, existing defeat, and salvage do not rebase
this history. Freeze and thaw keep the same combat history fields.
`reclad_round_removal` (`shell_skin.rs`) observes the same request and
re-clads only the cells round the hole. No credits move. The per-frame
`update_hull_delete_verdict` caches what a delete of the selection gives
back or the refusal (`HullRuntime::delete_verdict`), with or without a Refit
dock. A `SectionDeleteRefusal` holds the Delete's `VerbGate` from
`delete_gate`, the tooltip's words for the cause, the parts from the same
`StripTarget::parts` call at the same health share as an allowed delete and,
for a split, the sections that would lose the dock: every piece of
`RefitBuildFaultType::Disconnected { pieces }` but the one holding the docked
port, or none at a station refitting itself, which has no single dock anchor.
For a live section, away from a Refit site the gate is `Hidden` and the
Remove block hides with it; a lost section's Remove has its own gate below.
Otherwise the block has no head and ends in **Remove**, a Danger control, on
its own row. A recipe card above it (`hull::panel`) takes the
section's code in and gives the parts back out as `xN` tiles, whether or not
the removal can go; with no part back there is no card. A refused **Remove**
is disabled, and only its tooltip names the cause: `Docked port`,
`Splits ship`, `Sockets`, or, for full cargo,
`Cargo: <free> free / <need>`. On a split the Hull view outlines the severed
sections with the refused ghost's Danger material (`update_hull_blocks`) and
fills them with a translucent Danger fill (`sync_hull_target_face`, the
block fill's only writer, which restores the health-tone fill when the verdict
clears; `HullRuntime::delete_severed`). The Delete key on a refused delete
changes nothing.

### Removing a lost section

A picked lost section has the same Remove button, docked or not, with no parts
card and no `hull_delete` key. A run whose interface hides Refit shows none:
that is every void world, because Refit is a generated-world feature.
The button raises `LostSectionRemoveCommand`.
`lost_section_remove_refusal` (`nova_ship/src/sections/design_sections.rs`) is
the one rule the button and the act share. It refuses, in order: a pending SOS
call whose chain names the section (`SOS rebuilds it`); a section that is the
only way a rebuild reaches another lost one (`Holds a lost mount`); the
design's last thruster (`Last thruster`), because `driveless_design` would
then clear the stranded reason; and, for a thruster, flight computer or
docking port with no working live one, the last lost one a rebuild can restore
(`Last thruster`, `Last controller`, `Last docking port`); last, a pending
rebuild job of the section whose cancel `plan_rebuild_cancel` refuses, its
refund too heavy for the cargo (`RebuildRefund`, tooltip `Cargo: 2 kg free /
4 kg` as a live Remove's). The button's gate and `apply_hull_lost_remove_commands`
each plan that cancel from the state of their own frame, so a press after the
cargo filled is refused at the apply and changes nothing.

A confirmed removal queues no report. `LostSectionRemoveRequest` reaches
`remove_lost_design_section` (`nova_scenario/src/objects/spaceship.rs`). In
that one step it first cancels the section's pending rebuild job by the
Cancel rule (`plan_rebuild_cancel`, `RebuildCancel::apply`): groups another
job claims are relabeled to it, the rest leave the queue, and their held
inputs return to the cargo, never their fees; crafts with no label stay. A
cancel it finds refused changes nothing and keeps the section. So no save
sees the job without its section. Nothing else comes back: the parts left
with the section when it was destroyed. It then makes the design inline
without the section, drops its `input_mapping` entry,
sizes the RCS tank to the design left and lowers the root's max health by the
section's. The world save keeps the shorter design. There is no undo.

### Stripping a docked wreck

Docked with a hull the player may loot (neutralized, or a derelict with
`LootableShipMarker`) that is not a living station, the Inventory pane shows a
strip block over the partner column (`nova_interface/src/inventory/strip/`):
the Strip button that raises `HullStripCommand` and four meters: Total (the
job's `progress`, the time), Step (the running section, shown while a job
exists), Sections (taken over taken plus live) and Cargo. The Cargo bar
(`cargo_meter`) stacks in hold order up to the capacity the player's cargo
(Onboard), the partner's cargo and a dead station's storage now (Target
cargo, `LootTake::taken` plus `stayed`) and the plan of the live sections
(Salvage est.), then the room left (Free after); a total past the capacity
scales the bar to the total and outlines the rest (Over by) past a capacity
mark. The legend stands in the figure column under
`InventoryLayoutType::Lists`, else in a row under the bar beside a
`total / capacity` figure. Part tiles under the Sections
bar show the job's
`yielded` over `yielded` plus the plan of the live sections at their current
health, recomputed each frame; `yielded` is what the strip recovered, not
what is in cargo now. The block is a grid of action, label, bar and
figure tracks; every bar shares one track, so the bars are one width. Take
all stands in the action column of the Cargo row, and Take credits in a
Credits row with the wreck's balance as its figure (`place_loot_row` moves
each `LootPart` into its `StripLootSlot`). At zero balance the row is blank,
but a passive button footprint keeps the action track and row the same size.
The balance is drawn without sizing the grid. Where the block is hidden, the
available verbs stand in a row over the lists. Take all
writes `TakeAllCommand`: `plan_loot_take` plans
what fits of every cargo stack in id order, then of every stack in a dead
station's `StationStorage` (`LootTake::taken_stored`, the player's own
stored items; `None` for a ship or a living station), then the credits. A
cargo part moves through the Take rule; a stored part leaves the storage
with one `ShipInventoryReport::Withdrawn` (`OnWithdrawn`) per stack. A
strip runs the same take first and again before the berth, so it never
demolishes a hull with loot or storage in it. `plan_hull_strip`
(`nova_gameplay/src/inventory.rs`) refuses, in order: not docked, a strip
already running, a living station, the player's own station
(`OwnedStation`, `OwnedStationMarker`), a partner the player may not loot,
a hull the player owns parked there (`OwnedHullsParked`, a
`ParkedHull` entry of `ParkedHulls`, which despawns with the
station), and a take that would leave a stack or the credits behind
(`NoRoom`, read from `HullStripPartner::loot`). The strip block and
`apply_hull_strip_commands` both read it through `plan_strip_press`: on
`NoRoom`, `OwnedStation` or `OwnedHullsParked` the Strip button is disabled
and a press moves nothing. `NoRoom` names its cause in the button's hover,
the Target cargo over capacity or a wreck balance the player's credits
cannot hold; the other two tag the button. A held strip reads `Cargo full`
on the Total row, with the section's need and the room free now as its
hover.
The plan sums each live section's `StripTarget::parts`
(`section_strip_parts_at`: `floor(count * strip_yield * health share)`
per part, and `floor(max(count * strip_yield, 1) * health share)` for the
`strip_keep` part) and its `strip_duration_secs`: `STRIP_SECS_PER_PART` (1 s) per
recipe part, at least `STRIP_MIN_SECS` (3 s). A small cargo space is no refusal:
the strip holds at the first section that does not fit.

A planned strip moves the loot (`take_loot`, the Take all path), then inserts
`HullStripJob` (`nova_ship/src/sections/section_strip.rs`)
on the player root. `advance_hull_strip` (`inventory/strip/mod.rs`) runs it on the
virtual clock with the pane open or shut, so it holds while the TAB
interface is open; the block's progress line and the strip icon on the HUD
speed chip (amber while cargo is full) show it. It takes one live
section at a time, the one `next_strip_section` names: the farthest from the
berth (the partner's port that holds the dock) in hops over `ConnectedTo`,
sections cut off from the berth first, ties in pane code order, the berth
last, so the rest stays joined to the berth. When a section's timer ends,
`plan_strip_step` plans its parts with the Salvage Recovery they pay; with no cargo room for both,
the job waits there
(`HullStripPauseType::HoldFull`) until there is room. Otherwise the parts
go into the cargo, the job takes the recovery after the section, the pane
pushes `ShipInventoryReport::Stripped`
(`OnStripped`, once per section) and triggers `SectionStripRequest`.
`strip_section` takes the section off without the destroy path, so it fires
no burst, no `OnDestroyed`, no canister drop and no floating piece: it prunes
the section from its neighbours' `ConnectedTo`, lowers the root's pinned
health maximum by the section's pool, and despawns it. A stripped section is
then a design section with no live entity, as a destroyed one is, so a
freeze, a thaw and a save keep it stripped with no save field. Before the
berth's parts, the job plans `plan_loot_take` again over what a Give put
into the wreck during the strip, moves what fits through `take_loot`, folds
it into `HullStripJob::looted` for the end note, and holds under `HoldFull`
(`need_g` the mass that stayed) until the rest fits. The berth's parts and
the wreck's whole `ShipSalvage` pool, planned together by `plan_strip_step`
and held under `HoldFull` until both fit, end the strip: the job triggers
`DockingReleaseRequest` for the player and
despawns the wreck, its cargo, storage and balance empty; a retiring cell freezes
only the bodies still live in it, so the wreck stays gone. Stop strip or
an undock stops the job and keeps what it took. The player's
saved controls keep the job (`SavedHullStrip`), with its recovery.

Salvage Recovery pays only on this strip, not on Remove or wreck drops.
`apply_hull_strip_commands` reads `GameResearchTree::salvage_recovery` of
the player's held research and levels once, into the job's
`StripRecovery`. Each section taken adds what it lost
(`StripTarget::lost`: each recipe count less what it returned) to the job's
`lost`, per item type; the step pays `floor(lost * share)` less the job's
`paid`, so the whole strip rounds down once per item type. The salvage pool
of sections the hull lost before is no loss of this strip. The parts, the
recovered parts and the job's recovery change in one frame, after the cargo
check, so a held section pays nothing and a save holds both or neither. A
stopped strip keeps what it paid and drops the fractions; a new strip reads
the share again and counts only the sections still on the hull. The plan
(`HullStripPartner::plan`) adds `StripRecovery::plan` of the live sections
to the parts the block shows.

### Refurbishing a docked wreck

With a live dock to an unowned derelict or neutralized hull, Inventory
shows Refurbish alongside Strip. The item list shows the whole cost;
a short quantity reads `have/need`. No credits change hands. The work
takes 3 game seconds per required item unit
(`REFURBISHMENT_SECONDS_PER_UNIT` times the summed counts): a ship's
10-unit minimum takes 30 s, a 7-unit station repair 21 s. Start accepts
the quoted parts and total time (`RefurbishmentJob::total`); running work,
its countdown, a saved remainder and Inventory keep those accepted terms,
and only new work takes the current quote. When you start, close Inventory to let the work run on the
play clock. The wreck stays unowned until completion. A ship needs a free
fleet slot: while both are taken, Refurbish reads `FLEET FULL`. Cancel,
losing accepted materials, undocking, destruction of either hull, a full
fleet, or a hull that no longer takes the accepted fit (a section to
replace is back, or a selected system is lost or broken) stops it without
spending parts or repairing the wreck. A changed current quote does not. Stop a partial strip before you refurbish. Its yield and its
prior removals stay.

Refurbish restores the minimum working fit, not a factory hull. A ship
needs a controller and enough thrust. A station needs a controller and
serviceable berths. Missing required sections use the inputs of their
section recipe; needed patches use plates. The `.nova` `consts
refurbishment` declaration in `assets/base/repairs/base.nova` names the
commissioning parts; a world without one offers no refurbishment. A ship
is charged at least `ship_min_units` (10) item units: when its real
patches and replacements come to fewer, the plan adds one part at a time
from `ship_basket` (Frame, Panel, Mechanism, Nozzle, then again) until it
reaches 10. An intact ship pays 3 Frame, 3 Panel, 2 Mechanism and 2
Nozzle. A larger repair is charged as it is. An intact station takes one
`station_part` (Frame) to commission; a station with real work pays that
work alone. Lint and load refuse a commissioning part that is not an item
a recipe makes. The plan ranks candidate fits by the reference price of
this whole debit. Unneeded damage, missing weapons, cargo, credits, and
salvage history stay. The hull keeps its id and ports and drops its
faction identity.

A claimed ship becomes your own fleet ship, named `Owned ship` until you
rename it, as a hull a Switch leaves: it follows you, Ships lists it with
Follow and Hold, and Assign homes it at an owned station. It has no hire,
fee or contract. A claimed station is an owned station named `Owned
station`, as a bought one. A held job on the claimed hull keeps its
objective, reward and hand-in; claiming does not complete it. The hull
loses its job chip and map job mark, and job cleanup no longer removes it.

Save/Load keeps the accepted fit, parts, total and remaining time, keyed by
both hulls and ports, and spends no parts or play time under the Load
cover. Load refuses work whose section the target's design lacks or whose
part the item catalog lacks. Otherwise it resumes unpaid only when the
same dock and the accepted terms still hold, and cancels without payment
when they do not. A claimed station opens the usual owner services
and counts for progression. It gains no public market, stock, credits,
or workers. Its former workers leave the assignment on their own side
with their own holds and balances.

### Parked hulls and Switch

No station sells a ship. A docked wreck can become yours by refurbishment.
The player flies another ship of its own or of its fleet only by a Switch.
A ship the player owns and does not fly may be a fleet escort, a worker
of an owned station, or a hull parked at a station port. A refurbished
ship starts as a fleet escort.

A design's envelope (`design_envelope`) is
its section colliders plus, when it wears the derived skin (`ShipSkin`), the
collider box of each plate `derive_skin` lays: a plate stands in the empty
cell beside its section, so two clad hulls whose sections only touch clad
into each other. A docked hull's port face stands one cell off the station
port's (`BERTH_GAP`, `nova_ship/src/sections/docking_section/port.rs`): the
reach two sleeves bridge and the `capture_distance` the dock is graded
against, so the pair needs no exemption and a plate beside either port keeps
its cell. The gap gate allows `GAP_SLACK` (0.0625 units, 0.625 m) over
`capture_distance` for the f32 noise of absolute world positions, so a berth
posed at exactly one cell holds out to the advancement saturation radius; a
player's `DOCK` gets the same 0.625 m past the authored 10 m, and a berth a
half cell or a cell off still fails. At the session's starting station the
fresh player ship berths at the port the station keeps for the player
(`StationKeptPort`): `outward_berth` (`parked_hull.rs`) picks its berth, the
most outward port first, and `berth_at_station`
(`nova_world_base/src/start.rs`) berths the ship that carries `StationBerth`
there, clear of the owned hulls docked at the station (`parked_envelopes`).
A berth pose comes from `parked_hull_clear_pose`: `parked_hull_pose` puts
the ship's port facing the station's, and the ship rolls a quarter turn at a
time about the port axis until its envelope overlaps no box of the station's
envelope or of an owned hull (`section_colliders_overlap`). A ship that fits
at no free port is logged as an error and stays undocked where it
spawned. Both use only the ship's free, working ports: `outward_berth`
skips the ship ports in `ship_taken` (`DockedPort` or
`SectionInactiveMarker`). An answered SOS call (`StationBerthType::Rescue`)
uses the same berth on its live sections at the kept port, and with that one
taken or blocked at any free port, clear of the station and of every hull
round it (`hull_envelopes_round`): an AI ship docked at a neighbouring port
fills part of a berth, and the berth is a teleport. A ship that fits at no
free port waits at the answer's spawn point, off the station, for one to free.
A rescue not docked within `RESCUE_BERTH_FRAMES` frames in which
`Time<Virtual>` advances ends with `RescueEndType::NoBerth` and leaves the
paid, fixed ship beside the station to dock by itself.
A parked hull is inert: no driver, Neutral, every capability off, not
lootable, no credits. Every parked hull is the player's: a Switch to
another hull at a station leaves it there (`spawn_parked_hull`), docked at
the port the player's ship held. It carries `ParkedHull(station)`
(`nova_ship/src/sections/parked_hull.rs`) and `OwnedShipMarker`; the
station's `ParkedHulls` despawns them with it. A parked hull is no
persistent body of its own: `freeze_station` records each in
`FrozenStation.parked` (`FrozenParkedHull`: its permanent id, name, pose
relative to the station, ship), and a thaw parks them again under that id
where they froze
(`park_pending_hulls`, `nova_scenario/src/objects/parked_hulls.rs`) and
docks each with the port it lies on (`dock_parked_hulls`). A station whose
only docks are its own parked hulls retires.

The Ships pane (`nova_interface/src/ships/`) lists every ship the player
owns or hires as a table row (`ShipsReads` in `ships/view.rs`), each owned
hull parked at a station too, with no price. The picked row's detail
(`ships/detail.rs`) holds Switch (`SHIPS_SWITCH`) in its head for a fleet or
owned ship the player may fly, and Info (`SHIPS_INFO`) for an offer. Switch
raises `ShipSwitchCommand`, which `deals/switch.rs` applies
(`apply_ship_switch_commands`). Info (`ships/hull_info.rs`) sets
`HullViewSubject` to the row's hull and opens the Hull pane: `HullSections`
lists that hull's sections, `assign_section_codes` codes them, and the view
turns, zooms and selects as for the player ship. Every edit is off while the
subject is set: Catalogue and the part in hand, Delete, Rebind, Repair, the
lost-section blocks and the station outlines. A header over the Hull panel holds the
hull's line and Close, back to the Ships pane; leaving the Hull pane any
other way clears the subject too.

A station is a hull that cannot carry thrusters. The player controls one
hull at a time, ship or station: the root with `PlayerSpaceshipMarker`.
`plan_switch` (`nova_scenario/src/objects/switch.rs`) is the one rule for
which hull the player may take. The target is the player's: a ship it owns
(`OwnedShipMarker`: in the fleet or parked), a ship it hires
(`HireContract`), a worker on its side (`StationAssignment` with
`Allegiance::Player`) or a station it owns (`OwnedStationMarker`), else
`NotYours`; a dead one is `Derelict`. The two are together: docked to each
other, either way (`SwitchPlaceType::DockedPair`, a station being the hub of
every dock at it), or both docked at one station (`SwitchPlaceType::Station`),
else `Apart`. `SwitchTargets` reads it off the world. A Switch moves no
credit, part or body; it triggers `ShipSwitchRequest`, and `switch_control`
moves the control in place:

- The root left loses every part of it (`release_player_control`,
  `nova_ship/src/input/player/control.rs`): the marker, the player
  controller, every section binding, the point-defence mounts, the RCS and
  weapon intents. Its guns stay its own and fire only under its AI.
- The target loses its AI (`release_ai_control`), takes the start-role
  bindings for its sections (`section_start_bindings`: turrets LMB and RT,
  railguns R and View, torpedoes F and LB, the first emitter V and RT and
  each later one the next `MINING_KEYS` key), the player's side and the
  marker last. Every escort that followed the root left follows it.
  `sync_open_world` moves the `WorldObserver` to it.
- The root left takes up its own terms. A station gets its AI back and a
  `StationPost::Fixed` at its centre of mass. A ship carries `FlownTerms`
  while controlled: a worker flies its run again; a fleet ship returns to
  its slot and hire. A ship of your own docked at the station taken becomes
  its worker on Idle as an Assign makes one (`StationAssignment`, the
  escort's AI, no `OwnedShipMarker`, a body of the station's cell), booked
  under the `GeneratedBodyId` it already carries. Inside the Switch,
  `SwitchWorkerLeft` books it with `hand_in_held`, so Idle hands in nothing
  until a Job other than Idle. A ship of your own docked at a
  station when another hull there is taken parks where it lies
  (`ParkedHull`); docked to the target, it joins the fleet. A Switch that
  needs a fleet slot and finds none is refused (`FleetFull`).

Each hull keeps its name, id, cargo, balance, craft queue and jobs. Every
hull of your own carries a `GeneratedBodyId`: the start ship's is minted once
at New Game under `OWNED_HULL_STEM` (`OwnedHullIdAllocator`), and a Switch
never mints or changes one. A parked hull keeps its id in its station's
record (`FrozenParkedHull`). A
controlled ship belongs to no cell: the save keeps it in the player's record
(`SavedControlledType::Ship`, with its `FlownTermsType`). A controlled
station stays a body of its cell: the save keeps it in its cell's record
and names it (`SavedControlledType::Station`); a Load arms the world around a
bare observer at its saved pose, the station thaws with its Player
controller and takes the marker, and the fleet thaws to follow it
(`ResumedStationControl`).

The Ships pane offers Switch (`SHIPS_SWITCH`) on fleet, parked and worker
rows, and the Stations pane (`STATIONS_SWITCH`) beside Show on map on an
owned station's detail, each in the detail's head while the rule holds; both raise `ShipSwitchCommand`
(`nova_interface/src/deals/switch.rs`). The Inventory pane lists the cargo
of a docked `OwnedShipMarker` ship as storage. `OwnedShipMarker`
(`nova_gameplay`) is the one record that a ship is the player's: a parked
hull and an escort the player owns carry it; a hired escort does not, as its
cargo stays its station's; a neutralized escort loses it with
`PlayerFleetMarker`.

### The controlled hull

Flight reads the controlled root, ship or station. RCS and turning work on
any controlled root at the ship's `rcs_accel`; the station keeper stands
down on a controlled station, and holds RCS and turn during a DOCK final
approach at it. A D press on a hub does nothing, and its hint hides.
X on a controlled station brakes it toward world rest on its finite RCS
magazine; a dry magazine ends the brake short of rest. Where the local
well's pull is past the RCS gravity authority, X ends at once and brakes
nothing; its hint stays lit. SHIFT + X matches the travel lock's velocity
as on a ship. GOTO and ORBIT stay off: a station has no drive.

The refit site (`StationSite`, `nova_interface/src/hull/rebuild.rs`) is the
living station the controlled root is docked at, or the root itself while
it is an owned, living station. Place, the Catalogue rows, the Q pick and
a section's part preparation share one gate, `SectionFitting`
(`nova_gameplay`): a section has a blueprint only if it has an assembly
recipe and the player holds any required unlocker. `plan_section_add`
refuses `Blueprint(NotResearched)` (`NO BLUEPRINT`) after the Refit check.
`StationSite` caches the fitting against the research tree, player research,
and recipe catalogs. Rebuild still reads the station's `StationBuilds`.
At another hull's site the parts come from the hull's cargo first and the
rest are bought from the station; the price goes to the station. A station
at its own site pays from its own books: parts from its cargo, the recipe's
credits spent from its balance, nothing bought. A Thruster is refused on a
station (`SectionAddRefusalType::NoDrive`).
The fit counts the sections of every ship docked at the station.

The Ships pane lists the docked station's own workers on offer as rows with
Job `For hire` (`nova_interface/src/ships/view.rs`; the deal is
`deals/worker_deal.rs`) (`StationWorkersOnOffer` in
`nova_ship/src/sections/escort_hire.rs`): each live AI ship whose
`StationAssignment` names the station, outside the fleet, with empty cargo
and no credits, docked at the station or flying no order within
`OFFER_REACH` (8 km). A station the player owns offers none: its workers are
the player's already. Each row's detail shows one deal, Hire, with its fee
per shift, the shift and Info. Hire pays one shift's job fee
(`worker_hire_fee_cr`, `job_fee_cr` of the hull price `worker_hull_cr`,
`hull_price_cr` of its sections) to no one. `plan_worker_deal` checks, in
order: docked, `Refit`, an allied station (its side is
`Allegiance::Player`), a free fleet slot (`FLEET_SIDES`, starboard then
port, so the cap is two) and the player's balance. A confirmed hire moves
the player's balance (cause `EscortHire`), pushes
`ShipInventoryReport::EscortHired` (`OnEscortHired`) and triggers
`FleetJoinRequest`.
`join_station_ship` (`nova_scenario/src/objects/fleet.rs`) freezes the
worker, despawns it and thaws the record under its own id and name, where it
stood and at its velocity: an AI driver leashed at `ESCORT_LEASH`,
Player-sided, every capability on, with `PlayerFleetMarker` and `AIFollow`.
The hired worker keeps its `StationAssignment` and
market and carries its `HireContract`: the fee, the shift length
(`patrol_shift_seconds`) and the shift's end on the play clock.
`run_hire_shifts` (`nova_world_base/src/hire_shifts.rs`) runs the
shifts: a hire renews by itself. At a shift's end, when the leader's balance
covers the fee, it pays the next shift (cause `EscortHire`, one more
`OnEscortHired`); otherwise the worker leaves the fleet and flies its run
again, with one HUD notice, `SHOP HAULER HIRE ENDED: CANNOT PAY 266 CR`.
Nothing saves the shortage. A Dismiss ends a hire the same way at once,
with no notice. The Dismiss button on the
escort's Ships pane detail writes `HireDismissCommand`, from anywhere. The
world save keeps the contract on the escort's `FleetEscort`.
A fleet escort also takes a `FleetOrderCommand`
(`nova_world_base/src/fleet_orders.rs`) from its Ships pane detail: Hold puts
a `ShipOrderDirective::Hold` helm order under `FLEET_HOLD_KEY`, and Follow
cancels the fleet order; either releases a held dock. Follow flight
pauses while a helm order holds the escort. A script's helm order is never
overridden. A fleet order comes off when it fails, when its station is gone
or leaves the active window, and when a hire ends. The world save keeps
each escort's order in `SavedPlayer::fleet_orders`
(`nova_world_base/src/save/fleet_orders.rs`): the order, its latches, its
autopilot leg, and a Load puts them back as
they stood. `StationLedgerCommand::Assign` homes a live fleet ship of the player's
own (`AssignableShips`; a hire stays in the fleet) on an owned station's
books, free, on the run it names: the run starts at the home gate and pays
its fee there; the ship leaves the fleet with a `StationAssignment`
whose run data comes from the station (`StationSites`): Mine cuts the
station's nearest ore rock within `STATION_ROCK_REACH`, and Patrol flies a
loop fitted round the station (`fit_station_patrol`). A hire that ends, or a
`HireDismissCommand`, takes the worker out of the fleet and it flies its
run again for its station. `StationLedgerCommand::Release` is the reverse: a
live worker leaves the books for the fleet on the first free side, as the
player's own ship. `Job` puts a worker on another run (Idle waits
docked home for free) and `Move` takes it free to another owned station's
books, its run fitted there. Both
mark the record `due`: the worker flies home first and its first run pays
its fee at the home gate like every later run. A job repeats by itself:
`start_run` takes the job fee off the station's balance once per run, and a
Trade run with no trip pays nothing. A balance short of the fee puts the
worker on Idle: the settle lists it in `SettleReport::unpaid`, live or
frozen, and `idle_unpaid` sets its assignment to Idle and posts one HUD
notice (`HAULER IDLE: HOME CANNOT PAY 52 CR`). It waits docked home until a
`Job` puts it on a run again; a transfer alone does not. Nothing saves the
shortage: a Load finds the worker on Idle and posts no notice.
`update_follow_flight` (`nova_ship/src/input/ai/follow.rs`) flies the escort
as the combat pilot flies: a held `MatchVelocity` of the leader's heading at
a lagged speed plus a closing speed the hull can brake from (`ai_radial_speed`,
at most `AI_FOLLOW_CLOSING_SPEED`, 2 u/s). Only a speed gain lags
(`AI_FOLLOW_FEED_LAG`, 2 s); a turn or a slow-down is flown at once. In
clear space the escort waits for a slot behind it. The escort checks both its
current velocity and the requested velocity relative to each rock or planet.
If either course crosses the body's clearance within the stopping distance,
the escort limits its speed toward the body and keeps moving around it.
The held velocity refuses the
RCS (`MatchVelocity { rcs: false }`), so the escort turns onto the error and
burns its drive: an RCS push turns no hull and lights no drive plume, and an
escort that took up the leader's start on it slid along as if dragged. The RCS
is allowed for two things. It dodges: inside the leader's clearance (both
arms plus 10 u), or when the leader closes on the escort fast enough to reach
that clearance within `AI_FOLLOW_DODGE_LEAD` (2 s), about the time the drive
takes to turn. And it trims: within `AI_FOLLOW_TRIM` (6 u) of the goal, with
the error and the speed lag inside the flight computer's crumb band
(`attitude_deadband`), once the leader has held its velocity for 1 s. A leader
that starts, stops or turns leaves the escort to its drive. So a leader that starts from rest opens a gap before its escort follows, and
only the escort's drive and computers move it. The goal is
`formation_goal`. A leader at or above `AI_FOLLOW_TRAVEL_SPEED` (1 u/s) sets
the frame with its travel, not its nose: the slot is the side times both arms
plus `AI_FOLLOW_GAP` (20 u), `AI_FOLLOW_TRAIL` (10 u) behind the leader. A
slower leader leaves the escort where it is, pulled into `AI_FOLLOW_HOLD`
(15 to 40 u between the hulls), so a hull turning in place keeps its escort
still. The leg is planned in the leader's frame with `plan_leg`, round the
leader, every other hull and every sized body by the escort's arm plus 10 u.
`plan_leg` cannot steer out of a clearance it starts inside, so an escort
inside the leader's clearance first flies straight out of it.
Far from its goal the escort points at it; within 20 u it points where the
leader points. It keeps its leash centred on the leader and gives way to a
combat engage. A leader that locks its escort within the far hold gap is
coming to dock: the escort coasts on its own velocity, with no dodge, no
clearance and no RCS, and the dock admits it as any calm ally. Docked, it
replaces its maneuver with a STOP and holds the pair, as a docked passive
driver does. At the undock it flies formation again, though the leader still
locks it, until the leader locks something else. A neutralized escort leaves
the fleet.

Docked at a living generated station (it wears a `GeneratedBodyId` and is not
derelict), the Stations pane's Buy station row
(`nova_interface/src/stations/detail.rs`, the deal in
`deals/station_buy.rs`) offers the station itself: every such station is
for sale. The price is `station_price_cr`
(`nova_ship/src/sections/station_buy.rs`): every live section's recipe at ask
(`hull_price_cr`), the station's cargo at ask and its credits, times
`STATION_OWNERSHIP_FACTOR` (2/1). The player's storage there is already the
player's and is not priced. `plan_station_buy` checks, in order: docked, for
sale (`StationSaleType`), not owned, and the player's balance. A confirmed buy
charges the player (cause `StationBuy`), pushes
`ShipInventoryReport::StationBought` (`OnStationBought`) and inserts
`owned_station()` on the station root: `OwnedStationMarker`,
`Allegiance::Player` and `OWNED_STATION_NAME` ("Owned station"). The
station leaves its civilization: its AI targets the player's foes, the
relation model, the HUD and the Map read it as the player's side, and its
name no longer carries the civilization's; the player may rename it, as any
owned hull (`HullRenameCommand` in `nova_world_base::hull_names`), and an
owned station keeps its name when it dies. The price goes to the
civilization, so the station keeps its balance and stock. An owned
station admits the player whatever the player's side (see "Who lets a dock
in"), and its cargo is the player's: a trade with it is free on both sides
(`TradePriceType::Owned` in `plan_item_trade`) and a `Station` step crafted
there pays no fee (`CraftStationAt::owned`); storage withdraw was already
free. Rebuild and Refit there still price at ask. Its credits and its
production slots are the station's books (`StationLedgers` in `nova_world_base::station_ledger`):
the player moves credits in and out with `StationLedgerCommand::Transfer`,
and its workers' run fees come out of them. The buy hands the station's
workers over (`open_owned_ledgers`): each worker of it, live or frozen,
joins its books, and a live one leaves its civilization's
market for the Player side (`own_station_workers`); a worker of it hired
into the fleet ends its hire and stays as the player's own ship. The
station leaves its civilization's ties too: it posts no job board, taking
it out is no offence, and a job handed in there earns its old civilization
no merit. Ownership has one source of truth: the live marker, and `FrozenStation.owned`
in the frozen record a retire or a save writes and a thaw reads back. The side
and the name freeze with the hull (`FrozenShip`) and the body (`FrozenBody`)
as every ship's do; the side alone cannot mark ownership, since a generated
civilization can be on the Player side. The chart keeps `ChartStation.owned`
from the dock and the undock, and the Map's chart view names the station
`OWNED STATION` in the ally colour. The generator still describes the station
as its civilization's, a pure function of the seed; the frozen record
replaces that description once the cell retires or saves, and nothing at
runtime counts a civilization's stations.

`SectionKind` variants (one module per kind under `crates/nova_ship/src/sections/`;
`turret_section/` and `torpedo_section/` are directories, not single files):

| Kind         | What it does |
|--------------|--------------|
| `Hull`       | Passive structure/armor. Just a `render_mesh`. |
| `Thruster`   | Forward thrust (`magnitude`); drives the exhaust visual. |
| `Controller` | Attitude controller (`steering_lag`, `max_torque`); lag derives the internal PD gains, torque feeds the hull's attitude envelope (see below). Attitude hardware only - what a ship is PERMITTED to do is `ShipCapabilities` on its root. A ship needs one to be steerable; several SHARE one attitude loop. |
| `Turret`     | Aims and fires bullets. An authored joint tree (hinges + muzzles, each joint with its own `offset`/`axis`/`speed`/limits/`render_mesh`), section-wide `muzzle_speed` + authored `bullet_damage` + `bullet_kind`, per-muzzle `fire_rate`, optional `ammunition: Limited(n)` drawing the authored `ammo` item on reload. |
| `Torpedo`    | Torpedo bay. Fires guided torpedoes of an authored `torpedo_type` (name, tint, `acceleration`, `burn_time`, `weave_angle`, `weave_rate`) that detonate an Explosive area blast (`blast_radius`, `blast_damage`), optional `ammunition: Limited(n)` drawing the authored `ammo` item on reload. The TYPE is the run-in - how fast and how evasively; everything else on the config is the tube. |
| `Railgun`    | Spinal lance. No traverse: the HULL aims it down `muzzle_offset`. Tapping the trigger commits, the bolt walks the bore for `charge_seconds`, and the shot leaves whether or not the nose is still on the target. The slug deals `slug_damage` to every layer it rakes; `slug_power` and not a layer count bounds it, optional `rake_radius` spends that budget on a wider corridor instead of unused depth, `slug_speed` x `slug_lifetime` is the reach, and `recoil_impulse` lands at the muzzle point so an off-axis mount yaws the ship. Usually `ammunition: Limited(1)` with a long `reload` drawing the authored `ammo` item. |
| `Docking`    | Docking port. A cylindrical, rotationally symmetric collar that holds this hull to another one. `capture_distance`, `capture_angle` and the two relative-speed ceilings are the envelope a `DOCK` is graded against; the sleeve that reaches across once the dock holds is an animation track, not a collider (see [below](#docking-ports-and-what-holds-a-pair-together)). |
| `CargoIntake` | Cargo intake. Takes the whole items of a `CargoCanister` that fit the cargo's free mass into the ship's `ShipInventory`, in item id order (`CargoCanister::take_fitting`), and leaves the rest in the same canister with the same `CargoCanisterRuntimeId`; and drops the Inventory pane's jettisons from a `CargoIntakeEjectionQueue`, front first, one at a time while the door is open and the birth point is clear. Each live intake owns a detached static Avian `Sensor` trigger, `aperture_width` by `aperture_height` by `capture_gap` deep, in front of the `Cuboid` collider's -Z face: not a child collider, since hulls have no collision layer of their own and a sensor in the ship's compound would join it for mass, bullets, locks and overlap reads. A canister centre in front of the face within `pull_range` of its centre is in reach (`in_pull_reach`); one in reach with at least one item that fits the cargo's free mass, and not jettisoned, opens the door (visual only for a take); a canister whose collider touches the trigger gives up every whole item that fits, at any speed, and is despawned once empty; a canister in two triggers goes to the first intake by ship and section id, and the next sees only what is left. Each intake takes from canisters in runtime id order; `eject_speed` sets a drop; the `IntakeDoor` track gates the drop only: `pull_canisters_to_intakes`, chained after `run_cargo_intakes` and before the avian step, steers the `LinearVelocity` of each canister in reach that `fits_any` the cargo, door open or not, (after this tick's takes) toward the intake's point velocity plus `pull_speed` at the trigger centre, slowed to stop there, changing it by at most `CARGO_BEAM_ACCELERATION` (4 m/s2) a second (nearest face wins, then ship and section id); a canister the ship outruns lags out of reach and is let go. A pulled canister is on `CARGO_BEAM_LAYER`, which only the triggers share, so it passes through hulls and pushes none; every other canister is on the default layer. A jettisoned canister carries `CargoCanisterJettisoned` (saved as `FrozenCanister.jettisoned`) and is not pulled until it is out of every intake's `pull_range`. The door, drop and take trigger events that `ship_audio/machinery.rs` voices (`cargo_intake_section.rs`). |
| `Mining` | Mining emitter. Each emitter deploys on its own key: a player ship's `input_mapping` entry for the section becomes a `SpaceshipMiningInputBinding` rig that sets that section's `MiningSectionHeld` (`input/player/weapons.rs`), and lint and spawn refuse a player mining section with no entry or an empty one, and two mining sections that share a source. While it is held, `drive_mining_emitters` opens the `StowDoors` track, then extends the `StowLift` tip; on release the tip goes in before the doors shut (`mining_section.rs`). Each change of the doors' target triggers `MiningDoorsMoved`, and `ship_audio` plays the authored `door_open_sound` or `door_close_sound` at the section; the spawn snap and a held key play nothing. Each fully deployed emitter pulses on its own clock every `pulse_interval_seconds`. A pulse that comes due while the rock is being cut waits for the cut to land. A pulse casts a ray from its collider's -Z face against asteroid colliders within `reach` without a travel lock, picks the nearest hit, and carves `carve_radius_cells` where it finds solid material. Other bodies do not occlude this asteroid-only ray. Every carve reports `OnMined`. With a matching reward rule the pulse rolls cargo per newly emptied corner, and canisters leave the rock after the remesh. A passed pulse plays the authored `pulse_sound` at the hit and, in a rendered app, flares the additive beam shader (`assets/shaders/mining_beam.wesl`) and throws a fixed spark burst. A refusal is a `MiningPulse` with a `MiningRefusalType`, plays the authored `refusal_sound` once at the emitter face and changes nothing (`nova_scenario/src/mining.rs`). |

`run_cargo_intakes` publishes `CargoPickupReadiness` for each live intake/canister pair on the fixed clock, including out-of-reach canisters. A pair names only the ship, intake, canister, `in_reach` and `ready`; it carries no pose. The HUD draws its live pickup sight from rendered `GlobalTransform` poses, with the face from `cargo_intake_face`, the helper the fixed pass also uses: one line for every canister a pair puts `in_reach` of a player intake, to the nearer face, then the first intake by ship and section id, and a cross on each intake with a line (`pickup_sight.rs`). The canister tag shows for the same canisters (`cargo_canister_chips.rs`). No pair in reach draws no sight. `ready` means this pass takes at least one item. A take that empties the canister despawns it in the same pass, so its line clears with it; a canister with items left stays a candidate. `CargoCanisterTaken` names the intake and voices every take. Each stack
carries its item ID, actual count moved, and hold count read immediately
after that transfer. The HUD uses only player takes. Its saves keep the
item ID, merged amount, latest hold total and age, not formatted text.

`GameSections(Vec<SectionConfig>)` is the resource of section blueprints.
Every base prototype is GENERIC and authored under
`crates/nova_authoring/src/base_content/sections/`, one module per family
(`hull`, `controller`, `thruster`, `turret`, `torpedo_bay`, `railgun`,
`docking_port`, `cargo_intake`, `mining_beam`); a mod that brings modelled craft declares their parts itself. The explicit `section_catalog()` is
generated by `content -- gen` into `assets/base/sections/base.nova`
(gameplay) and `assets/base/sections/base.content.nova`
(`section_presentation`), and `crates/nova_assets/src/merge.rs` composes the
two into the resource. The outer-skin cladding is not a prototype at
all: a ship's skin is DERIVED from the structure it wraps by `nova_ship`'s
`shell_skin` ([below](#the-derived-skin)), so no id names a plate. Look a
section up with
`sections.get_section("base/basic_thruster_section")`.

### The attitude envelope, and how controllers stack into it

How hard a hull may turn is DERIVED, not authored. `AttitudeEnvelope`
(`crates/nova_ship/src/physics/attitude.rs`) is two ceilings and the lower of
them:

```
alpha_max = min( sum(max_torque) / I ,  LOAD_LIMIT / (r * METERS_PER_UNIT) )
                 \___ propulsive ___/   \________ structural ________/
```

- `I` is the hull's largest principal moment of angular inertia, read off
  avian's `ComputedAngularInertia`. No formula for it lives in Nova: it is the
  second moment of where the mass actually sits, so no curve in any single
  length can stand in for it.
- `r` is the structural arm, from the hull's centre of mass to the outer FACE
  of its furthest live section. `structural_arm` measures it off posed
  colliders, so its answer is in engine world units and the caller crosses it
  with `Meters::from_engine` before `AttitudeEnvelope` divides by it - which is
  why `METERS_PER_UNIT` appears in the formula above and not in the code. The
  Ledger corvette reads 2.76 u, i.e. 27.6 m. `BodyRadius` is a
  scenario-obstacle radius and is not it.
- `LOAD_LIMIT` is `crates/nova_events/src/scale.rs` and `METERS_PER_UNIT` is
  `crates/nova_events/src/units.rs` - one definition each, shared by the
  physics and by the player-facing formatter in `nova_ui::units`. Both halves
  of the world's scale, and the
  [boundary they sit on](architecture.md#units-and-scale).
- The ceiling comes out in rad/s^2 either way: `LOAD_LIMIT / r` is
  (m/s^2) / m, so the scale cancels and no figure on this page moves with it.

The two structural loads are perpendicular components of one acceleration at
the tip, so they add as a VECTOR: `alpha^2 + omega^4 <= (LOAD_LIMIT / r_m)^2`.
A hull already in a hard turn has spent its margin, and its sustained rate is
`sqrt(LOAD_LIMIT / r_m)`. Past that corner the centripetal load alone is over
the limit and the full ceiling comes back, so an over-spun hull can always shed
rate.

That returned ceiling is a MAGNITUDE, and the loop that spends it is what
keeps it pointed the right way. `AttitudeEnvelope::available` is paired with
`sustained_turn_rate` on the same `PDController`
(`sustained_angular_speed`): past that rate the PD drops whatever part of its
requested acceleration lies along the spin and keeps the rest, so the
authority can brake and steer but not tighten. Without the pairing a held turn
spends the returned ceiling on going faster and settles wherever the
controller gains run to - which is what the load limit exists to stop, and
what `examples/systems/system_turn_limit.rs` flies.

Two consequences to expect rather than debug. A small hull is STRUCTURE-bound,
so fitting more computers to it changes nothing at all. A hull that loses
sections shortens its arm and turns SHARPER than it did intact.

Every live controller torques the hull in parallel, so a hull with several of
them would multiply both its gains and the applied torque by the section count.
`update_controller_stack_tuning`
(`crates/nova_ship/src/sections/controller_section.rs`) prevents that: it runs
first in `FixedUpdate` (`ControllerSectionSystems::SyncStack`), derives ONE
ship-level attitude loop per root, and writes each live controller a share of
it into its `PDController`. The authored numbers stay put in
`ControllerSectionTuning`, which is what the pass re-derives from when a
controller dies. The smallest live `steering_lag` supplies the stack's base
response.

The pass measures or it does nothing. A root with no finite, positive inertia
and arm yet - the spawn frame before avian has computed mass properties, or a
hull that has lost every live section and is no longer sized at all (see
`publish_hull_radii`) - is SKIPPED, and every controller on it keeps the tuning
it already had. Dividing by a missing arm writes an infinite structural ceiling
onto each `PDController`, which disables the load clamp for that tick.

The ship-level loop, for `n` live controllers:

- authority: the envelope above. Torque SUMS across controllers, with no curve
  and no cap of its own, because the structural ceiling already caps the
  result. Each controller's share is its own fraction of the hull's torque.
- P gain: DIVIDED by `stack_curve(n, 1.5) = 1.5 - 0.5 / n`, which increases the
  effective steering lag so the stack brakes earlier and lands on the commanded
  attitude instead of sailing past it.
- D gain: held at exactly one fastest computer's worth. This is not tuning: `kd * dt`
  crosses 2 at two controllers on the shipped tuning, and past that the PD
  limit-cycles instead of parking (the corkscrew that used to follow a
  released maneuver).

`ship_turn_rate` (`flight/guidance.rs`) then sums the live acceleration shares,
which is why the flight layer is ordered after `SyncStack`. `n = 1` is the
identity case.

The precision division is the one part of the stack that a structure-bound hull
does not pay for: it has no extra authority to spend, so a stack costs it a few
per cent of peak rate and a tick or two of onset in exchange for landing
cleaner. Measured in `flight/tests/stacking.rs`, which prints the table.

### The spinal lance

`Railgun` is the one weapon kind whose aim is the HULL. It fires down the
section's own `-Z`, has no joints and no cone, and that is why it is its own
`SectionKind` arm rather than a turret with a narrow arc: the turret code is
about cones and joints, and a lance has neither.

The whole cycle is one system, `charge_and_fire_railgun`
(`sections/railgun_section/firing.rs`), on the FIXED clock:

- **The commit.** A trigger pull moves `RailgunCharge::Ready` to `Charging`.
  The MAGAZINE gates the commit rather than the shot - committing an empty gun
  would burn a charge for nothing and hide the reload from the player - and the
  shell is spent only once the shot is certain. The section reads
  `RailgunSectionInput` and never clears it, so a held trigger is a gun cycling
  at its own cadence rather than a second mechanic.
- **The safety is LIVE through the charge.** `WeaponsHot` gates the commit and
  is re-read every tick: a gun safed mid-charge dumps the charge, snaps the
  `Charge` cue back to 0 and KEEPS its shell rather than firing it into a
  friendly. That is the only way out of a commit; the trigger has none. A ship
  carrying no `WeaponsHot` (a bare headless rig) fires freely.
- **The charge.** `charge_seconds` runs off `Time`, and the `Charge` animation
  cue is SNAPPED to the gameplay fraction every tick rather than played. Both
  travel times on the shipped `charge_bolt` track are zero for that reason: an
  authored travel time would be a second clock, and the bolt would reach the
  brake before or after the shot it announces.
- **The shot and its recoil, in the same tick.** They have to share one, or an
  impulse applied a tick late pushes a ship that has already moved on from the
  pose it fired in. That is what keeps the cycle in a single system and earns
  its `too_many_arguments` expect. The bore is read off the RAW physics pose
  through `local_pose_in_root`, not `GlobalTransform`, which inside FixedUpdate
  still holds the previous frame's eased render pose. The slug inherits the
  muzzle's full rigid-body velocity, swing included.

The slug is an ordinary `nova_gameplay::rounds` Pierce round with
`layers: u32::MAX`, so `slug_power` alone bounds the depth: it curves in wells,
is charged once per layer through `pierce_remainder`, and needs no second damage
pipeline. `slug_damage` is dealt FLAT to every layer (`hit_bite` does not scale
Pierce), while each crossing costs that layer's MAX health divided by
`pierce_power_multiplier` - and a slug at 15,000 m/s always sits at that curve's 3.0
ceiling, so the shipped 1800 power is 27 reinforced hull blocks.

Nothing that flies is 27 blocks deep, so the optional `rake_radius` spends the
surplus on WIDTH: a sphere of that radius trails the tip, tangent to it, and
everything it sweeps over a body the tip DIRECTLY hit takes the same flat bite
out of the same budget. `RoundRake` carries the arming, per body and for the
slug's life; `sweep_raking` resolves the tip, the trailing capsule and the
charge order in three passes. Omitted, no `RoundRake` is inserted at all and
the slug takes the untouched narrow path. The base lance authors 10 m,
measured against 40 m in `system_railgun_lance`'s stand bank: both spend the
same budget, and the radius chooses whether it goes through the hull or across
its face.

One fixed step of a raked slug, as `sweep_raking` resolves it:

```mermaid
flowchart TD
    T[Pass one: sweep the narrow tip] -->|direct hit on a body| A[Arm that body for the slug's life]
    T -->|passes near a body| M[Nothing - a near miss is a miss]
    A --> S[Pass two: the sphere trailing the tip by its radius]
    S -->|each collider of each armed body| C{Inside the swept capsule?}
    C -->|beside the track| K[Contact at its lateral offset]
    C -->|ahead of the tip| N[Untouched until the tip gets there]
    C -->|already charged| N
    K --> O[Pass three: order by depth, then axis outward, then entity]
    T -->|the tip's own contacts| O
    O --> P[Charge each once through pierce_remainder]
    P -->|power left| S
    P -->|budget empty| E[Slug spent]
```

The capsule test is analytic - the corridor measurement from `corridor_contact`
against the sphere's track - rather than a spatial query, because parry's
`intersection_test` returns false negatives for shallow overlaps against a
capsule this long - a slug at 15,000 m/s sweeps 23 world units of the
capsule parry is being asked about per 64 Hz step, which is 234 m - and the
first
version of the rake, which queried, cut a corridor with its corners missing.
The body's own colliders are the candidate set, so there is no query cap under
the power budget either.

Recoil goes through `apply_linear_impulse_at_point` AT `muzzle_offset`, never at
the centre of mass, so an off-axis lance yaws the hull every time it fires.
`every_lance_puts_its_muzzle_on_the_brake_face` pins the offset to the face for
exactly that reason: it is one number that is silently wrong in two ways at
once - the slug spawns inside the gun, and the torque is off by the same
distance. `every_lance_holds_exactly_one_shell` pins the other half of the
design: capacity 1, a reload of 1, and a reload delay longer than the charge, so
the reload is the tempo.

The lance's sockets (`lance_link_points`, `nova_authoring`) leave the muzzle
face bare. A lance cannot traverse off its own line, so a socket there is an
invitation to bolt a plate into the bore;
`no_lance_sockets_the_face_it_fires_through` holds it.

The pilot-facing half is `nova_hud`'s bore sight
(`crates/nova_hud/src/bore_sight.rs`), the only instrument that says where a
hull points. It traces the bore and walks the crossed sections through the SAME
`pierce_remainder`, ringing each section the shot would destroy - a sight with
its own copy of the pierce math is a sight that eventually lies. It is gated on
`WeaponsHot` and drawn dimmed rather than hidden on an empty magazine.

The AI half is deliberately crude and recorded as such
(`crates/nova_ship/src/input/ai/railgun.rs`): a raider commits when its orbit
happens to sweep the bore across a target it is already fighting, inside about
eight degrees and 60% of the slug's reach, with a per-gun cadence over the gun's
own reload. It does not FLY the shot.

### Docking ports, and what holds a pair together

A dock is deliberately NOT an attachment. Two docked hulls stay two rigid
bodies held by one avian `FixedJoint`, and every part of the mechanic follows
from that: no authority moves, no mass is merged, and either ship can leave.

The code is `crates/nova_ship/src/sections/docking_section/`: `mod.rs` is the
config and the sleeve's state machine, `port.rs` the candidate search, and
`connection.rs` the connection's whole life.

**Finding a pair** (`DockingPorts`, a `SystemParam`). `DOCK` names two SHIPS -
the presser and the ship it has locked - and the game picks the ports. A port
is eligible when it carries no `DockedPort` and is not `SectionInactiveMarker`.
Each pair is then graded on the STRICTEST of the two ports' envelopes, so a
hull cannot loosen another's rules by offering a lax port:

- the **face gap** between the two RETRACTED outer faces, not between section
  origins. A port's face is `(0, 0, -0.5)` in its own frame, because a section's
  outward axis is local `-Z` everywhere in Nova.
- the **opposition** of the two outward axes, within `capture_angle`. Roll about
  the docking axis is not read at all: the ports are cylinders, so a twist is
  not a misalignment.
- the **relative** linear and angular speed of the two BODIES. Absolute speed is
  irrelevant; two hulls holding formation at 2 km/s are stationary to each
  other.

`best_candidate` ranks survivors by `(gap, opposition, first_id, second_id)`.
The two `EntityId`s are the tie-break, so two identical pairs resolve the same
way on every machine and in every replay.

**Making the joint.** `DockingConnectionRequest` re-runs the search - the
envelope is re-read at execution, never trusted from the frame the offer was
drawn in - and spawns ONE connection entity carrying both the
`DockingConnection` record and the `FixedJoint`. The joint is built with
explicit LOCAL frames, taken from the two body poses `(p1, r1)`, `(p2, r2)`
and the midpoint `m` of the two faces:

```rust
FixedJoint::new(first_ship, second_ship)
    .with_local_anchor1(r1.inverse() * (m - p1))
    .with_local_anchor2(r2.inverse() * (m - p2))
    .with_local_basis2(r2.inverse() * r1),
JointCollisionDisabled,
```

Both anchors land on `m`, and the second body's basis holds the relative
rotation the two hulls met at, roll included. Do not use the global
`with_anchor` / `with_basis`: avian3d 0.8 converts a global basis as
`basis * rot.inverse()` where its solver needs `rot.inverse() * basis`, so the
joint holds the capture pose only when the two hull rotations commute. A
belly-up hull against a yawed partner does not, and the joint swings the
partner into the hull. A bare `FixedJoint::new(a, b)` carries
`JointFrame::IDENTITY` and would yank the two hulls into the same origin.
`JointCollisionDisabled` stops the two docked hulls from colliding with each
other: a skin plate or a greeble that reaches past a port face pressed on the
other hull every step, and the contact damage wore both down while they sat
still. Two hulls docked at one station are not joined to each other and
still collide.

Nothing writes a velocity anywhere on this path. The constraint is the physics'
job, so a pair that met while drifting keeps drifting; a hull that had been
zeroed on capture would be a hull the solver has to fight.

**The sleeves.** `DockingSectionState` steers the `DockTube` animation cue. A
free port is `Ready`, with its sleeve halfway out, while the player's `DOCK`
would take it: the tests are the ones that light the DOCK chip (capability,
travel lock, admission, `DockingPorts::best_candidate`). It goes back to
`Retracted` when one of them fails. A capture runs `Extending -> Extended`, and
a release runs `Retracting -> Retracted`. A released port stays `Retracting`
while `DOCK` would still take it, so the sleeve goes in after an undock and
comes out again only on a new approach. The full extension starts only AFTER
the joint exists, so the tubes can never be what holds the ships together. The track is a plain `Translate` on `dock_tube*` nodes: art
only, with no collider growth, which is why two mated sleeves may overlap
without the hulls touching.

**Who lets a dock in.** `DockAdmission::refusal` is the one admission point,
read by the DOCK chip and by the request. A ship target refuses with
`DockRefusalType::Combat` while Hostile, Enemy, answering fire or fighting
(a neutralized target admits). A station target (`StationMarker`) answers by
`station_admission(allegiance, derelict, occupied, owned, hostile)`, in
that order: `StationOccupied` while every live port on its root is held (a held
port is no candidate in the port search; this names the reason so the HUD
can say it), and, to an AI ship (`AISpaceshipMarker`) that is not a hull
parked at the station, while the only free port is the one the station keeps
for the player (`StationKeptPort`, read by `DockAdmission::kept_port`): the
kept port stays the player's, and an AI Dock order waits for another;
admitted for a station the player owns (`OwnedStationMarker`)
or a derelict, on any side; `EnemyStation` for a living station on the Enemy
side (a generated station's side is its civilization's effective relation to
the player, written every frame by `nova_world_base`'s
`sync_civilization_sides`); `HostileStation` for a living station the ship
is hostile to by `ship_hostility` (a Player station and an Enemy-flagged
ship, or a station answering the ship's fire); and admitted otherwise. No
station reads the cargo of the ship that asks: a lawful station
(`LawfulStationMarker`) admits a ship that carries contraband, and its
market refuses the item (see `market_deals_in` in `nova_gameplay`).
`DockAdmission::turns_away` is the two refusals that waiting for a port
does not change: the chart ring and a failed AI Dock order read it.
`FlightVerbHints::dock_refusal` carries a station's line (`<NAME> REFUSES
DOCKING`, `<NAME> DOCK OCCUPIED`) while the travel lock is on it; the HUD
posts it once as a notice (`hud_notice`), not on the speed chip, and the DOCK
chip draws dim. A ship's refusal stays the dark chip.

**The kept port.** The spawn reserves the first Docking section in the
resolved hull as `StationKeptPort`. Freeze and thaw preserve that runtime
reservation. While the player's ship is
not docked at the station, no AI ship that is not a hull parked there takes
it: `DockAdmission` leaves it out of the free count,
and the request (`on_docking_connection_request`) refuses an AI ship whose
pair is the kept port. A kept port section that is lost or switched off keeps
nothing. `DockCorridors::may_take` (`flight/dock_corridor.rs`) adds the
corridor rule: such a ship also never docks where its berth volume (its swept
hull cylinder from the port face back to the capture distance) meets the
kept port's DOCK corridor for the player's hull, the same `CorridorSweep` as
`DockCorridors::plan` (entry, swept hull cylinder, skin). Only the berth is
judged; the world is not cast. With no player ship, or one with no live
port, nothing is blocked; two player ships panic. The DOCK approach picks
only a pair it may take and drops a held pair that turns false; with none,
and no other pair refused by its corridor cast or forecast, it waits off the
station without counting toward the `NoSafeDockPath` bound. Where a pair it
may take is blocked, it holds as on any blocked corridor and fails at the
bound, though the kept port is clear. An approach kept off every free pair
(`keeps_off_every_pair`) takes no dock turn, nor does one still on its
transit, farther out than `dock_queue_reach`, and one holding for a clear
corridor yields the turn to any approach that is not (`dock_turns`), so
neither starves the player's approach. The order layer
(`drive_ship_orders`) gates the one AI station request on the same answer.

Every port of a generated station holds a ship at once: the largest hull
its band sends (`station_visitor`, a measured table in `station_layout.rs`),
docked at any port, stands clear of every other port's DOCK corridor
(`DesignPort::blocked_by`, design data only). That hull docks broadside and
reaches its swept radius off its port's axis, wider than a core, so each
port opens level at the tip of its own arm: struts run out from a mast on
the station's Y axis to a block that backs the port, one arm at most on
each level axis of a level, the port's face past the core and one cell past
the swept radius. Levels of arms stand two swept radii and a cell apart on
the mast, as few as hold the ports. The layout `check` refuses any blocked
pair (`BlockedPort`), and the generator redraws. The first port in a seeded
order is the kept port, `dock_kept`.
Every port, the kept one too, opens only where that hull's DOCK corridor
meets nothing of the station itself, sections and skin plates
(`DesignPort::meets_own_hull`, the live planner's cast on design data): a
port in a recess, or with a rim or deck standing proud of its face, is one
some ships cannot dock at. Turrets never stand in a port's corridor. The
`check` refuses such a layout (`PortIntoOwnHull`). A generated ship opens
its ports proud of its own hull: no section, skin plate or decoration
stands past a port's face, so the port is the hull's foremost point along
its axis (`ShipLayoutConstraintType::PortBehindHull`), and the measured
table `station_visitor` reads holds no hull past its own port.
A generated station carries `station_ports` docking ports at advancement
a: `4 + floor(6a)`, so a station near the origin holds four ships at once
and the most advanced ten. The start ship berths at the kept port; an owned
hull the player left docks where it stood.

**A station is a hub.** A ship holds one connection (`DockedShip`); the port
search names no pair for a ship that already has one. A station holds one
connection per port: each connection to it carries the relationship
`StationDock(station)`, the station lists them in `StationDocks` (Bevy
removes it with the last one) and carries `DockedStation { helm, drives }`,
the station side of `DockedShip`, while it holds any. The station and every
hull docked at it are ONE assembly. A dock between two stations is refused.

**One hull drives the assembly.** `DockingConnection.helm` is `DockedHelmType`:
`Neutral` (a ship dock's start, and the state after a lost holder),
`Held(player)`, toggled by `DockingHelmRequest` from the `dock_helm` binding
(H), or `Station(station)`, set at capture when the partner is a living
station and never toggled: `helm_on_capture` gives a living station its own
helm, a dead partner `Held(player)` (`DockPartnerType::Dead`: a derelict or
neutralized hull, ship or station, read from `DerelictShipMarker` and
`NeutralizedMarker`), and two living ships `Neutral`. A request to
take the helm of a pair with `measurement_fault` is refused, and
`helm_request_admitted` refuses every request on a station-held pair;
handing a held helm back is not refused. For a ship pair the driver is the
holder while `Held`, else the non-player endpoint, else `second_ship`. For a
station hub it is the player holding the helm of its own connection (only at
a dead station), else the station. A station drives with torque alone (its
bridge's attitude loop as the helm wrench) and no thrust, so a station-held
assembly stays where it is. `measure_docked_assemblies`
(`DockingSystems::Assembly`) writes `drives` on every root (`DockedShip` or
`DockedStation`) and a `DockedAssembly` (combined mass, world centre of mass,
velocity, root-frame inertia, reach) measured every tick over N roots, with
the parallel-axis term written out. An unmeasurable assembly logs an error
once, drives no root and sets `DockingConnection.measurement_fault` on every
connection of it; the next measured pass clears it, and a new connection
starts clear.

`DockedShip.drives` is the single gate, read at the FORCE and at every intent
writer, so pilot, AI and scripted order are all held by the same line on the
root that is not driving: `thruster_impulse_system`, the manual balancer, the
RCS writer, the autopilot, the scripted orders (paused, never judged) and the
AI brains all skip it. The HUD speed chip and the dock chips read it too, so
a pair that is not driven never shows a live maneuver. The speed chip
reads `measurement_fault` first and turns to the danger tone with a `DK`
mark, because `drives` alone cannot tell a fault from a hull off the helm,
and shows a quiet `DK` on a pair it does not drive or a station holds. The HELM chip stays on the dock, dark, through
`FlightVerbHints::helm_fault` and `helm_station`, because HELM cannot take
the helm. The interface's Map GOTO refuses only the docking partner: on a
pair the player does not drive, the autopilot's skip holds the GOTO it sets
until the undock. On the driver, the autopilot, the flight authority, the
manual balancer and the RCS budget read the assembly, never the root alone. An AI driver does
not patrol, orbit or fight while docked:
`update_passive_flight` holds the pair on a `Stop` maneuver instead,
and `update_ai_target` clears its target, until the undock hands its route
back where it left off. A driver with no
`DockedAssembly` moves nothing: `thruster_impulse_system` skips it, and the
autopilot, scripted align, manual balancer and RCS writer each log an error
once and skip it. Scripted align aims from the assembly's centre of mass.
`apply_docked_helm_wrench` replaces the attitude torque with one wrench split
over every root: `a = I_asm^-1 tau`, each root gets `I_own a` and the force
`m (a x r)` about the assembly centre of mass. RCS applies `m_i * dv` at each
root's own centre of mass, so a translation adds no torque. The undocked path
is unchanged.

`park_suppressed_docked_helms` re-parks the attitude command of each root that
is not driving on the rotation it actually has, every tick, so a hull that
takes over or is released holds the direction it is already pointing.

**Ending it.** Three paths, and each removes only the connection it owns:

- **the verb** (`on_docking_release_request`): `DOCK` pressed again, from
  EITHER hull of a ship pair or from the ship docked at a station, exactly as
  `ORBIT` pressed again disengages. A station names no single connection, so
  a request addressed to it does nothing; the other hulls docked at it stay
  docked. This is the only
  pilot-facing path, and it is ungated - a capability withdrawn while docked
  must never strand a hull clamped to something.
- **a destroyed port** (`on_docking_port_removed_release`), which frees the
  surviving port.
- **a broken endpoint** (`release_broken_docking_connections`), for a ship that
  is gone entirely.

`nova_ship/src/sections/docking_section/tests.rs` grades the search; the
`system_docking_ports` range grades what the SOLVER does with the joint.

### Meshes and colliders (authorable)

Two authorable knobs decouple a section's look and physics from the default unit
cube (`crates/nova_ship/src/sections/base_section.rs`). Unset content still uses
the unit-cube defaults:

- `render_mesh_transform` (optional, on every mesh-bearing kind; for turrets
  it sits per JOINT in the joint tree) - an offset /
  rotation / scale applied to the section's render mesh child ONLY, so a model
  can be re-seated visually without moving the collider or (for turrets) the
  joint tree. Type `RenderMeshTransform`.
- `collider` on `BaseSectionConfig` (optional) - the physics shape:
  `Cuboid { size }`, `Sphere { radius }`, `Capsule { radius, length }`, or
  `Cylinder { radius, height }` (the last three along local Y). These are
  BUILD-GRID dimensions and stay in engine world units for that reason: a
  collider is what avian receives, and one unit is one cell, 10 m on a side.
  `None` resolves to the unit cube (`Cuboid { size: (1,1,1) }`) - the shape
  every section had before colliders were authorable. `base_section` hands avian
  the authored `density` (tonnes per cubic cell, required in `.nova`), so the
  section's mass is this shape's volume times it (`BaseSectionConfig::mass`).
  `lint_section_config` refuses a density that is not finite and positive, or a
  collider whose mass at it is not; content lint and the load merge both run it.
  The render mesh never contributes. An integral cuboid at least one unit wide on every axis also derives a
  `SectionFootprint` of those dimensions. `read_structure` expands that one
  entity across every occupied cell, and clearance emits one exit lane from
  every cell on its exhaust face. Other collider shapes remain one-cell parts.

## Building a ship

A `SpaceshipConfig` (`crates/nova_scenario/src/objects/spaceship.rs`) has a
`controller` (`None`, `Player`, or `AI`), an `allegiance`, a `capabilities` set
(what this spawn is permitted to do), a required `inventory` stock, a required
`lootable` flag and a required `credits` balance. Stock must fit the resolved
hull's cargo at 100 kg per hull section; lint rejects heavier stock and load
fails if it escapes lint. `lootable: true` permits Take while docked even when
the ship was not neutralized, and with controller `None` it spawns the ship as a
derelict (`DerelictShipMarker`, systems inactive); `credits` funds Buy and Sell against real stock.
A `design` is a `ShipDesignSource`, either an `Inline` `ShipDesign` or a
`Prototype` naming a catalog design by id and this spawn's own
`section_patches` over it. The design holds the cockpit `voice`. Its
`warn_hull_fraction` is required; any cue not named is silent. A dependent
mod's `ShipPresentation` replaces the whole voice, not just the cues it names.
The ship or station spawn owns its `look`. In a typed spawn use
`look = { style = "base/industrial" }`; in `spawn_ship` or `spawn_station`
use `style = base/industrial`. When omitted, the hull has undressed cladding
and no decoration. A generated spawn can also name a faction palette. Saves
keep the look and voice with the hull.

The design lists `SpaceshipSectionConfig`, each placing a section at a `position` +
`rotation` relative to the ship root. That `position` is the one authored vector
that is not a distance: it is a BUILD-GRID CELL, so it stays a bare `Vec3` of
engine world units and sections stack by whole cells of 10 m. It comes with a
`source` (`Inline`, or `Prototype` with its own `SectionConfigPatch`). The
player config carries the input mapping (section id -> key/gamepad bindings)
and nothing else, and refuses an unknown key rather than dropping it; the AI
config carries `patrol`/`patrol_stops`/`orbit`/`leash`/`engage_delay`.
`patrol_stops` names, one per `patrol` waypoint, the seconds the AI holds
station there before the next leg; `patrol_stops_fault` is the shared check
lint and the spawn both run against a mismatched length or a negative or non-finite stop.

Spawning: the base scenario bundle gives the root `RigidBody::Dynamic`; the
spaceship object adds `SpaceshipRootMarker`, and an observer
(`insert_spaceship_sections`) spawns each section as a direct child. Every
section gets `SectionMarker`, its `Collider` (the authored `collider` shape, or
a unit cube by default), `SectionLinkPoints`, `ConnectedTo`, and `Health` (`base_section` in
`sections/base_section.rs`), so the ship is one rigid body whose child colliders
each carry their own health.

See the block ship builders under
`crates/nova_authoring/src/base_content/ships/` for complete generated examples,
and `webmods/the-ledger/ledger_ships.nova` for hand-authored ships built
out of modelled parts a mod brings with it.
The editor (`crates/nova_editor`) assembles ships interactively using
`preview_section`, which has no health or rigid body and never enters the
damage pipeline. A part placed from the gallery is a `Prototype` reference from
the moment it lands (`spawn_section_node`), and stays one when it is tuned:
`inspect::edit_section` applies the current patch, hands the edit a whole
config, then asks `SectionConfigPatch::between` for the delta back and keeps the
`Prototype` source with that patch. `between` is the checked inverse of `apply`
- it re-applies its own result and compares - and returns `None` when the edit
is outside what a patch can say (a different kind, a muzzle the prototype does
not carry), which is the only case that falls back to an `Inline` copy. So the
editor never keeps a second list of which fields the patch reaches.

The same crate builds new instances of a section on a bench
(`crates/nova_editor/src/asset.rs`). Assets > + > Sections copies a prototype
or a plain hull into the mod and opens it as the document: the root holds the
`Content`, and the collider, mesh and each link point are nodes under it. Sockets
are `SocketNode`s with a `Transform` in cells, so the gizmo moves them on a 5 m
grid and a move is one undo step; `lowered_item` writes them back to `link_points`.
A project section reaches `GameSections` for the session through
`sync_project_sections`, not through a merge, because a merge refusal during
`GameStates::Playing` is fatal. The registrations go on leaving the document.

### The derived skin

The game derives cladding for ships and stations. Nothing authors a plate:
`spawn_ship_skin` (`sections/shell_skin.rs`) reads the finished section batch on
the same `Added<SectionLinkPoints>` edge the integrity graph is built off,
buckets the sections into cells (the lattice is read off the sections, so a hull
mirrored about its centreline is not cut in two), and derives one plate per cell
of outer surface. The cells around it give each plate a `ShellShape`
(`sections/shell_shape.rs`): a LEVEL (half a cell, or a whole cell beside
structure the skin climbs), a foot and a `ShellEdgeType` per edge (a chamfered
rim, a fold or a skirt round a convex hull edge, a stair ramp and its end, or a
wall), and four soft corners averaged over the cells that share them and held
at the level against a wall. Two plates
read what they share the same way, so their surfaces meet. A plate never peaks
in a point: its top is a level plateau cut down by straight chamfers, and a
staircase of cubes is clad as one ramp. The same structure always gives the
same skin.

- The skin clads open socket faces, except where an exit keeps the space clear.
- A plate is a `SectionFixture` (`sections/fixture.rs`): `Collider`, `Health`,
  density and `HealthIsolated`, but no `SectionMarker`. So it never joins the
  integrity graph, never counts toward the ship's health, never wears a
  section's damage effects (`owning_section` in `damage_cracks.rs` stops its
  ancestor walk at the first fixture), and never reaches the palette. Losing one costs the ship nothing it can
  DO - which is the line between a fixture and a section.
- Each plate is a CHILD of the section it clads, so a destroyed section takes
  its own cladding down with it and nothing has to hunt the plates of a part
  that no longer exists.
- On a LIVE ship, derivation runs at spawn and nowhere else. The skin is a pure
  function of the structure, so re-running it would grow back whatever combat
  blew off; `shed_dead_fixtures` takes a spent plate away and nothing puts it
  back.
- A spent plate LEAVES rather than vanishing, the same finale a destroyed
  section gets. `shed_dead_fixtures` (`sections/fixture.rs`) drops its `ChildOf`
  where it stands, promotes its world pose to a local one, and gives it a kick
  outward from the hull, a tumble and a `TempEntity` timer - inheriting the
  ship's motion through `inherited_motion`, so cladding does not hang in space
  while the hull flies out from under it. It is the SAME entity, so the meshes
  drawing it and the greebles standing on it come along untouched. Its
  colliders do not: shed cladding is DEBRIS - kinematic and untouchable -
  because a hull wears hundreds of plates and a dynamic body per plate is the
  cost a dying section already refuses.
- The shed is CAPPED and runs on the FIXED STEP, in the phase the deaths
  arrive in. `SHED_TICK_CAP` bounds it to 24 fixtures a TICK and `ShedBudget`
  bounds it to 48 a FRAME; the rest are deferred, never dropped, because
  shedding is what removes the `ChildOf` a plate is matched by, so a deferred
  one matches again next time. Two caps and not one, because a frame recovering
  from a long stall banks up to 16 fixed steps (`Time<Virtual>`'s 0.25 s
  `max_delta`) and pays for all of them at once - and the frames a hull loses
  its skin in are exactly the ones a collapse has already made the longest. A
  deferred plate still wears its collider, so a piercing round crossing it
  still burns a layer.
- `ShipSkinPlugin { render }` is split at the render line, not at the look line:
  the derivation and the shed are gameplay and run headless, and `render` gates
  only the meshes hung on each plate by the `dress_skin_plate` observer.

Cladding is OPT IN. The derivation reads a hull as unit cells, which the
catalog's cube sections are and the modelled parts a mod brings are not.

#### The editor's live preview

The build view clads the ship being ASSEMBLED, and it re-derives rather than
spawning once: `sync_editor_skin` (`nova_editor/src/skin.rs`) runs after
`sync_placement_ghost`, hashes the structure it is about to read, and respawns
the whole skin when that hash moves. Nothing is patched and nothing is
diffed - the derivation is a pure function, so throwing the plates away and
asking again is both the simplest answer and the one that cannot drift. On a
384-plate ship a reflow costs about 2 ms and an unchanged frame about 0.1 ms;
a real build is an order of magnitude smaller than that, and the ghost only
travels in whole cells (placement mates sockets), so dragging a part does not
re-derive per frame.

Two things it does differently from the spawner:

- The part UNDER THE POINTER is structure, while its placement is legal. That
  is the feature: a hull is dragged about under the skin and the cladding
  closes around it before the click. A REFUSED ghost contributes nothing - it
  will not be built, so cladding it would draw a ship that cannot exist.
- A preview plate is DISPLAY ONLY: `ShipSkinMarker` and a pose, so the shared
  `dress_skin_plate` observer still draws it, but no `SectionMarker`, no
  `Collider` and no health. The placement solver never counts one as a part,
  the pointer never hits one, and the `P` pipette cannot arm one.

Both readings go through `read_structure` (`shell_skin.rs`), so the lattice the
editor clads on and the lattice the flown ship clads on cannot drift - and the
build state carries the toggle into the `ShipDesign`'s `presentation` the
scenario spawns, so what you see in the editor is what you fly.

#### The plate vocabulary and skin styles

The derivation works out far more than it keeps. `read_plates`
(`sections/skin_reading.rs`) is a SECOND PASS over the finished plates that reads
it back out as a `PlateReading` each: which way the plate faces, what its top is
shaped like (`Flat` / `Step` / `Ridge` / `Peak` / `Brink` / `Spur`),
which way it falls away, how enclosed its cell is, how long the run of like plate
through it is and which way that run points, how far it is from the end of that
run, how much of its cell it fills, how deep the structure under it goes, and how
close the mouth of a fitting is. The plates are the whole input - their cells are
the clad set, `cell - anchor` is the face each shows - so a reading cannot drift
from the skin it describes. It costs about 0.6 ms on a 384-plate ship, against
1.6 ms to derive the skin itself.

The FALLING PLATE is several reliefs and not one, which matters because it is
most of every ship. An edge falls for exactly one reason - open space stands
across it, so the top chamfers down or folds round the hull edge - so counting
the falling edges of a half-cell plate says how many ways it falls: none is
`Flat`, one is a `Brink` (the straight edge of a hull), two opposite is a
`Ridge` (a run one cell wide), four is a `Peak` (a lone cell), and any other
count is a `Spur` (a tip or an outer corner). A whole-cell plate is a `Step`
whatever its edges do. Summing the directions of the corners beside a falling
edge and turning them by the plate's own rotation gives `PlateReading::fall`, the
OUTBOARD direction - a cardinal on a `Brink`, a diagonal on a corner, and zero
where a plate falls two ways and cancels.

A `ShipStyleConfig` (`sections/skin_style.rs`) is CONTENT resolved by id out of
`GameStyles`, exactly as a section prototype resolves out of `GameSections`. It
carries a `StylePalette` - a `SurfaceFinish` for the plate `top` and one for its
`wall`, the hidden floor keeping an engine finish - a list of decoration
fixtures, each with a model `AssetRef`, a health and a collider, and the
`greeble_rules` that place them. The mod merge routes `ContentDeclarationType::Style` into
`GameStyles` with the same last-wins overlay every other kind gets, so a mod
restyles a base look by declaring its id. Physics density is not authored:
every piece stands at `DECOR_DENSITY`, the same as the cladding it sits on.

`greeble_rules` is a `GreebleRules` (`sections/greeble_solver.rs`): LINK TYPES,
each with the link types it `connects` to, and GREEBLES, each with a `fixture`
(or `None` for empty space), a `weight`, a `rotate` set of quarter turns, a link
type on each of its four link points (`up`, `right`, `down`, `left`), `near`
terms and a `max_count`. `ShipStyleConfig::compile_greebles` checks the rules
and resolves each fixture id once; a fixture whose collider is wider than one
cell across the plate (`x` or `z` above 1) does not compile, because no plate
can seat it. A rule set that does not compile is an Error
at `content lint`, and the merge drops the style with an `error!`. Lint and
load reject a ship or station spawn that names a style the catalog lacks.
A style with no greebles places no decoration.

The solve has three parts, each in its own module:

- `skin_surface` (`sections/skin_surface.rs`) reads the finished plates as a
  QUAD GRAPH: one cell per plate, four edge slots per cell, and across each slot
  the plate that continues the surface and the slot of it that faces back. It
  finds the neighbour by the same branches `boundary_heights` reads to shape the
  plate, so the graph cannot disagree with the skin. The slot frame turns the
  same way on every face: `up` is `link_point_up` of the out face and the slots
  run clockwise seen from outside.
- `solve_greebles` places one greeble variant on every cell: bitset domains,
  arc consistency over the slot links (a slot with no neighbour accepts any link
  type), the cell with the fewest variants next, and a weighted draw scaled by
  the `near` terms already in range. A `near` factor of 0 is a hard ban in both
  directions; `max_count` bans a greeble everywhere once it is reached. A
  contradiction restarts with a derived hash up to `GREEBLE_RESTARTS` times; then
  one solve runs without the greebles that carry a FORCING link type (one that
  cannot face empty space) and logs a warning. A player-built hull is a valid
  runtime condition, so that solve is a fallback, not a hidden authoring error.
  The solve also takes a `fits` test that trims each cell's starting domain:
  `solve_seated_greebles` keeps a fixture variant on a plate only when
  `ShellShape::seated` can fit that plate to the variant's turned collider
  footprint (`decor_footprint`), and only when `DecorKeepOut` admits the
  piece and its seated plate: clear of every docking port's DOCK corridor
  (`DesignPort::corridor` for a hull as wide as this one, its port foremost)
  and inside the room the bare hull, sections and unseated plates, takes about
  each port (`PortExtent::holds`). Decoration never makes a hull reach past
  its own port or stand in a corridor, so it never costs a dock; the station
  layout and the parking rule judge the bare hull (`design_envelope`) and stay
  true live. Every caller builds the keep-out from each section's config
  (`DecorKeepOut::of`); a hull with no port, or a test fixture with no
  configs, takes `DecorKeepOut::portless`.
- `solve_decor` (`sections/skin_decor.rs`) turns the answer into a
  `DecorPlacement` per dressed plate: the fixture, and the quarter turn about
  the plate's own out axis that points the model's `+Z` at the slot holding the
  greeble's `up` link point. It runs BEFORE the plates are meshed, and replaces
  each dressed plate's shape with its seated one.

THE PLATE FITS THE PIECE. `ShellShape::seat` is the reach of the plateau from
the cell centre, in `SEAT_STEPS` (1/64 cell) steps, toward each edge. A plate
with a seat steepens every chamfer, ramp end and corner cap that cuts into
that rectangle until it clears the plateau, up to `STEEPEST_SLOPE` (a cell of
drop per seat step). Every fall is measured from the edge or corner it drops
to, so steepening never moves a foot or a corner height: the plate still meets
its neighbours at its feet and corners. The profile along a shared edge can
still change near its ends where a steepened fall perpendicular to it reaches
the edge, so a rim can jog at a seam beside a dressed plate.
`ShellShape::seats` is the exact check: the seat plane is the flattest top
plane at the centre, and every top plane must stand on or above it at the
footprint's four corners. A piece the steepest slope cannot seat is left off
that plate by the solve, never placed over a crease; `skin_report` counts any
placement that does not seat as `unseated`, and the base hulls report none
(`crates/nova_authoring/tests/base_hull_greebles.rs`). A re-clad seats the
pieces of the BEFORE hull too, so the plates that keep their pieces also keep
their shape.

DETERMINISM. The seed is `greeble_seed(style id)`, an FNV-1a hash of the id
alone, and every draw also hashes the plate's own key (its cell and out face).
FNV-1a is hand-written because `DefaultHasher` is not promised to be stable
across releases of the standard library, and a ship that came back wearing
different antennae after a toolchain bump would break the promise the derived
skin exists to keep. The structure is NOT in the seed, so an edit changes the
draws only where it changes the plates and their links; the editor re-solves on
every structure change without the whole hull flickering. A re-clad keeps the
pieces on the plates it keeps and solves only the plates it lays, so a link
across the edit boundary is not checked against the kept piece.

A decoration is a `SectionFixture` like a plate, and a child of the PLATE, one
level further out - so a plate shot off takes its greebles, and
`damage_cracks`'s `owning_section` walk stops at the first fixture it meets
whichever of the two it started under. The base game generates its greeble models from committed JSON recipes
(`scripts/gen-greebles.py`), and the mod-facing format is documented in
[Ship skin styles](https://alexjercan.github.io/nova-protocol/create/styles/).

The readings above are diagnostics only: the solve reads the surface graph,
never a `PlateReading`. Hull edits change the distribution of plate shapes;
a fixed catalogue-wide tally does not describe the live hulls.
A plate on a run one cell wide falls on both sides, so a frame of one-cell runs
is ridges, peaks and spurs with almost no flat plate. The surface graph does not
care: every plate is a cell, and a greeble's link points decide where it goes.

Both `spawn_ship_skin` and the editor's `sync_editor_skin` log that histogram plus
a per-fixture tally of the plates each fixture took (`decor_tally`) at debug.

## Integrity: damage -> disable -> destroy

The destruction stack is nova's own, in
`crates/nova_gameplay/src/integrity/`, with the ship adapter in
`crates/nova_ship/src/sections/integrity.rs`. `NovaIntegrityPlugin` composes
nine generic pieces, and the ship adds its own `ShipIntegrityPlugin` on top:

- `health.rs` - the hit-point store: `Health`, `HealthApplyDamage` and the
  `HealthZeroMarker` its observer adds at zero.
- `core.rs` (`IntegrityCorePlugin`) - the generic disable/destroy core, plus
  the contact impact damage, taken from the impulse avian's solver settled on
  and spent only on the approach above a universal 10 m/s safe contact speed.
- `erosion.rs` (`DamageLevelPlugin`) and `carve.rs` (`DamageMarksPlugin`) - the
  two damage READINGS, below.
- `spew.rs` (`CarveSpewPlugin`) and `chunk.rs` (`CarvedChunkPlugin`) - what a
  carve leaves behind: dust from every carve, and a real rigid body wherever a
  cut actually severed material.
- Ship-owned `ShipIntegrityPlugin` (`nova_ship`, not one of the nine) - derives
  the section graph, handles disabled sections, rolls section health up to the
  ship root, and collapses a root that falls below its
  `StructuralCollapseThreshold`.
- `explode.rs` (`ExplodablePlugin`) and `pyre.rs` (`PyrePlugin`) - what a
  destroyed body DOES and what it LOOKS like: the wreckage that drifts away,
  and the fireball it drifts out of. See
  [How a body comes apart](#how-a-body-comes-apart) below.
- `neutralize.rs` - combat-death: fires `OnNeutralized` when a ship stops
  being a threat.

Graph build: every section prototype authors local `link_points` with an id,
position, and outward unit normal (and a `skin` mode the graph ignores; see
[The derived skin](#the-derived-skin)). When avian links a collider to its body
(`ColliderOf`), `ShipIntegrityPlugin` transforms those points into ship-root
space. Coincident points with opposed normals become symmetric `ConnectedTo`
neighbor edges. IDs are for diagnostics and UI, not compatibility. A malformed,
ambiguous, or disconnected graph is rejected as a whole; collider contact and
center distance never create fallback edges. `SpaceshipRootMarker` requires
`IntegrityRoot` AND `DamageMarks`: a ship's hits belong to the ship, not to
whatever collider stopped them, because a crater has to cross the seams between
the plates and sections it reaches. Asteroids are not in the graph at all - a
rock carries no `Health` and no `IntegrityRoot`, only `DamageMarks`, and its
death is decided by its own remesh (see
[Scenario engine](scenario-system.md)).

### How a body comes apart

Nothing computes geometry when something dies. A destroyed `ExplodableEntity`
DETACHES: it comes off its parent, becomes a rigid body of its own carrying the
art and the collider it already had, takes an outward kick sized by how deeply
it was buried and a spin, and despawns on a timer (`PIECE_LIFETIME_SECS`). A death moves entities and clones
one collider handle, which is why the module has no fragment budget and no
spawn queue - there is nothing left to ration.

The FIREBALL is the other half, and it is a separate plugin because it rations
what `explode` does not. `pyre.rs` observes the same destroy marker and spawns
two hanabi instances - a core and its ejecta - at two authored sizes: a section
burns at `SECTION_PYRE`, a whole hull at `HULK_PYRE`.

A section is the same size on every ship, because a build-grid cell is. A HULL
is not, so `HULK_PYRE` is the look and the dying root's `IntegrityEnvelope` is
the size it is drawn at: every length is multiplied by the hull's containment
radius over the 55.2 m reference hull the look was cut on, and the flash by the square
of it, because lumens stand in for a burning surface. The shipped hulls run
from 0.88 on a skiff-sized hull to 3.52 on a carrier-sized one, so a carrier's debris
reaches 479 m rather than ending 58 m inside its own wreck. Durations and
particle counts are NOT scaled: a bigger ship does not burn for longer, and the
count is what the frame budget was written against. A body that publishes no
envelope gets the authored death rather than no death.

Hanabi bakes a `Gradient` into the asset, so a baked size curve cannot be
multiplied by a per-instance property. Every size curve in `pyre.rs` is
therefore an expression over the particle's own normalised age, built by
`key_curve` from the same keys a gradient would hold, and multiplied by one
`hull_scale` property written per death - the same shape the railgun wake uses.

Almost nothing about those graphs is built at the death. `warm_the_pyres` runs
in `Update`, on the first frame that has all three of a cold store, a tier that
draws particles at all, and an active camera - and it does the whole job: the
four graphs, the shared soft-dot mask, and one hidden instance of each graph.
The instance is the part that matters, because `bevy_hanabi` generates a shader
from a spawned INSTANCE and never from an asset, so a warm-up that only filled
the asset store left the WGSL to be generated on the collapse frame. Those four
are silent, invisible, and despawned the next frame. A tier with particles off
builds none of it and lights nothing.

`Update` and not a state transition, because deaths are not confined to
`Playing`: the main menu's backdrop is a scenario whose whole loop is a torpedo
erasing a ship, and that backdrop raises its camera frames before its first
death. The tier is settled well before the gate opens - the settings pass
applies in `PostStartup` and again on change, both inside `SettingsSystems`,
which the warm-up orders itself after - and the cold store is what lets a tier
RAISED from the pause overlay reach the warm-up, which no `OnEnter` carries.

The camera is a requirement and not a preference. hanabi gives every live
instance a row in one `BufferTable` of draw arguments and reconciles that table
only on a frame that has a view, so four rows taken and given back with no view
in between leave it allocating a 60-byte buffer and writing 80 bytes into it: a
panic in the render schedule at boot. Warming in `PostStartup` is exactly that
shape, because that is before any scenario has spawned a camera.

The ALMOST is one pipeline. A hidden instance is compiled and gets its two
compute pipelines, but `bevy_hanabi` specializes the RENDER pipeline only for
entities a camera can see, so the first death of a run still creates one. The
windowed game compiles it on a worker and draws the effect when it is ready
(`crates/nova_gameplay/src/pipelines.rs`). Warming that would take a VISIBLE instance, which a warm-up is not: these are hidden exactly so that
nothing draws them.

What a death still mints is instances, so this half DOES need a budget. A
compartment death is QUEUED, and the whole frame's batch is spent at the end of
it: `6 * sqrt(condemned / 53)` fires, floored at six and capped at 48, picked by
farthest-point sampling over where the deaths happened. The reference is the
53-section reference hull the look was cut on, so an ordinary frame still lights the
six it always did, a 720-cell corridor lights 23 and a whole carrier 38. The
sampling is the half that matters: deaths arrive in section-graph order, so the
first six of a collapse are six fires in one shoulder of the wreck - the chain
has to be cut from the batch and spread over it, not taken off the front. A
root's own fireball is never queued and never dropped, because that is the one
the whole death reads as. Material has the last word -
`IntegrityDestroyMarker` is a shared seam that an exhausted asteroid also
raises, and rock does not burn.

Four properties follow from that, and each is load-bearing:

- **Destructibility is SEMANTIC.** It is `ExplodableEntity` plus the destroy
  marker, never where a `Mesh3d` happens to sit. A section carries its health,
  its collider and the marker on a gameplay root while its art hangs off
  `SectionRenderOf` descendants under a gltf `WorldAssetRoot`, so anything
  gated on `Mesh3d` at the gameplay entity finds nothing on any section ever
  shipped. Detaching asks about neither: the children come across whatever they
  are, and the COLLIDER is what says a body can be one.
- **An `IntegrityRoot` is excluded.** `ExplodableEntity` propagates to parents,
  so a root carries it too - and detaching a root would take the whole
  structure off at once and bypass every node's own death. The test names
  `IntegrityRoot` rather than `SpaceshipRootMarker` because a severed wreck and
  an asteroid husk are roots that are not spaceships, and because this layer
  stays free of anything `nova_ship` owns.
- **The plates and greebles ride the wreck out, their colliders do not.** Every
  direct child moves, still bolted on, which is what a piece breaking off a
  hull looks like and is cheaper than making each one its own body. The
  colliders are stripped on the way, because avian attaches every collider
  under a rigid body to that body: a section wears a plate per face and
  greebles per plate, so a wreck that kept them is one body with dozens of
  shapes, times every section a collapse kills in the same frame. The section's
  own collider is the shape the wreck is.
- **A piece is born inside the body it left,** which is a dynamic body spawned
  interpenetrating another - something the solver fixes by shoving hard. So it
  takes the same `ChunkGrace` a carved rock chunk takes: kinematic and
  colliderless until it has drifted clear.
- **How far clear is measured on the piece, not on the constant.** A piece has
  to cross the structure standing over it, plus its own reach, plus 10 m of
  daylight. The kick and the grace window are both multiplied by the square
  root of that distance over 10 m (`clearance_scale`), so the SLOWEST piece is
  exactly outside as its window runs out: a plate off the skin leaves at 20 to
  50 m/s and is physical in half a second, while a section 97 m inside a
  capital leaves at over 100 m/s and stays a ghost for 1.7 s. The depth comes
  from `IntegrityEnvelope`, which the layer that owns the body publishes - a
  hull from its live containment radius, a rock from its own.

There is NO FALLBACK for a body with no collider: it leaves nothing behind and
logs an error, and `system_destruction_finale` asserts that branch never runs
on shipped content. A refusal rather than a stand-in, because a stand-in looks
like SOMETHING - a body that had silently failed to come apart would be
indistinguishable from one that came apart badly.

What the frame SOUNDS and FEELS like is grouped the same way, by the STRUCTURE
rather than by the place. An impact or a destruction cue - the explosion, the
surface hit, the camera kick and the spark burst - is throttled on its
`CueGroup` (`nova_sound::mixing`), which is the nearest `RigidBody` at
or above the entity the event named: a section, a plate, a health node and an
asteroid's collider node all hang under one. A severed fragment, a rock and a
torpedo each resolve to their own body, so each is its own event, and only a cue
with nothing physical over it falls back to a 60 m world cell (`SFX_AREA_CELL`,
six world units). That cell used to be the whole rule, and a cell is about the
size of a small hull, so it was the same mistake in both directions: a carrier
collapse spanned two dozen cells and threw 25 trauma kicks in the frame it came
apart - the pile-up the throttle exists to stop - while two hulls dying a few
metres apart shared one death. The same collapse throws 3 kicks now.

WHERE it plays is the other half. A death is emitted from the body's centre of
mass, not from the section that happened to be raised first, because the
sections a collapse raises first are the ones nearest the wound and not the ones
a listener is watching let go. A HIT still plays at the contact: that is a real
place on a hull the listener can see being struck. Audio and juice share one
resolver, so a collapse is one explosion and one kick from the same point.

Editor placement mates the same sockets, so the editor cannot build a ship the
graph would reject. `snap_placement` (`nova_ship::sections::link_points`) poses a
part from one mate: the two sockets become coincident and their normals opposed,
which leaves only the ROLL about that axis free - the builder's choice, alongside
which of the part's own sockets does the mating.

That roll has a defined ZERO, and it is what makes one part usable on every
other part. Each socket carries an implied up vector, `link_point_up(normal)`:
ship up (+Y) projected onto the socket's plane, or forward (+Z) on the sockets
that face +-Y. It is DERIVED from the normal rather than authored, so two parts
that never met agree on it without anyone writing a second vector, and
`snap_placement` mates the two socket FRAMES rather than just the two normals.
Aligning normals alone leaves the roll to whichever axis a shortest-arc rotation
happened to sweep about - and for a socket facing exactly opposite the part's
own, to an arbitrary perpendicular.

The other half is the normals themselves. An authoring tool that derives a
socket from part GEOMETRY gets whatever angle the neighbour happened to sit at,
so `cardinal_axis` snaps the derived normal to the nearest axis. It is
antisymmetric (`cardinal_axis(-d) == -cardinal_axis(d)`), so both ends of one
authored edge stay exactly opposed and no existing mate is lost. Without it a
modelled pod faced its fuselage 36 degrees off -X and anything mated onto that
socket arrived tilted by exactly that much - which is what made parts look like
they only fit the craft they were cut from.

`box_link_points(size)` is the general face-socket helper
(`unit_cube_link_points` is `box_link_points(Vec3::ONE)`). A part authored at its
own size mates against a part of any other size, because the sockets meet face to
face and the roll comes from the axis alone; `base/pdc_kinetic_turret_section` (and
its `base/pdc_pierce_turret_section` twin, the same gun with a different round) is the
shipped example - one compact mount that fits every hull, replacing ten per-craft
copies of the same gun.

`candidate_link_point_mates` reports geometric candidates without requiring
one mate per socket or a connected hull. Editor snap still needs a free,
unambiguous socket. Collider overlap and newly blocked exits warn beside the
ghost but do not stop the click.

Editor Play starts ordinary ships with all authored sections on one compound
body at their authored poses, even if some overlap or have no socket connection.
Only mutually unique mates carry structural connections. Damage can still split
the hull into wreck fragments. Play does not clear an exit, add a controller or
add thrust. Package, installed and loose loads, content lint and file Problems
keep their strict hull checks. Station checks, generation and live refit are
unchanged.

`scripts/cut-obj-into-parts.py` proposes candidates for freshly cut parts: two
parts whose bounds meet at a seam and overlap across it get one socket each at
the centre of that shared face, written into the part manifest as `link_points`.
A recipe part can author its own list instead (in ship space, like every other
recipe coordinate), which replaces the generated one. They are candidates for a
human to judge - shipped gameplay sockets stay hand-authored in `nova_authoring`.

Damage flow:

1. A hit triggers `HealthApplyDamage` (`nova_gameplay::integrity::health`);
   its observer subtracts the amount and adds `HealthZeroMarker` at zero. The amount also bubbles up `ChildOf`, clamped to
   what the section actually had left - so overkill on one section cannot kill
   the ship (a 1000 hit on a 100 hp section costs the root 100). `apply_damage`
   also takes an `at: Option<Vec3>` and records a mark there, so a hit says
   WHERE as well as how much; the ram path passes the rammer's transform.
   A crash carries on: `deal_contact_impact_damage` steepens the ram formula
   with the speed over the safe contact speed (`crash_severity`), and what the
   struck collider cannot absorb goes from a plate to its section and through
   `ConnectedTo`, nearest section first. Weapons do neither.
2. Zero health -> `IntegrityDisabledMarker`. A depleted ship section is destroyed
   at any graph degree. The leaf rule remains for healthy sections disabled by
   final structural collapse.
3. Destruction prunes the node from its neighbors' lists. If surviving structure
   becomes disconnected, the controller-bearing component keeps ship identity
   and every other component becomes an inert dynamic wreck body.
4. `aggregate_ship_health` keeps the root's `current` equal to the sum of its
   living sections, over a `max` that is PINNED - a running maximum, never
   re-derived from the survivors. A destroyed section despawns, so a live
   denominator would make the HP bar fill up as a ship is shot apart (150/1100
   reading 100/100) and would make any fraction of it rebound. It is a running
   maximum rather than a set-once pin because a ship's sections can land across
   several frames.
5. At or below its `StructuralCollapseThreshold` (the engine default 0.05 on a
   ship, `STATION_COLLAPSE_THRESHOLD` 0.5 on a station; a scenario breaks a
   hull earlier with an `OnDamage` handler on `hp_fraction`) the root gets `StructuralCollapseMarker` and the ship starts
   TEARING ITSELF APART, rather than dying on the spot: `cascade_structural_collapse`
   disables every section still standing and hands them to steps 2 and 3 above.
   The extremities are leaves, so they go first and burst their debris; the
   prune turns their neighbors into leaves, and those go on the next frames.
   The wreck peels from the outside in instead of vanishing - how long that
   takes is the remnant's DEPTH, so a chain peels from both ends over several
   frames while a shallow remnant whose sections are all already leaves goes in
   one. Every section's own debris burst fires either way.
6. The ROOT dies last, and of the same rule. Each destroyed section leaves the
   sum, so step 4 walks `current` down to zero on its own; with no structure
   left the recompute marks the root `HealthZeroMarker` and the ordinary chain
   destroys it, which is what fires `OnDefeated`/`OnDestroyed`. That is also
   the standalone backstop for a last section removed WITHOUT a damage bubble
   (a direct destroy, a detach), which nothing else would mark, and it is what
   threshold `0.0` reduces the whole rule to.

**The no-progress override.** Disabling a section costs it no health - only
DESTRUCTION takes it out of the root's sum - so a remnant with no leaf never
drains. Four hulls mated in a ring each keep two neighbors, none ever becomes a
leaf, nothing is destroyed, `current` never falls and the root never dies: an
immortal disabled hulk. So the leaf rule is treated as a preference for the
ORDER a wreck comes apart in, not a correctness requirement. A cascade tick
that disables nothing new AND does not see the standing-section count fall is a
stall, and the most leaf-like survivor is destroyed whatever its neighbors.
Breaking one node out of a ring leaves a chain, so the ordinary cascade
resumes and the peel is kept everywhere it is possible. Progress is measured as
that count FALLING rather than against a frame budget, because the cascade's own
gaps are irregular while a count that fell is direct evidence a section died.

A severed wreck fragment persists until its last section breaks or the
scenario ends. Its sections keep the same percentage of remaining integrity,
with a maximum of 25% of their intact value. `SectionInactiveMarker`
disconnects every controller, thruster and weapon from the command bus.
When a section breaks, the integrity graph removes it without producing
salvage, another piece of debris, a defeat event or a destruction effect.

Fragments inherit rigid point velocity and receive a momentum-balanced kick
away from the cut. The raw speed is the fragment's containment radius over
two seconds, with a minimum of 10 m/s. Fragments have no allegiance or control.

A ship is disabled progressively, so a collapsing ship can keep shooting for a
few frames; its weapons stop as their own sections go. That also means the
unified defeat edge usually comes from `neutralize.rs` partway through the
peel, and the root's later destruction fires only `OnDestroyed` - `DefeatedMarker`
is what keeps `OnDefeated` to exactly one.

Structural collapse is a MATERIAL test and stands apart from neutralization
(`neutralize.rs`), which is a CAPABILITY test: a ship can be out of the fight
with a sound hull (a derelict to board, salvage or let limp away), and a ship
can collapse while its guns still work.

The cascade a single section walks through:

```mermaid
flowchart TD
    A[Section takes damage] --> B[Integrity drops]
    B --> C{Zero health?}
    C -->|No| A
    C -->|Yes| F[Destroyed]
    F --> G[Pruned from neighbors]
    G --> H{Graph still connected?}
    H -->|No| P[Detached components become wreck bodies]
    F --> I[Root current re-aggregated over a pinned max]
    I --> J{At or below the collapse threshold?}
    J -->|Yes| K[Every standing section disabled]
    K --> Q{Leaf?}
    Q -->|Yes| F
    Q -->|No| E[Inactive until pruning makes it a leaf]
    K --> L{Nothing destroyed this tick?}
    L -->|Stalled| M[Destroy the most leaf-like anyway]
    M --> G
    I --> N{No sections left?}
    N -->|Yes| O[Ship dead]
```

## Damage is two readings

Health decides when something dies. It cannot decide what the wreck LOOKS like,
because a pool is one number for a whole body and the only geometry one number
can drive is geometry that changes everywhere at once. So there are two readings
taken off a hit, and neither is a look of its own.

**`DamageLevel(f32)`** (`integrity/erosion.rs`) - 0.0 pristine to 1.0 destroyed,
derived from the entity's OWN `Health` every time health moves. Read it, never
write it. Because it is a function of health rather than an accumulator beside
it, a body at half health always looks the same amount of wrecked, a reload
restores the look for free, and a scripted `destroy` grades exactly like a shot.
Derived per entity and not per aggregate: a skin plate is `HealthIsolated`, so a
stripped plate reads as stripped while the hull under it still reads as
untouched.

**`DamageMarks(Vec<DamageMark>)`** (`integrity/carve.rs`) - where the hits
LANDED, each a sphere `{ at, radius }` in the LOCAL frame of the body carrying
the list. A hit is recorded on the nearest ancestor carrying `DamageMarks`, never
on whatever collider it met. That is what makes a carve continuous: a ship's
plates each derive from the same list, so two plates sharing a boundary compute
the same depression at it and a crater crosses the seam instead of stopping at
it.

### What material costs

`DAMAGE_PER_UNIT_VOLUME` is **8.0 hit points per cubic engine world unit** -
per 1000 m^3. It is an INVERSE volume, L^-3, so it is not a length that could be
re-expressed by multiplying by ten, and converting it would move the whole
damage-to-crater exchange rate; it stays engine-side beside the signed field it
prices, which is engine geometry too. It is the whole coupling between what a
weapon costs and what it looks like it did, and it is ABSOLUTE: the same round makes the same hole in a pebble and in a planetoid,
because the hole is what the round's energy is worth. Pricing a crater against
the body it landed on is the other design, and it makes a big rock unshootable
and a small one vanish on contact.

`mark_radius(amount)` is therefore `(amount / 8.0 * 3 / (2 * pi))^(1/3)` - a
HEMISPHERE, because a hit lands ON a surface. It answers in world units, like
everything else the field is cut in: the shipped kinetic PDC round (4.0 damage)
carves 0.62 u, a 6.2 m crater.

A mark is priced by what the hit ABSORBED, never by what it asked for
(`absorbed_by`): the first `Health` at or above the hit clamps it, a node already
spent pays nothing, and a chain with no pool at all spends the whole hit in
material. Without the clamp a slug that crosses a plate would be charged for the
plate and then charged again, in full, for the hull behind it.

### The merge, and why a hole follows the aim

Sustained fire has to dig ONE hole rather than two dozen dents, and that job has
a SIZE - the width of the hole the last round made - which is why it is capped
as an absolute length and not as a proportion of the body. The three caps below
are in the field's own engine world units, which is the frame the marks are
kept in.

- `MARK_MIN_RADIUS` 0.15 (1.5 m): below this a sphere cannot reach a boundary
  sample of the cell it lands in, so it would cost a budget slot and change
  nothing.
  Grazing fire should crack, which is the level's job.
- `MERGE_REACH` 4.0: a ceiling expressed as a multiple of the INCOMING bite,
  never of the grown crater. Testing the grown radius is what let a crater's own
  growth widen the area that captured the next hit, which widened it again until
  one crater ate the whole body.
- `MERGE_MAX` 1.0 WORLD unit (10 m), converted into the body's own frame by
  `DamageMarks::add`: "the round landed IN the hole the last one made". This is
  the cap that actually binds, and it is why the hole follows the aim.
- `MarkBudget` 24 for a hull and 2,048 for a rock, whose marks are its shape. At
  the budget the SMALLEST crater is folded into its own
  nearest neighbour to free a slot, so nothing is dropped, paid volume is
  conserved, and the hit that just landed is recorded where it landed.

A blast is the same defect wearing a different hat: it asks for its pressure once
per collider it overlaps, and a hull built out of hundreds of them would grow one
crater hundreds of times. `record_blast_marks` sums contributions PER OWNING
BODY and cuts them as one crater, capped at the blast's own radius.
`apply_blast_damage` queues that BEFORE the health triggers, so every body prices
against one pre-damage snapshot - the same contract `NovaBlast` already states
for its pressure pass.

### What a carve leaves

`CarveSpew { entity, at, radius, kind }` fires whenever a mark changed a body's
shape, in world space. `kind` is the weapon class that paid for the carve, and
it is what decides the look: `spew.rs` keys a `ShardLook` off it, one entry per
`DamageType`. Kinetic and Pierce throw 2 to 7 shards of one fixed size
(`ShardLook::size`, 0.12 world units - a 1.2 m chip) that live 2.5 s, and
hold identical values in two SEPARATE entries, so giving a penetrator its own
debris is editing a number rather than splitting a branch. Explosive throws nothing: a
warhead's fireball already covers the frames the geometry changes in, the crater
is permanent evidence afterwards, and a cut that severs throws real geometry
anyway. Shards are `bevy_hanabi` PARTICLES, not entities: a carve aims one of a
per-material pool of emitters (grown on demand to `SHARD_EMITTERS` per
material, which is also the most craters one frame chips) and the GPU throws
the cone, tumbles, cools and ends them. Nothing on the CPU stands for a chip -
no rigid body, no collider, no mesh - which is what a busy fight paid for when
they were kinematic bodies; a range reads `CarveShardTally` for what was thrown.
An event rather than a direct spawn, so a mod that wants a puff or nothing at
all replaces the observer instead of patching the carve.

Real geometry leaves a body only where a carve actually SEVERED it, and only the
body being cut knows that. `chunk.rs` is what a severed piece spawns through;
`CHUNK_MIN_VOLUME` (1.0 cubic world unit, 1000 m^3 - a volume, so it is engine-side with the field) is the floor under which a crumb goes out as
dust instead. The asteroid is the only body that takes this path - see
[Scenario engine](scenario-system.md).

### The authored looks

WHICH looks a section wears is content, not engine. A section authors
`DamageEffects`, a list of `DamageEffect`, and `damage_effects.rs` turns each
variant into exactly one component. Nothing else translates, and no effect system
reads the list - each reads only its own component. So the authored list is the
CONTENT vocabulary, the components are the RUNTIME vocabulary, and a Rust mod
that wants a look nobody authored inserts its own component and touches neither.

| variant | component | what it does |
|---|---|---|
| `Cracks` | `DamageCracks` | Fractures the section's surface, glows through when critical, burns out cold when dead. Replaced SCORCH, a whole-body red tint that fought every authored paint scheme and said nothing about WHERE a section was failing. |
| `Sparks` | `DamageSparks` | Throws sparks, faster the worse it is, past level 0.35. Removes nothing. |
| `Plume` | `DamagePlume` | Guts and flickers a thruster's exhaust past level 0.35, floored at 25 percent so it never reads as SHUT DOWN. Touches no thrust. |

`Default` is `[Cracks]` and not the empty list, so unchanged content and
third-party mods keep behaving; `DamageEffects::none()` is the explicit "wears
nothing", because "I want none" and "I did not say" are different statements.

### Why cracks are QUANTISED

A section does not carry its own cracked material. Its damage level snaps to one
of `SECTION_CRACK_BUCKETS` steps (`damage_cracks.rs`), and the mesh swaps to the
material shared by every section drawn from the same source material at the same
step. Nothing is ever written into a built material, so no section can crack a
neighbour that shares its gltf art.

The reason is BINNING. A draw call bins on the material, so a value per section
is a bin per section mesh: an eleven-ship `wfc_ships` gallery held 2,652 section
meshes in 2,652 bins of one instance each, the worst case there is for
`write_binned_instance_buffers`, and it cost roughly half the frame rate. It is
also why cladding was always free - `owning_section` stops at a `SectionFixture`,
so 10,936 plates kept the 32 shared materials they were painted with and batched
normally. Buckets put sections on the same footing: source materials times
buckets, whatever the fleet size, with bucket 0 the pristine step so an
undamaged fleet batches as if the effect were not there.

The registry (`SectionCracksMaterials`) builds a bucket the first time something
reaches it and forgets a source material the moment nothing draws from it. Both
matter, and both are aimed at a source a MOD mints per instance rather than per
prototype: eager buckets would cost it eight materials it never draws, and a
registry that never forgot would keep them after it was gone. A pristine base
fleet is one bucket.

### The same shape, for the exhaust plume

A drive's flame is quantised the same way and for the same reason
(`EXHAUST_PLUME_BUCKETS`, `thruster_section.rs`): the throttle snaps to one of 16
steps and the cone SWAPS to the material shared by every nozzle of its shape at
that step. Nothing is written into a built material here either.

Read the two together, because the plume is where the pattern earns itself.
Cracks change rarely, so a read-before-write guard nearly covers them. A guided
torpedo's throttle genuinely moves EVERY frame, and a hundred can be in the air -
so the guard covers nothing, and only sharing does. `Assets::get_mut` marks an
asset modified whether or not the value moves, and a modified material is
re-extracted, re-uploaded and has its bind group rebuilt that frame.

What quantising costs is smoothness, and the shader is what makes 16 enough: one
bucket step moves the flame tip by 0.0667 local units, and `thruster_exhaust.wesl`
already jitters that same tip by up to `wobble_amp = 0.1` every frame.

The rule the vocabulary is kept honest by: **NO SHIP SECTION LOSES GEOMETRY.**
Every effect here is a material or a particle, and the only thing that changes a
ship's shape is a whole PIECE leaving - a plate shot off, a section destroyed. A
`Carve` effect that cut a real crater out of authored art was built and then
removed: reading a solid out of a drawn mesh costs 6-15 ms per mesh, a ship's
marks belong to its root, so one round anywhere on a hull turned every mesh under
it into a solid in one frame - 325 meshes, 2.0 seconds. A rock still carves,
because a rock's solid is analytic and its collider IS its mesh.

## Typed damage (`crates/nova_gameplay/src/damage.rs`)

Weapon damage is authored, not emergent from bullet physics, and it is ONE
number: there is no resistance table and no per-section multiplier anywhere in
the damage path. A projectile carries
`ProjectileDamage { amount, power, layers, kind }` with a `DamageType`:
`Kinetic`, `Pierce`, or `Explosive`. `apply_damage` is the single point at which
any weapon enters the health store, and it is a plain `HealthApplyDamage`
trigger - nothing between the weapon and `on_damage` reinterprets the number.

A type is a way of TRAVELLING, not a multiplier. That was the point of dropping
the table: a round visibly crossing three sections is legible from the cockpit,
a 1.5x is not. `SectionClass` survives the table as the interface's section
LABEL (`nova_interface` reads it for codes, icons and descriptions); nothing in the
damage path branches on it.

Turret bullets are given a near-zero physical mass (`NEUTRALIZED_BULLET_MASS`)
so the impact path's mass-times-velocity damage
(`on_impact_collision_deal_damage`, `integrity/core.rs`) is negligible and the
authored amount is the only weapon damage. Torpedoes detonate a `NovaBlast`.
`damage.rs` computes linear falloff from each collider's world centre. For a
target it then walks the centre ray through closer live ship sections: a
survivor stops pressure, while a destroyed section transmits 65 percent. All
blasts collected in one fixed tick read one pre-damage health snapshot. Health is
charged per COLLIDER; the crater is cut once per BODY (see
[Damage is two readings](#damage-is-two-readings)).

### The torpedo fuze

`CONTACT_FUZE` is 3.0 units to the target's SKIN, not to its centre of mass. A
torpedo holding a locked ENTITY projects its position onto the colliders in that
body's own `RigidBodyColliders` list. The projection is solid, so a nose already
inside the hull reads zero, and reading only the locked body's list means a
torpedo threading a formation cannot fuze on the wrong ship. The three-unit
margin clears the torpedo's own body and both bodies' motion through the next
fixed step. `contact_reach(speed, dt) = CONTACT_FUZE.max(speed * dt)` widens it
further for a fast torpedo.

The old fuze was half the blast radius measured to the centre of mass. It had
three consequences and no upside: a torpedo always stood off exactly half a
blast radius and so always delivered exactly half its rated pressure; against a
rock the crater was cut in vacuum beside the surface, because a rock's centre is
buried under twelve units of solid; and nothing in the game had a contact fuze at
all.

That fallback survives for the one case with nothing to touch: a torpedo with a
target POSITION but no entity (a scripted launch, or one whose target died in
flight) still fuzes at `blast.radius * 0.5`. A torpedo launched with no lock
never receives a target position at all, so it cannot detonate - it flies its
lifetime, deals a contact ding and is deleted, and the bay still spends the
round.

Note `weave_fade` is measured off the BLAST RADIUS and not off the fuze: full
weave beyond three blast radii, linearly to zero at half a blast radius. The
terminal sprint has to start where the corkscrew stops helping, out at
point-defense range, not where the warhead finally fires.

### Closing speed

Both BULLET types are speed-driven, and the term is computed at the hit, not at
the muzzle: `closing_speed(round_velocity, target_velocity)` projects the same
relative velocity `on_impact_collision_deal_damage` uses onto the round's own
line of flight (projecting onto the line BETWEEN the bodies is unusable - at
contact they are touching, so that direction is noise). Both curves are the
speed ratio against `REFERENCE_CLOSING_SPEED`, which is 100 engine world units
per second because it is compared against avian velocities - the same speed the
shipped PDC authors as `muzzle_speed: 1000` m/s - clamped:

- `kinetic_damage_multiplier` scales what a hit DEALS, clamped to `[0.25, 2.0]`;
- `pierce_power_multiplier` scales how far the round GETS - it divides what a
  layer costs - clamped to `[0.5, 3.0]`.

Linear, not the ram model's own curve: `impact_damage` is impulse plus absorbed
energy, and at bullet speeds the quadratic energy half reads ~3.9x at twice the
reference, which would turn a ~400 DPS PDC into ~1600. Both read exactly 1.0 at
the reference, so authored `bullet_damage` values keep the feel they were tuned
for. Speed scaling is deliberately NOT in `apply_damage`: a ram already carries
its velocity in the amount, and a blast has no line of flight.

### The travel rule

`pierce_remainder` (`damage.rs`) is the whole rule, one branch per type;
`spend_piercing_damage` deals `hit_bite` through `apply_damage` and then calls
it.

- KINETIC spends its DAMAGE. `amount` doubles as the budget: a hit that fails to
  destroy the target has by definition put the whole bite into it, so the round
  dies; a hit that destroys it costs only the health that was there, priced back
  through the speed curve that scaled the bite, and the rest flies on. A slug
  can never deal more in total than it was fired with.
- PIERCE spends POWER, never damage. `amount` is flat - the same bite into every
  layer, no speed term and no decay with depth. Crossing a layer costs that
  layer's `Health.max` divided by `pierce_power_multiplier`. MAX, not remaining,
  for two reasons: light plating stays nearly free while a heavy block is
  expensive (the spaced-armour intuition), and softening a section with other
  fire cannot open a cheaper hole through it. A rake's TOTAL damage therefore
  exceeds what it was fired with, which is intended. `PIERCE_BASE_POWER` (300 hp
  of thickness) is the budget, and power is the only bound: cheap plating lets
  one round chain through many layers. A layer that costs no power stops it.

A target with no `Health` on the hit collider (an asteroid, a planetoid, a pool
that lives on an ancestor) has no thickness to price and nothing provably
destroyed, so it is a wall to both types at any speed. Nothing in the rule knows
what it hit, so destructible cover needs no special case. Torpedoes do not use
it - they detonate on a [contact fuze](#the-torpedo-fuze).

The carve reads the same absent pool and draws the OPPOSITE conclusion, and the
pair is easy to misremember. `absorbed_by` walks the same `ChildOf` chain: no
pool anywhere up it means the whole hit is spent in MATERIAL. That is the
asteroid rule, not a fallback - a rock's remaining solid is its durability, and
clamping against a pool it does not have would stop rocks carving at all.

One avian trap the hit callsite has to handle: `CollisionStart` is raised once
per EVENT-ENABLED collider, so a contact with events on both sides arrives
twice with `collider1`/`collider2` swapped. An asymmetric rule must act on one
ordering only (`resolve_bullet_hit` keys on the round being named first;
`on_nova_blast_collision` on the blast being `body1`), or it pays out twice
per contact. A symmetric rule - ram damage - wants both.

## Ammo

- `SectionAmmo` (`sections/ammo.rs`): optional magazine on a weapon section.
  Absent = unlimited fire; the turret/torpedo/railgun config's
  `ammunition: AmmoCapacity::Limited(n)` opts in (`Unlimited` is the default).
  Unlimited fire is authored on the GUN, never granted ship-wide: a config
  left `Unlimited` (see `SectionConfig::without_magazine`) is the authoring
  route, and the armed `ammo <ship> infinite` command / `SetInfiniteAmmo` action are
  the runtime ones (they strip `SectionAmmo` and `SectionReload`, recording
  them in `SuspendedSectionAmmo` to restore full on the way back off).
- `SectionReload` (`sections/ammo.rs`): optional idle batch reload on a
  magazine, from the turret/torpedo/railgun config's
  `reload: ReloadConfig::Batch(SectionReloadConfig { delay, amount })`
  (`Disabled` is the default). Seeded with the weapon's ammunition item id
  (the weapon config's required `ammo` item ID). Every
  successful shot resets progress; every completed quiet delay moves
  `min(missing, amount, parent ShipInventory's count of that item)` from the
  parent ship's `ShipInventory` into the magazine - rounds and items change
  together, so the pair is conserved, and with none of the item in stock the
  delay does not advance. A full magazine reads no inventory, so the ship
  editor's preview sections, full under a view entity, tick safely. A section
  below capacity must have a parent carrying a `ShipInventory` (every ship root
  requires one) or `tick_section_reload` panics. Fire runs before `tick_section_reload` in FixedUpdate so a shot wins
  an exact completion tick. Unlimited weapons never reload. The HUD reads
  `progress()` and `incoming_rounds()` to pulse only the next batch, and
  `is_reloading()` folds the reserve check in so a dry ship shows no reload.
- `LoadedBullet` (`sections/turret_section/mod.rs`): the turret's loaded-round slot
  (damage type + amount), seeded from the config. Fired bullets and the HUD ammo
  readout colors read this slot, so swapping ammo types is one component write.
- `DefaultProjectileRender` (`sections/turret_section/render.rs`): the built-in
  round art, ONE mesh + material per `DamageType`, built in `FromWorld`. The
  render observer reads the round's own `ProjectileDamage.kind` and hands out
  clones, because a turret's authored `projectile_render_mesh` is per-TURRET
  while the fired type comes from `LoadedBullet` at runtime. Every shipped
  turret leaves that field `None`, so this IS the shipped path at 100 rounds/s
  per muzzle: it must never allocate per shot, and
  `default_projectile_render_allocates_no_assets_per_shot` pins that. Its meshes
  come from `sections::nose_cone_mesh` (a cylinder and a cone, merged), which
  the torpedo warhead's `DefaultTorpedoRender` shares. The warhead colours ITS
  copy of that mesh with a `StandardMaterial` held per TINT, so a salvo of one
  ordnance type is one material however many tubes fired it - and so its crack
  buckets, which key on the source, are shared by the salvo too. Note a cracked
  material is an `ExtendedMaterial` rather than a
  `StandardMaterial`, which is why `SectionCracks` holds a STRONG handle to its
  `source`: once the mesh's `MeshMaterial3d<StandardMaterial>` has been swapped
  away that handle is the only thing a later bucket can be built from, and a
  source that cannot be dropped cannot have its `AssetId` reissued to something
  else.

## Find it in the code

- Section kinds and base config: `SectionKind`, `BaseSectionConfig` -
  `crates/nova_ship/src/sections/base_section.rs`.
- Spawn path: `insert_spaceship_sections` -
  `crates/nova_scenario/src/objects/spaceship.rs`.
- Repair jobs: `ShipRepairJobs`, `advance_ship_repair_jobs` -
  `crates/nova_ship/src/sections/repair_jobs.rs`; proof: its unit tests; by
  hand: `examples/playable/field_repair_sandbox.rs`.
- SOS rescue: `ShipRescueCall`, `rescue_quote` -
  `crates/nova_ship/src/sections/rescue_call.rs`; `plan_rescue_bill` -
  `crates/nova_gameplay/src/rescue.rs`; `find_rescue_station`,
  `answer_rescue_calls` - `crates/nova_world_base/src/rescue.rs`; by hand:
  `examples/playable/sos_rescue_sandbox.rs`.
- Design sections, lost-section codes and rebuild: `ShipDesignSections`,
  `SectionRebuildRequest`, `rebuild_anchored`, `lost_section_facts` -
  `crates/nova_ship/src/sections/design_sections.rs`; `plan_section_rebuild` -
  `crates/nova_gameplay/src/inventory.rs`; the pane:
  `crates/nova_interface/src/hull/rebuild.rs`; proof:
  `examples/systems/system_station_rebuild.rs`.
- Section add: `free_link_points`, `section_add_pose`, `section_add_clear`,
  `section_add_fit`, `add_build_fault`, `added_section_binds`,
  `added_section_id`, `plan_section_add`, `SectionAddRequest` -
  `crates/nova_ship/src/sections/section_add.rs`; `link_point_pose`,
  `nearest_link_point` - `crates/nova_ship/src/sections/link_points.rs`;
  `ShipMeasure` - `crates/nova_ship/src/sections/ship_measure.rs`;
  `add_design_section` - `crates/nova_scenario/src/objects/spaceship.rs`; the
  pane: `crates/nova_interface/src/hull/catalogue.rs`, `ghost.rs` and
  `refit.rs`; proof:
  `examples/systems/system_station_add.rs`.
- Section delete: `remove_build_fault`, `SectionRemoveRequest` -
  `crates/nova_ship/src/sections/design_sections.rs`; `reclad_round_removal`
  - `crates/nova_ship/src/sections/shell_skin.rs`; `remove_design_section` -
  `crates/nova_scenario/src/objects/spaceship.rs`; the pane:
  `crates/nova_interface/src/hull/delete.rs`; proof: its tests and
  `examples/playable/station_docked_sandbox.rs`.
- Parked hulls and Switch: `ParkedHull`, `ParkedHulls`, `hull_price_cr`,
  `outward_berth`, `parked_hull_pose` -
  `crates/nova_ship/src/sections/parked_hull.rs`; the park and dock,
  `park_pending_hulls`, `dock_parked_hulls` -
  `crates/nova_scenario/src/objects/parked_hulls.rs`; the Switch rule and
  move, `plan_switch`, `SwitchTargets`, `ShipSwitchRequest`,
  `switch_control`, `FlownTerms` -
  `crates/nova_scenario/src/objects/switch.rs`; the Ships pane:
  `crates/nova_interface/src/ships/view.rs` and
  `crates/nova_interface/src/deals/switch.rs`; proof:
  `crates/nova_scenario/src/tests/station_switch.rs`.
- Worker hire: `StationWorkersOnOffer`, `OFFER_REACH`,
  `worker_hull_cr`, `worker_hire_fee_cr`, `plan_worker_deal`, `FLEET_SIDES`,
  `FleetJoinRequest` - `crates/nova_ship/src/sections/escort_hire.rs`;
  `HireContract`, `HireDismissCommand` -
  `crates/nova_gameplay/src/station_fleet.rs`; `run_hire_shifts` -
  `crates/nova_world_base/src/hire_shifts.rs`; `AIFollow` -
  `crates/nova_ship/src/input/ai/follow.rs`; the join, `freeze_fleet` and
  `thaw_fleet_escort` - `crates/nova_scenario/src/objects/fleet.rs`; the pane:
  `crates/nova_interface/src/ships/detail.rs` and
  `crates/nova_interface/src/deals/worker_deal.rs`; proof:
  `examples/systems/system_station_workers.rs` and
  `examples/systems/system_station_hire.rs`.
- Station buy: `station_price_cr`, `STATION_OWNERSHIP_FACTOR`,
  `plan_station_buy`, `StationSaleType`, `owned_station`,
  `OWNED_STATION_NAME` -
  `crates/nova_ship/src/sections/station_buy.rs`; `OwnedStationMarker` -
  `crates/nova_gameplay/src/markers.rs`; `FrozenStation.owned` -
  `crates/nova_scenario/src/objects/station.rs`; the pane:
  `crates/nova_interface/src/stations/detail.rs` and
  `crates/nova_interface/src/deals/station_buy.rs`; proof:
  `examples/systems/system_station_own.rs`.
- Hull strip: `plan_hull_strip`, `plan_strip_step`, `StripRecovery`,
  `strip_duration_secs`, `section_strip_parts_at` -
  `crates/nova_gameplay/src/inventory.rs`;
  `HullStripJob`, `next_strip_section`, `SectionStripRequest`,
  `strip_section` - `crates/nova_ship/src/sections/section_strip.rs`; the
  strip block and the timer: `crates/nova_interface/src/inventory/strip/`; proof:
  `examples/systems/system_station_strip.rs`.
- Integrity core: `NovaIntegrityPlugin` -
  `crates/nova_gameplay/src/integrity/mod.rs`; graph, sever and collapse:
  `ShipIntegrityPlugin` - `crates/nova_ship/src/sections/integrity.rs`.
- Typed damage and the travel rule: `DamageType`, `apply_damage`,
  `pierce_remainder` - `crates/nova_gameplay/src/damage.rs`.
- The two damage readings: `DamageLevel` -
  `crates/nova_gameplay/src/integrity/erosion.rs`; `DamageMarks`,
  `DAMAGE_PER_UNIT_VOLUME`, `mark_radius`, `record_blast_marks` -
  `crates/nova_gameplay/src/integrity/carve.rs`.
- Carve leftovers: `CarveSpew` - `crates/nova_gameplay/src/integrity/spew.rs`;
  `spawn_carved_chunk`, `CHUNK_MIN_VOLUME` -
  `crates/nova_gameplay/src/integrity/chunk.rs`.
- How a body comes apart: `detach_destroyed_body`, `DetachedPieceMarker` -
  `crates/nova_gameplay/src/integrity/explode.rs`; the fireball over it,
  `SECTION_PYRE`, `HULK_PYRE`, `frame_cap`, `warm_the_pyres` -
  `crates/nova_gameplay/src/integrity/pyre.rs`; what it sounds and feels like,
  `CueGroup` - `crates/nova_sound/src/mixing.rs`, and `cue_body`,
  `body_middle` - `crates/nova_gameplay/src/bounds.rs`.
- Authored damage looks: `DamageEffect`, `fit_damage_effects` -
  `crates/nova_ship/src/sections/damage_effects.rs`, with one module per look in
  `damage_cracks.rs`, `damage_sparks.rs` and `damage_plume.rs`.
- The spinal lance: `RailgunSectionConfig`, `RailgunCharge`,
  `charge_and_fire_railgun` -
  `crates/nova_ship/src/sections/railgun_section/`; its sight:
  `BoreSightPlugin` - `crates/nova_hud/src/bore_sight.rs`; its AI commit
  envelope: `crates/nova_ship/src/input/ai/railgun.rs`.
- Derived skin and styles: `ShipSkinPlugin` -
  `crates/nova_ship/src/sections/shell_skin.rs`; `ShipStyleConfig` -
  `crates/nova_ship/src/sections/skin_style.rs`; the shed and its cap,
  `shed_dead_fixtures`, `SHED_TICK_CAP` -
  `crates/nova_ship/src/sections/fixture.rs`.
- API detail: `cargo doc --open -p nova_ship` (integrity and damage:
  `-p nova_gameplay`).
