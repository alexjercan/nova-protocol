//! drill_ai_panic: pilots whose world changes under every decision.
//!
//! Fourteen armed AI hulls fight. First as they please. Then their sides are
//! swapped, once a second and at last every frame. Then whatever one of them
//! aims at is despawned the moment it is chosen. Then their own guns, engines
//! and computers vanish while they fight, and their target slots are filled
//! with the ids of dead entities. It is after acquisition that runs again for
//! every ship on every frame and after code that trusts a stale target.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_ai_panic";
const PILOTS: u32 = 14;
/// How far from the middle the pilots start.
const MUSTER: Meters = Meters(900.0);
const DESIGNS: [&str; 3] = ["base/raider", "base/interceptor", "base/patrol_picket"];

/// How many targets the drill despawned, and one dead entity's id.
#[derive(Resource, Default)]
struct Panic {
    vanished: u32,
    ghost: Option<Entity>,
}

fn main() -> AppExit {
    Drill::new(
        NAME,
        Boot::scene(|world| kit::void_scene(world, NAME, vec![])),
    )
    .setup(|app| {
        app.init_resource::<Panic>();
    })
    .hold("one side, nothing to fight", 20.0)
    .enter(|world| {
        pose_camera(world, Meters3::new(0.0, 900.0, 1_900.0), Meters3::ZERO);
        for _ in 0..PILOTS {
            enlist(world, Allegiance::Enemy);
        }
    })
    .check("every pilot is aboard", |world| {
        let pilots = kit::count::<With<AISpaceshipMarker>>(world);
        let read = format!("{pilots} pilots of {PILOTS}");
        kit::claim(pilots == PILOTS as usize, read)
    })
    .act("a plain fight", 40.0, |world, beat| {
        if beat.frame == 1 {
            shuffle_sides(world, 0);
        }
        if beat.every(2.0) {
            keep_the_muster(world);
        }
    })
    .act("sides swap each second", 45.0, |world, beat| {
        if beat.every(1.0) {
            shuffle_sides(world, beat.count(1.0));
        }
        if beat.every(2.0) {
            keep_the_muster(world);
        }
    })
    .act("sides swap every frame", 40.0, |world, beat| {
        shuffle_sides(world, beat.frame);
        if beat.every(2.0) {
            keep_the_muster(world);
        }
    })
    .act("targets vanish as they are chosen", 50.0, |world, beat| {
        if beat.frame == 1 {
            shuffle_sides(world, 3);
        }
        if beat.every(0.5) {
            vanish_a_target(world);
            keep_the_muster(world);
        }
    })
    .act("their own sections vanish", 45.0, |world, beat| {
        if beat.every(0.2) {
            take_a_part(world, beat.count(0.2));
        }
        if beat.every(2.0) {
            keep_the_muster(world);
        }
    })
    .act("aimed at the dead", 30.0, |world, beat| {
        aim_at_the_ghost(world);
        if beat.every(2.0) {
            keep_the_muster(world);
        }
    })
    .hold("one side again", 30.0)
    .enter(|world| {
        for pilot in kit::all::<With<AISpaceshipMarker>>(world) {
            world.entity_mut(pilot).insert(Allegiance::Neutral);
        }
        let vanished = world.resource::<Panic>().vanished;
        mark(world, format!("{vanished} targets despawned under a gun"));
    })
    .check("nobody aims at the dead", |world| {
        let aims: Vec<Entity> = world
            .query::<&AITarget>()
            .iter(world)
            .filter_map(|target| target.0)
            .collect();
        let dead = aims
            .iter()
            .filter(|target| world.get_entity(**target).is_err())
            .count();
        let read = format!("{dead} of {} targets are dead entities", aims.len());
        kit::claim(dead == 0, read)
    })
    .hold("unloaded", 15.0)
    .enter(|world| world.trigger(UnloadScenario))
    .check("the unload left nothing", kit::nothing_left)
    .run()
}

fn enlist(world: &mut World, side: Allegiance) {
    let n = kit::next_number(world);
    let pilot = kit::ai_ship(
        &format!("pilot_{n}"),
        DESIGNS[n as usize % DESIGNS.len()],
        side,
        kit::shell_point(n % PILOTS, PILOTS, MUSTER),
    );
    kit::spawn(world, &pilot);
}

/// Bring the pilots back up to [`PILOTS`], and clear old wrecks.
fn keep_the_muster(world: &mut World) {
    let standing = kit::count::<With<AISpaceshipMarker>>(world) as u32;
    for i in standing..PILOTS {
        let side = if i % 2 == 0 {
            Allegiance::Enemy
        } else {
            Allegiance::Player
        };
        enlist(world, side);
    }
    kit::trim_the_wrecks(world, 20);
}

fn shuffle_sides(world: &mut World, round: u32) {
    for (n, pilot) in kit::all::<With<AISpaceshipMarker>>(world)
        .into_iter()
        .enumerate()
    {
        let side = match (n as u32 + round) % 5 {
            0 | 2 => Allegiance::Enemy,
            1 | 3 => Allegiance::Player,
            _ => Allegiance::Neutral,
        };
        world.entity_mut(pilot).insert(side);
    }
}

/// Despawn the first entity any pilot aims at.
fn vanish_a_target(world: &mut World) {
    let mut aims: Vec<Entity> = world
        .query::<&AITarget>()
        .iter(world)
        .filter_map(|target| target.0)
        .collect();
    aims.sort();
    let Some(target) = aims
        .into_iter()
        .find(|target| world.get::<SpaceshipRootMarker>(*target).is_some())
    else {
        return;
    };
    world.despawn(target);
    let mut panic = world.resource_mut::<Panic>();
    panic.vanished += 1;
    panic.ghost = Some(target);
}

/// Kill one gun, engine or computer of a pilot, in turn.
fn take_a_part(world: &mut World, n: u32) {
    let parts = match n % 3 {
        0 => kit::all::<With<TurretSectionMarker>>(world),
        1 => kit::all::<With<ThrusterSectionMarker>>(world),
        _ => kit::all::<With<ControllerSectionMarker>>(world),
    };
    if parts.is_empty() {
        return;
    }
    let at = (kit::dice(n, 9) * parts.len() as f32) as usize;
    kit::kill(world, parts[at.min(parts.len() - 1)]);
}

/// Write a despawned entity into every pilot's target slot.
fn aim_at_the_ghost(world: &mut World) {
    let ghost = match world.resource::<Panic>().ghost {
        Some(ghost) => ghost,
        None => {
            let ghost = world.spawn_empty().id();
            world.despawn(ghost);
            world.resource_mut::<Panic>().ghost = Some(ghost);
            ghost
        }
    };
    let mut targets = world.query::<&mut AITarget>();
    for mut target in targets.iter_mut(world) {
        target.0 = Some(ghost);
    }
}
