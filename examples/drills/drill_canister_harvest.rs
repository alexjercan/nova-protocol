//! drill_canister_harvest: cargo canisters by the hundred, counted in and out.
//!
//! Eight hulls stand with their cargo mouths open to a field of canisters that
//! is filled again and again, and every unit put out has to come in. Then the
//! canisters are too many for the holds, which fill to the last unit and leave
//! the rest outside. Then the hulls pair up mouth to mouth and one throws its
//! cargo out for the other to catch. At last four crewed tugs fly from cluster
//! to cluster and pick up what they pass.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, VecDeque};

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_canister_harvest";
const HULLS: [&str; 8] = [
    "base/interceptor",
    "base/raider",
    "base/patrol_picket",
    "base/salvage_hauler",
    "base/light_freighter",
    "base/mining_tug",
    "base/interceptor",
    "base/patrol_picket",
];
const TUGS: u32 = 4;
const ITEMS: [&str; 5] = [
    "base/StoneOre",
    "base/IronPlate",
    "base/Circuit",
    "base/Rations",
    "base/ArmorPlate",
];
/// Between two hulls, more than two reaches of an intake.
const PITCH: f32 = 420.0;
/// Canisters that float before each mouth.
const FIELD: usize = 12;
/// The last seconds of the first act, when nothing more is put out.
const SETTLE: f32 = 20.0;
/// Seconds for the holds to fill.
const FILL: f32 = 25.0;
/// Ore weighs 10 kg, and this many are a full canister.
const ORE: &str = "base/StoneOre";
const ORE_G: u32 = 10_000;
const FULL: u32 = 100;
/// Canisters each thrower throws, and the way to the mouth of the other.
const THROWS: u32 = 8;
const THROW: Meters = Meters(36.0);
/// Seconds for one leg of the tugs.
const LEG: f32 = 20.0;
const CLUSTER: u32 = 10;

#[derive(Resource, Default)]
struct Books {
    canisters: u32,
    /// Units the drill put out, and units the mouths took in, by item.
    born: BTreeMap<String, u32>,
    taken: BTreeMap<String, u32>,
    /// Takes and throws, by hull.
    takes: BTreeMap<String, u32>,
    throws: u32,
    /// Units taken out of the holds, by item.
    stored: BTreeMap<String, u32>,
    /// Units in canisters that were broken.
    lost: u32,
    /// Holds that were full, of so many looked at.
    full: u32,
    looked: u32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Books>();
            app.add_observer(on_taken);
            app.add_observer(on_broken);
            app.add_observer(|_: On<CargoCanisterEjected>, mut books: ResMut<Books>| {
                books.throws += 1;
            });
        })
        .hold("the harvesters", 8.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 900.0, 1_900.0), Meters3::ZERO);
        })
        .act("a field before every mouth", 80.0, |world, beat| {
            stand_the_harvesters(world);
            if beat.every(0.5) {
                if beat.t < 80.0 - SETTLE {
                    fill_the_fields(world);
                }
                store_the_holds(world);
            }
            if beat.every(20.0) {
                let books = world.resource::<Books>();
                let out: u32 = books.born.values().sum();
                let within: u32 = books.taken.values().sum();
                mark(world, format!("{out} units put out, {within} taken in"));
            }
        })
        .check("every unit put out came in", |world| {
            store_the_holds(world);
            let floating = kit::count::<With<CargoCanister>>(world);
            let books = world.resource::<Books>();
            let read = format!(
                "{} canisters, put out {:?}, taken {:?}, from the holds {:?}, {floating} afloat",
                books.canisters, books.born, books.taken, books.stored
            );
            let ok = books.canisters >= 300
                && floating == 0
                && books.born == books.taken
                && books.stored == books.born;
            kit::claim(ok, read)
        })
        .check("every hull had its share", |world| {
            let takes = &world.resource::<Books>().takes;
            let read = format!("takes by hull {takes:?}");
            let ok = takes.len() == HULLS.len() && takes.values().all(|takes| *takes >= 25);
            kit::claim(ok, read)
        })
        .act("more than the holds take", 3.0 * FILL, |world, beat| {
            stand_the_harvesters(world);
            if beat.every(0.5) {
                heap_the_ore(world);
            }
            if kit::moment(beat, FILL, FILL - 1.0) {
                look_at_the_holds(world);
                store_the_holds(world);
            }
        })
        .enter(new_books)
        .check("the holds fill to the last unit", |world| {
            store_the_holds(world);
            let afloat = ore_afloat(world);
            let books = world.resource::<Books>();
            let born = books.born.get(ORE).copied().unwrap_or(0);
            let stored = books.stored.get(ORE).copied().unwrap_or(0);
            let read = format!(
                "{} of {} holds full, {born} ore put out, {stored} stored, {afloat} afloat, \
                 {} broken",
                books.full, books.looked, books.lost
            );
            let ok = books.looked == 3 * HULLS.len() as u32
                && books.full == books.looked
                && afloat > 0
                && born == stored + afloat + books.lost;
            kit::claim(ok, read)
        })
        .act("from mouth to mouth", 60.0, |world, beat| {
            stand_in_pairs(world);
            if beat.every(15.0) {
                let throws = world.resource::<Books>().throws;
                mark(world, format!("{throws} canisters thrown"));
            }
        })
        .enter(|world| {
            new_books(world);
            load_the_throwers(world);
        })
        .check("what one threw the other caught", |world| {
            let mut wrong = Vec::new();
            let pairs = HULLS.len() / 2;
            for pair in 0..pairs {
                let thrower = ore_in(world, &harvester(pair * 2));
                let catcher = ore_in(world, &harvester(pair * 2 + 1));
                if (thrower, catcher) != (0, 2 * THROWS) {
                    wrong.push(format!("pair {pair}: {thrower} kept, {catcher} caught"));
                }
            }
            let throws = world.resource::<Books>().throws;
            let read = format!("{throws} canisters thrown, wrong {wrong:?}");
            kit::claim(wrong.is_empty() && throws == pairs as u32 * THROWS, read)
        })
        .act("tugs from cluster to cluster", 5.0 * LEG, fly_the_tugs)
        .enter(new_books)
        .check("the tugs picked up on the way", |world| {
            let books = world.resource::<Books>();
            let units: u32 = books.taken.values().sum();
            let read = format!(
                "{units} units of {} canisters, takes by tug {:?}",
                books.canisters, books.takes
            );
            let ok =
                books.takes.len() == TUGS as usize && books.takes.values().all(|takes| *takes >= 5);
            kit::claim(ok, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn harvester(i: usize) -> String {
    format!("harvester_{i}")
}

fn home(i: usize) -> Meters3 {
    let row = (i / 4) as f32 - 0.5;
    let column = (i % 4) as f32 - 1.5;
    Meters3::new(column * PITCH, 0.0, row * PITCH)
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<_> = HULLS
        .iter()
        .enumerate()
        .map(|(i, hull)| kit::drifter(&harvester(i), hull, home(i)))
        .collect();
    objects.extend((0..TUGS).map(|i| {
        kit::ai_ship(
            &format!("tug_{i}"),
            "base/mining_tug",
            Allegiance::Neutral,
            cluster(i, 0) + Meters3::new(0.0, 0.0, 400.0),
        )
    }));
    kit::void_scene(world, NAME, objects)
}

/// Where the tug `i` finds canisters on its leg `n`: a zigzag of its own, far
/// below the harvesters.
fn cluster(i: u32, n: u32) -> Meters3 {
    let side = if n.is_multiple_of(2) { -150.0 } else { 150.0 };
    Meters3::new(
        (i as f32 - 1.5) * 1_000.0 + side,
        -3_000.0,
        -(n as f32) * 300.0,
    )
}

fn new_books(world: &mut World) {
    for canister in kit::all::<With<CargoCanister>>(world) {
        world.despawn(canister);
    }
    store_the_holds(world);
    world.insert_resource(Books::default());
}

fn stand_the_harvesters(world: &mut World) {
    for i in 0..HULLS.len() {
        if let Some(hull) = kit::hull_named(world, &harvester(i)) {
            kit::set_the_mouth(world, hull, home(i), Vec3::Y);
        }
    }
}

/// The odd ones look down into the mouths of the even ones.
fn stand_in_pairs(world: &mut World) {
    for i in 0..HULLS.len() {
        let Some(hull) = kit::hull_named(world, &harvester(i)) else {
            continue;
        };
        let at = home(i / 2 * 2);
        if i % 2 == 0 {
            kit::set_the_mouth(world, hull, at, Vec3::Y);
        } else {
            let above = at + Meters3::new(0.0, THROW.get(), 0.0);
            kit::set_the_mouth(world, hull, above, Vec3::NEG_Y);
        }
    }
}

/// One canister of `count` units adrift at `at`.
fn float(world: &mut World, item: &str, count: u32, at: Meters3, drift: MetersPerSecond3) {
    let items = world.resource::<GameItems>().clone();
    let canister = CargoCanister::new(&items, &item.into(), count);
    let id = world.resource_mut::<CargoCanisterIdAllocator>().mint();
    world.spawn((
        cargo_canister(
            canister,
            Transform::from_translation(at.to_engine()),
            drift.to_engine(),
            AssetRef::from(MINED_CANISTER_MESH),
        ),
        id,
        ScenarioScopedMarker,
    ));
    let mut books = world.resource_mut::<Books>();
    books.canisters += 1;
    *books.born.entry(item.to_string()).or_default() += count;
}

/// The canisters within the reach of harvester `i`.
fn afloat_by(world: &mut World, i: usize) -> usize {
    let middle = home(i);
    world
        .query_filtered::<&Transform, With<CargoCanister>>()
        .iter(world)
        .filter(|at| Meters3::from_engine(at.translation).distance(middle).get() < PITCH / 2.0)
        .count()
}

/// Put out canisters until each field has its number, somewhere in the half
/// ball before the mouth and with a small drift.
fn fill_the_fields(world: &mut World) {
    for i in 0..HULLS.len() {
        for _ in afloat_by(world, i)..FIELD {
            let n = kit::next_number(world);
            let mut way = kit::dice_direction(n);
            way.y = way.y.abs().max(0.3);
            let far = 30.0 + 65.0 * kit::dice(n, 5);
            let at = home(i) + Meters3(way.normalize() * far);
            let drift = MetersPerSecond3(kit::dice_direction(n + 7_000) * 1.5);
            let item = ITEMS[n as usize % ITEMS.len()];
            float(world, item, 1 + n % 3, at, drift);
        }
    }
}

/// Three full canisters of ore before each mouth, whatever the hold has taken.
fn heap_the_ore(world: &mut World) {
    for i in 0..HULLS.len() {
        for _ in afloat_by(world, i)..3 {
            let n = kit::next_number(world);
            let mut way = kit::dice_direction(n);
            way.y = way.y.abs().max(0.6);
            let far = 30.0 + 20.0 * kit::dice(n, 5);
            let at = home(i) + Meters3(way.normalize() * far);
            float(world, ORE, FULL, at, MetersPerSecond3::ZERO);
        }
    }
}

fn look_at_the_holds(world: &mut World) {
    let items = world.resource::<GameItems>().clone();
    let mut loads = Vec::new();
    for i in 0..HULLS.len() {
        let Some(hull) = kit::hull_named(world, &harvester(i)) else {
            continue;
        };
        let Some(hold) = world.get::<ShipInventory>(hull) else {
            continue;
        };
        let used = hold.used_g(&items);
        let capacity = u64::from(hold.capacity_g());
        let full = used <= capacity && capacity - used < u64::from(ORE_G);
        loads.push(format!("{}/{}", used / 1_000, capacity / 1_000));
        let mut books = world.resource_mut::<Books>();
        books.looked += 1;
        books.full += u32::from(full);
    }
    mark(world, format!("holds in kg: {}", loads.join(", ")));
}

/// Take everything out of every hold and enter it in the books.
fn store_the_holds(world: &mut World) {
    let hulls: Vec<Entity> = ["harvester_", "tug_"]
        .into_iter()
        .flat_map(|prefix| kit::hulls_named(world, prefix))
        .collect();
    for hull in hulls {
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

fn ore_in(world: &mut World, id: &str) -> u32 {
    kit::hull_named(world, id)
        .and_then(|hull| world.get::<ShipInventory>(hull))
        .map_or(0, |hold| hold.count(&ORE.into()))
}

/// Give each thrower its canisters on the queue a jettison fills.
fn load_the_throwers(world: &mut World) {
    let items = world.resource::<GameItems>().clone();
    for i in (0..HULLS.len()).step_by(2) {
        let Some(hull) = kit::hull_named(world, &harvester(i)) else {
            continue;
        };
        let queue: VecDeque<CargoCanister> = (0..THROWS)
            .map(|_| CargoCanister::new(&items, &ORE.into(), 2))
            .collect();
        if let Some(intake) = kit::parts_of::<CargoIntakeSectionMarker>(world, hull).first() {
            world
                .entity_mut(*intake)
                .insert(CargoIntakeEjectionQueue(queue));
        }
    }
}

/// Each leg puts a cluster round the next mark of each tug and sends it there.
fn fly_the_tugs(world: &mut World, beat: Beat) {
    let n = beat.count(LEG);
    if beat.every(LEG) {
        for i in 0..TUGS {
            let mark = cluster(i, n);
            for k in 0..CLUSTER {
                let at = mark + kit::shell_point(k, CLUSTER, Meters(70.0));
                float(
                    world,
                    ITEMS[k as usize % ITEMS.len()],
                    1,
                    at,
                    MetersPerSecond3::ZERO,
                );
            }
            if let Some(hull) = kit::hull_named(world, &format!("tug_{i}")) {
                kit::helm(
                    world,
                    hull,
                    &format!("run_{n}_{i}"),
                    ShipOrderDirective::Move {
                        position: mark.to_engine(),
                        arrival_standoff: Some(0.0),
                    },
                );
            }
        }
    }
    if beat.every(1.0) {
        store_the_holds(world);
    }
    if beat.every(LEG) {
        let takes = world.resource::<Books>().takes.clone();
        mark(world, format!("takes by tug {takes:?}"));
    }
}

fn on_taken(
    take: On<CargoCanisterTaken>,
    parents: Query<&ChildOf>,
    ids: Query<&EntityId>,
    mut books: ResMut<Books>,
) {
    let hull = parents
        .get(take.entity)
        .and_then(|parent| ids.get(parent.parent()));
    if let Ok(hull) = hull {
        *books.takes.entry(hull.0.clone()).or_default() += 1;
    }
    for stack in &take.stacks {
        *books
            .taken
            .entry(stack.item.as_str().to_string())
            .or_default() += stack.count;
    }
}

fn on_broken(
    broken: On<Add<HealthZeroMarker>>,
    canisters: Query<&CargoCanister>,
    mut books: ResMut<Books>,
) {
    if let Ok(canister) = canisters.get(broken.entity) {
        books.lost += canister.stacks().map(|(_, count)| count).sum::<u32>();
    }
}
