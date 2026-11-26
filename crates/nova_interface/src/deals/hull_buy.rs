//! Buy a hull for sale at the docked station, and Switch to a ship the
//! player owns.
//!
//! While the ship is docked at a living station that offers Refit, the Ships
//! pane lists every hull for sale parked there ([`ParkedHullType::Sale`])
//! with its price and Buy. A Buy raises a [`HullBuyCommand`];
//! [`apply_station_hull_buy_commands`] plans it with [`plan_hull_buy`],
//! moves the price and raises the [`FleetJoinRequest`] that takes the hull
//! into the player's fleet as the player's own, the way a bought worker
//! joins. The player stays in the ship it flies.
//!
//! An owned ship docked to the player's ship, or docked at the station the
//! player is docked at, shows Switch ([`SwitchTargets`]). A Switch raises a
//! [`ShipSwitchCommand`]; [`apply_ship_switch_commands`] raises the
//! [`ShipSwitchRequest`] the scenario crate swaps the hulls from. The ship
//! left stays the player's, docked where it was with its hold.
//!
//! Touch this module when changing what Buy and Switch move.

use bevy::prelude::*;
use nova_events::prelude::{CreditChangeCauseType, Meters};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::prelude::VerbGate;

use super::{held_sides, DealsRuntime, FleetQuery, FLEET_FULL_TAG};
use crate::{
    pane::ActionOutcomeType,
    ship::{ResolvedSite, ShipRuntime, StationSite},
};

/// A request to buy a hull for sale parked at the docked station, raised by
/// the Ships pane's Buy.
#[derive(Message, Clone, Debug)]
pub struct HullBuyCommand {
    /// The hull for sale.
    pub hull: Entity,
}

/// A request to move the player to the helm of the owned ship `target`,
/// raised by the Ships pane's Switch.
#[derive(Message, Clone, Debug)]
pub struct ShipSwitchCommand {
    /// The owned ship.
    pub target: Entity,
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

/// How a hull's Buy answers a refused buy: hidden off a refit dock, tagged
/// FLEET FULL while every fleet side is held, disabled while the balance is
/// short (the price shows red) or would not fit.
pub(crate) fn hull_gate(refusal: Option<&HullBuyRefusalType>) -> VerbGate {
    match refusal {
        None => VerbGate::Ready,
        Some(HullBuyRefusalType::NotDocked | HullBuyRefusalType::NoRefitService) => {
            VerbGate::Hidden
        }
        Some(HullBuyRefusalType::FleetFull { .. }) => VerbGate::Tagged(FLEET_FULL_TAG),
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

/// Plan buying a hull at `price` for the resolved player ship, whose
/// escorts hold the sides `held`.
pub(crate) fn plan_hull_offer(
    resolved: &ResolvedSite<'_>,
    price: u64,
    held: &[Vec3],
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
    plan_hull_buy(price, partner, held, own_cr.0)
}

/// Apply the Ships pane's buys of a hull for sale at the docked station
/// by the [`plan_hull_buy`] rule: it charges the price with `ShipBuy`
/// credit changes on both sides, queues one `ShipBought` report and raises
/// the [`FleetJoinRequest`] that takes the hull into the fleet on the free
/// side. A refusal changes nothing and plays the deny cue.
pub(crate) fn apply_station_hull_buy_commands(
    mut messages: MessageReader<HullBuyCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    site: StationSite,
    q_hulls: Query<(&ParkedHull, &Name, &ParkedHullType, &ShipDesignSections)>,
    q_fleet: FleetQuery,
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
    // One buy takes a fleet side, so a second command this frame would plan
    // against a side already promised.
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
    assert!(
        parked.0 == station && *terms == ParkedHullType::Sale,
        "buy: hull {:?} is not for sale at the docked station {station:?}",
        command.hull
    );
    let name = name.to_string();
    let price_cr = parked_price_cr(&items, design);
    let held = held_sides(resolved.player, &q_fleet);
    let plan = match plan_hull_offer(&resolved, price_cr, &held, &q_credits.p0()) {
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
        panic!("buy: the player ship and station {station:?} each carry credits and reports");
    };
    own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::ShipBuy);
    station_reports.change_credits(
        &mut station_cr,
        plan.station_cr,
        CreditChangeCauseType::ShipBuy,
    );
    own_reports.0.push(ShipInventoryReport::ShipBought {
        hull: name,
        price_cr: plan.price_cr,
    });
    commands.trigger(FleetJoinRequest {
        entity: resolved.player,
        station,
        ship: command.hull,
        side: plan.side,
        contract: None,
    });
    runtime.cue.raise(ActionOutcomeType::Done);
}

/// Apply the Ships pane's Switch by the [`SwitchTargets`] rule: it raises
/// the [`ShipSwitchRequest`] that swaps the hulls. The selection and any
/// pending rebind or repair target clear, since every section goes. A
/// refusal changes nothing and plays the deny cue.
pub(crate) fn apply_ship_switch_commands(
    mut messages: MessageReader<ShipSwitchCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut ship: ResMut<ShipRuntime>,
    mut held: ResMut<HeldPart>,
    mut commands: Commands,
    targets: SwitchTargets,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    // One Switch replaces every section, so a second command this frame
    // would plan against sections already queued to despawn.
    let Some(command) = messages.read().last().cloned() else {
        return;
    };
    let Ok(player) = q_player.single() else {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    };
    let place = match targets.plan(player, command.target) {
        Ok(place) => place,
        Err(refusal) => {
            debug!("nova_interface: Switch refused: {refusal:?}");
            runtime.cue.raise(ActionOutcomeType::Refused);
            return;
        }
    };
    commands.trigger(ShipSwitchRequest {
        entity: player,
        target: command.target,
        place,
    });
    ship.selected = None;
    ship.rebinding = None;
    ship.repair_target = None;
    held.0 = None;
    ship.reselect = None;
    runtime.cue.raise(ActionOutcomeType::Done);
}
