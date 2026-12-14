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

The torpedo bay fires **guided torpedoes**: they home on the combat lock and deal **blast (area-of-effect) damage** on detonation, so where turret fire is precise and pointed, torpedoes are about zoning and catching clustered or fragile targets. A torpedo is a section like any other, so it inherits the same physics and mounting rules as the rest of the build. The bay itself cracks and sparks as it is worn down, and keeps launching until it dies.

## Shut until it fires

<!-- Behavior verified against crates/nova_ship/src/sections/torpedo_section/bay.rs (a launch is refused while the MuzzleDoor cue is short of 1.0 :207-217; drive_muzzle_doors opens only on a held trigger with the safety off and rounds racked :539-568; a launch pins the door open for ignition_delay + MUZZLE_DOOR_LINGER = 0.9 s :487-517) and the authored track in crates/nova_authoring/src/base_content/sections/torpedo_bay.rs (open 0.25 s, close 0.7 s) plus the 1x1x2 BAY_CELLS footprint and its sockets there. -->

The tube fills two cells of the build - twice a unit section's volume, and twice the mass - and its muzzle is sealed by a six-petal iris that opens for a launch and for nothing else. Holding the trigger folds the petals out and the ejection waits for them: a quarter second on the first shot, then the rest of the salvo leaves on cadence through the held-open door. Release the trigger and it winks shut again.

The iris is honest. A safed bay keeps it shut and so does an empty one, so an open iris on another hull is never decoration - something is about to come out of it.

**The rack tells you when it is loaded.** Each torpedo the reload returns seats in the rack with one heavy clunk, so you can count a bay back up by ear. Another hull's bay clunks too, which is your warning that it has something to fire again.

<!-- Verified against crates/nova_ship/src/sections/ammo.rs tick_section_reload (SectionReloadLanded on every batch) and ship_audio/combat.rs on_reload_landed_play_sfx; base bays reload 1 torpedo per 10 s and author reload_sound torpedo_rack.wav in crates/nova_authoring/src/base_content/sections/torpedo_bay.rs. -->

## How a torpedo runs in

**A torpedo is dropped, not fired.** The bay kicks it clear on a cold charge and the drive catches about six tenths of a second later, a few body lengths out - lighting a torch inside the hull that launched it is how a ship kills itself. For that window the torpedo is cargo: no thrust, no guidance, no fuze, and nothing that can be hit. It cannot be shot down, and it cannot touch the ship it is leaving.

**You see and hear both halves.** The ejection lights the tube mouth with a short cold-blue blink. When the drive catches, the motor cracks into a steady burn and the exhaust flares past its normal size for a moment before it settles. On the lowest graphics setting the flare is gone, but you still hear the burn.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/render.rs on_torpedo_launch_light (0.12 s, transient-light cap), on_torpedo_ignition_flare / ignition_flare_scale (peak 1.6x, 0.15 s, particles tier only) and ship_audio/combat.rs on_torpedo_ignited_play_sfx (every tier). -->

**Then it homes.** Once the drive catches, the torpedo steers on the combat lock with **proportional-navigation** guidance - turning toward where the target will be - after an arming gate clears. It curves through [gravity wells](../../gravity-wells/) like everything else, and from that moment it is a body the other side can shoot at. Not cheaply: a warhead carries more hit points than the hardest single PDC round can deliver, so an intercept costs a short burst rather than one lucky tap. A scripted battery may author far tougher ordnance, which then takes sustained fire across the whole closing window. How a defending battery picks and holds its torpedoes is on the [Turret](../turret/#point-defense) page.

**A lit torpedo leaves a trail.** A faint cold ribbon follows the drive and stays in the sky after the torpedo has moved on, thinning to nothing: 1.5 seconds of path on High, 0.75 on Medium, none on Low. A salvo's paths stay readable while it runs in. The ribbon ends where point defense breaks a torpedo up.

**Your cockpit counts your torpedo in.** When your soonest torpedo on the hull you have locked is under eight seconds out, the cockpit ticks, and the ticks come faster as it closes: about one a second at eight seconds, a fast patter in the last second. The tone stops the moment no torpedo of yours is closing on your lock. The `TTI` on the target inset's lock lines shows the same estimate in seconds, range over closing speed, so it can move as the torpedo turns and the target maneuvers.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/trail.rs (TorpedoIgnited starts the emitter, a 0.05 s sample, unparented TempEntity segments, shot-down stops it), crates/nova_gameplay/src/settings.rs GraphicsBudget::trail_seconds (1.5 / 0.75 / 0 s), torpedo_section/eta.rs PlayerTorpedoEta and ship_audio/cues.rs play_torpedo_closing_tone / closing_tick_interval (CLOSING_TONE_START_SECS 8.0, 0.08 + 0.11 s per second of TTI, clamped 0.08-1.0 s). -->

<!-- projectile_health 10.0, sized above the hardest single PDC round (4.0 authored x the 2.0 Kinetic speed ceiling): crates/nova_authoring/src/base_content/sections/torpedo_bay.rs with the reasoning above it; the menu duel's inline siege bay authors 5000.0, scenarios/main_menu/duel.rs. -->

**The warhead will not go live in your lap.** Two conditions, and the torpedo needs both. The first is the ordnance's own: half a second lived, or fifty meters off the muzzle. The second is your ship's, and no bay can author its way out of it - the torpedo has to be clear of the hull it left plus the warhead's full blast radius. A standard 300 m warhead leaving a small boat arms about 324 m out; leaving the 194 m development carrier fixture, about 494 m. Below that distance a torpedo is inert: it will fly into the target and bounce off as a dud. **That distance is the shortest shot the bay has.** It is why a torpedo is a standoff weapon and a turret is not, and it is why an AI hull opens its bays a kilometer out rather than knife-fighting with them.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/mod.rs TorpedoArming (both conditions, the snapshot, and the dead-launcher case) with the authored arm_time 0.5 s / arm_distance 50 m defaults there; the snapshot is taken in bay.rs shoot_spawn_projectile as launch HullRadius + blast_radius.to_engine(). Figures: standard warhead blast radius 300 m at crates/nova_authoring/src/base_content/sections/torpedo_bay.rs; 324 m measured live on the torpedo range's 24.4 m boat (examples/systems/system_torpedo_launch.rs, `range: torpedo fired ... arms no nearer than`); 494 m is that blast on the development carrier fixture's 194.2 m arm, measured by system_hull_scaling. -->

**The warhead bursts just before contact.** Against a locked ship or rock the fuze fires about thirty meters from the nearest part of that body's skin. That near-contact margin keeps the physical torpedo from becoming a dud on the hull, while the warhead still delivers almost all its rated pressure and puts the crater on the target. Fire one at a bare point in space instead - a scripted volley, or a torpedo whose target dies mid-flight - and it bursts a half-radius short, because there is no surface left to reach. Either way the warhead's boom comes from the blast itself.

**A torpedo that dies unfired tells you how.** One that strikes a hull or a rock without fuzing breaks up in a grey puff with a dull clank: a dud. One that point defense shoots down, or that another blast catches, pops small and hot with a few sparks and a sharp crack: an intercept. Neither is a detonation, so there is no fireball and no warhead sound. A real detonation throws a faint white shock shell that races out to the blast's full radius in under a third of a second and fades, so you can see how far the warhead reached; the shell is gone on the lowest graphics setting. When your own fire defeats a ship - this blast, a PDC stream, a railgun slug - a short cockpit tone confirms the kill and your view takes a small jolt however far away the kill was, unless screen shake is off.

<!-- Verified against crates/nova_ship/src/sections/torpedo_section/bay.rs classify_torpedo_death, death.rs (on_torpedo_blast_shell, shell_scale reaching the blast radius at SHELL_EXPAND_SECS 0.3, particles tier only) and ship_audio/combat.rs on_torpedo_killed_play_sfx / on_player_kill_play_stinger; the kill jolt is crates/nova_gameplay/src/juice.rs on_player_kill_juice (ShakeSettings::player_kill_floor 0.20, no distance falloff); kill credit window 0.5 s in crates/nova_ship/src/kill_credit.rs, any hit resolve_damage_attacker attributes to the player. -->

## The two run-ins

A bay is loaded with a **torpedo type**. The two T2 bays are **Torpedo Bay (Serpent)** and **Torpedo Bay (Lance)**. They share the same tube, warhead, blast, and six-round rack; only the run-in differs. A third bay, **Torpedo Bay (Dart)**, loads a faster Lance: see [The Dart](#the-dart).

**Serpent** - the assault torpedo. Once armed it runs in on a **terminal weave**: a slow corkscrew laid over the guidance solution rather than instead of it. Point defense fires on a lead solution - where the torpedo will be when the round gets there, from its course and its acceleration - and a weaving torpedo keeps turning that acceleration, so it is never quite there, so the defender spends roughly three times the ammunition on the same intercept and only kills it on the doorstep. The weave fades out on the final approach, and the torpedo arrives dead on the aim point - which is also the defender's cleanest shot at it. It pays for that with **speed**: the Serpent cruises slower, so it takes noticeably longer to arrive and gains ground on a fleeing target far more slowly.

**Lance** - the bombardment torpedo. No weave at all: the bare intercept, flown straight, and the faster cruise of the two. It is the cheaper one to shoot down and does not pretend otherwise, which is exactly why it is what you fire at something that cannot answer: it gets there sooner, and against a ship running away it closes about an eighth faster than a Serpent. A defender meeting Lances is a defender whose point defense works.

<!-- Every figure in the widget is the measured table at the head of crates/nova_authoring/src/base_content/sections/torpedo_bay.rs (cruise caps, weave half-angles, rounds one PDC spends, where it kills each, time over a 3 km run-in, speed along the line), plus the closing rates against a 150 m/s runner - the reference speed the comparison is quoted against - in the same header. Authored sources: Lance LANCE_MAX_SPEED 350 m/s with weave 0.0, both in torpedo_bay.rs; Serpent max_speed 320 m/s / weave_angle 0.44 / weave_rate 1.4 at crates/nova_ship/src/sections/torpedo_section/mod.rs:401-403; the 111 m swing at that angle and rate is measured in the weave_rate doc, mod.rs:346-357. Weave taper: full beyond 3x blast radius, zero at 0.5x, crates/nova_ship/src/sections/torpedo_section/projectile.rs:429-445. -->

<div class="widget" data-widget="torpedo-run">
<p>Over a 3 km run-in a Lance arrives in 9.32 seconds and a Serpent in 9.85 - the weave is paid for in cruise speed, 320 m/s against 350. Against one stock point-defense mount that price buys a great deal: the PDC spends 116 rounds on the Lance and kills it 1.14 km short of its target, then spends 390 on the Serpent and only catches it 400 m out, on the doorstep. The corkscrew tapers to nothing over the last stretch, so a Serpent that survives still arrives dead on the aim point.</p>
</div>

So the Serpent is what you fire at something that shoots back, and the Lance at something that cannot - against a target running at 150 m/s the Lance closes about an eighth faster. Which type is in the tubes is the difference between a salvo that costs a defender a magazine and one that costs it four. The campaign uses that on purpose: the first gunship that fires torpedoes at you fires Lances, and the flagship at the end fires Serpents.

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

### The Dart

**Dart** - the fast straight torpedo. It flies the Lance's bare intercept at a cruise of 450 m/s against 350. Over a 3 km run-in it arrives in 7.9 seconds where a Lance on the same range takes 9.3, and against a target running at 150 m/s it closes about a third faster. Point defense solves it as it solves a Lance: one stock mount spends 110 rounds and kills it 1.08 km out. It is a later grade, not a trade. The bay comes with Torpedo Bays II, a T3 node, and its recipe adds one armor plate to the bay's parts at 225 credits against 150.

<!-- Dart figures: the table on `dart` in crates/nova_authoring/src/base_content/sections/torpedo_bay.rs. The 9.3 s Lance figure is the same run of the real-body rig as the widget above. Closing rate: 359 - 150 = 209 m/s against 306 - 150 = 156 m/s. -->

## What a warhead does to a hull

A torpedo blast reaches every collider inside its visible radius. Distance from the blast to that collider's centre sets the free pressure: full at the centre, falling linearly to zero at the edge.

Ship structure then gives that pressure something to travel through. For each section, the game traces a line from the blast centre. A section that survives its incoming pressure stops the wave and shields every section behind it. A section the wave destroys lets 65 percent continue. Existing holes cost nothing, so repeated hits drive a breach deeper into the same place rather than spreading damage evenly over the hull.

A warhead is charged for the material it really destroys, and it marks the hull **once** however many sections it reached. Two torpedoes on one flank are two wounds; one torpedo over forty sections is still one.

Only actual ship sections consume penetration. Cladding and fixtures still take pressure, and sections can shield them, but a thin decorative plate does not attenuate pressure travelling toward something behind it. Several warheads detonating in one fixed tick see the same initial structure: they can combine to remove the outer layer, but cannot use the new hole until the next tick.

<div class="widget" data-widget="blast-layers">
<p>Worked example: the standard torpedo warhead (750 blast, 300 m radius) against three light hull layers at 100, 120 and 140 m destroys all three and still puts about 96 hp into a section at 160 m. Drop the blast to 200 and the third layer holds, shielding everything behind it.</p>
</div>

The scope spaces its layers out so you can read the falloff. A real torpedo goes off **against the skin**, so the outer sections of the ship it hits sit at the sharp end of that curve, not out at 100 m.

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

The result scales through geometry rather than a ship-size bonus. A thin small craft can still be gutted by one direct hit. A deep capital loses a local bite - the sections around the impact, not the ship - and keeps fighting until later hits open it farther or push it below structural collapse. A section destroyed at any structural depth leaves a real hole. If that cut disconnects the graph, the controller-bearing hull keeps ship identity and healthy detached components drift away as inert, damageable wrecks.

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

All three bays share every number in this table but the torpedo type. Ordnance hp is what point defense has to shoot through per torpedo. The Serpent and Lance bays come with [Torpedo bays](../../research/#the-base-tree) research, a T2 node, so generated ships mount them from advancement 0.25. The Dart bay comes with Torpedo Bays II, a T3 node, and costs one armor plate more. Torpedoes are crafted at any T2 or T3 station, and at a station you own once you hold Torpedo bays, see [Crafting](../../crafting/#supply).

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/torpedo_bay.rs: torpedo_bay_prototype (health, blast radius 300 m, blast damage 750, projectile_health 10, rack 6, rearm 10s/1) and the Lance and Dart types there (cruise 350 m/s and 450 m/s, no weave); Serpent defaults crates/nova_ship/src/sections/torpedo_section/mod.rs:395-404 (cruise 320 m/s :401, weave :402-403). -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-torpedo-bay.png</span></span></span><span class="catalog__title">Torpedo bay - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Torpedo</th><th>Cruise</th><th>Blast</th><th>Radius</th><th>Rack</th><th>Rearm</th><th>Ordnance hp</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-torpedo-section.png</span></span></span></td><td><span class="catalog__name">Torpedo Bay (Serpent)</span><span class="catalog__id">torpedo_section</span></td><td>Serpent (weaves)</td><td class="catalog__num">320 m/s</td><td class="catalog__num">750</td><td class="catalog__num">300 m</td><td class="catalog__num">6</td><td class="catalog__num">1 / 10 s</td><td class="catalog__num">10</td><td class="catalog__num">100</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-lance-torpedo-section.png</span></span></span></td><td><span class="catalog__name">Torpedo Bay (Lance)</span><span class="catalog__id">lance_torpedo_section</span></td><td>Lance (straight)</td><td class="catalog__num">350 m/s</td><td class="catalog__num">750</td><td class="catalog__num">300 m</td><td class="catalog__num">6</td><td class="catalog__num">1 / 10 s</td><td class="catalog__num">10</td><td class="catalog__num">100</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-dart-torpedo-section.png</span></span></span></td><td><span class="catalog__name">Torpedo Bay (Dart)</span><span class="catalog__id">dart_torpedo_section</span></td><td>Dart (straight, fast)</td><td class="catalog__num">450 m/s</td><td class="catalog__num">750</td><td class="catalog__num">300 m</td><td class="catalog__num">6</td><td class="catalog__num">1 / 10 s</td><td class="catalog__num">10</td><td class="catalog__num">100</td></tr>
</tbody>
</table>
</div>

