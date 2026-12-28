//! drill_core_miner: rocks mined down to nothing, into holds that fill up.
//!
//! Fourteen rigs of four long beams stand round one rock and always cut what
//! is still solid. Small rocks go first, one after another, then a big one
//! down to its core, then a big one with holds that nobody empties. At last
//! crewed tugs mine out a rock on their own orders. Every corner cut has to be
//! in a hold or in a canister.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_core_miner";
const RIGS: u32 = 14;
const TUGS: u32 = 6;
/// From a rig to the middle of the rock. The beams reach past the middle.
const STANDOFF: Meters = Meters(170.0);
/// Nominal radii, meters: the surface stands about four times as far out.
const SMALL: [f32; 5] = [8.0, 10.0, 12.0, 14.0, 16.0];
const BIG: f32 = 25.0;
/// Seconds a rig cuts at one place.
const BITE: f32 = 0.8;
/// One ore weighs 10 kg.
const ORE_G: u32 = 10_000;
/// The last seconds of an act, when the beams are off and the ore settles.
const SETTLE: f32 = 10.0;

#[derive(Resource, Default)]
struct Mine {
    /// Rocks set up so far. The last one carries this number.
    set_up: u32,
    /// Ore taken out of full holds in this act.
    stored: u32,
    /// Times a hold was found full, by rig.
    full: [u32; RIGS as usize],
    /// The rocks of this act that were mined to nothing.
    gone: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Mine>();
            kit::keep_the_mine_log(app);
            kit::keep_the_order_log(app);
            app.add_observer(count_the_end);
        })
        .hold("the rigs in place", 8.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(320.0, 260.0, 420.0), Meters3::ZERO);
        })
        .act("small rocks one after another", 85.0, |world, beat| {
            cut(world, beat, 85.0, true, |n| SMALL[n as usize % SMALL.len()]);
        })
        .enter(|world| new_act(world, SMALL[0]))
        .check("small rocks were mined to nothing", |world| {
            let gone = world.resource::<Mine>().gone.len();
            kit::claim(gone >= 4, format!("{gone} rocks"))
        })
        .check("the ore of the small rocks agrees", books)
        .act("a big rock to its core", 120.0, |world, beat| {
            cut(world, beat, 120.0, true, |_| SMALL[0]);
        })
        .enter(|world| new_act(world, BIG))
        .check("the big rock was mined to nothing", |world| {
            let first = kit::read_rock(world, "core_big");
            let mine = world.resource::<Mine>();
            let gone = mine.gone.iter().any(|name| name == "core_big");
            let cut = world.resource::<kit::MineLog>().cut_of("rock");
            let read = format!(
                "{cut} corners cut, {} rocks gone, the big one now {first:?}",
                mine.gone.len()
            );
            kit::claim(gone && cut >= 5_000, read)
        })
        .check("every hold was filled again and again", |world| {
            let full = world.resource::<Mine>().full;
            let read = format!("times full by rig {full:?}");
            kit::claim(full.iter().all(|times| *times >= 3), read)
        })
        .check("the ore of the big rock agrees", books)
        .act("holds nobody empties", 60.0, |world, beat| {
            cut(world, beat, 60.0, false, |_| BIG);
        })
        .enter(|world| new_act(world, BIG))
        .check("full holds take no more", |world| {
            let rooms = rooms(world);
            let crated: u32 = world.resource::<kit::MineLog>().crated.values().sum();
            let read = format!("grams free by rig {rooms:?}, {crated} ore in canisters");
            let full = rooms.len() == RIGS as usize && rooms.iter().all(|room| *room < ORE_G);
            kit::claim(full && crated >= 500, read)
        })
        .check("the ore of the full holds agrees", books)
        .act("tugs on their own orders", 240.0, order_the_tugs)
        .enter(tug_act)
        .check("the tugs mined out a rock", |world| {
            let gone = world.resource::<Mine>().gone.len();
            let done = world.resource::<kit::OrderLog>().done_with("dig_");
            let cut = world.resource::<kit::MineLog>().cut_of("rock");
            let read = format!("{gone} rocks gone, {cut} corners, {done} orders on a rock");
            kit::claim(gone >= 1 && done >= 4, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<_> = (0..RIGS).map(|i| rig(world, i)).collect();
    objects.extend((0..TUGS).map(|i| {
        kit::ai_ship(
            &format!("tug_{i}"),
            "base/mining_tug",
            Allegiance::Neutral,
            kit::shell_point(i, TUGS, Meters(1_200.0)),
        )
    }));
    kit::void_scene(world, NAME, objects)
}

/// Four long beams before a hold for a hundred ore. A crewed ship cuts into
/// its own hold, so the rig has a pilot, and the drill holds it in place.
fn rig(world: &World, i: u32) -> ScenarioObjectConfig {
    let mut specs = Vec::new();
    for x in 0..2 {
        for y in 0..2 {
            let cell = |z: i32| Vec3::new(x as f32, y as f32, z as f32);
            specs.push(SectionSpec::new(
                format!("beam_{x}_{y}"),
                "base/long_mining_beam_section",
                cell(-1),
            ));
            for z in 0..3 {
                let part = if (x, y, z) == (0, 0, 0) {
                    "base/basic_controller_section"
                } else {
                    "base/cargo_hull_section"
                };
                specs.push(SectionSpec::new(format!("hold_{x}_{y}_{z}"), part, cell(z)));
            }
        }
    }
    kit::built_ship(
        world,
        &format!("rig_{i}"),
        Allegiance::Neutral,
        SpaceshipController::AI(AIControllerConfig {
            non_combatant: true,
            ..default()
        }),
        kit::shell_point(i, RIGS, STANDOFF),
        &specs,
    )
}

fn rock_name(world: &World) -> String {
    let n = world.resource::<Mine>().set_up;
    if n == 0 {
        "core_big".to_string()
    } else {
        format!("core_{n}")
    }
}

fn set_up(world: &mut World, radius: f32) {
    let name = rock_name(world);
    let rock = kit::rock_of(world, &name, "rock", Meters3::ZERO, Meters(radius));
    kit::spawn(world, &rock);
    mark(world, format!("{name}, nominal {radius:.0} m"));
}

fn clear_the_rocks(world: &mut World) {
    type Loose = Or<(
        With<AsteroidMarker>,
        With<CarvedChunkMarker>,
        With<CargoCanister>,
        With<MinedOreDrop>,
    )>;
    for body in kit::all::<Loose>(world) {
        world.despawn(body);
    }
}

/// Empty holds, new books and one rock. The first rock of an act is number
/// zero, which has a name of its own.
fn new_act(world: &mut World, radius: f32) {
    clear_the_rocks(world);
    for hull in kit::hulls_named(world, "") {
        cancel_ship_order(world, hull);
        kit::empty_the_hold(world, hull);
    }
    world.insert_resource(Mine::default());
    world.insert_resource(kit::MineLog::default());
    set_up(world, radius);
}

/// The rock of the round, or the next one once the last is gone and its ore
/// has left it.
fn stand_a_rock(world: &mut World, beat: Beat, next: impl Fn(u32) -> f32) {
    let name = rock_name(world);
    let gone = world.resource::<Mine>().gone.contains(&name);
    if gone && beat.every(0.5) && kit::count::<With<MinedOreDrop>>(world) == 0 {
        let n = {
            let mut mine = world.resource_mut::<Mine>();
            mine.set_up += 1;
            mine.set_up
        };
        for chunk in kit::all::<With<CarvedChunkMarker>>(world) {
            world.despawn(chunk);
        }
        set_up(world, next(n));
    }
}

/// All rigs cut. A full hold is emptied after 2 s when `empty` is set.
fn cut(world: &mut World, beat: Beat, secs: f32, empty: bool, next: impl Fn(u32) -> f32) {
    let on = beat.t < secs - SETTLE;
    if on {
        stand_a_rock(world, beat, next);
    }
    let name = rock_name(world);
    kit::pin_rock(world, &name, Vec3::new(0.05, 0.1, 0.0));
    let rigs = kit::hulls_named(world, "rig_");
    if beat.every(BITE) {
        for hull in &rigs {
            let Some(i) = rig_number(world, *hull) else {
                continue;
            };
            let from = kit::shell_point(i, RIGS, STANDOFF);
            let aim =
                solid_place(world, &name, from.to_engine().normalize(), i).unwrap_or(Vec3::ZERO);
            let turn = Transform::from_translation(from.to_engine())
                .looking_at(aim, Vec3::new(0.3, 1.0, 0.2))
                .rotation;
            kit::place(world, *hull, from, turn, MetersPerSecond3::ZERO);
        }
    }
    kit::steady(world, &rigs);
    kit::pull::<MiningSectionMarker, _>(world, &rigs, MiningSectionHeld(on));

    if beat.every(2.0) && empty {
        for hull in &rigs {
            unload(world, *hull);
        }
    }
    // One canister leaves the rock at a time, and only into free space.
    clear_canisters(world);
    if beat.every(15.0) {
        let rock = kit::read_rock(world, &name);
        let cut = world.resource::<kit::MineLog>().cut_of("rock");
        mark(world, format!("{name}: {rock:?}, {cut} corners in all"));
    }
}

/// Take the ore out of a hold with no room for one more.
fn unload(world: &mut World, hull: Entity) {
    let Some(i) = rig_number(world, hull) else {
        return;
    };
    let items = world.resource::<GameItems>().clone();
    let full = world
        .get::<ShipInventory>(hull)
        .is_some_and(|hold| hold.free_g(&items) < ORE_G);
    if full {
        let ore: u32 = kit::empty_the_hold(world, hull).values().sum();
        let mut mine = world.resource_mut::<Mine>();
        mine.stored += ore;
        mine.full[i as usize] += 1;
    }
}

fn rig_number(world: &World, hull: Entity) -> Option<u32> {
    let id = world.get::<EntityId>(hull)?;
    id.0.strip_prefix("rig_")?.parse().ok()
}

fn clear_canisters(world: &mut World) {
    for canister in kit::all::<With<CargoCanister>>(world) {
        world.despawn(canister);
    }
}

/// A place where the rock is still solid, in engine units, as near to the side
/// `towards` as a few throws find it. When every throw misses, the whole field
/// is searched.
fn solid_place(world: &mut World, id: &str, towards: Vec3, lane: u32) -> Option<Vec3> {
    let (_, node) = kit::rock_named(world, id)?;
    let frame = *world.get::<GlobalTransform>(node)?;
    let throw = kit::next_number(world);
    let field = world.get::<AsteroidField>(node)?.solid();
    let reach = field.half_extent();
    let side = frame.affine().inverse().transform_vector3(towards);
    let nearest = |places: Vec<Vec3>| {
        places
            .into_iter()
            .filter(|place| field.value_at(*place) < 0.0)
            .max_by(|a, b| a.dot(side).total_cmp(&b.dot(side)))
    };
    let thrown = (0..24)
        .map(|n| {
            let dice = |axis: u32| kit::dice(throw, lane * 100 + n * 3 + axis) * 2.0 - 1.0;
            Vec3::new(dice(0), dice(1), dice(2)) * reach
        })
        .collect();
    let found = nearest(thrown).or_else(|| {
        let half = field.resolution() as i32 / 2;
        let cells = (-half..=half)
            .flat_map(|x| (-half..=half).map(move |y| (x, y)))
            .flat_map(|(x, y)| (-half..=half).map(move |z| IVec3::new(x, y, z)))
            .map(|cell| cell.as_vec3() * field.cell_size())
            .collect();
        nearest(cells)
    })?;
    Some(frame.transform_point(found))
}

/// The free room of each rig, grams.
fn rooms(world: &mut World) -> Vec<u32> {
    let items = world.resource::<GameItems>().clone();
    kit::hulls_named(world, "rig_")
        .into_iter()
        .filter_map(|hull| Some(world.get::<ShipInventory>(hull)?.free_g(&items)))
        .collect()
}

/// The corners cut against the ore stored, in the holds and in canisters.
fn books(world: &mut World) -> Result<String, String> {
    let held: u32 = kit::hulls_named(world, "rig_")
        .into_iter()
        .filter_map(|hull| world.get::<ShipInventory>(hull))
        .flat_map(|hold| hold.stacks().map(|(_, count)| count).collect::<Vec<_>>())
        .sum();
    let log = world.resource::<kit::MineLog>();
    let cut = log.cut_of("rock");
    let crated: u32 = log.crated.values().sum();
    let stored = world.resource::<Mine>().stored;
    let read =
        format!("{cut} corners, {stored} ore unloaded, {held} in the holds, {crated} in canisters");
    kit::claim(cut >= 1_000 && cut == stored + held + crated, read)
}

/// The rigs stand far off, and the tugs come in to a small rock.
fn tug_act(world: &mut World) {
    let rigs = kit::hulls_named(world, "rig_");
    kit::pull::<MiningSectionMarker, _>(world, &rigs, MiningSectionHeld(false));
    for hull in rigs {
        world.despawn(hull);
    }
    new_act(world, SMALL[0]);
    world.insert_resource(kit::OrderLog::default());
    for hull in kit::hulls_named(world, "tug_") {
        let from = world
            .get::<EntityId>(hull)
            .and_then(|id| id.0.strip_prefix("tug_")?.parse().ok())
            .map(|i| kit::shell_point(i, TUGS, Meters(260.0)));
        if let Some(from) = from {
            let turn = kit::facing_the_middle(from);
            kit::place(world, hull, from, turn, MetersPerSecond3::ZERO);
        }
    }
}

/// Every tug has the order to mine the rock that stands, and an empty hold.
fn order_the_tugs(world: &mut World, beat: Beat) {
    stand_a_rock(world, beat, |_| SMALL[0]);
    let name = rock_name(world);
    let rock = kit::body_named(world, &name);
    for (i, hull) in kit::hulls_named(world, "tug_").into_iter().enumerate() {
        let key = format!("dig_{name}_{i}");
        let under_way = world
            .get::<ShipHelmOrder>(hull)
            .is_some_and(|order| order.key == key);
        if let (Some(rock), false) = (rock, under_way) {
            kit::helm(world, hull, &key, ShipOrderDirective::Mine { rock });
        }
        if beat.every(1.0) {
            let ore: u32 = kit::empty_the_hold(world, hull).values().sum();
            world.resource_mut::<Mine>().stored += ore;
        }
    }
    // One canister leaves the rock at a time, and only into free space.
    clear_canisters(world);
    if beat.every(15.0) {
        let rock = kit::read_rock(world, &name);
        let stored = world.resource::<Mine>().stored;
        mark(world, format!("{name}: {rock:?}, {stored} ore stored"));
    }
}

/// A rock with no solid left goes away, and says so first.
fn count_the_end(
    end: On<AsteroidRemeshed>,
    parents: Query<&ChildOf>,
    names: Query<&EntityId>,
    mut mine: ResMut<Mine>,
) {
    if !end.exhausted {
        return;
    }
    let root = parents.get(end.entity).ok().map(ChildOf::parent);
    if let Some(name) = root.and_then(|root| names.get(root).ok()) {
        mine.gone.push(name.0.clone());
    }
}
