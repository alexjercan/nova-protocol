//! drill_research_by_play: research paid for with packs the player crafts.
//!
//! A light freighter in open space knows nothing past the start. It crafts
//! research packs out of refined materials, pays for the tree with them node by
//! node, and crafts what each node opens, which was refused a moment before.
//! What it is after is a node done before the ones it needs, a pack spent
//! without a unit done, and an unlock that opens nothing.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The game clock's speed: one pack takes 20 s of research.
const RUSH: f32 = 8.0;
const PACK: &str = "base/ResearchPack";
/// Packs kept aboard ahead of the research.
const PACKS_AHEAD: u32 = 4;
/// The nodes the drill asks for, by what it wants last: the queue puts the
/// ones they need in front of them.
const WANTED: [&str; 5] = [
    "base/electronics",
    "base/hull_repair",
    "base/pdc_ammo",
    "base/twin_pdc",
    "base/steel_smelting",
];
/// What is aboard to craft packs and to try each opened recipe.
const MATERIAL: [(&str, u32); 5] = [
    ("base/IronPlate", 14),
    ("base/Ceramic", 8),
    ("base/Silicon", 6),
    ("base/Graphite", 6),
    ("base/HullPlate", 2),
];
/// Nodes that have to be done by the end.
const NODES: usize = 4;

#[derive(Resource, Default)]
struct Study {
    /// The nodes in the order they were done.
    done: Vec<ResearchNodeDesignId>,
    /// Item recipes refused before their node was done.
    shut: BTreeSet<RecipeDesignId>,
    /// Item recipes accepted after it.
    opened: BTreeSet<RecipeDesignId>,
    /// Item recipes of a done node that stayed refused with the material
    /// aboard, and recipes of a missing node that did not.
    wrong: Vec<String>,
    /// Queues seen with a node ahead of one it needs.
    disorder: Vec<String>,
    /// Packs that were in the hold before the first craft.
    first_packs: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_research_by_play",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/transport",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Study>();
        kit::watch_the_crafts(app);
    })
    .act("docked, no research", 15.0, kit::watch_the_nodes)
    .act("every closed recipe is refused", 15.0, |world, beat| {
        if beat.every(0.5) {
            try_the_closed_recipes(world);
        }
    })
    .enter(|world| {
        // At a station its own research would run the recipes.
        kit::go_to_open_space(world);
        kit::load_the_hold(world, &MATERIAL);
        world.resource_mut::<Study>().first_packs = kit::held(world, &PACK.into());
    })
    .check("no closed recipe crafts", |world| {
        let study = world.resource::<Study>();
        let read = format!("{} recipes shut, wrong {:?}", study.shut.len(), study.wrong);
        kit::claim(study.shut.len() >= 8 && study.wrong.is_empty(), read)
    })
    .act("study in tree order", 110.0, study_on)
    .enter(|world| kit::warp(world, RUSH))
    .check(
        "the packs crafted are aboard or in the tree",
        the_packs_add_up,
    )
    .act("cancel and take up again", 30.0, |world, beat| {
        if beat.every(3.0) {
            let head = world.resource::<PlayerResearch>().queue.first().cloned();
            if let Some(head) = head {
                cancel_and_ask_again(world, &head);
            }
        }
        study_on(world, beat);
    })
    .enter(|world| report(world, "after the first nodes"))
    .check("the packs still add up", the_packs_add_up)
    .act(
        "study with the tree open now and then",
        100.0,
        |world, beat| {
            // The clock stops behind the pane.
            if beat.every(8.0) {
                kit::open_pane(world, InterfacePaneType::Research);
            } else if beat.t % 8.0 > 1.0 {
                kit::show(world, PauseStates::Unpaused);
            }
            study_on(world, beat);
        },
    )
    .enter(|world| report(world, "after the cancels"))
    .check("every node came after the ones it needs", |world| {
        let study = world.resource::<Study>();
        let tree = world.resource::<GameResearchTree>();
        let early: Vec<String> = study
            .done
            .iter()
            .enumerate()
            .filter(|(at, node)| {
                tree.get(node).is_some_and(|node| {
                    node.needs.iter().any(|need| {
                        // Every need is a start node or stands earlier.
                        let start = tree.starting_nodes().any(|root| root.id == *need);
                        !start && !study.done[..*at].contains(need)
                    })
                })
            })
            .map(|(_, node)| node.to_string())
            .collect();
        let read = format!(
            "done in order {:?}, early {early:?}, queues out of order {:?}",
            study.done, study.disorder
        );
        kit::claim(
            study.done.len() >= NODES && early.is_empty() && study.disorder.is_empty(),
            read,
        )
    })
    .check("what a node opens crafts at once", |world| {
        let study = world.resource::<Study>();
        let research = world.resource::<PlayerResearch>();
        let expected: BTreeSet<RecipeDesignId> = {
            let recipes = world.resource::<GameRecipes>();
            world
                .resource::<GameResearchTree>()
                .iter()
                .filter(|node| study.done.contains(&node.id) && research.holds(&node.id))
                .flat_map(|node| node.recipes().cloned().collect::<Vec<_>>())
                .filter(|recipe| recipes.design(recipe).item_output().is_some())
                .collect()
        };
        let missing: Vec<&RecipeDesignId> = expected.difference(&study.opened).collect();
        let read = format!(
            "{} of {} opened recipes crafted, missing {missing:?}, wrong {:?}",
            study.opened.len(),
            expected.len(),
            study.wrong
        );
        kit::claim(
            expected.len() >= 5 && missing.is_empty() && study.wrong.is_empty(),
            read,
        )
    })
    .check("the packs add up at the end", the_packs_add_up)
    .act("no research, again", 30.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        report(world, "at the end");
        kit::warp(world, 1.0);
        let queue = world.resource::<PlayerResearch>().queue.clone();
        for node in queue.iter().rev() {
            kit::sh(world, &format!("research cancel {node}"));
        }
    })
    .check("an empty queue spends no packs", |world| {
        let queued = world.resource::<PlayerResearch>().queue.len();
        let sums = the_packs_add_up(world)?;
        kit::claim(queued == 0, format!("{queued} queued; {sums}"))
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// The item recipes some node of the tree opens, and whether the player holds
/// one that does.
fn gated_recipes(world: &World) -> Vec<(RecipeDesignId, bool)> {
    let recipes = world.resource::<GameRecipes>();
    let tree = world.resource::<GameResearchTree>();
    let research = world.resource::<PlayerResearch>();
    let mut open: BTreeMap<RecipeDesignId, bool> = BTreeMap::new();
    for node in tree.iter() {
        for recipe in node.recipes() {
            if recipes.design(recipe).item_output().is_some() {
                *open.entry(recipe.clone()).or_default() |= research.holds(&node.id);
            }
        }
    }
    open.into_iter().collect()
}

/// Order one batch of every recipe the player has no research for.
fn try_the_closed_recipes(world: &mut World) {
    for (recipe, open) in gated_recipes(world) {
        if open {
            continue;
        }
        let accepted = kit::sh(world, &format!("craft {recipe} 1"));
        let mut study = world.resource_mut::<Study>();
        if accepted {
            study.wrong.push(format!("{recipe} crafted unresearched"));
        } else {
            study.shut.insert(recipe);
        }
    }
}

/// One frame of the study: note what was done, craft packs, queue nodes and
/// use what is new.
fn study_on(world: &mut World, beat: Beat) {
    note_the_done_nodes(world);
    if !beat.every(0.25) {
        return;
    }
    let packs = kit::held(world, &PACK.into());
    if beat.every(5.0) {
        kit::load_the_hold(world, &MATERIAL);
        if packs > 0 {
            // The restock threw the packs out with the rest.
            put_back(world, packs);
        }
    }
    if packs < PACKS_AHEAD && kit::crafts_queued(world) < 2 {
        kit::sh(world, "craft base/research_pack 2");
    }
    for _ in 0..4 {
        use_what_is_new(world);
    }
    if world.resource::<PlayerResearch>().queue.is_empty() {
        let next = WANTED
            .iter()
            .find(|node| {
                !world
                    .resource::<PlayerResearch>()
                    .holds(&ResearchNodeDesignId((**node).to_string()))
            })
            .copied();
        if let Some(node) = next {
            kit::sh(world, &format!("research start {node}"));
        }
    }
    note_the_queue(world);
}

fn put_back(world: &mut World, packs: u32) {
    let items = world.resource::<GameItems>().clone();
    let hold = drill::encounter_range::the_player(world)
        .and_then(|player| world.get_mut::<ShipInventory>(player));
    if let Some(mut hold) = hold {
        hold.add(&items, &PACK.into(), packs);
    }
}

fn note_the_done_nodes(world: &mut World) {
    let done = world.resource::<PlayerResearch>().done.clone();
    let roots: BTreeSet<ResearchNodeDesignId> = world
        .resource::<GameResearchTree>()
        .starting_nodes()
        .map(|root| root.id.clone())
        .collect();
    let mut study = world.resource_mut::<Study>();
    let new: Vec<ResearchNodeDesignId> = done
        .into_iter()
        .filter(|node| !roots.contains(node) && !study.done.contains(node))
        .collect();
    if new.is_empty() {
        return;
    }
    study.done.extend(new.clone());
    mark(world, format!("done: {new:?}"));
}

/// A queued node stands behind every node it needs.
fn note_the_queue(world: &mut World) {
    let (queue, broken) = {
        let research = world.resource::<PlayerResearch>();
        let tree = world.resource::<GameResearchTree>();
        let broken = research.queue.iter().enumerate().any(|(at, node)| {
            tree.get(node).is_some_and(|node| {
                node.needs
                    .iter()
                    .any(|need| !research.holds(need) && !research.queue[..at].contains(need))
            })
        });
        (format!("{:?}", research.queue), broken)
    };
    if broken {
        world.resource_mut::<Study>().disorder.push(queue);
    }
}

/// Craft one batch of each recipe a done node opened and the drill has not
/// used yet.
fn use_what_is_new(world: &mut World) {
    let next = {
        let study = world.resource::<Study>();
        gated_recipes(world)
            .into_iter()
            .find(|(recipe, open)| *open && !study.opened.contains(recipe))
            .map(|(recipe, _)| recipe)
    };
    let Some(recipe) = next else {
        return;
    };
    // Twice: the first try may find the hold short of a material.
    let accepted = kit::sh(world, &format!("craft {recipe} 1")) || {
        let packs = kit::held(world, &PACK.into());
        kit::load_the_hold(world, &MATERIAL);
        if packs > 0 {
            put_back(world, packs);
        }
        kit::sh(world, &format!("craft {recipe} 1"))
    };
    let mut study = world.resource_mut::<Study>();
    if accepted {
        study.opened.insert(recipe);
    } else {
        let fault = format!("{recipe} is researched and refused");
        if !study.wrong.contains(&fault) {
            study.wrong.push(fault);
        }
    }
}

/// Cancel the head of the queue and queue it again: its units stay.
fn cancel_and_ask_again(world: &mut World, head: &ResearchNodeDesignId) {
    let units = |world: &World| -> u32 {
        world
            .resource::<PlayerResearch>()
            .progress
            .get(head)
            .map_or(0, |lines| lines.values().sum())
    };
    let before = units(world);
    kit::sh(world, &format!("research cancel {head}"));
    let after = units(world);
    // The cancel settles the clock first, so a unit may still land.
    if after < before {
        world
            .resource_mut::<Study>()
            .wrong
            .push(format!("a cancel of {head} took {before} units to {after}"));
    }
    kit::sh(world, &format!("research start {head}"));
}

/// Every pack crafted is aboard, in a done node, or a unit of one under way.
fn the_packs_add_up(world: &mut World) -> Result<String, String> {
    let pack = ItemDesignId::from(PACK);
    let crafted = world
        .resource::<kit::Crafted>()
        .0
        .get(&"base/research_pack".into())
        .copied()
        .unwrap_or(0);
    // Batches of an order still under way count too.
    let running: u32 = drill::encounter_range::the_player(world)
        .and_then(|player| world.get::<ShipCraftQueue>(player))
        .map_or(0, |queue| {
            queue
                .steps
                .iter()
                .filter(|step| step.recipe.as_str() == "base/research_pack")
                .map(|step| step.done)
                .sum()
        });
    let aboard = kit::held(world, &pack);
    let (in_nodes, under_way) = {
        let research = world.resource::<PlayerResearch>();
        let tree = world.resource::<GameResearchTree>();
        let in_nodes: u32 = tree
            .iter()
            .filter(|node| research.done.contains(&node.id))
            .flat_map(|node| node.costs.iter())
            .filter(|line| line.item == pack)
            .map(|line| line.count)
            .sum();
        let under_way: u32 = research
            .progress
            .values()
            .filter_map(|lines| lines.get(&pack))
            .sum();
        (in_nodes, under_way)
    };
    let first = world.resource::<Study>().first_packs;
    let read = format!(
        "{first} at the start and {} crafted; {aboard} aboard, {in_nodes} in done nodes, \
         {under_way} under way",
        crafted + running
    );
    kit::claim(
        crafted > 0 && first + crafted + running == aboard + in_nodes + under_way,
        read,
    )
}

fn report(world: &mut World, when: &str) {
    let line = {
        let study = world.resource::<Study>();
        let queue = &world.resource::<PlayerResearch>().queue;
        format!(
            "{when}: done {:?}, queue {queue:?}, opened {:?}",
            study.done, study.opened
        )
    };
    mark(world, line);
}
