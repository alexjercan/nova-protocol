//! The player's research queue at run time: it runs every frame on the play
//! clock, wherever the player is, and the Research pane changes it.
//!
//! No station runs the queue and no dock is needed: a run with no owned
//! station researches the same as one with ten. [`settle_player_research`]
//! settles [`PlayerResearch`] to [`WorldClock::play_seconds`] each frame
//! over the [`ResearchPacks`] the player owns ([`PlayerResearch::settle`]):
//! those in the hold of the hull the player controls, of each ship of the
//! player's own ([`OwnedShipMarker`]), and in the hold and the storage of
//! each owned station, frozen stations and the hulls parked at them too. A
//! hired escort and a station's worker carry what is not the player's stock,
//! so theirs do not count.
//!
//! Each unit pays its packs when it ends, from the controlled hull first,
//! then the live ships and stations, then the frozen ones. With a unit's
//! packs nowhere, the head pauses and keeps what it banked. Every hold on
//! the simulation pauses the play clock, so an open interface that stops the
//! world banks nothing.
//!
//! A frozen station's ledger settles only when something reads it, so
//! `settle_frozen_pack_lines` brings each one that makes packs up to date
//! while the queue holds a node.
//!
//! Both systems run in the [`StationLedgerSystems`](crate::StationLedgerSystems)
//! chain, after `Cleanup` resets the clock and the research together and
//! before the owned stations derive their builds from the done set.

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_events::prelude::SectorCoord;
use nova_gameplay::prelude::{
    research_queue_adds, research_queue_cancel, research_queue_move, GameResearchTree,
    ItemDesignId, OwnedShipMarker, OwnedStationMarker, PlayerResearch, PlayerSpaceshipMarker,
    ResearchMoveType, ResearchNodeDesignId, ResearchPacks, ShipInventory, StationStorage,
    WorldClock,
};
use nova_hud::prelude::HudNotice;
use nova_scenario::prelude::{GameStartRoles, OpenWorldSession, ResearchCompleted, ScenarioLoaded};
use nova_world::prelude::FrozenSectors;

/// Start the player's research again at each scenario load, before `OnStart`:
/// the root done and the session's start role grants held. A run with no
/// session has no grants, and a Load resumes the saved research after this.
pub(crate) fn start_player_research(
    _: On<ScenarioLoaded>,
    mut research: ResMut<PlayerResearch>,
    tree: Option<Res<GameResearchTree>>,
    session: Option<Res<OpenWorldSession>>,
    roles: Res<GameStartRoles>,
) {
    let no_tree = GameResearchTree::default();
    let grants = session.map_or(&[][..], |session| {
        let role = roles.get_role(&session.role).unwrap_or_else(|| {
            panic!(
                "player research: the start role '{}' is not in the loaded content",
                session.role
            )
        });
        &role.research_grants
    });
    research.set_if_neq(PlayerResearch::new(
        tree.as_deref().unwrap_or(&no_tree),
        grants,
    ));
}

/// A change to the player's research ([`PlayerResearch`]). The queue has
/// already settled to this frame ([`settle_player_research`]) when one
/// applies, except while a save or a cell job holds a frozen record: the
/// missed time then goes to the node that is first after the change. Works
/// from anywhere; a refusal changes nothing.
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

/// The live holds research may spend from: the controlled hull's and each
/// ship's and station's the player owns.
type OwnedHolds<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut ShipInventory,
        Option<&'static mut StationStorage>,
        Has<PlayerSpaceshipMarker>,
    ),
    Or<(
        With<PlayerSpaceshipMarker>,
        With<OwnedShipMarker>,
        With<OwnedStationMarker>,
    )>,
>;

/// Each pack a node of `tree` spends, once.
pub(crate) fn research_pack_items(tree: &GameResearchTree) -> Vec<&ItemDesignId> {
    let mut items: Vec<&ItemDesignId> = Vec::new();
    for item in tree.iter().flat_map(|node| node.items()) {
        if !items.contains(&item) {
            items.push(item);
        }
    }
    items
}

/// Count the player's [`ResearchPacks`], settle the player's research to this
/// frame over them, take what it spent out of the holds, and post one
/// `RESEARCHED <NAME>` [`HudNotice`] for each node or repeat level that
/// completes. The research reads as changed only on a frame that did a unit
/// or completed a level, and a hold only on a frame that paid one, so their
/// readers do not redo their work every frame. Cancel and Load do not
/// settle, so they post no notice.
///
/// While a cell job or a save shares a frozen record with packs in it, no
/// pack can leave that record: a running queue waits, and the next settle
/// runs the time it missed.
#[expect(
    clippy::too_many_arguments,
    reason = "the clock, the tree, the research and each place a pack can be"
)]
pub(crate) fn settle_player_research(
    clock: Res<WorldClock>,
    tree: Option<Res<GameResearchTree>>,
    mut research: ResMut<PlayerResearch>,
    mut packs: ResMut<ResearchPacks>,
    mut holds: OwnedHolds,
    mut frozen: Option<ResMut<FrozenSectors>>,
    // The frozen cells with a pack of the player's in them, read again only
    // when the records change: a long run freezes many bodies.
    mut frozen_at: Local<Vec<SectorCoord>>,
    mut notices: MessageWriter<HudNotice>,
    mut commands: Commands,
) {
    let no_tree = GameResearchTree::default();
    let tree = tree.as_deref().unwrap_or(&no_tree);
    let items = research_pack_items(tree);
    match &frozen {
        None => frozen_at.clear(),
        Some(frozen) if frozen.is_changed() => {
            *frozen_at = frozen
                .iter()
                .map(|(coord, _)| coord)
                .filter(|coord| {
                    frozen
                        .stations_in(*coord)
                        .any(|station| items.iter().any(|item| station.player_stock(item) > 0))
                })
                .collect();
        }
        Some(_) => {}
    }
    if let Some(frozen) = &frozen {
        if !research.queue.is_empty() && frozen_at.iter().any(|coord| frozen.is_shared(*coord)) {
            return;
        }
    }

    let mut owned = ResearchPacks::default();
    for item in items {
        for (_, hold, storage, _) in &holds {
            owned.add(item, hold.count(item));
            owned.add(item, storage.map_or(0, |storage| storage.count(item)));
        }
        if let Some(frozen) = &frozen {
            for station in frozen_at
                .iter()
                .flat_map(|coord| frozen.stations_in(*coord))
            {
                owned.add(item, station.player_stock(item));
            }
        }
    }
    let settled = research
        .bypass_change_detection()
        .settle(clock.play_seconds, tree, &mut owned);
    packs.set_if_neq(owned);
    if !settled.spent.is_empty() {
        let mut order: Vec<(bool, Entity)> = holds
            .iter()
            .map(|(entity, _, _, controlled)| (!controlled, entity))
            .collect();
        order.sort_unstable();
        for (item, count) in &settled.spent {
            let mut left = *count;
            for (_, entity) in &order {
                let (_, mut hold, storage, _) =
                    holds.get_mut(*entity).expect("the hold was counted");
                let taken = left.min(hold.count(item));
                if taken > 0 {
                    hold.remove(item, taken);
                    left -= taken;
                }
                if let Some(mut storage) = storage {
                    let taken = left.min(storage.count(item));
                    if taken > 0 {
                        storage.remove(item, taken);
                        left -= taken;
                    }
                }
            }
            if let (true, Some(frozen)) = (left > 0, &mut frozen) {
                for coord in frozen_at.iter() {
                    for station in frozen.stations_in_mut(*coord) {
                        left -= station.take_player_stock(item, left);
                    }
                }
            }
            assert_eq!(left, 0, "player research: '{item}' was counted and is gone");
        }
    }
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
