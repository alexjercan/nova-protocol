//! Built-in PRICE TABLE content: the factors a generated trader prices by.
//!
//! `content gen` serializes this builder into
//! `assets/base/market/base.content.ron`. A generated trader asks and bids
//! `reference x scarcity x cluster x civilization`, clamped
//! (`nova_gameplay::market::price`). A factor of 1 leaves the reference price.

use nova_gameplay::prelude::{
    ClusterPriceRule, ClusterType, ItemCategoryType, JobOfferRule, PriceClamp, PriceFactor,
    PriceTable, RestockRule, RolePriceRule, ScarcityRule, ShipRoleType, StationEconomyRule,
};

/// The lowest total factor: no trader sells below a quarter of reference.
const CLAMP_MIN: f32 = 0.25;
/// The highest total factor: no trader asks above three times reference.
const CLAMP_MAX: f32 = 3.0;

/// The scarcity factor at an empty hold: the trader asks more and pays more
/// for what it has run out of.
const STARVED: PriceFactor = PriceFactor {
    ask: 1.5,
    bid: 1.25,
};
/// The scarcity factor at [`GLUT_SHARE`] times the target: a full hold sells
/// cheap and buys cheaper.
const GLUT: PriceFactor = PriceFactor { ask: 0.9, bid: 0.6 };
/// The stock share of the target at which the glut factor applies in full.
const GLUT_SHARE: f32 = 3.0;
/// The scarcity factor of an item the trader does not keep: it pays a little
/// under reference for something it only resells.
const UNKEPT: PriceFactor = PriceFactor { ask: 1.0, bid: 0.9 };

/// The play seconds a trader's stock takes to return to its target from
/// none: thirty minutes. A cell crossing at cruise takes a few minutes, so
/// a station the player sold out is noticeably back after a round trip to
/// the next cluster, and whole again within one session; a reload alone
/// restocks nothing, since the clock stands still while paused.
const RESTOCK_RECOVERY_SECONDS: f32 = 1_800.0;
/// The play seconds an unheld non-escort offer stands: twenty minutes,
/// below the restock recovery. A held job never expires.
const JOB_OFFER_SECONDS: f32 = 1_200.0;
/// The play seconds an unheld escort offer stands: an hour to refit a weapon
/// and accept before its posting retires. Acceptance pins the slot.
const JOB_ESCORT_OFFER_SECONDS: f32 = 3_600.0;
/// The play seconds one patrol shift of a station worker lasts: an hour, the
/// owned-stations design's provisional shift.
const PATROL_SHIFT_SECONDS: f32 = 3_600.0;
/// The share of a worker's hull price one run costs an owned station: 2 %,
/// the owned-stations design's provisional fee (120 cr a run for a 6,000 cr
/// miner).
const FEE_SHARE_PER_RUN: f32 = 0.02;
/// The play seconds of one ledger settle step: a minute.
const SETTLE_STEP_SECONDS: f32 = 60.0;
/// The play seconds a frozen station's miner cuts one load: 25 minutes, so
/// a load and its two legs make about two runs an hour, the design's
/// provisional rate.
const MINE_SECONDS: f32 = 1_500.0;
/// The play seconds a frozen station's worker stays docked between runs.
const UNLOAD_SECONDS: f32 = 60.0;
/// The speed a frozen station's worker flies its legs at: the hauler's
/// cruise.
const WORKER_CRUISE_MPS: f32 = 100.0;
/// The nominal target of an item a trader keeps none of. A market prices it
/// at the unkept factor up to 50 units, gluts past it and buys at most
/// [`GLUT_SHARE`] times it, so a trade run of ore no market keeps is
/// bounded like any other.
const UNKEPT_TARGET: u32 = 50;
/// The price of each production slot an owned station buys past its first:
/// slots two, three and four. Each slot past the list adds the last step,
/// 10,000 cr.
const SLOT_PRICES_CR: [u32; 3] = [10_000, 15_000, 25_000];

/// Raw material in an asteroid-rich cluster: ore is everywhere.
const ASTEROID_RICH_RAW: f32 = 0.6;
/// Raw material in a rock-only cluster: stone is common, metal less so.
const ROCK_ONLY_RAW: f32 = 0.8;
/// Raw material in a planet-heavy cluster: few rocks to mine.
const PLANET_HEAVY_RAW: f32 = 1.5;
/// Parts in a derelict field: wrecks give them up.
const DERELICT_PARTS: f32 = 0.7;
/// Repair stock in a derelict field: wrecks give plate up too.
const DERELICT_REPAIR: f32 = 0.85;

/// Raw material at an industrial civilization: it mines its own.
const INDUSTRIAL_RAW: f32 = 0.8;
/// Food at a civilian civilization: crews and passengers eat it.
const CIVILIAN_FOOD: f32 = 1.25;
/// Parts at a scavenger civilization: it salvages its own.
const SCAVENGER_PARTS: f32 = 0.8;
/// Contraband at a scavenger civilization: its crews bring it in.
const SCAVENGER_CONTRABAND: f32 = 0.8;
/// Ammunition at an armored civilization: it fires what it buys.
const ARMORED_AMMO: f32 = 1.25;
/// Repair stock at an armored civilization: it patches what it fights with.
const ARMORED_REPAIR: f32 = 1.15;

/// The base game's price table.
pub(crate) fn price_table() -> PriceTable {
    PriceTable {
        clamp: PriceClamp {
            min: CLAMP_MIN,
            max: CLAMP_MAX,
        },
        scarcity: ScarcityRule {
            starved: STARVED,
            glut: GLUT,
            glut_share: GLUT_SHARE,
            unkept: UNKEPT,
        },
        restock: RestockRule {
            recovery_seconds: RESTOCK_RECOVERY_SECONDS,
        },
        jobs: JobOfferRule {
            offer_seconds: JOB_OFFER_SECONDS,
            escort_offer_seconds: JOB_ESCORT_OFFER_SECONDS,
        },
        stations: StationEconomyRule {
            fee_share_per_run: FEE_SHARE_PER_RUN,
            patrol_shift_seconds: PATROL_SHIFT_SECONDS,
            settle_step_seconds: SETTLE_STEP_SECONDS,
            mine_seconds: MINE_SECONDS,
            unload_seconds: UNLOAD_SECONDS,
            worker_cruise_mps: WORKER_CRUISE_MPS,
            unkept_target: UNKEPT_TARGET,
            slot_prices_cr: SLOT_PRICES_CR.to_vec(),
        },
        clusters: vec![
            cluster(
                ClusterType::AsteroidRich,
                ItemCategoryType::Raw,
                ASTEROID_RICH_RAW,
            ),
            cluster(ClusterType::RockOnly, ItemCategoryType::Raw, ROCK_ONLY_RAW),
            cluster(
                ClusterType::PlanetHeavy,
                ItemCategoryType::Raw,
                PLANET_HEAVY_RAW,
            ),
            cluster(
                ClusterType::DerelictField,
                ItemCategoryType::Parts,
                DERELICT_PARTS,
            ),
            cluster(
                ClusterType::DerelictField,
                ItemCategoryType::Repair,
                DERELICT_REPAIR,
            ),
        ],
        roles: vec![
            role(
                ShipRoleType::Industrial,
                ItemCategoryType::Raw,
                INDUSTRIAL_RAW,
            ),
            role(
                ShipRoleType::Civilian,
                ItemCategoryType::Food,
                CIVILIAN_FOOD,
            ),
            role(
                ShipRoleType::Scavenger,
                ItemCategoryType::Parts,
                SCAVENGER_PARTS,
            ),
            role(
                ShipRoleType::Scavenger,
                ItemCategoryType::Contraband,
                SCAVENGER_CONTRABAND,
            ),
            role(ShipRoleType::Armored, ItemCategoryType::Ammo, ARMORED_AMMO),
            role(
                ShipRoleType::Armored,
                ItemCategoryType::Repair,
                ARMORED_REPAIR,
            ),
        ],
    }
}

/// A demand rule that moves ask and bid by one factor, so it keeps the spread.
fn cluster(cluster: ClusterType, category: ItemCategoryType, factor: f32) -> ClusterPriceRule {
    ClusterPriceRule {
        cluster,
        category,
        factor: PriceFactor {
            ask: factor,
            bid: factor,
        },
    }
}

/// A civilization demand rule that moves ask and bid by one factor.
fn role(role: ShipRoleType, category: ItemCategoryType, factor: f32) -> RolePriceRule {
    RolePriceRule {
        role,
        category,
        factor: PriceFactor {
            ask: factor,
            bid: factor,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use nova_gameplay::prelude::{
        price, price_table_faults, CivilizationId, GameItems, ItemRoleType, TraderMarket,
    };

    use super::*;
    use crate::base_content::items::item_catalog;

    /// A trader of an all-industrial civilization in `cluster` that keeps no ore.
    fn ore_buyer(cluster: ClusterType) -> TraderMarket {
        TraderMarket {
            cluster,
            civilization: CivilizationId {
                world_seed: 1,
                node: [0, 0, 0],
            },
            role_preference: [0.0, 1.0, 0.0, 0.0],
            target: BTreeMap::new(),
            profile: None,
        }
    }

    #[test]
    fn base_price_table_has_no_faults() {
        assert_eq!(price_table_faults(&price_table()), Vec::<String>::new());
    }

    #[test]
    fn base_iron_ore_sells_cheaper_in_an_asteroid_rich_cluster_than_a_planet_heavy_one() {
        let table = price_table();
        let items = GameItems::new(item_catalog());
        let ore = items.role(ItemRoleType::IronOre);
        let rich =
            price(&table, ore, &ore_buyer(ClusterType::AsteroidRich), 0).expect("ore is traded");
        let heavy =
            price(&table, ore, &ore_buyer(ClusterType::PlanetHeavy), 0).expect("ore is traded");
        // Iron ore is 16/12 at reference; unkept bids 0.9, industrial raw 0.8.
        assert_eq!((rich.price.ask_cr, rich.price.bid_cr), (8, 5));
        assert_eq!((heavy.price.ask_cr, heavy.price.bid_cr), (19, 13));
        assert!(rich.price.bid_cr < heavy.price.bid_cr);
    }
}
