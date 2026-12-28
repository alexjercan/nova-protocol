//! drill_derelict_graveyard: 160 dead hulls and nothing else.
//!
//! No pilot, no gun, no order: what is left is transforms, visibility, draw
//! calls and one body each for the physics. The camera looks away from the
//! field, then at all of it, then flies through it. Then every hull is pushed
//! and spun, so each of the thousands of section transforms changes every
//! frame. The gap between the still acts and the moving ones is what a moving
//! hull costs by itself.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{AngularVelocity, LinearVelocity};
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_derelict_graveyard";
const HULLS: u32 = 160;
/// Between two hulls of the grid: wider than the longest of them.
const PITCH: f32 = 320.0;
/// The grid, in hulls along X, Y and Z.
const GRID: UVec3 = UVec3::new(8, 4, 5);
/// What lies in the graveyard, in turn. The long hulls are few.
const WRECKS: [&str; 8] = [
    "base/freighter_derelict",
    "base/debris_plate",
    "base/interceptor",
    "base/mining_tug",
    "base/debris_plate",
    "base/light_freighter",
    "base/raider",
    "base/salvage_hauler",
];

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("the field behind the camera", 25.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(0.0, 0.0, 3_000.0),
                Meters3::new(0.0, 0.0, 9_000.0),
            );
        })
        .check("every hull is there", |world| {
            let hulls = kit::count::<With<SpaceshipRootMarker>>(world);
            let read = format!("{hulls} hulls of {HULLS}");
            kit::claim(hulls == HULLS as usize, read)
        })
        .hold("the whole field in view", 40.0)
        .enter(|world| {
            let sections = kit::count::<With<SectionMarker>>(world);
            mark(world, format!("{sections} sections in the field"));
            pose_camera(world, Meters3::new(0.0, 900.0, 3_200.0), Meters3::ZERO);
        })
        .act("a flight between the hulls", 70.0, |world, beat| {
            let along = beat.t * 0.12;
            let at = Vec3::new(
                along.sin() * 1_300.0,
                (along * 1.7).sin() * 500.0,
                along.cos() * 900.0,
            );
            let ahead = Vec3::new(along.cos(), 0.2, -along.sin()) * 800.0;
            pose_camera(world, Meters3(at), Meters3(at + ahead));
        })
        .act("the camera whips around", 40.0, |world, beat| {
            let angle = beat.t * 6.0;
            pose_camera(
                world,
                Meters3::ZERO,
                Meters3::new(
                    angle.cos() * 500.0,
                    (beat.t * 2.0).sin() * 300.0,
                    angle.sin() * 500.0,
                ),
            );
        })
        .hold("the whole field tumbles", 65.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 900.0, 3_200.0), Meters3::ZERO);
            push_the_field(world);
        })
        .hold("the field stands still again", 45.0)
        .enter(|world| {
            let hulls = kit::all::<With<SpaceshipRootMarker>>(world);
            kit::steady(world, &hulls);
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let hulls = (0..HULLS)
        .map(|i| {
            let cell = UVec3::new(i % GRID.x, i / GRID.x % GRID.y, i / (GRID.x * GRID.y));
            let at = (cell.as_vec3() - (GRID.as_vec3() - 1.0) / 2.0) * PITCH;
            let mut hull = kit::drifter(
                &format!("wreck_{i}"),
                WRECKS[i as usize % WRECKS.len()],
                Meters3(at),
            );
            hull.base.rotation =
                Quat::from_axis_angle(kit::dice_direction(i), kit::dice(i, 4) * 6.0);
            hull
        })
        .collect();
    kit::void_scene(world, NAME, hulls)
}

/// Give every hull a drift and a slow tumble of its own.
fn push_the_field(world: &mut World) {
    let hulls = kit::all::<With<SpaceshipRootMarker>>(world);
    for (n, hull) in hulls.into_iter().enumerate() {
        let n = n as u32;
        let drift = MetersPerSecond3(kit::dice_direction(n + 900) * 12.0);
        world.entity_mut(hull).insert((
            LinearVelocity(drift.to_engine()),
            AngularVelocity(kit::dice_direction(n + 1_900) * 0.6),
        ));
    }
}
