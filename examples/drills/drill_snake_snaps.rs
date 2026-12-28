//! drill_snake_snaps: long thin hulls broken in every way there is.
//!
//! A chain of hull blocks has one mate at each joint, so each block lost in it
//! is a cut through the whole ship. The drill cuts chains in the middle, in
//! five places at once, link by link from the tail, and through pieces that
//! are already off, and rams them with heavy blocks. After each round it reads
//! how many pieces the cuts made and counts the blocks that are left on them.
//! The rams come at four speeds, and the drill writes down what each speed
//! takes off a chain: plating, health of the links, links, pieces.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::ColliderOf;
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_snake_snaps";
/// Links of one chain: 400 m of hull.
const LINKS: usize = 40;
/// Chains side by side.
const CHAINS: u32 = 4;
/// Seconds one round takes: spawn, cut, let the pieces settle, read.
const ROUND: f32 = 4.0;
const CUT_AT: f32 = 1.5;
const READ_AT: f32 = 3.5;
/// How fast the rams come in, meters per second, a speed a round.
const RAM_SPEEDS: [f32; 4] = [80.0, 320.0, 900.0, 2000.0];
/// Seconds from the start of a ram to the hit, and the meters from the middle
/// of a chain to the middle of a ram that touches it.
const RAM_TIME: f32 = 0.8;
const RAM_TOUCH: f32 = 30.0;
/// Seconds from one link off the tail to the next.
const NIBBLE: f32 = 0.5;

/// What the cuts were due to do, and what they did.
#[derive(Resource, Default)]
struct Cuts {
    /// Chains cut and read.
    read: u32,
    /// Chains whose pieces and blocks came out as the cuts asked.
    right: u32,
    /// Pieces the cuts made in all.
    pieces: u32,
    /// Links taken off a tail, and chains seen one link shorter for it.
    nibbled: u32,
    shortened: u32,
    /// The chains before the ram, in the order of their number.
    whole: Vec<Shape>,
    /// What the rams of each of [`RAM_SPEEDS`] did.
    rams: [Rams; 4],
    /// Pieces cut again, and those that came apart.
    recut: u32,
    split: u32,
    /// The id every hull of this round starts with.
    tag: String,
}

/// What a chain is made of at one moment.
#[derive(Clone, Copy, Default)]
struct Shape {
    links: usize,
    health: f32,
    plates: usize,
    /// The health of the plating, which takes a blow before the links do.
    cladding: f32,
}

/// What the rams of one speed did to the chains they met.
#[derive(Clone, Copy, Default)]
struct Rams {
    chains: u32,
    /// Chains that lost plating, health or links.
    hurt: u32,
    /// Chains that came apart.
    broken: u32,
    links: usize,
    health: f32,
    plates: usize,
    /// The health of the plating, which takes a blow before the links do.
    cladding: f32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Cuts>();
            kit::keep_the_fire_log(app);
        })
        .hold("the chains whole", 12.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(350.0, 420.0, 900.0), Meters3::ZERO);
        })
        .act("cut in the middle", 68.0, |world, beat| {
            if beat.every(ROUND) {
                fresh_chains(world);
            }
            if kit::moment(beat, ROUND, CUT_AT) {
                cut_all(world, 1);
            }
            if kit::moment(beat, ROUND, READ_AT) {
                read_all(world, 1);
            }
        })
        .check("one cut makes one piece", cuts_came_out)
        .act("cut in five places", 60.0, |world, beat| {
            let cuts = 2 + beat.count(ROUND) as usize % 4;
            if beat.every(ROUND) {
                fresh_chains(world);
            }
            if kit::moment(beat, ROUND, CUT_AT) {
                cut_all(world, cuts);
            }
            if kit::moment(beat, ROUND, READ_AT) {
                read_all(world, cuts);
            }
        })
        .check("each cut makes a piece", cuts_came_out)
        .act("nibbled from the tail", 60.0, |world, beat| {
            if beat.every(15.0) {
                fresh_chains(world);
            }
            // The chains stand a second before the first bite.
            if beat.t % 15.0 > 1.0 && beat.every(NIBBLE) {
                nibble(world);
            }
        })
        .check("a tail link leaves nothing behind", |world| {
            let pieces = kit::count::<With<ShipWreckFragmentMarker>>(world);
            let cuts = world.resource::<Cuts>();
            let read = format!(
                "{} links off, {} chains seen shorter by one, {pieces} pieces",
                cuts.nibbled, cuts.shortened
            );
            kit::claim(
                cuts.nibbled > 100 && cuts.shortened == cuts.nibbled && pieces == 0,
                read,
            )
        })
        .act("rammed amidships", 60.0, |world, beat| {
            if beat.every(ROUND) {
                fresh_chains(world);
            }
            if kit::moment(beat, ROUND, 1.0) {
                ram_all(world, beat.count(ROUND));
            }
            if kit::moment(beat, ROUND, READ_AT) {
                read_the_rams(world, beat.count(ROUND));
            }
        })
        .check("every ram leaves its mark on the chain", |world| {
            let rams = world.resource::<Cuts>().rams;
            for (speed, did) in RAM_SPEEDS.iter().zip(rams) {
                mark(
                    world,
                    format!(
                        "rams at {speed} m/s: {} of {} chains hurt, {} broken, {} links, \
                         {:.0} link health, {} plates and {:.0} plate health lost",
                        did.hurt,
                        did.chains,
                        did.broken,
                        did.links,
                        did.health,
                        did.plates,
                        did.cladding
                    ),
                );
            }
            let chains: u32 = rams.iter().map(|did| did.chains).sum();
            let hurt: u32 = rams.iter().map(|did| did.hurt).sum();
            let broken: u32 = rams.iter().map(|did| did.broken).sum();
            kit::claim(
                chains > 20 && hurt == chains,
                format!("{hurt} of {chains} rammed chains hurt, {broken} broken"),
            )
        })
        .act("the pieces cut again", 48.0, |world, beat| {
            if beat.every(ROUND) {
                fresh_chains(world);
            }
            if kit::moment(beat, ROUND, 1.0) {
                cut_all(world, 1);
            }
            if kit::moment(beat, ROUND, 2.2) {
                cut_the_pieces(world);
            }
            if kit::moment(beat, ROUND, READ_AT) {
                read_the_pieces(world);
            }
        })
        .check("a piece splits like a hull", |world| {
            let cuts = world.resource::<Cuts>();
            let read = format!("{} of {} cut pieces split in two", cuts.split, cuts.recut);
            kit::claim(cuts.recut > 20 && cuts.split == cuts.recut, read)
        })
        .hold("unloaded", 15.0)
        .enter(|world| {
            let log = world.resource::<kit::FireLog>().read();
            mark(world, log);
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn berth(i: u32) -> Meters3 {
    Meters3::new(0.0, (i as f32 - 1.5) * 120.0, 0.0)
}

fn chain_id(tag: &str, i: u32) -> String {
    format!("{tag}{i}")
}

fn scene(world: &World) -> ScenarioConfig {
    let chains = (0..CHAINS)
        .map(|i| kit::chain(world, &chain_id("chain_0_", i), berth(i), LINKS))
        .collect();
    kit::void_scene(world, NAME, chains)
}

/// Take away what the last round left and hang four whole chains.
fn fresh_chains(world: &mut World) {
    kit::sweep(world);
    let tag = format!("chain_{}_", kit::next_number(world));
    for i in 0..CHAINS {
        let chain = kit::chain(world, &chain_id(&tag, i), berth(i), LINKS);
        kit::spawn(world, &chain);
    }
    world.resource_mut::<Cuts>().tag = tag;
}

/// The chains of this round that stand, with their ids.
fn chains(world: &mut World) -> Vec<(String, Entity)> {
    let tag = world.resource::<Cuts>().tag.clone();
    (0..CHAINS)
        .filter_map(|i| {
            let id = chain_id(&tag, i);
            kit::hull_named(world, &id).map(|hull| (id, hull))
        })
        .collect()
}

/// Kill `cuts` links of every chain, evenly spread and never two side by side.
fn cut_all(world: &mut World, cuts: usize) {
    for (_, hull) in chains(world) {
        for cut in 1..=cuts {
            let link = cut * LINKS / (cuts + 1);
            if let Some(link) = kit::part_named(world, hull, &format!("link_{link:03}")) {
                kit::kill(world, link);
            }
        }
    }
}

/// `cuts` cuts through a chain leave `cuts` pieces beside the hull, and every
/// link that was not killed on one of them.
fn read_all(world: &mut World, cuts: usize) {
    for (id, hull) in chains(world) {
        let pieces = kit::pieces_of(world, &id);
        let mut links = live_ship_sections(world, hull).len();
        for piece in &pieces {
            links += live_ship_sections(world, *piece).len();
        }
        let right = pieces.len() == cuts && links == LINKS - cuts;
        if !right {
            mark(
                world,
                format!(
                    "{id}: {cuts} cuts made {} pieces with {links} links",
                    pieces.len()
                ),
            );
        }
        let mut tally = world.resource_mut::<Cuts>();
        tally.read += 1;
        tally.right += u32::from(right);
        tally.pieces += pieces.len() as u32;
    }
}

fn cuts_came_out(world: &mut World) -> Result<String, String> {
    let cuts = world.resource::<Cuts>();
    let read = format!(
        "{} of {} chains came apart as cut, {} pieces in all",
        cuts.right, cuts.read, cuts.pieces
    );
    kit::claim(cuts.read > 40 && cuts.right == cuts.read, read)
}

/// Kill the last link of every chain and see that the chain is one shorter.
fn nibble(world: &mut World) {
    for (_, hull) in chains(world) {
        let mut links: Vec<(String, Entity)> = live_ship_sections(world, hull)
            .into_iter()
            .filter_map(|link| Some((world.get::<EntityId>(link)?.0.clone(), link)))
            .collect();
        links.sort();
        // Below a tenth of its health the hull collapses by itself.
        if links.len() <= LINKS / 5 {
            continue;
        }
        let before = links.len();
        if let Some((_, last)) = links.last() {
            kit::kill(world, *last);
        }
        let after = live_links(world, hull);
        let mut tally = world.resource_mut::<Cuts>();
        tally.nibbled += 1;
        tally.shortened += u32::from(after + 1 == before);
    }
}

/// The links of `hull` that still have health.
fn live_links(world: &mut World, hull: Entity) -> usize {
    live_ship_sections(world, hull)
        .into_iter()
        .filter(|link| {
            world
                .get::<Health>(*link)
                .is_some_and(|health| health.current > 0.0)
        })
        .count()
}

/// The speed of the rams of a round.
fn ram_speed(round: u32) -> usize {
    round as usize % RAM_SPEEDS.len()
}

/// Send a heavy block at the middle of every chain.
fn ram_all(world: &mut World, round: u32) {
    let tag = world.resource::<Cuts>().tag.clone();
    let speed = RAM_SPEEDS[ram_speed(round)];
    let whole = (0..CHAINS)
        .map(|i| shape_of(world, &chain_id(&tag, i)))
        .collect();
    world.resource_mut::<Cuts>().whole = whole;
    for i in 0..CHAINS {
        let side = if (round + i).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let away = RAM_TOUCH + speed * RAM_TIME;
        let from = berth(i) + Meters3::new(0.0, 0.0, side * away);
        let ram = kit::moving(
            kit::solid_block(world, &format!("ram_{tag}{i}"), from, IVec3::new(3, 3, 5)),
            MetersPerSecond3::new(0.0, 0.0, -side * speed),
        );
        kit::spawn(world, &ram);
    }
}

/// The links, their health and the plating of the chain `id`; nothing when it
/// is gone.
fn shape_of(world: &mut World, id: &str) -> Shape {
    let Some(hull) = kit::hull_named(world, id) else {
        return Shape::default();
    };
    let links = live_ship_sections(world, hull);
    let cladding: Vec<f32> = world
        .query_filtered::<(&ColliderOf, &Health), With<SectionFixture>>()
        .iter(world)
        .filter(|(of, _)| of.body == hull)
        .map(|(_, health)| health.current)
        .collect();
    Shape {
        links: links.len(),
        health: links
            .iter()
            .filter_map(|link| world.get::<Health>(*link))
            .map(|health| health.current)
            .sum(),
        plates: cladding.len(),
        cladding: cladding.iter().sum(),
    }
}

fn read_the_rams(world: &mut World, round: u32) {
    let (tag, whole) = {
        let cuts = world.resource::<Cuts>();
        (cuts.tag.clone(), cuts.whole.clone())
    };
    for (i, before) in (0..CHAINS).zip(whole) {
        let id = chain_id(&tag, i);
        let after = shape_of(world, &id);
        let broken = after.links == 0 || !kit::pieces_of(world, &id).is_empty();
        let links = before.links.saturating_sub(after.links);
        let health = before.health - after.health;
        let plates = before.plates.saturating_sub(after.plates);
        let cladding = before.cladding - after.cladding;
        let did = &mut world.resource_mut::<Cuts>().rams[ram_speed(round)];
        did.chains += 1;
        did.hurt += u32::from(links > 0 || health > 0.0 || cladding > 0.0);
        did.broken += u32::from(broken);
        did.links += links;
        did.health += health;
        did.plates += plates;
        did.cladding += cladding;
    }
}

/// Kill the middle link of each piece that is off.
fn cut_the_pieces(world: &mut World) {
    for (id, _) in chains(world) {
        for piece in kit::pieces_of(world, &id) {
            let mut links: Vec<(String, Entity)> = live_ship_sections(world, piece)
                .into_iter()
                .filter_map(|link| Some((world.get::<EntityId>(link)?.0.clone(), link)))
                .collect();
            links.sort();
            if let Some((_, middle)) = links.get(links.len() / 2) {
                kit::kill(world, *middle);
                world.resource_mut::<Cuts>().recut += 1;
            }
        }
    }
}

/// Each chain was cut once and its piece once more: two pieces a chain.
fn read_the_pieces(world: &mut World) {
    let tag = world.resource::<Cuts>().tag.clone();
    for i in 0..CHAINS {
        let pieces = kit::pieces_of(world, &chain_id(&tag, i)).len();
        world.resource_mut::<Cuts>().split += u32::from(pieces == 2);
    }
}
