# Combat

Ships use three weapon families: **turrets**, **torpedoes**, and **railguns**. All three use the same damage system. This page covers weapon range, cover, damage types, ammunition magazines, and point defense. For individual weapon details, see [Turret](../sections/turret/), [Torpedo bay](../sections/torpedo-bay/), and [Railgun](../sections/railgun/). Weapon keys are configured per ship in the editor or Hull pane (see [Keybinds](../keybinds/)).

<figure class="figure">
    <!-- Capture: assets/wiki-combat.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-combat.png</span
        >
        <span class="figure__placeholder-note"
            >A ship firing four streams of turret rounds past
            asteroids into an enemy ship as sections break
            off.</span
        >
    </div>
</figure>

<a id="three-reaches"></a>
## Weapon range

<!-- Values: crates/nova_authoring/src/base_content/sections/railgun.rs railgun_lance_section (charge 1.5, slug 15,000 m/s x 1.2 s = 18 km, 300 Pierce, 1800 power, rake 10 m, one shell back in 12 s); PDC reach 1,000 m/s x 2.0 s = 2 km, turret.rs; torpedo reach is the along-the-line table at the head of torpedo_bay.rs over the bay's 100 s lifetime there; the raider orbit is AI_STANDOFF_CLEARANCE plus its band - engine world units, measured against avian - which is 1 to 1.25 km of clear space between the two hulls' faces, with both live HullRadius values added on top of that for the distance a round crosses, crates/nova_ship/src/input/ai/maneuver.rs:43-63. -->

Each weapon family has a different range: turrets fight at close range, railguns reach medium-to-long range, and torpedoes have the longest range. Weapon range is projectile speed multiplied by projectile lifetime.

<div class="widget" data-widget="weapon-reach">
<p>A PDC round flies at 1,000 m/s for 2 s (2 km range). A railgun slug flies at 15,000 m/s for 1.2 s (18 km range). Serpent and Lance torpedoes cruise at 320-350 m/s for 100 s (about 29-31 km range; Dart reaches 450 m/s), taking about 30 s to travel 10 km. Point defense can intercept torpedoes (typically 100-400 rounds per torpedo), but cannot intercept PDC rounds or railgun slugs.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

Enemy gunships typically close to about 1 km to fight inside turret range. A railgun reaches 18 km (nine times the 2 km range of a base turret) and arrives in about a second, so a target must dodge before the charge finishes.

Torpedoes reach farthest, but take longer to arrive (up to 90 s at maximum range), giving point defense time to shoot them down. The `TTI` readout on the target viewfinder counts down time to impact.

</details>

- **Turrets:** Lead moving targets and fire in bursts up to 2 km. See [Turret](../sections/turret/) for firing arcs, aiming, and point defense.
- **Torpedoes:** Track your combat lock and detonate on impact. Serpent torpedoes weave to evade point defense, Lance torpedoes fly straight and fast, and Dart torpedoes fly fastest. See [Torpedo bay](../sections/torpedo-bay/).
- **Railgun:** Fixed forward weapon aimed by turning the ship. Charges for 1.5 s and fires a 15,000 m/s slug that cuts a three-cell-wide corridor through targets. See [Railgun](../sections/railgun/).

<a id="how-enemy-ships-use-the-reaches"></a>
### Enemy AI engagement ranges

Enemy AI ships fight closer than their maximum weapon range. Scenarios can override these defaults per ship:

<!-- AI defaults, engine world units x 10 m (crates/nova_events/src/units.rs:32): AI_SENSOR_RANGE 2,000 u, crates/nova_ship/src/input/targeting/sensing.rs:38, capped per target by signature in class_range :188-193; AI_ENGAGE_RANGE 400 u, crates/nova_ship/src/input/ai/behavior.rs:180, or recently_damaged, next_behavior_state :243; AI_STANDOFF_CLEARANCE 100 u face gap with AI_STANDOFF_BAND 25 u, crates/nova_ship/src/input/ai/maneuver.rs:48,53; AI_FIRE_RANGE_FACTOR 0.9 of muzzle_speed x projectile_lifetime, crates/nova_ship/src/input/ai/guns.rs:67; AI_POINT_DEFENSE_RANGE 150 u, crates/nova_ship/src/input/ai/acquisition.rs:217, also the player battery's default, crates/nova_ship/src/input/point_defense/assignment.rs:199; torpedo floor own arm + target arm + 3 x blast_radius and ceiling AI_TORPEDO_MAX_RANGE 10,000 m centre to centre, alignment cos 0.5, crates/nova_ship/src/input/ai/torpedo.rs:ai_torpedo_envelope; in-flight limit is one torpedo per active bay per ship and target, with one bay claiming each frame (torpedo.rs:update_torpedo_section_input). Per-ship overrides: engage_range, sensor_range, standoff_clearance, pd_range in crates/nova_scenario/src/objects/spaceship.rs:139,157,176,186. -->

| AI behavior | Default range | Notes |
| --- | --- | --- |
| Detect enemies | Up to 20 km | Shorter for targets with small radar signatures |
| Switch from idle/patrol/orbit to attack | Within 4 km | Or at any detected range if damaged |
| Combat standoff distance | ~1 km between hulls | Measured surface to surface |
| Open fire with turrets | 1.8 km | 90% of the 2 km base turret range |
| Point defense engages torpedoes | 1.5 km | Same default as your ship's point defense |
| Launch torpedoes | 900 m to 10 km | Requires nose within 60° of target; max 1 active torpedo per working bay against a target |

Against ships, enemy turrets fire until each mount reaches 20% magazine remaining, reserving the final 20% for point defense.

<figure class="figure">
    <!-- Capture: assets/wiki-combat-railgun.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-combat-railgun.png</span
        >
        <span class="figure__placeholder-note"
            >A railgun slug piercing an enemy gunship's bow,
            leaving a wake and destroying sections along the
            path.</span
        >
    </div>
</figure>

<a id="cover-line-of-fire"></a>
## Cover and line of fire

Projectiles hit the first solid object in their path, so asteroids and planets block incoming fire. Enemy ships hold fire when an asteroid blocks their line of fire and immediately lose their target lock, returning to patrol, orbit, or coasting until line of sight clears. Intangible volumes (beacon rings, trigger areas) do not block shots. Asteroids wear down where hit, and point-defense turrets continue shooting at incoming torpedoes even if cover is nearby.

<a id="shooting-rock"></a>
## Shooting asteroids

Weapon impacts carve real craters out of asteroids, changing both their shape and collision geometry permanently. Asteroids have no HP bar:

- **Deepening craters:** Shots within about 10 m of the previous hit deepen the same crater; shots farther away start a new crater.
- **Carving time:** Small asteroids break apart in seconds of fire; large asteroids take sustained fire or torpedoes.
- **Breaking apart:** Deep craters can split loose tumbling asteroid chunks, while smaller fragments disappear as dust.

Planets are indestructible and cannot be carved.

## Damage types

Every weapon round has a damage type shown by its ammo readout color and tracer appearance (amber for Kinetic, steel-blue for Pierce). All damage types deal full damage to any section; the type determines how the round travels through a ship:

- **Kinetic:** Highest single-hit damage, increased by closing speed. Stops at the first section it does not destroy.
- **Pierce:** Lower damage per hit, but deals full damage to every section it passes through until its depth budget runs out. Higher closing speed increases penetration depth. A [railgun](../sections/railgun/) slug uses Pierce with a trailing sphere that widens the cut into a three-cell corridor.
- **Explosive:** Torpedo blast pressure that falls off with distance from the detonation point (unaffected by closing speed). Surviving sections shield sections behind them; a destroyed section passes 65% of the blast pressure through.

### Closing speed

Closing speed is how fast you and the target move toward each other along the shot's flight path (sideways motion does not count). Multipliers are anchored at **1,000 m/s** (1.0×). Charging head-on increases Kinetic damage up to **2×** and Pierce depth up to **3×**; firing while fleeing lowers them to as low as **0.25×** Kinetic damage and **0.5×** Pierce depth. Railgun slugs travel at 15,000 m/s and always sit at the Pierce ceiling.

<figure class="figure">
    <!-- Capture: assets/wiki-combat-aftermath.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-combat-aftermath.png</span
        >
        <span class="figure__placeholder-note"
            >A damaged ship after a torpedo blast with missing
            sections and drifting debris.</span
        >
    </div>
</figure>

## Magazines

Weapons reload their magazines automatically from matching ammunition in your ship's [Inventory](../interface/inventory/) (PDC rounds, rail slugs, or torpedoes). Each reload batch transfers after a quiet interval without firing; firing resets the timer. If your cargo has no matching ammunition left, reloading pauses until you restock.

When your cargo drops below one full magazine (at least 2 rounds), the [HUD](../hud/) shows a warning such as `PDC ROUND LOW: 400` and flashes the ammo gauge. At zero cargo reserve, it shows `PDC ROUND DRY`.

**How to restock PDC rounds:** Ships with turrets start with **3,000** PDC rounds in cargo on top of full magazines. You can get more in three ways:

- **Buy at stations:** Stations of civilizations that use PDCs stock at least **4,000** PDC rounds and restock from empty to full over **30 minutes** of play time while their sector is unloaded. See [Buy and sell](../interface/inventory/#buy-and-sell).
- **Craft:** Craft 40 PDC rounds from 1 iron plate and 1 graphite in 8 s once you unlock **Point Defence** (or while docked at a station that has unlocked it). See [PDC round](../items/#pdc-round).
- **Loot wrecks:** [Take](../interface/inventory/#take-and-give) ammunition from derelict or neutralized ships.

<!-- Verified against crates/nova_authoring/src/base_content/start_roles.rs (PdcRound 3,000 in the scavenger, bounty_hunter, military and pirate kits), crates/nova_world_base/src/station_layout.rs (PDC_OPENING_ROUNDS 4,000, raised only when a known weapon reloads from PdcRound), crates/nova_world_base/src/sector_ships.rs trader_market (the opening stock is the restock target), crates/nova_gameplay/src/market.rs restocked_count with RESTOCK (recovery_seconds 1,800) and crates/nova_world_base/src/economy.rs (restock runs on a thaw), crates/nova_authoring/src/base_content/recipes.rs (base/pdc_round). -->

**Station point-defense reserve:** Station PDC turrets draw from a separate **10,000**-round reserve rather than market stock, so buying out a station's market does not disarm it. Active stations recharge this reserve from empty to full over **30 minutes** of play time. Derelict stations do not recharge.

<!-- Verified against crates/nova_ship/src/sections/ammo.rs (StationPdcReserve, STATION_PDC_RESERVE_CAPACITY 10,000, STATION_PDC_RESERVE_RECHARGE_SECONDS 1,800; tick_section_reload draws a station's PdcRound turret from the reserve only; recharge_station_pdc_reserve skips DerelictShipMarker and NeutralizedMarker) and crates/nova_world_base/src/pdc_reserve.rs (thaw catch-up by ThawedAfter). -->

Ammo gauges appear directly on your weapons in combat mode or while you hold a combat lock (a ring on turrets, pips on torpedo bays). Incoming reload batches pulse on the gauge. See [Turret](../sections/turret/#trigger-discipline) for magazine capacities and reload timings.

## Point defense

Each point-defense turret tracks and fires at incoming torpedoes within its firing arc until the torpedo is destroyed or leaves its arc (see [Turret](../sections/turret/#point-defense)). Launching multiple torpedoes from the same direction can saturate the turrets facing that side.

<a id="your-own-battery"></a>
### Automatic point defense

Your flight computer automatically uses idle PDC turrets to shoot down incoming torpedoes whenever you are outside combat mode and have no combat lock. A thin line connects each firing turret to its target torpedo.

Entering combat mode or locking a combat target immediately returns all turrets to your control. After you leave combat mode and clear your combat lock, automatic point defense resumes after a short pause.

A **neutralized** ship stops firing point defense. Your own ship can return to combat after rebuilding its lost sections or calling SOS; see [Ships and damage](../ships/#taking-a-ship-apart).
