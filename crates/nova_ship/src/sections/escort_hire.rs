//! A station's worker hired into the player's fleet.
//!
//! A living generated station the player does not own offers its own
//! workers (`nova_gameplay::station_fleet`): a worker of the station that
//! stands by it, docked there or flying no order close by
//! ([`StationWorkersOnOffer`]). At a docked living station, in a run that shows Refit,
//! allied with the player ([`WorkerDealPartner::allied`]), while the fleet
//! has a free slot ([`FLEET_SIDES`]), the player may hire it for one
//! shift's job fee ([`worker_hire_fee_cr`]), paid by the player to no one: it
//! keeps its assignment and flies with the player under a [`HireContract`],
//! one shift at a time. No station sells a ship: a hire is the one way a
//! ship joins the fleet.
//!
//! A hire raises a [`FleetJoinRequest`]: the scenario crate makes the worker
//! the player's escort where it stands, following the player, under its own
//! id and name. The player takes control of another fleet ship only by a
//! Switch (`nova_scenario`'s `ShipSwitchRequest`).

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::{GeneratedBodyId, Meters};
use nova_gameplay::prelude::{
    job_fee_cr, DerelictShipMarker, GameItems, GameRecipes, HireContract, NeutralizedMarker,
    OwnedShipMarker, OwnedStationMarker, PlayerFleetMarker, ShipCredits, ShipInventory,
    StationAssignment, StationEconomyRule, StationMarker,
};

use super::{parked_hull::hull_price_cr, prelude::*};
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
        FLEET_SIDES, OFFER_REACH,
    };
}

/// Asks to take the worker `ship` of the station `station` into the fleet
/// of the ship `entity`, on side `side`, hired under `contract`. Raised by
/// a Ships pane Hire after the deal rule moved the credits; the scenario
/// crate observes it.
#[derive(EntityEvent, Clone, Debug)]
pub struct FleetJoinRequest {
    /// The ship root the escort follows.
    pub entity: Entity,
    /// The station root the worker works for.
    pub station: Entity,
    /// The joining ship's root.
    pub ship: Entity,
    /// The fleet slot the escort takes, one of [`FLEET_SIDES`].
    pub side: Vec3,
    /// The hire's first shift.
    pub contract: HireContract,
}

/// How far from its station's root a worker that flies no order may stand
/// and still be offered: a patrol on its loop round the station or a trader
/// waiting beside it, never a worker out on a leg of its run.
pub const OFFER_REACH: Meters = Meters(8_000.0);

/// The workers a station offers for hire.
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
/// ([`hull_price_cr`]). A hire's shift fee is a share of it.
pub fn worker_hull_cr(items: &GameItems, recipes: &GameRecipes, sections: &[DesignSection]) -> u64 {
    hull_price_cr(
        items,
        recipes,
        sections
            .iter()
            .map(|section| section.config.base.id.as_str()),
    )
}

/// The job fee of one hired shift of a worker: [`job_fee_cr`] of its hull
/// price, the fee its own station pays for one run.
pub fn worker_hire_fee_cr(
    rule: &StationEconomyRule,
    items: &GameItems,
    recipes: &GameRecipes,
    sections: &[DesignSection],
) -> u32 {
    job_fee_cr(rule, worker_hull_cr(items, recipes, sections))
}

/// The docked station a hire reads: the partner flies the player's side: an
/// Ally civilization's station.
#[derive(Clone, Copy, Debug)]
pub struct WorkerDealPartner {
    /// The partner is a living station and this run shows Refit.
    pub offers: bool,
    /// The partner's civilization is an Ally of the player.
    pub allied: bool,
}

/// Why a hire changes nothing, in check order.
#[derive(Clone, Debug, PartialEq)]
pub enum WorkerDealRefusalType {
    /// The ship has no docked partner.
    NotDocked,
    /// The partner is not a living station, or this run hides Refit.
    NoRefitSite,
    /// The partner's civilization is not an Ally of the player: only an
    /// allied station offers its workers.
    NotAllied,
    /// Every fleet slot holds an escort.
    FleetFull {
        /// How many escorts the fleet holds at most.
        cap: usize,
    },
    /// The ship's balance does not cover the fee.
    InsufficientCredits {
        /// The fee.
        need: u64,
        /// The ship's balance.
        have: u32,
    },
    /// The fee would not fit in a credit balance.
    CreditOverflow,
}

/// What an allowed hire does: the fee, the balance after, and the fleet slot
/// the escort takes.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkerDealPlan {
    /// One shift's fee, paid to no one.
    pub price_cr: u32,
    /// The ship's balance after the hire.
    pub own_cr: u32,
    /// The fleet slot the escort takes: the first of [`FLEET_SIDES`] no
    /// escort holds.
    pub side: Vec3,
}

/// Plan hiring a worker for one shift's fee `price`
/// ([`worker_hire_fee_cr`]) while docked with `partner`, with escorts
/// already on the sides `held`. `partner` is `None` while the ship is not
/// docked. Checks run in [`WorkerDealRefusalType`] order. A refusal changes
/// nothing.
pub fn plan_worker_deal(
    price: u64,
    partner: Option<WorkerDealPartner>,
    held: &[Vec3],
    own_cr: u32,
) -> Result<WorkerDealPlan, WorkerDealRefusalType> {
    let partner = partner.ok_or(WorkerDealRefusalType::NotDocked)?;
    if !partner.offers {
        return Err(WorkerDealRefusalType::NoRefitSite);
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
    Ok(WorkerDealPlan {
        price_cr: fit(price)?,
        own_cr: fit(u64::from(own_cr) - price)?,
        side,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        super::parked_hull::tests::{items, offer, recipes},
        *,
    };

    /// A hire pays one shift's fee, a share of the hull price, to no one
    /// and takes the first free side; a full fleet, a short balance or an
    /// un-allied station refuses it.
    #[test]
    fn a_hire_pays_a_shift_fee_to_no_one_and_takes_the_first_free_side() {
        let items = items();
        let escort = offer();
        let recipes = recipes();
        let hull = hull_price_cr(
            &items,
            &recipes,
            escort.iter().map(|section| section.config.base.id.as_str()),
        );
        assert_eq!(worker_hull_cr(&items, &recipes, &escort), hull);
        let rule = StationEconomyRule {
            fee_share_per_run: 0.02,
            patrol_shift_seconds: 3_600.0,
            settle_step_seconds: 60.0,
            mine_seconds: 120.0,
            unload_seconds: 30.0,
            worker_cruise_mps: 100.0,
            unkept_target: 20,
            slot_prices_cr: [10_000, 15_000, 25_000],
        };
        let fee = worker_hire_fee_cr(&rule, &items, &recipes, &escort);
        assert_eq!(fee, job_fee_cr(&rule, hull));
        assert!(u64::from(fee) < hull, "a shift costs less than the hull");
        let short = fee - 1;
        let fee = u64::from(fee);
        let partner = Some(WorkerDealPartner {
            offers: true,
            allied: true,
        });
        assert_eq!(
            plan_worker_deal(
                fee,
                Some(WorkerDealPartner {
                    offers: true,
                    allied: false,
                }),
                &[],
                10_000
            ),
            Err(WorkerDealRefusalType::NotAllied),
            "an un-allied station offers no workers"
        );
        assert_eq!(
            plan_worker_deal(fee, partner, &FLEET_SIDES, 10_000),
            Err(WorkerDealRefusalType::FleetFull { cap: 2 })
        );
        assert_eq!(
            plan_worker_deal(fee, partner, &[], short),
            Err(WorkerDealRefusalType::InsufficientCredits {
                need: fee,
                have: short
            })
        );
        let hire = plan_worker_deal(fee, partner, &[Vec3::X], 10_000)
            .expect("one side is free and the balance covers the fee");
        assert_eq!(u64::from(hire.price_cr), fee);
        assert_eq!(u64::from(hire.own_cr), 10_000 - fee);
        assert_eq!(hire.side, Vec3::NEG_X);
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
