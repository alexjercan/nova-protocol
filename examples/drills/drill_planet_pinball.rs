//! drill_planet_pinball: gravity wells that overlap, and bodies thrown in.
//!
//! Five planets stand so close that every point between them is inside two or
//! three wells. Rocks and hulls are thrown through at rising speeds, then
//! spawned at the very centre of a planet and just under its surface, where a
//! solver has no good way out. The drill is after the well sum for many
//! bodies, deep penetration against a planet's collider, and a position or a
//! velocity that stops being a number.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_planet_pinball";
const PLANETS: u32 = 5;
const PLANET_RADIUS: Meters = Meters(300.0);
/// Gives each well a reach of about 1.26 km, more than the gap between two.
const PLANET_MASS: f32 = 4_000.0;
/// How far the planets stand from the middle.
const RING: f32 = 850.0;
/// Bodies thrown and not yet cleared: more than this and the oldest go.
const LIMIT: usize = 48;
/// The hulls thrown, in turn.
const HULLS: [&str; 4] = [
    "base/interceptor",
    "base/mining_tug",
    "base/light_freighter",
    "base/raider",
];

/// The next thrown body's number.
#[derive(Resource, Default)]
struct Thrown(u32);

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Thrown>();
        })
        .hold("five planets alone", 15.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 1_600.0, 2_600.0), Meters3::ZERO);
        })
        .act("rocks let go at rest", 45.0, |world, beat| {
            if beat.every(1.0) {
                throw(world, 0.0, true);
            }
        })
        .act("hulls thrown through", 60.0, |world, beat| {
            if beat.every(1.0) {
                throw(world, 400.0, false);
            }
        })
        .act("rocks and hulls at speed", 55.0, |world, beat| {
            if beat.every(0.5) {
                throw(world, 3_000.0, beat.count(0.5) % 2 == 0);
            }
        })
        .act("spawned inside the planets", 60.0, |world, beat| {
            if beat.every(1.5) {
                bury(world, beat.count(1.5));
            }
        })
        .hold("the wells take what is left", 55.0)
        .check("every planet stands", |world| {
            let planets = kit::count::<With<PlanetMarker>>(world);
            let read = format!("{planets} planets of {PLANETS}");
            kit::claim(planets == PLANETS as usize, read)
        })
        .hold("unloaded", 15.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .check("the unload took the planets", |world| {
            let planets = kit::count::<With<PlanetMarker>>(world);
            let read = format!("{planets} planets");
            kit::claim(planets == 0, read)
        })
        .run()
}

fn planet_at(i: u32) -> Meters3 {
    let angle = i as f32 / PLANETS as f32 * std::f32::consts::TAU;
    Meters3::new(angle.cos() * RING, 0.0, angle.sin() * RING)
}

fn scene(world: &World) -> ScenarioConfig {
    let kinds = [
        PlanetType::BarrenRock,
        PlanetType::IceWorld,
        PlanetType::Volcanic,
        PlanetType::Temperate,
        PlanetType::GasGiant,
    ];
    let planets = (0..PLANETS)
        .map(|i| {
            kit::planet(
                &format!("planet_{i}"),
                planet_at(i),
                kinds[i as usize % kinds.len()],
                PLANET_RADIUS,
                40 + i,
                PLANET_MASS,
            )
        })
        .collect();
    kit::void_scene(world, NAME, planets)
}

/// The next body: a rock or a hull at `at`, moving at `velocity`.
fn launch(world: &mut World, at: Meters3, velocity: MetersPerSecond3, rock: bool) {
    let n = {
        let mut thrown = world.resource_mut::<Thrown>();
        thrown.0 += 1;
        thrown.0
    };
    let id = format!("thrown_{n:05}");
    let body = if rock {
        kit::rock(
            world,
            &id,
            at,
            Meters(6.0 + 10.0 * kit::dice(n, 5)),
            velocity,
        )
    } else {
        kit::moving(
            kit::drifter(&id, HULLS[n as usize % HULLS.len()], at),
            velocity,
        )
    };
    kit::spawn(world, &body);
    cull(world);
}

/// Throw one body from the rim of the ring across it.
fn throw(world: &mut World, speed: f32, rock: bool) {
    let n = world.resource::<Thrown>().0;
    let from = kit::dice_direction(n + 500);
    let at = Meters3(from * Vec3::new(1.0, 0.4, 1.0) * 1_300.0 + Vec3::Y * 420.0);
    let to = planet_at(n % PLANETS);
    let heading = (to.get() - at.get()).normalize_or(Vec3::X);
    launch(world, at, MetersPerSecond3(heading * speed), rock);
}

/// Spawn one body at a planet's centre, and one just under its surface.
fn bury(world: &mut World, round: u32) {
    let centre = planet_at(round % PLANETS);
    let under = Meters3(kit::dice_direction(round) * PLANET_RADIUS.get() * 0.9);
    launch(
        world,
        centre,
        MetersPerSecond3::ZERO,
        round.is_multiple_of(2),
    );
    launch(
        world,
        centre + under,
        MetersPerSecond3::ZERO,
        round % 2 == 1,
    );
    if round.is_multiple_of(10) {
        mark(
            world,
            format!("round {round}: buried in planet {}", round % PLANETS),
        );
    }
}

/// Despawn the oldest thrown bodies over [`LIMIT`].
fn cull(world: &mut World) {
    let mut thrown: Vec<(String, Entity)> = world
        .query_filtered::<(Entity, &EntityId), Or<(With<AsteroidMarker>, With<SpaceshipRootMarker>)>>()
        .iter(world)
        .filter(|(_, id)| id.0.starts_with("thrown_"))
        .map(|(body, id)| (id.0.clone(), body))
        .collect();
    thrown.sort();
    let spare = thrown.len().saturating_sub(LIMIT);
    for (_, body) in thrown.into_iter().take(spare) {
        world.despawn(body);
    }
}
