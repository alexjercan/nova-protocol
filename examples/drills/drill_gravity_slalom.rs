//! drill_gravity_slalom: a planet of every type, and what its pull does.
//!
//! Seven planets, one of each type, stand in a row with their wells apart.
//! Rocks and hulls are let go above each and fall, then thrown past each so
//! that the well bends their way and lets them go again. A body in a well
//! gains the speed that its loss of height pays for, whatever the time it
//! takes, so every fall and every pass is held against that sum. Then the
//! player flies a slalom through all seven wells on its autopilot.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_gravity_slalom";
const TYPES: usize = PlanetType::ALL.len();
const RADIUS: Meters = Meters(300.0);
/// Gives a well of 1.55 km, less than half the gap between two planets.
const MASS: f32 = 6_000.0;
const GAP: f32 = 3_600.0;
/// Where a probe is let go or thrown from, inside the part of the well where
/// the pull is a plain inverse square.
const RIM: f32 = 1_200.0;
/// How fast a probe is thrown past, and how far from the planet it aims.
const FLING: f32 = 200.0;
const ASIDE: f32 = 700.0;
/// How near the player has to come to a gate, meters.
const THROUGH: f32 = 300.0;
/// The most a measured speed may differ from the one the height pays for.
const SLACK: f32 = 0.05;
const HULLS: [&str; 4] = [
    "base/interceptor",
    "base/mining_tug",
    "base/light_freighter",
    "base/raider",
];

/// One body let go in a well.
struct Probe {
    id: String,
    /// The body once it stands, with where it was and how it flew then, in
    /// engine units.
    body: Option<(Entity, Vec3, Vec3)>,
    planet: usize,
    fling: bool,
    /// The nearest it came to the planet, engine units.
    least: f32,
    read: bool,
}

/// What the probes at one type of planet came to.
#[derive(Clone, Default)]
struct Reading {
    falls: u32,
    passes: u32,
    /// The worst share by which a speed was off.
    worst: f32,
    /// The least and the most a pass was bent, in degrees.
    bent: Option<(f32, f32)>,
}

#[derive(Resource, Default)]
struct Slalom {
    probes: Vec<Probe>,
    readings: BTreeMap<&'static str, Reading>,
    thrown: u32,
    /// The gate the player flies to, those reached, and those missed.
    gate: usize,
    reached: u32,
    missed: u32,
    /// The wells that owned the player.
    wells: BTreeSet<Entity>,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Slalom>();
        })
        .hold("seven planets", 10.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 7_000.0, 11_000.0), Meters3::ZERO);
        })
        .check("a well for every type", |world| {
            let wells = kit::count::<With<GravityWell>>(world);
            kit::claim(wells == TYPES, format!("{wells} wells of {TYPES}"))
        })
        .act("let go above the ground", 90.0, |world, beat| {
            if beat.every(1.0) {
                let n = beat.count(1.0);
                let planet = n as usize % TYPES;
                let out = kit::dice_direction(n + 60);
                drop_a_probe(world, planet, planet_at(planet) + Meters3(out * RIM), None);
            }
            read_the_probes(world);
        })
        .check("a fall gains the speed its height pays", |world| {
            read_the_sum(world, "falls", |reading| reading.falls)
        })
        .check("the ground holds what fell", |world| {
            let mut sunk = 0;
            let mut lying = 0;
            for body in fallen(world) {
                let Some(at) = kit::centre_of(world, body) else {
                    continue;
                };
                let height = (0..TYPES)
                    .map(|planet| at.distance(planet_at(planet)).get())
                    .fold(f32::MAX, f32::min);
                sunk += u32::from(height < RADIUS.get() * 0.5);
                lying += u32::from(height < RADIUS.get() * 1.6);
            }
            let read = format!("{lying} bodies on the ground, {sunk} under it");
            kit::claim(sunk == 0 && lying > 0, read)
        })
        .act("thrown past", 90.0, |world, beat| {
            if beat.every(1.0) {
                throw_past(world, beat.count(1.0));
            }
            read_the_probes(world);
        })
        .enter(clear_the_probes)
        .check("a pass gives back what it took", |world| {
            read_the_sum(world, "passes", |reading| reading.passes)
        })
        .check("every pass is bent", |world| {
            let readings = &world.resource::<Slalom>().readings;
            let read: Vec<String> = readings
                .iter()
                .filter_map(|(name, reading)| {
                    let (least, most) = reading.bent?;
                    Some(format!("{name} {least:.0} to {most:.0} deg"))
                })
                .collect();
            let ok = readings.len() == TYPES
                && readings
                    .values()
                    .all(|reading| reading.bent.is_some_and(|(least, _)| least > 5.0));
            kit::claim(ok, read.join(", "))
        })
        .act("the slalom", 130.0, |world, beat| {
            slalom(world, beat);
            if beat.every(2.0) {
                throw_past(world, beat.count(2.0) + 200);
            }
            read_the_probes(world);
        })
        .enter(clear_the_probes)
        .check("the player flew the gates", |world| {
            let slalom = world.resource::<Slalom>();
            let read = format!(
                "{} gates reached, {} missed, {} wells crossed",
                slalom.reached,
                slalom.missed,
                slalom.wells.len()
            );
            let ok = slalom.reached >= 4 && slalom.missed == 0 && slalom.wells.len() >= 4;
            kit::claim(ok, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<ScenarioObjectConfig> = PlanetType::ALL
        .into_iter()
        .enumerate()
        .map(|(i, planet_type)| {
            kit::planet(
                &format!("planet_{i}"),
                planet_at(i),
                planet_type,
                RADIUS,
                90 + i as u32,
                MASS,
            )
        })
        .collect();
    let start = gate_at(0) + Meters3::new(-3_000.0, 0.0, 0.0);
    objects.push(kit::player_ship("player", "base/patrol_picket", start));
    kit::void_scene(world, NAME, objects)
}

fn planet_at(i: usize) -> Meters3 {
    Meters3::new((i as f32 - (TYPES - 1) as f32 / 2.0) * GAP, 0.0, 0.0)
}

/// The gates pass the planets on one side and the other, inside their wells.
/// The way back takes them the other way round.
fn gate_at(gate: usize) -> Meters3 {
    let lap = gate % (2 * TYPES);
    let planet = if lap < TYPES {
        lap
    } else {
        2 * TYPES - 1 - lap
    };
    let side = if lap.is_multiple_of(2) { 1.0 } else { -1.0 };
    planet_at(planet) + Meters3::new(0.0, 0.0, side * 1_000.0)
}

/// Let a rock or a hull go at `at`: at rest, or thrown along `way` in m/s.
fn drop_a_probe(world: &mut World, planet: usize, at: Meters3, way: Option<Vec3>) {
    let n = {
        let mut slalom = world.resource_mut::<Slalom>();
        slalom.thrown += 1;
        slalom.thrown
    };
    let id = format!("probe_{n:04}");
    let velocity = MetersPerSecond3(way.unwrap_or(Vec3::ZERO));
    let object = if n % 3 == 0 {
        kit::rock(world, &id, at, Meters(8.0), velocity)
    } else {
        let design = HULLS[n as usize % HULLS.len()];
        kit::moving(kit::drifter(&id, design, at), velocity)
    };
    kit::spawn(world, &object);
    world.resource_mut::<Slalom>().probes.push(Probe {
        id,
        body: None,
        planet,
        fling: way.is_some(),
        least: f32::MAX,
        read: false,
    });
}

/// The probe's body, and its place and velocity when it was first seen.
fn first_seen(world: &mut World, id: &str) -> Option<(Entity, Vec3, Vec3)> {
    let body = kit::hull_named(world, id).or_else(|| kit::body_named(world, id))?;
    let at = kit::centre_of(world, body)?.to_engine();
    let velocity = MetersPerSecond3(kit::velocity_of(world, body)).to_engine();
    // A body has no place before its first physics step.
    (at.is_finite() && at.length() < 1.0e6).then_some((body, at, velocity))
}

fn throw_past(world: &mut World, n: u32) {
    let planet = n as usize % TYPES;
    let way = kit::dice_direction(n + 300);
    let across = way.any_orthonormal_vector();
    // On the rim, so far aside that the bent way still clears the ground.
    let back = (RIM * RIM - ASIDE * ASIDE).sqrt();
    let at = planet_at(planet) + Meters3(across * ASIDE - way * back);
    drop_a_probe(world, planet, at, Some(way * FLING));
}

/// Hold each probe's speed against the one its height pays for: a fall near
/// the ground, a pass where it leaves the rim again.
fn read_the_probes(world: &mut World) {
    let mut probes = std::mem::take(&mut world.resource_mut::<Slalom>().probes);
    for probe in &mut probes {
        if probe.read {
            continue;
        }
        if probe.body.is_none() {
            probe.body = first_seen(world, &probe.id);
        }
        let Some((body, from, way)) = probe.body else {
            continue;
        };
        let name = format!("planet_{}", probe.planet);
        let Some(planet) = kit::body_named(world, &name) else {
            continue;
        };
        let (Some(at), Some(middle), Some(well)) = (
            kit::centre_of(world, body),
            kit::centre_of(world, planet),
            world.get::<GravityWell>(planet).cloned(),
        ) else {
            continue;
        };
        let middle = middle.to_engine();
        let height = (at.to_engine() - middle).length();
        let start = (from - middle).length();
        probe.least = probe.least.min(height);
        let there = if probe.fling {
            probe.least < start * 0.8 && height > start * 0.97
        } else {
            height < well.body_radius * 1.5
        };
        if !there {
            continue;
        }
        probe.read = true;
        let velocity = MetersPerSecond3(kit::velocity_of(world, body)).to_engine();
        let paid = way.length_squared() + 2.0 * well.mu * (1.0 / height - 1.0 / start);
        let expected = paid.max(0.0).sqrt();
        let off = (velocity.length() - expected).abs() / expected.max(0.1);
        let bent = velocity.angle_between(way).to_degrees();
        let mut slalom = world.resource_mut::<Slalom>();
        let reading = slalom
            .readings
            .entry(PlanetType::ALL[probe.planet].name())
            .or_default();
        reading.worst = reading.worst.max(off);
        if probe.fling {
            reading.passes += 1;
            let (least, most) = reading.bent.unwrap_or((bent, bent));
            reading.bent = Some((least.min(bent), most.max(bent)));
        } else {
            reading.falls += 1;
        }
    }
    world.resource_mut::<Slalom>().probes = probes;
}

/// Every type was read at least five times, and no speed was off by much.
fn read_the_sum(
    world: &mut World,
    what: &str,
    of: impl Fn(&Reading) -> u32,
) -> Result<String, String> {
    let readings = &world.resource::<Slalom>().readings;
    let read: Vec<String> = readings
        .iter()
        .map(|(name, reading)| {
            format!(
                "{name} {} {what} off by {:.1}%",
                of(reading),
                reading.worst * 100.0
            )
        })
        .collect();
    let ok = readings.len() == TYPES
        && readings
            .values()
            .all(|reading| of(reading) >= 5 && reading.worst < SLACK);
    kit::claim(ok, read.join(", "))
}

fn fallen(world: &World) -> Vec<Entity> {
    world
        .resource::<Slalom>()
        .probes
        .iter()
        .filter(|probe| probe.read && !probe.fling)
        .filter_map(|probe| Some(probe.body?.0))
        .collect()
}

/// Take the probes and their pieces out, so that the next act starts clean.
fn clear_the_probes(world: &mut World) {
    world.resource_mut::<Slalom>().probes.clear();
    let bodies: Vec<Entity> = world
        .query_filtered::<(Entity, &EntityId), Or<(With<AsteroidMarker>, With<SpaceshipRootMarker>)>>()
        .iter(world)
        .filter(|(_, id)| id.0.starts_with("probe_"))
        .map(|(body, _)| body)
        .collect();
    for body in bodies {
        world.despawn(body);
    }
    kit::trim_the_wrecks(world, 0);
}

/// Fly from gate to gate, each inside a well, on the GOTO the chart sets. A
/// gate counts as soon as the ship is through it: the pull there is more than
/// the RCS can hold, so the order hovers at the mark and need not end.
fn slalom(world: &mut World, beat: Beat) {
    let Some(player) = the_player(world) else {
        return;
    };
    if let Some(well) = world.get::<DominantWell>(player).copied() {
        world.resource_mut::<Slalom>().wells.insert(well.0);
    }
    let gate = world.resource::<Slalom>().gate;
    let gap = kit::centre_of(world, player).map_or(f32::MAX, |at| at.distance(gate_at(gate)).get());
    let through = gap < THROUGH;
    let flying = world.get::<Autopilot>(player).is_some();
    if flying && !through {
        return;
    }
    // The first frame has no order yet: that is no missed gate.
    if through || beat.t > 1.0 {
        let mut slalom = world.resource_mut::<Slalom>();
        slalom.gate += 1;
        if through {
            slalom.reached += 1;
        } else {
            slalom.missed += 1;
        }
        mark(world, format!("gate {gate}: {gap:.0} m"));
    }
    let to = gate_at(world.resource::<Slalom>().gate).to_engine();
    world.entity_mut(player).insert((
        FlightArrivalStandoff(Meters(150.0).to_engine()),
        Autopilot::engage(AutopilotAction::GotoPos { position: to }),
    ));
}
