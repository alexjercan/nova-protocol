//! drill_wreck_salvage: twenty ships broken up, and the wrecks turned to parts.
//!
//! Ships with ore in the hold are killed one section at a time, and each has
//! to leave its ore and the parts of its sections in canisters. Four empty
//! haulers then clear those canisters away. After that the player docks at
//! one looted derelict after another and strips it to the last section, leaves
//! a strip half done and comes back to it, and tries one with a full hold.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use drill::{
    encounter_range::{berth_and_dock, the_player},
    kit, mark, Beat, Boot, Drill,
};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{
    nova_debug::harness::pose_camera, nova_events::engine::GameEvent,
    nova_interface::inventory::HullStripCommand, prelude::*,
};

const NAME: &str = "drill_wreck_salvage";
const ORE: &str = "base/StoneOre";
/// The ships that are broken up, in turn, and the ore in the hold of each.
const DOOMED: [&str; 4] = [
    "base/interceptor",
    "base/raider",
    "base/light_freighter",
    "base/mining_tug",
];
const ORE_ABOARD: u32 = 12;
const ROUNDS: u32 = 5;
/// Seconds to break one round of ships.
const BREAK: f32 = 14.0;
const PITCH: f32 = 400.0;
const SCRAPPERS: usize = 4;
/// Seconds a scrapper stands at one place, and how far below the canister: the
/// intake pulls at 8 m/s.
const STOP: f32 = 8.0;
/// Canisters this close together are one place.
const HEAP: Meters = Meters(60.0);
const UNDER: Meters3 = Meters3::new(0.0, -30.0, 0.0);
/// Sections of a derelict that a strip takes, and what is in its hold.
const SPINE: u32 = 7;
const LOOT: u32 = 6;
const CREDITS: u32 = 50;
/// Seconds of one strip that is cut short, and of one that finds no room.
const CUT: f32 = 13.0;
const CROWD: f32 = 10.0;

#[derive(Resource, Default)]
struct Books {
    /// Units born in canisters, and units in canisters that broke, by item.
    born: BTreeMap<String, u32>,
    broken: BTreeMap<String, u32>,
    canisters: u32,
    /// Ships sent to the breaker, by id.
    doomed: BTreeSet<String>,
    /// Ore afloat, and canisters, when the scrappers began.
    ore: u32,
    floating: usize,
    stored: BTreeMap<String, u32>,
    marks: [Option<Meters3>; SCRAPPERS],
    /// Strips begun and brought to an end, sections taken and their parts.
    begun: u32,
    whole: u32,
    sections: u32,
    parts: BTreeMap<String, u32>,
    /// Rounds of the last two acts, and those that went as they should.
    rounds: u32,
    right: u32,
    /// Sections taken and sections standing when a cut round began.
    from: (u32, usize),
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Books>();
            keep_the_books(app);
            // Without them a destroyed ship leaves nothing of its hold.
            kit::play_by_the_world_rules(app);
        })
        .hold("the breaker's yard", 6.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 1_300.0, 2_200.0), Meters3::ZERO);
        })
        .act(
            "ships broken up",
            ROUNDS as f32 * BREAK + 4.0,
            break_the_ships,
        )
        .check("every ship left its cargo and its parts", |world| {
            let standing = kit::hulls_named(world, "doomed_").len();
            let books = world.resource::<Books>();
            let sent = books.doomed.len() as u32;
            let ore = books.born.get(ORE).copied().unwrap_or(0);
            let parts: u32 = books.born.values().sum::<u32>() - ore;
            let read = format!(
                "{sent} ships, {standing} stand, {} canisters with {ore} ore and {parts} parts",
                books.canisters
            );
            let ok = sent == ROUNDS * DOOMED.len() as u32
                && standing == 0
                && ore == sent * ORE_ABOARD
                && parts >= sent * 5;
            kit::claim(ok, read)
        })
        .act("the scrap is gathered", 120.0, gather_the_scrap)
        .enter(|world| {
            let ore = ore_afloat(world);
            let floating = kit::count::<With<CargoCanister>>(world);
            let mut books = world.resource_mut::<Books>();
            books.broken.clear();
            books.ore = ore;
            books.floating = floating;
        })
        .check("the scrap is in the holds", |world| {
            store_the_scrap(world);
            let afloat = ore_afloat(world);
            let left = kit::count::<With<CargoCanister>>(world);
            let books = world.resource::<Books>();
            let stored = books.stored.get(ORE).copied().unwrap_or(0);
            let broken = books.broken.get(ORE).copied().unwrap_or(0);
            let read = format!(
                "{left} of {} canisters left, ore {} at the start, {stored} stored, \
                 {afloat} afloat, {broken} lost",
                books.floating, books.ore
            );
            let ok = left * 2 <= books.floating && books.ore == stored + afloat + broken;
            kit::claim(ok && stored > 0, read)
        })
        .act("derelicts stripped whole", 130.0, |world, beat| {
            strip_a_derelict(world, beat);
            if beat.every(20.0) {
                let books = world.resource::<Books>();
                let read = format!(
                    "{} derelicts gone, {} sections",
                    books.whole, books.sections
                );
                mark(world, read);
            }
        })
        .enter(clear_the_yard)
        .check("each strip took every section", |world| {
            let taken = the_player(world)
                .and_then(|player| world.get::<HullStripJob>(player))
                .map_or(0, |job| job.taken);
            let books = world.resource::<Books>();
            let read = format!(
                "{} begun, {} whole, {} sections, {taken} of them off the last",
                books.begun, books.whole, books.sections
            );
            let ok = books.whole >= 3
                && books.begun <= books.whole + 1
                && books.sections == books.whole * SPINE + taken;
            kit::claim(ok, read)
        })
        .check("the loot and the parts are in the hold", |world| {
            let books = world.resource::<Books>();
            let mut due = books.parts.clone();
            *due.entry(ORE.to_string()).or_default() += books.begun * LOOT;
            let paid = books.begun * CREDITS;
            let parts: u32 = books.parts.values().sum();
            let player = the_player(world);
            let held: BTreeMap<String, u32> = player
                .and_then(|player| world.get::<ShipInventory>(player))
                .into_iter()
                .flat_map(ShipInventory::stacks)
                .map(|(item, count)| (item.as_str().to_string(), count))
                .collect();
            let purse = player
                .and_then(|player| world.get::<ShipCredits>(player))
                .map_or(0, |credits| credits.0);
            let read = format!("due {due:?} and {paid} cr, held {held:?} and {purse} cr");
            kit::claim(held == due && purse == paid && parts >= 10, read)
        })
        .act("a strip cut short", 3.0 * CUT, cut_the_strip_short)
        .enter(clear_the_yard)
        .check("a cut strip keeps what it took", |world| {
            let books = world.resource::<Books>();
            let read = format!(
                "{} of {} rounds right, {} sections, {} derelicts gone",
                books.right, books.rounds, books.sections, books.whole
            );
            let ok = books.rounds == 3 && books.right == 3 && books.whole == 0;
            kit::claim(ok, read)
        })
        .act("no room for the loot", 3.0 * CROWD, crowd_the_hold)
        .enter(clear_the_yard)
        .check("a full hold refuses the strip", |world| {
            let books = world.resource::<Books>();
            let read = format!(
                "{} of {} looks right, {} strips begun",
                books.right, books.rounds, books.begun
            );
            let ok = books.rounds == 6 && books.right == 6 && books.begun == 3;
            kit::claim(ok, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![kit::armed_player(
        world,
        "player",
        "base/salvage_hauler",
        Meters3::new(0.0, 0.0, 4_000.0),
    )];
    objects.extend((0..SCRAPPERS).map(|i| {
        kit::drifter(
            &format!("scrapper_{i}"),
            "base/salvage_hauler",
            Meters3::new(i as f32 * 400.0, -2_000.0, 0.0),
        )
    }));
    kit::void_scene(world, NAME, objects)
}

fn keep_the_books(app: &mut App) {
    app.add_observer(
        |born: On<Add<CargoCanister>>, all: Query<&CargoCanister>, mut books: ResMut<Books>| {
            if let Ok(canister) = all.get(born.entity) {
                books.canisters += 1;
                enter(&mut books.born, canister);
            }
        },
    );
    app.add_observer(
        |broken: On<Add<HealthZeroMarker>>,
         all: Query<&CargoCanister>,
         mut books: ResMut<Books>| {
            if let Ok(canister) = all.get(broken.entity) {
                enter(&mut books.broken, canister);
            }
        },
    );
    app.add_observer(|_: On<Add<HullStripJob>>, mut books: ResMut<Books>| books.begun += 1);
    app.add_observer(|_: On<HullStrippedWhole>, mut books: ResMut<Books>| books.whole += 1);
    app.add_observer(|event: On<GameEvent>, mut books: ResMut<Books>| {
        if event.name() != "onstripped" {
            return;
        }
        books.sections += 1;
        let data = event.info().data.clone().unwrap_or_default();
        for (item, count) in data["parts"].as_object().into_iter().flatten() {
            *books.parts.entry(item.clone()).or_default() += count.as_u64().unwrap_or(0) as u32;
        }
    });
}

fn enter(page: &mut BTreeMap<String, u32>, canister: &CargoCanister) {
    for (item, count) in canister.stacks() {
        *page.entry(item.as_str().to_string()).or_default() += count;
    }
}

/// Every round a new row of ships comes in, and loses a section of each hull
/// and of each piece several times a second until nothing stands.
fn break_the_ships(world: &mut World, beat: Beat) {
    let n = beat.count(BREAK);
    if beat.every(BREAK) && n < ROUNDS {
        for (slot, design) in DOOMED.iter().enumerate() {
            let at = Meters3::new((slot as f32 - 1.5) * PITCH, 0.0, (n as f32 - 2.0) * PITCH);
            let id = format!("doomed_{n}_{slot}");
            // The crewed ones also go through the drop of a beaten crew.
            let mut ship = if slot % 2 == 0 {
                kit::drifter(&id, design, at)
            } else {
                kit::ai_ship(&id, design, Allegiance::Neutral, at)
            };
            if let ScenarioObjectKind::Spaceship(config) = &mut ship.kind {
                config.inventory = ShipInventoryStock::new([(ORE.into(), ORE_ABOARD)]);
            }
            kit::spawn(world, &ship);
            world.resource_mut::<Books>().doomed.insert(id);
        }
        let books = world.resource::<Books>();
        let read = format!("{} canisters so far", books.canisters);
        mark(world, read);
    }
    if beat.t % BREAK < 1.0 || !beat.every(0.1) {
        return;
    }
    let ids: Vec<String> = world.resource::<Books>().doomed.iter().cloned().collect();
    for id in ids {
        let hull = kit::hull_named(world, &id);
        let bodies: Vec<Entity> = hull.into_iter().chain(kit::pieces_of(world, &id)).collect();
        for body in bodies {
            let sections = live_ship_sections(world, body);
            let n = kit::next_number(world);
            if let Some(section) = kit::pick(&sections, n, 3) {
                kit::kill(world, *section);
            }
        }
    }
}

/// Each scrapper stands with its mouth below the fullest heap of canisters
/// that no other stands at, for a while, then goes to the next one.
fn gather_the_scrap(world: &mut World, beat: Beat) {
    if beat.every(STOP) {
        let afloat: Vec<Meters3> = world
            .query_filtered::<&Transform, With<CargoCanister>>()
            .iter(world)
            .map(|at| Meters3::from_engine(at.translation))
            .collect();
        let mut heaps: Vec<(usize, Meters3)> = afloat
            .iter()
            .map(|at| {
                let near = afloat.iter().filter(|other| at.distance(**other) < HEAP);
                (near.count(), *at)
            })
            .collect();
        heaps.sort_by_key(|(near, _)| std::cmp::Reverse(*near));
        let mut marks: Vec<Meters3> = Vec::new();
        for (_, at) in &heaps {
            let taken = marks.iter().any(|mark| mark.distance(*at).get() < 250.0);
            if !taken && marks.len() < SCRAPPERS {
                marks.push(*at);
            }
        }
        for i in 0..SCRAPPERS {
            world.resource_mut::<Books>().marks[i] = marks.get(i).copied();
        }
        mark(world, format!("{} canisters afloat", afloat.len()));
    }
    let marks = world.resource::<Books>().marks;
    for (i, at) in marks.into_iter().enumerate() {
        let hull = kit::hull_named(world, &format!("scrapper_{i}"));
        if let (Some(hull), Some(at)) = (hull, at) {
            kit::set_the_mouth(world, hull, at + UNDER, Vec3::Y);
        }
    }
    if beat.every(1.0) {
        store_the_scrap(world);
    }
}

fn store_the_scrap(world: &mut World) {
    for hull in kit::hulls_named(world, "scrapper_") {
        let held = kit::empty_the_hold(world, hull);
        let mut books = world.resource_mut::<Books>();
        for (item, count) in held {
            *books.stored.entry(item).or_default() += count;
        }
    }
}

fn ore_afloat(world: &mut World) -> u32 {
    world
        .query::<&CargoCanister>()
        .iter(world)
        .flat_map(CargoCanister::stacks)
        .filter(|(item, _)| item.as_str() == ORE)
        .map(|(_, count)| count)
        .sum()
}

/// A dead hull to strip: a port, a spine behind it and two arms.
fn derelict(world: &mut World) {
    let n = kit::next_number(world);
    let spine = [
        "base/docking_port_section",
        "base/cargo_hull_section",
        "base/tank_hull_section",
        "base/reinforced_hull_section",
        "base/cargo_hull_section",
        "base/tank_hull_section",
        "base/reinforced_hull_section",
    ];
    let mut specs: Vec<SectionSpec> = spine
        .iter()
        .enumerate()
        .map(|(i, part)| SectionSpec::new(format!("spine_{i}"), *part, Vec3::Z * i as f32))
        .collect();
    for (i, side) in [Vec3::X, Vec3::NEG_X].into_iter().enumerate() {
        specs.push(SectionSpec::new(
            format!("arm_{i}"),
            "base/reinforced_hull_section",
            Vec3::Z * 3.0 + side,
        ));
    }
    // Turn by turn on the two sides, away from where the last one was.
    let side = if n.is_multiple_of(2) { 500.0 } else { -500.0 };
    let mut hull = kit::built_ship(
        world,
        &format!("derelict_{n}"),
        Allegiance::Neutral,
        SpaceshipController::None,
        Meters3::new(side, 0.0, 2_500.0),
        &specs,
    );
    if let ScenarioObjectKind::Spaceship(config) = &mut hull.kind {
        config.lootable = true;
        config.inventory = ShipInventoryStock::new([(ORE.into(), LOOT)]);
        config.credits = CREDITS;
    }
    kit::spawn(world, &hull);
}

/// Bring the player to the derelict that stands: a new one if there is none.
/// Its arms are shot off first, and their parts have to come with the port.
/// Gives the derelict once the player is docked at it.
fn dock_at_a_derelict(world: &mut World, beat: Beat) -> Option<Entity> {
    let player = the_player(world)?;
    let Some(hull) = kit::hulls_named(world, "derelict_").first().copied() else {
        // Now and then only: the one that was asked for comes a frame later.
        if beat.every(1.0) {
            derelict(world);
        }
        return None;
    };
    if world.get::<DockedShip>(player).is_some() {
        return Some(hull);
    }
    for arm in ["arm_0", "arm_1"] {
        if let Some(arm) = kit::part_named(world, hull, arm) {
            kit::kill(world, arm);
        }
    }
    let port = kit::part_named(world, hull, "spine_0").is_some();
    if port && kit::count::<With<DockedPort>>(world) == 0 {
        berth_and_dock(world, hull);
    }
    None
}

fn strips(world: &World) -> bool {
    the_player(world).is_some_and(|player| world.get::<HullStripJob>(player).is_some())
}

fn strip_a_derelict(world: &mut World, beat: Beat) {
    if dock_at_a_derelict(world, beat).is_some() && !strips(world) && beat.every(0.5) {
        world.write_message(HullStripCommand);
    }
}

fn cast_off(world: &mut World) {
    if let Some(player) = the_player(world) {
        if world.get::<DockedShip>(player).is_some() {
            world.trigger(DockingReleaseRequest { entity: player });
        }
    }
}

/// An empty hold, an empty purse, no wreck and new books.
fn clear_the_yard(world: &mut World) {
    cast_off(world);
    world.flush();
    for wreck in kit::hulls_named(world, "derelict_") {
        world.despawn(wreck);
    }
    for canister in kit::all::<With<CargoCanister>>(world) {
        world.despawn(canister);
    }
    for hull in kit::hulls_named(world, "scrapper_") {
        world.despawn(hull);
    }
    if let Some(player) = the_player(world) {
        kit::empty_the_hold(world, player);
        world.entity_mut(player).insert(ShipCredits(0));
    }
    world.insert_resource(Books::default());
    pose_camera(
        world,
        Meters3::new(0.0, 400.0, 3_600.0),
        Meters3::new(0.0, 0.0, 2_500.0),
    );
}

/// Three times: dock, strip, let go in the middle, and count what stands.
fn cut_the_strip_short(world: &mut World, beat: Beat) {
    let into = beat.t % CUT;
    if into < 9.0 {
        let docked = dock_at_a_derelict(world, beat);
        if let (Some(hull), false) = (docked, strips(world)) {
            let standing = live_ship_sections(world, hull).len();
            let mut books = world.resource_mut::<Books>();
            books.from = (books.sections, standing);
            world.write_message(HullStripCommand);
        }
        return;
    }
    if kit::moment(beat, CUT, 9.5) {
        cast_off(world);
    }
    if kit::moment(beat, CUT, 11.5) {
        let hull = kit::hulls_named(world, "derelict_").first().copied();
        let standing = hull.map_or(0, |hull| live_ship_sections(world, hull).len());
        let stopped = !strips(world);
        let mut books = world.resource_mut::<Books>();
        let (sections, before) = books.from;
        let taken = (books.sections - sections) as usize;
        books.rounds += 1;
        books.right += u32::from(stopped && taken >= 1 && standing + taken == before);
        mark(
            world,
            format!("{before} sections, {taken} taken, {standing} left"),
        );
    }
}

/// Three times: a full hold gets nothing from the wreck, an empty one does.
fn crowd_the_hold(world: &mut World, beat: Beat) {
    let into = beat.t % CROWD;
    let hull = if into < 9.0 {
        dock_at_a_derelict(world, beat)
    } else {
        None
    };
    let Some(player) = the_player(world) else {
        return;
    };
    if kit::moment(beat, CROWD, 4.0) {
        kit::load_the_hold(world, &[(ORE, 10_000)]);
    }
    if kit::moment(beat, CROWD, 6.5) {
        kit::empty_the_hold(world, player);
    }
    if kit::moment(beat, CROWD, 4.5) || kit::moment(beat, CROWD, 7.0) {
        world.write_message(HullStripCommand);
    }
    for (at, begins) in [(6.0, false), (8.5, true)] {
        if !kit::moment(beat, CROWD, at) {
            continue;
        }
        let loot = hull
            .and_then(|hull| world.get::<ShipInventory>(hull))
            .map(|hold| hold.count(&ORE.into()));
        let runs = strips(world);
        let due = if begins { Some(0) } else { Some(LOOT) };
        let mut books = world.resource_mut::<Books>();
        books.rounds += 1;
        books.right += u32::from(runs == begins && loot == due);
        mark(
            world,
            format!("strip runs: {runs}, ore in the wreck {loot:?}"),
        );
    }
    if kit::moment(beat, CROWD, 9.0) {
        cast_off(world);
    }
    if kit::moment(beat, CROWD, 9.6) {
        for wreck in kit::hulls_named(world, "derelict_") {
            world.despawn(wreck);
        }
    }
}
