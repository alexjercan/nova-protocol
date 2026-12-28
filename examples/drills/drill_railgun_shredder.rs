//! drill_railgun_shredder: spinal lances that never stop raking.
//!
//! Six unlimited railguns in a ring cycle as fast as they charge. They fire at
//! nothing, then through a stack of rocks, then through solid hull blocks, and
//! at last through both at once from all six sides. A slug crosses every layer
//! in one fixed step, so one shot is a burst of damage, carving and severing.
//! The drill is after that single-frame spike and after what the pieces cost
//! while they drift.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_railgun_shredder";
const LANCES: u32 = 6;
/// How far each lance stands from the middle it fires at.
const LANCE_RING: f32 = 900.0;
/// The target block, in cells: 5 by 5 by 7 is 175 sections.
const BLOCK: IVec3 = IVec3::new(5, 5, 7);
/// Fewer sections than this left in a block and it is replaced.
const BLOCK_FLOOR: usize = 60;
const STACK_ROCKS: u32 = 5;

/// How many slugs the lances have sent.
#[derive(Resource, Default)]
struct Shots(u32);

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Shots>();
            app.add_observer(|_: On<RailgunFired>, mut shots: ResMut<Shots>| shots.0 += 1);
        })
        .hold("the lances cold", 15.0)
        .enter(|world| pose_camera(world, Meters3::new(500.0, 700.0, 1_100.0), Meters3::ZERO))
        .act("one lance into nothing", 25.0, |world, _| fire(world, 1))
        .check("a held trigger cycles", |world| {
            let shots = world.resource::<Shots>().0;
            let read = format!("{shots} shots from one held trigger");
            kit::claim(shots >= 2, read)
        })
        .act("through a stack of rocks", 60.0, |world, beat| {
            if beat.every(4.0) && kit::count::<With<AsteroidMarker>>(world) < 3 {
                stack_the_rocks(world, beat.count(4.0));
            }
            fire(world, 3);
        })
        .act("through hull blocks", 75.0, |world, beat| {
            if beat.frame == 1 {
                clear_the_rocks(world);
            }
            if beat.every(3.0) {
                replace_a_spent_block(world, beat.count(3.0));
            }
            fire(world, 4);
        })
        .act("rocks and blocks from all sides", 60.0, |world, beat| {
            if beat.every(3.0) {
                replace_a_spent_block(world, 100 + beat.count(3.0));
                if kit::count::<With<AsteroidMarker>>(world) < 3 {
                    stack_the_rocks(world, 100 + beat.count(3.0));
                }
            }
            fire(world, LANCES as usize);
        })
        .hold("the pieces drift", 45.0)
        .enter(|world| {
            fire(world, 0);
            let shots = world.resource::<Shots>().0;
            mark(world, format!("{shots} slugs sent in all"));
        })
        .check("no slug is left", |world| {
            let slugs = kit::count::<With<RailgunSlugProjectileMarker>>(world);
            let chunks = kit::count::<With<CarvedChunkMarker>>(world);
            let read = format!("{slugs} slugs and {chunks} carved chunks");
            kit::claim(slugs == 0, read)
        })
        .hold("unloaded", 25.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let lances = (0..LANCES).map(|i| lance(world, i)).collect();
    kit::void_scene(world, NAME, lances)
}

/// A lance with a flight computer behind it and nothing ahead of its muzzle.
fn lance(world: &World, index: u32) -> ScenarioObjectConfig {
    let specs = [
        // Three cells long and centred on its origin.
        SectionSpec::new(
            "lance",
            "base/railgun_lance_section",
            Vec3::new(0.0, 0.0, -1.0),
        )
        .unlimited(),
        SectionSpec::new(
            "controller",
            "base/basic_controller_section",
            Vec3::new(0.0, 0.0, 1.0),
        ),
        SectionSpec::new(
            "thruster",
            "base/basic_thruster_section",
            Vec3::new(0.0, 0.0, 2.0),
        ),
    ];
    let angle = index as f32 / LANCES as f32 * std::f32::consts::TAU;
    let position = Meters3::new(angle.cos() * LANCE_RING, 0.0, angle.sin() * LANCE_RING);
    let lance = kit::built_ship(
        world,
        &format!("lance_{index}"),
        Allegiance::Neutral,
        SpaceshipController::None,
        position,
        &specs,
    );
    kit::turned(lance, kit::facing_the_middle(position))
}

/// Hold the trigger of the first `armed` lances, and take the recoil off all
/// of them so their bores stay on the middle.
fn fire(world: &mut World, armed: usize) {
    let lances = kit::hulls_named(world, "lance_");
    kit::steady(world, &lances);
    let mut guns =
        world.query_filtered::<(&ChildOf, &mut RailgunSectionInput), With<RailgunSectionMarker>>();
    for (parent, mut trigger) in guns.iter_mut(world) {
        trigger.0 = lances
            .iter()
            .position(|lance| *lance == parent.parent())
            .is_some_and(|at| at < armed);
    }
}

fn stack_the_rocks(world: &mut World, round: u32) {
    for i in 0..STACK_ROCKS {
        let at = kit::dice_direction(round * STACK_ROCKS + i) * 160.0;
        let rock = kit::rock(
            world,
            &format!("stack_{round}_{i}"),
            Meters3(Vec3::new(at.x, 0.0, at.z)),
            Meters(20.0),
            MetersPerSecond3::ZERO,
        );
        kit::spawn(world, &rock);
    }
}

fn clear_the_rocks(world: &mut World) {
    for rock in kit::all::<With<AsteroidMarker>>(world) {
        world.despawn(rock);
    }
}

/// Take away a block that is mostly gone and stand a whole one in its place.
fn replace_a_spent_block(world: &mut World, round: u32) {
    let blocks = kit::hulls_named(world, "block_");
    let standing: usize = world
        .query_filtered::<&ChildOf, With<SectionMarker>>()
        .iter(world)
        .filter(|parent| blocks.contains(&parent.parent()))
        .count();
    if standing >= BLOCK_FLOOR {
        return;
    }
    for block in blocks {
        world.despawn(block);
    }
    let block = kit::solid_block(world, &format!("block_{round}"), Meters3::ZERO, BLOCK);
    kit::spawn(world, &block);
    mark(
        world,
        format!("block {round} replaces one down to {standing} sections"),
    );
}
