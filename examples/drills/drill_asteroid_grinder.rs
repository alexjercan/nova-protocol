//! drill_asteroid_grinder: rocks driven into each other and kept there.
//!
//! Rocks fall on one point from all around and are pushed back whenever they
//! bounce out, so the pile stays packed and every body touches several
//! others. Then faster rocks are thrown through the pile. The load is the
//! narrow phase over concave rock colliders, the solver over one large contact
//! island, and the carving that hard impacts start. The recovery lets the pile
//! float apart.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{LinearVelocity, Position};
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_asteroid_grinder";
/// Rocks of the first pile, and what each later wave adds.
const FIRST_PILE: u32 = 24;
const WAVE: u32 = 8;
const PILE_LIMIT: usize = 64;
/// How far out the rocks start.
const SHELL: Meters = Meters(1_200.0);
/// Speed at which a stray rock is turned back.
const HERD_SPEED: f32 = 60.0;
/// Speed of a rock thrown through the pile.
const SHOT_SPEED: f32 = 600.0;

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("the shell at rest", 15.0)
        .enter(|world| pose_camera(world, Meters3::new(600.0, 400.0, 1_100.0), Meters3::ZERO))
        .check("the shell is whole", |world| {
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            let read = format!("{rocks} rocks of {FIRST_PILE}");
            kit::claim(rocks == FIRST_PILE as usize, read)
        })
        .act("they fall in", 40.0, |world, beat| {
            if beat.every(1.0) {
                herd(world, HERD_SPEED);
            }
        })
        .act("the pile is fed", 80.0, |world, beat| {
            if beat.every(8.0) {
                feed(world, beat.count(8.0), 0.0);
            }
            if beat.every(0.5) {
                herd(world, HERD_SPEED);
            }
        })
        .act("the pile is packed every frame", 60.0, |world, _| {
            herd(world, HERD_SPEED * 2.0);
        })
        .act("fast rocks through the pile", 50.0, |world, beat| {
            if beat.every(4.0) {
                feed(world, 100 + beat.count(4.0), SHOT_SPEED);
            }
            if beat.every(1.0) {
                herd(world, HERD_SPEED);
            }
        })
        .hold("the pile floats apart", 45.0)
        .enter(|world| {
            for rock in kit::all::<With<AsteroidMarker>>(world) {
                let out = world
                    .get::<Position>(rock)
                    .map_or(Vec3::X, |at| at.0.normalize_or(Vec3::X));
                world
                    .entity_mut(rock)
                    .insert(LinearVelocity(out * Meters(40.0).to_engine()));
            }
        })
        .check("the pile kept its size", |world| {
            let chunks = kit::count::<With<CarvedChunkMarker>>(world);
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            let read = format!("{chunks} chunks beside {rocks} rocks");
            kit::claim(rocks <= PILE_LIMIT + WAVE as usize, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left no rock", |world| {
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            let chunks = kit::count::<With<CarvedChunkMarker>>(world);
            let read = format!("{rocks} rocks and {chunks} chunks");
            kit::claim(rocks + chunks == 0, read)
        })
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let rocks = (0..FIRST_PILE)
        .map(|i| {
            kit::rock(
                world,
                &format!("pile_{i}"),
                kit::shell_point(i, FIRST_PILE, SHELL),
                Meters(8.0 + 14.0 * kit::dice(i, 1)),
                MetersPerSecond3::ZERO,
            )
        })
        .collect();
    kit::void_scene(world, NAME, rocks)
}

/// Send every rock that is outside the pile back at the middle.
fn herd(world: &mut World, speed: f32) {
    let speed = Meters(speed).to_engine();
    let near = Meters(150.0).to_engine();
    let mut rocks =
        world.query_filtered::<(&Position, &mut LinearVelocity), With<AsteroidMarker>>();
    for (at, mut velocity) in rocks.iter_mut(world) {
        if at.0.length() > near {
            velocity.0 = -at.0.normalize_or(Vec3::X) * speed;
        }
    }
}

/// One wave from the shell, at `speed` towards the middle.
fn feed(world: &mut World, wave: u32, speed: f32) {
    let standing = kit::count::<With<AsteroidMarker>>(world);
    if standing >= PILE_LIMIT {
        mark(
            world,
            format!("wave {wave} waits: {standing} rocks standing"),
        );
        return;
    }
    for i in 0..WAVE {
        let n = 1_000 + wave * WAVE + i;
        let from = kit::dice_direction(n);
        let rock = kit::rock(
            world,
            &format!("wave_{wave}_{i}"),
            Meters3(from * SHELL.get()),
            Meters(6.0 + 12.0 * kit::dice(n, 4)),
            MetersPerSecond3(-from * speed),
        );
        kit::spawn(world, &rock);
    }
    mark(world, format!("wave {wave}: {WAVE} rocks into {standing}"));
}
