//! drill_trade_circuit: a round of stations, with many goods dealt at each.
//!
//! The player docks at one station after the other, the least visited first,
//! and at each one buys and sells what is on the shelf: single units, lots and
//! whole stacks, through the trade function and through the shell. After every
//! deal both holds and both balances are read again. What it is after is a unit
//! or a credit that is lost between the two sides, and a trader that stands in
//! for the one of the last stop.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The purse the round starts with: enough to never run dry.
const PURSE: u32 = 250_000;
/// Deals asked for at one stop before the round goes on.
const DEALS_PER_STOP: u32 = 60;
/// Units one deal asks for, in turn.
const LOTS: [u32; 6] = [1, 2, 5, 12, 30, 90];
/// The stations the round has to reach for the drill to be a round.
const STATIONS: usize = 3;
/// The different goods that have to change hands both ways.
const GOODS: usize = 10;

/// How much of the current stop is left, and the running number of the deals.
#[derive(Resource, Default)]
struct Shift {
    left: u32,
    asked: u32,
    /// Shell lines accepted, and the ones whose balance did not follow.
    typed: u32,
    typed_wrong: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_trade_circuit",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/transport",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Shift>();
        app.init_resource::<Typed>();
        app.init_resource::<kit::Round>();
        app.init_resource::<kit::DealBook>();
    })
    .act("docked, no trade", 15.0, kit::watch_the_nodes)
    .act("the first round", 100.0, |world, beat| {
        round(world, beat, deal_by_hand);
    })
    .enter(|world| kit::set_credits(world, PURSE))
    .check("every deal balances on both sides", kit::the_deals_balance)
    .act("the round by the shell", 70.0, |world, beat| {
        round(world, beat, deal_by_shell);
    })
    .enter(|world| report(world, "after the first round"))
    .check("every typed deal moves the balance it names", |world| {
        let shift = world.resource::<Shift>();
        let read = format!(
            "{} typed deals, {} wrong {:?}",
            shift.typed,
            shift.typed_wrong.len(),
            shift.typed_wrong.first()
        );
        kit::claim(shift.typed >= 40 && shift.typed_wrong.is_empty(), read)
    })
    .act("the round with the market open", 70.0, |world, beat| {
        // The pane rebuilds its rows after each deal.
        if beat.every(3.0) {
            kit::open_pane(world, InterfacePaneType::Inventory);
        } else if beat.t % 3.0 > 2.0 {
            kit::show(world, PauseStates::Unpaused);
        }
        round(world, beat, deal_by_hand);
    })
    .enter(|world| report(world, "after the shell"))
    .act("sell out", 45.0, |world, beat| {
        round(world, beat, sell_out);
    })
    .enter(|world| {
        kit::show(world, PauseStates::Unpaused);
        report(world, "after the open market");
        world.resource_mut::<Shift>().left = 0;
    })
    .check(
        "the round reached its stations and dealt both ways",
        |world| {
            let visited = world.resource::<kit::Round>().visited();
            let docks = world.resource::<kit::Round>().docks();
            let both = world
                .resource::<kit::DealBook>()
                .units
                .values()
                .filter(|(bought, sold)| *bought > 0 && *sold > 0)
                .count();
            let read =
                format!("{visited} stations in {docks} docks, {both} bought from and sold to");
            kit::claim(visited >= STATIONS && both >= STATIONS, read)
        },
    )
    .check("many goods went both ways", |world| {
        let goods = &world.resource::<kit::DealBook>().goods;
        let both = goods
            .values()
            .filter(|(bought, sold)| *bought > 0 && *sold > 0)
            .count();
        let read = format!("{both} goods both ways of {} dealt", goods.len());
        kit::claim(both >= GOODS, read)
    })
    .check("the purse holds what the deals left", |world| {
        let book = world.resource::<kit::DealBook>();
        let typed = world.resource::<Typed>().0;
        let expected = i64::from(PURSE) + book.earned as i64 - book.paid as i64 + typed;
        let purse = i64::from(kit::purse(world));
        let read = format!(
            "{purse} cr held, {expected} expected: paid {}, earned {}, typed {typed}",
            book.paid, book.earned
        );
        kit::claim(purse == expected, read)
    })
    .check("every deal still balances", kit::the_deals_balance)
    .act("docked, no trade, again", 15.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// The credits the typed deals moved, which the deal book does not see.
#[derive(Resource, Default)]
struct Typed(i64);

/// One frame of the round: travel until docked, then `work` until the shift is
/// over.
fn round(world: &mut World, beat: Beat, work: fn(&mut World, u32)) {
    if world.resource::<Shift>().left == 0 {
        if beat.every(0.4) {
            if let Some(station) = kit::tour(world) {
                world.resource_mut::<Shift>().left = DEALS_PER_STOP;
                mark(world, format!("docked at {station}"));
            }
        }
        return;
    }
    if beat.every(0.1) {
        let n = {
            let mut shift = world.resource_mut::<Shift>();
            shift.left -= 1;
            shift.asked += 1;
            shift.asked
        };
        work(world, n);
    }
}

/// Which way deal `n` goes, what it deals in and how much of it: as much of a
/// lot as the seller holds and the buyer has room for, so most deals go
/// through.
fn next_deal(world: &World, n: u32) -> Option<(ItemTradeType, ItemDesignId, u32)> {
    // Buy for the first half of a shift and sell what was bought in the second.
    let buying = n % DEALS_PER_STOP < DEALS_PER_STOP / 2;
    let (trade, stock) = if buying {
        (ItemTradeType::Buy, kit::trader_stock(world))
    } else {
        (ItemTradeType::Sell, kit::hold_stock(world))
    };
    let (item, held) = stock.get(n as usize % stock.len().max(1))?.clone();
    let mut units = LOTS[n as usize % LOTS.len()].min(held);
    if buying {
        units = units.min(kit::room_for(world, &item));
    }
    (units > 0).then_some((trade, item, units))
}

fn deal_by_hand(world: &mut World, n: u32) {
    if let Some((trade, item, units)) = next_deal(world, n) {
        kit::deal(world, trade, &item, units);
    }
}

/// The same deals typed at the shell, which names the item as the player reads
/// it. The hold has to follow the line.
fn deal_by_shell(world: &mut World, n: u32) {
    let Some((trade, item, units)) = next_deal(world, n) else {
        return;
    };
    let name = world.resource::<GameItems>().design(&item).name.clone();
    let verb = match trade {
        ItemTradeType::Buy => "buy",
        ItemTradeType::Sell => "sell",
    };
    let (held, purse) = (kit::held(world, &item), kit::purse(world));
    if !kit::sh(world, &format!("{verb} {units} {name}")) {
        return;
    }
    let (held_after, purse_after) = (kit::held(world, &item), kit::purse(world));
    world.resource_mut::<Typed>().0 += i64::from(purse_after) - i64::from(purse);
    let right = match trade {
        ItemTradeType::Buy => held_after == held + units && purse_after < purse,
        ItemTradeType::Sell => held_after + units == held && purse_after > purse,
    };
    let mut shift = world.resource_mut::<Shift>();
    shift.typed += 1;
    if !right {
        shift.typed_wrong.push(format!(
            "{verb} {units} {name}: held {held} to {held_after}, {purse} to {purse_after} cr"
        ));
    }
}

/// Sell the biggest stack, down to nothing.
fn sell_out(world: &mut World, _n: u32) {
    let stock = kit::hold_stock(world);
    if let Some((item, held)) = stock.into_iter().max_by_key(|(_, held)| *held) {
        // A trader short of money takes a smaller lot.
        for part in [1, 4, 16] {
            let units = (held / part).max(1);
            let done = kit::deal(world, ItemTradeType::Sell, &item, units);
            if matches!(done, Some(Ok(_)) | None) {
                break;
            }
        }
    }
}

fn report(world: &mut World, when: &str) {
    let docks = world.resource::<kit::Round>().docks();
    let traders = kit::live_traders(world);
    let line = {
        let book = world.resource::<kit::DealBook>();
        format!(
            "{when}: {docks} docks, {traders} traders near, {} deals, refused {:?}, per station {:?}",
            book.deals, book.refused, book.units
        )
    };
    mark(world, line);
}
