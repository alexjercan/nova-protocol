//! drill_idle_forever: nothing at all, for seven minutes.
//!
//! The baseline of the other drills. The game is left alone docked, then in
//! open space, then with the interface open, and nobody touches a key. A frame
//! here has no excuse: every spike is a timer, an autosave, a background job
//! or the desktop. What it is after is jitter, and any count that still climbs
//! while nothing happens.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{Position, RigidBody};
use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// Seconds between two counts of the world.
const COUNT_PERIOD: f32 = 20.0;

fn main() -> AppExit {
    Drill::new("drill_idle_forever", Boot::saved_world())
        .act("docked, settling", 20.0, kit::watch_the_nodes)
        .act("docked", 120.0, |world, beat| {
            count_the_world(world, beat, "docked")
        })
        .act("open space", 140.0, |world, beat| {
            count_the_world(world, beat, "open space");
        })
        .enter(|world| {
            // Alone out here: an encounter the director fires on its own timer
            // is part of what an idle player gets.
            kit::go_to_open_space(world);
        })
        .check("one window of sectors stands", kit::one_window_stands)
        .act("the interface left open", 140.0, |world, beat| {
            count_the_world(world, beat, "interface");
        })
        .enter(|world| kit::open_pane(world, InterfacePaneType::Map))
        .check("the interface is still open", |world| {
            let pause = *world.resource::<State<PauseStates>>().get();
            let read = format!("{pause:?}");
            kit::claim(pause == PauseStates::Interface, read)
        })
        .hold("the interface closed", 15.0)
        .enter(|world| kit::show(world, PauseStates::Unpaused))
        .check("the UI is back to its size", kit::the_nodes_came_back)
        .check("one player ship flies", kit::one_player_flies)
        .run()
}

/// Write down what stands, now and then. The count walks the world, so it is
/// rare enough to keep out of the frame statistics.
fn count_the_world(world: &mut World, beat: Beat, place: &str) {
    if !beat.every(COUNT_PERIOD) {
        return;
    }
    let entities = world.query::<Entity>().iter(world).count();
    let bodies = kit::count::<With<RigidBody>>(world);
    let placed = kit::count::<With<Position>>(world);
    let nodes = kit::count::<With<Node>>(world);
    mark(
        world,
        format!("{place}: {entities} entities, {bodies} bodies, {placed} placed, {nodes} nodes"),
    );
}
