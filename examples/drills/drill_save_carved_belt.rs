//! drill_save_carved_belt: rocks of the open world shot, mined and sawn
//! apart, then saved and loaded over and over.
//!
//! The scavenger's gun and beam dig into one belt rock after the other, and a
//! saw cuts others in two. Then the world is left and loaded, flown away from
//! and back to, and loaded in place, with every rock read before and after:
//! its marks, how deep it is dug along fixed directions, the share that is
//! gone and the triangles it draws. Then the loaded rocks are worked again.
//! What it is after is a rock that heals, a hole that is only drawn, and a
//! loaded rock no tool can cut.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::Position;
use bevy::prelude::*;
use drill::{
    encounter_range::{park_player, the_player, window_streamed},
    kit, mark, Beat, Boot, Drill,
};
use nova_protocol::prelude::*;

/// Rocks that are shot and mined, and rocks that are sawn.
const WORKED: usize = 6;
const SAWN: usize = 4;
/// The size of a rock the drill takes, engine units.
const SMALLEST: f32 = 4.0;
const LARGEST: f32 = 18.0;
/// Seconds on one rock.
const SHIFT: f32 = 10.0;
/// Seconds for the last rounds to land.
const SETTLE: f32 = 4.0;
/// From the skin of a rock to the ship.
const REACH: f32 = 75.0;
/// Directions a rock is sounded along.
const SOUNDINGS: usize = 40;
/// How far two readings of one hole may stand apart, meters.
const SLACK: f32 = 0.5;
/// Damage of one tooth of the saw.
const TOOTH: f32 = 400.0;
/// Far enough for the window to let go of every rock.
const AWAY: Meters = Meters(400_000.0);

/// What a rock is after its work.
#[derive(Clone, Debug)]
struct RockPrint {
    marks: DamageMarks,
    depths: Vec<f32>,
    gone: f32,
    triangles: usize,
    radius: f32,
}

#[derive(Resource, Default)]
struct Belt {
    /// The ids of the worked and then the sawn rocks.
    rocks: Vec<String>,
    /// Where the work began.
    home: Option<Meters3>,
    name: Option<String>,
    prints: BTreeMap<String, RockPrint>,
    /// Severed pieces that came loose.
    pieces: u32,
    corners: u32,
    /// Compared loads by the menu, returns and loads in place.
    laps: [u32; 3],
    compared: u32,
    faults: Vec<String>,
    /// Steps into the lap of the moment, and whether it was sent off.
    steps: u32,
    away: bool,
    /// On the way back to the belt.
    homing: bool,
    /// Rocks a station's miner cut: they go on changing by themselves.
    theirs: BTreeSet<String>,
    /// Marks of each rock before it was worked again.
    before: BTreeMap<String, usize>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_save_carved_belt",
        Boot::OpenWorld {
            seed: drill::DRILL_SEED,
            role: "base/scavenger",
            save: true,
        },
    )
    .setup(|app| {
        app.init_resource::<Belt>();
        app.add_observer(|_: On<Add<CarvedChunkMarker>>, mut belt: ResMut<Belt>| {
            belt.pieces += 1;
        });
        app.add_observer(count_the_corners);
    })
    .act("the way to the belt", 10.0, |world, beat| {
        if beat.every(1.0) && world.resource::<Belt>().rocks.is_empty() {
            pick_the_rocks(world);
        }
    })
    .enter(|world| {
        let name = world
            .get_resource::<WorldSaveSession>()
            .map(|session| session.name().to_string());
        world.resource_mut::<Belt>().name = name;
        kit::undock(world);
        kit::sh(world, "cheats enable");
        kit::sh(world, "ammo @player infinite on");
    })
    .check("the belt has rocks to work", |world| {
        let rocks = world.resource::<Belt>().rocks.len();
        kit::claim(
            rocks == WORKED + SAWN,
            format!("{rocks} of {} rocks", WORKED + SAWN),
        )
    })
    .act("shot and mined", SHIFT * WORKED as f32, |world, beat| {
        work(world, beat, 0);
    })
    .check("the gun and the beam dig into every rock", |world| {
        let corners = world.resource::<Belt>().corners;
        let read = readings(world, 0..WORKED);
        let whole = read.iter().filter(|gone| **gone <= 0.0).count();
        kit::claim(
            read.len() == WORKED && whole == 0 && corners >= 50,
            format!("share gone {read:?}, {corners} corners mined"),
        )
    })
    .act("sawn apart", 40.0, saw)
    .enter(|world| {
        kit::hold_fire(world);
        kit::rest_the_radar(world);
    })
    .check("the saw takes pieces off", |world| {
        let pieces = world.resource::<Belt>().pieces;
        kit::claim(
            pieces as usize >= SAWN / 2,
            format!("{pieces} pieces came loose of {SAWN} rocks"),
        )
    })
    .act("left and loaded", 50.0, |world, beat| {
        if beat.every(0.5) && written_down(world, beat) {
            leave_and_load(world);
        }
    })
    .enter(start_the_laps)
    .check("a rock loads with the damage it had", |world| {
        the_prints_hold(world, 0)
    })
    .act("frozen and thawed", 60.0, |world, beat| {
        if beat.every(0.5) && written_down(world, beat) {
            fly_away_and_back(world);
        }
    })
    .enter(start_the_laps)
    .check("a rock keeps its damage out of the window", |world| {
        the_prints_hold(world, 1)
    })
    .act("the loaded rocks worked again", 48.0, |world, beat| {
        work(world, beat, 0);
    })
    .enter(|world| {
        let mut belt = world.resource_mut::<Belt>();
        belt.away = false;
        belt.homing = false;
        belt.before = belt
            .rocks
            .iter()
            .take(4)
            .map(|id| {
                let marks = belt.prints.get(id).map_or(0, |print| print.marks.0.len());
                (id.clone(), marks)
            })
            .collect();
        if let Some(home) = belt.home {
            park_player(world, home, Vec3::X, MetersPerSecond(0.0));
        }
    })
    .check("a loaded rock can still be cut", |world| {
        let before = world.resource::<Belt>().before.clone();
        let mut read = Vec::new();
        for (id, was) in &before {
            let print = world
                .resource::<Belt>()
                .prints
                .get(id)
                .map(|print| print.gone);
            let now = kit::read_rock(world, id);
            let grew = match (print, now) {
                (Some(print), Some(now)) => now.gone > print,
                _ => false,
            };
            read.push((*was, now.map(|now| now.craters), grew));
        }
        let grew = read.iter().filter(|(.., grew)| *grew).count();
        kit::claim(
            before.len() == 4 && grew == 4,
            format!("marks before and after, and whether more is gone: {read:?}"),
        )
    })
    .act("loaded in place", 45.0, |world, beat| {
        if beat.every(0.5) && written_down(world, beat) {
            load_in_place(world);
        }
    })
    .enter(|world| {
        kit::hold_fire(world);
        kit::rest_the_radar(world);
        start_the_laps(world);
    })
    .check("a rock keeps its damage over a load in place", |world| {
        the_prints_hold(world, 2)
    })
    .act("the belt stands", 10.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Count the player's pulses, and set aside a rock another ship mines.
fn count_the_corners(
    pulse: On<MiningPulse>,
    q_beams: Query<(&ChildOf, &MiningBeamHit)>,
    q_players: Query<(), With<PlayerSpaceshipMarker>>,
    q_rocks: Query<(&EntityId, &Position, &BodyRadius), With<AsteroidMarker>>,
    mut belt: ResMut<Belt>,
) {
    let Ok(corners @ 1..) = pulse.outcome else {
        return;
    };
    let Ok((&ChildOf(ship), hit)) = q_beams.get(pulse.entity) else {
        return;
    };
    if q_players.contains(ship) {
        belt.corners += corners;
        return;
    }
    let cut = q_rocks.iter().min_by(|a, b| {
        let off = |(_, at, radius): &(&EntityId, &Position, &BodyRadius)| {
            at.0.distance(hit.at) - radius.0
        };
        off(a).total_cmp(&off(b))
    });
    if let Some((id, ..)) = cut {
        belt.theirs.insert(id.0.clone());
    }
}

/// The rocks of the window nearest the player, small enough to be sawn.
fn pick_the_rocks(world: &mut World) {
    let Some(at) = kit::player_at(world) else {
        return;
    };
    let from = at.to_engine();
    let mut found: Vec<(f32, String)> = world
        .query_filtered::<(&EntityId, &Position, &BodyRadius), With<AsteroidMarker>>()
        .iter(world)
        .filter(|(_, _, radius)| (SMALLEST..=LARGEST).contains(&radius.0))
        .map(|(id, place, _)| (place.0.distance(from), id.0.clone()))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    if found.len() < WORKED + SAWN {
        return;
    }
    let far = found[WORKED + SAWN - 1].0 * 10.0;
    mark(
        world,
        format!(
            "{} rocks fit, the last one worked is {far:.0} m off",
            found.len()
        ),
    );
    let mut belt = world.resource_mut::<Belt>();
    belt.home = Some(at);
    belt.rocks = found
        .into_iter()
        .take(WORKED + SAWN)
        .map(|(_, id)| id)
        .collect();
}

/// The gun and the beam on one rock after the other.
fn work(world: &mut World, beat: Beat, first: usize) {
    let into = beat.t % SHIFT;
    let i = first + beat.count(SHIFT) as usize;
    let Some(id) = world.resource::<Belt>().rocks.get(i).cloned() else {
        return;
    };
    let Some((root, _)) = kit::rock_named(world, &id) else {
        kit::hold_fire(world);
        return;
    };
    // Now and then the ship goes to the next side of the rock.
    if beat.every(2.5) {
        let (Some(at), Some(radius)) = (
            world.get::<Position>(root).map(|at| at.0),
            world.get::<BodyRadius>(root).map(|radius| radius.0),
        ) else {
            return;
        };
        let side = kit::dice_direction(beat.count(2.5) + 7 * i as u32);
        let from = at + side * (radius + Meters(REACH).to_engine());
        park_player(
            world,
            Meters3::from_engine(from),
            -side,
            MetersPerSecond(0.0),
        );
    }
    kit::reach_for(world, Some(root), true, false);
    kit::shoot(world, into > 0.5 && into < SHIFT - 0.5);
}

/// Walk teeth over the middle plane of each rock of the second kind. A tooth
/// is the mark a round of the same damage leaves.
fn saw(world: &mut World, beat: Beat) {
    if !beat.every(0.1) {
        return;
    }
    let i = WORKED + beat.count(SHIFT) as usize;
    let Some(id) = world.resource::<Belt>().rocks.get(i).cloned() else {
        return;
    };
    let Some((root, node)) = kit::rock_named(world, &id) else {
        return;
    };
    let (Some(at), Some(radius)) = (
        world.get::<Position>(root).map(|at| at.0),
        world.get::<BodyRadius>(root).map(|radius| radius.0),
    ) else {
        return;
    };
    if beat.every(SHIFT) {
        let side = Vec3::X;
        let from = at + side * (radius + Meters(200.0).to_engine());
        park_player(
            world,
            Meters3::from_engine(from),
            -side,
            MetersPerSecond(0.0),
        );
    }
    // A sunflower over the disc, from its rim to its middle.
    let teeth = (SHIFT * 0.85 / 0.1) as u32;
    let n = ((beat.t % SHIFT) / 0.1) as u32;
    if n >= teeth {
        return;
    }
    let out = radius * (1.0 - n as f32 / teeth as f32).sqrt();
    let turn = n as f32 * 2.399_963;
    let tooth = at + Vec3::new(0.0, turn.sin(), turn.cos()) * out;
    record_damage_mark(
        &mut world.commands(),
        node,
        tooth.into(),
        TOOTH,
        DamageType::Kinetic,
    );
    world.flush();
}

fn marks_of(world: &mut World, id: &str) -> Option<DamageMarks> {
    let (_, node) = kit::rock_named(world, id)?;
    world.get::<DamageMarks>(node).cloned()
}

/// The share gone of each rock of `which` that still stands.
fn readings(world: &mut World, which: std::ops::Range<usize>) -> Vec<f32> {
    let ids: Vec<String> = world.resource::<Belt>().rocks[which].to_vec();
    ids.iter()
        .filter_map(|id| kit::read_rock(world, id))
        .map(|read| read.gone)
        .collect()
}

fn print_of(world: &mut World, id: &str) -> Option<RockPrint> {
    let read = kit::read_rock(world, id)?;
    let marks = marks_of(world, id)?;
    let (root, _) = kit::rock_named(world, id)?;
    let radius = world.get::<BodyRadius>(root)?.0;
    let depths = kit::spread(SOUNDINGS)
        .into_iter()
        .map(|way| kit::depth(world, id, way))
        .collect::<Option<Vec<f32>>>()?;
    Some(RockPrint {
        marks,
        depths,
        gone: read.gone,
        triangles: read.triangles,
        radius,
    })
}

fn start_the_laps(world: &mut World) {
    let mut belt = world.resource_mut::<Belt>();
    belt.prints.clear();
    belt.faults.clear();
    belt.compared = 0;
    belt.steps = 0;
    belt.away = false;
    belt.homing = false;
}

/// Whether the rocks of this act are written down. They are once the last
/// rounds have landed and the world stands: the act before can end inside a
/// load or on the menu.
fn written_down(world: &mut World, beat: Beat) -> bool {
    if !world.resource::<Belt>().prints.is_empty() {
        return true;
    }
    if kit::on_the_menu(world) {
        leave_and_load(world);
    } else if beat.t >= SETTLE && is_back(world) {
        write_down(world);
    }
    false
}

fn write_down(world: &mut World) {
    let ids = world.resource::<Belt>().rocks.clone();
    let mut prints = BTreeMap::new();
    for id in ids {
        if let Some(print) = print_of(world, &id) {
            prints.insert(id, print);
        }
    }
    let marks: usize = prints.values().map(|print| print.marks.0.len()).sum();
    let read = format!("{} rocks written down with {marks} marks", prints.len());
    mark(world, read);
    let mut belt = world.resource_mut::<Belt>();
    belt.prints = prints;
    belt.steps = 0;
    belt.away = false;
}

/// Read every rock again against what was written down.
fn compare(world: &mut World, lap: usize) {
    let prints = world.resource::<Belt>().prints.clone();
    let mut wrong = Vec::new();
    let theirs = world.resource::<Belt>().theirs.clone();
    let ours = || prints.iter().filter(|(id, _)| !theirs.contains(*id));
    for (id, was) in ours() {
        let Some(now) = print_of(world, id) else {
            wrong.push(format!("{id} is gone or whole"));
            continue;
        };
        if now.marks.0 != was.marks.0 {
            wrong.push(format!(
                "{id} had {} marks and has {}, or others",
                was.marks.0.len(),
                now.marks.0.len()
            ));
        }
        let off = was
            .depths
            .iter()
            .zip(&now.depths)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        if off > SLACK {
            wrong.push(format!("a hole of {id} is {off:.1} m off"));
        }
        if (now.gone - was.gone).abs() > 0.001 {
            wrong.push(format!("{id} lost {:.3} and now {:.3}", was.gone, now.gone));
        }
        if now.triangles != was.triangles {
            wrong.push(format!(
                "{id} drew {} triangles and draws {}",
                was.triangles, now.triangles
            ));
        }
        if (now.radius - was.radius).abs() > 0.001 {
            wrong.push(format!(
                "{id} was {} wide and is {}",
                was.radius, now.radius
            ));
        }
    }
    let compared = ours().count() as u32;
    let read = format!(
        "{compared} rocks compared, {} differ, {} left out for a station's miner",
        wrong.len(),
        theirs.len()
    );
    mark(world, read);
    let mut belt = world.resource_mut::<Belt>();
    belt.laps[lap] += 1;
    belt.compared += compared;
    belt.faults.extend(wrong);
    belt.steps = 0;
    belt.away = false;
}

fn the_prints_hold(world: &mut World, lap: usize) -> Result<String, String> {
    let belt = world.resource::<Belt>();
    let deep = belt
        .prints
        .values()
        .flat_map(|print| &print.depths)
        .filter(|deep| **deep > 3.0)
        .count();
    kit::claim(
        belt.laps[lap] >= 2
            && belt.compared as usize >= WORKED * belt.laps[lap] as usize
            && deep >= belt.prints.len()
            && belt.faults.is_empty(),
        format!(
            "{} rounds, {} rocks compared with {deep} soundings deeper than 3 m, wrong {:?}",
            belt.laps[lap], belt.compared, belt.faults
        ),
    )
}

/// Whether the world is back around the player, a moment ago at least.
fn is_back(world: &mut World) -> bool {
    if !kit::playing(world) || the_player(world).is_none() || !window_streamed(world) {
        world.resource_mut::<Belt>().steps = 0;
        return false;
    }
    kit::show(world, PauseStates::Unpaused);
    let mut belt = world.resource_mut::<Belt>();
    belt.steps += 1;
    belt.steps >= 4
}

fn leave_and_load(world: &mut World) {
    if kit::on_the_menu(world) {
        let Some(name) = world.resource::<Belt>().name.clone() else {
            return;
        };
        match run_world_load(world, &name) {
            Ok(_) => world.resource_mut::<Belt>().away = true,
            Err(why) => debug!("drill: the load waits: {why:?}"),
        }
    } else if !world.resource::<Belt>().away {
        kit::leave_for_the_menu(world);
    } else if is_back(world) {
        compare(world, 0);
    }
}

fn fly_away_and_back(world: &mut World) {
    kit::show(world, PauseStates::Unpaused);
    let Some(home) = world.resource::<Belt>().home else {
        return;
    };
    let first = world.resource::<Belt>().rocks[0].clone();
    if world.resource::<Belt>().away {
        // Every rock has to be out of the world before the way back.
        if kit::rock_named(world, &first).is_none() && window_streamed(world) {
            let mut belt = world.resource_mut::<Belt>();
            belt.away = false;
            belt.homing = true;
            belt.steps = 0;
            park_player(world, home, Vec3::X, MetersPerSecond(0.0));
        }
    } else if !world.resource::<Belt>().homing {
        send_off(world, home);
    } else if is_back(world) {
        compare(world, 1);
        send_off(world, home);
    }
}

fn send_off(world: &mut World, home: Meters3) {
    let away = Meters3(home.get() + Vec3::Y * AWAY.get());
    park_player(world, away, Vec3::X, MetersPerSecond(0.0));
    let mut belt = world.resource_mut::<Belt>();
    belt.away = true;
    belt.homing = false;
}

/// Save, then Load last save by the pause menu.
fn load_in_place(world: &mut World) {
    if !kit::playing(world) {
        return;
    }
    if world.resource::<Belt>().away {
        // The session the save ran in is the one that has to go.
        let fresh = world
            .get_resource::<WorldSaveSession>()
            .is_some_and(|session| session.leave_save().is_none() && !session.is_spent());
        if fresh && is_back(world) {
            compare(world, 2);
        }
        return;
    }
    let state = world
        .get_resource::<WorldSaveSession>()
        .map(|session| session.leave_save().cloned());
    match state {
        Some(None) => {
            kit::show(world, PauseStates::Paused);
            if let Some(mut session) = world.get_resource_mut::<WorldSaveSession>() {
                if let Err(why) = session.request_leave() {
                    debug!("drill: the save waits: {why:?}");
                }
            }
        }
        Some(Some(LeaveSaveType::Saved { .. })) => {
            if kit::press(world, "Pause Retry Button") {
                world.resource_mut::<Belt>().away = true;
                world.resource_mut::<Belt>().steps = 0;
            } else {
                kit::show(world, PauseStates::Paused);
            }
        }
        Some(Some(LeaveSaveType::Failed(why))) => {
            let mut belt = world.resource_mut::<Belt>();
            let fault = format!("the save failed: {why}");
            if !belt.faults.contains(&fault) {
                belt.faults.push(fault);
            }
        }
        _ => {}
    }
}
