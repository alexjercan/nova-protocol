//! The Ceasefire action: the price that returns an Enemy civilization to
//! Neutral, paid wherever the ship is.
//!
//! The Factions detail raises a [`CeasefireCommand`] for a met table Enemy.
//! [`apply_ceasefire_commands`] checks both again and charges the price
//! ([`ceasefire_cr`]) with one `Ceasefire` credit change on the player ship,
//! paid to no one, and returns the civilization to Neutral ([`ceasefire`]).
//! Every result, done or refused, plays its one cue through the Factions
//! pane's [`FactionsRuntime`], where the button is.
//!
//! Touch this module when changing what a Ceasefire moves.

use bevy::prelude::*;
use nova_events::prelude::CreditChangeCauseType;
use nova_gameplay::prelude::*;
use nova_world_base::prelude::{ceasefire, ceasefire_cr, seeded_relation};

use super::FactionsRuntime;
use crate::pane::ActionOutcomeType;

/// A request to buy a Ceasefire with `civilization`, raised by the Factions
/// detail's Ceasefire button.
#[derive(Message, Clone, Debug)]
pub struct CeasefireCommand {
    /// The civilization to end the war with: one the player has met whose
    /// table relation toward the player is Enemy.
    pub civilization: CivilizationId,
}

/// Apply [`CeasefireCommand`]s: a met civilization whose table relation is
/// Enemy and whose price the player ship holds returns to Neutral, the price
/// leaving the ship with one `Ceasefire` credit change and the step raising
/// one [`RelationChanged`]. A refusal changes nothing and plays the deny cue.
pub(crate) fn apply_ceasefire_commands(
    mut messages: MessageReader<CeasefireCommand>,
    mut runtime: ResMut<FactionsRuntime>,
    mut relations: ResMut<CivilizationRelations>,
    clock: Res<WorldClock>,
    mut q_player: Query<
        (&mut ShipCredits, &mut ShipInventoryReports),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    mut commands: Commands,
) {
    for command in messages.read() {
        let civilization = command.civilization;
        // The pane lists met civilizations only (`CivilizationRelations::met`),
        // and the command holds the same rule: no Ceasefire is sold with a
        // civilization the player does not know.
        if !relations.met().contains(&civilization) {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        }
        // The table relation, not the effective one: a provocation reads Enemy
        // for its window but `ceasefire` steps only a true Enemy, and a price
        // must never move without a step.
        if relations.relation(&civilization, seeded_relation(&civilization)) != RelationType::Enemy
        {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        }
        let Ok((mut own_cr, mut own_reports)) = q_player.single_mut() else {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let price =
            u32::try_from(ceasefire_cr(&civilization)).expect("CEASEFIRE_CR's ends fit a balance");
        let Some(left) = own_cr.0.checked_sub(price) else {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        own_reports.change_credits(&mut own_cr, left, CreditChangeCauseType::Ceasefire);
        let step = ceasefire(&mut relations, civilization, clock.play_seconds);
        if let Some(step) = step {
            commands.trigger(RelationChanged(step));
        }
        info!(
            "relation: ceasefire with {} for {price} cr at {:.1} s of play: {step:?}",
            civilization.name(),
            clock.play_seconds
        );
        runtime.cue.raise(ActionOutcomeType::Done);
    }
}
