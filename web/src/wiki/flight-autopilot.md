# Flight & autopilot

Manual flight in Nova Protocol uses **Newtonian physics**: your ship keeps its momentum in space and does not slow down on its own. For automated maneuvers, use the autopilot modes (**STOP**, **GOTO**, **ORBIT**, and **MATCH**), which fly your ship using the same controller and thrusters you use. For fine positioning near docks, use **RCS** (see [RCS docking thrusters](#rcs-fine-docking-thrusters)).

<figure class="figure">
    <!-- Capture: assets/wiki-flight.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-flight.png</span
        >
        <span class="figure__placeholder-note"
            >A ship braking during GOTO with its thrusters
            facing forward, the cyan AP speed readout, and the
            predicted path line ahead.</span
        >
    </div>
</figure>

## Manual flight

Move the mouse or stick to steer your ship; the controller turns the hull toward your aim. Hold <kbd>Q</kbd> to roll left and <kbd>E</kbd> to roll right without using RCS. Hold <kbd>W</kbd> or <kbd>Space</kbd> (or the gamepad burn trigger) to fire forward thrusters. Thrust ramps up and down smoothly, and there is no top speed limit. Turning the ship aims your next burn without changing your current direction of travel. To slow down, turn opposite your velocity and fire thrusters, or press **STOP** (<kbd>X</kbd>).

### Chase camera zoom

In normal flight and <kbd>Alt</kbd> free look, scroll the mouse wheel up to zoom closer and down to zoom farther out. The camera moves along its arm without changing field of view. Normal flight and free look share one zoom setting that persists for your session and across Open World saves on desktop. During **ORBIT**, the camera opens at a wider survey distance and restores your previous zoom when you leave orbit.

Firing thrusters eases the camera back slightly and returns it half a second after thrust stops. In combat mode (hold the right mouse button), the scroll wheel cycles [fine-lock sections](../targeting-radar/) instead of zooming. While holding <kbd>Shift</kbd> for RCS, the scroll wheel moves the ship up and down.

<a id="the-hull-decides-the-handling"></a>
## How ship design affects handling

Ship handling comes directly from the ship's live sections. Each section's mass is its collider volume multiplied by its density, and cargo adds its own weight. A full hold lowers the acceleration of a base ship by 6% to 9% and does not change its turn rate. Forward thrust comes from forward-facing thrusters, balanced through the ship's live center of mass so asymmetric or damaged hulls still fly straight. Turn rate is limited by controller torque and by an 8 G structural limit at the farthest section, so smaller ships turn faster than large freighters. See [Thruster](../sections/thruster/) and [Controller](../sections/controller/).

<a id="the-autopilot-flies-the-hull"></a>
## Autopilot modes

Autopilot modes drive your ship's real controller and thrusters. You can cancel an active autopilot mode at any time by pressing **CANCEL** (<kbd>Z</kbd>), firing a thruster, entering RCS, pressing the active autopilot key again, or clearing the travel lock (for GOTO and MATCH). Pressing <kbd>X</kbd> switches MATCH to STOP. Moving the mouse alone rotates the camera while autopilot is active and does not cancel autopilot. While holding <kbd>Shift</kbd> during MATCH, scrolling the mouse wheel or moving the mouse more than 32 counts cancels MATCH and switches to manual RCS.

- **GOTO (<kbd>G</kbd>):** Accelerates toward your travel lock, flips around, and brakes to a stop about 500 m from the target's surface (measured between hull surfaces). For moving targets, GOTO matches the target's speed when it arrives. GOTO routes around asteroids, planets, ships, stations, and wrecks in its path. A [Map GOTO](../interface/map/) flies to a distant station or sector center and converts into a station GOTO once the station loads.
- **ORBIT (<kbd>O</kbd>):** Enters and maintains a circular orbit around the dominant [gravity well](../gravity-wells/) at orbital speed (`v = sqrt(mu / r)`). ORBIT runs until you cancel it.
- **STOP (<kbd>X</kbd>):** Flips retrograde and brakes to a stop while accounting for local gravity. STOP brakes down to 2 m/s along the thruster axis (or 7.5 m/s for sideways drift), and uses [RCS](#rcs-fine-docking-thrusters) to settle the remainder.
- **MATCH (<kbd>Shift</kbd> + <kbd>X</kbd>):** Matches your travel lock's velocity using [RCS](#rcs-fine-docking-thrusters) alone without turning the ship or firing main thrusters. MATCH ends automatically at 0.5 m/s relative speed or when you dock. Without a travel lock, <kbd>Shift</kbd> + <kbd>X</kbd> runs STOP instead. If the target has no velocity, RCS is missing or empty, or the flight computer is destroyed, MATCH posts a HUD notice (`MATCH: NO TARGET`, `MATCH: NO RCS`, `MATCH: RCS EMPTY`, `MATCH: TARGET LOST`, or `MATCH: NO FLIGHT COMPUTER`) and stops. Open World saves preserve an active MATCH.

While GOTO or STOP is running, the HUD draws the [predicted path](../hud/#flight-readouts) ahead of your ship, including obstacle detours.

<div class="widget" data-widget="goto-verb">
<p>GOTO accelerates within its arrival envelope, flips early to account for turn time, brakes at 85% thrust down to a 15 m/s approach, and settles onto the 500 m standoff using RCS.</p>
</div>

<details class="explain">
<summary>Show explanation</summary>

The arrival envelope caps closing speed so the ship always has enough distance to flip and brake before reaching the 500 m standoff. Heavier ships flip earlier because turning takes longer. Braking keeps a 15% thrust reserve and hands the final meters to RCS for a smooth stop. All calculations use your ship's live mass, thrusters, and controller; ORBIT disengages if a gravity well has no stable orbit band.

</details>

See [Keybinds](../keybinds/) for all flight keys.

<figure class="figure">
    <!-- Capture: assets/loops/goto-arrival.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/goto-arrival.webm</span
        >
        <span class="figure__placeholder-note"
            >A GOTO arrival: the ship flips retrograde, brakes,
            and settles at the 500 m standoff using RCS.</span
        >
    </div>
    <figcaption class="figure__caption">GOTO flips, brakes, and settles onto the standoff using your ship's real thrusters and RCS. The HUD shows the distance between centers, so it reads about 600 m here when the ship stops 500 m from the beacon's surface.</figcaption>
</figure>

<a id="rcs-fine-docking-thrusters"></a>
## RCS docking thrusters

For fine movement near docks, hold <kbd>Shift</kbd> and move the mouse (sideways and forward/back) or scroll the mouse wheel (up and down) to translate without rotating the ship. On a gamepad, click and push the left stick. While RCS is active, camera rotation locks, the [velocity indicator](../hud/#flight-readouts) turns violet, and the RCS bar appears under your speed readout.

RCS accelerates at 5 G regardless of ship mass and draws from a **300 m/s** delta-v reserve (larger ships with more than 65 sections gain +5 m/s per extra section). After 2 seconds without RCS input, the reserve refills at 100 m/s per second.

<details class="explain">
<summary>Show explanation</summary>

Every RCS push spends delta-v from the reserve in any direction. Holding input with an empty reserve prevents refilling until you release input. RCS applies thrust through the center of mass so it never rotates the ship. **GOTO** uses RCS for final settling, **STOP** brakes on RCS below 100 m/s without flipping, and **MATCH** uses RCS exclusively. Once the reserve begins refilling, autopilot waits until it reaches 50% before using RCS again.

</details>

RCS is enabled by default on ships, though a scenario (such as the start of Basic Training) can withhold it until unlocked. When unavailable or empty, the RCS chip in the keybind ribbon appears dim.
