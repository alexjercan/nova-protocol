//! drill_new_game_carousel: menu, New Game on a new seed, menu, without end.
//!
//! Each lap builds a galaxy, arms a world, streams 125 cells, then throws it
//! all away. The later laps leave at the worst moment: while the scenario is
//! still loading, with the interface open, at the shell, or in the second the
//! player's ship breaks up. What it is after is what a torn-down world leaves
//! behind: entities, generation jobs, UI trees, sounds and memory that grow by
//! one world a lap.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};
use nova_world::prelude::SectorRoot;

/// The first seed of the carousel; each lap takes the next.
const FIRST_SEED: u32 = 1_000;

fn main() -> AppExit {
    Drill::new("drill_new_game_carousel", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Laps>();
        })
        .act("the menu", 20.0, kit::watch_the_nodes)
        .act("laps with time to dock", 60.0, |world, beat| {
            lap(world, beat, 12.0, 8.0);
        })
        .act("leave while the world loads", 60.0, |world, beat| {
            // The leave comes later each lap: 0.1 s, 0.4 s, 0.7 s and so on.
            let late = 0.1 + 0.3 * (beat.count(4.0) % 6) as f32;
            lap(world, beat, 4.0, late);
        })
        .act("leave from an awkward screen", 80.0, |world, beat| {
            let at = beat.t % 10.0;
            if at > 5.0 && at < 7.0 && beat.every(0.5) {
                make_it_awkward(world, beat.count(10.0));
            }
            lap(world, beat, 10.0, 7.0);
        })
        .act("the New Game window and back", 40.0, |world, beat| {
            if beat.every(0.25) {
                walk_the_new_game_window(world, beat.count(0.25));
            }
            if beat.every(0.5) {
                kit::leave_for_the_menu(world);
            }
        })
        .act("back at the menu", 45.0, |world, beat| {
            if beat.every(0.5) {
                kit::press(world, "Cancel New Game Button");
                kit::leave_for_the_menu(world);
            }
        })
        .check("the carousel turned", |world| {
            let laps = world.resource::<Laps>().0;
            let read = format!("{laps} New Games started");
            kit::claim(laps >= 15, read)
        })
        .check("the menu is back", kit::the_menu_is_back)
        .check("no sector is left behind", |world| {
            let live = kit::count::<With<SectorRoot>>(world);
            let read = format!("{live} live sectors at the menu");
            kit::claim(live == 0, read)
        })
        .check("the UI is back to its size", kit::the_nodes_came_back)
        .run()
}

/// How many worlds the carousel has started.
#[derive(Resource, Default)]
struct Laps(u32);

/// One lap of `period` seconds: start when the menu is up, leave `stay`
/// seconds in.
fn lap(world: &mut World, beat: Beat, period: f32, stay: f32) {
    let at = beat.t % period;
    if at < stay {
        if kit::on_the_menu(world) {
            let lap = world.resource::<Laps>().0;
            let role = kit::ROLES[lap as usize % kit::ROLES.len()];
            kit::new_game(world, FIRST_SEED + lap, role, false);
            world.resource_mut::<Laps>().0 += 1;
            if lap.is_multiple_of(5) {
                mark(world, format!("lap {lap} as {role}"));
            }
        }
    } else if beat.every(0.2) {
        kit::leave_for_the_menu(world);
    }
}

/// Put the run in a state the leave has to take apart.
fn make_it_awkward(world: &mut World, lap: u32) {
    match lap % 5 {
        0 => kit::open_pane(world, InterfacePaneType::Map),
        1 => kit::show(world, PauseStates::Commands),
        2 => kit::undock(world),
        3 => kit::destroy_the_player(world),
        _ => {
            kit::open_pane(world, InterfacePaneType::Production);
            kit::destroy_the_player(world);
        }
    }
}

/// Press through New Game's two steps and out again, never Create.
fn walk_the_new_game_window(world: &mut World, n: u32) {
    match n % 8 {
        0 => kit::press(world, "New Game Button"),
        1..=3 => kit::press(world, "Randomize Seed Button"),
        4 => kit::press(world, "World Next Button"),
        5 => kit::press(world, "World Back Button"),
        6 => kit::press(world, "Cancel Role Step Button"),
        _ => kit::press(world, "Cancel New Game Button"),
    };
}
