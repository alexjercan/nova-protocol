# Basic Flight

<p class="guide-lead">This page explains how to use the camera, read the velocity HUD, accelerate and brake with the thruster, and use autopilot in gravity.</p>

## How do I use the camera and Free Look? {nav="Camera"}

Move the mouse to turn the camera. Your ship turns to face the same direction. Hold **Free Look** (<kbd>Alt</kbd>) to move the camera without turning the ship.

<figure class="figure">
    <!-- Capture: assets/loops/howto-flight-camera.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/howto-flight-camera.webm</span>
        <span class="figure__placeholder-note">The camera rotating around a stationary ship while Free Look is held</span>
    </div>
</figure>

<p class="guide-tip">Hold <strong>Free Look</strong> when you want to check behind your ship.</p>

## How do I read the velocity HUD? {nav="Velocity HUD"}

The blue velocity indicator shows your direction of travel. Your ship can face a different direction while it moves.

<figure class="figure">
    <!-- Capture: assets/loops/howto-flight-velocity.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/howto-flight-velocity.webm</span>
        <span class="figure__placeholder-note">The blue velocity indicator moving while the ship faces the same direction</span>
    </div>
</figure>

<p class="guide-tip">Check the blue velocity indicator to see which direction your ship is actually moving.</p>

## How do I accelerate and brake with the thruster? {nav="Thrusters"}

Hold **Thruster** (<kbd>Space</kbd> or <kbd>W</kbd>) to accelerate forward. Outside gravity, your ship keeps moving at the same speed after you release the key. To brake manually, turn the ship to face opposite your direction of travel and fire the thruster.

Press **STOP** (<kbd>X</kbd>) to brake automatically. The autopilot turns the ship and fires the thruster until your speed reaches zero.

<figure class="figure">
    <!-- Capture: assets/loops/howto-flight-stop.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/howto-flight-stop.webm</span>
        <span class="figure__placeholder-note">A ship turning around automatically and braking with its thruster</span>
    </div>
</figure>

<p class="guide-tip">A faster ship needs more distance to stop, so press <strong>STOP</strong> early.</p>

## How do I use GOTO autopilot? {nav="GOTO autopilot"}

1. Center the target on the screen and hold **RADAR** (<kbd>Ctrl</kbd>) until you get a target lock.
2. Press **GOTO** (<kbd>G</kbd>).

**GOTO** flies your ship toward the locked target and brakes automatically at a safe distance.

## How does gravity affect my ship? {nav="Gravity"}

Planets and moons have **gravity** that pulls your ship toward them. The yellow indicator shows the direction of gravity. Gravity is stronger when you are close and weaker the further away you go.

<figure class="figure">
    <!-- Capture: assets/loops/howto-flight-gravity.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/howto-flight-gravity.webm</span>
        <span class="figure__placeholder-note">A ship moving toward a planet with the yellow gravity indicator visible</span>
    </div>
</figure>

When you are close to a planet, press **ORBIT** (<kbd>O</kbd>) to hold an orbit. Your ship stays in orbit until you cancel it.

<figure class="figure">
    <!-- Capture: assets/loops/howto-flight-orbit.webm -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Loop</span>
        <span class="figure__placeholder-name">assets/loops/howto-flight-orbit.webm</span>
        <span class="figure__placeholder-note">A ship in orbit and the ring showing its path around the planet</span>
    </div>
</figure>

<p class="guide-tip">Press <strong>ORBIT</strong> when the yellow gravity indicator appears if you want to stay safely around a planet.</p>

**In detail:** [Flight and autopilot](../../flight-autopilot/), [Gravity wells](../../gravity-wells/), [Keybinds](../../keybinds/).
