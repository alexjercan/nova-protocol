//! Move credits between the hull the player controls and another ship the
//! player owns.
//!
//! The Ships pane shows the Credits block on a ship [`ShipCreditTargets`]
//! allows; In and Out raise a [`ShipCreditsCommand`], and
//! [`apply_ship_credits_commands`] checks the rule again and moves both
//! balances.
//!
//! Touch this module when changing which ships the player moves credits with.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::{CreditChangeCauseType, GeneratedBodyId};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::{SwitchRefusalType, SwitchTargets};
use nova_world_base::{prelude::StationLedgers, transfer_credits};

/// A request to move credits between the controlled hull and the ship
/// `ship`, raised by In or Out of its Credits block on the Ships pane.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct ShipCreditsCommand {
    /// The other ship.
    pub ship: Entity,
    /// Credits into the ship; negative out of it.
    pub credits_cr: i64,
}

/// The ships the player may move credits with: a living ship of the player's
/// own, docked to the controlled hull or at the same station, as a Switch
/// needs them ([`SwitchTargets`]). A full fleet does not matter here: no
/// control moves.
///
/// Never a hire, whose balance is its owner's, and never a station worker,
/// which hands its whole balance to its station. The one worker with a
/// balance of its own is a ship a Switch left, until it gets work
/// ([`WorkerRecord::hand_in_held`](nova_world_base::prelude::WorkerRecord)).
#[derive(SystemParam)]
pub(crate) struct ShipCreditTargets<'w, 's> {
    together: SwitchTargets<'w, 's>,
    ships: Query<
        'w,
        's,
        Option<(&'static GeneratedBodyId, &'static StationAssignment)>,
        (
            With<SpaceshipRootMarker>,
            Without<StationMarker>,
            Without<HireContract>,
        ),
    >,
    ledgers: Option<Res<'w, StationLedgers>>,
}

impl ShipCreditTargets<'_, '_> {
    /// Whether credits may move between `controlled` and `ship`.
    pub(crate) fn allows(&self, controlled: Entity, ship: Entity) -> bool {
        let own_balance = match self.ships.get(ship) {
            Err(_) => false,
            Ok(None) => true,
            Ok(Some((id, assignment))) => self
                .ledgers
                .as_deref()
                .and_then(|ledgers| ledgers.get(&assignment.station))
                .and_then(|ledger| ledger.workers.get(id))
                .is_some_and(|record| record.hand_in_held),
        };
        own_balance
            && matches!(
                self.together.plan(controlled, ship),
                Ok(_) | Err(SwitchRefusalType::FleetFull)
            )
    }
}

/// Apply each [`ShipCreditsCommand`] by the [`ShipCreditTargets`] rule. A
/// refusal changes nothing and logs a warning: the pane offers no press that
/// is refused, short of a change in the same frame.
pub(crate) fn apply_ship_credits_commands(
    mut messages: MessageReader<ShipCreditsCommand>,
    targets: ShipCreditTargets,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    mut q_balances: Query<(&mut ShipCredits, &mut ShipInventoryReports)>,
) {
    for &ShipCreditsCommand { ship, credits_cr } in messages.read() {
        let Ok(player) = q_player.single() else {
            warn!("nova_interface: credit transfer refused: no player ship");
            continue;
        };
        if !targets.allows(player, ship) {
            warn!("nova_interface: credit transfer refused: {ship:?} is not at hand");
            continue;
        }
        let [(mut own, mut own_reports), (mut other, mut other_reports)] = q_balances
            .get_many_mut([player, ship])
            .expect("a ship root requires ShipCredits and ShipInventoryReports");
        let (mut own_cr, mut other_cr) = (own.0, other.0);
        if let Err(refusal) = transfer_credits(&mut own_cr, &mut other_cr, credits_cr) {
            warn!("nova_interface: credit transfer refused: {refusal}");
            continue;
        }
        own_reports.change_credits(&mut own, own_cr, CreditChangeCauseType::Transfer);
        other_reports.change_credits(&mut other, other_cr, CreditChangeCauseType::Transfer);
    }
}
