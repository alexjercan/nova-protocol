//! drill_rock_spawn_storm: every rock is new, and none stays.
//!
//! A rock's seed comes from its id, so an id that is never repeated is a mesh,
//! a collider and a paint that is never shared. The drill spawns and despawns
//! such rocks all the time, slowly, then many a second, then in single-frame
//! bursts, then gone the frame they land. It is after what a fresh rock costs
//! on the main thread and after assets that outlive the rock they were made
//! for.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_rock_spawn_storm";
/// Rocks that stand through the whole drill, for a stable picture behind it.
const RESIDENTS: u32 = 12;
/// More storm rocks than this and the oldest go first.
const STORM_LIMIT: usize = 60;
const BURST: u32 = 40;
/// Meshes the recovery may still hold above the baseline: rounds and sparks
/// make their shared meshes on first use, a leak makes thousands.
const MESH_SLACK: usize = 200;

/// The next fresh rock's number, and the meshes held before the storm.
#[derive(Resource, Default)]
struct Storm {
    next: u32,
    meshes_before: usize,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Storm>();
        })
        .hold("the residents alone", 15.0)
        .enter(|world| pose_camera(world, Meters3::new(900.0, 600.0, 1_900.0), Meters3::ZERO))
        .check("the baseline is read", |world| {
            let meshes = world.resource::<Assets<Mesh>>().len();
            world.resource_mut::<Storm>().meshes_before = meshes;
            Ok(format!("{meshes} meshes held before the storm"))
        })
        .act("four rocks a second", 50.0, |world, beat| {
            if beat.every(0.25) {
                spawn_fresh(world, 1);
            }
            thin_the_storm(world, STORM_LIMIT);
        })
        .act("twenty rocks a second", 60.0, |world, beat| {
            if beat.every(0.05) {
                spawn_fresh(world, 1);
            }
            thin_the_storm(world, STORM_LIMIT);
        })
        .act("forty in one frame", 60.0, |world, beat| {
            if beat.every(5.0) {
                thin_the_storm(world, 0);
                spawn_fresh(world, BURST);
                mark(world, format!("burst {}", beat.count(5.0)));
            }
        })
        .act("gone as they land", 50.0, |world, beat| {
            thin_the_storm(world, 0);
            if beat.every(0.1) {
                spawn_fresh(world, 2);
            }
        })
        .hold("the storm is over", 45.0)
        .enter(|world| thin_the_storm(world, 0))
        .check("the residents stand alone", |world| {
            thin_the_storm(world, 0);
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            let read = format!("{rocks} rocks, {RESIDENTS} residents");
            kit::claim(rocks == RESIDENTS as usize, read)
        })
        .check("the rock meshes were given back", |world| {
            let before = world.resource::<Storm>().meshes_before;
            let made = world.resource::<Storm>().next;
            let now = world.resource::<Assets<Mesh>>().len();
            let read = format!("{before} meshes before, {now} after {made} fresh rocks");
            kit::claim(now <= before + MESH_SLACK, read)
        })
        .hold("unloaded", 25.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left no rock", |world| {
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            let read = format!("{rocks} rocks");
            kit::claim(rocks == 0, read)
        })
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let rocks = (0..RESIDENTS)
        .map(|i| {
            kit::rock(
                world,
                &format!("resident_{i}"),
                kit::shell_point(i, RESIDENTS, Meters(1_500.0)),
                Meters(12.0),
                MetersPerSecond3::ZERO,
            )
        })
        .collect();
    kit::void_scene(world, NAME, rocks)
}

fn spawn_fresh(world: &mut World, count: u32) {
    for _ in 0..count {
        let n = {
            let mut storm = world.resource_mut::<Storm>();
            storm.next += 1;
            storm.next
        };
        let at = kit::dice_direction(n) * (300.0 + 800.0 * kit::dice(n, 4));
        let rock = kit::rock(
            world,
            &format!("storm_{n}"),
            Meters3(at),
            Meters(5.0 + 20.0 * kit::dice(n, 5)),
            MetersPerSecond3(kit::dice_direction(n + 1) * 20.0),
        );
        kit::spawn(world, &rock);
    }
}

/// Despawn storm rocks, oldest first, until `keep` stand.
fn thin_the_storm(world: &mut World, keep: usize) {
    let mut storm: Vec<(u32, Entity)> = world
        .query_filtered::<(Entity, &EntityId), With<AsteroidMarker>>()
        .iter(world)
        .filter_map(|(rock, id)| {
            let n = id.0.strip_prefix("storm_")?.parse().ok()?;
            Some((n, rock))
        })
        .collect();
    storm.sort();
    let spare = storm.len().saturating_sub(keep);
    for (_, rock) in storm.into_iter().take(spare) {
        world.despawn(rock);
    }
}
