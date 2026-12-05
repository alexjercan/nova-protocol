//! The map's Sectors view: the player's [`Chart`] drawn at cell scale.
//!
//! The view swaps the Local scene for a grid round the player's X/Z cell on
//! the focused Y layer ([`chart_grid`]), painted flat by the shared chart
//! painter
//! ([`ChartPainter`]): a cell never entered is a faint edge, a visited cell a
//! faint fill, a cell with a cluster body filled and edged in its type's
//! tone; the selected cell wears a bright outline with a glow and the
//! player's cell a nav outline. The view draws two kinds of mark: the found
//! stations, as labels in the cell that generated them, and one job mark per
//! cell that holds a job ([`stack_chart_jobs`]): every held job ([`Jobs`])
//! in its target's cell, and every job a found station in the streamed
//! window posts that the player neither holds, completed nor dropped, in
//! that station's cell. A station label is the station glyph and its code,
//! facing the camera: a living station in the ink, a dead one in the danger
//! colour, the player's own in the nav colour, a frame in the danger colour
//! round one hostile enough to turn the player away, whatever its ports
//! hold. The code is minted from the chart's found order, never a name. A
//! job mark is the job glyph alone, the same for one job or many. Found
//! wrecks are not drawn.
//!
//! A bounded world ([`ChartExtent`]) draws its extent's cells of the focused
//! layer in place of the grid, and nothing round them: the view shows the
//! world's size with no text. Its layer steps only over the extent's layers,
//! the stepper hides when the extent holds one, and the opening framing
//! centres the extent. Reframe centres the player's sector instead.
//!
//! A click on a label selects what it names and focuses the view on its
//! cell; a click on a drawn cell of the focused layer selects the cell. A click on
//! the selection, Reframe or the last job of the selected job mark leaving
//! its cell clears it. The detail panel reads the selection
//! ([`update_map_detail`]).
//!
//! Chart space is its own frame on the map layer: the player's cell centre
//! sits at the origin and one cell is [`MAP_CHART_CELL`] units across. The
//! local rings, hub, blips and route hide while it shows, so the two frames
//! never draw over each other.
//!
//! Touch this module when changing what the Sectors view draws or how it
//! picks.

use bevy::{
    camera::visibility::RenderLayers, picking::events::PointerClick, prelude::*,
    ui_widgets::Activate,
};
use nova_events::prelude::{GeneratedBodyId, SectorCoord, WorldExtentType};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{
    chart_cell_look, chart_cell_position, chart_station_color, ChartPainter, CHART_CELL,
};
use nova_ship::prelude::DockAdmission;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{
    prelude::{metrics, text_toned, Selected, TextRole},
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
    widget::{ButtonCueType, ThemedBorder, ThemedFill, ThemedRadius},
};

use super::{app::*, contacts::*, *};
use crate::{
    icons::{icon_node, ChartIconType, InterfaceIcons},
    pane::{
        legend_entry, sectors_shown, view_label_pad, ActionOutcomeType, InterfacePaneType,
        LEGEND_ICON_PX,
    },
    terminal::NovaOsAppInput,
};

/// Width of one cell in chart space, in map units: the shared chart's.
pub(crate) const MAP_CHART_CELL: f32 = CHART_CELL;
/// How many cells the grid reaches out from the player's cell on each
/// horizontal axis: a 7 by 7 grid.
pub(crate) const MAP_CHART_REACH: i32 = 3;
/// The orbit radius the Sectors view opens at: the whole grid in the default
/// fov.
pub(crate) const MAP_CHART_RADIUS: f32 =
    MAP_CHART_CELL * (MAP_CHART_REACH as f32 + 0.5) * MAP_FRAMING_MARGIN;
/// How far the wheel may pull back on the Sectors view. The map camera keeps
/// the default 1000 unit far plane, and the far grid corner must stay inside
/// it.
pub(crate) const MAP_CHART_RADIUS_MAX: f32 = 680.0;
/// Spacing of two marks found in one cell, in map units.
const MAP_CHART_MARK_SPACING: f32 = 14.0;
/// Height of a mark's anchor over its cell's floor, in map units.
const MAP_CHART_MARK_LIFT: f32 = 8.0;
/// Where a label's top-left corner sits from its projected anchor, in
/// logical pixels: its glyph centred on the anchor.
const MAP_CHART_LABEL_OFFSET: Vec2 = Vec2::new(-10.0, -9.0);
/// Gap between two stacked labels, in logical pixels.
const MAP_CHART_LABEL_GAP: f32 = 2.0;
/// Side of a label's glyph, in logical pixels.
const MAP_CHART_GLYPH_PX: f32 = 12.0;
/// The face of a label that is not the selection: the deep field, a little
/// see-through over the cells.
const MAP_CHART_LABEL_FACE: (UiColorType, f32) = (UiColorType::Background, 0.75);

/// One find of the chart the player can select: a cell, a station or the
/// job mark of a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MapChartMarkType {
    /// A cell of the grid, visited or not.
    Cell(SectorCoord),
    /// A found station.
    Station(GeneratedBodyId),
    /// The job mark of a cell: every job [`stack_chart_jobs`] puts there.
    Jobs(SectorCoord),
}

/// Where a job under a job mark stands for the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChartJobStateType {
    /// Held, with its work still to do.
    Assigned,
    /// Held, with only the hand-in left ([`Jobs::is_ready`]).
    Done,
    /// Posted by a found station's board, not held.
    Available,
}

/// One job under a job mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChartJob {
    pub(crate) job: Job,
    pub(crate) state: ChartJobStateType,
}

/// The jobs of one cell, which the Sectors view draws as one job mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChartJobStack {
    pub(crate) cell: SectorCoord,
    /// The held jobs in accept order, then the posted ones in station id
    /// order.
    pub(crate) jobs: Vec<ChartJob>,
}

/// Stack the player's jobs by cell, in cell order: every held job in its
/// target's cell ([`job_cell`]), Done once ready against the player's `hold`,
/// then every job in `live` a station posts and the player neither holds,
/// completed nor dropped, in that station's cell. A cell with no job has no
/// stack.
pub(crate) fn stack_chart_jobs(
    jobs: &Jobs,
    hold: Option<&ShipInventory>,
    live: &[(GeneratedBodyId, ChartStationLive)],
) -> Vec<ChartJobStack> {
    let held = jobs.held().iter().map(|job| {
        let state = if jobs.is_ready(job, hold) {
            ChartJobStateType::Done
        } else {
            ChartJobStateType::Assigned
        };
        (job_cell(job), job, state)
    });
    let posted = live.iter().flat_map(|(station, facts)| {
        facts
            .posted
            .iter()
            .map(|job| (station.origin, job, ChartJobStateType::Available))
    });
    let mut stacks: Vec<ChartJobStack> = Vec::new();
    for (cell, job, state) in held.chain(posted) {
        let entry = ChartJob {
            job: job.clone(),
            state,
        };
        match stacks.iter_mut().find(|stack| stack.cell == cell) {
            Some(stack) => stack.jobs.push(entry),
            None => stacks.push(ChartJobStack {
                cell,
                jobs: vec![entry],
            }),
        }
    }
    stacks.sort_by_key(|stack| stack.cell);
    stacks
}

/// The live facts of a found station that stands in the streamed window,
/// which the Sectors view draws beyond its record. A station out of the
/// window reads [`OFF_WINDOW`]: it neither refuses nor posts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChartStationLive {
    /// It turns the player away for hostility, whatever its ports hold
    /// ([`DockAdmission::turns_away`]): held ports alone are no refusal, and
    /// they never hide an Enemy or hostile station.
    pub(crate) refusing: bool,
    /// The jobs its board posts that the player neither holds, completed
    /// nor dropped, in board order.
    pub(crate) posted: Vec<Job>,
}

/// The live facts of a found station out of the streamed window.
static OFF_WINDOW: ChartStationLive = ChartStationLive {
    refusing: false,
    posted: Vec::new(),
};

/// The Sectors view's scene, under the map scene root.
#[derive(Component)]
pub(crate) struct MapChartRoot;

/// One label of the Sectors view over the viewport: a mark's glyph and
/// code, which selects what it names, or the own ship's, which takes no
/// clicks.
#[derive(Component)]
pub(crate) struct MapChartLabel {
    /// Where the label points, in chart space.
    pub(crate) anchor: Vec3,
    /// The mark the label selects.
    pub(crate) mark: Option<MapChartMarkType>,
}

/// The chart code of a mark: a cell's coordinate, a station's 1-based place
/// in the chart's found order, or `JOBS` and the cell's coordinate for a job
/// mark, which its label does not show.
pub(crate) fn chart_mark_code(chart: &Chart, mark: &MapChartMarkType) -> Option<String> {
    match mark {
        MapChartMarkType::Cell(coord) => Some(coord.to_string()),
        MapChartMarkType::Station(id) => chart.station_code(id),
        MapChartMarkType::Jobs(coord) => Some(format!("JOBS {coord}")),
    }
}

/// The cell a mark stands in: the cell itself, the cell that generated a
/// station, or a job mark's cell.
pub(crate) fn chart_mark_cell(mark: &MapChartMarkType) -> SectorCoord {
    match mark {
        MapChartMarkType::Cell(coord) | MapChartMarkType::Jobs(coord) => *coord,
        MapChartMarkType::Station(id) => id.origin,
    }
}

/// The cell a held job is marked in: the cell of the body it is about, or
/// the poster's for a procurement, which is done at the hand-in.
pub(crate) fn job_cell(job: &Job) -> SectorCoord {
    job.located_body()
        .map_or(job.target.origin, |body| body.origin)
}

/// The route from the player's cell to `to`: how many cell faces a straight
/// flight crosses, one per cell stepped on each axis.
pub(crate) fn route_sectors(from: SectorCoord, to: SectorCoord) -> u32 {
    (to.x - from.x).unsigned_abs() + (to.y - from.y).unsigned_abs() + (to.z - from.z).unsigned_abs()
}

/// The cells the Sectors view draws on `layer` round `player_cell`: the
/// grid [`MAP_CHART_REACH`] cells out on each horizontal axis in the
/// unbounded world, or the extent's cells of the layer in a bounded one,
/// wherever the player stands.
pub(crate) fn chart_grid(
    extent: &WorldExtentType,
    player_cell: SectorCoord,
    layer: i32,
) -> Vec<SectorCoord> {
    match extent.cells() {
        None => (-MAP_CHART_REACH..=MAP_CHART_REACH)
            .flat_map(|dx| {
                (-MAP_CHART_REACH..=MAP_CHART_REACH)
                    .map(move |dz| SectorCoord::new(player_cell.x + dx, layer, player_cell.z + dz))
            })
            .collect(),
        Some(cells) => cells
            .iter()
            .copied()
            .filter(|cell| cell.y == layer)
            .collect(),
    }
}

/// The cell of the focused `layer` that `ray` meets, in chart space round
/// `player_cell`, if it meets the layer's plane in front of the camera on a
/// cell the view draws ([`chart_grid`]).
pub(crate) fn chart_cell_under(
    ray: Ray3d,
    player_cell: SectorCoord,
    layer: i32,
    extent: &WorldExtentType,
) -> Option<SectorCoord> {
    let height = (layer - player_cell.y) as f32 * MAP_CHART_CELL;
    if ray.direction.y.abs() < f32::EPSILON {
        return None;
    }
    let along = (height - ray.origin.y) / ray.direction.y;
    if along <= 0.0 {
        return None;
    }
    let hit = ray.get_point(along) / MAP_CHART_CELL;
    let (dx, dz) = (hit.x.round() as i32, hit.z.round() as i32);
    let cell = SectorCoord::new(player_cell.x + dx, layer, player_cell.z + dz);
    let drawn = match extent.cells() {
        None => dx.abs() <= MAP_CHART_REACH && dz.abs() <= MAP_CHART_REACH,
        Some(_) => extent.contains(cell),
    };
    drawn.then_some(cell)
}

/// The layer the Sectors view opens and reframes on: the player's, or the
/// nearest of a bounded world's layers when the player flew out past them.
pub(crate) fn chart_home_layer(extent: &WorldExtentType, player_cell: SectorCoord) -> i32 {
    extent
        .layers()
        .map_or(player_cell.y, |(low, high)| player_cell.y.clamp(low, high))
}

/// Put the camera on the Sectors view's opening framing: the whole grid
/// round the player's cell, or a bounded world's whole extent at the centre
/// on the home layer ([`chart_home_layer`]).
pub(crate) fn frame_chart(
    orbit: &mut MapOrbit,
    extent: &WorldExtentType,
    player_cell: SectorCoord,
) {
    orbit.theta = MAP_THETA_DEFAULT;
    orbit.phi = MAP_PHI_DEFAULT;
    let Some(cells) = extent.cells().filter(|cells| !cells.is_empty()) else {
        orbit.center = Vec3::ZERO;
        orbit.radius = MAP_CHART_RADIUS;
        return;
    };
    let span = |axis: fn(&SectorCoord) -> i32| {
        let low = cells.iter().map(axis).min().unwrap_or_default();
        let high = cells.iter().map(axis).max().unwrap_or_default();
        (low, high)
    };
    let ((x_low, x_high), (z_low, z_high)) = (span(|cell| cell.x), span(|cell| cell.z));
    let middle = |(low, high): (i32, i32), from: i32| (low + high) as f32 * 0.5 - from as f32;
    orbit.center = Vec3::new(
        middle((x_low, x_high), player_cell.x),
        (chart_home_layer(extent, player_cell) - player_cell.y) as f32,
        middle((z_low, z_high), player_cell.z),
    ) * MAP_CHART_CELL;
    // The extent's spread is the half-diagonal of its cell box: the near
    // corner of the box is the furthest point from the centre, and the map's
    // framing margin fits a spread measured to its furthest point.
    let half = |(low, high): (i32, i32)| (high - low + 1) as f32 * 0.5;
    let spread = MAP_CHART_CELL * half((x_low, x_high)).hypot(half((z_low, z_high)));
    orbit.radius = (spread * MAP_FRAMING_MARGIN).max(MAP_RADIUS_MIN);
}

/// Step the focused layer by `step` cells, within a bounded world's layers,
/// drop the selection and move the orbit centre with it.
pub(crate) fn step_chart_layer(
    runtime: &mut MapRuntime,
    orbit: Option<Mut<MapOrbit>>,
    step: i32,
    extent: &WorldExtentType,
) {
    let mut next = runtime.chart_layer.saturating_add(step);
    if let Some((low, high)) = extent.layers() {
        next = next.clamp(low, high);
    }
    if next == runtime.chart_layer {
        return;
    }
    let moved = next - runtime.chart_layer;
    runtime.chart_layer = next;
    runtime.chart_selected = None;
    if let Some(mut orbit) = orbit {
        orbit.center.y += moved as f32 * MAP_CHART_CELL;
    }
}

/// Drop the Sectors selection and centre the player's sector on the home
/// layer at the opening zoom and angles ([`frame_chart`]): the Sectors half
/// of [`reset_map_view`]. A bounded world keeps its extent-fit radius but
/// not its extent-centred opening.
pub(crate) fn reframe_chart(
    runtime: &mut MapRuntime,
    orbit: &mut MapOrbit,
    extent: Option<&ChartExtent>,
) {
    runtime.chart_selected = None;
    let (Some(player_cell), Some(extent)) = (runtime.chart_player_cell, extent) else {
        return;
    };
    runtime.chart_layer = chart_home_layer(&extent.0, player_cell);
    frame_chart(orbit, &extent.0, player_cell);
    // Chart space puts the player's cell at the origin.
    orbit.center.x = 0.0;
    orbit.center.z = 0.0;
}

/// Switch between the Local and the Sectors view while the map owns the
/// screen: `map_chart` flips it, a switch option, an Objectives row or a
/// Show on map asks for one ([`MapRuntime::view_requested`]). With no chart
/// to show ([`sectors_shown`]: a run that hides Sectors, or a world not armed
/// yet) the switch is hidden ([`sync_map_view_controls`]), the key does
/// nothing and plays no cue, and a request plays the deny cue and stays
/// Local. Each switch drops the Sectors selection and reframes the view it
/// enters, with one click; a request that names a mark
/// ([`MapRuntime::chart_show`]) selects it and focuses the view on it
/// instead, in the Sectors view it opens or already shows. A request for the
/// view that shows changes nothing and stays silent.
pub(crate) fn switch_map_view(
    input: NovaOsAppInput,
    mut runtime: ResMut<MapRuntime>,
    (edge, extent): (Option<Res<ChartSectorEdge>>, Option<Res<ChartExtent>>),
    features: Option<Res<InterfaceFeatures>>,
    contacts: MapContacts,
    mut q_camera: Query<&mut MapOrbit, With<MapCameraMarker>>,
) {
    let requested = runtime.view_requested.take();
    if !input.app_is_active(InterfacePaneType::Map) {
        return;
    }
    let chart = sectors_shown(features.as_deref(), edge.as_deref());
    let wanted = match requested {
        Some(wanted) => wanted,
        None if chart && input.just_pressed("map_chart") => !runtime.chart,
        None => return,
    };
    let (Some(edge), Some(extent)) = (edge.filter(|_| wanted && chart), extent) else {
        if wanted {
            runtime.chart_show = None;
            runtime.chart_job = None;
            runtime.cue.raise(ActionOutcomeType::Refused);
        } else if runtime.chart {
            runtime.chart = false;
            runtime.chart_selected = None;
            if let Ok(mut orbit) = q_camera.single_mut() {
                reframe_map(&mut orbit, &contacts, &mut runtime);
            }
            runtime.cue.raise(ActionOutcomeType::Done);
        }
        return;
    };
    let show = runtime.chart_show.take();
    if runtime.chart && show.is_none() {
        return;
    }
    let entering = !runtime.chart;
    runtime.chart = true;
    runtime.chart_selected = show;
    let player_cell = SectorCoord::containing(Meters3::from_engine(contacts.focus()), edge.0);
    runtime.chart_layer = runtime.chart_selected.as_ref().map_or_else(
        || chart_home_layer(&extent.0, player_cell),
        |mark| chart_mark_cell(mark).y,
    );
    if let Ok(mut orbit) = q_camera.single_mut() {
        if entering {
            frame_chart(&mut orbit, &extent.0, player_cell);
        }
        if let Some(mark) = &runtime.chart_selected {
            focus_chart_mark(&mut orbit, mark, player_cell);
        }
    }
    runtime.cue.raise(ActionOutcomeType::Done);
}

/// Show the view switch while the Map can show its chart
/// ([`sectors_shown`]), light the option of
/// the view that shows, show the layer stepper in the Sectors view of a
/// world with more than one layer and write its layer, each only on a
/// difference.
#[expect(
    clippy::type_complexity,
    reason = "the switch, its options, the stepper and its number are disjoint node queries"
)]
pub(crate) fn sync_map_view_controls(
    mut commands: Commands,
    runtime: Res<MapRuntime>,
    (edge, extent, features): (
        Option<Res<ChartSectorEdge>>,
        Option<Res<ChartExtent>>,
        Option<Res<InterfaceFeatures>>,
    ),
    mut q_switch: Query<&mut Node, (With<MapViewSwitch>, Without<MapLayerControls>)>,
    q_option: Query<(Entity, &MapViewOption, Has<Selected>)>,
    mut q_layers: Query<&mut Node, (With<MapLayerControls>, Without<MapViewSwitch>)>,
    mut q_layer_text: Query<&mut Text, With<MapLayerText>>,
) {
    let switch = if sectors_shown(features.as_deref(), edge.as_deref()) {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut q_switch {
        if node.display != switch {
            node.display = switch;
        }
    }
    for (entity, MapViewOption(sectors), selected) in &q_option {
        let wanted = *sectors == runtime.chart;
        if wanted && !selected {
            commands.entity(entity).insert(Selected);
        } else if !wanted && selected {
            commands.entity(entity).remove::<Selected>();
        }
    }
    let one_layer = extent
        .and_then(|extent| extent.0.layers())
        .is_some_and(|(low, high)| low == high);
    let layers = if runtime.chart && !one_layer {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut q_layers {
        if node.display != layers {
            node.display = layers;
        }
    }
    let layer = format!("Layer {}", runtime.chart_layer);
    for mut text in &mut q_layer_text {
        if text.0 != layer {
            text.0.clone_from(&layer);
        }
    }
}

/// The live facts of every found station standing in the streamed window,
/// in id order: whether it turns `player` away
/// ([`DockAdmission::turns_away`]) and the jobs its board posts that `jobs`
/// neither holds, completed nor dropped.
fn chart_station_live(
    chart: &Chart,
    jobs: &Jobs,
    player: Option<Entity>,
    stations: &Query<(Entity, &GeneratedBodyId, Option<&JobBoard>), With<StationMarker>>,
    admission: &DockAdmission,
) -> Vec<(GeneratedBodyId, ChartStationLive)> {
    let mut live: Vec<(GeneratedBodyId, ChartStationLive)> = stations
        .iter()
        .filter(|(_, id, _)| chart.station(id).is_some())
        .map(|(entity, id, board)| {
            let posted = board.map_or_else(Vec::new, |board| {
                board
                    .0
                    .iter()
                    .filter(|job| {
                        !jobs.holds(&job.id)
                            && !jobs.is_completed(&job.id)
                            && !jobs.is_dropped(&job.id)
                    })
                    .cloned()
                    .collect()
            });
            let refusing = player.is_some_and(|player| admission.turns_away(player, entity));
            (id.clone(), ChartStationLive { refusing, posted })
        })
        .collect();
    live.sort_by(|a, b| a.0.cmp(&b.0));
    live
}

/// The live facts of the found station `id`, or [`OFF_WINDOW`] off the
/// window.
pub(crate) fn live_of<'a>(
    live: &'a [(GeneratedBodyId, ChartStationLive)],
    id: &GeneratedBodyId,
) -> &'a ChartStationLive {
    live.iter()
        .find(|(each, _)| each == id)
        .map_or(&OFF_WINDOW, |(_, facts)| facts)
}

/// What the Sectors scene was last built for, beyond the chart, the jobs and
/// the theme, whose change ticks say so themselves.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChartSceneBuild {
    player_cell: SectorCoord,
    selected: Option<MapChartMarkType>,
    layer: i32,
    live: Vec<(GeneratedBodyId, ChartStationLive)>,
}

/// What one label of the Sectors view shows, and where.
struct ChartLabelSpec {
    anchor: Vec3,
    mark: Option<MapChartMarkType>,
    icon: ChartIconType,
    /// The label's text; empty for a job mark, which shows its glyph alone.
    text: String,
    code: String,
    tone: UiColorType,
    refusing: bool,
}

/// Build the Sectors scene and its labels while the view shows, rebuild them
/// when the chart, the jobs, the selection, the player's cell, the focused
/// layer, a station's live facts or the theme changes, and tear them down
/// when the view goes. Hides the local rings and hub meanwhile. Stacks the
/// jobs by cell into [`MapRuntime::chart_jobs`] and clears a selected job
/// mark once its cell holds no job, before the detail panel reads the
/// selection.
#[expect(
    clippy::too_many_arguments,
    reason = "the chart, the live stations, the scene assets and the viewport its labels sit on"
)]
pub(crate) fn manage_map_chart(
    mut commands: Commands,
    mut runtime: ResMut<MapRuntime>,
    (chart, jobs): (Res<Chart>, Res<Jobs>),
    (edge, extent): (Option<Res<ChartSectorEdge>>, Option<Res<ChartExtent>>),
    contacts: MapContacts,
    admission: DockAdmission,
    q_stations: Query<(Entity, &GeneratedBodyId, Option<&JobBoard>), With<StationMarker>>,
    (theme, icons): (Res<ActiveUiTheme>, Res<InterfaceIcons>),
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    q_viewport: Query<Entity, With<MapViewportMarker>>,
    mut q_anchor: Query<&mut Visibility, With<MapFocusAnchor>>,
    mut built_for: Local<Option<ChartSceneBuild>>,
) {
    let local = if runtime.chart {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut visibility in &mut q_anchor {
        visibility.set_if_neq(local);
    }
    let wanted = runtime.active && runtime.chart && runtime.scene_root.is_some();
    let (Some(edge), Some(extent), Some(mut meshes), Some(mut materials), Ok(viewport), true) =
        (edge, extent, meshes, materials, q_viewport.single(), wanted)
    else {
        if runtime.chart_root.is_some() || !runtime.chart_labels.is_empty() {
            drop_map_chart(&mut commands, &mut runtime);
        }
        if runtime.chart_player_cell.is_some()
            || !runtime.chart_live.is_empty()
            || !runtime.chart_jobs.is_empty()
            || !runtime.chart_cells.is_empty()
        {
            runtime.chart_player_cell = None;
            runtime.chart_live.clear();
            runtime.chart_jobs.clear();
            runtime.chart_cells.clear();
        }
        *built_for = None;
        return;
    };
    let player_cell = SectorCoord::containing(Meters3::from_engine(contacts.focus()), edge.0);
    let player = contacts.player_frame().map(|(entity, _, _)| entity);
    let live = chart_station_live(&chart, &jobs, player, &q_stations, &admission);
    let stacks = stack_chart_jobs(&jobs, contacts.player_hold(), &live);
    // A job mark whose last job was dropped, handed in or taken off its
    // board has no label: a selection left on it would leave the panel on
    // nothing.
    if let Some(MapChartMarkType::Jobs(cell)) = runtime.chart_selected {
        if !stacks.iter().any(|stack| stack.cell == cell) {
            runtime.chart_selected = None;
        }
    }
    // The lit row goes once the selection leaves the job mark that holds
    // its job, or the job leaves the mark.
    let lit = match (&runtime.chart_job, &runtime.chart_selected) {
        (Some(job), Some(MapChartMarkType::Jobs(cell))) => stacks.iter().any(|stack| {
            stack.cell == *cell && stack.jobs.iter().any(|entry| entry.job.id == *job)
        }),
        (job, _) => job.is_none(),
    };
    if !lit {
        runtime.chart_job = None;
    }
    if runtime.chart_jobs != stacks {
        runtime.chart_jobs = stacks;
    }
    let build = ChartSceneBuild {
        player_cell,
        selected: runtime.chart_selected.clone(),
        layer: runtime.chart_layer,
        live,
    };
    if runtime.chart_root.is_some()
        && built_for.as_ref() == Some(&build)
        && !chart.is_changed()
        && !jobs.is_changed()
        && !extent.is_changed()
        && !theme.is_changed()
    {
        return;
    }
    drop_map_chart(&mut commands, &mut runtime);
    runtime.chart_player_cell = Some(player_cell);
    if runtime.chart_live != build.live {
        runtime.chart_live.clone_from(&build.live);
    }
    let selected_cell = build.selected.as_ref().map(chart_mark_cell);
    *built_for = Some(build);
    let Some(scene_root) = runtime.scene_root else {
        return;
    };
    let root = commands
        .spawn((
            MapChartRoot,
            Name::new("NovaOsMapChart"),
            Transform::default(),
            Visibility::Visible,
            ChildOf(scene_root),
        ))
        .id();
    runtime.chart_root = Some(root);

    // The cells: every cell of the grid on the focused layer, plus every
    // visited cell off it. A bounded world charts no cell outside its
    // extent.
    // The Map tilts below the layer, so the cells draw both faces.
    let mut painter = ChartPainter::new(&mut meshes, None);
    let mut cells: Vec<SectorCoord> = chart.visited().map(|(coord, _)| coord).collect();
    for coord in chart_grid(&extent.0, player_cell, runtime.chart_layer) {
        if !cells.contains(&coord) {
            cells.push(coord);
        }
    }
    runtime.chart_cells.clone_from(&cells);
    for coord in cells {
        let look = chart_cell_look(chart.cell(coord).map(|cell| cell.clusters.as_slice()));
        let parts = painter.cell(
            &mut materials,
            &theme,
            look,
            chart_cell_position(coord, player_cell),
            coord == player_cell,
            selected_cell == Some(coord),
        );
        for (mesh, material, at) in parts {
            commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                at,
                RenderLayers::layer(MAP_LAYER),
                ChildOf(root),
            ));
        }
    }

    // Stations side by side in the cell that generated them, then each
    // cell's one job mark.
    let marks: Vec<(MapChartMarkType, SectorCoord, ChartIconType, UiColorType)> = chart
        .stations()
        .iter()
        .map(|station| {
            (
                MapChartMarkType::Station(station.id.clone()),
                station.id.origin,
                ChartIconType::Station,
                chart_station_color(station.derelict, station.owned),
            )
        })
        .chain(runtime.chart_jobs.iter().map(|stack| {
            (
                MapChartMarkType::Jobs(stack.cell),
                stack.cell,
                ChartIconType::Job,
                ChartIconType::Job.color(),
            )
        }))
        .collect();
    let mut labels = Vec::with_capacity(marks.len() + 1);
    for (mark, cell, icon, tone) in &marks {
        let in_cell: Vec<&MapChartMarkType> = marks
            .iter()
            .filter(|(_, other, _, _)| other == cell)
            .map(|(other, _, _, _)| other)
            .collect();
        let slot = in_cell.iter().position(|other| *other == mark).unwrap_or(0);
        let shift = (slot as f32 - (in_cell.len() - 1) as f32 * 0.5) * MAP_CHART_MARK_SPACING;
        let anchor =
            chart_cell_position(*cell, player_cell) + Vec3::new(shift, MAP_CHART_MARK_LIFT, 0.0);
        let Some(code) = chart_mark_code(&chart, mark) else {
            continue;
        };
        let (text, refusing) = match mark {
            MapChartMarkType::Station(id) => {
                (code.clone(), live_of(&runtime.chart_live, id).refusing)
            }
            MapChartMarkType::Jobs(_) | MapChartMarkType::Cell(_) => (String::new(), false),
        };
        labels.push(ChartLabelSpec {
            anchor,
            mark: Some(mark.clone()),
            icon: *icon,
            text,
            code,
            tone: *tone,
            refusing,
        });
    }

    // The own ship, where it stands in its cell.
    let within = (Meters3::from_engine(contacts.focus()).0 - player_cell.centre(edge.0).0)
        / edge.0.get()
        * MAP_CHART_CELL;
    labels.push(ChartLabelSpec {
        anchor: within + Vec3::Y * MAP_CHART_MARK_LIFT * 0.5,
        mark: None,
        icon: ChartIconType::You,
        text: "YOU".to_string(),
        code: "YOU".to_string(),
        tone: ChartIconType::You.color(),
        refusing: false,
    });

    for spec in labels {
        let selected = spec.mark.is_some() && spec.mark == runtime.chart_selected;
        let label = spawn_chart_label(&mut commands, viewport, &icons, spec, selected);
        runtime.chart_labels.push(label);
    }
}

/// Despawn the Sectors scene and its labels, if they stand.
pub(crate) fn drop_map_chart(commands: &mut Commands, runtime: &mut MapRuntime) {
    if let Some(root) = runtime.chart_root.take() {
        commands.entity(root).try_despawn();
    }
    for label in runtime.chart_labels.drain(..) {
        commands.entity(label).try_despawn();
    }
}

/// Spawn one label under the viewport, hidden until projected: the mark's
/// glyph and text, if any, in its tone on the deep field, or the ink face with the
/// inverse ink when it is the selection, framed in the danger colour when
/// the station refuses the player. A mark's label is a button named
/// `MapChartMark{code}` that selects the mark; the own ship's takes no
/// clicks.
fn spawn_chart_label(
    commands: &mut Commands,
    viewport: Entity,
    icons: &InterfaceIcons,
    spec: ChartLabelSpec,
    selected: bool,
) -> Entity {
    let clickable = spec.mark.is_some();
    let ink = if selected {
        UiColorType::TextInverse
    } else {
        spec.tone
    };
    let face = if selected {
        (UiColorType::Text, 1.0)
    } else {
        MAP_CHART_LABEL_FACE
    };
    let mut label = commands.spawn((
        MapChartLabel {
            anchor: spec.anchor,
            mark: spec.mark,
        },
        Node {
            position_type: PositionType::Absolute,
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            padding: view_label_pad(),
            border: UiRect::all(Val::Px(BORDER_W)),
            ..default()
        },
        Visibility::Hidden,
        ZIndex(i32::from(clickable) + i32::from(selected)),
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(face.0, face.1),
        BorderColor::all(Color::NONE),
        ThemedBorder::alpha(UiColorType::Danger, if spec.refusing { 1.0 } else { 0.0 }),
        ThemedRadius::control(),
        ChildOf(viewport),
    ));
    label.with_children(|label| {
        label.spawn(icon_node(icons.chart(spec.icon), ink, MAP_CHART_GLYPH_PX));
        if !spec.text.is_empty() {
            label.spawn((text_toned(spec.text, TextRole::Body, ink), Pickable::IGNORE));
        }
    });
    if clickable {
        label
            .insert((
                bevy::ui_widgets::Button,
                // A click on the selection again clears it; the handler cues
                // every change.
                ButtonCueType::Owned,
                Name::new(format!("MapChartMark{}", spec.code)),
            ))
            .observe(on_map_chart_label_click);
    } else {
        label.insert(Pickable::IGNORE);
    }
    label.id()
}

/// Put the orbit centre on `mark`'s cell, keeping the radius and angles.
pub(crate) fn focus_chart_mark(
    orbit: &mut MapOrbit,
    mark: &MapChartMarkType,
    player_cell: SectorCoord,
) {
    orbit.center = chart_cell_position(chart_mark_cell(mark), player_cell);
}

/// Select `mark` in the Sectors view and focus the view on its cell, or
/// clear the selection when `mark` is the selected one, so the panel returns
/// to the overview and the view stays put.
pub(crate) fn toggle_chart_mark(
    runtime: &mut MapRuntime,
    orbit: Option<Mut<MapOrbit>>,
    mark: &MapChartMarkType,
) {
    if runtime.chart_selected.as_ref() == Some(mark) {
        runtime.chart_selected = None;
    } else {
        runtime.chart_selected = Some(mark.clone());
        runtime.chart_layer = chart_mark_cell(mark).y;
        if let (Some(mut orbit), Some(player_cell)) = (orbit, runtime.chart_player_cell) {
            focus_chart_mark(&mut orbit, mark, player_cell);
        }
    }
}

/// Toggle a mark's selection when its label is activated, with one click.
pub(crate) fn on_map_chart_label_click(
    activate: On<Activate>,
    q_label: Query<&MapChartLabel>,
    mut runtime: ResMut<MapRuntime>,
    mut q_camera: Query<&mut MapOrbit, With<MapCameraMarker>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(MapChartLabel {
        mark: Some(mark), ..
    }) = q_label.get(activate.entity)
    else {
        return;
    };
    toggle_chart_mark(&mut runtime, q_camera.single_mut().ok(), mark);
    play_menu_select(&mut commands, bank.as_deref());
}

/// The ray into the map scene under the window point `pointer`, in logical
/// pixels, or `None` when it is off the view. The camera draws into an image
/// whose pixels are the view node's physical pixels.
fn map_view_ray(
    pointer: Vec2,
    camera: &Camera,
    pose: &GlobalTransform,
    node: &ComputedNode,
    transform: &UiGlobalTransform,
) -> Option<Ray3d> {
    let scale = node.inverse_scale_factor();
    if scale <= 0.0 {
        return None;
    }
    let size = node.size();
    let local = pointer / scale - (transform.translation - size * 0.5);
    if local.cmplt(Vec2::ZERO).any() || local.cmpgt(size).any() {
        return None;
    }
    camera.viewport_to_world(pose, local).ok()
}

/// Select the cell of the focused layer under a primary click on the
/// Sectors view itself, with one click; a click on the selected cell clears
/// it. A click on a label or an overlay stops at that node.
pub(crate) fn on_map_viewport_click(
    click: On<PointerClick>,
    mut runtime: ResMut<MapRuntime>,
    extent: Option<Res<ChartExtent>>,
    mut q_camera: Query<(&Camera, &Transform, &mut MapOrbit), With<MapCameraMarker>>,
    q_viewport: Query<(&ComputedNode, &UiGlobalTransform), With<MapViewportMarker>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary
        || click.original_event_target() != click.entity
        || !runtime.chart
    {
        return;
    }
    let (Ok((camera, transform, orbit)), Ok((node, ui)), Some(player_cell), Some(extent)) = (
        q_camera.single_mut(),
        q_viewport.get(click.entity),
        runtime.chart_player_cell,
        extent,
    ) else {
        return;
    };
    // The camera's parent, the scene root, stands at the origin.
    let pose = GlobalTransform::from(*transform);
    let Some(cell) = map_view_ray(click.pointer.position, camera, &pose, node, ui)
        .and_then(|ray| chart_cell_under(ray, player_cell, runtime.chart_layer, &extent.0))
    else {
        return;
    };
    toggle_chart_mark(&mut runtime, Some(orbit), &MapChartMarkType::Cell(cell));
    play_menu_select(&mut commands, bank.as_deref());
}

/// Where the centre of `cell` shows on the screen while the Sectors view
/// stands, in logical window pixels: the point a click selects it at. `None`
/// with the view down or the cell off it. For walks that pick a cell with
/// the harness pointer.
pub fn map_sectors_cell_point(world: &mut World, cell: SectorCoord) -> Option<Vec2> {
    let player_cell = world.get_resource::<MapRuntime>()?.chart_player_cell?;
    let mut q_camera = world.query_filtered::<(&Camera, &Transform), With<MapCameraMarker>>();
    let (camera, transform) = q_camera.single(world).ok()?;
    let pose = GlobalTransform::from(*transform);
    let local = camera
        .world_to_viewport(&pose, chart_cell_position(cell, player_cell))
        .ok()?;
    let mut q_viewport =
        world.query_filtered::<(&ComputedNode, &UiGlobalTransform), With<MapViewportMarker>>();
    let (node, ui) = q_viewport.single(world).ok()?;
    let size = node.size();
    (local.cmpge(Vec2::ZERO).all() && local.cmple(size).all())
        .then(|| (local + ui.translation - size * 0.5) * node.inverse_scale_factor())
}

/// The cells the Sectors view draws while it stands, in draw order; empty
/// with the view down. For walks that check what the view shows.
pub fn map_sectors_cells(world: &World) -> Vec<SectorCoord> {
    world
        .get_resource::<MapRuntime>()
        .map_or_else(Vec::new, |runtime| runtime.chart_cells.clone())
}

/// Lay chart labels out in screen space. Each `(anchor, size)`, in logical
/// pixels and in placing order, answers its label's top-left corner: beside
/// its anchor, or just under the placed labels it would overlap. No two
/// answered labels overlap; a label takes the first free top of its own and
/// each placed label's bottom, so each costs at most one try per placed label.
pub fn stack_chart_labels(labels: &[(Vec2, Vec2)]) -> Vec<Vec2> {
    let mut placed: Vec<Rect> = Vec::with_capacity(labels.len());
    for &(anchor, size) in labels {
        let start = anchor + MAP_CHART_LABEL_OFFSET;
        let rect_at = |top: f32| {
            let min = Vec2::new(start.x, top);
            Rect::from_corners(min, min + size)
        };
        let mut tops: Vec<f32> = placed
            .iter()
            .map(|other| other.max.y + MAP_CHART_LABEL_GAP)
            .filter(|top| *top > start.y)
            .collect();
        tops.push(start.y);
        tops.sort_by(f32::total_cmp);
        let rect = tops
            .into_iter()
            .map(rect_at)
            .find(|rect| placed.iter().all(|other| rect.intersect(*other).is_empty()))
            .expect("the top under every placed label is free");
        placed.push(rect);
    }
    placed.iter().map(|rect| rect.min).collect()
}

/// Place each label beside its anchor through the map camera, stacked clear
/// of the others ([`stack_chart_labels`]), and hide the ones whose anchor is
/// off the viewport or whose stack runs past its bottom.
pub(crate) fn project_map_chart_labels(
    runtime: Res<MapRuntime>,
    q_camera: Query<(&Camera, &Transform), With<MapCameraMarker>>,
    q_viewport: Query<&ComputedNode, With<MapViewportMarker>>,
    mut q_label: Query<(
        Entity,
        &MapChartLabel,
        &ComputedNode,
        &mut Node,
        &mut Visibility,
    )>,
) {
    if !runtime.active || !runtime.chart {
        return;
    }
    let (Ok((camera, transform)), Ok(computed)) = (q_camera.single(), q_viewport.single()) else {
        return;
    };
    if camera.physical_target_size() != Some(computed.size().round().as_uvec2()) {
        return;
    }
    // `drive_map_camera` moved the camera this frame, but its
    // `GlobalTransform` propagates after the UI lays these labels out, so it
    // would place every label a frame behind a turning view. The camera's
    // parent, the scene root, stands at the origin.
    let pose = GlobalTransform::from(*transform);
    let to_logical = computed.inverse_scale_factor();
    let size = computed.size() * to_logical;
    let mut shown: Vec<(Entity, Vec2, Vec2)> = Vec::new();
    for (entity, label, label_node, _, mut visibility) in &mut q_label {
        let projected = camera
            .world_to_viewport(&pose, label.anchor)
            .ok()
            .map(|p| p * to_logical)
            .filter(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= size.x && p.y <= size.y);
        match projected {
            Some(p) => shown.push((
                entity,
                p,
                label_node.size() * label_node.inverse_scale_factor(),
            )),
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    // Top to bottom, then left to right: a crowded label moves down under
    // the ones above it on screen.
    shown.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
    let placing: Vec<(Vec2, Vec2)> = shown.iter().map(|&(_, p, extent)| (p, extent)).collect();
    for (&(entity, _, extent), corner) in shown.iter().zip(stack_chart_labels(&placing)) {
        let Ok((_, _, _, mut node, mut visibility)) = q_label.get_mut(entity) else {
            continue;
        };
        // The viewport clips its children: a label stacked past its bottom
        // would show cut, so it hides.
        if corner.y + extent.y > size.y {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let (left, top) = (Val::Px(corner.x), Val::Px(corner.y));
        if node.left != left || node.top != top {
            node.left = left;
            node.top = top;
        }
        visibility.set_if_neq(Visibility::Inherited);
    }
}

/// Side of a legend swatch, in logical px.
const MAP_LEGEND_SWATCH_PX: f32 = 12.0;

/// One legend swatch: a cell's fill and edge, as the painter draws it.
fn legend_swatch(fill: Option<(UiColorType, f32)>, edge: (UiColorType, f32)) -> impl Bundle {
    let (fill_tone, fill_alpha) = fill.unwrap_or((UiColorType::Background, 0.0));
    (
        Node {
            width: px(MAP_LEGEND_SWATCH_PX),
            height: px(MAP_LEGEND_SWATCH_PX),
            border: UiRect::all(px(BORDER_W)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(fill_tone, fill_alpha),
        BorderColor::all(Color::NONE),
        ThemedBorder::alpha(edge.0, edge.1),
        Pickable::IGNORE,
    )
}

/// The legend the Sectors view shows: a swatch per cluster tone, a visited
/// and a never-entered cell, then the glyph of a station, the player's own
/// station, a dead station, a job mark and you. The list is fixed: a key
/// entry stands whether or not the chart holds such a mark.
pub(crate) fn spawn_chart_legend(legend: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    let word = |entry: &mut ChildSpawnerCommands, label: &str| {
        entry.spawn((
            text_toned(label, TextRole::Label, UiColorType::TextMuted),
            Pickable::IGNORE,
        ));
    };
    for cluster in ClusterType::ALL {
        let look = chart_cell_look(Some(&[cluster]));
        legend.spawn(legend_entry()).with_children(|entry| {
            entry.spawn(legend_swatch(look.fill, look.edge));
            word(entry, ChartIconType::of(cluster).label());
        });
    }
    for (visited, label) in [(Some(&[][..]), "Visited"), (None, "Not visited")] {
        let look = chart_cell_look(visited);
        legend.spawn(legend_entry()).with_children(|entry| {
            entry.spawn(legend_swatch(look.fill, look.edge));
            word(entry, label);
        });
    }
    for (icon, tone, label) in [
        (
            ChartIconType::Station,
            ChartIconType::Station.color(),
            "Station",
        ),
        (
            ChartIconType::Station,
            chart_station_color(false, true),
            "Yours",
        ),
        (
            ChartIconType::Station,
            chart_station_color(true, false),
            "Dead station",
        ),
        (ChartIconType::Job, ChartIconType::Job.color(), "Job"),
        (ChartIconType::You, ChartIconType::You.color(), "You"),
    ] {
        legend.spawn(legend_entry()).with_children(|entry| {
            entry.spawn(icon_node(icons.chart(icon), tone, LEGEND_ICON_PX));
            word(entry, label);
        });
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_ship::prelude::{DockedPort, DockingSectionMarker};

    use super::*;
    use crate::stations::StationPickType;

    /// A found station refuses the player on the chart for hostility,
    /// whatever its ports hold: an Enemy station refuses with a free port and
    /// with every port held, while a Player-side station whose one port the
    /// player's own dock holds and a Neutral one with every port held stay
    /// clear.
    #[test]
    fn the_chart_marks_a_station_refusing_for_hostility_whatever_its_ports_hold() {
        let mut world = World::new();
        world.init_resource::<Chart>();
        world.init_resource::<Jobs>();
        world.init_resource::<Encounters>();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                Allegiance::Player,
            ))
            .id();
        let mut station = |index: u32, allegiance: Allegiance, held: bool| {
            let id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", index);
            world
                .resource_mut::<Chart>()
                .find_station(&id, false, false, None, 0.0);
            let entity = world
                .spawn((SpaceshipRootMarker, StationMarker, allegiance, id.clone()))
                .id();
            let port = world.spawn((DockingSectionMarker, ChildOf(entity))).id();
            if held {
                world
                    .entity_mut(port)
                    .insert(DockedPort(Entity::PLACEHOLDER));
            }
            id
        };
        let ally = station(0, Allegiance::Player, true);
        let enemy = station(1, Allegiance::Enemy, false);
        let neutral = station(2, Allegiance::Neutral, true);
        let full_enemy = station(3, Allegiance::Enemy, true);

        let live = world
            .run_system_once(
                move |chart: Res<Chart>,
                      jobs: Res<Jobs>,
                      stations: Query<
                    (Entity, &GeneratedBodyId, Option<&JobBoard>),
                    With<StationMarker>,
                >,
                      admission: DockAdmission| {
                    chart_station_live(&chart, &jobs, Some(player), &stations, &admission)
                },
            )
            .expect("the chart reads the live stations");
        let refusing = |id: &GeneratedBodyId| live_of(&live, id).refusing;
        assert!(
            !refusing(&ally),
            "the player's own dock holding the ally's port is no refusal"
        );
        assert!(
            refusing(&enemy),
            "an Enemy station with a free port refuses"
        );
        assert!(
            !refusing(&neutral),
            "a Neutral station with every port held is no refusal"
        );
        assert!(
            refusing(&full_enemy),
            "an Enemy station with every port held still refuses"
        );
    }

    /// Jobs stack by cell: three jobs in one cell, two held and one posted,
    /// make one stack, held first in accept order, then the posted one; a
    /// held job in another cell makes a second stack; a recovery stacks in
    /// its wreck's cell, not its poster's; a cell with no job has none.
    #[test]
    fn jobs_stack_into_one_mark_per_cell_that_holds_a_job() {
        let home = SectorCoord::new(1, 0, 0);
        let away = SectorCoord::new(-2, 0, 3);
        let station = GeneratedBodyId::new(home, "cluster_1_0_0_station", 0);
        let other = GeneratedBodyId::new(away, "cluster_n2_0_3_station", 0);
        let wreck_cell = SectorCoord::new(0, 1, 0);
        let wreck = GeneratedBodyId::new(wreck_cell, "cluster_0_1_0_wreck", 0);
        let job = |poster: &GeneratedBodyId, slot: u32, kind: JobType| Job {
            id: JobId::slot(poster.clone(), slot, 0),
            kind,
            target: poster.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100 + slot),
        };
        let bring = |count: u32| JobType::Procure {
            item: ItemDesignId::from("IronOre"),
            count,
        };
        let mut jobs = Jobs::default();
        jobs.accept(job(&station, 0, bring(4)));
        jobs.accept(job(&other, 0, bring(2)));
        let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
        jobs.accept(job(
            &station,
            1,
            JobType::Procure {
                item: plate.clone(),
                count: 6,
            },
        ));
        // The hold carries the plates: that procurement alone is ready.
        let hold = ShipInventory::new(
            &nova_gameplay::test_support::test_items(),
            1_000_000,
            [(plate, 6)],
        );
        jobs.accept(job(
            &station,
            2,
            JobType::Recover {
                wreck: wreck.clone(),
                wreck_name: "Vell derelict".to_string(),
                item: ItemDesignId::from("Frame"),
                count: 3,
            },
        ));
        let live = vec![(
            station.clone(),
            ChartStationLive {
                refusing: false,
                posted: vec![job(&station, 3, bring(8))],
            },
        )];

        let stacks = stack_chart_jobs(&jobs, Some(&hold), &live);
        let cells: Vec<SectorCoord> = stacks.iter().map(|stack| stack.cell).collect();
        let mut wanted = vec![home, away, wreck_cell];
        wanted.sort();
        assert_eq!(
            cells, wanted,
            "one stack per cell with a job, in cell order"
        );
        let at = |cell: SectorCoord| {
            stacks
                .iter()
                .find(|stack| stack.cell == cell)
                .map(|stack| {
                    stack
                        .jobs
                        .iter()
                        .map(|entry| (entry.job.id.clone(), entry.state))
                        .collect::<Vec<_>>()
                })
                .unwrap()
        };
        assert_eq!(
            at(home),
            vec![
                (
                    JobId::slot(station.clone(), 0, 0),
                    ChartJobStateType::Assigned
                ),
                (JobId::slot(station.clone(), 1, 0), ChartJobStateType::Done),
                (
                    JobId::slot(station.clone(), 3, 0),
                    ChartJobStateType::Available
                ),
            ]
        );
        assert_eq!(
            at(away),
            vec![(
                JobId::slot(other.clone(), 0, 0),
                ChartJobStateType::Assigned
            )]
        );
        assert_eq!(
            at(wreck_cell),
            vec![(
                JobId::slot(station.clone(), 2, 0),
                ChartJobStateType::Assigned
            )]
        );
        assert!(stack_chart_jobs(&Jobs::default(), None, &[]).is_empty());
    }

    /// Chart labels lay out in screen space: a docked ship's YOU tag on its
    /// station's anchor moves just under the station's label, a label clear
    /// of the others keeps its place beside its anchor, and six labels on one
    /// anchor stack with no two overlapping.
    #[test]
    fn chart_labels_that_would_overlap_stack_below_each_other_and_apart_labels_keep_their_place() {
        let station = (Vec2::new(300.0, 200.0), Vec2::new(70.0, 18.0));
        let you = (Vec2::new(302.0, 201.0), Vec2::new(32.0, 17.0));
        let apart = (Vec2::new(40.0, 40.0), Vec2::new(50.0, 18.0));
        let corners = stack_chart_labels(&[station, you, apart]);
        assert_eq!(corners[0], station.0 + MAP_CHART_LABEL_OFFSET);
        assert_eq!(
            corners[1],
            Vec2::new(
                you.0.x + MAP_CHART_LABEL_OFFSET.x,
                corners[0].y + station.1.y + MAP_CHART_LABEL_GAP
            ),
            "YOU stands just under the station's label"
        );
        assert_eq!(corners[2], apart.0 + MAP_CHART_LABEL_OFFSET);

        let crowd = [(Vec2::new(500.0, 300.0), Vec2::new(60.0, 18.0)); 6];
        let corners = stack_chart_labels(&crowd);
        let rects: Vec<Rect> = corners
            .iter()
            .zip(&crowd)
            .map(|(corner, (_, size))| Rect::from_corners(*corner, *corner + *size))
            .collect();
        for (index, rect) in rects.iter().enumerate() {
            for other in &rects[index + 1..] {
                assert!(
                    rect.intersect(*other).is_empty(),
                    "{rect:?} overlaps {other:?}"
                );
            }
        }
    }

    /// The Route value counts one sector per cell stepped on each axis, and
    /// none for the player's own cell.
    #[test]
    fn the_route_counts_one_sector_per_cell_stepped_on_each_axis() {
        let from = SectorCoord::new(1, 0, -2);
        assert_eq!(route_sectors(from, from), 0);
        assert_eq!(route_sectors(from, SectorCoord::new(3, 0, -3)), 3);
        assert_eq!(route_sectors(from, SectorCoord::new(1, -1, -2)), 1);
    }

    /// A click on the Sectors view picks the cell of the focused layer under
    /// the pointer: a ray down onto a cell centre of a layer under the
    /// player's picks that cell, a ray from above that misses the grid's
    /// reach or points away from the layer picks nothing.
    #[test]
    fn a_click_picks_the_cell_of_the_focused_layer_under_the_pointer() {
        let chart_cell_under =
            |ray, player, layer| chart_cell_under(ray, player, layer, &WorldExtentType::Unbounded);
        let player = SectorCoord::new(4, 2, -1);
        let down = |x: f32, z: f32| Ray3d::new(Vec3::new(x, 500.0, z), Dir3::NEG_Y);
        assert_eq!(
            chart_cell_under(
                down(2.0 * MAP_CHART_CELL + 20.0, -MAP_CHART_CELL),
                player,
                1
            ),
            Some(SectorCoord::new(6, 1, -2))
        );
        assert_eq!(
            chart_cell_under(down(0.0, 0.0), player, 2),
            Some(player),
            "the player's own cell"
        );
        assert_eq!(
            chart_cell_under(
                down((MAP_CHART_REACH + 1) as f32 * MAP_CHART_CELL, 0.0),
                player,
                2
            ),
            None,
            "past the grid's reach"
        );
        let up = Ray3d::new(Vec3::new(0.0, 500.0, 0.0), Dir3::Y);
        assert_eq!(chart_cell_under(up, player, 2), None, "away from the layer");
    }

    /// A one-sector world draws its one cell and picks nothing else, from
    /// inside it or after the player flew out past its face; the view opens
    /// on the cell, framed at the centre, on its layer.
    #[test]
    fn a_one_sector_world_draws_and_picks_its_cell_alone() {
        let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
        let down = |x: f32, z: f32| Ray3d::new(Vec3::new(x, 500.0, z), Dir3::NEG_Y);
        for player in [SectorCoord::ORIGIN, SectorCoord::new(1, 0, 0)] {
            assert_eq!(chart_grid(&one, player, 0), [SectorCoord::ORIGIN]);
            let at = chart_cell_position(SectorCoord::ORIGIN, player);
            assert_eq!(
                chart_cell_under(down(at.x, at.z), player, 0, &one),
                Some(SectorCoord::ORIGIN)
            );
            assert_eq!(
                chart_cell_under(down(at.x + MAP_CHART_CELL, at.z), player, 0, &one),
                None,
                "the cell past the face is not drawn"
            );
        }
        assert!(chart_grid(&one, SectorCoord::ORIGIN, 1).is_empty());
        assert_eq!(
            chart_grid(&WorldExtentType::Unbounded, SectorCoord::ORIGIN, 0).len(),
            49
        );

        let mut orbit = MapOrbit {
            theta: 0.0,
            phi: 0.0,
            radius: 0.0,
            center: Vec3::ONE,
        };
        let outside = SectorCoord::new(1, -1, 0);
        frame_chart(&mut orbit, &one, outside);
        assert_eq!(chart_home_layer(&one, outside), 0);
        assert_eq!(
            orbit.center,
            chart_cell_position(SectorCoord::ORIGIN, outside)
        );
        assert!(orbit.radius < MAP_CHART_RADIUS, "one cell fills the view");
    }

    /// The layer stepper shows in the Sectors view of a world with more than
    /// one layer and hides in one with a single layer, where the keys step
    /// nowhere.
    #[test]
    fn a_one_layer_world_shows_no_layer_stepper() {
        let mut world = World::new();
        world.insert_resource(MapRuntime {
            chart: true,
            ..default()
        });
        let stepper = world.spawn((MapLayerControls, Node::default())).id();
        let shown = |world: &mut World, cells: Vec<SectorCoord>| {
            world.insert_resource(ChartExtent(WorldExtentType::Sectors(cells)));
            world.run_system_once(sync_map_view_controls).unwrap();
            world.get::<Node>(stepper).unwrap().display
        };
        let row = vec![SectorCoord::ORIGIN, SectorCoord::new(1, 0, 0)];
        assert_eq!(shown(&mut world, row), Display::None);
        let column = vec![SectorCoord::ORIGIN, SectorCoord::new(0, 1, 0)];
        assert_eq!(shown(&mut world, column), Display::Flex);

        let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
        let mut runtime = MapRuntime::default();
        step_chart_layer(&mut runtime, None, 1, &one);
        assert_eq!(runtime.chart_layer, 0, "the keys step nowhere");
        step_chart_layer(&mut runtime, None, 1, &WorldExtentType::Unbounded);
        assert_eq!(runtime.chart_layer, 1);
    }

    /// Open in links a station to the Stations page only when that page
    /// lists it: the player's own station anywhere, any other station only
    /// while docked at it.
    #[test]
    fn show_in_stations_links_only_the_docked_or_an_owned_station() {
        let id = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let other = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 1);
        assert_eq!(
            station_link(&id, true, None),
            Some(StationPickType::Owned(id.clone()))
        );
        assert_eq!(
            station_link(&id, false, Some(&id)),
            Some(StationPickType::Docked)
        );
        assert_eq!(station_link(&id, false, Some(&other)), None);
        assert_eq!(station_link(&id, false, None), None);
    }
}
