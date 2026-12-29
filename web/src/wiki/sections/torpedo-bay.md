# Torpedo bay

<figure class="figure">
    <!-- Capture: assets/icon-torpedo-bay.png (or a full shot) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-torpedo-bay.png</span
        >
        <span class="figure__placeholder-note"
            >The bay on a hull, muzzle to the camera: the
            two-cell tube, the hazard stripes along the
            mouth, and the six petals of the iris shut over
            the tube.</span
        >
    </div>
</figure>

A torpedo bay launches **guided torpedoes** at your combat lock target. Each warhead deals **blast (area-of-effect) damage** on detonation, making torpedoes effective against clustered or lightly armored sections. The bay is a ship section with its own mounting, mass, and integrity. As it takes damage, it cracks and sparks, and it continues launching until destroyed.

<a id="shut-until-it-fires"></a>
## Torpedo bay door and launch

<!-- Behavior verified against crates/nova_ship/src/sections/torpedo_section/bay.rs (a launch is refused while the MuzzleDoor cue is short of 1.0 :207-217; drive_muzzle_doors opens only on a held trigger with the safety off and rounds racked :539-568; a launch pins the door open for ignition_delay + MUZZLE_DOOR_LINGER = 0.9 s :487-517) and the authored track in crates/nova_authoring/src/base_content/sections/torpedo_bay.rs (open 0.25 s, close 0.7 s) plus the 1x1x2 BAY_CELLS footprint and its sockets there. -->

The torpedo bay occupies two build cells (twice the volume and mass of a one-cell section). A six-petal iris door seals the tube. Hold the fire key to open the door and launch: the first torpedo leaves after about 0.25 s while the door opens, and additional torpedoes follow at the bay's fire rate while you hold the key. Releasing the key closes the door.

The door stays closed when the bay is empty, or when you are outside combat mode and have no combat lock. An open door on another ship means it is about to launch a torpedo.

Each torpedo reloaded into the rack plays a heavy loading sound. You can also hear this reload sound from other ships' torpedo bays.

<!-- Verified against crates/nova_ship/src/sections/ammo.rs tick_section_reload (SectionReloadLanded on every batch) and ship_audio/combat.rs on_reload_landed_play_sfx; base bays reload 1 torpedo per 10 s and author reload_sound torpedo_rack.wav in crates/nova_authoring/src/base_content/sections/torpedo_bay.rs. -->

<a id="how-a-torpedo-runs-in"></a>
## Torpedo launch, guidance, and arming distance

**Launch.** The bay ejects the torpedo clear of the hull, and its motor ignites about 0.6 seconds later. During that delay the torpedo coasts with no thrust, no guidance, and no active fuze; it cannot detonate, be intercepted, or collide with the launching ship.

**Launch effects.** Ejection flashes blue at the tube mouth. When the motor ignites, you hear the burn and see a brief exhaust flare. The Low graphics preset hides the flare and keeps the sound.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/render.rs on_torpedo_launch_light (0.12 s, transient-light cap), on_torpedo_ignition_flare / ignition_flare_scale (peak 1.6x, 0.15 s, particles tier only) and ship_audio/combat.rs on_torpedo_ignited_play_sfx (every tier). -->

**Guidance.** After ignition, the torpedo uses the combat lock target's relative position and velocity to correct its predicted miss. It can correct its course while its motor has fuel. [Gravity wells](../../gravity-wells/) bend its course. Once ignited, point defense can shoot it down. A base torpedo has enough HP to require a short burst of PDC rounds rather than a single hit, and scenarios can configure tougher torpedoes. See [Turret point defense](../turret/#point-defense).

**Trail.** An ignited torpedo leaves a faint trail behind it: 1.5 seconds of flight path on High graphics, 0.75 seconds on Medium, and none on Low. Interception stops the trail.

**Time to impact.** When your closest torpedo aimed at your combat lock is under 8 seconds from impact, the cockpit plays a ticking cue that speeds up as the torpedo closes. The `TTI` readout in the target viewfinder shows the same estimate in seconds (range divided by closing speed), updating as the torpedo or target turns.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/trail.rs (TorpedoIgnited starts the emitter, a 0.05 s sample, unparented TempEntity segments, shot-down stops it), crates/nova_gameplay/src/settings.rs GraphicsBudget::trail_seconds (1.5 / 0.75 / 0 s), torpedo_section/eta.rs PlayerTorpedoEta and ship_audio/cues.rs play_torpedo_closing_tone / closing_tick_interval (CLOSING_TONE_START_SECS 8.0, 0.08 + 0.11 s per second of TTI, clamped 0.08-1.0 s). -->

<!-- projectile_health 10.0, sized above the hardest single PDC round (4.0 authored x the 2.0 Kinetic speed ceiling): crates/nova_authoring/src/base_content/sections/torpedo_bay.rs with the reasoning above it; the menu duel's inline siege bay authors 5000.0, scenarios/main_menu/duel.rs. -->

**Arming distance.** A torpedo must meet two conditions before its warhead arms. First, it must fly for at least 0.5 seconds or 50 meters from the muzzle. Second, it must clear the launching ship's radius plus the warhead's full blast radius. A standard 300 m warhead arms about 324 m from a small ship, and farther from a larger ship. A torpedo that strikes a target before arming bounces off as a dud without exploding. Do not launch torpedoes closer than the arming distance; AI ships launch torpedoes from at least 900 m away.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/mod.rs TorpedoArming (both conditions, the snapshot, and the dead-launcher case) with the authored arm_time 0.5 s / arm_distance 50 m defaults there; the snapshot is taken in bay.rs shoot_spawn_projectile as launch HullRadius + blast_radius.to_engine(). Figures: standard warhead blast radius 300 m at crates/nova_authoring/src/base_content/sections/torpedo_bay.rs; 324 m measured live on the torpedo range's 24.4 m boat (examples/systems/system_torpedo_launch.rs, `range: torpedo fired ... arms no nearer than`); 494 m is that blast on the development carrier fixture's 194.2 m arm, measured by system_hull_scaling. -->

**Detonation.** Against a locked ship or asteroid, the fuze detonates about 30 m before the nearest surface so the warhead delivers almost all of its blast pressure onto the target. Against a point in space, or if the target is destroyed mid-flight, the torpedo detonates half a blast radius short of the aim point.

**Torpedoes that do not explode.** A torpedo that hits a ship or asteroid before arming breaks up in a grey puff with a dull sound. A torpedo shot down by point defense or caught by another blast breaks up with a small flash, sparks, and a sharp crack. A real detonation shows a white shock shell expanding to the full blast radius over about 0.3 s (hidden on Low graphics). Whenever your fire destroys a ship, a short cockpit tone plays and the view jolts unless camera shake is off.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/bay.rs classify_torpedo_death, death.rs (on_torpedo_blast_shell, shell_scale reaching the blast radius at SHELL_EXPAND_SECS 0.3, particles tier only) and ship_audio/combat.rs on_torpedo_killed_play_sfx / on_player_kill_play_stinger; the kill jolt is crates/nova_gameplay/src/juice.rs on_player_kill_juice (ShakeSettings::player_kill_floor 0.20, no distance falloff); kill credit window 0.5 s in crates/nova_ship/src/kill_credit.rs, any hit resolve_damage_attacker attributes to the player. -->

<a id="the-two-run-ins"></a>
## Serpent and Lance torpedoes

Each bay loads one **torpedo type**. **Torpedo Bay (Serpent)** and **Torpedo Bay (Lance)** share the same warhead, blast radius, and six-round magazine, and differ in acceleration and weave. A third bay, **Torpedo Bay (Dart)**, fires a faster straight-running torpedo; see [Dart torpedo](#the-dart).

All three torpedoes inherit the launcher's velocity, then coast for 0.6 s before ignition. Each motor carries fuel for 11.5 s at full thrust. After the first 4.5 s of burn, the motor uses 40% thrust beyond 2.8 km from the target and increases to full thrust by 2.2 km.

After burnout, the torpedo coasts and its warhead can still detonate. An undetonated torpedo expires 100 s after launch.

- **Serpent** accelerates at 110 m/s² and weaves during powered flight. The Serpent starts weaving as it closes into point-defense range. The weave fades on final approach and before burnout.
- **Lance** accelerates at 125 m/s² and flies a straight intercept. It gains on a ship flying away faster than the Serpent.

<figure class="figure">
    <!-- Capture: assets/wiki-combat-torpedo.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-combat-torpedo.png</span
        >
        <span class="figure__placeholder-note"
            >A torpedo in flight, seen broadside: drive lit,
            diving on the corvette it is committed to.</span
        >
    </div>
</figure>

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-torpedo-bay.webm (short gameplay loop) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-torpedo-bay.webm</span
        >
        <span class="figure__placeholder-note"
            >The iris, close: the six petals folding out for a
            launch and winking shut behind the round.</span
        >
    </div>
</figure>

<a id="the-dart"></a>
### Dart torpedo

**Dart** accelerates at 140 m/s² and flies a straight intercept. **Torpedo Bays II** unlocks the Dart bay. Its recipe adds one armor plate (225 cr instead of 150 cr).

<a id="what-a-warhead-does-to-a-hull"></a>
## Torpedo blast damage

A torpedo blast damages every collider inside its blast radius. Blast pressure is highest at the center and falls linearly to zero at the edge.

Ship sections shield the sections behind them. For each section, the game traces a line from the blast center. A section that survives its incoming pressure stops the wave and shields everything behind it. A section destroyed by the blast lets 65 percent of the pressure continue. Blast pressure passes through existing holes at full strength, so repeated hits in the same spot breach deeper into the ship.

Each detonation leaves one blast mark on the hull, even if it damages many sections.

Cladding and decorative fixtures take blast damage and can be shielded by sections, but they do not reduce pressure reaching sections behind them. Multiple warheads detonating in the same fixed tick evaluate the same initial structure; they can combine to destroy an outer layer, and later ticks use the new hole.

<div class="widget" data-widget="blast-layers">
<p>Worked example: the standard torpedo warhead (750 blast, 300 m radius) against three light hull layers at 100, 120 and 140 m destroys all three and still deals about 96 damage to a section at 160 m. Drop the blast to 200 and the third layer holds, shielding everything behind it.</p>
</div>

The example spaces the layers far apart to show pressure falloff. In combat a torpedo detonates near the hull, exposing outer sections to almost the full blast.

<figure class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/torpedo-blast.webm</span
        >
        <span class="figure__placeholder-note"
            >The real thing: one Serpent's detonation killing a
            gunship, and the hull coming apart inside the
            fireball.</span
        >
    </div>
</figure>

Blast damage depends on the geometry and depth of the ship. One direct hit can destroy a small ship, while a large ship loses the sections near the impact and keeps fighting until later hits breach deeper or push it below structural collapse. If destroyed sections split the ship, the part with the controller keeps ship identity and detached parts drift away as damageable wrecks.

<figure class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/spine-cut.webm</span
        >
        <span class="figure__placeholder-note"
            >A cut that disconnects the graph: a wing-tip gun
            mount and its drive sever and drift free as wrecks.</span
        >
    </div>
</figure>

## Variants

Each bay fires a different torpedo type with its own acceleration. **Ordnance hp** is the HP of one torpedo against point defense. The research node [Torpedo bays](../../research/#the-base-tree) unlocks the Serpent bay, the Lance bay, and the torpedo recipe. **Torpedo Bays II** unlocks the Dart bay. Craft torpedoes on board once you hold Torpedo bays, or at a living station that holds it. See [Torpedo](../../items/#torpedo).

<div class="catalog">
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-torpedo-bay.png</span></span></span><span class="catalog__title">Torpedo bay - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Torpedo</th><th>Acceleration</th><th>Blast</th><th>Radius</th><th>Rack</th><th>Rearm</th><th>Ordnance hp</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-torpedo-section.png</span></span></span></td><td><span class="catalog__name">Torpedo Bay (Serpent)</span><span class="catalog__id">torpedo_section</span></td><td>Serpent (weaves)</td><td class="catalog__num">110 m/s²</td><td class="catalog__num">750</td><td class="catalog__num">300 m</td><td class="catalog__num">6</td><td class="catalog__num">1 / 10 s</td><td class="catalog__num">10</td><td class="catalog__num">100</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-lance-torpedo-section.png</span></span></span></td><td><span class="catalog__name">Torpedo Bay (Lance)</span><span class="catalog__id">lance_torpedo_section</span></td><td>Lance (straight)</td><td class="catalog__num">125 m/s²</td><td class="catalog__num">750</td><td class="catalog__num">300 m</td><td class="catalog__num">6</td><td class="catalog__num">1 / 10 s</td><td class="catalog__num">10</td><td class="catalog__num">100</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-dart-torpedo-section.png</span></span></span></td><td><span class="catalog__name">Torpedo Bay (Dart)</span><span class="catalog__id">dart_torpedo_section</span></td><td>Dart (straight, fast)</td><td class="catalog__num">140 m/s²</td><td class="catalog__num">750</td><td class="catalog__num">300 m</td><td class="catalog__num">6</td><td class="catalog__num">1 / 10 s</td><td class="catalog__num">10</td><td class="catalog__num">100</td></tr>
</tbody>
</table>
</div>
