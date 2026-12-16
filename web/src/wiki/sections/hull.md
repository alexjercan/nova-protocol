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
            >A hull section on a ship, ideally showing where
            other sections bolt onto it.</span
        >
    </div>
</figure>

The hull is the ship's **passive structure**. It provides integrity and the connective backbone every other section mounts to. A hull has no active behavior of its own - it is what the rest of the ship is built around, and what keeps taking hits while the working sections keep doing their jobs.

Because integrity is per-section, a hull soaks damage locally: a hit on one side chews through the sections there while the far side stays intact, so where a shot lands matters, not just whether it landed.

A hull cell keeps the shape it was built in. What it does instead is **crack**: dark fractures spreading as its own integrity falls, glowing through when it is about to fail, burnt out cold when it dies - and then the whole cell leaves at once. It throws no sparks, because a hull has nothing in it to short out.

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
            >A short loop: identical hull cells step from
            clean plating through dark cracks, hot fractures,
            and final failure.</span
        >
    </div>
</figure>

## Variants

Seven hulls ship. The cargo and tank cells match the reinforced cell stat for stat today; what they buy is a hull that reads as what it carries, and the light cell is the scavenger grade at a third of the integrity. The truss and the solar panel are station parts: an open girder cell that joins only at its two ends, and a panel a tenth of a cell thick that joins only side to side. The Capital Bulkhead wears the reinforced art with half again the integrity and mass: 300 integrity and 1.5 t, against 200 and 1 t. The [Capital hulls](../../research/#the-base-tree) research node opens it, and NPC civilizations that hold the node can mount it.

A section's mass is the volume of the box it is hit on times its density. Every base section has density 1 except the Capital Bulkhead, at 1.5.

That is why the integrity column below is not the order you want when you are choosing what to bolt on - and it is not only a hull question, because everything else you bolt on is weighed the same way.

<!-- Stats verified against crates/nova_ship/src/sections/base_section.rs (`BaseSectionConfig::mass`: collider volume times authored density; the unit-cube collider a section with no authored collider falls back to) and the authored boxes themselves, under crates/nova_authoring/src/base_content/sections/: hull.rs (reinforced_hull_section 200, light_hull_section 60, cargo_hull_section and tank_hull_section 200, capital_bulkhead_section 300 at density 1.5 - all five with no authored collider, so the unit-cube fallback); thruster.rs (capital_thruster_section 1250 over a 5x5x3 box, vector_thruster_section 480 over 3x3x2, basic_thruster_section 70 as a unit cube); railgun.rs (railgun_lance_section 180 over LANCE_CELLS 1x1x3); turret.rs (pdc_kinetic_turret_section 130 over a 0.5-cell cube); torpedo_bay.rs (torpedo_section 100 over BAY_CELLS 1x1x2); controller.rs (basic_controller_section 100, a unit cube). -->

<div class="widget" data-widget="hull-armour">
<p>Ranked by integrity the Capital Thruster Section (1250) looks like the toughest part in the catalog and the PDC Turret Section (130) like the worst. The drive is a 5x5x3 box - 75 of mass - and the mount is a 0.5-cell cube at 0.125, so per unit of mass it is 17 against 1040 and the ranking is exactly backwards. Across the nine prototypes here the spread runs a factor of 62, which the health column alone never shows.</p>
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

Enemy-grade ships thin these same cells down with per-ship integrity patches rather than separate prototypes.
