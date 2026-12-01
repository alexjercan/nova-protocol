//! The TAB interface's Research pane: one owned station's research tree,
//! its research queue and its detail, picked in a station select.
//!
//! The page splits into the tree panel and the detail panel. The tree panel
//! head holds the station select: the docked owned station first, then the
//! owned stations in Stations list order, each named with its tier and its
//! nodes done. The tree reads left to right (`tree`): a column per tier and
//! depth under the tier heads, and a link from each need into each node that
//! needs it. A node chip carries its state (Done, Running, Blocked, Queued
//! n, Ready, Locked) and, while it has units done, a units bar. A wide tree
//! scrolls sideways with Shift and the wheel. The Queue strip under the
//! tree lists the queue head first, each node with its share done, and the
//! whole queue's time.
//!
//! A click on a node picks it ([`ResearchRuntime::picked`]); a click on the
//! picked node clears the pick, and the detail panel shows the station's
//! research: Done, Queue, Time, Bonuses and the packs its queue needs. A
//! picked node's detail holds the only verbs (`detail`): Research or Cancel
//! at the end of the share bar, and First, Up and Down for a queued node.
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
    screen::{drive_wheel_scroll, max_scroll_x, wheel_delta},
    theme::{UiColorType, BORDER_W},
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
        ResearchRuntime, RESEARCH_DETAIL, RESEARCH_NODE_PREFIX, RESEARCH_PANE,
        RESEARCH_QUEUE_PREFIX, RESEARCH_STATION_SELECT, RESEARCH_TREE,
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

/// The name prefix of a Queue strip chip; the node id follows.
pub const RESEARCH_QUEUE_PREFIX: &str = "ResearchQueue-";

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

/// The scrolling container the tree and the queue rebuild into.
#[derive(Component)]
pub(crate) struct ResearchTreeScroll;

/// The tree's sideways viewport, inside [`ResearchTreeScroll`].
#[derive(Component)]
pub(crate) struct ResearchTreeWide;

/// The detail panel.
#[derive(Component)]
pub(crate) struct ResearchDetail;

/// A scrolling viewport of the pane: the tree or the detail.
#[derive(Component)]
pub(crate) struct ResearchScroll;

/// A node chip or a Queue strip chip: a click picks the node.
#[derive(Component, Clone, Debug)]
struct ResearchNodeChip(ResearchNodeDesignId);

/// A node's share bar, moved in place by [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchBar(pub(crate) ResearchNodeDesignId);

/// A node's share in percent, written in place by [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchPercent(pub(crate) ResearchNodeDesignId);

/// A node's time left, written in place by [`sync_research_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct ResearchLeft(pub(crate) ResearchNodeDesignId);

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
                    panel.spawn((
                        ResearchTreeScroll,
                        ResearchScroll,
                        Node {
                            flex_grow: 1.0,
                            min_height: px(0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(metrics::GAP_L),
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollPosition::default(),
                        Hovered::default(),
                    ));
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
    )>,
    q_wide: Query<&ScrollPosition, With<ResearchTreeWide>>,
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
            // A pick rebuilds the tree: keep where it was scrolled sideways.
            let x = q_wide.iter().next().map_or(0.0, |scroll| scroll.0.x);
            commands.entity(scroll).despawn_children();
            if let Some(view) = &tree.0 {
                let layout = TreeLayout::new(&tree_view.layout(), |id| {
                    tree_view.get(id).map_or(&[], |node| node.needs.as_slice())
                });
                commands.entity(scroll).with_children(|scroll| {
                    spawn_tree(scroll, view, &layout, tree.1.as_ref(), progress, x);
                    spawn_queue(scroll, view, progress);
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
            let label = format!(
                "{} {} {} / {}",
                view.name,
                view.tier.tag(),
                view.done.0,
                view.done.1
            );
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
/// out by `layout` on a canvas that scrolls sideways from `x`.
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
    x: f32,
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
            ResearchTreeWide,
            Node {
                flex_shrink: 0.0,
                overflow: Overflow::scroll_x(),
                ..default()
            },
            ScrollPosition(Vec2::new(x, 0.0)),
            Hovered::default(),
        ))
        .with_children(|wide| {
            wide.spawn((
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
                        spawn_node_chip(canvas, row, place.at, picked == Some(&row.id), progress);
                    }
                }
            });
        });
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

/// One node chip at `at`: its name and state, then its units bar while it
/// has units done or runs. The chip is filled, so a link that crosses its
/// column runs behind it.
fn spawn_node_chip(
    canvas: &mut ChildSpawnerCommands,
    row: &NodeRow,
    at: Vec2,
    picked: bool,
    progress: f32,
) {
    canvas
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(at.x),
                top: px(at.y),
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
                Name::new(format!("{RESEARCH_NODE_PREFIX}{}", row.id)),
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

/// The Queue strip: the whole queue's time, then a chip per queued node,
/// head first, with its share done. The chips are the count.
fn spawn_queue(scroll: &mut ChildSpawnerCommands, view: &StationResearchView, progress: f32) {
    scroll.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Queue", "", |slot| {
            slot.spawn(head_label("Time"));
            slot.spawn((
                ResearchQueueTime(None),
                text(clock_text(view.queue_secs(progress)), TextRole::Value),
            ));
        });
        block.spawn(chip_bar()).with_children(|bar| {
            for row in view.queued() {
                bar.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(metrics::GAP_S),
                    ..default()
                })
                .with_children(|entry| {
                    entry
                        .spawn((
                            Name::new(format!("{RESEARCH_QUEUE_PREFIX}{}", row.id)),
                            ResearchNodeChip(row.id.clone()),
                            chip(&row.name, None),
                            ButtonCueType::Owned,
                        ))
                        .observe(on_research_node);
                    entry.spawn((
                        ResearchPercent(row.id.clone()),
                        text(percent_done(row.fraction(progress)), TextRole::Label),
                    ));
                });
            }
        });
    });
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
    for (ResearchQueueTime(station), mut text) in &mut q_texts.p2() {
        let Some(station) = station else {
            continue;
        };
        if let Some(view) = reads.station(station) {
            let secs = view.queue_secs(reads.head_progress(station));
            set_text(&mut text, clock_text(secs));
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
    for (ResearchLeft(id), mut text) in &mut q_texts.p1() {
        if let Some(row) = view.node(id) {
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

/// Pick the clicked node, or clear the pick on the picked one.
fn on_research_node(
    activate: On<Activate>,
    q_chip: Query<&ResearchNodeChip>,
    mut runtime: ResMut<ResearchRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(ResearchNodeChip(id)) = q_chip.get(activate.entity) else {
        return;
    };
    runtime.picked = if runtime.picked.as_ref() == Some(id) {
        None
    } else {
        Some(id.clone())
    };
    play_menu_select(&mut commands, bank.as_deref());
}

/// Wheel-scroll the tree or the detail while the pointer is over it. Over
/// the tree, the wheel's sideways motion, and the wheel with Shift held,
/// scroll the tree sideways.
#[expect(clippy::type_complexity, reason = "the two viewport sets")]
pub(crate) fn scroll_research_pane(
    mut wheel: MessageReader<MouseWheel>,
    mut sideways: MessageReader<MouseWheel>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut q_wide: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, &Hovered),
        (With<ResearchTreeWide>, Without<ResearchScroll>),
    >,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<ResearchScroll>,
    >,
) {
    let shift =
        keys.is_some_and(|keys| keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]));
    let delta: Vec2 = sideways.read().map(wheel_delta).sum();
    let mut over_tree = false;
    for (mut scroll, node, hovered) in &mut q_wide {
        if !hovered.get() {
            continue;
        }
        over_tree = true;
        let dx = delta.x + if shift { delta.y } else { 0.0 };
        if dx != 0.0 {
            scroll.0.x = (scroll.0.x - dx).clamp(0.0, max_scroll_x(node));
        }
    }
    if (shift && over_tree)
        || !q_panel
            .iter()
            .any(|(_, _, hovered)| hovered.is_some_and(Hovered::get))
    {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_panel);
}

/// Drives the Research pane's tree, queue, detail and verbs.
pub(crate) struct ResearchPanePlugin;

impl Plugin for ResearchPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ResearchRuntime>();
        app.add_message::<StationLedgerCommand>();
        app.add_systems(
            Update,
            (
                scroll_research_pane,
                update_research_view,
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
