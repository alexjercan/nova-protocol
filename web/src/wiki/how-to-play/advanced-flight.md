# Advanced Flight

<p class="guide-lead">This page explains how to roll, move with RCS, match speed with another ship, cancel autopilot, dock, and tow a ship.</p>

## How do I roll my ship? {nav="Roll"}

Hold <kbd>Q</kbd> or <kbd>E</kbd> to **roll** the ship to the left or right. The ship keeps moving in the same direction.

<figure class="figure">
    <!-- Capture: assets/howto-flight-roll.webp -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Screenshot</span>
        <span class="figure__placeholder-name">assets/howto-flight-roll.webp</span>
        <span class="figure__placeholder-note">A wide ship rolling to fit between two walls</span>
    </div>
</figure>

You cannot roll while using Free Look, in combat mode, or while RCS or autopilot is active.

<p class="guide-tip">Roll a wide ship to line it up with a narrow opening.</p>

## How do I use RCS to move without turning? {nav="RCS"}

**RCS** thrusters move the ship slowly without turning it. Hold <kbd>Shift</kbd> and move the mouse to move sideways, forward, or back. Hold <kbd>Shift</kbd> and scroll the mouse wheel to move up or down.

<figure class="figure">
    <!-- Capture: assets/loops/howto-flight-rcs.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/howto-flight-rcs.webm</span>
        <span class="figure__placeholder-note">A ship moving sideways with RCS while facing the same direction</span>
    </div>
</figure>

RCS has a limited supply. The bar below your speed shows how much RCS capacity remains. The supply refills after you stop using RCS for a short time.

<p class="guide-tip">If RCS stops responding, release <kbd>Shift</kbd> for a short time to let the bar refill.</p>

## How do I match speed with another ship? {nav="Match speed"}

Lock the ship, hold <kbd>Shift</kbd>, and press <kbd>X</kbd> to activate **MATCH**. Your ship matches the target's speed and direction so the distance between the ships stays steady.

<figure class="figure">
    <!-- Capture: assets/loops/howto-flight-match.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/howto-flight-match.webm</span>
        <span class="figure__placeholder-note">A ship matching speed behind a locked freighter</span>
    </div>
</figure>

**MATCH** uses only RCS. If the speed difference is large, use **GOTO** first.

<p class="guide-tip">Use <strong>MATCH</strong> before making your final approach to dock.</p>

## How do I cancel autopilot? {nav="Cancel autopilot"}

Press **CANCEL** (<kbd>Z</kbd>) or the **Thruster** key to turn off autopilot. This cancels STOP, GOTO, ORBIT, and MATCH.

## How do I dock with a ship or station? {nav="Docking"}

Your ship and the other ship or station each need a free **docking port**.

1. Lock the ship or station and fly close to it.
2. Use **MATCH** to match its speed.
3. Use RCS to align the two docking crosses so they face each other.
4. When the crosses and the line between them turn green, press **DOCK** (<kbd>D</kbd>).

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-docking.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/loop-section-docking.webm</span>
        <span class="figure__placeholder-note">Two ships closing the final meters and docking</span>
    </div>
</figure>

Both ships must move slowly and must not spin before docking. The docking ports can connect at any roll angle.

Press <kbd>D</kbd> again to undock.

<p class="guide-tip">If <strong>DOCK</strong> is unavailable, reduce your speed and align the docking crosses.</p>

## How do I tow a ship? {nav="Towing"}

Dock with the ship and press **HELM** (<kbd>H</kbd>) to fly both ships together. You can take the helm of a wreck immediately. You cannot take the helm of an operating station.

<p class="guide-tip">Start braking earlier when you tow a ship because two docked ships have more mass.</p>

**In detail:** [RCS](../../flight-autopilot/#rcs-fine-docking-thrusters), [Docking port](../../sections/docking/), [Docking sight](../../hud/#docking-sight).
