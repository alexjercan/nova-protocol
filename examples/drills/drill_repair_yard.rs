//! drill_repair_yard: a docked hull damaged and mended, section by section,
//! again and again.
//!
//! The player's patrol ship stays at its station. Plates are bought from the
//! station's own shelf, sections of every kind are dented by different
//! amounts, and each is mended by the plate job the Hull pane queues: one at a
//! time, six side by side, and the whole hull at once. Then blocks are shot
//! off and rebuilt for parts. Every job is read before and after: the health
//! that came back, the plates that left the hold and the credits that paid
//! for them.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeSet;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::prelude::*;

/// The start role of the world.
const ROLE: &str = "base/military";
const PLATE: &str = "base/HullPlate";
/// Plates the hold is brought to before a round, and the most one buy takes.
const RACK: u32 = 40;
/// What the station's shelf is brought back to.
const SHELF: u32 = 60;
/// How close a repaired health has to be to the planned one.
const EXACT: f32 = 0.5;
/// What a block costs to rebuild.
const PARTS: [&str; 3] = ["base/Frame", "base/Panel", "base/ArmorPlate"];
/// What the id of a hull block starts with, on the hull [`ROLE`] flies.
const BLOCK: &str = "plate_";

/// One section under repair.
struct Case {
    id: String,
    dented: f32,
    /// The health the job ends at.
    planned: f32,
}

/// The work of the yard.
#[derive(Resource, Default)]
struct Yard {
    open: Vec<Case>,
    /// Jobs read, and those that ended at the planned health.
    read: u32,
    right: u32,
    /// Health that came back.
    healed: f32,
    /// Plates the jobs were given.
    queued: u32,
    refused: u32,
    /// The classes of section that were mended.
    kinds: BTreeSet<String>,
    /// Plates the hold had at first and those it got.
    came: u32,
    /// Blocks shot off, and those that stand again.
    lost: Vec<String>,
    cut: u32,
    rebuilt: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_repair_yard",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Yard>();
        kit::keep_the_repair_log(app);
    })
    .hold("docked, whole", 12.0)
    .act("one section at a time", 72.0, |world, beat| {
        const ROUND: f32 = 6.0;
        let round = beat.count(ROUND);
        if beat.every(ROUND) {
            buy_plates(world);
            dent(world, round as usize, 1, 120.0);
        }
        if kit::moment(beat, ROUND, 0.5) {
            mend(world);
        }
        if kit::moment(beat, ROUND, 5.5) {
            read_the_cases(world);
        }
    })
    .enter(|world| {
        kit::sh(world, "cheats enable");
        kit::sh(world, "credits @player set 500000");
        let aboard = kit::on_hand(world, PLATE);
        world.resource_mut::<Yard>().came = aboard;
    })
    .check("each section was mended as planned", every_job_right)
    .act("six sections side by side", 90.0, |world, beat| {
        // Up to three plates of 4 s each.
        const ROUND: f32 = 15.0;
        let round = beat.count(ROUND);
        if beat.every(ROUND) {
            buy_plates(world);
            dent(world, 6 * round as usize, 6, 130.0);
        }
        if kit::moment(beat, ROUND, 0.5) {
            mend(world);
        }
        if kit::moment(beat, ROUND, 14.0) {
            read_the_cases(world);
        }
    })
    .check("side by side they end as planned", every_job_right)
    .act("the whole hull at once", 60.0, |world, beat| {
        const ROUND: f32 = 20.0;
        if beat.every(ROUND) {
            buy_plates(world);
            dent(world, 0, usize::MAX, 30.0);
        }
        if kit::moment(beat, ROUND, 0.5) {
            mend(world);
        }
        if kit::moment(beat, ROUND, 9.0) {
            read_the_cases(world);
        }
    })
    .check("every kind of section was mended", |world| {
        let sections = kit::section_ids(world).len();
        let yard = world.resource::<Yard>();
        let read = format!(
            "{} jobs on {} kinds of section {:?}, {sections} sections on the hull",
            yard.read,
            yard.kinds.len(),
            yard.kinds
        );
        kit::claim(yard.kinds.len() >= 5 && yard.read as usize > sections, read)
    })
    .check("the plates that were fitted were spent", |world| {
        let left = kit::on_hand(world, PLATE);
        let log = world.resource::<kit::RepairLog>();
        let yard = world.resource::<Yard>();
        let read = format!(
            "{} plates came, {} fitted, {left} left; {:.0} health came back; {}",
            yard.came,
            log.plates,
            yard.healed,
            log.read()
        );
        kit::claim(
            log.plates > 40 && yard.queued == log.plates && yard.came == log.plates + left,
            read,
        )
    })
    .check("the station was paid", |world| {
        let paid = world.get_resource_or_init::<kit::DealBook>().paid;
        let balance = kit::the_deals_balance(world);
        balance.and_then(|read| kit::claim(paid > 0, format!("{paid} credits paid: {read}")))
    })
    .act("blocks shot off and rebuilt", 70.0, |world, beat| {
        const ROUND: f32 = 10.0;
        if beat.every(ROUND) {
            kit::stock(world, &PARTS, 6);
            shoot_blocks_off(world, beat.count(ROUND));
        }
        if kit::moment(beat, ROUND, 1.0) {
            let lost = lost_sections(world);
            let mut yard = world.resource_mut::<Yard>();
            yard.cut += lost.len() as u32;
            yard.lost = lost;
        }
        if kit::moment(beat, ROUND, 1.5) {
            rebuild(world);
        }
        if kit::moment(beat, ROUND, 9.0) {
            read_the_rebuilds(world);
        }
    })
    .check("the lost blocks stand again", |world| {
        let yard = world.resource::<Yard>();
        let read = format!("{} of {} lost blocks rebuilt", yard.rebuilt, yard.cut);
        kit::claim(yard.cut >= 10 && yard.rebuilt == yard.cut, read)
    })
    .hold("whole again", 12.0)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Bring the hold up to [`RACK`] plates off the station's shelf, at its price.
fn buy_plates(world: &mut World) {
    let Some((_, station)) = kit::docked_at(world) else {
        mark(world, "not docked, so no plates");
        return;
    };
    let shelf = kit::trader_stock(world)
        .into_iter()
        .find(|(item, _)| *item == PLATE.into())
        .map_or(0, |(_, count)| count);
    if shelf < SHELF {
        kit::sh(world, &format!("give {station} {PLATE} {}", SHELF - shelf));
    }
    let before = kit::on_hand(world, PLATE);
    let short = RACK.saturating_sub(before);
    if short > 0 {
        kit::deal(world, ItemTradeType::Buy, &PLATE.into(), short);
    }
    let after = kit::on_hand(world, PLATE);
    world.resource_mut::<Yard>().came += after - before;
}

/// Take up to `most` health off `count` sections from number `first` on. A
/// section keeps a third of its health, so none is lost.
fn dent(world: &mut World, first: usize, count: usize, most: f32) {
    let ids = kit::section_ids(world);
    let count = count.min(ids.len());
    let mut open = Vec::with_capacity(count);
    for i in 0..count {
        let id = &ids[(first + i) % ids.len()];
        let Some((health, _)) = kit::own_health(world, id) else {
            continue;
        };
        // From a third of the most up, so the plates a job takes differ.
        let share = 1.0 / 3.0 + (i % 3) as f32 / 3.0;
        let hit = (most * share).min(health * 0.66).floor();
        if kit::sh(world, &format!("section @player damage {id} {hit}")) {
            open.push(Case {
                id: id.clone(),
                dented: 0.0,
                planned: 0.0,
            });
        }
    }
    world.resource_mut::<Yard>().open = open;
}

/// Queue the plate job of every dented section, and note where it must end.
fn mend(world: &mut World) {
    let mut open = std::mem::take(&mut world.resource_mut::<Yard>().open);
    let mut stock = kit::on_hand(world, PLATE);
    open.retain_mut(|case| {
        let Some(section) = kit::own_section(world, &case.id) else {
            return false;
        };
        let Some((health, max)) = kit::own_health(world, &case.id) else {
            return false;
        };
        let rule = world
            .get::<SectionBuildConfig>(section)
            .map(|build| build.0.base.id.clone())
            .map(|part| resolve_repair_rule(&part, world.get_resource::<GameHullRepairs>()));
        let Some((_, per_plate, _)) = rule else {
            return false;
        };
        // Jobs side by side share the hold: one that finds it empty stops.
        if ((max - health) / per_plate).ceil() as u32 > stock {
            return false;
        }
        match kit::repair_with_plates(world, &case.id) {
            Ok(plates) => {
                stock -= plates;
                case.dented = health;
                case.planned = max.min(health + plates as f32 * per_plate);
                let kind = world
                    .get::<SectionBuildConfig>(section)
                    .map(|build| build.0.base.id.clone())
                    .unwrap_or_default();
                let mut yard = world.resource_mut::<Yard>();
                yard.queued += plates;
                yard.kinds.insert(kind);
                true
            }
            Err(why) => {
                mark(world, format!("no job on {}: {why}", case.id));
                world.resource_mut::<Yard>().refused += 1;
                false
            }
        }
    });
    world.resource_mut::<Yard>().open = open;
}

/// Read every open case: its section is back at the planned health.
fn read_the_cases(world: &mut World) {
    let open = std::mem::take(&mut world.resource_mut::<Yard>().open);
    for case in open {
        let health = kit::own_health(world, &case.id).map_or(0.0, |(health, _)| health);
        let right = (health - case.planned).abs() < EXACT;
        if !right {
            mark(
                world,
                format!(
                    "{}: {:.0} health, dented to {:.0}, planned {:.0}",
                    case.id, health, case.dented, case.planned
                ),
            );
        }
        let mut yard = world.resource_mut::<Yard>();
        yard.read += 1;
        yard.right += u32::from(right);
        yard.healed += health - case.dented;
    }
}

fn every_job_right(world: &mut World) -> Result<String, String> {
    let yard = world.resource::<Yard>();
    let read = format!(
        "{} of {} jobs ended at the planned health, {} refused, {:.0} health back",
        yard.right, yard.read, yard.refused, yard.healed
    );
    kit::claim(
        yard.read >= 10 && yard.right == yard.read && yard.refused == 0,
        read,
    )
}

/// Shoot two hull blocks off, none that holds another section on.
fn shoot_blocks_off(world: &mut World, round: u32) {
    for lane in 0..2 {
        let Some(player) = the_player(world) else {
            return;
        };
        let blocks: Vec<Entity> = kit::spare_sections(world, player)
            .into_iter()
            .filter(|section| {
                world
                    .get::<EntityId>(*section)
                    .is_some_and(|id| id.0.starts_with(BLOCK))
            })
            .collect();
        if let Some(block) = kit::pick(&blocks, round, lane) {
            kit::kill(world, *block);
        }
    }
}

/// Order each lost design section again.
fn rebuild(world: &mut World) {
    for id in lost_sections(world) {
        if !kit::sh(world, &format!("section @player rebuild {id}")) {
            mark(world, format!("no rebuild of {id}"));
        }
    }
}

fn read_the_rebuilds(world: &mut World) {
    let live = kit::section_ids(world);
    let lost = std::mem::take(&mut world.resource_mut::<Yard>().lost);
    let back = lost.iter().filter(|id| live.contains(id)).count();
    world.resource_mut::<Yard>().rebuilt += back as u32;
}

/// The sections of the player's design that no longer stand.
fn lost_sections(world: &mut World) -> Vec<String> {
    let live = kit::section_ids(world);
    the_player(world)
        .and_then(|player| world.get::<ShipDesignSections>(player))
        .map(|design| {
            design
                .0
                .iter()
                .map(|section| section.id.clone())
                .filter(|id| !live.contains(id))
                .collect()
        })
        .unwrap_or_default()
}
