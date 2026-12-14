# Ship sections

<figure class="figure">
    <!-- Capture: assets/wiki-sections.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-sections.png</span
        >
        <span class="figure__placeholder-note"
            >A built ship with its hull, controller,
            thruster, turret and torpedo-bay sections called
            out - ideally labelled or lightly
            exploded.</span
        >
    </div>
    <figcaption class="figure__caption">
        Every part of a ship is a section with one job,
        and the ship is what they add up to.
    </figcaption>
</figure>

A ship is an assembly of sections, each with one job: hull blocks carry the structure, a controller turns it, thrusters push it, the turrets, torpedo bays and the railgun fight with it, a docking port holds it to another ship, a [cargo intake](cargo-intake/) drops and takes in cargo canisters, and a [mining beam](mining-beam/) cuts ore from the nearest rock ahead of its emitter. There is no hidden ship underneath - what a hull can do is exactly what its parts can do, and what it loses when a part is shot off is exactly that part's job. How a whole ship holds together and comes apart is on [Ships & damage](../ships/). This chapter is the parts themselves, one page per kind.

<div id="wiki-children"></div>

## What every section shares

- **It is a body.** A section is its own rigid piece with its own mass, its own integrity and its own collider. Its mass is the volume of the box it is hit on times its density. Every base section but the Capital Bulkhead has density 1, so a ship's mass is mostly its shape, and a big part is heavy because it is big.
- **It lives on a grid.** The build grid is 10 m cells. Most sections fill one; a torpedo tube fills two and the railgun three, and they weigh two and three cells to match. The scopes on these pages count in the same cells.
- **It bolts on through its faces.** Every section offers faces another can attach through, and the builder seats it so its working end points the right way: a hull block takes neighbours on any side, a thruster attaches by its forward face only so the plume is always clear of the ship.
- **It has one job, and keeps doing it.** A part does not degrade as it is hurt. A cracked, sparking drive pushes exactly as hard as a fresh one and a battered turret shoots as straight; what changes is what it looks like, until the moment it dies and the whole part comes off. [What damage looks like](../ships/#what-damage-looks-like) has the vocabulary.
- **Its variants share the kind.** Every kind ships in a handful of prototypes that differ in integrity and in the one stat the kind is about - the round a turret loads, the torpedo a bay carries, the grade of drive a hull needs. Each page lists its own at the foot.

## Reading a section page

Every page runs the same course: what the part does and the numbers that decide it, how it behaves in a fight, what it looks like as it is worn down, what it is like to face one on an enemy hull, and the shipped variants with their stats. Where a rule is worth playing with, the page carries a scope - the turret's arc, the thruster's mass and pull, the railgun's corridor - with the shipped numbers as the defaults.

## The catalog at a glance

The whole shipped catalog at a glance; every child page carries the full per-kind stats. A section weighs the space it fills times its density: the unit cells all weigh 1 t except the Capital Bulkhead at 1.5 t, so integrity and the kind stat are what mostly separate them. What breaks the pattern is the mounts that are not unit cells: a PDC turret is a half-cell cube at an eighth of the mass, a torpedo bay a two-cell tube, a railgun a three-cell spine, and the two large drives are 18 and 75 cells of block.

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/, one module per family: hull.rs (reinforced, cargo and tank 200, truss 120, light 60, solar panel 40, capital bulkhead 300), thruster.rs (basic 70 at 1.0, vector 480 at 9.0 over 3x3x2, capital 1250 at 75.0 over 5x5x3), controller.rs (100, max_torque 9760), turret.rs (pdc_turret_prototype, health 130, gatling at 100/s and twin at half per muzzle), torpedo_bay.rs (torpedo_bay_prototype and its two call sites), railgun.rs (railgun_lance_prototype), docking_port.rs, cargo_intake.rs and mining_beam.rs. -->
<table>
<thead>
<tr><th>Kind</th><th>Variant</th><th>Integrity</th><th>Signature stat</th></tr>
</thead>
<tbody>
<tr><td>Hull</td><td><span class="catalog__name">Reinforced Hull Section</span><span class="catalog__id">reinforced_hull_section</span></td><td class="catalog__num">200</td><td>structure only</td></tr>
<tr><td>Hull</td><td><span class="catalog__name">Capital Bulkhead</span><span class="catalog__id">capital_bulkhead_section</span></td><td class="catalog__num">300</td><td>structure only, 1.5 t</td></tr>
<tr><td>Hull</td><td><span class="catalog__name">Light Hull Section</span><span class="catalog__id">light_hull_section</span></td><td class="catalog__num">60</td><td>structure only</td></tr>
<tr><td>Hull</td><td><span class="catalog__name">Cargo Hull Section</span><span class="catalog__id">cargo_hull_section</span></td><td class="catalog__num">200</td><td>structure only</td></tr>
<tr><td>Hull</td><td><span class="catalog__name">Tank Hull Section</span><span class="catalog__id">tank_hull_section</span></td><td class="catalog__num">200</td><td>structure only</td></tr>
<tr><td>Hull</td><td><span class="catalog__name">Truss Section</span><span class="catalog__id">truss_hull_section</span></td><td class="catalog__num">120</td><td>open frame, mates at two ends</td></tr>
<tr><td>Hull</td><td><span class="catalog__name">Solar Panel Section</span><span class="catalog__id">solar_panel_section</span></td><td class="catalog__num">40</td><td>thin panel, mates side to side</td></tr>
<tr><td>Controller</td><td><span class="catalog__name">Basic Controller Section</span><span class="catalog__id">basic_controller_section</span></td><td class="catalog__num">100</td><td class="catalog__num">9760 torque</td></tr>
<tr><td>Controller</td><td><span class="catalog__name">Armoured Controller Section</span><span class="catalog__id">armoured_controller_section</span></td><td class="catalog__num">160</td><td class="catalog__num">11000 torque</td></tr>
<tr><td>Thruster</td><td><span class="catalog__name">Basic Thruster Section</span><span class="catalog__id">basic_thruster_section</span></td><td class="catalog__num">70</td><td class="catalog__num">1.0 thrust</td></tr>
<tr><td>Thruster</td><td><span class="catalog__name">Vector Thruster Section</span><span class="catalog__id">vector_thruster_section</span></td><td class="catalog__num">480</td><td class="catalog__num">9.0 thrust, 3x3x2</td></tr>
<tr><td>Thruster</td><td><span class="catalog__name">Capital Thruster Section</span><span class="catalog__id">capital_thruster_section</span></td><td class="catalog__num">1250</td><td class="catalog__num">75.0 thrust, 5x5x3</td></tr>
<tr><td>Turret</td><td><span class="catalog__name">PDC Turret (Kinetic)</span><span class="catalog__id">pdc_kinetic_turret_section</span></td><td class="catalog__num">130</td><td class="catalog__num">4.0 Kinetic at 100/s</td></tr>
<tr><td>Turret</td><td><span class="catalog__name">PDC Turret (Pierce)</span><span class="catalog__id">pdc_pierce_turret_section</span></td><td class="catalog__num">130</td><td class="catalog__num">2.0 Pierce at 100/s</td></tr>
<tr><td>Turret</td><td><span class="catalog__name">Twin PDC Turret (Kinetic)</span><span class="catalog__id">pdc_twin_kinetic_turret_section</span></td><td class="catalog__num">130</td><td class="catalog__num">4.0 Kinetic at 2 x 50/s</td></tr>
<tr><td>Turret</td><td><span class="catalog__name">Twin PDC Turret (Pierce)</span><span class="catalog__id">pdc_twin_pierce_turret_section</span></td><td class="catalog__num">130</td><td class="catalog__num">2.0 Pierce at 2 x 50/s</td></tr>
<tr><td>Torpedo bay</td><td><span class="catalog__name">Torpedo Bay (Serpent)</span><span class="catalog__id">torpedo_section</span></td><td class="catalog__num">100</td><td class="catalog__num">750 blast / 300 m</td></tr>
<tr><td>Torpedo bay</td><td><span class="catalog__name">Torpedo Bay (Lance)</span><span class="catalog__id">lance_torpedo_section</span></td><td class="catalog__num">100</td><td class="catalog__num">750 blast / 300 m</td></tr>
<tr><td>Torpedo bay</td><td><span class="catalog__name">Torpedo Bay (Dart)</span><span class="catalog__id">dart_torpedo_section</span></td><td class="catalog__num">100</td><td class="catalog__num">750 blast / 300 m</td></tr>
<tr><td>Railgun</td><td><span class="catalog__name">Railgun Lance</span><span class="catalog__id">railgun_lance_section</span></td><td class="catalog__num">180</td><td class="catalog__num">300 Pierce / 1800 power</td></tr>
<tr><td>Railgun</td><td><span class="catalog__name">Heavy Lance</span><span class="catalog__id">heavy_railgun_section</span></td><td class="catalog__num">180</td><td class="catalog__num">450 Pierce / 2700 power</td></tr>
<tr><td>Docking</td><td><span class="catalog__name">Docking Port Section</span><span class="catalog__id">docking_port_section</span></td><td class="catalog__num">90</td><td class="catalog__num">10 m gap / 15 deg</td></tr>
<tr><td>Docking</td><td><span class="catalog__name">Wide-Gate Docking Port Section</span><span class="catalog__id">wide_docking_port_section</span></td><td class="catalog__num">110</td><td class="catalog__num">15 m gap / 25 deg</td></tr>
<tr><td>Cargo intake</td><td><span class="catalog__name">Cargo Intake Section</span><span class="catalog__id">cargo_intake_section</span></td><td class="catalog__num">90</td><td class="catalog__num">1 m reach, 3x2x1</td></tr>
<tr><td>Cargo intake</td><td><span class="catalog__name">Wide Intake Section</span><span class="catalog__id">wide_intake_section</span></td><td class="catalog__num">120</td><td class="catalog__num">1.5 m reach, 3x2x1</td></tr>
<tr><td>Mining</td><td><span class="catalog__name">Mining Beam Section</span><span class="catalog__id">mining_beam_section</span></td><td class="catalog__num">90</td><td class="catalog__num">100 m / 1 pulse/s</td></tr>
<tr><td>Mining</td><td><span class="catalog__name">Long Mining Beam Section</span><span class="catalog__id">long_mining_beam_section</span></td><td class="catalog__num">110</td><td class="catalog__num">160 m / 1 pulse per 0.8 s</td></tr>
</tbody>
</table>
</div>
