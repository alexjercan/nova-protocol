# Cargo intake

<figure class="figure">
    <!-- Capture: assets/wiki-section-cargo-intake.png (producer: mine_and_sell) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-cargo-intake.png</span
        >
        <span class="figure__placeholder-note"
            >The mining tug's dorsal intake under drifting ore
            canisters, its accordion door folded open, a cyan
            pickup line from the door to each canister in reach
            and an amber tag on each naming its ore.</span
        >
    </div>
</figure>

A cargo intake is a **cargo mouth**: a 30 x 20 m box, three cells across, two high and one deep, with an accordion door on one face. Bring a canister within 120 m in front of the door and the intake pulls it in and takes every whole item of it that your cargo has room for. Pick an item in the Inventory pane and the intake drops it out through the same door, packed into canisters.

The intake pulls by distance. A canister in front of the door, within 120 m, with an item your cargo has room for, is drawn toward the opening like a tractor beam: the beam speeds it up by 4 m/s each second, to 8 m/s relative to your ship, and slows it again near the opening. It goes in when it touches the thin slab in front of the opening. The door folds open as it comes. A pickup is turning the door toward the canisters, within 120 m: from the edge one takes about 16 s.

<!-- Values from crates/nova_authoring/src/base_content/sections/cargo_intake.rs: health 90 (CARGO_INTAKE_BASE_HEALTH), INTAKE_CELLS 3 x 2 x 1, door open_seconds 1.2, capture_gap 1 m, aperture 22.2 x 15.3 m, eject_speed 3 m/s, pull_range 120 m, pull_speed 8 m/s; beam acceleration 4 m/s2 (CARGO_BEAM_ACCELERATION in crates/nova_ship/src/sections/cargo_intake_section.rs). Reach: `in_pull_reach`, published as `CargoPickupPair::in_reach`; pull: `pull_canisters_to_intakes` in crates/nova_ship/src/sections/cargo_intake_section.rs. The pickup sight (crates/nova_hud/src/pickup_sight.rs) and the canister tags (crates/nova_hud/src/cargo_canister_chips.rs) show for every pair in reach. -->

| The cargo intake at a glance | |
|---|---|
| Size | **30 x 20 x 10 m**: three cells across, two high, one deep |
| Opening | **22.2 x 15.3 m**, centred on the door face |
| Pull | a canister within **120 m** in front of the door that your cargo has room for comes in at up to **8 m/s**, gaining **4 m/s** each second, through any hull in its way |
| Door | opens for the same canister, in **1.2 s** |
| Take | any part of a canister within **1 m** in front of the opening |
| Drop | one canister at a time, at **3 m/s** away from your ship |
| Sight and tag | drawn for every canister within the **120 m** pull range |
| Integrity | **90** |

<!-- Widget values: crates/nova_authoring/src/base_content/sections/cargo_intake.rs:23 (INTAKE_CELLS 3 x 2 x 1),  (pull_range 120 m, capture_gap 1 m), :117-119 (aperture 22.2 x 15.3 m, eject_speed 3 m/s); crates/nova_ship/src/sections/cargo_intake_section.rs:73 (CARGO_CANISTER_SIZE 9.4 x 5.8 x 5.8 m), `in_pull_reach` (reach by the canister centre from the face centre, front half only), `run_cargo_intakes` (door: in reach and room for one whole item; take: contact penetration >= 0 and room for one whole item, then `CargoCanister::take_fitting` in crates/nova_gameplay/src/inventory.rs), :602-606 (birth 2.9 + 1 + 0.5 = 4.4 m off the face). -->

<div class="widget" data-widget="cargo-intake-take">
<p>The intake's door face is 30 by 20 m, and the clear opening in it is 22.2 by 15.3 m, wider than a 9.4 by 5.8 by 5.8 m canister is long. The intake pulls a canister whose centre is in front of the face and within 120 m of the face centre and that holds at least one item the cargo's free room fits, so an end-on canister whose near end is inside 120 m can still be left out. The beam speeds the canister toward the opening by 4 m/s each second, up to 8 m/s relative to your ship, and the door opens for it. The intake takes every whole item that fits the cargo when part of the canister is in contact with the 1 m slab in front of the opening. A dropped canister is born 4.4 m off the face and leaves at 3 m/s.</p>
</div>

## Taking a canister in

<!-- Behavior verified against crates/nova_ship/src/sections/cargo_intake_section.rs `run_cargo_intakes` (the door's room check, the trigger slab, the whole-item take and the remainder left in the same canister, a drop born outside the slab), `pull_canisters_to_intakes` (the pull, no door gate) and crates/nova_gameplay/src/inventory.rs `CargoCanister::take_fitting` (item id order) and crates/nova_hud/src/pickup_sight.rs (one line per canister in reach, to the nearer face). -->

| Canister | What the intake does |
| --- | --- |
| In front of the door and within 120 m of it | Shows its tag and a pickup line. If your cargo has room for at least one of its items, is drawn to the opening at up to 8 m/s relative to your ship, through any hull in its way, tumbling as it was, and opens the door. |
| Any part of it within 1 m in front of the 22.2 x 15.3 m opening | Takes every whole item your cargo has room for at once, at any speed and any angle, open door or not. |
| Touching your ship anywhere else | Is not taken. |
| Heavier than your cargo has room for | Takes what fits, item by item in a fixed item order, and leaves the rest in the same canister. Its tag reads what is left, and a travel lock stays on it. |
| With no item your cargo has room for | Stays out, whole, and is not pulled, even through a door another canister opened. Alone, it leaves the door shut. |
| Just dropped | Leaves without being pulled or taken, and does not hold the door open. It is pulled again only after it has drifted out of every intake's pull range, and taken back on its own only if it turns and comes within 1 m of the opening. A saved world keeps this. |

For every canister in the pull range, the **pickup sight** draws a cross on your intake's face and a cyan line from it to the canister, with no lock needed. A canister in the reach of two of your intakes draws one line, to the nearer face. A line shows what the intake reaches: turn the door until the canisters you want have lines. The take sound confirms a take, the intake blinks warm, and the HUD prints a [pickup notice](../../hud/#pickup-sight-and-canister-tags) showing what came aboard and how much is now in the hold. A canister taken whole goes through the door, and its line goes with it. A canister with items left over keeps its line while it is in reach. An unavailable intake, or no canister in reach, draws no sight.

The take ignores speed. A canister in the beam passes through any hull, yours or another ship's, and pushes none. The beam is not instant: fly away faster than it can speed the canister up and the canister falls behind, out of the 120 m, and drifts on. Out of the beam a canister is a free body again: one that meets your hull beside the opening is knocked aside, not taken. After a take that fills the cargo, the rest of the canister stops being pulled and drifts off the door.

Every ship's intake pulls the same way, so a ship that passes within 120 m with its door toward a canister can take it.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-cargo-intake.webm (producer: mine_and_sell) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-cargo-intake.webm</span
        >
        <span class="figure__placeholder-note"
            >The line warship's dorsal intake closing on a
            drifting ore canister: the canister reaches the
            open door, is gone into the cargo, and the door
            folds shut.</span
        >
    </div>
</figure>

## Dropping cargo

<!-- Behavior verified against crates/nova_ship/src/sections/cargo_intake_section.rs `run_cargo_intakes`: the queue drains only with the door fully open and no canister within CARGO_CANISTER_SIZE.length() (12.5 m) of the birth point, 4.4 m off the face; velocity is the ship's at that point plus eject_speed. -->

Undocked, the Inventory pane's **Jettison** packs an item into canisters queued on your intake; [Jettison and pickup](../../interface/#jettison-and-pickup) has the form. Once you close the interface, the door folds open and the canisters leave through it one at a time, in the order you queued them, at 3 m/s relative to your ship. Each is born 4.4 m out from the door, and the next waits until no canister is within 12.5 m of that point. Canisters still waiting are lost with the intake.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-cargo-jettison.webm (producer: lesson_cargo) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-cargo-jettison.webm</span
        >
        <span class="figure__placeholder-note"
            >A jettison seen from beside the hull: the intake's
            door folds open and a canister of hull plates leaves
            it, drifting clear of the ship.</span
        >
    </div>
</figure>

## Canisters

<!-- Values from crates/nova_gameplay/src/inventory.rs CARGO_CANISTER_MAX_MASS_G 1,000 kg, CargoCanister::pack and CargoCanister::pack_wreck (wreck drops, SHIP_DROP_MAX_CANISTERS 3); crates/nova_hud/src/cargo_canister_chips.rs (a tag for every canister in the reach of the player's intakes); canister health in crates/nova_ship/src/sections/cargo_intake_section.rs `cargo_canister`; lock range CARGO_CANISTER_LOCK_RANGE 2,000 m in crates/nova_ship/src/input/targeting/sensing.rs; combat exclusion in crates/nova_ship/src/input/targeting/radar.rs `pickable`. -->

A canister you jettison or mine holds at most 1,000 kg across all its stacks, and weighs what it holds. In the pull range of your intake, each canister carries an amber tag that reads what it holds, such as `4 Hull plate`, or `Mixed cargo` for multiple item types, with its total mass in kg. The tag hides while the canister is off-screen. A canister has 20 HP; at zero it and its contents are destroyed, not picked up. A travel lock takes a canister from up to 2 km, but a canister cannot enter the combat target slot. In a saved Open World, a canister is saved as you left it, in the streamed window or frozen off it, on the desktop build. Any other scenario saves nothing: canisters go when it ends, and a jettisoned stack returns to your cargo when it loads again.

Canisters come from three places: your own jettison, a [mining beam](../mining-beam/) cutting ore out of a rock, and a ship that is destroyed or neutralized. A wreck packs everything one drop leaves together in whole items in a fixed item order, so one canister can mix parts, ore and ammunition. A ship drops three canisters at most over its life, its neutralize and kill drops together, but always at least one per drop. A drop fills canisters of up to 1,000 kg while that fits; a bigger drop shares its mass across fewer, heavier ones. A section shot off drops nothing: its parts wait on the ship.

## Variants

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/cargo_intake.rs and assets/base/sections/base.content.ron. Mounted by crates/nova_authoring/src/base_content/ships/block.rs: `cargo_intake` on the mining tug, the salvage hauler, the light freighter, the interceptor, the raider, the patrol picket and the line warship, door up. The training picket carries none. -->
<div class="catalog__head"><span class="catalog__title">Cargo intake - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Size</th><th>Opening</th><th>Pull</th><th>Take gap</th><th>Drop speed</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-cargo-intake-section.png</span></span></span></td><td><span class="catalog__name">Cargo Intake Section</span><span class="catalog__id">cargo_intake_section</span></td><td class="catalog__num">3x2x1</td><td class="catalog__num">22.2 x 15.3 m</td><td class="catalog__num">120 m at 8 m/s</td><td class="catalog__num">1 m</td><td class="catalog__num">3 m/s</td><td class="catalog__num">90</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-wide-intake-section.png</span></span></span></td><td><span class="catalog__name">Wide Intake Section</span><span class="catalog__id">wide_intake_section</span></td><td class="catalog__num">3x2x1</td><td class="catalog__num">28 x 18 m</td><td class="catalog__num">160 m at 10 m/s</td><td class="catalog__num">1.5 m</td><td class="catalog__num">3 m/s</td><td class="catalog__num">120</td></tr>
</tbody>
</table>
</div>

One intake ships. The Mining Tug, the Salvage Hauler, the Light Freighter, the Interceptor, the Raider, the Patrol Picket and the Line Warship carry it on top of the hull, door up. The Training Picket carries none. Bolt one onto any other hull in the ship editor; it takes neighbours on every face except the door. See [Ship sections for mods](../../../create/sections/#cargo-intake) for the numbers a mod can change.
