//! Buy or hire a worker the docked station offers.
//!
//! While the ship is docked at a living station that offers Refit, the Ships
//! pane lists each worker standing by ([`StationWorkersOnOffer`]: docked
//! there, or flying no order close by) as an offer with its hull price and
//! one shift's fee. Buy and Hire are each disabled while the fleet is full or
//! the balance is short of their price. A station whose side is not the
//! player's (its civilization no Ally) refuses every deal: both are disabled
//! beside an `ALLIES ONLY` tag. A click raises a [`WorkerDealCommand`];
//! [`apply_station_worker_deal_commands`] plans it with [`plan_worker_deal`],
//! moves the credits, and raises the [`WorkerJoinRequest`] the scenario
//! crate makes the escort from.
//!
//! Touch this module when changing what a deal moves.

use bevy::prelude::*;
use nova_events::prelude::{CreditChangeCauseType, EntityId};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::prelude::VerbGate;

use super::DealsRuntime;
use crate::{
    pane::ActionOutcomeType,
    ship::{ResolvedSite, StationSite},
};

/// A request to buy or hire the docked station's worker `worker`, raised by
/// the Ships pane's Buy or Hire.
#[derive(Message, Clone, Copy, Debug)]
pub struct WorkerDealCommand {
    /// The worker's ship root.
    pub worker: Entity,
    /// Buy or hire.
    pub deal: WorkerDealType,
    /// A hire's Repeat: another shift is paid and starts when one ends.
    /// A buy ignores it.
    pub repeat: bool,
}

/// The tag on Buy or Hire when the civilization deals only with its allies.
pub(crate) const ALLIES_ONLY_TAG: &str = "ALLIES ONLY";

/// The tag on Buy or Hire when both fleet sides are held.
pub(crate) const FLEET_FULL_TAG: &str = "FLEET FULL";

/// How Buy or Hire answers a refused deal: hidden off a refit dock, tagged
/// when the civilization is no ally or the fleet is full (no fleet slot
/// shows on the Ships pane, so the tag names the cause), disabled while the
/// balance is short (its figure reads red) or would not fit.
pub(crate) fn deal_gate(refusal: Option<&WorkerDealRefusalType>) -> VerbGate {
    match refusal {
        None => VerbGate::Ready,
        Some(WorkerDealRefusalType::NotDocked | WorkerDealRefusalType::NoRefitService) => {
            VerbGate::Hidden
        }
        Some(WorkerDealRefusalType::NotAllied) => VerbGate::Tagged(ALLIES_ONLY_TAG),
        Some(WorkerDealRefusalType::FleetFull { .. }) => VerbGate::Tagged(FLEET_FULL_TAG),
        Some(
            WorkerDealRefusalType::InsufficientCredits { .. }
            | WorkerDealRefusalType::CreditOverflow,
        ) => VerbGate::Disabled,
    }
}

/// The workers the block reads: each one's name and design.
pub(crate) type WorkerQuery<'w, 's> = Query<'w, 's, (&'static Name, &'static ShipDesignSections)>;

/// The fleet the block reads: each escort's slot and name.
pub(crate) type FleetQuery<'w, 's> =
    Query<'w, 's, (&'static AIFollow, &'static Name), With<PlayerFleetMarker>>;

/// The [`FLEET_SIDES`] entries the escorts of `player` hold, as
/// [`plan_worker_deal`] reads them.
///
/// # Panics
///
/// On an escort whose side is not one of [`FLEET_SIDES`]: invalid content.
pub(crate) fn held_sides(player: Entity, q_fleet: &FleetQuery) -> Vec<Vec3> {
    q_fleet
        .iter()
        .filter(|(follow, _)| follow.leader == player)
        .map(|(follow, name)| {
            assert!(
                FLEET_SIDES.contains(&follow.side),
                "fleet: escort {name} flies side {}, not one of FLEET_SIDES",
                follow.side
            );
            follow.side
        })
        .collect()
}

/// Plan `deal` at `price` for the resolved player ship. The partner is
/// allied while it flies the player's side: an Ally civilization's station.
pub(crate) fn plan_worker_offer(
    resolved: &ResolvedSite<'_>,
    deal: WorkerDealType,
    price: u64,
    held: &[Vec3],
    q_credits: &Query<&ShipCredits>,
    q_sides: &Query<&Allegiance>,
) -> Result<WorkerDealPlan, WorkerDealRefusalType> {
    let own_cr = q_credits
        .get(resolved.player)
        .expect("the player ship carries ShipCredits")
        .0;
    let partner = resolved.partner.and_then(|(partner, offers, _)| {
        Some(WorkerDealPartner {
            offers,
            allied: q_sides.get(partner).ok() == Some(&Allegiance::Player),
            credits_cr: q_credits.get(partner).ok()?.0,
        })
    });
    plan_worker_deal(deal, price, partner, held, own_cr)
}

/// Build the "Workers" block under the hull list: its heading and the cards

/// Apply [`WorkerDealCommand`]s by the [`plan_worker_deal`] rule.
///
/// A buy charges the hull price with `EscortBuy` credit changes on both
/// sides and queues one `EscortBought` report. A hire charges one shift's
/// fee with an `EscortHire` credit change on the player's ship only, queues
/// one `EscortHired` report, and starts the [`HireContract`]'s first shift
/// ([`StationEconomyRule::patrol_shift_seconds`] long) now, with the
/// command's Repeat. Either raises
/// the [`WorkerJoinRequest`] that makes the escort. A refusal changes
/// nothing and plays the deny cue, and so does a worker the station no
/// longer offers: it left on its run since the block was built.
///
/// # Panics
///
/// On a worker with no name, design or scenario id: a generated ship
/// carries all three. On an escort whose side is not one of
/// [`FLEET_SIDES`].
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the catalogs, the clock, the site, the fleet, the ids, the sides and both balances"
)]
#[expect(
    clippy::type_complexity,
    reason = "both balances and report queues in one query"
)]
pub(crate) fn apply_station_worker_deal_commands(
    mut messages: MessageReader<WorkerDealCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut commands: Commands,
    (items, table, clock): (
        Option<Res<GameItems>>,
        Option<Res<GamePriceTable>>,
        Res<WorldClock>,
    ),
    site: StationSite,
    q_workers: WorkerQuery,
    q_ids: Query<&EntityId>,
    q_sides: Query<&Allegiance>,
    q_fleet: FleetQuery,
    // The offer reads a worker's balance; the payment writes the player's
    // and the station's.
    mut q_credits: ParamSet<(
        StationWorkersOnOffer,
        Query<&ShipCredits>,
        Query<(&mut ShipCredits, &mut ShipInventoryReports)>,
    )>,
) {
    if messages.is_empty() {
        return;
    }
    let (Some(resolved), Some(items), Some(table)) =
        (site.resolve(StationServiceType::Refit), items, table)
    else {
        messages.clear();
        return;
    };
    // One deal per frame: the second would plan against a fleet whose new
    // escort has not spawned yet and take the same side.
    let Some(command) = messages.read().last().copied() else {
        return;
    };
    let Some((station, ..)) = resolved.partner else {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    };
    if !q_credits.p0().includes(station, command.worker) {
        debug!(
            "nova_interface: refused: {:?} is no longer on offer",
            command.worker
        );
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    }
    let (name, design) = q_workers
        .get(command.worker)
        .unwrap_or_else(|_| panic!("deal: worker {:?} has no name or design", command.worker));
    let name = name.to_string();
    let escort = q_ids
        .get(command.worker)
        .unwrap_or_else(|_| panic!("deal: worker {:?} has no scenario id", command.worker))
        .0
        .clone();
    let held = held_sides(resolved.player, &q_fleet);
    let rule = &table.0.stations;
    let fee_cr = worker_hire_fee_cr(rule, &items, &design.0);
    let price = match command.deal {
        WorkerDealType::Buy => worker_hull_cr(&items, &design.0),
        WorkerDealType::Hire => u64::from(fee_cr),
    };
    let plan = match plan_worker_offer(
        &resolved,
        command.deal,
        price,
        &held,
        &q_credits.p1(),
        &q_sides,
    ) {
        Ok(plan) => plan,
        Err(refusal) => {
            debug!("nova_interface: refused: {refusal:?}");
            runtime.cue.raise(ActionOutcomeType::Refused);
            return;
        }
    };
    let mut q_credits = q_credits.p2();
    let Ok([(mut own_cr, mut own_reports), (mut station_cr, mut station_reports)]) =
        q_credits.get_many_mut([resolved.player, station])
    else {
        panic!("deal: the player ship and station {station:?} each carry credits");
    };
    let contract = match command.deal {
        WorkerDealType::Buy => {
            own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::EscortBuy);
            station_reports.change_credits(
                &mut station_cr,
                plan.station_cr,
                CreditChangeCauseType::EscortBuy,
            );
            own_reports.0.push(ShipInventoryReport::EscortBought {
                escort,
                hull: name,
                price_cr: plan.price_cr,
            });
            None
        }
        WorkerDealType::Hire => {
            own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::EscortHire);
            own_reports.0.push(ShipInventoryReport::EscortHired {
                escort,
                hull: name,
                price_cr: plan.price_cr,
            });
            Some(HireContract {
                repeat: command.repeat,
                ..HireContract::first_shift(
                    fee_cr,
                    f64::from(rule.patrol_shift_seconds),
                    clock.play_seconds,
                )
            })
        }
    };
    runtime.cue.raise(ActionOutcomeType::Done);
    commands.trigger(WorkerJoinRequest {
        entity: resolved.player,
        station,
        worker: command.worker,
        side: plan.side,
        contract,
    });
}
