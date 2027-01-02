# HUD

The heads-up display (HUD) shows your ship's speed, flight state, target locks, and active jobs. Instruments appear as their conditions apply.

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
            >The flight HUD with the velocity indicator, speed readout,
            keybind ribbon, target lock, and target viewfinder.</span
        >
    </div>
</figure>

<a id="what-is-on-screen-and-when"></a>
## HUD visibility and modes

During flight, the HUD shows your velocity indicator and speed. It adds indicators for nearby ships, target locks, combat, and docking as they apply.

<div class="widget" data-widget="hud-context">
<p>Autopilot marks the speed readout with cyan AP. A combat lock adds a red reticle and the target viewfinder. A travel lock shows a white marker and the viewfinder when there is no combat lock. Combat mode or a combat lock shows weapon ammo gauges and the railgun bore sight. The docking sight appears during final approach. Cinematic mode hides flight instruments.</p>
</div>

<!-- crates/nova_hud/src/lib.rs: hud_cinematic, cycle_hud_visibility, enforce_hud_visibility. -->

Press <kbd>~</kbd> (the grave or tilde key) to switch between **On** and **Cinematic** in flight. You can also use gamepad **Select** when you are outside combat mode and have no combat lock. **Cinematic** hides flight HUD instruments, markers, the keybind ribbon, and the **SKIP SCENE** prompt of a cutscene. The skip key still works. Cutscene title cards remain visible. Tab and the Command Console take keyboard input while open.

## Flight readouts

<!-- crates/nova_hud/src/{velocity,flight_status,hull_shell,maneuver_instruments,waypoint_chip,ship_jobs}.rs; crates/nova_ship/src/flight/state.rs: RcsBudget::capacity_for_sections. -->

| Indicator | What it shows |
| --- | --- |
| Velocity indicator | Your direction of travel. The streaks on the sphere meet at the point you move toward, and get longer and brighter with speed. They are off while the ship is at rest. Blue is manual flight, cyan is autopilot, and violet is RCS. Violet takes priority while you hold RCS on a MATCH order. |
| Gravity indicator | The yellow streaks meet toward the dominant gravity source while your ship is in its well. They get longer and brighter with the local acceleration. They stay yellow during autopilot and RCS. |
| Speed readout | Your speed in m/s. Cyan `AP` means autopilot is active. `DK` means you are docked and the other hull has the helm. Red `DK` means the game cannot measure the docked pair for flight. |
| RCS bar | The fraction of RCS capacity remaining. The bar appears while RCS is active or refilling. |
| Active job ring | The icon and progress of one timed ship job. `+N` counts additional active jobs. |
| ORBIT ring and radius line | Your commanded orbit around the planet while ORBIT is active. |
| Predicted path | The cyan GOTO or STOP prediction. A GOTO path can include obstacle detours. |
| Waypoint chip | The destination code and range for a Map GOTO, such as `STN-4 128.40 km`. The chip moves to the screen edge if the destination is off screen. |

The velocity and gravity indicators fit around the current hull. The gravity indicator sits farther out, so you can read both directions at once.

RCS capacity measures the total change in speed the system can deliver. A ship with up to 65 design sections has 300 m/s of capacity. Each section above 65 adds 5 m/s. Refit changes the design count. Combat damage leaves that count in place.

The active job ring shows jobs in this order: SOS, repair kit, hull repair, crafting, strip, and refurbishment. Hull repairs show in the order you started them. The progress ring advances with game time. See [Hull](../interface/hull/) and [Inventory](../interface/inventory/) for job controls.

<a id="keybind-dock"></a>
### Keybind ribbon

<!-- crates/nova_hud/src/keybind_dock.rs: DOCK_VERBS, chip_word; keybind_dock/ribbon.rs: WORLD_START_SECS, TAB_CLOSED_SECS, FADE_SECS, ribbon_view. -->

The keybind ribbon at the bottom of the screen uses your current bindings. It changes between keyboard and mouse glyphs and gamepad glyphs as you switch input devices. Available controls appear bright, unavailable controls dim, and active controls invert. A tutorial can pulse a chip in gold.

| Chip group | Labels |
| --- | --- |
| Core flight | `INTERFACE`, `THRUST`, `ROLL`, `STOP`, `RCS`, `RADAR` |
| Flight actions | `GOTO`, `ORBIT`, `CANCEL`, `DOCK`, `HELM`, `MINE` |
| Combat | `AIM`, `FIRE`, `TORPEDO`, `RAILGUN` |
| Lesson camera controls | `LOOK`, `FREE LOOK` |

Hold the RCS modifier (default <kbd>Shift</kbd>) with a travel lock to change the `STOP` chip to `MATCH`. Press the shown control to match the target's speed. A lesson with its own keys shows the controls listed for that lesson. Campaign chapters can show controls for the current objective and hide the row between objectives.

Set **Settings > Interface > Keybind ribbon** to **Auto**, **Shown**, or **Off** for free play and scenarios without their own key list. **Auto** shows the row for 8 seconds at world start and 3 seconds after leaving Tab. A tutorial highlight can hold it open. **Shown** leaves the applicable row visible. **Off** leaves only highlighted controls visible. Lessons and campaign chapters that set their own keys follow the scenario's list instead of this setting. The row is always hidden during a cutscene and comes back when the cutscene ends. The flight instruments and ship markers do the same, but they stay visible on the VICTORY and DEFEAT screens.

### HUD notices

<!-- crates/nova_hud/src/hud_notice.rs: NOTICE_SHORT_SECS, NOTICE_STALE_SECS, NOTICE_LINES. -->

Notices appear one at a time at the bottom of the screen, in the place of the dialogue box. Each notice stays for its reading time, or for 1.5 seconds if another one waits. While a character talks, and while Tab is open, the notices wait. News about your ship goes away if it waits for more than 10 seconds. Jobs, goals, and objectives wait for their turn. At most five notices wait; a full list removes the oldest pickup notice first. A repeated notice takes the place of the old one.

| Notice | Examples |
| --- | --- |
| Jobs and start role goals | `JOB-1 done: hand in at STN-1`, `JOB-1 PAID 1,460 CR`, `GOAL-1 done: hand in` |
| Distress calls and supplies | `DISTRESS CALL: <NAME>`, `JOB-1: SHORT 3 MEDKIT` |
| Flight and docking | MATCH refusal, `<NAME> REFUSES DOCKING` |
| Rescue | `SOS ANSWERED: PAID 1,400 CR`, `SOS FAILED: NO ANSWER`, `SOS ENDED: DOCKED` |
| Cargo, research, and ammunition | `+ 4 IRON ORE (16)`, `RESEARCHED STEEL`, `PDC ROUND LOW: 400`, `PDC ROUND DRY` |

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
            >Velocity indicator, gravity indicator, and speed readout
            around a large ship.</span
        >
    </div>
</figure>

<a id="locks-and-reticles"></a>
## Target locks and reticles

<!-- crates/nova_hud/src/{lock_crosshairs,lock_dwell_ring,torpedo_target,component_lock}.rs. -->

A travel lock marks the target with white brackets. The marker hides while you are docked to that target. A combat lock uses a smaller red reticle so both locks can mark the same target. The meter under the red reticle fills while the combat lock gains focus. It clears when focus completes and the component markers appear.

Hold <kbd>Ctrl</kbd> to search for a target. The center square shows the search area. A clockwise dwell ring fills on the pending target until the lock completes. During the search, a border around the current lock shows its distance and lock color. A brief red flash indicates the radar command was refused. See [Targeting and radar](../targeting-radar/) for lock controls and range.

### Weapon ammo gauges

<!-- crates/nova_hud/src/ammo_readout.rs: RING_SEGMENTS, LOW_AMMO_FRACTION, RESERVE_FLASH_PULSES; crates/nova_ship/src/sections/ammo_warning.rs. -->

Ammo gauges appear on weapons in combat mode or while a combat lock holds. Turrets show an eight-segment ring. Torpedo bays and railguns show one pip per magazine slot. Overlapping gauges of the same kind can combine. The `xN` badge counts the weapons represented and the gauge shows the lowest magazine fill of the group. A magazine at 25% or less pulses amber. The gauge shows reload progress when reserve ammunition is available.

The cargo reserve warning uses the largest installed live magazine for that ammunition type. The warning threshold is the larger of that capacity and two rounds. A positive reserve below the threshold reads `LOW`. An empty reserve reads `DRY`. A notice appears when the reserve drops into either state. It flashes the matching visible gauges three times. The reserve count is separate from ammunition still loaded in your weapons.

<a id="bore-sight"></a>
## Railgun bore sight

<!-- crates/nova_hud/src/bore_sight.rs: trace_bore, CHARGE_THICKEN, EMPTY_ALPHA_SCALE. -->

Each working [railgun](../sections/railgun/) draws a steel-blue line while you are in combat mode or have a combat lock. You can keep a combat lock when you leave combat mode, then use normal steering to align the railgun.

The line starts at the muzzle and ends where the slug would stop or run out of range. A kill ring marks each section the current shot would destroy. The prediction checks the sections the slug crosses and the damage left after each hit. A section the slug would pass through and leave standing has no ring.

The line thickens as charge rises, reaching 2.4 times its uncharged thickness at full charge. An empty magazine reduces the opacity of the line and rings to 30% of their loaded values. The ammo gauge shows reload progress when reserve ammunition is available.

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
            >Railgun sight line aimed at a ship with a kill ring
            at the entry face.</span
        >
    </div>
</figure>

## Docking sight

<!-- crates/nova_hud/src/docking_sight.rs: DRAW_RANGE, MAX_TICKS, draw_pair. crates/nova_ship/src/sections/docking_section/mod.rs: DockingEnvelope. -->

When you are undocked with DOCK available and a travel lock on a hull with an available port, the docking sight appears within **80 m between port faces**. It shows the pair of ports DOCK would choose.

- A cross marks each port face. The crosses turn green when the port axes meet the alignment limit. Otherwise they are cyan.
- The connecting line turns green when both face distance and relative motion meet the capture limits. Relative motion includes both speed and spin. The line stays cyan if a limit is exceeded. Press DOCK when the crosses and line are green and the target permits docking.
- Ticks on the line are spaced one capture distance apart, up to 12 ticks. The port pair uses the tighter capture limits. Roll angle does not affect capture.

Standard ports use a 10 m capture distance, up to 15 degrees of alignment error, up to 5 m/s relative port speed, and up to 5 degrees per second relative spin. See [Docking ports](../sections/docking/) for Wide-Gate ports and helm transfer.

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
            >Docking port crosses and distance ticks during final
            approach.</span
        >
    </div>
</figure>

## Pickup sight and canister tags

<!-- crates/nova_hud/src/{pickup_sight,cargo_canister_chips,pickup_tick}.rs. -->

A working [cargo intake](../sections/cargo-intake/#taking-a-canister-in) draws a cyan cross on its face and a cyan line to each canister that it can reach. The canister must be in front of the intake and within its pull range. The Cargo Intake reaches **120 m** and the Wide Intake reaches **160 m**. The sight works without a target lock.

An amber tag shows the item count and canister mass. A canister with several item types shows **Mixed cargo**. Three or more touching tags fold into one list. It sums counts by item and shows up to five rows plus `+N` for additional rows. When the intake collects items, a notice shows the amount taken and the new cargo total, such as `+ 4 HULL PLATE (16)`.

<a id="allegiance-markers"></a>
## Team indicators

<!-- crates/nova_hud/src/allegiance_markers.rs. -->

A small filled triangle above every other ship shows its team. **Green** marks allies, **red** marks enemies, and **grey** marks neutral ships. A neutral ship that turns hostile can show a red indicator. The triangles hide off screen. Buoys, signs, and work rigs are objects, not ships. They have no triangle, and radar and the Map do not show them. Most enemies need time to detect you: a yellow **?** beside a bar that fills shows that one can see you, and a red **!** shows that it has detected you. Get behind cover to drain the bar. The red bar drains more slowly, and one clear look fills it again. If you shoot an enemy, it detects you at once. See [Factions](../factions/).

## Target viewfinder

<!-- crates/nova_hud/src/target_inset.rs: lock_lines, LockStatusType, KILL_CAM_SECS, NEUTRALIZED_FLASH_SECS, CLOSING_ZERO_MPS. -->

The upper-right viewfinder shows a magnified view of your combat lock. When there is no combat lock, it shows your travel lock. The frame turns red and corner ticks appear in combat mode or while a combat lock holds. In a small window, the viewfinder is less tall, so it does not cover your ship.

| Line | Information |
| --- | --- |
| Top | The target name and a status when applicable. Tags include `ENEMY`, `NEUTRAL`, `OWN`, `OWNED`, `STATION`, `WRECK`, `BEACON`, `ROCK`, and `PLANET`. Combat locks can show a hull integrity bar. |
| Bottom | Range and relative closing speed. Closing speed is the rate of change of range, shown positive when the range decreases and negative when it increases. Values under 0.05 m/s in either direction display as `+0.0 m/s`. |
| Timer | `TTI` gives the estimated time to impact when the combat lock has a torpedo estimate. `ETA` gives arrival time when GOTO is flying to the travel lock target. |

A beacon or other target that the viewfinder cannot render shows `NO-SIGNAL`. The panel freezes the destroyed combat target's last image for 2 seconds. It then returns to the available lock or closes. A neutralized target shows a brief `WRECK` confirmation.

## Comms and objectives

<!-- crates/nova_hud/src/{comms_panel,hud_notice,objective_markers}.rs. -->

Incoming radio messages appear in the **dialogue box** at the bottom of the screen. Press <kbd>Enter</kbd> or gamepad D-pad Down to finish the current line or advance. Set **Settings > Interface > Next message** to **Auto** or **On key** to choose how messages advance. In a small window, long messages use smaller letters and the lock view gets shorter, so you can read both.

A message can have a darker strip below it that tells you which keys to press. It shows your current controls. When the message goes, the strip goes too. You can read all messages again in the Comms tab.

A message that gives you an **objective** has it in gold words, with a gold diamond before them. An objective that no character says shows in gold as a notice. The screen does not keep objectives. Open the [Comms tab](../interface/comms/) to see the active and completed objectives and the message log. If your ship is stranded, a notice names the key for **CALL SOS**. Open [Hull](../interface/hull/#call-sos) to read the rescue quote and call SOS.

A gold objective marker in the world shows the target and range. In view, the label settles to a gold diamond with the range after 4 seconds. On a path, a small empty diamond marks the target after the current one. The full label returns when its text changes or when the target comes back into view after at least 1 second away. An off-screen objective keeps its full label and points toward the target from the edge.

## The Tab interface

Press <kbd>Tab</kbd> or click the right stick to open the [Interface](../interface/#opening-and-closing). In the interface, click a tab directly or press <kbd>←</kbd> or <kbd>→</kbd> to go to the previous or next tab. Gamepad <kbd>Y</kbd> goes to the next tab. Press <kbd>Tab</kbd> again or click **Close** to return to flight. <kbd>Esc</kbd> or gamepad **Start** first backs out of an open subview or confirmation.

**Settings > Interface > World in Tab** determines whether game time runs while the interface is open. If your ship is hit or an incoming torpedo is detected, a warning strip can appear over the interface. Press <kbd>;</kbd> to open the [Command Console](../commands/).

## Floating HUD layout

<!-- crates/nova_hud/src/{screen_indicator,edge_indicators,hud_keep_out,anchored_chip}.rs. -->

Tracked targets and incoming hostile torpedoes can show arrows at the edge when they leave the camera view. Waypoint and objective chips also clamp to the edge. For a tracked target with an objective chip, that chip takes the place of the edge arrow. Local indicators such as team triangles hide once their target leaves the screen.

Floating indicators that use clearance can shift away from fixed panels and other markers to keep their labels readable.
