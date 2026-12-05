//! The Research pane's detail panel. With nothing picked it is the shown
//! station's research: its name and tier, the Bonuses, and the Packs, each
//! what the queue still spends as an `xN` need tile beside what the hold
//! has. A picked node shows its state, place, units and time, its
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
    ResearchLeft, ResearchPercent, ResearchReads, StationResearchView,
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

/// The width of the Packs block's Have column.
const PACK_HAVE_W: f32 = 64.0;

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
        ResearchDetailView::Station(station) => spawn_station(panel, station, icons),
        ResearchDetailView::Node(node) => spawn_node(panel, node, progress, icons),
    }
}

/// The station's research: its name with its tier at the right, its
/// Bonuses and its Packs.
fn spawn_station(
    panel: &mut ChildSpawnerCommands,
    view: &StationResearchView,
    icons: &InterfaceIcons,
) {
    panel
        .spawn(detail_head(&view.name, ""))
        .with_children(|head| {
            head.spawn(tag(view.tier.tag(), UiColorType::Accent))
                .entry::<Node>()
                .and_modify(|mut node| node.margin.left = Val::Auto);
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
        block.spawn(block_header("Packs", ""));
        block.spawn(pack_line()).with_children(|line| {
            line.spawn(pack_grow())
                .with_child(head_label("Queue needs"));
            line.spawn(pack_have()).with_child(head_label("Have"));
        });
        for pack in &view.packs {
            let need = RecipeNeed {
                name: pack.name.clone(),
                icon: icons.category(pack.category),
                tone: category_color(pack.category),
                need: pack.queue,
                tally: RecipeTallyType::Have(pack.have),
                bought: None,
            };
            let tone = if need.is_short() {
                UiColorType::Danger
            } else {
                UiColorType::TextBody
            };
            block.spawn(pack_line()).with_children(|line| {
                line.spawn(pack_grow())
                    .with_child(recipe_need_tiles(vec![need]));
                line.spawn(pack_have()).with_child(text_toned(
                    pack.have.to_string(),
                    TextRole::Value,
                    tone,
                ));
            });
        }
    });
}

/// A Packs line: the need tile, then the held count at the right.
fn pack_line() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The Packs line's need side, which takes the width left.
fn pack_grow() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        min_width: px(0),
        ..default()
    }
}

/// The Packs line's Have column, its figure at the right.
fn pack_have() -> Node {
    Node {
        width: px(PACK_HAVE_W),
        flex_shrink: 0.0,
        justify_content: JustifyContent::FlexEnd,
        ..default()
    }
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
                        ResearchLeft {
                            station: None,
                            node: row.id.clone(),
                        },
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
/// First, Up and Down for a queued node, then the pack card, its sides
/// unlabeled as in Inventory Craft.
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
                    tally: RecipeTallyType::Have(pack.have),
                    bought: None,
                })
                .collect(),
            over,
            under,
            progress: arrow,
            out_label: None,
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
