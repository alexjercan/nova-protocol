//! The Research pane's block of the player view ([`crate::observe`]), read
//! off the tree, its layout, the detail and the head's progress the pane
//! last built ([`ResearchRuntime`]), never off the world: a node shows only while
//! the tree draws its chip, and a needs link only while the tree draws it.
//! No node id appears but in a chip's `Name`, the handle the pointer clicks.
//!
//! Touch this module when the Research pane draws a new chip, block or
//! verb.

use bevy::prelude::*;
use nova_gameplay::prelude::ResearchNodeDesignId;
use nova_ui::prelude::{RecipeNeed, VerbGate};

use super::{
    band_head_words, band_word, chip_name, drawn_chips, level_fact, move_gates, node_pack_need,
    node_verb, pack_need, packs_warning, percent_text, progress_text, stat_word, HeadProgress,
    NodeDetail, NodeRow, NodeStateType, PackNeed, PlayerResearchView, ResearchDetailView,
    ResearchRuntime, TreeLayout, RESEARCH_NODE_PREFIX, RESEARCH_QUEUE_PREFIX,
};
use crate::observe::{
    FactView, ProductionNeedView, ResearchChipView, ResearchEffectView, ResearchNodeDetailView,
    ResearchNodeView, ResearchPaneView, ResearchPlayerView, ResearchQueueView, ResearchTierView,
    VerbView,
};

/// The Research pane as last built; `None` until the pane built its tree
/// and detail from the player's research.
pub(crate) fn observe_research(world: &World) -> Option<ResearchPaneView> {
    let runtime = world.get_resource::<ResearchRuntime>()?;
    let (Some(view), picked) = runtime.view.tree.as_ref()? else {
        return None;
    };
    let detail = runtime.view.detail.as_ref()?.as_ref()?;
    let progress = runtime.view.progress;
    let picked = picked.as_ref();
    let layout = runtime.view.layout.as_ref();
    let (player, node) = match detail {
        ResearchDetailView::Player(player, packs) => (Some(player_view(player, packs)), None),
        ResearchDetailView::Node(node) => (None, Some(node_view(node, progress))),
    };
    Some(ResearchPaneView {
        tiers: layout.map_or_else(Vec::new, |layout| {
            layout
                .heads
                .iter()
                .map(|head| {
                    let (tier, done) = band_head_words(view, layout, head);
                    ResearchTierView { tier, done }
                })
                .collect()
        }),
        nodes: layout.map_or_else(Vec::new, |layout| tree_nodes(view, layout, picked)),
        queue: view.queue_shown().then(|| ResearchQueueView {
            work_time: view.queue_time(progress),
            nodes: view
                .queued()
                .map(|row| chip_view(row, RESEARCH_QUEUE_PREFIX, picked))
                .collect(),
        }),
        player,
        picked: node,
    })
}

/// Each chip the tree draws, with the names of the drawn chips whose links
/// run into it.
fn tree_nodes(
    view: &PlayerResearchView,
    layout: &TreeLayout,
    picked: Option<&ResearchNodeDesignId>,
) -> Vec<ResearchNodeView> {
    let drawn: Vec<_> = drawn_chips(view, layout).collect();
    drawn
        .iter()
        .map(|(_, row)| ResearchNodeView {
            chip: chip_view(row, RESEARCH_NODE_PREFIX, picked),
            tier: band_word(row.band),
            needs: layout
                .links
                .iter()
                .filter(|link| link.node == row.id)
                .filter_map(|link| {
                    drawn
                        .iter()
                        .find(|(_, need)| need.id == link.need)
                        .map(|(_, need)| need.name.clone())
                })
                .collect(),
        })
        .collect()
}

/// A node chip named `prefix` and the node id, as drawn.
fn chip_view(
    row: &NodeRow,
    prefix: &str,
    picked: Option<&ResearchNodeDesignId>,
) -> ResearchChipView {
    ResearchChipView {
        chip: chip_name(prefix, &row.id),
        name: row.name.clone(),
        state: row.state.word(),
        bar: row.chip_bar(),
        picked: picked == Some(&row.id),
    }
}

/// A pack row as it prints: the count, red `have/need` while short.
fn need_view(pack: &PackNeed, line: &RecipeNeed) -> ProductionNeedView {
    ProductionNeedView {
        item: line.name.clone(),
        need: line.need,
        have: line.is_short().then_some(pack.have),
    }
}

/// The player's research: the Bonuses and the Packs.
fn player_view(view: &PlayerResearchView, packs: &[PackNeed]) -> ResearchPlayerView {
    ResearchPlayerView {
        bonuses: view
            .bonuses
            .iter()
            .map(|(stat, percent)| FactView {
                label: stat_word(*stat).to_string(),
                value: percent_text(*percent),
                unit: String::new(),
                note: String::new(),
            })
            .collect(),
        warning: packs_warning(view),
        packs: packs
            .iter()
            .map(|pack| need_view(pack, &pack_need(pack)))
            .collect(),
    }
}

/// The picked node's detail as drawn at the running head's `progress`.
fn node_view(view: &NodeDetail, progress: HeadProgress) -> ResearchNodeDetailView {
    let row = &view.row;
    let queued = row.state.place().is_some();
    ResearchNodeDetailView {
        name: row.name.clone(),
        state: row.state.word(),
        level: level_fact(row),
        packs: view
            .packs
            .iter()
            .map(|pack| need_view(pack, &node_pack_need(pack, row)))
            .collect(),
        // The first pack row carries the work time, but not on a Done node.
        work_time: (row.state != NodeStateType::Done && !view.packs.is_empty())
            .then(|| row.left_text(progress)),
        progress: progress_text(row, progress),
        verb: node_verb(row).map(|(name, word)| {
            VerbView::gated(word, name.to_string(), &VerbGate::Ready, String::new())
                .expect("a ready verb shows")
        }),
        moves: if queued {
            move_gates(view)
                .filter_map(|(_, word, name, gate)| {
                    VerbView::gated(word, name.to_string(), &gate, String::new())
                })
                .collect()
        } else {
            Vec::new()
        },
        effects: view
            .effects
            .iter()
            .map(|effect| ResearchEffectView {
                label: effect.label.clone(),
                kind: effect.kind,
            })
            .collect(),
    }
}
