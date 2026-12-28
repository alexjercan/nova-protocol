//! drill_capital_collapse: one body of hundreds of sections, built and broken.
//!
//! A solid block hull is spawned, stood still, collapsed whole, cut in half,
//! despawned while it burns, and rebuilt a size larger. The subject is the
//! structure graph: what it costs to build, to re-walk when a slice leaves it,
//! and to tear down in one frame. The last block is about a thousand sections.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_capital_collapse";
/// The three blocks, in cells: 245, 567 and 1053 sections.
const SMALL: IVec3 = IVec3::new(5, 7, 7);
const LARGE: IVec3 = IVec3::new(7, 9, 9);
const HUGE: IVec3 = IVec3::new(9, 9, 13);
/// Seconds one build, break and burn takes in the repeated acts.
const ROUND: f32 = 12.0;

fn main() -> AppExit {
    Drill::new(
        NAME,
        Boot::scene(|world| {
            kit::void_scene(
                world,
                NAME,
                vec![kit::solid_block(world, "block_first", Meters3::ZERO, SMALL)],
            )
        }),
    )
    .hold("one block standing", 20.0)
    .enter(|world| pose_camera(world, Meters3::new(180.0, 130.0, 240.0), Meters3::ZERO))
    .check("the block is whole", |world| exactly(world, cells(SMALL)))
    .hold("the block collapses", 30.0)
    .enter(collapse_the_blocks)
    .act("build and collapse", 4.0 * ROUND, |world, beat| {
        cycle(world, beat, LARGE, "whole", collapse_the_blocks);
    })
    .act("build and cut in half", 4.0 * ROUND, |world, beat| {
        cycle(world, beat, LARGE, "halved", cut_the_blocks);
    })
    .act("despawned while it burns", 4.0 * ROUND, |world, beat| {
        cycle(world, beat, LARGE, "burning", collapse_the_blocks);
        let burning =
            kit::all::<(With<SpaceshipRootMarker>, With<StructuralCollapseMarker>)>(world);
        for hull in burning {
            if kit::dice(beat.frame, 3) < 0.02 {
                mark(world, "a collapse loses its root");
                world.despawn(hull);
            }
        }
    })
    .hold("the largest block stands", 25.0)
    .enter(|world| {
        kit::sweep(world);
        let block = kit::solid_block(world, "block_huge", Meters3::ZERO, HUGE);
        kit::spawn(world, &block);
    })
    .check("the largest block is whole", |world| {
        exactly(world, cells(HUGE))
    })
    // The peel takes a section every other frame, so its length is a matter of
    // the frame rate: a thousand sections are 35 s at 60 frames a second.
    .hold("the largest block falls", 90.0)
    .enter(collapse_the_blocks)
    .check("the collapse finished", |world| {
        let roots = kit::count::<With<SpaceshipRootMarker>>(world);
        let read = format!("{roots} ship roots left of the block");
        kit::claim(roots == 0, read)
    })
    .hold("unloaded", 20.0)
    .enter(|world| world.trigger(UnloadScenario))
    .check("the unload left nothing", kit::nothing_left)
    .run()
}

fn cells(size: IVec3) -> usize {
    (size.x * size.y * size.z) as usize
}

fn exactly(world: &mut World, want: usize) -> Result<String, String> {
    let sections = kit::count::<With<SectionMarker>>(world);
    let read = format!("{sections} sections, {want} wanted");
    kit::claim(sections == want, read)
}

/// One round every [`ROUND`] seconds: clear the wreckage and build at its
/// start, break the block a third of the way in.
fn cycle(world: &mut World, beat: drill::Beat, size: IVec3, tag: &str, break_it: fn(&mut World)) {
    if beat.every(ROUND) {
        kit::sweep(world);
        let id = format!("block_{tag}_{}", beat.count(ROUND));
        let block = kit::solid_block(world, &id, Meters3::ZERO, size);
        kit::spawn(world, &block);
    }
    let into = beat.t % ROUND;
    let due = ROUND / 3.0;
    if into >= due && into - beat.dt < due {
        let standing = kit::count::<With<SectionMarker>>(world);
        mark(world, format!("{tag}: breaking {standing} sections"));
        break_it(world);
    }
}

fn collapse_the_blocks(world: &mut World) {
    for hull in kit::all::<With<SpaceshipRootMarker>>(world) {
        world
            .entity_mut(hull)
            .insert(StructuralCollapseMarker::default());
    }
}

/// Kill every section of the middle layer in one frame.
fn cut_the_blocks(world: &mut World) {
    let layer: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform), With<SectionMarker>>()
        .iter(world)
        .filter(|(_, at)| at.translation.z.abs() < 0.5)
        .map(|(section, _)| section)
        .collect();
    for section in layer {
        kit::kill(world, section);
    }
}
