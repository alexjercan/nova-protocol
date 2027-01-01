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

A cargo intake picks up canisters and jettisons cargo. It is a 30 x 20 x 10 m section (three cells wide, two high, and one deep) with an accordion door on one face. The standard intake pulls in canisters within 120 m in front of its door and takes every whole item that fits in your cargo. To jettison an item, select it in the Inventory pane. The intake packs it into canisters and releases them through the same door.

A canister must be in front of the door, within pull range (120 m for the standard intake), and hold at least one item that fits in your cargo. The standard intake accelerates the canister toward its opening at 4 m/s each second, up to 8 m/s relative to your ship, and slows it near the opening. The door opens automatically, and the intake takes the items when the canister reaches the pickup area in front of the opening. From 120 m, a pickup takes about 16 s.

<!-- Values from crates/nova_authoring/src/base_content/sections/cargo_intake.rs: health 90 (CARGO_INTAKE_BASE_HEALTH), INTAKE_CELLS 3 x 2 x 1, door open_seconds 1.2, capture_gap 1 m, aperture 22.2 x 15.3 m, eject_speed 3 m/s, pull_range 120 m, pull_speed 8 m/s; beam acceleration 4 m/s2 (CARGO_BEAM_ACCELERATION in crates/nova_ship/src/sections/cargo_intake_section.rs). Reach: `in_pull_reach`, published as `CargoPickupPair::in_reach`; pull: `pull_canisters_to_intakes` in crates/nova_ship/src/sections/cargo_intake_section.rs. The pickup sight (crates/nova_hud/src/pickup_sight.rs) and the canister tags (crates/nova_hud/src/cargo_canister_chips.rs) show for every pair in reach. -->

| Standard cargo intake at a glance | |
|---|---|
| Size | **30 x 20 x 10 m**: three cells wide, two high, one deep |
| Opening | **22.2 x 15.3 m**, centered on the door face |
| Pull | pulls a canister within **120 m** in front of the door that fits in your cargo at up to **8 m/s** (accelerating at **4 m/s** per second), passing through any hull in its way |
| Door | opens automatically in **1.2 s** |
| Pickup area | any part of a canister within **1 m** in front of the opening |
| Jettison | one canister at a time, at **3 m/s** away from your ship |
| Sight and tag | shown for every canister within the **120 m** pull range |
| Integrity | **90** |

<!-- Widget values: crates/nova_authoring/src/base_content/sections/cargo_intake.rs:23 (INTAKE_CELLS 3 x 2 x 1),  (pull_range 120 m, capture_gap 1 m), :117-119 (aperture 22.2 x 15.3 m, eject_speed 3 m/s); crates/nova_ship/src/sections/cargo_intake_section.rs:73 (CARGO_CANISTER_SIZE 9.4 x 5.8 x 5.8 m), `in_pull_reach` (reach by the canister centre from the face centre, front half only), `run_cargo_intakes` (door: in reach and room for one whole item; take: contact penetration >= 0 and room for one whole item, then `CargoCanister::take_fitting` in crates/nova_gameplay/src/inventory.rs), :602-606 (birth 2.9 + 1 + 0.5 = 4.4 m off the face). -->

<div class="widget" data-widget="cargo-intake-take">
<p>The standard intake door face is 30 by 20 m, and the clear opening is 22.2 by 15.3 m, wider than a 9.4 by 5.8 by 5.8 m canister. The intake pulls a canister whose center is in front of the face and within 120 m of the face center, if it holds at least one item that fits in your cargo. The beam accelerates the canister toward the opening by 4 m/s each second, up to 8 m/s relative to your ship, and opens the door. The intake takes every whole item that fits when any part of the canister touches the 1 m pickup area in front of the opening. A jettisoned canister starts 4.4 m from the face and leaves at 3 m/s.</p>
</div>

<a id="taking-a-canister-in"></a>
## Pick up canisters

<!-- Behavior verified against crates/nova_ship/src/sections/cargo_intake_section.rs `run_cargo_intakes` (the door's room check, the trigger slab, the whole-item take and the remainder left in the same canister, a drop born outside the slab), `pull_canisters_to_intakes` (the pull, no door gate) and crates/nova_gameplay/src/inventory.rs `CargoCanister::take_fitting` (item id order) and crates/nova_hud/src/pickup_sight.rs (one line per canister in reach, to the nearer face). -->

| Canister | What the intake does |
| --- | --- |
| In front of the door and within pull range | The HUD shows its tag and a pickup line. If your cargo has room for at least one of its items, the intake opens the door and pulls the canister toward the opening (up to 8 m/s for the standard intake), passing through any hull in its way. |
| Any part within 1 m in front of the opening | The intake takes every whole item that fits in your cargo at once. Canister speed, angle, and door state do not prevent pickup. |
| Touching your ship anywhere else | The intake does not take the canister. |
| Heavier than your remaining cargo space | The intake takes the items that fit in a fixed item order and leaves the rest in the canister. The canister tag shows the remaining items, and a travel lock stays on the canister. |
| No item fits in your cargo | The intake does not pull this canister and does not open the door for it. |
| Just jettisoned | The intake does not pull a canister you just jettisoned. It can pull the canister again after the canister drifts out of the pull range of every intake on your ship, or take it earlier if it comes within 1 m of the opening. A saved world keeps this state. |

The **pickup sight** draws a cross on the face of your intake and a cyan line to every canister in pull range. You do not need a target lock. If a canister is in range of two intakes, the line goes to the nearer one. Turn your ship until the canisters you want have lines. When the intake takes items, it plays a sound, flashes the intake, and posts a [pickup notice](../../hud/#pickup-sight-and-canister-tags) with the items collected and your new cargo total. If some items do not fit, the canister and its line remain while it stays in range. The pickup sight is hidden when no canister is in range or no intake is available.

The intake collects canisters regardless of relative speed. While the intake pulls a canister, the canister passes through any hull without pushing any ship. If you fly away faster than the pull can accelerate the canister, the canister leaves pull range and drifts away. Outside the pull, a canister can collide with your hull and bounce off. When your cargo is full, the intake stops pulling any remaining canister.

Other ships' cargo intakes work the same way. Another ship can collect a canister if its intake door faces the canister within its pull range.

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
            >The mining tug's intake pulling in two ore canisters
            from an asteroid: each canister reaches the open
            door and goes into the cargo, and then the door
            folds shut.</span
        >
    </div>
</figure>

<a id="dropping-cargo"></a>
## Jettison cargo

<!-- Behavior verified against crates/nova_ship/src/sections/cargo_intake_section.rs `run_cargo_intakes`: the queue drains only with the door fully open and no canister within CARGO_CANISTER_SIZE.length() (12.5 m) of the birth point, 4.4 m off the face; velocity is the ship's at that point plus eject_speed. -->

While undocked, select an item in the Inventory pane and press **Jettison** to pack it into canisters queued on your intake. See [Jettison items and pick up canisters](../../interface/inventory/#jettison-and-pickup). The door opens and the canisters leave one at a time, in queue order, at 3 m/s relative to your ship. Each canister starts 4.4 m from the door, and the next canister waits until no canister is within 12.5 m of that point. If **World in Tab** is set to **Stops**, they leave after you close the interface. If the intake is destroyed, you lose any canisters still waiting in its queue.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-cargo-jettison.webm (producer: loop_cargo) -->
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

A canister you jettison or mine holds up to 1,000 kg across all its stacks and has the mass of its contents. Within pull range of your intake, each canister shows an amber tag with its contents (such as `4 Hull plate`, or `Mixed cargo` for multiple item types) and total mass in kg. The tag is hidden while the canister is off-screen. A canister has 20 HP. If it is destroyed, its contents are lost. You can take a travel lock on a canister from up to 2 km, but you cannot take a combat lock on it. On the desktop build, a saved Open World keeps canisters in both loaded and unloaded sectors. Other scenarios do not save; canisters disappear when the scenario ends, and jettisoned items return to your cargo if you reload the scenario.

Canisters come from cargo that you jettison, ore from a [mining beam](../mining-beam/), and ships that are destroyed or neutralized. You can also find loose canisters in the [Open World](../../world-generation/#loose-cargo). A ship drop packs whole items in a fixed order and can mix parts, ore, and ammunition in one canister. A ship drops at most three canisters across its lifetime (neutralize and destroy drops combined), and always at least one per drop. A large drop is divided across fewer, heavier canisters that can exceed 1,000 kg to stay within that three-canister limit. A section that is shot off drops no canister; its parts stay on the hull until it drops cargo or you strip the wreck.

## Variants

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/cargo_intake.rs and assets/base/sections/base.content.nova. Mounted by crates/nova_authoring/src/base_content/ships/block.rs: `cargo_intake` on the mining tug, the salvage hauler, the light freighter, the interceptor, the raider, the patrol picket and the line warship, door up. The training picket carries none. -->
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

The base catalog includes two cargo intakes: the Cargo Intake Section (120 m pull at up to 8 m/s) and the Wide Intake Section (160 m pull at up to 10 m/s). The Mining Tug, Salvage Hauler, Light Freighter, Interceptor, Raider, Patrol Picket, and Line Warship carry a Cargo Intake Section on top of the hull, door up. The Training Picket has no cargo intake. You can add one to any ship in the Ship editor; other sections can attach to every face except the door. See [Ship sections for mods](../../../create/sections/#cargo-intake) for the fields a mod can change.
