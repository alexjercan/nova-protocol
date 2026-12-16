//! The Research pane's detail panel. With nothing picked it is the
//! player's research: the Bonuses the held nodes give, and the Packs, one
//! full-width `xN` need row per pack for what the queue still spends, short
//! where the controlled hull's hold, the hold every unit pays from, has
//! less. A picked node shows its name with its state at the head's right
//! end and its level. Research lists the pack rows, the node's work time
//! on the first row alone, and progress above a full-width Research or
//! Cancel and the queue moves, then Effects. A Done node lists the packs it
//! took under Research, read only.
//!
//! A pack row hovers the item card over the pack's recipe. An effect that
//! opens an item or a section shows its icon and hovers its card over its
//! recipe; another effect hovers its name over the node's description.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::ResearchCommand;

use super::{
    percent_done, percent_text, stat_word, EffectHoverType, EffectRow, HeadProgress, NodeRow,
    NodeStateType, PackNeed, PlayerResearchView, ResearchPercent, ResearchReads,
};
use crate::pane::{full_width, gated_verb};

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
        moves: MOVES.map(|(to, ..)| queued && reads.moved(&row.id, to).is_some()),
        effects: reads.effects(&row.id),
        packs: reads.unit_packs(&row),
        row,
    })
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
        if let Some(warning) = packs_warning(view) {
            block.spawn(text_toned(warning, TextRole::Label, UiColorType::Danger));
        }
        for pack in packs {
            block.spawn(recipe_plan_need(pack_need(pack)));
        }
    });
}

/// The warning over the player's Packs rows: none while a hull is
/// controlled.
pub(crate) fn packs_warning(view: &PlayerResearchView) -> Option<&'static str> {
    (!view.controlled).then_some("No controlled hull: research pauses.")
}

/// A remaining pack count, against the hold that pays for research.
pub(crate) fn pack_need(pack: &PackNeed) -> RecipeNeed {
    RecipeNeed::carded(
        pack.card.clone(),
        pack.need,
        RecipeTallyType::Have(pack.have),
    )
}

/// A picked node's pack row: what it took, read only, on a Done node;
/// else what it still spends against the hold.
pub(crate) fn node_pack_need(pack: &PackNeed, row: &NodeRow) -> RecipeNeed {
    if row.state == NodeStateType::Done {
        RecipeNeed::carded(pack.card.clone(), pack.need, RecipeTallyType::Count)
    } else {
        pack_need(pack)
    }
}

/// The Level fact under a picked node's head: only a repeating node with a
/// level has one.
pub(crate) fn level_fact(row: &NodeRow) -> Option<u32> {
    (row.repeats && row.level >= 1).then_some(row.level)
}

/// A picked node's share done, as its progress figure prints it: a Done
/// node reads full.
pub(crate) fn progress_text(row: &NodeRow, progress: HeadProgress) -> String {
    if row.state == NodeStateType::Done {
        percent_done(1.0)
    } else {
        percent_done(row.fraction(progress))
    }
}

/// A picked node's title verb, its button name and word: Cancel on a
/// queued node, Research on another; `None` on a Done node.
pub(crate) fn node_verb(row: &NodeRow) -> Option<(&'static str, &'static str)> {
    if row.state == NodeStateType::Done {
        None
    } else if row.state.place().is_some() {
        Some((RESEARCH_CANCEL, "Cancel"))
    } else {
        Some((RESEARCH_START, "Research"))
    }
}

/// A queued node's moves, in order: each move, its word, its button name
/// and its gate. A move with no place to go is disabled.
pub(crate) fn move_gates(
    view: &NodeDetail,
) -> impl Iterator<Item = (ResearchMoveType, &'static str, &'static str, VerbGate)> {
    MOVES
        .into_iter()
        .zip(view.moves)
        .map(|((to, label, name), live)| {
            let gate = if live {
                VerbGate::Ready
            } else {
                VerbGate::Disabled
            };
            (to, label, name, gate)
        })
}

/// A picked node: its head, its level, its Research section and Effects.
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
    if let Some(level) = level_fact(row) {
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|kv| {
                spawn_kv(kv, "Level", text(level.to_string(), TextRole::Value));
            });
    }
    spawn_research(panel, view, progress);
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Effects", ""));
        for effect in &view.effects {
            spawn_effect(block, effect);
        }
    });
}

/// An effect's symbol, label, kind and hover.
fn spawn_effect(block: &mut ChildSpawnerCommands, effect: &EffectRow) {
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
    let (icon, tone) = match &effect.hover {
        EffectHoverType::Card(card) => {
            line.insert(card.clone());
            (card.item.icon.clone(), card.item.tone)
        }
        EffectHoverType::About { sheet, icon, tone } => {
            line.insert(sheet.clone());
            (icon.clone(), *tone)
        }
    };
    line.with_children(|line| {
        line.spawn(cell_icon(icon, tone));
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

/// The remaining packs, the node's work time on the first pack row only,
/// the progress, then Research or Cancel across the block and the moves.
/// A Done node shows the packs it took and its full bar in the Done tone,
/// with no time and no action.
fn spawn_research(panel: &mut ChildSpawnerCommands, view: &NodeDetail, progress: HeadProgress) {
    let row = &view.row;
    let done = row.state == NodeStateType::Done;
    let queued = row.state.place().is_some();
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Research", ""));
        for (index, pack) in view.packs.iter().enumerate() {
            if done {
                block.spawn(recipe_plan_need(node_pack_need(pack, row)));
                continue;
            }
            block
                .spawn(Node {
                    display: Display::Grid,
                    grid_template_columns: vec![GridTrack::flex(1.0), GridTrack::auto()],
                    align_items: AlignItems::Center,
                    column_gap: px(metrics::GAP_S),
                    ..default()
                })
                .with_children(|line| {
                    line.spawn(recipe_plan_need(node_pack_need(pack, row)));
                    let mut cell = line.spawn(Node {
                        min_width: px(54),
                        justify_content: JustifyContent::FlexEnd,
                        flex_shrink: 0.0,
                        ..default()
                    });
                    // Every row reads the node's one time left, so the
                    // first row carries it and later cells stay blank.
                    if index > 0 {
                        return;
                    }
                    cell.insert((
                        Tooltip(row.work_time_tip()),
                        Pickable {
                            should_block_lower: false,
                            is_hoverable: true,
                        },
                    ))
                    .with_child((
                        Name::new("ResearchPackWorkTime"),
                        super::ResearchPackTime(row.id.clone()),
                        text(row.left_text(progress), TextRole::Value),
                        TextLayout::no_wrap(),
                        Pickable::IGNORE,
                    ));
                });
        }
        block
            .spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|line| {
                let mut track = line.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    ..default()
                });
                // A Done node no longer moves: its full bar and figure take
                // the Done chip's tone and no live update.
                if done {
                    track.with_child(bar(1.0, UiColorType::Nav));
                    line.spawn(text_toned(
                        progress_text(row, progress),
                        TextRole::Value,
                        UiColorType::Nav,
                    ));
                    return;
                }
                track.with_child((
                    super::ResearchBar(row.id.clone()),
                    time_bar_slim(row.time_bar(progress)),
                ));
                line.spawn((
                    ResearchPercent(row.id.clone()),
                    text(progress_text(row, progress), TextRole::Value),
                ));
            });
        let Some((name, word)) = node_verb(row) else {
            return;
        };
        let node = row.id.clone();
        let spec = if queued {
            ButtonSpec::control(word).danger()
        } else {
            ButtonSpec::control(word).primary()
        };
        gated_verb(block, name.to_string(), spec, VerbGate::Ready)
            .observe(
                move |_activate: On<Activate>, mut writer: MessageWriter<ResearchCommand>| {
                    writer.write(if queued {
                        ResearchCommand::Cancel { node: node.clone() }
                    } else {
                        ResearchCommand::Research { node: node.clone() }
                    });
                },
            )
            .entry::<Node>()
            .and_modify(full_width);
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
                    for (to, label, name, gate) in move_gates(view) {
                        let node = row.id.clone();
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
    });
}
