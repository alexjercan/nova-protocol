//! drill_thousand_rocks: one thousand rocks and the guns that work through
//! them.
//!
//! A block of ten by ten by ten rocks drifts slowly inside a cross of six
//! batteries whose rounds never run out. First each battery holds one spot of
//! the rock nearest to it: the guns dig straight through and on into what is
//! behind, and no whole rock may stand in a line of fire untouched. Then the
//! fire wanders over the nearest rock until it is gone, then every gun takes a
//! rock of its own and changes it twice a second, and at last lost rocks are
//! put back under the fire. Each
//! rock carries its own carve field once it is hit, so the drill is after what
//! hundreds of worked rocks cost and after a rock that is lost uncounted.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::Position;
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_thousand_rocks";
/// Rocks along each side of the block.
const SIDE: i32 = 10;
const ROCKS: usize = (SIDE * SIDE * SIDE) as usize;
const PITCH: Meters = Meters(170.0);
/// Nominal: the meshed surface stands about four times as far out.
const RADIUS: Meters = Meters(5.0);
/// The most drift a rock starts with, meters per second.
const DRIFT: f32 = 0.6;
const BATTERIES: usize = 6;
/// How far off the middle the batteries stand: over the faces of the block,
/// with all of it in the reach of their guns.
const STANDOFF: f32 = 1_050.0;
/// How far off a rock's middle the wandering fire goes, in engine units: 14 m.
const WANDER: f32 = 1.4;
/// A line of fire this near a rock's middle is sure to meet it, in engine
/// units, and how far down the line the drill looks.
const SURE: f32 = 0.8;
const LINE: f32 = 100.0;
/// Seconds of fire without a hit, a whole rock in its line, that are a miss.
const DOUBT: u32 = 3;
/// Rocks put back at once, at the most.
const LOT: usize = 25;

/// The rock each gun works, by battery, and the rocks put back.
#[derive(Resource, Default)]
struct Work {
    targets: Vec<Vec<Entity>>,
    put_back: usize,
    /// Rocks hit when the first firing act ended.
    hit_early: usize,
    /// How far off its rock each gun aims, by battery.
    off: Vec<Vec<Vec3>>,
    /// Hits when the lines were last looked down, and the seconds in a row
    /// that brought none with a whole rock in a line.
    hits_before: u32,
    idle: u32,
    /// Whole rocks seen in a line, second by second, and the misses.
    in_line: u32,
    missed: u32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Work>();
            kit::keep_the_fire_log(app);
        })
        .hold("a thousand rocks drift", 20.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(1_300.0, 1_100.0, 1_900.0),
                Meters3::ZERO,
            );
        })
        .check("a thousand rocks stand", |world| {
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            kit::claim(rocks == ROCKS, format!("{rocks} rocks of {ROCKS}"))
        })
        .act("each battery on one spot", 30.0, |world, beat| {
            if beat.every(0.5) {
                aim_at_the_nearest(world);
            }
            fire(world);
            if beat.every(1.0) {
                look_down_the_lines(world);
            }
            if beat.every(10.0) {
                report(world);
            }
        })
        .check("no round flies through a whole rock", |world| {
            let hits = world.resource::<kit::FireLog>().read();
            let work = world.resource::<Work>();
            let read = format!(
                "{} whole rocks seen in a line, {} misses; {hits}",
                work.in_line, work.missed
            );
            kit::claim(work.hits_before > 0 && work.missed == 0, read)
        })
        .act("each battery wears its rock down", 80.0, |world, beat| {
            if beat.every(0.5) {
                aim_at_the_nearest(world);
                wander(world, beat.count(0.5));
            }
            fire(world);
            if beat.every(20.0) {
                report(world);
            }
        })
        .check("rocks are shot away", |world| {
            let log = world.resource::<kit::FireLog>();
            let (gone, hit) = (log.rocks_gone, log.rocks_hit.len());
            let read = log.read();
            world.resource_mut::<Work>().hit_early = hit;
            kit::claim(gone >= 12, read)
        })
        .act("every gun its own rock", 90.0, |world, beat| {
            if beat.every(0.5) {
                world.resource_mut::<Work>().off.clear();
                aim_at_the_next(world, beat.count(0.5) as usize);
            }
            fire(world);
            if beat.every(20.0) {
                report(world);
            }
        })
        .check("the fire reached hundreds of rocks", |world| {
            let early = world.resource::<Work>().hit_early;
            let log = world.resource::<kit::FireLog>();
            let more = log.rocks_hit.len() - early;
            let read = format!("{more} more rocks hit; {}", log.read());
            kit::claim(more >= 300, read)
        })
        .act("lost rocks are put back", 75.0, |world, beat| {
            if beat.every(1.0) {
                put_back(world);
            }
            if beat.every(0.5) {
                if beat.t < 40.0 {
                    aim_at_the_nearest(world);
                } else {
                    aim_at_the_next(world, 1_000 + beat.count(0.5) as usize);
                }
            }
            fire(world);
            if beat.every(20.0) {
                report(world);
            }
        })
        .hold("the guns fall silent", 20.0)
        .enter(|world| kit::fire_guns(world, "battery_", |_, _| None))
        .check("every rock is accounted for", |world| {
            let standing = kit::count::<With<AsteroidMarker>>(world);
            let gone = world.resource::<kit::FireLog>().rocks_gone as usize;
            let back = world.resource::<Work>().put_back;
            let read = format!("{ROCKS} rocks, {back} put back, {gone} gone, {standing} standing");
            kit::claim(standing + gone == ROCKS + back, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn post(i: usize) -> Meters3 {
    let axis = [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ][i];
    Meters3(axis * STANDOFF)
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = kit::rock_block(
        world,
        "rock_",
        IVec3::splat(SIDE),
        PITCH,
        RADIUS,
        DRIFT,
        Meters(0.0),
    );
    objects.extend(
        (0..BATTERIES)
            .map(|i| kit::gunship(world, &format!("battery_{i}"), post(i), Meters3::ZERO, 0.0)),
    );
    kit::void_scene(world, NAME, objects)
}

/// Where every rock is.
fn rocks(world: &mut World) -> Vec<(Entity, Vec3)> {
    let mut rocks: Vec<(Entity, Vec3)> = world
        .query_filtered::<(Entity, &Position), With<AsteroidMarker>>()
        .iter(world)
        .map(|(rock, at)| (rock, at.0))
        .collect();
    rocks.sort_by_key(|(rock, _)| *rock);
    rocks
}

/// All the guns of a battery on the one rock that is nearest to it.
fn aim_at_the_nearest(world: &mut World) {
    let rocks = rocks(world);
    let targets = kit::hulls_named(world, "battery_")
        .into_iter()
        .map(|battery| {
            let own = world.get::<Position>(battery).map_or(Vec3::ZERO, |at| at.0);
            rocks
                .iter()
                .min_by(|a, b| {
                    a.1.distance_squared(own)
                        .total_cmp(&b.1.distance_squared(own))
                })
                .map_or_else(Vec::new, |(rock, _)| vec![*rock; kit::GUNS])
        })
        .collect();
    world.resource_mut::<Work>().targets = targets;
}

/// Move each gun's aim to another spot of its rock.
fn wander(world: &mut World, step: u32) {
    let off = (0..BATTERIES as u32)
        .map(|battery| {
            (0..kit::GUNS as u32)
                .map(|gun| {
                    let n = step * 64 + battery * 8 + gun;
                    kit::dice_direction(n) * WANDER * kit::dice(n, 4)
                })
                .collect()
        })
        .collect();
    world.resource_mut::<Work>().off = off;
}

/// Look for rocks no round has touched in the lines of fire. A gun digs into
/// one at once, so fire that hits nothing for [`DOUBT`] seconds with one there
/// goes through it.
fn look_down_the_lines(world: &mut World) {
    let batteries = kit::hulls_named(world, "battery_");
    let lines: Vec<(Vec3, Vec3)> = world
        .query_filtered::<(&ChildOf, &GlobalTransform, &TurretSectionTargetInput), With<TurretSectionMarker>>()
        .iter(world)
        .filter(|(parent, ..)| batteries.contains(&parent.parent()))
        .filter_map(|(_, gun, target)| {
            let from = gun.translation();
            Some((from, (target.0? - from).normalize()))
        })
        .collect();
    let rocks = rocks(world);
    let log = world.resource::<kit::FireLog>();
    let hits = log.rock_hits;
    let whole: Vec<String> = rocks
        .iter()
        .filter(|(rock, _)| !log.rocks_hit.contains(rock))
        .filter_map(|(rock, at)| {
            lines.iter().find_map(|(from, along)| {
                let down = (*at - from).dot(*along);
                let off = at.distance(from + along * down);
                ((0.0..LINE).contains(&down) && off < SURE)
                    .then(|| format!("{rock} {:.0} m down, {:.1} m off", down * 10.0, off * 10.0))
            })
        })
        .collect();
    let mut work = world.resource_mut::<Work>();
    work.in_line += whole.len() as u32;
    work.idle = if whole.is_empty() || hits > work.hits_before {
        0
    } else {
        work.idle + 1
    };
    work.hits_before = hits;
    if work.idle == DOUBT {
        work.missed += 1;
        mark(world, format!("no hit for {DOUBT} s past {whole:?}"));
    }
}

/// Gun by gun through the whole list, a new rock each time `step` goes up.
fn aim_at_the_next(world: &mut World, step: usize) {
    let rocks = rocks(world);
    if rocks.is_empty() {
        return;
    }
    let targets = (0..BATTERIES)
        .map(|battery| {
            (0..kit::GUNS)
                .map(|gun| {
                    // A stride with no factor in common with the count, so the
                    // guns come by every rock.
                    let n = (step * BATTERIES * kit::GUNS + battery * kit::GUNS + gun) * 7;
                    rocks[n % rocks.len()].0
                })
                .collect()
        })
        .collect();
    world.resource_mut::<Work>().targets = targets;
}

/// Hold every gun on its rock.
fn fire(world: &mut World) {
    let batteries = kit::hulls_named(world, "battery_");
    kit::steady(world, &batteries);
    let (targets, off) = {
        let work = world.resource::<Work>();
        (work.targets.clone(), work.off.clone())
    };
    let aims: Vec<Vec<Option<Vec3>>> = targets
        .iter()
        .map(|guns| {
            guns.iter()
                .map(|rock| world.get::<Position>(*rock).map(|at| at.0))
                .collect()
        })
        .collect();
    kit::fire_guns(world, "battery_", |battery, gun| {
        let at = aims.get(battery)?.get(gun).copied().flatten()?;
        let off = off.get(battery).and_then(|guns| guns.get(gun));
        Some(at + off.copied().unwrap_or(Vec3::ZERO))
    });
}

/// Fill the block up again, on the shell around it where nothing stands.
fn put_back(world: &mut World) {
    let short = ROCKS.saturating_sub(kit::count::<With<AsteroidMarker>>(world));
    for _ in 0..short.min(LOT) {
        let n = kit::next_number(world);
        let from = kit::dice_direction(n);
        // Beyond the corners of the block, falling in.
        let at = Meters3(from * (1_450.0 + 250.0 * kit::dice(n, 5)));
        let rock = kit::rock(
            world,
            &format!("late_{n}"),
            at,
            RADIUS,
            MetersPerSecond3(-from * 12.0),
        );
        kit::spawn(world, &rock);
    }
    world.resource_mut::<Work>().put_back += short.min(LOT);
}

fn report(world: &mut World) {
    let standing = kit::count::<With<AsteroidMarker>>(world);
    let log = world.resource::<kit::FireLog>().read();
    mark(world, format!("{standing} rocks standing; {log}"));
}
