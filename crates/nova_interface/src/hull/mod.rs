//! The TAB interface's Hull pane: the flown ship's sections and the parts
//! the player holds blueprints of.
//!
//! Every section is addressed by a short [`SectionCode`] (`HULL-3`, `PDC-1`,
//! `TRB-1`), assigned stably per session from the section kind + a stable
//! index - the real ships use auto grid-coord `EntityId`s (`engine_port`,
//! `fuselage`) that can be long, so the code is the label handle.
//!
//! The page has two views, one shown at a time ([`HullViewType`]); the
//! Sections | Catalogue switch over the view shows only while the ship is
//! docked at a living station that refits.
//!
//! Sections is a schematic 3D view beside a side column. The viewer follows
//! the Map pane pattern: a dedicated [`Camera3d`] on its own `RenderLayers`
//! renders proxy BLOCKS (built from each section's authored
//! [`SectionCollider`](nova_ship::prelude::SectionCollider) + local
//! transform) into an offscreen image shown in the pane. Each block is
//! filled in its health tone and wrapped in a box outline (a
//! `cuboid_edges` wireframe) with a gap, so adjacent sections read apart; an
//! arrow past the foremost block marks the bow. The interactive SECTIONS
//! ride on top as projected clickable badges: the family icon, a status pip
//! and the code. Over the view stand the switch (top left), the family
//! legend (bottom left), and the key hints with Fit and Reset (bottom
//! right). Orbit the camera as the editor's looks, with the right-button
//! drag (the pad's D-pad) + wheel; `Q` picks the part of the section under
//! the pointer; `[`/`]` cycle the selection; Fit frames the whole ship at
//! the current angles, and Reset also restores the opening angles; `G`
//! toggles structural mates; `P` repairs, `B` replaces the selected
//! bindable section's input, and Delete removes the selected section while
//! docked at a station that refits, its parts back in the hold. A removal
//! that would split the ship disables Remove and fills and outlines
//! the sections that would lose the dock in red. While the repair amount
//! field has the caret, these keys type into it instead. The hints name
//! only the keys that apply now.
//!
//! The side column holds the Hull panel over the Section panel in one
//! scrolling detail, and the In progress panel at its foot (`queue`): the
//! shared craft queue, shown while it holds a craft step. The Hull panel (`panel`)
//! is the hull summary and Distress. The Section panel shows the
//! picked section: its head, Controls, Repair as the plate amount line and
//! Repair over a recipe card, and Remove; or a lost section's head,
//! Rebuild and Remove, picked on its silhouette in the view. Remove takes a
//! lost section out of the design anywhere (`delete`). Repair progress and
//! pending Rebuild appear with Cancel on the selected section. A block whose
//! verb cannot work here hides and takes no space; a verb short of a
//! resource is disabled; another cause tags it with one word
//! ([`VerbGate`](nova_ui::prelude::VerbGate)). Section verbs never sit in
//! the Hull panel.
//!
//! Repair (pane key or verb) and Rebuild raise one ordered
//! `SectionRecoveryCommand` stream (`recovery`). Repair runs as a job on the
//! game clock, spending hull plates from the player ship's `ShipInventory`.
//! Rebuild shows only while the ship is docked with a station that offers
//! Rebuild: it rebuilds at once when the free hold and the station can pay,
//! or starts a rebuild job that queues the craft of its short parts and
//! rebuilds at once when its parts are held at such a station.
//!
//! Catalogue (`catalogue`) is a parts table beside the part detail. Place
//! puts the part in hand (`HeldPart`) and returns to Sections: a ghost block
//! follows the pointer over the view, snapped to the free socket nearest it,
//! with its price or refusal tag beside it, and a click on a valid ghost
//! raises a `SectionAddCommand`. While the part is in hand the Section panel shows it
//! in a Placing block in place of the selection. With no part in hand, a
//! click on a block selects its section. Esc in Catalogue returns to
//! Sections.
//!
//! The Hull view shows the hull the player controls, ship or station, with
//! every edit; its head tag reads Station on a station. While
//! [`HullViewSubject`] names a hull (an offer's Info on the Ships pane), the
//! view draws that hull in its place, read-only: it turns, zooms and
//! selects, and every edit above is off.
//!
//! The player's fleet and its orders are in the Ships pane (`crate::ships`);
//! what the station sells as a whole is in the Ships and Stations panes
//! (`crate::stations`); stripping a docked wreck is in the Inventory pane
//! (`crate::inventory`). The side column scrolls as one viewport with the
//! wheel while the pointer is over it.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `sections` | Section codes, the live section view and the plate repair rule. |
//! | `app` | The page layout and the view switch. |
//! | `panel` | The Hull summary and the selected section's facts, actions and recovery status. |
//! | `rebuild` | The Rebuild block. |
//! | `recovery` | The Repair and Rebuild press stream and the pending rebuilds. |
//! | `queue` | The shared craft queue, including craft steps for Rebuild. |
//! | `rescue` | The Distress block: the SOS call a stranded ship places, its bar and Cancel. |
//! | `refit` | The Add action handler, its refusal tags and the refit readings. |
//! | `delete` | The Delete action: its rule, handler and gate. |
//! | `catalogue` | The Catalogue view: the parts table, the part detail and its preview. |
//! | `ghost` | The placement ghost, its callout, and the view's pointer and click. |
//! | `held` | The Section panel's Placing block for the part in hand. |
//! | `observe` | The pane's block of the channel player view, read off what the pane drew. |
//! | `scene` | The schematic 3D scene, its camera, the projected badges and the button observers. |

mod app;
mod catalogue;
mod delete;
mod ghost;
mod held;
mod observe;
mod panel;
mod queue;
mod rebind;
mod rebuild;
mod recovery;
mod refit;
// The answer moves the ship through avian's pose, which the web build has
// none of, so the web build offers no call.
#[cfg(not(target_arch = "wasm32"))]
mod rescue;
mod scene;
mod sections;

#[cfg(test)]
mod tests;

use bevy::prelude::*;
use nova_gameplay::prelude::{GameItems, GameRecipes};
use nova_hud::prelude::PreviewPlugin;
use nova_ship::prelude::{rebuild_pending_sections, HeldPart};
use nova_ui::input_mode::prelude::{in_input_mode, InputMode};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use self::rescue::*;
pub(crate) use self::{
    app::*, catalogue::*, delete::*, ghost::*, held::*, observe::observe_hull, panel::*, queue::*,
    rebind::*, rebuild::*, recovery::*, refit::*, scene::*, sections::*,
};
pub use self::{
    delete::{delete_yield_lines, LostSectionRemoveCommand, SectionDeleteCommand},
    ghost::{
        hull_ghost_aim, hull_hovered_section, hull_placement, hull_view_window_px,
        socket_lane_open, HullPlacement, HULL_GHOST_CALLOUT,
    },
    held::HULL_HELD_PANEL,
    refit::SectionAddCommand,
    scene::{
        cuboid_edges, ease_orbit_center, hull_framing, HullRuntime, HullViewType,
        HULL_BLOCK_FILL_SCALE,
    },
    sections::{
        design_section_code, HullSectionView, HullSections, HullSubjectType, HullViewSubject,
        SectionCode,
    },
};

/// Glob-import surface: `use nova_interface::hull::prelude::*`.
pub mod prelude {
    // Named by module path: each item is reachable both `pub` (here) and
    // `pub(crate)` (the module glob above), which rustc rejects as an
    // ambiguous import visibility through `super::`.
    pub use super::{
        app::{HULL_SIDE_COLUMN, HULL_VIEW_PREFIX},
        catalogue::{
            HULL_CRAFT, HULL_CRAFT_CARD, HULL_PART_FILTER_PREFIX, HULL_PART_PREFIX,
            HULL_PART_PREVIEW_SCENE, HULL_PART_PRICE, HULL_PROGRESS_PANEL,
        },
        delete::{delete_yield_lines, LostSectionRemoveCommand, SectionDeleteCommand},
        ghost::{
            hull_ghost_aim, hull_hovered_section, hull_placement, hull_view_window_px,
            socket_lane_open, HullPlacement, HULL_GHOST_CALLOUT,
        },
        held::HULL_HELD_PANEL,
        panel::{
            HULL_CONTROL, HULL_JOB_CANCEL_PREFIX, HULL_REPAIR_CARD, HULL_SECTION_HEAD, HULL_SUMMARY,
        },
        queue::HULL_QUEUE_PANEL,
        recovery::run_section_rebuild,
        refit::{run_section_add, SectionAddCommand},
        scene::{
            cuboid_edges, ease_orbit_center, hull_framing, HullRuntime, HullViewType,
            HULL_BLOCK_FILL_SCALE,
        },
        sections::{
            design_section_code, HullSectionView, HullSections, HullSubjectType, HullViewSubject,
            SectionCode,
        },
        SHIP_RADIUS_MAX, SHIP_RADIUS_MIN,
    };
}

/// Render layer the ship schematic scene lives on (isolated from the world on 0
/// and the map on 21).
const HULL_LAYER: usize = 22;
/// The ship camera renders before the command modal RTT (-20); distinct from
/// the map camera (-30) so the two never share an order even mid-teardown.
const HULL_CAMERA_ORDER: isize = -31;

/// The orbit-radius zoom clamp, shared with the hull views: one section
/// close up to the fixed reach of a hull.
pub use nova_hud::prelude::{SHIP_RADIUS_MAX, SHIP_RADIUS_MIN};
const HULL_THETA_DEFAULT: f32 = 0.7;
const HULL_PHI_DEFAULT: f32 = 0.5;
/// Exponential ease rate (1/s) for the orbit center chasing the selected
/// section. Frame-rate independent via `1 - exp(-k*dt)`; higher = snappier.
const HULL_CENTER_EASE: f32 = 9.0;

/// Drives the Hull pane's schematic scene, blips and section actions.
pub(crate) struct HullPanePlugin;

impl Plugin for HullPanePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<PreviewPlugin>() {
            app.add_plugins(PreviewPlugin);
        }
        app.init_resource::<HeldPart>();
        app.init_resource::<HullRuntime>();
        app.init_resource::<HullPartPreview>();
        app.init_resource::<HullViewSubject>();
        app.add_observer(drop_section_codes_of_hull_left);
        app.init_resource::<HullPlacementPreview>();
        app.add_message::<SectionRecoveryCommand>();
        app.add_message::<SectionAddCommand>();
        app.add_message::<SectionDeleteCommand>();
        app.add_message::<LostSectionRemoveCommand>();
        app.add_systems(PostUpdate, reconcile_held_section_codes);
        // Child labels are write-once. A Load must restore the root maps first.
        #[cfg(not(target_arch = "wasm32"))]
        let assign_codes = assign_section_codes
            .after(nova_world_base::NovaWorldBaseSystems::Resume)
            .run_if(not(resource_exists::<
                nova_world_base::prelude::WorldResumeProgress,
            >));
        #[cfg(target_arch = "wasm32")]
        let assign_codes = assign_section_codes;
        app.add_systems(
            Update,
            (
                // Split in two: one tuple holds at most twenty systems.
                (
                    assign_codes,
                    // Presses first, in write order; then `nova_ship` runs
                    // the rebuild jobs a press left waiting.
                    apply_hull_recovery_commands.before(rebuild_pending_sections),
                    // After the rebuilds: a section they brought back is no
                    // longer lost.
                    apply_hull_lost_remove_commands.after(rebuild_pending_sections),
                    apply_hull_add_commands,
                    apply_hull_delete_commands,
                    reselect_placed_section,
                    manage_hull_scene,
                    update_hull_view,
                    sync_hull_station_blocks.run_if(hull_view_editable),
                    reconcile_hull_target,
                    apply_hull_rebind,
                )
                    .chain(),
                (
                    reset_mount_for_new_part,
                    // Ungated: it drains the pointer under every input mode
                    // and acts only under Normal (see `hull_input`).
                    hull_input,
                    scroll_hull_panel,
                    drive_hull_camera,
                    update_hull_blocks,
                    update_hull_placement,
                    update_hull_delete_verdict,
                    pick_hull_part
                        .run_if(in_input_mode(InputMode::Normal))
                        .run_if(hull_view_editable),
                    sync_hull_ghost,
                    sync_hull_target_face,
                    project_hull_blips,
                    label_the_selected_section,
                    update_hull_panel,
                    update_hull_rebind_prompt,
                    sync_hull_rebind_click_guard,
                    update_hull_held_block,
                )
                    .chain(),
                (
                    update_hull_summary,
                    update_hull_section_views,
                    update_hull_rebuild_card
                        .run_if(crate::pane::no_button_held)
                        .run_if(hull_view_editable),
                    update_hull_section_job.run_if(crate::pane::no_button_held),
                    update_hull_queue
                        .run_if(crate::pane::no_button_held)
                        .run_if(resource_exists::<GameItems>),
                    #[cfg(not(target_arch = "wasm32"))]
                    update_hull_rescue
                        .run_if(hull_view_editable)
                        .run_if(hull_rescue_active),
                    update_hull_catalogue
                        .run_if(resource_exists::<GameItems>)
                        .run_if(resource_exists::<GameRecipes>),
                    manage_hull_part_preview,
                    drag_hull_part_preview,
                    restyle_hull_cameras,
                )
                    .chain(),
            )
                .chain()
                .in_set(HullPaneSystems),
        );
        // Reads the sections this frame lost or got back; the HUD draws the
        // chip it sets in the same frame. The HUD plugin owns the resource;
        // a headless rig without it draws no chip. Outside an open-world
        // session the system runs only while the chip is still shown, so
        // session exit clears it in one pass and idle frames skip it.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            show_call_sos_objective
                .run_if(sos_objective_active)
                .after(nova_ship::prelude::SpaceshipSectionSystems)
                .before(nova_hud::prelude::NovaHudSystems),
        );
        // The part preview's socket marks. Gated like the Parts gallery's
        // group: registering one adds render-side systems a headless app
        // has neither the plugin nor the assets for.
        if app.is_plugin_added::<bevy::gizmos::GizmoPlugin>() {
            app.insert_gizmo_config(HullPartGizmos, hull_part_gizmo_config());
            app.add_systems(
                Update,
                draw_hull_part_sockets
                    .after(drag_hull_part_preview)
                    .in_set(HullPaneSystems),
            );
        }
    }
}

/// System set for the Hull pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct HullPaneSystems;
