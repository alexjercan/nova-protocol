# Hull

<a id="the-hull"></a>
## Inspect hull sections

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

The **Hull** pane shows the ship you control. **Sections** displays a 3D schematic of your hull with one block and badge per section. Top left holds the **Sections** / **Catalogue** switch (shown in Open World when docked at a living station that offers refit; see [Section Catalogue](#the-catalogue)); top right holds **Fit**, **Reset**, and active key hints; bottom left shows the section family legend.

Beside the view, the **Hull** panel shows your ship's name (with a rename pen on owned hulls; see [Rename a ship or station](../ships/#naming-a-ship-or-station)) and overall **Integrity** percent. Below it, the **Section** panel shows the selected section, and **In progress** at the bottom lists your active craft steps (including parts queued for a Rebuild). Sections have session-stable codes and family icons:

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

The legend lists all seven families: Weapon, Thruster, Controller, Hull, Docking, Mining, and Cargo Intake. **Dock** (<kbd>D</kbd>) and **Helm** (<kbd>H</kbd>) are bound in **Settings > Controls > FLIGHT**. Rebind individual weapons, mining beams, and thrusters here; a thruster follows the main Thruster key until you assign it its own key.

Click a section block or badge to select it and center the camera on it. Use <kbd>[</kbd> / <kbd>]</kbd> or the left and right bumpers to cycle live sections. Right-drag to orbit and scroll over the schematic to zoom. On a gamepad, use the D-pad to orbit. The **Section** panel displays its code, name, description, **Integrity** bar (hover for exact numbers and repair preview), **Status**, **Type**, **Size** in cells (meters on hover), and **Weight** in tonnes. Below the stats appear the **Keybind**, **Repair**, **Assembly** (for destroyed sections), **Disassembly** (returned parts), and **Remove** blocks as applicable. Shortages appear amber when queued or craftable output covers them, and red otherwise; hover disabled buttons for the reason.

Each section block is colored by integrity: theme text color at 100%, yellow when damaged, red at 25% or less, and muted when neutralized. Destroyed sections remain as dark, transparent blocks with dashed outlines (solid when selected). An arrow marks the ship's bow. Only the selected section shows its code beside its badge.

## Hull controls

| Key | Button | Action |
| --- | --- | --- |
| <kbd>P</kbd> | **Repair** | Start a repair job fitting the selected number of hull plates (1 plate per 4 s of game time, up to 45 integrity per plate). |
| - | count field, slider, **Max** | Choose how many hull plates to queue for repair. |
| - | **Cancel** | Cancel an active Repair or Rebuild on the selected section, or a craft in **In progress**. Fitted plates stay fitted; cancelling a Rebuild removes unused prerequisite crafts and returns their held items. |
| - | **Rebuild** | Rebuild a selected destroyed section while docked at a rebuilding station (instantly if cargo and station stock cover it, or via a craft queue job for missing parts). |
| - | **Call SOS** | Request rescue from a living station when stranded undocked (no working thruster, controller, or free docking port). |
| <kbd>B</kbd> | **Rebind** | [Rebind](#rebinding-a-section) the section's key (for weapons, thrusters, and mining beams). |
| <kbd>Delete</kbd> | **Remove** | [Remove](#deleting-a-section) a live section at a refit station (returning salvage parts to cargo), or [remove a destroyed section](#removing-a-lost-section) anywhere using the button. |
| <kbd>G</kbd> (gamepad <kbd>A</kbd>) | - | Overlay structural connections between sections. |
| - | **Fit** | Frame the whole ship at the current angle. |
| <kbd>T</kbd> or left stick click | **Reset** | Restore the default angle and zoom. |
| <kbd>Q</kbd> | - | Pipette: pick up the blueprint of the section under the pointer (docked at a refit station only), or put away a held part over empty space. |

## Repair with hull plates

Select a damaged section and use **Quantity** to choose how many hull plates to fit. The **Repair** card shows the plate count, duration, and restored integrity. Once started, one hull plate is consumed every 4 s of game time (restoring up to 45 integrity per plate). Repairs run while docked or in flight, pause in the pause menu or when **World in Tab** is **Stops**, and multiple sections can repair simultaneously (one job per section). The HUD speed readout displays the first repair in a filling ring plus `+1` for additional jobs. Partial restoration still consumes one whole plate, and plates reserved by running jobs are excluded from free stock. Destroyed sections cannot be repaired. Open World desktop saves preserve active repair jobs.

<a id="using-a-repair-kit"></a>
## Use a repair kit

<!-- Button: crates/nova_interface/src/inventory/use_item.rs
     (`spawn_inventory_use_button`, `on_inventory_use_button`); the use
     itself: crates/nova_ship/src/sections/consumables.rs `use_consumables`. -->

In Open World, select a repair kit in **Your ship** and click **Use** (docked or in flight; there is no flight keybind). Clicking **Use** immediately consumes one unreserved kit and starts the repair, even while the interface remains open. **Use** is disabled if no unreserved kit is available, another kit is already active, or no live section is damaged. Scenarios show **Use** only for scenario-enabled items. See [Repair a damaged section](../../health-repair/#repair-a-damaged-section).

## Rebuild a destroyed section

Destroyed sections show `Destroyed` and their **Assembly** recipe. Docked at a station that rebuilds, **Rebuild** restores the section immediately if your cargo and station stock cover the parts and you can pay the [station rebuild](../../../create/stations/#rebuild) price; otherwise, if missing parts can be crafted, it queues prerequisite crafts and waits in **Rebuild pending** until parts and a rebuilding station are available. Hover a disabled **Rebuild** for the reason (such as insufficient credits, `No mount`, or uncraftable parts).

## Call SOS

Undocked in Open World (or a scenario with live stations), a ship missing a working thruster, flight computer, or free docking port is stranded, and a [notice](../../hud/#comms-and-objectives) names the key for CALL SOS. Opening the interface goes directly to Hull's **Distress** block, showing the tag (`NO DRIVE`, `NO PORT`), rescue cost (200 cr plus rebuild cost of the required sections to restore a port, thruster, and controller), and **Call SOS**. Weapons are not rebuilt. If a required part is still attached but broken, it shows `NO FIX`; if no non-Enemy living station exists, `NO STATION`. Rescue uses parts from your cargo first and charges the reference buy price for missing parts. If you have fewer credits than the quote, the station takes the credits you have and still rescues you. The call takes 20 s of game time. You can cancel it for free. Docking also ends the call. When answered, the station restores the required sections, moves your ship and undocked escorts beside it, and docks you at a free port (or leaves you repaired beside it if no berth is free). Open World saves preserve active SOS calls.

Use the [Ships](../ships/) pane to manage your other ships. Weapon magazines [reload automatically](../../combat-weapons/#magazines) from matching ammunition in cargo.


<a id="rebinding-a-section"></a>
## Rebind a weapon, thruster, or mining beam

<!-- Arm: crates/nova_interface/src/hull/scene.rs (`hull_rebind`, bindable
     sections only; prompt in `update_hull_rebind_prompt`). Capture one key or
     button, Esc cancels: hull/rebind.rs `apply_hull_rebind`. Refusal policy:
     `RebindSurface::HullPanel` in crates/nova_input/src/registry.rs
     (`rebind_verdict`), against the LIVE table; the captured key replaces the
     half of its own device and keeps the other: `captured_binds`. The command shell
     will not open while a capture is armed: `open_command_shell` in
     crates/nova_menu/src/pause.rs; nor will TAB or M act:
     `toggle_interface` and `step_interface_pane` in
     crates/nova_interface/src/pane.rs. -->

Use the Hull pane to rebind individual weapons, thrusters, and mining beams:

1. Select a thruster, turret, torpedo bay, railgun, or mining beam and press <kbd>B</kbd> (or click **Rebind**). Unbound weapons/beams read `Unbound`; thrusters without a custom key show your main Thruster keys (<kbd>W</kbd>, <kbd>Space</kbd>).
2. The **Rebind** button lights up and a banner shows `Bind PDC-1` beside <kbd>Esc</kbd> (and <kbd>Backspace</kbd> for thrusters).
3. Press a keyboard key, mouse button, or gamepad button. It replaces only that device's binding while keeping the other device's binding intact.

Keys already used by flight controls show `IN USE`, and reserved keys show `RESERVED`; capture stays open for another key. Clicking <kbd>LMB</kbd> after arming binds left click cleanly. Multiple sections can share one input. Press <kbd>Esc</kbd> to cancel.

A thruster given its own key fires only on that key until you clear it by pressing <kbd>B</kbd> then <kbd>Backspace</kbd>. Main Thruster inputs remain reserved; on a gamepad, Right Trigger 2 is available (shared with guns). While key capture is armed, <kbd>;</kbd> and <kbd>Tab</kbd> are blocked and <kbd>M</kbd> binds normally.

<a id="the-catalogue"></a>
## Section Catalogue

<!-- Catalogue view: crates/nova_interface/src/hull/catalogue.rs (`station_rows`,
     `part_row`, `shown_rows`); the switch: hull/app.rs. -->

When docked at a living station that offers refit, switch to **Catalogue** to browse every section blueprint you hold from research or your start role. Columns show **Type**, **Size** in cells, **Mass** in tonnes, **Integrity**, **Price**, and **Status**. Click column headers to sort, or filter by category (**All**, **Structure**, **Propulsion**, **Control**, **Weapons**, **Ordnance**, **Docking**).

**Status** shows what is needed before you can place a section: `Ready` (your cargo and owned station stock cover all parts), `Buy` (a public station sells the remaining parts), `Queued` (your craft queue is already making missing parts), `Craft` (**Craft** can queue missing parts now), or `Unavailable` (no crafting plan or unaffordable). Only `Ready` and `Buy` enable **Place** (disabled if you lack credits). Return to the 3D view with **Sections** or <kbd>Esc</kbd>.

Selecting a row displays its detail panel:

1. Name and type tag.
2. Rotating 3D preview, description, **Status**, **Size**, **Weight**, **Integrity**, and **Sockets** (hover each for details).
3. **Assembly**: the recipe, **Total time**, **Total cost**, and **Place**. Place draws from your cargo first, then owned Storage, then station cargo (only parts from public station cargo are bought). If missing parts can be crafted, **Crafting plan** appears below with a **Craft** button that queues all prerequisites (Craft queues items only; Place builds the section). Hover disabled buttons for the reason (`CARGO` for full cargo, `PRICE` if the station cannot receive payment).

When your craft queue has active steps, **In progress** appears below the detail panel with **Done in** and **Cancel**.

<a id="adding-a-section"></a>
## Add a section (Refit)

<!-- Ghost and click: crates/nova_interface/src/hull/ghost.rs. Free points,
     pose, fit and binding: crates/nova_ship/src/sections/section_add.rs. -->

Select a section in **Catalogue** and click **Place** to pick it up and return to **Sections**. Move the pointer over your ship to snap a placement preview to the nearest free surface socket: a green outline with its price means it fits; a red outline with a tag (`BLOCKED`, `NO BLUEPRINT`) means it cannot be placed. Press <kbd>R</kbd> or D-pad Up to rotate a quarter turn. Press <kbd>F</kbd> or D-pad Down to cycle mating sockets. Press <kbd>Q</kbd> over any section on your ship to pick up its blueprint (if unlocked), or <kbd>Q</kbd> over empty space / <kbd>Esc</kbd> to put the held part away.

While holding a part, the side panel shows **Placing** with icon, name, price, **Owned parts**, **Bought** count, socket, and roll. The docked station and other docked ships appear as dim outlines so you cannot clip into them. Left-click to attach the section at full integrity; new weapons inherit the keybind of existing weapons of the same kind, and thrusters default to computer control. The part stays in hand for placing another. Open World saves preserve added sections.

<a id="deleting-a-section"></a>
## Remove a section

<!-- Rule and handler: crates/nova_interface/src/hull/delete.rs. Build
     checks: crates/nova_ship/src/sections/design_sections.rs
     (`remove_build_fault`). Design and binding:
     crates/nova_scenario/src/objects/spaceship.rs (`remove_design_section`). -->

Docked at a living refit station (or while controlling an owned living station), select a live section and press <kbd>Delete</kbd> or click **Remove** to remove it permanently and return its salvage parts to your cargo (shown under **Disassembly**; damaged sections return fewer parts, and whole light hulls, basic thrusters, or mining beams return one panel, nozzle, or capacitor). Removed sections do not appear for rebuild and stay gone across Open World saves.

**Remove** is disabled (hover for the reason) if removal would split the ship (`Splits ship`, highlighting detached sections in red), overflow your cargo (`Cargo: ...`), or remove a docking port currently in use (`Docked port`). Unused ports can be removed, though a station with no ports cannot receive visitors. You can remove the last weapon, controller, or thruster without turning the ship into a wreck, though you will need replacements to fly or fight. Put away any held part before removing sections.

<a id="removing-a-lost-section"></a>
### Remove a destroyed section

Destroyed sections stay in your ship's design as dark blocks so you can rebuild them. To remove one permanently, select it and click **Remove** (works anywhere, docked or undocked; <kbd>Delete</kbd> does not trigger it). You receive no parts back and cannot undo it. Any pending **Rebuild** for that section is cancelled first, returning unused prerequisite craft items (fees are not refunded). Maximum ship integrity drops by that section's integrity, and Open World saves keep it removed.

**Remove** is disabled if an active SOS call is rebuilding the section (`SOS rebuilds it`), if another lost section depends on it as a mount (`Holds a lost mount`), if it is the last thruster/controller/docking port you need to restore (`Last thruster`, `Last controller`, `Last docking port`), or if returned cancel items would overflow cargo. Void scenarios without refit hide this button.
