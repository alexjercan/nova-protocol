//! A station's worker hired into the player's fleet.
//!
//! A living generated station hires out its own workers
//! (`nova_gameplay::station_fleet`): a worker of the station that stands by
//! it, docked there or flying no order close by, may be hired. A hire at a
//! docked station that offers Refit and is allied with the player
//! ([`EscortHirePartner::allied`]) charges [`escort_price_cr`] and, while
//! the fleet has a free slot ([`FLEET_SIDES`]), raises an
//! [`EscortHireRequest`]: the scenario crate takes the worker off its
//! station's roster and makes it the player's escort where it stands,
//! following the player, under its own id and name.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::{GeneratedBodyId, Meters};
use nova_gameplay::prelude::{
    DerelictShipMarker, GameItems, NeutralizedMarker, OwnedShipMarker, PlayerFleetMarker,
    ShipCredits, ShipInventory, StationAssignment, StationMarker,
};

use super::{hull_buy::hull_price_cr, prelude::*};
use crate::prelude::{AISpaceshipMarker, ShipHelmOrder};

/// The hire factor, the price over every section's recipe at ask, as a
/// fraction (3/2): a hire pays for the crew and the guns on top of the hull.
pub const ESCORT_HIRE_FACTOR: (u64, u64) = (3, 2);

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

/// The offers' terms, the price rule, the plan and the hire request.
pub mod prelude {
    pub use super::{
        escort_price_cr, fleet_side_label, plan_escort_hire, EscortHirePartner, EscortHirePlan,
        EscortHireRefusalType, EscortHireRequest, StationWorkersForHire, ESCORT_HIRE_FACTOR,
        FLEET_SIDES, HIRE_REACH,
    };
}

/// Asks to hire the worker `worker` of the station `station` into the fleet
/// of the ship `entity`, on side `side`. Raised by a Station pane hire after
/// the hire rule moved the credits; the scenario crate observes it.
#[derive(EntityEvent, Clone, Debug)]
pub struct EscortHireRequest {
    /// The hiring ship root, which the escort follows.
    pub entity: Entity,
    /// The station root that hires the worker out.
    pub station: Entity,
    /// The worker's ship root.
    pub worker: Entity,
    /// The fleet slot the escort takes, one of [`FLEET_SIDES`].
    pub side: Vec3,
}

/// How far from its station's root a worker that flies no order may stand
/// and still be hired: a patrol on its loop round the station or a trader
/// waiting beside it, never a worker out on a leg of its run.
pub const HIRE_REACH: Meters = Meters(8_000.0);

/// The workers a station may hire out.
///
/// A worker is for hire at its own station (its [`StationAssignment`]
/// names the station's [`GeneratedBodyId`]) while it is an intact AI ship
/// that is not the player's, carries an empty hold and no credits (what it
/// carries is its station's), and stands by: docked at the station, or
/// flying no order within [`HIRE_REACH`] of it.
#[derive(SystemParam)]
pub struct StationWorkersForHire<'w, 's> {
    stations:
        Query<'w, 's, (&'static GeneratedBodyId, &'static GlobalTransform), With<StationMarker>>,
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

impl StationWorkersForHire<'_, '_> {
    /// The workers `station` may hire out, in id order.
    pub fn of(&self, station: Entity) -> Vec<Entity> {
        let Ok((station_id, station_at)) = self.stations.get(station) else {
            return Vec::new();
        };
        let reach = HIRE_REACH.to_engine();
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

    /// Whether `station` may hire out `worker`.
    pub fn includes(&self, station: Entity, worker: Entity) -> bool {
        self.of(station).contains(&worker)
    }
}

/// An escort's hire price: every section's recipe at ask
/// ([`hull_price_cr`]) times [`ESCORT_HIRE_FACTOR`], rounded down.
pub fn escort_price_cr(items: &GameItems, sections: &[DesignSection]) -> u64 {
    let (numerator, denominator) = ESCORT_HIRE_FACTOR;
    hull_price_cr(
        items,
        sections.iter().map(|section| &section.config.base.build),
    )
    .saturating_mul(numerator)
        / denominator
}

/// The docked station a hire reads: the partner flies the player's side: an
/// Ally civilization's station or one the player owns.
#[derive(Clone, Copy, Debug)]
pub struct EscortHirePartner {
    /// The partner is a living station whose design offers Refit.
    pub offers: bool,
    /// The partner's civilization is an Ally of the player, or the player
    /// owns it outright.
    pub allied: bool,
    /// The partner's credits.
    pub credits_cr: u32,
}

/// Why a hire changes nothing, in check order.
#[derive(Clone, Debug, PartialEq)]
pub enum EscortHireRefusalType {
    /// The ship has no docked partner.
    NotDocked,
    /// The partner is not a living station that offers Refit.
    NoRefitService,
    /// The partner's civilization is not an Ally of the player: only an
    /// allied station hires out its workers.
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
    /// A balance after the hire would not fit in a credit balance.
    CreditOverflow,
}

/// What an allowed hire does: the price, both balances after, and the fleet
/// slot the escort takes.
#[derive(Clone, Debug, PartialEq)]
pub struct EscortHirePlan {
    /// The hire price, see [`escort_price_cr`].
    pub price_cr: u32,
    /// The ship's balance after the hire.
    pub own_cr: u32,
    /// The station's balance after the hire.
    pub station_cr: u32,
    /// The fleet slot the escort takes: the first of [`FLEET_SIDES`] no
    /// escort holds.
    pub side: Vec3,
}

/// Plan hiring an escort at `price` ([`escort_price_cr`]) while docked with
/// `partner`, with escorts already on the sides `held`. `partner` is `None`
/// while the ship is not docked. Checks run in [`EscortHireRefusalType`]
/// order. A refusal changes nothing.
pub fn plan_escort_hire(
    price: u64,
    partner: Option<EscortHirePartner>,
    held: &[Vec3],
    own_cr: u32,
) -> Result<EscortHirePlan, EscortHireRefusalType> {
    let partner = partner.ok_or(EscortHireRefusalType::NotDocked)?;
    if !partner.offers {
        return Err(EscortHireRefusalType::NoRefitService);
    }
    if !partner.allied {
        return Err(EscortHireRefusalType::NotAllied);
    }
    let side = FLEET_SIDES
        .into_iter()
        .find(|side| !held.contains(side))
        .ok_or(EscortHireRefusalType::FleetFull {
            cap: FLEET_SIDES.len(),
        })?;
    if price > u64::from(own_cr) {
        return Err(EscortHireRefusalType::InsufficientCredits {
            need: price,
            have: own_cr,
        });
    }
    let fit = |value: u64| u32::try_from(value).map_err(|_| EscortHireRefusalType::CreditOverflow);
    Ok(EscortHirePlan {
        price_cr: fit(price)?,
        own_cr: fit(u64::from(own_cr) - price)?,
        station_cr: fit(u64::from(partner.credits_cr) + price)?,
        side,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        super::hull_buy::tests::{items, offer},
        *,
    };

    /// A hire pays the recipes at ask times 3/2 and takes the first free
    /// side; a full fleet and a short balance refuse it.
    #[test]
    fn a_hire_pays_half_again_the_hull_and_fills_starboard_then_port() {
        let items = items();
        let escort = offer();
        let recipes = hull_price_cr(
            &items,
            escort.iter().map(|section| &section.config.base.build),
        );
        let price = escort_price_cr(&items, &escort);
        assert_eq!(price, recipes * 3 / 2);
        let partner = Some(EscortHirePartner {
            offers: true,
            allied: true,
            credits_cr: 100,
        });
        assert_eq!(
            plan_escort_hire(
                price,
                Some(EscortHirePartner {
                    offers: true,
                    allied: false,
                    credits_cr: 100,
                }),
                &[],
                10_000
            ),
            Err(EscortHireRefusalType::NotAllied),
            "an un-allied station hires out no escorts"
        );
        let plan = plan_escort_hire(price, partner, &[Vec3::X], 10_000)
            .expect("one side is free and the balance covers the price");
        assert_eq!(u64::from(plan.price_cr), price);
        assert_eq!(plan.own_cr, 10_000 - plan.price_cr);
        assert_eq!(plan.station_cr, 100 + plan.price_cr);
        assert_eq!(plan.side, Vec3::NEG_X);
        assert_eq!(
            plan_escort_hire(price, partner, &FLEET_SIDES, 10_000),
            Err(EscortHireRefusalType::FleetFull { cap: 2 })
        );
        assert_eq!(
            plan_escort_hire(price, partner, &[], 1),
            Err(EscortHireRefusalType::InsufficientCredits {
                need: recipes * 3 / 2,
                have: 1
            })
        );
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
