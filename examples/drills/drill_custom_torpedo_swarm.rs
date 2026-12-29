//! drill_custom_torpedo_swarm: mixed salvos from all sides at a ship that
//! moves.
//!
//! Eight racks around a flying warship each carry another torpedo design than
//! their neighbor, none of them from the catalog. Salvo after salvo leaves
//! them, four torpedoes at first and over a hundred at the end, while the
//! warship and its two gun platforms keep moving and defend themselves. The
//! drill tallies each salvo by itself: how many were shot down and how many
//! got through.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeSet;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_custom_torpedo_swarm";
const DESIGNS: [kit::TorpedoDesign; 4] = [
    kit::TorpedoDesign {
        name: "needle",
        acceleration: MetersPerSecondSquared(137.8),
        health: 4.0,
        blast: 150.0,
        reach: Meters(60.0),
        steer: 4.0,
        weave: 0.0,
    },
    kit::TorpedoDesign {
        name: "brick",
        acceleration: MetersPerSecondSquared(31.1),
        health: 250.0,
        blast: 600.0,
        reach: Meters(120.0),
        steer: 3.0,
        weave: 0.0,
    },
    kit::TorpedoDesign {
        name: "snake",
        acceleration: MetersPerSecondSquared(66.7),
        health: 20.0,
        blast: 250.0,
        reach: Meters(80.0),
        steer: 3.5,
        weave: 0.5,
    },
    kit::TorpedoDesign {
        name: "mule",
        acceleration: MetersPerSecondSquared(48.9),
        health: 80.0,
        blast: 250.0,
        reach: Meters(80.0),
        steer: 1.5,
        weave: 0.2,
    },
];
const RACKS: u32 = 8;
/// Tubes along one side of a rack: 8 racks of 16 are 128 tubes.
const RACK_SIDE: usize = 4;
const STANDOFF: Meters = Meters(2_600.0);
/// Seconds between two salvos: enough for the slowest torpedo to arrive.
const ROUND: f32 = 16.0;
/// Torpedoes in each salvo of one act.
const SALVOS: [usize; 6] = [4, 12, 24, 48, 80, 128];
const PLATFORMS: u32 = 2;
/// The circle the defenders fly: its radius, meters, and their speed in
/// radians per second.
const CIRCLE: f32 = 450.0;
const PACE: f32 = 0.16;

/// How many torpedoes the salvo of the moment is, and the defenders lost.
#[derive(Resource, Default)]
struct Swarm {
    due: usize,
    lost: u32,
}

/// The tubes of the racks that have fired, by salvo. The warship has tubes of
/// its own, and fires them as it likes.
#[derive(Resource, Default)]
struct Launched(BTreeSet<(u32, Entity)>);

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Swarm>();
            app.init_resource::<Launched>();
            app.add_observer(
                |launch: On<TorpedoLaunched>,
                 torpedoes: Query<&TorpedoSectionPartOf>,
                 tubes: Query<&ChildOf>,
                 ships: Query<&EntityId>,
                 tally: Res<kit::TorpedoTally>,
                 mut launched: ResMut<Launched>| {
                    let Ok(tube) = torpedoes.get(launch.torpedo) else {
                        return;
                    };
                    let ship = tubes.get(tube.0).and_then(|of| ships.get(of.parent()));
                    if ship.is_ok_and(|id| id.0.starts_with("rack_")) {
                        launched.0.insert((tally.salvo, tube.0));
                    }
                },
            );
            kit::keep_the_torpedo_tally(app);
            kit::keep_the_fire_log(app);
        })
        .act("the warship circles", 14.0, |world, beat| {
            lead_the_defenders(world, beat.t);
        })
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(1_000.0, 1_300.0, 1_700.0),
                Meters3::ZERO,
            );
        })
        .act("the salvos grow", ROUND * 6.0, |world, beat| {
            let salvo = beat.count(ROUND) as usize;
            if beat.every(ROUND) {
                order_a_salvo(world, 1 + salvo as u32, SALVOS[salvo.min(5)]);
            }
            run_the_racks(world, salvo as u32);
            lead_the_defenders(world, 14.0 + beat.t);
        })
        .check("each salvo was as large as ordered", |world| {
            let launched = &world.resource::<Launched>().0;
            let flown: Vec<usize> = (1..=6)
                .map(|i| launched.iter().filter(|(salvo, _)| *salvo == i).count())
                .collect();
            let read = format!("ordered {SALVOS:?}, flown {flown:?}");
            kit::claim(flown == SALVOS, read)
        })
        .act("largest salvos back to back", ROUND * 6.0, |world, beat| {
            let salvo = beat.count(ROUND);
            if beat.every(ROUND) {
                order_a_salvo(world, 7 + salvo, 96);
            }
            run_the_racks(world, 6 + salvo);
            lead_the_defenders(world, 110.0 + beat.t);
        })
        .check("the defenders shot torpedoes down", |world| {
            let all = world.resource::<kit::TorpedoTally>().all();
            kit::claim(all.launched > 600 && all.shot_down > 60, all.read())
        })
        .act("a stream without a pause", 70.0, |world, beat| {
            // Four tubes twice a second, of the other four racks each time.
            let step = beat.count(0.5);
            if beat.every(0.5) {
                order_a_salvo(world, 100 + step, 4);
            }
            run_the_racks(world, step * 4);
            lead_the_defenders(world, 206.0 + beat.t);
        })
        .check("a swarm gets through", |world| {
            let all = world.resource::<kit::TorpedoTally>().all();
            let swarm = world.resource::<Swarm>();
            let hits = world.resource::<kit::FireLog>().hits.clone();
            let read = format!(
                "{}; {} defenders lost; hits {hits:?}",
                all.read(),
                swarm.lost
            );
            kit::claim(
                all.reached > 50 && hits.get("explosive").copied().unwrap_or(0) > 100,
                read,
            )
        })
        .hold("the last ones end", 22.0)
        .enter(|world| {
            world.resource_mut::<Swarm>().due = 0;
            let racks = kit::hulls_named(world, "rack_");
            kit::pull::<TorpedoSectionMarker, _>(world, &racks, TorpedoSectionInput(false));
            for salvo in 1..=12 {
                let count = world.resource::<kit::TorpedoTally>().of_salvo(salvo);
                mark(world, format!("salvo {salvo}: {}", count.read()));
            }
            for design in &DESIGNS {
                let count = world.resource::<kit::TorpedoTally>().of_design(design.name);
                mark(world, format!("{}: {}", design.name, count.read()));
            }
        })
        .check("every torpedo has an end", |world| {
            let all = world.resource::<kit::TorpedoTally>().all();
            let flying = kit::count::<With<TorpedoProjectileMarker>>(world) as u32;
            let ended = all.shot_down + all.duds + all.reached + all.lost;
            let read = format!("{}, {flying} still fly", all.read());
            kit::claim(all.launched == ended + flying, read)
        })
        .hold("unloaded", 18.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<_> = (0..RACKS)
        .map(|i| {
            let at = kit::shell_point(i, RACKS, STANDOFF);
            let design = &DESIGNS[i as usize % DESIGNS.len()];
            let rack = kit::custom_rack(world, &format!("rack_{i}"), at, RACK_SIDE, design);
            kit::turned(rack, kit::facing_the_middle(at))
        })
        .collect();
    objects.push(warship("war_0_0"));
    objects.extend((0..PLATFORMS).map(|i| platform(world, &format!("gun_{i}_0"), i)));
    kit::void_scene(world, NAME, objects)
}

/// The defenders shoot at torpedoes by themselves, so they have a crew; the
/// drill has their helm.
fn crewed() -> SpaceshipController {
    SpaceshipController::AI(AIControllerConfig {
        pd_range: Some(Meters(1_500.0)),
        // Racks are targets too, and they are out of this.
        engage_range: Some(Meters(500.0)),
        ..default()
    })
}

fn warship(id: &str) -> ScenarioObjectConfig {
    kit::ship(
        id,
        "base/line_warship",
        Some(Allegiance::Player),
        crewed(),
        Meters3::new(CIRCLE, 0.0, 0.0),
    )
}

fn platform(world: &World, id: &str, i: u32) -> ScenarioObjectConfig {
    let side = if i == 0 { 1.0 } else { -1.0 };
    kit::pdc_battery(
        world,
        id,
        Allegiance::Player,
        crewed(),
        Meters3::new(-CIRCLE, side * 200.0, 0.0),
        5,
    )
}

/// Take `torpedoes` off the tubes from now on, tallied as `salvo`.
fn order_a_salvo(world: &mut World, salvo: u32, torpedoes: usize) {
    refit_the_defenders(world);
    let targets: Vec<Entity> = kit::hulls_named(world, "war_")
        .into_iter()
        .chain(kit::hulls_named(world, "gun_"))
        .collect();
    world.resource_mut::<Swarm>().due = torpedoes;
    let mut tally = world.resource_mut::<kit::TorpedoTally>();
    tally.salvo = salvo;
    tally.targets = targets;
}

/// Pull one trigger for each torpedo still due, going round the racks from
/// `first`, and take a tube's trigger back as soon as it has launched.
fn run_the_racks(world: &mut World, first: u32) {
    let racks = kit::hulls_named(world, "rack_");
    kit::steady(world, &racks);
    let salvo = world.resource::<kit::TorpedoTally>().salvo;
    let launched = world
        .resource::<Launched>()
        .0
        .iter()
        .filter(|(at, _)| *at == salvo)
        .count();
    let mut left = world.resource::<Swarm>().due.saturating_sub(launched);
    let tubes: Vec<Vec<Entity>> = racks
        .iter()
        .map(|rack| kit::parts_of::<TorpedoSectionMarker>(world, *rack))
        .collect();
    let deep = tubes.iter().map(Vec::len).max().unwrap_or(0);
    for row in 0..deep {
        for i in 0..tubes.len() {
            let Some(tube) = tubes[(first as usize + i) % tubes.len()].get(row) else {
                continue;
            };
            let spent = world.resource::<Launched>().0.contains(&(salvo, *tube));
            let pull = left > 0 && !spent;
            left -= usize::from(pull);
            world.entity_mut(*tube).insert(TorpedoSectionInput(pull));
        }
    }
}

/// Put new defenders where a salvo took the old ones.
fn refit_the_defenders(world: &mut World) {
    let fresh = kit::refill_the_fight(world, "war_", 1, |_, id, _| warship(id))
        + kit::refill_the_fight(world, "gun_", PLATFORMS, platform);
    kit::reload_the_fight(world, "war_");
    kit::trim_the_wrecks(world, 0);
    world.resource_mut::<Swarm>().lost += fresh;
}

/// Fly the defenders round their circle: the warship ahead, the platforms
/// across from it.
fn lead_the_defenders(world: &mut World, t: f32) {
    for (prefix, phase, lift) in [
        ("war_0_", 0.0, 0.0),
        ("gun_0_", 2.1, 200.0),
        ("gun_1_", 4.2, -200.0),
    ] {
        let turn = t * PACE + phase;
        let at = Meters3::new(turn.cos() * CIRCLE, lift, turn.sin() * CIRCLE);
        let along = Vec3::new(-turn.sin(), 0.0, turn.cos());
        for hull in kit::hulls_named(world, prefix) {
            kit::place(
                world,
                hull,
                at,
                Quat::from_rotation_arc(Vec3::NEG_Z, along),
                MetersPerSecond3(along * CIRCLE * PACE),
            );
        }
    }
}
