# Map

<a id="the-map"></a>
## Local view

<!-- Contact kinds + codes: crates/nova_interface/src/map/contacts.rs
     (`MapContactKind`, `code_prefix`). Detail panel: map/detail.rs
     (`update_map_detail`); its picture: map/picture.rs
     (`film_map_pick`, `picture_body`); its foot and the viewport
     overlays: map/app.rs (`spawn_map_panel`, `spawn_map_overlays`). Blips,
     legend, selection, GOTO and its refusals:
     crates/nova_interface/src/map/scene.rs (`spawn_blip`, `refresh_map_legend`,
     `map_input`, `update_map_panel`, `on_map_goto_button`). Route and GOTO
     tag: scene.rs `project_map_route`. Key hints: crates/nova_interface/src/pane.rs
     (`spawn_map_hints`, `refresh_pane_input_hints`). Icons:
     crates/nova_interface/src/icons.rs. Keys: crates/nova_hud/src/interface_bindings.rs.
     Sectors view: crates/nova_interface/src/map/chart.rs; what feeds the
     chart: crates/nova_world_base/src/chart.rs
     (`Chart` in nova_gameplay). -->

The **Local** Map is a 3D chart of nearby space with distance rings and contact icons: a chevron for a ship, a rock icon for an asteroid, a ringed disc for a planet, and a diamond for an objective, colored by relation. Click a contact or cycle in Local view with <kbd>[</kbd> / <kbd>]</kbd> to see its code, name, and **Distance** in the detail panel. Names match the [target viewfinder](../../hud/#target-viewfinder) (such as `Ice asteroid` or a planet's name). A ship, station, asteroid, or planet with a gold objective chip turns gold while keeping its icon and name. A body targeted by an accepted job shows its job code (such as `JOB-1`), a station keeps its `STN-1` code, and a scenario objective uses `OBJ-1`.

The selected contact has a bright frame and always shows its label. Top left holds the **Local** / **Sectors** switch; top right holds **Reframe** (and the layer stepper in Sectors); bottom left shows the icon legend; bottom right shows the current control hints. The detail panel footer shows the active GOTO destination above **Stop** and **Go to**.

In a small window or with a large UI scale, the detail panel moves below the view and shows only while something is selected or a GOTO is active. It then shows no picture, and the legend and control hints hide while it is open. In the smallest windows, the legend and hints always hide.

| Label | Contact |
| --- | --- |
| `SELF` | Your own ship. |
| `ALLY-1` | An allied ship. |
| `ENEMY-1` | An enemy ship, in the danger color. |
| `OBJ-1` | A scenario objective in gold (marked ship, asteroid, planet, or nav point). Marked stations keep their `STN-1` code. |
| `STN-1` | A station you have discovered. |
| `JOB-1` | The target of an accepted job. |
| `NEU-1` | A neutral ship. |
| `PLN-1` | A planet, in violet. |
| `AST-1` | An asteroid. Its code appears only while selected. |

## Map controls

The table lists the default controls. Drag with the right mouse button to orbit in either view. Scroll over the Map to zoom or over the detail panel to scroll its contents.

| Key | Gamepad | Action |
| --- | --- | --- |
| <kbd>W</kbd> / <kbd>S</kbd> | Right / left trigger | Pan forward or back. |
| <kbd>A</kbd> / <kbd>D</kbd> | <kbd>X</kbd> / <kbd>B</kbd> | Pan left or right. |
| <kbd>Q</kbd> / <kbd>E</kbd>, <kbd>R</kbd> / <kbd>F</kbd> | D-pad | Turn left or right, or tilt up or down. |
| <kbd>[</kbd> / <kbd>]</kbd> | Left / right bumper | Select the previous or next contact in Local view. |
| <kbd>G</kbd>, or click **Go to** | <kbd>A</kbd> | Start GOTO autopilot toward the selected contact and set a travel lock on it. |
| <kbd>T</kbd>, or click **Reframe** | left stick click | Clear the selection and center your ship or station at the default zoom (in Sectors, centers your sector). |
| <kbd>C</kbd>, or click **Local** / **Sectors** | - | Switch between Local and Sectors views. |
| <kbd>Z</kbd> / <kbd>X</kbd>, or click **-** / **+** | - | In Sectors view only, step the focused Y layer down or up by one. |

## Sectors view

In a generated world, **Sectors** displays one Y layer of your chart in the same 3D orbit camera. Use <kbd>Z</kbd> / <kbd>X</kbd> or **-** / **+** beside the layer readout to step one Y layer at a time. Changing layers clears the selection. In a bounded world, the stepper stops at the first and last layers. **Reframe** returns to your ship's layer. Visited sectors are filled by primary content: **Planets** (violet) for two or more planets, **Asteroids** for asteroid belts or rocks, or **Sparse** otherwise. Unvisited sectors show dim outlines.

Charted stations appear in their sectors with discovery codes (`STN-1`), colored by relation: blue for Ally, grey for Neutral or dead, red for Enemy (with a red frame), and cyan for owned stations. Wrecks are not drawn in Sectors. A single diamond marks any sector with one or more accepted jobs (placed in the target's sector, or the posting station's sector for procurements, until hand-in). The chart shows job markers after you accept the job. The legends explain the marker and cell colors. The view and layer controls change which contacts and sectors you see. Click a sector, station, or job mark to select and center it without changing zoom or angle; click the selected label again to deselect, or press **Reframe** to reset. Scenarios with only a few sectors draw only those sectors, and single-layer worlds hide the layer stepper. Void scenarios have no Sectors view.

## Map details

The detail panel shows the contact's icon, name, and code, followed by a snapshot from your side of the ship, station, asteroid, or planet (sectors, beacons, and unloaded stations show an icon instead). Generated ships and stations are named `Faction / Ship` or `Faction / Station`, while owned stations, renamed ships, and encounter ships show their own names. Loaded ships and stations show **Status** (`Live` or `Wreck`), **Distance**, and **Closing** or **Opening** speed (zero reads **Closing** `+0.0 m/s`). Unloaded stations show **Distance** only (Local measures to the station; Sectors measures to the sector center). Your own ship reads `SELF` at `0 m`.

A selected sector shows its coordinates, terrain category (or `Not visited`), **Distance**, a **Stations** table of charted stations in discovery order (click a row to select that station), and a **Jobs** table of accepted jobs in that sector. A job target shows its job block (code, type tag, `Assigned` or `Done`, title, **Reward**, and **Hand in at**). Leaving Map or closing the interface clears the selection. With nothing selected, only the navigation footer appears; see [Jobs](../jobs/) and [Factions](../factions/) for lists of jobs and civilizations.

## Start and stop GOTO

In **Local**, selecting a contact centers the Map on it so the view follows it; press <kbd>T</kbd> to recenter on your ship. Press <kbd>G</kbd> or **Go to** to engage autopilot and set a travel lock. The ship continues flying after you close the interface. **Go to** is unavailable for your own ship or the hull you are docked to. Pressing <kbd>G</kbd> or **Go to** on your current destination, or clicking **Stop**, cancels GOTO (including when the target is lost and the panel reads `GOTO LOST`). Cancelling clears the travel lock only if it points to the GOTO target. Targets beyond sensor range lose the travel lock temporarily and reacquire it once back in [line of sight](../../targeting-radar/#line-of-sight).

While GOTO is active, **Local** draws the [predicted path](../../hud/#flight-readouts) (ending at the predicted intercept for moving targets) and tags the destination with `GOTO`. Targets not listed on the Map (such as scenario beacons) still draw a path and show name and range in the footer. Changing selection does not change the active GOTO. Arrival or cancellation clears the path and tag; on arrival, the travel lock stays active for **DOCK**. Saves preserve GOTO, chart GOTO targets, and the travel lock.

In **Sectors**, select a station, sector, or job mark and press <kbd>G</kbd> or **Go to** to travel across sectors. Unloaded stations fly to their last known position and switch to a station GOTO with travel lock once loaded. Sector and job marks fly to the sector center (stopping outside if the center is inside an asteroid/planet, or ending if it is inside a station when that station loads). The predicted path appears in Local and on the HUD once ready. Invalid GOTO targets play an error sound and leave the current order unchanged.

While docked without the [helm](../../sections/docking/#what-the-clamp-holds) (or when the pair cannot be measured), a Map GOTO waits until you undock with <kbd>D</kbd> (cancel with <kbd>G</kbd>, <kbd>Z</kbd>, or **Stop**). While holding the helm, GOTO flies the docked pair immediately. You cannot set GOTO to the ship or station you are docked with.
