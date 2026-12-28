//! drill_far_lands: a fight carried out to where the numbers run out.
//!
//! The player, two crews and some rocks fight at the origin, and then the same
//! fight is moved out to 1e4, 1e5, 1e6, 1e7 and 1e8 meters and back home. A
//! position is an f32 in units of 10 m, so at 1e8 m two neighbouring positions
//! are a whole unit apart: colliders jitter, a round's sweep rounds to nothing
//! and a camera cannot stand still. The game never sends a player there. It is
//! after a panic, a NaN or a solver that never settles, and after whether home
//! is still in order when the fight comes back.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{LinearVelocity, Position, RigidBody};
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_far_lands";
const FIGHT: kit::Brawl = kit::Brawl {
    player: "base/interceptor",
    hulls: &["base/interceptor"],
    crew: 8,
};
const ROCKS: u32 = 8;
/// Seconds the fight stays at each place.
const STAY: f32 = 40.0;

/// Where the fight stands now.
#[derive(Resource, Default)]
struct Frontier(Meters3);

fn main() -> AppExit {
    let mut drill = Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Frontier>();
        })
        .hold("the player alone at home", 15.0)
        .act("the fight at home", STAY, fight);
    for (name, distance) in [
        ("ten kilometers out", 1.0e4),
        ("a hundred kilometers out", 1.0e5),
        ("a thousand kilometers out", 1.0e6),
        ("ten thousand kilometers out", 1.0e7),
        ("a hundred thousand kilometers out", 1.0e8),
    ] {
        drill = drill
            .act(name, STAY, fight)
            .enter(move |world| carry(world, distance));
    }
    drill
        .act("home again", 35.0, fight)
        .enter(|world| carry(world, 0.0))
        .check("the player is home", |world| {
            let Some(at) = kit::player_at(world) else {
                return Ok("the player is between two hulls".to_string());
            };
            let read = format!("{:.0} m from the origin", at.get().length());
            kit::claim(at.get().length() < 1.0e5, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| {
            kit::hold_fire(world);
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![kit::armed_player(
        world,
        "player_0",
        FIGHT.player,
        Meters3::ZERO,
    )];
    objects.extend((0..ROCKS).map(|i| {
        kit::rock(
            world,
            &format!("rock_{i}"),
            kit::shell_point(i, ROCKS, Meters(900.0)),
            Meters(12.0),
            MetersPerSecond3::ZERO,
        )
    }));
    kit::void_scene(world, NAME, objects)
}

/// Move every body so that the fight stands `distance` out along a slanted
/// axis: no coordinate stays small.
fn carry(world: &mut World, distance: f32) {
    let to = Meters3(Vec3::new(1.0, 0.3, -0.8).normalize() * distance);
    let step = {
        let mut frontier = world.resource_mut::<Frontier>();
        let step = to - frontier.0;
        frontier.0 = to;
        step.to_engine()
    };
    let mut bodies = world.query_filtered::<&mut Position, (With<RigidBody>, Without<ChildOf>)>();
    let mut moved = 0;
    for mut at in bodies.iter_mut(world) {
        at.0 += step;
        moved += 1;
    }
    mark(world, format!("{moved} bodies carried to {distance:e} m"));
}

/// One frame of the fight, wherever it stands.
fn fight(world: &mut World, beat: drill::Beat) {
    let middle = world.resource::<Frontier>().0;
    FIGHT.run(world, beat, middle);
    if beat.every(12.0) {
        let fastest = world
            .query_filtered::<&LinearVelocity, With<SpaceshipRootMarker>>()
            .iter(world)
            .map(|velocity| MetersPerSecond3::from_engine(velocity.0).get().length())
            .fold(0.0, f32::max);
        mark(world, format!("the fastest hull does {fastest:.0} m/s"));
    }
}
