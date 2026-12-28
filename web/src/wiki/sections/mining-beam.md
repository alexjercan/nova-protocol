# Mining beam

<figure class="figure">
    <!-- Capture: assets/wiki-section-mining-beam.png (producer: screenshot_mining_beam) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-mining-beam.png</span
        >
        <span class="figure__placeholder-note"
            >The mining tug's bow emitter deployed, its green
            beam running straight out to an ore rock about
            58 m ahead and ending on the rock's face.</span
        >
    </div>
</figure>

The mining beam is a fixed **one-cell emitter** behind two sliding doors that mines ore from asteroids. Point the ship at an asteroid and hold the mining beam key: the doors open, the emitter extends, and the beam pulses once per second. You can mine without a travel lock. Mined ore leaves the asteroid in cargo canisters that you collect with a [cargo intake](../cargo-intake/).

The emitter does not swivel, so turn the **ship** to aim it, the same way you aim a railgun. If more than one asteroid is in front of the beam, the beam hits the nearest asteroid.

<!-- Values from crates/nova_authoring/src/base_content/sections/mining_beam.rs: health 90 (MINING_BEAM_BASE_HEALTH), TRACK_SECONDS 0.3 per leg, reach 100 m, pulse_interval_seconds 1.0, carve_radius_cells 1.5 of the rock's field, whose cell is FIELD_CELL_WORLD 0.5 units, about 5 m (crates/nova_scenario/src/objects/asteroid_carve.rs). Per-section key: `input_mapping` entry -> `SpaceshipMiningInputBinding` in crates/nova_ship/src/input/player/weapons.rs; the mining tug's `mining_beam` takes V in crates/nova_authoring/src/base_content/scenarios/season_one/stage.rs (Kaveri); the editor default V with no pad button in crates/nova_editor/src/placement.rs `default_binds`. -->

| Mining beam stats | |
|---|---|
| Key | Hold <kbd>V</kbd> (or gamepad right trigger) on the Mining Tug |
| Deploy time | **0.3 s** for the doors, then **0.3 s** for the emitter |
| Range | **100 m** straight ahead of the emitter face |
| Rate | **1 pulse per second**, starting as soon as the emitter extends |
| Cut radius | Sphere of about **7.5 m** radius where the beam hits |
| Integrity | **90** |

<!-- Widget values: crates/nova_authoring/src/base_content/sections/mining_beam.rs:101-103 (reach 100 m, pulse 1 s, carve_radius_cells 1.5); FIELD_CELL_WORLD 0.5 units in crates/nova_scenario/src/objects/asteroid_carve.rs:108 (1.5 cells ~ 7.5 m); CARGO_CANISTER_MAX_MASS_G 1,000 kg in crates/nova_gameplay/src/inventory.rs; MINED_CANISTER_OFFSET 10 m and MINED_CANISTER_SPEED 2 m/s in crates/nova_scenario/src/mining.rs:93,97,895-925; direct nearest-asteroid aim and ore check in MiningRefusalType and aim_beam; a refusal is an info log and the authored refusal_sound at the emitter face in play_mining_pulse_sfx; canisters after the remesh :804-841. -->

<div class="widget" data-widget="mining-beam-checks">
<p>The mining beam cuts the nearest asteroid within 100 m. You can mine without a travel lock. Every pulse that hits an ore asteroid cuts ore. The ore appears in cargo canisters of up to 1,000 kg after the asteroid surface updates, starting at least 10 m back along the beam and drifting at 2 m/s relative to the asteroid.</p>
</div>

<a id="cutting-ore"></a>
## How to mine ore from an asteroid

<!-- Sources: crates/nova_ship/src/sections/mining_section.rs (deployment) and crates/nova_scenario/src/mining.rs (aim, carving, reward and canisters). -->

1. **Aim the ship at the asteroid.** The Mining Tug mounts its emitter at the tip of its forward bow boom, so point the nose at the asteroid and move within 100 m. A travel lock is optional and does not choose which asteroid the beam cuts.
2. **Hold the mining beam key.** The doors open and the emitter extends. The beam fires once when deployed and then once per second while you hold the key.
3. **Release the key to stop.** The emitter retracts and the doors close. Pressing or releasing the key mid-cycle reverses from the current position.

The mining beam stops at the nearest asteroid within 100 m of its face, even if that asteroid contains no ore. If the beam misses, no beam is drawn and the game plays an error sound each pulse; check your aim and range. Ships and other bodies do not block the beam.

When the beam hits an asteroid, it draws the beam, shows sparks, and plays a pulse sound. Every pulse carves solid material. On an untouched asteroid, the first pulse starts a fraction of a second later. Visible cuts without ore canisters mean that asteroid yields no ore.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-mining-beam.webm (producer: screenshot_mining_beam) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-mining-beam.webm</span
        >
        <span class="figure__placeholder-note"
            >The bow emitter through a whole cycle: the doors
            part, the tip runs out, the beam pulses through the
            canisters earlier cuts freed and into the
            rock, and on release the tip runs in and the doors
            shut.</span
        >
    </div>
</figure>

<a id="where-the-ore-goes"></a>
## Asteroid ore and canister collection

<!-- Ore by asteroid: the base `on OnAsteroidMined` handlers in assets/base/asteroids/base.nova (builder crates/nova_authoring/src/base_content/asteroids.rs); their one-ore table rolls once per field corner cut (crates/nova_scenario/src/mining.rs `carve`), paid once the rock's remesh lands; canisters of at most CARGO_CANISTER_MAX_MASS_G 1,000 kg (crates/nova_gameplay/src/inventory.rs), born MINED_CANISTER_OFFSET 1 unit (10 m) off the last cut back along the beam, or further out by the same step until the rock leaves it room, and drifting at MINED_CANISTER_SPEED 0.2 units/s (2 m/s) plus the rock's own motion there. Ore mass 10 kg each: mass_g in crates/nova_authoring/src/base_content/items.rs `item_catalog`. Open-world asteroid pool: rock_designs.natural in assets/base/base.bundle.nova. -->

In Open World, the asteroid type determines which ore a cut produces. Scenarios can define their own mining rewards or disable ore drops; for example, the Chapter One Mining Tug cuts asteroids but produces no ore canisters. Each unit of base ore weighs 10 kg, so one canister holds up to 100 units.

| Asteroid type | Ore |
| --- | --- |
| rock | Stone ore |
| metal | Iron ore |
| ice | Water ice |
| carbon | Carbon ore |

After the asteroid surface updates, mined ore appears in cargo canisters of up to 1,000 kg. Canisters appear one at a time, 10 m back along the beam from the last cut (or farther back if the hole is too narrow), drifting away at 2 m/s relative to the asteroid. If a ship or another canister is in that place, the canister appears in the nearest free place beside or behind it. Even if you mine away the entire asteroid, its remaining canisters still spawn. Aim your [cargo intake](../cargo-intake/#taking-a-canister-in) toward the canisters: any canister within 120 m shows a label and line, and the intake pulls it in. Open World saves preserve canisters; other scenarios keep them only for the current session.

<figure class="figure">
    <!-- Capture: assets/wiki-section-mining-beam-carve.png (producer: screenshot_mining_beam) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-mining-beam-carve.png</span
        >
        <span class="figure__placeholder-note"
            >The same asteroid after the beam is released: a crater
            cut into its face where the beam hit, and three ore
            canisters drifting away from it.</span
        >
    </div>
</figure>

To sell mined ore in New Game, dock at a station that trades. Open **Inventory**, select the ore under **Your ship**, choose a quantity, and press **Sell**. The station pays from its own credits and requires enough free cargo space. See [Buy and sell](../../interface/inventory/#buy-and-sell) for market prices, or use [Craft](../../interface/inventory/#crafting) to refine ore.

## Variants

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/mining_beam.rs and assets/base/sections/base.content.nova. Mounted by crates/nova_authoring/src/base_content/ships/block.rs: `mining_beam` at the mining tug's boom tip, cell (0, 0, -6). -->
<div class="catalog__head"><span class="catalog__title">All mining beam sections</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Reach</th><th>Rate</th><th>Cut</th><th>Deploy</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-mining-beam-section.png</span></span></span></td><td><span class="catalog__name">Mining Beam Section</span><span class="catalog__id">mining_beam_section</span></td><td class="catalog__num">100 m</td><td class="catalog__num">1 pulse/s</td><td class="catalog__num">1.5 field cells</td><td class="catalog__num">0.6 s</td><td class="catalog__num">90</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-long-mining-beam-section.png</span></span></span></td><td><span class="catalog__name">Long Mining Beam Section</span><span class="catalog__id">long_mining_beam_section</span></td><td class="catalog__num">160 m</td><td class="catalog__num">1 pulse / 0.8 s</td><td class="catalog__num">1.5 field cells</td><td class="catalog__num">0.6 s</td><td class="catalog__num">110</td></tr>
</tbody>
</table>
</div>

The Mining Tug carries a Mining Beam Section at the tip of its forward bow boom. In the ship editor, you can attach a mining beam to any ship on any face except the emitter face. The **Hull** pane lists it as `MNG`. See [Ship sections for mods](../../../create/sections/#mining) for fields that a mod can change.
