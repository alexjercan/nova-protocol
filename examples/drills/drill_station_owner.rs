//! drill_station_owner: stations bought and run as a business.
//!
//! The player buys stations off allied civilizations, moves money in and out
//! of their books, buys production slots and runs recipes in them, and sends
//! the workers that came with them on patrols, into the fleet and to another
//! station. Crafts then run out of a station's storage, and a trader left
//! alone restocks while an owned station does not. What it is after is money
//! or stock made by a move, a run that pays twice, and a worker on two books.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{
    encounter_range::{body_wearing, park_player, the_player},
    kit, mark, Boot, Drill, DRILL_SEED,
};
use nova_protocol::{nova_interface::deals::prelude::StationBuyCommand, prelude::*};
use nova_world::prelude::WorldClock;

/// The purse for the deals: a station costs a few million.
const PURSE: u32 = 2_000_000_000;
/// What each station's balance is topped up to pay its workers with.
const FLOAT: i64 = 5_000_000;
/// The game clock's speed while slots and workers run.
const RUSH: f32 = 6.0;
/// How far the player goes for a station's cell to freeze: seven cells.
const AWAY: Vec3 = Vec3::new(224_000.0, 0.0, 0.0);
/// Play seconds a trader gets to restock: half a recovery.
const LEFT_ALONE: f64 = 900.0;

/// What the drill owns and counted.
#[derive(Resource, Default)]
struct Books {
    owned: Vec<GeneratedBodyId>,
    /// Buys refused for a short purse, and those that went through anyway.
    short: u32,
    short_paid: u32,
    /// The try in hand: the station, and the purse and balance before it.
    trying: Option<(GeneratedBodyId, u32, u32)>,
    transfers: u32,
    refused_transfers: u32,
    /// Patrols that started, and the fees they paid.
    runs: u32,
    fees: u64,
    /// The workers sent out that still have to pay, and the balance of their
    /// station in the last frame.
    sent: Vec<GeneratedBodyId>,
    balance: u32,
    released: u32,
    assigned: u32,
    moved: u32,
    /// Ore given to the slots, in units.
    ore: BTreeMap<GeneratedBodyId, u32>,
    /// Crafts out of storage.
    stored: u32,
    /// The trader left alone: its id and what it held of each item bought out.
    alone: Option<(String, Vec<(ItemDesignId, u32)>)>,
    /// What an owned station held when it was left.
    kept: Vec<(GeneratedBodyId, Vec<(ItemDesignId, u32)>)>,
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_station_owner",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/industrial",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Books>();
    })
    .act("a guest at the station", 15.0, kit::watch_the_nodes)
    .act("buy the stations", 50.0, |world, beat| {
        if beat.every(0.5) {
            buy_the_next(world);
        }
    })
    .check(
        "a station is sold for its price and never for less",
        |world| {
            let books = world.resource::<Books>();
            let read = format!(
                "{} stations bought, {} short buys refused, {} let through, faults {:?}",
                books.owned.len(),
                books.short,
                books.short_paid,
                books.faults
            );
            kit::claim(
                books.owned.len() >= 2
                    && books.short >= 2
                    && books.short_paid == 0
                    && books.faults.is_empty(),
                read,
            )
        },
    )
    .act("money in and out", 35.0, |world, beat| {
        if beat.every(0.2) {
            move_money(world, beat.count(0.2));
        }
    })
    .check("a transfer moves money and makes none", |world| {
        let books = world.resource::<Books>();
        let read = format!(
            "{} transfers, {} refused, faults {:?}",
            books.transfers, books.refused_transfers, books.faults
        );
        kit::claim(
            books.transfers >= 60 && books.refused_transfers >= 10 && books.faults.is_empty(),
            read,
        )
    })
    .act("slots at work", 55.0, |world, beat| {
        if beat.every(1.0) {
            for station in world.resource::<Books>().owned.clone() {
                command(world, StationLedgerCommand::Settle { station });
            }
        }
    })
    .enter(|world| {
        start_the_slots(world);
        kit::warp(world, RUSH);
    })
    .check("the slots turn ore into plates and lose none", |world| {
        let given = world.resource::<Books>().ore.clone();
        let mut lines = Vec::new();
        let mut right = !given.is_empty();
        for (station, ore) in given {
            let now = in_the_hold(world, &station, "base/IronOre");
            let plates = in_the_hold(world, &station, "base/IronPlate");
            right &= plates >= 8 && now + 2 * plates == ore;
            lines.push(format!(
                "{station}: {ore} ore is {now} ore and {plates} plates"
            ));
        }
        kit::claim(right, lines.join("; "))
    })
    .act("workers sent out", 130.0, |world, beat| {
        watch_the_fees(world);
        if beat.every(0.5) {
            send_the_workers(world, beat.count(0.5));
        }
    })
    .enter(|world| {
        stop_the_slots(world);
        world.resource_mut::<Books>().faults.clear();
    })
    .check(
        "a run pays its fee once, off the station's books",
        |world| {
            let books = world.resource::<Books>();
            let read = format!(
                "{} runs paid {} cr, faults {:?}",
                books.runs, books.fees, books.faults
            );
            kit::claim(
                books.runs >= 2 && books.fees > 0 && books.faults.is_empty(),
                read,
            )
        },
    )
    .check("a worker stands on one book or in the fleet", |world| {
        let (released, assigned, moved) = {
            let books = world.resource::<Books>();
            (books.released, books.assigned, books.moved)
        };
        let mut seen: BTreeMap<GeneratedBodyId, u32> = BTreeMap::new();
        for (_, ledger) in world.resource::<StationLedgers>().iter() {
            for worker in ledger.workers.keys() {
                *seen.entry(worker.clone()).or_default() += 1;
            }
        }
        let fleet: Vec<GeneratedBodyId> = world
            .query_filtered::<&GeneratedBodyId, With<PlayerFleetMarker>>()
            .iter(world)
            .cloned()
            .collect();
        for worker in fleet {
            *seen.entry(worker).or_default() += 1;
        }
        let twice = seen.values().filter(|count| **count > 1).count();
        kit::claim(
            released >= 1 && assigned >= 1 && moved >= 1 && twice == 0,
            format!(
                "{} workers, {twice} counted twice; {released} released, {assigned} assigned, \
                 {moved} moved",
                seen.len()
            ),
        )
    })
    .act("crafts out of storage", 40.0, |world, beat| {
        if beat.every(0.5) {
            craft_from_storage(world);
        }
    })
    .enter(|world| {
        world.resource_mut::<Books>().faults.clear();
        close_the_books(world);
    })
    .check("a craft takes its inputs out of the storage", |world| {
        let books = world.resource::<Books>();
        let read = format!("{} crafts, faults {:?}", books.stored, books.faults);
        kit::claim(books.stored >= 5 && books.faults.is_empty(), read)
    })
    .act("left alone", 30.0, |world, beat| {
        if beat.every(0.5) {
            leave_them_alone(world);
        }
    })
    .enter(|world| {
        kit::warp(world, 1.0);
        buy_a_trader_out(world);
    })
    .act("back to the trader", 30.0, |world, beat| {
        if beat.every(0.5) {
            let trader = world.resource::<Books>().alone.clone();
            if let Some((id, _)) = trader {
                kit::go_to_station(world, &id);
            }
        }
    })
    .enter(|world| world.resource_mut::<WorldClock>().play_seconds += LEFT_ALONE)
    .check("a trader left alone restocks what was bought", |world| {
        let Some((id, bought)) = world.resource::<Books>().alone.clone() else {
            return Err("no trader was bought out".to_string());
        };
        let Some(station) = kit::station_called(world, &id) else {
            return Err(format!("{id} never came back"));
        };
        let mut back = Vec::new();
        for (item, left) in bought {
            let now = world
                .get::<ShipInventory>(station)
                .map_or(0, |hold| hold.count(&item));
            if now > left {
                back.push(format!("{item} {left} to {now}"));
            }
        }
        kit::claim(!back.is_empty(), format!("{id}: {back:?}"))
    })
    .act("back to the own station", 30.0, |world, beat| {
        let kept = world.resource::<Books>().kept.first().cloned();
        if let Some((id, _)) = kept.filter(|_| beat.every(0.5)) {
            kit::go_to_station(world, &id.to_string());
        }
    })
    .check("an owned station gets nothing for free", |world| {
        let kept = world.resource::<Books>().kept.clone();
        let mut more = Vec::new();
        let mut read = 0;
        for (id, stock) in kept {
            // A cell that is still frozen has not restocked by definition.
            let Some(station) = body_wearing(world, &id) else {
                continue;
            };
            read += 1;
            let hold = world.get::<ShipInventory>(station);
            for (item, count) in stock {
                let now = hold.map_or(0, |hold| hold.count(&item));
                if now > count {
                    more.push(format!("{id}: {item} {count} to {now}"));
                }
            }
        }
        kit::claim(
            read > 0 && more.is_empty(),
            format!("{read} owned stations read, grown {more:?}"),
        )
    })
    .hold("nothing to run", 10.0)
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn command(world: &mut World, command: StationLedgerCommand) -> bool {
    match run_station_ledger_command(world, command.clone()) {
        Ok(()) => {
            world.flush();
            true
        }
        Err(why) => {
            debug!("drill: {command:?} refused: {why}");
            false
        }
    }
}

fn balance(world: &World, id: &GeneratedBodyId) -> Option<u32> {
    let station = body_wearing(world, id)?;
    world.get::<ShipCredits>(station).map(|credits| credits.0)
}

fn in_the_hold(world: &World, id: &GeneratedBodyId, item: &str) -> u32 {
    body_wearing(world, id)
        .and_then(|station| world.get::<ShipInventory>(station))
        .map_or(0, |hold| hold.count(&item.into()))
}

/// Buy the docked station: once with an empty purse, then with a full one.
/// Each step reads what the step before asked for.
fn buy_the_next(world: &mut World) {
    if world.resource::<Books>().owned.len() >= 3 {
        return;
    }
    let Some((station, name)) = kit::docked_at(world) else {
        kit::tour(world);
        return;
    };
    let Some(id) = world.get::<GeneratedBodyId>(station).cloned() else {
        return;
    };
    let owned = world.get::<OwnedStationMarker>(station).is_some();
    let trying = world.resource_mut::<Books>().trying.take();
    if let Some((tried, purse, theirs)) = trying {
        let paid = purse - kit::purse(world).min(purse);
        let mut faults = Vec::new();
        if purse < 1_000 {
            let mut books = world.resource_mut::<Books>();
            if owned {
                books.short_paid += 1;
            } else {
                books.short += 1;
            }
        } else if owned {
            // The price goes to the civilization, not to the station.
            if paid == 0 || balance(world, &tried) != Some(theirs) {
                faults.push(format!("{tried}: paid {paid} cr, balance {theirs} moved"));
            }
            mark(world, format!("bought {name} for {paid} cr"));
            world.resource_mut::<Books>().owned.push(tried);
        } else {
            faults.push(format!("{tried}: not sold for {purse} cr"));
        }
        world.resource_mut::<Books>().faults.extend(faults);
    }
    if owned {
        // The round counts this dock, then leaves for the next station.
        kit::tour(world);
        return;
    }
    let ally = kit::civilization_of(world, station);
    if let Some(civilization) = ally {
        if kit::relation_of(world, civilization) != RelationType::Ally {
            kit::set_relation(world, civilization, RelationType::Ally);
            return;
        }
    }
    let short = world.resource::<Books>().short <= world.resource::<Books>().owned.len() as u32;
    kit::set_credits(world, if short { 100 } else { PURSE });
    let theirs = balance(world, &id).unwrap_or(0);
    let purse = kit::purse(world);
    world.resource_mut::<Books>().trying = Some((id, purse, theirs));
    world.write_message(StationBuyCommand);
}

/// One transfer into or out of an owned station, sometimes of more than there
/// is, and the sum of both balances on both sides of it.
fn move_money(world: &mut World, n: u32) {
    let mut owned = world.resource::<Books>().owned.clone();
    let first = owned.first().cloned();
    // Far stations are frozen: only one that stands takes a transfer.
    owned.retain(|id| body_wearing(world, id).is_some());
    let Some(id) = kit::pick(&owned, n, 1).cloned() else {
        if let Some(id) = first {
            kit::go_to_station(world, &id.to_string());
        }
        return;
    };
    let Some(theirs) = balance(world, &id) else {
        return;
    };
    let own = kit::purse(world);
    let credits_cr = match n % 6 {
        0 => 10_000,
        1 => -5_000,
        2 => 1 + i64::from(own),
        3 => 123_457,
        4 => -1 - i64::from(theirs),
        _ => -77,
    };
    let done = command(
        world,
        StationLedgerCommand::Transfer {
            station: id.clone(),
            credits_cr,
        },
    );
    let (own_now, theirs_now) = (kit::purse(world), balance(world, &id).unwrap_or(0));
    let moved = if done { credits_cr } else { 0 };
    let right = i64::from(own_now) == i64::from(own) - moved
        && i64::from(theirs_now) == i64::from(theirs) + moved
        && (n % 6 != 2 && n % 6 != 4 || !done);
    let mut books = world.resource_mut::<Books>();
    if done {
        books.transfers += 1;
    } else {
        books.refused_transfers += 1;
    }
    if !right {
        books.faults.push(format!(
            "{id}: {credits_cr} cr, own {own} to {own_now}, theirs {theirs} to {theirs_now}"
        ));
    }
}

/// Buy two more slots at each station, at a wrong price first, and run the
/// smelter in one of them.
fn start_the_slots(world: &mut World) {
    kit::set_credits(world, PURSE);
    kit::sh(world, "cheats enable");
    for station in world.resource::<Books>().owned.clone() {
        for price_cr in [9_999, 10_000, 15_000] {
            let before = kit::purse(world);
            let bought = command(
                world,
                StationLedgerCommand::BuySlot {
                    station: station.clone(),
                    price_cr,
                },
            );
            let paid = before - kit::purse(world);
            if paid != if price_cr == 9_999 { 0 } else { price_cr } {
                mark(
                    world,
                    format!("{station}: slot at {price_cr}: {bought}, paid {paid}"),
                );
                world.resource_mut::<Books>().ore.clear();
                return;
            }
        }
        let Some(body) = body_wearing(world, &station) else {
            continue;
        };
        // Only the drill's ore, so the sums are exact.
        for item in ["base/IronOre", "base/IronPlate"] {
            let held = in_the_hold(world, &station, item);
            if held == 0 {
                continue;
            }
            if let Some(mut hold) = world.get_mut::<ShipInventory>(body) {
                hold.remove(&item.into(), held);
            }
        }
        if !kit::sh(world, &format!("give {station} base/IronOre 60")) {
            continue;
        }
        let made = command(
            world,
            StationLedgerCommand::Make {
                station: station.clone(),
                slot: 1,
                recipe: Some("base/iron_plate".into()),
            },
        );
        if made {
            world.resource_mut::<Books>().ore.insert(station, 60);
        }
    }
}

fn stop_the_slots(world: &mut World) {
    for station in world.resource::<Books>().owned.clone() {
        for slot in 0..3 {
            command(
                world,
                StationLedgerCommand::Make {
                    station: station.clone(),
                    slot,
                    recipe: None,
                },
            );
        }
        command(
            world,
            StationLedgerCommand::Transfer {
                station,
                credits_cr: FLOAT,
            },
        );
    }
}

/// The workers of the first owned station that stand in the world, with it.
fn the_crew(world: &World) -> Option<(GeneratedBodyId, Vec<GeneratedBodyId>)> {
    let station = world.resource::<Books>().owned.first()?.clone();
    let ledger = world.resource::<StationLedgers>().get(&station)?;
    let crew = ledger
        .workers
        .keys()
        .filter(|worker| body_wearing(world, worker).is_some())
        .cloned()
        .collect();
    Some((station, crew))
}

/// Read each frame who of the workers sent out has started its run, and that
/// its fee left the station's balance in that frame.
fn watch_the_fees(world: &mut World) {
    let Some(station) = world.resource::<Books>().owned.first().cloned() else {
        return;
    };
    let Some(now) = balance(world, &station) else {
        return;
    };
    let before = std::mem::replace(&mut world.resource_mut::<Books>().balance, now);
    let sent = world.resource::<Books>().sent.clone();
    let started: Vec<(GeneratedBodyId, u32)> = {
        let Some(ledger) = world.resource::<StationLedgers>().get(&station) else {
            return;
        };
        sent.into_iter()
            .filter_map(|id| {
                let record = ledger.workers.get(&id)?;
                (!record.due).then_some((id, record.fee_cr))
            })
            .collect()
    };
    if started.is_empty() {
        return;
    }
    let fees: u32 = started.iter().map(|(_, fee)| fee).sum();
    let paid = before.saturating_sub(now);
    let mut books = world.resource_mut::<Books>();
    books.runs += started.len() as u32;
    books.fees += u64::from(paid);
    if paid != fees {
        books
            .faults
            .push(format!("{started:?}: {before} cr is {now} cr"));
    }
    books
        .sent
        .retain(|id| !started.iter().any(|(paid, _)| paid == id));
}

/// A round of 125 steps, about a minute: the crew of a station on a patrol,
/// which flies home first and pays its fee there, then one of it home again,
/// into the fleet, back on the books, over to the other station.
fn send_the_workers(world: &mut World, n: u32) {
    // The crew has to stand around the player.
    let near = world.resource::<Books>().owned.first().cloned();
    if let Some(id) = near.filter(|id| body_wearing(world, id).is_none()) {
        kit::go_to_station(world, &id.to_string());
        return;
    }
    let Some((station, crew)) = the_crew(world) else {
        return;
    };
    let one = crew.first().cloned();
    match (n % 125, one) {
        (4, _) => {
            for worker in crew {
                let done = command(
                    world,
                    StationLedgerCommand::Job {
                        station: station.clone(),
                        worker: worker.clone(),
                        run: WorkerRunType::Patrol,
                    },
                );
                if done {
                    world.resource_mut::<Books>().sent.push(worker);
                }
            }
        }
        (108, Some(worker)) => {
            world.resource_mut::<Books>().sent.clear();
            command(
                world,
                StationLedgerCommand::Job {
                    station,
                    worker,
                    run: WorkerRunType::Idle,
                },
            );
        }
        (112, Some(worker)) => {
            let done = command(world, StationLedgerCommand::Release { station, worker });
            world.resource_mut::<Books>().released += u32::from(done);
        }
        (116, _) => {
            let ship = world
                .query_filtered::<Entity, (With<PlayerFleetMarker>, With<OwnedShipMarker>)>()
                .iter(world)
                .next();
            if let Some(ship) = ship {
                let done = command(
                    world,
                    StationLedgerCommand::Assign {
                        station,
                        ship,
                        run: WorkerRunType::Idle,
                    },
                );
                world.resource_mut::<Books>().assigned += u32::from(done);
            }
        }
        (120, Some(worker)) => {
            let to = world.resource::<Books>().owned.get(1).cloned();
            if let Some(to) = to {
                let done = command(
                    world,
                    StationLedgerCommand::Move {
                        station,
                        worker,
                        to,
                    },
                );
                world.resource_mut::<Books>().moved += u32::from(done);
            }
        }
        _ => {}
    }
}

/// Put the crew of the station at hand on Idle with empty holds, so nothing
/// more comes in, and write its stock down.
fn close_the_books(world: &mut World) {
    let Some((station, crew)) = the_crew(world) else {
        return;
    };
    for worker in crew {
        command(
            world,
            StationLedgerCommand::Job {
                station: station.clone(),
                worker: worker.clone(),
                run: WorkerRunType::Idle,
            },
        );
        let hold =
            body_wearing(world, &worker).and_then(|ship| world.get_mut::<ShipInventory>(ship));
        if let Some(mut hold) = hold {
            let stacks: Vec<(ItemDesignId, u32)> = hold
                .stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect();
            for (item, count) in stacks {
                hold.remove(&item, count);
            }
        }
    }
    let stock = body_wearing(world, &station)
        .and_then(|body| world.get::<ShipInventory>(body))
        .map(|hold| {
            hold.stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect()
        });
    if let Some(stock) = stock {
        world.resource_mut::<Books>().kept.push((station, stock));
    }
}

/// Docked at a trader with an empty hold and a stocked storage, craft plates:
/// the ore leaves the storage.
fn craft_from_storage(world: &mut World) {
    let docked = kit::docked_at(world)
        .filter(|(station, _)| world.get::<OwnedStationMarker>(*station).is_none());
    let Some((station, id)) = docked else {
        kit::tour(world);
        return;
    };
    if kit::crafts_queued(world) > 0 {
        return;
    }
    let items = world.resource::<GameItems>().clone();
    let ore = ItemDesignId::from("base/IronOre");
    kit::load_the_hold(world, &[]);
    let Some(mut storage) = world.get_mut::<StationStorage>(station) else {
        return;
    };
    if storage.count(&ore) < 4 {
        storage.add(&items, &ore, 8);
    }
    let before = storage.count(&ore);
    if !kit::sh(world, "craft base/iron_plate 2") {
        return;
    }
    let after = world
        .get::<StationStorage>(station)
        .map_or(0, |storage| storage.count(&ore));
    let mut books = world.resource_mut::<Books>();
    books.stored += 1;
    if after + 4 != before {
        books
            .faults
            .push(format!("{id}: four ore asked, storage {before} to {after}"));
    }
}

/// Empty the docked trader's shelves of what the hold has room for.
fn buy_a_trader_out(world: &mut World) {
    let docked = kit::docked_at(world)
        .filter(|(station, _)| world.get::<OwnedStationMarker>(*station).is_none());
    let Some((station, id)) = docked else {
        return;
    };
    kit::set_credits(world, PURSE);
    let mut bought = Vec::new();
    for (item, count) in kit::trader_stock(world) {
        kit::load_the_hold(world, &[]);
        let units = count.min(kit::room_for(world, &item));
        if units > 0
            && matches!(
                kit::deal(world, ItemTradeType::Buy, &item, units),
                Some(Ok(_))
            )
        {
            let left = world
                .get::<ShipInventory>(station)
                .map_or(0, |hold| hold.count(&item));
            bought.push((item, left));
        }
    }
    mark(world, format!("bought {} kinds out at {id}", bought.len()));
    let mut books = world.resource_mut::<Books>();
    books.alone = Some((id, bought));
}

/// Undock and stand so far off that every station's cell freezes.
fn leave_them_alone(world: &mut World) {
    if kit::docked_at(world).is_some() {
        kit::undock(world);
        return;
    }
    let trader = world.resource::<Books>().alone.clone();
    let Some((id, _)) = trader else {
        return;
    };
    if kit::station_called(world, &id).is_none() || the_player(world).is_none() {
        return;
    }
    if let Some(at) = kit::player_at(world) {
        park_player(
            world,
            Meters3(at.get() + AWAY),
            Vec3::X,
            MetersPerSecond(0.0),
        );
    }
}
