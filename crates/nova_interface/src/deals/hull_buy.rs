//! Buy a hull for sale, or board a ship the player owns, at the docked
//! station.
//!
//! While the ship is docked at a living station that offers Refit, the Ships
//! pane lists every hull parked there ([`ParkedHulls`]): a hull for sale
//! ([`ParkedHullType::Sale`]) as an offer with its price and Buy, a ship the
//! player owns ([`ParkedHullType::Owned`]) as the player's own with Board. A
//! click raises a [`HullBuyCommand`]; [`apply_station_hull_buy_commands`]
//! plans a buy with [`plan_hull_buy`] and moves the price, or boards for
//! free, and raises the [`HullBuyRequest`] the scenario crate swaps the
//! hulls from: a bought hull is taken at its sale spot, undocked, and a
//! boarded one at its port. The old ship stays the player's, docked where it
//! was with its hold.
//!
//! Touch this module when changing what Buy and Board move.

use bevy::prelude::*;
use nova_events::prelude::{CreditChangeCauseType, Meters};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::prelude::VerbGate;

use super::DealsRuntime;
use crate::{
    pane::ActionOutcomeType,
    ship::{ResolvedSite, ShipRuntime, StationSite},
};

/// A request to buy a hull for sale, or to board a ship the player owns,
/// parked at the docked station, raised by the Ships pane's Buy or Board.
#[derive(Message, Clone, Debug)]
pub struct HullBuyCommand {
    /// The parked hull.
    pub hull: Entity,
}

/// The hull's length: the span of its section centres along its longest
/// axis, plus one cell, in metres: `50 m`.
pub(crate) fn hull_length_text(sections: &[DesignSection]) -> String {
    let (low, high) = sections.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(low, high), section| (low.min(section.position), high.max(section.position)),
    );
    let span = (high - low).max_element().max(0.0) + 1.0;
    format!("{:.0} m", Meters::from_engine(span).0)
}

/// How a hull's Buy answers a refused buy: hidden off a refit dock, disabled
/// while the balance is short (the price shows red) or would not fit.
pub(crate) fn hull_gate(refusal: Option<&HullBuyRefusalType>) -> VerbGate {
    match refusal {
        None => VerbGate::Ready,
        Some(HullBuyRefusalType::NotDocked | HullBuyRefusalType::NoRefitService) => {
            VerbGate::Hidden
        }
        Some(
            HullBuyRefusalType::InsufficientCredits { .. } | HullBuyRefusalType::CreditOverflow,
        ) => VerbGate::Disabled,
    }
}

/// A hull for sale's price: its recipes at ask.
pub(crate) fn parked_price_cr(items: &GameItems, design: &ShipDesignSections) -> u64 {
    hull_price_cr(
        items,
        design.0.iter().map(|section| &section.config.base.build),
    )
}

/// Plan buying a hull at `price` for the resolved player ship.
pub(crate) fn plan_hull_offer(
    resolved: &ResolvedSite<'_>,
    price: u64,
    q_credits: &Query<&ShipCredits>,
) -> Result<HullBuyPlan, HullBuyRefusalType> {
    let own_cr = q_credits
        .get(resolved.player)
        .expect("the player ship carries ShipCredits");
    let partner = resolved.partner.and_then(|(partner, offers, _)| {
        Some(HullBuyPartner {
            offers,
            credits_cr: q_credits.get(partner).ok()?.0,
        })
    });
    plan_hull_buy(price, partner, own_cr.0)
}

/// Build the hull list: a "Your ships" and a "Ships for sale" block, each a

/// [`plan_hull_buy`] rule: it charges the price with `ShipBuy` credit
/// changes on both sides and queues one `ShipBought` report. A board of a
/// ship the player owns moves nothing. Either raises the [`HullBuyRequest`]
/// that swaps the hulls, and the old ship parks as the player's own with
/// its hold. The selection and any pending rebind or repair target clear,
/// since every section goes. A refusal changes nothing and plays the deny
/// cue.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the parked hulls, the site and both balances"
)]
pub(crate) fn apply_station_hull_buy_commands(
    mut messages: MessageReader<HullBuyCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut ship: ResMut<ShipRuntime>,
    mut held: ResMut<HeldPart>,
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    site: StationSite,
    q_hulls: Query<(&ParkedHull, &Name, &ParkedHullType, &ShipDesignSections)>,
    mut q_credits: ParamSet<(
        Query<&ShipCredits>,
        Query<(&mut ShipCredits, &mut ShipInventoryReports)>,
    )>,
) {
    if messages.is_empty() {
        return;
    }
    let (Some(resolved), Some(items)) = (site.resolve(StationServiceType::Refit), items) else {
        messages.clear();
        return;
    };
    // One buy replaces every section, so a second command this frame would
    // plan against sections already queued to despawn.
    let Some(command) = messages.read().last().cloned() else {
        return;
    };
    let Some((station, ..)) = resolved.partner else {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    };
    let Ok((parked, name, terms, design)) = q_hulls.get(command.hull) else {
        panic!("buy: {:?} is no parked hull", command.hull);
    };
    assert_eq!(
        parked.0, station,
        "buy: hull {:?} is not parked at the docked station {station:?}",
        command.hull
    );
    let name = name.to_string();
    match terms {
        ParkedHullType::Sale => {
            let price_cr = parked_price_cr(&items, design);
            let plan = match plan_hull_offer(&resolved, price_cr, &q_credits.p0()) {
                Ok(plan) => plan,
                Err(refusal) => {
                    debug!("nova_interface: refused: {refusal:?}");
                    runtime.cue.raise(ActionOutcomeType::Refused);
                    return;
                }
            };
            let mut q_credits = q_credits.p1();
            let Ok([(mut own_cr, mut own_reports), (mut station_cr, mut station_reports)]) =
                q_credits.get_many_mut([resolved.player, station])
            else {
                panic!(
                    "buy: the player ship and station {station:?} each carry credits and reports"
                );
            };
            own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::ShipBuy);
            station_reports.change_credits(
                &mut station_cr,
                plan.station_cr,
                CreditChangeCauseType::ShipBuy,
            );
            own_reports.0.push(ShipInventoryReport::ShipBought {
                hull: name.clone(),
                price_cr: plan.price_cr,
            });
        }
        ParkedHullType::Owned => {}
    }
    commands.trigger(HullBuyRequest {
        entity: resolved.player,
        station,
        hull: command.hull,
    });
    ship.selected = None;
    ship.rebinding = None;
    ship.repair_target = None;
    held.0 = None;
    ship.reselect = None;
    runtime.cue.raise(ActionOutcomeType::Done);
}
