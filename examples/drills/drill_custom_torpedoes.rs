//! drill_custom_torpedoes: torpedo designs no catalog has, one after another
//! against the same guns.
//!
//! A screen of point defense batteries guards a block of hull. Eight designs
//! written here - slow and heavy, fast and thin, one that weaves, one that can
//! hardly steer, one that takes a lot of shooting - each fly at that block
//! from the same racks for the same time. The drill reports how many of each
//! were launched, shot down, and got through, and holds the designs to what
//! their numbers say: the tough one must do better than the frail one.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_custom_torpedoes";
/// The designs, in the order they fly.
const DESIGNS: [kit::TorpedoDesign; 8] = [
    design("standard", 53.3, 10.0),
    design("frail", 53.3, 1.0),
    design("armored", 53.3, 400.0),
    design("crawler", 8.9, 60.0),
    design("sprinter", 182.2, 10.0),
    kit::TorpedoDesign {
        weave: 0.6,
        ..design("weaver", 53.3, 10.0)
    },
    kit::TorpedoDesign {
        steer: 0.6,
        ..design("lazy", 53.3, 60.0)
    },
    kit::TorpedoDesign {
        blast: 3_000.0,
        reach: Meters(120.0),
        ..design("hammer", 40.0, 200.0)
    },
];
/// Seconds the tubes of one design fire, and the seconds its last torpedoes
/// get to end.
const FIRE: f32 = 18.0;
const CLEAR: f32 = 16.0;
const RACKS: u32 = 3;
const RACK_SIDE: usize = 2;
/// How far off the block the racks stand, meters.
const STANDOFF: f32 = 2_400.0;
/// Few guns: a full screen stops every design, and then they all look alike.
const BATTERIES: u32 = 3;
const MOUNTS: usize = 2;
/// Two torpedoes a tube every few seconds is a stream, not a wall.
const PULSE: f32 = 3.0;

const fn design(name: &'static str, acceleration: f32, health: f32) -> kit::TorpedoDesign {
    kit::TorpedoDesign {
        name,
        acceleration: MetersPerSecondSquared(acceleration),
        health,
        blast: 400.0,
        reach: Meters(80.0),
        steer: 3.0,
        weave: 0.0,
    }
}

fn main() -> AppExit {
    let mut drill = Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            kit::keep_the_torpedo_tally(app);
            kit::keep_the_fire_log(app);
        })
        .hold("the screen idle", 12.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(700.0, 700.0, -900.0),
                Meters3::new(0.0, 100.0, 500.0),
            );
        });
    for (i, design) in DESIGNS.iter().enumerate() {
        let name = design.name;
        drill = drill
            .act(format!("design {name}"), FIRE + CLEAR, |world, beat| {
                // A torpedo lives longer than this act when it misses, so the
                // tubes shut well before the end.
                hold_the_tubes(world, beat.t < FIRE && beat.t % PULSE < PULSE * 0.5);
                if beat.every(3.0) {
                    mend(world);
                }
            })
            .enter(move |world| change_the_racks(world, i));
    }
    drill
        .hold("the last ones end", 16.0)
        .enter(|world| {
            hold_the_tubes(world, false);
            for design in &DESIGNS {
                let count = world.resource::<kit::TorpedoTally>().of_design(design.name);
                mark(world, format!("{}: {}", design.name, count.read()));
            }
        })
        .check("every design flew", |world| {
            let tally = world.resource::<kit::TorpedoTally>();
            let flown: Vec<String> = DESIGNS
                .iter()
                .map(|d| format!("{} {}", d.name, tally.of_design(d.name).launched))
                .collect();
            let ok = DESIGNS
                .iter()
                .all(|d| tally.of_design(d.name).launched >= 12);
            kit::claim(ok, flown.join(", "))
        })
        .check("the guns shot some down and missed some", |world| {
            let all = world.resource::<kit::TorpedoTally>().all();
            kit::claim(all.shot_down > 20 && all.reached > 5, all.read())
        })
        .check("armor gets a torpedo through", |world| {
            let tally = world.resource::<kit::TorpedoTally>();
            let (frail, armored) = (tally.of_design("frail"), tally.of_design("armored"));
            let read = format!("frail: {}; armored: {}", frail.read(), armored.read());
            // Shares, by cross product: the two did not launch the same number.
            kit::claim(
                armored.reached * frail.launched > frail.reached * armored.launched,
                read,
            )
        })
        .check("every torpedo has an end", |world| {
            let all = world.resource::<kit::TorpedoTally>().all();
            let flying = kit::count::<With<TorpedoProjectileMarker>>(world) as u32;
            let ended = all.shot_down + all.duds + all.reached + all.lost;
            let read = format!("{}, {flying} still fly", all.read());
            kit::claim(all.launched == ended + flying, read)
        })
        .hold("unloaded", 15.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![block(world, 0)];
    objects.extend((0..BATTERIES).map(|i| battery(world, i, 0)));
    kit::void_scene(world, NAME, objects)
}

/// What the torpedoes fly at.
fn block(world: &World, tag: u32) -> ScenarioObjectConfig {
    kit::solid_block(
        world,
        &format!("block_{tag}"),
        Meters3::ZERO,
        IVec3::new(5, 5, 5),
    )
}

/// The guns stand off to the sides, between the racks and the block.
fn battery(world: &World, i: u32, tag: u32) -> ScenarioObjectConfig {
    kit::pdc_battery(
        world,
        &format!("battery_{i}_{tag}"),
        Allegiance::Player,
        SpaceshipController::AI(AIControllerConfig {
            pd_range: Some(Meters(1_200.0)),
            ..default()
        }),
        Meters3::new((i as f32 - 1.0) * 260.0, -180.0, 320.0),
        MOUNTS,
    )
}

/// Take the last design's racks away and set up those of design `i`.
fn change_the_racks(world: &mut World, i: usize) {
    for rack in kit::hulls_named(world, "rack_") {
        world.despawn(rack);
    }
    for n in 0..RACKS {
        let at = Meters3::new((n as f32 - 1.0) * 220.0, 160.0, STANDOFF);
        let rack = kit::custom_rack(world, &format!("rack_{i}_{n}"), at, RACK_SIDE, &DESIGNS[i]);
        kit::spawn(world, &rack);
    }
    world.resource_mut::<kit::TorpedoTally>().salvo = i as u32;
    mend(world);
}

fn hold_the_tubes(world: &mut World, down: bool) {
    let racks = kit::hulls_named(world, "rack_");
    kit::steady(world, &racks);
    kit::pull::<TorpedoSectionMarker, _>(world, &racks, TorpedoSectionInput(down));
    let screen = kit::hulls_named(world, "battery_");
    kit::steady(world, &screen);
}

/// Replace what the warheads took, and send the next ones at the block that
/// stands.
fn mend(world: &mut World) {
    let blocks = kit::hulls_named(world, "block_");
    let whole = blocks
        .iter()
        .any(|hull| kit::fights_on(world, *hull) && live_ship_sections(world, *hull).len() > 60);
    if !whole {
        for hull in blocks {
            world.despawn(hull);
        }
        let tag = kit::next_number(world);
        let fresh = block(world, tag);
        kit::spawn(world, &fresh);
    }
    kit::refill_the_fight(world, "battery_", BATTERIES, |world, id, slot| {
        let mut fresh = battery(world, slot, 0);
        fresh.base.id = id.to_string();
        fresh
    });
    kit::trim_the_wrecks(world, 0);
    let targets = kit::hulls_named(world, "block_");
    world.resource_mut::<kit::TorpedoTally>().targets = targets;
}
