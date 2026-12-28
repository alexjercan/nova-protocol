//! drill_engine_roar: every engine in the scene at full burn.
//!
//! Twenty-four hulls are held on their marks while their engines burn: a wave
//! of throttle first, then all at full, then on and off again on every frame.
//! The player's main drive is pressed and let go on alternate frames beside
//! them. No hull goes anywhere, so what is measured is plumes, particles,
//! engine light, engine loops and the thrust solve, and not a chase.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position};
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_engine_roar";
const FLEET: u32 = 24;
const DESIGNS: [&str; 4] = [
    "base/line_warship",
    "base/salvage_hauler",
    "base/light_freighter",
    "base/interceptor",
];

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("every engine cold", 20.0)
        .enter(|world| {
            // From behind: the plumes face the camera.
            pose_camera(world, Meters3::new(300.0, 500.0, 1_700.0), Meters3::ZERO);
        })
        .check("the fleet is whole", |world| {
            let hulls = kit::count::<With<SpaceshipRootMarker>>(world);
            let read = format!("{hulls} hulls of {}", FLEET + 1);
            kit::claim(hulls == FLEET as usize + 1, read)
        })
        .act("the player burns alone", 30.0, |world, _| {
            kit::hold(world, "main_drive");
            stay_put(world);
        })
        .act("a wave of throttle", 50.0, |world, beat| {
            kit::release(world, "main_drive");
            throttle(world, |n| (beat.t * 2.0 + n as f32 * 0.4).sin() * 0.5 + 0.5);
            stay_put(world);
        })
        .act("every engine at full", 60.0, |world, beat| {
            if beat.frame == 1 {
                let engines = kit::count::<With<ThrusterSectionMarker>>(world);
                mark(world, format!("{engines} engines at full burn"));
            }
            kit::hold(world, "main_drive");
            throttle(world, |_| 1.0);
            stay_put(world);
        })
        .act("on and off every frame", 50.0, |world, beat| {
            let on = beat.frame % 2 == 0;
            kit::drive(world, "main_drive", on);
            throttle(world, |n| if (n % 2 == 0) == on { 1.0 } else { 0.0 });
            stay_put(world);
        })
        .act("let go at full burn", 25.0, |world, beat| {
            if beat.frame == 1 {
                pose_camera(world, Meters3::new(0.0, 1_200.0, 3_500.0), Meters3::ZERO);
            }
            kit::hold(world, "main_drive");
            throttle(world, |_| 1.0);
        })
        .act("every engine cut", 50.0, |world, _| {
            kit::release(world, "main_drive");
            throttle(world, |_| 0.0);
        })
        .check("no engine burns", |world| {
            let lit = world
                .query::<&ThrusterSectionInput>()
                .iter(world)
                .filter(|input| input.0 > 0.0)
                .count();
            let read = format!("{lit} engines with throttle on");
            kit::claim(lit == 0, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

/// Where berth `i` of the fleet stands.
fn berth(i: u32) -> Meters3 {
    Meters3::new(
        ((i % 6) as f32 - 2.5) * 300.0,
        ((i / 6 % 2) as f32 - 0.5) * 320.0,
        ((i / 12) as f32 - 0.5) * 600.0,
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<_> = (0..FLEET)
        .map(|i| {
            kit::drifter(
                &format!("roar_{i:02}"),
                DESIGNS[i as usize % DESIGNS.len()],
                berth(i),
            )
        })
        .collect();
    objects.push(kit::player_ship(
        "player",
        "base/light_freighter",
        Meters3::new(0.0, 0.0, 900.0),
    ));
    kit::void_scene(world, NAME, objects)
}

/// Write each crewless hull's throttle, by its place in the fleet.
fn throttle(world: &mut World, level: impl Fn(u32) -> f32) {
    let fleet = kit::hulls_named(world, "roar_");
    let mut engines = world
        .query_filtered::<(&ChildOf, &mut ThrusterSectionInput), With<ThrusterSectionMarker>>();
    for (parent, mut input) in engines.iter_mut(world) {
        if let Some(n) = fleet.iter().position(|hull| *hull == parent.parent()) {
            input.0 = level(n as u32);
        }
    }
}

/// Put every hull back on its mark, at rest.
fn stay_put(world: &mut World) {
    let mut hulls = world.query_filtered::<(
        &EntityId,
        &mut Position,
        &mut LinearVelocity,
        &mut AngularVelocity,
    ), With<SpaceshipRootMarker>>();
    for (id, mut at, mut velocity, mut spin) in hulls.iter_mut(world) {
        let mark = match id.0.strip_prefix("roar_") {
            Some(n) => berth(n.parse().expect("drill: a fleet id ends in its berth")),
            None => Meters3::new(0.0, 0.0, 900.0),
        };
        at.0 = mark.to_engine();
        velocity.0 = Vec3::ZERO;
        spin.0 = Vec3::ZERO;
    }
}
