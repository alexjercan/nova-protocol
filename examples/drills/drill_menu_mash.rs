//! drill_menu_mash: every main menu screen opened, closed and clicked fast.
//!
//! The menu is drawn over a live fight, and most screens build their rows when
//! they open. Mashing them asks for a full rebuild many times a second while
//! the backdrop still runs, and presses buttons on screens that are half
//! closed. What it is after is the cost of one screen's build, trees that are
//! not despawned, and two screens open at once.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::{
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{Activate, Button},
};
use drill::{kit, mark, Boot, Drill};

/// Each screen's way in and way out.
const SCREENS: [(&str, &str); 7] = [
    ("New Game Button", "Cancel New Game Button"),
    ("Load Button", "Load Back Button"),
    ("Lessons Button", "Training Back Button"),
    ("Scenarios Button", "Scenarios Back Button"),
    ("Achievements Button", "Achievements Back Button"),
    ("Mods Button", "Mods Back Button"),
    ("Settings Button", "Settings Back Button"),
];

/// Words of the buttons a masher must not press: the ones that quit, reach the
/// network, change the installed mods, or start a run.
const FORBIDDEN: [&str; 9] = [
    "Exit",
    "Online",
    "Portal",
    "Mod ",
    "Toggle",
    "Create World",
    "Continue",
    "Load World",
    "Sandbox",
];

fn main() -> AppExit {
    Drill::new("drill_menu_mash", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Pressed>();
        })
        .act("the menu at rest", 25.0, kit::watch_the_nodes)
        .act("each screen, one at a time", 50.0, |world, beat| {
            if beat.every(0.8) {
                let n = beat.count(0.8);
                let (open, close) = SCREENS[(n / 2) as usize % SCREENS.len()];
                kit::press(world, if n % 2 == 0 { open } else { close });
            }
        })
        .act("open and close, ten a second", 50.0, |world, beat| {
            if beat.every(0.1) {
                let n = beat.count(0.1);
                let (open, close) = SCREENS[(n / 6) as usize % SCREENS.len()];
                kit::press(world, if n % 2 == 0 { open } else { close });
            }
        })
        .act(
            "open the next before the last closed",
            40.0,
            |world, beat| {
                if beat.every(0.05) {
                    let n = beat.count(0.05) as usize;
                    kit::press(world, SCREENS[n % SCREENS.len()].0);
                    kit::press(world, SCREENS[(n + 3) % SCREENS.len()].1);
                }
            },
        )
        .act("mash what is on screen", 50.0, |world, beat| {
            if beat.every(0.1) {
                mash(world, beat.count(0.1), 1);
            }
        })
        .act("mash it every frame", 50.0, |world, beat| {
            mash(world, beat.frame, 4);
        })
        .act("the menu at rest again", 40.0, |world, beat| {
            if beat.every(0.5) && beat.t < 25.0 {
                kit::leave_for_the_menu(world);
                for (_, close) in SCREENS {
                    kit::press(world, close);
                }
            }
        })
        .enter(|world| {
            let pressed = world.resource::<Pressed>().0;
            mark(world, format!("{pressed} buttons mashed"));
        })
        .check("the menu is back", kit::the_menu_is_back)
        .check("the UI is back to its size", kit::the_nodes_came_back)
        .run()
}

/// How many buttons the mash pressed.
#[derive(Resource, Default)]
struct Pressed(u32);

/// Press `count` of the buttons that show, by dice. A lesson or a scenario the
/// mash started is left at once.
fn mash(world: &mut World, n: u32, count: u32) {
    if !kit::on_the_menu(world) {
        kit::leave_for_the_menu(world);
        return;
    }
    let mut shown: Vec<(String, Entity)> = world
        .query_filtered::<(Entity, &Name, &InheritedVisibility), (
            With<Button>,
            Without<InteractionDisabled>,
        )>()
        .iter(world)
        .filter(|(_, name, seen)| {
            seen.get() && !FORBIDDEN.iter().any(|word| name.as_str().contains(word))
        })
        .map(|(entity, name, _)| (name.as_str().to_string(), entity))
        .collect();
    shown.sort();
    for lane in 0..count {
        let Some((name, entity)) = kit::pick(&shown, n, lane).cloned() else {
            return;
        };
        // An earlier press of this frame may have closed the screen.
        if world.get_entity(entity).is_ok() {
            debug!("drill: mash {name}");
            world.trigger(Activate { entity });
            world.resource_mut::<Pressed>().0 += 1;
        }
    }
}
