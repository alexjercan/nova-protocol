//! drill_save_slots: four saved worlds played side by side, each left and
//! come back to in turn.
//!
//! Two of them share a seed, so only the save tells them apart. Every visit
//! reads the world against what it was when it was left, changes many things
//! in it (money, goods, research, a job, a relation, a hull with holes, a
//! place to stand), and leaves it for the next one. A fifth world is made and
//! deleted. What it is after is one world's goods in another, a thing that
//! does not come back, and a list of worlds that is not what is on disk.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::prelude::*;

/// The worlds: a seed and a role each. The first is the one the drill boots.
const SLOTS: [(u32, &str); 4] = [
    (DRILL_SEED, "base/bounty_hunter"),
    (42, "base/transport"),
    (13, "base/scavenger"),
    (DRILL_SEED, "base/pirate"),
];
/// Goods a visit puts into the hold.
const GOODS: [&str; 6] = [
    "base/IronOre",
    "base/Rations",
    "base/PdcRound",
    "base/HullPlate",
    "base/Medkit",
    "base/ResearchPack",
];
/// Changes one visit makes, half a second apart.
const CHANGES: u32 = 10;
/// Steps a load or a leave may take.
const PATIENCE: u32 = 90;
/// How far a hull at rest may stand from where it was left.
const DRIFT: Meters = Meters(200.0);

/// What a world is known by.
#[derive(Clone, Debug, PartialEq)]
struct Print {
    seed: u32,
    role: String,
    credits: u32,
    hold: Vec<(String, u32)>,
    /// The live sections and their health, in tenths.
    sections: BTreeMap<String, i64>,
    docked: Option<String>,
    at: Meters3,
    research: PlayerResearch,
    jobs: Vec<Job>,
    relations: Vec<(CivilizationId, RelationType)>,
    stations: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Arriving,
    Changing,
    Stopping,
    Leaving,
    Choosing,
}

#[derive(Default)]
struct Slot {
    name: Option<String>,
    print: Option<Print>,
    returns: u32,
}

/// The four worlds and where the drill stands.
#[derive(Resource, Default)]
struct Slots {
    slots: [Slot; 4],
    open: usize,
    stage: Stage,
    steps: u32,
    visits: u32,
    values: usize,
    faults: Vec<String>,
    spare: Option<String>,
}

fn main() -> AppExit {
    Drill::new("drill_save_slots", Boot::saved_world())
        .setup(|app| {
            app.init_resource::<Slots>();
        })
        .act("the first world", 15.0, kit::watch_the_nodes)
        .act("four worlds in turn", 190.0, |world, beat| {
            if beat.every(0.5) {
                go_round(world);
            }
        })
        .check("each world is made", |world| {
            let names: BTreeSet<String> = world
                .resource::<Slots>()
                .slots
                .iter()
                .filter_map(|slot| slot.name.clone())
                .collect();
            kit::claim(names.len() == SLOTS.len(), format!("worlds {names:?}"))
        })
        .act("and round again", 90.0, |world, beat| {
            if beat.every(0.5) {
                go_round(world);
            }
        })
        .check("a world comes back as it was left", |world| {
            let slots = world.resource::<Slots>();
            let returns: Vec<u32> = slots.slots.iter().map(|slot| slot.returns).collect();
            kit::claim(
                returns.iter().all(|count| *count >= 2) && slots.faults.is_empty(),
                format!(
                    "returns {returns:?}, {} values compared, wrong {:?}",
                    slots.values, slots.faults
                ),
            )
        })
        .act("the list of worlds", 30.0, |world, beat| {
            if beat.every(1.0) {
                make_and_delete(world, beat.count(1.0));
            }
        })
        .check("the list is what is on disk", |world| {
            let wanted: BTreeSet<String> = world
                .resource::<Slots>()
                .slots
                .iter()
                .filter_map(|slot| slot.name.clone())
                .collect();
            let spare = world.resource::<Slots>().spare.clone();
            let rows = worlds_view(world).map_err(|why| format!("{why:?}"))?;
            let listed: BTreeSet<String> = rows.iter().map(|row| row.name.clone()).collect();
            let refused: Vec<&WorldRowView> = rows
                .iter()
                .filter(|row| matches!(row.state, WorldRowStateType::Refused(_)))
                .collect();
            kit::claim(
                listed == wanted && refused.is_empty() && spare.is_some(),
                format!("listed {listed:?}, refused {refused:?}, {spare:?} was deleted"),
            )
        })
        .act("back in the first world", 15.0, |world, beat| {
            if beat.every(1.0) && kit::on_the_menu(world) {
                let name = world.resource::<Slots>().slots[0].name.clone();
                if let Some(name) = name {
                    if let Err(why) = run_world_load(world, &name) {
                        debug!("drill: the load waits: {why:?}");
                    }
                }
            }
        })
        .check("the first world is open", |world| {
            let open = world
                .get_resource::<WorldSaveSession>()
                .map(|session| session.name().to_string());
            let wanted = world.resource::<Slots>().slots[0].name.clone();
            kit::claim(
                open.is_some() && open == wanted && kit::playing(world),
                format!("{open:?} is open"),
            )
        })
        .check("one player ship flies", kit::one_player_flies)
        .run()
}

fn print_of(world: &mut World) -> Option<Print> {
    let player = the_player(world)?;
    let session = world.get_resource::<OpenWorldSession>()?;
    let (seed, role) = (session.seed, session.role.to_string());
    let sections = live_ship_sections(world, player)
        .into_iter()
        .filter_map(|section| {
            let id = world.get::<EntityId>(section)?.0.clone();
            let health = world.get::<Health>(section)?.current;
            Some((id, (health * 10.0).round() as i64))
        })
        .collect();
    let relations = world.resource::<CivilizationRelations>();
    Some(Print {
        seed,
        role,
        credits: kit::purse(world),
        hold: kit::hold_stock(world)
            .into_iter()
            .map(|(item, count)| (item.to_string(), count))
            .collect(),
        sections,
        docked: kit::docked_at(world).map(|(_, id)| id),
        at: kit::player_at(world)?,
        research: world.resource::<PlayerResearch>().clone(),
        jobs: world.resource::<Jobs>().held().to_vec(),
        relations: relations
            .entries()
            .map(|(civilization, record)| (*civilization, record.relation))
            .collect(),
        stations: world
            .resource::<Chart>()
            .stations()
            .iter()
            .map(|station| station.id.to_string())
            .collect(),
    })
}

/// What differs between the world that was left and the one that is back.
fn differences(left: &Print, back: &Print) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut see = |what: &str, same: bool, read: String| {
        if !same {
            wrong.push(format!("{what}: {read}"));
        }
    };
    see(
        "world",
        (left.seed, &left.role) == (back.seed, &back.role),
        format!("{} {} is {} {}", left.seed, left.role, back.seed, back.role),
    );
    see(
        "credits",
        left.credits == back.credits,
        format!("{} to {}", left.credits, back.credits),
    );
    see(
        "hold",
        left.hold == back.hold,
        format!("{:?} to {:?}", left.hold, back.hold),
    );
    let hurt: Vec<&String> = left
        .sections
        .iter()
        .filter(|(id, health)| back.sections.get(*id) != Some(health))
        .map(|(id, _)| id)
        .collect();
    see(
        "sections",
        hurt.is_empty() && left.sections.len() == back.sections.len(),
        format!(
            "{} to {}, changed {hurt:?}",
            left.sections.len(),
            back.sections.len()
        ),
    );
    see(
        "dock",
        left.docked == back.docked,
        format!("{:?} to {:?}", left.docked, back.docked),
    );
    let moved = left.at.distance(back.at).get();
    see("place", moved <= DRIFT.get(), format!("{moved:.0} m away"));
    // The play clock runs again before the world is read, and an empty queue
    // settles with it.
    let settled = PlayerResearch {
        settled_at: back.research.settled_at,
        ..left.research.clone()
    };
    see(
        "research",
        settled == back.research && left.research.settled_at <= back.research.settled_at,
        format!("{:?} to {:?}", left.research, back.research),
    );
    see(
        "jobs",
        left.jobs == back.jobs,
        format!("{} to {}", left.jobs.len(), back.jobs.len()),
    );
    see(
        "relations",
        left.relations == back.relations,
        format!("{:?} to {:?}", left.relations, back.relations),
    );
    // The window streams in again, and may find one more.
    see(
        "chart",
        back.stations.starts_with(&left.stations),
        format!("{:?} to {:?}", left.stations, back.stations),
    );
    wrong
}

fn go_on(world: &mut World, stage: Stage) {
    let mut slots = world.resource_mut::<Slots>();
    slots.stage = stage;
    slots.steps = 0;
}

/// One step of the round: read, change, leave, open the next.
fn go_round(world: &mut World) {
    let (open, stage, steps) = {
        let mut slots = world.resource_mut::<Slots>();
        slots.steps += 1;
        (slots.open, slots.stage, slots.steps)
    };
    if steps > PATIENCE {
        world
            .resource_mut::<Slots>()
            .faults
            .push(format!("world {open} stood still at {stage:?}"));
        go_on(world, Stage::Leaving);
        return;
    }
    match stage {
        Stage::Arriving => {
            let Some(name) = world
                .get_resource::<WorldSaveSession>()
                .filter(|session| !session.is_spent())
                .map(|session| session.name().to_string())
            else {
                return;
            };
            if !kit::playing(world) {
                return;
            }
            let Some(back) = print_of(world) else {
                return;
            };
            let left = world.resource_mut::<Slots>().slots[open].print.take();
            let new = left.is_none();
            // A new world docks the player a moment after the start.
            if new && back.docked.is_none() {
                world.resource_mut::<Slots>().slots[open].print = left;
                return;
            }
            // A clamp closes again a few frames after a load.
            let waits = left
                .as_ref()
                .is_some_and(|left| left.docked.is_some() && back.docked.is_none());
            if waits && steps < 8 {
                world.resource_mut::<Slots>().slots[open].print = left;
                return;
            }
            if let Some(left) = left {
                let wrong = differences(&left, &back);
                mark(
                    world,
                    format!("world {open} is back, {} differences", wrong.len()),
                );
                let mut slots = world.resource_mut::<Slots>();
                slots.slots[open].returns += 1;
                slots.values += left.sections.len() + left.hold.len() + left.relations.len() + 7;
                slots
                    .faults
                    .extend(wrong.into_iter().map(|what| format!("world {open} {what}")));
            }
            world.resource_mut::<Slots>().slots[open].name = Some(name);
            kit::show(world, PauseStates::Unpaused);
            kit::sh(world, "cheats enable");
            go_on(world, Stage::Changing);
        }
        Stage::Changing => {
            let visit = world.resource::<Slots>().visits;
            change_something(world, visit * CHANGES + steps, steps);
            if steps >= CHANGES {
                world.resource_mut::<Slots>().visits += 1;
                go_on(world, Stage::Stopping);
            }
        }
        Stage::Stopping => {
            // The clocks stand still behind the pause menu, so what is read
            // here is what the leave save writes.
            kit::show(world, PauseStates::Paused);
            if steps >= 2 {
                let print = print_of(world);
                world.resource_mut::<Slots>().slots[open].print = print;
                go_on(world, Stage::Leaving);
            }
        }
        Stage::Leaving => {
            if kit::on_the_menu(world) {
                world.resource_mut::<Slots>().open = (open + 1) % SLOTS.len();
                go_on(world, Stage::Choosing);
            } else {
                kit::leave_for_the_menu(world);
            }
        }
        Stage::Choosing => {
            let known = world.resource::<Slots>().slots[open].name.clone();
            match known {
                None => {
                    let (seed, role) = SLOTS[open];
                    kit::new_game(world, seed, role, true);
                    go_on(world, Stage::Arriving);
                }
                Some(name) => match run_world_load(world, &name) {
                    Ok(_) => go_on(world, Stage::Arriving),
                    Err(why) => debug!("drill: the load waits: {why:?}"),
                },
            }
        }
    }
}

/// One of the ten changes of a visit. `n` never repeats, so no two worlds
/// hold the same.
fn change_something(world: &mut World, n: u32, step: u32) {
    let dice = |lane| kit::dice(n, lane);
    match step {
        1 => kit::set_credits(world, 1_000 + (dice(1) * 90_000.0) as u32),
        2 => {
            let stock: Vec<(&str, u32)> = GOODS
                .iter()
                .enumerate()
                .filter(|(lane, _)| dice(10 + *lane as u32) < 0.6)
                .map(|(lane, item)| (*item, 1 + (dice(20 + lane as u32) * 3.0) as u32))
                .collect();
            kit::load_the_hold(world, &stock);
        }
        3 => {
            let open: Vec<ResearchNodeDesignId> = world
                .resource::<GameResearchTree>()
                .iter()
                .map(|node| node.id.clone())
                .filter(|node| !world.resource::<PlayerResearch>().holds(node))
                .collect();
            if let Some(node) = kit::pick(&open, n, 3) {
                let line = format!("research unlock {node}");
                kit::sh(world, &line);
            }
        }
        4 => {
            kit::sh(world, "job accept 1");
        }
        5 => {
            let kept =
                kit::docked_at(world).and_then(|(station, _)| kit::civilization_of(world, station));
            if let Some(civilization) = kept {
                let relation = if dice(4) < 0.5 {
                    RelationType::Ally
                } else {
                    RelationType::Neutral
                };
                kit::set_relation(world, civilization, relation);
            }
        }
        6 | 7 => {
            let ids = kit::section_ids(world);
            if let Some(id) = kit::pick(&ids, n, 5) {
                let line = format!(
                    "section @player damage {id} {}",
                    5 + (dice(6) * 20.0) as u32
                );
                kit::sh(world, &line);
            }
        }
        8 => {
            if dice(7) < 0.5 {
                kit::undock(world);
            } else {
                kit::dock_at_the_nearest_station(world);
            }
        }
        9 if kit::docked_at(world).is_none() && dice(8) < 0.7 => {
            kit::go_to_open_space(world);
        }
        _ => {}
    }
}

/// On the menu: a world is made on disk, seen in the list and deleted, over
/// and over.
fn make_and_delete(world: &mut World, n: u32) {
    if !kit::on_the_menu(world) {
        kit::leave_for_the_menu(world);
        return;
    }
    let Some(root) = nova_assets::storage::worlds_root() else {
        return;
    };
    let name = format!("Spare {n}");
    let made = match create_world(&root, &name) {
        Ok((folder, lock)) => {
            // The lock has to go before the folder can.
            drop(lock);
            folder.slug
        }
        Err(why) => {
            mark(world, format!("no spare world: {why}"));
            return;
        }
    };
    if let Err(why) = delete_world(&root, &made) {
        mark(world, format!("{made} is not deleted: {why}"));
        return;
    }
    world.resource_mut::<Slots>().spare = Some(name);
}
