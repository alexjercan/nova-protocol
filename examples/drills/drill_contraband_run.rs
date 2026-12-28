//! drill_contraband_run: unmarked cores bought, carried past everybody and
//! sold, at every station in reach.
//!
//! A lawful civilization's market does not deal in contraband, any other one
//! does, and no civilization minds a pilot who carries it: the rule is on the
//! market alone. The player goes round the stations and asks each of them both
//! ways many times, flies a full hold close by the ships that guard them, and
//! buys a lawful station: a station of the player's own has no market, so every
//! deal there is refused, for cores and for honest goods. What it is after is a
//! lawful market that gives in, a deal that does not balance, and a
//! civilization that takes offence.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::deals::prelude::StationBuyCommand, prelude::*};

const CORES: &str = "base/UnmarkedCores";
/// An honest good, asked for beside the cores.
const HONEST: &str = "base/HullPlate";
const PURSE: u32 = 500_000;
/// A purse that buys a station.
const FAT_PURSE: u32 = 2_000_000_000;
/// Cores a station is stocked with, and those the hold starts a stop with.
const SHELF: u32 = 30;
const HOLD: u32 = 20;
/// Steps of deals at one stop.
const DEALS: u32 = 10;
/// How close the carrier passes a guard.
const CLOSE: Meters = Meters(400.0);

/// What the run counted.
#[derive(Resource, Default)]
struct Run {
    /// Deal steps left at the station of the moment.
    left: u32,
    /// Stops by station: is it lawful, and its deals in cores: asked, done.
    markets: BTreeMap<String, (bool, u32, u32)>,
    /// Refusals of a lawful market that were for the good itself.
    not_dealt: u32,
    /// Lawful stations that docked the carrier.
    docked_loaded: u32,
    /// Honest goods bought from lawful markets in between.
    honest: u32,
    guards: u32,
    turned: Vec<String>,
    /// Table relations that went down.
    falls: Vec<String>,
    /// The lawful station that was bought, and the deals it refused after that
    /// because the player's own station has no market.
    bought: Option<String>,
    no_market: u32,
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_contraband_run",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/scavenger",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Run>();
        app.init_resource::<kit::Round>();
        app.init_resource::<kit::DealBook>();
        app.add_observer(|change: On<RelationChanged>, mut run: ResMut<Run>| {
            let step = change.event().0;
            let fell = matches!(
                (step.from, step.to),
                (RelationType::Ally, RelationType::Neutral)
                    | (RelationType::Ally, RelationType::Enemy)
                    | (RelationType::Neutral, RelationType::Enemy)
            );
            if fell {
                run.falls.push(format!(
                    "{} {:?} to {:?}",
                    step.civilization.name(),
                    step.from,
                    step.to
                ));
            }
        });
    })
    .act("a guest at the station", 15.0, kit::watch_the_nodes)
    .act("asked at every market", 130.0, |world, beat| {
        if beat.every(0.4) {
            ask_round(world);
        }
    })
    .check("a lawful market never deals in cores", |world| {
        let run = world.resource::<Run>();
        let lawful = run.markets.values().filter(|market| market.0);
        let (stations, asked, done) = lawful.fold((0, 0, 0), |sum, market| {
            (sum.0 + 1, sum.1 + market.1, sum.2 + market.2)
        });
        let read = format!(
            "{stations} lawful stations asked {asked} times, {done} deals, {} refused as not \
             dealt in, {} honest buys, {} docks with cores aboard",
            run.not_dealt, run.honest, run.docked_loaded
        );
        kit::claim(
            stations >= 1
                && asked >= 8
                && done == 0
                && run.not_dealt == asked
                && run.honest >= 1
                && run.docked_loaded >= 1,
            read,
        )
    })
    .check("any other market deals both ways", |world| {
        let cores = ItemDesignId::from(CORES);
        let run = world.resource::<Run>();
        let open = run.markets.values().filter(|market| !market.0);
        let (stations, asked, done) = open.fold((0, 0, 0), |sum, market| {
            (sum.0 + 1, sum.1 + market.1, sum.2 + market.2)
        });
        let moved = world
            .resource::<kit::DealBook>()
            .goods
            .get(&cores)
            .copied()
            .unwrap_or_default();
        kit::claim(
            stations >= 1 && done >= 8 && done == asked && moved.0 > 0 && moved.1 > 0,
            format!(
                "{stations} open stations, {done} of {asked} deals, {} cores bought, {} sold",
                moved.0, moved.1
            ),
        )
    })
    .check("every deal balances", kit::the_deals_balance)
    .act("past the guards", 80.0, |world, beat| {
        // Two seconds beside each ship, long enough for a gun to open up.
        if beat.every(2.0) {
            pass_a_guard(world, beat.count(2.0));
        }
        if beat.every(0.5) {
            who_turned(world);
        }
    })
    .enter(|world| {
        kit::undock(world);
        fill_the_hold(world);
    })
    .check("nobody minds what the hold carries", |world| {
        let held = kit::held(world, &CORES.into());
        let run = world.resource::<Run>();
        let read = format!(
            "{} guards passed with {held} cores aboard, turned hostile {:?}, relations that \
             fell {:?}",
            run.guards, run.turned, run.falls
        );
        kit::claim(
            run.guards >= 10 && held > 0 && run.turned.is_empty() && run.falls.is_empty(),
            read,
        )
    })
    .act("a lawful station bought", 65.0, |world, beat| {
        if beat.every(0.5) {
            buy_a_lawful_station(world);
        }
    })
    .enter(|world| {
        let mut run = world.resource_mut::<Run>();
        run.faults.clear();
        run.left = 0;
    })
    .check("the player's own station has no market", |world| {
        let run = world.resource::<Run>();
        let read = format!(
            "{:?} bought, {} deals refused there for that, faults {:?}",
            run.bought,
            run.no_market,
            run.faults.first()
        );
        kit::claim(
            run.bought.is_some() && run.no_market >= 40 && run.faults.is_empty(),
            read,
        )
    })
    .check("every deal still balances", kit::the_deals_balance)
    .hold("an honest pilot again", 15.0)
    .enter(|world| kit::load_the_hold(world, &[]))
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn fill_the_hold(world: &mut World) {
    kit::load_the_hold(world, &[(CORES, HOLD)]);
}

/// Cores, plates and money on the station's side and room for more, so only
/// its rule refuses.
fn stock_the_station(world: &mut World, station: Entity) {
    let items = world.resource::<GameItems>().clone();
    if let Some(mut shelf) = world.get_mut::<ShipInventory>(station) {
        let capacity = shelf.capacity_g();
        *shelf = ShipInventory::restore(
            &items,
            capacity,
            [(CORES.into(), SHELF), (HONEST.into(), SHELF)],
        );
    }
    if let Some(mut purse) = world.get_mut::<ShipCredits>(station) {
        purse.0 = purse.0.max(PURSE);
    }
}

/// Go from station to station, and ask each one [`DEALS`] times.
fn ask_round(world: &mut World) {
    if world.resource::<Run>().left == 0 {
        if kit::held(world, &CORES.into()) == 0 {
            fill_the_hold(world);
        }
        let Some(id) = kit::tour(world) else {
            return;
        };
        let Some((station, _)) = kit::docked_at(world) else {
            return;
        };
        let lawful = world.get::<LawfulStationMarker>(station).is_some();
        stock_the_station(world, station);
        fill_the_hold(world);
        kit::set_credits(world, PURSE);
        let mut run = world.resource_mut::<Run>();
        run.left = DEALS;
        run.docked_loaded += u32::from(lawful);
        run.markets.entry(id).or_insert((lawful, 0, 0));
        return;
    }
    let Some((station, id)) = kit::docked_at(world) else {
        world.resource_mut::<Run>().left = 0;
        return;
    };
    let lawful = world.get::<LawfulStationMarker>(station).is_some();
    let step = world.resource::<Run>().left;
    world.resource_mut::<Run>().left -= 1;
    if lawful && step.is_multiple_of(5) {
        let honest = kit::deal(world, ItemTradeType::Buy, &HONEST.into(), 1);
        world.resource_mut::<Run>().honest += u32::from(matches!(honest, Some(Ok(_))));
        return;
    }
    // Two sold, then one bought: the hold never runs dry or over.
    let (trade, units) = match step % 3 {
        0 => (ItemTradeType::Buy, 1),
        1 => (ItemTradeType::Sell, 1),
        _ => (ItemTradeType::Sell, 2),
    };
    let Some(answer) = kit::deal(world, trade, &CORES.into(), units) else {
        return;
    };
    let not_dealt = answer
        .as_ref()
        .err()
        .is_some_and(|why| kit::refusal_name(why) == "NotDealt");
    if answer.is_err() && !not_dealt {
        mark(world, format!("{id}: {trade:?} {units}: {answer:?}"));
    }
    let mut run = world.resource_mut::<Run>();
    run.not_dealt += u32::from(lawful && not_dealt);
    if let Some(market) = run.markets.get_mut(&id) {
        market.1 += 1;
        market.2 += u32::from(answer.is_ok());
    }
}

/// The living generated ships and stations, but not the player's own.
fn guards(world: &mut World) -> Vec<(Entity, Vec3, Allegiance, String)> {
    let mut guards: Vec<(Entity, Vec3, Allegiance, String)> = world
        .query_filtered::<(Entity, &Transform, &Allegiance, &EntityId), (
            With<TraderMarket>,
            With<AISpaceshipMarker>,
            Without<NeutralizedMarker>,
        )>()
        .iter(world)
        .map(|(ship, at, side, id)| (ship, at.translation, *side, id.0.clone()))
        .collect();
    guards.sort_by(|a, b| a.3.cmp(&b.3));
    guards
}

fn pass_a_guard(world: &mut World, n: u32) {
    let calm: Vec<Entity> = guards(world)
        .into_iter()
        .filter(|(_, _, side, _)| *side != Allegiance::Enemy)
        .map(|(ship, ..)| ship)
        .collect();
    if calm.is_empty() || the_player(world).is_none() {
        // Nobody flies here: go where a station keeps its ships.
        kit::tour(world);
        return;
    }
    kit::undock(world);
    let ship = calm[n as usize % calm.len()];
    drill::encounter_range::park_off(world, ship, CLOSE);
    world.resource_mut::<Run>().guards += 1;
}

/// A civilization of the calm ones that reads the player as an enemy now.
fn who_turned(world: &mut World) {
    let civilizations: Vec<CivilizationId> = world
        .query_filtered::<&TraderMarket, With<AISpaceshipMarker>>()
        .iter(world)
        .map(|market| market.civilization)
        .collect();
    for civilization in civilizations {
        let seeded = seeded_relation(&civilization);
        let now = kit::relation_of(world, civilization);
        if now == RelationType::Enemy && seeded != RelationType::Enemy {
            let name = civilization.name();
            let mut run = world.resource_mut::<Run>();
            if !run.turned.contains(&name) {
                run.turned.push(name);
            }
        }
    }
}

/// Find a lawful station, buy it, and ask it for deals both ways.
fn buy_a_lawful_station(world: &mut World) {
    let bought = world.resource::<Run>().bought.clone();
    if let Some(id) = bought {
        if !kit::go_to_station(world, &id) {
            return;
        }
        for item in [CORES, HONEST] {
            for trade in [ItemTradeType::Buy, ItemTradeType::Sell] {
                let answer = kit::deal(world, trade, &item.into(), 2);
                let refused = matches!(&answer, Some(Err(why))
                    if kit::refusal_name(why) == "NotTrader");
                let mut run = world.resource_mut::<Run>();
                run.no_market += u32::from(refused);
                if !refused {
                    run.faults
                        .push(format!("{id}: {trade:?} {item} answered {answer:?}"));
                }
            }
        }
        return;
    }
    let lawful = world
        .resource::<Run>()
        .markets
        .iter()
        .find(|(_, market)| market.0)
        .map(|(id, _)| id.clone());
    let Some(id) = lawful else {
        return;
    };
    if !kit::go_to_station(world, &id) {
        return;
    }
    let Some((station, _)) = kit::docked_at(world) else {
        return;
    };
    if world.get::<OwnedStationMarker>(station).is_none() {
        kit::set_credits(world, FAT_PURSE);
        world.write_message(StationBuyCommand);
        return;
    }
    // The mark goes a frame after the deed.
    if world.get::<LawfulStationMarker>(station).is_none() {
        stock_the_station(world, station);
        fill_the_hold(world);
        kit::set_credits(world, PURSE);
        mark(world, format!("{id} is the player's"));
        world.resource_mut::<Run>().bought = Some(id);
    }
}
