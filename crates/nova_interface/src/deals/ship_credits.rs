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

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_events::prelude::SectorCoord;
    use nova_ship::prelude::*;
    use nova_world_base::prelude::{StationLedger, WorkerRecord};

    use super::*;

    fn body(name: &str) -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(1, 0, 0), name, 0)
    }

    /// Dock `ship` with `partner`: each ship reads the connection, a station
    /// through its docks.
    fn dock(world: &mut World, ship: Entity, partner: Entity) {
        let connection = world
            .spawn(DockingConnection {
                first_ship: ship,
                first_section: Entity::PLACEHOLDER,
                second_ship: partner,
                second_section: Entity::PLACEHOLDER,
                helm: DockedHelmType::Neutral,
                measurement_fault: false,
            })
            .id();
        for hull in [ship, partner] {
            if world.get::<StationMarker>(hull).is_none() {
                world.entity_mut(hull).insert(DockedShip {
                    connection,
                    helm: Quat::IDENTITY,
                    drives: false,
                });
            }
        }
    }

    /// The player ship with 500 cr docked at a station.
    fn docked_player() -> (World, Entity, Entity) {
        let mut world = World::new();
        world.init_resource::<Messages<ShipCreditsCommand>>();
        let station = world.spawn((SpaceshipRootMarker, StationMarker)).id();
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker, ShipCredits(500)))
            .id();
        dock(&mut world, player, station);
        (world, player, station)
    }

    /// Raise a transfer, apply it, and read both balances.
    fn transfer(world: &mut World, player: Entity, ship: Entity, credits_cr: i64) -> (u32, u32) {
        world.resource_mut::<Messages<ShipCreditsCommand>>().clear();
        world.write_message(ShipCreditsCommand { ship, credits_cr });
        world
            .run_system_once(apply_ship_credits_commands)
            .expect("the handler runs");
        let balance = |hull| world.get::<ShipCredits>(hull).expect("a ship root").0;
        (balance(player), balance(ship))
    }

    #[test]
    fn in_and_out_move_both_balances_and_report_each_as_a_transfer() {
        let (mut world, player, station) = docked_player();
        let other = world
            .spawn((SpaceshipRootMarker, OwnedShipMarker, ShipCredits(100)))
            .id();
        dock(&mut world, other, station);

        assert_eq!(transfer(&mut world, player, other, 300), (200, 400));
        assert_eq!(transfer(&mut world, player, other, -400), (600, 0));
        assert_eq!(
            transfer(&mut world, player, other, -1),
            (600, 0),
            "an empty ship pays nothing"
        );
        let reports = |hull| world.get::<ShipInventoryReports>(hull).unwrap().0.clone();
        let changed = |previous_cr, current_cr| ShipInventoryReport::CreditsChanged {
            previous_cr,
            current_cr,
            cause: CreditChangeCauseType::Transfer,
        };
        assert_eq!(reports(player), [changed(500, 200), changed(200, 600)]);
        assert_eq!(reports(other), [changed(100, 400), changed(400, 0)]);
    }

    #[test]
    fn a_ship_that_is_apart_or_hired_or_not_yours_moves_no_credits() {
        let (mut world, player, station) = docked_player();
        let apart = world
            .spawn((SpaceshipRootMarker, OwnedShipMarker, ShipCredits(100)))
            .id();
        let hired = world
            .spawn((
                SpaceshipRootMarker,
                HireContract::first_shift(120, 3_600.0, 0.0),
                ShipCredits(100),
            ))
            .id();
        let stranger = world.spawn((SpaceshipRootMarker, ShipCredits(100))).id();
        dock(&mut world, hired, station);
        dock(&mut world, stranger, station);
        for ship in [apart, hired, stranger, player] {
            let before = world.get::<ShipCredits>(ship).unwrap().0;
            assert_eq!(transfer(&mut world, player, ship, 50), (500, before));
        }
    }

    /// A worker's balance is its station's, except on a ship a Switch left.
    #[test]
    fn a_station_worker_moves_credits_only_while_its_hand_in_is_held() {
        let (mut world, player, station) = docked_player();
        let worker = world
            .spawn((
                SpaceshipRootMarker,
                Allegiance::Player,
                body("tender"),
                StationAssignment {
                    station: body("home"),
                    run: WorkerRunType::Idle,
                },
                ShipCredits(100),
            ))
            .id();
        dock(&mut world, worker, station);
        for (hand_in_held, after) in [(false, (500, 100)), (true, (450, 150))] {
            let mut ledger = StationLedger::open(0.0);
            ledger.workers.insert(
                body("tender"),
                WorkerRecord {
                    hand_in_held,
                    ..WorkerRecord::new()
                },
            );
            let mut ledgers = StationLedgers::default();
            ledgers.open(body("home"), ledger);
            world.insert_resource(ledgers);
            assert_eq!(transfer(&mut world, player, worker, 50), after);
        }
    }
}
