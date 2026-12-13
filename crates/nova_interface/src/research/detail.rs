//! The Research pane's detail panel. With nothing picked it is the
//! player's research: the Bonuses the held nodes give, and the Packs, one
//! full-width `xN` need row per pack for what the queue still spends, short
//! where the controlled hull's hold, the hold every unit pays from, has
//! less. A picked node shows its name with its state at the head's right
//! end, its level, its Effects, and, while not Done, the Research
//! section: the time-left bar and share with Research or Cancel, First, Up
//! and Down for a queued node, and the pack card of its units not done.
//!
//! A pack tile hovers the item card over the pack's recipe. An effect that
//! opens an item or a section shows its icon and hovers its card over its
//! recipe; another effect hovers the node's description.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::ResearchCommand;

use super::{
    percent_done, percent_text, stat_word, EffectHoverType, EffectRow, HeadProgress, NodeRow,
    NodeStateType, PackNeed, PlayerResearchView, ResearchPercent, ResearchReads,
};
use crate::pane::gated_verb;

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

/// A picked node.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeDetail {
    pub(crate) row: NodeRow,
    /// What Research on the node adds to the queue: the node and the
    /// prerequisites not done or queued.
    pub(crate) adds: usize,
    /// Each of [`MOVES`] has a place to go.
    pub(crate) moves: [bool; 3],
    /// What the node gives.
    pub(crate) effects: Vec<EffectRow>,
    /// The pack card's needs.
    pub(crate) packs: Vec<PackNeed>,
}

/// What the detail panel shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ResearchDetailView {
    /// Nothing picked: the player's research, and the Packs rows.
    Player(PlayerResearchView, Vec<PackNeed>),
    /// A picked node.
    Node(NodeDetail),
}

/// The detail of `view` with `picked`.
pub(crate) fn research_detail(
    reads: &ResearchReads,
    view: PlayerResearchView,
    picked: Option<&ResearchNodeDesignId>,
) -> ResearchDetailView {
    let Some(row) = picked.and_then(|id| view.node(id)).cloned() else {
        let packs = reads.queue_packs(&view);
        return ResearchDetailView::Player(view, packs);
    };
    let queued = row.state.place().is_some();
    ResearchDetailView::Node(NodeDetail {
        adds: reads.adds(&row.id),
        moves: MOVES.map(|(to, ..)| queued && reads.moved(&row.id, to).is_some()),
        effects: reads.effects(&row.id),
        packs: reads.unit_packs(&row),
        row,
    })
}

/// The pack card's arrow words of `row` with the running head at
/// `progress`: parallel time left over total work time while it runs, else
/// the node's total work time alone, and the arrow's progress.
pub(crate) fn unit_words(row: &NodeRow, progress: HeadProgress) -> (String, String, Option<f32>) {
    let total = row.work_secs.ceil().max(0.0) as u32;
    if row.state == NodeStateType::Running {
        let left = row.left_secs(progress).ceil().max(0.0) as u32;
        (
            format!("{left} s"),
            format!("of {total} s"),
            Some(row.fraction(progress)),
        )
    } else {
        (format!("{total} s"), String::new(), None)
    }
}

/// Spawn `view` into the panel, the running head at `progress`.
pub(crate) fn spawn_research_detail(
    panel: &mut ChildSpawnerCommands,
    view: &ResearchDetailView,
    progress: HeadProgress,
) {
    match view {
        ResearchDetailView::Player(player, packs) => spawn_player(panel, player, packs),
        ResearchDetailView::Node(node) => spawn_node(panel, node, progress),
    }
}

/// The player's research: the Bonuses and the Packs, one need row per
/// pack, under a warning while no hull is controlled.
fn spawn_player(panel: &mut ChildSpawnerCommands, view: &PlayerResearchView, packs: &[PackNeed]) {
    panel.spawn(detail_head("Research", ""));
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
        if !view.controlled {
            block.spawn(text_toned(
                "No controlled hull: research pauses.",
                TextRole::Label,
                UiColorType::Danger,
            ));
        }
        // One tile per wrap row stretches each pack across the panel, so
        // its whole name reads.
        for pack in packs {
            block.spawn(recipe_need_tiles(vec![pack_tile(pack)]));
        }
    });
}

/// A pack's tile: its count, short while the hold has less, and its card on
/// hover.
fn pack_tile(pack: &PackNeed) -> RecipeNeed {
    let tally = if pack.have < pack.need {
        RecipeTallyType::CountShort
    } else {
        RecipeTallyType::Count
    };
    RecipeNeed::carded(pack.card.clone(), pack.need, tally)
}

/// A picked node: its head, its level, Effects, and the Research section
/// while it is not Done.
fn spawn_node(panel: &mut ChildSpawnerCommands, view: &NodeDetail, progress: HeadProgress) {
    let row = &view.row;
    panel
        .spawn(detail_head(&row.name, ""))
        .with_children(|head| {
            head.spawn(state_chip(&row.state.word(), row.state.chip()))
                .entry::<Node>()
                .and_modify(|mut node| node.margin.left = Val::Auto);
        });
    // Only a repeating node with a level has a fact: an empty block would
    // add a second panel gap under the head.
    if row.repeats && row.level >= 1 {
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|kv| {
                spawn_kv(kv, "Level", text(row.level.to_string(), TextRole::Value));
            });
    }
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Effects", ""));
        let icons = view
            .effects
            .iter()
            .any(|effect| matches!(effect.hover, EffectHoverType::Card(_)));
        for effect in &view.effects {
            spawn_effect(block, effect, icons);
        }
    });
    if row.state != NodeStateType::Done {
        spawn_research(panel, view, progress);
    }
}

/// One effect's row: the icon of what it opens, its label and its kind, with
/// its hover. Where another row has an icon (`icons`), a row with none keeps
/// the icon's place, so the labels line up.
fn spawn_effect(block: &mut ChildSpawnerCommands, effect: &EffectRow, icons: bool) {
    let mut line = block.spawn((
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            min_height: px(metrics::ROW_H),
            column_gap: px(metrics::GAP),
            flex_shrink: 0.0,
            ..default()
        },
        // The panel under the row keeps the wheel.
        Pickable {
            should_block_lower: false,
            is_hoverable: true,
        },
    ));
    match &effect.hover {
        EffectHoverType::Card(card) => line.insert(card.clone()),
        EffectHoverType::About(about) => line.insert(Tooltip(about.clone())),
    };
    line.with_children(|line| {
        if let EffectHoverType::Card(card) = &effect.hover {
            line.spawn(cell_icon(card.item.icon.clone(), card.item.tone));
        } else if icons {
            line.spawn(Node {
                width: px(TABLE_ICON_PX),
                flex_shrink: 0.0,
                ..default()
            });
        }
        line.spawn((
            text(effect.label.clone(), TextRole::Body),
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                ..default()
            },
        ));
        line.spawn(text_toned(
            effect.kind,
            TextRole::Label,
            UiColorType::TextMuted,
        ));
    });
}

/// The Research section: the time-left bar and share with Research or
/// Cancel at its end, First, Up and Down for a queued node, then the pack
/// card, its sides unlabeled as in Inventory Craft.
fn spawn_research(panel: &mut ChildSpawnerCommands, view: &NodeDetail, progress: HeadProgress) {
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
                    time_bar(row.time_bar(progress)),
                ));
                line.spawn((
                    ResearchPercent(row.id.clone()),
                    text(percent_done(row.fraction(progress)), TextRole::Value),
                ));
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
                              mut writer: MessageWriter<ResearchCommand>| {
                            writer.write(ResearchCommand::Cancel { node: node.clone() });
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
                              mut writer: MessageWriter<ResearchCommand>| {
                            writer.write(ResearchCommand::Research { node: node.clone() });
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
                        let node = row.id.clone();
                        let gate = if live {
                            VerbGate::Ready
                        } else {
                            VerbGate::Disabled
                        };
                        gated_verb(line, name.to_string(), ButtonSpec::control(label), gate)
                            .observe(
                                move |_activate: On<Activate>,
                                      mut writer: MessageWriter<ResearchCommand>| {
                                    writer.write(ResearchCommand::Move {
                                        node: node.clone(),
                                        to,
                                    });
                                },
                            );
                    }
                });
        }
        let Some(pack) = view.packs.first() else {
            return;
        };
        let (over, under, arrow) = unit_words(row, progress);
        block.spawn(recipe_card(RecipeSpec {
            needs: view.packs.iter().map(pack_tile).collect(),
            over,
            under,
            progress: arrow,
            out_label: None,
            outs: vec![RecipeOut {
                name: row.name.clone(),
                icon: pack.card.item.icon.clone(),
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
