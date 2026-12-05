//! The TAB interface's Research pane: one owned station's research tree,
//! its research queue and its detail, picked in a station select.
//!
//! The page splits into the tree panel and the detail panel. The tree panel
//! head holds the station select: the docked owned station first, then the
//! owned stations in Stations list order, each named with its tier. The
//! tree reads left to right (`tree`): a column per tier and depth under the
//! tier heads, and a link from each need into each node that needs it. A
//! node chip carries its state (Done, Running, Blocked, Queued n, Ready,
//! Locked) and, while it has units done, a units bar.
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
//! picked node clears the pick. A double click on a node picks it and starts
//! it as its Research verb does, and does nothing more on a node whose
//! detail offers no Research verb. The detail panel shows the station's
//! research: its tier, Bonuses and the packs its queue needs against the
//! hold. A picked node's detail holds the only verbs (`detail`): Research
//! or Cancel at the end of the share bar, and First, Up and Down for a
//! queued node.
//!
//! The tab opens on the station the player flies, else the docked owned
//! station, else the last one viewed, else the first owned one. The books
//! of every owned station settle each time the pane opens. Each frame
//! [`update_research_view`] rebuilds the head, the tree or the detail only
//! where its part changed; [`sync_research_runs`] moves the bars, shares
//! and times of the running unit in place between rebuilds.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `view` | The node states, the station's research and the default station. |
//! | `detail` | The detail panel: the station's research or the picked node's. |
//! | `tree` | Where the tree draws each chip and each needs link. |

mod detail;
#[cfg(test)]
mod tests;
mod tree;
mod view;

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::{max_scroll_x, max_scroll_y, wheel_delta},
    theme::{UiColorType, BORDER_W},
    widget::DoubleClick,
};
use nova_world_base::prelude::StationLedgerCommand;

pub(crate) use self::{detail::*, tree::*, view::*};
use crate::{
    pane::{interface_shown, InterfacePaneType},
    ships::close_pane_popups,
    terminal::NovaOsCloseTransition,
};

/// Glob-import surface: `use nova_interface::research::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{RESEARCH_CANCEL, RESEARCH_DOWN, RESEARCH_FIRST, RESEARCH_START, RESEARCH_UP},
        view::NodeStateType,
        ResearchRuntime, RESEARCH_DETAIL, RESEARCH_NODE_PREFIX, RESEARCH_PANE, RESEARCH_QUEUE,
        RESEARCH_QUEUE_PREFIX, RESEARCH_STATION_SELECT, RESEARCH_TREE, RESEARCH_TREE_VIEW,
    };
}

/// The name of the Research pane's body.
pub const RESEARCH_PANE: &str = "ResearchPane";

/// The name of the Research detail panel.
pub const RESEARCH_DETAIL: &str = "ResearchDetail";

/// The name of the station select.
pub const RESEARCH_STATION_SELECT: &str = "ResearchStationSelect";

/// The name of the tree's canvas: the tier heads, the links and the chips.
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
    /// The owned station the tab shows; a station no longer owned hands it
    /// to the default.
    pub station: Option<GeneratedBodyId>,
    /// The picked node; `None` shows the station's research.
    pub picked: Option<ResearchNodeDesignId>,
    /// A link chose [`Self::station`]: the next open keeps it, not the
    /// station the tab opens on.
    pub(crate) linked: bool,
    /// The node the last click landed on, for a double click.
    pub(crate) click: DoubleClick<ResearchNodeDesignId>,
    /// The parts last built.
    pub(crate) view: ResearchView,
}

impl ResearchRuntime {
    /// Show owned station `station` with nothing picked, from a link on
    /// another page: the tab opens on it.
    pub fn show(&mut self, station: GeneratedBodyId) {
        self.station = Some(station);
        self.picked = None;
        self.linked = true;
    }
}

/// The head as last built: the select's stations and labels, and the one
/// shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HeadView {
    pub(crate) stations: Vec<(GeneratedBodyId, String)>,
    pub(crate) at: usize,
}

/// The head, the tree and the detail, as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ResearchView {
    /// The body the parts were built into: a body rebuilt in one frame
    /// holds none of them.
    pub(crate) body: Option<Entity>,
    pub(crate) head: Option<HeadView>,
    pub(crate) tree: Option<(Option<StationResearchView>, Option<ResearchNodeDesignId>)>,
    pub(crate) detail: Option<Option<ResearchDetailView>>,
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

/// A node chip or a Queue overlay chip: a click picks the node.
#[derive(Component, Clone, Debug)]
struct ResearchNodeChip(ResearchNodeDesignId);

/// A node's share bar, moved in place by [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchBar(pub(crate) ResearchNodeDesignId);

/// A node's share in percent, written in place by [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchPercent(pub(crate) ResearchNodeDesignId);

/// A node's work left, written in place by [`sync_research_runs`]: at the
/// station the tab shows (`station: None`), or at the owned station named,
/// on the Stations hub. A named station with no books writes nothing.
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchLeft {
    pub(crate) station: Option<GeneratedBodyId>,
    pub(crate) node: ResearchNodeDesignId,
}

/// The whole queue's time left, written in place by
/// [`sync_research_runs`]: of the station the tab shows, or of the owned
/// station named, on the Stations hub.
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchQueueTime(pub(crate) Option<GeneratedBodyId>);

/// The node whose pack card the detail panel shows, for
/// [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchCard(pub(crate) ResearchNodeDesignId);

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
                            area.spawn((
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
                            .observe(on_tree_drag);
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

/// Read the shown station's research, settle the books and pick the
/// station on open, and rebuild the head, the tree and the detail where
/// their part changed.
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_research_view(
    mut commands: Commands,
    reads: ResearchReads,
    mut runtime: ResMut<ResearchRuntime>,
    (pause, close, pane): (
        Res<State<PauseStates>>,
        Res<NovaOsCloseTransition>,
        Res<InterfacePaneType>,
    ),
    mut settle: MessageWriter<StationLedgerCommand>,
    mut q_parts: ParamSet<(
        Query<Entity, With<ResearchHead>>,
        Query<Entity, With<ResearchTreeScroll>>,
        Query<Entity, With<ResearchDetail>>,
        Query<(Entity, &mut Node), With<ResearchQueueOverlay>>,
    )>,
    q_queue: Query<&ScrollPosition, With<ResearchQueueScroll>>,
    mut was_open: Local<bool>,
) {
    let open = interface_shown(&pause, &close) && *pane == InterfacePaneType::Research;
    let Ok(head) = q_parts.p0().single() else {
        *was_open = false;
        runtime.view = ResearchView::default();
        return;
    };
    if runtime.view.body != Some(head) {
        runtime.view = ResearchView {
            body: Some(head),
            ..default()
        };
    }
    let owned = reads.owned();
    let docked = reads.docked();
    if open && !*was_open {
        for station in &owned {
            settle.write(StationLedgerCommand::Settle {
                station: station.clone(),
            });
        }
    }
    if open && !*was_open && !std::mem::take(&mut runtime.linked) {
        let station = default_station(
            reads.helm().as_ref(),
            docked.as_ref(),
            runtime.station.as_ref(),
            &owned,
        );
        if station != runtime.station {
            runtime.station = station;
            runtime.picked = None;
        }
    }
    *was_open = open;
    if runtime
        .station
        .as_ref()
        .is_none_or(|station| !owned.contains(station))
    {
        let station = default_station(reads.helm().as_ref(), docked.as_ref(), None, &owned);
        if station != runtime.station {
            runtime.station = station;
            runtime.picked = None;
        }
    }
    let runtime = &mut *runtime;
    let shown = runtime
        .station
        .as_ref()
        .and_then(|station| reads.station(station));
    if runtime
        .picked
        .as_ref()
        .is_some_and(|id| shown.as_ref().is_none_or(|view| view.node(id).is_none()))
    {
        runtime.picked = None;
    }
    let head_view = head_view(&reads, docked.as_ref(), &owned, runtime.station.as_ref());
    if runtime.view.head.as_ref() != Some(&head_view) {
        commands.entity(head).despawn_children();
        commands.entity(head).with_children(|head| {
            spawn_block_header(head, "Research", "", |slot| {
                spawn_station_select(slot, &head_view)
            });
        });
        runtime.view.head = Some(head_view);
    }
    let progress = runtime
        .station
        .as_ref()
        .map_or(0.0, |station| reads.head_progress(station));
    let tree = (shown.clone(), runtime.picked.clone());
    if runtime.view.tree.as_ref() != Some(&tree) {
        if let (Ok(scroll), Some(tree_view)) = (q_parts.p1().single(), reads.tree()) {
            // The viewport keeps its pan: a pick rebuilds the tree in place.
            commands.entity(scroll).despawn_children();
            if let Some(view) = &tree.0 {
                let layout = TreeLayout::new(&tree_view.layout(), |id| {
                    tree_view.get(id).map_or(&[], |node| node.needs.as_slice())
                });
                commands.entity(scroll).with_children(|scroll| {
                    spawn_tree(scroll, view, &layout, tree.1.as_ref(), progress);
                });
            }
        }
        // A pick rebuilds the queue too: keep where it was scrolled.
        let y = q_queue.iter().next().map_or(0.0, |scroll| scroll.0.y);
        if let Ok((overlay, mut node)) = q_parts.p3().single_mut() {
            let queued = tree.0.as_ref().filter(|view| !view.queue.is_empty());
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
            commands.entity(panel).remove::<ResearchCard>();
            if let Some(detail) = &detail {
                if let ResearchDetailView::Node(node) = detail {
                    commands
                        .entity(panel)
                        .insert(ResearchCard(node.row.id.clone()));
                }
                let icons = reads.icons();
                commands
                    .entity(panel)
                    .with_children(|panel| spawn_research_detail(panel, detail, progress, icons));
            }
        }
        runtime.view.detail = Some(detail);
    }
}

/// The head: the station select's options, the docked owned station first,
/// and the shown station.
fn head_view(
    reads: &ResearchReads,
    docked: Option<&GeneratedBodyId>,
    owned: &[GeneratedBodyId],
    shown: Option<&GeneratedBodyId>,
) -> HeadView {
    let stations: Vec<(GeneratedBodyId, String)> = select_order(docked, owned)
        .into_iter()
        .filter_map(|id| {
            let view = reads.station(&id)?;
            let label = format!("{} {}", view.name, view.tier.tag());
            Some((id, label))
        })
        .collect();
    let at = shown
        .and_then(|shown| stations.iter().position(|(id, _)| id == shown))
        .unwrap_or(0);
    HeadView { stations, at }
}

/// Fill the head's slot: the station select.
fn spawn_station_select(slot: &mut ChildSpawnerCommands, view: &HeadView) {
    if view.stations.is_empty() {
        return;
    }
    slot.spawn(head_label("Station"));
    let stations: Vec<GeneratedBodyId> = view.stations.iter().map(|(id, _)| id.clone()).collect();
    slot.spawn((
        Name::new(RESEARCH_STATION_SELECT),
        select_row(
            view.stations
                .iter()
                .map(|(_, label)| label.clone())
                .collect(),
            view.at,
            MENU_POPUP_Z,
        ),
    ))
    .observe(
        move |change: On<SelectChanged>, mut runtime: ResMut<ResearchRuntime>| {
            if let Some(station) = stations.get(change.chosen) {
                if runtime.station.as_ref() != Some(station) {
                    runtime.station = Some(station.clone());
                    runtime.picked = None;
                }
            }
        },
    );
}

/// The tree: the tier heads, the needs links, then the node chips, laid
/// out by `layout` on a canvas, then the clearance under it.
///
/// The links go under the chips: a link that crosses a column runs behind
/// its chips. Links of the picked node go last, so they stay whole where
/// links share a gap: into it in the accent tone, out of it in the nav tone.
/// A link from a done need is brighter than one from a need not done.
fn spawn_tree(
    scroll: &mut ChildSpawnerCommands,
    view: &StationResearchView,
    layout: &TreeLayout,
    picked: Option<&ResearchNodeDesignId>,
    progress: f32,
) {
    let mut links: Vec<(u8, UiColorType, &TreeLink)> = layout
        .links
        .iter()
        .map(|link| {
            let done = view
                .node(&link.need)
                .is_some_and(|row| row.state == NodeStateType::Done);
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
                spawn_tier_head(canvas, view, layout, head);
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
            for place in &layout.chips {
                if let Some(row) = view.node(&place.node) {
                    spawn_node_chip(
                        canvas,
                        row,
                        RESEARCH_NODE_PREFIX,
                        Some(place.at),
                        picked == Some(&row.id),
                        progress,
                    );
                }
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

/// A tier's head over its columns: the tier and its nodes done, over the
/// block rule.
fn spawn_tier_head(
    canvas: &mut ChildSpawnerCommands,
    view: &StationResearchView,
    layout: &TreeLayout,
    head: &TreeHead,
) {
    let rows: Vec<&NodeRow> = layout
        .chips
        .iter()
        .filter_map(|chip| view.node(&chip.node))
        .filter(|row| row.tier == head.tier)
        .collect();
    let done = rows
        .iter()
        .filter(|row| row.state == NodeStateType::Done)
        .count();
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
        .with_child(block_header(
            head.tier.tag(),
            format!("{done} / {}", rows.len()),
        ));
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
    progress: f32,
) {
    let (position_type, left, top) = match at {
        Some(at) => (PositionType::Absolute, px(at.x), px(at.y)),
        None => (PositionType::Relative, Val::Auto, Val::Auto),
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
                Name::new(format!("{prefix}{}", row.id)),
                ResearchNodeChip(row.id.clone()),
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
            if row.state != NodeStateType::Done
                && (row.units > 0 || row.state == NodeStateType::Running)
            {
                let tone = if row.state == NodeStateType::Running {
                    UiColorType::Text
                } else {
                    UiColorType::TextMuted
                };
                tile.spawn((
                    ResearchBar(row.id.clone()),
                    bar(row.fraction(progress), tone),
                ));
            }
        });
}

/// The Queue overlay's contents: its head with the whole queue's work
/// time, then a node chip per queued node as the tree draws it, head first,
/// in rows that wrap and scroll from `y`. The chips are the count.
fn spawn_queue(
    overlay: &mut ChildSpawnerCommands,
    view: &StationResearchView,
    picked: Option<&ResearchNodeDesignId>,
    progress: f32,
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
            Tooltip(WORK_TIME_TIP.to_string()),
            Pickable {
                should_block_lower: false,
                is_hoverable: true,
            },
        ))
        .with_children(|time| {
            time.spawn(head_label("Work time"));
            time.spawn((
                ResearchQueueTime(None),
                text(clock_text(view.queue_secs(progress)), TextRole::Value),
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

/// Move each bar, share and time of the shown station's running unit in
/// place: they move every frame, and a rebuild would drop a press.
#[expect(clippy::type_complexity, reason = "the moving parts in one set")]
pub(crate) fn sync_research_runs(
    reads: ResearchReads,
    runtime: Res<ResearchRuntime>,
    mut q_bars: Query<(&ResearchBar, &mut Bar)>,
    mut q_texts: ParamSet<(
        Query<(&ResearchPercent, &mut Text)>,
        Query<(&ResearchLeft, &mut Text)>,
        Query<(&ResearchQueueTime, &mut Text)>,
        Query<&mut Text, With<RecipeArrowOver>>,
        Query<&mut Text, With<RecipeArrowUnder>>,
    )>,
    q_card: Query<&ResearchCard>,
    mut q_arrow: Query<&mut RecipeArrow>,
) {
    // The Stations hub names its station on each marker; build each named
    // station's view once per frame.
    let mut named: Vec<(GeneratedBodyId, Option<(StationResearchView, f32)>)> = Vec::new();
    let mut named_view = |station: &GeneratedBodyId| {
        if !named.iter().any(|(id, _)| id == station) {
            let view = reads
                .station(station)
                .map(|view| (view, reads.head_progress(station)));
            named.push((station.clone(), view));
        }
        named
            .iter()
            .find(|(id, _)| id == station)
            .and_then(|(_, view)| view.clone())
    };
    for (ResearchQueueTime(station), mut text) in &mut q_texts.p2() {
        let Some(station) = station else {
            continue;
        };
        if let Some((view, progress)) = named_view(station) {
            set_text(&mut text, clock_text(view.queue_secs(progress)));
        }
    }
    for (ResearchLeft { station, node }, mut text) in &mut q_texts.p1() {
        let Some(station) = station else {
            continue;
        };
        if let Some((view, progress)) = named_view(station) {
            if let Some(row) = view.node(node) {
                set_text(&mut text, clock_text(row.left_secs(progress)));
            }
        }
    }
    let Some(station) = runtime.station.as_ref() else {
        return;
    };
    let Some(Some(view)) = runtime.view.tree.as_ref().map(|(view, _)| view.as_ref()) else {
        return;
    };
    let progress = reads.head_progress(station);
    for (ResearchBar(id), mut bar) in &mut q_bars {
        if let Some(row) = view.node(id) {
            let want = row.fraction(progress);
            if bar.0 != want {
                bar.0 = want;
            }
        }
    }
    for (ResearchPercent(id), mut text) in &mut q_texts.p0() {
        if let Some(row) = view.node(id) {
            set_text(&mut text, percent_done(row.fraction(progress)));
        }
    }
    for (ResearchLeft { node, .. }, mut text) in q_texts
        .p1()
        .iter_mut()
        .filter(|(ResearchLeft { station, .. }, _)| station.is_none())
    {
        if let Some(row) = view.node(node) {
            set_text(&mut text, clock_text(row.left_secs(progress)));
        }
    }
    for (_, mut text) in q_texts
        .p2()
        .iter_mut()
        .filter(|(ResearchQueueTime(station), _)| station.is_none())
    {
        set_text(&mut text, clock_text(view.queue_secs(progress)));
    }
    let Some(row) = q_card
        .iter()
        .next()
        .and_then(|ResearchCard(id)| view.node(id))
    else {
        return;
    };
    let (over, under, arrow) = unit_words(row, progress);
    for mut each in &mut q_arrow {
        if each.progress != arrow {
            each.progress = arrow;
        }
    }
    for mut text in &mut q_texts.p3() {
        set_text(&mut text, over.clone());
    }
    for mut text in &mut q_texts.p4() {
        set_text(&mut text, under.clone());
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
/// click of a double click picks the node and starts it as the detail's
/// Research verb does: the same [`StationLedgerCommand::Research`], only
/// for a node that verb is offered on. The release of a press that panned
/// the tree picks nothing and starts nothing.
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
    mut writer: MessageWriter<StationLedgerCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(ResearchNodeChip(id)) = q_chip.get(activate.entity) else {
        return;
    };
    if q_drag.iter().any(|drag| drag.panning) {
        // A pan between two clicks makes them no double.
        runtime.click = DoubleClick::default();
        return;
    }
    let double = runtime.click.press(id.clone(), time.elapsed_secs());
    if double {
        runtime.picked = Some(id.clone());
        if let Some((Some(view), _)) = &runtime.view.tree {
            if view.node(id).is_some_and(|row| row.state.startable()) {
                writer.write(StationLedgerCommand::Research {
                    station: view.id.clone(),
                    node: id.clone(),
                });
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
        app.add_message::<StationLedgerCommand>();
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
