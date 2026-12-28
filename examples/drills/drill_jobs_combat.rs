//! drill_jobs_combat: bounties, escorts and calls, done, failed and dropped.
//!
//! A bounty hunter works the boards for jobs that need guns or a rescue. The
//! raider of a bounty is shot with the ship's own guns, an escort is flown to
//! its mark, a caller is docked with. Then the same kinds are failed on
//! purpose: the hauler or the caller is lost, or the job is dropped halfway.
//! What it is after is a job that pays for a loss, one that hangs with its
//! target gone, and bodies of a dead job that stay in the world.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use avian3d::prelude::{Position, Rotation};
use bevy::prelude::*;
use drill::{
    encounter_range::{body_wearing, the_player},
    kit, mark, Beat, Boot, Drill, DRILL_SEED,
};
use nova_protocol::{
    nova_interface::jobs::prelude::{run_job_operation, JobOperationType},
    prelude::*,
};

const PURSE: u32 = 400_000;
const FIRST_BONUS: u32 = 50;
/// The game clock's speed on an escort: a leg takes over two minutes.
const RUSH: f32 = 5.0;
/// Steps of a job before it is given up: 60 seconds of them.
const PATIENCE: u32 = 240;
/// Steps the guns get at a raider before its parts are spent.
const GUN_STEPS: u32 = 60;
/// How far off the raider the ship holds while it shoots.
const REACH: Meters = Meters(900.0);
/// Steps a dropped job's bodies get to leave.
const LEAVE_STEPS: u32 = 8;

/// The job in hand, and the ones that ended without pay.
#[derive(Resource, Default)]
struct Shift {
    job: Option<Job>,
    steps: u32,
    /// Whether the job in hand was seen done.
    done: bool,
    /// Bounties the ship's own guns finished.
    by_guns: u32,
    /// Escorts whose leg ran to its mark.
    flown: u32,
    /// Jobs ended without pay, each with the steps since: their bodies have
    /// to leave.
    over: Vec<(Job, u32)>,
    /// Ended jobs whose bodies left, and what stayed.
    cleared: u32,
    leftovers: Vec<String>,
    /// Hand-ins of ended jobs that paid.
    ghosts: u32,
}

/// How a job is meant to end.
#[derive(Clone, Copy, PartialEq)]
enum End {
    Paid,
    /// Its hauler or caller is taken out first.
    Lost,
    /// The player drops it, with its bodies in the world.
    Dropped,
}

fn main() -> AppExit {
    Drill::new(
        "drill_jobs_combat",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/bounty_hunter",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Shift>();
        kit::watch_the_jobs(app);
    })
    .act("docked at the board", 15.0, kit::watch_the_nodes)
    .act("raiders", 75.0, |world, beat| {
        shift(world, beat, &["Bounty"], End::Paid);
    })
    .enter(|world| {
        kit::set_credits(world, PURSE);
        kit::load_the_hold(world, &[]);
        kit::sh(world, "cheats enable");
        kit::sh(world, "ammo @player infinite on");
    })
    .check("the ship's guns finish bounties", |world| {
        let guns = world.resource::<Shift>().by_guns;
        let paid = tally(world, |book| &book.paid, "Bounty");
        kit::claim(
            guns >= 1 && paid >= 2,
            format!("{paid} bounties paid, {guns} of them by the guns alone"),
        )
    })
    .act("haulers", 85.0, |world, beat| {
        shift(world, beat, &["Escort"], End::Paid);
    })
    .enter(|world| {
        report(world, "after the raiders");
        kit::hold_fire(world);
        kit::warp(world, RUSH);
    })
    .check("haulers reach their marks and are paid for", |world| {
        let flown = world.resource::<Shift>().flown;
        let paid = tally(world, |book| &book.paid, "Escort");
        kit::claim(
            flown >= 1 && paid >= 1,
            format!("{flown} legs flown out, {paid} escorts paid"),
        )
    })
    .act("callers", 45.0, |world, beat| {
        shift(world, beat, &["Distress"], End::Paid);
    })
    .enter(|world| {
        report(world, "after the haulers");
        kit::warp(world, 1.0);
    })
    .check("callers were answered and paid for", |world| {
        let paid = tally(world, |book| &book.paid, "Distress");
        kit::claim(paid >= 2, format!("{paid} calls paid"))
    })
    .act("lost on the way", 50.0, |world, beat| {
        shift(world, beat, &["Escort", "Distress"], End::Lost);
    })
    .enter(|world| report(world, "after the callers"))
    .check("a lost target ends the job unpaid", |world| {
        let lost =
            tally(world, |book| &book.lost, "Escort") + tally(world, |book| &book.lost, "Distress");
        let ghosts = world.resource::<Shift>().ghosts;
        kit::claim(
            lost >= 3 && ghosts == 0,
            format!("{lost} jobs lost, {ghosts} of them paid"),
        )
    })
    .act("dropped halfway", 50.0, |world, beat| {
        shift(world, beat, &["Bounty", "Escort", "Distress"], End::Dropped);
    })
    .enter(|world| report(world, "after the losses"))
    .check("a dropped job ends unpaid", |world| {
        let dropped: u32 = world.resource::<kit::JobBook>().abandoned.values().sum();
        let ghosts = world.resource::<Shift>().ghosts;
        kit::claim(
            dropped >= 5 && ghosts == 0,
            format!("{dropped} jobs dropped, {ghosts} of them paid"),
        )
    })
    .act("no jobs", 15.0, |world, beat| {
        if beat.every(0.25) {
            sweep_the_ended(world);
        }
    })
    .enter(|world| {
        report(world, "at the end");
        if let Some(job) = world.resource_mut::<Shift>().job.take() {
            let _ = run_job_operation(world, JobOperationType::Drop, &job.id);
        }
    })
    .check("an ended job leaves no body behind", |world| {
        let shift = world.resource::<Shift>();
        let read = format!(
            "{} ended jobs left nothing, leftovers {:?}",
            shift.cleared, shift.leftovers
        );
        kit::claim(shift.cleared >= 6 && shift.leftovers.is_empty(), read)
    })
    .check("the purse holds the fees and the rewards", |world| {
        let (earned, fees, faults) = {
            let book = world.resource::<kit::JobBook>();
            (
                book.earned,
                u64::from(book.refreshed * JOB_OFFER_REFRESH_FEE_CR),
                format!("{:?}", book.faults),
            )
        };
        let purse = u64::from(kit::purse(world));
        let due = u64::from(PURSE + FIRST_BONUS) + earned - fees;
        kit::claim(
            purse == due && earned > 0,
            format!("{purse} cr aboard, {due} due: {earned} earned, {fees} fees; {faults}"),
        )
    })
    .check("every hand-in moved its reward", kit::the_jobs_balance)
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// One frame of the round: take a job of `kinds` and see it to `end`.
fn shift(world: &mut World, beat: Beat, kinds: &[&str], end: End) {
    if !beat.every(0.25) {
        return;
    }
    sweep_the_ended(world);
    let n = beat.count(0.25);
    let job = world.resource::<Shift>().job.clone();
    let Some(job) = job else {
        kit::hold_fire(world);
        let at_a_board =
            kit::docked_at(world).is_some_and(|(at, _)| world.get::<JobBoard>(at).is_some());
        if !at_a_board {
            kit::tour(world);
            return;
        }
        let taken = kit::take_a_job(world, kinds, n);
        let mut shift = world.resource_mut::<Shift>();
        shift.steps = 0;
        shift.done = false;
        shift.job = taken;
        return;
    };
    let steps = {
        let mut shift = world.resource_mut::<Shift>();
        shift.steps += 1;
        shift.steps
    };
    if !world.resource::<Jobs>().holds(&job.id) {
        // The world dropped it. Asking for its pay has to be refused.
        let paid = run_job_operation(world, JobOperationType::HandIn, &job.id).is_ok();
        let mut shift = world.resource_mut::<Shift>();
        shift.ghosts += u32::from(paid);
        shift.over.push((job, 0));
        shift.job = None;
        kit::undock(world);
        return;
    }
    if !kinds.contains(&job.kind.name()) {
        // Left over from the act before, whose time ran out on it.
        let _ = run_job_operation(world, JobOperationType::Drop, &job.id);
        return;
    }
    if kit::job_is_ready(world, &job) {
        kit::hold_fire(world);
        let mut shift = world.resource_mut::<Shift>();
        if !shift.done {
            shift.done = true;
            let guns = matches!(job.kind, JobType::Bounty { .. }) && steps <= GUN_STEPS;
            shift.by_guns += u32::from(guns);
        }
        if kit::go_to_station(world, &job.posted_by().to_string())
            && kit::hand_in_the_job(world, &job)
        {
            let mut shift = world.resource_mut::<Shift>();
            shift.flown += u32::from(matches!(job.kind, JobType::Escort { .. }));
            shift.job = None;
            kit::undock(world);
        }
        return;
    }
    let give_up = steps > PATIENCE;
    if give_up || (end == End::Dropped && steps == 8) {
        if give_up {
            mark(world, format!("gave up {} {}", job.kind.name(), job.id));
        }
        let _ = run_job_operation(world, JobOperationType::Drop, &job.id);
        return;
    }
    match (end, &job.kind) {
        (End::Paid, JobType::Bounty { hull, .. }) => hunt(world, hull, steps),
        (End::Paid, _) => kit::work_on_the_job(world, &job),
        (End::Lost, JobType::Escort { hauler: body, .. } | JobType::Distress { caller: body }) => {
            if steps >= 6 {
                take_out(world, body);
            }
        }
        (End::Lost, _) => {}
        // Close enough to be at it when the job is dropped.
        (End::Dropped, JobType::Bounty { hull, .. }) => hunt(world, hull, steps),
        (End::Dropped, _) => {}
    }
}

/// Hold off the raider with the nose on it and shoot. A raider that outlasts
/// the guns has its parts spent, and is not the guns' kill.
fn hunt(world: &mut World, raider: &GeneratedBodyId, steps: u32) {
    if kit::docked_at(world).is_some() {
        kit::undock(world);
        return;
    }
    let (Some(player), Some(target)) = (the_player(world), body_wearing(world, raider)) else {
        return;
    };
    if world.get::<NeutralizedMarker>(target).is_some() {
        return;
    }
    if steps > GUN_STEPS {
        kit::hold_fire(world);
        kit::disarm(world, target);
        return;
    }
    if steps % 8 == 1 {
        drill::encounter_range::park_off(world, target, REACH);
        world.entity_mut(player).insert(CombatLock(Some(target)));
    } else {
        face(world, player, target);
    }
    kit::shoot(world, steps % 8 < 6);
}

/// Turn the nose of `hull` at `target`.
fn face(world: &mut World, hull: Entity, target: Entity) {
    let at = |entity: Entity| world.get::<Position>(entity).map(|at| at.0);
    let (Some(own), Some(theirs)) = (at(hull), at(target)) else {
        return;
    };
    let way = (theirs - own).normalize_or(Vec3::NEG_Z);
    if let Some(mut turn) = world.get_mut::<Rotation>(hull) {
        turn.0 = Quat::from_rotation_arc(Vec3::NEG_Z, way);
    }
}

/// Destroy the body `id` root and all, as a blast does.
fn take_out(world: &mut World, id: &GeneratedBodyId) {
    let Some(body) = body_wearing(world, id) else {
        return;
    };
    for section in live_ship_sections(world, body) {
        kit::kill(world, section);
    }
}

/// The bodies of an ended job are out of the world a moment later.
fn sweep_the_ended(world: &mut World) {
    let over = std::mem::take(&mut world.resource_mut::<Shift>().over);
    let mut waiting = Vec::new();
    for (job, steps) in over {
        if steps < LEAVE_STEPS {
            waiting.push((job, steps + 1));
            continue;
        }
        let left: Vec<String> = job
            .spawned_bodies()
            .iter()
            .filter(|id| body_wearing(world, id).is_some())
            .map(ToString::to_string)
            .collect();
        let mut shift = world.resource_mut::<Shift>();
        if left.is_empty() {
            shift.cleared += 1;
        } else {
            shift.leftovers.extend(left);
        }
    }
    world.resource_mut::<Shift>().over.extend(waiting);
}

fn tally(
    world: &World,
    pile: fn(&kit::JobBook) -> &BTreeMap<&'static str, u32>,
    kind: &str,
) -> u32 {
    pile(world.resource::<kit::JobBook>())
        .get(kind)
        .copied()
        .unwrap_or(0)
}

fn report(world: &mut World, when: &str) {
    let line = {
        let book = world.resource::<kit::JobBook>();
        format!(
            "{when}: taken {:?}, paid {:?}, lost {:?}, dropped {:?}, {} refreshes",
            book.taken, book.paid, book.lost, book.abandoned, book.refreshed
        )
    };
    mark(world, line);
}
