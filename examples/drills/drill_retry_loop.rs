//! drill_retry_loop: the player destroyed and restarted, over and over.
//!
//! A death ends the run, shows the outcome and spends the save session; a
//! retry tears the world down and builds it again in one go. The drill dies in
//! several ways and at bad moments: docked, with the interface open, in the
//! second a world comes up, and twice in one frame. Then it retries a run that
//! was never lost. What it is after is a restart that keeps part of the last
//! run, a pause nobody releases, and an outcome with no button that works.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The start role of the saved world.
const ROLE: &str = "base/pirate";
/// The shipped scenario the unsaved retries run in.
const SCENE: &str = "base/practice_fire";

/// How many deaths the drill dealt and how many runs came back.
#[derive(Resource, Default)]
struct Lives {
    deaths: u32,
    returns: u32,
    alive: bool,
}

fn main() -> AppExit {
    Drill::new(
        "drill_retry_loop",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: true,
        },
    )
    .setup(|app| {
        app.init_resource::<Lives>();
        app.add_systems(Update, count_the_lives);
    })
    .hold("alive and docked", 20.0)
    .act("the hull breaks up at the dock", 45.0, |world, beat| {
        if beat.every(15.0) {
            die(world);
        }
        if beat.every(1.0) && beat.t % 15.0 > 4.0 {
            restart(world);
        }
    })
    .act("every section shot off at once", 45.0, |world, beat| {
        if beat.every(15.0) {
            kit::undock(world);
        }
        if beat.every(1.0) && (5.0..6.0).contains(&(beat.t % 15.0)) {
            shoot_off_every_section(world);
        }
        if beat.every(1.0) && beat.t % 15.0 > 8.0 {
            restart(world);
        }
    })
    .act("behind an open screen", 45.0, |world, beat| {
        if beat.every(15.0) {
            match beat.count(15.0) % 3 {
                0 => kit::open_pane(world, InterfacePaneType::Hull),
                1 => kit::show(world, PauseStates::Paused),
                _ => kit::show(world, PauseStates::Commands),
            }
        }
        if beat.every(1.0) && (2.0..3.0).contains(&(beat.t % 15.0)) {
            die(world);
        }
        if beat.t % 15.0 > 4.0 && beat.every(1.0) {
            // The clocks must run for the breakup to finish.
            let over = world
                .get_resource::<CurrentOutcome>()
                .is_some_and(|outcome| outcome.0.is_some());
            if !over && the_player(world).is_some() && beat.t % 15.0 < 7.0 {
                kit::show(world, PauseStates::Unpaused);
            } else {
                restart(world);
            }
        }
    })
    .act("again as soon as it is back", 50.0, |world, beat| {
        if beat.every(0.5) {
            die(world);
            restart(world);
        }
    })
    .enter(|world| report(world, "after the slow deaths"))
    .act("retry a scenario nobody lost", 40.0, |world, beat| {
        if beat.every(0.5) {
            if kit::on_the_menu(world) {
                kit::play_scenario(world, SCENE);
            } else if world.contains_resource::<WorldSaveSession>() {
                kit::leave_for_the_menu(world);
            } else if beat.t % 4.0 > 3.0 && !kit::press(world, "Pause Retry Button") {
                kit::show(world, PauseStates::Paused);
            }
        }
    })
    .enter(|world| report(world, "after the fast deaths"))
    .act("die in the scenario", 30.0, |world, beat| {
        if beat.every(6.0) {
            die(world);
        }
        if beat.every(1.0) && beat.t % 6.0 > 2.0 {
            restart(world);
        }
    })
    .act("alive in a new world", 50.0, |world, beat| {
        if beat.every(1.0) {
            let in_the_world = world.contains_resource::<WorldSaveSession>();
            if kit::playing(world) && !in_the_world {
                kit::leave_for_the_menu(world);
            } else {
                kit::show(world, PauseStates::Unpaused);
                kit::get_back_in_flight(world, ROLE, true);
            }
        }
    })
    .enter(|world| report(world, "at the end"))
    .check("the player died and came back", |world| {
        let lives = world.resource::<Lives>();
        let read = format!("{} deaths, {} returns", lives.deaths, lives.returns);
        kit::claim(lives.deaths >= 8 && lives.returns >= 8, read)
    })
    .check("one window of sectors stands", kit::one_window_stands)
    .check("one player ship flies", kit::one_player_flies)
    .check("flight comes back", |world| {
        let pause = *world.resource::<State<PauseStates>>().get();
        let read = format!("{pause:?}");
        kit::claim(pause == PauseStates::Unpaused, read)
    })
    .run()
}

/// Count a death when the player ship goes and a return when one stands.
fn count_the_lives(player: Query<(), With<PlayerSpaceshipMarker>>, mut lives: ResMut<Lives>) {
    let alive = !player.is_empty();
    if alive == lives.alive {
        return;
    }
    lives.alive = alive;
    if alive {
        lives.returns += 1;
    } else {
        lives.deaths += 1;
    }
}

fn die(world: &mut World) {
    kit::destroy_the_player(world);
}

/// Hit every section of the hull in one frame.
fn shoot_off_every_section(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    for section in live_ship_sections(world, player) {
        kit::kill(world, section);
    }
}

/// Start the run again by the button the game offers: the outcome's own, or
/// the pause menu's Retry for a run whose player is gone with no outcome.
fn restart(world: &mut World) {
    if kit::on_the_menu(world) {
        kit::new_game(world, DRILL_SEED, ROLE, true);
    } else if kit::playing(world)
        && !kit::press(world, "Outcome Primary Button")
        && !kit::press(world, "Outcome Menu Button")
        && the_player(world).is_none()
        && !kit::press(world, "Pause Retry Button")
    {
        kit::show(world, PauseStates::Paused);
    }
}

fn report(world: &mut World, when: &str) {
    let lives = world.resource::<Lives>();
    let read = format!("{when}: {} deaths, {} returns", lives.deaths, lives.returns);
    mark(world, read);
}
