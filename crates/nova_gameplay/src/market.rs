//! Live scarcity quotes and in-engine economy rules. Authored traders without
//! a market still deal at their reference price.

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::{
    chart::prelude::ClusterType,
    civilization::prelude::{
        CivilizationId, CivilizationRelations, RelationType, ENEMY_DECAY_SECONDS,
        PROVOKED_WINDOW_SECONDS,
    },
    inventory::prelude::{
        plan_item_trade, GameItems, ItemDesign, ItemDesignId, ItemTradeType, ShipInventory,
        TradePriceType,
    },
    station_visits::prelude::VisitTradeLine,
};

/// Glob-import surface: `use nova_gameplay::market::prelude::*`.
pub mod prelude {
    pub use super::{
        apply_market_orders, apply_visit_trades, delta_percent, job_fee_cr, market_summary, price,
        price_with_anchor, quote_bulk_buy_cr, quote_bulk_sell_cr, refusal, restock_gap,
        restocked_count, restocked_credits, unkept_drift_count, AuthoredStationMarket,
        GamePricingConsts, ItemPrice, JobOfferRule, MarketLead, MarketOrder, MarketSummary,
        PriceQuote, Refusal, RestockGap, RestockRule, ShipRoleType, StationEconomyRule,
        StationPriceMultiplier, TraderMarket, JOB_OFFERS, MARKET_LEADS,
        MARKET_STOCK_LIMIT_MULTIPLE, RESTOCK, STATION_ECONOMY, UNKEPT_TARGET,
    };
}

/// The four closed ship roles a civilization fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ShipRoleType {
    /// Unarmed traffic.
    Civilian,
    /// Unarmed miners with cargo intake.
    Industrial,
    /// Rough, low-tier fighting ships.
    Scavenger,
    /// Equipped fighting ships.
    Armored,
}

impl ShipRoleType {
    /// How many weapon slots a hull of this role fills at `advancement`,
    /// each a centred weapon or a mirrored pair: none on an unarmed role,
    /// one to four on a scavenger, one to nine on an armored hull, whose
    /// slots grow with its length to full advancement. The hull generator
    /// mounts by it and an escort's threat counts by it.
    pub fn weapon_slots(self, advancement: f32) -> u32 {
        let advancement = advancement.clamp(0.0, 1.0);
        match self {
            Self::Civilian | Self::Industrial => 0,
            Self::Scavenger => 1 + (advancement * 3.0).round() as u32,
            Self::Armored => 1 + (advancement * 8.0).round() as u32,
        }
    }

    /// Every role, in the order a role array holds them.
    pub const ALL: [Self; 4] = [
        Self::Civilian,
        Self::Industrial,
        Self::Scavenger,
        Self::Armored,
    ];

    /// What a readout or a legend calls the role.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Civilian => "civilian",
            Self::Industrial => "industrial",
            Self::Scavenger => "scavenger",
            Self::Armored => "armored",
        }
    }
}

/// How fast a thawed trader's stock drifts back to its target.
///
/// A trader's stock does not change while its cell stands frozen; on the
/// thaw the play time it stood frozen is spent at once: each targeted item
/// moves toward its target by `target * elapsed / recovery_seconds` units,
/// never past it, see [`restocked_count`].
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RestockRule {
    /// The play seconds an item takes to return to its target from none.
    /// Finite, above zero.
    pub recovery_seconds: f32,
}

/// How long a station's job offer stands before the slot posts a new one.
///
/// An offer the player does not hold expires after the window for its kind,
/// measured from its posting stamp (`nova_gameplay::jobs::SlotPosting`);
/// a held job never expires.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct JobOfferRule {
    /// The play seconds an unheld non-escort offer stands. Finite, above zero.
    pub offer_seconds: f32,
    /// The play seconds an unheld escort offer stands. Finite, above zero.
    pub escort_offer_seconds: f32,
}

/// The rules a living station's workers run by (`crate::station_fleet`)
/// and an owned station's ledger settles by (`nova_world_base`). Every
/// field is required.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StationEconomyRule {
    /// The share of a worker's hull price one run of an owned station's
    /// worker costs its station: the job fee, paid from the station's
    /// balance when the run starts ([`job_fee_cr`]). Finite, above zero, at
    /// most one.
    pub fee_share_per_run: f32,
    /// The play seconds one patrol shift lasts: a patrol worker flies its
    /// patrol that long, then docks home. Finite, above zero.
    pub patrol_shift_seconds: f32,
    /// The play seconds of one ledger settle step: production and the runs
    /// of a frozen owned station's workers advance by whole steps. Finite,
    /// above zero.
    pub settle_step_seconds: f32,
    /// The play seconds a frozen station's miner spends cutting one load at
    /// its rock. Finite, above zero.
    pub mine_seconds: f32,
    /// The play seconds a frozen station's worker spends docked between
    /// runs, unloading and loading. Finite, above zero.
    pub unload_seconds: f32,
    /// The speed a frozen station's worker is taken to fly its legs at, in
    /// metres per second. Finite, above zero.
    pub worker_cruise_mps: f32,
    /// The nominal target for stock drift on items a trader does not keep.
    pub unkept_target: u32,
    /// The price of each production slot an owned station buys past its
    /// first, in order: the second slot costs the first entry. A station
    /// buys any number of slots: past the list, each slot costs the last
    /// entry plus the list's last step once more per slot. At least two
    /// entries, each above zero, none under the one before, and the last
    /// above the one before it, so every slot costs more than the one
    /// before.
    pub slot_prices_cr: [u32; 3],
}

impl StationEconomyRule {
    /// The price of the next slot of a station that runs `slots`: the
    /// listed price, or past the list the last price plus the last step
    /// once per slot past it. `None` when the price does not fit in a `u32`
    /// of credits, or for a station with no slot: a ledger opens with one.
    pub fn next_slot_price_cr(&self, slots: usize) -> Option<u32> {
        let bought = slots.checked_sub(1)?;
        if let Some(price) = self.slot_prices_cr.get(bought) {
            return Some(*price);
        }
        let [_, before, last] = self.slot_prices_cr;
        let step = u128::from(last.checked_sub(before)?);
        let past = u128::try_from(bought - self.slot_prices_cr.len() + 1).ok()?;
        let price = past.checked_mul(step)?.checked_add(u128::from(last))?;
        u32::try_from(price).ok()
    }
}

/// Scarcity baseline for an item a trader does not keep.
pub const UNKEPT_TARGET: u32 = 50;
/// Maximum stock accepted by a worker trade, as a multiple of the target.
pub const MARKET_STOCK_LIMIT_MULTIPLE: u32 = 3;
/// Stock recovery after a trader thaws.
pub const RESTOCK: RestockRule = RestockRule {
    recovery_seconds: 1800.0,
};
/// Play-time job offer windows.
pub const JOB_OFFERS: JobOfferRule = JobOfferRule {
    offer_seconds: 1200.0,
    escort_offer_seconds: 3600.0,
};
/// Rules for live station workers and frozen station ledgers.
pub const STATION_ECONOMY: StationEconomyRule = StationEconomyRule {
    fee_share_per_run: 0.02,
    patrol_shift_seconds: 3600.0,
    settle_step_seconds: 60.0,
    mine_seconds: 1500.0,
    unload_seconds: 60.0,
    worker_cruise_mps: 100.0,
    unkept_target: UNKEPT_TARGET,
    slot_prices_cr: [10_000, 15_000, 25_000],
};

impl Default for RestockRule {
    fn default() -> Self {
        RESTOCK
    }
}

impl Default for JobOfferRule {
    fn default() -> Self {
        JOB_OFFERS
    }
}

impl Default for StationEconomyRule {
    fn default() -> Self {
        STATION_ECONOMY
    }
}

/// The `.nova` pricing constants published by the content merge.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GamePricingConsts(pub nova_lang::ast::PricingConsts);

/// Live scarcity targets of a `.nova` station, with no generated affiliation.
#[derive(Component, Clone, Debug, Reflect)]
pub struct AuthoredStationMarket(pub BTreeMap<ItemDesignId, u32>);

/// What a generated trader prices by: where it trades, who it trades for,
/// and the stock it keeps.
///
/// The open-world generator puts it on a living station and an intact ship
/// root; the frozen record carries it, so it crosses a retire, a thaw and a
/// Load with the body.
#[derive(Component, Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct TraderMarket {
    /// The type of the cluster the trader was generated in.
    pub cluster: ClusterType,
    /// The civilization the trader belongs to: the one the player offends
    /// by neutralizing this hull.
    pub civilization: CivilizationId,
    /// Its civilization's preference for each role, in
    /// [`ShipRoleType::ALL`] order. Each at least zero, their sum above
    /// zero.
    pub role_preference: [f32; 4],
    /// The stock it keeps: what it spawned holding. An item it names
    /// nowhere is one it keeps none of.
    pub target: BTreeMap<ItemDesignId, u32>,
}

impl TraderMarket {
    /// Refuse a market no generation writes: a role preference that is not
    /// finite or is negative, or preferences that sum to zero, which price
    /// nothing.
    pub fn validate(&self) -> Result<(), String> {
        let preference = self.role_preference;
        if preference
            .iter()
            .all(|share| share.is_finite() && *share >= 0.0)
            && preference.iter().sum::<f32>() > 0.0
        {
            Ok(())
        } else {
            Err(format!(
                "role preferences {preference:?}; each finite and at least 0, summing above 0"
            ))
        }
    }

    /// The role with the highest preference, the first in
    /// [`ShipRoleType::ALL`] order on a tie.
    pub fn leading_role(&self) -> ShipRoleType {
        let mut leading = 0;
        for (index, preference) in self.role_preference.iter().enumerate() {
            if *preference > self.role_preference[leading] {
                leading = index;
            }
        }
        ShipRoleType::ALL[leading]
    }
}

/// A scenario's multiplier on the prices a station offers the player.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "f32", into = "f32"))]
pub struct StationPriceMultiplier(f32);

impl StationPriceMultiplier {
    /// The station uses its normal prices.
    pub const NORMAL: Self = Self(1.0);

    /// Whether a save can omit this value.
    pub fn is_normal(&self) -> bool {
        *self == Self::NORMAL
    }

    /// Apply the multiplier to both per-unit prices and round to whole credits.
    /// Prices beyond the credit range saturate before the affordability check.
    pub fn apply(self, price: ItemPrice) -> ItemPrice {
        let scale = |credits| (f64::from(credits) * f64::from(self.0)).round() as u32;
        ItemPrice {
            ask_cr: scale(price.ask_cr),
            bid_cr: scale(price.bid_cr),
        }
    }
}

impl Default for StationPriceMultiplier {
    fn default() -> Self {
        Self::NORMAL
    }
}

impl TryFrom<f32> for StationPriceMultiplier {
    type Error = &'static str;

    fn try_from(multiplier: f32) -> Result<Self, Self::Error> {
        if multiplier.is_finite() && multiplier >= 0.0 {
            Ok(Self(multiplier))
        } else {
            Err("price multiplier must be finite and at least 0")
        }
    }
}

impl From<StationPriceMultiplier> for f32 {
    fn from(multiplier: StationPriceMultiplier) -> Self {
        multiplier.0
    }
}

/// Credits paid or earned per item traded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub struct ItemPrice {
    /// Credits a buyer pays per unit.
    pub ask_cr: u32,
    /// Credits a seller earns per unit. At most `ask_cr`.
    pub bid_cr: u32,
}

impl ItemPrice {
    /// Credits paid to buy `count` units at this ask.
    pub fn buy_cr(self, count: u32) -> u64 {
        u64::from(count) * u64::from(self.ask_cr)
    }

    /// Credits earned by selling `count` units at this bid.
    pub fn sell_cr(self, count: u32) -> u64 {
        u64::from(count) * u64::from(self.bid_cr)
    }
}

impl ItemDesign {
    /// The equilibrium quote under the default pricing rules.
    pub fn reference_price(&self) -> ItemPrice {
        PriceQuote::reference(&GamePricingConsts::default(), self).price
    }
}

/// A trader's per-unit price and the scarcity multiplier applied to its anchor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PriceQuote {
    /// The price a trade pays.
    pub price: ItemPrice,
    /// The bounded scarcity multiplier before spread and rounding.
    pub multiplier: f64,
}

impl PriceQuote {
    /// The price for a trader without a market.
    pub fn reference(pricing: &GamePricingConsts, design: &ItemDesign) -> Self {
        price_with_anchor(pricing, u64::from(design.target_price_cr), 1, 1)
    }
}

/// Quote an item's per-unit price at the trader's live stock.
pub fn price(
    pricing: &GamePricingConsts,
    design: &ItemDesign,
    targets: &BTreeMap<ItemDesignId, u32>,
    stock: u32,
) -> PriceQuote {
    let target = targets.get(&design.id).copied().unwrap_or(0);
    price_with_anchor(pricing, u64::from(design.target_price_cr), stock, target)
}

/// Quote one unit from its equilibrium anchor. Zero target uses the unkept baseline.
pub fn price_with_anchor(
    pricing: &GamePricingConsts,
    anchor_cr: u64,
    stock: u32,
    target: u32,
) -> PriceQuote {
    let target_eff = f64::from(if target == 0 { UNKEPT_TARGET } else { target });
    let quote = nova_lang::compile::quote_price_with_consts(
        anchor_cr,
        f64::from(stock),
        target_eff,
        &pricing.0,
    );
    let ask_cr = quote.ask_cr.min(u64::from(u32::MAX)) as u32;
    let bid_cr = quote.bid_cr.min(u64::from(ask_cr)) as u32;
    PriceQuote {
        price: ItemPrice { ask_cr, bid_cr },
        multiplier: quote.multiplier,
    }
}

/// Cost of buying up to `count` units at successive stock levels.
pub fn quote_bulk_buy_cr(
    pricing: &GamePricingConsts,
    design: &ItemDesign,
    targets: &BTreeMap<ItemDesignId, u32>,
    stock: u32,
    count: u32,
    multiplier: StationPriceMultiplier,
) -> u64 {
    if multiplier.0 == 0.0 {
        return 0;
    }
    (0..count.min(stock))
        .map(|offset| {
            u64::from(
                multiplier
                    .apply(price(pricing, design, targets, stock - offset - 1).price)
                    .ask_cr,
            )
        })
        .sum()
}

/// Proceeds of selling up to `count` units at successive stock levels.
///
/// A bid moves one way with stock and stops at the multiplier's bound, so
/// from the first unit that earns what the last one does, every unit earns
/// the same. `count` is what a player typed: up to 4 billion, whatever the
/// hold carries.
pub fn quote_bulk_sell_cr(
    pricing: &GamePricingConsts,
    design: &ItemDesign,
    targets: &BTreeMap<ItemDesignId, u32>,
    stock: u32,
    count: u32,
    multiplier: StationPriceMultiplier,
) -> u64 {
    let bid_cr = |offset| {
        u64::from(
            multiplier
                .apply(price(pricing, design, targets, stock + offset).price)
                .bid_cr,
        )
    };
    let count = count.min(u32::MAX - stock);
    let Some(last) = count.checked_sub(1) else {
        return 0;
    };
    let last_cr = bid_cr(last);
    let mut total_cr = 0;
    for offset in 0..count {
        let unit_cr = bid_cr(offset);
        if unit_cr == last_cr {
            return total_cr + u64::from(count - offset) * last_cr;
        }
        total_cr += unit_cr;
    }
    total_cr
}

/// A live trade request from one hold to another.
pub struct MarketOrder {
    /// Item to move.
    pub item: ItemDesignId,
    /// Direction from the visitor's side.
    pub side: ItemTradeType,
    /// Maximum units to move.
    pub quantity: u32,
}

/// Trades between visitor and station without moving either stock past its target.
#[expect(
    clippy::too_many_arguments,
    reason = "both holds, balances, and market terms change together"
)]
pub fn apply_visit_trades(
    items: &GameItems,
    pricing: &GamePricingConsts,
    station: &TraderMarket,
    ship: &TraderMarket,
    lawful: bool,
    ship_hold: &mut ShipInventory,
    ship_cr: &mut u32,
    station_hold: &mut ShipInventory,
    station_cr: &mut u32,
) -> Vec<VisitTradeLine> {
    let keys = station
        .target
        .keys()
        .chain(ship.target.keys())
        .collect::<std::collections::BTreeSet<_>>();
    let orders = keys
        .into_iter()
        .filter_map(|item| {
            let station_target = station.target.get(item).copied().unwrap_or(0);
            let ship_target = ship.target.get(item).copied().unwrap_or(0);
            let q = station_hold.count(item);
            let held = ship_hold.count(item);
            let (side, quantity) = if q < station_target {
                (
                    ItemTradeType::Sell,
                    (station_target - q).min(held.saturating_sub(ship_target)),
                )
            } else {
                (
                    ItemTradeType::Buy,
                    (q - station_target).min(ship_target.saturating_sub(held)),
                )
            };
            (quantity > 0).then(|| MarketOrder {
                item: item.clone(),
                side,
                quantity,
            })
        })
        .collect::<Vec<_>>();
    apply_market_orders(
        items,
        pricing,
        &station.target,
        lawful,
        &orders,
        ship_hold,
        ship_cr,
        station_hold,
        station_cr,
    )
}

/// Executes affordable units of each order at successive live station quotes.
#[expect(
    clippy::too_many_arguments,
    reason = "both holds, balances, and market terms change together"
)]
pub fn apply_market_orders(
    items: &GameItems,
    pricing: &GamePricingConsts,
    targets: &BTreeMap<ItemDesignId, u32>,
    lawful: bool,
    orders: &[MarketOrder],
    ship_hold: &mut ShipInventory,
    ship_cr: &mut u32,
    station_hold: &mut ShipInventory,
    station_cr: &mut u32,
) -> Vec<VisitTradeLine> {
    let mut receipt = Vec::new();
    for &MarketOrder {
        ref item,
        side,
        quantity,
    } in orders
    {
        let mut line = VisitTradeLine {
            item: item.clone(),
            side,
            count: 0,
            price_cr: 0,
        };
        for _ in 0..quantity {
            let Some(stock) = station_hold
                .count(item)
                .checked_sub(u32::from(side == ItemTradeType::Buy))
            else {
                break;
            };
            let quote = price(pricing, items.design(item), targets, stock);
            let Ok(trade) = plan_item_trade(
                items,
                side,
                Some(TradePriceType::Market(quote.price)),
                lawful,
                item,
                Some(1),
                ship_hold,
                *ship_cr,
                station_hold,
                *station_cr,
            ) else {
                break;
            };
            let (buyer, seller, buyer_cr, seller_cr) = match side {
                ItemTradeType::Buy => (
                    &mut *ship_hold,
                    &mut *station_hold,
                    &mut *ship_cr,
                    &mut *station_cr,
                ),
                ItemTradeType::Sell => (
                    &mut *station_hold,
                    &mut *ship_hold,
                    &mut *station_cr,
                    &mut *ship_cr,
                ),
            };
            seller.remove(item, 1);
            buyer.add(items, item, 1);
            *buyer_cr -= trade.price_cr;
            *seller_cr += trade.price_cr;
            line.count += 1;
            line.price_cr += trade.price_cr;
        }
        if line.count > 0 {
            receipt.push(line);
        }
    }
    receipt
}

/// The stock of one item after a trader stood frozen `elapsed_seconds` of
/// play with `stock` of it and a target of `target`: the stock moved toward
/// the target by `target * elapsed / recovery` whole units, never past it.
/// A stock at its target is unchanged; a target of zero (an item the trader
/// keeps none of) moves nothing, so what the player sold it stays at the
/// unkept price.
pub fn restocked_count(stock: u32, target: u32, elapsed_seconds: f64, rule: RestockRule) -> u32 {
    let drift = (f64::from(target) * elapsed_seconds / f64::from(rule.recovery_seconds)).floor();
    // Past u32 the drift covers any gap, so the clamp alone decides.
    let drift = if drift >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        drift as u32
    };
    if stock < target {
        stock.saturating_add(drift).min(target)
    } else {
        stock.saturating_sub(drift).max(target)
    }
}

/// The stock of an item a trader keeps none of after it stood frozen
/// `elapsed_seconds` of play with `stock` of it: the stock drifts out, down
/// toward none by `unkept_target * elapsed / recovery` whole units, so what
/// a market bought of an unkept item it resells and buys again.
pub fn unkept_drift_count(
    stock: u32,
    unkept_target: u32,
    elapsed_seconds: f64,
    rule: RestockRule,
) -> u32 {
    let drift =
        (f64::from(unkept_target) * elapsed_seconds / f64::from(rule.recovery_seconds)).floor();
    if drift >= f64::from(stock) {
        0
    } else {
        stock - drift as u32
    }
}

/// The job fee of one run of a worker whose hull is worth `hull_cr`: its
/// hull price times [`StationEconomyRule::fee_share_per_run`], rounded to
/// the nearest credit, at most `u32::MAX`. The share is an `f32`: 0.02 of
/// 5000 cr reads 99.99 cr, and a floor would charge 99.
pub fn job_fee_cr(rule: &StationEconomyRule, hull_cr: u64) -> u32 {
    let fee = (hull_cr as f64 * f64::from(rule.fee_share_per_run)).round();
    if fee >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        fee as u32
    }
}

/// The balance of a station after it stood frozen `elapsed_seconds` of play
/// with `balance` credits and a start balance of `start`: a balance under
/// the start moves up to it by the stock rule ([`restocked_count`]), so a
/// station paid down to nothing is whole again in one recovery. A balance
/// at or over the start is unchanged: what the player paid a station stays
/// there to be earned back.
pub fn restocked_credits(balance: u32, start: u32, elapsed_seconds: f64, rule: RestockRule) -> u32 {
    if balance < start {
        restocked_count(balance, start, elapsed_seconds, rule)
    } else {
        balance
    }
}

/// The signed percent `price_cr` stands from `reference_cr`, rounded toward
/// zero: `-18` for a 33 cr bid on a 40 cr reference, `+40` for a 126 cr bid
/// on a 90 cr one. A reference of zero has no percent and reads as zero.
pub fn delta_percent(price_cr: u32, reference_cr: u32) -> i32 {
    if reference_cr == 0 {
        return 0;
    }
    let delta = i64::from(price_cr) - i64::from(reference_cr);
    i32::try_from(delta * 100 / i64::from(reference_cr)).expect("a percent of a u32 price fits")
}

/// How many items each lead of a [`MarketSummary`] lists.
pub const MARKET_LEADS: usize = 3;

/// One item of a market lead: what the trader deals it at and how far that
/// stands from the item's reference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketLead {
    /// The item.
    pub item: ItemDesignId,
    /// The bid a Sell earns, or the ask a Buy pays, in credits.
    pub price_cr: u32,
    /// `price_cr` against the reference on the same side, by
    /// [`delta_percent`].
    pub delta_percent: i32,
}

/// The Market strip's leads at one trader: the items it pays the most over
/// their reference for and the stocked items it sells the furthest under
/// theirs, at most [`MARKET_LEADS`] each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarketSummary {
    /// Every catalog item by its bid against the reference bid, highest
    /// first; a tie keeps the lower id first.
    pub pays_most: Vec<MarketLead>,
    /// Every item the trader holds by its ask against the reference ask,
    /// lowest first; a tie keeps the lower id first.
    pub sells_cheapest: Vec<MarketLead>,
}

/// The [`MarketSummary`] of a trader with `market` over `designs`, each
/// priced by [`price`] at the `stock` the trader holds of it. The trader
/// buys any traded catalog item, so every such design competes for
/// `pays_most`; it sells only what it holds, so `sells_cheapest` reads
/// stocked designs.
pub fn market_summary<'a>(
    pricing: &GamePricingConsts,
    market: &TraderMarket,
    designs: impl IntoIterator<Item = &'a ItemDesign>,
    stock: impl Fn(&ItemDesignId) -> u32,
) -> MarketSummary {
    let mut pays = Vec::new();
    let mut sells = Vec::new();
    for design in designs {
        let reference = PriceQuote::reference(pricing, design).price;
        let held = stock(&design.id);
        let quote = price(pricing, design, &market.target, held);
        pays.push(MarketLead {
            item: design.id.clone(),
            price_cr: quote.price.bid_cr,
            delta_percent: delta_percent(quote.price.bid_cr, reference.bid_cr),
        });
        if held > 0 {
            sells.push(MarketLead {
                item: design.id.clone(),
                price_cr: quote.price.ask_cr,
                delta_percent: delta_percent(quote.price.ask_cr, reference.ask_cr),
            });
        }
    }
    pays.sort_by(|a, b| {
        b.delta_percent
            .cmp(&a.delta_percent)
            .then_with(|| a.item.cmp(&b.item))
    });
    sells.sort_by(|a, b| {
        a.delta_percent
            .cmp(&b.delta_percent)
            .then_with(|| a.item.cmp(&b.item))
    });
    pays.truncate(MARKET_LEADS);
    sells.truncate(MARKET_LEADS);
    MarketSummary {
        pays_most: pays,
        sells_cheapest: sells,
    }
}

/// The Market strip's restock meter: the targeted item a trader is
/// furthest under its target on, and the play time away it takes to fill.
#[derive(Clone, Debug, PartialEq)]
pub struct RestockGap {
    /// The item.
    pub item: ItemDesignId,
    /// What the trader holds of it.
    pub stock: u32,
    /// What it keeps, from its [`TraderMarket::target`]. Above `stock`.
    pub target: u32,
    /// The play seconds its cell must stand frozen for the stock to reach
    /// the target, by the table's [`RestockRule`]; a trader restocks only
    /// on a thaw.
    pub seconds_away: f64,
}

/// The [`RestockGap`] of a trader with `market` at the `stock` it holds:
/// the targeted item with the lowest stock over target, the lower id on a
/// tie, or `None` while every targeted item is at or past its target.
pub fn restock_gap(
    rule: RestockRule,
    market: &TraderMarket,
    stock: impl Fn(&ItemDesignId) -> u32,
) -> Option<RestockGap> {
    let mut gap: Option<(f64, RestockGap)> = None;
    for (item, &target) in &market.target {
        let held = stock(item);
        if target == 0 || held >= target {
            continue;
        }
        let share = f64::from(held) / f64::from(target);
        if gap.as_ref().is_none_or(|(lowest, _)| share < *lowest) {
            gap = Some((
                share,
                RestockGap {
                    item: item.clone(),
                    stock: held,
                    target,
                    seconds_away: (1.0 - share) * f64::from(rule.recovery_seconds),
                },
            ));
        }
    }
    gap.map(|(_, gap)| gap)
}

/// Why a trader's civilization refuses the player, for the Market strip's
/// REFUSED badge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Refusal {
    /// The play seconds until the refusal ends on its own: the rest of a
    /// provocation's window, or of an Enemy by events' decay. `None` for a
    /// civilization Enemy by the seed, which only a settlement moves.
    pub seconds_left: Option<f64>,
}

/// Whether `civilization`, whose seed drew `seeded`, refuses the player at
/// `now`: its effective relation is Enemy. A provocation refuses for the rest
/// of [`PROVOKED_WINDOW_SECONDS`], an Enemy by events for the rest of
/// [`ENEMY_DECAY_SECONDS`] since it turned, and a seeded Enemy with no end.
pub fn refusal(
    relations: &CivilizationRelations,
    civilization: &CivilizationId,
    seeded: RelationType,
    now: f64,
) -> Option<Refusal> {
    if relations.effective(civilization, seeded, now) != RelationType::Enemy {
        return None;
    }
    let record = relations.record(civilization);
    let provoked = record
        .and_then(|record| record.provoked_at)
        .filter(|at| now - at < PROVOKED_WINDOW_SECONDS)
        .map(|at| PROVOKED_WINDOW_SECONDS - (now - at));
    let decays = record
        .and_then(|record| record.enemy_since)
        .map(|since| (ENEMY_DECAY_SECONDS - (now - since)).max(0.0));
    Some(Refusal {
        seconds_left: provoked.or(decays),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::prelude::ItemCategoryType;

    fn design(id: &str, category: ItemCategoryType, ask_cr: u32, bid_cr: u32) -> ItemDesign {
        ItemDesign {
            id: id.into(),
            name: id.to_string(),
            about: String::new(),
            category,
            mass_g: 1_000,
            target_price_cr: (ask_cr + bid_cr) / 2,
        }
    }

    fn market(cluster: ClusterType, target: &[(&str, u32)]) -> TraderMarket {
        TraderMarket {
            cluster,
            civilization: CivilizationId {
                world_seed: 1,
                node: [0, 0, 0],
            },
            role_preference: [1.0, 1.0, 0.0, 0.0],
            target: target
                .iter()
                .map(|(id, count)| ((*id).into(), *count))
                .collect(),
        }
    }

    #[test]
    fn scarcity_falls_with_stock_and_unkept_items_use_the_nominal_target() {
        let pricing = GamePricingConsts::default();
        let item = design("ore", ItemCategoryType::Raw, 100, 80);
        let unkept = market(ClusterType::RockOnly, &[]);
        let kept = market(ClusterType::RockOnly, &[("ore", UNKEPT_TARGET)]);
        let at = |market: &TraderMarket, stock| price(&pricing, &item, &market.target, stock);
        assert_eq!(at(&unkept, 25), at(&kept, 25));
        assert!(at(&unkept, 0).price.ask_cr > at(&unkept, 25).price.ask_cr);
        assert!(at(&unkept, 25).price.bid_cr > at(&unkept, 50).price.bid_cr);
        assert_eq!(at(&kept, 50).multiplier, 1.0);
    }

    #[test]
    fn bulk_quotes_sum_unit_prices_and_a_round_trip_cannot_profit() {
        let pricing = GamePricingConsts::default();
        let rounds = design("rounds", ItemCategoryType::Ammo, 10, 7);
        let market = market(ClusterType::RockOnly, &[("rounds", 200)]);
        let quote = price(&pricing, &rounds, &market.target, 200);
        assert_eq!(quote, PriceQuote::reference(&pricing, &rounds));
        assert_eq!(quote.price.buy_cr(3), u64::from(quote.price.ask_cr) * 3);
        assert_eq!(quote.price.sell_cr(3), u64::from(quote.price.bid_cr) * 3);
        let buy = quote_bulk_buy_cr(
            &pricing,
            &rounds,
            &market.target,
            200,
            100,
            StationPriceMultiplier::NORMAL,
        );
        let sell = quote_bulk_sell_cr(
            &pricing,
            &rounds,
            &market.target,
            100,
            100,
            StationPriceMultiplier::NORMAL,
        );
        assert!(sell < buy);
    }

    /// The terminal and the Inventory form price the count as typed, before
    /// the hold refuses it. Unit by unit, the largest one froze the game for
    /// minutes.
    #[test]
    fn a_sale_of_any_count_earns_the_sum_of_its_unit_bids() {
        let pricing = GamePricingConsts::default();
        let rounds = design("rounds", ItemCategoryType::Ammo, 1_000, 7);
        let market = market(ClusterType::RockOnly, &[("rounds", 200)]);
        let sell = |count| {
            quote_bulk_sell_cr(
                &pricing,
                &rounds,
                &market.target,
                100,
                count,
                StationPriceMultiplier::NORMAL,
            )
        };
        let bid = |stock| u64::from(price(&pricing, &rounds, &market.target, stock).price.bid_cr);
        for count in [0, 1, 2, 150, 20_000] {
            assert_eq!(
                sell(count),
                (0..count).map(|sold| bid(100 + sold)).sum::<u64>()
            );
        }
        let rest = u64::from(u32::MAX - 100 - 20_000);
        assert_eq!(sell(u32::MAX), sell(20_000) + rest * bid(u32::MAX));
    }

    /// Restock spends the frozen play time at once: from none, half the
    /// recovery gives half the target; past the recovery the stock is at
    /// the target and no further; a glut falls at the same rate and stops
    /// at the target; an item the target does not keep never moves.
    #[test]
    fn a_thawed_stock_drifts_toward_its_target_by_the_elapsed_play_time() {
        let rule = RestockRule {
            recovery_seconds: 100.0,
        };
        assert_eq!(
            restocked_count(0, 10, 50.0, rule),
            5,
            "half the recovery, half the target"
        );
        assert_eq!(
            restocked_count(0, 10, 100.0, rule),
            10,
            "the whole recovery"
        );
        assert_eq!(
            restocked_count(0, 10, 1_000.0, rule),
            10,
            "never past the target"
        );
        assert_eq!(
            restocked_count(3, 10, 0.0, rule),
            3,
            "no play time, no drift"
        );
        assert_eq!(
            restocked_count(3, 10, 25.0, rule),
            5,
            "whole units, rounded down"
        );
        assert_eq!(restocked_count(30, 10, 50.0, rule), 25, "a glut sells down");
        assert_eq!(
            restocked_count(30, 10, 500.0, rule),
            10,
            "a glut stops at the target"
        );
        assert_eq!(
            restocked_count(7, 0, 1_000.0, rule),
            7,
            "an unkept item stays"
        );
        assert_eq!(
            restocked_count(10, 10, 1_000.0, rule),
            10,
            "a met target is unchanged"
        );
    }

    /// A frozen market's stock of an item it keeps none of drifts out at
    /// the unkept target per recovery, in whole units, and stops at none.
    #[test]
    fn an_unkept_stock_drifts_out_by_the_unkept_target_per_recovery() {
        let rule = RestockRule {
            recovery_seconds: 1_000.0,
        };
        assert_eq!(unkept_drift_count(40, 50, 500.0, rule), 15);
        assert_eq!(
            unkept_drift_count(40, 50, 0.0, rule),
            40,
            "no time, no drift"
        );
        assert_eq!(
            unkept_drift_count(40, 50, 10.0, rule),
            40,
            "whole units only"
        );
        assert_eq!(
            unkept_drift_count(40, 50, 5_000.0, rule),
            0,
            "never below none"
        );
    }

    /// A run fee is the fee share of the hull price, to the nearest credit,
    /// and saturates at the most credits a balance holds.
    #[test]
    fn a_job_fee_is_the_fee_share_of_the_hull_price_to_the_nearest_credit() {
        let rule = STATION_ECONOMY;
        assert_eq!(
            job_fee_cr(&rule, 5_000),
            100,
            "an f32 share of 0.02 reads 99.99"
        );
        assert_eq!(job_fee_cr(&rule, 149), 3);
        assert_eq!(job_fee_cr(&rule, 0), 0);
        assert_eq!(job_fee_cr(&rule, u64::MAX), u32::MAX);
    }

    #[test]
    fn a_station_under_its_start_balance_regains_credits_up_to_it_and_one_over_it_keeps_them() {
        let rule = RestockRule {
            recovery_seconds: 100.0,
        };
        assert_eq!(
            restocked_credits(0, 10_000, 50.0, rule),
            5_000,
            "half the recovery is half the start balance"
        );
        assert_eq!(
            restocked_credits(4_000, 10_000, 25.0, rule),
            6_500,
            "the gain adds to what the station kept"
        );
        assert_eq!(
            restocked_credits(4_000, 10_000, 1_000.0, rule),
            10_000,
            "never over the start balance"
        );
        assert_eq!(
            restocked_credits(4_000, 10_000, 0.0, rule),
            4_000,
            "no play time, no credits"
        );
        assert_eq!(
            restocked_credits(25_000, 10_000, 1_000.0, rule),
            25_000,
            "a balance over the start does not drain"
        );
    }

    /// The percent is signed, truncated toward zero, and a zero reference
    /// reads as zero rather than dividing by it.
    #[test]
    fn delta_percent_is_the_signed_truncated_percent_off_the_reference() {
        assert_eq!(delta_percent(33, 40), -17);
        assert_eq!(delta_percent(126, 90), 40);
        assert_eq!(delta_percent(40, 40), 0);
        assert_eq!(delta_percent(1, 3), -66);
        assert_eq!(delta_percent(5, 0), 0);
    }

    /// The gap names the targeted item with the lowest share of its target,
    /// its fill time is that share's rest of the recovery, an unkept or a
    /// glutted item never shows, and a trader at target has no gap.
    #[test]
    fn the_restock_gap_is_the_most_starved_targeted_item() {
        let rule = RestockRule {
            recovery_seconds: 1000.0,
        };
        let market = market(
            ClusterType::RockOnly,
            &[("food", 10), ("ore", 20), ("plate", 4)],
        );
        let stock = |item: &ItemDesignId| match item.as_str() {
            "food" => 5,
            "ore" => 5,
            "plate" => 9,
            _ => 100,
        };
        let gap = restock_gap(rule, &market, stock).expect("ore is starved");
        assert_eq!((gap.item.as_str(), gap.stock, gap.target), ("ore", 5, 20));
        assert!(
            (gap.seconds_away - 750.0).abs() < 1e-9,
            "{}",
            gap.seconds_away
        );
        let full = restock_gap(rule, &market, |item: &ItemDesignId| match item.as_str() {
            "plate" => 0,
            _ => 50,
        });
        assert_eq!(
            full.map(|gap| gap.item.to_string()),
            Some("plate".to_string())
        );
        assert_eq!(restock_gap(rule, &market, |_| 100), None);
    }

    /// A provocation refuses for the rest of its window, an Enemy by events
    /// for the rest of its decay, a seeded Enemy with no end, and a Neutral
    /// civilization does not refuse.
    #[test]
    fn a_refusal_counts_down_its_window_or_its_decay() {
        let id = CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        };
        let mut relations = CivilizationRelations::default();
        assert_eq!(refusal(&relations, &id, RelationType::Neutral, 10.0), None);
        assert_eq!(
            refusal(&relations, &id, RelationType::Enemy, 10.0),
            Some(Refusal { seconds_left: None })
        );
        relations.provoke(id, RelationType::Neutral, 100.0);
        let provoked = refusal(&relations, &id, RelationType::Neutral, 160.0).expect("provoked");
        assert_eq!(provoked.seconds_left, Some(PROVOKED_WINDOW_SECONDS - 60.0));
        assert_eq!(
            refusal(
                &relations,
                &id,
                RelationType::Neutral,
                100.0 + PROVOKED_WINDOW_SECONDS
            ),
            None,
            "the window has passed"
        );
        let mut relations = CivilizationRelations::default();
        for _ in 0..3 {
            relations.offence(id, RelationType::Neutral, 200.0);
        }
        let enemy =
            refusal(&relations, &id, RelationType::Neutral, 500.0).expect("enemy by events");
        assert_eq!(enemy.seconds_left, Some(ENEMY_DECAY_SECONDS - 300.0));
    }
}
