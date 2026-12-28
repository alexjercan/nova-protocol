//! drill_section_shuffle: sections of every kind bolted on, taken off, moved
//! and swapped, round after round.
//!
//! The player's patrol ship stays docked with all research done. Each round
//! takes the next part of the catalog, mounts it where it fits, takes it off,
//! mounts it somewhere else, and swaps it for the next part in the same place.
//! There is no verb that moves a section, so a move is a removal and an add,
//! as in the Hull pane. A docking port needs room for the largest hull there
//! is, so the ship's two collars leave no place for a third: its free one goes
//! off, and ports of both kinds take turns in its place. After every step the hull is held to its design: the
//! same sections, all in one piece, and the mass their configs and the plating
//! over them add up to.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::{ColliderMassProperties, ColliderOf, ComputedMass};
use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{
    nova_interface::hull::{LostSectionRemoveCommand, SectionDeleteCommand},
    prelude::*,
};

/// The start role of the world.
const ROLE: &str = "base/military";
/// The parts, one of each kind next to another kind.
const PARTS: [&str; 22] = [
    "base/light_hull_section",
    "base/pdc_kinetic_turret_section",
    "base/basic_thruster_section",
    "base/torpedo_section",
    "base/basic_controller_section",
    "base/mining_beam_section",
    "base/cargo_intake_section",
    "base/railgun_lance_section",
    "base/reinforced_hull_section",
    "base/pdc_pierce_turret_section",
    "base/lance_torpedo_section",
    "base/armoured_controller_section",
    "base/long_mining_beam_section",
    "base/truss_hull_section",
    "base/pdc_twin_kinetic_turret_section",
    "base/dart_torpedo_section",
    "base/cargo_hull_section",
    "base/heavy_railgun_section",
    "base/pdc_twin_pierce_turret_section",
    "base/tank_hull_section",
    "base/solar_panel_section",
    "base/capital_bulkhead_section",
];
/// The docking ports: one shape, two capture gates.
const PORTS: [&str; 2] = [
    "base/wide_docking_port_section",
    "base/docking_port_section",
];
/// What any one of [`PARTS`] or [`PORTS`] is built from, and more.
const LOT: [(&str, u32); 8] = [
    ("base/Frame", 3),
    ("base/Panel", 4),
    ("base/ArmorPlate", 2),
    ("base/Circuit", 2),
    ("base/Mechanism", 3),
    ("base/Capacitor", 3),
    ("base/Composite", 2),
    ("base/Nozzle", 2),
];
/// The sockets of a boxy section.
const SOCKETS: [&str; 6] = [
    "positive_y",
    "negative_y",
    "positive_z",
    "negative_z",
    "positive_x",
    "negative_x",
];
/// What the id of a hull block starts with, on the hull [`ROLE`] flies.
const BLOCK: &str = "plate_";
/// Places one frame tries for a part: each try plans the whole refit.
const TRIES: usize = 12;
/// How far the mass may stand off the design's, as a share of it.
const EXACT: f32 = 0.01;
/// Blocks in one stack of the stacking act.
const STACK: usize = 8;

/// The work of the yard.
#[derive(Resource, Default)]
struct Shuffle {
    /// The part that is off or on its way, and the section it became.
    part: usize,
    on: Option<String>,
    /// How many places were tried for it.
    cursor: usize,
    /// Places that took a part, by part.
    homes: BTreeMap<&'static str, BTreeSet<(String, &'static str)>>,
    added: u32,
    removed: u32,
    /// Parts no place took.
    homeless: BTreeSet<&'static str>,
    /// Why the places tried for the part of the moment were refused.
    refusals: BTreeMap<String, u32>,
    kinds: BTreeSet<&'static str>,
    /// How often each kind of port went on.
    ports: BTreeMap<&'static str, u32>,
    /// Steps read, and those where hull and design agreed.
    read: u32,
    right: u32,
    /// The stack of the stacking act.
    stack: Vec<String>,
    /// Blocks shot off and struck from the design.
    struck: u32,
    shot: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_section_shuffle",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Shuffle>();
    })
    .hold("docked, whole", 12.0)
    .enter(kit::know_everything)
    .check("the hull agrees with its design", agree)
    .act("every part on and off", 100.0, |world, beat| {
        const ROUND: f32 = 4.0;
        if beat.every(ROUND) {
            next_part(world);
        }
        // Half of a round to find a place, then off, then read again.
        if beat.t % ROUND < 1.8 {
            mount(world);
        }
        if kit::moment(beat, ROUND, 2.2) {
            read_the_hull(world);
            take_off(world);
        }
        if kit::moment(beat, ROUND, 3.2) {
            read_the_hull(world);
        }
    })
    .check("every kind of section went on", |world| {
        let shuffle = world.resource::<Shuffle>();
        let read = format!(
            "{} added and {} removed, {} kinds {:?}, no place for {:?}",
            shuffle.added,
            shuffle.removed,
            shuffle.kinds.len(),
            shuffle.kinds,
            shuffle.homeless
        );
        kit::claim(
            shuffle.kinds.len() == 8 && shuffle.added >= 20 && shuffle.removed == shuffle.added,
            read,
        )
    })
    .check("hull and design agreed at each step", always_agreed)
    .act("one port for another", 44.0, |world, beat| {
        const ROUND: f32 = 4.0;
        if beat.every(ROUND) {
            world.resource_mut::<Shuffle>().cursor = 0;
        }
        let round = beat.count(ROUND) as usize;
        // The first round takes the ship's own free port off.
        if round > 0 && beat.t % ROUND < 1.8 {
            mount_a_port(world, PORTS[round % PORTS.len()]);
        }
        if kit::moment(beat, ROUND, 2.2) {
            read_the_hull(world);
            take_off(world);
        }
        if kit::moment(beat, ROUND, 3.2) {
            read_the_hull(world);
        }
    })
    .enter(|world| {
        let port = free_port(world);
        if port.is_none() {
            mark(world, "no port of the ship is free");
        }
        world.resource_mut::<Shuffle>().on = port;
    })
    .check("a port takes the place of a port", |world| {
        let ports = world.resource::<Shuffle>().ports.clone();
        always_agreed(world).and_then(|read| {
            kit::claim(
                PORTS
                    .iter()
                    .all(|part| ports.get(part).is_some_and(|times| *times >= 4)),
                format!("{ports:?}; {read}"),
            )
        })
    })
    .act("moved and swapped", 100.0, |world, beat| {
        const ROUND: f32 = 5.0;
        if beat.every(ROUND) {
            next_part(world);
        }
        // On, off, on in another place, off, and the next part there.
        for (step, at) in [0.0, 1.0, 2.0, 3.0, 4.0].into_iter().enumerate() {
            let into = beat.t % ROUND;
            if step % 2 == 0 && into >= at && into < at + 0.8 {
                mount(world);
            }
            if step % 2 == 1 && kit::moment(beat, ROUND, at) {
                read_the_hull(world);
                take_off(world);
                if step == 3 {
                    next_part(world);
                }
            }
        }
        if kit::moment(beat, ROUND, 4.85) {
            read_the_hull(world);
            take_off(world);
        }
    })
    .check("a moved section keeps the hull right", always_agreed)
    .act("stacked and unstacked", 60.0, |world, beat| {
        const ROUND: f32 = 10.0;
        if beat.every(ROUND) {
            world.resource_mut::<Shuffle>().stack.clear();
        }
        if beat.every(0.5) {
            // The mass of an add is weighed on the next physics step, so each
            // reading is of the step before.
            read_the_hull(world);
            if beat.t % ROUND < 4.5 {
                stack_one(world, beat.count(ROUND) as usize);
            } else {
                unstack_one(world);
            }
        }
    })
    .check("a stack goes on and comes off", |world| {
        let left = world.resource::<Shuffle>().stack.len();
        always_agreed(world).and_then(|read| {
            kit::claim(
                left == 0,
                format!("{left} blocks of the stack left; {read}"),
            )
        })
    })
    .act(
        "shot off and struck from the design",
        45.0,
        |world, beat| {
            const ROUND: f32 = 3.0;
            if beat.every(ROUND) {
                shoot_a_spare_block(world, beat.count(ROUND));
            }
            if kit::moment(beat, ROUND, 1.5) {
                strike_the_lost(world);
            }
            if kit::moment(beat, ROUND, 2.5) {
                read_the_hull(world);
            }
        },
    )
    .check("a struck section leaves the design", |world| {
        let shuffle = world.resource::<Shuffle>();
        let (shot, struck) = (shuffle.shot, shuffle.struck);
        // The blocks that hold others on are not shot, so they may run out.
        let left = spare_blocks(world).len();
        always_agreed(world).and_then(|read| {
            kit::claim(
                struck == shot && shot >= 6 && (shot >= 10 || left == 0),
                format!("{struck} of {shot} lost blocks struck, {left} spare ones left; {read}"),
            )
        })
    })
    .hold("left alone", 12.0)
    .check("the hull still agrees", agree)
    .run()
}

fn next_part(world: &mut World) {
    let mut shuffle = world.resource_mut::<Shuffle>();
    shuffle.part += 1;
    shuffle.cursor = 0;
    shuffle.refusals.clear();
}

/// Mount the part of the moment on a place it has not stood in, as long as
/// it is not on. Each call tries [`TRIES`] places.
fn mount(world: &mut World) {
    let (part, on, mut cursor) = {
        let shuffle = world.resource::<Shuffle>();
        (
            PARTS[(shuffle.part + PARTS.len() - 1) % PARTS.len()],
            shuffle.on.is_some(),
            shuffle.cursor,
        )
    };
    if on {
        return;
    }
    // Start from the far end of the ids, so the bow is not worked alone.
    let blocks: Vec<String> = kit::section_ids(world)
        .into_iter()
        .rev()
        .filter(|id| id.starts_with(BLOCK))
        .collect();
    let places = blocks.len() * SOCKETS.len();
    if cursor >= places {
        let mut shuffle = world.resource_mut::<Shuffle>();
        if shuffle.homeless.insert(part) {
            let refusals = format!("no place for {part}: {:?}", shuffle.refusals);
            mark(world, refusals);
        }
        return;
    }
    kit::load_the_hold(world, &LOT);
    for _ in 0..TRIES {
        if cursor >= places {
            break;
        }
        let (block, socket) = (
            &blocks[cursor / SOCKETS.len()],
            SOCKETS[cursor % SOCKETS.len()],
        );
        cursor += 1;
        let place = (block.clone(), socket);
        let known = world
            .resource::<Shuffle>()
            .homes
            .get(part)
            .is_some_and(|homes| homes.contains(&place));
        if known {
            continue;
        }
        match kit::mount_part(world, block, socket, part) {
            Ok(id) => {
                let kind = kind_of(world, &id);
                let mut shuffle = world.resource_mut::<Shuffle>();
                shuffle.homes.entry(part).or_default().insert(place);
                shuffle.homeless.remove(part);
                shuffle.kinds.insert(kind);
                shuffle.added += 1;
                shuffle.on = Some(id);
                break;
            }
            Err(why) => {
                let mut shuffle = world.resource_mut::<Shuffle>();
                *shuffle.refusals.entry(why).or_default() += 1;
            }
        }
    }
    world.resource_mut::<Shuffle>().cursor = cursor;
}

/// The port of the ship that holds no dock.
fn free_port(world: &mut World) -> Option<String> {
    let docked: Vec<Entity> = world
        .query::<&DockingConnection>()
        .iter(world)
        .flat_map(|pair| [pair.first_section, pair.second_section])
        .collect();
    let ports: Vec<String> = design(world)
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| kind_of(world, id) == "docking")
        .collect();
    ports
        .into_iter()
        .find(|id| kit::own_section(world, id).is_some_and(|port| !docked.contains(&port)))
}

/// Mount the port `part` on the first section that takes it, as long as none
/// is on. Each call tries [`TRIES`] places.
fn mount_a_port(world: &mut World, part: &'static str) {
    if world.resource::<Shuffle>().on.is_some() {
        return;
    }
    kit::load_the_hold(world, &LOT);
    let hosts = kit::section_ids(world);
    for _ in 0..TRIES {
        let cursor = world.resource::<Shuffle>().cursor;
        let Some(host) = hosts.get(cursor / SOCKETS.len()) else {
            return;
        };
        let socket = SOCKETS[cursor % SOCKETS.len()];
        let mounted = kit::mount_part(world, host, socket, part);
        let mut shuffle = world.resource_mut::<Shuffle>();
        shuffle.cursor += 1;
        if let Ok(id) = mounted {
            *shuffle.ports.entry(part).or_default() += 1;
            shuffle.added += 1;
            shuffle.on = Some(id);
            return;
        }
    }
}

/// Take the part of the moment off by the Hull pane's Remove.
fn take_off(world: &mut World) {
    let Some(id) = world.resource_mut::<Shuffle>().on.take() else {
        return;
    };
    remove(world, &id);
}

/// Ask for the removal of the section `id`. It leaves a frame later.
fn remove(world: &mut World, id: &str) {
    let Some(target) = kit::own_section(world, id) else {
        mark(world, format!("'{id}' is not on the hull"));
        return;
    };
    // The parts come back into the hold, and a full one refuses them.
    kit::load_the_hold(world, &[]);
    world.write_message(SectionDeleteCommand { target });
    world.resource_mut::<Shuffle>().removed += 1;
}

/// Put one more block on the stack over a free top.
fn stack_one(world: &mut World, round: usize) {
    let stack = world.resource::<Shuffle>().stack.clone();
    if stack.len() >= STACK {
        return;
    }
    kit::load_the_hold(world, &LOT);
    let part = ["base/light_hull_section", "base/reinforced_hull_section"][round % 2];
    let hosts = match stack.last() {
        Some(top) => vec![top.clone()],
        None => kit::section_ids(world)
            .into_iter()
            .filter(|id| id.starts_with(BLOCK))
            .collect(),
    };
    for host in hosts {
        // Down from the keel: nothing of the hull stands below it.
        if let Ok(id) = kit::mount_part(world, &host, "negative_y", part) {
            let mut shuffle = world.resource_mut::<Shuffle>();
            shuffle.stack.push(id);
            shuffle.added += 1;
            return;
        }
    }
    mark(world, format!("no place under {:?}", stack.last()));
}

/// Take the last block of the stack off.
fn unstack_one(world: &mut World) {
    if let Some(id) = world.resource_mut::<Shuffle>().stack.pop() {
        remove(world, &id);
    }
}

/// The hull blocks that hold no other section on.
fn spare_blocks(world: &mut World) -> Vec<Entity> {
    let Some(player) = the_player(world) else {
        return Vec::new();
    };
    kit::spare_sections(world, player)
        .into_iter()
        .filter(|section| {
            world
                .get::<EntityId>(*section)
                .is_some_and(|id| id.0.starts_with(BLOCK))
        })
        .collect()
}

fn shoot_a_spare_block(world: &mut World, round: u32) {
    let blocks = spare_blocks(world);
    if let Some(block) = kit::pick(&blocks, round, 0) {
        kit::kill(world, *block);
        world.resource_mut::<Shuffle>().shot += 1;
    }
}

/// Strike the lost sections from the design, as the pane's Remove does.
fn strike_the_lost(world: &mut World) {
    let live = kit::section_ids(world);
    let lost: Vec<String> = design(world)
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| !live.contains(id))
        .collect();
    // One removal goes through in a frame, and one block is lost a round.
    if let Some(section) = lost.first() {
        world.write_message(LostSectionRemoveCommand {
            section: section.clone(),
        });
        world.resource_mut::<Shuffle>().struck += 1;
    }
}

/// The sections of the player's design and the mass of each.
fn design(world: &World) -> Vec<(String, f32)> {
    the_player(world)
        .and_then(|player| world.get::<ShipDesignSections>(player))
        .map(|design| {
            design
                .0
                .iter()
                .map(|section| (section.id.clone(), section_mass(&section.config)))
                .collect()
        })
        .unwrap_or_default()
}

/// The kind of the design section `id`.
fn kind_of(world: &World, id: &str) -> &'static str {
    let kind = the_player(world)
        .and_then(|player| world.get::<ShipDesignSections>(player))
        .and_then(|design| design.get(id))
        .map(|section| match &section.config.kind {
            SectionKind::Hull(_) => "hull",
            SectionKind::Thruster(_) => "thruster",
            SectionKind::Controller(_) => "controller",
            SectionKind::Turret(_) => "turret",
            SectionKind::Torpedo(_) => "torpedo",
            SectionKind::Railgun(_) => "railgun",
            SectionKind::Docking(_) => "docking",
            SectionKind::CargoIntake(_) => "cargo intake",
            SectionKind::Mining(_) => "mining",
        });
    kind.unwrap_or("not in the design")
}

/// What the plates and decoration on `ship` weigh.
fn plating(world: &mut World, ship: Entity) -> f32 {
    world
        .query_filtered::<(&ColliderOf, &ColliderMassProperties), With<SectionFixture>>()
        .iter(world)
        .filter(|(of, _)| of.body == ship)
        .map(|(_, mass)| mass.mass)
        .sum()
}

/// The live hull is its design: the same ids, one piece, and the mass of its
/// sections and the plating over them.
fn agree(world: &mut World) -> Result<String, String> {
    let Some(player) = the_player(world) else {
        return Err("the player is gone".to_string());
    };
    let live: BTreeSet<String> = kit::section_ids(world).into_iter().collect();
    let design = design(world);
    let drawn: BTreeSet<String> = design.iter().map(|(id, _)| id.clone()).collect();
    let bare: f32 = design.iter().map(|(_, mass)| mass).sum();
    let clad = plating(world, player);
    let planned = bare + clad;
    let weighed = world
        .get::<ComputedMass>(player)
        .map_or(0.0, |mass| mass.value());
    let (sections, joined) = kit::joined_sections(world, player);
    let read = format!(
        "{} live of {} designed, {joined} of {sections} joined, {weighed:.2} t of \
         {bare:.2} t and {clad:.2} t of plating",
        live.len(),
        drawn.len()
    );
    kit::claim(
        !live.is_empty()
            && live == drawn
            && joined == sections
            && (weighed - planned).abs() < planned * EXACT,
        read,
    )
}

/// Hold the hull to its design once more, and write down a step that is off.
fn read_the_hull(world: &mut World) {
    let verdict = agree(world);
    if let Err(read) = &verdict {
        let part = world.resource::<Shuffle>().on.clone();
        mark(world, format!("with {part:?} on: {read}"));
    }
    let mut shuffle = world.resource_mut::<Shuffle>();
    shuffle.read += 1;
    shuffle.right += u32::from(verdict.is_ok());
}

fn always_agreed(world: &mut World) -> Result<String, String> {
    let shuffle = world.resource::<Shuffle>();
    let read = format!(
        "{} of {} readings agreed, {} added, {} removed",
        shuffle.right, shuffle.read, shuffle.added, shuffle.removed
    );
    kit::claim(shuffle.read >= 20 && shuffle.right == shuffle.read, read)
}
