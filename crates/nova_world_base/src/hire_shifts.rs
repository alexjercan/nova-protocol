//! The shifts of station workers hired into the player's fleet.
//!
//! A hired escort carries its [`HireContract`]: the shift it is paid for
//! ends at [`HireContract::ends_at`] on the play clock. When it ends and
//! the leader's balance covers the fee, [`run_hire_shifts`] pays the next
//! shift from the leader's balance, to no one, and the hire goes on.
//! A shift the balance cannot pay ends the hire with one HUD notice, `SHOP
//! HAULER HIRE ENDED: CANNOT PAY 266 CR`; nothing saves it, so a Load posts
//! none. When a hire ends, unpaid or at once on a Dismiss, the worker leaves
//! the fleet: it loses [`PlayerFleetMarker`], its follow order, its contract
//! and a fleet Hold order, and keeps its [`StationAssignment`], so
//! `drive_worker_runs` flies its run again while its station stands live. Its
//! civilization sets its side again (`sync_civilization_sides`), and the
//! streaming layer adopts it into the cell it stands in.
//!
//! [`StationAssignment`]: nova_gameplay::prelude::StationAssignment

use bevy::{ecs::entity::EntityHashSet, prelude::*};
use nova_events::prelude::{CreditChangeCauseType, EntityId};
use nova_gameplay::prelude::{
    cr_text, HireContract, HireDismissCommand, PlayerFleetMarker, ShipCredits, ShipInventoryReport,
    ShipInventoryReports, WorldClock,
};
use nova_hud::prelude::HudNotice;
use nova_ship::prelude::{cancel_ship_order, AIFollow, ShipHelmOrder};

use crate::fleet_orders::FLEET_HOLD_KEY;

/// Apply each [`HireDismissCommand`], then renew each shift that is over
/// or end it with one [`HudNotice`] when the leader cannot pay. A Dismiss of
/// a ship that is no hired escort changes nothing.
pub(crate) fn run_hire_shifts(
    mut dismissals: MessageReader<HireDismissCommand>,
    mut notices: MessageWriter<HudNotice>,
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
    for dismissal in dismissals.read() {
        let Ok((escort, id, ..)) = escorts.get(dismissal.escort) else {
            warn!("hire shifts: {dismissal:?} refused: no hired escort");
            continue;
        };
        release(&mut commands, escort, id, "is dismissed");
        released.insert(escort);
    }
    for (escort, id, name, follow, mut contract) in &mut escorts {
        if released.contains(&escort) || now < contract.ends_at {
            continue;
        }
        let Ok((mut credits, mut reports)) = leaders.get_mut(follow.leader) else {
            release(&mut commands, escort, id, "ends its shift with no leader");
            continue;
        };
        let Some(after) = credits.0.checked_sub(contract.fee_cr) else {
            release(&mut commands, escort, id, "ends its shift unpaid");
            notices.write(HudNotice::new(
                format!("{name} HIRE ENDED: CANNOT PAY {}", cr_text(contract.fee_cr))
                    .to_uppercase(),
            ));
            continue;
        };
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
    }
}

/// Take the hired escort `escort` out of the fleet, back to its run. A
/// fleet Hold comes off with it: a worker's run leaves another's order
/// alone, so a kept fleet order would hold the worker for good.
fn release(commands: &mut Commands, escort: Entity, id: &EntityId, why: &str) {
    info!("hire shifts: '{}' {why} and leaves the fleet", id.0);
    commands
        .entity(escort)
        .remove::<(PlayerFleetMarker, AIFollow, HireContract)>();
    commands.queue(move |world: &mut World| {
        if world
            .get::<ShipHelmOrder>(escort)
            .is_some_and(|order| order.key == FLEET_HOLD_KEY)
        {
            cancel_ship_order(world, escort);
        }
    });
}

#[cfg(test)]
mod tests {
    use nova_hud::prelude::HudNoticeLineType;

    use super::*;

    const FEE: u32 = 40;
    const SHIFT: f64 = 60.0;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<WorldClock>();
        app.add_message::<HireDismissCommand>();
        app.add_message::<HudNotice>();
        app.init_resource::<Notices>();
        app.add_systems(Update, run_hire_shifts);
        app.add_systems(PostUpdate, collect_notices);
        app
    }

    /// Every HUD notice line posted so far.
    #[derive(Resource, Default)]
    struct Notices(Vec<String>);

    fn collect_notices(mut posted: MessageReader<HudNotice>, mut seen: ResMut<Notices>) {
        seen.0
            .extend(posted.read().map(|notice| match &notice.line {
                HudNoticeLineType::Text { text, .. } => text.clone(),
                HudNoticeLineType::Pickup(_) => panic!("a hire shift does not post pickups"),
            }));
    }

    fn notices(app: &App) -> Vec<String> {
        app.world().resource::<Notices>().0.clone()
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

    fn escort(app: &mut App, leader: Entity, id: &str) -> Entity {
        app.world_mut()
            .spawn((
                EntityId::new(id.to_string()),
                Name::new(id.to_string()),
                PlayerFleetMarker,
                AIFollow {
                    leader,
                    side: Vec3::X,
                },
                HireContract::first_shift(FEE, SHIFT, 0.0),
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

    /// Each shift that ends pays the next from the leader's balance, once,
    /// and the hire goes on with no notice; the first shift the balance
    /// cannot pay ends the hire with one notice.
    #[test]
    fn a_hire_pays_each_next_shift_until_the_leader_runs_short() {
        let mut app = app();
        let leader = leader(&mut app, 100);
        let escort = escort(&mut app, leader, "worker");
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
        assert!(notices(&app).is_empty(), "a paid shift posts nothing");
        at(&mut app, 3.0 * SHIFT);
        assert_eq!(credits(&app), 20, "a short balance pays nothing");
        assert!(!hired(&app, escort), "a short balance ends the hire");
        assert_eq!(notices(&app), ["WORKER HIRE ENDED: CANNOT PAY 40 CR"]);
        at(&mut app, 4.0 * SHIFT);
        assert_eq!(notices(&app).len(), 1, "an ended hire posts once");
    }

    /// A Dismiss ends a hire at once, and its paid shift is not paid back.
    #[test]
    fn a_dismiss_ends_a_hire_at_once() {
        let mut app = app();
        let leader = leader(&mut app, 1_000);
        let kept = escort(&mut app, leader, "kept");
        let dismissed = escort(&mut app, leader, "dismissed");

        app.world_mut()
            .write_message(HireDismissCommand { escort: dismissed });
        at(&mut app, 1.0);
        assert!(hired(&app, kept));
        assert!(!hired(&app, dismissed), "a dismiss ends the hire at once");
        at(&mut app, SHIFT);
        assert!(hired(&app, kept), "the next shift was paid");
        assert_eq!(
            app.world().get::<ShipCredits>(leader).unwrap().0,
            1_000 - FEE,
            "only the kept hire paid a next shift"
        );
        assert!(notices(&app).is_empty(), "a Dismiss posts no notice");
    }

    /// A hire that ends drops its fleet Hold with the fleet marker, so the
    /// worker flies its run again; a script's order stays.
    #[test]
    fn a_hire_that_ends_drops_its_fleet_order() {
        use nova_ship::prelude::{ShipOrderDirective, ShipOrderHelmAuthority};

        let mut app = app();
        let leader = leader(&mut app, 0);
        let holding = escort(&mut app, leader, "holding");
        let scripted = escort(&mut app, leader, "scripted");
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
