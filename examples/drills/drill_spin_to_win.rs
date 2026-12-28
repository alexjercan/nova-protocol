//! drill_spin_to_win: the player's hull turned faster than it can be drawn.
//!
//! The player spins at rising rates, up to several full turns in one fixed
//! step, with every gun on the trigger and the look rig swept the other way.
//! Rocks and hostile hulls stand in the way of the fire. It is after turret
//! solutions, muzzle positions, sweeps and the chase camera when the frame of
//! reference they all hang on is noise, and after a rotation that stops being
//! a unit.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill};
use nova_protocol::{
    nova_debug::harness::{pose_camera, set_look_rotation},
    prelude::*,
};

const NAME: &str = "drill_spin_to_win";
const HULL: &str = "base/patrol_picket";
const ROCKS: u32 = 10;
const RIVALS: u32 = 4;

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("at rest", 15.0)
        .act("a slow roll, guns up", 40.0, |world, beat| {
            if beat.frame == 1 {
                kit::sh(world, "cheats enable");
                kit::sh(world, "ammo player infinite on");
            }
            spin(world, Vec3::Z * 3.0);
            kit::shoot(world, beat.t > 2.0);
        })
        .act("a tumble on all axes", 50.0, |world, beat| {
            let axis = Vec3::new(beat.t.sin(), (beat.t * 1.3).cos(), (beat.t * 0.7).sin());
            spin(world, axis.normalize_or(Vec3::X) * 30.0);
            kit::shoot(world, true);
            sweep_the_look(world, beat.t * 4.0);
        })
        .act("faster than the fixed step", 50.0, |world, beat| {
            // A turn a step is 402 rad/s at 64 steps a second.
            spin(
                world,
                Vec3::new(0.3, 1.0, 0.2).normalize() * (100.0 + 30.0 * beat.t),
            );
            kit::shoot(world, true);
            sweep_the_look(world, -beat.t * 9.0);
        })
        .act("the spin flips every frame", 50.0, |world, beat| {
            let way = if beat.frame % 2 == 0 { 1.0 } else { -1.0 };
            spin(world, kit::dice_direction(beat.frame) * 400.0 * way);
            kit::shoot(world, beat.frame % 3 != 0);
            sweep_the_look(world, kit::dice(beat.frame, 5) * 6.0);
            if beat.every(1.0) {
                let n = beat.count(1.0);
                let at = kit::dice_direction(n) * 200.0;
                pose_camera(world, Meters3(at), Meters3::ZERO);
            }
        })
        .act("a hostile crew joins", 45.0, |world, beat| {
            if beat.frame == 1 {
                mark(world, "four hostile crews close in");
                for i in 0..RIVALS {
                    let rival = kit::ai_ship(
                        &format!("rival_{i}"),
                        "base/interceptor",
                        Allegiance::Enemy,
                        kit::shell_point(i, RIVALS, Meters(700.0)),
                    );
                    kit::spawn(world, &rival);
                }
            }
            spin(world, Vec3::Y * 60.0);
            kit::shoot(world, true);
            sweep_the_look(world, beat.t * 2.0);
        })
        .act("the hull is stopped", 35.0, |world, beat| {
            if beat.frame == 1 {
                for rival in kit::hulls_named(world, "rival_") {
                    world.despawn(rival);
                }
                spin(world, Vec3::ZERO);
                kit::hold_fire(world);
            }
        })
        .check("every rotation is a unit", |world| {
            let worst = world
                .query::<&Rotation>()
                .iter(world)
                .map(|turn| (turn.0.length() - 1.0).abs())
                .fold(0.0, f32::max);
            let read = format!("the worst rotation is {worst:.6} off a unit");
            kit::claim(worst < 1.0e-2, read)
        })
        .check("the guns fell silent", kit::no_round_flies)
        .hold("unloaded", 20.0)
        .enter(|world| {
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![kit::armed_player(world, "player", HULL, Meters3::ZERO)];
    objects.extend((0..ROCKS).map(|i| {
        kit::rock(
            world,
            &format!("rock_{i}"),
            kit::shell_point(i, ROCKS, Meters(600.0)),
            Meters(12.0),
            MetersPerSecond3::ZERO,
        )
    }));
    kit::void_scene(world, NAME, objects)
}

/// Turn the player at `rate` radians a second, held on its mark.
fn spin(world: &mut World, rate: Vec3) {
    let Some(player) = the_player(world) else {
        return;
    };
    world.entity_mut(player).insert((
        Position(Vec3::ZERO),
        LinearVelocity::ZERO,
        AngularVelocity(rate),
    ));
}

fn sweep_the_look(world: &mut World, angle: f32) {
    set_look_rotation(
        world,
        Quat::from_rotation_y(angle) * Quat::from_rotation_x((angle * 0.6).sin()),
    );
}
