# Factions

Sides in combat are deliberately minimal - three allegiances and no alliances. It is just enough to tell friend from foe from furniture. In an Open World each civilization also holds a stance toward you - Ally, Neutral or Enemy - that what you do there moves; see [Open World](../scenarios/#the-shipped-scenarios).

## The relation model

Every ship carries an allegiance - **Player**, **Enemy** or **Neutral** - and any two things resolve to one of three relations: Own, Hostile or Neutral.

<div class="widget" data-widget="relation-matrix">
<p>The whole model in one grid: Player-Player and Enemy-Enemy resolve OWN, Player against Enemy resolves HOSTILE either way, and everything touching Neutral or an unmarked body (asteroids, debris, salvage) resolves NEUTRAL - even Neutral against Neutral. Non-combatants stay out of the fight by default.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

- **Own** - the same combatant side (Player-Player or Enemy-Enemy).
- **Hostile** - opposing combatants (Player vs Enemy).
- **Neutral** - everything else: anything marked Neutral, and any body without an allegiance at all (asteroids, debris, salvage). Neutral never relates strongly, not even to another neutral - two bystander haulers are not each other's "own" in any meaningful sense.

</details>

## Retaliation

One exception rides on top of the side-only model. An **armed** Neutral ship or station answers a ship that keeps hurting it, whatever that ship's side: once one ship has dealt it 30 hit points in quick succession, the two read Hostile to each other, and only to each other - everyone else still reads the shooter's and the Neutral's own sides as usual. One short PDC burst is enough; a single stray round or a scrape is not. Rams count as well as fire. A later ship that crosses the same mark replaces who it answers.

<details class="explain">
<summary>Show explanation</summary>

Each ship's damage is tallied apart and drains at 10 hit points a second, so bumps spread out over time never add up, and two ships never share one tally. It lets go the moment any of these is true: the ship it was answering is gone or neutralized; the Neutral stops being an armed combatant or is re-aligned to another side by a scripted `SetAllegiance`; or either ship strays beyond the Neutral's leash. Fresh fire over the mark can always name a new target. A docked Neutral provoked by you this way lets go of the dock at once. An **unarmed** Neutral never answers this way, and a Player-aligned ship the player hits stays allied - only a Neutral hitting back works like this.

</details>

## Rival civilizations

In an Open World, every two neighbouring civilizations are seeded **Ally**, **Neutral** or **Enemy** toward each other, and that never changes. Ships and stations of two civilizations that are Enemy with each other read Hostile to each other and fight on contact with the normal combat, whatever each civilization's stance toward you: two pickets that are both Neutral to you can still be at each other's throats. An Ally or Neutral pair does not fight. A rival edge only adds a fight: two ships the sides already make Hostile stay Hostile. A station refuses the dock to a ship of a rival civilization. Your ship, your fleet, a station you bought and a neutralized hull take no part, and neither does any ship of a written scenario. There are no wars, campaigns or fronts: only the seeded edges.

The `civilization_fights_sandbox` example stages one rival pair beside an Ally pair and a Neutral pair.

It shows up everywhere relation is read: acquisition and sensing, the [allegiance marker](../hud/#allegiance-markers) over the Neutral's hull, the [target viewfinder](../hud/#target-viewfinder) caption, the [Map](../interface/#the-map) contact kind, and the threat-lock audio cue. The committed torpedoes either ship fires count as their owner: the other ship's [point defense](../combat-weapons/#point-defense) engages them, and one from a ship answering you gets a HUD edge arrow while it is off screen. A [dock](../sections/docking/) request reads it too - see [Docking port](../sections/docking/#who-lets-you-dock).

## What allegiance drives

Relation is the switch behind most of combat:

- **Projectile allegiance** - a round copies its shooter's side at launch and keeps it even if the shooter dies, so your torpedo stays yours and never hits your own hull.
- **Targeting** - what you can lock and what the AI will attack keys off relation and radar [signature](../targeting-radar/).
- **AI hostility** - enemy ships engage hostiles, remember who shot them, and raise their weapons only when they have a hostile target.
- **AI flight** - an enemy flies its fight on the same flight computer you do. It asks the computer to HOLD a velocity - closing while it is outside its standoff, circling once it is inside - and to keep its nose on you while the computer holds it. The standoff is the clear space it wants between the two HULLS, not between the two centres, so a large hull is fought at the same visible distance as a small hull instead of being crowded by its own size. Both speeds are read off the ship in front of you: it closes only as fast as its live drive can still stop it, and circles only as fast as that drive can hold the turn and its nose can track you, so a heavy hull flies its fight slower than a picket does instead of both moving at one number. Both are speeds relative to YOU: it matches whatever you are doing and flies its fight on top of that, so running in a straight line does not shake it off the ring. So an enemy at its standoff is crossing your bow with its guns still bearing, and it lights only the engines that burn for that; it swings the hull off you only for a correction big enough to need the main drive, and comes back when the burn is done. Put your guns on it and it weaves: three legs, each flown until the ship has actually carried its whole hull clear of the line you were holding, so a large ship's weave is slow and wide and a small ship's is a flick. Its nose stays on you through the weave. A hull with its engines shot off, or with its flight computer dead, stops maneuvering at all - it cannot weave either, so it fights on straight.

## Reading it on the HUD

The [HUD](../hud/) reads allegiance two ways. An **allegiance marker** - a small filled triangle above every ship - is coloured by side (green ally, red threat, grey neutral) so you can read a whole brawl at a glance; your own ship shows none. Up close, the target viewfinder's faction caption carries the same relation (hostile red, own green, neutral steel) rather than tinting the reticle itself. A player ship spawns Player and an AI ship spawns Enemy automatically - the allegiance rides along with the ship marker at spawn. A scripted `SetAllegiance` re-alignment changes a ship's own side for good and recolours its marker on the spot; [retaliation](#retaliation) is different - the Neutral's side never changes, but its marker still reddens for you while it is answering your fire, and returns to grey once it lets go.
