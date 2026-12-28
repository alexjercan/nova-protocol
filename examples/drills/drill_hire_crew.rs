//! drill_hire_crew: station workers hired as escorts, put to use and sent
//! home, at one station after the other.
//!
//! At each stop the player asks with an empty purse, hires until the fleet is
//! full, asks once more, and lets everybody go. Then two hires fight the
//! waves that come for them, and at last their shifts run out: with money in
//! the purse the hire goes on for one more fee, without it the worker goes
//! back to its station. What it is after is a fee paid twice or not at all, a
//! third escort, and a worker that is lost between fleet and station.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeSet;

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use drill::{
    encounter_range::{body_wearing, the_player},
    kit, mark, Boot, Drill, DRILL_SEED,
};
use nova_protocol::{nova_interface::deals::prelude::WorkerDealCommand, prelude::*};
use nova_world::prelude::WorldClock;

const PURSE: u32 = 10_000_000;
/// Hire rounds at one station before the next.
const ROUNDS: u32 = 2;
/// Escorts a fleet holds.
const CAP: usize = 2;
/// Steps with nobody to hire before the drill goes on.
const PATIENCE: u32 = 6;
/// Raiders of one wave.
const WAVE: u32 = 2;
/// How many times its health a hull gets that has to outlast the waves: a
/// station that falls has nobody left to hire.
const TOUGH: f32 = 50.0;

/// What an answer is read against on the next step.
enum Asked {
    /// With an empty purse.
    Poor,
    /// With money: the worker, and the fleet before it.
    Rich(GeneratedBodyId, usize),
    /// With the fleet full.
    Full,
    /// Everybody was dismissed.
    Home(Vec<GeneratedBodyId>),
}

#[derive(Resource, Default)]
struct Crew {
    asked: Option<Asked>,
    poor_done: bool,
    rounds: u32,
    waited: u32,
    leaving: bool,
    /// Stations whose workers were called off their runs.
    stood_by: BTreeSet<String>,
    hired: u32,
    fees: u64,
    dismissed: u32,
    refused_poor: u32,
    refused_full: u32,
    stations: BTreeSet<String>,
    /// Hulls that were made to last.
    tough: BTreeSet<Entity>,
    /// Hits and damage of hired guns on the raiders.
    hits: u32,
    damage: f32,
    waves: u32,
    /// Escorts whose next shift the purse of the moment covers.
    due: u32,
    renewed: u32,
    unpaid: u32,
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_hire_crew",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/military",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Crew>();
        app.init_resource::<kit::Round>();
        app.add_observer(count_the_hired_guns);
    })
    .act("a guest at the station", 15.0, kit::watch_the_nodes)
    .act("hired and let go", 130.0, |world, beat| {
        if beat.every(0.5) {
            hire_round(world);
        }
    })
    .check("a hire costs one shift's fee", |world| {
        let crew = world.resource::<Crew>();
        let read = format!(
            "{} hired for {} cr at {} stations, faults {:?}",
            crew.hired,
            crew.fees,
            crew.stations.len(),
            crew.faults
        );
        kit::claim(
            crew.hired >= 8 && crew.fees > 0 && crew.stations.len() >= 2 && crew.faults.is_empty(),
            read,
        )
    })
    .check("no money and no slot refuse a hire", |world| {
        let crew = world.resource::<Crew>();
        let read = format!(
            "{} refused for money, {} for a full fleet",
            crew.refused_poor, crew.refused_full
        );
        kit::claim(crew.refused_poor >= 3 && crew.refused_full >= 1, read)
    })
    .check("a dismissed worker is home again", |world| {
        let fleet = kit::count::<With<PlayerFleetMarker>>(world);
        let crew = world.resource::<Crew>();
        // Sent home on the last step, and not read yet.
        let on_the_way = match &crew.asked {
            Some(Asked::Home(ids)) if fleet == 0 => ids.len() as u32,
            _ => 0,
        };
        kit::claim(
            crew.dismissed >= 6 && crew.dismissed + on_the_way + fleet as u32 >= crew.hired,
            format!(
                "{} hired, {} sent home, {on_the_way} on the way, {fleet} with the player",
                crew.hired, crew.dismissed
            ),
        )
    })
    .act("under fire", 75.0, |world, beat| {
        if beat.every(0.5) {
            if kit::count::<With<PlayerFleetMarker>>(world) < CAP {
                hire_the_gunners(world);
            } else {
                kit::undock(world);
            }
        }
        if beat.every(10.0) && beat.t > 5.0 {
            send_a_wave(world);
        }
        if beat.every(5.0) {
            let state: Vec<String> = fleet(world)
                .into_iter()
                .map(|(escort, _)| kit::fighting_state(world, escort, "foe_"))
                .collect();
            let hits = world.resource::<Crew>().hits;
            mark(world, format!("{hits} hits by the escorts; {state:?}"));
        }
    })
    .enter(|world| {
        world.resource_mut::<Crew>().asked = None;
        kit::set_credits(world, PURSE);
    })
    .check("hired guns fire at who comes for the player", |world| {
        let crew = world.resource::<Crew>();
        let read = format!(
            "{} waves, {} hits for {:.0} health by the escorts",
            crew.waves, crew.hits, crew.damage
        );
        kit::claim(crew.waves >= 5 && crew.hits >= 20, read)
    })
    .act("the shifts run out", 80.0, |world, beat| {
        if beat.every(1.0) {
            run_a_shift_out(world, beat.count(1.0));
        }
    })
    .enter(|world| {
        for raider in kit::hulls_named(world, "foe_") {
            world.despawn(raider);
        }
        world.resource_mut::<Crew>().faults.clear();
    })
    .check("a shift that ends is paid or ends the hire", |world| {
        let crew = world.resource::<Crew>();
        let read = format!(
            "{} shifts renewed, {} hires ended unpaid, faults {:?}",
            crew.renewed, crew.unpaid, crew.faults
        );
        kit::claim(
            crew.renewed >= 4 && crew.unpaid >= 2 && crew.faults.is_empty(),
            read,
        )
    })
    .hold("alone again", 10.0)
    .enter(dismiss_all)
    .check("nobody follows the player any more", |world| {
        let fleet = kit::count::<With<PlayerFleetMarker>>(world);
        let contracts = kit::count::<With<HireContract>>(world);
        kit::claim(
            fleet == 0 && contracts == 0,
            format!("{fleet} escorts, {contracts} contracts"),
        )
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn fleet(world: &mut World) -> Vec<(Entity, GeneratedBodyId)> {
    world
        .query_filtered::<(Entity, &GeneratedBodyId), With<PlayerFleetMarker>>()
        .iter(world)
        .map(|(escort, id)| (escort, id.clone()))
        .collect()
}

fn on_offer(world: &mut World, station: Entity) -> Vec<Entity> {
    world
        .run_system_once(move |workers: StationWorkersOnOffer| workers.of(station))
        .unwrap_or_default()
}

/// Take the workers of `station` off their runs: only one that flies no
/// order, with an empty hold and purse, is for hire.
fn stand_the_workers_by(world: &mut World, station: Entity) {
    let Some(home) = world.get::<GeneratedBodyId>(station).cloned() else {
        return;
    };
    let items = world.resource::<GameItems>().clone();
    let mut workers = Vec::new();
    let mut roster = world.query::<(
        Entity,
        &mut StationAssignment,
        &mut ShipInventory,
        &mut ShipCredits,
    )>();
    for (worker, mut assignment, mut hold, mut purse) in roster.iter_mut(world) {
        if assignment.station != home {
            continue;
        }
        assignment.run = WorkerRunType::Idle;
        let capacity = hold.capacity_g();
        *hold = ShipInventory::restore(&items, capacity, []);
        purse.0 = 0;
        workers.push(worker);
    }
    for worker in &workers {
        cancel_ship_order(world, *worker);
    }
    mark(
        world,
        format!("{} workers stand by at {home}", workers.len()),
    );
}

/// One shift's fee of `worker`, as the Ships pane shows it.
fn fee_of(world: &World, worker: Entity) -> u32 {
    world
        .get::<ShipDesignSections>(worker)
        .map_or(0, |sections| {
            worker_hire_fee_cr(
                &STATION_ECONOMY,
                world.resource::<GameItems>(),
                world.resource::<GameRecipes>(),
                &sections.0,
            )
        })
}

fn dismiss_all(world: &mut World) {
    for (escort, _) in fleet(world) {
        world.write_message(HireDismissCommand { escort });
    }
}

/// Read what the last step asked for, then ask for the next thing.
fn hire_round(world: &mut World) {
    if world.resource::<Crew>().leaving {
        if kit::tour(world).is_none() {
            return;
        }
        let mut crew = world.resource_mut::<Crew>();
        crew.leaving = false;
        crew.rounds = 0;
        crew.waited = 0;
    }
    let Some((station, name)) = kit::docked_at(world) else {
        kit::dock_at_the_nearest_station(world);
        return;
    };
    if let Some(civilization) = kit::civilization_of(world, station) {
        if kit::relation_of(world, civilization) != RelationType::Ally {
            kit::set_relation(world, civilization, RelationType::Ally);
            return;
        }
    }
    if world.resource_mut::<Crew>().stood_by.insert(name.clone()) {
        stand_the_workers_by(world, station);
        return;
    }
    let escorts = fleet(world);
    read_the_answer(world, &escorts, &name);
    let offered = on_offer(world, station);
    let poor_done = world.resource::<Crew>().poor_done;
    let asked = match (offered.first(), escorts.len()) {
        (Some(worker), 0) if !poor_done => {
            kit::set_credits(world, 1);
            world.write_message(WorkerDealCommand { worker: *worker });
            world.resource_mut::<Crew>().poor_done = true;
            Some(Asked::Poor)
        }
        (Some(worker), CAP) => {
            kit::set_credits(world, PURSE);
            let asked = world.resource::<Crew>().rounds;
            // The full fleet is asked for once at each station.
            if asked == 0 && world.resource::<Crew>().waited == 0 {
                world.write_message(WorkerDealCommand { worker: *worker });
                world.resource_mut::<Crew>().waited = 1;
                Some(Asked::Full)
            } else {
                Some(send_home(world, &escorts))
            }
        }
        (Some(worker), held) => {
            let fee = fee_of(world, *worker);
            let id = world.get::<GeneratedBodyId>(*worker).cloned();
            // The purse that is left has to be the drill's sum less the fee.
            kit::set_credits(world, PURSE + fee);
            world.write_message(WorkerDealCommand { worker: *worker });
            id.map(|id| Asked::Rich(id, held))
        }
        (None, 0) => {
            let mut crew = world.resource_mut::<Crew>();
            crew.waited += 1;
            crew.leaving = crew.waited > PATIENCE;
            None
        }
        (None, _) => Some(send_home(world, &escorts)),
    };
    world.resource_mut::<Crew>().asked = asked;
}

fn send_home(world: &mut World, escorts: &[(Entity, GeneratedBodyId)]) -> Asked {
    dismiss_all(world);
    Asked::Home(escorts.iter().map(|(_, id)| id.clone()).collect())
}

fn read_the_answer(world: &mut World, escorts: &[(Entity, GeneratedBodyId)], station: &str) {
    let Some(asked) = world.resource_mut::<Crew>().asked.take() else {
        return;
    };
    let purse = kit::purse(world);
    let mut fault = None;
    match asked {
        Asked::Poor => {
            if escorts.is_empty() && purse == 1 {
                world.resource_mut::<Crew>().refused_poor += 1;
            } else {
                fault = Some(format!("hired with 1 cr at {station}"));
            }
        }
        Asked::Rich(id, held) => {
            let contract = escorts
                .iter()
                .find(|(_, escort)| *escort == id)
                .and_then(|(escort, _)| world.get::<HireContract>(*escort))
                .copied();
            match contract {
                // PURSE plus the fee went in, so PURSE is left.
                Some(contract) if purse == PURSE && escorts.len() == held + 1 => {
                    let mut crew = world.resource_mut::<Crew>();
                    crew.hired += 1;
                    crew.fees += u64::from(contract.fee_cr);
                    crew.stations.insert(station.to_string());
                }
                Some(contract) => {
                    fault = Some(format!(
                        "{id}: fee {} cr leaves {purse} of {PURSE} cr, fleet {} after {held}",
                        contract.fee_cr,
                        escorts.len()
                    ));
                }
                None => fault = Some(format!("{id}: not hired at {station}")),
            }
        }
        Asked::Full => {
            if escorts.len() == CAP && purse == PURSE {
                world.resource_mut::<Crew>().refused_full += 1;
            } else {
                fault = Some(format!("{} escorts after a full fleet", escorts.len()));
            }
        }
        Asked::Home(ids) => {
            for id in ids {
                let home = body_wearing(world, &id).is_some_and(|worker| {
                    world.get::<PlayerFleetMarker>(worker).is_none()
                        && world.get::<StationAssignment>(worker).is_some()
                });
                if home {
                    world.resource_mut::<Crew>().dismissed += 1;
                } else {
                    fault = Some(format!("{id}: not back at {station}"));
                }
            }
            let mut crew = world.resource_mut::<Crew>();
            crew.poor_done = false;
            crew.rounds += 1;
            crew.leaving = crew.rounds >= ROUNDS;
        }
    }
    world.resource_mut::<Crew>().faults.extend(fault);
}

/// Give `hull` health for the whole drill, once.
fn harden(world: &mut World, hull: Entity) {
    if world.resource_mut::<Crew>().tough.insert(hull) {
        kit::toughen(world, hull, TOUGH);
    }
}

/// Hire who carries the most guns, one a call. A worker whose hire ended is
/// back on its run, and is called off it when nobody else is left.
fn hire_the_gunners(world: &mut World) {
    let Some((station, _)) = kit::docked_at(world) else {
        kit::dock_at_the_nearest_station(world);
        return;
    };
    harden(world, station);
    if let Some(player) = the_player(world) {
        harden(world, player);
    }
    let offered = on_offer(world, station);
    let armed = offered
        .into_iter()
        .max_by_key(|worker| kit::parts_of::<TurretSectionMarker>(world, *worker).len());
    match armed {
        Some(worker) => {
            world.write_message(WorkerDealCommand { worker });
        }
        None => stand_the_workers_by(world, station),
    }
}

/// A pair of raiders comes in on the escorts.
fn send_a_wave(world: &mut World) {
    let escorts = fleet(world);
    for (escort, _) in &escorts {
        harden(world, *escort);
        // A worker for hire has an empty hold, so its guns never reload, and
        // it keeps the last fifth of a magazine for torpedoes.
        for gun in kit::parts_of::<TurretSectionMarker>(world, *escort) {
            if let Some(mut ammo) = world.get_mut::<SectionAmmo>(gun) {
                ammo.rounds = ammo.capacity;
            }
        }
    }
    // At a hire that can shoot back: some workers carry no gun.
    let Some(escort) = escorts
        .iter()
        .map(|(escort, _)| *escort)
        .find(|escort| !kit::parts_of::<TurretSectionMarker>(world, *escort).is_empty())
    else {
        return;
    };
    let Some(at) = world.get::<Transform>(escort).map(|at| at.translation) else {
        return;
    };
    let wave = world.resource::<Crew>().waves;
    for i in 0..WAVE {
        let off = kit::shell_point(wave * WAVE + i, 16, Meters(1_500.0));
        let at = Meters3(Meters3::from_engine(at).get() + off.get());
        let n = kit::next_number(world);
        let raider = kit::ai_ship(&format!("foe_{n}"), "base/raider", Allegiance::Enemy, at);
        kit::spawn(world, &raider);
    }
    world.resource_mut::<Crew>().waves += 1;
    kit::trim_the_wrecks(world, 20);
}

/// The damage climbs from the plate or section that was hit to the ship root,
/// where it is counted once.
fn count_the_hired_guns(
    hit: On<HealthApplyDamage>,
    rounds: Query<&ProjectileOwner>,
    hired: Query<(), (With<PlayerFleetMarker>, With<HireContract>)>,
    names: Query<&EntityId, With<SpaceshipRootMarker>>,
    mut crew: ResMut<Crew>,
) {
    let by_hired = hit
        .source
        .is_some_and(|source| hired.contains(rounds.get(source).map_or(source, |owner| owner.0)));
    let on_raider = names
        .get(hit.entity)
        .is_ok_and(|name| name.0.starts_with("foe_"));
    if by_hired && on_raider && hit.amount > 0.0 {
        crew.hits += 1;
        crew.damage += hit.amount;
    }
}

/// A round of eight steps: a full fleet, two shifts that are paid, one that
/// is not. The drill moves the play clock, a shift lasts an hour.
fn run_a_shift_out(world: &mut World, n: u32) {
    match n % 8 {
        0..=2 => {
            kit::set_credits(world, PURSE);
            if kit::count::<With<PlayerFleetMarker>>(world) < CAP {
                hire_the_gunners(world);
            }
        }
        3 | 5 => end_the_shift(world, true),
        4 | 6 => {
            // The step before left the purse the fees and one credit.
            let escorts = fleet(world).len() as u32;
            let purse = kit::purse(world);
            let mut crew = world.resource_mut::<Crew>();
            let due = std::mem::take(&mut crew.due);
            if due > 0 && escorts == due && purse == 1 {
                crew.renewed += due;
            } else if due > 0 {
                crew.faults
                    .push(format!("{escorts} of {due} escorts, {purse} cr left"));
            }
            if n % 8 == 6 {
                end_the_shift(world, false);
            }
        }
        _ => {
            let left = fleet(world).len() as u32;
            let mut crew = world.resource_mut::<Crew>();
            let due = std::mem::take(&mut crew.due);
            crew.unpaid += due.saturating_sub(left);
            if left > 0 {
                crew.faults.push(format!("{left} escorts fly unpaid"));
            }
        }
    }
}

/// Put the clock past the end of every shift, with a purse that covers the
/// next ones or with none.
fn end_the_shift(world: &mut World, paid: bool) {
    let contracts: Vec<HireContract> = world
        .query_filtered::<&HireContract, With<PlayerFleetMarker>>()
        .iter(world)
        .copied()
        .collect();
    if contracts.is_empty() {
        mark(world, "nobody to pay this round");
        return;
    }
    let fees: u32 = contracts.iter().map(|contract| contract.fee_cr).sum();
    let end = contracts
        .iter()
        .map(|contract| contract.ends_at)
        .fold(0.0, f64::max);
    kit::set_credits(world, if paid { fees + 1 } else { 0 });
    world.resource_mut::<WorldClock>().play_seconds = end + 1.0;
    world.resource_mut::<Crew>().due = contracts.len() as u32;
}
