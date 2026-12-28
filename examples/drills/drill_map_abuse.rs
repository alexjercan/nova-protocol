//! drill_map_abuse: the map zoomed, panned, re-layered and told to go
//! everywhere, while the world under it moves.
//!
//! The map draws its own scene through its own camera, reads every contact and
//! can lay the whole chart over it. The drill spins and zooms it at once,
//! flips layers and chart every few frames, orders GOTO after GOTO at contacts
//! picked at random, and opens it on a new sector each time. What it is after
//! is the cost of the second scene, of a rebuild for each layer, and an
//! autopilot whose target streams out from under it.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{
    encounter_range::{park_player, the_player},
    kit, mark, Beat, Boot, Drill, DRILL_SEED,
};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};
use nova_world::prelude::WorldConfig;

/// The viewer actions that turn and pan the map.
const VIEW_MOVES: [&str; 8] = [
    "viewer_orbit_left",
    "viewer_orbit_up",
    "viewer_pan_forward",
    "viewer_pan_right",
    "viewer_orbit_right",
    "viewer_orbit_down",
    "viewer_pan_back",
    "viewer_pan_left",
];

fn main() -> AppExit {
    Drill::new(
        "drill_map_abuse",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/bounty_hunter",
            save: false,
        },
    )
    .hold("docked", 20.0)
    .hold("the map open and still", 15.0)
    .enter(|world| kit::open_pane(world, InterfacePaneType::Map))
    .act("turn, pan and zoom", 50.0, |world, beat| {
        turn_and_zoom(world, beat);
    })
    .act("layers and chart", 45.0, |world, beat| {
        turn_and_zoom(world, beat);
        kit::tap(world, "map_chart", beat);
        let up = beat.count(3.0) % 2 == 0;
        kit::tap(
            world,
            if up { "map_layer_up" } else { "map_layer_down" },
            beat,
        );
        if beat.every(1.0) {
            kit::hold(world, "viewer_reframe");
        } else {
            kit::release(world, "viewer_reframe");
        }
    })
    .act("go everywhere", 60.0, |world, beat| {
        kit::tap(world, "viewer_next", beat);
        kit::tap(world, "map_goto", beat);
        if beat.every(0.5) {
            go_to_a_contact(world, beat.count(0.5));
        }
        // Three seconds on the map, then two of the flight it ordered.
        if beat.every(1.0) {
            if beat.t % 5.0 < 3.0 {
                kit::open_pane(world, InterfacePaneType::Map);
            } else {
                kit::show(world, PauseStates::Unpaused);
            }
        }
    })
    .enter(|world| {
        let_go_of_the_map(world);
        kit::show(world, PauseStates::Unpaused);
        kit::go_to_open_space(world);
        mark(world, "undocked");
    })
    .act("the map across sector faces", 70.0, |world, beat| {
        if beat.every(4.0) && world.contains_resource::<WorldConfig<NovaLayeredWorld>>() {
            kit::show(world, PauseStates::Unpaused);
            kit::aim_at_the_next_sector(world, Meters(200.0), MetersPerSecond(400.0));
        }
        if beat.t % 4.0 > 1.0 {
            kit::open_pane(world, InterfacePaneType::Map);
            turn_and_zoom(world, beat);
            kit::tap(world, "map_chart", beat);
        }
    })
    .enter(let_go_of_the_map)
    .act("the map closed", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        let_go_of_the_map(world);
        kit::sh(world, "stop");
        if let (Some(at), Some(_)) = (kit::player_at(world), the_player(world)) {
            park_player(world, at, Vec3::X, MetersPerSecond(0.0));
        }
    })
    .check("one window of sectors stands", kit::one_window_stands)
    .check("one player ship flies", kit::one_player_flies)
    .check("the map is closed", |world| {
        let pause = *world.resource::<State<PauseStates>>().get();
        let read = format!("{pause:?}");
        kit::claim(pause == PauseStates::Unpaused, read)
    })
    .run()
}

/// Hold one turn and one pan at a time, and roll the wheel over the map.
fn turn_and_zoom(world: &mut World, beat: Beat) {
    let held = beat.count(0.7) as usize % VIEW_MOVES.len();
    for (n, name) in VIEW_MOVES.into_iter().enumerate() {
        kit::drive(world, name, n == held || n == (held + 3) % VIEW_MOVES.len());
    }
    if ui_node_rect(world, "MapPanel").is_some() {
        hover_named("MapPanel")(world);
        scroll_lines(if beat.t % 6.0 < 3.0 { 1.0 } else { -1.0 })(world);
    }
}

fn let_go_of_the_map(world: &mut World) {
    for name in VIEW_MOVES {
        kit::release(world, name);
    }
    for name in [
        "map_chart",
        "map_layer_up",
        "map_layer_down",
        "map_goto",
        "viewer_next",
        "viewer_reframe",
    ] {
        kit::release(world, name);
    }
}

/// Lock one of the listed contacts by its code and order the autopilot there.
fn go_to_a_contact(world: &mut World, n: u32) {
    // The code is the first word of a row: `AST-1`. A heading has no dash.
    let codes: Vec<String> = kit::rows(world, "contacts")
        .iter()
        .filter_map(|row| row.split_whitespace().next())
        .filter(|word| word.contains('-') && word.ends_with(|c: char| c.is_ascii_digit()))
        .map(str::to_string)
        .collect();
    if let Some(code) = kit::pick(&codes, n, 0) {
        kit::sh(world, &format!("lock {code}"));
        kit::sh(world, "goto");
    }
}
