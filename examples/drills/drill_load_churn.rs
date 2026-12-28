//! drill_load_churn: one world saved, left and loaded again and again.
//!
//! Every lap writes the world, tears it down to the menu, reads it back from
//! disk and rebuilds it, with more sectors behind it than the lap before.
//! Then Load last save, which rebuilds in place without the menu between, and
//! a leave in the second the world comes up. What it is after is drift: a
//! world that comes back a little bigger each time, a lock that is not let go,
//! and load time that grows with the visits.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;
use nova_world::prelude::WorldConfig;

/// The start role of the saved world.
const ROLE: &str = "base/bounty_hunter";

/// The world under test, and how often it was opened.
#[derive(Resource, Default)]
struct Churn {
    name: Option<String>,
    loads: u32,
}

fn main() -> AppExit {
    Drill::new("drill_load_churn", Boot::saved_world())
        .setup(|app| {
            app.init_resource::<Churn>();
        })
        .act("docked", 20.0, |world, beat| {
            if beat.frame == 1 {
                let name = world
                    .get_resource::<WorldSaveSession>()
                    .map(|session| session.name().to_string());
                world.resource_mut::<Churn>().name = name;
            }
        })
        .act("give the save something to hold", 40.0, |world, beat| {
            if beat.every(4.0) && world.contains_resource::<WorldConfig<NovaLayeredWorld>>() {
                kit::aim_at_the_next_sector(world, Meters(200.0), MetersPerSecond(400.0));
            }
        })
        .enter(kit::undock)
        .act("leave and load", 100.0, |world, beat| {
            lap(world, beat, 16.0, 9.0);
        })
        .act("load the last save in place", 50.0, |world, beat| {
            if beat.every(1.0) && beat.t % 7.0 > 5.0 {
                retry_from_the_pause_menu(world);
            }
        })
        .act("leave as soon as it loads", 60.0, |world, beat| {
            lap(world, beat, 10.0, 4.0);
        })
        .act("die, then load the last save", 40.0, |world, beat| {
            if beat.every(12.0) {
                kit::destroy_the_player(world);
            }
            if beat.every(1.0) {
                come_back(world);
            }
        })
        .act("fly on", 40.0, |world, beat| {
            if beat.every(1.0) {
                kit::show(world, PauseStates::Unpaused);
                come_back(world);
            }
        })
        .check("the world was loaded many times", |world| {
            let loads = world.resource::<Churn>().loads;
            let read = format!("{loads} loads from the menu");
            kit::claim(loads >= 6, read)
        })
        .check("it is still the same world", |world| {
            let open = world
                .get_resource::<WorldSaveSession>()
                .map(|session| session.name().to_string());
            let read = format!("{open:?} is open");
            kit::claim(
                open.is_some() && open == world.resource::<Churn>().name,
                read,
            )
        })
        .check("one window of sectors stands", kit::one_window_stands)
        .check("one player ship flies", kit::one_player_flies)
        .run()
}

/// One lap of `period` seconds: load from the menu, leave `stay` seconds in.
fn lap(world: &mut World, beat: Beat, period: f32, stay: f32) {
    if !beat.every(0.5) {
        return;
    }
    if kit::on_the_menu(world) {
        load_the_world(world);
    } else if beat.t % period > stay {
        kit::leave_for_the_menu(world);
    }
}

/// Ask the menu for the drill's world. A refusal is the menu still busy with
/// the last ask; the next beat asks again.
fn load_the_world(world: &mut World) {
    let Some(name) = world.resource::<Churn>().name.clone() else {
        return;
    };
    match run_world_load(world, &name) {
        Ok(_) => {
            world.resource_mut::<Churn>().loads += 1;
            let loads = world.resource::<Churn>().loads;
            mark(world, format!("load {loads}"));
        }
        Err(refusal) => debug!("drill: the load was refused: {refusal:?}"),
    }
}

/// Load last save, by the pause menu's Retry.
fn retry_from_the_pause_menu(world: &mut World) {
    if !kit::press(world, "Pause Retry Button") {
        kit::show(world, PauseStates::Paused);
    }
}

/// Get the drill's own world back, wherever the run stands.
fn come_back(world: &mut World) {
    if kit::on_the_menu(world) && world.resource::<Churn>().name.is_some() {
        load_the_world(world);
    } else {
        kit::get_back_in_flight(world, ROLE, true);
    }
}
