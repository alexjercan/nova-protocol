//! The TAB interface and the `;` command modal.
//!
//! TAB opens a themed full-screen interface with a Map pane, a Hull pane, an
//! Inventory pane with its Craft list, a Jobs pane, a Ships pane, a
//! Stations pane, a Production pane, a Research pane, a Factions pane
//! and a Comms pane. The world goes on behind it unless the player has it stop
//! (`InterfaceTimeType`). `;` opens `NOVA COMMANDS`, a
//! command-only modal on the retained CRT monitor, over any surface -
//! including the interface, which it returns to on close. The flight HUD
//! (`nova_hud`) hides while either is open; the two share only the
//! `PauseStates` axis and the `HudInterfaceExempt` tag, so they sit in separate
//! crates.
//!
//! The command language the modal speaks - the catalog, the parser and the
//! terminal model - lives in `nova_command` and has no Bevy UI in it.
//!
//! # Crate layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `icons` | The section, map-body, item-category, chart and job-kind icon masks the panes draw. |
//! | `pane` | The TAB interface: open, close, pane switch and layout. |
//! | `terminal` | The command modal: casing, CRT, prompt, input, sound. |
//! | `map` | The Map pane: a schematic 3D view of local space. |
//! | `ship` | The Hull pane: a schematic 3D viewer of the player ship. |
//! | `inventory` | The Inventory pane: the item lists, the fit to the width and the item detail with its verbs. |
//! | `craft` | The Inventory pane's Craft list, Craft panel and In progress queue. |
//! | `jobs` | The Jobs pane: the held jobs and the docked station's board. |
//! | `ships` | The Ships pane: every ship the player owns or hires, and the docked station's offers. |
//! | `stations` | The Stations pane: the docked station and every owned station's books. |
//! | `production` | The Production pane: every production slot of every owned station. |
//! | `slot_buy` | The two-press buy of a station's next production slot. |
//! | `research` | The Research pane: one owned station's research tree and queue. |
//! | `factions` | The Factions pane: every met civilization and the Ceasefire. |
//! | `comms` | The Comms pane: every line said to the player in the run. |
//! | `deals` | The docked station's deals the Ships and Stations panes raise, and their handlers. |
//! | `viewer` | The orbit camera and selection cycle both panes run on. |
//! | `observe` | What the shown pane says, as public structs for the player view. |

#![warn(missing_docs)]

pub mod comms;
pub mod craft;
mod credits;
pub mod deals;
pub mod factions;
pub mod hull;
mod icons;
pub mod inventory;
pub mod jobs;
pub mod map;
pub mod observe;
pub mod pane;
mod price;
pub mod production;
#[cfg(not(target_arch = "wasm32"))]
mod record;
pub mod rename;
pub mod research;
pub mod ships;
pub mod slot_buy;
pub mod stations;
pub mod terminal;

/// The 3D viewer the Map and Hull panes are two framings of: the orbit
/// camera's math and feel, the wrapping selection cycle, and the unlit material
/// their proxy meshes share. Crate-internal - it is how the two panes behave,
/// not something a consumer configures - except the pure orbit helpers
/// ([`orbit_eye`](prelude::orbit_eye), [`OrbitGesture`](prelude::OrbitGesture),
/// [`zoom_radius`](prelude::zoom_radius)) a viewer outside the interface frames
/// and moves the same scenes with.
mod viewer;

/// The pure terminal model this crate renders. Re-exported because the two are
/// one API to a consumer: asking what the modal is showing means naming
/// `nova_command` types, and whoever already depends on the renderer should not
/// have to name the model crate a second time.
pub use nova_command;

/// Live-tree rig for the pane pointer and the forwarded CRT pointer, shared by
/// the CRT mapping, card, blip, filter and row tests.
#[cfg(test)]
mod pointer_rig;

/// Glob-import surface: `use nova_interface::prelude::*`.
pub mod prelude {
    pub use super::{
        comms::prelude::*,
        craft::prelude::*,
        deals::prelude::*,
        factions::prelude::*,
        hull::prelude::*,
        icons::{icon_node, init_interface_icons, InterfaceIcons},
        inventory::prelude::*,
        jobs::prelude::*,
        map::prelude::*,
        observe::prelude::*,
        pane::{add_interface_clock_hold, ActionOutcomeType, BalanceCountUp, InterfacePaneType},
        production::prelude::*,
        rename::{HULL_RENAME, HULL_RENAME_FIELD},
        research::prelude::*,
        ships::prelude::*,
        slot_buy::prelude::*,
        stations::prelude::*,
        terminal::prelude::*,
        viewer::{orbit_eye, zoom_radius, OrbitGesture},
        InterfacePlugin, InterfaceSystems,
    };
}

use bevy::{prelude::*, ui::UiSystems};
use nova_gameplay::{GameStates, PauseStates};
use nova_hud::NovaHudSystems;
use nova_input::prelude::RegisterInputActions;
use nova_ui::{
    input_mode::prelude::{in_input_mode, InputMode},
    theme::UiThemeSystems,
    widget::button_on_setting,
};

use crate::{
    comms::CommsPaneSystems,
    craft::CraftViewSystems,
    deals::StationDealSystems,
    factions::FactionsPaneSystems,
    hull::HullPaneSystems,
    inventory::InventoryPaneSystems,
    jobs::JobsPaneSystems,
    map::MapPaneSystems,
    pane::{
        add_interface_clock_hold, fit_card_head, hide_links_to_hidden_panes, keep_shown_pane,
        play_interface_toggle, rebuild_interface_body, refresh_card_head_keys,
        refresh_pane_input_hints, show_pane_balance, show_pane_clock, show_pane_input_hints,
        show_pane_mode_tags, spawn_interface_root, step_interface_pane, sync_nova_os_contexts,
        toggle_interface, BalanceCountUp, InterfacePaneType,
    },
    production::ProductionPaneSystems,
    research::ResearchPaneSystems,
    ships::ShipsPaneSystems,
    stations::StationsPaneSystems,
    terminal::CommandsSystems,
};

/// Wires the TAB interface, its panes, and the `;` command modal.
///
/// Added by the assembly crate (`nova_core`), not by the HUD - the interface
/// and the flight HUD are peers, and the plugin that orders them belongs above
/// both. Added in every assembly: a headless run keeps the bindings, pane
/// lifecycle and commands, and skips only the render targets and CRT material.
pub struct InterfacePlugin;

impl Plugin for InterfacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InterfacePaneType>();
        app.init_resource::<BalanceCountUp>();
        app.add_systems(Startup, icons::init_interface_icons);
        app.register_input_actions(nova_hud::prelude::interface_bindings());
        app.add_observer(button_on_setting::<InterfacePaneType>);
        app.add_systems(PreUpdate, sync_nova_os_contexts);
        add_interface_clock_hold(app);

        // The modal's Input/Simulate/Paint sit inside the HUD's slot so it keeps
        // its position relative to the rest of gameplay; its back-out stays
        // outside it (see `CommandsSystems::Toggle`). `nova_console` slots its
        // dispatch between Input and Simulate.
        app.configure_sets(
            Update,
            (
                CommandsSystems::Input,
                CommandsSystems::Simulate,
                CommandsSystems::Paint,
            )
                .chain()
                .in_set(NovaHudSystems),
        );
        app.configure_sets(
            Update,
            CommandsSystems::Toggle.before(CommandsSystems::Input),
        );
        // The interface opens and switches after the back-out owner, and builds
        // its root and body before the panes reconcile their scenes into it.
        app.configure_sets(
            Update,
            InterfaceSystems
                .after(CommandsSystems::Toggle)
                .before(MapPaneSystems)
                .before(HullPaneSystems)
                .before(InventoryPaneSystems)
                .before(CraftViewSystems)
                .before(JobsPaneSystems)
                .before(StationDealSystems)
                .before(ShipsPaneSystems)
                .before(StationsPaneSystems)
                .before(ProductionPaneSystems)
                .before(ResearchPaneSystems)
                .before(FactionsPaneSystems)
                .before(CommsPaneSystems),
        );
        // A hull buy clears the Hull pane's selection before the Hull pane
        // reads it, and every deal lands before the Ships, Stations and
        // Production panes read the world it changed.
        app.configure_sets(
            Update,
            StationDealSystems
                .before(HullPaneSystems)
                .before(ShipsPaneSystems)
                .before(StationsPaneSystems)
                .before(ProductionPaneSystems)
                .before(ResearchPaneSystems),
        );
        // The widget reconcilers paint after `UiThemeSystems`. A body or pane
        // row spawned after them shows one unpainted frame on each open and
        // pane switch.
        app.configure_sets(
            Update,
            (
                InterfaceSystems,
                MapPaneSystems,
                HullPaneSystems,
                InventoryPaneSystems,
                CraftViewSystems,
                JobsPaneSystems,
                StationDealSystems,
                ShipsPaneSystems,
                StationsPaneSystems,
                ProductionPaneSystems,
                ResearchPaneSystems,
                FactionsPaneSystems,
                CommsPaneSystems,
            )
                .before(UiThemeSystems),
        );
        app.add_systems(
            Update,
            (
                // Gated on the keyboard mode inside: it answers only under
                // Normal.
                keep_shown_pane,
                toggle_interface.run_if(in_state(GameStates::Playing)),
                step_interface_pane.run_if(in_input_mode(InputMode::Normal)),
                spawn_interface_root,
                rebuild_interface_body,
                fit_card_head,
                refresh_card_head_keys,
                refresh_pane_input_hints,
                show_pane_input_hints,
                show_pane_clock,
                show_pane_balance,
                show_pane_mode_tags,
            )
                .chain()
                .in_set(InterfaceSystems),
        );
        // Before the layout, so a link that goes never has a frame on screen.
        app.add_systems(
            PostUpdate,
            hide_links_to_hidden_panes.before(UiSystems::Layout),
        );
        app.add_systems(
            OnTransition {
                exited: PauseStates::Unpaused,
                entered: PauseStates::Interface,
            },
            play_interface_toggle,
        );
        app.add_systems(
            OnTransition {
                exited: PauseStates::Interface,
                entered: PauseStates::Unpaused,
            },
            play_interface_toggle,
        );

        app.add_plugins(terminal::CommandsPlugin);
        app.add_plugins(map::MapPanePlugin);
        app.add_plugins(hull::HullPanePlugin);
        app.add_plugins(inventory::InventoryPanePlugin);
        app.add_plugins(craft::CraftViewPlugin);
        app.add_plugins(jobs::JobsPanePlugin);
        app.add_plugins(deals::StationDealsPlugin);
        app.add_plugins(ships::ShipsPanePlugin);
        app.add_plugins(slot_buy::SlotBuyPlugin);
        app.add_plugins(stations::StationsPanePlugin);
        app.add_plugins(production::ProductionPanePlugin);
        app.add_plugins(research::ResearchPanePlugin);
        app.add_plugins(factions::FactionsPanePlugin);
        app.add_plugins(comms::CommsPanePlugin);
        rename::build(app);

        // The world save reads the record at the end of the frame, as this
        // frame wrote it. A record of an interface on screen holds a leave save until
        // the record after the close, so no pane changes in between and the
        // close's clears are in it: the window's close button asks for the
        // leave save while the interface is open. A Load's record goes back
        // first, so the record written after it is the loaded one.
        #[cfg(not(target_arch = "wasm32"))]
        {
            use nova_world_base::prelude::{InterfaceRecord, ResumedInterface};
            app.init_resource::<InterfaceRecord>();
            app.add_systems(
                PostUpdate,
                (
                    record::apply_resumed_interface.run_if(resource_exists::<ResumedInterface>),
                    record::record_interface,
                )
                    .chain(),
            );
        }
    }
}

/// The TAB interface's own frame: open and close, pane switch, root and body.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InterfaceSystems;
