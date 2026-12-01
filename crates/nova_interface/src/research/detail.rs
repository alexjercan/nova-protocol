//! The Research pane's detail panel. With nothing picked it is the shown
//! station's research: Done, Queue and Time, the Bonuses and the packs its
//! queue needs. A picked node shows its state, place, units and time, its
//! Effects, and, while not done, the Research section: the share bar with
//! Research or Cancel, First, Up and Down for a queued node, and the pack
//! card of its units not done.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

use super::{
    clock_text, percent_done, percent_text, stat_word, NodeRow, NodeStateType, PackNeed,
    ResearchLeft, ResearchPercent, ResearchQueueTime, ResearchReads, StationResearchView,
};
use crate::{icons::InterfaceIcons, inventory::category_color, pane::gated_verb};

/// The name of the detail's Research.
pub const RESEARCH_START: &str = "ResearchStart";
/// The name of the detail's Cancel.
pub const RESEARCH_CANCEL: &str = "ResearchCancel";
/// The name of the detail's First.
pub const RESEARCH_FIRST: &str = "ResearchFirst";
/// The name of the detail's Up.
pub const RESEARCH_UP: &str = "ResearchUp";
/// The name of the detail's Down.
pub const RESEARCH_DOWN: &str = "ResearchDown";

/// The moves under a queued node's bar, in their order, with their names.
const MOVES: [(ResearchMoveType, &str, &str); 3] = [
    (ResearchMoveType::First, "First", RESEARCH_FIRST),
    (ResearchMoveType::Up, "Up", RESEARCH_UP),
    (ResearchMoveType::Down, "Down", RESEARCH_DOWN),
];

/// The Packs table's columns.
const PACK_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Pack", ColumnWidthType::Share(1.0)),
    TableColumn::new("Have", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("Queue", ColumnWidthType::Px(64.0)).end(),
];

/// A picked node at the shown station.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeDetail {
    pub(crate) station: GeneratedBodyId,
    pub(crate) station_name: String,
    pub(crate) row: NodeRow,
    /// What Research on the node adds to the queue: the node and the
    /// prerequisites not done or queued.
    pub(crate) adds: usize,
    /// Each of [`MOVES`] has a place to go.
    pub(crate) moves: [bool; 3],
    /// What the node gives the station, each with its kind.
    pub(crate) effects: Vec<(String, &'static str)>,
    /// The pack card's needs.
    pub(crate) packs: Vec<PackNeed>,
}

/// What the detail panel shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ResearchDetailView {
    /// Nothing picked: the station's research.
    Station(StationResearchView),
    /// A picked node.
    Node(NodeDetail),
}

/// The detail of `view` with `picked`.
pub(crate) fn research_detail(
    reads: &ResearchReads,
    view: StationResearchView,
    picked: Option<&ResearchNodeDesignId>,
) -> ResearchDetailView {
    let Some(row) = picked.and_then(|id| view.node(id)).cloned() else {
        return ResearchDetailView::Station(view);
    };
    let queued = row.state.place().is_some();
    ResearchDetailView::Node(NodeDetail {
        adds: reads.adds(&view.id, &row.id),
        moves: MOVES.map(|(to, ..)| queued && reads.moved(&view.id, &row.id, to).is_some()),
        effects: reads.effects(&row.id),
        packs: reads.unit_packs(&view.id, &row),
        station: view.id,
        station_name: view.name,
        row,
    })
}

/// The pack card's arrow words of `row` with the running unit at
/// `progress`: the unit's time left over its time while it runs, else the
/// unit's time alone, and the arrow's progress.
pub(crate) fn unit_words(row: &NodeRow, progress: f32) -> (String, String, Option<f32>) {
    let unit = row.unit_secs.round().max(0.0) as u32;
    if row.state == NodeStateType::Running {
        let left = ((1.0 - progress) * row.unit_secs).ceil().max(0.0) as u32;
        (format!("{left} s"), format!("of {unit} s"), Some(progress))
    } else {
        (format!("{unit} s"), String::new(), None)
    }
}

/// Spawn `view` into the panel, the running unit at `progress`.
pub(crate) fn spawn_research_detail(
    panel: &mut ChildSpawnerCommands,
    view: &ResearchDetailView,
    progress: f32,
    icons: &InterfaceIcons,
) {
    match view {
        ResearchDetailView::Station(station) => spawn_station(panel, station, progress),
        ResearchDetailView::Node(node) => spawn_node(panel, node, progress, icons),
    }
}

/// The station's research: its head, Done, Queue and Time, Bonuses, Packs.
fn spawn_station(panel: &mut ChildSpawnerCommands, view: &StationResearchView, progress: f32) {
    panel
        .spawn(detail_head(&view.name, ""))
        .with_children(|head| {
            head.spawn(tag("Owned", UiColorType::Nav));
            head.spawn(tag(view.tier.tag(), UiColorType::Accent));
        });
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|kv| {
            spawn_kv(
                kv,
                "Done",
                value_unit(view.done.0.to_string(), &format!("/ {}", view.done.1)),
            );
            spawn_kv(
                kv,
                "Queue",
                text(view.queue.len().to_string(), TextRole::Value),
            );
            spawn_kv(
                kv,
                "Time",
                (
                    ResearchQueueTime(None),
                    text(clock_text(view.queue_secs(progress)), TextRole::Value),
                ),
            );
        });
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Bonuses", ""));
        for (stat, percent) in &view.bonuses {
            let tone = if *percent == 0 {
                UiColorType::TextMuted
            } else {
                UiColorType::TextBody
            };
            spawn_kv(
                block,
                stat_word(*stat),
                text_toned(percent_text(*percent), TextRole::Value, tone),
            );
        }
    });
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Packs", view.packs.len().to_string()));
        block
            .spawn(data_table(PACK_COLUMNS, None))
            .with_children(|table| {
                for pack in &view.packs {
                    table.spawn(table_row()).with_children(|cells| {
                        cells
                            .spawn(table_cell(&PACK_COLUMNS[0]))
                            .with_child(cell_text(pack.name.clone(), CellInkType::Body));
                        cells
                            .spawn(table_cell(&PACK_COLUMNS[1]))
                            .with_children(|cell| {
                                if pack.have < pack.queue {
                                    cell.spawn(text_toned(
                                        pack.have.to_string(),
                                        TextRole::Body,
                                        UiColorType::Danger,
                                    ));
                                } else {
                                    cell.spawn(cell_text(pack.have.to_string(), CellInkType::Body));
                                }
                            });
                        cells
                            .spawn(table_cell(&PACK_COLUMNS[2]))
                            .with_child(cell_text(pack.queue.to_string(), CellInkType::Body));
                    });
                }
            });
    });
}

/// A picked node: its head, place, units and time, Effects, and the
/// Research section while it is not done.
fn spawn_node(
    panel: &mut ChildSpawnerCommands,
    view: &NodeDetail,
    progress: f32,
    icons: &InterfaceIcons,
) {
    let row = &view.row;
    panel
        .spawn(detail_head(&row.name, ""))
        .with_children(|head| {
            head.spawn(tag(row.tier.tag(), UiColorType::Accent));
            head.spawn(tag(&view.station_name, UiColorType::Nav));
            head.spawn(state_chip(&row.state.word(), row.state.chip()));
        });
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|kv| {
            if let Some(place) = row.state.place() {
                spawn_kv(kv, "Place", text(place.to_string(), TextRole::Value));
            }
            spawn_kv(
                kv,
                "Units",
                value_unit(row.units.to_string(), &format!("/ {}", row.total)),
            );
            if row.state.place().is_some() {
                spawn_kv(
                    kv,
                    "Time left",
                    (
                        ResearchLeft(row.id.clone()),
                        text(clock_text(row.left_secs(progress)), TextRole::Value),
                    ),
                );
            } else if row.state != NodeStateType::Done {
                spawn_kv(
                    kv,
                    "Unit time",
                    text(clock_text(row.unit_secs), TextRole::Value),
                );
            }
        });
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Effects", ""));
        for (effect, kind) in &view.effects {
            block
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    min_height: px(metrics::ROW_H),
                    column_gap: px(metrics::GAP),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|line| {
                    line.spawn((
                        text(effect.clone(), TextRole::Body),
                        Node {
                            flex_grow: 1.0,
                            flex_basis: px(0),
                            ..default()
                        },
                    ));
                    line.spawn(text_toned(*kind, TextRole::Label, UiColorType::TextMuted));
                });
        }
    });
    if row.state != NodeStateType::Done {
        spawn_research(panel, view, progress, icons);
    }
}

/// The Research section: the share bar with Research or Cancel at its end,
/// First, Up and Down for a queued node, then the pack card.
fn spawn_research(
    panel: &mut ChildSpawnerCommands,
    view: &NodeDetail,
    progress: f32,
    icons: &InterfaceIcons,
) {
    let row = &view.row;
    let queued = row.state.place().is_some();
    let count = if queued {
        String::new()
    } else {
        format!("Queue +{}", view.adds)
    };
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Research", count));
        block
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|line| {
                line.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    ..default()
                })
                .with_child((
                    super::ResearchBar(row.id.clone()),
                    bar(row.fraction(progress), UiColorType::Text),
                ));
                line.spawn((
                    ResearchPercent(row.id.clone()),
                    text(percent_done(row.fraction(progress)), TextRole::Value),
                ));
                let station = view.station.clone();
                let node = row.id.clone();
                if queued {
                    gated_verb(
                        line,
                        RESEARCH_CANCEL.to_string(),
                        ButtonSpec::control("Cancel"),
                        VerbGate::Ready,
                    )
                    .observe(
                        move |_activate: On<Activate>,
                              mut writer: MessageWriter<StationLedgerCommand>| {
                            writer.write(StationLedgerCommand::CancelResearch {
                                station: station.clone(),
                                node: node.clone(),
                            });
                        },
                    );
                } else {
                    gated_verb(
                        line,
                        RESEARCH_START.to_string(),
                        ButtonSpec::control("Research"),
                        VerbGate::Ready,
                    )
                    .observe(
                        move |_activate: On<Activate>,
                              mut writer: MessageWriter<StationLedgerCommand>| {
                            writer.write(StationLedgerCommand::Research {
                                station: station.clone(),
                                node: node.clone(),
                            });
                        },
                    );
                }
            });
        if queued {
            block
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::FlexEnd,
                    column_gap: px(metrics::GAP),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|line| {
                    for ((to, label, name), live) in MOVES.into_iter().zip(view.moves) {
                        let station = view.station.clone();
                        let node = row.id.clone();
                        let gate = if live {
                            VerbGate::Ready
                        } else {
                            VerbGate::Disabled
                        };
                        gated_verb(line, name.to_string(), ButtonSpec::control(label), gate)
                            .observe(
                                move |_activate: On<Activate>,
                                      mut writer: MessageWriter<StationLedgerCommand>| {
                                    writer.write(StationLedgerCommand::MoveResearch {
                                        station: station.clone(),
                                        node: node.clone(),
                                        to,
                                    });
                                },
                            );
                    }
                });
        }
        if view.packs.is_empty() {
            return;
        }
        let (over, under, arrow) = unit_words(row, progress);
        let category = view.packs[0].category;
        block.spawn(recipe_card(RecipeSpec {
            needs: view
                .packs
                .iter()
                .map(|pack| RecipeNeed {
                    name: pack.name.clone(),
                    icon: icons.category(pack.category),
                    tone: category_color(pack.category),
                    need: pack.need,
                    have: Some(pack.have),
                })
                .collect(),
            over,
            under,
            progress: arrow,
            out_label: "Makes",
            outs: vec![RecipeOut {
                name: row.name.clone(),
                icon: icons.category(category),
                tone: UiColorType::Research,
                line: vec![
                    ("unit ".to_string(), false),
                    ((row.units + 1).min(row.total).to_string(), true),
                    (format!(" of {}", row.total), false),
                ],
                gain: None,
            }],
        }));
    });
}
