# Railgun

<figure class="figure">
    <!-- Capture: assets/wiki-section-railgun.png (or a full shot) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-railgun.png</span
        >
        <span class="figure__placeholder-note"
            >A railgun mounted on a ship's spine, charge bolt
            partway up the bore, bore sight drawn ahead of
            the muzzle onto a target.</span
        >
    </div>
</figure>

A railgun is a fixed spinal weapon that is three cells long. It cannot rotate on its own, so you turn your **ship** to aim it. Its slug penetrates and damages every section along its path.

A turret aims automatically, while a railgun requires you to aim the ship. The base Railgun Lance holds one slug, reloads in 12 s, and charges for 1.5 s before firing (Heavy Lance charges for 2 s). Once you start charging, releasing the trigger does not cancel the shot, and firing applies recoil to your ship.

<!-- Values from crates/nova_authoring/src/base_content/sections/railgun.rs: charge_seconds 1.5, slug_speed 15,000 m/s, slug_damage 300, slug_power 1800, rake_radius 10 m, slug_lifetime 1.2 (18 km of reach), recoil_impulse 45, ammunition Limited(1), reload delay 12 drawing RailSlug from crates/nova_ship/src/sections/ammo.rs. -->

| Railgun Lance at a glance | |
|---|---|
| Charge | **1.5 s** (2 s on Heavy Lance); return weapons to safe to cancel |
| Slug | **15,000 m/s**, **18 km** nominal range, arrives in 1.2 s |
| Damage | **300 Pierce** to every section in its path, with no distance falloff |
| Corridor | about **three cells wide** (10 m radius), using an **1800**-point penetration power budget |
| Reload | **12 s** for one Rail slug (one shot every 13.5 s for Railgun Lance) |
| Recoil | **45** at the muzzle: pushes the ship backward, and also turns it if mounted off the centerline |

<a id="the-hull-is-the-aim"></a>
## Aim the railgun with your ship

<!-- Behavior verified against crates/nova_ship/src/sections/railgun_section/mod.rs (RailgunSectionConfig :69, RailgunSectionInput :210) and firing.rs (the slug is born at the muzzle along the section's own -Z; recoil applied at that point). Sockets: crates/nova_authoring/src/base_content/sections/railgun.rs lance_link_points - thirteen, none on the muzzle face, held by `no_lance_sockets_the_face_it_fires_through`. -->

A railgun always fires along its mounting axis. Mount it facing forward to point where the nose points. A railgun mounted on the side of the ship fires in the direction of that side. The center of your screen does not show this direction. Use the [railgun sight line](#the-bore-sight) to see where each mount will fire.

The railgun has thirteen mounting sockets: one at the breech and three along each of its four sides. The **muzzle face has no socket**, so no section can be attached in front of the barrel.

<a id="committing-the-shot"></a>
## Charge and fire the railgun

Tap the railgun fire key to start charging (**1.5 s** for Railgun Lance, **2 s** for Heavy Lance). You do not need to hold the key, and releasing it does not cancel the shot. When the charge finishes, the slug fires along the direction the barrel points at that moment. Keep the ship aimed at the target until the shot leaves.

To cancel a charge and keep the loaded slug, leave combat mode and clear any combat lock.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-railgun.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-railgun.webm</span
        >
        <span class="figure__placeholder-note"
            >A short loop, at a twentieth of real time: the
            shot leaves, the slug crosses the gap, and a
            corridor opens the length of a gunship.</span
        >
    </div>
    <figcaption class="figure__caption">
        One railgun shot at one twentieth of normal speed.
    </figcaption>
</figure>

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-railgun-live.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-railgun-live.webm</span
        >
        <span class="figure__placeholder-note"
            >The same shot at real speed: the bore lets go and
            the gunship downrange is already coming apart.</span
        >
    </div>
    <figcaption class="figure__caption">
        The same railgun shot at normal speed.
    </figcaption>
</figure>

<details class="explain">
<summary>Show explanation</summary>

The slug inherits the muzzle's motion, including movement from ship rotation. If your ship turns or rolls when the charge ends, the slug drifts slightly off the aim line. Hold a steady heading as the charge completes.

You and other pilots can see and hear the charge. A visible light travels along the barrel to show remaining charge time, and the capacitor sound rises in pitch.

A railgun slug crosses its 18 km range in 1.2 s, and point defense cannot intercept it. Move out of the firing line while an enemy railgun is charging.

After firing, the slug emits light and leaves an **ionized wake** along its path for about half a second, fading from the muzzle end first. The trail shows both the target and the shooter's position. The **Low** graphics preset hides both the slug light and the trail.

</details>

<a id="the-bore-sight"></a>
## Railgun sight line

<!-- Behavior verified against crates/nova_hud/src/bore_sight.rs (module docs; the trace walks crossed sections through `pierce_remainder`, the same function that resolves the round; gated on WeaponsHot; drawn dimmed on an empty magazine, EMPTY_ALPHA_SCALE :81; the line thickens with the charge, CHARGE_THICKEN :65; a ring per section it would destroy, MARK_RADIUS :69). -->

<figure class="figure">
    <!-- Capture: assets/wiki-section-railgun-sight.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-railgun-sight.png</span
        >
        <span class="figure__placeholder-note"
            >The sight line out of the muzzle, across the gap
            and onto a gunship's long axis, with the kill ring
            at the entry face and the line fat with a charge
            nearly run.</span
        >
    </div>
</figure>

The HUD draws a thin blue **sight line** (bore sight) from the muzzle to the predicted end of the shot. A **ring** marks every section that the shot would destroy.

The sight line calculates those rings using the same penetration math as the actual shot, so you can see whether an angle hits a full line of sections or only clips an edge. Aiming along a ship's length destroys more sections than aiming across its beam.

The sight line appears whenever you are in combat mode or hold a combat lock. It thickens while the railgun charges and stays visible, **dimmed**, while the magazine reloads so you can line up the next shot during the 12-second reload.

<a id="what-one-shot-takes-out"></a>
## Railgun damage and penetration

<!-- Pierce rule: crates/nova_gameplay/src/damage.rs hit_bite (flat, not speed-scaled) and pierce_remainder :427 - power spent per layer is max health / pierce_power_multiplier :258, which clamps at 3.0 (PIERCE_POWER_CEILING :197), and a slug at 15,000 m/s is always at that ceiling. No Pierce round has a layer cap; a layer costing zero power stops the round. The rake: rake_radius 10 m in crates/nova_authoring/src/base_content/sections/railgun.rs, swept in crates/nova_gameplay/src/rounds.rs sweep_raking :708 (the sphere trails the tip by its radius; only a body the tip hit directly is armed; contacts charged by depth then from the axis outward). The stand table and the three-times figure are examples/systems/system_railgun_lance.rs's stand bank (200 hp cells, 5 x 5 x 4 wall and 3 x 1 x 4 line), reproduced by the scope's model in web/tests/widgets.test.ts. Section healths: hull.rs reinforced 200, thruster.rs vector 480 and capital 1250. -->

<div class="widget" data-widget="lance-corridor">
<p>This example fires a Railgun Lance at a 5 x 5 x 4 block of 200 HP Reinforced Hull sections. The slug hits the center column, and its trailing 10 m radius also hits the eight surrounding sections. Each section takes 300 damage and spends one third of its maximum integrity from the 1,800-point power budget. The shot destroys 28 sections (9, 9, 9, and 1) and removes 5,600 HP. With a 0 m radius, the shot destroys 4 sections in a line; with a 40 m radius, it destroys 28 sections across the front layers and stops one layer in.</p>
</div>

When the slug hits its first body, the entry face flashes blue, throws debris, and plays the railgun impact sound. These effects play once per shot.

The Railgun Lance slug deals **300 Pierce damage to every section it hits** (450 for Heavy Lance). Damage per section does not scale with closing speed and does not decrease with depth. Because 300 exceeds the integrity of every hull block, controller, turret, and torpedo bay in the base catalog, an aligned shot clears a corridor straight through a ship.

| Section | Integrity | Maximum sections in one shot |
|---|---|---|
| Light Hull Section | 60 | 90 |
| Basic Controller, Torpedo Bay | 100 | 54 |
| PDC Turret | 130 | 41 |
| Reinforced / Cargo / Tank Hull | 200 | 27 |
| Vector Thruster Section | 480 | 11 |
| Capital Thruster Section | 1250 | 4 |

The slug drags a 10 m trailing sphere behind its tip, so it also hits sections immediately beside its center line—about three cells wide. The slug must hit a ship directly to damage it; a slug that merely passes near a ship deals no damage. The trailing sphere continues through the exit surface, so the exit hole is as wide as the corridor.

The Railgun Lance has a single penetration budget of **1,800 power** (2,700 for Heavy Lance). Each section hit consumes power based on its maximum integrity, at the best speed multiplier allowed by the Pierce rule. Both corridor width and depth spend from this same budget.

Loose wreckage has 25% of the maximum Integrity of the section it came from, so a slug spends less penetration power on it than on an intact section. Hull cladding on a wreck fragment keeps its full Integrity. A slug that has used up its power stops in the wreckage. Asteroids and planets always stop the slug.

| Target | Radius 0 m | Radius 10 m (Railgun Lance) | Radius 40 m |
|---|---|---|---|
| Hull line, 3 x 1 x 4 cells | 4 cells, 800 hp | **12 cells, 2400 hp** | - |
| Wall, 5 x 5 x 4 cells | 4 cells, 800 hp | 28 cells as 9 / 9 / 9 / 1 | 28 cells as 25 / 3 / 0 / 0 |
| Per 13.5 s cycle, hull line | 59 hp/s | **178 hp/s** | - |

<figure class="figure">
    <!-- Capture: assets/wiki-section-railgun-corridor.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-railgun-corridor.png</span
        >
        <span class="figure__placeholder-note"
            >A gunship a moment after the slug went through it
            from bow to stern: sections break away at the back,
            and the slug's wake continues behind the ship.</span
        >
    </div>
</figure>

<details class="explain">
<summary>Show explanation</summary>

Most ships are not deep enough to exhaust a slug's power in a single column of sections. The 10 m radius applies that surplus power to adjacent sections; against a four-cell hull line, the corridor destroys three times as many sections as a zero-radius shot.

A wider radius does not destroy more sections once the budget is full. Against a dense wall, a 40 m radius destroys the same 28 sections as a 10 m radius, spending the power across the front face instead of boring through all four layers. The radius sets the shape of the hole, and the power budget sets how many sections it removes.

The Vector Thruster (480 integrity) and Capital Thruster (1,250 integrity) survive a single 300-damage hit from the Railgun Lance and require multiple shots to destroy.

The base railgun has an 18 km nominal range—longer than a turret's 2 km range and shorter than a torpedo's ~29–31 km range. See the [weapon range comparison](../../combat-weapons/#three-reaches).

</details>

<a id="the-recoil"></a>
## Railgun recoil

Firing applies a backward recoil impulse **at the muzzle**. When mounted on the ship's centerline, recoil pushes the ship straight back. When mounted off the centerline, recoil pushes the ship back and turns it; mounting the railgun farther from the centerline increases that turn.

After firing an off-axis railgun, you must re-aim the ship for the next shot. The railgun is also three cells long with 180 integrity, making it a large target on the hull.

<a id="the-tempo"></a>
## Railgun reload

The magazine holds one Rail slug and reloads after **12 seconds** without firing, drawing a matching slug from cargo. Counting the 1.5-second charge, a Railgun Lance fires about once every 13.5 seconds (14 seconds for Heavy Lance). You cannot queue a second shot.

The section's ammunition gauge shows reload progress, and the dimmed sight line stays visible so you can line up the ship during the reload.

<a id="facing-one"></a>
## Enemy railguns

<!-- Behavior verified against crates/nova_ship/src/input/ai/railgun.rs: commit gate is the target's own angular size (ai_railgun_envelope calls on_target_cone = atan(hit radius / distance), :68), inside 60% of the slug's reach (AI_RAILGUN_REACH_FACTOR, :36), plus a 14 s per-gun pilot cadence over the gun's own reload (AI_RAILGUN_COOLDOWN_SECS, :28). The fixture hit radii are HullRadius 194.2 m for the carrier and 47.8 m for the skiff (system_hull_scaling), so a 1 km commit is 11.0 deg on the one and 2.7 deg on the other. The module's own header records it as deliberately crude: the AI does not fly the shot. -->

Enemy ships with a railgun fire during their attack orbit when the barrel sweeps across a target inside engagement range. The AI does not actively steer to line up railgun shots and waits longer between shots than the magazine reload requires.

The AI fires only when the barrel points within the target's apparent width at that distance (about 11 degrees for a large carrier at 1 km, and under 3 degrees for a small skiff at 1 km). Smaller or more distant ships are harder to align with, so enemies fire at them less often.

Watch for the visible charge along an enemy railgun barrel. If an enemy points its nose at you and holds steady, move out of its firing line before the charge completes.

## Variants

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/railgun.rs (railgun_lance_prototype and its call site in prototypes()) and assets/base/sections/base.content.nova. Mounted at bow on line_warship in assets/base/ships/base.nova. -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-railgun.png</span></span></span><span class="catalog__title">Railgun - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Damage</th><th>Type</th><th>Depth</th><th>Corridor</th><th>Charge</th><th>Magazine</th><th>Recharge</th><th>Muzzle</th><th>Reach</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-railgun-lance-section.png</span></span></span></td><td><span class="catalog__name">Railgun Lance</span><span class="catalog__id">railgun_lance_section</span></td><td class="catalog__num">300</td><td>Pierce</td><td class="catalog__num">1800 power</td><td class="catalog__num">10 m rake</td><td class="catalog__num">1.5 s</td><td class="catalog__num">1</td><td class="catalog__num">1 / 12 s</td><td class="catalog__num">15,000 m/s</td><td class="catalog__num">18 km</td><td class="catalog__num">180</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-heavy-railgun-section.png</span></span></span></td><td><span class="catalog__name">Heavy Lance</span><span class="catalog__id">heavy_railgun_section</span></td><td class="catalog__num">450</td><td>Pierce</td><td class="catalog__num">2700 power</td><td class="catalog__num">10 m rake</td><td class="catalog__num">2 s</td><td class="catalog__num">1</td><td class="catalog__num">1 / 12 s</td><td class="catalog__num">15,000 m/s</td><td class="catalog__num">18 km</td><td class="catalog__num">180</td></tr>
</tbody>
</table>
</div>

The 18 km nominal range is calculated from slug speed (15,000 m/s) multiplied by slug lifetime (1.2 s). All other columns list configured base values, which mods can customize.

The base catalog includes two railguns: the Railgun Lance (300 damage, 1.5 s charge) and the Heavy Lance (450 damage, 2 s charge). The Line Warship mounts a Railgun Lance at its bow. You can mount a railgun on any ship in the Ship editor. See [Ship sections for mods](../../../create/sections/#railgun) for configurable fields such as rake radius.
