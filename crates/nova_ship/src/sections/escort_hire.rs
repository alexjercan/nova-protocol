//! A station's worker taken into the player's fleet: bought or hired.
//!
//! A living generated station the player does not own offers its own
//! workers (`nova_gameplay::station_fleet`): a worker of the station that
//! stands by it, docked there or flying no order close by
//! ([`StationWorkersOnOffer`]). At a docked station that offers Refit and is
//! allied with the player ([`WorkerDealPartner::allied`]), while the fleet
//! has a free slot ([`FLEET_SIDES`]), the player may:
//!
//! - buy it ([`WorkerDealType::Buy`]) for its hull price
//!   ([`worker_hull_cr`]), paid to the station: it leaves its station's
//!   roster and is the player's own ship;
//! - hire it ([`WorkerDealType::Hire`]) for one shift's job fee
//!   ([`worker_hire_fee_cr`]), paid by the player to no one: it keeps its
//!   assignment and flies with the player under a [`HireContract`], one
//!   shift at a time.
//!
//! Either deal raises a [`FleetJoinRequest`]: the scenario crate makes the
//! worker the player's escort where it stands, following the player, under
//! its own id and name. A hull for sale bought at the same station joins
//! the same way ([`plan_hull_buy`]): a ship is got by joining the fleet,
//! and the player flies another ship only by a Switch
//! ([`ShipSwitchRequest`]).

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::{GeneratedBodyId, Meters};
use nova_gameplay::prelude::{
    job_fee_cr, DerelictShipMarker, GameItems, HireContract, NeutralizedMarker, OwnedShipMarker,
    OwnedStationMarker, PlayerFleetMarker, ShipCredits, ShipInventory, StationAssignment,
    StationEconomyRule, StationMarker,
};

use super::{hull_buy::hull_price_cr, prelude::*};
use crate::prelude::{AISpaceshipMarker, ShipHelmOrder};

/// The slots of the player's fleet, in fill order: each is the side, in the
/// formation's frame (`formation_goal`), an escort flies on (starboard, then
/// port).
/// The fleet cap is their count.
pub const FLEET_SIDES: [Vec3; 2] = [Vec3::X, Vec3::NEG_X];

/// The fleet slot label of `side`: `STBD` for `Vec3::X`, `PORT` for
/// `Vec3::NEG_X`.
///
/// # Panics
///
/// On a side outside [`FLEET_SIDES`]: a fleet escort on an unknown side is
/// invalid content.
pub fn fleet_side_label(side: Vec3) -> &'static str {
    match FLEET_SIDES.iter().position(|slot| *slot == side) {
        Some(0) => "STBD",
        Some(1) => "PORT",
        _ => panic!("fleet: side {side} is not one of FLEET_SIDES"),
    }
}

/// The offers, the prices, the plan and the join request.
pub mod prelude {
    pub use super::{
        fleet_side_label, plan_worker_deal, worker_hire_fee_cr, worker_hull_cr, FleetJoinRequest,
        StationWorkersOnOffer, WorkerDealPartner, WorkerDealPlan, WorkerDealRefusalType,
        WorkerDealType, FLEET_SIDES, OFFER_REACH,
    };
}

/// Asks to take the ship `ship` of the station `station` into the fleet of
/// the ship `entity`, on side `side`: bought with no `contract`, hired
/// under `contract`. The ship is one of the station's workers, or one of
/// its hulls for sale ([`ParkedHullType::Sale`]), which only a buy takes.
/// Raised by a Ships pane Buy or Hire after the deal rule moved the
/// credits; the scenario crate observes it.
#[derive(EntityEvent, Clone, Debug)]
pub struct FleetJoinRequest {
    /// The ship root the escort follows.
    pub entity: Entity,
    /// The station root the ship works for or is parked at.
    pub station: Entity,
    /// The joining ship's root.
    pub ship: Entity,
    /// The fleet slot the escort takes, one of [`FLEET_SIDES`].
    pub side: Vec3,
    /// The hire's first shift, or `None` for a buy: the escort is then the
    /// player's own ship.
    pub contract: Option<HireContract>,
}

/// How far from its station's root a worker that flies no order may stand
/// and still be offered: a patrol on its loop round the station or a trader
/// waiting beside it, never a worker out on a leg of its run.
pub const OFFER_REACH: Meters = Meters(8_000.0);

/// The workers a station offers to buy or hire.
///
/// A worker is on offer at its own station (its [`StationAssignment`]
/// names the station's [`GeneratedBodyId`]) while the player does not own
/// the station (an owned station's workers are the player's already), and
/// the worker is an intact AI ship that is not the player's, carries an
/// empty hold and no credits (what it carries is its station's), and stands
/// by: docked at the station, or flying no order within [`OFFER_REACH`] of
/// it.
#[derive(SystemParam)]
pub struct StationWorkersOnOffer<'w, 's> {
    stations: Query<
        'w,
        's,
        (&'static GeneratedBodyId, &'static GlobalTransform),
        (With<StationMarker>, Without<OwnedStationMarker>),
    >,
    #[expect(
        clippy::type_complexity,
        reason = "the worker's run, pose, order, dock, hold, balance and markers"
    )]
    workers: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            &'static StationAssignment,
            &'static GlobalTransform,
            Option<&'static ShipHelmOrder>,
            Option<&'static DockedShip>,
            Option<&'static ShipInventory>,
            Option<&'static ShipCredits>,
        ),
        (
            With<AISpaceshipMarker>,
            Without<StationMarker>,
            Without<NeutralizedMarker>,
            Without<DerelictShipMarker>,
            Without<PlayerFleetMarker>,
            Without<OwnedShipMarker>,
        ),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
}

impl StationWorkersOnOffer<'_, '_> {
    /// The workers `station` offers, in id order.
    pub fn of(&self, station: Entity) -> Vec<Entity> {
        let Ok((station_id, station_at)) = self.stations.get(station) else {
            return Vec::new();
        };
        let reach = OFFER_REACH.to_engine();
        let mut workers: Vec<(&GeneratedBodyId, Entity)> = self
            .workers
            .iter()
            .filter(|(_, _, assignment, ..)| assignment.station == *station_id)
            .filter(|(.., hold, credits)| {
                hold.is_none_or(ShipInventory::is_empty) && credits.is_none_or(|cr| cr.0 == 0)
            })
            .filter(|(worker, _, _, at, order, docked, ..)| match docked {
                Some(docked) => self
                    .connections
                    .get(docked.connection)
                    .is_ok_and(|connection| connection.joins(station) && connection.joins(*worker)),
                None => {
                    order.is_none() && at.translation().distance(station_at.translation()) <= reach
                }
            })
            .map(|(worker, id, ..)| (id, worker))
            .collect();
        workers.sort();
        workers.into_iter().map(|(_, worker)| worker).collect()
    }

    /// Whether `station` offers `worker`.
    pub fn includes(&self, station: Entity, worker: Entity) -> bool {
        self.of(station).contains(&worker)
    }
}

/// A worker's hull price: every section's recipe at ask
/// ([`hull_price_cr`]). A buy pays it.
pub fn worker_hull_cr(items: &GameItems, sections: &[DesignSection]) -> u64 {
    hull_price_cr(
        items,
        sections.iter().map(|section| &section.config.base.build),
    )
}

/// The job fee of one hired shift of a worker: [`job_fee_cr`] of its hull
/// price, the fee its own station pays for one run.
pub fn worker_hire_fee_cr(
    rule: &StationEconomyRule,
    items: &GameItems,
    sections: &[DesignSection],
) -> u32 {
    job_fee_cr(rule, worker_hull_cr(items, sections))
}

/// How the player takes a station's worker into the fleet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerDealType {
    /// For its hull price, paid to the station: the player's own ship.
    Buy,
    /// For one shift's job fee, paid to no one: a [`HireContract`].
    Hire,
}

/// The docked station a deal reads: the partner flies the player's side: an
/// Ally civilization's station.
#[derive(Clone, Copy, Debug)]
pub struct WorkerDealPartner {
    /// The partner is a living station whose design offers Refit.
    pub offers: bool,
    /// The partner's civilization is an Ally of the player.
    pub allied: bool,
    /// The partner's credits.
    pub credits_cr: u32,
}

/// Why a deal changes nothing, in check order.
#[derive(Clone, Debug, PartialEq)]
pub enum WorkerDealRefusalType {
    /// The ship has no docked partner.
    NotDocked,
    /// The partner is not a living station that offers Refit.
    NoRefitService,
    /// The partner's civilization is not an Ally of the player: only an
    /// allied station offers its workers.
    NotAllied,
    /// Every fleet slot holds an escort.
    FleetFull {
        /// How many escorts the fleet holds at most.
        cap: usize,
    },
    /// The ship's balance does not cover the price.
    InsufficientCredits {
        /// The price.
        need: u64,
        /// The ship's balance.
        have: u32,
    },
    /// A balance after the deal would not fit in a credit balance.
    CreditOverflow,
}

/// What an allowed deal does: the price, both balances after, and the fleet
/// slot the escort takes.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkerDealPlan {
    /// The price: the hull price for a buy, one shift's fee for a hire.
    pub price_cr: u32,
    /// The ship's balance after the deal.
    pub own_cr: u32,
    /// The station's balance after the deal: a buy pays it the price, a
    /// hire leaves it as it was.
    pub station_cr: u32,
    /// The fleet slot the escort takes: the first of [`FLEET_SIDES`] no
    /// escort holds.
    pub side: Vec3,
}

/// Plan the `deal` for a worker at `price` ([`worker_hull_cr`] for a buy,
/// [`worker_hire_fee_cr`] for a hire) while docked with `partner`, with
/// escorts already on the sides `held`. `partner` is `None` while the ship
/// is not docked. Checks run in [`WorkerDealRefusalType`] order. A refusal
/// changes nothing.
pub fn plan_worker_deal(
    deal: WorkerDealType,
    price: u64,
    partner: Option<WorkerDealPartner>,
    held: &[Vec3],
    own_cr: u32,
) -> Result<WorkerDealPlan, WorkerDealRefusalType> {
    let partner = partner.ok_or(WorkerDealRefusalType::NotDocked)?;
    if !partner.offers {
        return Err(WorkerDealRefusalType::NoRefitService);
    }
    if !partner.allied {
        return Err(WorkerDealRefusalType::NotAllied);
    }
    let side = FLEET_SIDES
        .into_iter()
        .find(|side| !held.contains(side))
        .ok_or(WorkerDealRefusalType::FleetFull {
            cap: FLEET_SIDES.len(),
        })?;
    if price > u64::from(own_cr) {
        return Err(WorkerDealRefusalType::InsufficientCredits {
            need: price,
            have: own_cr,
        });
    }
    let fit = |value: u64| u32::try_from(value).map_err(|_| WorkerDealRefusalType::CreditOverflow);
    let paid = match deal {
        WorkerDealType::Buy => price,
        WorkerDealType::Hire => 0,
    };
    Ok(WorkerDealPlan {
        price_cr: fit(price)?,
        own_cr: fit(u64::from(own_cr) - price)?,
        station_cr: fit(u64::from(partner.credits_cr) + paid)?,
        side,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        super::hull_buy::tests::{items, offer},
        *,
    };

    /// A buy pays the hull price to the station and a hire pays one
    /// shift's fee to no one; both take the first free side, and a full
    /// fleet, a short balance or an un-allied station refuse either.
    #[test]
    fn a_buy_pays_the_station_the_hull_and_a_hire_pays_a_shift_fee_to_no_one() {
        let items = items();
        let escort = offer();
        let hull = hull_price_cr(
            &items,
            escort.iter().map(|section| &section.config.base.build),
        );
        assert_eq!(worker_hull_cr(&items, &escort), hull);
        let rule = StationEconomyRule {
            fee_share_per_run: 0.02,
            patrol_shift_seconds: 3_600.0,
            settle_step_seconds: 60.0,
            mine_seconds: 120.0,
            unload_seconds: 30.0,
            worker_cruise_mps: 100.0,
            unkept_target: 20,
            slot_prices_cr: vec![10_000, 15_000, 25_000],
        };
        let fee = worker_hire_fee_cr(&rule, &items, &escort);
        assert_eq!(fee, job_fee_cr(&rule, hull));
        assert!(u64::from(fee) < hull, "a shift costs less than the hull");
        let partner = Some(WorkerDealPartner {
            offers: true,
            allied: true,
            credits_cr: 100,
        });
        for deal in [WorkerDealType::Buy, WorkerDealType::Hire] {
            assert_eq!(
                plan_worker_deal(
                    deal,
                    hull,
                    Some(WorkerDealPartner {
                        offers: true,
                        allied: false,
                        credits_cr: 100,
                    }),
                    &[],
                    10_000
                ),
                Err(WorkerDealRefusalType::NotAllied),
                "an un-allied station offers no workers"
            );
            assert_eq!(
                plan_worker_deal(deal, hull, partner, &FLEET_SIDES, 10_000),
                Err(WorkerDealRefusalType::FleetFull { cap: 2 })
            );
            assert_eq!(
                plan_worker_deal(deal, hull, partner, &[], 1),
                Err(WorkerDealRefusalType::InsufficientCredits {
                    need: hull,
                    have: 1
                })
            );
        }
        let buy = plan_worker_deal(WorkerDealType::Buy, hull, partner, &[Vec3::X], 10_000)
            .expect("one side is free and the balance covers the hull");
        assert_eq!(u64::from(buy.price_cr), hull);
        assert_eq!(buy.own_cr, 10_000 - buy.price_cr);
        assert_eq!(buy.station_cr, 100 + buy.price_cr);
        assert_eq!(buy.side, Vec3::NEG_X);
        let hire = plan_worker_deal(WorkerDealType::Hire, u64::from(fee), partner, &[], 10_000)
            .expect("both sides are free and the balance covers the fee");
        assert_eq!(hire.own_cr, 10_000 - fee);
        assert_eq!(hire.station_cr, 100, "the fee goes to no one");
        assert_eq!(hire.side, Vec3::X);
    }

    /// Slot labels name `FLEET_SIDES` in fill order; any other side panics.
    #[test]
    fn fleet_side_labels_follow_fleet_sides_order() {
        assert_eq!(FLEET_SIDES.map(fleet_side_label), ["STBD", "PORT"]);
        assert!(
            std::panic::catch_unwind(|| fleet_side_label(Vec3::Y)).is_err(),
            "a side outside FLEET_SIDES has no label"
        );
    }
}
