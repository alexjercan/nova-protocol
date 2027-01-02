# Hull

<figure class="figure">
    <!-- Capture: assets/icon-hull.png (or a full shot) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-hull.png</span
        >
        <span class="figure__placeholder-note"
            >A hull section at the front of a ship without its
            outer plates, with a turret and a torpedo bay
            attached beside it.</span
        >
    </div>
</figure>

Hull sections form the passive structure of a ship. They add integrity and provide mounting points for other sections. A hull section has no active function that you control; it absorbs damage while attached equipment keeps working.

Each section tracks its own integrity. A hit damages the sections near the point of impact, while sections on the far side of the ship stay intact.

A damaged hull section keeps its shape and shows dark **cracks** that spread as integrity drops. The cracks glow when the section is near failure, and at 0 integrity the whole section detaches. A hull section does not throw sparks.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-hull.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-hull.webm</span
        >
        <span class="figure__placeholder-note"
            >A short loop: a ship takes damage in steps. Plates
            break off, the sections below get dark and cracked,
            and then they fail.</span
        >
    </div>
</figure>

## Variants

The base catalog includes seven hull variants that you can build. The Cargo Hull and Tank Hull have the same stats as the Reinforced Hull and use different models. The Light Hull has less than a third of that integrity. The Truss and Solar Panel are station parts: a Truss attaches only at its two ends, and a Solar Panel is one tenth of a cell thick and attaches only side to side. The Capital Bulkhead has 300 integrity and a mass of 1.5 t, compared with 200 integrity and 1 t for the Reinforced Hull. The [Capital hulls](../../research/#the-base-tree) research node unlocks the Capital Bulkhead for you and for NPC civilizations that hold the node.

Derelict solar arrays and station frames also have bent, cut, and torn versions of the Truss and the Solar Panel. You cannot build these parts, and you get no parts when you remove them.

Buoys, signs, and work rigs are made of hull sections too: warning lights, floodlights, light bars, direction signs, drills, robotic arms, pumps, and work racks. You cannot build them.

A section's mass is the volume of its collision box multiplied by its density. Every base section has density 1 except the Capital Bulkhead, which has density 1.5.

Compare both integrity and mass when choosing sections, because a section with high total integrity can also carry high mass.

<!-- Stats verified against crates/nova_ship/src/sections/base_section.rs (`BaseSectionConfig::mass`: collider volume times authored density; the unit-cube collider a section with no authored collider falls back to) and the authored boxes themselves, under crates/nova_authoring/src/base_content/sections/: hull.rs (reinforced_hull_section 200, light_hull_section 60, cargo_hull_section and tank_hull_section 200, capital_bulkhead_section 300 at density 1.5 - all five with no authored collider, so the unit-cube fallback); thruster.rs (capital_thruster_section 1250 over a 5x5x3 box, vector_thruster_section 480 over 3x3x2, basic_thruster_section 70 as a unit cube); railgun.rs (railgun_lance_section 180 over LANCE_CELLS 1x1x3); turret.rs (pdc_kinetic_turret_section 130 over a 0.5-cell cube); torpedo_bay.rs (torpedo_section 100 over BAY_CELLS 1x1x2); controller.rs (basic_controller_section 100, a unit cube). -->

<div class="widget" data-widget="hull-armour">
<p>The Capital Thruster Section has 1,250 integrity and a mass of 75 t (about 17 integrity per tonne). The PDC Turret Section has 130 integrity and a mass of 0.125 t (1,040 integrity per tonne). Across the nine prototypes compared here, integrity per unit of mass varies by a factor of 62.</p>
</div>

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/hull.rs (reinforced 200, light 60, cargo 200, tank 200, truss 120, solar panel 40, capital bulkhead 300). -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-hull.png</span></span></span><span class="catalog__title">Hull - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-reinforced-hull-section.png</span></span></span></td><td><span class="catalog__name">Reinforced Hull Section</span><span class="catalog__id">reinforced_hull_section</span></td><td class="catalog__num">200</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-capital-bulkhead-section.png</span></span></span></td><td><span class="catalog__name">Capital Bulkhead</span><span class="catalog__id">capital_bulkhead_section</span></td><td class="catalog__num">300</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-light-hull-section.png</span></span></span></td><td><span class="catalog__name">Light Hull Section</span><span class="catalog__id">light_hull_section</span></td><td class="catalog__num">60</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-cargo-hull-section.png</span></span></span></td><td><span class="catalog__name">Cargo Hull Section</span><span class="catalog__id">cargo_hull_section</span></td><td class="catalog__num">200</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-tank-hull-section.png</span></span></span></td><td><span class="catalog__name">Tank Hull Section</span><span class="catalog__id">tank_hull_section</span></td><td class="catalog__num">200</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-truss-hull-section.png</span></span></span></td><td><span class="catalog__name">Truss Section</span><span class="catalog__id">truss_hull_section</span></td><td class="catalog__num">120</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-solar-panel-section.png</span></span></span></td><td><span class="catalog__name">Solar Panel Section</span><span class="catalog__id">solar_panel_section</span></td><td class="catalog__num">40</td></tr>
</tbody>
</table>
</div>

Scenarios can also set custom per-ship integrity values for these same hull sections.
