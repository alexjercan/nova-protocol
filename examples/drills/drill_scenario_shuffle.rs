//! drill_scenario_shuffle: every shipped scenario loaded for a few seconds, in
//! shuffled order, some of them dropped while they load.
//!
//! A scenario brings its own world, sky, lights, music and event handlers, and
//! takes all of it away when it goes. The drill walks the whole registry, then
//! switches from one to the next with no menu between, then asks for the next
//! while the last one is still loading. What it is after is what one scenario
//! leaves for the next: an event handler, a hold on the clocks, a light rig,
//! a camera.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::prelude::*;

/// The generated world is the subject of the other drills, and it needs a New
/// Game session that a plain scenario load does not carry.
const NOT_A_SCENE: &str = "open_world";

/// How many loads the drill asked for.
#[derive(Resource, Default)]
struct Loads(u32);

fn main() -> AppExit {
    Drill::new("drill_scenario_shuffle", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Loads>();
        })
        .act("the menu", 20.0, kit::watch_the_nodes)
        .act("each scenario in order", 80.0, |world, beat| {
            if beat.every(8.0) {
                load(world, beat.count(8.0) as usize);
            }
        })
        .act("shuffled, four seconds each", 60.0, |world, beat| {
            if beat.every(4.0) {
                load(world, shuffled(world, beat.count(4.0)));
            }
        })
        .act("the next before the last is up", 50.0, |world, beat| {
            // The gap between two loads grows from 0.1 s to 1 s, then starts
            // again.
            let gap = 0.1 + 0.3 * (beat.count(6.0) % 4) as f32;
            if beat.every(gap) {
                load(world, shuffled(world, 100 + beat.count(gap)));
            }
        })
        .act("the menu between every two", 60.0, |world, beat| {
            if beat.every(6.0) {
                load(world, shuffled(world, 200 + beat.count(6.0)));
            }
            if beat.t % 6.0 > 2.5 && beat.every(0.25) {
                kit::leave_for_the_menu(world);
            }
        })
        .enter(|world| {
            let loads = world.resource::<Loads>().0;
            mark(world, format!("{loads} loads so far"));
        })
        .act("the menu again", 45.0, |world, beat| {
            if beat.every(0.5) {
                kit::leave_for_the_menu(world);
            }
        })
        .check("the registry was walked", |world| {
            let (loads, scenarios) = (world.resource::<Loads>().0, scenario_ids(world).len());
            let read = format!("{loads} loads of {scenarios} scenarios");
            kit::claim(scenarios > 0 && loads as usize > scenarios, read)
        })
        .check("the menu is back", kit::the_menu_is_back)
        .check("the UI is back to its size", kit::the_nodes_came_back)
        .run()
}

/// Every registered scenario but the generated world, in id order.
fn scenario_ids(world: &World) -> Vec<ScenarioId> {
    let mut ids: Vec<ScenarioId> = world
        .resource::<GameScenarios>()
        .keys()
        .filter(|id| !id.contains(NOT_A_SCENE))
        .cloned()
        .collect();
    ids.sort();
    ids
}

/// A place in the registry for turn `n`, by dice.
fn shuffled(world: &World, n: u32) -> usize {
    (kit::dice(n, 0) * scenario_ids(world).len() as f32) as usize
}

/// Load scenario `at` of the registry: from the menu as the picker does, and
/// in place of the live one as a campaign's next chapter does.
fn load(world: &mut World, at: usize) {
    let ids = scenario_ids(world);
    let Some(id) = ids.get(at % ids.len().max(1)) else {
        return;
    };
    if kit::on_the_menu(world) {
        kit::play_scenario(world, id);
    } else if kit::playing(world) {
        let Some(scenario) = world.resource::<GameScenarios>().get(id).cloned() else {
            return;
        };
        kit::show(world, PauseStates::Unpaused);
        world.trigger(LoadScenario::strict(scenario));
    } else {
        return;
    }
    debug!("drill: load {id}");
    world.resource_mut::<Loads>().0 += 1;
}
