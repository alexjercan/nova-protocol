//! The shifts of station workers hired into the player's fleet.
//!
//! A hired escort carries its [`HireContract`]: the shift it is paid for
//! ends at [`HireContract::ends_at`] on the play clock. When it ends with
//! Repeat on and the leader's balance covers the fee, [`run_hire_shifts`]
//! pays the next shift from the leader's balance, to no one, and the hire
//! goes on. Otherwise, and at once on a Dismiss, the worker leaves the
//! fleet: it loses [`PlayerFleetMarker`], its follow order, its contract
//! and a fleet Hold or Dock order with the Dock's dock, and keeps its
//! [`StationAssignment`], so `drive_worker_runs` flies its run again while
//! its station stands live. Its civilization
//! sets its side again (`sync_civilization_sides`), and the streaming layer
//! adopts it into the cell it stands in.
//!
//! [`StationAssignment`]: nova_gameplay::prelude::StationAssignment

use bevy::{ecs::entity::EntityHashSet, prelude::*};
use nova_events::prelude::{CreditChangeCauseType, EntityId};
use nova_gameplay::prelude::{
    HireContract, HireContractCommand, HireOrderType, PlayerFleetMarker, ShipCredits,
    ShipInventoryReport, ShipInventoryReports, WorldClock,
};
use nova_ship::prelude::{
    cancel_ship_order, AIFollow, DockedShip, DockingConnection, DockingReleaseRequest,
    ShipHelmOrder, ShipOrderDirective,
};

use crate::fleet_orders::is_fleet_key;

/// Apply each [`HireContractCommand`], then end or renew each shift that is
/// over. A command for a ship that is no hired escort changes nothing.
pub(crate) fn run_hire_shifts(
    mut orders: MessageReader<HireContractCommand>,
    mut commands: Commands,
    clock: Res<WorldClock>,
    mut escorts: Query<
        (Entity, &EntityId, &Name, &AIFollow, &mut HireContract),
        With<PlayerFleetMarker>,
    >,
    mut leaders: Query<(&mut ShipCredits, &mut ShipInventoryReports)>,
) {
    let now = clock.play_seconds;
    let mut released = EntityHashSet::default();
    for order in orders.read() {
        let Ok((escort, id, _, _, mut contract)) = escorts.get_mut(order.escort) else {
            warn!("hire shifts: {order:?} refused: no hired escort");
            continue;
        };
        match order.order {
            HireOrderType::Repeat(on) => {
                contract.repeat = on;
                info!("hire shifts: '{}' Repeat {on}", id.0);
            }
            HireOrderType::Dismiss => {
                release(&mut commands, escort, id, "is dismissed");
                released.insert(escort);
            }
        }
    }
    for (escort, id, name, follow, mut contract) in &mut escorts {
        if released.contains(&escort) || now < contract.ends_at {
            continue;
        }
        if contract.repeat {
            if let Ok((mut credits, mut reports)) = leaders.get_mut(follow.leader) {
                if let Some(after) = credits.0.checked_sub(contract.fee_cr) {
                    reports.change_credits(&mut credits, after, CreditChangeCauseType::EscortHire);
                    reports.0.push(ShipInventoryReport::EscortHired {
                        escort: id.0.clone(),
                        hull: name.to_string(),
                        price_cr: contract.fee_cr,
                    });
                    contract.ends_at = now + contract.shift_seconds;
                    info!(
                        "hire shifts: '{}' starts another shift for {} cr, to {:.1} s of play",
                        id.0, contract.fee_cr, contract.ends_at
                    );
                    continue;
                }
            }
        }
        release(&mut commands, escort, id, "ends its shift");
    }
}

/// Take the hired escort `escort` out of the fleet, back to its run. A
/// fleet order comes off with it, and a Dock's dock at its station is let
/// go: a worker's run leaves another's order alone, so a kept fleet order
/// would hold the worker for good.
fn release(commands: &mut Commands, escort: Entity, id: &EntityId, why: &str) {
    info!("hire shifts: '{}' {why} and leaves the fleet", id.0);
    commands
        .entity(escort)
        .remove::<(PlayerFleetMarker, AIFollow, HireContract)>();
    commands.queue(move |world: &mut World| {
        let Some(order) = world.get::<ShipHelmOrder>(escort).cloned() else {
            return;
        };
        if !is_fleet_key(&order.key) {
            return;
        }
        let docked_there = match order.directive {
            ShipOrderDirective::Dock { station } => world
                .get::<DockedShip>(escort)
                .and_then(|docked| world.get::<DockingConnection>(docked.connection))
                .is_some_and(|connection| connection.joins(station)),
            _ => false,
        };
        cancel_ship_order(world, escort);
        if docked_there {
            world.trigger(DockingReleaseRequest { entity: escort });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEE: u32 = 40;
    const SHIFT: f64 = 60.0;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<WorldClock>();
        app.add_message::<HireContractCommand>();
        app.add_systems(Update, run_hire_shifts);
        app
    }

    fn at(app: &mut App, now: f64) {
        app.world_mut().resource_mut::<WorldClock>().play_seconds = now;
        app.update();
    }

    fn leader(app: &mut App, credits: u32) -> Entity {
        app.world_mut()
            .spawn((ShipCredits(credits), ShipInventoryReports::default()))
            .id()
    }

    fn escort(app: &mut App, leader: Entity, id: &str, repeat: bool) -> Entity {
        app.world_mut()
            .spawn((
                EntityId::new(id.to_string()),
                Name::new(id.to_string()),
                PlayerFleetMarker,
                AIFollow {
                    leader,
                    side: Vec3::X,
                },
                HireContract {
                    repeat,
                    ..HireContract::first_shift(FEE, SHIFT, 0.0)
                },
            ))
            .id()
    }

    fn hired(app: &App, escort: Entity) -> bool {
        let body = app.world().entity(escort);
        let parts = [
            body.contains::<PlayerFleetMarker>(),
            body.contains::<AIFollow>(),
            body.contains::<HireContract>(),
        ];
        assert!(
            parts.iter().all(|part| *part == parts[0]),
            "a hire keeps or drops its marker, follow order and contract together: {parts:?}"
        );
        parts[0]
    }

    /// With Repeat on, each shift that ends pays the next from the leader's
    /// balance, once, and the hire goes on; the first shift the balance
    /// cannot pay ends the hire.
    #[test]
    fn a_repeat_hire_pays_each_next_shift_until_the_leader_runs_short() {
        let mut app = app();
        let leader = leader(&mut app, 100);
        let escort = escort(&mut app, leader, "worker", true);
        let credits = |app: &App| app.world().get::<ShipCredits>(leader).unwrap().0;
        let shifts = |app: &App| {
            app.world()
                .get::<ShipInventoryReports>(leader)
                .unwrap()
                .0
                .iter()
                .filter(|report| {
                    matches!(
                        report,
                        ShipInventoryReport::EscortHired { price_cr: FEE, .. }
                    )
                })
                .count()
        };

        at(&mut app, SHIFT - 1.0);
        assert_eq!((credits(&app), shifts(&app)), (100, 0), "the shift is paid");
        at(&mut app, SHIFT);
        assert_eq!((credits(&app), shifts(&app)), (60, 1));
        assert_eq!(
            app.world().get::<HireContract>(escort).map(|c| c.ends_at),
            Some(2.0 * SHIFT)
        );
        at(&mut app, SHIFT + 1.0);
        assert_eq!(credits(&app), 60, "one shift pays once");
        at(&mut app, 2.0 * SHIFT);
        assert_eq!((credits(&app), shifts(&app)), (20, 2));
        assert!(hired(&app, escort));
        at(&mut app, 3.0 * SHIFT);
        assert_eq!(credits(&app), 20, "a short balance pays nothing");
        assert!(!hired(&app, escort), "a short balance ends the hire");
    }

    /// With Repeat off the hire ends when its shift does; a Repeat order
    /// turns it on, and a Dismiss ends a hire at once.
    #[test]
    fn a_hire_ends_with_its_shift_unless_repeated_and_at_once_on_a_dismiss() {
        let mut app = app();
        let leader = leader(&mut app, 1_000);
        let ending = escort(&mut app, leader, "ending", false);
        let repeated = escort(&mut app, leader, "repeated", false);
        let dismissed = escort(&mut app, leader, "dismissed", true);

        app.world_mut().write_message(HireContractCommand {
            escort: repeated,
            order: HireOrderType::Repeat(true),
        });
        app.world_mut().write_message(HireContractCommand {
            escort: dismissed,
            order: HireOrderType::Dismiss,
        });
        at(&mut app, 1.0);
        assert!(hired(&app, ending));
        assert!(hired(&app, repeated));
        assert!(!hired(&app, dismissed), "a dismiss ends the hire at once");
        at(&mut app, SHIFT);
        assert!(!hired(&app, ending), "the shift ended with Repeat off");
        assert!(hired(&app, repeated), "Repeat paid the next shift");
        assert_eq!(
            app.world().get::<ShipCredits>(leader).unwrap().0,
            1_000 - FEE
        );
    }

    /// A hire that ends drops its fleet Hold with the fleet marker, so the
    /// worker flies its run again; a script's order stays.
    #[test]
    fn a_hire_that_ends_drops_its_fleet_order() {
        use nova_ship::prelude::ShipOrderHelmAuthority;

        let mut app = app();
        let leader = leader(&mut app, 0);
        let holding = escort(&mut app, leader, "holding", false);
        let scripted = escort(&mut app, leader, "scripted", false);
        for (ship, key) in [(holding, crate::FLEET_HOLD_KEY), (scripted, "beat")] {
            app.world_mut().entity_mut(ship).insert((
                ShipHelmOrder::new(key.to_string(), ShipOrderDirective::Hold),
                ShipOrderHelmAuthority,
            ));
        }
        at(&mut app, SHIFT);
        assert!(!hired(&app, holding) && !hired(&app, scripted));
        assert!(app.world().get::<ShipHelmOrder>(holding).is_none());
        assert!(app.world().get::<ShipHelmOrder>(scripted).is_some());
    }
}
