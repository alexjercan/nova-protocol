//! drill_fleet_admiral: as many ships under the player's flag as the game
//! takes, ordered about and flown across sectors.
//!
//! The player buys its way to an owned station, gives each of its workers a
//! new order every second, hires the two escorts a fleet holds, and brings a
//! wing of friendly pilots along. Then the whole fleet crosses sectors, where
//! an escort either comes with its leader or is frozen behind it. What it is
//! after is the cost of the pilots, order systems that fight over one hull,
//! and an escort left in a cell that is gone.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use drill::{kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{
    nova_interface::{deals::prelude::WorkerDealCommand, pane::InterfacePaneType},
    prelude::*,
};
use nova_world::prelude::{WorldClock, WorldConfig};

/// The start role of the world.
const ROLE: &str = "base/military";
/// A purse that hires anybody.
const FAT_PURSE: u32 = 10_000_000;
/// Orders a worker takes from the shell.
const WORKER_ORDERS: [&str; 4] = ["mine", "trade", "patrol", "idle"];
/// The wing of friendly pilots: with their target search each one costs about
/// what a hostile does, so twelve is a large battle's half.
const WING: u32 = 12;
/// How far off the player the wing forms up.
const WING_RADIUS: Meters = Meters(900.0);
/// The hulls of the wing.
const WING_HULLS: [&str; 3] = ["base/interceptor", "base/raider", "base/patrol_picket"];

fn main() -> AppExit {
    Drill::new(
        "drill_fleet_admiral",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .hold("one ship", 20.0)
    .act("hire who is for hire", 50.0, |world, beat| {
        if beat.every(1.0) {
            kit::set_credits(world, FAT_PURSE);
            befriend_the_nearest_station(world);
            hire_a_worker(world);
        }
        // The Ships pane lists every offer; a worker comes home on the game
        // clock, so the pane is shut half the time.
        if beat.t % 6.0 < 3.0 {
            kit::open_pane(world, InterfacePaneType::Ships);
        } else {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .act("a station and its workers", 50.0, |world, beat| {
        if beat.every(0.5) {
            order_the_workers(world, beat.count(0.5));
        }
        if beat.every(10.0) {
            kit::open_pane(world, InterfacePaneType::Ships);
        } else if beat.t % 10.0 > 3.0 {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        report(world, "after the hires");
        kit::own_the_nearest_station(world);
    })
    .act("a wing forms up", 45.0, |world, beat| {
        if beat.every(2.0) && beat.count(2.0) < WING {
            raise_a_wingman(world, beat.count(2.0));
        }
        if beat.every(0.5) {
            order_the_fleet(world, beat.count(0.5));
        }
        kit::drive(world, "main_drive", beat.t % 6.0 < 2.0);
    })
    .enter(|world| {
        report(world, "with a station");
        kit::show(world, PauseStates::Unpaused);
        kit::go_to_open_space(world);
    })
    .act("the fleet crosses sectors", 60.0, |world, beat| {
        if beat.every(6.0) && world.contains_resource::<WorldConfig<NovaLayeredWorld>>() {
            kit::aim_at_the_next_sector(world, Meters(400.0), MetersPerSecond(300.0));
        }
        if beat.every(1.0) {
            order_the_fleet(world, beat.count(1.0));
            order_the_workers(world, beat.count(1.0));
        }
    })
    .enter(|world| {
        report(world, "with a wing");
        kit::release(world, "main_drive");
    })
    .act("the fleet fights", 45.0, |world, beat| {
        if beat.every(15.0) {
            kit::fire_encounter(world, "base/ambush");
        }
        if beat.every(2.0) {
            kit::sh(world, "cheats enable");
            kit::sh(world, "repair @player");
            order_the_fleet(world, beat.count(2.0));
        }
        kit::shoot(world, beat.t % 2.0 < 1.5);
    })
    .enter(|world| report(world, "after the crossings"))
    .act("the fleet stands down", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::get_back_in_flight(world, ROLE, false);
        }
    })
    .enter(|world| {
        kit::hold_fire(world);
        report(world, "at the end");
        for escort in fleet_ids(world) {
            kit::sh(world, &format!("fleet {escort} follow"));
        }
    })
    .check("the fleet holds what a fleet may", |world| {
        let escorts = kit::count::<With<PlayerFleetMarker>>(world);
        let most = FLEET_SIDES.len();
        let read = format!("{escorts} escorts, a fleet holds {most}");
        kit::claim(escorts <= most, read)
    })
    .check("one window of sectors stands", kit::one_window_stands)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Warm the nearest station's civilization to Ally, as jobs handed in do:
/// only an ally offers its workers.
fn befriend_the_nearest_station(world: &mut World) {
    let civilization = kit::nearest_station(world)
        .and_then(|(station, _)| world.get::<TraderMarket>(station))
        .map(|market| market.civilization);
    let now = world
        .get_resource::<WorldClock>()
        .map(|clock| clock.play_seconds);
    let (Some(civilization), Some(now)) = (civilization, now) else {
        return;
    };
    if let Some(mut relations) = world.get_resource_mut::<CivilizationRelations>() {
        let seeded = seeded_relation(&civilization);
        if relations.effective(&civilization, seeded, now) != RelationType::Ally {
            record_merit(&mut relations, civilization, now);
        }
    }
}

/// Ask to hire the first worker the nearest station offers.
fn hire_a_worker(world: &mut World) {
    let Some((station, _)) = kit::nearest_station(world) else {
        return;
    };
    let offered = world
        .run_system_once(move |workers: StationWorkersOnOffer| workers.of(station))
        .unwrap_or_default();
    if let Some(worker) = offered.first() {
        world.write_message(WorkerDealCommand { worker: *worker });
    }
}

/// Give every worker on the player's books its next order.
fn order_the_workers(world: &mut World, n: u32) {
    let workers: Vec<String> = kit::rows(world, "workers")
        .iter()
        .filter_map(|row| row.split_whitespace().next())
        .filter(|word| word.starts_with("sector_"))
        .map(str::to_string)
        .collect();
    for (lane, worker) in workers.iter().enumerate() {
        if let Some(order) = kit::pick(&WORKER_ORDERS, n, lane as u32) {
            kit::sh(world, &format!("worker {worker} {order}"));
        }
    }
}

/// The ids of the player's escorts.
fn fleet_ids(world: &mut World) -> Vec<String> {
    let mut ids: Vec<String> = world
        .query_filtered::<&EntityId, With<PlayerFleetMarker>>()
        .iter(world)
        .map(|id| id.0.clone())
        .collect();
    ids.sort();
    ids
}

/// Tell each escort to hold or to follow, turn about.
fn order_the_fleet(world: &mut World, n: u32) {
    for (at, escort) in fleet_ids(world).into_iter().enumerate() {
        let order = if (n as usize + at).is_multiple_of(2) {
            "hold"
        } else {
            "follow"
        };
        kit::sh(world, &format!("fleet {escort} {order}"));
    }
}

/// Bring up wingman `n` near the player.
fn raise_a_wingman(world: &mut World, n: u32) {
    let Some(own) = kit::player_at(world) else {
        return;
    };
    if !world.contains_resource::<NovaEventWorld>() {
        return;
    }
    let at = Meters3(own.get() + kit::shell_point(n, WING, WING_RADIUS).get());
    let hull = WING_HULLS[n as usize % WING_HULLS.len()];
    let wingman = kit::ai_ship(&format!("drill_wing_{n}"), hull, Allegiance::Player, at);
    kit::spawn(world, &wingman);
}

fn report(world: &mut World, when: &str) {
    let ships = kit::count::<With<SpaceshipRootMarker>>(world);
    let escorts = kit::count::<With<PlayerFleetMarker>>(world);
    let owned = kit::count::<With<OwnedShipMarker>>(world);
    mark(
        world,
        format!("{when}: {ships} hulls, {escorts} escorts, {owned} owned ships"),
    );
}
