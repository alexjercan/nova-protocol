//! The map pane's components, its panel and overlay layout, and its runtime
//! state.
//!
//! Touch this module when changing what the map pane remembers between frames
//! or how its detail panel and the overlays on its view are laid out.

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::prelude::{play_menu_select, ChartExtent};
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{
    prelude::{
        button, detail_panel, detail_verbs, dim_line, metrics, segmented_container,
        segmented_option_fit, text, ButtonCueType, ButtonSpec, TextRole, VerbGate,
    },
    screen::{drive_wheel_scroll, EdgeScrollCommands},
};

use super::{
    on_map_cancel_button, on_map_goto_button, on_map_reframe_button, ChartStationLive,
    MapContactKind,
};
use crate::{
    icons::{BodyIconType, InterfaceIcons},
    pane::ActionCue,
};

/// The Local / Sectors switch's options: `true` for Sectors, the label and
/// the option's `Name`. Local is first, so `usize::from(sectors)` indexes
/// a view's option.
pub(crate) const MAP_VIEW_OPTIONS: [(bool, &str, &str); 2] = [
    (false, "Local", "MapViewLocal"),
    (true, "Sectors", "MapViewSectors"),
];
/// The layer stepper's buttons: the step, the glyph, the action its key
/// chip names and the button's `Name`.
pub(crate) const MAP_LAYER_STEPS: [(i32, &str, &str, &str); 2] = [
    (-1, "-", "map_layer_down", "MapLayerDown"),
    (1, "+", "map_layer_up", "MapLayerUp"),
];
/// The `Name` of the Reframe button.
pub(crate) const MAP_REFRAME: &str = "MapReframe";
/// The `Name` of the Go to button.
pub(crate) const MAP_GOTO: &str = "MapGoto";
/// The Go to button's word.
pub(crate) const GOTO_VERB: &str = "Go to";
/// The `Name` of the Stop button.
pub(crate) const MAP_CANCEL: &str = "MapCancel";
/// The Stop button's word.
pub(crate) const STOP_VERB: &str = "Stop";

/// The layer stepper's number: `Layer -2`.
pub(crate) fn layer_words(layer: i32) -> String {
    format!("Layer {layer}")
}

/// The overlay controls as last shown
/// ([`sync_map_view_controls`](super::sync_map_view_controls)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MapViewControls {
    /// The Local / Sectors switch shows.
    pub(crate) switch: bool,
    /// The layer stepper's focused layer, while the stepper shows.
    pub(crate) layer: Option<i32>,
}

/// The panel foot as last written
/// ([`update_map_panel`](super::update_map_panel)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MapFoot {
    /// The destination line: `GOTO ENEMY-1  500 m`; empty with no GOTO.
    pub(crate) destination: String,
    /// The Go to button's gate.
    pub(crate) goto: VerbGate,
    /// The Stop button's gate.
    pub(crate) stop: VerbGate,
}

impl Default for MapFoot {
    /// The foot as spawned: no GOTO flown and nothing picked.
    fn default() -> Self {
        Self {
            destination: String::new(),
            goto: VerbGate::Hidden,
            stop: VerbGate::Hidden,
        }
    }
}

/// The map pane's viewport node (holds the RTT image + blip children).
#[derive(Component)]
pub(crate) struct MapViewportMarker;

/// The detail panel beside the map view: the scrolling
/// [`MapPanelBodyMarker`] over the destination line and the Stop and Go to
/// row, which stay at the panel's foot however long the body runs. A wheel
/// notch over any of it scrolls the body.
#[derive(Component)]
pub(crate) struct MapPanelMarker;

/// The detail panel's scrolling body, which
/// [`update_map_detail`](super::update_map_detail) fills: the selection's
/// head, image well, key values and a cell's held jobs. With nothing picked
/// it is empty in either view.
#[derive(Component)]
pub(crate) struct MapPanelBodyMarker;

/// The panel foot's line that names the player's live GOTO and its range,
/// read from its autopilot and its waypoint, not from the selection.
#[derive(Component)]
pub(crate) struct MapDestinationLine;

/// The Go to button. Its [`VerbGate`] hides it on the docked partner, on a
/// Sectors mark that is no station or cell and with nothing a GOTO flies to;
/// [`update_map_panel`](super::update_map_panel) writes it.
#[derive(Component)]
pub(crate) struct MapGotoButton;

/// The Stop button: shown only while the player ship flies a GOTO or a
/// waypoint, even if its target left the local view.
/// [`update_map_panel`](super::update_map_panel) writes its [`VerbGate`].
#[derive(Component)]
pub(crate) struct MapCancelButton;

/// A button whose key chip names the bound key of an action;
/// [`refresh_map_key_chips`](super::refresh_map_key_chips) writes it.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct MapKeyChip(pub(crate) &'static str);

/// The Local / Sectors switch over the view, hidden in a scene with no
/// streamed world, which has no chart.
#[derive(Component)]
pub(crate) struct MapViewSwitch;

/// One option of [`MapViewSwitch`]: `true` for Sectors.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MapViewOption(pub(crate) bool);

/// The layer stepper directly left of Reframe in the top-right corner of the
/// view: `-`, the focused layer and `+`. Shown in the Sectors view of a world
/// with more than one layer only.
#[derive(Component)]
pub(crate) struct MapLayerControls;

/// The focused layer's number in [`MapLayerControls`].
#[derive(Component)]
pub(crate) struct MapLayerText;

/// A layer step button: `-1` or `+1`.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct MapLayerStep(pub(crate) i32);

/// One pooled stroke of the predicted GOTO path, drawn under the blips. The
/// strokes are interchangeable; unused ones stay hidden. It takes no clicks.
#[derive(Component)]
pub(crate) struct MapRouteLine;

/// The `GOTO` text tag over the live GOTO target, or beside the waypoint's
/// label in the chart, so the destination does not rely on colour alone. It
/// takes no clicks.
#[derive(Component)]
pub(crate) struct MapGotoMarker;

/// Wheel-scroll the detail panel while the pointer is over it, through the
/// shared driver; `map_input` leaves the view's zoom alone then. A wheel
/// notch away from the panel is the view's.
pub(crate) fn scroll_map_panel(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<&Hovered, With<MapPanelMarker>>,
    q_body: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<MapPanelBodyMarker>,
    >,
) {
    if !q_panel.iter().any(Hovered::get) {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_body);
}

/// Build the detail panel beside the map view: the
/// [`MapPanelBodyMarker`] scroll that
/// [`update_map_detail`](super::update_map_detail) fills, and under it, at
/// the panel's foot, the GOTO destination over Stop and Go to.
/// [`update_map_panel`](super::update_map_panel) writes the foot.
pub(crate) fn spawn_map_panel(parent: &mut ChildSpawnerCommands, _icons: &InterfaceIcons) {
    parent
        .spawn((
            MapPanelMarker,
            Name::new("MapPanel"),
            detail_panel(Overflow::clip()),
            Hovered::default(),
        ))
        .with_children(|frame| {
            frame
                .spawn((
                    MapPanelBodyMarker,
                    Name::new("MapPanelBody"),
                    Node {
                        flex_grow: 1.0,
                        min_height: px(0),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(metrics::GAP_L),
                        // Out to the panel's edge, where the bar stands.
                        margin: UiRect::right(px(-metrics::GAP_L)),
                        padding: UiRect::right(px(metrics::GAP_L)),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollPosition::default(),
                ))
                .with_edge_scroll_bar();
            frame
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: px(metrics::GAP),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|foot| {
                    foot.spawn((
                        MapDestinationLine,
                        Name::new("MapDestination"),
                        dim_line(""),
                    ));
                    foot.spawn(Node {
                        margin: UiRect::ZERO,
                        ..detail_verbs()
                    })
                    .with_children(|verbs| {
                        // Hidden at spawn: the map opens with no GOTO flown
                        // and nothing picked.
                        let foot = MapFoot::default();
                        verbs
                            .spawn((
                                MapCancelButton,
                                Name::new(MAP_CANCEL),
                                button(ButtonSpec::control(STOP_VERB)),
                                foot.stop,
                            ))
                            .observe(on_map_cancel_button);
                        verbs
                            .spawn((
                                MapGotoButton,
                                MapKeyChip("map_goto"),
                                Name::new(MAP_GOTO),
                                button(ButtonSpec::control(GOTO_VERB).primary().key("")),
                                foot.goto,
                            ))
                            .observe(on_map_goto_button);
                    });
                });
        });
}

/// The z-order of the overlays over the view: over the blips, the chart
/// labels and the route.
const MAP_OVERLAY_Z: i32 = 10;

/// An overlay node over the view, pinned by `place` to a corner
/// [`metrics::GAP_L`] in.
fn map_overlay(place: impl FnOnce(&mut Node)) -> impl Bundle {
    let mut node = Node {
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP),
        ..default()
    };
    place(&mut node);
    (node, ZIndex(MAP_OVERLAY_Z))
}

/// Spawn the overlays over the map view: top left the Local / Sectors switch;
/// top right Reframe, with the layer stepper (Sectors only) directly left of
/// it; bottom left the legend
/// [`refresh_map_legend`](super::refresh_map_legend) fills; bottom right the
/// hints `hints` spawns.
///
/// Reframe is the last child of a row pinned by its right edge, so it keeps
/// one place in Local, in Sectors and in a scene with no Sectors view, and
/// the stepper grows the row to the left when it shows.
pub(crate) fn spawn_map_overlays(
    view: &mut ChildSpawnerCommands,
    hints: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let inset = px(metrics::GAP_L);
    view.spawn(map_overlay(|node| {
        node.left = inset;
        node.top = inset;
    }))
    .with_children(|bar| {
        bar.spawn((
            MapViewSwitch,
            Name::new("MapViewSwitch"),
            segmented_container(),
        ))
        .with_children(|seg| {
            for (sectors, label, name) in MAP_VIEW_OPTIONS {
                seg.spawn((
                    MapViewOption(sectors),
                    Name::new(name),
                    segmented_option_fit(label),
                    ButtonCueType::Owned,
                ))
                .observe(on_map_view_option);
            }
        });
    });
    view.spawn(map_overlay(|node| {
        node.right = inset;
        node.top = inset;
        // A stepper of another height must not move Reframe down.
        node.align_items = AlignItems::FlexStart;
    }))
    .with_children(|bar| {
        bar.spawn((
            MapLayerControls,
            Node {
                display: Display::None,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                ..default()
            },
        ))
        .with_children(|layers| {
            for (step, glyph, action, name) in MAP_LAYER_STEPS {
                if step > 0 {
                    layers.spawn((
                        MapLayerText,
                        Name::new("MapLayer"),
                        text(layer_words(0), TextRole::Value),
                    ));
                }
                layers
                    .spawn((
                        MapLayerStep(step),
                        MapKeyChip(action),
                        Name::new(name),
                        button(ButtonSpec::control(glyph).key("")),
                        ButtonCueType::Owned,
                    ))
                    .observe(on_map_layer_step);
            }
        });
        bar.spawn((
            Name::new(MAP_REFRAME),
            button(ButtonSpec::control("Reframe")),
        ))
        .observe(on_map_reframe_button);
    });
    // One row holds both, so the hints wrap below the legend in a view too
    // narrow for the two side by side.
    view.spawn((
        map_overlay(|node| {
            node.left = inset;
            node.right = inset;
            node.bottom = inset;
            node.flex_wrap = FlexWrap::Wrap;
            node.justify_content = JustifyContent::SpaceBetween;
            node.align_items = AlignItems::FlexEnd;
            node.column_gap = px(metrics::GAP_L);
            node.row_gap = px(metrics::GAP);
        }),
        Pickable::IGNORE,
    ))
    .with_children(|foot| {
        foot.spawn((
            MapLegendMarker,
            Name::new("MapLegend"),
            Node {
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP_L),
                row_gap: px(metrics::GAP_S),
                ..default()
            },
            Pickable::IGNORE,
        ));
        foot.spawn((
            Node {
                margin: UiRect::left(Val::Auto),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(hints);
    });
}

/// Request the Local or the Sectors view when its switch option is
/// activated; [`switch_map_view`](super::switch_map_view) takes it and cues.
fn on_map_view_option(
    activate: On<Activate>,
    q_option: Query<&MapViewOption>,
    mut runtime: ResMut<MapRuntime>,
) {
    if let Ok(MapViewOption(sectors)) = q_option.get(activate.entity) {
        runtime.view_requested = Some(*sectors);
    }
}

/// Step the focused Sectors layer when `-` or `+` is activated, as the
/// layer keys do, with one click.
fn on_map_layer_step(
    activate: On<Activate>,
    q_step: Query<&MapLayerStep>,
    mut runtime: ResMut<MapRuntime>,
    extent: Option<Res<ChartExtent>>,
    mut q_camera: Query<&mut MapOrbit, With<MapCameraMarker>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(MapLayerStep(step)) = q_step.get(activate.entity) else {
        return;
    };
    if let (true, Some(extent)) = (runtime.chart, extent) {
        super::step_chart_layer(&mut runtime, q_camera.single_mut().ok(), *step, &extent.0);
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// The slot [`refresh_map_legend`](super::refresh_map_legend) fills: the
/// bodies and relations the Local view plots, or the Sectors view's cell tones
/// and marks.
#[derive(Component)]
pub(crate) struct MapLegendMarker;

/// The map's 3D camera (renders the schematic scene to the offscreen image).
#[derive(Component)]
pub(crate) struct MapCameraMarker;

/// The map camera's orbit state, driven directly (we own the spherical math
/// rather than routing through the shared `SphereOrbit` plugin, whose smoothed
/// input path did not rotate this render-to-texture camera in practice).
/// `theta` is the azimuth, `phi` the elevation above the plane, `radius` the
/// distance from `center`, the focus point WASD pans and selection recenters.
#[derive(Component)]
pub(crate) struct MapOrbit {
    pub(crate) theta: f32,
    pub(crate) phi: f32,
    pub(crate) radius: f32,
    pub(crate) center: Vec3,
}

/// The parent of every spawned map-scene entity (camera + proxy meshes), so the
/// whole scene tears down with one `despawn`.
#[derive(Component)]
pub(crate) struct MapSceneRoot;

/// Holds the distance rings + hub; its transform tracks the orbit center so the
/// scale reference surrounds the focused object (`map_focus_follow`).
#[derive(Component)]
pub(crate) struct MapFocusAnchor;

/// The hub sphere marking the orbit centre; scaled to the focused contact.
#[derive(Component)]
pub(crate) struct MapFocusHub;

/// One distance ring under the [`MapFocusAnchor`].
#[derive(Component)]
pub(crate) struct MapFocusRing;

/// A projected contact blip (a clickable UI marker over the viewport image).
#[derive(Component)]
pub(crate) struct MapBlip {
    pub(crate) contact: Entity,
    /// What the blip's icon draws.
    pub(crate) body: BodyIconType,
    /// The relation its icon is tinted for.
    pub(crate) kind: MapContactKind,
    /// The code its label shows: a station's turns from `STN` to `STN-n`
    /// when the chart finds it.
    pub(crate) code: String,
}

/// A blip's code label. An asteroid's label shows only while it is the
/// selection: an open-world belt plots about two hundred rocks, and two
/// hundred labels bury each other and the ship labels in one pile of text.
#[derive(Component)]
pub(crate) struct MapBlipLabel;

/// Live state of the map pane.
#[derive(Resource, Default)]
pub(crate) struct MapRuntime {
    pub(crate) active: bool,
    pub(crate) image: Option<Handle<Image>>,
    pub(crate) camera: Option<Entity>,
    /// The pick camera's image the detail panel's image well shows
    /// ([`film_map_pick`](super::film_map_pick)), while the scene stands.
    pub(crate) picture: Option<Handle<Image>>,
    pub(crate) scene_root: Option<Entity>,
    pub(crate) blips: bevy::platform::collections::HashMap<Entity, Entity>,
    pub(crate) selected: Option<Entity>,
    /// The selection the focus last recentered on, so selecting a NEW contact
    /// snaps the map onto it once (without fighting WASD panning after).
    pub(crate) focused_on: Option<Entity>,
    /// The contact the view moves along with, and where it was last frame.
    pub(crate) carried_by: Option<(Entity, Vec3)>,
    /// The Go to button was activated. [`map_input`](super::map_input) takes
    /// it on its next run and validates it with the `map_goto` key.
    pub(crate) goto_requested: bool,
    /// The Stop button was activated. [`map_input`](super::map_input) takes
    /// it on its next run.
    pub(crate) cancel_requested: bool,
    /// The Sectors view shows instead of the Local scene.
    pub(crate) chart: bool,
    /// The Y coordinate of the Sectors view's focused grid, in sector cells.
    pub(crate) chart_layer: i32,
    /// The view a switch option or a Show on map asked for: `true` for
    /// Sectors. [`switch_map_view`](super::switch_map_view) takes it on its
    /// next run.
    pub(crate) view_requested: Option<bool>,
    /// The cell or station selected in the Sectors view.
    pub(crate) chart_selected: Option<super::MapChartMarkType>,
    /// A mark to open the Sectors view on, selected, the next time the map
    /// owns the screen: the Jobs pane's Show on map. Taken with
    /// [`view_requested`](Self::view_requested) by
    /// [`switch_map_view`](super::switch_map_view).
    pub(crate) chart_show: Option<super::MapChartMarkType>,
    /// The held job whose row the selected cell lights: the Jobs pane's
    /// Show on map sets it with [`chart_show`](Self::chart_show), and it
    /// goes once the selection leaves the cell that holds the job
    /// ([`manage_map_chart`](super::manage_map_chart)).
    pub(crate) chart_job: Option<nova_gameplay::prelude::JobId>,
    /// The Sectors view's scene root, while it stands.
    pub(crate) chart_root: Option<Entity>,
    /// The Sectors view's mark labels over the viewport.
    pub(crate) chart_labels: Vec<Entity>,
    /// The player's cell the Sectors view was built around, while it stands.
    pub(crate) chart_player_cell: Option<SectorCoord>,
    /// The cells the Sectors view draws, in draw order, while it stands.
    pub(crate) chart_cells: Vec<SectorCoord>,
    /// The live facts of every found station standing in the streamed
    /// window, in id order, as the Sectors view last drew them.
    pub(crate) chart_live: Vec<(GeneratedBodyId, ChartStationLive)>,
    /// The jobs of each cell under its job mark, in cell order, as the
    /// Sectors view last drew them ([`stack_chart_jobs`](super::stack_chart_jobs)).
    pub(crate) chart_jobs: Vec<super::ChartJobStack>,
    /// The last action result's cue: a GOTO or view key press the map
    /// refuses.
    pub(crate) cue: ActionCue,
    /// The detail body as last built: what it was built for and the pick it
    /// shows, `None` with nothing picked
    /// ([`update_map_detail`](super::update_map_detail)). `None` while the
    /// panel stands no body.
    pub(crate) built: Option<(super::MapDetailBuild, Option<super::PickView>)>,
    /// The overlay controls as last shown.
    pub(crate) controls: MapViewControls,
    /// The panel foot as last written.
    pub(crate) foot: MapFoot,
}

#[cfg(test)]
mod tests {
    use bevy::{state::app::StatesPlugin, ui::UiGlobalTransform};
    use nova_events::prelude::{Meters, WorldExtentType};
    use nova_gameplay::prelude::{ChartSectorEdge, InterfaceFeatureType, InterfaceFeatures};

    use super::*;
    use crate::{
        icons::InterfaceIcons,
        map::sync_map_view_controls,
        pane::{view_split, viewport_node},
        pointer_rig::{pane_pointer_rig, settle},
    };

    /// The laid-out rect of `entity`, in physical px.
    fn rect_of(app: &mut App, entity: Entity) -> Rect {
        let world = app.world();
        let node = world.get::<ComputedNode>(entity).expect("laid out");
        let xf = world.get::<UiGlobalTransform>(entity).expect("placed");
        Rect::from_center_size(xf.translation, node.size())
    }

    fn named(app: &mut App, name: &str) -> Entity {
        let world = app.world_mut();
        world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find_map(|(entity, n)| (n.as_str() == name).then_some(entity))
            .unwrap_or_else(|| panic!("no {name}"))
    }

    /// Reframe keeps one rect in the top-right corner of the view, clear of
    /// the detail panel: in Local, in Sectors with the layer stepper shown
    /// directly left of it, and in a scenario world with no Sectors view,
    /// where the switch hides.
    #[test]
    fn reframe_keeps_one_place_in_local_sectors_and_a_world_with_no_sectors() {
        let mut rig = pane_pointer_rig();
        let app = &mut rig.app;
        app.add_plugins((StatesPlugin, nova_ui::NovaUiPlugin));
        app.init_resource::<MapRuntime>();
        app.insert_resource(InterfaceFeatures::every());
        app.insert_resource(ChartSectorEdge(Meters(32_000.0)));
        app.insert_resource(ChartExtent(WorldExtentType::Unbounded));
        app.add_systems(Update, sync_map_view_controls);
        let content = rig.content_root;
        app.world_mut()
            .commands()
            .entity(content)
            .with_children(|content| {
                content.spawn(view_split()).with_children(|split| {
                    split
                        .spawn((MapViewportMarker, viewport_node()))
                        .with_children(|view| spawn_map_overlays(view, |_| {}));
                    spawn_map_panel(split, &InterfaceIcons::blank());
                });
            });
        settle(app);
        let (reframe, stepper, switch) = (
            named(app, "MapReframe"),
            app.world_mut()
                .query_filtered::<Entity, With<MapLayerControls>>()
                .single(app.world())
                .unwrap(),
            app.world_mut()
                .query_filtered::<Entity, With<MapViewSwitch>>()
                .single(app.world())
                .unwrap(),
        );
        let viewport = app
            .world_mut()
            .query_filtered::<Entity, With<MapViewportMarker>>()
            .single(app.world())
            .unwrap();

        let local = rect_of(app, reframe);
        let view = rect_of(app, viewport);
        let inset = metrics::GAP_L;
        assert_eq!(
            (local.max.x, local.min.y),
            (view.max.x - inset, view.min.y + inset),
            "Reframe sits GAP_L in from the view's top-right corner, left of the panel"
        );
        assert_eq!(
            rect_of(app, stepper).size(),
            Vec2::ZERO,
            "Local shows no stepper"
        );

        app.world_mut().resource_mut::<MapRuntime>().chart = true;
        settle(app);
        let steps = rect_of(app, stepper);
        assert!(steps.width() > 0.0, "Sectors shows the stepper");
        assert_eq!(
            rect_of(app, reframe),
            local,
            "the stepper does not move Reframe"
        );
        assert_eq!(
            steps.max.x + metrics::GAP,
            local.min.x,
            "the stepper sits directly left of Reframe"
        );
        assert_eq!(steps.min.y, local.min.y, "the stepper shares Reframe's row");

        app.world_mut().resource_mut::<MapRuntime>().chart = false;
        app.world_mut().remove_resource::<ChartSectorEdge>();
        app.world_mut().remove_resource::<ChartExtent>();
        app.insert_resource(InterfaceFeatures::from_list(&[InterfaceFeatureType::Map]));
        settle(app);
        assert_eq!(
            rect_of(app, switch).size(),
            Vec2::ZERO,
            "a world with no Sectors view hides the switch"
        );
        assert_eq!(rect_of(app, reframe), local, "Reframe keeps its place");
    }
}
