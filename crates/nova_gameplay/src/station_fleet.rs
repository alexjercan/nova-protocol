//! Station fleets: the ships a living station keeps working for it.
//!
//! The open world plans a roster beside every living station
//! ([`station_roster`]): miners, traders and patrols, more of each as the
//! station's civilization advances. Each worker carries a
//! [`StationAssignment`] on its root: the station it works for and the run it
//! flies. The assignment is planned with the ship, put on the root at spawn,
//! frozen and thawed with it and saved in its record, with the
//! [`WorkerRunProgress`] the live driver keeps beside it (its dwell, shift,
//! retry and trip). The driver derives the rest of where a worker stands on
//! its run from the ship itself, so a frozen or loaded worker picks its run
//! up where its hold and its progress say it is.
//!
//! Only the open world crate writes an assignment. A [`WorkerRunType::Mine`]
//! worker flies to its site, cuts ore into its own hold, flies home, docks and
//! unloads into the station's hold; each unload triggers
//! [`StationDelivered`]. A [`WorkerRunType::Trade`] worker loads the
//! station's surplus ([`TradeKeepType::surplus`]) that a market in reach takes
//! ([`market_demand`], [`trade_load`]), sells it there and brings the
//! credits home; each step triggers [`WorkerTraded`]. A
//! [`WorkerRunType::Patrol`] worker flies its crew's patrol for one shift
//! ([`StationEconomyRule::patrol_shift_seconds`]), then docks home. A
//! [`WorkerRunType::Idle`] worker flies no run and behaves like any other
//! generated ship.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;

#[cfg(doc)]
use crate::market::prelude::StationEconomyRule;
use crate::{
    inventory::prelude::{GameItems, ItemDesignId, ShipInventory},
    market::prelude::{PriceTable, ShipRoleType, TraderMarket},
};

/// Glob-import surface for the station fleet types.
pub mod prelude {
    pub use super::{
        keep_shortfall, market_demand, station_roster, trade_load, HireContract,
        HireContractCommand, HireOrderType, MineOreType, StationAssignment, StationDelivered,
        StationRoster, StationWorkerType, TradeKeepType, WorkerRunProgress, WorkerRunType,
        WorkerTradeType, WorkerTraded,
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
        /// The rock the worker cuts: the nearest rock in reach of its station
        /// that its ore allows. A worker of a station the player owns cuts
        /// the ore its books keep for it, which outlives the run; any other
        /// cuts any ore ([`MineOreType::Nearest`]).
        site: GeneratedBodyId,
    },
    /// Load the station's surplus that a market in reach takes, fly to that
    /// market, dock, sell, fly home, dock, and hand in the credits and what
    /// did not sell, then go again. The market is picked per trip from the
    /// live stations in reach, so no market id is kept: a trip the window
    /// cannot see is a trip not flown.
    Trade,
    /// Fly the crew's patrol loop round the station for one shift, then dock
    /// home, then go again. The generator plans the loop with the ship
    /// (`AIControllerConfig::patrol`); a ship put on the run or moved to
    /// another station flies a loop fitted round its new station.
    Patrol,
    /// No run. A worker of a station the player owns waits docked home for
    /// free; any other behaves like any other generated ship of its role.
    Idle,
}

/// The ore a [`WorkerRunType::Mine`] worker cuts. The player picks it per
/// ship of a station the player owns on the Ships pane; the station's books
/// keep it across every job, so a Mine again cuts the same ore.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum MineOreType {
    /// Any ore: the nearest ore-bearing rock. A worker whose rock is gone
    /// turns Idle.
    Nearest,
    /// Only this ore: the nearest rock that yields it. A worker whose rock
    /// is gone takes the next nearest one of the same ore in reach, and turns
    /// Idle at once when none is left. It never changes ore by itself.
    Ore(ItemDesignId),
}

impl MineOreType {
    /// Whether a rock that yields `ore` fits the choice.
    pub fn allows(&self, ore: &ItemDesignId) -> bool {
        match self {
            Self::Nearest => true,
            Self::Ore(chosen) => chosen == ore,
        }
    }
}

/// The station a worker works for and the run it flies, on the worker's
/// root. Saved in its frozen record, with the [`WorkerRunProgress`] it
/// requires.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(WorkerRunProgress)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StationAssignment {
    /// The station the worker belongs to.
    pub station: GeneratedBodyId,
    /// The run it flies.
    pub run: WorkerRunType,
}

/// Where a live worker stands on its run beyond what the ship itself shows:
/// its dwell, its shift, its retry, its trip and the notes already logged.
/// Times are play seconds (`WorldClock::play_seconds`). Written by the open
/// world's run driver; frozen and saved with the worker's record, so a
/// loaded worker carries on its run on the same play clock. It goes with
/// the [`StationAssignment`] that requires it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct WorkerRunProgress {
    /// When the docked worker finished its business: its dwell counts from
    /// here.
    pub dwell_from: Option<f64>,
    /// It asked to be let go and has not undocked yet.
    pub leaving: bool,
    /// A failed order is not taken again, and a trader with no trip does
    /// not look again, before this.
    pub retry_at: Option<f64>,
    /// The station's full hold is already logged for this stay.
    pub logged_full: bool,
    /// A trader sold at a market this trip: it flies home next.
    pub sold: bool,
    /// A trader's lack of a trip is already logged.
    pub logged_idle: bool,
    /// When a patrol's shift began.
    pub shift_from: Option<f64>,
    /// An owned station's gate that held the worker home is already logged
    /// for this stay.
    pub logged_gate: bool,
}

impl WorkerRunProgress {
    /// Refuse a time that is not finite: no session writes one.
    ///
    /// # Errors
    ///
    /// Names the first time that is not finite.
    pub fn validate(&self) -> Result<(), String> {
        for (name, at) in [
            ("dwell", self.dwell_from),
            ("retry", self.retry_at),
            ("shift", self.shift_from),
        ] {
            if at.is_some_and(|at| !at.is_finite()) {
                return Err(format!("its {name} time is not finite"));
            }
        }
        Ok(())
    }
}

/// The hire of a station worker into the player's fleet, on its root beside
/// the fleet marker. Saved with the fleet escort.
///
/// A hire is one shift at a time. The first shift is paid at the Station
/// pane; when a shift ends with [`HireContract::repeat`] on and the leader's
/// balance covers [`HireContract::fee_cr`], the next is paid and starts.
/// Otherwise the worker leaves the fleet and flies its run again: it keeps
/// its [`StationAssignment`] and its civilization's market for the whole
/// hire. An escort with no contract is the player's own ship.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct HireContract {
    /// The job fee of one shift, paid by the player.
    pub fee_cr: u32,
    /// The play seconds one shift lasts.
    pub shift_seconds: f64,
    /// The play seconds at which the current shift ends.
    pub ends_at: f64,
    /// Another shift is paid and starts when this one ends.
    pub repeat: bool,
}

impl HireContract {
    /// A first shift of `shift_seconds` for `fee_cr` that starts at `now`,
    /// with Repeat off.
    pub fn first_shift(fee_cr: u32, shift_seconds: f64, now: f64) -> Self {
        Self {
            fee_cr,
            shift_seconds,
            ends_at: now + shift_seconds,
            repeat: false,
        }
    }
}

/// What the player orders a hired escort to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HireOrderType {
    /// Turn [`HireContract::repeat`] on or off.
    Repeat(bool),
    /// End the hire now: the worker leaves the fleet. The paid shift is not
    /// paid back.
    Dismiss,
}

/// An order to the hired escort `escort` from the Ships pane.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HireContractCommand {
    /// The escort's ship root.
    pub escort: Entity,
    /// What to do.
    pub order: HireOrderType,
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

/// One step of a trade run, triggered on the worker root.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct WorkerTraded {
    /// The worker root.
    pub worker: Entity,
    /// The station root the step happened at: the worker's own station for
    /// a load or a payment, the market for a sale.
    pub station: Entity,
    /// What moved.
    pub trade: WorkerTradeType,
}

/// What one step of a trade run moved.
#[derive(Clone, Debug, PartialEq)]
pub enum WorkerTradeType {
    /// `count` of `item` left the station's hold for the worker's.
    Loaded {
        /// The item.
        item: ItemDesignId,
        /// How many.
        count: u32,
    },
    /// The market bought `count` of `item` for `price_cr` from the worker's
    /// hold into its own.
    Sold {
        /// The item.
        item: ItemDesignId,
        /// How many.
        count: u32,
        /// What the market paid, into the worker's balance.
        price_cr: u32,
    },
    /// The worker bought `count` of `item` for `price_cr` at a market for
    /// its owned station's KEEP shortfall, paid from the station's balance,
    /// into its own hold.
    Bought {
        /// The item.
        item: ItemDesignId,
        /// How many.
        count: u32,
        /// What the station paid.
        price_cr: u32,
    },
    /// The worker handed its whole balance to its station.
    Paid {
        /// The credits handed in.
        credits_cr: u32,
    },
}

/// What a station's traders trade by: the stock it keeps of each item, and
/// what an item it names nowhere means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TradeKeepType<'a> {
    /// A living station's [`TraderMarket::target`]: an item it names nowhere
    /// is surplus whole, so its traders sell whatever its miners bring.
    Market(&'a BTreeMap<ItemDesignId, u32>),
    /// An owned station's target list: its traders trade only the items on
    /// it. An item off the list is never sold or bought; a target of zero
    /// sells all of it.
    Listed(&'a BTreeMap<ItemDesignId, u32>),
}

impl<'a> TradeKeepType<'a> {
    /// The stock it keeps of each item it names.
    #[must_use]
    pub const fn target(self) -> &'a BTreeMap<ItemDesignId, u32> {
        match self {
            Self::Market(keep) | Self::Listed(keep) => keep,
        }
    }

    /// The station's surplus: what `hold` holds of each item over what the
    /// station keeps of it, in item order. A market's item it names nowhere
    /// is surplus whole; a list's item off the list is none.
    #[must_use]
    pub fn surplus(self, hold: &ShipInventory) -> Vec<(ItemDesignId, u32)> {
        hold.stacks()
            .filter_map(|(item, count)| {
                let keeps = match (self, self.target().get(item)) {
                    (_, Some(keeps)) => *keeps,
                    (Self::Market(_), None) => 0,
                    (Self::Listed(_), None) => return None,
                };
                let over = count.saturating_sub(keeps);
                (over > 0).then(|| (item.clone(), over))
            })
            .collect()
    }
}

/// A station's KEEP shortfall: what `hold` lacks of each item to reach what
/// the station keeps of it (`keep`), in item order. Only an item `keep`
/// names is short, so an owned station's traders buy nothing off its list.
pub fn keep_shortfall(
    hold: &ShipInventory,
    keep: &BTreeMap<ItemDesignId, u32>,
) -> Vec<(ItemDesignId, u32)> {
    keep.iter()
        .filter_map(|(item, keeps)| {
            let short = keeps.saturating_sub(hold.count(item));
            (short > 0).then(|| (item.clone(), short))
        })
        .collect()
}

/// How many of `item` a market that keeps `market.target` and holds `stock`
/// of it buys from a worker: up to `table.scarcity.glut_share` times its
/// target, where its price reaches the glut factor. An item it keeps none of
/// counts the nominal
/// [`StationEconomyRule::unkept_target`](crate::market::prelude::StationEconomyRule::unkept_target)
/// as its target, so a run of goods no market keeps is bounded too.
pub fn market_demand(
    table: &PriceTable,
    market: &TraderMarket,
    item: &ItemDesignId,
    stock: u32,
) -> u32 {
    let target = market
        .target
        .get(item)
        .copied()
        .filter(|target| *target > 0)
        .unwrap_or(table.stations.unkept_target);
    let ceiling = (f64::from(target) * f64::from(table.scarcity.glut_share)).floor();
    // The lint holds the glut share finite, so the ceiling is a count.
    (ceiling.min(f64::from(u32::MAX)) as u32).saturating_sub(stock)
}

/// What one trade trip loads: each item of the home station's surplus
/// ([`TradeKeepType::surplus`] of `home_hold` by `home`, what it keeps) that the
/// market (`market_hold` by `market`) takes ([`market_demand`]), the lesser
/// of the two, in item order while the worker's `room_g` lasts. Empty when
/// the market takes none of it.
pub fn trade_load(
    items: &GameItems,
    table: &PriceTable,
    (home_hold, home): (&ShipInventory, TradeKeepType<'_>),
    (market_hold, market): (&ShipInventory, &TraderMarket),
    mut room_g: u32,
) -> Vec<(ItemDesignId, u32)> {
    let mut load = Vec::new();
    for (item, surplus) in home.surplus(home_hold) {
        let demand = market_demand(table, market, &item, market_hold.count(&item));
        let fits = room_g / items.design(&item).mass_g.max(1);
        let count = surplus.min(demand).min(fits);
        if count == 0 {
            continue;
        }
        room_g -= count * items.design(&item).mass_g;
        load.push((item, count));
    }
    load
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
