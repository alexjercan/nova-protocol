//! drill_mine_the_belt: a belt cut away without a pause.
//!
//! Eight crewless tugs hold their beams on eight rocks and swing slowly, so
//! every pulse cuts a new place. Then each eaten rock is replaced while the
//! beams stay on, then blasts open the same rocks from the other side, then
//! the rocks tumble under the beams. A cut is a field write, a remesh, a new
//! collider and an ore canister. The drill is after how those queue up when
//! many rocks change at once, and after canisters nobody picks up.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_mine_the_belt";
const TUGS: u32 = 8;
/// Between two tugs: more than two rocks' reach.
const PITCH: f32 = 420.0;
/// From a tug's root to its rock's centre. The beam leaves the bow 65 m ahead
/// of the root and reaches 120 m.
const ROCK_AHEAD: f32 = 225.0;
/// Nominal: the meshed surface stands about 100 m out.
const ROCK_RADIUS: Meters = Meters(25.0);
/// Seconds a rock is worked before a whole one takes its place.
const SHIFT: f32 = 20.0;
/// More canisters than this and the oldest are cleared.
const CANISTER_LIMIT: usize = 150;

/// The paying pulses so far.
#[derive(Resource, Default)]
struct Yield(u32);

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Yield>();
            app.add_observer(|pulse: On<MiningPulse>, mut mined: ResMut<Yield>| {
                if pulse.outcome.is_ok_and(|corners| corners > 0) {
                    mined.0 += 1;
                }
            });
        })
        .hold("the beams stowed", 15.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(900.0, 900.0, 1_300.0),
                Meters3::new(0.0, 0.0, -ROCK_AHEAD),
            );
        })
        .act("one beam cuts", 35.0, |world, beat| {
            work(world, beat.t, 1);
        })
        .check("the beam paid", |world| {
            let paid = world.resource::<Yield>().0;
            let read = format!("{paid} paying pulses");
            kit::claim(paid > 0, read)
        })
        .act("eight beams cut", 60.0, |world, beat| {
            work(world, beat.t, TUGS as usize);
            if beat.every(SHIFT) {
                fresh_rocks(world, beat.count(SHIFT), 0.0);
            }
        })
        .act("beams and blasts", 70.0, |world, beat| {
            work(world, beat.t, TUGS as usize);
            if beat.every(SHIFT) {
                fresh_rocks(world, 100 + beat.count(SHIFT), 0.0);
            }
            if beat.every(0.5) {
                blast_a_rock(world, beat.count(0.5));
            }
        })
        .act("the rocks tumble", 55.0, |world, beat| {
            work(world, beat.t, TUGS as usize);
            if beat.every(SHIFT) {
                fresh_rocks(world, 200 + beat.count(SHIFT), 0.8);
            }
            if beat.every(0.25) {
                blast_a_rock(world, 500 + beat.count(0.25));
            }
        })
        .act("the beams go in", 50.0, |world, beat| {
            work(world, beat.t, 0);
            if beat.frame == 1 {
                let paid = world.resource::<Yield>().0;
                mark(world, format!("{paid} paying pulses in all"));
            }
        })
        .check("no beam burns", |world| {
            let hits = kit::count::<With<MiningBeamHit>>(world);
            let read = format!("{hits} beams on a rock");
            kit::claim(hits == 0, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .check("the unload took the canisters", |world| {
            let canisters = kit::count::<With<CargoCanister>>(world);
            let drops = kit::count::<With<MinedOreDrop>>(world);
            let read = format!("{canisters} canisters and {drops} ore drops");
            kit::claim(canisters + drops == 0, read)
        })
        .run()
}

fn berth(i: u32) -> Meters3 {
    Meters3::new((i as f32 - (TUGS as f32 - 1.0) / 2.0) * PITCH, 0.0, 0.0)
}

fn belt_rock(world: &World, i: u32, round: u32) -> ScenarioObjectConfig {
    kit::rock(
        world,
        &format!("belt_{i}_{round}"),
        berth(i) + Meters3::new(0.0, 0.0, -ROCK_AHEAD),
        ROCK_RADIUS,
        MetersPerSecond3::ZERO,
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<_> = (0..TUGS)
        .map(|i| kit::drifter(&format!("tug_{i}"), "base/mining_tug", berth(i)))
        .collect();
    objects.extend((0..TUGS).map(|i| belt_rock(world, i, 0)));
    kit::void_scene(world, NAME, objects)
}

/// Hold every tug on its berth with its bow swinging, keep the first `armed`
/// beams out, and clear the canisters that pile up.
fn work(world: &mut World, t: f32, armed: usize) {
    let tugs = kit::hulls_named(world, "tug_");
    for tug in &tugs {
        let Some(i) = world
            .get::<EntityId>(*tug)
            .and_then(|id| id.0.strip_prefix("tug_")?.parse::<u32>().ok())
        else {
            continue;
        };
        let phase = t * 0.5 + i as f32;
        let turn =
            Quat::from_rotation_y(phase.sin() * 0.2) * Quat::from_rotation_x(phase.cos() * 0.15);
        world.entity_mut(*tug).insert((
            Position(berth(i).to_engine()),
            Rotation(turn),
            LinearVelocity::ZERO,
            AngularVelocity::ZERO,
        ));
    }
    let emitters: Vec<(Entity, bool)> = world
        .query_filtered::<(Entity, &ChildOf), With<MiningSectionMarker>>()
        .iter(world)
        .map(|(emitter, parent)| {
            let at = tugs.iter().position(|tug| *tug == parent.parent());
            (emitter, at.is_some_and(|at| at < armed))
        })
        .collect();
    for (emitter, held) in emitters {
        world.entity_mut(emitter).insert(MiningSectionHeld(held));
    }
    let canisters = kit::all::<With<CargoCanister>>(world);
    let spare = canisters.len().saturating_sub(CANISTER_LIMIT);
    for canister in canisters.into_iter().take(spare) {
        world.despawn(canister);
    }
}

/// Take every worked rock away and put a whole one before each tug. With
/// `spin`, each turns at that many radians a second.
fn fresh_rocks(world: &mut World, round: u32, spin: f32) {
    let worked = kit::all::<With<AsteroidMarker>>(world);
    mark(
        world,
        format!("shift {round}: {} worked rocks away", worked.len()),
    );
    for rock in worked {
        world.despawn(rock);
    }
    for i in 0..TUGS {
        let rock = belt_rock(world, i, round);
        kit::spawn(world, &rock);
    }
    world.insert_resource(Tumble(spin));
}

/// How fast the rocks of this shift turn, in radians a second.
#[derive(Resource, Default)]
struct Tumble(f32);

/// Set off a small blast on the far side of one rock.
fn blast_a_rock(world: &mut World, n: u32) {
    let rocks = kit::all::<With<AsteroidMarker>>(world);
    if rocks.is_empty() {
        return;
    }
    let spin = world
        .get_resource::<Tumble>()
        .map_or(0.0, |tumble| tumble.0);
    if spin > 0.0 {
        for (i, rock) in rocks.iter().enumerate() {
            let axis = kit::dice_direction(i as u32);
            world.entity_mut(*rock).insert(AngularVelocity(axis * spin));
        }
    }
    let rock = rocks[n as usize % rocks.len()];
    let Some(centre) = world.get::<Position>(rock).map(|at| at.0) else {
        return;
    };
    let mut away = kit::dice_direction(n);
    away.z = -away.z.abs();
    let at = centre + away * Meters(90.0).to_engine();
    world.spawn((
        nova_blast(Meters(60.0).to_engine(), 400.0, DamageType::Explosive),
        Transform::from_translation(at),
    ));
}
