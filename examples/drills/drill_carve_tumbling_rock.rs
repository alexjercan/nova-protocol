//! drill_carve_tumbling_rock: still guns on rocks that turn under them.
//!
//! Three gunships hold their fire on one line each while three rocks turn at
//! their own rate about their own axis, slow, medium and fast, then tumble
//! about an axis that itself turns. The marks live in the rock's own frame, so
//! a groove has to stay where it was cut while the rock carries it round.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, screen::snap, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_carve_tumbling_rock";
const ROCKS: usize = 3;
const PITCH: f32 = 420.0;
const RADIUS: Meters = Meters(26.0);
/// The rock the bursts hit, wide enough for each to find fresh rock.
const LARGE: Meters = Meters(40.0);
/// The guns that cut a groove hold their fire where it is this deep, meters.
const GROOVE: f32 = 7.0;
/// The bursts skip rock that is this deep a hole already, meters.
const HOLE: f32 = 20.0;
const STANDOFF: f32 = 300.0;

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .act("slow turns", 80.0, |world, beat| {
            turn(world, beat, "slow", RADIUS, |rock, _| axis(rock) * 0.15);
            // Slow rock always brings fresh rock: held fire saws it in two.
            hold_deep(world, "slow", GROOVE, beat.t % 1.0 < 0.2);
        })
        .check("slow turns cut grooves", |world| grooves(world, "slow"))
        .act("fast turns", 80.0, |world, beat| {
            turn(world, beat, "fast", RADIUS, |rock, _| axis(rock) * 1.2);
            hold_deep(world, "fast", GROOVE, true);
        })
        .check("fast turns cut grooves", |world| grooves(world, "fast"))
        .act("a tumble", 80.0, |world, beat| {
            turn(world, beat, "tumble", RADIUS, |rock, t| {
                Quat::from_rotation_x(t * 0.11) * axis(rock) * 0.5
            });
        })
        .check("a tumble cuts everywhere", |world| {
            let mut read = Vec::new();
            let mut held = true;
            for rock in 0..ROCKS {
                let id = format!("tumble_{rock}");
                let lines = kit::spread(200);
                let dug = lines
                    .iter()
                    .filter(|line| kit::depth(world, &id, **line).is_some_and(|deep| deep > 3.0))
                    .count();
                held &= dug >= 20;
                read.push(format!("{id}: {dug}/200 places dug"));
            }
            kit::claim(held, read.join(", "))
        })
        .act("bursts on a turning rock", 70.0, |world, beat| {
            turn(world, beat, "burst", LARGE, |rock, _| axis(rock) * 0.3);
            // Half a second in four: each burst has to leave its own hole.
            hold_deep(world, "burst", HOLE, beat.t % 4.0 < 0.5);
        })
        .check("the bursts left separate holes", |world| {
            let mut read = Vec::new();
            let mut held = true;
            for rock in 0..ROCKS {
                let reading = kit::read_rock(world, &format!("burst_{rock}"));
                held &= reading.is_some_and(|rock| rock.craters >= 8 && rock.gone < 0.3);
                read.push(format!("{reading:?}"));
            }
            kit::claim(held, read.join(", "))
        })
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let objects = (0..ROCKS)
        .map(|i| {
            let at = middle(i) + Meters3::new(0.0, 0.0, STANDOFF);
            kit::gunship(world, &format!("gun_{i}"), at, middle(i), 0.0)
        })
        .collect();
    kit::void_scene(world, NAME, objects)
}

fn middle(rock: usize) -> Meters3 {
    Meters3::new((rock as f32 - 1.0) * PITCH, 0.0, 0.0)
}

fn axis(rock: usize) -> Vec3 {
    [Vec3::Y, Vec3::X, Vec3::new(0.7, 0.7, 0.0)][rock]
}

fn turn(
    world: &mut World,
    beat: Beat,
    name: &str,
    radius: Meters,
    spin: impl Fn(usize, f32) -> Vec3,
) {
    if beat.frame == 1 {
        for old in kit::all::<Or<(With<AsteroidMarker>, With<CarvedChunkMarker>)>>(world) {
            world.despawn(old);
        }
        for rock in 0..ROCKS {
            let rock = kit::rock_of(
                world,
                &format!("{name}_{rock}"),
                "rock",
                middle(rock),
                radius,
            );
            kit::spawn(world, &rock);
        }
    }
    for rock in 0..ROCKS {
        kit::pin_rock(world, &format!("{name}_{rock}"), spin(rock, beat.t));
    }
    let hulls = kit::hulls_named(world, "gun_");
    for (ship, hull) in hulls.iter().enumerate() {
        let from = middle(ship) + Meters3::new(0.0, 0.0, STANDOFF);
        kit::place_gunship(world, *hull, from, middle(ship), 0.0);
    }
    kit::fire_guns(world, "gun_", |ship, _| Some(middle(ship).to_engine()));
    pose_camera(
        world,
        Meters3::new(0.0, 260.0, 620.0),
        Meters3::new(0.0, 0.0, 0.0),
    );
    if beat.every(20.0) {
        snap(world, &format!("{name}-{}", beat.count(20.0)));
    }
}

/// Each gun follows its rock, and fires with `trigger` only while the rock
/// under it is dug less than `depth` meters, so that a groove does not cut the
/// rock in two.
fn hold_deep(world: &mut World, name: &str, depth: f32, trigger: bool) {
    let open: Vec<bool> = (0..ROCKS)
        .map(|rock| {
            let id = format!("{name}_{rock}");
            let Some((_, node)) = kit::rock_named(world, &id) else {
                return true;
            };
            let frame = world
                .get::<GlobalTransform>(node)
                .expect("a rock node has a place")
                .rotation();
            kit::dug(world, &id, frame.inverse() * Vec3::Z).is_none_or(|deep| deep < depth)
        })
        .collect();
    kit::aim_guns(world, "gun_", |ship, _| {
        Some((middle(ship).to_engine(), trigger && open[ship]))
    });
}

/// Round the axis of each rock the belt is dug, and its poles are not.
fn grooves(world: &mut World, name: &str) -> Result<String, String> {
    let mut read = Vec::new();
    let mut held = true;
    for rock in 0..ROCKS {
        let id = format!("{name}_{rock}");
        let (side, up) = axis(rock).normalize().any_orthonormal_pair();
        let belt = (0..48)
            .filter(|i| {
                let turn = *i as f32 * std::f32::consts::TAU / 48.0;
                let line = side * turn.cos() + up * turn.sin();
                kit::depth(world, &id, line).is_some_and(|deep| deep >= 3.0)
            })
            .count();
        let poles = [axis(rock).normalize(), -axis(rock).normalize()]
            .into_iter()
            .filter(|pole| kit::depth(world, &id, *pole).is_none_or(|deep| deep > 3.0))
            .count();
        held &= belt >= 40 && poles == 0;
        read.push(format!("{id}: {belt}/48 of the belt, {poles} poles dug"));
    }
    kit::claim(held, read.join(", "))
}
