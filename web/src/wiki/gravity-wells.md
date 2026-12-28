# Gravity wells

Only planets and invisible authored gravity anchors create gravity wells. Planets stay fixed in place and do not pull each other. Every mobile object — ships (piloted or unpiloted), asteroids, turret rounds, and torpedoes — is pulled by gravity wells. Every gravity well is tuned so a ship with working thrusters can escape it.

<figure class="figure">
    <!-- Capture: assets/wiki-gravity.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Diagram needed</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-gravity.png</span
        >
        <span class="figure__placeholder-note"
            >A Mining Tug holding ORBIT around an ice planet,
            showing the orbit ring, radius line, and nearby
            debris.</span
        >
    </div>
</figure>

## Gravity acceleration

A gravity well pulls objects toward its center using an inverse-square law: `a = mu / r^2`. The gravity parameter `mu` depends only on the planet, so light and heavy ships accelerate at the same rate.

<div class="widget" data-widget="gravity-well">
<p>Gravity follows a = mu / r^2, clamps to its surface value below the surface, and fades smoothly to zero across the outer 15% of the sphere of influence. ORBIT uses the stable band between 1.5x surface radius and 90% of the fade start.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

Two rules keep gravity smooth at the inner and outer edges:

- **Surface clamp:** Just below the planet surface (plus a 10 m margin), acceleration stays at its surface value so grazing the planet does not cause extreme slingshot forces.
- **Faded outer edge:** Across the outer 15% of the sphere of influence, acceleration fades smoothly to zero so crossing the boundary produces no sudden jump.

Ships, asteroids, torpedoes, turret rounds, carved asteroid chunks, and detached ship sections all feel gravity. Gravity wells do not pull other gravity wells.

</details>

## Sphere of influence

A planet's sphere of influence is the distance where its gravity drops to 2.5 m/s^2. It depends only on the planet's gravity mass (`mu`): four times the mass doubles the reach. For example, a mass of 27,000 gives a 3.29 km sphere of influence. Outside the sphere of influence, the gravity well has no effect.

## Starting orbits in Open World

When Open World generates a sector, each asteroid and unpiloted ship receives a real starting velocity. A body placed inside a single gravity well's safe orbit band starts at circular orbital speed; a body placed too close to the surface or outer edge starts on an outward escape velocity; a body outside all gravity wells starts at rest. Escort ships share their leader's starting velocity. Collisions or weapon hits can change any orbit. When you leave a sector, its bodies freeze in place with their position, velocity, and damage until you return.

<a id="the-dominant-well"></a>
## Dominant gravity well

Where two spheres of influence overlap, your ship feels only the **dominant** well (the one pulling hardest at your position). To prevent flickering near the boundary, ownership stays with the current well until another well pulls more than 1.10x harder.

<div class="widget" data-widget="dominant-well">
<p>When two gravity wells overlap, your ship feels only the stronger well. Ownership switches when a competing well pulls more than 1.10x harder than the current well.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

The game compares actual pull strength at your position (not distance or mass alone) and keeps a 10% hysteresis margin so ownership does not flicker along the boundary. The [ORBIT](../flight-autopilot/) autopilot circularizes around this dominant well at orbital speed `v = sqrt(mu / r)`.

</details>
