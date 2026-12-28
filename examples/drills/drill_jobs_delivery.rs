//! drill_jobs_delivery: goods brought, recovered and supplied for pay.
//!
//! A light freighter goes from board to board and takes only the jobs that
//! move goods: deliveries, recoveries off wrecks and supplies for a caller.
//! Each job is tried too early, done, and handed in at the station that
//! posted it. What it is after is a job paid twice or not at all, goods that
//! are asked for and not taken, and a dock that delivers half a stack.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::body_wearing, kit, mark, Beat, Boot, Drill, DRILL_SEED};
use nova_protocol::{
    nova_interface::jobs::prelude::{run_job_operation, JobOperationType},
    prelude::*,
};

/// The purse at the start: enough for every refresh of an offer.
const PURSE: u32 = 200_000;
/// What the open world adds to the first hand-in of a world.
const FIRST_BONUS: u32 = 50;
const FEE: u32 = JOB_OFFER_REFRESH_FEE_CR;
/// Steps of a job before it is given up: 60 seconds of them.
const PATIENCE: u32 = 240;

/// The job in hand and what the shift counted.
#[derive(Resource, Default)]
struct Shift {
    job: Option<Job>,
    steps: u32,
    /// Hand-ins tried before the work was done, and how many were paid.
    early: u32,
    early_paid: u32,
    /// Docks with a caller made one unit short, and how many the game refused.
    short_docks: u32,
    short_now: bool,
    /// What went wrong, as read.
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_jobs_delivery",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/transport",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Shift>();
        kit::watch_the_jobs(app);
        app.add_observer(|_: On<SupplyRefused>, mut shift: ResMut<Shift>| {
            shift.short_docks += 1;
            shift.short_now = true;
        });
    })
    .act("docked at the board", 15.0, kit::watch_the_nodes)
    .act("bring goods", 80.0, |world, beat| {
        shift(world, beat, &["Delivery"]);
    })
    .enter(|world| {
        kit::set_credits(world, PURSE);
        kit::load_the_hold(world, &[]);
    })
    .check("deliveries were paid one by one", |world| {
        paid_at_least(world, "Delivery", 4)
    })
    .act("take a wreck's cargo", 80.0, |world, beat| {
        shift(world, beat, &["Salvage"]);
    })
    .enter(|world| report(world, "after the deliveries"))
    .check("recoveries were paid one by one", |world| {
        paid_at_least(world, "Salvage", 2)
    })
    .act("bring a caller what it needs", 80.0, |world, beat| {
        shift(world, beat, &["Supply"]);
    })
    .enter(|world| report(world, "after the recoveries"))
    .check("a short dock delivers nothing", |world| {
        let shift = world.resource::<Shift>();
        let read = format!(
            "{} short docks refused, faults {:?}",
            shift.short_docks, shift.faults
        );
        kit::claim(shift.short_docks >= 2 && shift.faults.is_empty(), read)
    })
    .check("supplies were paid one by one", |world| {
        paid_at_least(world, "Supply", 2)
    })
    .act("a whole board at once", 60.0, clear_the_board)
    .enter(|world| {
        report(world, "after the supplies");
        drop_the_rest(world);
        kit::load_the_hold(world, &[]);
    })
    .check("no job was paid before its work was done", |world| {
        let shift = world.resource::<Shift>();
        let read = format!("{} early hand-ins, {} paid", shift.early, shift.early_paid);
        kit::claim(shift.early >= 6 && shift.early_paid == 0, read)
    })
    .act("nothing to do", 15.0, |world, beat| {
        if beat.every(1.0) {
            drop_the_rest(world);
        }
    })
    .enter(|world| report(world, "at the end"))
    .check("the purse holds the fees and the rewards", |world| {
        let (earned, fees) = {
            let book = world.resource::<kit::JobBook>();
            (book.earned, u64::from(book.refreshed * FEE))
        };
        let purse = u64::from(kit::purse(world));
        let due = u64::from(PURSE + FIRST_BONUS) + earned - fees;
        kit::claim(
            purse == due && earned > 0,
            format!("{purse} cr aboard, {due} due: {earned} earned, {fees} in fees"),
        )
    })
    .check("done, paid and dropped add up to what was taken", |world| {
        let book = world.resource::<kit::JobBook>();
        let sum =
            |pile: &std::collections::BTreeMap<&'static str, u32>| -> u32 { pile.values().sum() };
        let (taken, paid) = (sum(&book.taken), sum(&book.paid));
        let gone = sum(&book.lost) + sum(&book.abandoned);
        let jobs = world.resource::<Jobs>();
        let read = format!(
            "{taken} taken, {paid} paid, {gone} dropped, {} listed completed, {} held",
            jobs.completed().len(),
            jobs.held().len()
        );
        kit::claim(
            taken == paid + gone
                && jobs.completed().len() == paid as usize
                && jobs.held().is_empty(),
            read,
        )
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// One frame of the round: take a job of `kinds`, do it, hand it in.
fn shift(world: &mut World, beat: Beat, kinds: &[&str]) {
    if !beat.every(0.25) {
        return;
    }
    let n = beat.count(0.25);
    let job = world.resource::<Shift>().job.clone();
    let Some(job) = job else {
        // Another station for every job, then its board.
        let at_a_board =
            kit::docked_at(world).is_some_and(|(at, _)| world.get::<JobBoard>(at).is_some());
        if !at_a_board {
            kit::tour(world);
            return;
        }
        if let Some(job) = kit::take_a_job(world, kinds, n) {
            try_too_early(world, &job);
            let mut shift = world.resource_mut::<Shift>();
            shift.job = Some(job);
            shift.steps = 0;
            shift.short_now = false;
        }
        return;
    };
    let steps = {
        let mut shift = world.resource_mut::<Shift>();
        shift.steps += 1;
        shift.steps
    };
    if !world.resource::<Jobs>().holds(&job.id) {
        // The world dropped it: its body or its poster is gone.
        world.resource_mut::<Shift>().job = None;
        kit::undock(world);
        return;
    }
    if kit::job_is_ready(world, &job) {
        if kit::go_to_station(world, &job.posted_by().to_string()) && pay(world, &job) {
            kit::load_the_hold(world, &[]);
            world.resource_mut::<Shift>().job = None;
            // The next job is another station's.
            kit::undock(world);
        }
        return;
    }
    if steps > PATIENCE {
        let line = format!("gave up {} {}", job.kind.name(), job.id);
        mark(world, line);
        let _ = run_job_operation(world, JobOperationType::Drop, &job.id);
        return;
    }
    match &job.kind {
        JobType::Supply {
            caller,
            item,
            count,
        } if !world.resource::<Shift>().short_now => {
            dock_one_short(world, caller, item, *count);
        }
        JobType::Supply {
            caller,
            item,
            count,
        } if docked_with(world, caller) => {
            // The refused dock left the short stack in the hold.
            let held = kit::held(world, item);
            if held + 1 != *count {
                let fault = format!("a short dock of {count} {item} left {held}");
                world.resource_mut::<Shift>().faults.push(fault);
            }
            kit::undock(world);
        }
        _ => kit::work_on_the_job(world, &job),
    }
}

fn docked_with(world: &World, body: &GeneratedBodyId) -> bool {
    kit::docked_at(world).is_some_and(|(at, _)| body_wearing(world, body) == Some(at))
}

/// Dock with `caller` carrying one unit less than it asks for.
fn dock_one_short(world: &mut World, caller: &GeneratedBodyId, item: &ItemDesignId, count: u32) {
    if docked_with(world, caller) {
        return;
    }
    if kit::docked_at(world).is_some() {
        kit::undock(world);
        return;
    }
    kit::load_the_hold(world, &[(item.as_str(), count - 1)]);
    kit::sh(world, "cheats enable");
    kit::sh(world, &format!("dock @player {caller}"));
}

/// Ask for the pay of a job just taken. Nothing of it is done.
fn try_too_early(world: &mut World, job: &Job) {
    let paid = run_job_operation(world, JobOperationType::HandIn, &job.id).is_ok();
    let mut shift = world.resource_mut::<Shift>();
    shift.early += 1;
    shift.early_paid += u32::from(paid);
}

/// Hand `job` in, and read the purse and the hold on both sides of it: a
/// delivery takes its goods, every other kind leaves the hold alone.
fn pay(world: &mut World, job: &Job) -> bool {
    let before = (kit::purse(world), kit::hold_stock(world));
    let Ok(done) = run_job_operation(world, JobOperationType::HandIn, &job.id) else {
        return false;
    };
    let paid = kit::purse(world) - before.0;
    let reward = job.reward.total_cr();
    let mut left = before.1;
    if let JobType::Delivery { item, count } = &job.kind {
        for (held, units) in &mut left {
            if held == item {
                *units -= *count;
            }
        }
        left.retain(|(_, units)| *units > 0);
    }
    let right = done.credits_cr == reward
        && (paid == reward || paid == reward + FIRST_BONUS)
        && kit::hold_stock(world) == left;
    if !right {
        let line = format!(
            "{} {}: reward {reward}, paid {paid}, hold {:?} for {left:?}",
            job.kind.name(),
            job.id,
            kit::hold_stock(world)
        );
        world.resource_mut::<Shift>().faults.push(line);
    }
    true
}

/// Hold every delivery of a board at once, then bring and hand in each.
fn clear_the_board(world: &mut World, beat: Beat) {
    if !beat.every(0.25) {
        return;
    }
    let n = beat.count(0.25);
    let Some((_, here)) = kit::docked_at(world) else {
        kit::tour(world);
        return;
    };
    let held: Vec<Job> = world
        .resource::<Jobs>()
        .held()
        .iter()
        .filter(|job| job.posted_by().to_string() == here)
        .cloned()
        .collect();
    // Twelve seconds a station: eight to take, four to pay.
    let step = n % 48;
    if step < 32 {
        if held.len() < 3 {
            if let Some(job) = kit::take_a_job(world, &["Delivery"], n) {
                try_too_early(world, &job);
            }
        }
        return;
    }
    let Some(job) = held.first() else {
        if step == 47 {
            kit::undock(world);
        }
        return;
    };
    if !kit::job_is_ready(world, job) {
        kit::work_on_the_job(world, job);
    } else if pay(world, job) {
        kit::load_the_hold(world, &[]);
    }
}

/// Drop every held job, by the shell's codes.
fn drop_the_rest(world: &mut World) {
    let held: Vec<JobId> = world
        .resource::<Jobs>()
        .held()
        .iter()
        .map(|job| job.id.clone())
        .collect();
    for id in held {
        let _ = run_job_operation(world, JobOperationType::Drop, &id);
    }
    world.resource_mut::<Shift>().job = None;
}

fn paid_at_least(world: &mut World, kind: &str, least: u32) -> Result<String, String> {
    let paid = {
        let book = world.resource::<kit::JobBook>();
        let read = |pile: &std::collections::BTreeMap<&'static str, u32>| {
            pile.get(kind).copied().unwrap_or(0)
        };
        (read(&book.taken), read(&book.done), read(&book.paid))
    };
    let faults = &world.resource::<Shift>().faults;
    let read = format!(
        "{kind}: {} taken, {} done, {} paid, faults {faults:?}",
        paid.0, paid.1, paid.2
    );
    kit::claim(
        paid.2 >= least && paid.1 >= paid.2 && faults.is_empty(),
        read,
    )
}

fn report(world: &mut World, when: &str) {
    let line = {
        let book = world.resource::<kit::JobBook>();
        format!(
            "{when}: taken {:?}, done {:?}, paid {:?}, lost {:?}, dropped {:?}, {} refreshes",
            book.taken, book.done, book.paid, book.lost, book.abandoned, book.refreshed
        )
    };
    mark(world, line);
}
