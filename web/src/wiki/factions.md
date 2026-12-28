# Factions

Combat uses three allegiances: **Player**, **Enemy**, and **Neutral**. In Open World, each civilization also has a faction relation with you (**Ally**, **Neutral**, or **Enemy**) that changes based on your actions. See [Open World](../scenarios/#the-shipped-scenarios).

<a id="the-relation-model"></a>
## Allegiance and relations

Every ship has an allegiance (**Player**, **Enemy**, or **Neutral**). Any pair of objects resolves to **Own**, **Enemy**, or **Neutral**:

<div class="widget" data-widget="allegiance-matrix">
<p>Player-to-Player and Enemy-to-Enemy resolve to OWN. Player-to-Enemy resolves to ENEMY in both directions. Any pair involving Neutral or an unaligned body (asteroids, debris, salvage) resolves to NEUTRAL, including Neutral-to-Neutral.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

- **Own:** Ships on the same combat side (Player-Player or Enemy-Enemy).
- **Enemy:** Opposing combatants (Player vs Enemy).
- **Neutral:** Any Neutral ship or any unaligned object (asteroids, debris, salvage). Two Neutral ships are also Neutral to each other.

</details>

## Retaliation

An **armed** Neutral ship or station retaliates if a ship deals 30 HP of damage to it in quick succession (including collisions). Those two ships then treat each other as **Enemy**, while all other ships keep their normal relations. A short turret burst triggers retaliation; a single stray round or light scrape does not. If a different ship crosses the 30 HP threshold later, the Neutral switches to retaliating against that ship.

<details class="explain">
<summary>Show explanation</summary>

Damage from each attacker is tracked separately and decays at 10 HP per second, so spread-out bumps do not accumulate. Retaliation ends when the attacker is destroyed or neutralized, the Neutral ship is neutralized or changes allegiance via `SetAllegiance`, or either ship leaves the Neutral's leash range. A docked Neutral ship undocks immediately if provoked. Unarmed Neutral ships do not retaliate, and Player-aligned ships stay allied even if you hit them.

</details>

## Rival civilizations

In Open World, neighboring civilizations are seeded **Ally**, **Neutral**, or **Enemy** toward each other, and those pairwise relations never change. Ships and stations of two Enemy civilizations attack each other on sight regardless of their relation with you, and their stations refuse docking to rival ships. Your ship, your fleet, owned stations, neutralized hulls, and scripted scenario ships do not participate in civilization rivalries.

Relation changes apply everywhere: sensor acquisition, the [team indicator](../hud/#allegiance-markers), the [target viewfinder](../hud/#target-viewfinder), [Map](../interface/map/) contact types, threat-lock audio, [point defense](../combat-weapons/#point-defense), off-screen threat arrows, and [docking admission](../sections/docking/#who-lets-you-dock).

<a id="what-allegiance-drives"></a>
## What allegiance controls

Allegiance drives most combat behavior:

- **Projectiles:** Rounds and torpedoes copy the shooter's allegiance at launch and keep it even if the shooter is destroyed, so your own torpedoes do not hit your hull.
- **Targeting:** Relation and radar [signature](../targeting-radar/) determine what you can lock and what AI ships attack.
- **AI targets:** Enemy ships engage their enemies, remember who shot them, and ready their weapons when they have a target.
- **AI flight:** Enemy ships use the same flight computer and thrusters as you. They close to their standoff distance (measured between hull surfaces), orbit relative to your velocity while keeping weapons pointed at you, and weave sideways when you aim at them. Larger ships maneuver more slowly than small ships. If an enemy loses its thrusters or flight computer, it stops maneuvering. If it loses all of its weapons, it flees at 150 m/s.

## Allegiance on the HUD

The [HUD](../hud/) shows allegiance in two places:

- **Team indicator:** A small filled triangle above every other ship in view (**green** for Ally, **red** for Enemy, **grey** for Neutral). Your own ship has no indicator.
- **Target viewfinder:** Displays the relation label in the same colors.

A scripted `SetAllegiance` changes a ship's allegiance permanently and updates its marker immediately. During [retaliation](#retaliation), a Neutral ship's marker turns red for you while it is fighting back and returns to grey when retaliation ends.
