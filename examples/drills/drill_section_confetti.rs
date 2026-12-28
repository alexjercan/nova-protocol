//! drill_section_confetti: a fleet that loses sections all the time.
//!
//! Sections of a standing fleet are killed at random, ten, then twenty, then
//! thirty a second, then a whole hull's worth in one frame. Every death walks
//! the structure graph of its hull, severs what hung on it, opens the plates
//! next to it and throws pieces. A hull that is mostly gone is replaced, so the
//! load does not fall off as the fleet does.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_section_confetti";
const FLEET: u32 = 10;
const DESIGNS: [&str; 5] = [
    "base/salvage_hauler",
    "base/light_freighter",
    "base/line_warship",
    "base/mining_tug",
    "base/patrol_picket",
];
/// Fewer sections than this on a hull and it is swapped for a whole one.
const SPENT: usize = 10;

/// The number of the next section to die, and how many have.
#[derive(Resource, Default)]
struct Confetti(u32);

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Confetti>();
        })
        .hold("the fleet whole", 15.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 500.0, 1_100.0), Meters3::ZERO);
        })
        .check("the fleet is whole", |world| {
            let hulls = kit::count::<With<SpaceshipRootMarker>>(world);
            let read = format!("{hulls} hulls of {FLEET}");
            kit::claim(hulls == FLEET as usize, read)
        })
        .act("ten a second", 60.0, |world, beat| {
            if beat.every(0.1) {
                lose_sections(world, 1);
            }
            if beat.every(3.0) {
                relieve(world, beat.count(3.0));
            }
        })
        .act("twenty a second", 60.0, |world, beat| {
            if beat.every(0.05) {
                lose_sections(world, 1);
            }
            if beat.every(3.0) {
                relieve(world, 100 + beat.count(3.0));
            }
        })
        .act("thirty a second", 60.0, |world, beat| {
            if beat.every(0.1) {
                lose_sections(world, 3);
            }
            if beat.every(3.0) {
                relieve(world, 200 + beat.count(3.0));
            }
        })
        .act("forty in one frame", 45.0, |world, beat| {
            if beat.every(3.0) {
                relieve(world, 300 + beat.count(3.0));
                lose_sections(world, 40);
            }
        })
        .hold("the pieces drift", 50.0)
        .enter(|world| {
            let lost = world.resource::<Confetti>().0;
            mark(world, format!("{lost} sections killed in all"));
        })
        .check("the pieces ended", |world| {
            // A piece lives 30 seconds, and the last volley was 50 ago.
            let pieces = kit::count::<With<DetachedPieceMarker>>(world);
            let read = format!("{pieces} detached pieces");
            kit::claim(pieces == 0, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn berth(i: u32) -> Meters3 {
    Meters3::new(
        ((i % 5) as f32 - 2.0) * 320.0,
        0.0,
        ((i / 5) as f32 - 0.5) * 420.0,
    )
}

fn fleet_ship(berth_index: u32, round: u32) -> ScenarioObjectConfig {
    kit::drifter(
        &format!("fleet_{berth_index}_{round}"),
        DESIGNS[(berth_index + round) as usize % DESIGNS.len()],
        berth(berth_index),
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let fleet = (0..FLEET).map(|i| fleet_ship(i, 0)).collect();
    kit::void_scene(world, NAME, fleet)
}

/// Kill `count` sections, drawn from every section that stands.
fn lose_sections(world: &mut World, count: u32) {
    let mut standing = kit::all::<With<SectionMarker>>(world);
    for _ in 0..count {
        if standing.is_empty() {
            return;
        }
        let n = {
            let mut confetti = world.resource_mut::<Confetti>();
            confetti.0 += 1;
            confetti.0
        };
        let at = (kit::dice(n, 1) * standing.len() as f32) as usize;
        let section = standing.swap_remove(at.min(standing.len() - 1));
        kit::kill(world, section);
    }
}

/// Give every berth whose hull is gone or spent a whole one, and clear the
/// wrecks around it.
fn relieve(world: &mut World, round: u32) {
    let owners: Vec<Entity> = world
        .query_filtered::<&ChildOf, With<SectionMarker>>()
        .iter(world)
        .map(ChildOf::parent)
        .collect();
    for i in 0..FLEET {
        let hulls = kit::hulls_named(world, &format!("fleet_{i}_"));
        let left = owners.iter().filter(|owner| hulls.contains(owner)).count();
        if left >= SPENT {
            continue;
        }
        for hull in hulls {
            world.despawn(hull);
        }
        let relief = fleet_ship(i, round);
        kit::spawn(world, &relief);
    }
    let wrecks = kit::all::<With<ShipWreckFragmentMarker>>(world);
    for wreck in wrecks.into_iter().take(20) {
        world.despawn(wreck);
    }
}
