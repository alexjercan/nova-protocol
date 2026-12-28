//! drill_time_warp: a fight whose clock is bent.
//!
//! Game time runs at half speed, stands still, crawls, and runs at up to eight
//! times real time while six crews fight. Then whole frames are lost: the main
//! thread sleeps for 100 to 400 ms, alone and then at high speed. A late frame
//! owes the fixed schedule many steps at once, and those steps make the next
//! frame late. The drill is after that catch-up: whether the game gets out of
//! it, and what breaks when sixty steps run between two frames.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::{thread::sleep, time::Duration};

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_time_warp";
const FIGHT: kit::Brawl = kit::Brawl {
    player: "base/patrol_picket",
    hulls: &["base/raider", "base/interceptor"],
    // Few hulls: at eight times speed each one costs eight.
    crew: 6,
};

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("the player alone, real time", 15.0)
        .act("the fight, real time", 35.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
        })
        .act("from half speed to a stop", 40.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
            // A slow wave between 0 and 0.5.
            warp(world, ((beat.t * 0.6).cos() * 0.35 + 0.2).clamp(0.0, 0.5));
        })
        .act("up to eight times", 60.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
            if beat.every(10.0) {
                let speed = [1.0, 2.0, 3.0, 4.0, 6.0, 8.0];
                let speed = speed[beat.count(10.0) as usize % speed.len()];
                warp(world, speed);
                mark(world, format!("game time at {speed} times"));
            }
        })
        .act("a new speed every frame", 35.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
            warp(world, kit::dice(beat.frame, 1) * 4.0);
        })
        .act("lost frames at real time", 45.0, |world, beat| {
            if beat.frame == 1 {
                warp(world, 1.0);
            }
            FIGHT.run(world, beat, Meters3::ZERO);
            if beat.every(2.0) {
                hitch(beat.count(2.0));
            }
        })
        .act("lost frames at four times", 35.0, |world, beat| {
            if beat.frame == 1 {
                warp(world, 4.0);
            }
            FIGHT.run(world, beat, Meters3::ZERO);
            if beat.every(3.0) {
                hitch(beat.count(3.0));
            }
        })
        .hold("real time again", 30.0)
        .enter(|world| {
            warp(world, 1.0);
            kit::hold_fire(world);
            for ship in kit::all::<With<AISpaceshipMarker>>(world) {
                world.despawn(ship);
            }
        })
        .check("the fixed clock caught up", |world| {
            let fixed = world.resource::<Time<Fixed>>();
            let owed = fixed.overstep();
            let step = fixed.timestep();
            let read = format!("{owed:?} owed at a step of {step:?}");
            kit::claim(owed <= step, read)
        })
        .check("the rounds ran out", kit::no_round_flies)
        .hold("unloaded", 15.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let player = kit::armed_player(world, "player_0", FIGHT.player, Meters3::ZERO);
    kit::void_scene(world, NAME, vec![player])
}

fn warp(world: &mut World, speed: f32) {
    world
        .resource_mut::<Time<Virtual>>()
        .set_relative_speed(speed);
}

/// Hold the main thread for 100 to 400 ms.
fn hitch(n: u32) {
    sleep(Duration::from_millis(100 + u64::from(n % 4) * 100));
}
