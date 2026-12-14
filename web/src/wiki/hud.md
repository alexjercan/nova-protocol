# HUD

The heads-up display is diegetic - the instruments read the ship's real state - and contextual: elements surface while their situation is live and settle back when it passes, so a quiet cruise has a quiet screen without you managing it.

<figure class="figure">
    <!-- Capture: assets/wiki-hud.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-hud.png</span
        >
        <span class="figure__placeholder-note"
            >The full HUD in flight: velocity sphere, the speed
            chip, the keybind icon dock, a lock reticle
            and the corner target inset, ideally lightly
            annotated.</span
        >
    </div>
</figure>

## What is on screen, and when

The HUD is CONTEXTUAL: it shows you what the situation calls for and gets out of the way when it does not. Idle cruise keeps a quiet screen - the velocity sphere, your speed, the always-on ship markers and the status bar - and everything else arrives with its moment.

<div class="widget" data-widget="hud-context">
<p>The situations and what each brings up: an engaged autopilot turns the speed chip cyan with an AP mark, grows it, and (for GOTO and ORBIT) adds the destination marker; a combat lock adds the red reticle and the target viewfinder with its lock lines, and inverts the dock's RADAR chip; a travel lock with no combat lock brings up the target viewfinder on its own; hot weapons raise the ammo gauges and put up a railgun's bore sight; a locked docking target in range puts up the docking sight; Cinematic clears the whole contextual HUD.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

- **Autopilot burn** - the speed chip turns cyan with an inverted `AP` mark and grows (it is the number you are flying by), and the dock lights the maneuver you are flying. GOTO and ORBIT also put the destination marker up, and a GOTO adds its `ETA` to the [lock lines](#target-viewfinder); STOP flies without one - there is no destination to mark. GOTO and STOP also draw the [predicted path](#flight-readouts).
- **Combat lock** - the red reticle and the target viewfinder with its lock lines come up, and the RADAR chip inverts because the lock is the thing you would change.
- **Travel lock** - with no combat lock held, the target viewfinder shows your travel target with its name, range and closing speed.
- **Weapons hot** - the ammo gauges appear on your weapons. Weapons are hot while you hold them raised or hold a combat lock. In normal flight the gauges stay off, also with a travel lock. With the trigger down the reticle pulses. A hull carrying a railgun draws its [bore sight](#bore-sight).
- **Low ammo or reloading** - while the gauges are up, a nearly-dry group (a quarter magazine or less) pulses amber and an active reload pulses its incoming batch. Neither brings the gauges up in normal flight.
- **Low cargo reserve** - when your cargo drops under one full magazine of the item a weapon reloads from (at least 2 rounds), such as under 500 PDC rounds for a PDC or under 6 torpedoes for a torpedo bay, its gauge flashes brighter three times and settles. If the gauges are down at that moment, the flash plays the next time they come up, while cargo is still under the line. Empty cargo adds nothing: the magazine runs down to a dark track and no reload comes back. The amber pulse is about the magazine; the flash is about what is left to refill it.
- **A posted objective** - a chip carrying the objective itself pops into the stack at the top of the screen the moment it posts, like a chat notification, and then keeps a slow breath. The chip is a notification: it leaves once you have read it - after a dwell, or the moment you open the interface. The one exception is the **Take a job** chip of a new world: it shows the interface key beside the words and stays up until you first open the interface. It does not come back, also after a Load.
- **An incoming transmission** - the comms card fades in with a soft blip while the earlier transcript stays still.

</details>

Grave / tilde (or the gamepad Select button, while the weapons are cold) toggles the whole display between two levels:

- **On** - the contextual HUD above.
- **Cinematic** - a clean screen for captures and quiet flying. Clean, not empty: see the two deliberate exceptions below.

There is no third "minimal" level any more: showing everything all the time is what made a manual detail dial useful, and the contextual rules do that job continuously instead.

Every widget still declares its kind - **Instrument** (velocity sphere, speed chip, autopilot marker, maneuver instruments, lock crosshairs, allegiance markers), **Chrome** (the keybind dock, verb cues, the component-lock panel, edge indicators, objective markers, the target inset) or **Status** (the fps/version bar) - and all of them clear at Cinematic.

Two surfaces carry no kind at all, and so the toggle does not reach them: a cutscene's title card, and its SKIP prompt. Both belong to a scene rather than to your instruments. Hiding the way out of a scene that is still playing would be worse than the clean frame is worth, so a capture taken during a cutscene keeps them.

## Flight readouts

The flight instruments sit around the ship, not in a status bar:

- **Velocity sphere** - an orbiting cone and shaded sphere driven by your linear velocity; white and blue in manual flight, cyan when the autopilot is flying, violet while you hold RCS fine adjust (the violet wins over the cyan). A yellow variant shows the local gravity pull, hidden in flat space.
- **Shell size** - both spheres are drawn around your LIVE hull: the white one stands 5 m outside the furthest point your sections reach from your centre of mass, and the yellow one 6 m outside that. Fly a patrol picket and they hug it; fly a larger line warship and they grow to enclose it. Lose the sections that were reaching furthest and they settle back in over about a fifth of a second, so a hull coming apart is never left standing through its own instruments.
- **Speed chip** - your speed (`m/s`, meters per second; see the [glossary](../glossary/)) beside the sphere. It is the only ship-status chip: the rest of your ship's state is its colour, a mark, a meter and an icon on it, not more lines of words. It parks just outside the outer shell, so it moves out with the hull instead of landing on it. In a small or scaled window it moves to stay on screen and clear of the target inset and the other fixed HUD panels.
  - **Colour and mark** - in manual flight the chip has no mark. While the autopilot flies, the chip is cyan with an inverted `AP` at its left; the path, the orbit ring and the lit dock chip show what it flies. Docked to a pair you do not fly (the other ship or a living station holds the helm), the chip goes quiet with a `DK` mark. While the game cannot measure your docked pair and neither ship flies it, the chip is red with a `DK` mark.
  - **RCS meter** - a thin bar under the chip shows the share of the RCS magazine left. Every start hull holds 300 m/s; each authored section above 65 adds 5 m/s. Losing a section in combat does not change the capacity. The bar shows while RCS is pushing, while you hold RCS input, and until a used magazine is full again.
  - **Job icon** - at the chip's right end, an icon in a ring shows the first of the timed jobs your ship runs: an [SOS call](../interface/#the-hull) (red, the ring drains as the answer nears), a running [repair kit](../crafting/#consumables) (the ring drains), the first [repair job](../interface/#the-hull) (a plus), the front [craft step](../interface/#crafting) (a diamond), or a [hull strip](../interface/#stripping-a-wreck) (three cuts; amber while cargo is full). The ring fills as the job runs, and `+1` counts each other running job. All run on the game clock, so the ring only moves in flight.
- **ORBIT ring and radius spoke** - while you hold an orbit, a world-space ring marks the orbit plane and a thin spoke runs from the well to your ship with the current radius.
- **Predicted path and flip gate** - while GOTO or STOP flies, a thin cyan line runs ahead of your ship along the path the autopilot will fly. The game finds it by flying the autopilot's own controls ahead of your ship to the end of the leg, with the pull of the dominant gravity well, so the line can curve - and, on a GOTO routing around a rock or planetoid, bend around the bodies the forecast saw sitting in the way when it started: it is the route the computer will actually fly. It always ends where the leg arrives; for a moving target, that is where your ship meets it. There is no line until the first forecast is ready, which takes a moment on a long leg. A ring stands on the curve where the brake flip starts - the FINAL leg's own flip; swinging wide of a body on the way there never spends it. It goes once you reach the flip or the brake starts. On a GOTO it stays gone for the rest of that order, even if the autopilot plans a new flip; a new GOTO, also to the same target, shows it again. When the target changes course, the line holds until the next forecast replaces it. Docked, while you hold the helm, the line is the flight of the whole pair from its shared centre of mass; while the other ship or a station holds the helm your GOTO waits and has no line. It clears when the autopilot lets go.
- **Waypoint chip** - while a [chart GOTO](../interface/#the-map) flies, a cyan nav chip reads the target's chart code and the range to it, as `STN-4  128.40 km` or `(2, 0, -1)  41.20 km`. It stands where the leg flies: where the station was when it left your window, or the sector's centre, and on the station itself once the station is in your window. Off screen or behind you, it clamps to the screen edge with a chevron that points to it. The chip draws no line: the predicted path is the only line to it.
- **Keybind dock** (the keybind ribbon) - a row of icon chips along the bottom of the screen that shows the keys that apply right now and nothing else. **Settings > Interface > Keybind ribbon** sets when the row shows. At Auto, the default, it shows for 8 seconds when a scenario starts, for 3 seconds after you close Tab, and while a scenario points at a chip, then fades out in under half a second; in a new world it stays up, with INTERFACE pulsing gold, until you first open Tab. Shown keeps the row up. Off hides it, except a chip a scenario points at. A Load shows the row as it was when you saved, with the same time left. Six core chips show while the row is up and you fly: INTERFACE (<kbd>Tab</kbd>), THRUST (<kbd>Space</kbd>; <kbd>W</kbd> burns too, and a Main Drive bound without <kbd>Space</kbd> shows its own key), ROLL (<kbd>Q</kbd> <kbd>E</kbd>, one chip with two caps), STOP, RCS and RADAR. The rest join after them, in this order, only while there is something for them to do: GOTO while you hold a travel lock (not your docked partner), ORBIT near a gravity well or while an orbit flies, CANCEL while the autopilot is engaged, DOCK while your lock carries a docking port or you are docked, HELM (<kbd>H</kbd>) while you are docked, MINE while your ship carries a bound mining section, AIM (raise weapons) while your ship carries a turret, torpedo bay or railgun, and FIRE, TORPEDO and RAILGUN while the weapons are hot and that section has a key. The row stays centred on the screen, with the same gap between every pair of chips, so it shifts a little as chips join and leave. On a screen too narrow for one line, the last chips wrap onto a line above, and each line is centred. A shown chip you cannot press right now draws dark: DOCK through the approach until the port pair lines up, or while a station refuses; RCS while a scenario withholds it or the magazine is empty; ROLL while you hold RCS or the autopilot flies; <kbd>]</kbd> and <kbd>[</kbd> step the component lock (the wheel too, weapons raised), and the dock has no chip for it. Docked to a pair you do not fly, the speed chip shows `DK`, HELM is lit, and the verbs it would give back stay on the dock, dark; while you hold the helm the HELM chip is inverted. While the game cannot measure the pair (a red speed chip) or a living station holds the helm, the HELM chip stays dark, unless you hold the helm and can still hand it back; the blocked verbs stay dark until that ends. Each chip shows the real KEYCAP for the key that drives it plus the verb word, in full phosphor - or inverted while that verb is what the ship is doing (an engaged ORBIT stays inverted even though you can no longer start one; THRUST while you hold the burn; ROLL while you hold <kbd>Q</kbd> or <kbd>E</kbd>; AIM while the weapons are hot; FIRE while a trigger is down). The keycaps follow your hands: after a gamepad button or a stick push the row draws the gamepad buttons, and after a key or a mouse button it draws the keys again. On a gamepad DOCK and HELM are chords, so their chips draw two caps: the RCS button, then the GOTO or ORBIT button. FIRE, TORPEDO, RAILGUN and MINE draw the key or button you gave that section in the Hull pane; a section with no gamepad binding keeps its key. While you hold the RCS key (<kbd>Shift</kbd>) the RCS chip is inverted. With a travel lock the STOP chip then reads MATCH, because <kbd>X</kbd> is the MATCH chord; it is dark when MATCH would refuse (a lock with no velocity, no RCS, an empty magazine). With no lock it reads STOP, because <kbd>Shift</kbd> + <kbd>X</kbd> is then plain STOP. The chip names what the key does now: with <kbd>Shift</kbd> up it reads STOP, also while a MATCH flies, because plain <kbd>X</kbd> then brakes and replaces the match; it is inverted only while its own word flies, so MATCH inverts while a match flies and <kbd>Shift</kbd> is held. A chip pulses gold when a scenario wants you to use it, and a chip the scenario points at stays on the row even before it applies, dark - that is how a tutorial points at a key before you can press it. The anchored **verb cues** are the same chip parked on the thing you would act on - the ORBIT keycap on a gravity well, the GOTO keycap on your aim lock.
- **HUD notice column** - one-line chips centred under the [objective stack](#comms-and-objectives) at the top of the screen, at most three. A new line joins at the bottom, so the oldest is on top; a fourth line removes the oldest pickup notice, or the oldest line if there are no pickups. Each line holds for four seconds of game time (it pauses with the game), then fades, and plays one interface cue when it posts. The same line again while it shows moves to the bottom and holds again, with no cue. Job and goal lines and a completed objective draw in the objective amber; the rest draw in the readout colour. A completed objective posts its own line, struck through, with the completion chime. A station's dock refusal (`<NAME> REFUSES DOCKING`, `<NAME> DOCK OCCUPIED`) posts here once. A held job whose work is done posts `JOB-1 done: hand in at STN-1` the moment it is done, naming the poster by its chart code and no credits: the reward is paid at the hand-in. The hand-in posts what it paid, such as `JOB-1 PAID 1,460 CR`, with no cue: the Jobs pane plays the payout sound, and the notice holds its four seconds from the moment the interface closes. Your start role's goal step posts `GOAL-1 done: hand in` with the cue once its line is met, and its hand-in in the Jobs pane posts `GOAL-1 PAID 3,000 CR` with no cue. A hull that [hails](../ships/#encounters) you posts `HAIL <NAME>` in the objective amber. The dock that does a hail job posts what it paid at once, with the payout sound. A dock with a supply job's caller with the cargo short posts what is missing, such as `JOB-1: SHORT 2 MEDKIT`, once per dock. A refused or cut-short [MATCH](../flight-autopilot/#the-autopilot-flies-the-hull) posts why, such as `MATCH: NO TARGET` or `MATCH: RCS EMPTY`. A DOCK press that does nothing posts why, such as `DOCK: NO LOCK` or `DOCK: TOO FAR` (see [Docking](../sections/docking/#who-lets-you-dock)). A repair job that ends on its own posts how: `HULL-3 REPAIRED: 2 PLATES`, or why it stopped, such as `HULL-3 REPAIR STOPPED: NO PLATES`. An [SOS call](../interface/#the-hull) that ends on its own posts how: `SOS ANSWERED: PAID 1,400 CR` when the station answers and takes the bill, `SOS FAILED: NO ANSWER` when it refuses and takes nothing, `SOS ENDED: DOCKED` when you dock first, and `NO FREE BERTH: SHIP FIXED` when the paid rescue finds no berth. A cancel posts nothing. A research node that completes, or gains a level, posts `RESEARCHED <NAME>`, such as `RESEARCHED STEEL`. When your cargo reserve of an ammunition item drops under one magazine, the notice posts it with what is left, such as `PDC ROUND LOW: 400`, and `PDC ROUND DRY` when it reaches 0; the ship's ammo gauge sounds once with it. Each posts once per crossing; buying back over the line arms it again. The bounty hand-in that meets a goal step shows `JOB-3 PAID` with `GOAL-1 done: hand in` under it. A Load shows the lines that showed at the save, in their order, each with the time it had left. A label under a line moves aside until the line ends.

<figure class="figure">
    <!-- Capture: assets/wiki-hud-shell.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-hud-shell.png</span
        >
        <span class="figure__placeholder-note"
            >Both shells around a 360 m development stress hull:
            the blue velocity sphere enclosing the whole hull,
            the yellow gravity sphere outside it, and the speed
            chip parked off the outer edge.</span
        >
    </div>
</figure>

## Locks and reticles

Locks are slot-coloured: a **white crosshair** is your travel (nav) lock, a **red reticle** is your combat lock. The combat reticle carries a focus meter under it that fills as a fine-lock dwell accumulates; the lock's numbers are on the [target inset's lock lines](#target-viewfinder). While you hold <kbd>Ctrl</kbd> a translucent white square at the screen centre shows the zone the radar picks from. While you hold the radar gesture a hollow box shows on the candidate, coloured by the slot the lock will land in; a **white ring fills clockwise** around the target while the lock-on dwell charges, and vanishes with a cue the instant the lock snaps (sweep off before it fills to cancel). Clearing a lock pops a brief "unlatch" ghost. See [Targeting & radar](../targeting-radar/).

## Bore sight

<!-- Behavior verified against crates/nova_hud/src/bore_sight.rs: gated on WeaponsHot; the trace walks sections through the same `pierce_remainder` the round uses; a MARK_RADIUS 0.55 ring per section it would destroy; LINE_RADIUS 0.03 thickened CHARGE_THICKEN 2.4x at full charge; EMPTY_ALPHA_SCALE 0.3 on an empty magazine. -->

A hull carrying a [railgun](../sections/railgun/) has one more instrument, because nothing else on the screen says where a hull is pointing: a thin **sight line** in the slug's own steel blue, out of the muzzle and ending exactly where the slug would end, with a **ring on every section that shot would destroy**. It is up whenever your weapons are hot, thickens as a charge runs, and stays up dimmed through the reload so the twelve seconds can be spent aiming.

<figure class="figure">
    <!-- Capture: assets/wiki-section-railgun-sight.png (shared with the Railgun page) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-railgun-sight.png</span
        >
        <span class="figure__placeholder-note"
            >The sight line out of the muzzle onto a gunship,
            with the kill ring at the face the slug would
            enter.</span
        >
    </div>
</figure>

## Docking sight

<!-- Behavior verified against crates/nova_hud/src/docking_sight.rs: gated on a travel lock, a dock capability and an undocked hull; DRAW_RANGE 8.0 units of face gap; one PLATE_SPAN 2.5 cross per port face, one gap line, MAX_TICKS 12 ticks spaced at the pair's capture_distance; ALLY green when the tested half of the envelope holds, NAV cyan otherwise. -->

A hull carrying a [docking port](../sections/docking/) gets an instrument of its own once it locks a ship that has one too. Inside **80 m of face gap** the sight draws three things in the world: a flat **cross over each of the two port faces**, a **line between them**, and a **tick on that line for every cell of capture distance** still to cross. Fly it in that order - square the two crosses up, stand the line perpendicular to them, then close the gap until the ticks run out.

It is a two-colour readout, and each half answers one question. The crosses turn **green** when the two ports are facing each other closely enough; the line and its ticks turn **green** when both the gap and the closing speed are inside the envelope. Cyan means not yet. Three green and the DOCK chip lights.

Nothing on it flies for you, and the **roll is not drawn at all** - the ports are cylinders, so any twist docks, and lining one up is your business. The sight is up only while you are locked, in range, carrying the verb, and not already docked.

<figure class="figure">
    <!-- Capture: assets/wiki-hud-docking-sight.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-hud-docking-sight.png</span
        >
        <span class="figure__placeholder-note"
            >The two port crosses and the ticked line between
            them on a final approach.</span
        >
    </div>
</figure>

## Pickup sight and canister tags

<!-- Behavior verified against crates/nova_hud/src/pickup_sight.rs (one line per canister published `in_reach` of a player intake, to the nearer face, no lock needed) and crates/nova_hud/src/cargo_canister_chips.rs (a tag per canister in reach, "Mixed cargo" past one stack, mass line; 3+ touching tags fold into one list tag, rows summed per item, 5 rows with a `+N` count); the reach is the intake's pull_range, 120 m for the base intake. -->

A hull carrying a [cargo intake](../sections/cargo-intake/#taking-a-canister-in) draws a **pickup sight** for every canister in the intake's **120 m** pull range in front of its door, with no lock needed: a cross on the intake's face and a cyan line to each canister. A line means the intake reaches that canister; one your cargo has room for comes in while the door opens. A canister's line goes with it when the intake takes all of it, and stays on a canister with items your cargo had no room for while it is in reach.

In the same range, each canister carries an amber **tag** that reads what it holds, such as `4 Hull plate`, or `Mixed cargo` for more than one item, with its total mass under it. Three or more canisters whose tags would touch on screen share one **list tag** at their centre instead: one row per item with the count summed over them, such as `6 Hull plate`, most first. It shows five rows at most; with more kinds the last row counts the rest, such as `+3`. One or two canisters keep their own tags.

- **Pickup notice.** When your intake takes cargo, the [HUD notice column](#flight-readouts) shows the amount moved, the item category icon, the item name and the new hold total, as in `+ 4 HULL PLATE (16)` with the icon before the name. Another take of the same item while its notice shows adds to the amount, replaces the hold total and moves the notice to the bottom for a fresh dwell. A partial take counts only what came aboard. The intake blinks warm and plays the take sound; the notice adds no sound.

## Allegiance markers

A small filled triangle floats above every ship in view, pointing down at the hull and coloured by how it stands to YOU: **green** for your allies (your AI wingmen included), **red** for enemies, **grey** for neutral bystanders. Your own ship shows none - you know where you are. The triangle tracks each ship and hides when it leaves the screen (pointing at off-screen ships is the edge indicators' job); a ship re-aligned mid-scenario flips its marker on the spot, and so does an armed Neutral ship answering your fire - red while it is hitting back at you, grey again once it lets go, even though its side never changed. It reads at a glance so a mixed brawl - wingmen and enemies tangled together - stays legible. See [Factions](../factions/).

## Target viewfinder

The corner inset renders a live, magnified 3D view of your locked target through a second (offscreen) camera. Your combat lock owns it; with no combat lock it shows your travel lock, and neither lock changes. Its frame glows hot-red while your weapons are hot and steel while safe, with corner ticks that appear only when hot. Two **lock lines** sit at its bottom left. Line 1 is the target's name and a short status. A generated ship or station is named `Faction / Ship`, as `Halurmar / Scavenger`, or `Faction / Station`, and a ship a station job puts in the world reads its poster's faction; an encounter's ship reads its own name. Whether it is a wreck reads in the status, not the name: a combat lock on a ship reads `ENEMY`, `NEUTRAL`, `OWN` or, once it is neutralized or derelict, `WRECK` in its side's colour, with an integrity bar (measured against the integrity the target was BUILT with, so it falls as you take sections off and never refills); a travel lock reads what the body is: `OWNED`, `STATION`, `BEACON`, `WRECK`, `ROCK` or `PLANET`. Line 2 is the range and the closing speed (`+` while closing), then `TTI` - the seconds until your soonest lit torpedo reaches a combat lock, only while one is closing on it - or `ETA`, the seconds until a GOTO to the travel lock arrives. A travel lock with no GOTO to it has no timer. A rock has no integrity bar: it has no hit points to draw, and how much of it is left is something you read off the rock itself. A generated asteroid is named by its kind, as `Rock asteroid`, and a generated planet by its cluster's name and a numeral, as `Quelcorgar II`. Bodies that cannot be scoped (nav beacons) show a **NO-SIGNAL** panel instead, and a combat beacon keeps that panel even when your travel target could be framed. When a framed combat target is destroyed the inset freezes the final pose for about two seconds - a **kill cam** - then shows your travel target or closes. The fine-locked section glows in both the inset and the main view. The inset draws in front of the lock brackets, objective marks and floating chips under it.

## Comms and objectives

<!-- Accents verified against crates/nova_gameplay/src/narrative_accent.rs (default_comms_accent is nova_ui::theme::BLUE) and crates/nova_hud/src/comms_panel.rs: the border is the accent at CHIP_BORDER_ALPHA (:536), the speaker line is the accent (:553), the body is body_colour(accent) (:560), the fallback icon is the accent (:612-613), the background is CHIP_FILL on every card (:537), and a card's alpha is its fade and nothing else (:414). -->

Scenarios talk to you through a **comms stack**: broad story cards with a distinct speaker header above larger message text. Each card is drawn in its own **accent** colour, so you know what kind of voice it is before you read a word. They rise from the bottom-left like a chat transcript, above the key row. A newly posted **objective** arrives in the **objective stack** at the top of the screen - a column of larger amber chips, newest on top. Both are notifications, not standing lists: each leaves once it has been read, so a quiet cockpit stays quiet.

When your ship is [stranded](../interface/#the-hull) in the open world and you have not called SOS, a red **CALL SOS** chip leads the objective stack, with the interface key on it. Press that key and the interface opens on the Hull pane, where the **Distress** block offers the call. The chip does not call for you, and your other objectives stay under it. It leaves when you call SOS, and when you dock or your ship can fly and dock again.

<details class="explain">
<summary>Show explanation</summary>

One colour carries the whole card: the frame around it, the speaker header, the placeholder portrait, and the words themselves lifted toward white so the message stays the brightest thing on it. The dark backing and the way a card fades are the same on every line, so the only thing that ever changes is the voice.

Almost everything you hear is the traffic your shift is paid to answer, and that is the HUD's own blue - the colour a line is drawn in when it says nothing else. A line that is NOT that says so in colour: an amber band you merely overheard, a green voice in the cabin beside you, a corporate net in its house colours. Nothing is looked up and nothing is registered, so a scenario or a mod invents as many voices as it has colours.

Several comms cards can stay visible at once; newest sits at the bottom, older lines push upward and fade. Each card has a large speaker icon slot, using authored scenario art when supplied and a cockpit placeholder otherwise - Basic Training gives Range Control its own green CRT portrait, and a mod ships as many faces as it has voices. A card fades in with a soft blip and leaves by timeout or explicit dismiss. A burst larger than the visible stack waits its turn in order; a backlog longer than the panel could ever show (two dozen lines) drops its oldest waiting cue rather than queueing a line that would come up after the scene it belongs to. Loading a saved world restores each visible card with the time it had left and keeps the waiting cards in order. A card already shown does not play its cue again, and an expired card stays in the log without returning to the stack.

An objective chip carries the objective itself behind a diamond; it pops the moment its objective posts and then breathes quietly, and it is read either after its dwell or the instant you open the [interface](../interface/). The one exception is the **Take a job** chip of a new world, which shows the interface key and stays up until you first open the interface. For the standing list, type `objectives` in the [command shell](../commands/) (or `log` for the combined comms and objective history); in flight, the gold **objective markers** on the targets themselves are the lasting "go here" cue. A marker shows its full chip (diamond, what to do, range) for 4 s when it lands, when its text changes, or when its target comes back into view after 1 s or more off screen; then only the gold diamond stays, above the target's allegiance triangle. Off screen the full chip always shows, pinned to the edge with a chevron, and an enemy it marks draws no red edge arrow beside it. A **completed** objective chimes and its chip goes with it. Everything clears with the scenario rather than lingering over the menu.

</details>

## The interface

Press <kbd>Tab</kbd> (or click the right stick on a gamepad) to open the **interface**: a full-screen panel with Map, Hull, Inventory and Jobs panes, plus Station while you are docked at a living station, that pauses the game and frees the cursor. <kbd>M</kbd> (or <kbd>Y</kbd> on a gamepad) steps to the next pane; <kbd>Tab</kbd> or <kbd>Esc</kbd> closes it and resumes flight. A posted objective's chip carries a `TAB` cue while it is up - the in-flight reminder that the interface is there.

The interface has [its own page](../interface/): the map and GOTO, the ship's sections and their repair and rebind actions. Press <kbd>;</kbd> for the [command shell](../commands/), which prints the flight log and answers `objectives`.

## The screen substrate

Every projected element - lock brackets, edge arrows, objective markers - rides one shared system that anchors a UI node to a world point or entity, sizes it by fixed pixels or apparent (on-screen) size, and either hides off-screen targets or clamps them to the viewport edge with an arrow pointing back to them. A floating label - a verb cue, an objective chip, the waypoint chip, a maneuver readout, a beacon chip, an edge arrow's range, a cargo tag - never draws over a fixed panel (the keybind dock, the notice lines, the comms stack, the objective stack, the target inset, the status bar) or over another label. It moves the shortest way clear; one clamped to the edge slides along the edge and keeps its arrow on the target, and one moved on screen shows no arrow. The target inset is the exception: a label under it moves left, toward the screen centre, never along the screen edge, and takes its own place again when the lock ends. When two labels meet, the later kind in that list gives way; the flight chips beside your ship hold.
