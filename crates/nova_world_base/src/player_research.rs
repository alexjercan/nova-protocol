//! The player's research queue at run time: it runs every frame on the play
//! clock, wherever the player is, and the Research pane changes it.
//!
//! No station runs the queue and no dock is needed: a run with no owned
//! station researches the same as one with ten. [`settle_player_research`]
//! settles [`PlayerResearch`] to [`WorldClock::play_seconds`] each frame
//! over the hold of the hull the player controls, the root that carries
//! [`PlayerSpaceshipMarker`], ship or station ([`PlayerResearch::settle`]).
//! Each unit pays its packs from that hold when the unit ends; with no
//! controlled hull, or one short of a unit's packs, the head pauses and
//! keeps what it banked. A Switch changes only which hold the next unit
//! pays from. Every hold on the simulation pauses the play clock, so an open
//! interface banks nothing.
//!
//! Both systems run in the [`StationLedgerSystems`](crate::StationLedgerSystems)
//! chain, after `Cleanup` resets the clock and the research together and
//! before the owned stations derive their builds from the done set.

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_gameplay::prelude::{
    research_queue_adds, research_queue_cancel, research_queue_move, GameResearchTree,
    PlayerResearch, PlayerSpaceshipMarker, ResearchMoveType, ResearchNodeDesignId, ShipInventory,
    WorldClock,
};
use nova_hud::prelude::HudNotice;
use nova_scenario::prelude::ResearchCompleted;

/// A change to the player's research ([`PlayerResearch`]). The queue has
/// already settled to this frame ([`settle_player_research`]) when one
/// applies. Works from anywhere; a refusal changes nothing.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum ResearchCommand {
    /// Add research node `node` to the end of the queue, its prerequisites
    /// that are neither done nor queued ahead of it
    /// ([`research_queue_adds`]). Each resumes from its kept units. A done
    /// node that repeats queues its next level. Refused for a node the tree
    /// lacks, the queue holds, the player is granted, or the player has done
    /// and does not repeat ([`PlayerResearch::researchable`]).
    Research {
        /// A node of the tree.
        node: ResearchNodeDesignId,
    },
    /// Take queued node `node` out of the queue with every queued node that
    /// needs it ([`research_queue_cancel`]); their units stay. Refused for a
    /// node not queued.
    Cancel {
        /// A queued node.
        node: ResearchNodeDesignId,
    },
    /// Move queued node `node` `to` its new place, with the queued nodes its
    /// move takes along ([`research_queue_move`]); no unit changes. Refused
    /// when the move has no place to go.
    Move {
        /// A queued node.
        node: ResearchNodeDesignId,
        /// Where it goes.
        to: ResearchMoveType,
    },
}

/// Settle the player's research to this frame over the controlled hull's
/// hold, and post one `RESEARCHED <NAME>` [`HudNotice`] for each node or
/// repeat level that completes. The research reads as changed only on a
/// frame that did a unit or completed a level, and the hold only on a frame
/// that paid one, so their readers do not redo their work every frame.
/// Cancel and Load do not settle, so they post no notice.
///
/// # Panics
///
/// When more than one root carries [`PlayerSpaceshipMarker`]: the player
/// controls one hull at a time.
pub(crate) fn settle_player_research(
    clock: Res<WorldClock>,
    tree: Option<Res<GameResearchTree>>,
    mut research: ResMut<PlayerResearch>,
    mut controlled: Query<&mut ShipInventory, With<PlayerSpaceshipMarker>>,
    mut notices: MessageWriter<HudNotice>,
    mut commands: Commands,
) {
    let no_tree = GameResearchTree::default();
    let tree = tree.as_deref().unwrap_or(&no_tree);
    let mut hold = match controlled.single_mut() {
        Ok(hold) => Some(hold),
        Err(bevy::ecs::query::QuerySingleError::NoEntities(_)) => None,
        Err(error) => panic!("player research: {error}"),
    };
    let settled = research.bypass_change_detection().settle(
        clock.play_seconds,
        tree,
        hold.as_mut().map(Mut::bypass_change_detection),
    );
    for node in &settled.completed {
        // Settle panics on a queued node the tree lacks, so it holds this one.
        let name = tree
            .get(node)
            .expect("a settled node is in the tree")
            .name
            .as_str();
        info!("player research: '{node}' completes");
        commands.trigger(ResearchCompleted { node: node.clone() });
        notices.write(HudNotice::new(format!(
            "RESEARCHED {}",
            name.to_uppercase()
        )));
    }
    let units = settled.units;
    if units > 0 {
        info!("player research: {units} units done");
        research.set_changed();
        if let Some(hold) = hold.as_mut() {
            hold.set_changed();
        }
    } else if !settled.completed.is_empty() {
        // A level whose kept units cover a lowered cost, or a free one,
        // completes without a unit: its readers still see the new level.
        research.set_changed();
    }
}

/// Apply each [`ResearchCommand`] to the player's research.
pub(crate) fn apply_research_commands(
    mut commands_in: MessageReader<ResearchCommand>,
    tree: Option<Res<GameResearchTree>>,
    mut research: ResMut<PlayerResearch>,
) {
    let no_tree = GameResearchTree::default();
    let tree = tree.as_deref().unwrap_or(&no_tree);
    for command in commands_in.read() {
        match apply_research_command(tree, &mut research, command) {
            Ok(nodes) => info!("player research: {command:?} applied: {nodes:?}"),
            Err(why) => warn!("player research: {command:?} refused: {why}"),
        }
    }
}

/// Settle research and run the same queue operation as the Research pane.
/// Return the nodes added or removed, or the new order after a move.
pub fn run_research_command(
    world: &mut World,
    command: ResearchCommand,
) -> Result<Vec<ResearchNodeDesignId>, String> {
    world
        .run_system_once(settle_player_research)
        .map_err(|_| "player research is unavailable".to_string())?;
    world
        .run_system_once_with(
            |In(command): In<ResearchCommand>,
             tree: Option<Res<GameResearchTree>>,
             mut research: ResMut<PlayerResearch>| {
                let no_tree = GameResearchTree::default();
                apply_research_command(tree.as_deref().unwrap_or(&no_tree), &mut research, &command)
            },
            command,
        )
        .map_err(|_| "player research is unavailable".to_string())?
}

fn apply_research_command(
    tree: &GameResearchTree,
    research: &mut PlayerResearch,
    command: &ResearchCommand,
) -> Result<Vec<ResearchNodeDesignId>, String> {
    match command {
        ResearchCommand::Research { node } => {
            if !tree.contains(node) {
                return Err(format!("no research node '{node}'"));
            }
            if research.queue.contains(node) {
                return Err(format!("'{node}' is already queued"));
            }
            if !research.researchable(tree, node) {
                return Err(format!("'{node}' is already held"));
            }
            let adds = research_queue_adds(tree, &research.held(), &research.queue, node);
            research.queue.extend(adds.iter().cloned());
            Ok(adds)
        }
        ResearchCommand::Cancel { node } => {
            let taken = research_queue_cancel(tree, &research.held(), &research.queue, node);
            if taken.is_empty() {
                return Err(format!("'{node}' is not queued"));
            }
            let removed = research
                .queue
                .iter()
                .filter(|each| taken.contains(each))
                .cloned()
                .collect();
            let queue = research
                .queue
                .iter()
                .filter(|each| !taken.contains(each))
                .cloned()
                .collect();
            research.set_queue(queue);
            Ok(removed)
        }
        ResearchCommand::Move { node, to } => {
            let moved = research_queue_move(tree, &research.held(), &research.queue, node, *to)
                .ok_or("the queued node has no place to go")?;
            research.set_queue(moved.clone());
            Ok(moved)
        }
    }
}
