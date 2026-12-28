//! drill_refit_frenzy: the player's hull damaged, cut, rebuilt and added to
//! without pause.
//!
//! A section that comes or goes changes the ship's mass, its colliders, its
//! skin and its thrust plan at once. The drill does it several times a second:
//! docked, in flight under power, and with the hull pane drawing it. What it
//! is after is the frame a hull is measured again, a hull that grows for ever,
//! and a rebuild of a section whose neighbour has just been shot off.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The start role of the world.
const ROLE: &str = "base/military";
/// The sockets of a boxy section.
const SOCKETS: [&str; 6] = [
    "positive_x",
    "negative_x",
    "positive_y",
    "negative_y",
    "positive_z",
    "negative_z",
];
/// The parts the drill bolts on.
const PARTS: [&str; 2] = ["base/light_hull_section", "base/reinforced_hull_section"];
/// What the id of a hull block starts with, on the hull [`ROLE`] flies and on
/// each block bolted to it.
const BLOCK: &str = "plate_";
/// Sockets one bolt tries before it gives up.
const THROWS: u32 = 12;
/// Sections the hull may grow to. A capital hull carries about this many.
const MOST_SECTIONS: usize = 80;

/// The sections the hull was given and those it was seen to carry.
#[derive(Resource, Default)]
struct Refit {
    /// Every section id the hull has carried.
    known: Vec<String>,
    added: u32,
    rebuilt: u32,
    cut: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_refit_frenzy",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Refit>();
    })
    .hold("docked, whole", 20.0)
    .act("dent and repair", 40.0, |world, beat| {
        if beat.every(0.1) {
            dent(world, beat.count(0.1));
        }
        if beat.every(1.0) {
            kit::sh(world, "repair @player");
        }
    })
    .enter(pay_for_everything)
    .act("bolt parts on", 45.0, |world, beat| {
        if beat.every(0.2) {
            bolt_on(world, beat.count(0.2));
        }
        if beat.every(5.0) {
            pay_for_everything(world);
        }
    })
    .act("cut and rebuild", 50.0, |world, beat| {
        if beat.every(2.0) {
            cut(world, beat.count(2.0));
        }
        if beat.every(0.5) {
            rebuild_the_lost(world);
        }
        if beat.every(5.0) {
            pay_for_everything(world);
        }
    })
    .enter(|world| report(world, "after the bolting"))
    .act("with the hull pane open", 45.0, |world, beat| {
        // A rebuild runs on the game clock, which the open pane stops.
        if beat.t % 5.0 < 3.0 {
            kit::open_pane(world, InterfacePaneType::Hull);
        } else {
            kit::show(world, PauseStates::Unpaused);
        }
        if beat.every(0.25) {
            let n = beat.count(0.25);
            match n % 4 {
                0 => dent(world, n),
                1 => bolt_on(world, n),
                2 => rebuild_the_lost(world),
                _ => {
                    kit::sh(world, "repair @player");
                }
            }
        }
    })
    .enter(|world| report(world, "after the cutting"))
    .act("in flight, under power", 60.0, |world, beat| {
        kit::drive(world, "main_drive", beat.t % 4.0 < 2.5);
        kit::drive(world, "roll_left", beat.t % 3.0 < 1.0);
        if beat.every(3.0) {
            cut(world, 100 + beat.count(3.0));
        }
        if beat.every(0.5) {
            let n = beat.count(0.5);
            dent(world, n);
            bolt_on(world, n);
            rebuild_the_lost(world);
        }
        if beat.every(6.0) {
            pay_for_everything(world);
        }
    })
    .enter(|world| {
        kit::show(world, PauseStates::Unpaused);
        kit::go_to_open_space(world);
    })
    .act("leave the hull alone", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
            kit::sh(world, "repair @player");
            kit::get_back_in_flight(world, ROLE, false);
        }
    })
    .enter(|world| {
        kit::release(world, "main_drive");
        kit::release(world, "roll_left");
        report(world, "at the end");
    })
    .check("the hull was worked on", |world| {
        let refit = world.resource::<Refit>();
        let read = format!(
            "{} added, {} rebuilds asked, {} cut",
            refit.added, refit.rebuilt, refit.cut
        );
        kit::claim(refit.added > 0 && refit.cut > 0, read)
    })
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Fill the purse and the hold with what a refit spends.
fn pay_for_everything(world: &mut World) {
    kit::sh(world, "cheats enable");
    kit::sh(world, "credits @player set 1000000");
    for item in [
        "base/HullPlate",
        "base/Frame",
        "base/Panel",
        "base/ArmorPlate",
        "base/RepairKit",
    ] {
        kit::sh(world, &format!("give @player {item} 20"));
    }
}

/// Take a little of one section's integrity, never all of it.
fn dent(world: &mut World, n: u32) {
    let sections = kit::section_ids(world);
    if let Some(section) = kit::pick(&sections, n, 0) {
        kit::sh(world, &format!("section @player damage {section} 5"));
    }
}

/// Bolt a hull block on a free socket picked by dice, up to
/// [`MOST_SECTIONS`]. Most sockets of a whole hull are taken, so it throws
/// again when one refuses.
fn bolt_on(world: &mut World, n: u32) {
    let sections = kit::section_ids(world);
    if sections.len() >= MOST_SECTIONS {
        return;
    }
    for throw in 0..THROWS {
        let (Some(section), Some(socket), Some(part)) = (
            kit::pick(&sections, n, 10 + 3 * throw),
            kit::pick(&SOCKETS, n, 11 + 3 * throw),
            kit::pick(&PARTS, n, 12 + 3 * throw),
        ) else {
            return;
        };
        if kit::sh(
            world,
            &format!("section @player add {section} {socket} {part}"),
        ) {
            world.resource_mut::<Refit>().added += 1;
            return;
        }
    }
}

/// Shoot off one hull block. The controller, the dock and the drives stay on:
/// the hull must live to be rebuilt.
fn cut(world: &mut World, n: u32) {
    remember_the_sections(world);
    let Some(player) = the_player(world) else {
        return;
    };
    let mut blocks: Vec<(String, Entity)> = live_ship_sections(world, player)
        .into_iter()
        .filter_map(|section| {
            let id = world.get::<EntityId>(section)?.0.clone();
            world.get::<Health>(section)?;
            id.starts_with(BLOCK).then_some((id, section))
        })
        .collect();
    blocks.sort();
    // The last blocks bolted on are the outermost ones.
    if let Some((_, section)) = kit::pick(&blocks, n, 4).cloned() {
        kit::kill(world, section);
        world.resource_mut::<Refit>().cut += 1;
    }
}

fn remember_the_sections(world: &mut World) {
    let now = kit::section_ids(world);
    let mut refit = world.resource_mut::<Refit>();
    for id in now {
        if !refit.known.contains(&id) {
            refit.known.push(id);
        }
    }
}

/// Order a rebuild of each section the hull has carried and lost.
fn rebuild_the_lost(world: &mut World) {
    remember_the_sections(world);
    let now = kit::section_ids(world);
    let lost: Vec<String> = world
        .resource::<Refit>()
        .known
        .iter()
        .filter(|id| !now.contains(id))
        .take(6)
        .cloned()
        .collect();
    for id in lost {
        let done = kit::sh(world, &format!("section @player rebuild {id}"));
        world.resource_mut::<Refit>().rebuilt += u32::from(done);
    }
}

fn report(world: &mut World, when: &str) {
    let sections = kit::section_ids(world).len();
    mark(world, format!("{when}: {sections} sections"));
}
