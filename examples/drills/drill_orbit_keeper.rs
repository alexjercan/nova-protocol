//! drill_orbit_keeper: many ships that hold orbits at several radii.
//!
//! Two planets carry four rings each, and four ships fly each ring under the
//! scenario's orbit order. The rings are taken from part speed, held for many
//! laps, held while the ships are kicked out of them, and at last exchanged:
//! every ship is put on another ring and has to settle there. Radius and speed
//! are read each frame against the ring the ship began on.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_orbit_keeper";
const PLANETS: [(&str, Meters3, PlanetType); 2] = [
    (
        "keep_a",
        Meters3::new(-3_500.0, 0.0, 0.0),
        PlanetType::Temperate,
    ),
    (
        "keep_b",
        Meters3::new(3_500.0, 0.0, 0.0),
        PlanetType::GasGiant,
    ),
];
const RADIUS: Meters = Meters(300.0);
/// Gives a well of 1.8 km, whose rings may lie from 480 m to 1.37 km out.
const MASS: f32 = 8_000.0;
const RINGS: [f32; 4] = [600.0, 820.0, 1_040.0, 1_260.0];
const ON_A_RING: usize = 4;
const SHIPS: usize = PLANETS.len() * RINGS.len() * ON_A_RING;
const HULLS: [&str; 4] = [
    "base/interceptor",
    "base/patrol_picket",
    "base/mining_tug",
    "base/raider",
];
/// How far a held ring may breathe, as a share of its radius, and how far a
/// speed may be from the circular one.
const BREATH: f32 = 0.15;
const PACE: f32 = 0.15;
/// The share of the circular speed a ship has when it is told to take a ring. It
/// spawns at the whole speed: no engine burns before the order, and at this one
/// it falls into the planet in seconds.
const SLOW: f32 = 0.8;
/// The kick, meters per second.
const KICK: f32 = 15.0;

/// What one ship did since the last reset.
#[derive(Clone, Copy, Default)]
struct Watch {
    /// The least and the most radius, meters.
    least: f32,
    most: f32,
    /// The worst share its speed was off the circular one.
    off: f32,
    /// Radians flown about the planet.
    swept: f32,
    last: Vec3,
    frames: u32,
}

#[derive(Resource, Default)]
struct Keep {
    /// How many rings further out than its first each ship now flies.
    shift: usize,
    watch: BTreeMap<usize, Watch>,
    kicks: u32,
    /// The ships that held a ring again since the last kick. A ship corrects a
    /// ring now and then for as long as it flies it, so they need not all hold
    /// at one moment.
    settled: BTreeSet<usize>,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Keep>();
            kit::keep_the_order_log(app);
        })
        .hold("the rings empty", 8.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 5_500.0, 5_500.0), Meters3::ZERO);
        })
        .act("rings taken", 60.0, |world, beat| {
            if beat.every(20.0) {
                tally(world, "taking the rings");
            }
        })
        .enter(|world| {
            put_the_ships(world);
            order_the_orbits(world, 0);
        })
        .check("every ship took its ring", |world| {
            let done = world.resource::<kit::OrderLog>().done_with("orbit_0_");
            let held = holding(world);
            let read = format!("{done} orders done, {held} of {SHIPS} hold");
            kit::claim(done == SHIPS && held == SHIPS, read)
        })
        .act("rings held", 110.0, |world, beat| {
            watch_the_rings(world);
            if beat.every(20.0) {
                tally(world, "holding");
            }
        })
        .enter(forget)
        .check("the rings hold their radius", |world| {
            let watch = &world.resource::<Keep>().watch;
            let worst = watch
                .values()
                .map(|watch| (watch.most - watch.least) / watch.least.max(1.0))
                .fold(0.0, f32::max);
            let read = format!(
                "{} rings, the worst breathed by {:.1}%",
                watch.len(),
                worst * 100.0
            );
            kit::claim(watch.len() == SHIPS && worst < BREATH, read)
        })
        .check("the speed is the circular one", |world| {
            let watch = &world.resource::<Keep>().watch;
            let worst = watch.values().map(|watch| watch.off).fold(0.0, f32::max);
            let read = format!("the worst was off by {:.1}%", worst * 100.0);
            kit::claim(watch.len() == SHIPS && worst < PACE, read)
        })
        .check("the ships went round", |world| {
            let laps: Vec<f32> = world
                .resource::<Keep>()
                .watch
                .values()
                .map(|watch| watch.swept / std::f32::consts::TAU)
                .collect();
            let least = laps.iter().copied().fold(f32::MAX, f32::min);
            let all: f32 = laps.iter().sum();
            let read = format!("{all:.1} laps in all, the slowest {least:.2}");
            kit::claim(laps.len() == SHIPS && least > 0.5 && all > 32.0, read)
        })
        .act("kicked out of the ring", 130.0, |world, beat| {
            // The last kick leaves the ships time to come back.
            if beat.every(12.0) && beat.t < 50.0 {
                kick(world, beat);
            }
            see_who_settled(world);
            if beat.every(6.0) {
                tally(world, "kicked");
            }
        })
        .check("kicked ships come back to a ring", |world| {
            let kicks = world.resource::<Keep>().kicks;
            let settled = world.resource::<Keep>().settled.len();
            let (near, worst) = nearness(world);
            let read = format!(
                "{kicks} kicks, {settled} of {SHIPS} held again after the last, {near} near their \
                 ring, worst {worst:.0} m"
            );
            kit::claim(kicks >= 100 && settled == SHIPS && near == SHIPS, read)
        })
        .act("rings exchanged", 75.0, |world, beat| {
            if beat.every(15.0) {
                tally(world, "exchanged");
            }
        })
        .enter(|world| {
            world.resource_mut::<Keep>().shift = 1;
            put_the_ships(world);
            order_the_orbits(world, 1);
        })
        .check("every ship took its new ring", |world| {
            let log = world.resource::<kit::OrderLog>();
            let (done, failed) = (log.done_with("orbit_1_"), log.of("failed"));
            let held = holding(world);
            let (near, worst) = nearness(world);
            let read = format!(
                "{done} orders done, {failed} failed, {held} hold, {near} near, worst {worst:.0} m"
            );
            let ok = done == SHIPS && failed == 0 && held == SHIPS && near == SHIPS;
            kit::claim(ok, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = Vec::new();
    for (i, (id, at, planet_type)) in PLANETS.into_iter().enumerate() {
        objects.push(kit::planet(
            id,
            at,
            planet_type,
            RADIUS,
            60 + i as u32,
            MASS,
        ));
    }
    for i in 0..SHIPS {
        let (at, way) = berth(i, 0, 1.0);
        let ship = kit::ai_ship(
            &format!("keeper_{i}"),
            HULLS[i % HULLS.len()],
            Allegiance::Neutral,
            at,
        );
        objects.push(kit::moving(ship, way));
    }
    kit::void_scene(world, NAME, objects)
}

fn planet_of(i: usize) -> usize {
    i / (RINGS.len() * ON_A_RING)
}

/// The radius of the ring ship `i` flies when the rings are `shift` on.
fn ring_of(i: usize, shift: usize) -> f32 {
    RINGS[(i / ON_A_RING + shift) % RINGS.len()]
}

/// Where ship `i` starts its ring, and `share` of the speed the ring needs.
fn berth(i: usize, shift: usize, share: f32) -> (Meters3, MetersPerSecond3) {
    let ring = ring_of(i, shift);
    // Each ring a little turned against the next.
    let turn = (i % ON_A_RING) as f32 / ON_A_RING as f32 * std::f32::consts::TAU
        + (i / ON_A_RING) as f32 * 0.4;
    let out = Vec3::new(turn.cos(), 0.0, turn.sin());
    let along = Vec3::new(-turn.sin(), 0.0, turn.cos());
    let speed = circular_orbit_speed(MASS, Meters(ring).to_engine());
    (
        PLANETS[planet_of(i)].1 + Meters3(out * ring),
        MetersPerSecond3::from_engine(along * speed * share),
    )
}

fn put_the_ships(world: &mut World) {
    let shift = world.resource::<Keep>().shift;
    for i in 0..SHIPS {
        if let Some(ship) = kit::hull_named(world, &format!("keeper_{i}")) {
            let (at, way) = berth(i, shift, SLOW);
            kit::place(world, ship, at, Quat::IDENTITY, way);
        }
    }
}

fn order_the_orbits(world: &mut World, round: usize) {
    for i in 0..SHIPS {
        kit::act_out(
            world,
            &OrbitShipActionConfig {
                order: format!("orbit_{round}_{i}"),
                ship: format!("keeper_{i}"),
                well: WellTargetType::Authored(PLANETS[planet_of(i)].0.to_string()),
            },
        );
    }
}

/// How many ships keep station on a ring now.
fn holding(world: &mut World) -> usize {
    world
        .query::<&Autopilot>()
        .iter(world)
        .filter(|autopilot| {
            matches!(autopilot.action, AutopilotAction::Orbit { .. })
                && matches!(autopilot.phase, AutopilotPhase::Hold)
        })
        .count()
}

/// Note every ship that keeps station on a ring now.
fn see_who_settled(world: &mut World) {
    for i in 0..SHIPS {
        let holds = kit::hull_named(world, &format!("keeper_{i}"))
            .and_then(|ship| world.get::<Autopilot>(ship))
            .is_some_and(|autopilot| matches!(autopilot.phase, AutopilotPhase::Hold));
        if holds {
            world.resource_mut::<Keep>().settled.insert(i);
        }
    }
}

/// How many ships fly near the ring they were put on, and the worst miss.
fn nearness(world: &mut World) -> (usize, f32) {
    let shift = world.resource::<Keep>().shift;
    let mut near = 0;
    let mut worst: f32 = 0.0;
    for i in 0..SHIPS {
        let Some(out) = radius_of(world, i) else {
            continue;
        };
        let ring = ring_of(i, shift);
        let miss = (out.length() - ring).abs();
        near += usize::from(miss < ring * 0.25);
        worst = worst.max(miss);
    }
    (near, worst)
}

/// From the planet's centre to ship `i`, meters.
fn radius_of(world: &mut World, i: usize) -> Option<Vec3> {
    let ship = kit::hull_named(world, &format!("keeper_{i}"))?;
    let at = kit::centre_of(world, ship)?;
    Some(at.get() - PLANETS[planet_of(i)].1.get())
}

fn forget(world: &mut World) {
    world.resource_mut::<Keep>().watch.clear();
}

fn watch_the_rings(world: &mut World) {
    for i in 0..SHIPS {
        let Some(out) = radius_of(world, i) else {
            continue;
        };
        let Some(ship) = kit::hull_named(world, &format!("keeper_{i}")) else {
            continue;
        };
        let radius = out.length();
        let circular = Meters::from_engine(circular_orbit_speed(MASS, Meters(radius).to_engine()));
        let off = (kit::velocity_of(world, ship).length() / circular.get() - 1.0).abs();
        let mut keep = world.resource_mut::<Keep>();
        let watch = keep.watch.entry(i).or_default();
        if watch.frames == 0 {
            watch.least = radius;
            watch.most = radius;
        } else {
            watch.swept += out.angle_between(watch.last);
        }
        watch.least = watch.least.min(radius);
        watch.most = watch.most.max(radius);
        watch.off = watch.off.max(off);
        watch.last = out;
        watch.frames += 1;
    }
}

/// Push every ship a random way.
fn kick(world: &mut World, beat: Beat) {
    let round = beat.count(12.0);
    world.resource_mut::<Keep>().settled.clear();
    for i in 0..SHIPS {
        let Some(ship) = kit::hull_named(world, &format!("keeper_{i}")) else {
            continue;
        };
        let way = kit::dice_direction(round * 100 + i as u32) * KICK;
        if let Some(mut velocity) = world.get_mut::<LinearVelocity>(ship) {
            velocity.0 += MetersPerSecond3(way).to_engine();
            world.resource_mut::<Keep>().kicks += 1;
        }
    }
}

fn tally(world: &mut World, what: &str) {
    let held = holding(world);
    let (near, worst) = nearness(world);
    let shift = world.resource::<Keep>().shift;
    let mut astray = String::new();
    for i in 0..SHIPS {
        match radius_of(world, i) {
            None => astray += &format!(" {i}: gone"),
            Some(out) => {
                let phase = kit::hull_named(world, &format!("keeper_{i}"))
                    .and_then(|ship| world.get::<Autopilot>(ship))
                    .map(|autopilot| autopilot.phase);
                let far = (out.length() - ring_of(i, shift)).abs() > 60.0;
                if far || phase != Some(AutopilotPhase::Hold) {
                    let ring = ring_of(i, shift);
                    astray += &format!(
                        " {i} {phase:?}: {:.0}/{ring:.0}, {:.0} off its plane;",
                        out.length(),
                        out.y
                    );
                }
            }
        }
    }
    mark(
        world,
        format!("{what}: {held} of {SHIPS} hold, {near} near, worst {worst:.0} m; astray{astray}"),
    );
}
