//! drill_training_full: every lesson read, then four levels won from the handbook.
//!
//! The handbook is opened and each of its lessons is read in turn. Then the
//! first mission of the campaign is started from the menu card, three of the
//! practice levels from the handbook, and they are flown to their victory by a
//! pilot that does what the posted task asks: it crosses the marks, stops,
//! rolls, locks, flies by GOTO and shoots.
//! The record must name every lesson as read, and as proven only the lessons of
//! a level that was won, in the run and in the file.
//!
//! The ship is set down a short leg from each mark, so that the levels fit.
//! `lesson_level` plays every level in full, with no such help.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::{collections::BTreeSet, path::PathBuf};

use bevy::prelude::*;
use drill::{
    encounter_range::{park_player, the_player},
    kit, mark, Beat, Boot, Drill,
};
use nova_protocol::prelude::*;
use nova_training::prelude::{Lesson, TrainingCatalog, TrainingProgress};

/// Seconds spent on each lesson of the handbook.
const PAGE: f32 = 1.1;
/// How fast the game clock runs on the ranges.
const PACE: f32 = 2.5;
/// Seconds the guns have for one target before it is broken up.
const PATIENCE: f32 = 14.0;
/// The levels, by the lesson that opens them. The menu card opens the first
/// mission of the campaign.
const RANGES: [(&str, &str); 3] = [
    ("flight_stop", "base/practice_stop"),
    ("flight_goto", "base/practice_goto"),
    ("combat_lock", "base/practice_lock"),
];

/// Where the marks of the levels stand.
const WRECKAGE: Meters3 = Meters3::new(-420.0, 120.0, -850.0);
/// The last beacon of the path through the wreck field, and the way the ship
/// comes to it. A ship that misses the others may still take this one.
const PATH_END: Meters3 = Meters3::new(-1_369.0, 416.0, -3_038.0);
const PATH_WAY: Vec3 = Vec3::new(-0.440, 0.128, -0.889);
const BAY_1: Meters3 = Meters3::new(300.0, 60.0, -2_300.0);
const BAY_2: Meters3 = Meters3::new(-900.0, -200.0, -2_900.0);
const BAY_3: Meters3 = Meters3::new(-1_500.0, 260.0, -1_600.0);

/// What a task asks of the pilot.
#[derive(Clone, Copy)]
enum Ask {
    /// Fly over a mark: heading, meters before it, meters per second.
    Cross(Meters3, Vec3, f32, f32),
    /// Give the STOP order to a ship that moves.
    Stop,
    /// Be on the way at this speed, meters per second.
    Hurry(f32),
    /// Give the STOP order inside this place.
    Park(Meters3),
    /// Take the travel lock on this body.
    LockOn(&'static str),
    /// Lock this body and fly to it with GOTO.
    Travel(&'static str),
    /// Take the weapon lock on the hull with this id.
    LockTarget(&'static str),
    /// Shoot at the hulls whose id starts with this.
    Shoot(&'static str),
}

/// What the task `objective` of a scenario asks. Every level numbers its tasks.
fn ask_of(scenario: &str, objective: &str) -> Option<Ask> {
    use Ask::*;
    const WAKE_UP: [Ask; 4] = [
        Cross(WRECKAGE, Vec3::NEG_Z, 450.0, 80.0),
        Stop,
        Cross(PATH_END, PATH_WAY, 120.0, 40.0),
        Travel("open_space"),
    ];
    let task = objective
        .strip_prefix("task_")
        .and_then(|number| number.parse::<usize>().ok()?.checked_sub(1));
    let from = |plan: &[Ask]| task.and_then(|task| plan.get(task).copied());
    match scenario {
        "base/practice_stop" => from(&[Hurry(70.0), Stop, Park(BAY_1), Park(BAY_2), Park(BAY_3)]),
        "base/practice_goto" => from(&[
            LockOn("beacon_1"),
            Travel("beacon_1"),
            Travel("beacon_2"),
            Travel("station"),
        ]),
        "base/practice_lock" => from(&[LockTarget("barge"), Shoot("barge")]),
        "base/main_01_wake_up" => from(&WAKE_UP),
        _ => None,
    }
}

#[derive(Resource, Default)]
struct Course {
    /// Pages opened, and what was wrong on them.
    pages: usize,
    faults: Vec<String>,
    /// Scenarios won, in order, and how many flights were lost.
    won: Vec<String>,
    lost: u32,
    /// Objectives the pilot saw to, by scenario and id.
    seen: BTreeSet<(String, String)>,
    /// The objective being flown, and seconds of play on it.
    now: Option<(String, String)>,
    on_it: f32,
    /// The target being shot at, and seconds of fire on it.
    target: Option<String>,
    fire: f32,
    by_guns: u32,
    broken_up: u32,
    /// Seconds an ending has stood.
    over: f32,
}

fn main() -> AppExit {
    Drill::new("drill_training_full", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Course>();
            // A scripted run keeps no record of its own accord. This one does,
            // in the profile of the drill.
            app.insert_resource(SettingsStoreRoot(Some(profile())));
            TrainingProgressPlugin {
                access: TrainingStoreAccess::ReadWrite,
            }
            .build(app);
        })
        .act("read the handbook", 140.0, read_the_handbook)
        .enter(|world| {
            kit::press(world, "Lessons Button");
        })
        .check("every lesson is read and none proven", |world| {
            let lessons = lessons(world);
            let progress = world.resource::<TrainingProgress>();
            let read = lessons
                .iter()
                .filter(|lesson| progress.is_viewed(&lesson.id))
                .count();
            let proven = progress.completed().count();
            let course = world.resource::<Course>();
            kit::claim(
                read == lessons.len()
                    && read > 50
                    && proven == 0
                    && course.pages >= read
                    && course.faults.is_empty(),
                format!(
                    "{read} of {} lessons read on {} pages, {proven} proven, {} wrong {:?}",
                    lessons.len(),
                    course.pages,
                    course.faults.len(),
                    course.faults.first()
                ),
            )
        })
        .act("the first mission", 160.0, fly_the_course)
        .enter(|world| kit::warp(world, PACE))
        .check("the course gets on", |world| {
            let seen = world.resource::<Course>().seen.len();
            kit::claim(seen >= 4, format!("{seen} tasks seen to"))
        })
        .act("the practice ranges", 120.0, fly_the_course)
        .check("every range was won", |world| {
            let mut wanted = vec![first_flight(world)];
            wanted.extend(RANGES.map(|(_, range)| range.to_string()));
            let course = world.resource::<Course>();
            let missing: Vec<&String> = wanted
                .iter()
                .filter(|range| !course.won.contains(range))
                .collect();
            kit::claim(
                missing.is_empty(),
                format!(
                    "won {:?}, lost {}, not won {missing:?}, {} objectives seen to, targets: {} \
                     shot down and {} broken up",
                    course.won,
                    course.lost,
                    course.seen.len(),
                    course.by_guns,
                    course.broken_up
                ),
            )
        })
        .check("a won range proves the lessons that name it", |world| {
            let won = world.resource::<Course>().won.clone();
            let wanted: BTreeSet<String> = lessons(world)
                .into_iter()
                .filter(|lesson| lesson.proven_by.iter().any(|range| won.contains(range)))
                .map(|lesson| lesson.id)
                .collect();
            let proven: BTreeSet<String> = world
                .resource::<TrainingProgress>()
                .completed()
                .cloned()
                .collect();
            kit::claim(
                !wanted.is_empty() && proven == wanted,
                format!(
                    "{} lessons proven, {} name a won range, not in both: {:?}",
                    proven.len(),
                    wanted.len(),
                    proven.symmetric_difference(&wanted).collect::<Vec<_>>()
                ),
            )
        })
        .check("the file holds the record", |world| {
            let root = world.resource::<SettingsStoreRoot>().clone();
            let saved = load_training(&root);
            let live = PersistedTraining::from_progress(world.resource::<TrainingProgress>());
            kit::claim(
                saved.as_ref() == Some(&live),
                match &saved {
                    Some(saved) => format!(
                        "the file has {} read and {} proven, the run {} and {}",
                        saved.viewed.len(),
                        saved.completed.len(),
                        live.viewed.len(),
                        live.completed.len()
                    ),
                    None => "there is no file".to_string(),
                },
            )
        })
        .run()
}

/// The folder the engine gave this run.
fn profile() -> PathBuf {
    std::env::var_os(nova_assets::storage::CONFIG_ROOT_ENV)
        .map(PathBuf::from)
        .expect("the drill engine names a profile before the setup")
}

fn lessons(world: &World) -> Vec<Lesson> {
    world.resource::<TrainingCatalog>().lessons().to_vec()
}

/// The scenario that the menu card starts.
fn first_flight(world: &World) -> String {
    world
        .resource::<TrainingStart>()
        .0
        .clone()
        .expect("the base content names the first mission")
}

fn text_of(world: &mut World, name: &str) -> Option<String> {
    world
        .query::<(&Name, &Text)>()
        .iter(world)
        .find(|(called, _)| called.as_str() == name)
        .map(|(_, text)| text.0.clone())
}

/// Whether a node called `name` is on screen. The menu keeps closed panels as
/// hidden nodes, so a node that only exists does not count.
fn stands(world: &mut World, name: &str) -> bool {
    world
        .query::<(&Name, &InheritedVisibility)>()
        .iter(world)
        .any(|(called, seen)| called.as_str() == name && seen.get())
}

/// One lesson a page: open its row, then read the page against the catalog.
fn read_the_handbook(world: &mut World, beat: Beat) {
    let lessons = lessons(world);
    let number = beat.count(PAGE) as usize % lessons.len().max(1);
    let lesson = &lessons[number];
    if beat.every(PAGE) {
        if !stands(world, "Training Panel") {
            kit::press(world, "Lessons Button");
        }
        kit::press(world, &format!("Lesson Row: {}", lesson.id));
        if number.is_multiple_of(12) {
            mark(world, format!("page {number} of {}", lessons.len()));
        }
    }
    if kit::moment(beat, PAGE, PAGE * 0.6) {
        let title = text_of(world, "Lesson Details Title").unwrap_or_default();
        let badge = stands(world, &format!("Lesson Status: {}", lesson.id));
        let practice = stands(world, "Lesson Practice Button");
        let mut course = world.resource_mut::<Course>();
        course.pages += 1;
        if !title.eq_ignore_ascii_case(&lesson.title) {
            course
                .faults
                .push(format!("'{}' opened a page titled '{title}'", lesson.id));
        }
        // Reading is all there is to a lesson that nothing proves.
        if badge != lesson.proven_by.is_empty() {
            course.faults.push(format!(
                "'{}' shows done {badge} after it was read, and is proven by {:?}",
                lesson.id, lesson.proven_by
            ));
        }
        if practice != lesson.practice.is_some() {
            course.faults.push(format!(
                "'{}' shows practice {practice}, the catalog says {:?}",
                lesson.id, lesson.practice
            ));
        }
    }
}

fn live_scenario(world: &World) -> Option<String> {
    world
        .resource::<CurrentScenario>()
        .0
        .as_ref()
        .map(|scenario| scenario.id.clone())
}

/// Start the next range from the handbook, fly it, and leave it when it ends.
fn fly_the_course(world: &mut World, beat: Beat) {
    if beat.every(10.0) {
        let line = {
            let course = world.resource::<Course>();
            format!(
                "won {}, lost {}, on {:?} for {:.0} s",
                course.won.len(),
                course.lost,
                course.now,
                course.on_it
            )
        };
        mark(world, line);
    }
    if kit::on_the_menu(world) {
        open_the_next(world, beat);
        return;
    }
    if !kit::playing(world) {
        return;
    }
    if let Some(outcome) = world.resource::<CurrentOutcome>().0.clone() {
        end_the_flight(world, beat, outcome.outcome);
        return;
    }
    world.resource_mut::<Course>().over = 0.0;
    if the_player(world).is_none() || world.resource::<ScenarioLoadGate>().is_held() {
        return;
    }
    fly_the_objective(world, beat);
}

fn open_the_next(world: &mut World, beat: Beat) {
    let first = first_flight(world);
    let won = world.resource::<Course>().won.clone();
    let next = if won.contains(&first) {
        RANGES
            .iter()
            .find(|(_, range)| !won.iter().any(|done| done == range))
            // All won: fly them round again until the act ends.
            .unwrap_or(&RANGES[won.len() % RANGES.len()])
            .0
    } else {
        ""
    };
    if !beat.every(0.5) {
        return;
    }
    if next.is_empty() {
        // The card is behind the handbook while that is open.
        if stands(world, "Training Panel") {
            kit::press(world, "Training Back Button");
        } else {
            kit::press(world, "Training Prompt Start");
        }
        return;
    }
    if !stands(world, "Training Panel") {
        kit::press(world, "Lessons Button");
        return;
    }
    // The handbook opens on the lesson read last, so its Practice button may
    // still be that of the range before.
    let title = lessons(world)
        .into_iter()
        .find(|lesson| lesson.id == next)
        .map(|lesson| lesson.title)
        .expect("the catalog holds the lessons of the ranges");
    let page = text_of(world, "Lesson Details Title").unwrap_or_default();
    if page.eq_ignore_ascii_case(&title) {
        kit::press(world, "Lesson Practice Button");
    } else {
        kit::press(world, &format!("Lesson Row: {next}"));
    }
}

fn end_the_flight(world: &mut World, beat: Beat, outcome: ScenarioOutcomeKind) {
    kit::hold_fire(world);
    kit::rest_the_radar(world);
    let id = live_scenario(world).unwrap_or_default();
    let fresh = {
        let mut course = world.resource_mut::<Course>();
        let fresh = course.over == 0.0;
        course.over += beat.dt;
        if fresh {
            course.now = None;
            course.target = None;
            if outcome == ScenarioOutcomeKind::Victory {
                course.won.push(id.clone());
            } else {
                course.lost += 1;
            }
        }
        fresh
    };
    if fresh {
        mark(world, format!("'{id}' ended in {outcome:?}"));
    }
    if world.resource::<Course>().over > 2.0 && beat.every(0.5) {
        let button = if outcome == ScenarioOutcomeKind::Victory {
            "Outcome Menu Button"
        } else {
            "Outcome Primary Button"
        };
        kit::press(world, button);
    }
}

/// The id of the task that is up. The campaign counts its tasks in the variable
/// `beat`, with half a number for the quiet before one and 90 for the end;
/// every other level puts them on the board.
fn the_task(world: &World, scenario: &str) -> Option<String> {
    if scenario.starts_with("base/main_") {
        let Some(VariableLiteral::Number(beat)) =
            world.resource::<NovaEventWorld>().get_variable("beat")
        else {
            return None;
        };
        return (beat.fract() == 0.0 && (1.0..90.0).contains(beat)).then(|| format!("task_{beat}"));
    }
    let board = world.resource::<GameObjectives>();
    board
        .objectives
        .last()
        .map(|objective| objective.id.clone())
}

/// Do what the task that is up asks.
fn fly_the_objective(world: &mut World, beat: Beat) {
    let scenario = live_scenario(world).unwrap_or_default();
    let Some(asked) = the_task(world, &scenario) else {
        kit::rest_the_radar(world);
        kit::hold_fire(world);
        world.resource_mut::<Course>().now = None;
        return;
    };
    let Some(ask) = ask_of(&scenario, &asked) else {
        panic!("drill: '{scenario}' asks for '{asked}', which the pilot does not know");
    };
    let key = (scenario, asked);
    let begun = {
        let mut course = world.resource_mut::<Course>();
        let begun = course.now.as_ref() != Some(&key);
        if begun {
            course.now = Some(key.clone());
            course.seen.insert(key);
            course.on_it = 0.0;
        }
        course.on_it += beat.dt;
        // A leg that went wrong is flown again. A GOTO needs its time.
        let again = if matches!(ask, Ask::Travel(_)) {
            60.0
        } else {
            15.0
        };
        begun || (course.on_it % again) < beat.dt
    };
    match ask {
        Ask::Cross(at, heading, short, speed) => cross(world, begun, at, heading, short, speed),
        Ask::Stop => {
            if begun {
                keep_moving(world);
            }
            if beat.every(1.0) {
                kit::sh(world, "stop");
            }
        }
        Ask::Hurry(speed) => {
            if let (true, Some(at)) = (begun, kit::player_at(world)) {
                park_player(world, at, Vec3::NEG_Z, MetersPerSecond(speed));
            }
        }
        Ask::Park(at) => {
            if begun {
                park_player(world, at, Vec3::NEG_Z, MetersPerSecond(20.0));
            }
            if beat.every(1.0) {
                kit::sh(world, "stop");
            }
        }
        Ask::LockOn(id) => lock_on(world, beat, begun, id),
        Ask::Travel(id) => {
            let locked = world.resource::<Course>().on_it % 60.0 > 6.0;
            if !locked {
                lock_on(world, beat, begun, id);
            } else {
                kit::rest_the_radar(world);
                if beat.every(1.0) && idle(world) {
                    kit::sh(world, "goto");
                }
            }
        }
        Ask::LockTarget(id) => {
            let hull = kit::hull_named(world, id);
            if begun {
                stand_off(world, hull);
            }
            kit::reach_for(world, hull, true, beat.t % 2.4 < 2.0);
        }
        Ask::Shoot(prefix) => shoot_at_one_of(world, beat, prefix),
    }
}

/// Whether the flight computer has nothing to do.
fn idle(world: &World) -> bool {
    the_player(world).is_some_and(|ship| world.get::<Autopilot>(ship).is_none())
}

/// Fly over a mark: from `short` meters before it, at `speed`.
fn cross(world: &mut World, begun: bool, at: Meters3, heading: Vec3, short: f32, speed: f32) {
    if begun {
        kit::hold_fire(world);
        kit::rest_the_radar(world);
        let from = Meters3(at.get() - heading * short);
        park_player(world, from, heading, MetersPerSecond(speed));
    }
}

/// A stop needs some way to take off: a ship at rest has nothing to stop.
fn keep_moving(world: &mut World) {
    let slow = the_player(world).is_none_or(|ship| kit::velocity_of(world, ship).length() < 20.0);
    if let (true, Some(at)) = (slow, kit::player_at(world)) {
        park_player(world, at, Vec3::NEG_Z, MetersPerSecond(60.0));
    }
}

/// Take the travel lock on the body `id`, from a short leg away.
fn lock_on(world: &mut World, beat: Beat, begun: bool, id: &str) {
    let Some(body) = kit::body_wearing_id(world, id) else {
        return;
    };
    if begun {
        if let Some(at) = kit::centre_of(world, body) {
            let from = Meters3(at.get() + Vec3::Z * 1_200.0);
            park_player(world, from, Vec3::NEG_Z, MetersPerSecond(0.0));
        }
    }
    kit::reach_for(world, Some(body), false, beat.t % 2.4 < 2.0);
}

/// Put the ship in reach of `hull`, looking at it.
fn stand_off(world: &mut World, hull: Option<Entity>) {
    if let Some(at) = hull.and_then(|hull| kit::centre_of(world, hull)) {
        let from = Meters3(at.get() + Vec3::Z * 350.0);
        park_player(world, from, Vec3::NEG_Z, MetersPerSecond(0.0));
    }
}

/// Lock and shoot the first live hull whose id starts with `prefix`. One that
/// outlasts the guns has its sections spent, or one hulk could take the act.
fn shoot_at_one_of(world: &mut World, beat: Beat, prefix: &str) {
    // A computer left in the orbit it flew before would carry the ship off.
    let flown = !idle(world);
    kit::drive(world, "autopilot_off", flown && beat.t % 0.5 < 0.1);
    if flown {
        return;
    }
    let mut left: Vec<(String, Entity)> = kit::hulls_named(world, prefix)
        .into_iter()
        .filter(|hull| world.get::<NeutralizedMarker>(*hull).is_none())
        .filter_map(|hull| Some((world.get::<EntityId>(hull)?.0.clone(), hull)))
        .collect();
    left.sort();
    let Some((id, hull)) = left.first().cloned() else {
        kit::hold_fire(world);
        return;
    };
    let fresh = {
        let mut course = world.resource_mut::<Course>();
        let fresh = course.target.as_ref() != Some(&id);
        if fresh {
            if course.target.is_some() && course.fire < PATIENCE {
                course.by_guns += 1;
            }
            course.target = Some(id);
            course.fire = 0.0;
        }
        course.fire += beat.dt;
        fresh
    };
    let far = the_player(world).is_some_and(|ship| kit::gap_between(world, ship, hull) > 900.0);
    if fresh || (far && beat.every(2.0)) {
        stand_off(world, Some(hull));
        // The range hands out 2,000 rounds and no more. This act is no test
        // of thrift.
        kit::reload_the_fight(world, "trainer");
    }
    let fire = world.resource::<Course>().fire;
    kit::reach_for(world, Some(hull), true, (0.2..2.5).contains(&fire));
    // The burst starts when the lock had time to take.
    kit::shoot(world, fire > 2.5 && beat.t % 2.0 < 1.6);
    if fire > PATIENCE && beat.every(0.5) {
        let sections: Vec<Entity> = live_ship_sections(world, hull);
        for entity in sections {
            if world.get_entity(entity).is_ok() {
                world.trigger(HealthApplyDamage {
                    entity,
                    source: None,
                    amount: 1e6,
                });
            }
        }
        let mut course = world.resource_mut::<Course>();
        course.broken_up += 1;
    }
}
