//! drill_craft_chain: ore crafted up through every level to finished goods.
//!
//! A salvage hauler alone in open space gets raw ore and nothing else, knows
//! every recipe, and crafts: refined materials first, then parts, then goods,
//! then goods ordered straight from ore, so the queue has to make every level
//! by itself. Every item is worth the ore its recipe takes. After each act the
//! ore in the hold and in the queue has to be the ore that was put in. What it
//! is after is an input spent twice, a surplus that is lost, and a cancel that
//! gives back too much.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The game clock's speed while the queue runs.
const RUSH: f32 = 6.0;
/// The four ores everything is made of, and how many kilograms of the hold
/// each may fill, in tenths of its capacity.
const ORES: [(&str, u32); 4] = [
    ("base/IronOre", 3),
    ("base/CarbonOre", 2),
    ("base/StoneOre", 2),
    ("base/WaterIce", 1),
];
/// Steps the queue is kept at.
const QUEUE: usize = 4;
/// How far the ore may be off, in units: the batches of rounds divide by 40.
const SLACK: f64 = 0.01;

/// Ore of each kind, in units.
type Ore = [f64; 4];

/// The ore the hold was given, less the ore it was relieved of.
#[derive(Resource, Default)]
struct Given(Ore);

/// Top orders accepted, by recipe, and how many were asked for and refused.
#[derive(Resource, Default)]
struct Orders {
    placed: BTreeMap<RecipeDesignId, u32>,
    refused: u32,
    /// Refused orders that took something out of the hold.
    leaks: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_craft_chain",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/scavenger",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Given>();
        app.init_resource::<Orders>();
        kit::watch_the_crafts(app);
    })
    .act("docked, no craft", 15.0, kit::watch_the_nodes)
    .act("ore to materials", 45.0, |world, beat| {
        craft_from(
            world,
            beat,
            &["base/iron_plate", "base/graphite", "base/water"],
            3,
        );
    })
    .enter(|world| {
        kit::know_everything(world);
        kit::go_to_open_space(world);
        kit::load_the_hold(world, &[]);
        give_ore(world);
        kit::warp(world, RUSH);
    })
    .check(
        "the ore is all there after the first level",
        the_ore_adds_up,
    )
    .act("materials to parts", 60.0, |world, beat| {
        craft_from(
            world,
            beat,
            &[
                "base/ceramic",
                "base/silicon",
                "base/steel",
                "base/frame",
                "base/mechanism",
                "base/hull_plate",
                "base/pdc_round",
                "base/medkit",
            ],
            2,
        );
    })
    .enter(give_ore)
    .check("the ore is all there after the parts", the_ore_adds_up)
    .act("parts to goods", 60.0, |world, beat| {
        craft_from(
            world,
            beat,
            &[
                "base/panel",
                "base/circuit",
                "base/nozzle",
                "base/capacitor",
                "base/armor_plate",
                "base/rail_slug",
                "base/research_pack",
                "base/repair_kit",
            ],
            1,
        );
    })
    .enter(give_ore)
    .check("the ore is all there after the goods", the_ore_adds_up)
    .act("whole chains from ore", 70.0, |world, beat| {
        craft_from(
            world,
            beat,
            &[
                "base/torpedo",
                "base/advanced_research_pack",
                "base/expert_research_pack",
            ],
            1,
        );
        if beat.every(10.0) {
            kit::open_pane(world, InterfacePaneType::Inventory);
        } else if beat.t % 10.0 > 1.0 {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        // Only ore: every level has to come out of the queue.
        relieve(world);
        give_ore(world);
    })
    .check("the ore is all there after the chains", the_ore_adds_up)
    .check("a torpedo came out of plain ore", |world| {
        let made = crafted(world, "base/torpedo");
        let held = kit::held(world, &"base/Torpedo".into());
        kit::claim(
            made >= 1 && held == made,
            format!("{made} torpedoes crafted, {held} aboard"),
        )
    })
    .act("ordered and cancelled", 35.0, |world, beat| {
        if beat.every(1.5) {
            let recipe =
                ["base/torpedo", "base/composite", "base/repair_kit"][beat.count(1.5) as usize % 3];
            order(world, recipe, 1);
        } else if beat.t % 1.5 > 1.0 {
            cancel_the_last(world);
        }
    })
    .enter(|world| {
        relieve(world);
        give_ore(world);
    })
    .check("a cancel gives back what the order took", the_ore_adds_up)
    .act("orders nothing covers", 20.0, |world, beat| {
        if beat.every(0.2) {
            let recipes = recipe_ids(world);
            let n = beat.count(0.2);
            let batches = [1, 10, 500][n as usize % 3];
            if let Some(recipe) = kit::pick(&recipes, n, 0) {
                order(world, &recipe.0.clone(), batches);
            }
        }
    })
    .enter(relieve)
    .check("a refused order takes nothing", |world| {
        let orders = world.resource::<Orders>();
        let read = format!(
            "{} refused, {} took something {:?}",
            orders.refused,
            orders.leaks.len(),
            orders.leaks.first()
        );
        kit::claim(orders.refused >= 50 && orders.leaks.is_empty(), read)
    })
    .act("the queue runs dry", 25.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .check("every level was crafted", |world| {
        let depth = world.resource::<GameRecipes>().item_complexity();
        let crafted = &world.resource::<kit::Crafted>().0;
        let recipes = world.resource::<GameRecipes>();
        let mut levels: BTreeMap<usize, u32> = BTreeMap::new();
        for (recipe, batches) in crafted {
            let level = depth.get(recipes.design(recipe).output_item()).copied();
            *levels.entry(level.unwrap_or(0)).or_default() += batches;
        }
        let read = format!("batches by level {levels:?}, recipes {}", crafted.len());
        kit::claim(
            (1..=4).all(|level| levels.contains_key(&level)) && crafted.len() >= 14,
            read,
        )
    })
    .check("no order is left in the queue", |world| {
        let left = kit::crafts_queued(world);
        kit::claim(left == 0, format!("{left} steps queued"))
    })
    .hold("real time again", 10.0)
    .enter(|world| kit::warp(world, 1.0))
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn recipe_ids(world: &World) -> Vec<RecipeDesignId> {
    world
        .resource::<GameRecipes>()
        .item_recipes()
        .map(|recipe| recipe.id.clone())
        .collect()
}

/// Keep the queue busy with `recipes`, in turn.
fn craft_from(world: &mut World, beat: Beat, recipes: &[&str], batches: u32) {
    if beat.every(0.5) && kit::crafts_queued(world) < QUEUE {
        let n = beat.count(0.5);
        order(world, recipes[n as usize % recipes.len()], 1 + n % batches);
    }
}

/// Order `batches` of `recipe` at the shell and keep the book: a refused order
/// leaves the hold as it was.
fn order(world: &mut World, recipe: &str, batches: u32) {
    let before = kit::hold_stock(world);
    let accepted = kit::sh(world, &format!("craft {recipe} {batches}"));
    let same = kit::hold_stock(world) == before;
    let mut orders = world.resource_mut::<Orders>();
    if accepted {
        *orders.placed.entry(recipe.into()).or_default() += batches;
        return;
    }
    orders.refused += 1;
    if !same {
        orders.leaks.push(format!("craft {recipe} {batches}"));
    }
}

/// Cancel the newest order in the queue.
fn cancel_the_last(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    let last = world
        .get::<ShipCraftQueue>(player)
        .and_then(|queue| queue.steps.iter().rfind(|step| step.is_top()))
        .map(|step| step.id);
    if let Some(step) = last {
        world.trigger(CraftJobCancelRequest {
            entity: player,
            step,
        });
    }
}

fn crafted(world: &World, recipe: &str) -> u32 {
    world
        .resource::<kit::Crafted>()
        .0
        .get(&recipe.into())
        .copied()
        .unwrap_or(0)
}

/// Fill the hold up with ore to its shares, and book what went in.
fn give_ore(world: &mut World) {
    let items = world.resource::<GameItems>().clone();
    let Some(player) = the_player(world) else {
        return;
    };
    for (kind, (ore, tenths)) in ORES.into_iter().enumerate() {
        let ore = ItemDesignId::from(ore);
        let Some(mut hold) = world.get_mut::<ShipInventory>(player) else {
            return;
        };
        let unit = items.design(&ore).mass_g;
        let share = hold.capacity_g() / 10 * tenths / unit;
        let units = share
            .saturating_sub(hold.count(&ore))
            .min(hold.free_g(&items) / unit);
        if units > 0 {
            hold.add(&items, &ore, units);
            world.resource_mut::<Given>().0[kind] += f64::from(units);
        }
    }
    mark(world, "ore given");
}

/// Empty the hold, and book what went out.
fn relieve(world: &mut World) {
    let worth = ore_worth(world);
    let mut out = Ore::default();
    for (item, count) in kit::hold_stock(world) {
        let ore = worth.get(&item).copied().unwrap_or_default();
        for kind in 0..4 {
            out[kind] += ore[kind] * f64::from(count);
        }
    }
    kit::load_the_hold(world, &[]);
    let mut given = world.resource_mut::<Given>();
    for (given, out) in given.0.iter_mut().zip(out) {
        *given -= out;
    }
}

/// What one unit of each item takes in ore, by the recipes of the catalog.
fn ore_worth(world: &World) -> BTreeMap<ItemDesignId, Ore> {
    let mut worth: BTreeMap<ItemDesignId, Ore> = BTreeMap::new();
    for (kind, (ore, _)) in ORES.into_iter().enumerate() {
        let mut one = Ore::default();
        one[kind] = 1.0;
        worth.insert(ore.into(), one);
    }
    let recipes = world.resource::<GameRecipes>();
    // Each pass prices at least one more level.
    for _ in 0..10 {
        for recipe in recipes.item_recipes() {
            let mut sum = Ore::default();
            let priced = recipe.inputs.iter().all(|(item, count)| {
                let Some(ore) = worth.get(item) else {
                    return false;
                };
                for kind in 0..4 {
                    sum[kind] += ore[kind] * f64::from(*count);
                }
                true
            });
            if priced {
                let made = f64::from(recipe.output_count());
                worth.insert(recipe.output_item().clone(), sum.map(|ore| ore / made));
            }
        }
    }
    worth
}

/// The ore in the hold and in the queue is the ore that was given.
fn the_ore_adds_up(world: &mut World) -> Result<String, String> {
    let worth = ore_worth(world);
    let mut stock = kit::hold_stock(world);
    let queued = the_player(world).and_then(|player| world.get::<ShipCraftQueue>(player));
    if let Some(queue) = queued {
        for step in &queue.steps {
            stock.extend(step.held.iter().map(|(item, count)| (item.clone(), *count)));
        }
    }
    let mut here = Ore::default();
    let mut unpriced = Vec::new();
    for (item, count) in &stock {
        let Some(ore) = worth.get(item) else {
            unpriced.push(item.to_string());
            continue;
        };
        for kind in 0..4 {
            here[kind] += ore[kind] * f64::from(*count);
        }
    }
    let given = world.resource::<Given>().0;
    let off = (0..4)
        .map(|kind| (here[kind] - given[kind]).abs())
        .fold(0.0, f64::max);
    let batches: u32 = world.resource::<kit::Crafted>().0.values().sum();
    let line = format!(
        "{here:.1?} units of ore here, {given:.1?} given, {batches} batches done, \
         unpriced {unpriced:?}"
    );
    mark(world, line.clone());
    kit::claim(off <= SLACK && unpriced.is_empty() && batches > 0, line)
}
