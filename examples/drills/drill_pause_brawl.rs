//! drill_pause_brawl: a fight that is stopped and started all the time.
//!
//! Twelve crews and the player fight while the game is paused and let go again:
//! twice a second, then eight times, then on every frame. Then the interface is
//! opened and closed over the fight and its tabs are turned, and then every
//! overlay follows the last one with no flight between them. Each change builds
//! or drops a whole screen of UI and stops or starts both clocks. It is after
//! the cost of that rebuild, a freeze that is never let go, and input that is
//! still held on the far side.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_pause_brawl";
const FIGHT: kit::Brawl = kit::Brawl {
    player: "base/patrol_picket",
    hulls: &["base/raider", "base/interceptor", "base/patrol_picket"],
    crew: 12,
};

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("the player alone", 15.0)
        .act("the fight, never paused", 40.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
        })
        .act("paused at two hertz", 40.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
            flip(world, beat, 0.25, PauseStates::Paused);
        })
        .act("paused at eight hertz", 40.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
            flip(world, beat, 0.0625, PauseStates::Paused);
        })
        .act("paused every other frame", 35.0, |world, beat| {
            FIGHT.run(world, beat, Meters3::ZERO);
            set_pause(
                world,
                if beat.frame % 2 == 0 {
                    PauseStates::Paused
                } else {
                    PauseStates::Unpaused
                },
            );
        })
        .act("the interface over the fight", 45.0, |world, beat| {
            if beat.frame == 1 {
                set_pause(world, PauseStates::Unpaused);
            }
            FIGHT.run(world, beat, Meters3::ZERO);
            // Pressed for a tenth of a second, once a second.
            kit::drive(world, "interface_toggle", beat.t % 1.0 < 0.1);
            kit::drive(world, "interface_next_tab", beat.t % 0.2 < 0.1);
        })
        .act("one overlay after another", 40.0, |world, beat| {
            if beat.frame == 1 {
                kit::release(world, "interface_toggle");
                kit::release(world, "interface_next_tab");
            }
            FIGHT.run(world, beat, Meters3::ZERO);
            if beat.every(0.3) {
                let overlay = match beat.count(0.3) % 4 {
                    0 => PauseStates::Paused,
                    1 => PauseStates::Interface,
                    2 => PauseStates::Commands,
                    _ => PauseStates::Unpaused,
                };
                set_pause(world, overlay);
            }
        })
        .hold("the fight is over", 35.0)
        .enter(|world| {
            set_pause(world, PauseStates::Unpaused);
            kit::hold_fire(world);
            let crews = kit::all::<With<AISpaceshipMarker>>(world);
            mark(world, format!("{} crews leave", crews.len()));
            for ship in crews {
                world.despawn(ship);
            }
        })
        .check("the clocks run again", |world| {
            let state = *world.resource::<State<PauseStates>>().get();
            let stopped = world.resource::<Time<Virtual>>().is_paused();
            let read = format!("{state:?}, the virtual clock stopped: {stopped}");
            kit::claim(state == PauseStates::Unpaused && !stopped, read)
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

fn set_pause(world: &mut World, state: PauseStates) {
    world.resource_mut::<NextState<PauseStates>>().set(state);
}

/// Change between flight and `overlay` every `half` seconds.
fn flip(world: &mut World, beat: drill::Beat, half: f32, overlay: PauseStates) {
    if beat.every(half) {
        let state = if beat.count(half).is_multiple_of(2) {
            overlay
        } else {
            PauseStates::Unpaused
        };
        set_pause(world, state);
    }
}
