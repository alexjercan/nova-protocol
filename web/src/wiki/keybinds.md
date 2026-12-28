# Keybinds

This page lists all default keyboard, mouse, and gamepad controls. New players should start with [Basic Flight](../how-to-play/basic-flight/), which teaches them step by step.

You can rebind these controls in **Settings > Controls** from the main menu or pause menu, with separate columns for keyboard and gamepad. If a key is already used by another action in the same group, the game refuses it and highlights the conflicting binding in red. Select **Reset Defaults** to restore all default bindings. The **MOUSE** group holds the three mouse sensitivity sliders; see [Settings](../settings/#mouse).

Thrust is analog on a gamepad and on/off on a keyboard. An autopilot command flies the ship until it finishes. To cancel it immediately, press **CANCEL**, fire a thruster, press a bound thruster key, enter RCS, or press the active autopilot key again. Mouse movement only moves the camera during autopilot, except that a scroll step or deliberate mouse move while holding <kbd>Shift</kbd> also cancels **MATCH**.

<kbd>Q</kbd> and <kbd>E</kbd> are the default roll keys. If an older saved control setting assigned either key to another action, that action returns to its default key on load. Check **Settings > Controls** to rebind it to a free key.

A dash means the action has no binding on that device.

## Flight

<table class="controls controls--split">
    <thead>
        <tr>
            <th>Action</th>
            <th>Keyboard &amp; mouse</th>
            <th>Gamepad</th>
        </tr>
    </thead>
    <tbody>
        <tr>
            <td>Main thruster burn</td>
            <td><kbd>W</kbd> / <kbd>Space</kbd></td>
            <td>
                <span
                    class="pf pf-shoulder-right"
                    role="img"
                    aria-label="Right bumper"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Roll the ship left / right</td>
            <td><kbd>Q</kbd> / <kbd>E</kbd> (hold)</td>
            <td>unbound</td>
        </tr>
        <tr>
            <td>GOTO - fly to the current travel lock</td>
            <td><kbd>G</kbd></td>
            <td>
                <span
                    class="pf pf-face-north"
                    role="img"
                    aria-label="North face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>ORBIT - enter orbit around a gravity well</td>
            <td><kbd>O</kbd></td>
            <td>
                <span
                    class="pf pf-face-south"
                    role="img"
                    aria-label="South face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>STOP - brake to zero speed</td>
            <td><kbd>X</kbd></td>
            <td>
                <span
                    class="pf pf-face-east"
                    role="img"
                    aria-label="East face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>MATCH - match the velocity of the travel lock target with RCS</td>
            <td><kbd>Shift</kbd> (hold) + <kbd>X</kbd></td>
            <td>
                <span
                    class="pf pf-stick-left-click"
                    role="img"
                    aria-label="Left stick click"
                ></span>
                (hold) +
                <span
                    class="pf pf-face-east"
                    role="img"
                    aria-label="East face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>CANCEL autopilot (resume manual)</td>
            <td><kbd>Z</kbd></td>
            <td>
                <span
                    class="pf pf-face-west"
                    role="img"
                    aria-label="West face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>RCS - move the ship without turning it (some scenarios disable RCS)</td>
            <td>
                <kbd>Shift</kbd> (hold) +
                <span
                    class="pf pf-mouse-device"
                    role="img"
                    aria-label="Mouse motion"
                ></span>
                /
                <span
                    class="pf pf-mouse-scroll"
                    role="img"
                    aria-label="Scroll wheel"
                ></span>
            </td>
            <td>
                <span
                    class="pf pf-stick-left-click"
                    role="img"
                    aria-label="Left stick click"
                ></span>
                (hold) +
                <span
                    class="pf pf-stick-left"
                    role="img"
                    aria-label="Left stick"
                ></span>
            </td>
        </tr>
        <tr>
            <td>DOCK - dock with the locked ship or station; press again to undock</td>
            <td><kbd>D</kbd></td>
            <td>
                <span
                    class="pf pf-stick-left-click"
                    role="img"
                    aria-label="Left stick click"
                ></span>
                (hold) +
                <span
                    class="pf pf-face-north"
                    role="img"
                    aria-label="North face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>HELM - take control of a docked pair; press again to give it back</td>
            <td><kbd>H</kbd></td>
            <td>
                <span
                    class="pf pf-stick-left-click"
                    role="img"
                    aria-label="Left stick click"
                ></span>
                (hold) +
                <span
                    class="pf pf-face-south"
                    role="img"
                    aria-label="South face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Next message in the <a href="../hud/#comms-and-objectives">dialogue box</a>; hold it to skip a scene</td>
            <td><kbd>Enter</kbd></td>
            <td>
                <span
                    class="pf pf-dpad-down"
                    role="img"
                    aria-label="D-Pad down"
                ></span>
            </td>
        </tr>
    </tbody>
</table>

**DOCK** requires a working docking port on both ships. You can add a docking port to any ship in the Ship editor. When you dock with a living ship, the other ship keeps the helm until you press <kbd>H</kbd>. When you dock with a derelict or neutralized ship or station, you receive the helm immediately. A living station keeps the helm and refuses <kbd>H</kbd>. Press <kbd>D</kbd> again to undock. See [Docking port](../sections/docking/).

You can rebind **Dock** and **Helm** in **Settings > Controls > FLIGHT**. Their defaults are <kbd>D</kbd> and <kbd>H</kbd>.

On a gamepad, hold the RCS button (left stick click) and press the GOTO button for **DOCK** or the ORBIT button for **HELM**. The keybind ribbon shows both inputs. These combinations follow your RCS, GOTO, and ORBIT bindings, so <kbd>Shift</kbd> + <kbd>G</kbd> and <kbd>Shift</kbd> + <kbd>O</kbd> do the same on a keyboard. The gamepad column of **Dock** and **Helm** in Settings stays empty until you assign a separate button.

Hold <kbd>Q</kbd> to roll left or <kbd>E</kbd> to roll right. The ship and camera roll at a quarter turn per second without using RCS. Holding both keys cancels roll. Roll is unavailable in Free Look, in combat mode, during RCS input, or while autopilot is active. You can rebind **Roll Left** and **Roll Right** in **Settings > Controls > FLIGHT**. They have no default gamepad button, and ship section bindings cannot use <kbd>Q</kbd> or <kbd>E</kbd>.

Each mining beam section has its own keybind. A ship's first mining beam defaults to <kbd>V</kbd> and the gamepad right trigger; a second beam defaults to <kbd>B</kbd> with no gamepad button. The right trigger also fires weapons in combat mode or while you hold a combat lock. To mine ore, point the emitter at an asteroid within 100 m and hold its key—no target lock is needed. Release the key to retract the beam. Rebind each beam in the [Hull pane](../interface/hull/#rebinding-a-section). See [Mining beam](../sections/mining-beam/).

Use RCS for precise translation during docking. Every ship has RCS unless a scenario disables it, in which case the RCS chip stays dark (Basic Training enables it during the docking step). See [Flight & autopilot](../flight-autopilot/#rcs-fine-docking-thrusters).

## Targeting and camera

<table class="controls controls--split">
    <thead>
        <tr>
            <th>Action</th>
            <th>Keyboard &amp; mouse</th>
            <th>Gamepad</th>
        </tr>
    </thead>
    <tbody>
        <tr>
            <td>Aim / look</td>
            <td>
                <span
                    class="pf pf-mouse-device"
                    role="img"
                    aria-label="Mouse motion"
                ></span>
            </td>
            <td>
                <span
                    class="pf pf-stick-right"
                    role="img"
                    aria-label="Right stick"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Free look</td>
            <td><kbd>Alt</kbd> (hold)</td>
            <td>
                <span
                    class="pf pf-shoulder-left"
                    role="img"
                    aria-label="Left bumper"
                ></span>
                (hold)
            </td>
        </tr>
        <tr>
            <td>Raise Weapons (combat mode)</td>
            <td>
                <span
                    class="pf pf-mouse-2"
                    role="img"
                    aria-label="Right mouse button"
                ></span>
                (hold)
            </td>
            <td>
                <span
                    class="pf pf-trigger-left"
                    role="img"
                    aria-label="Left trigger"
                ></span>
                (hold)
            </td>
        </tr>
        <tr>
            <td>Radar lock (hold with the target at the screen center)</td>
            <td><kbd>Ctrl</kbd> (hold)</td>
            <td>
                <span
                    class="pf pf-dpad-up"
                    role="img"
                    aria-label="D-Pad up"
                ></span>
                (hold)
            </td>
        </tr>
        <tr>
            <td>Clear lock (first the combat lock, then the travel lock)</td>
            <td><kbd>Ctrl</kbd> (tap)</td>
            <td>
                <span
                    class="pf pf-dpad-up"
                    role="img"
                    aria-label="D-Pad up"
                ></span>
                (tap)
            </td>
        </tr>
        <tr>
            <td>Select a section of the locked ship (cycle fine-lock)</td>
            <td>
                <kbd>[</kbd> <kbd>]</kbd> / in combat mode +
                <span
                    class="pf pf-mouse-scroll"
                    role="img"
                    aria-label="Scroll wheel"
                ></span>
            </td>
            <td>
                <span
                    class="pf pf-dpad-left"
                    role="img"
                    aria-label="D-Pad left"
                ></span>
                <span
                    class="pf pf-dpad-right"
                    role="img"
                    aria-label="D-Pad right"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Zoom the chase camera (up = closer)</td>
            <td>
                <span
                    class="pf pf-mouse-scroll"
                    role="img"
                    aria-label="Scroll wheel"
                ></span>
            </td>
            <td>-</td>
        </tr>
    </tbody>
</table>

## Weapons

<table class="controls controls--split">
    <thead>
        <tr>
            <th>Action</th>
            <th>Keyboard &amp; mouse</th>
            <th>Gamepad</th>
        </tr>
    </thead>
    <tbody>
        <tr>
            <td>Fire turrets</td>
            <td>
                <span
                    class="pf pf-mouse-1"
                    role="img"
                    aria-label="Left mouse button"
                ></span>
                (default)
            </td>
            <td>
                <span
                    class="pf pf-trigger-right"
                    role="img"
                    aria-label="Right trigger"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Launch torpedo</td>
            <td><kbd>F</kbd> (default)</td>
            <td>
                <span
                    class="pf pf-shoulder-left"
                    role="img"
                    aria-label="Left bumper"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Fire railgun</td>
            <td><kbd>R</kbd> (default)</td>
            <td>
                <span
                    class="pf pf-select"
                    role="img"
                    aria-label="Select button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Mine ore with a mining beam (hold)</td>
            <td><kbd>V</kbd> (default)</td>
            <td>
                <span
                    class="pf pf-trigger-right"
                    role="img"
                    aria-label="Right trigger"
                ></span>
            </td>
        </tr>
    </tbody>
</table>

Each weapon and thruster receives a default keybind when placed or generated: thrusters use <kbd>Space</kbd>, PDC turrets use the left mouse button, torpedo bays use <kbd>F</kbd>, a [railgun](../sections/railgun/) uses <kbd>R</kbd>, and a [mining beam](../sections/mining-beam/) uses <kbd>V</kbd>. Tap the railgun key to start its charge. A torpedo launches only while you hold a red combat lock.

On a gamepad, the left bumper launches torpedoes and Select fires the railgun in combat mode or while you hold a combat lock. At other times, those same buttons operate Free Look and the HUD toggle. On a keyboard, <kbd>Alt</kbd> and <kbd>`</kbd> always work. Ships from older saves keep their existing bindings; rebind them in the [Hull pane](../interface/hull/#rebinding-a-section).

You can change the binding of any weapon or thruster in the Ship editor or the Hull pane.

## Interface

<table class="controls controls--split">
    <thead>
        <tr>
            <th>Action</th>
            <th>Keyboard &amp; mouse</th>
            <th>Gamepad</th>
        </tr>
    </thead>
    <tbody>
        <tr>
            <td>Cycle HUD (On / Cinematic)</td>
            <td><kbd>`</kbd> (grave / tilde)</td>
            <td>
                <span
                    class="pf pf-select"
                    role="img"
                    aria-label="Select button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>
                <a href="../interface/">Interface</a> (frees the cursor; game time continues unless changed in Settings; <kbd>Esc</kbd> also closes it)
            </td>
            <td><kbd>Tab</kbd></td>
            <td>
                <span
                    class="pf pf-stick-right-click"
                    role="img"
                    aria-label="Right stick click"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Next visible pane (Map / Hull / Inventory / Jobs / Ships / Stations / Production / Research / Factions / Comms in generated worlds)</td>
            <td><kbd>→</kbd></td>
            <td>
                <span
                    class="pf pf-face-north"
                    role="img"
                    aria-label="North face button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Previous visible pane</td>
            <td><kbd>←</kbd></td>
            <td>-</td>
        </tr>
        <tr>
            <td>
                <a href="../commands/">Command console</a> (commands, settings, flight log, and cheats; also opens in the menus and interface)
            </td>
            <td><kbd>;</kbd></td>
            <td>-</td>
        </tr>
        <tr>
            <td>Pause menu</td>
            <td><kbd>Esc</kbd></td>
            <td>
                <span
                    class="pf pf-start"
                    role="img"
                    aria-label="Start button"
                ></span>
            </td>
        </tr>
        <tr>
            <td>Back to editor (editor only)</td>
            <td><kbd>F1</kbd></td>
            <td>
                <span
                    class="pf pf-stick-left-click"
                    role="img"
                    aria-label="Left stick click"
                ></span>
            </td>
        </tr>
    </tbody>
</table>

<a id="editor"></a>
## Mod Editor controls

The Mod Editor uses mouse and keyboard controls and has no gamepad bindings. The menus on the top bar (**File**, **Edit**, **View**, **Add**, **Ship**) show each command's shortcut beside it. The key legend along the bottom shows the controls for your current action and what <kbd>Esc</kbd> does next. Select **View > Key Legend** to hide it.

<a id="the-panels"></a>
### Editor panels

The panels stay in fixed positions. Use **View** or <kbd>Ctrl</kbd>+<kbd>1</kbd>, <kbd>Ctrl</kbd>+<kbd>2</kbd>, and <kbd>Ctrl</kbd>+<kbd>3</kbd> to show or hide the Hierarchy, Inspector, and bottom strip.

- **Top bar**: menus, view switch, the four tools, **Axes**, **Snap**, **Undo**, **Redo**, and **Play** (in the Ship editor, **Parts** and **Back to {name}** replace the tools, **Axes**, and **Snap**). Hold <kbd>Ctrl</kbd> to snap while **Snap** is off, or to move freely while it is on. Unavailable commands appear grey, and hovering shows the reason.
- **View switch**: switches between views of the open document. A scenario has **Scene** and **Events**, a ship has **Ship**, a section has **Section**, and all other asset kinds have **Form**. Switching views does not add an undo step.
- **Hierarchy** (left, in Scene): the tree of objects in the document. Use the filter box to find rows, <kbd>Ctrl</kbd>+click and <kbd>Shift</kbd>+click to select multiple rows, and right-click for **Rename**, **Duplicate**, **Delete**, **Frame**, and child creation commands.
- **Inspector** (right, in Scene): the fields of the selected object, with its kind, name, ID, and validity status at the top. Click group headings to collapse them. In Form view, the form fills the main area. For UI themes, click any color swatch to open the color picker.
- **Events**: a block palette and canvas. The palette groups blocks into Events, Conditions, Actions, Flow, and Values and logic. Every script starts with an Events block. Enter values on a block or click `...` to open a pop-up with all fields. Right-click the canvas for **Paste** and **Clean Up** (arranges scripts in one column), or right-click a block for **Duplicate** and **Delete**. The Hierarchy, Inspector, four tools, **Axes**, and **Snap** are hidden in Events.
- **Bottom strip**: four tabs; drag its top edge to resize.
  - **Assets** lists the mod's items and files as tiles sorted by kind. Double-click or press <kbd>Enter</kbd> to open an item, view an image/mesh, or play a sound. Right-click a tile for commands, or right-click empty space for **New Asset** and **Import File**. Select **+** to add a blank item (for a new section, choose its kind first). Drag a ship design onto the stage or right-click it and choose **Place in Scenario**. Files with a dotted mark are excluded from the package.
  - **Problems** lists live lint errors that would block **Play**; click a row to select the node.
  - **Ship** appears in the Ship editor and holds **Ship Skin**, styles, and **Generate**.
  - **Log** shows editor status messages and game warnings, with Clear, level filter, and text filter.
  - In **Log** and **Problems**, click to select a row, <kbd>Shift</kbd>+click to select a range, and select **Copy** to copy selected rows (or all visible rows if none are selected).

Move the Scene camera with orbit, pan, and zoom: right-drag orbits and the mouse wheel zooms. In a scenario, letter keys select tools instead of moving the camera. Right-click without dragging to open the stage menu (**Add**, **Paste**, and on a node **Frame** and **Delete**).

The **Add** menu lists what you can add to the open document: scenarios have Ship, Objects, Lights, and Markers; ships have Parts; sections have Mesh, Collider, and Socket. **Asset** is always available and creates a new item of any kind. Press <kbd>Shift</kbd>+<kbd>A</kbd> over the stage to open **Add** at the pointer so the new object spawns there. Hover or press <kbd>Right</kbd> to open a group, <kbd>Up</kbd>/<kbd>Down</kbd> to move, <kbd>Left</kbd> to close a group, <kbd>Enter</kbd> to add, <kbd>Esc</kbd> to close, or type to search all groups. Press <kbd>F</kbd> to frame the selection (or the whole scenario).

To open a ship in the Ship editor, double-click it in Hierarchy or Assets, or select it and press <kbd>Enter</kbd>. The Ship editor displays the ship alone at the origin; its scenario position and rotation belong to **Scene**. Opening a placed design opens the source design. Press <kbd>Esc</kbd> or **Back to {name}** to return to the previous document, camera, selection, and view. In the Ship editor, <kbd>Q</kbd>, <kbd>R</kbd>, and <kbd>F</kbd> control part placement, as in the game's Hull pane.

The editor warns if a part overlaps another part or blocks an exit, but you can still place it. **Play** launches the ship as built even if it cannot fly, while **Problems** and **Package** report overlapping or disconnected parts as errors.

**Play** tests your scenario in empty space after checking startup requirements. If the scenario has an error or uses blocks that require a generated world, **Play** stops with a message on the status line and keeps your document open.

Editor shortcuts pause while the parts gallery, a text field, a block pop-up, or a key rebind has focus. In the parts gallery, arrow keys select parts and <kbd>Esc</kbd> closes it. <kbd>Ctrl</kbd>+<kbd>Z</kbd> closes a block pop-up before undoing. <kbd>Ctrl</kbd>+<kbd>S</kbd> saves in all states except inside a text field or pending key rebind.

<table class="controls">
    <tr>
        <td>Orbit, pan, and zoom the camera</td>
        <td>
            right drag or <kbd>Alt</kbd>+left drag;
            <kbd>Shift</kbd>+middle drag; wheel or <kbd>Alt</kbd>+right drag
        </td>
    </tr>
    <tr>
        <td>Pick a tool: Select, Move, Turn, Scale (scenario only)</td>
        <td><kbd>Q</kbd> <kbd>W</kbd> <kbd>E</kbd> <kbd>R</kbd></td>
    </tr>
    <tr>
        <td>Swap the handles between world and local axes (scenario only)</td>
        <td><kbd>X</kbd></td>
    </tr>
    <tr>
        <td>Undo; redo</td>
        <td>
            <kbd>Ctrl</kbd>+<kbd>Z</kbd>; <kbd>Ctrl</kbd>+<kbd>Y</kbd> or
            <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>
        </td>
    </tr>
    <tr>
        <td>Copy; paste; duplicate</td>
        <td><kbd>Ctrl</kbd>+<kbd>C</kbd>; <kbd>Ctrl</kbd>+<kbd>V</kbd>; <kbd>Ctrl</kbd>+<kbd>D</kbd></td>
    </tr>
    <tr>
        <td>Over the Log or Problems: select all visible rows; copy selected rows as text</td>
        <td><kbd>Ctrl</kbd>+<kbd>A</kbd>; <kbd>Ctrl</kbd>+<kbd>C</kbd></td>
    </tr>
    <tr>
        <td>Select a node; open the ship in the Ship editor</td>
        <td>left click; double click or <kbd>Enter</kbd></td>
    </tr>
    <tr>
        <td>Move a ship or object on the horizontal plane (scenario only)</td>
        <td>drag its body</td>
    </tr>
    <tr>
        <td>Move or rotate the object along one axis</td>
        <td>drag an arrow; drag a ring</td>
    </tr>
    <tr>
        <td>Frame the selection</td>
        <td><kbd>F</kbd> &nbsp;(or <b>View &gt; Frame Selection</b>)</td>
    </tr>
    <tr>
        <td>Delete the selection</td>
        <td><kbd>Del</kbd> &nbsp;(or <b>Edit &gt; Delete</b>)</td>
    </tr>
    <tr>
        <td>Save the mod</td>
        <td><kbd>Ctrl</kbd>+<kbd>S</kbd> &nbsp;(or <b>File &gt; Save</b>)</td>
    </tr>
    <tr>
        <td>Open or close the parts gallery (Ship editor)</td>
        <td><kbd>Tab</kbd> &nbsp;(or <b>Ship &gt; Parts...</b>)</td>
    </tr>
    <tr>
        <td>Gallery: take the part under the pointer and place it</td>
        <td><kbd>Q</kbd></td>
    </tr>
    <tr>
        <td>Gallery: select / page / open the focused part</td>
        <td>arrow keys, <kbd>PgUp</kbd> <kbd>PgDn</kbd>, <kbd>Enter</kbd></td>
    </tr>
    <tr>
        <td>Gallery: search (typing needs focus in the field)</td>
        <td><kbd>/</kbd>, then type; <kbd>Enter</kbd> opens the top hit</td>
    </tr>
    <tr>
        <td>Gallery focus: turn and zoom the part</td>
        <td>drag, wheel</td>
    </tr>
    <tr>
        <td>Place the part you are holding</td>
        <td>left click on the ship</td>
    </tr>
    <tr>
        <td>Rotate the part; rotate it back</td>
        <td><kbd>R</kbd>; <kbd>Shift</kbd>+<kbd>R</kbd></td>
    </tr>
    <tr>
        <td>Attach the part by its next socket; by its previous socket</td>
        <td><kbd>F</kbd>; <kbd>Shift</kbd>+<kbd>F</kbd></td>
    </tr>
    <tr>
        <td>Pick up the part under the pointer (Ship editor)</td>
        <td><kbd>Q</kbd></td>
    </tr>
    <tr>
        <td>Bind a flight key to the selected part</td>
        <td>
            <b>Ship &gt; Rebind Key...</b> or the inspector's Key row, then
            press the key
        </td>
    </tr>
    <tr>
        <td>Go back to the previous document</td>
        <td><kbd>Bksp</kbd> &nbsp;(or <b>Back to {name}</b> on the bar)</td>
    </tr>
    <tr>
        <td>Open the selected asset tile in its view; view or play a file</td>
        <td>double click &nbsp;or&nbsp; <kbd>Enter</kbd></td>
    </tr>
    <tr>
        <td>Open the context menu of the stage, canvas, or tile</td>
        <td>right click without a drag</td>
    </tr>
    <tr>
        <td>Open the Add menu at the pointer over the stage</td>
        <td><kbd>Shift</kbd>+<kbd>A</kbd></td>
    </tr>
    <tr>
        <td>In a menu: move; open or close a group; add; close</td>
        <td><kbd>Up</kbd> <kbd>Down</kbd>; <kbd>Right</kbd> <kbd>Left</kbd>; <kbd>Enter</kbd>; <kbd>Esc</kbd> &nbsp;(type to search)</td>
    </tr>
    <tr>
        <td>Go back one step</td>
        <td><kbd>Esc</kbd></td>
    </tr>
</table>

Each press of <kbd>Esc</kbd> closes one active item in order: a text field, the parts gallery, or a pending key capture first; then a held block, row menu, block pop-up, top-bar menu, color picker (reverts the pick), or held part; then it returns to the previous document, and finally opens the pause menu. <kbd>Bksp</kbd> returns to the previous document immediately, except inside a text field where it deletes a character.

<a id="the-build-readout"></a>
### Ship stats: Turn, Mass, Thrust, Integrity

In the Ship editor, the Hierarchy shows five flight stats for the ship and updates them as you place parts:

| Line | What it shows |
| --- | --- |
| `Turn` | Maximum turn acceleration in `rad/s2`, or `no computer` if the ship has no controller |
| `Mass` | Total mass of all parts in tonnes (volume multiplied by density; most 1x1x1 parts weigh 1 t) |
| `Thrust` | Total thrust of all thrusters |
| `Integrity` | Total integrity of all sections |
| `Parts` | Number of sections on the ship |

An empty ship displays `no parts yet`. The editor calculates these stats from the current part positions and integrity using the same calculation as the game.

Below the stats, one line shows what limits `Turn` and how to raise it: **`torque-limited - fit another computer`** or **`structure-limited - shorten the hull`**. See [What limits the turn rate of a ship](../sections/controller/).

<a id="the-inspector"></a>
### Inspector panel

The Inspector and the Events block pop-up show the fields of the selected object. They open on the most common fields; select **View > All Fields** to show all fields. Read-only fields appear in grey.

To change a number, drag its label left or right, or click the box and type a value. Vector fields have a separate draggable label for each axis. The unit beside the box (`m`, `m/s`, `m/s2`, or `cells`) matches the value stored in the file.

Dragging stops at a field's minimum value, while typing a value below the minimum is rejected (for example, typing `-3` into a radius). If the pointer reaches the edge of the screen while dragging, it wraps to the opposite side so you can keep adjusting the value.

**Ship Skin**, in the **Ship** tab, previews the armor cladding generated over your ship's sections and updates live as you build (invalid placements stay bare). **Play** keeps your current Ship Skin toggle.

**Station**, a checkbox in a ship's Inspector, turns the hull into a station offering Rebuild, Refit, Trade, and Storage. A station requires a docking port and a controller, and cannot have thrusters. The **Station Check** row shows `ready` or the first error (hover to see all errors). **Play** refuses a station that fails this check, and the player ship cannot be a station. Set **Driver** to **AI** for a living station or **None** for a dead station.

<a id="generate-a-hull"></a>
### Generate a ship

Select **Generate** in the **Ship** tab to generate a complete hull that **replaces** all sections of the ship currently open in the Ship editor. Change the seed and generate again until you like the layout.

The tab has three controls:

- **Hull Seed** sets the number used to generate the ship. It starts random; select **Reroll** for a new number, or type a saved seed to reproduce a hull. Only whole positive numbers are accepted; invalid input shows `Enter an unsigned integer` and disables **Generate**.
- **HULL PLAN** shows the ship's derived main thruster and bow weapon. The largest selected thruster becomes the main engine (setting hull size) and the largest selected railgun becomes the bow weapon.
- **DRAW FROM** lists every section in the catalog, including modded sections. Only selected rows are used, and you can override which hull zone each section can occupy.

The editor generates the hull and runs content lint before placing it. If generation or lint fails, the status bar shows the error and the open ship stays unchanged. **Generate** requires an open ship (`open a ship to generate a hull into it`) and at least one selected section (`tick at least one section for the collapse to draw`).

Generation preserves the ship's current **Ship Skin** toggle and style. Generated sections behave like ordinary sections (selectable, movable, deletable) and arrive with their default flight keybinds so the ship can be flown right away. The status bar reports the seed and part count.

Button glyphs from [PromptFont](https://shinmera.com/promptfont/) by Yukari "Shinmera" Hafner (SIL Open Font License).
