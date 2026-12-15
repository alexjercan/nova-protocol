# Interface

Every ship carries a second seat of control: the **interface**. Press <kbd>Tab</kbd> in flight and a full-screen panel opens over the frozen world with nine panes: **Map**, **Hull**, **Inventory**, **Jobs**, **Ships**, **Stations**, **Production**, **Research** and **Factions**. Ships lists and orders every ship you own or hire and, docked at a living station, its ships for hire. Stations runs the stations you own from anywhere and, docked, sells the station itself. Production runs every production slot of the stations you own. Research queues your research, which applies at every station you own. Factions lists every civilization you have met and sells a Ceasefire with an Enemy. Flight resumes the moment you close it. The open world shows every pane; a [scenario](#in-a-scenario) shows only the ones it uses.

<figure class="figure">
    <!-- Capture: assets/wiki-interface-map.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-interface-map.png</span
        >
        <span class="figure__placeholder-note"
            >The Map pane over a frozen skirmish: range rings,
            contact icons, the detail panel on a selected
            enemy, and the footer legend.</span
        >
    </div>
</figure>

## Opening and closing

<!-- Open + close: crates/nova_interface/src/pane.rs `toggle_interface`
     (needs a player ship; Unpaused -> Interface, Interface -> Unpaused; Tab is
     left alone under the command modal). Pane switch: `next_interface_pane`.
     Defaults: crates/nova_interface/src/bindings.rs `interface_bindings`
     (interface_toggle Tab / Right Thumb, interface_next_tab M / Y).
     Back-out owner (Escape, Start): crates/nova_interface/src/terminal/input.rs
     `close_surface_from_menu_keys`. First open shows Map, later opens the last
     pane: `InterfacePaneType` in pane.rs. -->

| You do | What happens |
| --- | --- |
| <kbd>Tab</kbd> (or click the right stick) | The interface opens on the Map pane, or on the pane you last used. It needs a live ship, and it does not open over the pause menu. |
| <kbd>Tab</kbd> again, or click **Close** in the card's head | Close it and return to flight. The **Close** button and the **Next** hint beside it show the keys or pad buttons you would press now. Under 1120 px wide the **Next** hint hides, so the tabs and the docked station's name keep their room. |
| <kbd>Esc</kbd> or gamepad Start | Back out one level: put away a held part, leave the Hull pane's Catalogue view for Sections, close the hull **Info**, cancel a Jobs confirm, or cancel an armed station or slot buy. With none of those open, close the interface. In a text field, <kbd>Esc</kbd> only leaves the field. |
| <kbd>M</kbd> (or gamepad <kbd>Y</kbd>) | Step to the next pane: Map, Hull, Inventory, Jobs, Ships, Stations, Production, Research, Factions, then Map again. While a text field has the caret, such as the Inventory quantity, <kbd>M</kbd> types instead. |
| Click **Map**, **Hull**, **Inventory**, **Jobs**, **Ships**, **Stations**, **Production**, **Research** or **Factions** | Switch to that pane. Every tab shows, docked or not. The lit tab names the open pane. |
| <kbd>;</kbd> | Open the [command shell](../commands/) over the pane. Close it and you are back on the same pane, with its camera and selection as you left them. |

After a Load, <kbd>Tab</kbd> opens the saved pane. The save records picks, filters, sorts, views and drafts for panes other than the Map. The Map currently opens on the Local view, framed on your ship, with nothing picked, and **Sectors** opens on your own layer. Losing the Map state across save, close, and Load is a known continuity defect.

### In a scenario

<!-- Owner: crates/nova_gameplay/src/interface_features.rs `InterfaceFeatures`,
     inserted by crates/nova_scenario/src/loader/lifecycle.rs `on_load_scenario`
     from `ScenarioWorldType::interface_features`. Tabs: pane.rs
     `InterfacePaneType::shown`; Sectors: pane.rs `sectors_shown`; Refit:
     hull/rebuild.rs `StationSite::partner`; Craft: inventory/items.rs
     `HeadView`. -->

The open world shows every pane and view. A scenario shows only the parts its author lists, from **Map**, **Hull**, **Inventory** and **Craft**; the tutorial and the chapters show Map, Hull and Inventory. A part the scenario leaves out is gone, not disabled: it has no tab, <kbd>M</kbd> skips it, and no **Open in** row, link or hint leads to it. With one tab the **Next** hint is gone. A scenario that shows nothing has no interface: <kbd>Tab</kbd> does nothing, and the flight hint and the objective list do not name it.

A scenario has no sectors, jobs, stations or civilizations, so its Map has no **Sectors** view. Its Hull pane keeps your ship's layout: you repair and rebind, and a station that rebuilds puts a lost section back in its own slot; no station refits it, so there is no **Catalogue** view, no part in hand and no **Delete**.

<details class="explain">
<summary>Show explanation</summary>

<!-- Freeze: crates/nova_menu/src/lib.rs OnEnter/OnExit(Interface) (clocks held,
     cursor freed); crates/nova_gameplay/src/freeze.rs `FreezeOwner::Interface`.
     HUD hides: crates/nova_hud/src/lib.rs. Chips marked read:
     crates/nova_hud/src/objective_stack.rs. -->

While the interface is open the game is frozen: the clocks stop, so combat, physics, AI and every projectile hold mid-frame, and a held trigger cannot fire into the frozen world. The mouse cursor is freed, so you can point, read and click at your own pace. It is a pause without a pause menu: <kbd>Esc</kbd> closes the interface instead of opening the menu.

Opening the interface hides the flight instruments behind it and marks every posted objective chip as read, including the **Take a job** chip of a new world, which this first open also completes. The standing list is the `objectives` command, and `log` prints the comms and objective history.

The interface and the command shell share one freeze. Opening `;` over a pane, and closing it again, never runs a frame of the world and never lets a key reach flight or the pane on the way.

</details>

## The map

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
     crates/nova_interface/src/icons.rs. Keys: crates/nova_interface/src/bindings.rs.
     Sectors view: crates/nova_interface/src/map/chart.rs; what feeds the
     chart: crates/nova_world_base/src/chart.rs
     (`Chart` in nova_gameplay). -->

The Map pane is a schematic 3D chart of local space: distance rings, a hub, and every contact as an icon - a chevron for a ship, a lump for an asteroid, a ringed disc for a planet, a diamond for an objective - tinted by what it is to you. Click one, or step through them with <kbd>[</kbd> / <kbd>]</kbd>, and the detail panel beside it gives its code and name, then its **Distance**. The name is the one the [target inset](../hud/#target-viewfinder) shows: a generated asteroid reads its kind, as `Ice asteroid`, and a planet its own name. A ship, station, rock or planet that wears a gold objective chip is one gold objective contact that keeps its own icon and name. A body that a job you hold sends you to, such as a recovery's wreck, reads the job's code on its blip, as `JOB-1`: the first such job you took. A station keeps its `STN-1` code. A scenario objective reads `OBJ-1`. At its foot, the panel names your live GOTO destination over **Stop** and **Go to**. An unselected contact has a faint frame; the selected one has a bright frame and always shows its label. The top-left of the view holds the **Local** / **Sectors** switch. The top-right holds **Reframe**, in the same place in every view and every scene, and in the Sectors view the layer stepper directly left of it; the bottom-left the legend of the icons in the view now; the bottom-right the hints for **Move**, **Turn**, **Tilt**, **Reframe**, **Go to**, the view switch, wheel zoom and right-drag orbit. The key hints follow your bindings.

| Label | Contact |
| --- | --- |
| `SELF` | Your own ship. |
| `ALLY-1` | A friendly ship. |
| `ENEMY-1` | An enemy ship, in the danger colour. |
| `OBJ-1` | An objective, in gold: a marked ship, rock or planet, or a nav point. A marked station keeps its `STN-1` code. |
| `NEU-1` | A ship on no side. |
| `PLN-1` | A planet, in violet. |
| `AST-1` | Terrain: an asteroid mass. Its code shows only while it is selected. |

| Key | Gamepad | Does |
| --- | --- | --- |
| <kbd>W</kbd> <kbd>A</kbd> <kbd>S</kbd> <kbd>D</kbd> | triggers, <kbd>X</kbd> and <kbd>B</kbd> | Move the view. |
| <kbd>Q</kbd> / <kbd>E</kbd>, <kbd>R</kbd> / <kbd>F</kbd> | D-pad | Turn and tilt: the view turns all the way round and tilts from straight below to straight overhead. Right-drag looks; the wheel zooms, and over the side panel scrolls it. |
| <kbd>[</kbd> / <kbd>]</kbd> | bumpers | Select the previous or next contact. |
| <kbd>G</kbd>, or click **Go to** | <kbd>A</kbd> | GOTO: engage the autopilot toward the selected contact and travel-lock it. |
| <kbd>T</kbd>, or click **Reframe** | left stick click | Reset the view: clear the selection and centre the ship or station you control at the opening zoom. In Sectors, centre its sector. |
| <kbd>C</kbd>, or click **Local** / **Sectors** | - | Switch between the Local view and the Sectors view. |
| <kbd>Z</kbd> / <kbd>X</kbd>, or click **-** / **+** | - | In the Sectors view only, step the focused sector layer down or up one Y cell. |

In a generated world, the Sectors view draws your chart at sector scale: a grid of sectors on the focused Y layer, in the same 3D view and orbit camera as Local. <kbd>Z</kbd> / <kbd>X</kbd>, or **-** / **+** beside `Layer 6`, step down or up one layer and clear a selection; the grid and unvisited outlines follow the focus. Clicking a find focuses its layer. **Reframe** returns to your ship's layer, or the nearest layer of the world. A sector you entered is a flat fill for what it mostly holds: **Planets**, in violet, when two or more planets of its own stand in it, else **Asteroids** for an asteroid field or rocks, else **Sparse**, a light wash, for any other sector: empty, derelicts only or one planet. A sector you never entered is a dim outline. The stations your sensors found stand in their sectors, each labelled with a code, `STN-1`, numbered in the order you found them. Wrecks are not drawn. A station reads in the tone of your relation with the civilization that keeps it: blue for Ally, grey for Neutral, red for Enemy. Your own station reads in your cyan, and a dead station reads Neutral. A station that refuses you docking because it is Enemy to you wears a red frame whatever its ports hold. A sector with jobs you hold shows one job mark, the same diamond for one job or many, with no count. The jobs under it are each job you hold, in the sector of the body it sends you to (the wreck, the hauler, the caller or the hull), or of the posting station for a procurement, until you hand it in. A job a station posts that you have not taken marks nothing. Click a sector or a station to select it, or a job mark to select its sector; the view centres on its sector, keeping your zoom and angle, the selected sector gets an accent outline and the selected label is lit, the job mark with its sector. Click the selected label again to clear the selection and keep the view, or press **Reframe** to clear it and centre your sector at the opening zoom. The legend names `Sparse`, `Asteroids`, `Planets` and `Not visited`, an Ally, Neutral and Enemy station, `Yours`, the job mark and you, whether or not the chart holds one. A scenario world of a few sectors draws only those sectors, framed at the centre when the view opens, and space past them is empty, with nothing to pick. With one layer it has no layer stepper. A scene with no generated world has no Sectors view: the switch, the layer stepper and the `C Sectors` hint are hidden, and <kbd>C</kbd> does nothing.

The detail panel is short, in both views. A pick reads a head (the icon the map draws it with, its name and, at the right end, its code; the icon's tone already says what it is to you), then a picture of it: a ship, station, asteroid or planet as the [target inset](../hud/#target-viewfinder) films it, from your side, at the moment you picked it. A sector, a beacon and a station in the Sectors view that is not in the loaded sectors show their icon in its place. A generated ship or station is named `Faction / Ship`, as `Halurmar / Scavenger`, or `Faction / Station`, and a ship a station job puts in the world reads its poster's faction; a station you own, a ship you renamed and an encounter's ship read their own name. A ship or station in the loaded sectors reads its **Status**, `Live` or `Wreck` ([neutralized](../ships/#taking-a-ship-apart) or derelict). Every pick in the loaded sectors, a wreck, a rock and a station too, reads its **Distance**, then **Closing** or **Opening** with its signed speed as the [lock lines](../hud/#target-viewfinder) read it, such as `+56.8 m/s`. A speed that reads zero, either way, reads **Closing** `+0.0 m/s`. A pick with no measured motion reads neither. A station you pick in the Sectors view, by its label or by its row in a sector, reads the same **Status** and **Closing** or **Opening** as its Local pick while it is in the loaded sectors. A station in the Sectors view that is not in the loaded sectors reads its **Distance** alone. Local measures a station's **Distance** to the station and Sectors to the centre of its sector. Your own ship reads `SELF` at `0 m`. A sector heads with its coordinates and what it mostly holds, `Planets`, `Asteroids` or `Sparse`, or `Not visited` for a sector you never entered, then reads its **Distance** and a **Jobs** table with one row per job you hold there: its type icon, its code and title, such as `JOB-1  Recover 3 Hull plate from Drifting spar`, and an `Assigned` or `Done` chip; **Map** on the [Jobs](#jobs) pane lights its row. A body that a job you hold sends you to reads its name in the head, with no code, and shows the job in a block under its **Distance**: **Job** with its code, its type tag, such as `SALVAGE`, and an `Assigned` or `Done` chip, then the job's title on its own line, then **Reward** and **Hand in at**. A station keeps its own head. A pick lasts until you leave the Map for another pane or close the interface, so a save keeps none.

A sector you picked also lists a **Stations** table above its **Jobs**: one row per station you charted there, in the order you found them, with its icon in the station's map tone, its code and the name you know for it, such as `STN-2  HOME`, or its code alone. A station you have not found and a ship never list, and a sector with no charted station has no **Stations** table. Click a row to select its station, as a click on its map label does: the panel shows the station's detail and nothing flies until you press **Go to**.

With nothing picked, the panel is empty above its foot, in either view. The jobs you hold and your start role's goal are on the [Jobs](#jobs) pane, and the civilizations you have met on the [Factions](#factions) pane.

<details class="explain">
<summary>Show explanation</summary>

A typical panel reads `ENEMY-1`, `Raider`, then **Distance** `412 m`. Selecting a contact re-centres the map once; <kbd>T</kbd> clears it and centres the ship or station you control. <kbd>G</kbd> or **Go to** engages the flight autopilot toward the selection and sets your travel lock on it - the burn keeps flying after you close the interface, so the map is a real navigation console, not a picture of one. With nothing selected, **Go to** is hidden; with your own ship selected it is disabled; on the ship you are docked with it is hidden. In those cases <kbd>G</kbd> does nothing. <kbd>G</kbd> or **Go to** on the contact you already fly to cancels the trip; on another contact it flies there instead. The destination line and **Stop** and **Go to** stay at the foot of the panel; the rest of the panel scrolls. **Stop** shows only while a GOTO flies, and ends it in the Local view, even after its target is gone (destroyed or out of the loaded sectors), where the panel reads `GOTO LOST`. A Map cancel clears your travel lock only while the lock is on the GOTO target, so a lock you hold on anything else stays. A target beyond your sensors loses the travel lock at once and takes it back by itself the moment it is in [sight](../targeting-radar/#line-of-sight).

While the GOTO flies, the chart draws the [predicted path](../hud/#flight-readouts) from your ship to where the leg arrives. There is no line until the first forecast is ready. For a moving target the path ends where your ship meets it, not at its blip now. A GOTO on something the Map does not show, such as a scenario beacon you locked in flight, still draws its path, with no tag, and the panel reads its name and range, as `GOTO Helm Beacon  2.10 km`. The wheel zooms out until the whole path fits, also past the furthest contact. The target carries a `GOTO` tag, and the panel reads `GOTO ENEMY-1  412 m`. With no GOTO flying that line is blank. They follow the autopilot, not the selection: select another contact, or close and reopen the Map, and they still point at the destination. When the GOTO is cancelled or arrives, the path, tag and destination clear. On arrival the travel lock stays, ready for DOCK. A save keeps the GOTO and the travel lock, and a chart GOTO with its target.

In the Sectors view, select a station or a sector and press <kbd>G</kbd> or **Go to** to fly there, also to a station far outside your sensors. A station is flown to where it was when it left your window; a sector is flown to its centre. The panel reads `GOTO STN-4  128.40 km`, or the sector's coordinate and range, the mark's label wears the `GOTO` tag, and the HUD shows the [waypoint chip](../hud/#flight-readouts). When the station comes into your window, the trip becomes a GOTO of the station with your travel lock on it. A job mark selects its sector, so **Go to** flies to the sector's centre. The station you are docked to has no GOTO either. <kbd>G</kbd> on the flown mark, or **Stop**, ends the trip. The Sectors view draws no path: the local view and the HUD draw the predicted path once the forecast is ready. A sector's centre can be inside a rock or a planetoid; the trip then stops outside it. The autopilot does not fly round a station, so a sector whose centre is inside a station ends the trip when that station comes into your window. A GOTO the game cannot fly, such as a station with no known place, plays the deny buzz and changes nothing.

Docked while you do not fly the pair - the other ship or a living station holds the [helm](../sections/docking/#what-the-clamp-holds), or the game cannot measure the pair - GOTO is set and waits: the trip starts when you undock with <kbd>D</kbd>. Until then <kbd>G</kbd>, <kbd>Z</kbd> or **Stop** drops it. Holding the helm, the GOTO flies the pair at once, and the path is the pair's flight. GOTO never flies to the ship or station you are docked to: with it selected **Go to** is hidden, and <kbd>G</kbd> plays the deny buzz and changes nothing: your travel lock and any GOTO already flying stay as they were.

</details>

## The hull

<figure class="figure">
    <!-- Capture: assets/wiki-interface-ship.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-interface-ship.png</span
        >
        <span class="figure__placeholder-note"
            >The Hull pane's Sections view: integrity-toned
            schematic blocks with the bow arrow and section badges,
            the Hull panel and the Section panel on a damaged
            section.</span
        >
    </div>
</figure>

<!-- Codes: crates/nova_interface/src/hull/sections.rs `code_prefix`. Family
     icons: crates/nova_interface/src/icons.rs `SectionIconType`. Block fills
     follow integrity tone and lost sections draw dark and see-through:
     crates/nova_interface/src/hull/scene.rs `HullRuntime::tone_fill`. Status words + thresholds:
     `HullSectionView::status`. Panels: hull/app.rs, hull/panel.rs. Repair start:
     `start_plate_repair`; plate rules: `plan_plate_repair`, `plan_plate_step`,
     `PLATE_REPAIR_SECS` in crates/nova_gameplay/src/inventory.rs. Jobs and
     their tick: crates/nova_ship/src/sections/repair_jobs.rs; job rows:
     crates/nova_interface/src/hull/queue.rs; station rebuild:
     crates/nova_interface/src/hull/rebuild.rs. SOS: stranded rule and bill in
     crates/nova_gameplay/src/rescue.rs; the call in
     crates/nova_ship/src/sections/rescue_call.rs; the answer in
     crates/nova_world_base/src/rescue.rs; the block in
     crates/nova_interface/src/hull/rescue.rs. Weapon magazines refill on their
     own idle timer instead: crates/nova_ship/src/sections/ammo.rs
     `SectionReload::advance`. -->

The Hull pane shows the ship you fly and nothing else. It has two views. **Sections** is a schematic 3D viewer of your hull: one block per section and a badge on each. Over the view stand the **Sections** / **Catalogue** switch at the top left, the section legend at the bottom left, and the keys that apply now with **Fit** and **Reset** at the bottom right. The switch shows only in the open world, docked at a living station that refits; [Catalogue](#the-catalogue) is the parts table. Beside the view, the **Hull** panel is the hull: its name, with a pen beside it on a hull you own (see [Naming a ship or station](#naming-a-ship-or-station)) and its **Integrity** in percent. Under it the **Section** panel names the picked section. At the foot of the column, **In progress** shows only your craft steps, including parts queued for a Rebuild. Sections carry short codes, stable for the whole session, and a family icon:

| Code | Section | Family |
| --- | --- | --- |
| `HULL-1` | Hull plating | Hull |
| `THR-1` | Thruster | Thruster |
| `CTL-1` | Controller | Controller |
| `PDC-1` | Turret | Weapon |
| `TRB-1` | Torpedo bay | Weapon |
| `RAIL-1` | Railgun | Weapon |
| `DOCK-1` | Docking clamp | Docking |
| `MNG-1` | Mining beam | Mining |
| `CGO-1` | Cargo intake | Cargo Intake |

The legend shows all seven family icons: Weapon, Thruster, Controller, Hull, Docking, Mining and Cargo Intake. The Dock and Helm keys are in **Settings > Controls > FLIGHT**; their defaults are <kbd>D</kbd> and <kbd>H</kbd>. Each mining beam has its own key, which you rebind here like a weapon's. A thruster fires on the Main Drive until you give it its own key here.

Select a section by clicking its block or badge, or with <kbd>[</kbd> / <kbd>]</kbd>; a lost one only by its block or badge. The view turns its centre to the section you select, live or lost, and keeps its zoom. The Section panel shows its code and name with a `Section` tag, its description, then its facts: **Integrity** with its bar, **Status** such as `● Damaged`, **Type**, **Size** in cells (`3 × 2 × 1`, in meters on hover) and **Weight** in tonnes (`6 t`). Hover a fact for its meaning; Integrity hovers its calculation, and while Repair can run it reads the integrity the plates restore, such as `64% → 76%`. Under the facts stand the **Keybind** block, the **Repair** block and the Salvage block. Repair shows its recipe card with the time on the arrow, the **Quantity** of plates, **Total time** and **Total cost** with their calculation on hover, a full-width **Repair**, and a **Crafting plan** when the plates are short. A shortage is amber if queued or craftable output covers it, red if not. A lost section shows **Rebuild** in its **Assembly** block. A live section that gives parts back shows them under **Disassembly**. The red **Remove** spans the block below them. Disabled Rebuild and Remove name their causes on hover. A short Repair or Rebuild shows a read-only plan, or no plan when the parts cannot be made; it does not add a second Craft action. Hover a part, a refund item or the section for its card.

| Key | Button | Does |
| --- | --- | --- |
| <kbd>P</kbd> | **Repair** | Start a repair job that fits the selected number of hull plates, one every 4 s of game time, up to 20 integrity per plate. |
| - | number field, slider, **Max** | Choose how many hull plates the repair fits: type a count, drag the slider, or press **Max**. |
| - | **Cancel** | Stop a Repair or Rebuild on its selected section, or stop a craft in **In progress**. Fitted plates stay fitted. Cancelling a Rebuild removes crafts no other job needs and returns their held items. |
| - | **Rebuild** | Rebuild the lost section picked on the view while docked at a station that rebuilds: at once when your cargo and the station's stock pay, else as a job that crafts the missing parts. |
| - | **Call SOS** | Call a station to rescue a stranded ship, in the **Distress** block. Shown only undocked in the open world while the ship cannot fly or dock. |
| <kbd>B</kbd> | **Rebind** | [Rebind](#rebinding-a-section) the section's key. Shown only for a section that has one. |
| <kbd>Delete</kbd> | **Remove** | [Remove](#deleting-a-section) the section, its parts back in your cargo. It sits at the bottom right of the Remove block, under the parts you get back, if any. For a live section, shown only docked at a station that refits. A [lost section](#removing-a-lost-section) has the button anywhere, and no key. |
| <kbd>G</kbd> (gamepad <kbd>A</kbd>) | - | Overlay the structural mates: which sections hold which. |
| - | **Fit** | Frame the whole ship at its current angle. |
| right-drag (gamepad D-pad), <kbd>T</kbd> | **Reset** | Turn and tilt the view, as the editor's camera orbits; drag down past the hull to see its underside. The wheel zooms. Reset restores the opening angle, zoom and centre. |
| <kbd>Q</kbd> | - | Pick: take the part the section under the pointer was built from in hand, as the editor's pipette does, if you hold its blueprint and the Refit fits its tier. Over empty space, put the part in hand away. Docked at a Refit station only. |

<details class="explain">
<summary>Show explanation</summary>

The blocks are the shape of your ship - a fill inside an outline per section, with a gap so neighbours read apart. An arrow past the foremost block points at the bow. The fill is the section's integrity: the theme's text colour at full integrity (green in Phosphor, light gray in Hardware), yellow below it, red at 25% or less, muted when neutralized. A lost section stays in place as a dark, see-through block with a dashed outline, solid while picked, and its badge, like a destroyed section's, has a dark pip and a dim icon. The family lives on the badge icon, and each badge carries a pip coloured by status (`nominal`, `degraded`, `critical`, `neutralized`), and the section you have selected spells out its code beside its badge. Only that one does - a development stress hull has two thousand sections, and a label on each is a wall of text with the ship somewhere behind it.

Repair is a job, not an instant fix. **Repair** queues the selected plates on the section and spends nothing yet. Before you click, the card shows the plates, the seconds they take and the integrity they restore, such as `12 s` and `HULL-3 62% to 100%`. The job then fits one plate every 4 s of game time: the plate leaves your cargo and the section regains up to 20 integrity. The open interface and the pause menu stop the game clock, so a job only moves while you fly. Select the section to see **Repair in progress** in place of its Repair form. It shows plates fitted of those queued, such as `1 / 3`, a bar with time left, such as `8 s`, and **Cancel**. Pick the same section again to find its job after switching sections or loading a save. In flight, the [speed chip](../hud/#flight-readouts) shows the first job as a plus in a filling ring, with `+1` for each other job. Jobs on different sections run side by side; a section runs one job at a time. Repair works anywhere, docked or not, and part of a plate's worth still costs a whole plate. The count's `/ 3` is the most the repair can use: the plates the damage needs, or your free plates if that is fewer. The plates a running job has still to fit are not free. Selecting a section sets the count to that most. A section at 55/100 with 12 plates starts at 3, which stop at 100; the unused integrity of the last plate is lost.

While the count field has focus, keys type into it rather than controlling the Hull pane; leave the field to use pane keys such as <kbd>P</kbd> and <kbd>B</kbd>. A damaged section with no free plates keeps its block: the amount reads `0 / 0` with an empty meter, and **Max** and **Repair** are disabled. A <kbd>P</kbd> press that starts no job buzzes and changes nothing. A destroyed section is one at 0 integrity, or one knocked out by a structural collapse with integrity left; repair does not bring it back. A saved Open World keeps running jobs, on the desktop build: a Load resumes each job where it stopped, fitted plates stay spent and the plates a job had not fitted are still in your cargo. Any other scenario saves nothing: spent plates return when it loads again.

A section you lost stays on the view as a dark, see-through block with a dashed outline and its badge. It cannot be repaired. Pick it, such as `DOCK-1`: its Status reads `● Destroyed` and the Section panel shows the parts its design takes under **Assembly**, even when **Rebuild** is not available. Docked at a station that rebuilds, the Assembly block is live: the recipe, **Total time** and **Total cost** (the fee and each part bought, on hover), **Rebuild**, and a **Crafting plan** when parts are short. **Rebuild** is priced as a [station rebuild](../../create/stations/#rebuild) and is instant when your free cargo and the station's stock pay it; a price your balance is short of disables **Rebuild**. A lost part the station does not build has no **Rebuild**. A part short in your cargo and the station's stock has an amber or red count, as on **Repair**. When a craft here can make every short part, **Rebuild** starts a job: its parts go into the [craft queue](#crafting) as craft steps. Select the lost section to see **Rebuild pending** and **Cancel**, even while undocked. Rebuild itself has no timer. Other repairs and rebuilds do not count the parts a job holds. The job rebuilds the section once you are docked at a station that rebuilds it and your parts and the station's stock pay the price; until then it waits, undocked too. A press the craft cannot plan changes nothing and plays the deny cue. A disabled **Rebuild** names its cause when you hover it: `Not enough credits: have 50 cr, need 324 cr`; `No mount` when no live section is left to hold the lost one; or why the craft of a short part cannot run, such as `No craft here for 1 x Frame`. Undocked, or docked at a hull that does not rebuild, you cannot start a Rebuild.

Undocked in the open world, a ship with no working drive, flight computer or free docking port is stranded. A ship that lost only its guns still flies and docks, so it is not. In flight, a red [CALL SOS](../hud/#comms-and-objectives) chip at the top of the screen tells you, and the interface key then opens on the Hull pane. The **Distress** block then tags why, such as `NO DRIVE` and `NO PORT`, in a red frame and shows the **Total** a rescue charges now; hover it for the bill: the fee, each section it rebuilds and the time. **Call SOS** spans the block. The fee is 200 cr plus the rebuild price of each section it restores, with parts taken from your cargo first and the rest at reference ask. A balance short of the bill pays all it has and is still rescued. A rescue rebuilds only lost sections. When your only drive, computer or port is still on the hull but does not work, **Call SOS** is tagged `NO FIX` and does nothing. **Call SOS** asks the nearest living station that is not Enemy to you; when none answers, it is tagged `NO STATION`. The call runs 20 s of game time, so it moves only while you fly: the block shows its bar with the time left, such as `15 s`, and **Cancel**, which is free, and in flight the [speed chip](../hud/#flight-readouts) shows a red SOS icon whose ring drains as the answer nears. Dock anywhere first and the call ends for free (`SOS ENDED: DOCKED`). When the call is due, a station that would no longer let you dock refuses it (`SOS FAILED: NO ANSWER`): it died, its civilization turned Enemy, or you shot at it. Nothing is paid, and the Distress block offers SOS again. Otherwise the station answers and takes the bill then (`SOS ANSWERED: PAID 1,400 CR`): it rebuilds the shortest chain of lost sections to a docking port, a drive and a flight computer, moves your ship beside it at rest, puts your escorts that are not docked in clear slots round you, and docks you at the port it keeps for you. With that port taken, it docks you at another free port clear of every docked ship, and with none clear you wait beside it for a port to free. Weapons are not rebuilt. A pending **Rebuild** of a section the rescue rebuilds ends, and its crafts stay in your craft queue as ordinary crafts. A station that finds you no berth in time leaves you beside it (`NO FREE BERTH: SHIP FIXED`): you keep what you paid for, so fly in and dock by yourself. A saved Open World keeps a running call: a Load resumes it.

Your other ships are not on this pane: order them from the [Ships](#ships) pane.

There is no manual reload. A weapon's magazine refills on its own from your inventory - see [Magazines](../combat-weapons/#magazines) - and with no matching ammunition left in stock, an empty magazine stays empty until you restock it.

</details>

## Rebinding a section

<!-- Arm: crates/nova_interface/src/hull/scene.rs (`hull_rebind`, bindable
     sections only; prompt in `update_hull_rebind_prompt`). Capture one key or
     button, Esc cancels: hull/rebind.rs `apply_hull_rebind`. Refusal policy:
     `RebindSurface::HullPanel` in crates/nova_input/src/registry.rs
     (`rebind_verdict`), against the LIVE table; the captured key replaces the
     half of its own device and keeps the other: `captured_binds`. The command shell
     will not open while a capture is armed: `open_command_shell` in
     crates/nova_menu/src/pause.rs; nor will TAB or M act:
     `toggle_interface` and `next_interface_pane` in
     crates/nova_interface/src/pane.rs. -->

Your weapon, thruster and mining beam sections answer rebindable keys, and the Hull pane is where you rebind them:

1. Select a thruster, turret, torpedo bay, railgun or mining beam and press <kbd>B</kbd> (or click **Rebind**). A gun, bay, railgun or beam with no key reads `Unbound` and **Rebind** gives it one. A thruster with no key of its own shows your Main Drive keys, such as <kbd>W</kbd> and <kbd>Space</kbd>, and fires with the Main Drive.
2. The **Rebind** button lights and a banner over the view reads `Bind PDC-1` beside the <kbd>Esc</kbd> key, and for a thruster the <kbd>Backspace</kbd> key.
3. The next key, mouse button or controller button you press takes over that device's half of the section's trigger. The other half is left alone, so a key never costs you the pad and a pad button never costs you the key. With both set, the key row shows both, for example `J` and `Right Trigger 2`.

A key a flight control holds, such as <kbd>Space</kbd> for the Main Drive, is refused on the spot: the banner tags it `IN USE`, or `RESERVED` for a key no section may take. The capture stays armed for another try. <kbd>LMB</kbd> binds like any other button: the click that armed Rebind is not taken, and the next fresh click binds and reaches nothing under the pointer. Several sections may share one input (one key can fire every tube). <kbd>Esc</kbd> backs out and leaves you on the pane.

A thruster with its own key or button fires on that only: the Main Drive no longer fires it, from the keyboard or the controller, until you put it back. To put it back, press <kbd>B</kbd> and then <kbd>Backspace</kbd>, which clears both halves. The Main Drive inputs stay reserved, the controller's Right Trigger included, so the thruster's own input is any other free one. Every other common controller button already flies the ship or opens the interface, so a thruster's controller button is Right Trigger 2, which it then shares with your guns. While a capture is armed, <kbd>;</kbd> does not open the command shell, <kbd>Tab</kbd> is refused as the interface toggle and does not close the interface, and <kbd>M</kbd> binds like any other key instead of switching the pane. The key you bind does nothing else: binding <kbd>T</kbd> does not also reset the view.

## The Catalogue

<!-- Catalogue view: crates/nova_interface/src/hull/catalogue.rs (`station_rows`,
     `part_row`, `shown_rows`); the switch: hull/app.rs. -->

Docked at a living station that offers refit, **Catalogue** in the switch over the view shows the parts table in place of the 3D view: every part you hold the blueprint of, from your research or your start role, with its **Type**, **Size** in cells as width × height × depth (`3 × 2 × 1`), **Mass** in tonnes (size times density: most 1x1x1 cells weigh `1 t`, the Capital Bulkhead `1.5 t`), **Integrity** (its hit points when new), **Price** and **Status**. A part you have not researched is not listed. Each part has a tier, the band of the research that opens it. A station you do not own fits parts up to its own tier, whatever your research tier; a station you own fits up to your research tier, whatever its tier. Your research tier is T1, T2 after **T2 metallurgy** and T3 after **T3 composites**. A part above the tier shows `Unavailable`, and its Place reads `NEEDS T2 REFIT` or `NEEDS T3 REFIT`. Click a column head to sort by it; the type filter in the head (**All**, **Structure**, **Propulsion**, **Control**, **Weapons**, **Ordnance**, **Docking**) narrows the rows, never the columns. **Status** says what stands between you and Place: `Ready` (neutral) when your cargo and owned station stock cover every part, `Buy` (amber) when a public station sells you the rest, `Queued` (amber) when your craft queue already makes what the cargo and the station lack, `Craft` (amber) when **Craft** can make them now, and `Unavailable` (red) when no plan can, or when Place can never pay for the parts: a price past any balance, which the Price column still shows, or a station balance that cannot take it. Place counts your cargo, owned Storage and station cargo. Parts on another of your ships do not count for Place, but Craft can still take them. Only `Ready` and `Buy` enable **Place**; the other rows are not placeable, and an `Unavailable` row is dimmed. A price your balance is short of disables Place too. The legend under the table names the five. **Sections** in the switch or <kbd>Esc</kbd> goes back; <kbd>Tab</kbd> closes the interface.

Click a row. The detail panel shows the part, from the top:

1. Its name, with its type tag at the right end.
2. One turning 3D preview of the part and its description, then its **Status**, **Size**, **Weight**, **Integrity** and **Sockets**, each with its meaning on hover. Status reads the table's word in its tone.
3. **Assembly**: the section's recipe once, the **Total time** and **Total cost** of the available action with their calculation on hover, and a full-width **Place**, disabled until you can place the part. Place uses your cargo first, then owned Storage, then the station's cargo. Only parts from public station cargo are bought. When you can craft missing parts, the **Crafting plan** follows: its recipe rows in reverse execution order, then a full-width **Craft** that queues all the prerequisites. Amber counts show covered shortages; red counts show uncovered inputs, and no plan shows. Hover a part for its card, with its **Price** at the reference ask where Place buys it, and none at a station you own, and the section for its own card. Hover a disabled action for its refusal. A full cargo shows `CARGO`; a station balance that cannot receive payment shows `PRICE`.

Craft and Place check your balance each on its own: the Cost of the craft is not counted against the Place price. **Craft** queues the missing parts as items in your craft queue; it never makes or places the section, which only Place does. Under the detail, **In progress** is the Inventory pane's [queue panel](#crafting): your whole craft queue, with **Done in**, each step's bar or state and **Cancel**, at most half the column, scrolling when longer. It shows only while the queue holds a step.

## Adding a section

<!-- Ghost and click: crates/nova_interface/src/hull/ghost.rs. Free points,
     pose, fit and binding: crates/nova_ship/src/sections/section_add.rs. -->

Click a part in the Catalogue, then **Place** in its detail, to take that part in hand; the view goes back to Sections. Move the pointer over the ship: a ghost of the part snaps to the open point nearest the pointer on the section under it. Only a free point on the hull's surface, with room for the part, takes a ghost; a section inside the hull shows none. A green outline and its price beside the pointer mean it fits; a red outline and one tag word mean it does not, such as `BLOCKED` for a part that would block a gun or a drive, `NO BLUEPRINT` for a part you have not researched, or `NEEDS T2 REFIT` for one above this Refit's tier. The section the ghost aims at turns solid, its badge hides, and the face the part mounts on is lit. <kbd>Q</kbd> over a section of your ship takes that section's part in hand instead, if you hold its blueprint and this Refit fits its tier, and <kbd>Q</kbd> over empty space puts the part away. <kbd>Esc</kbd> also puts it away and does nothing else: the interface stays open. While a part is in hand, the section panel shows it under **Placing** in place of the selection: its icon and name, its price, **Owned parts** and **Bought** counts, and the socket and roll. The key hints read Q/Esc Put away. When you put it away, the panel shows the selection again. With a part in hand <kbd>R</kbd> rolls it a quarter turn and <kbd>F</kbd> mates it by its next socket; the ghost, the fit and the price follow. **Owned parts** includes your cargo, owned Storage and owned station cargo. **Bought** counts the parts purchased from a public station at the reference ask. The docked station and the ships at its other docks show as dim outlines, and a part that would hit them is refused. Click to fit it. The new part spawns at full integrity under the next code of its kind, and the view eases onto it at the same zoom. A gun takes the key of your other guns of its kind, or none until you **Rebind** it; a drive is flown by the computer. The part stays in hand for the next one. With nothing in hand, a click on a section selects it. In a saved Open World the new part stays across a Load. The panels, the parts table and the part detail scroll with the wheel while the pointer is over them.

## Deleting a section

<!-- Rule and handler: crates/nova_interface/src/hull/delete.rs. Build
     checks: crates/nova_ship/src/sections/design_sections.rs
     (`remove_build_fault`). Design and binding:
     crates/nova_scenario/src/objects/spaceship.rs (`remove_design_section`). -->

When docked at a living station that offers refit, or while controlling a living station you own, select a section and press <kbd>Delete</kbd> (or click **Remove**) to take it off for good. Its parts go back in your cargo as a strip of a wreck gives them: the recipe's strip share, less for a damaged section. A whole light hull, basic thruster or mining beam gives back one panel, nozzle or capacitor; damage loses it. Under **Disassembly**, the selected section's refund row shows its code on the left and the returned parts and counts in a group on the right. It can show even when removal is refused. If nothing comes back, there is no Disassembly. The red **Remove** spans the panel below it, under every other action. After the removal the parts are in your cargo and the plating closes over the hole. A rebuild does not list a removed section, and in a saved Open World it stays gone across a Load. Without a refit site, the **Remove** block of a live section is hidden. A removal that cannot go disables **Remove**, and its tooltip names the cause. `Splits ship`: on a docked ship, the sections that would come off the dock paint red, fill and outline, while that section is selected. `Cargo: 15 kg free / 20 kg`: the parts would overfill your cargo. `Docked port`: the ship's port holds it at the dock, or the station's port holds a visitor. An unused port can come off, including the station's kept berth. A station without ports cannot receive visitors. The <kbd>Delete</kbd> key on a refused removal changes nothing. You can remove the last weapon, flight computer, or drive without turning the hull into a wreck. The hull loses the use of that equipment until you fit a replacement. Fit parts before undocking if you need them to fly back. With a part in hand, **Remove** hides and the key does nothing; put the part away first.

### Removing a lost section

A destroyed section stays in your ship's design as a dark block, so that you can rebuild it. If you do not want it back, select its block and click **Remove**. You can do this anywhere, docked or not; the <kbd>Delete</kbd> key does not. You get no parts back, and you cannot undo it. A pending **Rebuild** of the section is cancelled first, as **Cancel** does: its crafts that no other job needs leave your queue and their items come back, but not their fees. The section leaves the design: it is no longer listed for rebuild, the ship's maximum integrity drops by that section's, and in a saved Open World it stays gone across a Load. **Remove** is disabled, with the cause in its tooltip, while you still need the section. `SOS rebuilds it`: your running SOS call rebuilds it. `Holds a lost mount`: another lost section can be rebuilt only through it; remove the outer one first. `Last thruster`: the design's only thruster. `Last thruster`, `Last controller` or `Last docking port`: you have no working one, and this is the last one a rebuild can restore. `Cargo: 2 kg free / 4 kg`: the items that cancel gives back would not fit in your cargo. This is an open world action: scenarios outside it have no refit and show no **Remove** here.

## Ships

<!-- Pane: crates/nova_interface/src/ships/mod.rs; rows: ships/view.rs
     (`ShipsReads`); detail: ships/detail.rs. Deals: crates/nova_interface/src/deals/.
     Orders: crates/nova_world_base/src/fleet_orders.rs. Books and Assign:
     crates/nova_world_base/src/station_ledger.rs. -->

The **Ships** pane is one table of every ship you own or hire: the ship you control, your fleet, the ships you own parked at a station, and each owned station's workers. The ship you control shows once, its State **PLAYER**; a station's ship keeps its worker row and Job while you fly it. A station you control has no row, and the ship you left at it shows as its worker. Its columns are Ship, Station, Job, State, Where, Cargo, Integrity and Fee. A hire's name carries a `Hired` tag. A hire and a ship for hire read their maker, as `Renpra / Civilian`; a ship you own reads its own name. **Station** is a tag: a station ship's home, the station a parked ship is parked at or the station that offers a hire, lit when it is yours; `Fleet` for a fleet ship; `None` otherwise. **Job** is a tag too: `None` for the ship you control off any station's books and for a parked ship. **Cargo** reads the load over the capacity in kilograms, such as `1350/3000 kg`. **Integrity** shows a bar and its percent, red under 50%. **Fee** reads credits per run of a station job, or per shift of a hire or an offer; hover its head to read which. Click a column head to sort by it. The section head filters the rows with three selects: **Station** picks one owned station, **Job** picks All, Mine, Trade, Patrol, Idle, Fleet or For hire, and **State** picks what a ship does now. One row is picked; its verbs sit in the detail panel on the right. The detail head reads the ship's name and its state. Under it, **Info** shows the ship in the Hull pane: the ship you control as the Hull tab does, any other read-only (see [Hiring a worker](#hiring-a-worker)). A ship out of the live window has no hull to show: its Info is off, and its hover reads `Out of sector`.

| Row | Detail |
| --- | --- |
| A fleet ship | **Job**: Mine, Trade, Patrol, Idle and Fleet, with Fleet lit. A hired ship has only **Fleet**. A ship you own takes a job at the station you own nearest to it: of the stations in the live window the nearest, else the first by name. Pick a job to put the ship on that station's books: it leaves your fleet, flies to the station and starts its run there, paying its fee like every run. **Mine** starts on **Nearest** and is off while that station has no ore-bearing rock in reach. **Idle** costs nothing: the ship docks at the station and waits. While you own no station, each station job is off and its hover reads `Needs an owned station`. Under Job, **Order** shows **Follow** and **Hold**, the lit one the escort's order now. **Hold** brakes the ship to rest where it is; **Follow** flies it in formation on you again. A click on the lit one sends nothing. |
| A ship homed at a station | **Job**: Mine, Trade, Patrol, Idle and Fleet, the lit one its job now. Click another station job to put it on that job: the ship flies home first and the run starts there, paying its fee like every run. A job repeats by itself: every run starts at the home gate and pays the job fee once, from the station's balance. A trade run with no trip pays nothing. When the balance cannot pay the next run's fee, the job turns Idle, the ship stays or docks at home and one HUD notice posts, such as `HAULER IDLE: HOME CANNOT PAY 52 CR` (ship, station, fee). It does not start again by itself, and a transfer alone does not restart it: pick a job, and that run pays at the gate. A Load shows the ship on Idle with no notice. A click on **Mine** starts on the station's nearest ore-bearing rock, with Ore on **Nearest**, and Mine is off while no such rock stands in reach. **Fleet** takes the ship into your fleet on a free side, on Follow; Fleet is off while the ship is out of the live window (`Out of sector`) or your fleet is full (`Fleet is full`). With two or more stations you own, **Station** moves the ship to another free, on the same job: it flies to the new station first, a patrol flies a loop round it, and a miner keeps its Ore when the new station has a rock of it in reach and cuts there, or turns Idle when it has none. Under Job, a ship on Mine shows the **Ore** list to change the target: **Nearest**, then each ore with a rock in reach of its station, by name with the raw-goods icon in that ore's own colour, the ore it cuts now lit. Click an ore to cut it; a click on the lit one sends nothing. The ore it keeps with no rock left in reach shows dim, its hover `No rock in reach`, and a click on it sends nothing. Nearest cuts the nearest rock of any ore; an ore cuts only the nearest rock of that ore, and when its last rock in reach is gone the ship turns Idle. Other jobs show no Ore; a click on Mine from one of them sets Ore back to **Nearest**. A save keeps the Ore. A patrol flies a loop round its station. Idle costs nothing: the ship docks at its station, hands in what it carries and waits. While the station has no free port it may dock at, an Idle ship flies to it and waits off it, and its State reads **Waiting**, its hover naming the station, such as `HOME has no free port`. A trader also shows **Trade targets** (see below). |
| A hired ship | A **Hire** block with **Dismiss** (see [Hiring a worker](#hiring-a-worker)). |
| A ship you own, not a hire | A pen beside its name in the head. See [Naming a ship or station](#naming-a-ship-or-station). |
| A fleet ship, a ship you own parked at a station, or a station's ship, docked to you or at the station you are docked at | **Switch**, at the end of the Info row. |

<!-- Switch rule and move: crates/nova_scenario/src/objects/switch.rs; the
     panes: crates/nova_interface/src/deals/switch.rs; release:
     crates/nova_ship/src/input/player/control.rs; parked hulls:
     crates/nova_ship/src/sections/parked_hull.rs. -->

**Switch** hands your control to another hull of yours, ship or station: a fleet ship, hired or your own, a ship you own parked at a station, a station's ship, or a living station you own. The two must be together: docked to each other, or both docked at one station. It costs nothing and moves no credits, parts or ships. You fly the hull you take and fire its guns, with the default keys for its weapons, the same as a new game's; the Hull pane shows it, so you refit and craft on it there. The hull you leave keeps none of your control and goes back to its own job: a station holds its place and fires its own guns, a station's ship flies its run again, a fleet ship returns to its place in your fleet, and a ship of your own becomes a worker on Idle of the station it is docked at when you switch to that station, parks where it lies when you switch to another ship docked there, or joins your fleet when you switch to a ship docked to it. That last Switch is refused while your fleet is full. Each hull keeps its own cargo and balance. A save keeps the hull you control.

The save records each escort's Hold order. An escort on Follow has no held order.

### Naming a ship or station

<!-- Rule and command: crates/nova_world_base/src/hull_names.rs; the pen
     and the field: crates/nova_interface/src/rename.rs (`rename_title`). -->

A ship or station you own has a pen beside its name in the head of the Ships detail, the Stations detail and the Hull pane while you control the hull. A hire keeps its owner's name and has no pen. Click the pen: the name turns into a field with the caret at its end. A name holds 1 to 24 characters, spaces at its ends dropped, and no other ship or station of yours may carry it, in any case. While the name breaks a rule the field is outlined. <kbd>Enter</kbd> renames the hull; on a name that breaks a rule it buzzes and keeps the caret. <kbd>Esc</kbd> puts the old name back. A click anywhere else renames the hull too, or puts the old name back while the name breaks a rule, and does nothing more: the button under it does not fire. An unchanged name changes nothing. The new name shows everywhere the hull is named: the tables, the Map, the target readout and the Hull pane. A save keeps it. A station you own keeps its name when it dies; its `Dead` state shows the rest.

### Trade targets

A trader's detail lists its station's **Trade targets**, shared by every trader of the station. The station's traders trade only the items on this list. Each item on it is a row: **Have**, the **Target** to keep, **Next run** and a remove mark. Type a Target and press <kbd>Enter</kbd> to set it; an empty field or `0` keeps none, so the traders sell all of it. Next run reads `Sell 3` when the station has more than its target, `Buy 36` when it has less, and `-` at the target. The remove mark at the row's end takes the item off the list: the traders never sell or buy it again, and the station keeps what it holds of it. The last row is **+ Add item**: click it to open a list of every item off the list, each row the item's icon and name, and type to filter it. The list shows at most ten rows, fewer in a short window, and scrolls with the wheel or its scroll bar. Click an item to put it on the list, keeping 10 of it. <kbd>Esc</kbd> or a click outside closes the list and adds nothing. A station you buy starts with an empty list: its traders wait beside it and pay no fee until you add an item. A save keeps the list.

### Hiring a worker

<!-- Rows: crates/nova_interface/src/ships/view.rs. Fees and
     fleet slots: crates/nova_ship/src/sections/escort_hire.rs. Deal:
     crates/nova_interface/src/deals/worker_deal.rs. Join:
     crates/nova_scenario/src/objects/fleet.rs. Shifts:
     crates/nova_world_base/src/hire_shifts.rs. -->

No station sells a ship. Refurbish a wreck to own it, or hire an escort for a shift. Docked at a living station in an Open World that shows Refit, the Ships pane ends its table with the station's own [workers](../ships/) that are free right now, muted, each docked at the station or flying no job within 8 km of it, with empty cargo, with Job `For hire` and the shift fee under Fee. **For hire** in the Job filter shows only these offers. A miner out at its rock or a trader with a load is not free until it is back. Pick one: its detail reads its name and state, then **Info**, then a **Hire** block: the fee and the shift's length on one line with **Hire** at its right. **Hire** asks once: a check takes its place, with an X at its left. The check hires, so a double click on **Hire** hires too; the X cancels. The hire pays one shift's fee, a small share of the hull price, to no one: the worker stays on the station's roster and flies for you for one hour of play. It joins your side where it stood, then comes to you. It flies on your starboard side, the second on your port side; with both sides held, **Hire** is greyed behind a `FLEET FULL` tag. A fee your credits cannot cover reads red and Hire is disabled. Each escort then has its own row in the table, Job `Fleet`. A hired one is tagged `Hired`, and its detail shows **Dismiss**, from anywhere. A hire renews by itself: each shift's end pays the next fee from your ship, and a balance short of it ends the hire with one HUD notice, such as `SHOP HAULER HIRE ENDED: CANNOT PAY 266 CR`. **Dismiss** ends it at once, with no notice. A worker whose hire ends goes back to its run. An escort flies on its own drive: while you travel it takes its place 200 m off your side and 100 m behind, and matches your speed; while you stop or turn in place it holds where it is. It follows you across sectors and fights what attacks you. In a saved Open World your escorts, and the shift a hired one is on, stay across a Load. An escort that loses its last flight computer is out of your fleet and stays behind as a wreck.

**Info** on a worker for hire, or on any ship of yours you do not control, opens that ship in the Hull pane to look at, and your control stays where it is: turn it with the right mouse button, zoom with the wheel, and click a section to see its name and condition. Nothing can be changed there: no Catalogue, no removal, no rebind, no repair. **Close** takes you back to the Ships pane, and the Hull tab shows your own ship again.

## Stations

<!-- Pane: crates/nova_interface/src/stations/mod.rs; reads:
     stations/view.rs (`StationsReads`); detail: stations/detail.rs. Books,
     Transfer, Make and BuySlot: crates/nova_world_base/src/station_ledger.rs. -->

The **Stations** pane lists stations on the left and shows the picked one on the right, docked or not. Docked at a living station, that station leads the list with a `Docked` tag, yours or not. Under it come the stations you own, each a name with its `Owned` tag. No other station is listed. Opening the pane, or picking another row, brings every owned station's books up to date first, frozen ones too.

Pick a station you own to run it from anywhere:

| Block | What it does |
| --- | --- |
| Head | Its name with a pen beside it to rename it (see [Naming a ship or station](#naming-a-ship-or-station)), and **Show on map**, which opens the Map's **Sectors** view on the station. **Switch** stands beside it while the station is living and together with the hull you control; see [Controlling a station](#controlling-a-station). |
| **Credits** | The station's balance; yours is in the title row. Type an amount, drag the slider or click **Max** to fill it to the larger balance; the slider ticks as it moves: **In** moves it from your ship to the station, **Out** moves it back. The verb of a side that cannot pay the amount is disabled, and the station's balance reads red while it cannot. |
| **Production** | The head counts the running slots; hover it for the research bonuses that change its batch times. One table row per production slot, under `#`, **Recipe** and **State**: its number, its recipe, or `Empty`, its state, `Running`, `Blocked` or `Idle`, and beside it in red the input a `Blocked` slot misses, or `Cargo full`. **Show in Production** opens the [Production](#production) pane on this station's slots. The `+` row under the slots reads `Buy slot` and the next slot's price. It buys the slot from your balance, from anywhere, with no limit, on the two clicks the [Production](#production) pane's `+` row takes: 10,000 cr for the second, 15,000 cr for the third, 25,000 cr for the fourth, then 10,000 cr more for each slot after. While your balance is short the price reads red and the row takes no press. |
| **Inventory** | Its load against its cargo in tonnes and its three heaviest stacks. **Show in Inventory** opens the Inventory pane on it while you are docked there. |
| **Ships** | One row per ship of its books: its name, its state and its fee per run, red while the station's balance cannot pay it now, `-` while it has no job. A worker on Idle owes no fee, so it never turns the balance red. **Show in Ships** opens the Ships pane filtered to this station. |

### Controlling a station

<!-- Rule and move: crates/nova_scenario/src/objects/switch.rs; verbs:
     crates/nova_interface/src/stations/detail.rs, ships/detail.rs; refit
     site: crates/nova_interface/src/ship/rebuild.rs (`StationSite`). -->

A station is a hull that cannot carry thrusters. **Switch** on a station you own, while your ship is docked at it, hands your control to the station: you turn it and move it with RCS, at the same rate as a ship, and fire its guns. The camera orbits it and the [Hull](#the-hull) pane shows it under a `Station` tag. The station refits at itself: Catalogue lists your blueprints and fits them up to your research tier, and a part takes its parts from the station's cargo and its credits from the station's balance. A Thruster is refused. The station runs its own craft queue. Undock (<kbd>D</kbd>) does nothing and its hint hides. The ship you leave stays at its port as the station's worker on Idle: the Ships pane lists it, and its Assignment works as any worker's. It keeps its cargo and credits until you give it a job other than Idle. **Switch** on any of your ships docked at the station takes you there; the station holds its new place and fires its own guns again.

Docked at a living station you do not own, its detail shows its name, a `Docked` tag, its civilization and your relation with it, then its price with **Buy station** at its right. Every living station trades, stores, rebuilds, refits, crafts and posts jobs, so the detail lists none of them: use the tabs. **Buy station** plays one sound for its result: the interface click, or the deny buzz for a refusal. Refit (rebuild and add) stays in the Hull pane, beside the ship it changes. The wreck strip is in the Inventory pane, over its tables. Goods, ammo and hull plates are not sold here: trade them in the [Inventory](#the-inventory) pane against a docked partner that trades (see [Buy and sell](#buy-and-sell)). The Ships, Stations, [Production](#production), [Research](#research) and [Jobs](#jobs) buttons have no key or gamepad button of their own, so click them.

### Buying a station

<!-- Block: crates/nova_interface/src/stations/detail.rs; action:
     crates/nova_interface/src/deals/station_buy.rs. Price:
     crates/nova_ship/src/sections/station_buy.rs. -->

Docked at a living station in an Open World, the Stations pane shows its price with **Buy station** at its right. The price is twice what its sections, its cargo and its credits are worth at ask. **Buy station** asks twice: the first press puts a green **Confirm** in its place and a red **Cancel** at the left of it, with the price kept. **Cancel**, <kbd>Esc</kbd>, any other button or a pane switch cancels. Confirm makes it yours; the credits go to its civilization. The station leaves its civilization: it joins your side, so its guns fire on your foes, and it is named **Owned station** until you [rename it](#naming-a-ship-or-station). Its row then shows its books in place, and it stays in the list wherever you fly. At a station sold to allies only, **Buy station** is greyed behind an `ALLIES ONLY` tag. An owned station lets you dock whatever side you are flagged. Its cargo is yours: you Give and Take there, never Buy or Sell, and a recipe crafted there at the station pays no fee. It keeps books of its own credits, its production slots and its workers' run fees. Its workers become yours: they join its books and your side, and a worker of it you hired stays in your fleet as your own ship. It no longer posts jobs, and its old civilization no longer counts what you do there. In a saved Open World it stays yours across a Load. A price your credits cannot cover reads red and Buy station is disabled.

## Production

<!-- Pane: crates/nova_interface/src/production/mod.rs; rows:
     production/view.rs; detail: production/detail.rs. Slots, Make and
     BuySlot: crates/nova_world_base/src/station_ledger.rs. Prices:
     crates/nova_authoring/src/base_content/market.rs. -->

The **Production** pane lists every production slot of every station you own, from anywhere, on one table. A station starts with one slot; buy more from its `+` row at the foot of the table, or on its [Stations](#stations) detail. Each row is one slot: the **Station**, the slot number, the **Recipe** it runs, its **State**, then, beside it, what a `Blocked` slot is missing, and **Time left**: a bar of the batch with the time it has left.

| State | Meaning |
| --- | --- |
| `Running` | The station's cargo has every input of one batch and room for what it makes. The bar fills and the time counts down. |
| `Blocked` | The slot runs a recipe its cargo does not cover. Beside the state, red text names the first input the cargo is short of, or `Cargo full` when the output has no room. The slot banks no time while it waits: its bar stands dim and its time reads `-`. |
| `Idle` | The slot is `Empty`: it runs nothing. |

The head's **Station** select and **State** filter narrow the rows; the columns stay. Under the slots, a `+` row per station the Station select shows (every station you own under **All**) names the station, the slot it buys next and, under State, its price, the same as the Stations detail's **Buy slot**. Click it to arm the buy; nothing is spent yet. The row then ends in a check and an X: only the check, or a second click on the same `+` row, buys the slot, and only while the station's next slot and its price are the ones you armed and your credits cover them. <kbd>Esc</kbd>, the X, any other button, another pane, closing the interface, or a change of the slot or the price, or a balance short of the price, cancels the buy. A row your credits do not cover is dim, with its price in red, and does nothing. Click a slot row to pick it. Its detail shows the recipe's name and state and, on a configured slot, the description of the item it makes. An empty slot lists the recipes the station can run, including ones whose inputs are short. Hover a recipe to see its authored batch. Click it to run it. A configured slot shows **Stop** on the Recipe title row, then the batch with its input counts, output and time. A running batch shows its progress; a blocked batch shows red ratios for short inputs. Hover the batch arrow for base time x duration scale = effective time. Craft Speed and Ammo Craft Speed also apply to Inventory Craft and Hull prerequisites. The extra Ammo Craft Speed multiplier applies only to batches with an Ammo output. **Stop** empties the slot and drops its batch.

All slots of a station take from the same cargo, the first slot first. A new recipe starts its batch from zero. A slot runs for free at its station, apart from your ship's own [Craft](#crafting) queue. The pane holds the clock, so the bars stand still while it is open. In a saved Open World the slots and their recipes stay across a Load.

## Research

<!-- Pane: crates/nova_interface/src/research/mod.rs; the tree's columns and
     links: research/tree.rs; node states and the
     your research: research/view.rs; detail: research/detail.rs.
     Queue, units, Research, Cancel and Move (`ResearchCommand`):
     crates/nova_world_base/src/player_research.rs and
     crates/nova_gameplay/src/research.rs (`PlayerResearch::settle`). Nodes:
     crates/nova_authoring/src/base_content/research.rs. -->

The **Research** pane shows your research tree: one set of nodes done and one queue. It works anywhere, docked or in flight, with no station you own. The queue pays its packs from the cargo of the ship or station you control.

The tree reads left to right: a column for the T1 core, then its branches, then the T2 nodes that T2 metallurgy needs, such as Steel, then T2 metallurgy and its branches, then T3 composites and its branches, under a T1, T2 and T3 head with the nodes done in each. A line runs from each node into each node that needs it. No two lines share a stretch or run under a node; where two lines must cross, they cross square. The lines from a done node are brighter; with a node picked, the lines into it take the accent colour and the lines out of it the nav colour. Each node chip shows its state; a node with units done has a bar in it, lit while the node runs. The tree pans on both axes: the wheel scrolls it, <kbd>Shift</kbd> and the wheel scroll it sideways, a drag pans it, and the bar under it drags it sideways. A press that moves more than a few pixels pans and picks nothing.

| State | Meaning |
| --- | --- |
| `Done` | You hold the node: you researched it and it does not repeat, or your start role grants it. |
| `Running` | The head of the queue. One unit runs on the play clock. |
| `Blocked` | The head of the queue, and the cargo of the hull you control has fewer packs than one unit takes, or you control no hull. It waits; the time it ran stays and the wait adds none. |
| `Queued n` | In the queue at place `n`. |
| `Ready` | Not queued, and you hold every node it needs. A done [repeating node](../research/#repeating-nodes) reads `Ready` too: you can research its next level. |
| `Locked` | Not queued, and a node it needs is not done. |

The queue has no limit, and research takes no production slot. The head runs one unit at a time; each unit takes its packs from the cargo of the hull you control when it ends. A [Switch](#ships) keeps the queue and its units; the next unit pays from the new hull. A done node joins your research at once: its sections, bonuses and Production recipes apply at every station you own. It never changes a station's tier. A repeating node that you already have gains a level. The **Queue** overlay at the foot of the tree lists the queue, head first, each node as the tree draws it: its name, its state and, while it has units done, its units bar, and **Work time**, the whole queue at one unit at a time. It wraps, grows up to half the pane, then scrolls inside; the wheel over it never moves the tree. The tree scrolls far enough that the overlay never hides its last row. With nothing queued there is no overlay.

Click a node to pick it; click it again to clear the pick. Double-click a node to pick it and press its **Research** at once; on a node that offers no Research, a double click only picks it. Double-click a node in the **Queue** overlay to pick it and press its **Cancel** at once; one click there only picks it. With nothing picked, the detail shows your research: your **Bonuses** (a zero is dim) and the **Packs**: a full-width row per pack with what the whole queue needs as `xN`, red where the cargo of the hull you control is short. With no hull controlled, a red line says research pauses. Hover a row for the pack's item card and its recipe. A picked node shows its name, state, and its **Level** if it repeats. Under **Research**, one row per pack shows the remaining cost, red if short. The first row also shows the node's remaining work time, the time for all the packs; the other rows show no time. The progress bar shows the share done. Below it, a full-width green **Research**, or a red **Cancel** on a queued node, acts on the node. A `Done` node shows under **Research** each pack it took and a full bar in the `Done` colour, with no action.

- **Research** adds the node to the end of the queue. A `Locked` node first adds each node it needs that is not done or queued.
- **Cancel** takes a queued node out with every queued node that needs it. The units stay: a later **Research** resumes from them.
- **First**, **Up** and **Down** move a queued node. A node never goes ahead of a node it needs: First and Up take its queued prerequisites along, and Down takes the nodes that need it along. A move with no place to go is disabled.

Hover a pack for its item and original batch. Each effect has an icon: the item or section it opens, or a symbol for a tier or bonus. Hover for the original recipe or an explanation. These recipes do not quote stock or fees. Hover the work time on the first pack row for the original and effective research duration per unit and the remaining unit count. A change of the head drops only the time toward the old head's next unit, never a unit or a pack. **Bonuses** lists **Crafting time**, **Ammo crafting time**, **Research time**, **Storage cap**, **Rail recoil** and **Rail reload**; each time and rail bonus reads as the percent in effect, see [Bonuses](../research/#bonuses). The pane holds the clock, as Production does, so the queue runs again when you close it. In a saved Open World your nodes done, their levels, the queue, its units and the time toward the next unit stay across a Load.

## Factions

<!-- Pane: crates/nova_interface/src/factions/mod.rs; rows and the
     Ceasefire gate: factions/view.rs; detail: factions/detail.rs; the
     Ceasefire command: factions/ceasefire.rs. Relation table and price:
     crates/nova_world_base/src/relation.rs (`civilization_relation`, `ceasefire_cr`,
     `CEASEFIRE_CR`). -->

The **Factions** pane lists every civilization you have met: each one with a relation record, and the keeper of each living station you charted. A neighbour you never met is not listed. Each row is one civilization: its **Name**, its **Relation** tag, **Clears**, its seeded **Adv** and, for an Enemy, the **Ceasefire** price. The head's **Relation** filter (All, Ally, Neutral, Enemy) narrows the rows; the columns stay.

| Relation | Clears |
| --- | --- |
| `Ally`, `Neutral` | `-`. |
| `Enemy`, provoked | The time left of a provocation. Its ships and stations act Enemy until then. It has no Ceasefire: it clears on its own. |
| `Enemy` | The time left until a war you made returns to Neutral with no new offence. `Never` for an Enemy from the start. |

Click a row to pick it. Its detail shows the name with its advancement, as `Adv 40 %`, at the right end. The other figures stay in the table. **Neighbours** lists each living neighbour. Its **Relation** is the seeded edge between it and the picked civilization, not your relation with it: when your offence moves the picked one a step, an `Ally` neighbour steps the same way and an `Enemy` neighbour the other way. Your own relation with a civilization you have met is in its table row. A neighbour can be the picked civilization's ally and your enemy at once.

An Enemy, unless only a provocation makes it one, also shows **Ceasefire**: its price, with the **Ceasefire** button at the right. The button works anywhere, docked or in flight, while you hold the price. While you are short, it is disabled and the price reads red. It takes the price from your ship's balance and returns the civilization to Neutral, and every offence and provocation of it clears. Each result plays one sound: the interface click, or the deny buzz for a refusal.

In a saved Open World every relation, offence, provocation and the time left of each come back on a Load and keep running from the saved clock.

## Jobs

<!-- Pane: crates/nova_interface/src/jobs.rs and jobs/page.rs. Board and gate: crates/nova_gameplay/src/jobs.rs
     (`plan_job_hull_fit`, `station_job_offers`); starter board: crates/nova_world_base/src/jobs.rs
     (`post_station_boards`, `StarterBoardMarker`). -->

Every living generated station posts a board of three jobs. The board is fixed by the world seed, the station and your start: a board slot's offer stands 20 minutes of play, or 60 minutes for an escort offer (the pause menu, the interface and a Load all stop that clock), then the slot posts a new offer. An offer does not change while it stands, and a Load shows the same offers. Two boards never offer the same wreck or hull at once. A job you hold never expires, and a job you hand in is replaced at once. Which kinds a board leans to follows your start role: a miner's and a hauler's boards post procurements and supply runs, a scavenger's recoveries, a bounty hunter's bounties, a patrol's escorts and bounties, a pirate's bounties and recoveries. A trader that docks for a visit may post up to three extra procurements below the board's three jobs. An extra you do not take goes when one of the station's offers runs out, or after 20 minutes of play; one you take stays until you hand it in or lose it.

| job | what to do |
|---|---|
| `Bring 8 Iron ore` | bring that many units to the station that posted it. A station asks for what its sector lacks: raw material in an asteroid or rock sector, food and raw material near a planet, parts and plates in a derelict field. A board asks for raw material by the lot of four: 8 to 32 units |
| `Recover 2 Hull plate from <wreck>` | dock with the named wreck and take the stack aboard, by **Take** or **Strip**. With no wreck near the station, the job puts a derelict of its own 6 to 16 km out when you accept |
| `Escort a hauler carrying 1,200 cr` | a hauler waits 2 km off the station and leaves for a mark 12 to 16 km out once you are undocked and within 1 km of it, cruising at 100 m/s; stay with it and see it there. Raiders wait three quarters of the way along: near your start one small raider about your own ship's size with one turret, up to three larger raiders where the station's civilization is more advanced. The hauler carries a spare pair of drives beside its flight computer, so one cut through its hull does not leave it adrift |
| `Answer a distress call` | a neutral drifting caller 6 to 16 km out: dock with the caller |
| `Neutralize <hull>` | neutralize the named enemy hull. With no enemy near the station, the job puts one raider in wait 8 to 16 km out when you accept |
| `Rescue a stranded crew with 3 Medkit` | a neutral drifting caller 6 to 16 km out asks for goods: dock with the caller with the whole stack in your cargo and the dock takes it. With the cargo short the dock takes nothing, the HUD reads `JOB-1: SHORT 2 MEDKIT` and the job stays open: dock again with the rest. The goods name the job: medkits are a rescue, food a resupply, ammunition a rearm, hull plates a repair, cheap ore or parts a supply run. Generated stations sell medkits, rations, plates and ammunition |

A reward is the sum of up to four parts, and a longer or more dangerous job pays more:

| part | what it pays |
|---|---|
| **Base** | the kind's own pay: nothing for a procurement, 100 cr for a recovery, 200 cr for an escort, a distress call or a supply run, 300 cr for a bounty. A more advanced civilization pays more, up to three times at the top. A posting fee of 50 to 250 cr is added |
| **Goods** | a procurement or a supply run pays its goods at ask plus half. A recovery pays half its stack at ask, at most 2,000 cr, and you keep the stack. An escort pays a quarter of the hauler's cargo, shown as **Cargo** |
| **Range** | 30 cr per km to the job's mark, and up to three times that at an advanced station: the leg of an escort, the way to a caller, or the distance from the station to the wreck or the hull when the job was posted, or to where the job puts its own |
| **Threat** | 300 cr for each weapon the job puts against you: for an escort the number of raiders times the turrets planned for one raider at the station's advancement (one to four; a raider you meet can mount a different number), or the live turrets, torpedo bays and lances of a bounty's hull, or the turrets planned for the one raider a bounty puts in wait. An unarmed hull pays none |

The **Jobs** pane is three tables, docked or not, with no detail panel. Each table row is one line and ends in up to three icons: **Map**, a sector mark, then the row's verb, then an X. **Map** opens the Map's **Sectors** view on the job's sector, the sector selected and, for a job you hold, its row lit: the sector of the wreck, the hauler, the caller or the hull, or of the posting station for a procurement. A goal step has none, nor has an offer whose target is gone. **Available** lists the jobs you can take now: undocked, the job of a hull that hails you (see [A hail job](#a-hail-job)); docked at a living station, its board less the jobs you hold, completed or lost, with the station's name beside the head. Its columns are **Type** (`Delivery`, `Salvage`, `Escort`, `Distress`, `Bounty` or `Supply`), **Job**, **Time left** as a bar with the minutes, and **Reward**; its verb is a check, **Accept**. Hover a disabled **Accept** to read why it is refused, such as `Needs a docking section`; a working **Accept** has no hover, as **Reward** already reads the pay. **Assigned** lists every job you hold, from any station: **Type**, **Job** (its `JOB-1` code, then its title), **Progress** (a `have / need` bar, red while a procurement or a recovery is short) and **Reward**. Hover a short procurement's or supply run's **Progress** for where to get the item: a recipe that makes it on board, with how many you can make now, and each charted station that sells it, with its stock. A job whose work is done reads a `Done` chip with a green mark in place of its bar, docked or not, so you see it is done before you fly back. A procurement or a recovery is done while its stack is in your cargo, and reads its bar again if some of the stack leaves the cargo. On a station job, until the job is done and you are docked at the station that pays it, its verb is a station mark: hover it for `Hand in at <station>`, click it to open the Sectors view with that station selected. Done and docked there, the verb is **Hand in**, a green credit with no hover. If the station cannot pay, it reads `NO FUNDS` instead, and hovers what the station holds; if the reward would overflow your balance, `FULL`. **Goal** lists your start role's goal under the goal's title: one row per step, `GOAL-1`, `GOAL-2`. A paid step reads dim with how long ago you handed it in, such as `Paid 1 h ago`; the current step is lit with its `have / need` bar and its reward, and shows **Hand in** once its line is met, docked or in flight, or `FULL` while its reward would overflow your balance; a later step reads dim. Once you hand the last step in, every row reads paid; meeting the goal ends nothing, and the world plays on. Click a row to light it; a row stays lit until you click another or it leaves the table. A board offer's X shows only at the posting station: it costs 100 cr, pays the station and posts a fresh offer in the slot at once, and is disabled while your balance is short. Hover it for `Discard 100 cr`; any other X is free and hovers `Discard`. A held job's X drops it. Both ask first: **Back** takes the place of the row's verb and **Confirm**, the X lit red, stands where the X was, so a second click on the same spot confirms. **Back**, <kbd>Esc</kbd> or a click on another row keeps the job or offer and puts the X back. A posting that renewed since you asked refuses it and changes nothing. Drop is always free, at the posting station or away: it gives the job up and despawns any bodies it spawned, with no payout, and the slot waits out its normal offer window before it posts a fresh one. A goal step's **Hand in** pays the step's reward, plays the payout sound, counts the balance up, and after you shut the interface the HUD notice reads `GOAL-1 PAID 3,000 CR`.

Every job asks something of your hull: a procurement needs cargo room for the stack, a distress call a docking section, a recovery or a supply job cargo room for its stack and a docking section, an escort or a bounty a weapon. Your **starting station's** board posts only jobs your hull can do when a slot posts, so a fresh transport is offered no escort there until it carries a gun, and all three rows show. Every board disables **Accept** on a job your hull cannot do. Hover **Accept** for the reason: `Needs a docking section`, `Needs a weapon section`, or `Cargo too small: needs 120 kg, has 100 kg`, with the stack's mass and your cargo's. A recovery or a bounty whose target is already gone tags **Accept** `GONE`. A living station that paid out regains credits while its sector is unloaded, up to the balance it started with: from nothing to full in 30 minutes of play. A station you own regains none, and neither does a station a scenario placed.

Section heads show no count. A hand-in takes a procurement's goods out of your cargo, pays the reward from the station's balance (`OnCreditsChanged` with cause `JobReward` on both sides) and moves the job to completed. It plays the payout sound in place of the click, and the balance in the title row counts up to the new figure in under a second with the amount it rises by before it, such as `+1,460`, in place of the docked tags, which come back when it goes about two seconds later. A bonus paid with the reward is part of that amount. A [HUD notice](../hud/#flight-readouts) reads `JOB-1 PAID 1,460 CR` once you close the interface. Each other result plays one sound, the interface click for a result and the deny buzz for a refusal; the balance and the lists show what changed. **Accept** and **Hand in** make no sound of their own.

Held jobs stay on the pane undocked, and the Map's Sectors view marks each with the job mark of its sector, whose detail lists it: the sector of the wreck, the hauler, the caller or the hull, or of the posting station for a procurement (see [the map](#the-map)). In flight, the body a held job sends you to wears a gold objective chip with the job's code, what to do and the distance, such as `JOB-1 Answer  4.2 km`, or the supply job's verb, such as `JOB-2 Rescue`; on screen it settles to its gold diamond after 4 s (see [objective markers](../hud/#comms-and-objectives)), and off screen the chip pins to the edge and points at it. The moment a job's work is done, a [HUD notice](../hud/#flight-readouts) reads `JOB-1 done: hand in at STN-1`; the reward is paid at the hand-in. The chip moves to the station that pays it (`JOB-1 Hand in`), and jobs that hand in at one station share its chip (`JOB-1, JOB-2 Hand in`). A procurement has no chip until its stack is in your cargo. A body in a sector that is not streamed in has no chip; its chart mark shows where it is. A saved Open World keeps the jobs you hold, have done and have completed; a Load brings them back. A held job never expires. You lose a job if its hauler is disabled, neutralized or destroyed, if its wreck or caller is destroyed before the job is done, or if its station dies. A lost job is dropped for free: its slot waits out its normal offer window, same as an offer that expired unheld, before the station posts a fresh one, and a Load keeps the lost job off it.

### A hail job

<!-- Row and gate: crates/nova_interface/src/jobs.rs
     (`update_jobs_pane`, `JOB_HAIL_DECLINE`, `hail_gate`). Offer, accept,
     hand-in and pay rules: crates/nova_gameplay/src/encounter.rs
     (`plan_hail_offer`, HAIL_OFFER_SECONDS 300) and
     crates/nova_gameplay/src/jobs.rs (`plan_hail_accept`,
     `plan_hail_hand_in`, `plan_hail_pay`). Notices:
     crates/nova_hud/src/hud_notice.rs `post_hail_notice`. -->

A stranded hull that [hails](../ships/#encounters) you offers one job. **Available** lists it as its first row, in space and docked, over any station's board, with a bar of the 5 minutes of play the offer stands. Its row ends in **Map**, **Accept** and an X, **Decline**, which declines at one press with no fee. **Accept** works with no dock, and is disabled as for a board job when your hull cannot do the job; hover it for the reason. A dock with the caller while the offer stands accepts the job too. The offer is never under **Assigned**: the job moves there when you accept it.

A hail job is a distress call or a supply run and pays by the same parts as a board job, with the caller as the poster. Once accepted it lists under **Assigned**, and its row has **Drop**. The dock with the caller does the job and pays it at once, from no station's balance. The payout sound plays and a [HUD notice](../hud/#flight-readouts) reads `JOB-1 PAID 589 CR`. A supply dock with the cargo short takes nothing and the job stays open, as for a board job. Its **Map** finds the caller. While you stay docked with the caller and the goods are aboard, its row shows **Hand in**; with the cargo short the count reads red: get the goods aboard and press it, with no second dock. If the reward would overflow your balance, the row reads `FULL` instead. You lose the job if its caller is destroyed. The Map's Sectors view lists the job under the job mark of the caller's sector.

## Refurbishing a wreck

While docked to an eligible unowned wreck, choose **Refurbish** in the Inventory pane instead of **Strip**. The quote lists all parts. A ship needs a free fleet slot and costs at least 10 units. If its repairs use fewer, the quote adds Frame, Panel, Mechanism and Nozzle in turn until it reaches 10. An intact station costs one Frame; a damaged station pays only for the work it needs.

Work takes 3 game seconds per unit. The HUD speed chip fills an up-arrow ring for Refurbish. If another activity takes priority, Refurbish counts toward `+n`. It spends nothing until it completes and you own the hull. If you undock or lose the required materials, the work stops without payment. A saved Open World resumes valid work after Load. The wreck keeps its cargo, credits and optional damage. Claiming a job wreck does not complete the job or pay its reward.

## Stripping a wreck

<!-- Block, timer and action: crates/nova_interface/src/inventory/strip/mod.rs.
     Rule: crates/nova_gameplay/src/inventory.rs `plan_hull_strip`,
     `plan_strip_step`, `StripRecovery`. Order and removal:
     crates/nova_ship/src/sections/section_strip.rs. -->

Docked with a derelict wreck or a neutralized ship, the Inventory pane shows a strip block over its lists: a **Strip** button and four meters. While the **Ship** / **Target** / **Craft** switch shows one list at a time, the block shows over **Target** only; a running strip goes on while another list shows. **Total** shows the whole strip and its time, **Step** the section coming off now, **Sections** the sections taken of all, and **Cargo** stacks what your cargo holds (**Onboard**), the wreck's cargo (**Target cargo**) and the parts still to come (**Salvage est.**) up to a mark at its capacity, with the room left as **Free after**. Mass past the capacity shows outlined past the mark as **Over by**; the strip holds at the first section that does not fit. Under the **Sections** bar, one tile per part shows what the strip has recovered so far of what it plans to give, such as `2/23 Section panel`. The plan counts the sections still on the wreck at their current integrity, so it drops if they take damage. **Strip** first takes everything in the wreck's cargo, everything you stored at a dead station, and all its credits into your ship, as **Take all** does (see [The inventory](#the-inventory)). If your cargo has no room for all of it, or your credits cannot hold the wreck's balance, **Strip** is disabled and nothing moves; hover it for the reason. Make room in your cargo, then strip. A strip takes the wreck apart one section at a time, the section farthest from your port first, and the port you are docked through last. Each section takes 1 s per part of its build recipe, at least 3 s, and runs only while the game runs: close the interface and fly on docked, and the HUD speed chip shows the strip icon in a filling ring. As each section comes off, its parts go into your cargo: each part of its recipe times its strip yield times its integrity share, rounded down. A whole light hull, basic thruster or mining beam gives back one panel, nozzle or capacitor; damage loses it. The port also brings the parts of every section the wreck lost before, and the plan counts them. With [Salvage Recovery](../research/#salvage-recovery), each section also brings back its share of the parts the sections taken so far lost, per part type, rounded down once over the whole strip; the share is the one you hold when the strip starts, and the plan and tiles count it. The parts that sections shot off before the strip lost are not counted. If the strip stops, you keep the recovered parts it already gave and lose the part of a part still owed; a new strip on the same wreck counts only the sections still on it. When the port comes off, the wreck is gone and your ship floats free. Anything put into its cargo during the strip comes off before the port, as much as fits, and the strip holds there until the rest fits. With no room in cargo, the strip waits at that section until you make room: the strip icon on the HUD speed chip turns amber, the **Total** meter reads `Cargo full`; hover it for the mass the section needs and the room free now, such as `NOZ-2 needs 70 kg, 5 kg free`. Undock and the strip stops; what it took stays taken, when its sector streams away and back and across a Load. A strip is refused at a living station, while one is already running and at a hull that is not a wreck you may loot. At your own dead station, or while a ship you own is parked at a dead station, **Strip** is disabled behind a tag, `OWN STATION` or `OWN SHIP PARKED`.

## The inventory

<figure class="figure">
    <!-- Capture: assets/wiki-interface-inventory.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/wiki-interface-inventory.png</span
        >
        <span class="figure__placeholder-note"
            >The Inventory pane docked at a station: your ship's
            list, the station's Target list, the Craft list and the
            item detail with its amount and verb.</span
        >
    </div>
</figure>

<!-- Items and categories: crates/nova_gameplay/src/inventory.rs (`ItemDesign`,
     `ItemCategoryType`, `GameItems`, `ShipInventory`, required by
     `SpaceshipRootMarker`).
     Page: crates/nova_interface/src/inventory/items.rs `inventory_body`,
     `update_inventory_view` (partner through `DockedShip` ->
     `DockingConnection`), `detail_view`, cargo summary `hold_tally`,
     `spawn_hold`, `inventory_keys`, filter order
     `FILTER_ORDER`; remote owned stations: `read_owned_stocks`. The verb
     rule: crates/nova_interface/src/inventory/verbs.rs `partner_sources`,
     `offered_action`, `action_word`. Open-world stock:
     crates/nova_authoring/src/base_content/scenarios/open_world.rs `player`;
     generated stock and credits: crates/nova_world_base/src/sector_ships.rs
     `ship_stock`, `ship_credits`, spawned lootable by
     crates/nova_world/src/streaming.rs `spawn_sector_ship`. Hull pane repair
     jobs fit hull plates: crates/nova_ship/src/sections/repair_jobs.rs
     `advance_ship_repair_jobs`.
     Cargo: `HULL_SECTION_CARGO_G` and `ResolvedShipDesign::cargo_capacity_g`
     in crates/nova_scenario/src/objects/ship_design.rs.
     Take and Give: crates/nova_gameplay/src/inventory.rs `plan_item_transfer`;
     Take credits: `plan_credit_take`, applied by
     `apply_credit_take_commands`; Take all: `apply_take_all_commands`; Buy and Sell: `plan_item_trade` (a lawful market: `market_deals_in`), prices
     `ItemPrice::buy_cr` and `ItemPrice::sell_cr` of `ItemDesign::reference_price`, balance `ShipCredits` from
     `SpaceshipConfig::credits`; Jettison: `plan_item_jettison`; all but Take
     credits applied by crates/nova_interface/src/inventory/act.rs
     `apply_inventory_action_commands`. The fit of the lists:
     crates/nova_interface/src/inventory/layout.rs `inventory_layout`. The
     intake's door, drop and pickup live on wiki/sections/cargo-intake.md. -->

The Inventory pane shows three lists of the same shape side by side, **Your ship**, **Target** and [Craft](#crafting), and the detail panel beside them. A row shows the item's icon, its name and its count, such as `Iron plate x8`. Hover a row for its card. The card and the selected detail share the item name, category, description, **Weight**, **Price** and any original recipe under **RECIPE**. **Price** is what the item is dealt at where you see it. At a market that deals in the item, your ship's list shows what the trader pays for one and the market's list what it asks, then in brackets the reference of that side and the trader's signed change in its own colour, such as `93 cr (89 cr +4.5%)`. Hover **Price** for the change, the reference, the stock, cluster and civilization factors and the rounding. A trader that deals at the reference shows its price alone. With no trader, **Price** reads the reference bid alone. Docked at a station or ship you own, nothing trades, and no **Price** shows. Hover **Weight** for what it means. The heads of **Your ship** and **Target** each show a meter of the load against that cargo, such as `1.2 / 1.6 t`. Left of the **Target** meter stands the shown place's balance, such as `500 cr`: a market's, a wreck's, your own ship's or your station's; a Storage shows none. A ship's cargo space is 100 kg per hull section. **Target** lists the stock of the place the **Target** select in its head picks; with nothing docked it reads `No target.` only. When the window is too narrow for three lists, a **Ship** / **Target** / **Craft** switch over the pane shows one list at a time beside the detail. Narrower still, a click on a row shows its detail in place of the list, and the switch brings the list back with the pick and the amount kept. Click the **Item** head to sort the list by name; click it again to reverse it. Your balance shows in the interface title row on every pane, left of the play clock, as the number and `cr`, for example `2,000 cr`. A job reward counts it up, with the amount it rises by beside it for a moment (see [Jobs](#jobs)); every other change shows at once.

The Target select lists, in order:

| Target | Shows | When |
| --- | --- | --- |
| **SHOP Market** | The docked ship's or station's stock, with its prices. | Docked with a partner that trades. |
| **HOME** | The stock of the station you own and are docked at. | Docked at a station you own. |
| **Wreck Cargo** | The docked ship's stock. | Docked with a wreck or a neutralized ship. |
| **SHOP Storage** | What a station keeps for you. | Docked at a living station that offers storage. |
| A ship's name | That own ship's cargo. | One of your ships is docked at the same station, or docked with you. |
| A station's name | That station's stock. It reads only. | A station you own that you are not docked at. |

In the open world your ship starts with its [start role](../getting-started/)'s kit of credits and cargo; a hull with point-defense mounts carries 3,000 PDC rounds in its cargo. A generated ship, intact or a derelict wreck, starts with its own role-specific goods and a credit balance too (see [Generated ships](../ships/#generated-ships)): stop with one of your docking collars beside one of its docking ports to [dock](../sections/docking/), then Take what a neutralized or derelict one carries, or Take credits for its whole balance in one click. Other ships start as their scenario authors them; an AI raider or a tutorial drone carries no reserve of its own, so its magazines do not refill once spent. A [repair](#the-hull) fits hull plates over time, a station rebuild takes recipe parts and credits, and a weapon's idle [reload](../combat-weapons/#magazines) spends matching ammunition. In a saved Open World, spent and moved items and credits persist for your ship and for every ship in the world: a Load brings them back from the last save, on the desktop build (see [Saved worlds](../getting-started/#saved-worlds)); within a session, a retired sector already keeps a generated ship's stock and credits as you left them. Any other scenario saves nothing: items and credits return to their starting values when it loads again. With cheats armed, [`give` and `take`](../commands/#cheats) change a ship's cargo, and [`credits <target> add` and `set`](../commands/#cheats) change its credits.

| Filter | Shows |
| --- | --- |
| **All** | Every item. |
| **Raw** | Mined or salvaged bulk material. |
| **Repair** | Material a repair or a rescue consumes: hull plates, repair kits and medkits. |
| **Parts** | Section build parts and scavenged objects for a story, an objective or trade. |
| **Ammo** | Weapon magazine supply. |
| **Food** | Provisions carried for trade. |
| **Contraband** | Goods a lawful station's market does not buy or sell. See [Buy and sell](#buy-and-sell). |
| **Research** | Research packs. They are craft-only: no market buys or sells them. Their **Price** reads `None (craft only)` and their value in your cargo reads `-`, not `0 cr`. |

A filter changes the rows of every list, never their columns. The pane opens with nothing picked, and the detail panel shows your cargo: your ship's name and hull class, then one row per filter with its items, weight and value at the reference bid. Click an item to show it in the detail panel, or step through the shown items with <kbd>[</kbd> / <kbd>]</kbd>. Double-click an item to pick it and move one by the detail's verb: **Buy**, **Sell**, **Give** or **Take**. <kbd>Shift</kbd>+click an item to pick it and move the most that verb allows. A gesture does nothing more than the verb would: where the verb is refused, or the detail offers no verb or only **Jettison**, it only picks the item. The pick stays until its row leaves the table, as when you sell the whole stack or filter it out, or until you click a table under its rows. Then the detail shows the cargo again. The detail panel separates the item identity and visible actions with a divider. The identity shows the item's icon, its name, the ship or place that holds it, its category, its description, **Weight** per unit (a PDC round weighs 0.2 kg) and its **Price** for the lot it names, such as `7 cr / 100`. The name and the place stay on one line: a long one ends in `...` and its hover names it whole. The action section shows only while the row offers a verb. **Quantity** heads the amount, slider and **Max**. **Total weight** follows and, for a trade, **Total cost** for a Buy or **Total income** for a Sell, then the action button across the panel, such as **Sell**. Hover a total for its calculation: the quantity, the weight per unit or the **Price** per lot with its reference and change, and the result. A lot past one rounds as the trade does. A move refused for room or credits turns that figure red with the limit beside it, such as `300 kg, room 280 kg` or `120 cr, balance 100`. **Use** for an item of your ship stands in the action box too. The verb buttons are only in the detail panel, never in the table rows. Under the detail, the column shows the craft queue while it holds a step: the [**In progress**](#crafting) panel, with **Cancel**. It takes at most half the column, and it and the detail scroll apart.

### Take and give

Docked, the verb of an item follows who owns the partner:

| Partner | An item in your ship | An item in the partner |
| --- | --- | --- |
| A ship or station that trades | **Sell** | **Buy** |
| A station you own, or one of your own ships | **Give** | **Take** |
| The Storage of any station | **Give** | **Take** |
| A wreck or a neutralized ship | **Give** | **Take** |

A partner you own never shows Sell or Buy, and no credits move. Set the amount on the amount row: type it in the field, drag the slider, turn the mouse wheel over the row, or press **Max** for the whole stack. The row runs from 1 to the stack, shown as `/ 60`. The verb moves the items at once; the rows and the meters show the move. The verb is disabled while the move would be refused, and the figure that blocks it turns red: the `/ 2` of the row when the source holds fewer, or the **Weight** with the room left beside it, such as `50 kg, room 30 kg`. A move never splits to fit: with room for 30 kg, a move of 5 hull plates is refused whole. Take and Give have no price. Items you give a ship stay with it even if the open world streams it away, and a wreck you emptied stays empty when its sector streams back in.

While the partner is neutralized or lootable and the Target shows it, **Take all** stands at the left edge of the Strip block's **Cargo** row, under **Strip**, and under it **Take credits** on a **Credits** row that shows the partner's balance. Where the Strip block is hidden, they stand in a row over the lists. **Take all** takes as much of every stack as your cargo has room for, then as much of what you stored at a dead station, then the whole credit balance, and what stayed stays listed. With no room for any of it, the button is disabled. **Take credits** moves the partner's whole balance into your ship in one click. When the partner has no credits, the Strip block's Credits row is blank and the other controls, meters, and lists stay in place. **Take credits** is disabled while your own balance cannot hold the partner's credits.

### Buy and sell

Every live ship trades: any docked ship that is neither neutralized nor lootable. It sells only what is in its cargo and pays only from its own credits. A generated trader restocks toward the goods it spawned with by the play time its sector stood unloaded; an authored scenario's ship never restocks. A generated station that sells PDC rounds spawns with at least 4,000, so a bought-out one comes back to at least that. A generated wreck is lootable, not a trader.

<!-- Reference prices: crates/nova_authoring/src/base_content/items.rs
     `item_catalog` (authored rows) and `derived_price` (crafted materials
     and parts), generated into assets/base/items/base.content.ron. -->

The table lists each item's authored reference price. Every item prices by one
except the PDC round, which prices by its lot of 100: a trade of any other
count pays its share, rounded up for a Buy and down for a Sell. A material or
part that a recipe makes takes its price from that recipe: its bid is 1.25
times the bids of its inputs for each unit made, rounded down, and its ask
is 4/3 of its bid, rounded up. Iron plate, made from 2 iron ore, is 40 cr ask and 30 cr bid. A research
pack has no price: no market buys or sells it.

| Item | Buy (ask) | Sell (bid) |
| --- | --- | --- |
| Hull plate | 40 cr | 30 cr |
| PDC round | 10 cr / 100 | 7 cr / 100 |
| Rail slug | 40 cr | 30 cr |
| Torpedo | 400 cr | 300 cr |
| Stone ore | 4 cr | 3 cr |
| Iron ore | 16 cr | 12 cr |
| Water ice | 12 cr | 9 cr |
| Carbon ore | 8 cr | 6 cr |
| Rations | 8 cr | 6 cr |
| Medkit | 60 cr | 45 cr |
| Repair kit | 120 cr | 90 cr |
| Unmarked cores | 300 cr | 240 cr |

A living generated station or ship computes its own prices from the reference when you trade: its stock against the stock it started with (scarce goods cost and pay more, a glut less), the type of the cluster it stands in (ore is cheap where asteroids are many and dear among planets), and what its civilization's ships do. An item's **Price** (see [The inventory](#the-inventory)) shows the trader's live price for one item, or the PDC round's lot of 100, as `10 cr / 100`, then the reference and the trader's change, such as `(12 cr / 100 −16.7%)`. The change is the trader's exact factor. The price is rounded to a credit per lot; its hover shows the product before the round. While the trader's civilization refuses you, a red **Refused** chip sits in the **Target** head. A station or ship placed by a scenario deals at the reference price. The whole amount of a trade pays the one price the trader quotes before it. A Buy pays the ask and a Sell earns the bid, each as its share of the item's lot, rounded up for a Buy and down for a Sell; a Sell that would earn 0 cr is refused, and otherwise selling back what you bought loses credits. The action box shows the price of the amount: **Total income** for a Sell, such as `920 cr`, or **Total cost** for a Buy. The verb moves the items and the credits at once. A refused trade changes nothing and disables the verb: the price turns red, with the buyer's balance beside it when the buyer is short, such as `120 cr, balance 100`, and the stock or the weight turns red as for a Take. A trade never splits to fit the cargo or the credits.

About half the civilizations of a generated world are **lawful**. The market of a living lawful station does not deal in contraband: it buys none and sells none. A Sell of the item there disables the verb, and the item's **Price** shows the reference bid alone. The station still lets you dock with the item in your cargo and keeps it in [Storage](#storage-and-your-ships). Sell it at a station that is not lawful. A station you own, a dead station and a station placed by a scenario are not lawful.

### Storage and your ships

Docked at a living station that offers storage, pick **SHOP Storage** in the Target select: it lists what the station keeps for you, with its load against the station's cap. **Give** moves an item of your ship into it and **Take** brings one back, at a station you own or not. No credits move. A move that does not fit disables the verb and turns the weight red with the room left beside it, such as `80 kg, room 70 kg`.

Your own ships are Targets too. Each of your ships docked at the same station, or docked with you directly, is an option named by the ship, such as **Mule-3**: **Give** moves an item into its cargo, **Take** brings one back. Docked directly with one of your ships, it is the only Target.

### Using a repair kit

<!-- Button: crates/nova_interface/src/inventory/use_item.rs
     (`spawn_inventory_use_button`, `on_inventory_use_button`); the use
     itself: crates/nova_ship/src/sections/consumables.rs `use_consumables`. -->

Select a repair kit in your ship's table and the detail shows **Use** beside the move verb, docked or not; for any other item it is not there. It is the only way to use one: there is no flight key. One click takes one kit. **Use** is disabled while the use would be refused: none held (kits a running repair job holds back do not count), a kit already runs, or no live section is damaged. A refused use plays the deny cue. The interface holds the game clock, so the kit runs once you close it. See [Consumables](../crafting/#consumables).

### Jettison and pickup

Undocked, with a working [cargo intake](../sections/cargo-intake/), the verb of an item in your ship is **Jettison**. It takes the whole amount out of your cargo at once and packs it into canisters queued on the intake. A canister holds at most 1,000 kg across all its stacks, so a larger quantity fills several: 6 torpedoes of 150 kg, 50 rail slugs of 20 kg, 100 hull plates of 10 kg or 5,000 PDC rounds of 0.2 kg each. A confirmed stack first tops up the last waiting canister where whole items still fit, even in the same frame. **Jettison** is disabled while the amount is more than you hold, with the `/ stock` red.

Once you close the interface, the intake's door folds open and the canisters leave through it one at a time. To take a canister back in, or one a [mining beam](../sections/mining-beam/) cut loose, turn the intake's door toward it within 120 m and the intake pulls it in while the door opens. A canister you dropped is pulled only after it has drifted out of that 120 m. [Cargo intake](../sections/cargo-intake/) has the door, the pickup sight, the drop and the canister rules.

## Crafting

The **Craft** list of the Inventory pane turns ore into materials, and materials into parts, ammunition and repair kits, docked or in flight. It lists the recipes that run where you are. A row shows what the recipe makes and `xN`, the units the most batches you can craft now make, dim at `x0`. Hover a list row for the item card and **Recipe**. This hover keeps the one-batch inputs, time and output. A short input reads `have/need` in amber when a buy or sub-craft covers it, or in red when it is uncovered. That ratio uses the selected batch count for the selected recipe and one batch for other rows. **Your ship** and **Target** hovers show item details, not recipes. A scenario that hides Craft shows no Craft list. A recipe runs on your ship, anywhere, in flight and docked too, with no fee, when no node opens it or you hold the node that does, at any tier. Else it runs only while you are docked at a living station of its tier or above, or one whose own research opens it (your research never adds one here, even at a station you own), and pays that station a fee for each batch. Every living station offers Craft. A station you own takes no fee. A recipe that does not run where you are is not listed: undocked, that is every recipe whose node you do not hold. The category filter over the lists changes the rows of all three lists, never their columns. Click the **Craft** head to sort the recipes by name; click it again to reverse it.

Click a recipe to show it in the **Craft** panel. No recipe is picked when the pane opens, and one pick holds for the whole pane: a picked recipe clears the item pick. Double-click a recipe to pick it and queue one batch. <kbd>Shift</kbd>+click a recipe to pick it and queue the most the amount row allows. A gesture does nothing more than **Craft** would: at `0 / 0` it only picks the recipe. The panel starts with the same item identity as an item's detail: the icon, what the recipe makes, your ship's name, its category, the description, **Weight** and its **Price**: the docked market's ask, else the reference, and none at a station you own. **RECIPE** below it shows the one step you ask for, scaled to the batch count: an input you lack reads red, such as `0/1`, and one the plan buys or crafts reads amber, such as `0/1 × Iron ore`. A divider separates it from **Quantity**: type a batch count, drag the slider, turn the wheel over it or press **Max**. The amount runs from 1 to the most batches the planner can make with your stocks, the market, your credits and the cargo room left after queued work. A smaller count can still lack room: some batches use more cargo than they make.

Below the amount, **Total time** and **Total cost** show the live plan's time and the combined cost of fees and buys, and the **Craft** button across the panel queues it. Hover **Total time** for each step's time, the craft-time modifier the steps take and the sum; steps at different speeds read as a sum, never as one rate. Hover **Total cost** for each buy with its unit **Price**, and each fee. When the craft can run and needs more than its own step, **CRAFTING PLAN** lists the steps that feed it, nearest first, then the market buys, each as its credits on the left and the items on the right. The queue still runs prerequisites first. Each row shows the inputs, the time on the arrow and the output, each item as `N × Name` on one line; a long name ends in `...`. A blocked craft shows dashes instead of totals, and their hover names the reason, such as missing inputs, insufficient credits or cargo room. It shows no **CRAFTING PLAN**: the red counts in **RECIPE** show what is missing. Hover any ingredient, output or bought item for its card, and a credit figure for its fee or price. If it has a recipe, the hover shows the original batch without live ratios or fees. At `0 / 0`, **Max** and **Craft** are disabled and the recipe shows one requested batch. Hover the time on a step's arrow for **Crafting time**: the base time, the craft-time modifier and the result. Research changes Production duration, not ship Craft duration.

**Craft** queues the craft, and is disabled when it cannot. The inputs leave at once: first from your ship, Storage and your docked ships, then from a recipe that makes what you lack, then bought from the docked market at its price, with no confirm. The fees and the buys go to the station. A craft queues one step for each recipe in the chain, the steps that make an input before the step that takes it: one torpedo from ore at a station that researched torpedoes is 10 steps. The queue has no cap.

**In progress**, under the card, shows only craft steps in run order, including parts queued for a Rebuild, with **Done in** in its head. The queue takes at most half the column; a longer queue scrolls. To see or cancel a Repair or Rebuild job, select its section in **Hull > Sections**. Each row shows the item, the batches done of all, such as `0 / 2`, and its state; a step that feeds another is indented under it. Only the front step runs, with a bar and its time left; the rest read **Waiting**. A Station step away from a living station that reaches it reads **Dock** and waits until you dock at one. The queue runs only while you fly: close the interface and the HUD chip over your ship reads `CRAFT PDC ROUND 40%`. A batch whose output does not fit your cargo waits at its end. **Cancel** shows on each step you asked for. It removes that step and the steps that feed it, returns the items they hold to your cargo and keeps the batches already made; fees and buys are not refunded. It is disabled while those items would not fit. The queue is saved with your ship.

[Crafting and consumables](../crafting/#recipes) lists the base recipes and their [tiers](../crafting/#tiers).

<!-- View: crates/nova_interface/src/craft.rs (`spawn_craft_column`,
     `spawn_craft_card`, `update_craft_view`, `sync_craft_view`,
     `apply_craft_start_commands`). Checks and batch plan:
     crates/nova_gameplay/src/crafting.rs `plan_craft`; crates/nova_interface/src/craft.rs
     `craft_most`, `craft_fits`.
     Queue: crates/nova_ship/src/sections/craft_job.rs
     `advance_ship_craft_queues`, `cancel_craft_step`.
     HUD: crates/nova_hud/src/flight_status.rs `drive_repair_chip`. Base recipes:
     crates/nova_authoring/src/base_content/recipes.rs `recipe_catalog`.
     Tiers: crates/nova_gameplay/src/crafting.rs `CraftTierType`; Craft at
     every living station: crates/nova_ship/src/sections/craft_job.rs
     `CraftStations::site`. -->

## The command shell

Press <kbd>;</kbd> for `NOVA COMMANDS`: a text prompt on the ship's CRT monitor, over the interface, flight, the menus and the editor. It reads the run, changes your settings and prints the flight log. The [Commands](../commands/) page has the whole catalog, and the monitor's own knobs and sounds.
