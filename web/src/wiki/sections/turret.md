# Turret

<figure class="figure">
    <!-- Capture: assets/icon-turret.png (or a full shot) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-turret.png</span
        >
        <span class="figure__placeholder-note"
            >A turret on the side of a ship, with its barrels
            pointing away from the hull.</span
        >
    </div>
</figure>

A turret is an articulated weapon mount that rotates and elevates one or more barrels. It aims ahead of your combat lock target using intercept lead and fires bullet projectiles at its configured fire rate. A turret with multiple barrels aims and fires all of them at once.

Turrets aim at the fine-locked section on your combat lock target if you selected one, falling back to the target ship's live structure and then to the center of your screen.

<a id="aiming-with-lead"></a>
## Turret aim and target lead

With a combat lock, a turret calculates **intercept lead** from the target's velocity and acceleration relative to your ship, bounded by its yaw, pitch, and fire-rate limits. Rounds deal damage on contact with no physical push. Their [damage type](../../combat-weapons/#damage-types) controls penetration, and [gravity wells](../../gravity-wells/) bend their path. PDC turrets prioritize incoming torpedoes when point defense is active. Twin-barrel PDCs fire two offset streams that share one magazine and one total fire rate (see [Variants](#variants)).

<a id="barrel-discipline"></a>
## When a turret holds fire

In combat mode without a combat lock, hold fire to shoot while the turret turns toward the center of your screen. Rounds leave along the barrel's current direction while it turns. The turret must be deployed and have ammunition.

With a combat lock or under flight computer control, a turret waits until its barrel aligns with its aim point. With a combat lock, it also waits for a predicted intercept within projectile lifetime, though it still tracks an out-of-range target without firing. The allowed aim error depends on the target's apparent size from the turret (wider for a large or close ship, tighter for a small or distant target such as a torpedo), down to a minimum of about **0.4 degrees**.

A turret that cannot reach the target within its firing limits holds fire while other turrets that can reach it keep shooting. Holding fire saves ammunition that would otherwise miss.

<a id="what-it-can-bear-on"></a>
## Turret firing arc

<!-- Stats verified against crates/nova_authoring/src/base_content/sections/turret.rs (turret_joint_tree: traverse limits None/None, elevation min -TURRET_DEPRESSION_LIMIT to FRAC_PI_2 where that constant is PI/18, hinge speed PI rad/s; pdc_turret_prototype: muzzle_speed 1,000 m/s x projectile_lifetime 2.0 = 2 km of reach, and crates/nova_ship/src/sections/turret_section/config.rs:133-137 states that product IS the reach) and crates/nova_ship/src/sections/turret_section/aim.rs (fire gate on_target_cone = atan(hit radius / distance) :68, floored at FIRE_GATE_FLOOR_RAD :92 = the settled aim AIM_SETTLED_RAD :83 (each hinge's AIM_DEADBAND_RAD 0.004 rad :591, times sqrt 2) plus MUZZLE_SPREAD_RAD 0.1 deg (firing.rs:44), about 0.42 deg, and falling back to POINT_AIM_ON_TARGET_RAD = POINT_AIM_RADIUS / CLOSE_ENGAGEMENT_RANGE = 0.92 deg for a commanded point with no body under it :51; the per-muzzle gate muzzle_on_target :117; the fixture hull figures are HullRadius 194.2 m carrier and 47.8 m skiff and the Serpent's 12.2 m envelope, measured by system_hull_scaling and system_borrowed_battery, giving 11.0 / 2.7 / 0.7 deg at 1 km; the reachability test is derived from the elevation hinge alone, arc.rs:46-102). -->

A turret rotates 360 degrees in yaw. Its barrel elevates from 10 degrees below level up to straight above the turret; it cannot aim lower because its own ship is in the way.

<div class="widget" data-widget="turret-arc">
<p>A turret rotates 360 degrees in yaw and elevates from 10 degrees below level to vertical, covering 58.7 percent of all directions with a blind cone underneath. Both hinges turn at 180 deg/s simultaneously, so a 90-degree turn takes 0.5 s. Nominal range is 2 km (muzzle speed multiplied by projectile lifetime).</p>
</div>

Because of this blind cone, [point defense](#point-defense) assigns targets per turret. A torpedo salvo arriving from one side meets only the turrets that can aim in that direction, so mount turrets on both top and bottom faces for full coverage.

<a id="reach-and-closing-speed"></a>
## Turret range and closing speed

Turrets are **short-range** weapons. A base PDC round expires after 2 seconds, giving a nominal range of **2 km**. Enemy ships use the same base turrets with the same 2 km range and typically fight around **1 km**, holding fire until you are within range. Because projectiles inherit your ship's velocity, closing on a target extends effective range and damage while flying away reduces both. See [closing speed](../../combat-weapons/#closing-speed) and the [weapon range comparison](../../combat-weapons/#three-reaches).

<a id="how-far-a-round-travels"></a>
## Kinetic and Pierce round penetration

A projectile's damage type determines what happens after it hits a section.

A **Kinetic** round carries its damage as a budget. If it destroys a section, it spends only that section's remaining integrity and carries the leftover damage into the next section behind it (for example, a 100-damage round destroying a 20 HP section hits the next section for 80). The first section it fails to destroy stops the round, and its total damage never exceeds its starting damage.

A **Pierce** round uses a separate **power** budget for penetration. Crossing a section costs power based on that section's **maximum integrity**, even if the section is already damaged or destroyed by the hit. The round deals its full damage to every section it crosses until its power runs out.

Sections with low maximum integrity cost little penetration power, while heavy blocks such as Reinforced Hull cost much more. Damaging a section beforehand does not lower the power required for a Pierce round to cross it.

There is no cap on how many sections a Pierce round can cross while it still has power, so it can pass through many light sections in a line. Penetration stops when power runs out or when the round hits a modded section with no integrity rating.

<div class="widget" data-widget="round-travel">
<p>Worked example: five light hull sections at 60 HP each. A 100-damage Kinetic round at 1,000 m/s destroys the first section and hits the second for 40; at 2,000 m/s it deals twice the damage and destroys three. A Pierce round deals its full damage to every section it crosses: at 1,000 m/s each crossing costs 60 of its 300 power, crossing all five; at 3,000 m/s each crossing costs 20 power, crossing fifteen.</p>
</div>

Asteroids and planets stop bullets of either damage type. Projectile hits chip material off [asteroids](../../combat-weapons/#shooting-rock), while planets take no damage. Torpedoes detonate on impact and do not pass through sections.

<a id="trigger-discipline"></a>
## Turret magazine and reload

Every weapon refills its magazine from matching ammunition in your cargo (see [Magazines](../../combat-weapons/#magazines)). Station PDC turrets draw from a dedicated station reserve instead of station cargo, so they keep firing even if you buy out the station's PDC rounds. The table below compares the three weapon families:

<!-- Stats verified against crates/nova_authoring/src/base_content/sections/ (turret.rs: PDC ammunition Limited(500), reload delay 3.0 / amount 200, fire_rate 100; torpedo_bay.rs: bay ammunition Limited(6), reload delay 10.0 / amount 1, fire_rate 1.0; railgun.rs: ammunition Limited(1), reload delay 12.0 / amount 1, charge 1.5) and crates/nova_ship/src/sections/ammo.rs (a successful shot resets the clock in `SectionReload::on_shot`, each completed delay restores one batch in `SectionReload::advance`, `batch_rounds` clamps it at capacity and at the cargo's matching reserve, an empty `SectionAmmo::try_consume` never reaches `on_shot`). The sustained column is this page's own arithmetic, amount / (delay + batch fire time), and assumes cargo has a matching reserve for every batch. -->

| Weapon | Magazine | Fire rate | Reload batch | Full reload time | Sustained rate |
| --- | --- | --- | --- | --- | --- |
| PDC turret | 500 rounds | 100 /s | 200 rounds per 3 s | 9 s | 40 rounds/s |
| Torpedo bay | 6 torpedoes | 1 /s | 1 torpedo per 10 s | 60 s | 0.09 /s |
| Railgun | 1 shell | one per 1.5 s charge | 1 shell per 12 s | 12 s | 0.07 /s |

<div class="widget" data-widget="ammo-rhythm">
<p>A PDC turret holds 500 rounds and fires at 100 rounds/s, emptying in 5 s of continuous fire. After 3 s without firing it reloads 200 rounds; firing before those 3 s finish resets the timer. Pausing between batches sustains 40 rounds/s. A torpedo bay holds 6 torpedoes and reloads 1 every 10 s (60 s from empty). A railgun holds 1 slug and reloads it in 12 s, plus its 1.5 s charge. Reloading stops when cargo has no matching ammunition left.</p>
</div>

## Point defense

In point defense, each turret chooses its own incoming torpedo from those inside its firing arc. A turret is only assigned torpedoes it can actually aim at, which naturally splits fire across an incoming salvo.

Each turret keeps tracking its assigned torpedo until the torpedo is destroyed, leaves the firing arc, or a more urgent threat arrives. This avoids wasting time swinging back and forth between targets.

Only turrets that can aim at a torpedo's approach direction can intercept it. See [Combat point defense](../../combat-weapons/#point-defense) for when automatic point defense is active on your ship.

<a id="stowed-between-fights"></a>
## Turret stowing and deploying

<!-- Behavior verified against crates/nova_ship/src/sections/turret_section/stow.rs (deploy demand: weapons hot OR tracked target OR point-defense assignment, drive_turret_stow; settle STOW_SETTLE_SECONDS = 4.0; aim gate crates/nova_ship/src/sections/turret_section/aim.rs and fire gate firing.rs both skip a non-Deployed mount) and the authored travel times in crates/nova_authoring/src/base_content/sections/turret.rs pdc_stow_tracks (lift 0.9 s down / 0.35 s up, lids 0.5 s / 0.25 s). -->

Out of combat, a turret folds into its housing and closes its cover. It deploys when you enter combat mode, track a target, or receive a point-defense assignment, and stows again after a few seconds outside combat mode with no target.

Deployment takes under a second, during which a stowed turret cannot track or fire. Point defense assigns targets early enough for turrets to deploy before torpedoes enter firing range. Outside combat mode and without a combat lock, the fire button does nothing. Enter combat mode to deploy your turrets.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-turret-stow.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-turret-stow.webm</span
        >
        <span class="figure__placeholder-note"
            >A turret close up. The cover opens and the gun rises
            when combat mode starts. Then the barrel points up,
            the gun goes down into the housing, and the cover
            closes.</span
        >
    </div>
</figure>

<figure class="figure">
    <!-- Capture: assets/wiki-section-turret-twin.png (producer: screenshot_section_weapons) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-turret-twin.png</span
        >
        <span class="figure__placeholder-note"
            >The twin mount deployed over its open housing,
            both barrels reading side by side.</span
        >
    </div>
</figure>

A damaged turret develops cracks and throws sparks after losing more than about one third of its integrity. It keeps its full fire rate and aiming performance until it is destroyed.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-turret.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-turret.webm</span
        >
        <span class="figure__placeholder-note"
            >A short loop: four turrets on one ship fire tracer
            bursts at torpedoes that come from many directions.</span
        >
    </div>
</figure>

## Variants

The base catalog includes four turrets on two mounts. The PDC Turret uses one compact barrel, and the Twin PDC Turret uses two barrels on a wider mount. Each barrel on a twin turret fires at half the single-barrel rate, giving both mounts the same total fire rate and magazine drain. Both mounts come in Kinetic and Pierce versions; Pierce rounds deal half the per-hit damage of Kinetic rounds but can penetrate multiple sections. See [Damage types](../../combat-weapons/#damage-types).

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/turret.rs: shared joint tree turret_joint_tree (yaw unlimited, pitch -10deg to +90deg, slew PI); pdc_turret_prototype (health TURRET_BASE_HEALTH 130, muzzle 100, lifetime 2.0, magazine 500, reload 3.0s/200) with its four call sites in prototypes() - gatlings on gatling_art at GATLING_FIRE_RATE 100, twins on twin_art (two muzzles at x +-0.12) at TWIN_FIRE_RATE = half per muzzle; damage kinetic 4.0, pierce 2.0. Every armed base hull mounts the kinetic gatling, seated on a hull face like any other section. -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-turret.png</span></span></span><span class="catalog__title">Turret - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Damage</th><th>Type</th><th>Fire rate</th><th>Magazine</th><th>Recharge</th><th>Muzzle</th><th>Reach</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-pdc-kinetic-turret-section.png</span></span></span></td><td><span class="catalog__name">PDC Turret (Kinetic)</span><span class="catalog__id">pdc_kinetic_turret_section</span></td><td class="catalog__num">4.0</td><td>Kinetic</td><td class="catalog__num">100/s</td><td class="catalog__num">500</td><td class="catalog__num">200 / 3 s</td><td class="catalog__num">1,000 m/s</td><td class="catalog__num">2 km</td><td class="catalog__num">130</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-pdc-pierce-turret-section.png</span></span></span></td><td><span class="catalog__name">PDC Turret (Pierce)</span><span class="catalog__id">pdc_pierce_turret_section</span></td><td class="catalog__num">2.0</td><td>Pierce</td><td class="catalog__num">100/s</td><td class="catalog__num">500</td><td class="catalog__num">200 / 3 s</td><td class="catalog__num">1,000 m/s</td><td class="catalog__num">2 km</td><td class="catalog__num">130</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-pdc-twin-kinetic-turret-section.png</span></span></span></td><td><span class="catalog__name">Twin PDC Turret (Kinetic)</span><span class="catalog__id">pdc_twin_kinetic_turret_section</span></td><td class="catalog__num">4.0</td><td>Kinetic</td><td class="catalog__num">2 x 50/s</td><td class="catalog__num">500</td><td class="catalog__num">200 / 3 s</td><td class="catalog__num">1,000 m/s</td><td class="catalog__num">2 km</td><td class="catalog__num">130</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-pdc-twin-pierce-turret-section.png</span></span></span></td><td><span class="catalog__name">Twin PDC Turret (Pierce)</span><span class="catalog__id">pdc_twin_pierce_turret_section</span></td><td class="catalog__num">2.0</td><td>Pierce</td><td class="catalog__num">2 x 50/s</td><td class="catalog__num">500</td><td class="catalog__num">200 / 3 s</td><td class="catalog__num">1,000 m/s</td><td class="catalog__num">2 km</td><td class="catalog__num">130</td></tr>
</tbody>
</table>
</div>

Nominal range is muzzle speed multiplied by the 2 s round lifetime, measured with the gun at rest relative to its target. See [Turret range and closing speed](#reach-and-closing-speed) for how ship motion affects range. All other columns list base variant values, which mods can customize.

<!-- No base ship patches a turret's health. The only turret patch in base scenarios is the tutorial range's own gun, TRAINER_GUN_HEALTH 1,300, crates/nova_authoring/src/base_content/scenarios/tutorial/range.rs:88,135; the other `section_health` patches are scenario bridges and collars. -->
Enemy ships mount the same turrets from the base catalog with the same 130 integrity and damage. A scenario can override per-section integrity: Basic Training raises the integrity of your ship's sections to 1,300 so the lesson does not end early.
