//! drill_overlap_spawn: tens of hulls spawned in one spot.
//!
//! Every hull of a batch gets the same position, so all their sections start
//! deep inside each other. The batches grow, then land inside a station, then
//! inside a rock, then at one point with live pilots aboard. The drill is
//! after the contact pair count of coincident compound bodies, the speed the
//! solver throws them apart at, and impact damage from a contact nobody flew
//! into.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_overlap_spawn";
/// Seconds one batch gets before the next replaces it.
const ROUND: f32 = 10.0;
/// The hull of every batch: small, armed and with a docking port.
const HULL: &str = "base/interceptor";

fn main() -> AppExit {
    Drill::new(
        NAME,
        Boot::scene(|world| {
            kit::void_scene(world, NAME, vec![kit::drifter("lone", HULL, Meters3::ZERO)])
        }),
    )
    .hold("one hull alone", 15.0)
    .enter(|world| {
        pose_camera(world, Meters3::new(250.0, 200.0, 500.0), Meters3::ZERO);
    })
    .check("one hull did not move", |world| {
        let fastest = fastest_hull(world);
        let read = format!("{fastest:.3} m/s");
        kit::claim(fastest < 1.0, read)
    })
    .act("batches in empty space", 6.0 * ROUND, |world, beat| {
        if beat.every(ROUND) {
            let round = beat.count(ROUND);
            kit::sweep(world);
            // 4 hulls at first, 24 at the end.
            pile(world, round, 4 + 4 * round, false);
        }
        report(world, beat);
    })
    .act("batches inside a station", 6.0 * ROUND, |world, beat| {
        if beat.every(ROUND) {
            let round = 100 + beat.count(ROUND);
            kit::sweep(world);
            let host = kit::station(&format!("host_{round}"), Allegiance::Neutral, Meters3::ZERO);
            kit::spawn(world, &host);
            pile(world, round, 12, false);
        }
        report(world, beat);
    })
    .act("batches inside a rock", 5.0 * ROUND, |world, beat| {
        if beat.every(ROUND) {
            let round = 200 + beat.count(ROUND);
            kit::sweep(world);
            let host = kit::rock(
                world,
                &format!("host_{round}"),
                Meters3::ZERO,
                Meters(25.0),
                MetersPerSecond3::ZERO,
            );
            kit::spawn(world, &host);
            pile(world, round, 12, false);
        }
        report(world, beat);
    })
    .act("two sides in one spot", 6.0 * ROUND, |world, beat| {
        if beat.every(ROUND * 2.0) {
            kit::sweep(world);
            pile(world, 300 + beat.count(ROUND), 20, true);
        }
        report(world, beat);
    })
    .hold("they drift apart", 40.0)
    .hold("unloaded", 20.0)
    .enter(|world| world.trigger(UnloadScenario))
    .check("the unload left nothing", kit::nothing_left)
    .run()
}

/// `count` hulls at the origin, each turned another way. With `crewed`, half
/// of them fight the other half.
fn pile(world: &mut World, round: u32, count: u32, crewed: bool) {
    for i in 0..count {
        let id = format!("pile_{round}_{i}");
        let mut hull = if crewed {
            let side = if i % 2 == 0 {
                Allegiance::Enemy
            } else {
                Allegiance::Player
            };
            kit::ai_ship(&id, HULL, side, Meters3::ZERO)
        } else {
            kit::drifter(&id, HULL, Meters3::ZERO)
        };
        hull.base.rotation = Quat::from_rotation_y(i as f32 * 0.7);
        kit::spawn(world, &hull);
    }
    mark(world, format!("round {round}: {count} hulls at the origin"));
}

/// Mark how fast the solver threw the batch, half way through its round.
fn report(world: &mut World, beat: drill::Beat) {
    let into = beat.t % ROUND;
    let half = ROUND / 2.0;
    if into >= half && into - beat.dt < half {
        let hulls = kit::count::<With<SpaceshipRootMarker>>(world);
        let fastest = fastest_hull(world);
        mark(
            world,
            format!("{hulls} hulls, the fastest at {fastest:.0} m/s"),
        );
    }
}

/// The fastest hull's speed, in meters per second.
fn fastest_hull(world: &mut World) -> f32 {
    world
        .query_filtered::<&LinearVelocity, With<SpaceshipRootMarker>>()
        .iter(world)
        .map(|velocity| MetersPerSecond3::from_engine(velocity.0).get().length())
        .fold(0.0, f32::max)
}
