//! drill_save_hammer: a saved world asked to save without pause.
//!
//! One save copies the whole world on the main thread in one frame, then
//! writes it on a task. The copy holds every sector ever visited, so it costs
//! more the further the player has been. The drill asks for the next save as
//! soon as the last one lands: docked, with sectors behind it, in a fight, and
//! with the interface open. What it is after is the frame the copy lands on,
//! and a save asked for while a body, a dock or a round is mid-change.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};
use nova_world::prelude::WorldConfig;

/// The start role of the saved world.
const ROLE: &str = "base/bounty_hunter";
/// Fewer saves than this and the hammer never swung: one every six seconds of
/// the acts that ask.
const LEAST_SAVES: u32 = 40;

/// How many saves the drill asked for and how many landed.
#[derive(Resource, Default)]
struct Hammer {
    asked: u32,
    landed: u32,
    failed: u32,
}

fn main() -> AppExit {
    Drill::new("drill_save_hammer", Boot::saved_world())
        .setup(|app| {
            app.init_resource::<Hammer>();
        })
        .hold("docked", 20.0)
        .act("save while docked", 40.0, |world, _| ask_for_a_save(world))
        .act("save across twenty five sectors", 75.0, |world, beat| {
            if beat.every(3.0) && world.contains_resource::<WorldConfig<NovaLayeredWorld>>() {
                kit::aim_at_the_next_sector(world, Meters(200.0), MetersPerSecond(400.0));
            }
            ask_for_a_save(world);
        })
        .enter(|world| {
            report(world, "docked");
            kit::undock(world);
        })
        .act("save in a fight", 55.0, |world, beat| {
            if beat.every(20.0) {
                kit::fire_encounter(world, "base/ambush");
            }
            if beat.every(2.0) {
                kit::sh(world, "repair @player");
            }
            kit::shoot(world, beat.t % 2.0 < 1.2);
            ask_for_a_save(world);
        })
        .enter(|world| {
            report(world, "after the haul");
            kit::sh(world, "cheats enable");
            kit::go_to_open_space(world);
        })
        .act("save while docking and undocking", 40.0, |world, beat| {
            if beat.every(4.0) {
                if beat.count(4.0) % 2 == 0 {
                    kit::dock_at_the_nearest_station(world);
                } else {
                    kit::undock(world);
                }
            }
            ask_for_a_save(world);
        })
        .enter(|world| {
            kit::hold_fire(world);
            report(world, "after the fight");
        })
        .act("save behind the screens", 40.0, |world, beat| {
            if beat.every(1.0) {
                match beat.count(1.0) % 4 {
                    0 => kit::open_pane(world, InterfacePaneType::Inventory),
                    1 => kit::show(world, PauseStates::Unpaused),
                    2 => kit::show(world, PauseStates::Paused),
                    _ => kit::show(world, PauseStates::Unpaused),
                }
            }
            ask_for_a_save(world);
        })
        .act("one last save", 40.0, |world, beat| {
            if beat.every(1.0) {
                kit::show(world, PauseStates::Unpaused);
                kit::get_back_in_flight(world, ROLE, true);
            }
            if beat.every(25.0) {
                ask_for_a_save(world);
            }
        })
        .enter(|world| report(world, "at the end"))
        .check("the saves landed", |world| {
            let hammer = world.resource::<Hammer>();
            let read = format!(
                "{} asked, {} landed, {} failed",
                hammer.asked, hammer.landed, hammer.failed
            );
            kit::claim(hammer.landed >= LEAST_SAVES, read)
        })
        .check("the last save is on disk", |world| {
            let Some(session) = world.get_resource::<WorldSaveSession>() else {
                return Err("no save session".into());
            };
            let read = format!("{:?}", session.status());
            if matches!(session.status(), WorldSaveStatus::Saved { .. }) {
                Ok(read)
            } else {
                Err(read)
            }
        })
        .check("one window of sectors stands", kit::one_window_stands)
        .run()
}

/// Ask for a save as soon as the last one is done. The leave save is the one
/// save a caller can ask for by hand; without the menu's own leave behind it,
/// nothing leaves.
fn ask_for_a_save(world: &mut World) {
    let Some(mut session) = world.get_resource_mut::<WorldSaveSession>() else {
        return;
    };
    if session.is_spent() {
        return;
    }
    let (landed, failed) = match session.leave_save() {
        None => (0, 0),
        Some(LeaveSaveType::Saving) => return,
        Some(LeaveSaveType::Saved { .. }) => (1, 0),
        Some(LeaveSaveType::Failed(_)) => (0, 1),
    };
    let asked = u32::from(session.request_leave().is_ok());
    let mut hammer = world.resource_mut::<Hammer>();
    hammer.asked += asked;
    hammer.landed += landed;
    hammer.failed += failed;
}

fn report(world: &mut World, when: &str) {
    let hammer = world.resource::<Hammer>();
    let read = format!("{when}: {} saves landed", hammer.landed);
    mark(world, read);
}
