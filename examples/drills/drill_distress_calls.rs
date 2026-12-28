//! drill_distress_calls: the player calls for help, and answers those who do.
//!
//! First the player's own hull is stranded again and again, for want of a
//! drive, a flight computer or a docking port. The call goes out from the
//! Hull pane, and it is answered, cancelled, or refused by a station whose
//! civilization turned while it ran. Then hulls in empty space hail the
//! player with a mayday or a call for supplies, which is taken and flown to,
//! or declined. What it is after is a bill that is not the one that was
//! shown, a rescue that leaves the ship stranded, money for a call nobody
//! answered, and a hail that pays twice or never.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{
    encounter_range::{body_wearing, park_off, the_player},
    kit, mark, Boot, Drill, DRILL_SEED,
};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// What the ship holds before a rescue: enough, and less than the bare fee.
const PURSE: u32 = 50_000;
const POOR: u32 = 50;
/// Game seconds per real second while a call runs.
const WARP: f32 = 6.0;
/// Steps of half a second one stage may take.
const PATIENCE: u32 = 24;

/// How a call of the player's own is to end, and why it is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CallType {
    NoDrive,
    NoComputer,
    NoPortAndPoor,
    Cancelled,
    TurnedAway,
}

const CALLS: [CallType; 5] = [
    CallType::NoDrive,
    CallType::Cancelled,
    CallType::NoComputer,
    CallType::TurnedAway,
    CallType::NoPortAndPoor,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Leaving,
    Breaking,
    Quoting,
    Calling,
    Placed,
    Running,
    Docking,
}

/// The call of the moment.
#[derive(Resource, Default)]
struct Call {
    n: u32,
    stage: Stage,
    waited: u32,
    before: u32,
    charged: u32,
    chain: Vec<String>,
    station: String,
}

/// The hail of the moment.
struct Hail {
    job: Job,
    declined: bool,
    held: bool,
}

/// What the run counted.
#[derive(Resource, Default)]
struct Log {
    /// The ends the game told of, unread.
    ends: Vec<RescueEndType>,
    calls: BTreeMap<CallType, u32>,
    rebuilt: usize,
    paid: u64,
    hail: Option<Hail>,
    round: u32,
    fired: bool,
    hail_wait: u32,
    /// Hails answered by kind, and what they paid.
    answered: BTreeMap<&'static str, u32>,
    declined: u32,
    earned: u64,
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_distress_calls",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/scavenger",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Call>();
        app.init_resource::<Log>();
        app.add_systems(
            Update,
            |mut told: MessageReader<RescueCallEnded>, mut log: ResMut<Log>| {
                log.ends.extend(told.read().map(|ended| ended.end.clone()));
            },
        );
    })
    .act("a guest at the station", 15.0, kit::watch_the_nodes)
    .act("stranded, and calling", 165.0, |world, beat| {
        if beat.every(0.5) {
            call_for_help(world);
        }
    })
    .check("a rescue costs the bill and mends the ship", |world| {
        let log = world.resource::<Log>();
        let of = |kind| log.calls.get(&kind).copied().unwrap_or_default();
        let answered = [
            of(CallType::NoDrive),
            of(CallType::NoComputer),
            of(CallType::NoPortAndPoor),
        ];
        kit::claim(
            answered.iter().all(|calls| *calls >= 2) && log.faults.is_empty(),
            format!(
                "answered without a drive {}, a computer {}, a port and money {}: {} sections \
                 rebuilt, {} cr paid, faults {:?}",
                answered[0], answered[1], answered[2], log.rebuilt, log.paid, log.faults
            ),
        )
    })
    .check("a call nobody answers is free", |world| {
        let log = world.resource::<Log>();
        let of = |kind| log.calls.get(&kind).copied().unwrap_or_default();
        let (cancelled, refused) = (of(CallType::Cancelled), of(CallType::TurnedAway));
        kit::claim(
            cancelled >= 2 && refused >= 2,
            format!("{cancelled} cancelled and {refused} turned away for nothing"),
        )
    })
    .act("others call", 120.0, |world, beat| {
        if beat.every(0.5) {
            answer_the_hails(world);
        }
    })
    .enter(|world| {
        kit::warp(world, 1.0);
        kit::show(world, PauseStates::Unpaused);
        kit::sh(world, "cheats enable");
        world.resource_mut::<Log>().faults.clear();
        make_the_ship_whole(world);
    })
    .check("a hail pays its reward once", |world| {
        let log = world.resource::<Log>();
        let of = |kind| log.answered.get(kind).copied().unwrap_or_default();
        kit::claim(
            of("Distress") >= 2 && of("Supply") >= 2 && log.faults.is_empty(),
            format!(
                "hails answered {:?} for {} cr, faults {:?}",
                log.answered, log.earned, log.faults
            ),
        )
    })
    .check("a declined hail is over", |world| {
        let declined = world.resource::<Log>().declined;
        kit::claim(
            declined >= 2,
            format!("{declined} hails declined and ended"),
        )
    })
    .hold("nobody calls", 15.0)
    .enter(|world| {
        kit::undock(world);
        kit::sh(world, "job decline 1");
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Stand every lost section up again, by the shell.
fn make_the_ship_whole(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    let live = kit::section_ids(world);
    let lost: Vec<String> = world
        .get::<ShipDesignSections>(player)
        .map(|design| design.0.iter().map(|section| section.id.clone()).collect())
        .unwrap_or_default();
    // A section hangs on others, so a few passes stand the outer ones up.
    for _ in 0..3 {
        for section in lost.iter().filter(|id| !live.contains(id)) {
            kit::sh(world, &format!("section @player rebuild {section}"));
        }
    }
}

fn fail(world: &mut World, what: String) {
    mark(world, what.clone());
    world.resource_mut::<Log>().faults.push(what);
}

fn go_on(world: &mut World, stage: Stage) {
    let mut call = world.resource_mut::<Call>();
    call.stage = stage;
    call.waited = 0;
}

/// Leave this call behind and begin the next.
fn next_call(world: &mut World) {
    kit::warp(world, 1.0);
    kit::show(world, PauseStates::Unpaused);
    world.resource_mut::<Call>().n += 1;
    go_on(world, Stage::Leaving);
}

/// One step of the player's own call.
fn call_for_help(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    let (n, stage, waited) = {
        let mut call = world.resource_mut::<Call>();
        call.waited += 1;
        (call.n, call.stage, call.waited)
    };
    let kind = CALLS[n as usize % CALLS.len()];
    if waited > PATIENCE {
        fail(
            world,
            format!("call {n} ({kind:?}) stood still at {stage:?}"),
        );
        next_call(world);
        return;
    }
    match stage {
        Stage::Leaving => {
            let Some((station, _)) = kit::nearest_station(world) else {
                return;
            };
            if let Some(civilization) = kit::civilization_of(world, station) {
                kit::set_relation(world, civilization, RelationType::Neutral);
            }
            if world.get::<DockedShip>(player).is_some() {
                kit::undock(world);
                return;
            }
            park_off(world, station, Meters(3_000.0 + 500.0 * (n % 5) as f32));
            go_on(world, Stage::Breaking);
        }
        Stage::Breaking => {
            let gone = match kind {
                CallType::NoComputer => kit::parts_of::<ControllerSectionMarker>(world, player),
                CallType::NoPortAndPoor => kit::parts_of::<DockingSectionMarker>(world, player),
                _ => kit::parts_of::<ThrusterSectionMarker>(world, player),
            };
            for section in gone {
                kit::kill(world, section);
            }
            let purse = if kind == CallType::NoPortAndPoor {
                POOR
            } else {
                PURSE
            };
            kit::set_credits(world, purse);
            world.resource_mut::<Call>().before = purse;
            world.resource_mut::<Log>().ends.clear();
            go_on(world, Stage::Quoting);
        }
        Stage::Quoting => read_the_quote(world, player, kind),
        Stage::Calling => {
            if world.get::<ShipRescueCall>(player).is_some() {
                go_on(world, Stage::Placed);
            } else {
                kit::open_pane(world, InterfacePaneType::Hull);
                kit::press(world, "HullSosCall");
            }
        }
        Stage::Placed => {
            let Some(call) = world.get::<ShipRescueCall>(player).cloned() else {
                return;
            };
            world.resource_mut::<Call>().station = call.station.to_string();
            match kind {
                CallType::Cancelled => {
                    // The button shows a frame or two after the call.
                    if !kit::press(world, "HullSosCancel") {
                        return;
                    }
                }
                CallType::TurnedAway => {
                    kit::set_relation(world, call.civilization, RelationType::Enemy);
                }
                _ => {}
            }
            if kind != CallType::Cancelled {
                kit::show(world, PauseStates::Unpaused);
                kit::warp(world, WARP);
            }
            go_on(world, Stage::Running);
        }
        Stage::Running => read_the_end(world, kind),
        Stage::Docking => read_the_rescue(world, player, kind),
    }
}

fn read_the_quote(world: &mut World, player: Entity, kind: CallType) {
    let Some(quote) = rescue_quote(world, player) else {
        return;
    };
    let reason = match kind {
        CallType::NoComputer => StrandedType::NoFlightComputer,
        CallType::NoPortAndPoor => StrandedType::NoDockingPort,
        _ => StrandedType::NoThruster,
    };
    let before = world.resource::<Call>().before;
    // A ship short of money pays what it has.
    let due = quote.bill.owed_cr.min(u64::from(before));
    if !quote.reasons.contains(&reason)
        || quote.chain.is_empty()
        || u64::from(quote.bill.charged_cr) != due
        || quote.bill.owed_cr < u64::from(RESCUE_FEE_CR)
    {
        fail(
            world,
            format!("{kind:?} with {before} cr is quoted {quote:?}"),
        );
    }
    let mut call = world.resource_mut::<Call>();
    call.charged = quote.bill.charged_cr;
    call.chain = quote.chain;
    go_on(world, Stage::Calling);
}

fn read_the_end(world: &mut World, kind: CallType) {
    let Some(end) = world.resource_mut::<Log>().ends.pop() else {
        return;
    };
    let purse = kit::purse(world);
    let call = world.resource::<Call>();
    let (before, charged) = (call.before, call.charged);
    let right = match (&end, kind) {
        (RescueEndType::Cancelled, CallType::Cancelled)
        | (RescueEndType::Refused, CallType::TurnedAway) => purse == before,
        (
            RescueEndType::Answered { paid_cr },
            CallType::NoDrive | CallType::NoComputer | CallType::NoPortAndPoor,
        ) => *paid_cr == charged && purse == before - charged,
        _ => false,
    };
    if !right {
        fail(
            world,
            format!("{kind:?} ended {end:?}: {before} cr, bill {charged} cr, {purse} cr left"),
        );
        next_call(world);
        return;
    }
    if matches!(end, RescueEndType::Answered { .. }) {
        world.resource_mut::<Log>().paid += u64::from(charged);
        go_on(world, Stage::Docking);
    } else {
        *world.resource_mut::<Log>().calls.entry(kind).or_default() += 1;
        next_call(world);
    }
}

/// The ship is docked where the call went, with the chain standing again.
fn read_the_rescue(world: &mut World, player: Entity, kind: CallType) {
    let Some((_, station)) = kit::docked_at(world) else {
        return;
    };
    let live = kit::section_ids(world);
    let called = world.resource::<Call>().station.clone();
    let chain = world.resource::<Call>().chain.clone();
    let lost: Vec<&String> = chain.iter().filter(|id| !live.contains(id)).collect();
    let still = stranded_facts(world, player);
    let moves = still.working_thruster && still.working_computer;
    if station != called || !lost.is_empty() || !moves {
        fail(
            world,
            format!("{kind:?}: {called} answered, docked at {station}, still lost {lost:?}"),
        );
    }
    let mut log = world.resource_mut::<Log>();
    log.rebuilt += chain.len();
    *log.calls.entry(kind).or_default() += 1;
    next_call(world);
}

/// One step of a hail: fire it, take it or not, fly to its caller.
fn answer_the_hails(world: &mut World) {
    let round = world.resource::<Log>().round;
    if !world.resource::<Log>().fired {
        if kit::docked_at(world).is_some() {
            kit::undock(world);
            return;
        }
        hail_the_player(world, round);
        kit::set_credits(world, PURSE);
        let mut log = world.resource_mut::<Log>();
        log.fired = true;
        log.hail_wait = 0;
        return;
    }
    world.resource_mut::<Log>().hail_wait += 1;
    if world.resource::<Log>().hail_wait > PATIENCE * 2 {
        fail(world, format!("hail {round} came to nothing in time"));
        next_hail(world);
        return;
    }
    let Some(hail) = world.resource_mut::<Log>().hail.take() else {
        let record = world.resource::<Encounters>();
        let offer = record.offer.clone();
        // No caller is placed where no spot ahead is clear: try elsewhere.
        let none = record.live.is_none() && offer.is_none();
        if none && world.resource::<Log>().hail_wait.is_multiple_of(6) {
            hail_the_player(world, round);
            return;
        }
        // The caller has to stand before there is anything to fly to.
        let Some(offer) = offer.filter(|offer| body_wearing(world, &offer.job.id.poster).is_some())
        else {
            return;
        };
        world.resource_mut::<Log>().hail = Some(Hail {
            job: offer.job,
            declined: round % 5 >= 3,
            held: false,
        });
        return;
    };
    let id = hail.job.id.clone();
    if !hail.held {
        let verb = if hail.declined { "decline" } else { "accept" };
        if !kit::sh(world, &format!("job {verb} 1")) {
            fail(world, format!("the shell would not {verb} {id}"));
            next_hail(world);
            return;
        }
        if hail.declined {
            let record = world.resource::<Encounters>();
            let over = record.offer.is_none() && record.live.is_none();
            if over && !world.resource::<Jobs>().holds(&id) {
                world.resource_mut::<Log>().declined += 1;
            } else {
                fail(world, format!("declined {id} still stands"));
            }
            next_hail(world);
            return;
        }
        if !world.resource::<Jobs>().holds(&id) {
            fail(world, format!("accepted {id} is not held"));
        }
        world.resource_mut::<Log>().hail = Some(Hail { held: true, ..hail });
        return;
    }
    if !world.resource::<Jobs>().is_completed(&id) {
        kit::work_on_the_job(world, &hail.job);
        world.resource_mut::<Log>().hail = Some(hail);
        return;
    }
    let reward = hail.job.reward.total_cr();
    let purse = kit::purse(world);
    if purse != PURSE + reward {
        fail(
            world,
            format!("{id} promised {reward} cr and left {purse} of {PURSE} cr"),
        );
    }
    let mut log = world.resource_mut::<Log>();
    log.earned += u64::from(reward);
    *log.answered.entry(hail.job.kind.name()).or_default() += 1;
    next_hail(world);
}

/// Have a hull hail the player in open space: a mayday, then a call for
/// supplies, in turn.
fn hail_the_player(world: &mut World, round: u32) {
    kit::go_to_open_space(world);
    let design = if round.is_multiple_of(2) {
        "base/distress_call"
    } else {
        "base/supply_call"
    };
    kit::fire_encounter(world, design);
}

fn next_hail(world: &mut World) {
    let mut log = world.resource_mut::<Log>();
    log.round += 1;
    log.fired = false;
    log.hail = None;
}
