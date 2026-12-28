# The Mod Editor

Select **Sandbox** on the main menu to open the Mod Hub. Use the Mod Editor to create and edit scenarios, sections, and other content in a mod. This page summarizes the panels and common controls; see the [full key list](../../wiki/keybinds/#editor) in the wiki for every shortcut. To learn how to build a ship, see [Ship Editor](../ship-editor/).

<a id="the-panels"></a>
## Mod Editor panels

Panels stay in fixed positions. Drag the top edge of the bottom strip to resize it. Use **View** to show or hide the Hierarchy, Inspector, and bottom strip.

Every close, remove, and delete button uses the same **x** icon. Hover it to see what it does; buttons that delete data (such as on a Hierarchy row) highlight red.

| Panel | Where | What it does |
| --- | --- | --- |
| Mod Hub | first screen | Lists your mods, newest first. **New** creates a mod from a template (<kbd>Up</kbd>/<kbd>Down</kbd> choose, <kbd>Enter</kbd> creates, <kbd>Esc</kbd> cancels), **Import** installs a zip, and right-clicking a row offers Open, Duplicate, and Delete. |
| Top bar | top | Contains **File**, **Edit**, **View**, **Add**, the view switch, editing tools, **Axes**, **Snap**, **Undo**, **Redo**, and **Play**. In the Ship editor, **Ship**, **Parts**, and **Back to {name}** replace the scenario tools so **Play** stays in place. Menus show only commands for the current document; disabled commands appear grey and show the reason on hover. |
| View switch | top bar | Switches between views of the open document: **Scene** and **Events** for scenarios, **Ship** for ships, **Section** for sections, and **Form** for all other asset kinds. Switching views does not add an undo step. |
| Hierarchy | left, in Scene | Lists the document's node tree. Hover or select a row to show its **x** button to delete the node (same as <kbd>Del</kbd>). |
| Scene | centre | Shows ships, objects, and transform handles. Right-click without dragging to open the Scene menu: **Add** (places at the clicked point), **Paste**, and **Frame** / **Delete** on the node under the pointer. |
| Add menu | top bar, <kbd>Shift</kbd>+<kbd>A</kbd> on Scene | Lists what you can add to the current document: scenarios offer Ship (New Ship and the mod's ship designs placed by reference), Objects, Lights, and Markers; ships offer Parts; sections offer Mesh, Collider, and Socket; every document offers Asset. Unavailable commands are hidden (for example, a section with a collider does not offer that shape again, and turrets or unsaved mods do not offer Mesh). Hover or press <kbd>Right</kbd> to open a group, or type to search all groups. |
| Inspector | right, in Scene | Shows the selected node's fields (in Form view, the open asset's form fills the main area). UI themes show a grid of palette swatches (dim labels are inherited); clicking a swatch opens the live color picker (one undo step; <kbd>Esc</kbd> cancels). List fields (**Stock**, **Scenarios**, fixtures, variants) provide **+ Add** and **x** per row; section assembly inputs live in their standalone [recipe](../sections/#build-recipe). Duplicates, unknown IDs, counts outside 1–9999, and invalid IDs (empty, containing `/`, or matching generated body IDs) are rejected. Sets use one toggle per name, and rotations use yaw, pitch, and roll in degrees. |
| Package | File menu | Desktop only. Shows version (**Patch**, **Minor**, **Major** bump buttons, one undo step each), output folder, file name, lint check, and included files (excluded files have a dotted mark). Errors block packaging and list in **Problems**. After packaging, shows path and size with **Copy Path** and **Open Folder**. Press <kbd>Esc</kbd> to close. |
| Mod Settings | File menu | Edits the manifest: name, description, author, version, icon, screenshots, and dependencies (**+ Add dependency** searches installed mods; cycles, missing mods, or still-used dependencies are rejected). Each change is one undo step. |
| Events | whole width | Edits scenario scripts as blocks beside a palette grouped into Events, Conditions, Actions, Flow, and Values. Use the left rail to filter by group, click headings to collapse them, or type to search. Drag a block to highlight valid slots; only Events blocks stand alone on the canvas. Edit values directly on blocks or click `...` for all fields. Right-click for **Paste**, **Clean Up** (aligns scripts in one column as one undo step), **Duplicate**, and **Delete**. Scene tools, Parts, Hierarchy, and Inspector are hidden here. |
| Assets | strip | Lists all mod items and files as tiles filtered by kind in the left column. Double-click or press <kbd>Enter</kbd> to open a tile in its view (ships created in a scenario appear under that scenario). Drag a ship design onto Scene or right-click and choose **Place in Scenario** to place a live reference. Right-click empty space or click **+** for **New Asset** and **Import File** (lessons are edited as files; stations are created by marking a ship as a station in a scenario). New sections prompt for a kind first (<kbd>Enter</kbd> creates, <kbd>Esc</kbd> cancels). **Problems** lists missing required fields that block Save, Play, and Package. |
| Assets files | strip | Shows previews for images and meshes and icons for other files. Double-click to preview an image/mesh or play a sound. Right-click for Reveal Path, Rename, Include in Package, Delete, and desktop-only Import File. Files outside the manifest have a dotted mark; Rename and Delete refuse files referenced by content. First Delete removes a file from the package (undoable); second Delete removes it from disk permanently. |
| Problems | strip | Shows live lint errors for what **Play** would load. Click a row to select its node. Copy rows like in **Log**; copied rows include their location such as `(at ship/section)`. |
| Ship | strip, in Ship editor | Controls **Ship Skin**, styles, and **Generate**. See [Ship Editor](../ship-editor/). |
| Log | strip | Shows status messages, warnings, and errors, newest first, with Clear, level filter, and text filter. Click to select, <kbd>Shift</kbd>+click for a range, <kbd>Ctrl</kbd>+<kbd>A</kbd> for all visible rows, and **Copy** / <kbd>Ctrl</kbd>+<kbd>C</kbd> to copy (or right-click **Copy line**). Clipboard is unavailable in the web build. |
| Parts gallery | over Scene, in Ship editor | Open with **Parts** or <kbd>Tab</kbd>. Select a part and click a free hull face to place it. |

<a id="the-keys"></a>
## Mod Editor keyboard and mouse shortcuts

| Key | Action |
| --- | --- |
| <kbd>Q</kbd> <kbd>W</kbd> <kbd>E</kbd> <kbd>R</kbd> | Select, Move, Turn, Scale (Scene only). |
| <kbd>X</kbd> | Switch transform handles between world and local axes (Scene only). |
| right drag, or <kbd>Alt</kbd> + left drag | Orbit the camera. |
| <kbd>Shift</kbd> + middle drag | Pan the camera. |
| wheel | Zoom the camera in or out. |
| double click, or <kbd>Enter</kbd> on Scene | Open the selected ship in the Ship editor. |
| <kbd>Q</kbd> | Ship editor: pick up the part under the pointer. |
| <kbd>R</kbd>, <kbd>Shift</kbd>+<kbd>R</kbd> | Ship editor: rotate the held part, or rotate it back. |
| <kbd>F</kbd>, <kbd>Shift</kbd>+<kbd>F</kbd> | Ship editor (part in hand): cycle mating sockets forward or back. |
| <kbd>F</kbd> | Frame the selection. |
| right click, no drag | Open the context menu for Scene, Events canvas, or the asset tile under the pointer. |
| <kbd>Shift</kbd>+<kbd>A</kbd> | Open the Add menu at the pointer over Scene. |
| <kbd>Up</kbd> <kbd>Down</kbd>, <kbd>Right</kbd> <kbd>Left</kbd>, <kbd>Enter</kbd>, <kbd>Esc</kbd> | In a menu: move, open/close group, add, close; type to search. |
| <kbd>Tab</kbd> | Open or close the parts gallery in the Ship editor. |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd>, <kbd>Ctrl</kbd>+<kbd>Y</kbd> | Undo, redo. |
| <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd>, <kbd>Ctrl</kbd>+<kbd>D</kbd> | Copy, paste, duplicate. |
| <kbd>Ctrl</kbd>+<kbd>A</kbd>, <kbd>Ctrl</kbd>+<kbd>C</kbd> over Log or Problems | Select all visible rows; copy selected rows as text. |
| <kbd>Del</kbd> | Delete the selection. |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | Save the mod. |
| <kbd>Enter</kbd> | Open the selected asset tile. |
| <kbd>Esc</kbd> | Cancel the current action (held block/part, block pop-up, or color picker), or return to the previous document. |
| <kbd>F1</kbd> | Return from Play to the editor. |

<a id="mods-written-by-hand"></a>
## Import hand-authored mods

Use **Import** in the Mod Hub to open a hand-authored mod in the editor. Saving preserves unmodified files byte for byte, and rewrites modified files from their content items (removing comments and original formatting).

The editor writes scenarios, ships, items, sections, recipes, research nodes, hull repairs, consumables, and cargo tables to `.nova` files using IDs in the form `<namespace>/<name>`. Ships created inside a scenario use `<scenario>__<node>` (such as `red_run/range__ship_1`), and the ship spawn sets the style. Section meshes, sounds, rigs, and ship presentations are written to the matching `.content.nova` file (`parts.nova` pairs with `parts.content.nova`). Inline stations are saved whole inside their scenario spawn with their hull and research. Campaigns, styles, lessons, UI themes, and music tracks are also written to `.content.nova` files.

The consumable form edits its `OnItemUsed` rule inside `world`, preserving world handler order and omitted arguments. To author scenario-local engine rules, edit the `.nova` file directly; the editor preserves scenarios with local engine rules as source instead of rewriting them from the event graph.

If a ship spawn contains data the editor cannot represent directly (such as custom stock, section patches, a custom spawn ID, or an external design), you can still move it in Scene while its Inspector reads `preserved as authored`; edit those fields in the source file.

Editor **Play** omits a scenario's generated `world` and any handler referencing the `bounds` area, while **Save** preserves them.
