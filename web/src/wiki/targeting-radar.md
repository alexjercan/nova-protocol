# Targeting & radar

You acquire target locks manually using the radar. Outside combat mode you acquire a travel lock, and in combat mode you acquire a combat lock. You need a clear line of sight to the target.

<figure class="figure">
    <!-- Capture: assets/wiki-radar.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-radar.png</span
        >
        <span class="figure__placeholder-note"
            >A white travel lock on a waypoint 8 km ahead
            outside combat mode, showing the G GOTO hint and target
            viewfinder.</span
        >
    </div>
</figure>

<a id="holding-to-sweep"></a>
## How to acquire a target lock

Hold <kbd>Ctrl</kbd> to sweep the radar. The radar selects the nearest object near the **center of your screen** (within about 1 degree, marked by a translucent white square while <kbd>Ctrl</kbd> is held). Aim with the camera center rather than the ship's nose. Keep the target centered until the white dwell ring finishes filling to lock on.

<div class="widget" data-widget="lock-sweep">
<p>Holding Ctrl for at least 0.25 s starts a radar sweep (a shorter tap clears locks). Outside combat mode the sweep acquires a white travel lock. In combat mode it acquires a red combat lock. Lock-on dwell scales linearly from 0.6 s at close range to 1.5 s at 20 km and beyond.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

Presses under 0.25 s act as a clearing tap; holds of 0.25 s or longer start a sweep. The game checks at the 0.25 s mark whether you are in combat mode, and this chooses the lock type. Dwell time scales from 0.6 s at close range to 1.5 s at 20 km and beyond. While charging a lock, the radar keeps a wider tolerance ring so small aim drift does not reset progress. Moving onto empty space resets the charge; sweeping onto a new target starts a fresh dwell while keeping your existing lock until the new lock completes.

</details>

<figure class="figure">
    <!-- Capture: assets/loops/lock-dwell.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/lock-dwell.webm</span
        >
        <span class="figure__placeholder-note"
            >Holding Ctrl outside combat mode on a waypoint 8
            km ahead as the white dwell ring fills and locks
            on.</span
        >
    </div>
    <figcaption class="figure__caption">Hold steady while the dwell ring fills to complete the target lock.</figcaption>
</figure>

<a id="stances-and-slots"></a>
## Travel lock and combat lock

Combat mode chooses which lock you acquire:

- **Outside combat mode:** Creates a **travel lock** (white brackets) used by [GOTO](../flight-autopilot/), **MATCH**, and **DOCK**.
- **In combat mode (hold the right mouse button):** Creates a **combat lock** (red reticle) used by turrets, torpedoes, and fine-lock. Your weapons can fire in combat mode or while you hold a combat lock.

If you release the right mouse button while still holding <kbd>Ctrl</kbd>, the sweep switches to a travel lock sweep and restarts the dwell, while keeping any existing combat lock.

<a id="per-section-fine-lock"></a>
## Section fine-lock

Hold a combat lock focused on an enemy ship for about 1.5 seconds to lock onto a specific [ship section](../sections/). Fine-lock snaps to the section nearest your screen center, or you can manually cycle sections with <kbd>]</kbd> and <kbd>[</kbd> (gamepad D-Pad Right/Left, or the scroll wheel in combat mode). Turrets and the target viewfinder follow the fine-locked section.

<a id="clearing-locks"></a>
## Clear a target lock

Tap <kbd>Ctrl</kbd> briefly (under 0.25 s) to clear locks in stages:
- Outside combat mode, tapping clears the combat lock first, then the travel lock (which also cancels GOTO).
- In combat mode, tapping clears only the combat lock.

Locks also clear automatically if the target is destroyed, moves out of radar range, stops being an Enemy (for combat locks), or moves behind cover. Locks do not time out on their own.

<a id="line-of-sight"></a>
## Line of sight and cover

Asteroids and planets block radar line of sight. If cover sits between your ship and a target, you cannot acquire a lock on it, off-screen threat arrows disappear, and any existing travel or combat lock on it drops immediately (the flight log records cover as the reason). Re-locking requires holding <kbd>Ctrl</kbd> again once line of sight clears.

A cloud of dust or gas also blocks radar, for every target: ships, stations, beacons, torpedoes, asteroids and planets. You can lock a target through a cloud only when its surface is less than 200 m away. The rule is the same for AI ships, so you can hide from them in a cloud too. Shots pass through it.

Exception: if you have an active **GOTO** order, the autopilot keeps flying to its destination even if an asteroid passes between you and the target (use any [manual cancellation control](../flight-autopilot/#the-autopilot-flies-the-hull) or tap-clear to end GOTO). If your travel lock slot is empty during a Map GOTO, the game automatically locks the destination once it enters line of sight.

<a id="lock-ranges"></a>
## Radar lock ranges

Every object except a cargo canister has a radar signature based on its size and active sections. Maximum lock range is 30 times that signature, up to your scanner cap of **200 km**:

- **Ships:** Signature comes from surviving hull sections, thrusters, flight computers, and weapons. A bare one-cell hull locks at about **9 km**, a light ship at about **22 km**, and a capital ship at about **60 km**. Damaging a ship lowers its signature.
- **Asteroids:** 100 m plus half the asteroid's radius.
- **Planets:** 10 times surface radius (lockable up to the 200 km scanner cap).
- **Torpedoes:** A base signature of 500 m plus a bonus based on motor acceleration. The radar can detect stronger motors at greater distances.
- **Nav beacons:** Uses the signature set by the scenario.
- **Cargo canisters:** Fixed **2 km** travel lock range (cannot be combat-locked).
- **Wreckage and bare gravity anchors:** No signature; lockable only at very close range.

An existing lock holds slightly beyond its acquisition range (hysteresis) so it does not flicker at the edge, and remembers the range at which it was acquired even if the target loses sections during combat. Re-locking a damaged ship requires closing to its new, shorter signature range.
