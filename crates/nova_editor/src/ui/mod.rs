//! The editor UI: a top bar of context actions over a left rail holding the
//! Scene tree, plus the placement readout. The theme + shared button widgets
//! live in `nova_ui`; `rail` holds the editor-specific rows and this module
//! assembles them into the scene.
//!
//! The layout is split by QUESTION: the top bar answers "where am I and what
//! can I do here" (breadcrumb + per-context actions), the rail answers "what
//! does the document hold" (the tree, and the edited ship's settings), and the
//! `inspector` on the right answers "what is THIS one". Parts are picked in the
//! `gallery`.

pub(crate) mod add_menu;
pub(crate) mod asset_files;
pub(crate) mod assets;
pub(crate) mod browser;
pub(crate) mod callout;
pub(crate) mod canvas;
pub(crate) mod files;
pub(crate) mod hierarchy;
pub(crate) mod hub;
pub(crate) mod inspector;
pub(crate) mod layer;
pub(crate) mod list_field;
pub(crate) mod log;
pub(crate) mod menu;
pub(crate) mod menu_context;
// The Package window. The web has no store to package from.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod package;
pub(crate) mod pick;
pub(crate) mod picker;
pub(crate) mod plate;
pub(crate) mod rail;
pub(crate) mod row_copy;
pub(crate) mod section_kind;
pub(crate) mod settings;
pub(crate) mod shell;
pub(crate) mod stage_menu;
pub(crate) mod thumbnail;
pub(crate) mod window;

use bevy::{
    ecs::{
        relationship::{RelatedSpawner, RelatedSpawnerCommands},
        spawn::SpawnWith,
    },
    picking::{hover::Hovered, mesh_picking::MeshPickingCamera},
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{observe, Activate},
};
use nova_assets::prelude::*;
use nova_scenario::prelude::ScenarioObjectKind;
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{
        button, key_chip, panel, scroll_bar, scroll_column, scroll_row, scroll_viewport, separator,
        tab, tab_strip, text_field, tree_row, window_root, ButtonSpec, DoubleClick,
        IconButtonArmed, IconButtonType, InputMode, TextFieldSpec, TextFieldValue, Tooltip,
        TreeRowSpec, UiText,
    },
    theme,
    theme::{density, ActiveUiTheme, UiColorType},
    widget::{
        checkbox_glyph,
        metrics::{GAP_L, PAD_X},
        ButtonCueType, Selected, ThemedCheckbox, ThemedRadius, ThemedText,
    },
};
use nova_wfc::prelude::{WfcPlan, WfcZone};

use crate::{
    asset::{item_name, AssetNode, AssetPartType, ItemUseNode, SocketNode},
    bundle::{ask_to_save, ask_to_save_copy},
    camera::EditorRig,
    clipboard::{copy_item, duplicate_item, paste_item},
    config::{
        EditorCamera, EditorKeyLegend, EditorOverlays, EditorRail, EditorSays, EditorStatus,
        EditorViewType, HullPlanLine, PartChoice, PartList, PartTick, PartZoneChip,
        PlacementStatus, PlayButton, SceneList, SceneRow, SelectedNode, ShipReadout,
        ShipReadoutNote, ShipSettings, SkinToggleCheckbox, StyleChoice, StyleList, StyleSwatch,
        ViewTabButton,
    },
    event::{Expanded, ScriptNodes},
    frame::{ask_for, on_frame_selection, on_view_preset, FrameRequest, ViewAngle, ViewPresetItem},
    gallery::{gallery_host, EditorChrome},
    generate::{bow_gun, main_engine, Drawn, HullSeed},
    glyph::{object_mark, section_mark, ship_mark, OPEN, SCENARIO, SHUT},
    history::{commit_edit, delete_node, redo_item, undo_item},
    keybind::{on_rebind_action, EditorRebind},
    node::{
        id_order, objects_of, sections_of, split_ordinal, EditContext, NodeId, ObjectNode,
        ObjectNodes, ScenarioNode, SectionNode, SectionNodes, ShipNode, ShipNodes,
    },
    placement::{
        cycle_armed_socket, deletable, delete_selected_node, put_armed_part_down, roll_armed_part,
        DeletableNode,
    },
    project::{
        package::on_package_item,
        ship::{open_ship_node, placed_design},
        trail::DocumentTrail,
        verbs::{add_scenario, pressed},
        DocumentType, ModProject,
    },
    selection::{select_all_item, toggling},
    tool::StageTool,
    ui::{
        add_menu::on_add_menu_button,
        browser::{spawn_browser, ShipPaneData},
        callout::placement_callout,
        hierarchy::{filtered_rows, on_scene_row_menu, row_range, HierarchyFilter},
        inspector::{inspector_empty, inspector_panel, inspector_tooltip},
        menu::{
            menu_bar_slot, menu_dropdown_node, menu_item_row, menu_scrim, menu_z, on_menu_button,
            on_menu_scrim, toggle_all_fields, toggle_handle_space, toggle_ids, toggle_key_legend,
            toggle_link_points, toggle_object_volumes, toggle_world_grid, MenuDropdown,
            MenuHistoryItem, MenuId, MenuLead, MenuTail, OpenMenu, ViewToggle,
        },
        menu_context::{MenuSeparator, MenuVerbType},
        plate::plate_layer,
        rail::{next_zone, row_trash, scene_tooltip, zone_label, SceneRowHint, SceneRowTrash},
        settings::on_mod_settings_item,
        shell::{script_detail, script_mount, spawn_foot, spawn_top_bar, stage},
        window::{window_layer, DestructiveVerb},
    },
    ExampleStates,
};

/// The top bar's title word.
#[derive(Component)]
pub(crate) struct EditorTitle;

/// Say which mod is open, which asset of it, and which ship the editor stands
/// in.
pub(crate) fn sync_editor_title(
    project: Option<Res<ModProject>>,
    context: Res<EditContext>,
    ships: Query<(&ShipNode, &NodeId)>,
    mut titles: Query<&mut Text, With<EditorTitle>>,
) {
    let Some(project) = project else {
        return;
    };
    let name = project.data.meta.name.as_str();
    let name = if name.is_empty() { "New Mod" } else { name };
    let mut line = match project.data.open_name() {
        Some(open) => format!("{name} / {open}"),
        None => name.to_string(),
    };
    if let Some((ship, id)) = context.ship().and_then(|ship| ships.get(ship).ok()) {
        let (label, ordinal) = tree_text(&ship.name, &id.0);
        line = format!("{line} / {} {ordinal}", label)
            .trim_end()
            .to_string();
    }
    for mut title in &mut titles {
        if title.0 != line {
            title.0.clone_from(&line);
        }
    }
}

/// The menu bar. Every entry drops a real list: a greyed placeholder says the
/// editor has menus while answering no press at all.
pub(super) fn spawn_menu_bar(left: &mut RelatedSpawnerCommands<ChildOf>) {
    left.spawn((
        Name::new("Editor Menu Bar"),
        // The bar's own control gap: every button pair on the top bar stands
        // GAP_S apart, and its groups split on a rule.
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(density::GAP_S),
            ..default()
        },
    ))
    .with_children(|menus| {
        for menu in [
            MenuId::File,
            MenuId::Edit,
            MenuId::View,
            MenuId::Add,
            MenuId::Ship,
        ] {
            menus
                .spawn((
                    Name::new(format!("{} Menu Slot", menu.label())),
                    MenuVerbType::Menu(menu),
                    menu_bar_slot(),
                ))
                .with_children(|slot| {
                    let mut bar_button = slot.spawn((
                        Name::new(format!("{} Menu Button", menu.label())),
                        menu,
                        button(ButtonSpec::control(menu.label()).ghost()),
                    ));
                    if menu == MenuId::Add {
                        // A cascading menu under the button, not a dropdown.
                        bar_button.insert(observe(on_add_menu_button));
                        return;
                    }
                    bar_button.insert(observe(on_menu_button));
                    slot.spawn((
                        Name::new(format!("{} Menu", menu.label())),
                        MenuDropdown,
                        menu,
                        menu_z(),
                        menu_dropdown_node(),
                        ThemedRadius::control(),
                        panel(),
                    ))
                    .with_children(|items| build_menu(items, menu));
                });
        }
    });
}

/// The view switch: a tab per view of the open document. Every view has its
/// tab here, and [`sync_view_tabs`] shows only those of the open document.
pub(super) fn spawn_view_tabs(bar: &mut RelatedSpawnerCommands<ChildOf>) {
    bar.spawn((Name::new("View Tabs"), tab_strip()))
        .with_children(|strip| {
            for view in EditorViewType::ALL {
                let mut entity = strip.spawn((
                    Name::new(format!("View Tab {}", view.label())),
                    tab(view.label(), false),
                    ViewTabButton(view),
                    ButtonCueType::Owned,
                    observe(on_view_tab),
                ));
                // The mark is the state the row reconciler paints from.
                if view == EditorViewType::default() {
                    entity.insert(Selected);
                }
            }
        });
}

/// File > New Scenario: a blank scenario joins the mod and opens. It loses
/// nothing, so it asks nothing; undo takes it back.
fn on_new_scenario_item(_activate: On<Activate>, mut commands: Commands) {
    commands.queue(|world: &mut World| pressed(world, add_scenario));
}

/// Fill one dropdown.
///
/// The whole menu bar in one place, so what the editor can do reads as a list
/// rather than as four `with_children` blocks buried in the bar's layout.
///
/// Which rows show, grey or hide is not decided here: each row carries its
/// verb, and `menu_context::verb_state` decides it from the open document and
/// view.
fn build_menu(items: &mut RelatedSpawnerCommands<ChildOf>, menu: MenuId) {
    match menu {
        MenuId::File => {
            // The rows that can lose work do not DO anything: they put the
            // question up (see `crate::ui::window::DestructiveVerb`), and the
            // window's own button carries the verb.
            items.spawn((
                Name::new("New Mod Item"),
                DestructiveVerb::Hub,
                menu_item_row("New Mod", MenuLead::None, MenuTail::None),
            ));
            items.spawn((
                Name::new("Open Mod Item"),
                DestructiveVerb::Hub,
                menu_item_row("Open Mod", MenuLead::None, MenuTail::None),
            ));
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("New Scenario Item"),
                menu_item_row("New Scenario", MenuLead::None, MenuTail::None),
                ButtonCueType::Owned,
                observe(on_new_scenario_item),
            ));
            items.spawn((
                Name::new("Save Item"),
                menu_item_row("Save", MenuLead::None, MenuTail::Key("Ctrl+S")),
                ButtonCueType::Owned,
                observe(ask_to_save),
            ));
            items.spawn((
                Name::new("Save As Copy Item"),
                menu_item_row("Save As Copy", MenuLead::None, MenuTail::None),
                observe(ask_to_save_copy),
            ));
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("Mod Settings Item"),
                menu_item_row("Mod Settings", MenuLead::None, MenuTail::None),
                observe(on_mod_settings_item),
            ));
            items.spawn((
                Name::new("Package Item"),
                menu_item_row("Package", MenuLead::None, MenuTail::None),
                ButtonCueType::Owned,
                observe(on_package_item),
            ));
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("Back To Main Menu Item"),
                DestructiveVerb::MainMenu,
                menu_item_row("Back to Main Menu", MenuLead::None, MenuTail::None),
            ));
        }
        MenuId::Edit => {
            items.spawn((
                Name::new("Undo Item"),
                MenuHistoryItem::Undo,
                menu_item_row("Undo", MenuLead::None, MenuTail::Key("Ctrl+Z")),
                InteractionDisabled,
                observe(undo_item),
            ));
            items.spawn((
                Name::new("Redo Item"),
                MenuHistoryItem::Redo,
                menu_item_row("Redo", MenuLead::None, MenuTail::Key("Ctrl+Y")),
                InteractionDisabled,
                observe(redo_item),
            ));
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("Copy Item"),
                MenuVerbType::Copy,
                menu_item_row("Copy", MenuLead::None, MenuTail::Key("Ctrl+C")),
                ButtonCueType::Owned,
                observe(copy_item),
            ));
            items.spawn((
                Name::new("Paste Item"),
                MenuVerbType::Paste,
                menu_item_row("Paste", MenuLead::None, MenuTail::Key("Ctrl+V")),
                ButtonCueType::Owned,
                observe(paste_item),
            ));
            items.spawn((
                Name::new("Duplicate Item"),
                MenuVerbType::Duplicate,
                menu_item_row("Duplicate", MenuLead::None, MenuTail::Key("Ctrl+D")),
                ButtonCueType::Owned,
                observe(duplicate_item),
            ));
            items.spawn((
                Name::new("Delete Item"),
                MenuVerbType::Delete,
                menu_item_row("Delete", MenuLead::None, MenuTail::Key("Del")),
                // A delete plays the editor's own removal cue.
                ButtonCueType::Owned,
                observe(delete_selected_node),
            ));
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("Select All Item"),
                MenuVerbType::SelectAll,
                menu_item_row("Select All", MenuLead::None, MenuTail::Key("Ctrl+A")),
                observe(select_all_item),
            ));
        }
        MenuId::View => {
            for (name, label, toggle, key, verb) in [
                ("Hierarchy", "Hierarchy", ViewToggle::Hierarchy, "Ctrl+1", 0),
                ("Inspector", "Inspector", ViewToggle::Inspector, "Ctrl+2", 1),
                ("Browser", "Browser", ViewToggle::Browser, "Ctrl+3", 2),
            ] {
                let mut row = items.spawn((
                    Name::new(format!("{name} Panel Item")),
                    toggle,
                    menu_item_row(label, MenuLead::Toggle, MenuTail::Key(key)),
                ));
                match verb {
                    0 => row.insert(observe(shell::toggle_hierarchy)),
                    1 => row.insert(observe(shell::toggle_inspector)),
                    _ => row.insert(observe(shell::toggle_browser)),
                };
            }
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("Handle Axes Item"),
                MenuVerbType::HandleAxes,
                menu_item_row("Local Axes", MenuLead::Toggle, MenuTail::Key("X")),
                ViewToggle::LocalAxes,
                observe(toggle_handle_space),
            ));
            items.spawn((
                Name::new("Key Legend Item"),
                MenuVerbType::KeyLegend,
                ViewToggle::KeyLegend,
                menu_item_row("Key Legend", MenuLead::Toggle, MenuTail::None),
                observe(toggle_key_legend),
            ));
            items.spawn((
                Name::new("Link Points Item"),
                MenuVerbType::LinkPoints,
                ViewToggle::LinkPoints,
                menu_item_row("Link Points", MenuLead::Toggle, MenuTail::None),
                observe(toggle_link_points),
            ));
            items.spawn((
                Name::new("World Grid Item"),
                MenuVerbType::WorldGrid,
                ViewToggle::WorldGrid,
                menu_item_row("World Grid", MenuLead::Toggle, MenuTail::None),
                observe(toggle_world_grid),
            ));
            items.spawn((
                Name::new("Object Volumes Item"),
                MenuVerbType::ObjectVolumes,
                ViewToggle::ObjectVolumes,
                menu_item_row("Object Volumes", MenuLead::Toggle, MenuTail::None),
                observe(toggle_object_volumes),
            ));
            // The inspector's own view, in the menu that holds the stage's:
            // both answer "what am I being shown", and the panel had no other
            // place to say that it is showing a selection rather than
            // everything.
            items.spawn((
                Name::new("All Fields Item"),
                ViewToggle::AllFields,
                menu_item_row("All Fields", MenuLead::Toggle, MenuTail::None),
                observe(toggle_all_fields),
            ));
            // And the tree's: an event names the nodes it fires on by id, so
            // wiring one up is the one job where the names are in the way.
            items.spawn((
                Name::new("Ids Item"),
                MenuVerbType::Ids,
                ViewToggle::Ids,
                menu_item_row("Ids", MenuLead::Toggle, MenuTail::None),
                observe(toggle_ids),
            ));
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("Frame Selection Item"),
                MenuVerbType::Frame,
                menu_item_row("Frame Selection", MenuLead::None, MenuTail::Key("F")),
                observe(on_frame_selection),
            ));
            // The axis views, under the one that frames: they answer the same
            // question - put the camera on this - and differ only in where
            // they answer it from. Sockets are axis-aligned, so this is how a
            // builder checks a mate went where they meant it to.
            for angle in ViewAngle::PRESETS {
                items.spawn((
                    Name::new(format!("{} View Item", angle.label())),
                    MenuVerbType::Frame,
                    ViewPresetItem(angle),
                    menu_item_row(angle.label(), MenuLead::None, MenuTail::None),
                    observe(on_view_preset),
                ));
            }
        }
        MenuId::Ship => {
            // These verbs belong to the ship you are inside, not to the
            // screen, so they hang under the one menu that says so, and the
            // menu shows only in a ship.
            items.spawn((
                Name::new("Parts Item"),
                MenuVerbType::Parts,
                GalleryAction::Open,
                menu_item_row("Parts...", MenuLead::None, MenuTail::Key("Tab")),
            ));
            items.spawn((MenuSeparator, separator()));
            // The pose verbs. They live only in a legend View can switch off,
            // and R and F are named nowhere else in the editor - so they get
            // rows, greyed until there is a part in hand for them to turn.
            items.spawn((
                Name::new("Roll The Part Item"),
                MenuVerbType::PosePart,
                menu_item_row(
                    "Roll the Part (Shift+R back)",
                    MenuLead::None,
                    MenuTail::Key("R"),
                ),
                // A pose step plays the editor's own detent cue.
                ButtonCueType::Owned,
                observe(roll_armed_part),
            ));
            items.spawn((
                Name::new("Cycle The Socket Item"),
                MenuVerbType::PosePart,
                menu_item_row(
                    "Cycle the Socket (Shift+F back)",
                    MenuLead::None,
                    MenuTail::Key("F"),
                ),
                ButtonCueType::Owned,
                observe(cycle_armed_socket),
            ));
            items.spawn((
                Name::new("Put The Part Down Item"),
                MenuVerbType::PosePart,
                menu_item_row("Put the Part Down", MenuLead::None, MenuTail::Key("Esc")),
                observe(put_armed_part_down),
            ));
            items.spawn((MenuSeparator, separator()));
            items.spawn((
                Name::new("Rebind Key Item"),
                MenuVerbType::Rebind,
                menu_item_row("Rebind Key...", MenuLead::None, MenuTail::None),
                observe(on_rebind_action),
            ));
        }
        // Add is a cascading menu of its own: see `add_menu`.
        MenuId::Add => {}
    }
}

/// The ship the rail is reporting on, or `None` out in the scenario context.
fn edited_ship<'a>(context: &EditContext, ships: &'a Query<&ShipNode>) -> Option<&'a ShipNode> {
    ships.get(context.ship()?).ok()
}

/// What the Play button says when it can be pressed, and when it cannot.
///
/// The greyed form names the way out rather than only the refusal: Play
/// compiles the WHOLE document, and the one thing that stops it is standing
/// inside a ship.
pub(super) const PLAY_LABEL: &str = "Play";
const PLAY_BLOCKED: &str = "Play flies a scenario: go Back to one first.";

/// Left rail width (px). Bounded by screen centre on the narrowest window,
/// where the editor preview ship projects: a UI panel over that point would
/// block the placement raycast. 240 here and 300 of Inspector keep the centre
/// inside the stage down to a 760px window.
pub(crate) const RAIL_W: f32 = 240.0;

/// The side padding of an editor list row: the kit's tool field side padding,
/// so a row's text starts on the x of the filter field's text above it.
pub(crate) const ROW_PAD_X: f32 = 6.0;

/// The vertical padding of a hint panel beside a row or a part: the kit
/// tooltip's, so every hint the editor raises reads as the same panel.
pub(crate) const HINT_PAD_Y: f32 = 5.0;

/// A hint panel's padding: [`PAD_X`] at the sides, [`HINT_PAD_Y`] over and
/// under.
pub(crate) fn hint_padding() -> UiRect {
    UiRect::axes(px(PAD_X), px(HINT_PAD_Y))
}

/// The padding of a label chip hung on the stage (a node's name plate, a
/// section's key, the tool line): a tag's, [`GAP_S`](density::GAP_S) at the
/// sides and none over the text.
pub(crate) fn stage_chip_padding() -> UiRect {
    UiRect::axes(px(density::GAP_S), px(0))
}

/// How many digits the seed field takes: `u64::MAX` is twenty of them, and a
/// field that stops one short would refuse a seed the generator accepts.
pub(super) const SEED_DIGITS: usize = 20;

/// How much of its own colour a style row keeps while the skin is off. Enough
/// to read as the same list, not enough to be mistaken for the live one.
const GREYED_STYLE_ALPHA: f32 = 0.3;

/// Readout type size (px). The block lines its values up on a monospace column,
/// so it must not WRAP: at 11px the longest line (`Turn   5.23 rad/s2`) is
/// 119px, which fit even the old 130px rail and has room to spare in this one.
const READOUT_TEXT: f32 = 11.0;

/// Register the UI's observers (button colours, selection). The per-state
/// systems and the `HeldPart` setting observer are wired by the plugin,
/// which owns those types.
pub(crate) fn register(app: &mut App) {
    // The menu and gameplay want the same app-global UI wiring; whoever gets
    // there first adds it.
    if !app.is_plugin_added::<nova_ui::NovaUiPlugin>() {
        app.add_plugins(nova_ui::NovaUiPlugin);
    }
}

pub(crate) fn setup_editor_scene(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    styles: Res<GameStyles>,
    sections: Res<GameSections>,
    seed: Res<HullSeed>,
    context: Res<EditContext>,
    q_ships: Query<&ShipNode>,
) {
    // The rail is built for the ship the editor opens on. With none entered the
    // checkbox starts bare, which is what a fresh ship is.
    let skinned = edited_ship(&context, &q_ships).is_some_and(|ship| ship.skin);
    let ship_pane = ShipPaneData {
        skinned,
        styles: listed_styles(&styles),
        parts: listed_parts(&sections),
        seed: seed.0,
    };
    // Key + rim, the same bearings the parts viewer lights its turntable with.
    // One light shining straight down puts every vertical face of every part in
    // flat shadow - fine for a ship seen from above, wrong for the gallery, where
    // the part IS the tile.
    commands.spawn((
        DespawnOnExit(ExampleStates::Editor),
        Name::new("Editor Key Light"),
        DirectionalLight {
            illuminance: 9_000.0,
            ..default()
        },
        Transform::from_xyz(-6.0, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        DespawnOnExit(ExampleStates::Editor),
        Name::new("Editor Rim Light"),
        DirectionalLight {
            illuminance: 2_500.0,
            ..default()
        },
        Transform::from_xyz(5.0, -2.0, -7.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let camera = commands
        .spawn((
            DespawnOnExit(ExampleStates::Editor),
            Name::new("Editor Camera"),
            Camera3d::default(),
            PostProcessingCamera,
            EditorRig::default(),
            // Opt in to mesh picking, which the transform gizmo rides on (see
            // `crate::gizmo`). The stage itself is picked through avian's
            // colliders, so this camera answers the pointer twice - once per
            // backend - and the nearer hit wins.
            MeshPickingCamera,
            // The gallery parks this camera on its own stage while it is open, so
            // it needs a handle that does not assume a single Camera3d.
            EditorCamera,
            Transform::from_xyz(0.0, 5.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
            // Modelled parts are flat-Kd meshes; a touch of ambient keeps their
            // shadow side readable without washing out the key light's form.
            AmbientLight {
                color: Color::WHITE,
                brightness: 220.0,
                affects_lightmapped_meshes: true,
            },
            // Direct SkyboxConfig insert (no PendingSkyboxSwap) is safe
            // because `game_assets.cubemap` already has its Cube view.
            // `prepare_cubemap_view` (nova_assets) sets it at startup, before any
            // camera spawns, so the SkyboxPlugin observer - which only sets the
            // view on its single-layer fallback branch - sees a ready 6-layer + Cube
            // image and just attaches Skybox. Pinned by
            // prepare_cubemap_view_sets_cube_view_on_the_game_assets_cubemap.
            SkyboxConfig {
                cubemap: game_assets.cubemap.clone(),
                brightness: 1000.0,
            },
        ))
        .id();
    // The parts gallery lays itself out over the whole window and draws its
    // tiles through this camera, parked on the stage while it is up.
    commands.spawn(gallery_host(camera));

    commands
        .spawn((
            DespawnOnExit(ExampleStates::Editor),
            Name::new("Editor Root"),
            // The gallery hides the whole top bar + rail while it is up.
            EditorChrome,
            // Pass pointer events through the empty area to the 3D scene, so
            // building is not blocked; the top bar and rail panels still block.
            Pickable {
                should_block_lower: false,
                is_hoverable: false,
            },
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                ..window_root()
            },
        ))
        .with_children(|root| {
            spawn_top_bar(root);

            // The catcher an open menu drops behind itself. A sibling of the
            // bar rather than a child of it, because "anywhere else" includes
            // the rail and the viewport.
            root.spawn((menu_scrim(), observe(on_menu_scrim)));

            // Everything between the toolbar and the browser: the Hierarchy on
            // the left, the stage in the middle, the Inspector on the right.
            root.spawn((
                Name::new("Editor Content"),
                Pickable {
                    should_block_lower: false,
                    is_hoverable: false,
                },
                // The panels claim their rung rather than inheriting one from
                // where they happen to sit in the tree: what the stage hangs
                // on a node is spawned from four other modules, and the rail
                // has to cover all of it. See `crate::ui::layer`.
                GlobalZIndex(layer::CHROME_Z),
                Node {
                    width: percent(100),
                    flex_grow: 1.0,
                    // Allowed to SHRINK below its content. Without this a tall
                    // child - an inspector on a turret's joint tree - grows the
                    // row past the bottom of the screen instead of being given
                    // a box to scroll inside.
                    min_height: px(0),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Stretch,
                    justify_content: JustifyContent::FlexStart,
                    ..default()
                },
            ))
            .with_children(|content| {
                content
                    .spawn((
                        Name::new("Editor Rail"),
                        EditorRail,
                        Node {
                            width: px(RAIL_W),
                            // The rail keeps its width: the panels beside it
                            // must not hand their pressure to the tree.
                            flex_shrink: 0.0,
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Stretch,
                            row_gap: px(density::GAP_S),
                            padding: UiRect::all(px(density::PANEL_PAD)),
                            border: UiRect::right(px(theme::BORDER_W)),
                            ..default()
                        },
                        panel(),
                    ))
                    .with_children(|column| {
                        column.spawn((
                            Name::new("Hierarchy Filter"),
                            HierarchyFilter,
                            text_field(
                                TextFieldSpec::new("")
                                    .placeholder("filter the tree")
                                    .max_chars(40)
                                    .tool(),
                            ),
                        ));
                        // The rows are `sync_scene_list`'s, because what is
                        // listed depends on where the editor stands, on the tab
                        // and on the filter.
                        column
                            .spawn((Name::new("Editor Rail Scroll"), scroll_row()))
                            .with_children(|row| {
                                row.spawn((
                                    Name::new("Editor Rail Column"),
                                    Node {
                                        align_items: AlignItems::Stretch,
                                        ..scroll_column()
                                    },
                                    scroll_viewport(),
                                ))
                                .with_child((
                                    Name::new("Scene List"),
                                    SceneList,
                                    rail_list_node(),
                                ));
                                row.spawn((Name::new("Rail Scrollbar"), scroll_bar()));
                            });
                        // The engineer readout: properties of the hull being
                        // built. Pinned under the tree, because it moves with
                        // every part placed and is what a builder watches.
                        column
                            .spawn((
                                Name::new("Ship Settings"),
                                ShipSettings,
                                Node {
                                    width: percent(100),
                                    flex_direction: FlexDirection::Column,
                                    align_items: AlignItems::Stretch,
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            ))
                            .with_children(|settings| {
                                settings.spawn(separator());
                                settings.spawn((
                                    Name::new("Ship Readout"),
                                    ShipReadout,
                                    UiText,
                                    Text::new(""),
                                    TextFont {
                                        font_size: FontSize::Px(READOUT_TEXT),
                                        ..default()
                                    },
                                    TextColor(Color::NONE),
                                    ThemedText::new(UiColorType::Text),
                                    Node {
                                        margin: UiRect::top(px(density::GAP_S)),
                                        ..default()
                                    },
                                ));
                                // The remedy, under the numbers it is about.
                                settings.spawn((
                                    Name::new("Ship Readout Note"),
                                    ShipReadoutNote,
                                    UiText,
                                    Text::new(""),
                                    TextFont {
                                        font_size: FontSize::Px(11.0),
                                        ..default()
                                    },
                                    TextColor(Color::NONE),
                                    ThemedText::new(UiColorType::TextMuted),
                                ));
                            });
                    });
                content.spawn(stage());
                content.spawn(script_mount()).with_children(|mount| {
                    canvas::spawn_canvas_area(mount);
                    mount.spawn(script_detail()).with_children(|detail| {
                        detail.spawn(inspector_panel());
                        detail.spawn(inspector_empty());
                    });
                });
            });

            spawn_browser(root, &ship_pane);

            // Contextual (see `sync_key_legend`): a builder holding a part needs
            // the pose keys, and one in select mode needs to be told the
            // pipette exists. One line: `fit_hints` drops what does not fit,
            // and the hints are ordered with the gestures a builder is about to
            // make first. The wrap and the clip are the backstop for a cell the
            // budget got wrong: it loses a whole cell, never half a word.
            spawn_foot(
                root,
                (
                    Name::new("Editor Key Legend"),
                    EditorKeyLegend,
                    Node {
                        flex_grow: 1.0,
                        flex_basis: px(0),
                        min_width: px(0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::FlexEnd,
                        align_items: AlignItems::Center,
                        align_content: AlignContent::FlexStart,
                        column_gap: px(LEGEND_GAP),
                        // Past the clip, so no sliver of the second line shows.
                        row_gap: px(LEGEND_MAX_H),
                        max_height: px(LEGEND_MAX_H),
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    Children::spawn(SpawnWith(move |cells: &mut RelatedSpawner<ChildOf>| {
                        cells.spawn(legend_mode_cell());
                        for index in 0..LEGEND_CELLS {
                            cells.spawn(legend_cell(index));
                        }
                    })),
                ),
            );

            // Positioned against the screen, so they hang off the root. The
            // windows stand above everything else the editor draws, and the
            // hints above the windows.
            root.spawn(scene_tooltip());
            root.spawn(inspector_tooltip());
            root.spawn(placement_callout());
            root.spawn(plate_layer());
            root.spawn(window_layer());
        });
}

/// Flip the skin on or off.
///
/// Show or hide cladding in the viewport without changing the saved design.
pub(crate) fn on_skin_toggle(
    _activate: On<Activate>,
    mut commands: Commands,
    context: Res<EditContext>,
    mut q_ships: Query<&mut ShipNode>,
) {
    let Some(ship) = context.ship() else {
        return;
    };
    if let Ok(mut ship) = q_ships.get_mut(ship) {
        ship.skin = !ship.skin;
        commit_edit(&mut commands, "Toggle Skin");
    }
}

/// The style rows to build, out of the MERGED catalog - so a mod's style is
/// listed beside the base ones without the editor knowing any id.
///
/// The colour is the paint the style puts on a hull's TOP surface, which is the
/// face the build view mostly shows. Every style has one - a palette dresses
/// both surfaces that are ever in shot - so the row is never a guessed colour.
fn listed_styles(styles: &GameStyles) -> Vec<(String, String, Color)> {
    styles
        .iter()
        .map(|style| {
            (
                style.id.clone(),
                style.name.clone(),
                style.palette.top.color,
            )
        })
        .collect()
}

/// The rows the Generate block's draw list is built from: every section in the
/// MERGED catalog, and whether the standard plan already draws it.
///
/// The whole catalog rather than the plan's own parts, because a plan that
/// names a part it cannot lay does not BUILD - so a list read off one could
/// never offer the parts a builder most wants to try. Ticking one of those is
/// an experiment the collapse either runs or refuses in a line; both answers
/// are better than a row that does not exist. A mod's section is on the list
/// for the same reason, and starts unticked because nothing prices it.
///
/// The standard plan's own draw starts ticked, so pressing Generate without
/// touching the list rolls the ship the base game rolls.
fn listed_parts(sections: &GameSections) -> Vec<(String, String, bool, Option<WfcZone>)> {
    let base = WfcPlan::standard_hull(sections);
    let drawn = base.as_ref().map_or(&[][..], |plan| plan.parts.as_slice());
    sections
        .iter()
        .map(|section| {
            let priced = drawn.iter().find(|part| part.prototype == section.base.id);
            (
                section.base.id.clone(),
                section.base.name.clone(),
                priced.is_some(),
                priced.and_then(|part| part.zone),
            )
        })
        .collect()
}

/// Tick or untick one part of the draw.
///
/// The row IS the setting - see [`PartChoice`] - so the press writes the mark
/// and nothing else has to be told.
pub(crate) fn on_part_choice(
    activate: On<Activate>,
    mut commands: Commands,
    rows: Query<Has<Selected>, With<PartChoice>>,
) {
    let Ok(ticked) = rows.get(activate.entity) else {
        return;
    };
    if ticked {
        commands.entity(activate.entity).remove::<Selected>();
    } else {
        commands.entity(activate.entity).insert(Selected);
    }
}

/// Cycle one part's ZONE: where on the hull the collapse may stand it.
///
/// The chip is inside the row, and both are buttons. This is safe because
/// [`on_part_choice`] above rules on `activate.entity` - the button the press
/// names - rather than on the entity the observer happens to hang off, so a
/// press on the chip is not also a press on the tick.
pub(crate) fn on_part_zone(
    activate: On<Activate>,
    chips: Query<&ChildOf, With<PartZoneChip>>,
    mut rows: Query<&mut PartChoice>,
) {
    let Ok(parent) = chips.get(activate.entity) else {
        return;
    };
    let Ok(mut choice) = rows.get_mut(parent.parent()) else {
        return;
    };
    choice.zone = next_zone(choice.zone);
}

/// Write each part row's zone chip from its mark: the label, and whether the
/// chip is there at all.
///
/// Shown only while the row is ticked, for the reason [`zone_chip`] gives. Like
/// [`sync_part_ticks`] this compares before writing rather than gating on a
/// change, because the rows are spawned on entering the editor, which need not
/// be a frame anything was ticked on.
pub(crate) fn sync_part_zones(
    rows: Query<(&PartChoice, Has<Selected>, &Children)>,
    mut chips: Query<(&mut Node, &Children), With<PartZoneChip>>,
    mut labels: Query<&mut Text, Without<PartZoneChip>>,
) {
    for (choice, ticked, children) in &rows {
        for child in children {
            let Ok((mut node, chip)) = chips.get_mut(*child) else {
                continue;
            };
            let display = if ticked { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
            for label in chip {
                if let Ok(mut text) = labels.get_mut(*label) {
                    let wanted = zone_label(choice.zone);
                    if text.0 != wanted {
                        text.0 = wanted.to_string();
                    }
                }
            }
        }
    }
}

/// True while the GENERATE block is on screen.
///
/// The block is spawned with the rail and hidden with `Display::None`, so the
/// query behind it is never empty and only the context says whether anything
/// there would be read. See [`sync_context_panels`], which is what shows it.
pub(crate) fn a_ship_is_entered(context: Res<EditContext>) -> bool {
    context.ship().is_some()
}

/// Write the HULL PLAN line: which prototype fills each SEEDED role of the
/// hull the ticks add up to.
///
/// The seeded roles are not in the draw list and cannot be: a role is one part,
/// and the list is a set of many. They are DERIVED from the ticks - the biggest
/// ticked drive is the main engine, the biggest ticked spinal gun is the bow
/// gun - so a builder gets them without learning a second control, and this
/// line is what tells them it happened.
///
/// GATED on the block being shown, unlike the compare-and-write reconcilers
/// beside it: this walks every ticked row and formats a string, which is too
/// much to build each frame for a line that is not on screen.
pub(crate) fn sync_hull_plan(
    sections: Option<Res<GameSections>>,
    rows: Query<(&PartChoice, Has<Selected>)>,
    mut lines: Query<&mut Text, With<HullPlanLine>>,
) {
    let Some(sections) = sections.as_deref() else {
        return;
    };
    let drawn: Vec<Drawn> = rows
        .iter()
        .filter(|(_, ticked)| *ticked)
        .map(|(choice, _)| Drawn {
            prototype: choice.prototype.clone(),
            zone: choice.zone,
        })
        .collect();
    let named = |id: Option<&str>| {
        id.and_then(|id| sections.get_section(id))
            .map_or_else(|| "-".to_string(), |config| config.base.name.clone())
    };
    // The two roles the TICKS decide. The keel and the bridge are the standard
    // plan's and are the same on every hull, so naming them here would cost two
    // lines of a narrow rail to say nothing.
    let standard = WfcPlan::standard_hull(sections).ok();
    let stern = standard.as_ref().map(|plan| plan.keel.stern_drive.as_str());
    let plan = format!(
        "stern {}\nbow {}",
        named(main_engine(sections, &drawn).as_deref().or(stern)),
        named(bow_gun(sections, &drawn).as_deref()),
    );
    for mut text in &mut lines {
        if text.0 != plan {
            text.0 = plan.clone();
        }
    }
}

/// Write each part row's tick glyph from its mark.
///
/// The shared reconciler paints the row's fill and border off `Selected`; the
/// glyph is this list's own, because a highlight alone reads as "the one
/// selected" and this list is a set of many.
///
/// Compared before writing rather than gated on a change, for the same reason
/// as [`sync_style_list`]: the rows are spawned on entering the editor, which
/// need not be a frame anything was ticked on.
pub(crate) fn sync_part_ticks(
    rows: Query<(Has<Selected>, &Children), With<PartChoice>>,
    mut ticks: Query<&mut Text, With<PartTick>>,
) {
    for (ticked, children) in &rows {
        for child in children {
            if let Ok(mut text) = ticks.get_mut(*child) {
                let glyph = checkbox_glyph(ticked);
                if text.0 != glyph {
                    text.0 = glyph.to_string();
                }
            }
        }
    }
}

/// The style list's own column, so the rows read as one group under the toggle
/// rather than as four more tools.
fn rail_list_node() -> Node {
    Node {
        width: percent(100),
        flex_direction: FlexDirection::Column,
        row_gap: px(density::GAP_S),
        // The rail SCROLLS. A child that may shrink hands the column a second
        // way to fit its content, and flexbox takes it: the draw list made the
        // whole rail overflow, and every block above it - the tree included -
        // was squeezed until its rows were unclickable rather than scrolled
        // past.
        flex_shrink: 0.0,
        ..default()
    }
}

/// One row the Scene tree wants: the node it points at, and how it reads.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct WantedRow {
    pub(crate) node: Entity,
    /// How deep under the scenario root the node sits. The row spends it on
    /// left padding, which is what makes the list read as a tree.
    pub(crate) depth: usize,
    /// Which way the caret points. `None` on a row with nothing under it.
    pub(crate) open: Option<bool>,
    /// How many rows hang directly under this one, open or shut.
    pub(crate) count: usize,
    /// The glyph in front of the label, saying what the node is. `@` marks the
    /// node the editor is inside, `>` the ship Play hands to the player, `-` a
    /// design beside it, and a section wears its kind.
    pub(crate) lead: String,
    /// The node's id: what the row is CALLED, and what the driven walks find
    /// it by.
    pub(crate) id: String,
    /// The label before elision, which is what a filter reads.
    pub(crate) full: String,
    /// What the row READS as. The id, shortened where the id repeats what the
    /// tree already says (see [`tree_text`]).
    pub(crate) label: String,
    /// The row's right-hand column: which one this is, when the id ends in an
    /// ordinal. Held apart from the label because it is the half that must
    /// survive a narrow rail (see [`tree_text`]).
    pub(crate) trail: String,
    /// What the row's icon MEANS, in one word. Read back by the hover hint,
    /// which is where a builder finds out what `%` was.
    pub(crate) kind: String,
}

/// What a node reads as in a 150px rail: (label, trail).
///
/// The AUTHORED name leads where there is one - a name nobody could see was a
/// name nobody could use. Where there is none the id stands in, minus the
/// ordinal: every shipped part is called `<something>_section_<n>`, so a
/// section's minted id spends a third of the row on the one word its glyph and
/// its place in the tree already say, and then clips off the number, which is
/// the only thing telling six reinforced hulls apart.
///
/// The ordinal goes to the row's own right-hand column, where the clip cannot
/// reach it.
///
/// Display only: the row is still named, selected and reported by its id.
pub(crate) fn tree_text(name: &str, id: &str) -> (String, String) {
    let (stem, ordinal) = split_ordinal(id);
    // An AUTHORED name stands alone: it is the thing that tells two nodes
    // apart, so an ordinal after it is one number nobody asked for. The
    // fallback keeps the ordinal, because there the id is all there is.
    if !name.is_empty() {
        return (name.to_string(), String::new());
    }
    (stem.to_string(), ordinal.to_string())
}

/// The one character that says "there is more of this name than the rail can
/// show". In the shipped face; the row's own clip is the backstop.
const ELLIPSIS: &str = "\u{2026}";

/// How many characters of label a row of `depth` can draw.
///
/// Character arithmetic rather than pixels: every face in the editor is
/// Iosevka, a monospace, so a column of the rail IS a column of text. The
/// indent takes a step out of the budget at every depth.
fn label_budget(depth: usize) -> usize {
    /// What a root row fits beside its caret, its mark and its count.
    const AT_ROOT: usize = 24;
    /// What one step of indent costs, rounded to the character it eats.
    const PER_STEP: usize = 1;

    AT_ROOT.saturating_sub(depth * PER_STEP)
}

/// `label` shortened to fit, with the cut marked.
///
/// The cut is in the MIDDLE, because both ends carry: the head says what the
/// thing is and the tail is the half that differs between two rows of the same
/// family - `reinforced_hull` against `reinforced_hull_heavy`. Clipping at the
/// right edge, which is what the row did before, threw away the only half that
/// told them apart, and did it mid-glyph with nothing to say it had happened.
fn elide(label: &str, budget: usize) -> String {
    let letters: Vec<char> = label.chars().collect();
    if letters.len() <= budget {
        return label.to_string();
    }
    // Under three characters there is no room for a head, a tail and a mark,
    // so the mark alone is the honest answer.
    let Some(keep) = budget.checked_sub(1).filter(|keep| *keep >= 2) else {
        return ELLIPSIS.to_string();
    };
    let head: String = letters.iter().take(keep.div_ceil(2)).collect();
    let tail: String = letters[letters.len() - keep / 2..].iter().collect();
    // The space beside the mark goes with it: `Basic ...roller` spends a column
    // on a gap that the mark already is.
    format!("{}{ELLIPSIS}{}", head.trim_end(), tail.trim_start())
}

/// What a part is CALLED, from the config its row resolves to.
///
/// Minus a trailing `Section`: every part in the catalog is called one, the
/// tree is a tree of parts, and the word is a third of a 150px row spent
/// saying so. `None` where nothing named it - an inline part, or a prototype
/// the catalog has not got - and the row falls back to its id.
fn section_name(section: &SectionNode, catalog: Option<&GameSections>) -> Option<String> {
    let config = section.resolve(catalog)?;
    let name = config.base.name.trim();
    let name = name.strip_suffix("Section").unwrap_or(name).trim_end();
    (!name.is_empty()).then(|| name.to_string())
}

/// Show the view the pressed tab stands for.
///
/// The SELECTION goes with it: a node marked in one view is not in the other's
/// list, and a mark the tree cannot draw is one the Inspector would still be
/// reporting from a panel nothing on screen points at.
pub(crate) fn on_view_tab(
    activate: On<Activate>,
    tabs: Query<&ViewTabButton>,
    mut view: ResMut<EditorViewType>,
    mut selected: ResMut<SelectedNode>,
    mut says: EditorSays,
) {
    let Ok(ViewTabButton(pressed)) = tabs.get(activate.entity) else {
        return;
    };
    if *view == *pressed {
        return;
    }
    *view = *pressed;
    selected.set(None);
    says.accept();
}

/// Show the tabs of the open document's views, and mark the one on screen.
///
/// Compared before writing rather than gated on a change, for the same reason
/// as [`sync_style_list`]: the tabs are spawned on entering the editor, which
/// need not be a frame the view changed on.
pub(crate) fn sync_view_tabs(
    mut commands: Commands,
    view: Res<EditorViewType>,
    project: Option<Res<ModProject>>,
    mut tabs: Query<(Entity, &ViewTabButton, &mut Node, Has<Selected>)>,
) {
    let open = project
        .as_ref()
        .and_then(|project| project.data.open.as_ref());
    let views = DocumentType::of(open).views();
    for (entity, ViewTabButton(this), mut node, marked) in &mut tabs {
        let display = if views.contains(this) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        match (*this == *view, marked) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
    }
}

/// What the Scene tree is showing, so a frame that changed nothing costs one
/// comparison instead of a respawned list - and, more to the point, so hover
/// and selection survive a frame in which the document did not change.
#[derive(Default)]
pub(crate) struct ShownScene {
    rows: Vec<WantedRow>,
}

/// The document as a tree, for the context the editor is standing in.
///
/// At the scenario node that is the whole world: the root, every ship under it,
/// and then the objects. Ships first and objects after, rather than one
/// id-sorted list, because a builder came here to build a ship and the range it
/// stands on is context.
///
/// A SHIP DOCUMENT HOLDS ONE SHIP: the tree is that ship and its sections, the
/// ship at the top. The scenario around it is not in the document, so it has
/// no row; Back is the way to it.
///
/// The same nodes `context_nodes` reports, so the tree and the probe agree.
fn wanted_rows(
    context: &EditContext,
    q_scenarios: &Query<&NodeId, With<ScenarioNode>>,
    q_ships: &ShipNodes,
    q_objects: &ObjectNodes,
    nodes: &SectionNodes,
    catalog: Option<&GameSections>,
    script: &ScriptNodes,
    bench: &BenchTree,
    ids: bool,
    all: bool,
) -> Vec<WantedRow> {
    let Some(scenario) = context.scenario() else {
        return Vec::new();
    };
    if let Some(rows) = bench.rows(scenario) {
        return rows;
    }
    let Ok(root_id) = q_scenarios.get(scenario) else {
        return Vec::new();
    };
    let entered = context.ship();
    let mut rows = Vec::new();
    if entered.is_none() {
        rows.push(scenario_row(scenario, &root_id.0));
    }
    // A ship of a scenario hangs one step in from its root; a ship document's
    // ship is the top.
    let top = usize::from(entered.is_none());
    let mut ships: Vec<_> = q_ships
        .iter()
        .filter(|(_, owner, ..)| owner.parent() == scenario)
        .collect();
    ships.sort_unstable_by(|a, b| id_order(&a.2 .0).cmp(&id_order(&b.2 .0)));
    for (ship, _, id, node) in ships {
        if entered.is_some_and(|inside| inside != ship) {
            continue;
        }
        let (glyph, kind) = ship_mark(node);
        let (label, ordinal) = tree_text(&node.name, &id.0);
        let inside = entered == Some(ship);
        // ONE walk for both: this row's count and the rows under it are the
        // same list, and the walk sorts every section node in the document.
        let sections = sections_of(ship, nodes);
        let parts = sections.len();
        let open = inside || all || script.expanded(ship);
        rows.push(WantedRow {
            node: ship,
            depth: top,
            open: (parts > 0).then_some(open),
            count: parts,
            lead: glyph.to_string(),
            id: id.0.clone(),
            label: elide(&label, label_budget(top)),
            full: label,
            trail: ordinal,
            kind: match parts {
                0 => format!("{kind} - EMPTY"),
                1 => format!("{kind} - 1 PART"),
                parts => format!("{kind} - {parts} PARTS"),
            },
        });
        if !open {
            continue;
        }
        for (section, id, node, _) in sections {
            // The ORDINAL comes off the id even where the part is named,
            // unlike a ship: six reinforced hulls share one name, and the
            // number is the only thing telling them apart.
            let (stem, trail) = tree_text("", &id.0);
            let label = section_name(node, catalog).unwrap_or(stem);
            let (glyph, kind) = section_mark(node, catalog);
            rows.push(WantedRow {
                node: section,
                depth: top + 1,
                open: None,
                count: 0,
                lead: glyph.to_string(),
                id: id.0.clone(),
                label: elide(&label, label_budget(top + 1)),
                full: label,
                trail,
                kind: kind.to_string(),
            });
        }
    }
    // The world's objects belong to the scenario node, so they are listed
    // there and only there.
    let world = if entered.is_none() {
        objects_of(scenario, q_objects)
    } else {
        Vec::new()
    };
    // HULLS FIRST, with the built ships they stand beside. A seeded spacecraft
    // is a ship that a scenario stores as an object, and filing it between the
    // rocks and the beacons made the range read as scenery. Each half keeps its
    // id order.
    let hulled = |node: &ObjectNode| matches!(node.kind, ScenarioObjectKind::Spaceship(_));
    let world = world
        .iter()
        .filter(|(_, _, node, _)| hulled(node))
        .chain(world.iter().filter(|(_, _, node, _)| !hulled(node)));
    for &(object, id, node, _) in world {
        let (label, trail) = tree_text(&node.name, &id.0);
        let (glyph, kind) = object_mark(node);
        rows.push(WantedRow {
            node: object,
            depth: 1,
            open: None,
            count: 0,
            lead: glyph.to_string(),
            id: id.0.clone(),
            label: elide(&label, label_budget(1)),
            full: label,
            trail,
            kind: kind.to_string(),
        });
    }
    // The root counts what hangs under it, which the walk above just listed.
    if entered.is_none() {
        rows[0].count = rows.iter().filter(|row| row.depth == 1).count();
    }
    show_ids(&mut rows, ids, label_budget);
    rows
}

/// The document root, which both halves of the tree are hung under: it is the
/// row that says which range this is, and the way back out of a ship.
/// What the tree reads of the bench.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct BenchTree<'w, 's> {
    assets: Query<'w, 's, &'static AssetNode>,
    item_uses: Query<'w, 's, &'static ItemUseNode>,
    parts: Query<'w, 's, (Entity, &'static AssetPartType, &'static ChildOf)>,
    sockets: Query<
        'w,
        's,
        (
            Entity,
            &'static NodeId,
            &'static SocketNode,
            &'static ChildOf,
        ),
    >,
}

impl BenchTree<'_, '_> {
    /// The rows of the item under `root`: the item, then a section's collider,
    /// mesh and sockets. `None` when `root` holds a scenario.
    fn rows(&self, root: Entity) -> Option<Vec<WantedRow>> {
        if let Some((id, _)) = self
            .item_uses
            .get(root)
            .ok()
            .and_then(|held| held.0.item_use_repair())
        {
            return Some(vec![WantedRow {
                node: root,
                depth: 0,
                open: None,
                count: 0,
                lead: SCENARIO.to_string(),
                id: id.to_string(),
                label: elide(id.as_str(), label_budget(0)),
                full: id.to_string(),
                trail: String::new(),
                kind: "CONSUMABLE".to_string(),
            }]);
        }
        let item = &self.assets.get(root).ok()?.0;
        let leaf = |node: Entity, lead: &str, id: &str, label: &str, kind: &str| WantedRow {
            node,
            depth: 1,
            open: None,
            count: 0,
            lead: lead.to_string(),
            id: id.to_string(),
            label: elide(label, label_budget(1)),
            full: label.to_string(),
            trail: String::new(),
            kind: kind.to_string(),
        };
        let mut rows = Vec::new();
        let mut parts: Vec<_> = self
            .parts
            .iter()
            .filter(|(_, _, owner)| owner.parent() == root)
            .collect();
        parts.sort_by_key(|(_, part, _)| AssetPartType::ALL.iter().position(|all| all == *part));
        for (node, part, _) in parts {
            rows.push(leaf(node, "#", part.id(), part.label(), "PART"));
        }
        let mut sockets: Vec<_> = self
            .sockets
            .iter()
            .filter(|(.., owner)| owner.parent() == root)
            .collect();
        sockets.sort_by_key(|(_, _, socket, _)| socket.order);
        for (node, id, ..) in sockets {
            rows.push(leaf(node, "o", &id.0, &id.0, "SOCKET"));
        }
        let name = item_name(item);
        let head = WantedRow {
            node: root,
            depth: 0,
            open: (!rows.is_empty()).then_some(true),
            count: rows.len(),
            lead: SCENARIO.to_string(),
            id: item.id().to_string(),
            label: elide(&name, label_budget(0)),
            full: name,
            trail: String::new(),
            kind: item.kind().to_uppercase(),
        };
        rows.insert(0, head);
        Some(rows)
    }
}

fn scenario_row(scenario: Entity, id: &str) -> WantedRow {
    let (label, trail) = tree_text("", id);
    WantedRow {
        node: scenario,
        depth: 0,
        open: None,
        count: 0,
        lead: SCENARIO.to_string(),
        id: id.to_string(),
        label: elide(&label, label_budget(0)),
        full: label,
        trail,
        kind: "SCENARIO".to_string(),
    }
}

/// View > Ids, applied to the finished list rather than threaded through every
/// arm that built one: the id is the same string whatever made the row.
///
/// The trail goes with the name: the ordinal it holds is the tail of the id
/// now in the label.
fn show_ids(rows: &mut [WantedRow], ids: bool, budget: fn(usize) -> usize) {
    if !ids {
        return;
    }
    for row in rows {
        row.label = elide(&row.id, budget(row.depth));
        row.trail = String::new();
    }
}

/// Rebuild the Scene tree when the document or the context changes, and mark
/// the selected row.
///
/// A whole-list rebuild rather than a per-row reconcile: the tree is short, it
/// changes only when the builder does something, and the ROW ORDER changes with
/// it - a reconciler that matched rows to nodes would still have to reorder.
/// The compare against [`ShownScene`] is what keeps a static tree from
/// respawning every frame and eating its own hover.
pub(crate) fn sync_scene_list(
    mut commands: Commands,
    context: Res<EditContext>,
    catalog: Option<Res<GameSections>>,
    overlays: Res<EditorOverlays>,
    mut selected: ResMut<SelectedNode>,
    q_scenarios: Query<&NodeId, With<ScenarioNode>>,
    q_ships: ShipNodes,
    q_objects: ObjectNodes,
    nodes: SectionNodes,
    (script, bench): (ScriptNodes, BenchTree),
    lists: Query<Entity, With<SceneList>>,
    fresh: Query<(), Added<SceneList>>,
    rows: Query<(Entity, &SceneRow, Has<Selected>)>,
    filters: Query<&TextFieldValue, With<HierarchyFilter>>,
    mut shown: Local<ShownScene>,
) {
    // A fresh list holds no rows whatever this Local remembers: the list dies
    // with the editor scene (DespawnOnExit) while a `Local` survives the
    // state round-trip, so a Play-and-return handed an unchanged document to
    // an empty list the signature compare would never refill.
    if !fresh.is_empty() {
        shown.rows.clear();
    }
    let filter = filters
        .iter()
        .next()
        .map(|value| value.0.trim().to_lowercase())
        .unwrap_or_default();
    // A filter reads through every fold: a match under a shut row is still a
    // match, and it has to be found.
    let all = !filter.is_empty();
    let wanted = wanted_rows(
        &context,
        &q_scenarios,
        &q_ships,
        &q_objects,
        &nodes,
        catalog.as_deref(),
        &script,
        &bench,
        overlays.ids,
        all,
    );
    // A selection cannot outlive its row: a section of a ship that was left is
    // not in the tree, so there is nothing left to carry the mark.
    // A block on the canvas has no row of its own.
    let listed = |node: &Entity| wanted.iter().any(|row| row.node == *node) || script.holds(*node);
    if !selected.iter().all(|node| listed(&node)) {
        selected.retain(listed);
    }
    let Ok(list) = lists.single() else {
        return;
    };
    // After the selection pass: a filter hides a row, not the mark on it.
    let wanted = if all {
        filtered_rows(wanted, &filter)
    } else {
        wanted
    };

    // The WHOLE row is the signature, names included: a rename changes nothing
    // about which nodes are listed, and a list that only compared ids would
    // keep drawing the old name until something else moved.
    if shown.rows != wanted {
        commands.entity(list).despawn_related::<Children>();
        commands.entity(list).with_children(|list| {
            for row in &wanted {
                // Marked from the start rather than waiting for the pass
                // below: these rows do not exist in `rows` until next frame,
                // and a highlight that lags a frame behind the click that made
                // it reads as a dropped input.
                let marked = selected.contains(row.node);
                let spec = TreeRowSpec {
                    depth: row.depth,
                    caret: match row.open {
                        Some(true) => OPEN.to_string(),
                        Some(false) => SHUT.to_string(),
                        None => String::new(),
                    },
                    lead: row.lead.clone(),
                    label: row.label.clone(),
                    count: match row.count {
                        0 => String::new(),
                        count => count.to_string(),
                    },
                    trail: row.trail.clone(),
                };
                let mut entity = list.spawn((
                    // Named by ID, drawn by LABEL: the walks and the probe
                    // find a row by the node's own key, whatever the rail has
                    // room to print.
                    Name::new(format!("Scene Row {}", row.id)),
                    tree_row(&spec),
                    SceneRow(row.node),
                    // What a hover reveals: the kind the icon stands for, and
                    // the id the row had to clip.
                    SceneRowHint {
                        kind: row.kind.clone(),
                        id: row.id.clone(),
                        open: row.open,
                        lead: row.lead.clone(),
                    },
                    observe(on_scene_row),
                    observe(on_scene_row_menu),
                ));
                if marked {
                    entity.insert(Selected);
                }
                // The row's own delete, on a child: a press on the trash must
                // not read as a press on the row it sits in.
                entity.with_child(row_trash());
            }
        });
        shown.rows = wanted;
        // The rows just queued are not in `rows` yet, and the ones that are
        // have been queued for despawn. Marking either is a write to an entity
        // that is about to stop existing.
        return;
    }

    for (entity, row, marked) in &rows {
        match (selected.contains(row.0), marked) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
    }
}

/// Show a row's delete on hover or on selection, and only where it would work.
///
/// Both, rather than hover alone: the pointer is not the only way a row gets
/// marked - the stage marks one too - and a marked row is the one the keyboard
/// Del is aimed at, so it should be showing the same affordance. A marked row's
/// delete is armed: lit in the danger colour, as Del would run it, and readable
/// on the selected fill, where the muted rest colour is not.
pub(crate) fn sync_row_trash(
    mut commands: Commands,
    context: Res<EditContext>,
    selected: Res<SelectedNode>,
    nodes: Query<(), DeletableNode>,
    rows: Query<(&SceneRow, &Hovered, &Children)>,
    mut trash: Query<(&mut Node, &Children), With<SceneRowTrash>>,
    armed: Query<Has<IconButtonArmed>, With<IconButtonType>>,
) {
    for (row, hovered, children) in &rows {
        let deletable = deletable(row.0, &context, &nodes);
        let marked = selected.contains(row.0) && deletable;
        let show = (hovered.get() || marked) && deletable;
        let display = if show { Display::Flex } else { Display::None };
        for &child in children {
            let Ok((mut node, buttons)) = trash.get_mut(child) else {
                continue;
            };
            if node.display != display {
                node.display = display;
            }
            for &button in buttons {
                match armed.get(button) {
                    Ok(false) if marked => {
                        commands.entity(button).insert(IconButtonArmed);
                    }
                    Ok(true) if !marked => {
                        commands.entity(button).remove::<IconButtonArmed>();
                    }
                    _ => {}
                }
            }
        }
    }
}

/// A row's delete: remove the node that row stands for.
///
/// Marks it first, so the one place the editor says what it is about to
/// destroy - the selection - agrees with what it destroys.
pub(crate) fn on_row_trash(
    activate: On<Activate>,
    mut commands: Commands,
    mut selected: ResMut<SelectedNode>,
    context: Res<EditContext>,
    nodes: Query<(), DeletableNode>,
    parents: Query<&ChildOf>,
    rows: Query<&SceneRow>,
) {
    // The button sits in the trash slot, and the slot in the row.
    let Some(row) = parents
        .get(activate.entity)
        .and_then(|slot| parents.get(slot.parent()))
        .ok()
        .and_then(|parent| rows.get(parent.parent()).ok())
    else {
        return;
    };
    if !deletable(row.0, &context, &nodes) {
        return;
    }
    delete_node(&mut commands, row.0);
    selected.set(None);
}

/// One click SELECTS a row and puts the camera on it; two on a ship OPEN it on
/// its own.
///
/// The single click is the cheap, reversible one, so it is the one that
/// answers everywhere: every row selects, and the camera goes to whatever was
/// named. Only the second click opens a ship, because that is the gesture
/// that puts the rest of the document away until Back.
pub(crate) fn on_scene_row(
    activate: On<Activate>,
    mut commands: Commands,
    rows: Query<&SceneRow>,
    ships: Query<(), With<ShipNode>>,
    script: ScriptNodes,
    scenarios: Query<(), With<ScenarioNode>>,
    placed: Query<(), With<Transform>>,
    time: Res<Time<Real>>,
    mut last: ResMut<DoubleClick<Entity>>,
    mut selected: ResMut<SelectedNode>,
    context: Res<EditContext>,
    mut request: ResMut<FrameRequest>,
    input: (
        Option<Res<ButtonInput<KeyCode>>>,
        Option<Res<ButtonInput<MouseButton>>>,
    ),
    tree: (
        Query<&Children, With<SceneList>>,
        Query<&ChildOf>,
        Query<(), With<SectionNode>>,
        Query<&ObjectNode>,
    ),
) {
    let Ok(SceneRow(node)) = rows.get(activate.entity) else {
        return;
    };
    let (keys, mouse) = input;
    // `Button` activates on any button. The right one is the context menu's.
    if mouse.is_some_and(|mouse| mouse.just_released(MouseButton::Right)) {
        return;
    }
    let (list, owners, sections, objects) = tree;
    // A section of a ship the editor is not in: the row opens that ship on its
    // own with the part marked, whatever the modifiers say, because a part can
    // only be marked in its ship's document.
    if sections.contains(*node) {
        let owner = owners
            .iter_ancestors(*node)
            .find(|ancestor| ships.contains(*ancestor));
        if let Some(ship) = owner.filter(|ship| context.ship() != Some(*ship)) {
            let part = *node;
            commands.queue(move |world: &mut World| open_ship_node(world, ship, Some(part)));
            request.node = None;
            return;
        }
    }
    // Shift marks the run from the last mark to this row, in the order shown.
    // The document's top row is the document itself, so a run steps over it.
    let shift = keys
        .as_deref()
        .is_some_and(|keys| keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]));
    if let Some(from) = selected.primary().filter(|_| shift) {
        if !context.path.contains(node) {
            let order: Vec<Entity> = list
                .iter()
                .flatten()
                .filter_map(|row| rows.get(*row).ok().map(|row| row.0))
                .collect();
            let run = row_range(&order, from, *node);
            selected.set_all(run.into_iter().filter(|row| !context.path.contains(row)));
            return;
        }
    }
    // Ctrl or Shift on a row marks it and goes nowhere.
    if toggling(keys.as_deref()) && !context.path.contains(node) {
        selected.toggle(*node);
        return;
    }
    let double = last.press(*node, time.elapsed_secs());
    if scenarios.contains(*node) {
        // The root, and the editor is already standing on it: framing it is
        // what "show me everything" means, and the Inspector falls back to it.
        ask_for(&mut request, Some(*node));
        selected.set(None);
        return;
    }
    // Opening hands the camera to `crate::node::sync_camera_focus`, which
    // frames the new document, so the request the first half of the double
    // raised steps aside rather than writing the camera twice in one frame.
    let design = objects
        .get(*node)
        .is_ok_and(|object| placed_design(object).is_some());
    if double && (ships.contains(*node) || design) && context.ship() != Some(*node) {
        let ship = *node;
        commands.queue(move |world: &mut World| open_ship_node(world, ship, None));
        request.node = None;
        return;
    }
    // The script's own "go in": a second click OPENS a container rather than
    // entering it. A handler is not a place the editor can stand - there is no
    // camera to put on it and no breadcrumb to come back by - so what the
    // gesture means here is showing what is under it.
    if double && script.holds(*node) {
        if script.expanded(*node) {
            commands.entity(*node).remove::<Expanded>();
        } else {
            commands.entity(*node).insert(Expanded);
        }
    }
    selected.set(Some(*node));
    // A handler is not SOMEWHERE. The script's nodes carry no pose, so their
    // rows select and leave the camera where the builder put it, rather than
    // raising a request the framing pass can only throw away.
    if placed.contains(*node) {
        ask_for(&mut request, Some(*node));
    }
}

/// Paint whatever the editor is currently saying onto its one status line.
///
/// One WRITER, so the placement readout and a verb's answer cannot fight over
/// the node: they both write [`EditorStatus`], and this is the only thing that
/// touches the text. It also holds the clock: a verb's message is dropped here
/// once its hold is over, so every other reader sees the line as it reads.
///
/// A message longer than its row ends in `...` before the selection readout
/// beside it, rather than running up to it cut mid-word.
pub(crate) fn sync_status_line(
    time: Res<Time>,
    theme: Res<ActiveUiTheme>,
    mut status: ResMut<EditorStatus>,
    lines: Query<(&mut Text, &mut TextColor, &mut Visibility, &ChildOf), With<PlacementStatus>>,
    rows: Query<&ComputedNode>,
) {
    status.expire(time.elapsed_secs_f64());
    let line = status.line();
    for (mut text, mut colour, mut visibility, row) in lines {
        match line {
            Some((message, tint)) => {
                let tint = theme.color(tint);
                let width = rows
                    .get(row.parent())
                    .map_or(0.0, |row| row.size().x * row.inverse_scale_factor());
                let fitted = fit_status(message, width);
                if text.0 != fitted {
                    text.0 = fitted;
                }
                if colour.0 != tint {
                    colour.0 = tint;
                }
                if *visibility != Visibility::Inherited {
                    *visibility = Visibility::Inherited;
                }
            }
            None => {
                if *visibility != Visibility::Hidden {
                    *visibility = Visibility::Hidden;
                }
            }
        }
    }
}

/// The advance of one character of the 12px status line, in logical px. The
/// UI face is monospace at half an em.
const STATUS_ADVANCE: f32 = 6.0;

/// `message` cut to what `width` logical px of status line hold, its end given
/// up for `...`. A row not laid out yet (`width` 0) takes the whole message.
pub(crate) fn fit_status(message: &str, width: f32) -> String {
    let room = (width / STATUS_ADVANCE).floor() as usize;
    if width <= 0.0 || message.chars().count() <= room {
        return message.to_string();
    }
    let kept: String = message.chars().take(room.saturating_sub(3)).collect();
    format!("{kept}...")
}

/// Disable Play in a ship's document.
///
/// Play COMPILES a scenario. In a ship's document "play what" has no answer
/// the builder asked for: fly this ship alone, or fly the scenario Back
/// returns to, are different scenarios, and picking one silently is worse
/// than refusing.
///
/// Disabled rather than hidden: a control that vanishes reads as a bug, and the
/// greyed button's hover says where Play went.
pub(crate) fn sync_play_button(
    mut commands: Commands,
    context: Res<EditContext>,
    mut buttons: Query<(Entity, Has<InteractionDisabled>, &mut Tooltip), With<PlayButton>>,
) {
    let disabled = context.ship().is_some();
    for (entity, marked, mut tooltip) in &mut buttons {
        let wanted = if disabled { PLAY_BLOCKED } else { "" };
        if tooltip.0 != wanted {
            tooltip.0 = wanted.to_string();
        }
        match (disabled, marked) {
            (true, false) => {
                commands.entity(entity).insert(InteractionDisabled);
            }
            (false, true) => {
                commands.entity(entity).remove::<InteractionDisabled>();
            }
            _ => {}
        }
    }
}

/// Show the rail's ship blocks - the settings and the generator - only inside
/// a ship.
///
/// Hidden rather than disabled, unlike Play: a greyed skin toggle at the
/// scenario node would say "this exists here and is refused", and it does not
/// exist there - a skin is a thing a SHIP has. The Ship menu follows the same
/// rule (see `crate::ui::menu_context`).
///
/// Generate obeys the same rule for the same reason: what it rolls IS a hull,
/// and a hull is what a ship is made of.
pub(crate) fn sync_context_panels(
    context: Res<EditContext>,
    mut panels: Query<&mut Node, With<ShipSettings>>,
) {
    let shown = if context.ship().is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panels {
        if node.display != shown {
            node.display = shown;
        }
    }
}

/// Pick the style this row names.
///
/// Writes an explicit id rather than a list index: the build state travels out
/// to the scenario and back, and an index into a catalog a mod can grow would
/// not survive that trip meaning the same thing.
///
/// Picking a style off the greyed list also turns the skin ON. The list is
/// visible while the skin is off so it can advertise what the toggle leads to,
/// and an advertisement that answers a press with nothing is worse than no
/// advertisement.
pub(crate) fn on_style_choice(
    activate: On<Activate>,
    mut commands: Commands,
    choices: Query<&StyleChoice>,
    context: Res<EditContext>,
    mut q_ships: Query<&mut ShipNode>,
) {
    let (Ok(choice), Some(ship)) = (choices.get(activate.entity), context.ship()) else {
        return;
    };
    if let Ok(mut ship) = q_ships.get_mut(ship) {
        ship.style = Some(choice.0.clone());
        ship.skin = true;
        commit_edit(&mut commands, "Pick Style");
    }
}

/// Mark the row the build view is actually dressing plates in, and grey the
/// whole list while the ship wears no skin.
///
/// GREYED rather than hidden: a list that appears when a checkbox is ticked is
/// a list nobody knew the checkbox led to, and the styles are the reason to
/// tick it. The rows stay pressable - see [`on_style_choice`].
///
/// The FALLBACK is spelled here as well as in `crate::skin`, because the rail
/// has to mark what is on screen: a ship that has picked no style wears the
/// FIRST one, so that row is the one to highlight.
///
/// Compared before writing rather than gated on a change, for the same reason
/// as [`sync_skin_toggle`]: the rows are spawned on entering the editor, which
/// need not be a frame the style changed on.
pub(crate) fn sync_style_list(
    mut commands: Commands,
    theme: Res<ActiveUiTheme>,
    context: Res<EditContext>,
    q_ships: Query<&ShipNode>,
    styles: Res<GameStyles>,
    rows: Query<(Entity, &StyleChoice, Has<Selected>, &Children)>,
    mut labels: Query<&mut TextColor>,
    mut swatches: Query<(&StyleSwatch, &mut BackgroundColor)>,
) {
    let ship = edited_ship(&context, &q_ships);
    let skinned = ship.is_some_and(|ship| ship.skin);
    let label = theme.color(if skinned {
        UiColorType::Text
    } else {
        UiColorType::TextMuted
    });
    let paint = if skinned { 1.0 } else { GREYED_STYLE_ALPHA };

    // Nothing is marked while the skin is off: the ship is wearing no style,
    // and a mark on a greyed row says it is - in the one paint the greying has
    // to fight to be read through.
    let active = skinned
        .then(|| {
            match ship.and_then(|ship| ship.style.as_deref()) {
                Some(id) => styles.get_style(id),
                None => styles.first(),
            }
            .map(|style| style.id.as_str())
        })
        .flatten();
    for (entity, choice, selected, children) in &rows {
        match (active == Some(choice.0.as_str()), selected) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
        for &child in children {
            if let Ok(mut colour) = labels.get_mut(child) {
                if colour.0 != label {
                    colour.0 = label;
                }
            }
            if let Ok((swatch, mut background)) = swatches.get_mut(child) {
                let wanted = swatch.0.with_alpha(paint);
                if background.0 != wanted {
                    *background = wanted.into();
                }
            }
        }
    }
}

/// Write the skin checkbox's STATE from the ship it reports on.
///
/// Writes the state rather than the paint: `ThemedCheckbox` is the one input
/// nova_ui's checkbox reconciler paints from, so the box cannot drift from the
/// `checkbox()` factory the rail built it with, and it follows a theme flip
/// with every other control.
///
/// Compared before writing rather than gated on a change, for the same reason
/// as [`sync_key_legend`]: the row is spawned on entering the editor, which
/// need not be a frame the toggle changed on. The compare also keeps the
/// reconciler's `Changed` gate honest.
pub(crate) fn sync_skin_toggle(
    context: Res<EditContext>,
    q_ships: Query<&ShipNode>,
    mut boxes: Query<&mut ThemedCheckbox, With<SkinToggleCheckbox>>,
) {
    let on = ThemedCheckbox(edited_ship(&context, &q_ships).is_some_and(|ship| ship.skin));
    for mut state in &mut boxes {
        if *state != on {
            *state = on;
        }
    }
}

/// How many hint cells the legend carries.
///
/// Spawned once and written every frame rather than rebuilt per context: the
/// longest line needs this many, the shorter ones hide the rest, and a legend
/// that despawned and respawned its children would spend a frame empty every
/// time a part was picked up.
const LEGEND_CELLS: usize = 8;

/// How tall the legend may grow, in logical pixels: three rows of cells and the
/// gaps between them, which is what the stock 1024x768 shape already draws.
const LEGEND_MAX_H: f32 = 22.0;

/// The width a hint cell holds even when its words are shorter, so the hints
/// line up into columns rather than into a paragraph.
///
/// A FLOOR, not a fixed width: the line wraps inside the gap between the rail
/// and the Inspector, so a hint too long for its column widens its own cell
/// instead of pushing the line off the window.
const LEGEND_CELL_W: f32 = 100.0;

/// The gap between legend cells: each hint is a group of its own.
const LEGEND_GAP: f32 = GAP_L;

/// The legend's 12 px word advance. The UI font is monospace.
const LEGEND_WORD_ADVANCE: f32 = 6.0;

/// The advance of a key on its chip, which is 2 px smaller than the words.
const LEGEND_KEY_ADVANCE: f32 = 5.0;

/// What a hint spends besides its characters: the chip's padding and border,
/// and the gap to its words.
const LEGEND_CHIP_W: f32 = 2.0 * (density::GAP_S + theme::BORDER_W) + density::GAP_S;

/// The legend's leading cell: which mode the keys below belong to.
///
/// Needed because one key means two things. `F` frames the selection in select
/// mode and cycles the socket with a part in hand, and the legend that named
/// only the key could not say which one this press would be.
#[derive(Component)]
pub(crate) struct LegendMode;

/// One hint cell, found by its place in the line.
#[derive(Component)]
pub(crate) struct LegendCell(usize);

/// The mode cell: an amber word, wider than a hint because it carries a phrase.
fn legend_mode_cell() -> impl Bundle {
    (
        Name::new("Legend Mode"),
        LegendMode,
        UiText,
        Text::new(""),
        TextFont {
            font_size: FontSize::Px(12.0),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::Accent),
    )
}

/// One hint: the key as the chip every other surface draws a key as, and what
/// it does beside it.
fn legend_cell(index: usize) -> impl Bundle {
    (
        Name::new(format!("Legend Cell {index}")),
        LegendCell(index),
        Node {
            min_width: px(LEGEND_CELL_W),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(density::GAP_S),
            ..default()
        },
        children![
            (LegendChip, key_chip("")),
            (
                LegendLabel,
                UiText,
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextMuted),
            ),
        ],
    )
}

/// The chip half of a hint cell, and the words half.
#[derive(Component)]
pub(crate) struct LegendChip;
#[derive(Component)]
pub(crate) struct LegendLabel;

/// One hint: a key and what it does, in the one grammar the whole editor uses -
/// the key as it is typed, then a lowercase verb phrase.
type Hint = (&'static str, &'static str);

/// The width a hint's cell takes on the line, its gap included.
fn hint_width((key, label): Hint) -> f32 {
    let words = key.chars().count() as f32 * LEGEND_KEY_ADVANCE
        + label.chars().count() as f32 * LEGEND_WORD_ADVANCE;
    (LEGEND_CHIP_W + words).max(LEGEND_CELL_W) + LEGEND_GAP
}

/// Keep the hints that fit `room` beside the mode word and the Escape cell.
///
/// The hints are in priority order, so a narrow foot loses the last ones. Escape
/// is budgeted first: it is the way back. A `room` of zero is a line not laid out
/// yet, and keeps them all.
fn fit_hints(hints: &mut Vec<Hint>, escape: Hint, mode: &str, room: f32) {
    if room <= 0.0 {
        return;
    }
    let mut used = mode.chars().count() as f32 * LEGEND_WORD_ADVANCE + hint_width(escape);
    let kept = hints
        .iter()
        .take_while(|hint| {
            used += hint_width(**hint);
            used <= room
        })
        .count();
    hints.truncate(kept);
}

/// What the next Escape would take.
///
/// Escape has several rungs and the legend used to name one of them. It is a
/// back key, so the only useful thing it can say is what THIS press does - which
/// is a fact the keyboard's owner and the ladder in `crate::escape_backs_out`
/// already decide and nothing else on screen reports.
fn escape_rung(
    keyboard: InputMode,
    popup: bool,
    menu_open: bool,
    armed: bool,
    way_back: bool,
) -> &'static str {
    match (keyboard, popup, menu_open, armed, way_back) {
        (InputMode::Bind, ..) => "cancel the rebind",
        (InputMode::Insert, ..) => "leave the field",
        (_, true, ..) => "cancel the pop-up",
        (_, _, true, ..) => "close the menu",
        (_, _, _, true, _) => "put the part down",
        (.., true) => "go back",
        _ => "pause",
    }
}

/// The Events line for this keyboard owner.
///
/// `Del` and `F` go with the same [`InputMode`] that gates their systems, so the
/// line cannot offer a verb the gate holds back. A pop-up's catcher also takes
/// every press outside it, so none of the canvas gestures reach the canvas.
fn events_line(keyboard: InputMode, popup: bool) -> (&'static str, Vec<Hint>) {
    if popup {
        return ("POP-UP", vec![("click away", "keep it")]);
    }
    let verbs = keyboard == InputMode::Normal;
    let hints = [
        (true, ("drag", "move block")),
        (true, ("LMB", "select")),
        (verbs, ("Del", "delete")),
        (true, ("MMB", "pan")),
        (true, ("Ctrl+Wheel", "zoom")),
        (verbs, ("F", "frame")),
    ];
    let shown = hints.into_iter().filter(|(live, _)| *live);
    ("EVENTS", shown.map(|(_, hint)| hint).collect())
}

/// Keep the key legend in step with the armed tool AND the edit context.
///
/// Keyed on both because the same keys mean different things per level: at the
/// scenario node there are no parts to arm and Escape falls through to pause,
/// while inside a ship Tab browses parts and Escape backs out one rung.
///
/// WHAT IS HERE is what no other surface can carry: the pointer gestures and
/// the viewport camera, which belong to no row and no menu, plus the rung the next
/// Escape takes. Every verb a menu row can name lives on that row with its key
/// beside it.
///
/// Compared before writing rather than gated on a change: the legend is
/// spawned on entering the editor, which is not necessarily a frame the tool
/// or the context changed on.
///
/// View > Key Legend hides it. The line is still kept current while hidden -
/// it costs a few string compares, and turning the legend back on has to show
/// what the editor is doing NOW.
pub(crate) fn sync_key_legend(
    selection: Res<HeldPart>,
    context: Res<EditContext>,
    overlays: Res<EditorOverlays>,
    rebind: Res<EditorRebind>,
    open_menu: Res<OpenMenu>,
    tool: Res<StageTool>,
    rail: Res<EditorViewType>,
    keyboard: Res<InputMode>,
    block_popup: Res<canvas::BlockPopup>,
    trail: Res<DocumentTrail>,
    legend: Query<(&mut Node, &Children, &ComputedNode), With<EditorKeyLegend>>,
    mut modes: Query<&mut Text, With<LegendMode>>,
    cells: Query<(&LegendCell, &Children)>,
    chips: Query<&Children, With<LegendChip>>,
    mut nodes: Query<&mut Node, Without<EditorKeyLegend>>,
    mut texts: Query<&mut Text, Without<LegendMode>>,
) {
    let inside = context.ship().is_some();
    let popup = block_popup.is_open();
    let escape = escape_rung(
        *keyboard,
        popup,
        open_menu.0.is_some(),
        *selection != HeldPart(None),
        trail.last().is_some(),
    );
    // The pointer and the rig, then the one key that changes meaning with the
    // rung it is on. Ordered so the gestures a builder is about to make come
    // first and the way out comes last.
    //
    // Bind FIRST, because it is a mode and the rest are tools. It takes every
    // key except Escape, so a legend that still offered a key would be
    // advertising a verb that now binds itself to a thruster.
    let tool = tool.tool.hint();
    let (mode, mut hints): (&str, Vec<Hint>) = if rebind.target.is_some() {
        ("REBINDING", vec![("any key", "bind it")])
    } else if rail.is_events() {
        events_line(*keyboard, popup)
    } else if *rail == EditorViewType::Form {
        (
            "FORM",
            vec![
                ("LMB", "edit a field"),
                ("Enter", "keep it"),
                ("Ctrl+Z", "undo"),
            ],
        )
    } else {
        match (&*selection, inside) {
            (HeldPart(None), false) => (
                "SELECT",
                vec![
                    ("LMB", "select"),
                    ("LMB x2", "enter"),
                    ("drag", "move it"),
                    ("QWER", tool),
                    ("RMB", "orbit"),
                    ("Wheel", "dolly"),
                ],
            ),
            (HeldPart(None), true) => (
                "SHIP",
                vec![
                    ("LMB", "select"),
                    ("Q", "pick a part"),
                    ("RMB", "orbit"),
                    ("Wheel", "dolly"),
                ],
            ),
            (HeldPart(Some(_)), _) => (
                "PART IN HAND",
                vec![
                    ("LMB", "place it"),
                    ("R", "roll it"),
                    ("F", "socket"),
                    ("Q", "pick a part"),
                    ("RMB", "orbit"),
                    ("Wheel", "dolly"),
                ],
            ),
        }
    };
    for mut text in &mut modes {
        if text.0 != mode {
            text.0 = mode.to_string();
        }
    }
    let display = if overlays.key_legend {
        Display::Flex
    } else {
        Display::None
    };
    let Ok((mut root, children, computed)) = legend.single_inner() else {
        return;
    };
    // The line's own width: the foot shares the row with the status line, and
    // the UI scale is already in it. It does not follow the hints, so a drop
    // here cannot feed back.
    let room = computed.size().x * computed.inverse_scale_factor();
    fit_hints(&mut hints, ("Esc", escape), mode, room);
    if root.display != display {
        root.display = display;
    }
    for &child in children {
        let Ok((cell, parts)) = cells.get(child) else {
            continue;
        };
        // Escape is always the LAST hint, whatever the mode: it is the way
        // back, and a way back that moved along the line as the context
        // changed would be a key you had to look for.
        let hint = if cell.0 == hints.len() {
            Some(("Esc", escape))
        } else {
            hints.get(cell.0).copied()
        };
        write_legend_cell(child, hint, parts, &chips, &mut nodes, &mut texts);
    }
}

/// Write one cell, or hide it when this mode has no hint for it.
fn write_legend_cell(
    cell: Entity,
    hint: Option<Hint>,
    parts: &Children,
    chips: &Query<&Children, With<LegendChip>>,
    nodes: &mut Query<&mut Node, Without<EditorKeyLegend>>,
    texts: &mut Query<&mut Text, Without<LegendMode>>,
) {
    for (place, part) in parts.iter().enumerate() {
        let wanted = match (place, hint) {
            (0, Some((key, _))) => key,
            (_, Some((_, label))) => label,
            (_, None) => "",
        };
        // A chip's word is one level down, inside the bordered box; the label
        // beside it is the text itself.
        let target = chips
            .get(part)
            .ok()
            .and_then(|kids| kids.first().copied())
            .unwrap_or(part);
        if let Ok(mut text) = texts.get_mut(target) {
            if text.0 != wanted {
                text.0 = wanted.to_string();
            }
        }
    }
    let display = if hint.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if let Ok(mut node) = nodes.get_mut(cell) {
        if node.display != display {
            node.display = display;
        }
    }
}
