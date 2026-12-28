//! drill_market_crash: bulk trade with purses at zero and at the maximum.
//!
//! Every trade quotes both holds, moves a stack and two balances, and tells
//! the scenario about it. The drill trades one unit at a time and by the
//! million, with an empty purse, with one that cannot take another credit, and
//! with a trader that has none. What it is after is a balance that wraps or a
//! trade that half happens, and the price of a full market read per line.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{
    nova_interface::{inventory::prelude::market_view, pane::InterfacePaneType},
    prelude::*,
};

/// How many of an item one line asks for.
const BULK: [u32; 7] = [1, 7, 50, 1_000, 100_000, u32::MAX, 0];
/// A purse that buys anything the docked station holds.
const FAT_PURSE: u32 = 10_000_000;

/// How many trades went through.
#[derive(Resource, Default)]
struct Trades(u32);

/// Which way a line trades.
#[derive(Clone, Copy)]
enum Way {
    Buy,
    Sell,
    /// Either, by dice.
    Both,
}

fn main() -> AppExit {
    Drill::new(
        "drill_market_crash",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/transport",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Trades>();
    })
    .act("docked, no trade", 20.0, kit::watch_the_nodes)
    .act("one unit at a time", 45.0, |world, beat| {
        if beat.every(0.05) {
            trade(world, beat.count(0.05), 1, Way::Both);
        }
    })
    .enter(|world| kit::set_credits(world, FAT_PURSE))
    .act("bulk", 45.0, |world, beat| {
        if beat.every(0.05) {
            let n = beat.count(0.05);
            trade(world, n, BULK[n as usize % BULK.len()], Way::Both);
        }
    })
    .act("an empty purse", 40.0, |world, beat| {
        if beat.every(0.05) {
            let n = beat.count(0.05);
            trade(world, n, BULK[n as usize % BULK.len()], Way::Buy);
        }
    })
    .enter(|world| {
        report(world, "before the empty purse");
        kit::set_credits(world, 0);
    })
    .check("an empty purse stays empty", |world| {
        let purse = the_player(world).and_then(|player| world.get::<ShipCredits>(player));
        let read = format!("{purse:?}");
        kit::claim(purse == Some(&ShipCredits(0)), read)
    })
    .act("a purse that is full", 40.0, |world, beat| {
        if beat.every(2.0) {
            kit::set_credits(world, u32::MAX - beat.count(2.0) % 3);
        }
        if beat.every(0.05) {
            let n = beat.count(0.05);
            trade(world, n, BULK[n as usize % BULK.len()], Way::Sell);
        }
    })
    .act(
        "a trader with no money, then all of it",
        40.0,
        |world, beat| {
            if beat.every(2.0) {
                let funds = if beat.count(2.0) % 2 == 0 {
                    0
                } else {
                    u32::MAX
                };
                set_the_traders_credits(world, funds);
                kit::set_credits(world, FAT_PURSE);
            }
            if beat.every(0.05) {
                let n = beat.count(0.05);
                trade(world, n, BULK[n as usize % BULK.len()], Way::Both);
            }
        },
    )
    .act("the market pane open through it", 45.0, |world, beat| {
        if beat.every(4.0) {
            kit::open_pane(world, InterfacePaneType::Inventory);
        } else if beat.t % 4.0 > 3.0 {
            kit::show(world, PauseStates::Unpaused);
        }
        for lane in 0..3 {
            trade(world, beat.frame * 3 + lane, 1 + lane * 9, Way::Both);
        }
    })
    .enter(|world| {
        report(world, "before the pane");
        set_the_traders_credits(world, FAT_PURSE);
    })
    .act("docked, no trade, again", 40.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| report(world, "at the end"))
    .check("goods changed hands", |world| {
        let trades = world.resource::<Trades>().0;
        let read = format!("{trades} trades went through");
        kit::claim(trades > 0, read)
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Buy or sell `count` of an item the market lists now.
fn trade(world: &mut World, n: u32, count: u32, way: Way) {
    let Ok(view) = market_view(world) else {
        return;
    };
    let Some(row) = kit::pick(&view.rows, n, 0) else {
        return;
    };
    let buy = match way {
        Way::Buy => true,
        Way::Sell => false,
        Way::Both => kit::dice(n, 1) < 0.5,
    };
    let verb = if buy { "buy" } else { "sell" };
    let done = kit::sh(world, &format!("{verb} {count} {}", row.item));
    world.resource_mut::<Trades>().0 += u32::from(done);
}

fn set_the_traders_credits(world: &mut World, credits: u32) {
    let trader = kit::nearest_station(world).map(|(station, _)| station);
    let purse = trader.and_then(|trader| world.get_mut::<ShipCredits>(trader));
    if let Some(mut purse) = purse {
        purse.0 = credits;
    }
}

fn report(world: &mut World, when: &str) {
    let trades = world.resource::<Trades>().0;
    mark(world, format!("{when}: {trades} trades"));
}
