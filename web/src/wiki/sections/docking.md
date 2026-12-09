# Docking port

<figure class="figure">
    <!-- Capture: assets/wiki-section-docking.png (producer: lesson_dock_envelope) -->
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

A docking port is a **sealed hatch**: one cell of collar with a graphite sleeve behind it, and nothing proud of the cell until it is used. Lock the ship you want, bring your port face up to its port face, and <kbd>D</kbd> clamps the two hulls together. The sleeves then reach across the gap and bridge it.

What a dock is NOT is a merge. The two ships stay two ships: two hulls, two pilots, two sets of controls, and nothing pooled between them. The clamp holds the pose you met in and does no more than that. One ship at a time flies the pair: the other ship's pilot until you take the **helm** with <kbd>H</kbd>, and you until you hand it back. <kbd>D</kbd> again lets go.

<!-- Values from crates/nova_authoring/src/base_content/sections/docking_port.rs: health 90 (DOCKING_BASE_HEALTH), capture_distance 10 m, capture_angle 15 deg, maximum_relative_speed 5 m/s, maximum_relative_angular_speed 5 deg/s, DOCK_TUBE_TRAVEL 0.5 cells over 1.2 s out and 0.8 s back. -->

| The docking port at a glance | |
|---|---|
| Reach | a **10 m** face gap: one cell between the two port faces |
| Facing | the two ports within **15 degrees** of directly opposed |
| Speed | **5 m/s or less** relative speed between the two port faces |
| Spin | **5 deg/s or less** turn between the two hulls |
| Dead hull | its tumble **settles in about half a minute** |
| Roll | **ignored** - the ports are cylinders, any twist docks |
| Sleeve | **5 m** out, in 1.2 s, and back in 0.8 s |
| Health | **90**: the lightest part on a hull |

## Flying the approach

<!-- Widget values: crates/nova_authoring/src/base_content/sections/docking_port.rs:23 (DOCK_TUBE_TRAVEL 0.5 cells = 5 m), :89 (capture_distance 10 m), :92 (capture_angle 15 deg), :96-97 (5 m/s, 5 deg/s); every gate is inclusive and graded on the stricter port, gap between retracted faces plus GAP_SLACK 0.0625 units (0.625 m) for f32 noise, speed and spin as relative magnitudes, the speed taken at the two port faces (v + w x (face - centre of mass)): crates/nova_ship/src/sections/docking_section/port.rs:39 (GAP_SLACK), :113-115 (the motion gate), :361-408 (face speed and spin); the dead-hull settle, spin halved every 8 s: crates/nova_ship/src/flight/spin_settle.rs, FlightSettings::dead_spin_half_life (crates/nova_ship/src/flight/state.rs:833); a refused DOCK logs at debug only: connection.rs:352, :356, :375. -->

<div class="widget" data-widget="docking-envelope">
<p>Two docking ports seen from the side, at the widest gap that docks: 10 m or less between the two retracted faces, the two ports facing each other within 15 degrees, moving at 5 m/s or less and turning at 5 degrees a second or less relative to each other. Roll is ignored. After the clamp, each sleeve runs 5 m out and the two meet across the gap.</p>
</div>

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/port.rs (the envelope, measured between retracted faces; pairs graded on the stricter of the two ports) and crates/nova_ship/src/input/player/flight_rig.rs (the DOCK press). -->

Docking is one key, and everything before it is flying. Lock the other ship the way you lock anything - the dock is offered against your **travel lock**, not against whatever is nearest - and then close the gap yourself. [RCS](../../flight-autopilot/#rcs-fine-docking-thrusters) is the trim the last hundred meters wants: it pushes the hull along its own axes without turning it, which is exactly the motion an approach needs and the one a main drive cannot make. <kbd>Shift</kbd> + <kbd>X</kbd> matches the locked target's velocity on the RCS alone; you still close the gap and press <kbd>D</kbd> yourself.

Inside 80 m the **docking sight** draws itself: a flat cross over each port face, and a line running between the two faces with a tick on it for every cell of capture distance left. Square the two crosses up, stand the line perpendicular to them, then close the gap. The crosses turn green when the facing is inside the envelope, and the line turns green when the gap, the relative speed and the relative spin are. Three green and the chip lights.

The DOCK chip lights on the [keybind dock](../../hud/) only while a pair of ports is genuinely eligible, so the chip is the readout: if it is dark, something in the envelope is still wrong (or the target itself refuses - see [Who lets you dock](#who-lets-you-dock)). Three things have to be true at once for the envelope alone.

- **The gap.** Ten meters or less, measured **face to face** between the two retracted ports - not between the two ships, and not between their centres. A port buried behind a wing measures from its own face like any other.
- **The facing.** The two ports have to look at each other within fifteen degrees. Roll does not count: the collar is a circle, so meeting one upside down is the same as meeting it level, and the clamp simply keeps whatever twist you arrived with.
- **The speed.** Five meters a second or less of RELATIVE motion, and five degrees a second or less of relative spin. Absolute speed is nothing here: two ships running together at 2 km/s are standing still as far as the other one is concerned. The speed is measured **between the two ports**, not between the two ships: a hull that turns swings its port, so a port far out on a turning station moves faster than the station's centre. Match the centre and the port can still be too fast.

A ship that lost its last flight computer has nothing to hold it steady, and a kill can leave it tumbling well past five degrees a second. Wait: a dead hull's tumble **settles in about half a minute** (the spin halves every 8 seconds), while its drift stays. A ship with a live computer, and a pair already docked, keep their turn. Then lock it, <kbd>Shift</kbd> + <kbd>X</kbd> to match its drift, and fly to its port.

You do not choose the ports. The game pairs the nearest eligible ones on the two hulls and picks the same pair every time for the same approach, so a ship carrying four ports docks on the one you flew to.

## Who lets you dock

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/admission.rs DockAdmission::admits, read by the DOCK chip (input/player/hints.rs) and on_docking_connection_request (connection.rs). The notice lines: hints.rs dock_refusal_line and update_flight_verb_hints, posted by crates/nova_hud/src/hud_notice.rs post_dock_refusal_notice. The press lines: flight_rig.rs on_dock_input, posted by hud_notice.rs post_dock_press_notice. The AI berth rule: crates/nova_ship/src/flight/dock_corridor.rs DockCorridors::may_take. -->

The geometry is only half of it: the DOCK chip also goes dark, and a request refuses, while the target itself will not have you. A target refuses while it reads [Hostile](../../factions/) to you, while it is on the Enemy side, while it is [answering](../../factions/#retaliation) any ship's fire, or while its AI is actively fighting. A calm ally or Neutral lets you in, and a **neutralized** ship always admits a boarding, whatever side it was. A station you own lets you in whatever your side.

A ship holds one dock at a time. A station holds one ship per docking port: you can dock while any of its ports is free, and once every port is held the HUD posts `<NAME> DOCK OCCUPIED` as a notice. A generated station has 4 ports in the first ring and up to 10 far out, each at the tip of its own arm, so every port can hold a ship at once. The ships it sells wait beside it, clear of every port's approach, so they take no port. Every port of a generated station stands clear: nothing of the station stands in your way in. Every station keeps one port for you. An AI ship never takes it, and never docks where its hull would block your way into it: when no other port is open to it, it waits off the station. A fresh start docks you at the kept port. Everything docked at a station turns with it as one body, held level by the station's bridge. Every port of a station wears a beacon: a cold light that breathes slowly and burns amber while a ship holds that port. A dead station keeps its beacons dark. The beacons go out with the **Flash lights** lever at Off (the Low preset); see [Settings](../../settings/#graphics-quality).

Two refusals name a station. The HUD posts each once, when your travel lock settles on the station, not when you press the key: `<NAME> REFUSES DOCKING` for a living station on the Enemy side or hostile to you, and `<NAME> DOCK OCCUPIED` for a station with every live port held, even one you own.

No station refuses a dock for what you carry. A lawful station lets you dock with contraband in your cargo; only its [market](../../interface/#buy-and-sell) refuses the item.

A press of the DOCK key that does nothing posts why, once per press, in the HUD notice. `DOCK: NO LOCK` means you have no travel lock. `DOCK: NO FREE PORT` means the two hulls have no pair of free live ports, which is also what a ship that already holds its one dock gives. Otherwise the game reads the nearest port pair and names the first check it fails: `DOCK: TOO FAR` for the gap, `DOCK: NOT FACING` for the facing, `DOCK: TOO FAST` for relative speed or relative spin. A press stays silent for a target that refuses you, so a ship that refuses you only keeps the chip dark, and a station has said so at the lock. It also stays silent with DOCK withheld, and on a lock that is no ship or station, such as an asteroid or a planet.

A dock already made is never re-judged this way - a ship under fire from someone else stays docked with you. Only you hitting a docked Neutral with a crew aboard forces the undock, at once (see [Letting go](#letting-go)).

## What the clamp holds

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/connection.rs (one FixedJoint with an explicit anchor and basis, no velocity written; DockingConnection.helm starts Neutral; park_suppressed_docked_helms) and crates/nova_ship/src/sections/docking_section/assembly.rs (the driver's wrench split over both roots from the combined mass, centre of mass and inertia). -->

The clamp is a single joint between the two hulls, made the instant you press the key, and it holds the **pose you met in** - the gap you crossed at, the angle you came in on, the roll you happened to carry. Nothing is snapped straight and nothing is tidied up. While docked, the two hulls do not bump or scrape each other.

Your drift comes with you. A dock never brings either ship to a halt: two hulls that met while coasting keep coasting, together, and a pair caught in a well falls the way one hull would. The clamp only takes away the motion of one hull relative to the OTHER.

A docked pair flies as **one body**, and exactly one ship flies it. A dock with a living ship starts **neutral**: the other ship keeps the helm, its autopilot and its orders fly the pair, and your drive, your helm, your RCS and your maneuver keys stand down. RCS mode ends too, even with <kbd>Shift</kbd> still held: release it and press it again once you have the helm. The speed chip goes quiet with a **DK** mark, and the blocked chips stay on the dock, dark. A GOTO you set on the [map](../../interface/#the-map) now waits and starts when you let go; <kbd>G</kbd> still cancels it. An AI partner holding the helm does not fly its patrol or orbit while docked - it holds the pair still for you instead, and picks its route up where it left off once you let go.

<kbd>H</kbd> takes the helm, and the chip paints hot: it still reads **HELM**, and pressing it now hands the helm back. A derelict or neutralized ship has nobody at its helm, so you hold it from the moment the clamp closes, and <kbd>H</kbd> hands it back as usual; a [station](../../../create/stations/#docking-at-a-station) has its own rule. Now your throttle, your RCS, your mouse and <kbd>G</kbd>, <kbd>O</kbd> and <kbd>X</kbd> fly the pair, and the other ship stands down: its orders pause where they are, and pick up again when you hand the helm back with <kbd>H</kbd>. Whoever flies, the pair is flown from its combined mass and balance point: the turn is shared over both hulls, the drive is trimmed about the pair's balance point, and the autopilot brakes for the whole pair, so it turns and stops like one ship rather than one hull dragging the other. Only the flying ship's engines burn. <kbd>Z</kbd> still drops a maneuver without letting go of the clamp. Your guns, your radar and your point defense are untouched either way.

If the game cannot measure the pair, neither ship flies it and the speed chip turns red, with its **DK** mark, until it can. <kbd>H</kbd> cannot take the helm then, and its chip stays dark on the dock. The blocked chips stay dark until the pair measures. If you held the helm when the fault came, <kbd>H</kbd> still hands it back, but you cannot take it again until the pair measures. A GOTO set on the map waits for the undock. The clamp holds, and <kbd>D</kbd> still lets go; the next dock starts clear.

The clamp says so. The instant the joint holds, your port plays the clamp latching, a cold light blinks on the collar, and the HUD posts `DOCKED <NAME>` in the notice slot, naming the hull you are now held to. The light is a High and Medium thing: on Low you keep the sound and the notice. A dock a Load or a sector thaw rebuilds is not a new clamp, so a game resumed docked stays quiet.

Only then do the sleeves move. Both ports reach 5 m out over about a second, which bridges a full cell of gap; at a shorter gap the two sleeves simply overlap inside each other and read as one tunnel. They are skin, not structure: the clamp is already holding before they start, and an extended sleeve never touches the other ship.

<figure class="figure">
    <!-- Capture: assets/loops/loop-section-docking.webm (producer: lesson_dock_envelope) -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Loop capture</span
        >
        <span class="figure__placeholder-name"
            >assets/loops/loop-section-docking.webm</span
        >
        <span class="figure__placeholder-note"
            >A tender closing the last meters onto a moored spar
            with the docking sight green, the dock taken, and
            both sleeves reaching out across the gap.</span
        >
    </div>
</figure>

## Letting go

<!-- Behavior verified against crates/nova_ship/src/sections/docking_section/connection.rs: on_docking_release_request is ungated and addressed to a ship; release_connection removes DockedShip and DockedAssembly from both roots; plus a destroyed port and a destroyed ship. Player-hit-ends-dock: crates/nova_ship/src/input/ai/threat.rs on_damage_track_threat (triggers DockingReleaseRequest). -->

**<kbd>D</kbd> again lets go**, the same way <kbd>O</kbd> again drops an orbit. Either ship can press it, and neither needs the other's permission - the ship you docked with can leave while you are still sitting there. Each ship flies itself again the moment the clamp goes, and the helm goes with it: the next dock starts neutral. The port that let go plays the clamp releasing, and the HUD posts `UNDOCKED` whichever side pressed it.

A dock has no timer and no drift. A pair stays docked indefinitely, because nothing you do at the controls can end it - only the verb can, or damage. A maneuver does not end it either: [ORBIT](../../flight-autopilot/#the-autopilot-flies-the-hull), GOTO and STOP fly the whole pair, and the [predicted path](../../hud/#flight-readouts) is the pair's flight.

The other endings are damage. Shoot the port off either hull, or kill either ship, and the clamp goes with it; the surviving port stows its sleeve and is free to dock again, with no release sound and no notice: the damage was the news. A port is the lightest thing on a hull at 90 health, so a dock in a firefight is a dock on borrowed time. A crewed Neutral is an exception: it holds the dock while a third ship shoots at it, but YOUR hit on it ends the dock at once, whole port or not. A derelict has nobody aboard to let go.

## Variants

<div class="catalog">
<!-- Stats verified against crates/nova_authoring/src/base_content/sections/docking_port.rs and assets/base/sections/base.content.ron. Mounted by crates/nova_authoring/src/base_content/ships/block.rs: port_collar on every crewed base hull; starboard_collar on the patrol picket and the line warship. -->
<div class="catalog__head"><span class="catalog__kindicon"><span class="figure__placeholder"><span class="figure__placeholder-name">assets/icon-docking.png</span></span></span><span class="catalog__title">Docking - shipped prototypes</span></div>
<table>
<thead>
<tr><th></th><th>Variant</th><th>Gap</th><th>Facing</th><th>Closing speed</th><th>Sleeve</th><th>Health</th></tr>
</thead>
<tbody>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-docking-port-section.png</span></span></span></td><td><span class="catalog__name">Docking Port Section</span><span class="catalog__id">docking_port_section</span></td><td class="catalog__num">10 m</td><td class="catalog__num">15 deg</td><td class="catalog__num">5 m/s</td><td class="catalog__num">5 m / 1.2 s</td><td class="catalog__num">90</td></tr>
<tr><td><span class="catalog__thumb"><span class="figure__placeholder"><span class="figure__placeholder-tag">capture</span><span class="figure__placeholder-name">assets/catalog-wide-docking-port-section.png</span></span></span></td><td><span class="catalog__name">Wide-Gate Docking Port Section</span><span class="catalog__id">wide_docking_port_section</span></td><td class="catalog__num">15 m</td><td class="catalog__num">25 deg</td><td class="catalog__num">8 m/s</td><td class="catalog__num">5 m / 1.2 s</td><td class="catalog__num">110</td></tr>
</tbody>
</table>
</div>

One port ships. Every crewed base hull carries one on the port flank, and the Line Warship carries a second on the starboard flank. Bolt one onto any other hull in the ship editor to fly a ship that can dock, or fly the `docking_approach` example, which hands you a tender built for the job. It takes neighbours on every face except the one it docks through - that face is the hatch. See [Ship sections for mods](../../../create/sections/#docking) for the numbers a mod can change, the capture envelope among them, and [Events](../../../create/events/#docking-lifecycle) for the two edges a scenario scripts a dock with.
