//! drill_trade_arbitrage: buy low, sell high, and be refused in between.
//!
//! The player keeps a list of what every station docked at holds and buys the
//! lot that pays most somewhere else, flies it there and sells it all. A lot
//! is priced unit by unit, since each one sold brings the bid down. At
//! every stop it also asks for deals that must be refused: no money, no room,
//! no stock, no units, and a trader with an empty purse. What it is after is a
//! refusal that moves something, a refusal with the wrong reason, and prices
//! that do not follow the stock.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill, DRILL_SEED};
use nova_protocol::{
    nova_interface::{inventory::prelude::market_view, pane::InterfacePaneType},
    prelude::*,
};

/// The purse the trade starts with.
const PURSE: u32 = 40_000;
/// The lots one trip may carry, in units.
const LOTS: [u32; 6] = [2, 5, 10, 20, 40, 60];
/// Trips the drill has to close.
const TRIPS: usize = 8;
/// A good too heavy for what is left of a full hold.
const HEAVY_G: u32 = 10_000;

/// What one station deals in, as last seen: enough to price any lot there.
#[derive(Clone, Debug, Default)]
struct PriceList {
    stock: BTreeMap<ItemDesignId, u32>,
    target: BTreeMap<ItemDesignId, u32>,
    multiplier: StationPriceMultiplier,
    credits: u64,
}

/// A lot bought at one station for another.
#[derive(Clone, Debug)]
struct Cargo {
    item: ItemDesignId,
    units: u32,
    paid: u64,
    to: String,
}

#[derive(Resource, Default)]
struct Trader {
    prices: BTreeMap<String, PriceList>,
    cargo: Option<Cargo>,
    /// Paid and earned, per closed trip.
    trips: Vec<(u64, u64)>,
    /// Refusals that came with the reason asked for, by reason.
    right: BTreeMap<&'static str, u32>,
    /// Refusals that did not, as read.
    wrong: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_trade_arbitrage",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/transport",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Trader>();
        app.init_resource::<kit::Round>();
        app.init_resource::<kit::DealBook>();
    })
    .act("docked, no trade", 15.0, kit::watch_the_nodes)
    .act("read the price lists", 60.0, |world, beat| {
        if beat.every(0.4) {
            if let Some(station) = kit::tour(world) {
                note_the_prices(world, &station);
                refusals(world);
            }
        }
    })
    .enter(|world| {
        kit::set_credits(world, PURSE);
        kit::load_the_hold(world, &[]);
    })
    .check("the lists cover two stations", |world| {
        let lists = &world.resource::<Trader>().prices;
        let read = lists
            .iter()
            .map(|(station, list)| format!("{station}: {} goods", list.stock.len()))
            .collect::<Vec<_>>()
            .join(", ");
        kit::claim(lists.len() >= 2, read)
    })
    .act("trip after trip", 120.0, trade_on)
    .enter(|world| report(world, "with the lists read"))
    .act(
        "trip after trip, pane open at the stops",
        70.0,
        |world, beat| {
            if beat.every(2.0) {
                kit::open_pane(world, InterfacePaneType::Inventory);
            } else if beat.t % 2.0 > 1.4 {
                kit::show(world, PauseStates::Unpaused);
            }
            trade_on(world, beat);
        },
    )
    .enter(|world| report(world, "after the first trips"))
    .check("the trips earned more than they cost", |world| {
        let trips = &world.resource::<Trader>().trips;
        let paid: u64 = trips.iter().map(|trip| trip.0).sum();
        let earned: u64 = trips.iter().map(|trip| trip.1).sum();
        let read = format!(
            "{} trips paid {paid} cr and earned {earned} cr",
            trips.len()
        );
        kit::claim(trips.len() >= TRIPS && earned > paid, read)
    })
    .act("a glut", 25.0, |world, beat| {
        if beat.every(0.5) {
            glut(world);
        }
    })
    .enter(|world| {
        kit::show(world, PauseStates::Unpaused);
        report(world, "before the glut");
        world.insert_resource(Glut::default());
    })
    .check("a glut takes the price down", |world| {
        let bids = &world.resource::<Glut>().bids;
        let rises = bids.windows(2).filter(|pair| pair[1] > pair[0]).count();
        let read = format!("bids for one good while it was sold: {bids:?}, {rises} rises");
        kit::claim(
            bids.len() >= 5 && rises == 0 && bids.last() < bids.first(),
            read,
        )
    })
    .act("docked, no trade, again", 15.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .check("every deal balances on both sides", kit::the_deals_balance)
    .check("every bad deal is refused for its reason", |world| {
        let trader = world.resource::<Trader>();
        let read = format!(
            "{:?}, {} wrong {:?}",
            trader.right,
            trader.wrong.len(),
            trader.wrong.first()
        );
        kit::claim(trader.right.len() == 5 && trader.wrong.is_empty(), read)
    })
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Read the docked market into the list of `station`.
fn note_the_prices(world: &mut World, station: &str) {
    let Ok(view) = market_view(world) else {
        return;
    };
    let ids: BTreeMap<String, ItemDesignId> = world
        .resource::<GameItems>()
        .iter()
        .map(|item| (item.name.clone(), item.id.clone()))
        .collect();
    let stock = view
        .rows
        .iter()
        .filter(|row| row.bid_cr.is_some())
        .filter_map(|row| Some((ids.get(&row.item)?.clone(), row.trader_count)))
        .collect();
    let target = kit::docked_at(world)
        .and_then(|(trader, _)| world.get::<TraderMarket>(trader))
        .map(|market| market.target.clone())
        .unwrap_or_default();
    let multiplier = kit::docked_at(world)
        .and_then(|(trader, _)| world.get::<StationPriceMultiplier>(trader))
        .copied()
        .unwrap_or_default();
    let list = PriceList {
        stock,
        target,
        multiplier,
        credits: u64::from(view.trader_cr),
    };
    world
        .resource_mut::<Trader>()
        .prices
        .insert(station.to_string(), list);
}

/// One frame of the trade: fly the lot where it pays, or go and look.
fn trade_on(world: &mut World, beat: Beat) {
    if !beat.every(0.4) {
        return;
    }
    let bound = world
        .resource::<Trader>()
        .cargo
        .as_ref()
        .map(|cargo| cargo.to.clone());
    let docked = match &bound {
        Some(to) => {
            kit::chart_the_stations(world);
            kit::go_to_station(world, to).then(|| to.clone())
        }
        None => kit::tour(world),
    };
    let Some(station) = docked else {
        return;
    };
    sell_the_lot(world);
    note_the_prices(world, &station);
    refusals(world);
    buy_a_lot(world, &station);
}

/// Sell the whole lot, in smaller parts where the trader runs out of money.
fn sell_the_lot(world: &mut World) {
    let Some(cargo) = world.resource_mut::<Trader>().cargo.take() else {
        return;
    };
    let mut left = cargo.units;
    let mut earned = 0;
    let mut part = left;
    while left > 0 && part > 0 {
        match kit::deal(world, ItemTradeType::Sell, &cargo.item, part.min(left)) {
            Some(Ok(done)) => {
                left -= done.count;
                earned += u64::from(done.price_cr);
            }
            _ => part /= 2,
        }
    }
    if left > 0 {
        // The trader is out of money. The trip is not closed: the rest goes
        // back into the next one.
        mark(
            world,
            format!("{left} of {} {} unsold", cargo.units, cargo.item),
        );
    }
    let share = cargo.paid * u64::from(cargo.units - left) / u64::from(cargo.units);
    if left < cargo.units {
        world.resource_mut::<Trader>().trips.push((share, earned));
    }
}

/// Buy the lot that pays most at another station on the lists.
fn buy_a_lot(world: &mut World, here: &str) {
    let purse = u64::from(kit::purse(world));
    let best = {
        let trader = world.resource::<Trader>();
        let (items, pricing) = (
            world.resource::<GameItems>(),
            world.resource::<GamePricingConsts>(),
        );
        let Some(own) = trader.prices.get(here) else {
            return;
        };
        let mut best: Option<(u64, ItemDesignId, u32, String)> = None;
        for (item, held) in &own.stock {
            let design = items.design(item);
            let most = kit::room_for(world, item).min(*held);
            for units in LOTS.into_iter().filter(|units| *units <= most) {
                let cost =
                    quote_bulk_buy_cr(pricing, design, &own.target, *held, units, own.multiplier);
                if cost > purse {
                    continue;
                }
                for (there, list) in &trader.prices {
                    let Some(stock) = list.stock.get(item).filter(|_| there != here) else {
                        continue;
                    };
                    let pay = quote_bulk_sell_cr(
                        pricing,
                        design,
                        &list.target,
                        *stock,
                        units,
                        list.multiplier,
                    );
                    if pay <= cost || pay > list.credits {
                        continue;
                    }
                    if best.as_ref().is_none_or(|best| pay - cost > best.0) {
                        best = Some((pay - cost, item.clone(), units, there.clone()));
                    }
                }
            }
        }
        best
    };
    let Some((_, item, units, to)) = best else {
        return;
    };
    if let Some(Ok(done)) = kit::deal(world, ItemTradeType::Buy, &item, units) {
        world.resource_mut::<Trader>().cargo = Some(Cargo {
            item,
            units: done.count,
            paid: u64::from(done.price_cr),
            to,
        });
    }
}

/// The five deals that must be refused here, each with its own reason.
fn refusals(world: &mut World) {
    let stock = kit::trader_stock(world);
    let heavy = stock
        .iter()
        .find(|(item, _)| world.resource::<GameItems>().design(item).mass_g >= HEAVY_G)
        .cloned();
    let Some((item, held)) = heavy else {
        return;
    };
    let (purse, hold) = (kit::purse(world), kit::hold_stock(world));
    refused(world, "ZeroQuantity", ItemTradeType::Buy, &item, 0);
    refused(world, "Short", ItemTradeType::Buy, &item, held + 1);

    kit::set_credits(world, 0);
    refused(world, "NoCredits", ItemTradeType::Buy, &item, 1);
    kit::set_credits(world, purse);

    // Stone to the last ten kilograms: nothing heavy fits any more.
    kit::load_the_hold(world, &[("base/StoneOre", u32::MAX)]);
    if kit::room_for(world, &item) == 0 {
        refused(world, "NoRoom", ItemTradeType::Buy, &item, 1);
    }

    let station = kit::docked_at(world).map(|(station, _)| station);
    let funds = station.and_then(|station| world.get::<ShipCredits>(station).map(|purse| purse.0));
    if let (Some(station), Some(funds)) = (station, funds) {
        world.entity_mut(station).insert(ShipCredits(0));
        refused(
            world,
            "a trader with NoCredits",
            ItemTradeType::Sell,
            &"base/StoneOre".into(),
            1,
        );
        world.entity_mut(station).insert(ShipCredits(funds));
    }
    let hold: Vec<(&str, u32)> = hold
        .iter()
        .map(|(item, count)| (item.as_str(), *count))
        .collect();
    kit::load_the_hold(world, &hold);
}

/// Ask for a deal that must be refused as `reason` says.
fn refused(
    world: &mut World,
    reason: &'static str,
    trade: ItemTradeType,
    item: &ItemDesignId,
    units: u32,
) {
    let Some(answer) = kit::deal(world, trade, item, units) else {
        return;
    };
    let named = answer.as_ref().err().map(kit::refusal_name);
    let mut trader = world.resource_mut::<Trader>();
    // The last word of the reason is the refusal's own name.
    if named.as_deref() == reason.split(' ').next_back() {
        *trader.right.entry(reason).or_default() += 1;
    } else {
        trader
            .wrong
            .push(format!("{trade:?} {units} {item} for {reason}: {answer:?}"));
    }
}

/// One good sold to one trader lot after lot.
#[derive(Resource, Default)]
struct Glut {
    bids: Vec<u32>,
}

/// Sell fifty more iron plates to the docked trader and note its bid.
fn glut(world: &mut World) {
    let plate: ItemDesignId = "base/IronPlate".into();
    let Some((station, _)) = kit::docked_at(world) else {
        kit::tour(world);
        return;
    };
    if world.resource::<Glut>().bids.is_empty() {
        // The trader has to afford the whole glut.
        world.entity_mut(station).insert(ShipCredits(1_000_000));
    }
    if world.resource::<Glut>().bids.len() < 12 {
        kit::load_the_hold(world, &[("base/IronPlate", 50)]);
        let units = kit::held(world, &plate);
        if units == 0 {
            return;
        }
        if let Some(Ok(done)) = kit::deal(world, ItemTradeType::Sell, &plate, units) {
            let bid = done.price_cr / done.count;
            world.resource_mut::<Glut>().bids.push(bid);
        }
        return;
    }
    kit::tour(world);
}

fn report(world: &mut World, when: &str) {
    let purse = kit::purse(world);
    let aboard = the_player(world).map_or(0, |_| kit::hold_stock(world).len());
    let line = {
        let trader = world.resource::<Trader>();
        format!(
            "{when}: {purse} cr, {aboard} stacks, {} lists, {} trips, refusals {:?}",
            trader.prices.len(),
            trader.trips.len(),
            trader.right
        )
    };
    mark(world, line);
}
