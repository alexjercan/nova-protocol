# Create

<!-- Walkthrough: ./mod-editor.md and its sources. -->

You can create new ships, ship sections, items, and scenarios for Nova Protocol.
The in-game **Mod Editor** lets you build mods with the mouse, without writing
code.

The steps below use the **Mod Editor**. You can also write a mod as `.nova` text
files in any text editor or with an AI agent. The game loads both in the same
way. See [Editor or .nova?](editor-or-nova/) to compare the two workflows.

## 1. Open the Mod Hub

Select **Sandbox** in the main menu to open the Mod Hub. The Mod Hub lists your
mods with the newest mod first. Select **New** to create a mod from a template,
or **Import** to install a mod from a ZIP file. Right-click a mod to open,
duplicate, or delete it.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-hub.png</span>
        <span class="figure__placeholder-note">The Mod Hub with two mods in the list.</span>
    </div>
    <figcaption class="figure__caption">The Mod Hub lists every mod you create or import.</figcaption>
</div>

## 2. Learn the Mod Editor panels

The **Hierarchy** panel is on the left, the 3D scene view (called the stage) is
in the center, and the **Inspector** panel is on the right. The bottom strip
contains the **Assets**, **Problems**, **Ship**, and **Log** tabs. The top bar
contains the **File**, **Edit**, **View**, and **Add** menus, the view switch,
and the **Play** button.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-scene.png</span>
        <span class="figure__placeholder-note">A scenario on the Scene view, with the object tree, the inspector, and the assets panel around it.</span>
    </div>
    <figcaption class="figure__caption">The Mod Editor panels with a scenario open in Scene view.</figcaption>
</div>

## 3. Add ships and objects to a scenario

With the pointer over the stage, press <kbd>Shift</kbd>+<kbd>A</kbd> to open the
**Add** menu. Use this menu to add ships, objects, lights, and markers to the
scenario. Press <kbd>W</kbd> to move, <kbd>E</kbd> to rotate, or <kbd>R</kbd> to
scale the selected object. Enter exact values in the **Inspector**.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-add-menu.png</span>
        <span class="figure__placeholder-note">The Add menu open on the stage.</span>
    </div>
    <figcaption class="figure__caption">The Add menu places new objects at the mouse pointer.</figcaption>
</div>

## 4. Build a ship

Double-click a ship to open the **Ship editor**. Press <kbd>Tab</kbd> to open
the parts gallery. Select a section and click a free side of the ship to attach
it. Press <kbd>R</kbd> to rotate the section before placing it. Use the **Ship**
tab to set the ship skin or select **Generate** to replace the ship with a
generated hull. See [Ship Editor](ship-editor/) for the full steps.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-ship.png</span>
        <span class="figure__placeholder-note">The Ship editor with the parts gallery open.</span>
    </div>
    <figcaption class="figure__caption">The Ship editor with the parts gallery open.</figcaption>
</div>

## 5. Script a scenario in Events

Use the **Events** view to build a scenario script from blocks. Add an event
block first to choose when the script runs, then add condition blocks and action
blocks. Actions run when all conditions are true. The palette groups blocks into
five categories: Events, Conditions, Actions, Flow, and Values.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-events.png</span>
        <span class="figure__placeholder-note">A short block script: On Enter with a condition for the player ship, then Objective Complete and Outcome.</span>
    </div>
    <figcaption class="figure__caption">An On Enter script that completes the objective and ends the scenario when the player enters the zone.</figcaption>
</div>

## 6. Fix errors and play the scenario

The **Problems** tab lists errors in your mod while you work. Click a row to
select the object with the error. Press **Play** to test the scenario, and press
<kbd>F1</kbd> to return to the Mod Editor.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-problems.png</span>
        <span class="figure__placeholder-note">The Problems tab with two rows, and a red mark on the block with the error.</span>
    </div>
    <figcaption class="figure__caption">Click a row in the Problems tab to select the object with the error.</figcaption>
</div>

## 7. Save and package the mod

Press <kbd>Ctrl</kbd>+<kbd>S</kbd> to save the mod. Select **File > Package** to
check the mod, set its version, and export a ZIP file. **Package** and
**Import** are available only in the desktop version of the game.

<div class="figure">
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag">Image needed</span>
        <span class="figure__placeholder-name">assets/editor-package.png</span>
        <span class="figure__placeholder-note">The Package window with the version buttons and the file list.</span>
    </div>
    <figcaption class="figure__caption">The Package window shows the mod version and file list.</figcaption>
</div>

See [The Mod Editor](mod-editor/) for every panel and common shortcuts, and see
[Editor keybinds](../wiki/keybinds/#editor) for the full list of controls.

## Next steps

- [Create your first scenario](author-a-scenario/) shows how to write a
  shooting-range scenario in `.nova` using the Example Mod.
- [The .nova language](nova-language/) explains the complete `.nova` syntax with
  a full example file.
- [Publish a mod](publish-a-mod/) explains how to check, publish, and update a
  mod.
- [Modding reference](reference/) lists every content kind, event, filter, and
  action in alphabetical order.

## What can a mod contain?

- **Campaigns** group scenarios into an ordered story.
- **Scenarios** are playable levels scripted with events, filters, actions,
  objects, and variables.
- **Ship sections** are ship parts such as hulls, thrusters, controllers,
  turrets, torpedo bays, and railguns. A mod can add new sections or replace
  existing ones.
- **Ships** define reusable ship layouts that a scenario can spawn by ID.
- **Styles** change the appearance of ship cladding and exterior plates.
- **Lessons** add pages to the in-game Lessons menu.
- **Research nodes and packs** extend the research tree with new costs and
  unlocked recipes.
- **Resources** provide custom images, 3D models, sounds, thumbnails, and
  skyboxes.

See [Mod files](mod-files/) for the mod folder structure, bundle manifest, and
content files.

## Modding reference

Use these pages to look up content fields, base IDs, and asset paths:

- [The .nova language](nova-language/) - complete `.nova` syntax and a full
  example file.
- [Mod files](mod-files/) - mod folder structure, bundle manifest, resources,
  dependencies, and overlays.
- [Campaign files](campaigns/) - campaign fields and chapter order.
- [Scenario files](scenarios/) - scenario metadata and event handler structure.
- [Ship sections for mods](sections/) - all nine section kinds and their fields.
- [Ships for mods](ships/) - reusable ship designs spawned by ID.
- [Stations for mods](stations/) - station layouts, docking ports, cargo, market
  stock, and credits.
- [Start roles for mods](start-roles/) - New Game starting ship, credits, cargo,
  and goal.
- [Items, recipes & world rules](items-recipes-rules/) - item definitions,
  crafting recipes, hull repairs, and Open World event handlers.
- [Jobs & encounters](jobs-encounters/) - station job offers and Open World
  encounters.
- [Market pricing](prices/) - scarcity and `.nova` market pricing constants.
- [Research for mods](research/) - research nodes, pack costs, effects, and
  merged-tree linting.
- [Cargo tables](cargo/) - starting stock, credits, and scarcity targets for
  generated ships and stations.
- [Ship skin styles for mods](styles/) - appearance settings for exterior ship
  cladding.
- [Training lessons for mods](lessons/) - handbook lesson pages and linked
  practice scenarios.
- [Base content catalog](base-content/) - reusable base IDs and `dep://base/`
  asset paths.

For scenario scripting, see [Events](events/), [Filters](filters/),
[Actions](actions/), [Scenario objects](objects/), and
[Variables and expressions](expressions/).

## Add new events, actions, or section kinds

A mod can use only the events, filters, actions, object kinds, and section kinds
listed in the [modding reference](reference/). Adding a new kind requires a
change to the game code. See the [developer book](../dev/) for contributor
documentation.
