//! drill_craft_ammo_war: rounds and torpedoes crafted, loaded and shot off.
//!
//! A patrol picket stands in open space with ore in its hold and empties its
//! magazines while the craft queue makes the next ones. Hull damage is healed
//! with repair kits the same queue makes. Every round that went into a
//! magazine has to have come out of the hold. What it is after is a reload
//! that loads what is not there, one that spends without loading, and a queue
//! that starves the guns or is starved by them.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::prelude::*;

const ROLE: &str = "base/military";
/// The game clock's speed: a torpedo takes minutes of queue.
const RUSH: f32 = 3.0;
const ROUND: &str = "base/PdcRound";
const TORPEDO: &str = "base/Torpedo";
const KIT: &str = "base/RepairKit";

/// What the hold is stocked with: material for rounds, torpedoes and kits.
const MATERIAL: [(&str, u32); 7] = [
    ("base/IronPlate", 12),
    ("base/Graphite", 12),
    ("base/Steel", 4),
    ("base/Nozzle", 2),
    ("base/Circuit", 2),
    ("base/Mechanism", 2),
    ("base/Panel", 2),
];

/// The parts of two torpedoes and nothing else.
const TORPEDO_PARTS: [(&str, u32); 4] = [
    ("base/Steel", 4),
    ("base/Nozzle", 2),
    ("base/Circuit", 2),
    ("base/Mechanism", 2),
];

/// What went in and out of the hold, per ammunition item.
#[derive(Resource, Default)]
struct Ammo {
    /// Rounds the player's magazines took.
    loaded: BTreeMap<ItemDesignId, u32>,
    /// Rounds the drill put into the hold.
    given: BTreeMap<ItemDesignId, u32>,
}

/// What came of the consumables used.
#[derive(Resource, Default)]
struct Kits {
    started: u32,
    refused: BTreeMap<String, u32>,
    healed: f32,
    last_health: Option<f32>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_craft_ammo_war",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Ammo>();
        app.init_resource::<Kits>();
        app.add_observer(count_the_reloads);
        app.add_systems(Update, count_the_kits.after(ConsumableSystems));
        kit::watch_the_crafts(app);
    })
    .act("docked, no fight", 15.0, kit::watch_the_nodes)
    .act("craft a first load", 45.0, |world, beat| {
        if beat.every(1.0) {
            keep_crafting(world, beat.count(1.0));
        }
    })
    .enter(|world| {
        kit::know_everything(world);
        kit::go_to_open_space(world);
        restock(world, &[]);
        kit::warp(world, RUSH);
    })
    .check("the queue made rounds", |world| {
        let batches = crafted(world, "base/pdc_round");
        let aboard = kit::held(world, &ROUND.into());
        kit::claim(
            batches >= 2 && aboard > 0,
            format!("{batches} batches of rounds, {aboard} aboard"),
        )
    })
    .act("shoot what was made", 60.0, |world, beat| {
        kit::shoot(world, beat.t % 6.0 < 3.0);
        if beat.every(1.0) {
            keep_crafting(world, beat.count(1.0));
            hold_still(world);
        }
    })
    .check("every loaded round left the hold", the_rounds_add_up)
    .act("shoot faster than the queue", 60.0, |world, beat| {
        // Longer bursts than the material lasts for: the guns run dry.
        kit::shoot(world, beat.t % 10.0 < 7.0);
        if beat.every(1.0) {
            keep_crafting(world, beat.count(1.0));
            hold_still(world);
        }
        if beat.every(20.0) {
            restock(world, &MATERIAL);
        }
    })
    .enter(|world| report(world, "after the first load"))
    .check("the rounds still add up", the_rounds_add_up)
    .act("patch it up under fire", 60.0, |world, beat| {
        kit::shoot(world, beat.t % 6.0 < 3.0);
        if beat.every(1.0) {
            keep_crafting(world, beat.count(1.0));
            use_a_kit(world);
            hold_still(world);
        }
        if beat.every(5.0) {
            graze_the_hull(world);
        }
        if beat.every(20.0) {
            let mut stock = vec![(KIT, 4)];
            stock.extend(MATERIAL);
            restock(world, &stock);
        }
    })
    .enter(|world| report(world, "after the long bursts"))
    .check("repair kits heal and one runs at a time", |world| {
        let kits = world.resource::<Kits>();
        let read = format!(
            "{} kits ran and healed {:.0} HP, refused {:?}",
            kits.started, kits.healed, kits.refused
        );
        kit::claim(
            kits.started >= 3 && kits.healed > 0.0 && kits.refused.contains_key("Running"),
            read,
        )
    })
    .act("the last torpedoes", 50.0, |world, beat| {
        kit::shoot(world, beat.t % 8.0 < 1.0);
        if beat.every(1.0) {
            kit::sh(world, "craft base/torpedo 1");
            hold_still(world);
        }
    })
    .enter(|world| {
        report(world, "after the kits");
        restock(world, &TORPEDO_PARTS);
    })
    .check("crafted torpedoes reached the tube", |world| {
        let batches = crafted(world, "base/torpedo");
        let loaded = loaded(world, TORPEDO);
        kit::claim(
            batches >= 2 && loaded >= 2,
            format!("{batches} torpedoes crafted, {loaded} loaded"),
        )
    })
    .act("cease fire", 25.0, |world, beat| {
        kit::hold_fire(world);
        if beat.every(1.0) {
            hold_still(world);
        }
    })
    .check("everything loaded was given or crafted", the_rounds_add_up)
    .check("no round is left in the air", kit::no_round_flies)
    .check("one player ship flies", kit::one_player_flies)
    .hold("real time again", 10.0)
    .enter(|world| {
        kit::warp(world, 1.0);
        report(world, "at the end");
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .run()
}

/// Whether the section belongs to the player's hull.
fn is_the_players(
    section: Entity,
    parents: &Query<&ChildOf>,
    players: &Query<(), With<PlayerSpaceshipMarker>>,
) -> bool {
    parents
        .iter_ancestors(section)
        .any(|above| players.contains(above))
}

fn count_the_reloads(
    landed: On<SectionReloadLanded>,
    reloads: Query<&SectionReload>,
    parents: Query<&ChildOf>,
    players: Query<(), With<PlayerSpaceshipMarker>>,
    mut ammo: ResMut<Ammo>,
) {
    let Ok(reload) = reloads.get(landed.entity) else {
        return;
    };
    if is_the_players(landed.entity, &parents, &players) {
        *ammo.loaded.entry(reload.item.clone()).or_default() += landed.rounds;
    }
}

fn count_the_kits(
    mut uses: MessageReader<ConsumableUsed>,
    players: Query<Entity, With<PlayerSpaceshipMarker>>,
    sections: Query<(&Health, &ChildOf), With<SectionMarker>>,
    running: Query<(), (With<PlayerSpaceshipMarker>, With<ShipConsumableEffect>)>,
    mut kits: ResMut<Kits>,
) {
    for used in uses.read() {
        match &used.outcome {
            ConsumableOutcomeType::Started => kits.started += 1,
            ConsumableOutcomeType::Refused(reason) => {
                *kits.refused.entry(format!("{reason:?}")).or_default() += 1;
            }
        }
    }
    let Ok(player) = players.single() else {
        return;
    };
    let health: f32 = sections
        .iter()
        .filter(|(_, parent)| parent.parent() == player)
        .map(|(health, _)| health.current)
        .sum();
    if let Some(last) = kits.last_health.replace(health) {
        if !running.is_empty() && health > last {
            kits.healed += health - last;
        }
    }
}

/// Order the next load while the queue is short.
fn keep_crafting(world: &mut World, n: u32) {
    if kit::crafts_queued(world) >= 3 {
        return;
    }
    let recipe = [
        "base/pdc_round",
        "base/pdc_round",
        "base/torpedo",
        "base/repair_kit",
    ][n as usize % 4];
    kit::sh(world, &format!("craft {recipe} 1"));
}

/// Take the hold back to `stock` with the ammunition in it now, so the book of
/// rounds holds across the restock. The first one also throws the ammunition
/// of the start role out: the guns live off the queue alone.
fn restock(world: &mut World, stock: &[(&str, u32)]) {
    let material = if stock.is_empty() {
        &MATERIAL[..]
    } else {
        stock
    };
    let first = world.resource::<Ammo>().given.is_empty();
    let kept: Vec<(ItemDesignId, u32)> = [ROUND, TORPEDO]
        .into_iter()
        .map(|item| {
            let item = ItemDesignId::from(item);
            let held = if first { 0 } else { kit::held(world, &item) };
            (item, held)
        })
        .collect();
    let mut all: Vec<(&str, u32)> = kept
        .iter()
        .map(|(item, count)| (item.as_str(), *count))
        .collect();
    all.extend_from_slice(material);
    kit::load_the_hold(world, &all);
    if first {
        let mut ammo = world.resource_mut::<Ammo>();
        for (item, count) in kept {
            ammo.given.insert(item, count);
        }
        ammo.loaded.clear();
    }
}

/// Rounds given and crafted are in the hold or went into a magazine.
fn the_rounds_add_up(world: &mut World) -> Result<String, String> {
    let mut lines = Vec::new();
    let mut right = true;
    for (item, recipe) in [(ROUND, "base/pdc_round"), (TORPEDO, "base/torpedo")] {
        let made = {
            let recipes = world.resource::<GameRecipes>();
            recipes.design(&recipe.into()).output_count()
        };
        let running = done_in_the_queue(world, recipe);
        let crafted = (crafted(world, recipe) + running) * made;
        let id = ItemDesignId::from(item);
        let given = world
            .resource::<Ammo>()
            .given
            .get(&id)
            .copied()
            .unwrap_or(0);
        let (held, loaded) = (kit::held(world, &id), loaded(world, item));
        right &= given + crafted == held + loaded && loaded > 0;
        lines.push(format!(
            "{item}: {given} given + {crafted} crafted, {held} aboard + {loaded} loaded"
        ));
    }
    let line = lines.join("; ");
    mark(world, line.clone());
    kit::claim(right, line)
}

/// Batches of `recipe` that are done in steps still queued.
fn done_in_the_queue(world: &World, recipe: &str) -> u32 {
    the_player(world)
        .and_then(|player| world.get::<ShipCraftQueue>(player))
        .map_or(0, |queue| {
            queue
                .steps
                .iter()
                .filter(|step| step.is_top() && step.recipe.as_str() == recipe)
                .map(|step| step.done)
                .sum()
        })
}

fn crafted(world: &World, recipe: &str) -> u32 {
    world
        .resource::<kit::Crafted>()
        .0
        .get(&recipe.into())
        .copied()
        .unwrap_or(0)
}

fn loaded(world: &World, item: &str) -> u32 {
    world
        .resource::<Ammo>()
        .loaded
        .get(&ItemDesignId::from(item))
        .copied()
        .unwrap_or(0)
}

/// Take a little health off every hull section, never the last of it.
fn graze_the_hull(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    for section in live_ship_sections(world, player) {
        if let Some(mut health) = world.get_mut::<Health>(section) {
            health.current = health.current.min(health.max * 0.7);
        }
    }
}

fn use_a_kit(world: &mut World) {
    if let Some(ship) = the_player(world) {
        world.write_message(ConsumableUseRequest {
            ship,
            item: KIT.into(),
        });
    }
}

/// Take the recoil's drift off the hull, or it leaves its sector.
fn hold_still(world: &mut World) {
    if let Some(player) = the_player(world) {
        kit::steady(world, &[player]);
    }
}

fn report(world: &mut World, when: &str) {
    let queued = kit::crafts_queued(world);
    let line = {
        let ammo = world.resource::<Ammo>();
        let crafted = &world.resource::<kit::Crafted>().0;
        format!(
            "{when}: loaded {:?}, crafted {crafted:?}, {queued} steps queued",
            ammo.loaded
        )
    };
    mark(world, line);
}
