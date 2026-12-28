//! drill_every_role: each of the six start roles started, undocked, flown and
//! fought in turn.
//!
//! The roles start at different stations, in different hulls, with different
//! drives, weapons and goals, and most drills only ever fly one of them. Here
//! all six run in one process, each a New Game on the last one's remains. What
//! it is after is a role whose hull or home is dearer than the rest, one that
//! cannot fight and must still survive being shot at, and what six worlds
//! leave behind.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::prelude::*;

/// The roles that were seen undocked and flying.
#[derive(Resource, Default)]
struct Flown(Vec<&'static str>);

fn main() -> AppExit {
    let mut drill = Drill::new("drill_every_role", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Flown>();
        })
        .act("the menu", 20.0, kit::watch_the_nodes);
    for role in kit::ROLES {
        drill = drill
            .act(
                format!("{role}: start and dock"),
                14.0,
                move |world, beat| {
                    if beat.every(0.5) && kit::on_the_menu(world) {
                        kit::new_game(world, DRILL_SEED, role, false);
                    }
                },
            )
            .act(format!("{role}: fly"), 13.0, move |world, beat| {
                note_the_flight(world, role);
                let t = beat.t % 6.0;
                kit::drive(world, "main_drive", t < 3.0);
                kit::drive(world, "roll_left", (2.0..4.0).contains(&t));
                kit::drive(world, "autopilot_stop", t > 4.5);
            })
            .enter(move |world| {
                kit::go_to_open_space(world);
                let sections = kit::section_ids(world).len();
                mark(world, format!("{role}: {sections} sections"));
            })
            .act(format!("{role}: fight"), 16.0, |world, beat| {
                if beat.every(4.0) {
                    kit::close_on_the_encounter(world, Meters(900.0));
                }
                if beat.every(2.0) {
                    kit::sh(world, "repair @player");
                }
                kit::shoot(world, beat.t % 3.0 < 2.0);
                kit::drive(world, "component_next", beat.frame % 30 < 2);
            })
            .enter(|world| {
                for held in ["main_drive", "roll_left", "autopilot_stop"] {
                    kit::release(world, held);
                }
                kit::sh(world, "cheats enable");
                kit::fire_encounter(world, "base/ambush");
            })
            .act(format!("{role}: leave"), 5.0, |world, beat| {
                if beat.every(0.25) {
                    kit::leave_for_the_menu(world);
                }
            })
            .enter(|world| {
                kit::hold_fire(world);
                kit::release(world, "component_next");
            });
    }
    drill
        .act("the menu again", 30.0, |world, beat| {
            if beat.every(0.5) {
                kit::leave_for_the_menu(world);
            }
        })
        .check("every role flew", |world| {
            let flown = &world.resource::<Flown>().0;
            let read = format!("undocked and flew: {flown:?}");
            kit::claim(flown.len() == kit::ROLES.len(), read)
        })
        .check("the menu is back", kit::the_menu_is_back)
        .check("the UI is back to its size", kit::the_nodes_came_back)
        .run()
}

/// Note `role` as flown once its hull is off the dock.
fn note_the_flight(world: &mut World, role: &'static str) {
    let flies = the_player(world).is_some_and(|player| world.get::<DockedShip>(player).is_none());
    let mut flown = world.resource_mut::<Flown>();
    if flies && !flown.0.contains(&role) {
        flown.0.push(role);
    }
}
