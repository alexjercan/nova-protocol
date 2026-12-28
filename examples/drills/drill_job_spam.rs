//! drill_job_spam: the job board refreshed, taken and dropped without pause.
//!
//! An accepted job places bodies, marks and objectives in the world; a dropped
//! one takes them away, and a refresh asks the generator for the next. The
//! drill does all of it many times a second, at the board, with the pane open
//! and far from the station the jobs came from. What it is after is a body or
//! a mark a dropped job leaves behind, and the price of a board that is drawn
//! again for each change.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};
use nova_world::prelude::WorldConfig;

/// Offers the drill reaches for on a board: more than one ever lists.
const OFFERS: u32 = 8;

/// How many jobs were accepted and dropped.
#[derive(Resource, Default)]
struct Spam {
    accepted: u32,
    dropped: u32,
    refreshed: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_job_spam",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/bounty_hunter",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Spam>();
    })
    .act("docked at the board", 20.0, kit::watch_the_nodes)
    .act("refresh every offer", 45.0, |world, beat| {
        if beat.every(0.1) {
            refresh(world, beat.count(0.1));
        }
    })
    .act("take everything", 40.0, |world, beat| {
        if beat.every(0.25) {
            accept(world, beat.count(0.25));
            refresh(world, beat.count(0.25) / 3);
        }
    })
    .act("take and drop, every frame", 50.0, |world, beat| {
        if beat.frame % 2 == 0 {
            accept(world, beat.frame / 2);
        } else {
            drop_one(world, beat.frame);
        }
        if beat.every(1.0) {
            refresh(world, beat.count(1.0));
        }
    })
    .enter(|world| {
        report(world, "with a full list");
        drop_all(world);
    })
    .act("with the pane open", 50.0, |world, beat| {
        if beat.t % 5.0 < 4.0 {
            kit::open_pane(world, InterfacePaneType::Jobs);
        } else {
            kit::show(world, PauseStates::Unpaused);
        }
        if beat.every(0.1) {
            let n = beat.count(0.1);
            match n % 5 {
                0 | 1 => accept(world, n),
                2 => hand_in(world, n),
                3 => drop_one(world, n),
                _ => refresh(world, n),
            }
        }
    })
    .act("carry the jobs across sectors", 60.0, |world, beat| {
        if beat.every(5.0) && world.contains_resource::<WorldConfig<NovaLayeredWorld>>() {
            kit::aim_at_the_next_sector(world, Meters(200.0), MetersPerSecond(400.0));
        }
        if beat.every(0.5) {
            hand_in(world, beat.count(0.5));
        }
        if beat.every(9.0) {
            drop_one(world, beat.count(9.0));
        }
    })
    .enter(|world| {
        kit::show(world, PauseStates::Unpaused);
        for offer in 0..OFFERS {
            accept(world, offer);
        }
        report(world, "leaving the board");
        kit::undock(world);
    })
    .act("no jobs", 45.0, |world, beat| {
        if beat.every(1.0) {
            drop_all(world);
        }
    })
    .enter(|world| report(world, "at the end"))
    .check("jobs were taken and dropped", |world| {
        let spam = world.resource::<Spam>();
        let read = format!("{} taken, {} dropped", spam.accepted, spam.dropped);
        kit::claim(spam.accepted > 0 && spam.dropped > 0, read)
    })
    .check("no job is held", |world| {
        let held = world.resource::<Jobs>().held().len();
        let read = format!("{held} held");
        kit::claim(held == 0, read)
    })
    .check("one window of sectors stands", kit::one_window_stands)
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .run()
}

fn accept(world: &mut World, n: u32) {
    let done = kit::sh(world, &format!("job accept {}", 1 + n % OFFERS));
    world.resource_mut::<Spam>().accepted += u32::from(done);
}

fn refresh(world: &mut World, n: u32) {
    let done = kit::sh(world, &format!("job refresh {}", 1 + n % OFFERS));
    world.resource_mut::<Spam>().refreshed += u32::from(done);
}

/// The codes of the held jobs, as `jobs` lists them: `JOB-3`.
fn held_codes(world: &mut World) -> Vec<String> {
    if world
        .get_resource::<Jobs>()
        .is_none_or(|jobs| jobs.held().is_empty())
    {
        return Vec::new();
    }
    kit::rows(world, "jobs")
        .iter()
        .filter_map(|row| row.split_whitespace().next())
        .filter(|word| word.starts_with("JOB-"))
        .map(str::to_string)
        .collect()
}

fn hand_in(world: &mut World, n: u32) {
    let codes = held_codes(world);
    if let Some(code) = kit::pick(&codes, n, 0) {
        kit::sh(world, &format!("job hand-in {code}"));
    }
}

fn drop_one(world: &mut World, n: u32) {
    let codes = held_codes(world);
    if let Some(code) = kit::pick(&codes, n, 1) {
        let done = kit::sh(world, &format!("job drop {code}"));
        world.resource_mut::<Spam>().dropped += u32::from(done);
    }
}

fn drop_all(world: &mut World) {
    for code in held_codes(world) {
        let done = kit::sh(world, &format!("job drop {code}"));
        world.resource_mut::<Spam>().dropped += u32::from(done);
    }
}

fn report(world: &mut World, when: &str) {
    let spam = world.resource::<Spam>();
    let read = format!(
        "{when}: {} taken, {} dropped, {} refreshed",
        spam.accepted, spam.dropped, spam.refreshed
    );
    mark(world, read);
}
