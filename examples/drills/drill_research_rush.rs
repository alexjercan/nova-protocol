//! drill_research_rush: research queued, cancelled, reordered and unlocked
//! wholesale.
//!
//! Every change of the research redraws the tree and asks each craft speed,
//! recipe list and refit rule again. The drill turns the queue over many times
//! a second at an owned station, then unlocks the whole tree node by node and
//! all in one frame. What it is after is the cost of the tree pane, a queue
//! head that changes under the clock, and recipes that all open at once.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

fn main() -> AppExit {
    Drill::new(
        "drill_research_rush",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/industrial",
            save: false,
        },
    )
    .act("no research", 20.0, kit::watch_the_nodes)
    .act("start and cancel", 45.0, |world, beat| {
        if beat.every(0.1) {
            let n = beat.count(0.1);
            order(
                world,
                if n % 3 == 2 { "cancel" } else { "start" },
                n / 3,
                "",
            );
        }
    })
    .enter(|world| {
        kit::sh(world, "cheats enable");
        kit::own_the_nearest_station(world);
        for item in [
            "base/ResearchPack",
            "base/AdvancedResearchPack",
            "base/ExpertResearchPack",
        ] {
            kit::sh(world, &format!("give @player {item} 5"));
        }
    })
    .act("turn the queue over", 45.0, |world, beat| {
        let n = beat.frame;
        order(world, "start", n, "");
        order(world, "move", n + 1, " first");
        order(world, "move", n + 2, " down");
        order(world, "move", n + 3, " up");
        order(world, "cancel", n + 9, "");
    })
    .act("with the tree open", 50.0, |world, beat| {
        if beat.t % 5.0 < 4.0 {
            kit::open_pane(world, InterfacePaneType::Research);
        } else {
            kit::show(world, PauseStates::Unpaused);
        }
        if beat.every(0.1) {
            let n = beat.count(0.1);
            let verb = ["start", "start", "move", "cancel"][n as usize % 4];
            order(world, verb, n, if verb == "move" { " first" } else { "" });
        }
    })
    .act("unlock one node a second", 60.0, |world, beat| {
        if beat.every(1.0) {
            order(world, "unlock", beat.count(1.0), "");
            kit::open_pane(world, InterfacePaneType::Research);
        }
    })
    .act("unlock all of it, again and again", 40.0, |world, beat| {
        // A node that repeats gains a level each time.
        if beat.every(2.0) {
            for node in nodes(world) {
                kit::sh(world, &format!("research unlock {node}"));
            }
            let panes = [
                InterfacePaneType::Production,
                InterfacePaneType::Research,
                InterfacePaneType::Hull,
            ];
            kit::open_pane(world, panes[beat.count(2.0) as usize % panes.len()]);
        }
    })
    .enter(|world| mark(world, "the wholesale unlock begins"))
    .act("no research, again", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .check("the whole tree is held", |world| {
        let research = world.resource::<PlayerResearch>();
        let tree = world.resource::<GameResearchTree>();
        let held = tree.iter().filter(|node| research.holds(&node.id)).count();
        let read = format!("{held} of {} nodes held", tree.len());
        kit::claim(held == tree.len(), read)
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Every node of the tree, in the tree's order.
fn nodes(world: &World) -> Vec<String> {
    world
        .resource::<GameResearchTree>()
        .iter()
        .map(|node| node.id.0.clone())
        .collect()
}

/// `research <verb> <node n><rest>`.
fn order(world: &mut World, verb: &str, n: u32, rest: &str) {
    let nodes = nodes(world);
    if let Some(node) = nodes.get(n as usize % nodes.len().max(1)) {
        kit::sh(world, &format!("research {verb} {node}{rest}"));
    }
}
