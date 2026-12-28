//! drill_interface_tabs: the TAB interface opened, cycled and closed at speed.
//!
//! Each pane builds its rows, icons and picture when it shows and throws them
//! away when it does not. Cycling ten panes ten times a second is ten full
//! builds a second, some of them of a pane that was never seen. Docked, the
//! panes hold two ships, a market and a job board; in flight they hold less
//! but the world runs between two opens. What it is after is the cost of each
//! pane's first frame and rows that outlive their pane.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// Every pane, in tab order.
const PANES: [InterfacePaneType; 10] = [
    InterfacePaneType::Map,
    InterfacePaneType::Hull,
    InterfacePaneType::Inventory,
    InterfacePaneType::Jobs,
    InterfacePaneType::Ships,
    InterfacePaneType::Stations,
    InterfacePaneType::Production,
    InterfacePaneType::Research,
    InterfacePaneType::Factions,
    InterfacePaneType::Comms,
];

fn main() -> AppExit {
    Drill::new(
        "drill_interface_tabs",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/transport",
            save: false,
        },
    )
    .act("docked, interface closed", 20.0, kit::watch_the_nodes)
    .act("read each pane", 45.0, |world, beat| {
        cycle(world, beat, 5.0);
    })
    .act("cycle the panes, ten a second", 40.0, |world, beat| {
        cycle(world, beat, 0.1);
    })
    .act("open and close, eight a second", 40.0, |world, beat| {
        open_and_close(world, beat, 0.125);
    })
    .act("the player's own keys, every frame", 40.0, |world, beat| {
        kit::tap(world, "interface_next_tab", beat);
        if beat.every(3.0) {
            kit::hold(world, "interface_toggle");
        } else {
            kit::release(world, "interface_toggle");
        }
    })
    .act("cycle the panes in flight", 40.0, |world, beat| {
        kit::drive(world, "main_drive", beat.t % 4.0 < 1.0);
        if beat.t % 2.0 < 1.0 {
            cycle(world, beat, 0.1);
        } else {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        kit::release(world, "interface_next_tab");
        kit::release(world, "interface_toggle");
        kit::show(world, PauseStates::Unpaused);
        kit::go_to_open_space(world);
        mark(world, "undocked");
    })
    .act("open and close in a fight", 45.0, |world, beat| {
        if beat.every(20.0) {
            kit::fire_encounter(world, "base/ambush");
        }
        if beat.every(2.0) {
            kit::sh(world, "repair @player");
        }
        kit::shoot(world, beat.t % 2.0 < 1.0);
        open_and_close(world, beat, 0.4);
    })
    .enter(|world| {
        kit::release(world, "main_drive");
        kit::sh(world, "cheats enable");
    })
    .act("docked again, interface closed", 40.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
            kit::dock_at_the_nearest_station(world);
        }
    })
    .enter(kit::hold_fire)
    .check("the interface is closed", |world| {
        let pause = *world.resource::<State<PauseStates>>().get();
        let read = format!("{pause:?}");
        kit::claim(pause == PauseStates::Unpaused, read)
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Show the next pane every `period` seconds.
fn cycle(world: &mut World, beat: Beat, period: f32) {
    if beat.every(period) {
        let pane = PANES[beat.count(period) as usize % PANES.len()];
        kit::open_pane(world, pane);
    }
}

/// Open the interface on the next pane, then close it, every `period` seconds.
fn open_and_close(world: &mut World, beat: Beat, period: f32) {
    if !beat.every(period) {
        return;
    }
    let n = beat.count(period);
    if n.is_multiple_of(2) {
        kit::open_pane(world, PANES[(n / 2) as usize % PANES.len()]);
    } else {
        kit::show(world, PauseStates::Unpaused);
    }
}
