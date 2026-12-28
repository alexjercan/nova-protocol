//! drill_flight_school: every manual flight control, alone and together.
//!
//! A patrol ship in empty space is put at rest, one control is held for a few
//! seconds through the player's own action or mouse, and the motion that came
//! out is read against the one asked for: the way of the push, the side of the
//! turn, the sense of the roll. The lessons come round several times. Then
//! controls are held together, and at last the ship brakes from speed by the
//! stop key and lets go of the autopilot half way.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use avian3d::prelude::Rotation;
use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_flight_school";
/// Seconds of one lesson, and those the controls are held in it.
const LESSON: f32 = 5.0;
const FROM: f32 = 0.5;
/// Mouse counts in one frame that ask for all the RCS there is.
const SHOVE: f32 = 40.0;
/// Mouse counts in one second for a steady look round.
const SWEEP: f32 = 450.0;
/// The speed the ship brakes from, meters per second.
const FAST: f32 = 120.0;
/// How fast a ship still is at rest, meters per second.
const REST: f32 = 4.0;

/// What a lesson asks for, read from a ship that began at rest with its nose
/// on -Z.
#[derive(Clone, Copy)]
enum Ask {
    /// Speed along this way, meters per second, and little across it.
    Push(Vec3, f32),
    /// The nose off its line towards this side.
    Turn(Vec3),
    /// The wings turned about the nose; the two roll keys must differ.
    Roll,
    /// Nothing at all.
    Still,
    /// Speed, and the nose off its line.
    PushAndTurn,
    /// Speed ahead and to the side.
    PushAndShift,
    /// The wings turned and speed ahead.
    PushAndRoll,
}

#[derive(Clone, Copy)]
struct Lesson {
    name: &'static str,
    keys: &'static [&'static str],
    /// Mouse counts: a frame's when RCS is held, a second's when not.
    mouse: Vec2,
    wheel: f32,
    /// Seconds the controls are held.
    secs: f32,
    ask: Ask,
}

const fn lesson(name: &'static str, keys: &'static [&'static str], ask: Ask) -> Lesson {
    Lesson {
        name,
        keys,
        mouse: Vec2::ZERO,
        wheel: 0.0,
        secs: 3.0,
        ask,
    }
}

const RCS: &[&str] = &["rcs_modifier"];

/// One control at a time.
const ALONE: [Lesson; 14] = [
    lesson("main drive", &["main_drive"], Ask::Push(Vec3::NEG_Z, 20.0)),
    Lesson {
        mouse: Vec2::new(SWEEP, 0.0),
        ..lesson("look right", &[], Ask::Turn(Vec3::X))
    },
    Lesson {
        mouse: Vec2::new(-SWEEP, 0.0),
        ..lesson("look left", &[], Ask::Turn(Vec3::NEG_X))
    },
    Lesson {
        mouse: Vec2::new(0.0, -SWEEP),
        ..lesson("look up", &[], Ask::Turn(Vec3::Y))
    },
    Lesson {
        mouse: Vec2::new(0.0, SWEEP),
        ..lesson("look down", &[], Ask::Turn(Vec3::NEG_Y))
    },
    Lesson {
        secs: 1.0,
        ..lesson("roll left", &["roll_left"], Ask::Roll)
    },
    Lesson {
        secs: 1.0,
        ..lesson("roll right", &["roll_right"], Ask::Roll)
    },
    Lesson {
        mouse: Vec2::new(SHOVE, 0.0),
        ..lesson("rcs right", RCS, Ask::Push(Vec3::X, 15.0))
    },
    Lesson {
        mouse: Vec2::new(-SHOVE, 0.0),
        ..lesson("rcs left", RCS, Ask::Push(Vec3::NEG_X, 15.0))
    },
    Lesson {
        mouse: Vec2::new(0.0, -SHOVE),
        ..lesson("rcs ahead", RCS, Ask::Push(Vec3::NEG_Z, 15.0))
    },
    Lesson {
        mouse: Vec2::new(0.0, SHOVE),
        ..lesson("rcs astern", RCS, Ask::Push(Vec3::Z, 15.0))
    },
    Lesson {
        wheel: 1.0,
        ..lesson("rcs up", RCS, Ask::Push(Vec3::Y, 1.0))
    },
    Lesson {
        wheel: -1.0,
        ..lesson("rcs down", RCS, Ask::Push(Vec3::NEG_Y, 1.0))
    },
    // The camera looks round and the hull does not follow it.
    Lesson {
        mouse: Vec2::new(SWEEP, 0.0),
        ..lesson("free look", &["free_look"], Ask::Still)
    },
];

/// Several controls together.
const TOGETHER: [Lesson; 6] = [
    Lesson {
        mouse: Vec2::new(SWEEP, 0.0),
        ..lesson("drive and look", &["main_drive"], Ask::PushAndTurn)
    },
    Lesson {
        mouse: Vec2::new(SHOVE, 0.0),
        ..lesson(
            "drive and rcs",
            &["main_drive", "rcs_modifier"],
            Ask::PushAndShift,
        )
    },
    Lesson {
        secs: 1.2,
        ..lesson(
            "drive and roll",
            &["main_drive", "roll_right"],
            Ask::PushAndRoll,
        )
    },
    Lesson {
        mouse: Vec2::new(SHOVE, SHOVE),
        ..lesson("rcs across", RCS, Ask::Push(Vec3::new(0.7, 0.0, 0.7), 15.0))
    },
    // The two roll keys cancel out.
    lesson("both rolls", &["roll_left", "roll_right"], Ask::Still),
    Lesson {
        mouse: Vec2::new(SWEEP, 0.0),
        ..lesson(
            "drive and free look",
            &["main_drive", "free_look"],
            Ask::Push(Vec3::NEG_Z, 20.0),
        )
    },
];

/// The marks of the class.
#[derive(Resource, Default)]
struct Marks {
    /// Tries and passes, by lesson.
    lessons: BTreeMap<&'static str, (u32, u32)>,
    /// The roll each roll key gave, in radians about the nose.
    rolls: BTreeMap<&'static str, f32>,
    /// Stops asked for and those that came to rest.
    stops: u32,
    rested: u32,
    /// Autopilot stops let go of, and those that kept their speed.
    dropped: u32,
    kept: u32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Marks>();
        })
        .hold("at rest", 10.0)
        .act("one control at a time", 140.0, |world, beat| {
            teach(world, beat, &ALONE);
        })
        .check("each control moves the ship its own way", |world| {
            passed(world, &ALONE, 2)
        })
        .check("the roll keys turn opposite ways", |world| {
            let marks = world.resource::<Marks>();
            let roll = |key| marks.rolls.get(key).copied().unwrap_or(0.0);
            let (left, right) = (roll("roll left"), roll("roll right"));
            let read = format!("left {left:.2} rad, right {right:.2} rad");
            kit::claim(left * right < 0.0, read)
        })
        .act("controls held together", 60.0, |world, beat| {
            teach(world, beat, &TOGETHER);
        })
        .check("held together they add up", |world| {
            passed(world, &TOGETHER, 2)
        })
        .act("the stop key", 72.0, |world, beat| {
            stop_from_speed(world, beat, 12.0);
        })
        .enter(let_go_of_everything)
        .check("the stop key brings the ship to rest", |world| {
            let marks = world.resource::<Marks>();
            let read = format!("{} of {} stops came to rest", marks.rested, marks.stops);
            kit::claim(marks.stops >= 5 && marks.rested == marks.stops, read)
        })
        .act("the autopilot let go half way", 36.0, |world, beat| {
            drop_the_stop(world, beat, 6.0);
        })
        .check("off leaves the ship its speed", |world| {
            let marks = world.resource::<Marks>();
            let read = format!("{} of {} kept some speed", marks.kept, marks.dropped);
            kit::claim(marks.dropped >= 5 && marks.kept == marks.dropped, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| {
            let_go_of_everything(world);
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let ship = kit::player_ship("player", "base/patrol_picket", Meters3::ZERO);
    kit::void_scene(world, NAME, vec![ship])
}

fn let_go_of_everything(world: &mut World) {
    for key in [
        "main_drive",
        "roll_left",
        "roll_right",
        "rcs_modifier",
        "free_look",
        "autopilot_stop",
        "autopilot_off",
    ] {
        kit::release(world, key);
    }
}

/// Put the ship at rest in the middle, its nose and its look on -Z.
fn reset(world: &mut World, velocity: Vec3) {
    let_go_of_everything(world);
    if let Some(player) = the_player(world) {
        world.entity_mut(player).remove::<Autopilot>();
        kit::place(
            world,
            player,
            Meters3::ZERO,
            Quat::IDENTITY,
            MetersPerSecond3(velocity),
        );
    }
    set_look_rotation(world, Quat::IDENTITY);
    // The hull follows a command that trails the look: left alone, the turn
    // of the last lesson carries into this one.
    let mut commands = world.query::<&mut ControllerSectionRotationInput>();
    for mut command in commands.iter_mut(world) {
        command.0 = Quat::IDENTITY;
    }
    kit::sh(world, "cheats enable");
    kit::sh(world, "rcs @player refill");
}

/// One frame of the class: each lesson of `plan` in turn, over and over.
fn teach(world: &mut World, beat: Beat, plan: &[Lesson]) {
    let lesson = plan[beat.count(LESSON) as usize % plan.len()];
    let into = beat.t % LESSON;
    if beat.every(LESSON) {
        reset(world, Vec3::ZERO);
        return;
    }
    let held = into >= FROM && into < FROM + lesson.secs;
    for key in lesson.keys {
        kit::drive(world, key, held);
    }
    let rcs = lesson.keys.contains(&"rcs_modifier");
    // The modifier has to be down before the mouse means a push.
    if held && (!rcs || into > FROM + 0.2) {
        if lesson.mouse != Vec2::ZERO {
            let share = if rcs { 1.0 } else { beat.dt };
            kit::push_the_mouse(world, lesson.mouse * share);
        }
        // Only a wheel that rests between two notches nudges again.
        if lesson.wheel != 0.0 && beat.frame.is_multiple_of(4) {
            kit::turn_the_wheel(world, lesson.wheel);
        }
    }
    if kit::moment(beat, LESSON, FROM + lesson.secs + 0.2) {
        grade(world, lesson);
    }
}

/// Read what the lesson did to the ship.
fn grade(world: &mut World, lesson: Lesson) {
    let Some(player) = the_player(world) else {
        return;
    };
    let velocity = kit::velocity_of(world, player);
    let turn = world
        .get::<Rotation>(player)
        .map_or(Quat::IDENTITY, |turn| turn.0);
    let nose = turn * Vec3::NEG_Z;
    let up = turn * Vec3::Y;
    let roll = up.x.atan2(up.y);
    let ahead = velocity.dot(Vec3::NEG_Z);
    let passed = match lesson.ask {
        Ask::Push(way, least) => {
            let way = way.normalize();
            let along = velocity.dot(way);
            along > least && (velocity - way * along).length() < along * 0.5
        }
        Ask::Turn(side) => nose.dot(side) > 0.2 && velocity.length() < REST,
        Ask::Roll => roll.abs() > 0.2 && nose.dot(Vec3::NEG_Z) > 0.95,
        Ask::Still => velocity.length() < REST && nose.dot(Vec3::NEG_Z) > 0.99 && roll.abs() < 0.1,
        Ask::PushAndTurn => velocity.length() > 20.0 && nose.x > 0.2,
        Ask::PushAndShift => ahead > 20.0 && velocity.x > 10.0,
        Ask::PushAndRoll => ahead > 8.0 && roll.abs() > 0.2,
    };
    let read = format!(
        "{}: {:.1} m/s ({:.1}, {:.1}, {:.1}), nose ({:.2}, {:.2}, {:.2}), roll {roll:.2}",
        lesson.name,
        velocity.length(),
        velocity.x,
        velocity.y,
        velocity.z,
        nose.x,
        nose.y,
        nose.z
    );
    let mut marks = world.resource_mut::<Marks>();
    let entry = marks.lessons.entry(lesson.name).or_default();
    entry.0 += 1;
    entry.1 += u32::from(passed);
    if matches!(lesson.ask, Ask::Roll) {
        marks.rolls.insert(lesson.name, roll);
    }
    mark(
        world,
        format!("{} {read}", if passed { "passed" } else { "failed" }),
    );
}

/// Every lesson of `plan` was given at least `rounds` times and always passed.
fn passed(world: &mut World, plan: &[Lesson], rounds: u32) -> Result<String, String> {
    let marks = world.resource::<Marks>();
    let of = |lesson: &Lesson| marks.lessons.get(lesson.name).copied().unwrap_or_default();
    let read: Vec<String> = plan
        .iter()
        .map(|lesson| {
            let (tries, passes) = of(lesson);
            format!("{} {passes}/{tries}", lesson.name)
        })
        .collect();
    let ok = plan.iter().all(|lesson| {
        let (tries, passes) = of(lesson);
        tries >= rounds && passes == tries
    });
    kit::claim(ok, read.join(", "))
}

/// The way the ship flies in stop `n`: never the way it looks.
fn way(n: u32) -> Vec3 {
    [Vec3::NEG_Z, Vec3::X, Vec3::Z, Vec3::Y, Vec3::NEG_X][n as usize % 5] * FAST
}

/// Fly at speed, press stop once, and read the rest.
fn stop_from_speed(world: &mut World, beat: Beat, round: f32) {
    if beat.every(round) {
        reset(world, way(beat.count(round)));
    }
    kit::drive(
        world,
        "autopilot_stop",
        (0.5..0.8).contains(&(beat.t % round)),
    );
    if kit::moment(beat, round, round - 0.5) {
        let speed = own_speed(world);
        let mut marks = world.resource_mut::<Marks>();
        marks.stops += 1;
        marks.rested += u32::from(speed < REST);
        mark(world, format!("{speed:.1} m/s at the end of a stop"));
    }
}

/// Press stop, then off as soon as the ship has lost some speed.
fn drop_the_stop(world: &mut World, beat: Beat, round: f32) {
    if beat.every(round) {
        // Nose against the way it flies, so it brakes at once.
        reset(world, Vec3::Z * FAST);
    }
    let into = beat.t % round;
    kit::drive(world, "autopilot_stop", (0.3..0.6).contains(&into));
    kit::drive(world, "autopilot_off", (1.2..1.5).contains(&into));
    if kit::moment(beat, round, round - 0.5) {
        let speed = own_speed(world);
        let flown =
            the_player(world).is_some_and(|player| world.get::<Autopilot>(player).is_some());
        let mut marks = world.resource_mut::<Marks>();
        marks.dropped += 1;
        marks.kept += u32::from(speed > REST && speed < FAST && !flown);
        mark(world, format!("{speed:.1} m/s after the autopilot let go"));
    }
}

fn own_speed(world: &World) -> f32 {
    the_player(world).map_or(0.0, |player| kit::velocity_of(world, player).length())
}
