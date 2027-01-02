# Interface

The **interface** is the full-screen panel where you manage your ship, cargo, jobs, fleet, and stations. Press <kbd>Tab</kbd> in flight to open it. Game time continues while it is open unless **World in Tab** is set to **Stops** in **Settings**.

<!-- Lesson URLs use these anchors until the tab redirect runs. -->
<a id="a-hail-job"></a>
<a id="adding-a-section"></a>
<a id="buy-and-sell"></a>
<a id="buying-a-station"></a>
<a id="comms"></a>
<a id="controlling-a-station"></a>
<a id="crafting"></a>
<a id="deleting-a-section"></a>
<a id="factions"></a>
<a id="jettison-and-pickup"></a>
<a id="jobs"></a>
<a id="production"></a>
<a id="rebinding-a-section"></a>
<a id="refurbishing-a-wreck"></a>
<a id="ships"></a>
<a id="stations"></a>
<a id="storage-and-your-ships"></a>
<a id="stripping-a-wreck"></a>
<a id="take-and-give"></a>
<a id="the-hull"></a>
<a id="the-inventory"></a>
<a id="the-map"></a>
<a id="using-a-repair-kit"></a>

| Tab | What you can do |
| --- | --- |
| [Map](./map/) | View local contacts and the sector chart. Set a GOTO destination. |
| [Hull](./hull/) | Inspect, repair, rebuild, refit, and rebind ship sections. |
| [Inventory](./inventory/) | Trade, transfer, craft, use, and jettison cargo. |
| [Jobs](./jobs/) | Accept jobs, track assigned jobs, and check your start role goal. |
| [Ships](./ships/) | Manage owned ships and escorts. Find ships for hire at a living station. |
| [Stations](./stations/) | Manage owned stations or buy a station while docked there. |
| [Production](./production/) | Manage the production slots at your stations. |
| [Research](./research/) | Inspect the research tree and manage your research queue. |
| [Factions](./factions/) | Check relations with known factions and buy a Ceasefire. |
| [Comms](./comms/) | Read objectives and messages from the current run. |

Open World shows all ten tabs. [Scenarios](#in-a-scenario) can show fewer tabs.

<a id="opening-and-closing"></a>
## Open and close the interface

<!-- Open + close: crates/nova_interface/src/pane.rs `toggle_interface`
     (needs a player ship; Unpaused -> Interface, Interface -> Unpaused; Tab is
     left alone under the command modal). Pane switch: `step_interface_pane`.
     Defaults: crates/nova_hud/src/interface_bindings.rs `interface_bindings`
     (interface_toggle Tab / Right Thumb, interface_next_tab Right / Y,
     interface_prev_tab Left).
     Back-out owner (Escape, Start): crates/nova_interface/src/terminal/input.rs
     `close_surface_from_menu_keys`. First open shows Map, later opens the last
     pane: `InterfacePaneType` in pane.rs. -->

| You do | What happens |
| --- | --- |
| <kbd>Tab</kbd> (or click the right stick) | Opens the interface on **Map** (first time) or on the last pane you used. Requires a live ship and does not open over the pause menu. |
| <kbd>Tab</kbd> again, or click **Close** | Closes the interface and returns to flight. **Close** and the **Next** hint beside it show your current keys or gamepad buttons. In windows narrower than 1120 px, the **Next** hint hides. |
| <kbd>Esc</kbd> or gamepad Start | Goes back one step: puts away a held part, returns from **Catalogue** to **Sections**, closes ship **Info**, or cancels a Jobs or station/slot purchase confirmation. If none of those is open, closes the interface. In a text field, <kbd>Esc</kbd> only leaves the field. |
| <kbd>→</kbd> (or gamepad <kbd>Y</kbd>) | Switches to the next visible pane in order. After the last pane, it goes to the first. While you type in a text field, the arrow keys move the text cursor instead. |
| <kbd>←</kbd> | Switches to the previous visible pane in order. Before the first pane, it goes to the last. |
| Click a pane tab | Switches directly to that pane. Every available tab is visible whether docked or not, and the active tab is lit. In a small window or with a large UI scale, the tabs use two lines, a page's detail stands below its list, and the long tables show fewer columns. |
| Mouse wheel over a detail panel, or drag the scrollbar at its edge | Scrolls the panel. The scrollbar shows only when the panel holds more than fits. |
| Mouse wheel over the Hull 3D view | Zooms the ship view. |
| <kbd>;</kbd> | Opens the [command console](../commands/) over the current pane. Closing it returns to the same pane and selection. |

To open the interface, wait for the cutscene or title card to end and set the HUD to **On**.

After loading a save, <kbd>Tab</kbd> opens the saved pane. Saves record selections, filters, sorts, views, and drafts for panes other than **Map**. **Map** opens in Local view centered on your ship with no selection, and **Sectors** opens on your ship's layer. The Map state is not saved.

<a id="in-a-scenario"></a>
## Interface panes in a scenario

<!-- Owner: crates/nova_gameplay/src/interface_features.rs `InterfaceFeatures`,
     inserted by crates/nova_scenario/src/loader/lifecycle.rs `on_load_scenario`
     from `ScenarioWorldType::interface_features`. Tabs: pane.rs
     `InterfacePaneType::shown`; Sectors: pane.rs `sectors_shown`; Refit:
     hull/rebuild.rs `StationSite::partner`; Craft: inventory/items.rs
     `HeadView`. -->

Each scenario enables its own tabs. This applies to fixed-seed generated scenarios and to void scenarios. The arrow keys and gamepad <kbd>Y</kbd> skip tabs that the scenario disables. The **Next** hint is hidden when only one tab is available. If the scenario enables no tabs, <kbd>Tab</kbd> does nothing.

A void scenario can enable **Map**, **Hull**, **Inventory**, and **Comms**. It can also enable **Craft** inside **Inventory**. **Map** has no **Sectors** view in a void scenario. A scenario that enables **Hull** can offer repair and rebinding. A station with rebuild service can restore destroyed sections. **Catalogue**, section placement, and section removal require the scenario to enable refit.

## World in Tab

<!-- Time: crates/nova_gameplay/src/interface_time.rs `InterfaceTimeType`;
     crates/nova_interface/src/pane.rs `settle_interface_clock_hold`. Danger
     strip: crates/nova_hud/src/interface_alarm.rs.
     HUD hides: crates/nova_hud/src/lib.rs. -->

With **World in Tab** set to **Runs**, game time continues at normal speed while the interface is open. Your ship drifts, autopilot follows its current order, and point defense continues to fire. Jobs and crafting progress while enemies can still act. Opening the interface releases held flight and weapon keys and frees the mouse pointer.

If your ship is hit or an incoming torpedo is detected while the interface is open, a red warning strip appears at the top of the screen with the key to return to flight.

To pause game time while reading the interface, set **Settings > Interface > World in Tab** to **Stops**.

The [dialogue box](../hud/#comms-and-objectives) also appears at the bottom of the interface. Use your **Next message** key when the text field is out of focus.

Opening the interface hides the flight HUD and marks posted objective notifications as read (in a new Open World, the first open also completes **Take a job**). Use `objectives` in the command console to list active objectives and `log` to print message and objective history.

Opening the command console (<kbd>;</kbd>) always pauses the world, including over an interface pane. Closing it returns to the same pane.


<a id="the-command-shell"></a>
## Command Console

Press <kbd>;</kbd> to open `NOVA COMMANDS` over the interface, flight, menus, or editor. Use it to inspect game state, change settings, read the flight log, or run cheats. See [Commands](../commands/) for the full command list and monitor controls.

## Make mods

For the Mod Editor, content formats, and authoring tools, see [Create](../../create/).
