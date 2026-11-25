//! Station fleets: the ships a living station keeps working for it.
//!
//! The open world plans a roster beside every living station
//! ([`station_roster`]): miners, traders and patrols, more of each as the
//! station's civilization advances. Each worker carries a
//! [`StationAssignment`] on its root: the station it works for and the run it
//! flies. The assignment is planned with the ship, put on the root at spawn,
//! frozen and thawed with it and saved in its record. Nothing else is saved:
//! the live driver derives where a worker stands on its run from the ship
//! itself, so a frozen or loaded worker picks its run up where its hold says
//! it is.
//!
//! Only the open world crate writes an assignment. A [`WorkerRunType::Mine`]
//! worker flies to its site, cuts ore into its own hold, flies home, docks and
//! unloads into the station's hold; each unload triggers
//! [`StationDelivered`]. A [`WorkerRunType::Idle`] worker flies no run and
//! behaves like any other generated ship.

use bevy::prelude::*;
use nova_events::prelude::{GeneratedBodyId, Meters};

use crate::{inventory::prelude::ItemDesignId, market::prelude::ShipRoleType};

/// Glob-import surface for the station fleet types.
pub mod prelude {
    pub use super::{
        station_roster, StationAssignment, StationDelivered, StationRoster, StationWorkerType,
        WorkerRunType,
    };
}

/// What one worker of a station's roster is for. The roster plans its hull by
/// it, and the run it starts with follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum StationWorkerType {
    /// Cuts ore at a rock near the station and brings it home.
    Miner,
    /// Carries goods to and from other markets.
    Trader,
    /// Flies guard around the station.
    Patrol,
}

impl StationWorkerType {
    /// Every worker type, in roster order.
    pub const ALL: [Self; 3] = [Self::Miner, Self::Trader, Self::Patrol];

    /// The role a hull of this worker type is laid out for. A miner's hull
    /// also carries mining beams.
    pub const fn role(self) -> ShipRoleType {
        match self {
            Self::Miner => ShipRoleType::Industrial,
            Self::Trader => ShipRoleType::Civilian,
            Self::Patrol => ShipRoleType::Armored,
        }
    }

    /// A lowercase word for logs and ids.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Miner => "miner",
            Self::Trader => "trader",
            Self::Patrol => "patrol",
        }
    }
}

/// How many workers of each type a station keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StationRoster {
    /// Miners.
    pub miners: u32,
    /// Traders.
    pub traders: u32,
    /// Patrols.
    pub patrols: u32,
}

impl StationRoster {
    /// How many workers of `worker` type the roster holds.
    pub const fn count(self, worker: StationWorkerType) -> u32 {
        match worker {
            StationWorkerType::Miner => self.miners,
            StationWorkerType::Trader => self.traders,
            StationWorkerType::Patrol => self.patrols,
        }
    }

    /// Every worker of the roster, miners first, then traders, then patrols.
    pub fn workers(self) -> impl Iterator<Item = StationWorkerType> {
        StationWorkerType::ALL
            .into_iter()
            .flat_map(move |worker| std::iter::repeat_n(worker, self.count(worker) as usize))
    }

    /// How many workers the roster holds in all.
    pub const fn total(self) -> u32 {
        self.miners + self.traders + self.patrols
    }
}

/// The roster a living station of a civilization at `advancement` keeps:
/// `1 + floor(3a)` miners, `1 + floor(2a)` traders and `1 + floor(2a)`
/// patrols, with `a` clamped into `[0, 1]`. Three workers on the first ring,
/// six at `a = 0.5` and ten at `a = 1`.
pub fn station_roster(advancement: f32) -> StationRoster {
    let advancement = advancement.clamp(0.0, 1.0);
    let steps = |per: f32| 1 + (per * advancement).floor() as u32;
    StationRoster {
        miners: steps(3.0),
        traders: steps(2.0),
        patrols: steps(2.0),
    }
}

/// The run a station worker flies.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum WorkerRunType {
    /// Cut ore at the rock `site` until the hold is full, fly home, dock and
    /// unload into the station's hold, then go again.
    Mine {
        /// The rock the worker cuts.
        site: GeneratedBodyId,
    },
    /// Carry goods between the station and `market`. Planned by no roster
    /// yet: the trade run is not flown.
    Trade {
        /// The market the worker trades with.
        market: GeneratedBodyId,
    },
    /// Fly guard `radius` around `around`. Planned by no roster yet: the
    /// patrol run is not flown.
    Patrol {
        /// The body the worker guards.
        around: GeneratedBodyId,
        /// How far from it the worker flies.
        radius: Meters,
    },
    /// No run: the worker behaves like any other generated ship of its role.
    Idle,
}

/// The station a worker works for and the run it flies, on the worker's
/// root. Saved in its frozen record.
#[derive(Component, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StationAssignment {
    /// The station the worker belongs to.
    pub station: GeneratedBodyId,
    /// The run it flies.
    pub run: WorkerRunType,
}

/// A worker unloaded `count` of `item` into its station's hold.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct StationDelivered {
    /// The station root that took the goods.
    pub station: Entity,
    /// The worker root that brought them.
    pub worker: Entity,
    /// What it unloaded.
    pub item: ItemDesignId,
    /// How many.
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_station_keeps_three_workers_on_the_first_ring_six_at_half_and_ten_at_full() {
        for advancement in [0.0, 0.1, 0.3] {
            assert_eq!(
                station_roster(advancement),
                StationRoster {
                    miners: 1,
                    traders: 1,
                    patrols: 1
                },
                "{advancement}"
            );
        }
        let half = station_roster(0.5);
        assert_eq!((half.miners, half.traders, half.patrols), (2, 2, 2));
        assert_eq!(half.total(), 6);
        let full = station_roster(1.0);
        assert_eq!((full.miners, full.traders, full.patrols), (4, 3, 3));
        assert_eq!(full.total(), 10);
        assert_eq!(station_roster(7.0), full, "advancement clamps to 1");
    }

    #[test]
    fn a_roster_lists_its_miners_first_then_traders_then_patrols() {
        let workers: Vec<StationWorkerType> = station_roster(0.5).workers().collect();
        assert_eq!(
            workers,
            [
                StationWorkerType::Miner,
                StationWorkerType::Miner,
                StationWorkerType::Trader,
                StationWorkerType::Trader,
                StationWorkerType::Patrol,
                StationWorkerType::Patrol,
            ]
        );
    }
}
