//! drill_role_goals: the charter of each start role, from zero to met.
//!
//! Six worlds, one for each start role. In each the charter opens at zero, and
//! a claim made too early has to pay nothing. The role's own work is then done
//! three times (goods, wrecks, raiders, haulers, or any three ships taken
//! out), the step is claimed in the Jobs pane, a station is bought, and the
//! last step is claimed. More work and more claims after that must pay
//! nothing. What it is after is a step that counts the wrong work, pays twice,
//! or is lost between two worlds.
//!
//! The purse is filled before a station is bought, and the outlaw's hull is
//! healed.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use drill::{
    encounter_range::{body_wearing, park_off, the_player, window_streamed},
    kit, mark, Beat, Boot, Drill, DRILL_SEED,
};
use nova_protocol::{
    nova_interface::{
        deals::prelude::StationBuyCommand,
        jobs::prelude::{
            run_job_operation, GoalHandInCommand, JobOperationType, GOAL_HAND_IN,
            JOBS_GOAL_STEP_PREFIX,
        },
        pane::InterfacePaneType,
    },
    prelude::*,
};

/// Enough for a station, which costs a few million.
const PURSE: u32 = 1_000_000_000;
/// What pays for new offers on the boards.
const SMALL_PURSE: u32 = 500_000;
/// Steps a job gets before another is taken: 40 seconds of them, and 80 for
/// a hauler, which needs minutes of play for its leg.
const PATIENCE: u32 = 160;
const HAUL_PATIENCE: u32 = 320;
/// Steps the guns get at a hull before its parts are spent.
const GUN_STEPS: u32 = 12;

/// Each role, the job its charter counts, how long its act is and how fast
/// its clock runs. An outlaw's charter counts hulls and no job.
const CHARTERS: [(&str, &str, f32, f32); 6] = [
    ("base/industrial", "base/ore_delivery", 52.0, 1.0),
    ("base/transport", "base/freight_delivery", 52.0, 1.0),
    ("base/scavenger", "base/salvage_run", 60.0, 1.0),
    ("base/bounty_hunter", "base/raider_bounty", 60.0, 1.0),
    ("base/military", "base/patrol_escort", 200.0, 8.0),
    ("base/pirate", "base/outlaw_raid", 55.0, 1.0),
];

/// The claim of each act in [`CHARTERS`].
const MET: [&str; 6] = [
    "the industrial charter is met",
    "the transport charter is met",
    "the scavenger charter is met",
    "the bounty hunter charter is met",
    "the military charter is met",
    "the pirate charter is met",
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    /// The world is not ready yet.
    #[default]
    Arrive,
    /// Claims made before there is anything to claim.
    Early,
    /// Three pieces of the role's work.
    Work,
    /// Claim the first step, or the last.
    Claim(usize),
    Buy,
    /// Claims on a charter that is met.
    Late,
    /// More of the same work, which has nothing left to count for.
    After,
}

/// What one role's world came to.
#[derive(Clone, Debug, Default)]
struct Charter {
    title: String,
    /// Jobs of the role handed in, or hulls taken out.
    work: u64,
    /// The highest count the first step showed.
    counted: u64,
    /// Credits each claim paid, and what its step said it would.
    pay: Vec<(i64, i64)>,
    /// Claims that had to be refused.
    refused: u32,
    met: bool,
}

#[derive(Resource, Default)]
struct Log {
    role: usize,
    stage: Stage,
    steps: u32,
    job: Option<Job>,
    /// The purse before the claims of the last step.
    purse: u32,
    hull: Option<Entity>,
    charters: BTreeMap<usize, Charter>,
    faults: Vec<String>,
    /// Steps announced as ready and as paid by the world.
    ready: u32,
    paid: u32,
}

fn main() -> AppExit {
    let mut drill = Drill::new(
        "drill_role_goals",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: CHARTERS[0].0,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Log>();
        app.init_resource::<kit::Round>();
        kit::watch_the_jobs(app);
        app.add_observer(|_: On<GoalStepDone>, mut log: ResMut<Log>| log.ready += 1);
        app.add_observer(|_: On<GoalStepHandedIn>, mut log: ResMut<Log>| log.paid += 1);
    });
    for (index, (role, _, secs, _)) in CHARTERS.into_iter().enumerate() {
        drill = drill
            .act(role, secs, live_a_role)
            .enter(move |world| begin(world, index))
            .check(MET[index], move |world| {
                let log = world.resource::<Log>();
                let charter = log.charters.get(&index).cloned().unwrap_or_default();
                let exact = charter
                    .pay
                    .iter()
                    .all(|(paid, said)| paid == said && *said > 0);
                kit::claim(
                    charter.met && charter.pay.len() == 2 && exact && charter.work >= 3,
                    format!(
                        "'{}' at {:?}: {} pieces of work, counted {}, claims (paid, said) {:?}, \
                         {} refused",
                        charter.title,
                        log.stage,
                        charter.work,
                        charter.counted,
                        charter.pay,
                        charter.refused
                    ),
                )
            });
    }
    drill
        .check("only the role's own work counts", |world| {
            let log = world.resource::<Log>();
            kit::claim(
                log.faults.is_empty() && log.charters.len() == CHARTERS.len(),
                format!(
                    "{} charters, {} wrong {:?}",
                    log.charters.len(),
                    log.faults.len(),
                    log.faults.first()
                ),
            )
        })
        .check("early and late claims are refused", |world| {
            let log = world.resource::<Log>();
            let refused: u32 = log.charters.values().map(|charter| charter.refused).sum();
            kit::claim(
                refused >= 2 * CHARTERS.len() as u32,
                format!("{refused} claims refused with no pay"),
            )
        })
        .check("the world announces each step once", |world| {
            let log = world.resource::<Log>();
            let claims: usize = log.charters.values().map(|charter| charter.pay.len()).sum();
            kit::claim(
                log.ready as usize == claims && log.paid as usize == claims && claims > 0,
                format!(
                    "{claims} claims, {} steps announced ready, {} announced paid",
                    log.ready, log.paid
                ),
            )
        })
        .check("one player flies", kit::one_player_flies)
        .run()
}

fn begin(world: &mut World, index: usize) {
    kit::hold_fire(world);
    kit::warp(world, 1.0);
    let mut log = world.resource_mut::<Log>();
    log.role = index;
    log.stage = Stage::Arrive;
    log.steps = 0;
    log.job = None;
    log.hull = None;
    log.charters.insert(index, Charter::default());
}

/// The step of the charter at `index`: what it has, needs and pays.
fn step_of(world: &World, index: usize) -> Option<(u64, u64, u32)> {
    world
        .resource::<GoalProgress>()
        .steps
        .get(index)
        .map(|step| (step.line.have, step.line.need, step.reward_cr))
}

fn paid_steps(world: &World) -> usize {
    world.resource::<GoalRecord>().paid.len()
}

fn go_on(world: &mut World, stage: Stage) {
    let mut log = world.resource_mut::<Log>();
    log.stage = stage;
    log.steps = 0;
}

fn fault(world: &mut World, text: String) {
    let mut log = world.resource_mut::<Log>();
    let role = CHARTERS[log.role].0;
    log.faults.push(format!("{role}: {text}"));
}

fn charter(world: &mut World, change: impl FnOnce(&mut Charter)) {
    let mut log = world.resource_mut::<Log>();
    let role = log.role;
    change(log.charters.entry(role).or_default());
}

fn live_a_role(world: &mut World, beat: Beat) {
    if !beat.every(0.25) {
        return;
    }
    let (index, stage, steps) = {
        let mut log = world.resource_mut::<Log>();
        log.steps += 1;
        (log.role, log.stage, log.steps)
    };
    let (role, _, _, speed) = CHARTERS[index];
    match stage {
        Stage::Arrive => arrive(world, role, steps),
        Stage::Early => {
            // The first call makes the claims, the second reads the answer.
            if ask_for_nothing(world, steps) {
                kit::warp(world, speed);
                kit::set_credits(world, SMALL_PURSE);
                go_on(world, Stage::Work);
            }
        }
        Stage::Work => {
            work(world, index, steps);
            count_the_work(world, index);
            if step_of(world, 0).is_some_and(|(have, need, _)| have >= need) {
                kit::hold_fire(world);
                kit::warp(world, 1.0);
                go_on(world, Stage::Claim(0));
            }
        }
        Stage::Claim(step) => claim(world, step, steps),
        Stage::Buy => buy_a_station(world, steps),
        Stage::Late => {
            if ask_for_nothing(world, steps) {
                kit::warp(world, speed);
                kit::set_credits(world, SMALL_PURSE);
                go_on(world, Stage::After);
            }
        }
        Stage::After => {
            work(world, index, steps);
            count_the_work(world, index);
            if paid_steps(world) != 2 {
                let paid = paid_steps(world);
                fault(world, format!("{paid} steps paid on a met charter"));
            }
        }
    }
}

/// Get into the world of `role`, and read its charter as it opens.
fn arrive(world: &mut World, role: &str, steps: u32) {
    if kit::on_the_menu(world) {
        if steps.is_multiple_of(4) {
            kit::new_game(world, DRILL_SEED, role, false);
        }
        return;
    }
    let live = world
        .get_resource::<OpenWorldSession>()
        .is_some_and(|session| session.role.as_str() == role);
    if !live {
        kit::leave_for_the_menu(world);
        return;
    }
    if !kit::playing(world) || !window_streamed(world) || kit::docked_at(world).is_none() {
        return;
    }
    let progress = world.resource::<GoalProgress>().clone();
    if progress.is_empty() {
        return;
    }
    let taken = world.resource::<GoalRecord>().hulls_taken;
    let clean = progress.steps.len() == 2
        && progress
            .steps
            .iter()
            .all(|step| step.line.have == 0 && step.reward_cr == 0)
        && paid_steps(world) == 0
        && taken == 0;
    if !clean {
        fault(
            world,
            format!("the charter opens with {:?}, {taken} hulls", progress.steps),
        );
    }
    mark(world, format!("{role}: '{}'", progress.title));
    charter(world, |charter| charter.title = progress.title.clone());
    kit::sh(world, "cheats enable");
    kit::sh(world, "ammo @player infinite on");
    go_on(world, Stage::Early);
}

/// Claim every step, and one that is not there, when none can be paid. True
/// on the call that read the answer.
fn ask_for_nothing(world: &mut World, steps: u32) -> bool {
    if steps == 1 {
        let purse = kit::purse(world);
        world.resource_mut::<Log>().purse = purse;
        for step in [0, 1, 9] {
            world.write_message(GoalHandInCommand { step });
        }
        return false;
    }
    let before = world.resource::<Log>().purse;
    let after = kit::purse(world);
    let paid = paid_steps(world);
    let met = world.resource::<Log>().charters[&world.resource::<Log>().role].met;
    if after == before && paid == if met { 2 } else { 0 } {
        charter(world, |charter| charter.refused += 3);
    } else {
        fault(
            world,
            format!("a claim for nothing: {before} to {after} cr, {paid} steps paid"),
        );
    }
    true
}

/// The first step counts each piece of work once, and nothing else.
fn count_the_work(world: &mut World, index: usize) {
    let Some((have, _, _)) = step_of(world, 0) else {
        return;
    };
    let design = CHARTERS[index].1;
    let done = if design == "base/outlaw_raid" {
        u64::from(world.resource::<GoalRecord>().hulls_taken)
    } else {
        world
            .resource::<Jobs>()
            .completed()
            .iter()
            .filter(|job| job.job_id.as_ref().is_some_and(|id| id.as_str() == design))
            .count() as u64
    };
    let last = world
        .resource::<Log>()
        .charters
        .get(&index)
        .map_or(0, |charter| charter.counted);
    // The tracker runs once a frame, so it may be one piece behind.
    if have > done || done > have + 1 || have < last {
        fault(
            world,
            format!("the step counts {have} after {done} pieces of work and {last} before"),
        );
    }
    charter(world, |charter| {
        charter.work = done;
        charter.counted = have;
    });
}

fn work(world: &mut World, index: usize, steps: u32) {
    let design = CHARTERS[index].1;
    if design == "base/outlaw_raid" {
        raid(world);
        return;
    }
    let Some(job) = world.resource::<Log>().job.clone() else {
        take_one(world, design, steps);
        return;
    };
    let gone = !world.resource::<Jobs>().holds(&job.id);
    let patience = if matches!(job.kind, JobType::Escort { .. }) {
        HAUL_PATIENCE
    } else {
        PATIENCE
    };
    if gone || steps > patience {
        if !gone {
            let _ = run_job_operation(world, JobOperationType::Drop, &job.id);
        }
        let hauler = match &job.kind {
            JobType::Escort { hauler, .. } => body_wearing(world, hauler),
            _ => None,
        };
        let at = hauler.and_then(|hauler| {
            let speed = world.get::<LinearVelocity>(hauler)?.0.length();
            Some((world.get::<Transform>(hauler)?.translation, speed))
        });
        mark(
            world,
            format!("{design}: {} came to nothing, hauler at {at:?}", job.id),
        );
        kit::undock(world);
        let mut log = world.resource_mut::<Log>();
        log.job = None;
        log.steps = 0;
        return;
    }
    if !kit::job_is_ready(world, &job) {
        kit::work_on_the_job(world, &job);
        return;
    }
    if kit::go_to_station(world, &job.posted_by().to_string()) && kit::hand_in_the_job(world, &job)
    {
        let mut log = world.resource_mut::<Log>();
        log.job = None;
        log.steps = 0;
    }
}

/// Take an offer of the role's own design off the docked board. With none
/// posted, pay for a new offer, and go to the next station after a few.
fn take_one(world: &mut World, design: &str, steps: u32) {
    let docked = kit::docked_at(world).map(|(station, _)| station);
    let board = docked
        .and_then(|station| world.get::<JobBoard>(station))
        .map(|board| board.0.clone());
    let Some(board) = board else {
        kit::tour(world);
        return;
    };
    for job in &board {
        let ours = job.job_id.as_ref().is_some_and(|id| id.as_str() == design);
        if ours
            && !world.resource::<Jobs>().holds(&job.id)
            && run_job_operation(world, JobOperationType::Accept, &job.id).is_ok()
        {
            let mut log = world.resource_mut::<Log>();
            log.job = Some(job.clone());
            log.steps = 0;
            return;
        }
    }
    if steps % 24 == 23 {
        kit::tour(world);
        return;
    }
    if let Some(job) = kit::pick(&board, steps, 3) {
        if !world.resource::<Jobs>().holds(&job.id) {
            let _ = run_job_operation(world, JobOperationType::Refresh, &job.id);
        }
    }
}

/// Take the next generated ship out. One that outlasts the guns has its
/// weapons and engines spent in the player's name, or one ship could take the
/// act. The hull stays whole: the charter counts a ship that is neutralized,
/// and one blown apart in a single tick never is.
fn raid(world: &mut World) {
    if kit::docked_at(world).is_some() {
        kit::undock(world);
        return;
    }
    let Some(player) = the_player(world) else {
        return;
    };
    let hull = world.resource::<Log>().hull.filter(|hull| {
        world.get_entity(*hull).is_ok() && world.get::<NeutralizedMarker>(*hull).is_none()
    });
    let Some(hull) = hull else {
        kit::hold_fire(world);
        let mut near: Vec<(f32, Entity)> = kit::all::<(
            With<SpaceshipRootMarker>,
            With<GeneratedBodyId>,
            With<TraderMarket>,
            Without<StationMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<NeutralizedMarker>,
        )>(world)
        .into_iter()
        .map(|hull| (kit::gap_between(world, player, hull), hull))
        .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut log = world.resource_mut::<Log>();
        log.hull = near.first().map(|(_, hull)| *hull);
        log.steps = 0;
        return;
    };
    // Every ship near is after an outlaw, and this is no test of armor.
    kit::heal(world, player);
    let steps = world.resource::<Log>().steps;
    if steps % 8 == 1 {
        park_off(world, hull, Meters(500.0));
        world.entity_mut(player).insert(CombatLock(Some(hull)));
    }
    if steps <= GUN_STEPS {
        kit::shoot(world, steps % 8 > 1);
        return;
    }
    kit::hold_fire(world);
    for section in live_ship_sections(world, hull) {
        let part = world.entity(section);
        if !(part.contains::<TurretSectionMarker>()
            || part.contains::<TorpedoSectionMarker>()
            || part.contains::<RailgunSectionMarker>()
            || part.contains::<ThrusterSectionMarker>())
        {
            continue;
        }
        let left = world
            .get::<Health>(section)
            .map_or(0.0, |health| health.current);
        if left > 0.0 {
            world.trigger(HealthApplyDamage {
                entity: section,
                source: Some(player),
                amount: left,
            });
        }
    }
}

/// Claim the step in the Jobs pane: its row, then its Hand in.
fn claim(world: &mut World, step: usize, steps: u32) {
    if paid_steps(world) > step {
        let (said, before) = {
            let said = step_of(world, step).map_or(0, |(_, _, reward)| i64::from(reward));
            (said, i64::from(world.resource::<Log>().purse))
        };
        let paid = i64::from(kit::purse(world)) - before;
        charter(world, |charter| {
            charter.pay.push((paid, said));
            charter.met = step == 1;
        });
        mark(world, format!("step {} paid {paid} cr", step + 1));
        kit::show(world, PauseStates::Unpaused);
        go_on(world, if step == 0 { Stage::Buy } else { Stage::Late });
        return;
    }
    match steps % 6 {
        1 => {
            let purse = kit::purse(world);
            world.resource_mut::<Log>().purse = purse;
            kit::open_pane(world, InterfacePaneType::Jobs);
        }
        3 => {
            kit::press(world, &format!("{JOBS_GOAL_STEP_PREFIX}{step}"));
        }
        5 => {
            kit::press(world, GOAL_HAND_IN);
        }
        _ => {}
    }
}

/// Buy the station the player is docked at, with its keeper made an ally.
fn buy_a_station(world: &mut World, steps: u32) {
    if step_of(world, 1).is_some_and(|(have, need, _)| have >= need) {
        go_on(world, Stage::Claim(1));
        return;
    }
    let Some((station, _)) = kit::docked_at(world) else {
        kit::tour(world);
        return;
    };
    if let Some(civilization) = kit::civilization_of(world, station) {
        if kit::relation_of(world, civilization) != RelationType::Ally {
            kit::set_relation(world, civilization, RelationType::Ally);
            return;
        }
    }
    if steps.is_multiple_of(4) {
        kit::set_credits(world, PURSE);
        world.write_message(StationBuyCommand);
    }
}
