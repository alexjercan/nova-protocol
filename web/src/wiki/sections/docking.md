# Docking port

<figure class="figure">
    <!-- Capture: assets/wiki-section-docking.png (producer: loop_section_docking) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-section-docking.png</span
        >
        <span class="figure__placeholder-note"
            >Two hulls held port face to port face, both
            sleeves reached out across the gap between the two
            port faces.</span
        >
    </div>
</figure>

A docking port connects your ship to another ship or a station. It takes one cell and has an extending sleeve. To dock, take a travel lock on the target, bring your docking port face to face with its port, and press **DOCK** (<kbd>D</kbd>). The sleeves of both ports come halfway out when the ports are ready to connect, and extend fully after they connect.

Two docked ships remain separate ships. Each ship keeps its own controls, cargo, and pilot. The docking joint holds both hulls in the relative position and angle at which they connected. One ship flies the docked pair at a time: by default, a living partner keeps control until you take the **helm** with <kbd>H</kbd>, and pressing <kbd>H</kbd> again hands control back. Press <kbd>D</kbd> again to undock.

<!-- Values from crates/nova_authoring/src/base_content/sections/docking_port.rs: health 90 (DOCKING_BASE_HEALTH), capture_distance 10 m, capture_angle 15 deg, maximum_relative_speed 5 m/s, maximum_relative_angular_speed 5 deg/s, DOCK_TUBE_TRAVEL 0.5 cells over 1.2 s out and 0.8 s back. -->

| Standard docking port at a glance | |
|---|---|
| Gap | **10 m** or less between the two retracted port faces |
| Alignment | the two ports facing each other within **15 degrees** |
| Speed | **5 m/s or less** relative speed between the two port faces |
| Spin | **5 deg/s or less** relative spin between the two hulls |
| Ship with no working controller | its spin **slows down in about half a minute** |
| Roll | does not matter; the ports connect at any roll angle |
| Sleeve | comes out **2.5 m** when you can dock and **5 m** when docked; full travel takes 1.2 s out and 0.8 s back |
| Integrity | **90** |

<a id="flying-the-approach"></a>
## How to dock

<!-- Widget values: crates/nova_authoring/src/base_content/sections/docking_port.rs:23 (DOCK_TUBE_TRAVEL 0.5 cells = 5 m), :89 (capture_distance 10 m), :92 (capture_angle 15 deg), :96-97 (5 m/s, 5 deg/s); every gate is inclusive and graded on the stricter port, gap between retracted faces plus GAP_SLACK 0.0625 units (0.625 m) for f32 noise, speed and spin as relative magnitudes, the speed taken at the two port faces (v + w x (face - centre of mass)): crates/nova_ship/src/sections/docking_section/port.rs:39 (GAP_SLACK), :113-115 (the motion gate), :361-408 (face speed and spin); the dead-hull settle, spin halved every 8 s: crates/nova_ship/src/flight/spin_settle.rs, FlightSettings::dead_spin_half_life (crates/nova_ship/src/flight/state.rs:833); a refused DOCK logs at debug only: connection.rs:352, :356, :375. -->

<div class="widget" data-widget="docking-envelope">
<p>With standard ports, docking requires a gap of at most 10 m between retracted port faces, an alignment error of at most 15 degrees, a relative port speed of at most 5 m/s, and a relative spin of at most 5 degrees per second. Roll does not affect capture. After docking, each sleeve extends 5 m.</p>
</div>

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/port.rs (the envelope, measured between retracted faces; pairs graded on the stricter of the two ports) and crates/nova_ship/src/input/player/flight_rig.rs (the DOCK press). -->

First take a **travel lock** on the ship or station you want to dock with. **DOCK** works only with your travel-locked target. Fly close, press **MATCH** (<kbd>Shift</kbd> + <kbd>X</kbd>) to match the target's velocity with RCS, and use [RCS](../../flight-autopilot/#rcs-fine-docking-thrusters) for the last hundred meters because RCS moves the ship along its axes without turning it. Close the gap and press <kbd>D</kbd> when aligned.

Within 80 m, the HUD shows the **docking sight**: a cross on each port face and a line between them with ticks one capture distance apart. Align the two crosses, then close the gap. The crosses turn green when port alignment is inside the limit, and the line turns green when gap, relative speed, and relative spin are inside the limits. When both crosses and the line are green, you can press **DOCK**. If the target permits docking, the sleeves of both ports also come halfway out. They retract if the ports move out of the limits before you dock.

The **DOCK** key in the [keybind ribbon](../../hud/#keybind-dock) lights when an eligible port pair meets the capture limits and the target [permits docking](#who-lets-you-dock). For standard ports, three conditions must be met at the same time:

- **Distance.** At most 10 m between the two retracted port faces. The game measures from port face to port face.
- **Alignment.** The two ports must face each other within 15 degrees. Roll angle does not matter, and the ships keep whatever roll angle they had when they connected.
- **Relative speed and spin.** At most 5 m/s of relative motion and 5 degrees per second of relative spin between the two ports. Two ships flying together at high speed can dock. Because a turning hull swings its ports, a port far from the center of a rotating station moves faster than the station's center, so match the port's motion before docking.

A ship without a working flight computer can tumble too fast to dock. Wait about half a minute for its spin to settle (spin halves every 8 seconds, while its drift stays). A ship with a working controller or an already docked pair keeps its rotation. Once the spin slows, lock the ship, press <kbd>Shift</kbd> + <kbd>X</kbd> to match its drift, and approach its docking port.

The game automatically selects the nearest eligible pair of ports between the two hulls. On a ship with multiple docking ports, fly to the port you want to use.

<a id="who-lets-you-dock"></a>
## Which ships and stations let you dock

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/admission.rs DockAdmission::admits, read by the DOCK chip (input/player/hints.rs) and on_docking_connection_request (connection.rs). The notice lines: hints.rs dock_refusal_line and update_flight_verb_hints, posted by crates/nova_hud/src/hud_notice.rs post_dock_refusal_notice. The press lines: flight_rig.rs on_dock_input, posted by hud_notice.rs post_dock_press_notice. The AI berth rule: crates/nova_ship/src/flight/dock_corridor.rs DockCorridors::may_take. -->

A target refuses docking while it is an [Enemy](../../factions/) to you, while it is [retaliating](../../factions/#retaliation) against any ship, or while its AI is in combat. You can dock at Ally and Neutral stations, unless they are in a fight. A **neutralized** ship always permits boarding, regardless of its prior faction. A station you own always lets you dock.

A ship holds one docked partner at a time. A station holds one ship per docking port. If all live ports of a station are occupied, the HUD shows `<NAME> DOCK OCCUPIED`. A generated station has 4 ports in the first ring and up to 10 farther out, each at the end of its own arm with clear approach space. AI ships wait near the station when no port is open to them. A new Open World starts you docked at a station. Everything docked at a station turns with it as one body. Each station port has a beacon light that breathes slowly when free and burns amber when occupied. Dead stations have dark beacons. Beacon lights turn off when **Flash lights** is set to Off (the Low graphics preset); see [Settings](../../settings/#graphics-quality).

When you acquire a travel lock on a station that cannot accept you, the HUD posts the reason once: `<NAME> REFUSES DOCKING` for a living Enemy station, or `<NAME> DOCK OCCUPIED` when every live port is occupied (including on a station you own).

No station refuses docking for the cargo you carry. A lawful station lets you dock with contraband aboard, though its [market](../../interface/inventory/#buy-and-sell) refuses to trade contraband.

If you press **DOCK** and cannot dock, the HUD posts the reason once per press: `DOCK: NO LOCK` (no travel lock), `DOCK: NO FREE PORT` (no free live port pair, or your ship is already docked), `DOCK: TOO FAR` (distance too large), `DOCK: NOT FACING` (alignment outside limit), or `DOCK: TOO FAST` (relative speed or spin too high). Pressing **DOCK** stays silent if the target refuses docking, if the scenario withholds **DOCK**, or if your travel lock is on an asteroid or planet.

An existing dock stays in place if a third ship attacks your partner. If you hit a docked Neutral ship that has a crew, it undocks immediately (see [Undock](#letting-go)).

<a id="what-the-clamp-holds"></a>
## Docking joint and helm control

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/connection.rs (one FixedJoint with an explicit anchor and basis, no velocity written; DockingConnection.helm starts Neutral; park_suppressed_docked_helms) and crates/nova_ship/src/sections/docking_section/assembly.rs (the driver's wrench split over both roots from the combined mass, centre of mass and inertia). -->

The docking joint connects both hulls at the exact position, angle, and roll they had when you pressed **DOCK**. Docked hulls do not collide with each other.

Docking removes relative motion between the two hulls, but it does not stop them. Two ships that dock while drifting keep drifting together, and gravity pulls them as one body.

A docked pair moves as **one body**, and one ship flies it at a time. When you dock with a living ship, that ship starts with the helm. Its autopilot and orders control the pair, and your thruster, steering, RCS, and autopilot keys are unavailable. The speed readout shows **DK**, and blocked keys in the keybind ribbon stay dim. If you held <kbd>Shift</kbd> for RCS when you docked, release it and press it again after taking the helm. A GOTO set on the [Map](../../interface/map/) waits until you undock; <kbd>G</kbd> still cancels it. An AI partner holding the helm holds the pair still while docked and resumes its previous patrol or orbit after you undock.

Press **HELM** (<kbd>H</kbd>) to take the helm; the key lights while you hold it, and pressing <kbd>H</kbd> again hands the helm back. When you dock with a derelict or neutralized ship, you receive the helm immediately. Living [stations](../../../create/stations/#docking-at-a-station) follow their own helm rule. While you hold the helm, your throttle, RCS, mouse, **GOTO** (<kbd>G</kbd>), **ORBIT** (<kbd>O</kbd>), and **STOP** (<kbd>X</kbd>) fly the pair, and the other ship's orders pause. Whoever holds the helm moves the combined mass around its shared center of mass using only the flying ship's thrusters. Press **CANCEL** (<kbd>Z</kbd>) to cancel an autopilot maneuver without undocking. Your weapons, radar, and point defense work normally while docked.

If the game cannot calculate the combined mass properties of the pair, neither ship can fly it. The speed readout turns red with a **DK** mark, and you cannot take the helm. If you already hold the helm, <kbd>H</kbd> still hands it back. A Map GOTO waits for undocking, and <kbd>D</kbd> still undocks.

A new dock plays the clamp sound, flashes a light on the port collar (on High and Medium graphics), and posts `DOCKED <NAME>` in the HUD notice slot. When loading a save or streaming a sector restores an existing dock, these cues do not repeat.

After the joint forms, each port extends its sleeve from halfway to the full 5 m in about half a second. At shorter gaps the two sleeves overlap into one tunnel. The sleeves are visual only and do not collide with the other ship.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-docking.webm (producer: loop_section_docking) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-docking.webm</span
        >
        <span class="figure__placeholder-note"
            >A tender closing the last meters onto a moored spar
            with the docking sight green and both sleeves halfway
            out, then the dock taken and both sleeves reaching
            across the gap.</span
        >
    </div>
</figure>

<a id="letting-go"></a>
## Undock

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/connection.rs: on_docking_release_request is ungated and addressed to a ship; release_connection removes DockedShip and DockedAssembly from both roots; plus a destroyed port and a destroyed ship. Player-hit-ends-dock: crates/nova_ship/src/input/ai/threat.rs on_damage_track_threat (triggers DockingReleaseRequest). -->

Press **DOCK** (<kbd>D</kbd>) again to undock. Either ship can undock at any time without permission. Both ships immediately regain independent flight controls, and the helm resets so the next dock starts neutral. The releasing port plays a sound and the HUD posts `UNDOCKED`. Both sleeves retract fully, and they come out again only after the ports have moved apart and lined up again.

A dock stays active until one ship undocks or damage breaks it. Autopilot maneuvers such as [ORBIT](../../flight-autopilot/#the-autopilot-flies-the-hull), **GOTO**, and **STOP** fly the whole pair without undocking, and the [predicted path](../../hud/#flight-readouts) shows the pair's shared trajectory.

Destroying either docking port or either ship breaks the dock. The surviving port retracts its sleeve and becomes free again, with no release sound or notice. A standard docking port has 90 integrity, so it can be destroyed quickly in combat. A crewed Neutral stays docked while a third ship shoots at it, but your own hit on it breaks the dock immediately. A derelict ship cannot undock on its own.

## Variants

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/docking_port.rs and assets/base/sections/base.content.nova. Mounted by crates/nova_authoring/src/base_content/ships/block.rs: port_collar on every crewed base hull; starboard_collar on the patrol picket and the line warship. -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-docking.png</span></span></span><span class="catalog__title">Docking - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Gap</th><th>Facing</th><th>Closing speed</th><th>Sleeve</th><th>Integrity</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-docking-port-section.png</span></span></span></td><td><span class="catalog__name">Docking Port Section</span><span class="catalog__id">docking_port_section</span></td><td class="catalog__num">10 m</td><td class="catalog__num">15 deg</td><td class="catalog__num">5 m/s</td><td class="catalog__num">5 m / 1.2 s</td><td class="catalog__num">90</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-wide-docking-port-section.png</span></span></span></td><td><span class="catalog__name">Wide-Gate Docking Port Section</span><span class="catalog__id">wide_docking_port_section</span></td><td class="catalog__num">15 m</td><td class="catalog__num">25 deg</td><td class="catalog__num">8 m/s</td><td class="catalog__num">5 m / 1.2 s</td><td class="catalog__num">110</td></tr>
</tbody>
</table>
</div>

The base catalog includes two docking ports: the Docking Port Section and the Wide-Gate Docking Port Section. The Wide-Gate port accepts a larger gap, angle, and closing speed. Every crewed base ship carries a standard docking port on its port flank, and the Patrol Picket and Line Warship also carry a second port on the starboard flank. You can add a docking port to any ship in the Ship editor; other sections can attach to every face except the docking hatch. See [Ship sections for mods](../../../create/sections/#docking) for configurable capture limits and [Events](../../../create/events/#docking-lifecycle) for docking lifecycle events.
