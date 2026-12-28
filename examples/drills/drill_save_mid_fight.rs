//! drill_save_mid_fight: a fight saved with rounds in the air, loaded, and
//! read against what it was.
//!
//! Each lap closes on the raiders of an ambush, takes a combat lock by the
//! radar, fires, and saves while both sides shoot: by turns with the pause
//! menu's leave and a Load from the menu, and with a save followed by Load
//! last save in place. The clocks are held when the save copies the world and
//! until the load shows it, so every round, hull, lock, job and queue has to
//! read the same on both sides. Then the fight has to go on. What it is after
//! is a round that is lost or doubled, a target that is another hull, and a
//! world that comes back frozen.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use avian3d::prelude::{LinearVelocity, Position};
use bevy::prelude::*;
use drill::{
    encounter_range::{body_wearing, the_player},
    kit, mark, Beat, Boot, Drill,
};
use nova_protocol::prelude::*;

/// Rounds that have to fly before a lap saves.
const LEAST_ROUNDS: usize = 5;
/// Where the fight stands.
const RANGE: Meters = Meters(700.0);
/// Steps of a quarter second a lap may wait for one thing.
const PATIENCE: u32 = 100;
/// How long the fight goes on after a load, in steps.
const FIGHT_ON: u32 = 24;

/// One hull as a save has to keep it.
#[derive(Clone, Debug, PartialEq)]
struct Hull {
    at: Vec3,
    velocity: Vec3,
    sections: BTreeMap<String, f32>,
    target: Option<String>,
}

/// One frame of the fight.
#[derive(Clone, Debug, PartialEq)]
struct Fight {
    /// Every round by its kind: place and velocity.
    rounds: BTreeMap<&'static str, Vec<(Vec3, Vec3)>>,
    hulls: BTreeMap<String, Hull>,
    combat: Option<String>,
    travel: Option<String>,
    jobs: Vec<Job>,
    encounters: Encounters,
    research: PlayerResearch,
    crafts: usize,
    credits: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Closing,
    Saving,
    Loading,
    Going,
}

/// The laps and what they found.
#[derive(Resource, Default)]
struct Laps {
    name: Option<String>,
    stage: Stage,
    steps: u32,
    /// The world as the save of this lap copied it.
    saved: Option<Fight>,
    /// Set while a save of the drill's runs, so a sector save is not read.
    armed: bool,
    /// Whether a load was running at the end of the last frame.
    resuming: bool,
    from_menu: u32,
    in_place: u32,
    /// Rounds, locks and jobs that came back over all laps.
    rounds: usize,
    locks: u32,
    jobs: usize,
    hulls: usize,
    faults: Vec<String>,
    /// Laps after which rounds landed or ran out and new ones flew.
    alive: u32,
    /// The rounds of the loaded frame, to see them go.
    old: Vec<Entity>,
}

fn main() -> AppExit {
    Drill::new("drill_save_mid_fight", Boot::saved_world())
        .setup(|app| {
            app.init_resource::<Laps>();
            app.init_resource::<kit::JobBook>();
            app.add_systems(Last, read_both_sides);
        })
        .act("jobs taken at the station", 25.0, |world, beat| {
            if beat.every(1.0) {
                let n = beat.count(1.0);
                let held = world.resource::<Jobs>().held().len();
                if held < 3 {
                    kit::take_a_job(
                        world,
                        &["Bounty", "Salvage", "Delivery", "Escort", "Supply"],
                        n,
                    );
                }
            }
        })
        .enter(|world| {
            let name = world
                .get_resource::<WorldSaveSession>()
                .map(|session| session.name().to_string());
            world.resource_mut::<Laps>().name = name;
            kit::set_credits(world, 50_000);
            kit::sh(world, "cheats enable");
            kit::sh(world, "ammo @player infinite on");
            // Two queues that have to stand still over a load.
            kit::load_the_hold(world, &[("base/IronOre", 8)]);
            kit::sh(world, "craft base/iron_plate 4");
        })
        .check("jobs run before the first save", |world| {
            let held = world.resource::<Jobs>().held().len();
            kit::claim(held >= 1, format!("{held} jobs held"))
        })
        .act("save, leave and load", 150.0, |world, beat| {
            lap(world, beat, false);
        })
        .enter(|world| {
            kit::go_to_open_space(world);
        })
        .check("a fight comes back from the menu as it was", the_laps_match)
        .act("save and load in place", 120.0, |world, beat| {
            lap(world, beat, true);
        })
        .check("a fight comes back in place as it was", the_laps_match)
        .check("rounds, locks and jobs were in the saves", |world| {
            let laps = world.resource::<Laps>();
            kit::claim(
                laps.from_menu >= 2
                    && laps.in_place >= 2
                    && laps.rounds >= 20
                    && laps.locks >= 2
                    && laps.jobs >= 4
                    && laps.hulls > (laps.from_menu + laps.in_place) as usize,
                format!(
                    "{} loads from the menu, {} in place: {} rounds, {} locks, {} jobs, {} hulls",
                    laps.from_menu, laps.in_place, laps.rounds, laps.locks, laps.jobs, laps.hulls
                ),
            )
        })
        .check("the fight goes on after a load", |world| {
            let laps = world.resource::<Laps>();
            let loads = laps.from_menu + laps.in_place;
            // The act may end between a load and the look at what follows.
            kit::claim(
                laps.alive >= 3 && laps.alive + 2 >= loads,
                format!("{} of {loads} loaded fights went on", laps.alive),
            )
        })
        .act("back in one piece", 15.0, |world, beat| {
            if beat.every(1.0) {
                kit::show(world, PauseStates::Unpaused);
                if kit::on_the_menu(world) {
                    load_from_the_menu(world);
                } else {
                    kit::get_back_in_flight(world, "base/bounty_hunter", true);
                }
            }
        })
        .enter(|world| {
            kit::hold_fire(world);
            kit::rest_the_radar(world);
        })
        .check("one player ship flies", kit::one_player_flies)
        .run()
}

fn the_laps_match(world: &mut World) -> Result<String, String> {
    let laps = world.resource::<Laps>();
    let loads = laps.from_menu + laps.in_place;
    kit::claim(
        loads >= 2 && laps.faults.is_empty(),
        format!("{loads} loads compared, wrong {:?}", laps.faults),
    )
}

/// The id a save knows `body` by.
fn id_of(world: &World, body: Option<Entity>) -> Option<String> {
    world.get::<EntityId>(body?).map(|id| id.0.clone())
}

fn rounds_of<M: Component>(world: &mut World) -> Vec<(Vec3, Vec3)> {
    let mut rounds: Vec<(Vec3, Vec3)> = world
        .query_filtered::<(&Transform, Option<&RoundVelocity>, Option<&LinearVelocity>), With<M>>()
        .iter(world)
        .map(|(place, round, body)| {
            let velocity = round
                .map(|round| round.0)
                .or(body.map(|body| body.0))
                .unwrap_or(Vec3::ZERO);
            (place.translation, velocity)
        })
        .collect();
    rounds.sort_by(|a, b| {
        let key = |v: &Vec3| v.to_array();
        key(&a.0)
            .partial_cmp(&key(&b.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rounds
}

fn read_the_fight(world: &mut World) -> Option<Fight> {
    let player = the_player(world)?;
    let rounds = [
        ("shell", rounds_of::<TurretBulletProjectileMarker>(world)),
        ("torpedo", rounds_of::<TorpedoProjectileMarker>(world)),
        ("slug", rounds_of::<RailgunSlugProjectileMarker>(world)),
    ]
    .into_iter()
    .collect();
    // The hulls that take part: the player's and those of the ambush.
    let bodies: Vec<GeneratedBodyId> = world
        .resource::<Encounters>()
        .live
        .as_ref()
        .map(|live| live.bodies.clone())
        .unwrap_or_default();
    let mut parties = vec![player];
    for id in &bodies {
        parties.extend(body_wearing(world, id));
    }
    let mut hulls = BTreeMap::new();
    for hull in parties {
        let sections = live_ship_sections(world, hull)
            .into_iter()
            .filter_map(|section| {
                Some((
                    world.get::<EntityId>(section)?.0.clone(),
                    world.get::<Health>(section)?.current,
                ))
            })
            .collect();
        let target = world.get::<AITarget>(hull).and_then(|target| target.0);
        let read = Hull {
            at: world.get::<Position>(hull)?.0,
            velocity: world.get::<LinearVelocity>(hull)?.0,
            sections,
            target: id_of(world, target),
        };
        hulls.insert(id_of(world, Some(hull))?, read);
    }
    let (combat, travel) = kit::the_locks(world);
    Some(Fight {
        rounds,
        hulls,
        combat: id_of(world, combat),
        travel: id_of(world, travel),
        jobs: world.resource::<Jobs>().held().to_vec(),
        encounters: world.resource::<Encounters>().clone(),
        research: world.resource::<PlayerResearch>().clone(),
        crafts: kit::crafts_queued(world),
        credits: kit::purse(world),
    })
}

/// At the end of a frame: read the world on the frame a save copied it, and
/// on the frame a load put it back. The clocks are held on both.
fn read_both_sides(world: &mut World) {
    let armed = world.resource::<Laps>().armed;
    if armed {
        let written = world
            .get_resource::<WorldSaveSession>()
            .is_some_and(|session| {
                session.is_writing()
                    || matches!(session.leave_save(), Some(LeaveSaveType::Saved { .. }))
            });
        let fight = read_the_fight(world);
        let failed = world
            .get_resource::<WorldSaveSession>()
            .and_then(|session| match session.leave_save() {
                Some(LeaveSaveType::Failed(why)) => Some(format!("a save failed: {why}")),
                _ => None,
            });
        let mut laps = world.resource_mut::<Laps>();
        laps.saved = fight.or(laps.saved.take());
        laps.armed = !written && failed.is_none();
        laps.faults.extend(failed);
    }
    let resuming = world.contains_resource::<WorldResumeProgress>();
    let was = std::mem::replace(&mut world.resource_mut::<Laps>().resuming, resuming);
    if !was || resuming || world.resource::<Laps>().stage != Stage::Loading {
        return;
    }
    let back = read_the_fight(world);
    let Some(left) = world.resource_mut::<Laps>().saved.take() else {
        return;
    };
    let Some(back) = back else {
        world
            .resource_mut::<Laps>()
            .faults
            .push("no player after the load".into());
        return;
    };
    compare(world, &left, &back);
    let old: Vec<Entity> = kit::all::<With<TurretBulletProjectileMarker>>(world);
    let mut laps = world.resource_mut::<Laps>();
    laps.old = old;
    laps.stage = Stage::Going;
    laps.steps = 0;
}

fn compare(world: &mut World, left: &Fight, back: &Fight) {
    let mut wrong = Vec::new();
    for (kind, rounds) in &left.rounds {
        let found = &back.rounds[kind];
        if rounds.len() != found.len() {
            wrong.push(format!("{} {kind}s are {}", rounds.len(), found.len()));
            continue;
        }
        let off = rounds
            .iter()
            .zip(found)
            .map(|(a, b)| a.0.distance(b.0).max(a.1.distance(b.1)))
            .fold(0.0f32, f32::max);
        // One engine unit is 10 m; a round has to be within a meter.
        if off > 0.1 {
            wrong.push(format!("a {kind} is off by {off:.2} units"));
        }
    }
    for (id, hull) in &left.hulls {
        match back.hulls.get(id) {
            None => wrong.push(format!("{id} is gone")),
            Some(found) => {
                let off = hull
                    .at
                    .distance(found.at)
                    .max(hull.velocity.distance(found.velocity));
                if off > 0.1 {
                    wrong.push(format!("{id} is off by {off:.2} units"));
                }
                if hull.sections != found.sections {
                    wrong.push(format!(
                        "{id} had {} sections and has {}, or their health differs",
                        hull.sections.len(),
                        found.sections.len()
                    ));
                }
                if hull.target != found.target {
                    wrong.push(format!(
                        "{id} aims {:?} not {:?}",
                        found.target, hull.target
                    ));
                }
            }
        }
    }
    if left.hulls.len() != back.hulls.len() {
        wrong.push(format!(
            "{} hulls are {}",
            left.hulls.len(),
            back.hulls.len()
        ));
    }
    if (&left.combat, &left.travel) != (&back.combat, &back.travel) {
        wrong.push(format!(
            "locks {:?} {:?} are {:?} {:?}",
            left.combat, left.travel, back.combat, back.travel
        ));
    }
    for (what, same) in [
        ("jobs", left.jobs == back.jobs),
        ("research", left.research == back.research),
        ("crafts", left.crafts == back.crafts),
        ("credits", left.credits == back.credits),
    ] {
        if !same {
            wrong.push(format!("the {what} differ"));
        }
    }
    // The director's clocks run in the frame the load ends in. The look clock
    // starts anew there: it spaces the reads of the ledger, and the director
    // reads it for a raider that thaws a frame later.
    let (was, now) = (&left.encounters, &back.encounters);
    let ran = [
        (was.travel_seconds - now.travel_seconds).abs() as f32,
        (was.retry_seconds - now.retry_seconds).abs(),
    ];
    let same = Encounters {
        travel_seconds: now.travel_seconds,
        retry_seconds: now.retry_seconds,
        look_seconds: now.look_seconds,
        ..was.clone()
    } == *now;
    if !same || ran.iter().any(|seconds| *seconds > 0.1) {
        wrong.push(format!("the encounters were {was:?} and are {now:?}"));
    }
    let rounds: usize = back.rounds.values().map(Vec::len).sum();
    mark(
        world,
        format!(
            "back with {rounds} rounds, {} hulls, lock {:?}, {} differences",
            back.hulls.len(),
            back.combat,
            wrong.len()
        ),
    );
    let mut laps = world.resource_mut::<Laps>();
    laps.rounds += rounds;
    laps.hulls += back.hulls.len();
    laps.jobs += back.jobs.len();
    laps.locks += u32::from(back.combat.is_some());
    laps.faults.extend(wrong);
}

fn go_on(world: &mut World, stage: Stage) {
    let mut laps = world.resource_mut::<Laps>();
    laps.stage = stage;
    laps.steps = 0;
}

/// The nearest raider of the ambush that still has a controller.
fn raider(world: &mut World) -> Option<Entity> {
    let bodies = world.resource::<Encounters>().live.as_ref()?.bodies.clone();
    bodies
        .iter()
        .filter_map(|id| body_wearing(world, id))
        .find(|body| {
            world.get::<AISpaceshipMarker>(*body).is_some()
                && world.get::<NeutralizedMarker>(*body).is_none()
        })
}

fn load_from_the_menu(world: &mut World) -> bool {
    let Some(name) = world.resource::<Laps>().name.clone() else {
        return false;
    };
    match run_world_load(world, &name) {
        Ok(_) => true,
        Err(why) => {
            debug!("drill: the load waits: {why:?}");
            false
        }
    }
}

/// One frame of a lap: close, lock and shoot, save, load, fight on.
fn lap(world: &mut World, beat: Beat, in_place: bool) {
    let stage = world.resource::<Laps>().stage;
    if matches!(stage, Stage::Closing | Stage::Going) && kit::playing(world) {
        let steps = world.resource::<Laps>().steps;
        let prey = raider(world);
        // The gesture ends and begins anew when it brought no lock.
        let search = steps % 16 > 1;
        kit::reach_for(world, prey, true, stage == Stage::Closing && search);
        kit::shoot(world, prey.is_some() && beat.t % 1.0 < 0.8);
    }
    if !beat.every(0.25) {
        return;
    }
    world.resource_mut::<Laps>().steps += 1;
    let steps = world.resource::<Laps>().steps;
    if steps > PATIENCE {
        world
            .resource_mut::<Laps>()
            .faults
            .push(format!("a lap stood still at {stage:?}"));
        world.resource_mut::<Laps>().armed = false;
        go_on(world, Stage::Closing);
        return;
    }
    match stage {
        Stage::Closing => close_in(world, steps, in_place),
        Stage::Saving => save_and_load(world, in_place),
        Stage::Loading => {
            // The menu refuses a load while it still puts the last run away.
            if kit::on_the_menu(world) && !in_place && steps.is_multiple_of(4) {
                load_from_the_menu(world);
            }
        }
        Stage::Going => {
            kit::show(world, PauseStates::Unpaused);
            if steps < FIGHT_ON {
                return;
            }
            let old = std::mem::take(&mut world.resource_mut::<Laps>().old);
            let left = old
                .iter()
                .filter(|round| world.get_entity(**round).is_ok())
                .count();
            // A shell that is not stuck lands or runs out.
            if left < old.len() {
                world.resource_mut::<Laps>().alive += 1;
            } else {
                world
                    .resource_mut::<Laps>()
                    .faults
                    .push(format!("{left} rounds hang in the air after the load"));
            }
            go_on(world, Stage::Closing);
        }
    }
}

fn close_in(world: &mut World, steps: u32, in_place: bool) {
    if kit::on_the_menu(world) {
        load_from_the_menu(world);
        return;
    }
    kit::get_back_in_flight(world, "base/bounty_hunter", true);
    kit::show(world, PauseStates::Unpaused);
    let Some(prey) = raider(world) else {
        if steps % 8 == 1 {
            // What is left of the last ambush keeps the next from firing.
            let wrecks: Vec<GeneratedBodyId> = world
                .resource::<Encounters>()
                .live
                .as_ref()
                .map(|live| live.bodies.clone())
                .unwrap_or_default();
            for id in wrecks {
                let line = format!("ship {id} destroy");
                kit::sh(world, &line);
            }
            kit::fire_encounter(world, "base/ambush");
        }
        return;
    };
    if steps % 20 == 2 {
        kit::sh(world, "repair @player");
        kit::close_on_the_encounter(world, RANGE);
    }
    let rounds = kit::count::<With<TurretBulletProjectileMarker>>(world);
    let locked = kit::the_locks(world).0 == Some(prey);
    // The later half of the wait takes a fight without a lock.
    if rounds < LEAST_ROUNDS || (!locked && steps < PATIENCE / 2) || steps < 6 {
        return;
    }
    mark(world, format!("saving with {rounds} rounds in the air"));
    kit::hold_fire(world);
    kit::rest_the_radar(world);
    kit::show(world, PauseStates::Paused);
    let mut laps = world.resource_mut::<Laps>();
    laps.saved = None;
    laps.armed = in_place;
    go_on(world, Stage::Saving);
    if in_place {
        if let Some(mut session) = world.get_resource_mut::<WorldSaveSession>() {
            if let Err(why) = session.request_leave() {
                debug!("drill: the save waits: {why:?}");
            }
        }
    }
}

fn save_and_load(world: &mut World, in_place: bool) {
    let copied = {
        let laps = world.resource::<Laps>();
        laps.saved.is_some() && !laps.armed
    };
    if in_place {
        let landed = world
            .get_resource::<WorldSaveSession>()
            .is_some_and(|session| {
                matches!(session.leave_save(), Some(LeaveSaveType::Saved { .. }))
            });
        if copied && landed && kit::press(world, "Pause Retry Button") {
            world.resource_mut::<Laps>().in_place += 1;
            go_on(world, Stage::Loading);
        }
        return;
    }
    if kit::on_the_menu(world) {
        if load_from_the_menu(world) {
            world.resource_mut::<Laps>().from_menu += 1;
            go_on(world, Stage::Loading);
        }
        return;
    }
    if world.resource::<Laps>().saved.is_none() {
        // The button's own save is the one to read.
        world.resource_mut::<Laps>().armed = true;
    }
    kit::leave_for_the_menu(world);
}
