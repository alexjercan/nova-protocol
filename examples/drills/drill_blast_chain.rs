//! drill_blast_chain: every hull that dies sets off the next one.
//!
//! Hulls are packed so tightly that a blast on one reaches its neighbours. A
//! hull that has lost a quarter of its sections collapses and goes up in a
//! torpedo-sized blast of its own, and the front walks through the pack. One
//! row first, then a block lit at a corner, then a block lit at both ends, then
//! the block with rocks between the hulls. It is after blast resolution against
//! hundreds of sections in one fixed step and the pile of collapses it starts.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_blast_chain";
/// Between two hulls of a pack: well inside a blast.
const PITCH: f32 = 130.0;
/// The torpedo's own blast, so the chain spreads as a real salvo would.
const BLAST_RADIUS: Meters = Meters(300.0);
const BLAST_DAMAGE: f32 = 750.0;
/// Seconds from a hull going up to the next round's pack.
const ROUND: f32 = 14.0;
/// How long after a pack is ordered its fuse is lit: the spawns are queued.
const FUSE: f32 = 3.0;
/// The blasts that may go off in one frame; the rest wait their turn.
const BLASTS_A_FRAME: usize = 2;

/// One packed hull: where it was last seen and how many sections it had whole.
struct Charge {
    at: Vec3,
    whole: usize,
}

/// The hulls that have not gone up yet, and the blasts waiting to go off.
#[derive(Resource, Default)]
struct Chain {
    charges: BTreeMap<Entity, Charge>,
    waiting: Vec<Vec3>,
    blasts: u32,
}

fn main() -> AppExit {
    Drill::new(
        NAME,
        Boot::scene(|world| {
            let row = (0..6).map(|i| charge(0, UVec3::new(i, 0, 0), UVec3::new(6, 1, 1)));
            kit::void_scene(world, NAME, row.collect())
        }),
    )
    .setup(|app| {
        app.init_resource::<Chain>();
    })
    .hold("one row, fuse unlit", 15.0)
    .enter(|world| {
        pose_camera(world, Meters3::new(300.0, 350.0, 800.0), Meters3::ZERO);
    })
    .check("the row is whole", |world| {
        let hulls = kit::hulls_named(world, "charge_").len();
        let read = format!("{hulls} hulls of 6");
        kit::claim(hulls == 6, read)
    })
    .act("the row goes up", 30.0, |world, beat| {
        if beat.frame == 1 {
            light(world, Vec3::new(-2.5, 0.0, 0.0));
        }
        burn(world);
    })
    .check("the chain ran", |world| {
        let blasts = world.resource::<Chain>().blasts;
        let read = format!("{blasts} blasts from one fuse");
        kit::claim(blasts >= 3, read)
    })
    .act("a block lit at a corner", 5.0 * ROUND, |world, beat| {
        rounds(world, beat, 100, UVec3::new(3, 2, 3), &[Vec3::NEG_ONE], 0);
    })
    .act("a block lit at both ends", 5.0 * ROUND, |world, beat| {
        let ends = [Vec3::NEG_ONE, Vec3::ONE];
        rounds(world, beat, 200, UVec3::new(4, 2, 3), &ends, 0);
    })
    .act("rocks between the hulls", 4.0 * ROUND, |world, beat| {
        rounds(world, beat, 300, UVec3::new(3, 2, 3), &[Vec3::ZERO], 6);
    })
    .hold("the wreckage drifts", 45.0)
    .enter(|world| {
        let blasts = world.resource::<Chain>().blasts;
        mark(world, format!("{blasts} blasts in all"));
        *world.resource_mut::<Chain>() = Chain::default();
    })
    .check("no blast is left", |world| {
        let blasts = kit::count::<With<NovaBlast>>(world);
        let read = format!("{blasts} blast volumes");
        kit::claim(blasts == 0, read)
    })
    .hold("unloaded", 20.0)
    .enter(|world| world.trigger(UnloadScenario))
    .check("the unload left nothing", kit::nothing_left)
    .run()
}

fn charge(round: u32, cell: UVec3, pack: UVec3) -> ScenarioObjectConfig {
    let at = (cell.as_vec3() - (pack.as_vec3() - 1.0) / 2.0) * PITCH;
    let design = if (cell.x + cell.y + cell.z).is_multiple_of(3) {
        "base/patrol_picket"
    } else {
        "base/interceptor"
    };
    kit::drifter(
        &format!("charge_{round}_{}_{}_{}", cell.x, cell.y, cell.z),
        design,
        Meters3(at),
    )
}

/// One pack every [`ROUND`] seconds, lit at `fuses` (in pitches from the
/// middle), with `rocks` rocks between its hulls.
fn rounds(
    world: &mut World,
    beat: drill::Beat,
    base: u32,
    pack: UVec3,
    fuses: &[Vec3],
    rocks: u32,
) {
    if beat.every(ROUND) {
        let round = base + beat.count(ROUND);
        sweep(world);
        for x in 0..pack.x {
            for y in 0..pack.y {
                for z in 0..pack.z {
                    let hull = charge(round, UVec3::new(x, y, z), pack);
                    kit::spawn(world, &hull);
                }
            }
        }
        for i in 0..rocks {
            let at = kit::dice_direction(round * 10 + i) * PITCH * 1.8;
            let rock = kit::rock(
                world,
                &format!("rock_{round}_{i}"),
                Meters3(at),
                Meters(7.0),
                MetersPerSecond3::ZERO,
            );
            kit::spawn(world, &rock);
        }
    }
    let into = beat.t % ROUND;
    if into >= FUSE && into - beat.dt < FUSE {
        for fuse in fuses {
            light(world, *fuse);
        }
        mark(
            world,
            format!(
                "{} hulls packed, {} fuses lit",
                pack.element_product(),
                fuses.len()
            ),
        );
    }
    if into >= FUSE {
        burn(world);
    }
}

/// Record the pack and set the first blast off, `at` pitches from the middle.
fn light(world: &mut World, at: Vec3) {
    let hulls = kit::hulls_named(world, "charge_");
    let sections = sections_by_hull(world);
    let charges = hulls
        .into_iter()
        .filter_map(|hull| {
            let at = world.get::<GlobalTransform>(hull)?.translation();
            let whole = sections.get(&hull).copied().unwrap_or(0);
            Some((hull, Charge { at, whole }))
        })
        .collect();
    let mut chain = world.resource_mut::<Chain>();
    chain.charges = charges;
    chain.waiting.push(Meters3(at * PITCH).to_engine());
}

/// Collapse every hull that has lost a quarter of itself, queue its blast, and
/// set off the blasts that are due.
fn burn(world: &mut World) {
    let sections = sections_by_hull(world);
    let mut chain = world.remove_resource::<Chain>().unwrap_or_default();
    let mut waiting = std::mem::take(&mut chain.waiting);
    chain.charges.retain(|hull, charge| {
        let left = sections.get(hull).copied().unwrap_or(0);
        if left * 4 >= charge.whole * 3 && left > 0 {
            if let Some(place) = world.get::<GlobalTransform>(*hull) {
                charge.at = place.translation();
            }
            return true;
        }
        waiting.push(charge.at);
        if let Ok(mut hull) = world.get_entity_mut(*hull) {
            hull.insert(StructuralCollapseMarker::default());
        }
        false
    });
    let later = waiting.split_off(waiting.len().min(BLASTS_A_FRAME));
    for at in waiting {
        chain.blasts += 1;
        world.spawn((
            nova_blast(
                BLAST_RADIUS.to_engine(),
                BLAST_DAMAGE,
                DamageType::Explosive,
            ),
            Transform::from_translation(at),
        ));
    }
    chain.waiting = later;
    world.insert_resource(chain);
}

fn sections_by_hull(world: &mut World) -> BTreeMap<Entity, usize> {
    let mut found = BTreeMap::new();
    for parent in world
        .query_filtered::<&ChildOf, With<SectionMarker>>()
        .iter(world)
    {
        *found.entry(parent.parent()).or_insert(0) += 1;
    }
    found
}

/// Take away what the round before left, and forget it.
fn sweep(world: &mut World) {
    let mut chain = world.resource_mut::<Chain>();
    chain.charges.clear();
    chain.waiting.clear();
    kit::sweep(world);
}
