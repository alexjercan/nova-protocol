# The Ship Editor

<!-- Shortcuts and stats: ../wiki/keybinds.md, "Mod Editor controls". Turn rate:
     ../wiki/sections/controller.md. -->

The **Ship Editor** is the part of the [Mod Editor](../mod-editor/) where you
build ships for your mods. You build a ship from blocks called **sections**, and
each type of section has its own function.

This page explains how to open a ship, add sections to it, and test it. To
change your own ship during a New Game, dock at a station and open **Hull**. See
[Hull and Ship](../../wiki/how-to-play/hull-and-ship/).

## Open a ship in the Ship Editor

1. Select **Sandbox** in the main menu. This opens the Mod Hub, which lists your
   mods.
2. Open a mod, or select **New** to create one from a template.
3. Double-click a ship in the scene or in the **Assets** tab.

The Ship Editor shows only the ship you opened. To return to the scenario, press
<kbd>Esc</kbd> or select the **Back to** button in the top bar.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-ship.png</span>
        <span class="figure__placeholder-note">The Ship editor with the parts gallery open.</span>
    </div>
    <figcaption class="figure__caption">The Ship Editor with the parts gallery open.</figcaption>
</div>

## Move the camera

- Hold the right mouse button and move the mouse to rotate the camera around the
  ship.
- Hold <kbd>Shift</kbd> and the middle mouse button, then move the mouse to pan
  the camera.
- Scroll the mouse wheel to zoom in or out.
- Press <kbd>F</kbd> to center the camera on the selected section.

## Add a section

1. Select **Parts** in the top bar, or press <kbd>Tab</kbd>, to open the parts
   gallery.
2. Select a section and move it over your ship. The section snaps to the nearest
   free side.
3. Press <kbd>R</kbd> to rotate the section. Press <kbd>F</kbd> to attach it by a
   different side.
4. Click to place the section.

To move a section that is already on the ship, point at it and press
<kbd>Q</kbd> to pick it up. To delete a section, select it and press
<kbd>Del</kbd>.

<p class="guide-tip">Press <kbd>Ctrl</kbd>+<kbd>Z</kbd> to undo an edit.</p>

## Change the key of a section

The editor assigns a key to each new turret and thruster automatically. To change
the key, select the section, open the **Ship** menu, select **Rebind Key**, and
press the new key.

If you want to fire two turrets separately, give each turret its own key.

## Choose the sections your ship needs

A ship needs a flight computer and at least one thruster to fly. The other
sections depend on what you want the ship to do.

| Section | Function |
| --- | --- |
| [Flight computer](../../wiki/sections/controller/) | Controls the ship. You cannot fly a ship without a flight computer. |
| [Thruster](../../wiki/sections/thruster/) | Accelerates the ship. |
| [Docking port](../../wiki/sections/docking/) | Connects your ship to a station or another ship. Leave the space in front of it clear. |
| [Cargo intake](../../wiki/sections/cargo-intake/) | Collects canisters. Leave the space in front of it clear. |
| [Turret](../../wiki/sections/turret/) | Fires at targets. Place turrets above and below the hull to cover both sides. |
| [Railgun](../../wiki/sections/railgun/) | Fires at long range. Mount it facing forward because it cannot turn. |

<p class="guide-tip">Place a second flight computer inside the hull as a spare. You can still fly if the first one is destroyed.</p>

## Mass, ship length, and turn speed

Every section adds mass, and your thrusters must move all of it. If you add more
thrusters, the ship accelerates faster. Each thruster also adds mass, so each
extra thruster helps a little less than the one before.

Long ships turn slowly. To make a ship turn faster, make it shorter. On most
ships, a second flight computer does not increase the turn speed.

You can place thrusters on only one side of the ship. The flight computer keeps
the ship flying straight, but the ship has less thrust.

The **Hierarchy** panel shows the **Turn**, **Mass**, **Thrust**, **Integrity**,
and **Parts** of your ship while you build. The line below these stats shows what
limits the turn speed. See
[Ship stats](../../wiki/keybinds/#the-build-readout) for each value.

## Add armor plates with Ship Skin

Open the **Ship** tab at the bottom of the screen and turn on **Ship Skin** to
cover your sections with armor plates. The plates absorb some weapon damage, but
they also add mass.

## Generate a ship

Select **Generate** in the **Ship** tab to create a complete ship. To get a
different ship, select **Reroll** and then select **Generate** again. See
[Generate a ship](../../wiki/keybinds/#generate-a-hull) for all options.

<p class="guide-tip"><strong>Generate</strong> replaces all sections of the ship that is open in the editor.</p>

## Test your ship

1. Select the **Back to** button in the top bar to return to the scenario. You
   cannot select **Play** while a ship is open in the Ship Editor.
2. Select **Play** to start the scenario and fly your ship. Test how it
   accelerates, brakes, and turns.
3. Press <kbd>F1</kbd> to return to the editor. To change the ship, double-click
   it again.

You fly the ship that has its **Driver** set to **Player** in the **Inspector**.
If you want to test a different ship in the scenario, change its **Driver** to
**Player** first.

If your ship has an error, such as two sections that overlap, the **Problems**
tab shows it. Click a row in the tab to select the section with the error.

## Next steps

- [The Mod Editor](../mod-editor/) describes every panel and the common
  shortcuts.
- [Editor keybinds](../../wiki/keybinds/#editor) lists all controls.
- [Ship sections](../../wiki/sections/) explains each section in detail.
- [Ships for mods](../ships/) explains how to write a ship in a mod file.
