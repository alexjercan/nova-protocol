//! drill_turret_gallery: every turret and every round, on targets that stand,
//! cross, and come and go.
//!
//! Four lanes hold a battery of one catalog turret each and one target block.
//! The blocks do not wear, so a lane fires for the whole drill. They stand
//! near, stand far, stand past the end of a round's life, cross the lane, and
//! swing towards the guns and away. Then the mounts are loaded with the other
//! round. Rounds and hits are counted for each turret in each act.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_turret_gallery";
/// The turrets of the catalog, by lane, and the round each is built for.
const TURRETS: [(&str, DamageType); 4] = [
    ("pdc_kinetic_turret", DamageType::Kinetic),
    ("pdc_pierce_turret", DamageType::Pierce),
    ("pdc_twin_kinetic_turret", DamageType::Kinetic),
    ("pdc_twin_pierce_turret", DamageType::Pierce),
];
const MOUNTS: usize = 4;
/// Meters between two lanes: a round that misses is spent before the next.
const LANE: f32 = 900.0;
/// The muzzle speed of every turret here, meters per second.
const MUZZLE: f32 = 1_000.0;

/// Where the target of a lane is, `t` seconds into an act, seen from its
/// battery.
type Course = fn(f32) -> Vec3;

#[derive(Clone, Copy, Default)]
struct Score {
    rounds: u32,
    hits: u32,
    kinetic: u32,
    pierce: u32,
}

/// The scores of the act that runs, by lane, and those that are over.
#[derive(Resource, Default)]
struct Gallery {
    now: [Score; TURRETS.len()],
    over: BTreeMap<&'static str, [Score; TURRETS.len()]>,
    guns: [Option<Entity>; TURRETS.len()],
}

fn main() -> AppExit {
    let mut drill = Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Gallery>();
            app.add_observer(count_the_hit);
            app.add_observer(count_the_round);
        })
        .hold("four lanes", 8.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(0.0, 2_200.0, 1_600.0),
                Meters3::new(0.0, 0.0, -900.0),
            );
        });
    drill = shoot(drill, "near", 35.0, |_| Vec3::new(0.0, 0.0, -300.0))
        .check("near targets are hit by every turret", |world| {
            grade(world, "near", 0.5)
        });
    drill = shoot(drill, "far", 40.0, |_| Vec3::new(0.0, 0.0, -1_300.0))
        .check("far targets are hit by every turret", |world| {
            grade(world, "far", 0.05)
        });
    drill = shoot(drill, "past reach", 25.0, |_| Vec3::new(0.0, 0.0, -2_600.0)).check(
        "no round flies past its reach",
        |world| {
            let scores = close_the_act(world, "past reach");
            let rounds: u32 = scores.iter().map(|score| score.rounds).sum();
            let hits: u32 = scores.iter().map(|score| score.hits).sum();
            let read = format!("{hits} hits of {rounds} rounds at 2600 m");
            kit::claim(rounds > 1_000 && hits == 0, read)
        },
    );
    drill = shoot(drill, "crossing", 50.0, crossing)
        .check("crossing targets are hit by every turret", |world| {
            grade(world, "crossing", 0.05)
        });
    drill = shoot(drill, "come and go", 50.0, |t| {
        Vec3::new(
            0.0,
            60.0 * (t * 0.9).sin(),
            -800.0 + 500.0 * (t * 0.4).sin(),
        )
    })
    .check("targets that come and go are hit", |world| {
        grade(world, "come and go", 0.05)
    });
    drill = shoot(drill, "other round, standing", 45.0, |_| {
        Vec3::new(0.0, 0.0, -500.0)
    })
    .enter(|world| {
        world.resource_mut::<Gallery>().now = default();
        load_the_other_round(world);
    })
    .check("the hits are of the round that is loaded", |world| {
        let scores = close_the_act(world, "other round, standing");
        // The first rounds of the act are still those of the act before.
        let ok = TURRETS.iter().zip(&scores).all(|((_, built_for), score)| {
            let (own, other) = match built_for {
                DamageType::Kinetic => (score.kinetic, score.pierce),
                _ => (score.pierce, score.kinetic),
            };
            other > 1_000 && own < other / 20
        });
        kit::claim(ok, read_the_scores(&scores))
    });
    shoot(drill, "other round, crossing", 45.0, crossing)
        .check("the other round hits what crosses", |world| {
            grade(world, "other round, crossing", 0.05)
        })
        .check("the lanes never fell silent", |world| {
            let gallery = world.resource::<Gallery>();
            let rounds: u32 = gallery
                .over
                .values()
                .flatten()
                .map(|score| score.rounds)
                .sum();
            let hits: u32 = gallery
                .over
                .values()
                .flatten()
                .map(|score| score.hits)
                .sum();
            let read = format!(
                "{hits} hits of {rounds} rounds in {} acts",
                gallery.over.len()
            );
            let ok = gallery.over.len() == 7
                && gallery
                    .over
                    .values()
                    .flatten()
                    .all(|score| score.rounds > 500);
            kit::claim(ok, read)
        })
        .hold("unloaded", 15.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

/// One act: every lane fires at its target, which flies `course`.
fn shoot(drill: Drill, name: &'static str, secs: f32, course: Course) -> Drill {
    drill
        .act(name, secs, move |world, beat| fire(world, beat, course))
        .enter(|world| world.resource_mut::<Gallery>().now = default())
}

/// From side to side across the lane at 80 m/s, in straight runs.
fn crossing(t: f32) -> Vec3 {
    let run = 5.0;
    let part = (t / run).fract();
    let out = if ((t / run) as u32).is_multiple_of(2) {
        part
    } else {
        1.0 - part
    };
    Vec3::new((out - 0.5) * 80.0 * run, 40.0, -700.0)
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = Vec::new();
    for (lane, (turret, _)) in TURRETS.iter().enumerate() {
        let mut specs = Vec::new();
        for i in 0..MOUNTS {
            let spine = if i == 0 {
                "base/basic_controller_section"
            } else {
                "base/reinforced_hull_section"
            };
            specs.push(SectionSpec::new(
                format!("spine_{i}"),
                spine,
                Vec3::new(i as f32, 0.0, 0.0),
            ));
            specs.push(
                SectionSpec::new(
                    format!("mount_{i}"),
                    format!("base/{turret}_section"),
                    Vec3::new(i as f32, 0.75, 0.0),
                )
                .unlimited(),
            );
        }
        let guns = kit::built_ship(
            world,
            &format!("guns_{lane}"),
            Allegiance::Neutral,
            SpaceshipController::None,
            firing_point(lane),
            &specs,
        );
        // The mounts stand on the +Y face, which is turned down the lane.
        let down = firing_point(lane) + Meters3::new(0.0, 0.0, -1_000.0);
        objects.push(kit::turned(
            guns,
            kit::guns_towards(firing_point(lane), down, 0.0),
        ));
        objects.push(kit::solid_block(
            world,
            &format!("target_{lane}"),
            firing_point(lane) + Meters3::new(0.0, 0.0, -300.0),
            IVec3::new(5, 5, 3),
        ));
    }
    kit::void_scene(world, NAME, objects)
}

fn firing_point(lane: usize) -> Meters3 {
    Meters3::new((lane as f32 - 1.5) * LANE, 0.0, 0.0)
}

/// Move the targets along their course and fire every mount ahead of them.
fn fire(world: &mut World, beat: Beat, course: Course) {
    // A target is set to where it is at this frame, and flies on from there.
    let at = course(beat.t);
    let velocity = (course(beat.t + 0.01) - at) / 0.01;
    let mut aims = [Vec3::ZERO; TURRETS.len()];
    for (lane, aim) in aims.iter_mut().enumerate() {
        let gun = kit::hull_named(world, &format!("guns_{lane}"));
        world.resource_mut::<Gallery>().guns[lane] = gun;
        if let Some(gun) = gun {
            kit::steady(world, &[gun]);
        }
        let place = firing_point(lane).get() + at;
        // Two passes give the point where round and target meet.
        let mut lead = place + velocity * (at.length() / MUZZLE);
        lead = place + velocity * ((lead - firing_point(lane).get()).length() / MUZZLE);
        *aim = Meters3(lead).to_engine();
        if let Some(target) = kit::hull_named(world, &format!("target_{lane}")) {
            kit::heal(world, target);
            kit::place(
                world,
                target,
                Meters3(place),
                Quat::IDENTITY,
                MetersPerSecond3(velocity),
            );
        }
    }
    let lanes: Vec<Option<usize>> = kit::hulls_named(world, "guns_")
        .into_iter()
        .map(|hull| {
            let guns = &world.resource::<Gallery>().guns;
            guns.iter().position(|gun| *gun == Some(hull))
        })
        .collect();
    kit::fire_guns(world, "guns_", |hull, _| Some(aims[lanes[hull]?]));
}

/// Load each mount with the round its lane was not built for.
fn load_the_other_round(world: &mut World) {
    for lane in 0..TURRETS.len() {
        let Some(gun) = kit::hull_named(world, &format!("guns_{lane}")) else {
            continue;
        };
        for mount in kit::parts_of::<TurretSectionMarker>(world, gun) {
            if let Some(mut loaded) = world.get_mut::<LoadedBullet>(mount) {
                *loaded = match loaded.kind {
                    DamageType::Kinetic => LoadedBullet {
                        kind: DamageType::Pierce,
                        damage: 2.0,
                    },
                    _ => LoadedBullet {
                        kind: DamageType::Kinetic,
                        damage: 4.0,
                    },
                };
            }
        }
    }
}

fn count_the_round(
    fired: On<RoundFired>,
    owners: Query<&ProjectileOwner>,
    mut gallery: ResMut<Gallery>,
) {
    if let Some(lane) = lane_of(&gallery, owners.get(fired.round).ok()) {
        gallery.now[lane].rounds += 1;
    }
}

fn count_the_hit(
    hit: On<SurfaceImpact>,
    owners: Query<&ProjectileOwner>,
    mut gallery: ResMut<Gallery>,
) {
    let owner = hit.source.and_then(|round| owners.get(round).ok());
    if let Some(lane) = lane_of(&gallery, owner) {
        let score = &mut gallery.now[lane];
        score.hits += 1;
        match hit.kind {
            DamageType::Kinetic => score.kinetic += 1,
            DamageType::Pierce => score.pierce += 1,
            DamageType::Explosive => {}
        }
    }
}

fn lane_of(gallery: &Gallery, owner: Option<&ProjectileOwner>) -> Option<usize> {
    let owner = owner?.0;
    gallery.guns.iter().position(|gun| *gun == Some(owner))
}

fn close_the_act(world: &mut World, act: &'static str) -> [Score; TURRETS.len()] {
    let mut gallery = world.resource_mut::<Gallery>();
    let scores = gallery.now;
    gallery.over.insert(act, scores);
    mark(world, format!("{act}: {}", read_the_scores(&scores)));
    scores
}

fn read_the_scores(scores: &[Score]) -> String {
    let read: Vec<String> = TURRETS
        .iter()
        .zip(scores)
        .map(|((turret, _), score)| {
            format!(
                "{turret} {} hits of {} rounds ({} kinetic, {} pierce)",
                score.hits, score.rounds, score.kinetic, score.pierce
            )
        })
        .collect();
    read.join(", ")
}

/// Every turret landed at least `share` hits for each round it fired.
fn grade(world: &mut World, act: &'static str, share: f32) -> Result<String, String> {
    let scores = close_the_act(world, act);
    let ok = scores
        .iter()
        .all(|score| score.rounds > 500 && score.hits as f32 >= share * score.rounds as f32);
    kit::claim(ok, read_the_scores(&scores))
}
