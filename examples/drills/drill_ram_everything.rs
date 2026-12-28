//! drill_ram_everything: hulls fired nose first into whatever is there.
//!
//! Pairs of hulls meet head on at speeds no engine in the game reaches. Then
//! they hit rocks, then a station, then ten arrive from all sides on one
//! point. An impact is impact damage, severing, cladding and wreckage in one
//! fixed step, and at the top speeds a hull crosses its own length several
//! times a step, so the drill is also after bodies that pass through each
//! other or leave with an absurd velocity.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_ram_everything";
/// Seconds from a launch to the impact in the middle.
const LEAD: f32 = 1.5;
/// Seconds between two rounds: the pieces of one are gone before the next.
const ROUND: f32 = 6.0;
const RAMS: [&str; 4] = [
    "base/light_freighter",
    "base/interceptor",
    "base/salvage_hauler",
    "base/patrol_picket",
];

fn main() -> AppExit {
    Drill::new(
        NAME,
        Boot::scene(|world| {
            kit::void_scene(
                world,
                NAME,
                vec![
                    kit::drifter("still_0", RAMS[0], Meters3::new(-200.0, 0.0, 0.0)),
                    kit::drifter("still_1", RAMS[0], Meters3::new(200.0, 0.0, 0.0)),
                ],
            )
        }),
    )
    .hold("two hulls at rest", 15.0)
    .enter(|world| {
        pose_camera(world, Meters3::new(250.0, 200.0, 600.0), Meters3::ZERO);
    })
    .act("pairs head on", 60.0, |world, beat| {
        if beat.every(ROUND) {
            let round = beat.count(ROUND);
            kit::sweep(world);
            // 100 m/s at first, 2,350 m/s at the end.
            volley(world, round, 2, 100.0 + 250.0 * round as f32);
        }
    })
    .act("into rocks", 60.0, |world, beat| {
        if beat.every(ROUND) {
            let round = 100 + beat.count(ROUND);
            kit::sweep(world);
            let rock = kit::rock(
                world,
                &format!("anvil_{round}"),
                Meters3::ZERO,
                Meters(22.0),
                MetersPerSecond3::ZERO,
            );
            kit::spawn(world, &rock);
            volley(world, round, 3, 1_000.0);
        }
    })
    .act("into a station", 60.0, |world, beat| {
        if beat.every(ROUND * 2.0) {
            kit::sweep(world);
            let round = 200 + beat.count(ROUND);
            let anvil = kit::station(
                &format!("anvil_{round}"),
                Allegiance::Neutral,
                Meters3::ZERO,
            );
            kit::spawn(world, &anvil);
        }
        if beat.every(ROUND) {
            volley(world, 200 + beat.count(ROUND), 3, 1_500.0);
        }
    })
    .act("ten at once", 60.0, |world, beat| {
        if beat.every(ROUND * 1.5) {
            let round = beat.count(ROUND * 1.5);
            kit::sweep(world);
            volley(world, 300 + round, 10, 1_000.0 + 1_500.0 * round as f32);
        }
    })
    .hold("the wreckage drifts", 40.0)
    .enter(|world| {
        let hulls = kit::count::<With<SpaceshipRootMarker>>(world);
        let wrecks = kit::count::<With<ShipWreckFragmentMarker>>(world);
        mark(
            world,
            format!("{hulls} hulls and {wrecks} wrecks drift off"),
        );
    })
    .hold("unloaded", 15.0)
    .enter(|world| world.trigger(UnloadScenario))
    .check("the unload left nothing", kit::nothing_left)
    .run()
}

/// `count` hulls from around the middle, all due there in [`LEAD`] seconds.
fn volley(world: &mut World, round: u32, count: u32, speed: f32) {
    for i in 0..count {
        // The two of a pair come from opposite ends of one line.
        let angle = round as f32 * 0.7 + i as f32 / count as f32 * std::f32::consts::TAU;
        let from = Vec3::new(angle.cos(), 0.15 * (i % 3) as f32, angle.sin()).normalize();
        let at = Meters3(from * (speed * LEAD).max(250.0));
        let design = RAMS[(round + i) as usize % RAMS.len()];
        let mut ram = kit::moving(
            kit::drifter(&format!("ram_{round}_{i}"), design, at),
            MetersPerSecond3(-from * speed),
        );
        ram.base.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, -from);
        kit::spawn(world, &ram);
    }
    mark(
        world,
        format!("round {round}: {count} hulls at {speed} m/s"),
    );
}
