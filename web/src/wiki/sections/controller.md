# Controller

<figure class="figure">
    <!-- Capture: assets/icon-controller.png (or a full shot) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-controller.png</span
        >
        <span class="figure__placeholder-note"
            >A controller section, the dark box in the middle,
            between a fuel tank, a cargo hull, and two turrets.</span
        >
    </div>
</figure>

The controller is the ship's flight computer. It rotates the ship toward the commanded heading and slows the turn so it stops on that heading. Every ship that a player or AI flies requires at least one working controller.

A ship with no working controller cannot steer and drifts or tumbles as a wreck. Destroying the **last** controller neutralizes a ship without destroying its hull. Autopilot commands (such as GOTO, STOP, and ORBIT) also use the controller to steer.

A damaged controller develops cracks and throws sparks after losing more than about one third of its integrity. It keeps full steering torque until it is destroyed. Steering degrades only when a controller is lost.

<a id="what-sets-how-hard-a-ship-turns"></a>
## What limits the turn rate of a ship

<!-- Stats verified against crates/nova_events/src/scale.rs (LOAD_LIMIT 8 * 9.81 m/s^2 :17) and crates/nova_ship/src/physics/attitude.rs (the two ceilings and the lower one winning :75-95 - the structural one is LOAD_LIMIT in m/s^2 over an arm in meters, so rad/s^2 comes out unchanged by the scale; the arm to the outer FACE of the furthest live section :157-184, engine world units crossed to Meters by its caller, reading 4.42 u (44.2 m) on the base Interceptor, the assembled mass properties :186-197, the sustained rate :111-113, the vector load a hard turn spends and the direction rule that holds it :117-145 with crates/nova_ship/src/physics/pd_controller.rs:156-190). The hull the widgets fly is interceptor in assets/base/ships/base.nova - 38 authored sections (28 light plates, the bridge, 2 PDC mounts, 5 basic drives, a docking collar and a door-up cargo intake 3x1x2 on the deck), mass 41.25, one flight computer at 9760 of torque, arm set by the nose tip plate (crates/nova_authoring/src/base_content/sections/controller.rs) - and web/tests/widgets.test.ts holds the widget's cell table to that ship's section count, mass and arm. Density is 1 and not authorable, so a section's mass IS its authored box (crates/nova_ship/src/sections/base_section.rs:470-471). Severing on a disconnected graph, and the rank that picks which body keeps the ship: crates/nova_ship/src/sections/integrity.rs:231-349,:345-385. -->

Two limits determine how fast a ship can turn. The lower limit applies:

- **Controller torque.** The controllers turn the mass of the ship. A heavier ship needs more torque to turn at the same rate.
- **Hull structure.** The hull can sustain up to 8 G of acceleration at its farthest point from the center of mass. A longer distance to the farthest section lowers the maximum angular acceleration.

<div class="widget" data-widget="controller-arm">
<p>The base Interceptor has a 44.2 m distance from its center of mass to the outer face of its nose tip. Because the hull can take 8 G, this distance limits its turn acceleration to 1.78 rad/s^2, while its single flight computer could apply 44.8 rad/s^2. If the nose is shot off, the center of mass moves back and the distance drops to 42.1 m. The limit rises to 1.86 rad/s^2, and a 180-degree turn takes 2.60 s instead of 2.66 s. If the hull is cut in the middle, only the bridge and the intake stay together, and twenty-one sections break off as wreckage.</p>
</div>

The Interceptor reaches its structural limit long before it runs out of controller torque. Both limits follow from the ship's shape, section mass, and total controller torque. A shorter ship turns faster than a long ship.

This has two effects in flight:

- **Hull damage can increase turn rate.** If outer sections such as the nose are shot off, the center of mass shifts and the remaining sections sit closer to it. The structural limit rises, so the surviving hull turns more sharply.
- **Holding a fast turn uses the structural limit.** Maintaining a turn rate already loads the hull. At the maximum turn rate, the hull has no margin left to turn faster even with more steering input. Slow the turn to regain turning margin.

<div class="widget" data-widget="controller-margin">
<p>The 8 G limit applies at the farthest point of the hull. Holding a turn and accelerating a turn both use part of this limit as a combined vector. The Interceptor keeps 97% of its 1.78 rad/s^2 margin at 38 deg/s and 83% at 57 deg/s. At 76.4 deg/s, holding the turn uses the full 8 G limit, so the ship cannot tighten the turn further.</p>
</div>

<a id="stacking-controllers"></a>
## Multiple controllers

A ship can mount more than one controller. The controllers share one steering loop, and the game adds their torque together.

On a ship that is already at its structural limit, extra controller torque does not increase turn rate. Only a heavy ship that is limited by torque turns faster with more controllers, until it reaches its structural limit. The test table below shows both cases.

<!-- Flown 170 degree flips, printed by crates/nova_ship/src/flight/tests/stacking.rs::size_decides_the_turn_and_stacking_only_helps_a_torque_bound_hull (:314). Light hull = the "fighter" rig, 3 unit cells (:284-290); heavy barge = the "barge" rig, 15 cells at 20x density (:298-304); 5 degree traverse gate :232; stack sizes :306; 170 degree turn :309. -->

| Computers | Light hull: flip | Heavy barge: flip | Heavy barge: overshoot |
| --- | --- | --- | --- |
| 1 | 2.77 s | 7.52 s | 6.7 deg |
| 2 | 3.17 s | 5.77 s | none |
| 4 | 3.37 s | 5.03 s | none |
| 10 | 3.48 s | 5.13 s | none |

The table measures the time to come within 5 degrees of the new heading during a 170-degree turn. Adding controllers makes the light hull slightly slower because of added mass. The heavy barge nearly halves its turn time by the fourth controller, where it reaches its structural limit.

Multiple controllers also improve stopping precision. A ship with more torque starts slowing its turn earlier so it stops on the commanded heading instead of overshooting it. In the barge test, the second controller removes the 6.7-degree overshoot. A tenth controller adds mass with almost no benefit.

A second controller also provides redundancy. If one controller is destroyed, the ship continues steering with the remaining controller. The ship is neutralized only when its last controller is destroyed.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-controller.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-controller.webm</span
        >
        <span class="figure__placeholder-note"
            >A short loop: a ship flipping to a new heading
            and settling on it without overshoot.</span
        >
    </div>
</figure>

## Variants

The base catalog includes two controllers: the Basic Controller Section and the Armoured Controller Section. The Armoured Controller has higher torque and integrity, with slightly higher steering lag. Total controller torque, ship mass, and hull length determine turning performance; on most ships, a second controller adds redundancy and stopping precision rather than a higher turn rate.

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/controller.rs (basic_controller_section health CONTROLLER_BASE_HEALTH 100.0, steering_lag 0.5, max_torque 9760.0). -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-controller.png</span></span></span><span class="catalog__title">Controller - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Torque</th><th>Steering lag</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-basic-controller-section.png</span></span></span></td><td><span class="catalog__name">Basic Controller Section</span><span class="catalog__id">basic_controller_section</span></td><td class="catalog__num">9760</td><td class="catalog__num">0.5 s</td><td class="catalog__num">100</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-armoured-controller-section.png</span></span></span></td><td><span class="catalog__name">Armoured Controller Section</span><span class="catalog__id">armoured_controller_section</span></td><td class="catalog__num">11000</td><td class="catalog__num">0.7 s</td><td class="catalog__num">160</td></tr>
</tbody>
</table>
</div>
