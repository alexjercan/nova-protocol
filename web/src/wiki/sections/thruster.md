# Thruster

<figure class="figure">
    <!-- Capture: assets/icon-thruster.png (or a full shot) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-thruster.png</span
        >
        <span class="figure__placeholder-note"
            >A thruster burning at the back of a ship without
            its outer plates.</span
        >
    </div>
</figure>

A thruster produces **forward thrust** and drives the exhaust plume. Acceleration depends on the combined thrust of your thrusters and the total mass of your ship, cargo included. Each section's mass is its collision box volume multiplied by its density, and the cladding skin plates on base ships also add mass.

<!-- Stats verified against crates/nova_authoring/src/base_content/sections/thruster.rs (basic_thruster_section magnitude 1.0, no authored collider so the unit cube default applies) and crates/nova_ship/src/sections/ (thruster magnitude is an IMPULSE PER FIXED TICK handed to avian with no dt, thruster_section.rs:484-497 and :620, at Bevy's own 64 Hz :497; mass is collider volume times authored density, `BaseSectionConfig::mass`, and every section of these three hulls has density 1; skin plates at SKIN_DENSITY 0.25, crates/nova_ship/src/sections/shell_skin.rs:96, on every base hull, crates/nova_authoring/src/base_content/ships/mod.rs:303, and inside the ComputedMass flight divides by, crates/nova_ship/src/flight/authority.rs:153; unit-cube collider default base_section.rs:79-85). Structure masses are the summed volumes of each ship's own authored cells, skin excluded, in assets/base/ships/base.nova: training_picket (21 sections: 16 light cells, 1 computer, 2 basic drives, 1 PDC mount, 1 docking port; mass 20.125), mining_tug (28: 19 reinforced, 2 truss, 1 computer, 1 mining beam, 1 cargo intake 3x2x1, 3 basic drives, 1 docking port; mass 33) and interceptor (38: 28 light cells, 1 computer, 2 PDC mounts, 1 cargo intake 3x2x1, 5 basic drives, 1 docking port; mass 41.25). The tug flies three basic drives, the interceptor five and the picket two. A thruster's magnitude is an engine impulse, so the widget's m/s^2 crosses back through METERS_PER_UNIT 10.0, crates/nova_events/src/units.rs:32. -->

<div class="widget" data-widget="thruster-mass">
<p>All three ships use Basic Thrusters with 1.0 thrust each. The Mining Tug has three thrusters and an unclad mass of 33.00 t (up to 58 m/s^2). The Interceptor has five thrusters and 41.25 t (up to 78 m/s^2). The Training Picket has two thrusters and 20.13 t (up to 64 m/s^2). Cladding plates add mass and lower these numbers. Adding more Basic Thrusters increases both thrust and mass, with diminishing returns up to a theoretical maximum of 640 m/s^2.</p>
</div>

A thruster attaches only by its front face. The Ship editor always mounts it with the exhaust facing away from the hull.

<a id="balancing-thrust-through-the-hull"></a>
## Off-center thrusters and thrust balance

An off-center thruster would normally spin the ship. The flight computer prevents this by adjusting each thruster's throttle to balance forward thrust through the current center of mass, using off-axis thrusters for counter-torque when needed and steering to cancel any tiny leftover spin. An asymmetric or battle-damaged ship still flies straight; losing a thruster on one side reduces your forward thrust without losing control.

<a id="what-a-hurt-drive-tells-you"></a>
## Damaged thrusters

After losing more than about one third of its integrity, a thruster shows cracks, throws sparks, and its exhaust plume becomes shorter and uneven. A damaged thruster still delivers full thrust until it is destroyed.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-thruster.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-thruster.webm</span
        >
        <span class="figure__placeholder-note"
            >A short loop: throttle rolling up, plumes
            brightening, the ship pulling away.</span
        >
    </div>
</figure>

## Variants

The base catalog includes three thrusters. The Basic Thruster is 1x1x1 with 1.0 thrust, the Vector Thruster is 3x3x2 with 9.0 thrust, and the Capital Thruster is 5x5x3 with 75.0 thrust. Their thrust per unit of mass is 1.0, 0.5, and 1.0. Larger thrusters replace many small ones, leaving fewer sections to protect. All three attach only by their front face.

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/thruster.rs (basic_thruster_section health THRUSTER_BASE_HEALTH, magnitude 1.0, single forward socket, no authored collider so the unit cube; vector_thruster_section 3x3x2, health 480, magnitude 9.0 through large_thruster_prototype, which authors the cuboid collider; capital_thruster_section 5x5x3, health 1250, magnitude 75.0). -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-thruster.png</span></span></span><span class="catalog__title">Thruster - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Box</th><th>Thrust</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-basic-thruster-section.png</span></span></span></td><td><span class="catalog__name">Basic Thruster Section</span><span class="catalog__id">basic_thruster_section</span></td><td class="catalog__num">1x1x1</td><td class="catalog__num">1.0</td><td class="catalog__num">70</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-vector-thruster-section.png</span></span></span></td><td><span class="catalog__name">Vector Thruster Section</span><span class="catalog__id">vector_thruster_section</span></td><td class="catalog__num">3x3x2</td><td class="catalog__num">9.0</td><td class="catalog__num">480</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-capital-thruster-section.png</span></span></span></td><td><span class="catalog__name">Capital Thruster Section</span><span class="catalog__id">capital_thruster_section</span></td><td class="catalog__num">5x5x3</td><td class="catalog__num">75.0</td><td class="catalog__num">1250</td></tr>
</tbody>
</table>
</div>
