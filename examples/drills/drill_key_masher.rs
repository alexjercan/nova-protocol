//! drill_key_masher: every registered player action, in combinations nobody
//! has fingers for.
//!
//! The drill reads the action table the game itself built and holds random
//! sets of it: autopilot orders over manual drive, the radar over the map,
//! dock while undocking. Then with Escape and the semicolon thrown in, so each
//! press lands on whatever screen the last one opened. What it is after is two
//! owners of one state, orders that fight, and a screen no key leads out of.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill, DRILL_SEED};
use nova_input::prelude::InputBindings;
use nova_protocol::prelude::*;

/// The start role of the world.
const ROLE: &str = "base/military";

/// The actions the drill found, and how often each set changed.
#[derive(Resource, Default)]
struct Keys {
    names: Vec<&'static str>,
    sets: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_key_masher",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Keys>();
    })
    .hold("hands off, docked", 20.0)
    .enter(|world| {
        // An axis-only action has no button to press.
        let names: Vec<&'static str> = world
            .resource::<InputBindings>()
            .iter()
            .filter(|action| !action.keyboard.is_empty() || !action.gamepad.is_empty())
            .map(|action| action.name)
            .collect();
        mark(world, format!("{} actions", names.len()));
        world.resource_mut::<Keys>().names = names;
    })
    .act("each action in turn, docked", 40.0, |world, beat| {
        let count = world.resource::<Keys>().names.len().max(1);
        hold_the_set(world, |at, _| at == beat.count(0.2) as usize % count);
    })
    .act("two at a time in flight", 45.0, |world, beat| {
        mash(world, beat.count(0.3), 2.0);
    })
    .enter(kit::go_to_open_space)
    .act("six at a time", 45.0, |world, beat| {
        mash(world, beat.count(0.15), 6.0);
        if beat.every(2.0) {
            kit::sh(world, "repair @player");
        }
    })
    .enter(|world| {
        kit::sh(world, "cheats enable");
        kit::fire_encounter(world, "base/ambush");
    })
    .act("a new dozen every frame", 40.0, |world, beat| {
        mash(world, beat.frame, 12.0);
        if beat.every(2.0) {
            kit::sh(world, "repair @player");
        }
    })
    .act("with Escape and the monitor", 40.0, |world, beat| {
        mash(world, beat.count(0.1), 5.0);
        tap_key(world, KeyCode::Escape, beat.frame % 40 == 0);
        tap_key(world, KeyCode::F11, beat.frame % 170 == 0);
        if beat.every(1.3) {
            type_text(";")(world);
        }
        if beat.every(0.4) {
            type_text("status")(world);
            press_edit_key(Key::Enter)(world);
        }
    })
    .act("everything held down", 30.0, |world, beat| {
        // All of it down, then all of it up, five seconds each.
        let down = beat.t % 10.0 < 5.0;
        hold_the_set(world, |_, _| down);
    })
    .enter(|world| {
        tap_key(world, KeyCode::Escape, false);
        tap_key(world, KeyCode::F11, false);
        kit::dock_at_the_nearest_station(world);
    })
    .act("hands off", 45.0, |world, beat| {
        hold_the_set(world, |_, _| false);
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
            kit::get_back_in_flight(world, ROLE, false);
        }
    })
    .check("the masher mashed", |world| {
        let keys = world.resource::<Keys>();
        let read = format!("{} sets of {} actions", keys.sets, keys.names.len());
        kit::claim(keys.sets > 500 && keys.names.len() > 20, read)
    })
    .check("flight comes back", |world| {
        let pause = *world.resource::<State<PauseStates>>().get();
        let read = format!("{pause:?}");
        kit::claim(pause == PauseStates::Unpaused, read)
    })
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Hold about `held` actions, a new set for each `n`.
fn mash(world: &mut World, n: u32, held: f32) {
    let count = world.resource::<Keys>().names.len().max(1) as f32;
    hold_the_set(world, |_, lane| kit::dice(n, lane) < held / count);
}

/// Hold each action `wanted` picks by its place and lane, and let go of the
/// rest.
fn hold_the_set(world: &mut World, wanted: impl Fn(usize, u32) -> bool) {
    let names = world.resource::<Keys>().names.clone();
    for (at, name) in names.iter().enumerate() {
        if !wanted(at, at as u32) {
            kit::release(world, name);
        }
    }
    // Two actions may share a key: the presses come last, so a release does
    // not take a wanted key up.
    for (at, name) in names.iter().enumerate() {
        if wanted(at, at as u32) {
            kit::hold(world, name);
        }
    }
    world.resource_mut::<Keys>().sets += 1;
}

/// Hold the raw key `key` while `down`.
fn tap_key(world: &mut World, key: KeyCode, down: bool) {
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    if down {
        keys.press(key);
    } else {
        keys.release(key);
    }
}
