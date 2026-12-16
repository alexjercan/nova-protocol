//! The TAB interface's Research pane: the player's research tree, queue and
//! detail ([`PlayerResearch`]). The queue is global: it runs on the play
//! clock docked or not, with or without an owned station, and pays each
//! unit from the controlled hull's hold. The pane opens over a paused
//! world, so the queue it changes runs once the interface closes.
//!
//! The page splits into the tree panel and the detail panel. The
//! tree reads left to right (`tree`): a column per band and depth under the
//! band heads, and a link from each need into each node that needs it. A
//! node chip carries its state (Done, Running, Blocked, Queued n, Ready,
//! Locked) and, while it has units done, a units bar: a time-left bar with
//! no figure, lit while the node runs.
//!
//! The tree's viewport pans on both axes at the tree's one scale: the wheel
//! scrolls it down, the wheel's sideways motion and the wheel with Shift
//! scroll it across, and a press dragged past [`PAN_THRESHOLD`] pans it and
//! picks nothing on release. The Queue overlay stands over the viewport's
//! foot while the queue holds a node: the queue head first, each node as
//! the tree draws it, in rows that wrap, and the whole queue's work time. It
//! grows upward to half the viewport, then scrolls inside; it never moves
//! the tree. The tree takes a clearance under it as tall as the overlay, so
//! its last row pans clear of the overlay.
//!
//! A click on a node picks it ([`ResearchRuntime::picked`]); a click on the
//! picked node clears the pick. A double click on a tree node picks it and
//! starts it as its Research verb does, and does nothing more on a node whose
//! detail offers no Research verb. A double click on a Queue overlay chip
//! picks the node and cancels it as its Cancel verb does. The detail panel shows the player's
//! research: the Bonuses and the packs the queue needs against the
//! controlled hull's hold. A picked node's detail holds the only verbs (`detail`):
//! Research or Cancel on the title row, then packs and work time, progress,
//! and First, Up and Down for a queued node.
//!
//! Each frame [`update_research_view`] rebuilds the head, the tree or the detail only
//! where its part changed; [`sync_research_runs`] moves the time-left bars,
//! shares and remaining work times in place between rebuilds.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `view` | The node states and the player's research. |
//! | `detail` | The detail panel: the player's research or the picked node's. |
//! | `tree` | Where the tree draws each chip and each needs link. |
//! | `observe` | The pane's block of the channel player view, read off what the pane built. |

mod detail;
mod observe;
#[cfg(test)]
mod tests;
mod tree;
mod view;

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::{max_scroll_x, max_scroll_y, wheel_delta},
    theme::{UiColorType, BORDER_W},
    widget::DoubleClick,
};
use nova_world_base::prelude::ResearchCommand;

pub(crate) use self::{detail::*, observe::observe_research, tree::*, view::*};
use crate::{pane::InterfacePaneType, ships::close_pane_popups};

/// Glob-import surface: `use nova_interface::research::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{RESEARCH_CANCEL, RESEARCH_DOWN, RESEARCH_FIRST, RESEARCH_START, RESEARCH_UP},
        view::NodeStateType,
        ResearchRuntime, RESEARCH_DETAIL, RESEARCH_NODE_PREFIX, RESEARCH_PANE, RESEARCH_QUEUE,
        RESEARCH_QUEUE_PREFIX, RESEARCH_TREE, RESEARCH_TREE_VIEW,
    };
}

/// The name of the Research pane's body.
pub const RESEARCH_PANE: &str = "ResearchPane";

/// The name of the Research detail panel.
pub const RESEARCH_DETAIL: &str = "ResearchDetail";

/// The name of the tree's canvas: the band heads, the links and the chips.
pub const RESEARCH_TREE: &str = "ResearchTree";

/// The name prefix of a tree node chip; the node id follows.
pub const RESEARCH_NODE_PREFIX: &str = "ResearchNode-";

/// The name prefix of a Queue overlay chip; the node id follows.
pub const RESEARCH_QUEUE_PREFIX: &str = "ResearchQueue-";

/// The name of the Queue overlay over the tree's foot.
pub const RESEARCH_QUEUE: &str = "ResearchQueue";

/// The name of the tree's viewport, which pans on both axes.
pub const RESEARCH_TREE_VIEW: &str = "ResearchTreeView";

/// How far, in logical pixels, a press on the tree travels before it pans
/// the tree: a shorter travel is a click.
const PAN_THRESHOLD: f32 = 6.0;

/// A node chip's columns: the name, then the state.
const NODE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(80.0)).end(),
];

/// The Research pane's state that outlives its body.
#[derive(Resource, Debug, Default)]
pub struct ResearchRuntime {
    /// The picked node; `None` shows the player's research.
    pub picked: Option<ResearchNodeDesignId>,
    /// The node and chip the last click landed on, for a double click.
    pub(crate) click: DoubleClick<(ResearchNodeDesignId, ResearchChipType)>,
    /// The parts last built.
    pub(crate) view: ResearchView,
}

impl ResearchRuntime {
    /// Show the player's research with nothing picked, from a link on
    /// another page.
    pub fn show(&mut self) {
        self.picked = None;
    }
}

/// The head, the tree and the detail, as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResearchView {
    /// The body the parts were built into: a body rebuilt in one frame
    /// holds none of them.
    pub(crate) body: Option<Entity>,
    pub(crate) head: bool,
    pub(crate) tree: Option<(Option<PlayerResearchView>, Option<ResearchNodeDesignId>)>,
    /// Where the tree drew its heads, chips and links; `None` while it
    /// drew none.
    pub(crate) layout: Option<TreeLayout>,
    pub(crate) detail: Option<Option<ResearchDetailView>>,
    /// The queue head's progress this frame: the bars, shares and work
    /// times move to it in place.
    pub(crate) progress: HeadProgress,
}

/// The Research pane's body.
#[derive(Component)]
pub(crate) struct ResearchPaneMarker;

/// The tree panel's head.
#[derive(Component)]
pub(crate) struct ResearchHead;

/// The tree's viewport, which pans on both axes: the tree and its
/// clearance rebuild into it.
#[derive(Component)]
pub(crate) struct ResearchTreeScroll;

/// The drag on the tree's viewport: the node it started on, and whether it
/// pans. Its release picks nothing while it pans.
#[derive(Component, Debug, Default)]
pub(crate) struct ResearchTreeDrag {
    from: Option<Entity>,
    panning: bool,
}

/// The Queue overlay: it stands over the tree's foot while the queue holds
/// a node.
#[derive(Component)]
pub(crate) struct ResearchQueueOverlay;

/// The Queue overlay's chips, which scroll inside it.
#[derive(Component)]
pub(crate) struct ResearchQueueScroll;

/// The empty band under the tree, as tall as the Queue overlay.
#[derive(Component)]
pub(crate) struct ResearchQueueClearance;

/// The detail panel.
#[derive(Component)]
pub(crate) struct ResearchDetail;

/// A scrolling viewport of the pane: the tree, the queue or the detail.
#[derive(Component)]
pub(crate) struct ResearchScroll;

/// Where a node chip stands, which decides what its double click does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResearchChipType {
    /// On the tree canvas: a double click starts the node.
    Tree,
    /// In the Queue overlay: a double click cancels the node.
    Queue,
}

/// A node chip or a Queue overlay chip: a click picks the node.
#[derive(Component, Clone, Debug)]
struct ResearchNodeChip(ResearchNodeDesignId, ResearchChipType);

/// A node's time-left bar, moved in place by [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchBar(pub(crate) ResearchNodeDesignId);

/// A node's share in percent, written in place by [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchPercent(pub(crate) ResearchNodeDesignId);

/// The whole queue's time left, written in place by
/// [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchQueueTime;

/// The node whose pack card the detail panel shows, for
/// [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchPackTime(pub(crate) ResearchNodeDesignId);

/// Build the Research pane body: the tree panel and the detail panel.
pub(crate) fn research_body(body: &mut ChildSpawnerCommands) {
    body.spawn((ResearchPaneMarker, Name::new(RESEARCH_PANE), page_split()))
        .with_children(|split| {
            split
                .spawn((
                    Name::new("ResearchTreePanel"),
                    page_panel(Val::Auto, Overflow::clip()),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        ResearchHead,
                        Node {
                            flex_direction: FlexDirection::Column,
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ));
                    let mut tree = Entity::PLACEHOLDER;
                    panel
                        .spawn((
                            Name::new("ResearchTreeArea"),
                            Node {
                                flex_grow: 1.0,
                                min_height: px(0),
                                position_type: PositionType::Relative,
                                ..default()
                            },
                        ))
                        .with_children(|area| {
                            tree = area
                                .spawn((
                                    ResearchTreeScroll,
                                    ResearchScroll,
                                    ResearchTreeDrag::default(),
                                    Name::new(RESEARCH_TREE_VIEW),
                                    Node {
                                        width: percent(100),
                                        height: percent(100),
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::FlexStart,
                                        overflow: Overflow::scroll(),
                                        ..default()
                                    },
                                    ScrollPosition::default(),
                                    Hovered::default(),
                                ))
                                .observe(on_tree_drag)
                                .id();
                            area.spawn((
                                ResearchQueueOverlay,
                                Name::new(RESEARCH_QUEUE),
                                Node {
                                    display: Display::None,
                                    position_type: PositionType::Absolute,
                                    left: px(0),
                                    right: px(0),
                                    bottom: px(0),
                                    max_height: percent(50),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: px(metrics::GAP_S),
                                    padding: UiRect::all(px(metrics::GAP)),
                                    border: UiRect::top(px(BORDER_W)),
                                    ..default()
                                },
                                BackgroundColor(Color::NONE),
                                BorderColor::all(Color::NONE),
                                ThemedFill::new(UiColorType::Surface),
                                ThemedBorder::new(UiColorType::Border),
                            ));
                        });
                    // Under the area, so the Queue overlay never covers it.
                    panel.spawn((Name::new("ResearchTreeBar"), scroll_bar_x(tree)));
                });
            split.spawn((
                ResearchDetail,
                ResearchScroll,
                Name::new(RESEARCH_DETAIL),
                detail_panel(Overflow::scroll_y()),
                ScrollPosition::default(),
                Hovered::default(),
            ));
        });
}

/// Read the player's research and rebuild the head, the tree and the
/// detail where their part changed.
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_research_view(
    mut commands: Commands,
    reads: ResearchReads,
    mut runtime: ResMut<ResearchRuntime>,
    mut q_parts: ParamSet<(
        Query<Entity, With<ResearchHead>>,
        Query<Entity, With<ResearchTreeScroll>>,
        Query<Entity, With<ResearchDetail>>,
        Query<(Entity, &mut Node), With<ResearchQueueOverlay>>,
    )>,
    q_queue: Query<&ScrollPosition, With<ResearchQueueScroll>>,
) {
    let Ok(head) = q_parts.p0().single() else {
        runtime.view = ResearchView::default();
        return;
    };
    if runtime.view.body != Some(head) {
        runtime.view = ResearchView {
            body: Some(head),
            ..default()
        };
    }
    let runtime = &mut *runtime;
    let shown = reads.view();
    if runtime
        .picked
        .as_ref()
        .is_some_and(|id| shown.as_ref().is_none_or(|view| view.node(id).is_none()))
    {
        runtime.picked = None;
    }
    if !runtime.view.head {
        commands.entity(head).despawn_children();
        commands.entity(head).with_children(|head| {
            head.spawn(block_header("Research", ""));
        });
        runtime.view.head = true;
    }
    let progress = reads.head_progress();
    runtime.view.progress = progress;
    let tree = (shown.clone(), runtime.picked.clone());
    if runtime.view.tree.as_ref() != Some(&tree) {
        runtime.view.layout = None;
        if let (Ok(scroll), Some(tree_view)) = (q_parts.p1().single(), reads.tree()) {
            // The viewport keeps its pan: a pick rebuilds the tree in place.
            commands.entity(scroll).despawn_children();
            if let Some(view) = &tree.0 {
                let layout = TreeLayout::new(&view.places, |id| {
                    tree_view.get(id).map_or(&[], |node| node.needs.as_slice())
                });
                commands.entity(scroll).with_children(|scroll| {
                    spawn_tree(scroll, view, &layout, tree.1.as_ref(), progress);
                });
                runtime.view.layout = Some(layout);
            }
        }
        // A pick rebuilds the queue too: keep where it was scrolled.
        let y = q_queue.iter().next().map_or(0.0, |scroll| scroll.0.y);
        if let Ok((overlay, mut node)) = q_parts.p3().single_mut() {
            let queued = tree.0.as_ref().filter(|view| view.queue_shown());
            let display = if queued.is_some() {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
            commands.entity(overlay).despawn_children();
            if let Some(view) = queued {
                commands.entity(overlay).with_children(|overlay| {
                    spawn_queue(overlay, view, tree.1.as_ref(), progress, y);
                });
            }
        }
        runtime.view.tree = Some(tree);
    }
    let detail = shown.map(|view| research_detail(&reads, view, runtime.picked.as_ref()));
    if runtime.view.detail.as_ref() != Some(&detail) {
        if let Ok(panel) = q_parts.p2().single() {
            commands.entity(panel).despawn_children();
            if let Some(detail) = &detail {
                commands
                    .entity(panel)
                    .with_children(|panel| spawn_research_detail(panel, detail, progress));
            }
        }
        runtime.view.detail = Some(detail);
    }
}

/// The tree: the band heads, the needs links, then the node chips, laid
/// out by `layout` on a canvas, then the clearance under it.
///
/// The links go under the chips. Links of the picked node go last, so they
/// stay whole where links cross: into it in the accent tone, out of it in the
/// nav tone. A link from a held need is brighter than one from a need not
/// held.
fn spawn_tree(
    scroll: &mut ChildSpawnerCommands,
    view: &PlayerResearchView,
    layout: &TreeLayout,
    picked: Option<&ResearchNodeDesignId>,
    progress: HeadProgress,
) {
    let mut links: Vec<(u8, UiColorType, &TreeLink)> = layout
        .links
        .iter()
        .map(|link| {
            let done = view.node(&link.need).is_some_and(|row| row.level > 0);
            match picked {
                Some(id) if *id == link.node => (3, UiColorType::Accent, link),
                Some(id) if *id == link.need => (2, UiColorType::Nav, link),
                _ if done => (1, UiColorType::TextSecondary, link),
                _ => (0, UiColorType::Border, link),
            }
        })
        .collect();
    links.sort_by_key(|(rank, ..)| *rank);
    scroll
        .spawn((
            Name::new(RESEARCH_TREE),
            Node {
                width: px(layout.size.x),
                height: px(layout.size.y),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_children(|canvas| {
            for head in &layout.heads {
                spawn_band_head(canvas, view, layout, head);
            }
            for (_, tone, link) in &links {
                for run in &link.runs {
                    canvas.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(run.min.x),
                            top: px(run.min.y),
                            width: px(run.width()),
                            height: px(run.height()),
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        ThemedFill::new(*tone),
                        Pickable::IGNORE,
                    ));
                }
            }
            for (place, row) in drawn_chips(view, layout) {
                spawn_node_chip(
                    canvas,
                    row,
                    RESEARCH_NODE_PREFIX,
                    Some(place.at),
                    picked == Some(&row.id),
                    progress,
                );
            }
        });
    // Its height follows the overlay's ([`fit_queue_clearance`]). Full
    // width: layout leaves a zero-width node out of the scroll range.
    scroll.spawn((
        ResearchQueueClearance,
        Node {
            width: percent(100),
            height: px(0),
            flex_shrink: 0.0,
            ..default()
        },
    ));
}

/// A band's head over its columns: the band and its nodes done, over the
/// block rule.
fn spawn_band_head(
    canvas: &mut ChildSpawnerCommands,
    view: &PlayerResearchView,
    layout: &TreeLayout,
    head: &TreeHead,
) {
    let (band, done) = band_head_words(view, layout, head);
    canvas
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(head.x),
                top: px(0),
                width: px(head.width),
                height: px(HEAD_H - metrics::GAP_S),
                border: UiRect::bottom(px(BORDER_W)),
                align_items: AlignItems::Center,
                ..default()
            },
            BorderColor::all(Color::NONE),
            ThemedRoleBorder(UiPaintType::BlockRule),
        ))
        .with_child(block_header(band, done));
}

/// Each chip of `layout` the tree draws, with its node's row in `view`, in
/// layout order.
pub(crate) fn drawn_chips<'a>(
    view: &'a PlayerResearchView,
    layout: &'a TreeLayout,
) -> impl Iterator<Item = (&'a TreeChip, &'a NodeRow)> {
    layout
        .chips
        .iter()
        .filter_map(|place| view.node(&place.node).map(|row| (place, row)))
}

/// The words naming complexity band `band`: `Complexity 1`. A band head and
/// each node under it read them.
pub(crate) fn band_word(band: usize) -> String {
    format!("Complexity {band}")
}

/// A band head's words: [`band_word`], and its drawn nodes done of its
/// drawn nodes, `2 / 5`.
pub(crate) fn band_head_words(
    view: &PlayerResearchView,
    layout: &TreeLayout,
    head: &TreeHead,
) -> (String, String) {
    let rows: Vec<&NodeRow> = drawn_chips(view, layout)
        .map(|(_, row)| row)
        .filter(|row| row.band == head.band)
        .collect();
    let done = rows.iter().filter(|row| row.level > 0).count();
    (band_word(head.band), format!("{done} / {}", rows.len()))
}

/// The `Name` of the node chip of `id`: `prefix`, then the node id.
pub(crate) fn chip_name(prefix: &str, id: &ResearchNodeDesignId) -> String {
    format!("{prefix}{id}")
}

/// One node chip, named `prefix` and the node id: its name and state, then
/// its units bar while it has units done or runs. `Some(at)` places it on
/// the tree canvas; `None` lays it in its parent's flow, as the Queue
/// overlay does. The chip is filled, so a link that crosses its column runs
/// behind it.
fn spawn_node_chip(
    parent: &mut ChildSpawnerCommands,
    row: &NodeRow,
    prefix: &str,
    at: Option<Vec2>,
    picked: bool,
    progress: HeadProgress,
) {
    let (position_type, left, top, kind) = match at {
        Some(at) => (
            PositionType::Absolute,
            px(at.x),
            px(at.y),
            ResearchChipType::Tree,
        ),
        None => (
            PositionType::Relative,
            Val::Auto,
            Val::Auto,
            ResearchChipType::Queue,
        ),
    };
    parent
        .spawn((
            Node {
                position_type,
                left,
                top,
                width: px(CHIP_W),
                height: px(CHIP_H),
                flex_direction: FlexDirection::Column,
                row_gap: px(2),
                border: UiRect::all(px(BORDER_W)),
                ..default()
            },
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            ThemedFill::new(UiColorType::Surface),
            ThemedBorder::new(UiColorType::Border),
            ThemedRadius::control(),
        ))
        .with_children(|tile| {
            let mut chip = tile.spawn((
                Name::new(chip_name(prefix, &row.id)),
                ResearchNodeChip(row.id.clone(), kind),
                table_row(),
                ButtonCueType::Owned,
            ));
            if picked {
                chip.insert(Selected);
            }
            if row.state == NodeStateType::Locked {
                chip.insert(TableRow { muted: true });
            }
            chip.observe(on_research_node);
            chip.with_children(|cells| {
                let ink = if row.state == NodeStateType::Done {
                    CellInkType::Bright
                } else {
                    CellInkType::Body
                };
                cells
                    .spawn(table_cell(&NODE_COLUMNS[0]))
                    .with_child(cell_text(row.name.clone(), ink));
                cells
                    .spawn(table_cell(&NODE_COLUMNS[1]))
                    .with_child(state_chip(&row.state.word(), row.state.chip()));
            });
            if row.chip_bar() {
                tile.spawn((
                    ResearchBar(row.id.clone()),
                    time_bar_slim(row.time_bar(progress)),
                ));
            }
        });
}

/// The Queue overlay's contents: its head with the whole queue's work
/// time, then a node chip per queued node as the tree draws it, head first,
/// in rows that wrap and scroll from `y`. The chips are the count.
fn spawn_queue(
    overlay: &mut ChildSpawnerCommands,
    view: &PlayerResearchView,
    picked: Option<&ResearchNodeDesignId>,
    progress: HeadProgress,
    y: f32,
) {
    spawn_block_header(overlay, "Queue", "", |slot| {
        // The hint sits on a wrapper: a tooltip's panel is a child, and a
        // text node with a child lays out at zero size.
        slot.spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP_S),
                ..default()
            },
            Tooltip(view.queue_time_tip(progress)),
            Pickable {
                should_block_lower: false,
                is_hoverable: true,
            },
        ))
        .with_children(|time| {
            time.spawn(head_label("Work time"));
            time.spawn((
                ResearchQueueTime,
                text(view.queue_time(progress), TextRole::Value),
            ));
        });
    });
    overlay
        .spawn((
            ResearchQueueScroll,
            ResearchScroll,
            Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 1.0,
                min_height: px(0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition(Vec2::new(0.0, y)),
            Hovered::default(),
        ))
        .with_children(|scroll| {
            scroll
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        align_items: AlignItems::Center,
                        column_gap: px(metrics::GAP),
                        row_gap: px(metrics::GAP_S),
                        flex_shrink: 0.0,
                        width: percent(100),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|bar| {
                    for row in view.queued() {
                        spawn_node_chip(
                            bar,
                            row,
                            RESEARCH_QUEUE_PREFIX,
                            None,
                            picked == Some(&row.id),
                            progress,
                        );
                    }
                });
        });
}

/// Hold the clearance under the tree as tall as the Queue overlay, which
/// stands at no height while the queue is empty.
pub(crate) fn fit_queue_clearance(
    q_overlay: Query<&ComputedNode, With<ResearchQueueOverlay>>,
    mut q_clearance: Query<&mut Node, With<ResearchQueueClearance>>,
) {
    let height = q_overlay
        .single()
        .map_or(0.0, |node| node.size().y * node.inverse_scale_factor());
    for mut node in &mut q_clearance {
        if node.height != px(height) {
            node.height = px(height);
        }
    }
}

/// A share done as the bar's figure: `40 %`.
pub(crate) fn percent_done(fraction: f32) -> String {
    format!("{} %", (fraction * 100.0).floor().clamp(0.0, 100.0) as u32)
}

/// Move each bar, share and time of the running unit in place: they move
/// every frame, and a rebuild would drop a press.
#[expect(clippy::type_complexity, reason = "the moving parts in one set")]
pub(crate) fn sync_research_runs(
    runtime: Res<ResearchRuntime>,
    mut q_bars: Query<(&ResearchBar, &mut TimeBar)>,
    mut q_texts: ParamSet<(
        Query<(&ResearchPercent, &mut Text)>,
        Query<(&ResearchQueueTime, &mut Text)>,
        Query<(&ResearchPackTime, &mut Text)>,
    )>,
) {
    // The pane's tree holds the view while the pane is up.
    let Some(view) = runtime
        .view
        .tree
        .as_ref()
        .and_then(|(view, _)| view.as_ref())
    else {
        return;
    };
    let progress = runtime.view.progress;
    for (ResearchBar(id), mut bar) in &mut q_bars {
        if let Some(row) = view.node(id) {
            bar.set_if_neq(row.time_bar(progress));
        }
    }
    for (ResearchPercent(id), mut text) in &mut q_texts.p0() {
        if let Some(row) = view.node(id) {
            set_text(&mut text, progress_text(row, progress));
        }
    }
    for (_, mut text) in &mut q_texts.p1() {
        set_text(&mut text, view.queue_time(progress));
    }
    for (ResearchPackTime(id), mut text) in &mut q_texts.p2() {
        if let Some(row) = view.node(id) {
            set_text(&mut text, row.left_text(progress));
        }
    }
}

/// Write `want` to `text` only when it differs, so change detection stays
/// quiet.
fn set_text(text: &mut Text, want: String) {
    if text.0 != want {
        text.0 = want;
    }
}

/// Pick the clicked node, or clear the pick on the picked one. The second
/// click of a double click picks the node. On a tree chip it starts the node
/// as the detail's Research verb does: the same [`ResearchCommand::Research`],
/// only for a node that verb is offered on. On a Queue overlay chip it
/// cancels the node as the detail's Cancel verb does: the same
/// [`ResearchCommand::Cancel`]. A click on a tree chip and then on the
/// node's Queue chip is no double. The release of a press that panned the
/// tree picks nothing and starts nothing.
#[expect(
    clippy::too_many_arguments,
    reason = "the chip, the pan, the pane state, the click clock, the cue and the command"
)]
fn on_research_node(
    activate: On<Activate>,
    q_chip: Query<&ResearchNodeChip>,
    q_drag: Query<&ResearchTreeDrag>,
    time: Res<Time<Real>>,
    mut runtime: ResMut<ResearchRuntime>,
    mut writer: MessageWriter<ResearchCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(ResearchNodeChip(id, kind)) = q_chip.get(activate.entity) else {
        return;
    };
    if q_drag.iter().any(|drag| drag.panning) {
        // A pan between two clicks makes them no double.
        runtime.click = DoubleClick::default();
        return;
    }
    let double = runtime
        .click
        .press((id.clone(), *kind), time.elapsed_secs());
    if double {
        runtime.picked = Some(id.clone());
        match kind {
            ResearchChipType::Tree => {
                if let Some((Some(view), _)) = &runtime.view.tree {
                    if view.node(id).is_some_and(|row| row.state.startable()) {
                        writer.write(ResearchCommand::Research { node: id.clone() });
                    }
                }
            }
            ResearchChipType::Queue => {
                writer.write(ResearchCommand::Cancel { node: id.clone() });
            }
        }
    } else {
        runtime.picked = if runtime.picked.as_ref() == Some(id) {
            None
        } else {
            Some(id.clone())
        };
    }
    play_menu_select(&mut commands, bank.as_deref());
}

/// Wheel-scroll the viewport under the pointer: the tree, the Queue
/// overlay or the detail. Over the tree, the wheel's sideways motion, and
/// the wheel with Shift held, scroll it across. The overlay stands over the
/// tree and takes its wheel, so the tree under it stays put.
#[expect(clippy::type_complexity, reason = "the viewports in one set")]
pub(crate) fn scroll_research_pane(
    mut wheel: MessageReader<MouseWheel>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut q_scroll: Query<
        (
            &mut ScrollPosition,
            Option<&ComputedNode>,
            &Hovered,
            Has<ResearchTreeScroll>,
        ),
        With<ResearchScroll>,
    >,
) {
    let delta: Vec2 = wheel.read().map(wheel_delta).sum();
    if delta == Vec2::ZERO {
        return;
    }
    let shift =
        keys.is_some_and(|keys| keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]));
    for (mut scroll, node, hovered, tree) in &mut q_scroll {
        if !hovered.get() {
            continue;
        }
        let step = match (tree, shift) {
            (true, true) => Vec2::new(delta.x + delta.y, 0.0),
            (true, false) => delta,
            (false, _) => Vec2::new(0.0, delta.y),
        };
        if step.x != 0.0 {
            scroll.0.x = (scroll.0.x - step.x).clamp(0.0, max_scroll_x(node));
        }
        if step.y != 0.0 {
            scroll.0.y = (scroll.0.y - step.y).clamp(0.0, max_scroll_y(node));
        }
    }
}

/// Pan the tree with a primary drag once it has travelled past
/// [`PAN_THRESHOLD`]: the tree follows the pointer from the press.
fn on_tree_drag(
    moved: On<PointerDrag>,
    mut q_drag: Query<(&mut ResearchTreeDrag, &mut ScrollPosition, &ComputedNode)>,
) {
    if moved.button != PointerButton::Primary {
        return;
    }
    let Ok((mut drag, mut scroll, node)) = q_drag.single_mut() else {
        return;
    };
    let from = moved.original_event_target();
    if drag.from != Some(from) {
        *drag = ResearchTreeDrag {
            from: Some(from),
            panning: false,
        };
    }
    let step = if drag.panning {
        moved.delta
    } else if moved.distance.length() > PAN_THRESHOLD {
        drag.panning = true;
        moved.distance
    } else {
        return;
    };
    let max = Vec2::new(max_scroll_x(Some(node)), max_scroll_y(Some(node)));
    let want = (scroll.0 - step).clamp(Vec2::ZERO, max);
    if scroll.0 != want {
        scroll.0 = want;
    }
}

/// End the tree's drag when the drag that started it ends. A release picks
/// before the drag ends, so a pan's release has picked nothing by now.
/// Observes every drag end: a node chip's button stops its drag end from
/// reaching the tree.
fn on_tree_drag_end(end: On<PointerDragEnd>, mut q_drag: Query<&mut ResearchTreeDrag>) {
    if end.button != PointerButton::Primary {
        return;
    }
    let from = end.original_event_target();
    for mut drag in &mut q_drag {
        if drag.from == Some(from) {
            *drag = ResearchTreeDrag::default();
        }
    }
}

/// Drives the Research pane's tree, queue, detail and verbs.
pub(crate) struct ResearchPanePlugin;

impl Plugin for ResearchPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ResearchRuntime>();
        app.add_message::<ResearchCommand>();
        app.add_observer(on_tree_drag_end);
        app.add_systems(
            Update,
            (
                scroll_research_pane,
                update_research_view,
                fit_queue_clearance,
                sync_research_runs,
                close_pane_popups(InterfacePaneType::Research),
            )
                .chain()
                .in_set(ResearchPaneSystems),
        );
    }
}

/// System set for the Research pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResearchPaneSystems;
