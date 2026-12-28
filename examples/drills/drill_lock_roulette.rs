//! drill_lock_roulette: two locks that never rest on one body.
//!
//! The player's combat and travel locks are written over a field of hulls,
//! rocks and a station: one body a second, then another on every frame, then
//! bodies that are killed or despawned while locked, then ids that are already
//! dead, then the pilot's own radar keys mashed on top. A combat lock opens the
//! target inset, a second camera with its own render target, so a changed lock
//! is also a changed view. It is after the inset's rebuild cost and after HUD
//! code that trusts a lock.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_lock_roulette";
const HULLS: u32 = 12;
const ROCKS: u32 = 10;
/// How far the field stands from the player: inside lock range of a hull.
const FIELD: Meters = Meters(700.0);
const DESIGNS: [&str; 4] = [
    "base/interceptor",
    "base/light_freighter",
    "base/raider",
    "base/mining_tug",
];

/// The id of an entity that is gone.
#[derive(Resource, Default)]
struct Roulette {
    ghost: Option<Entity>,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Roulette>();
        })
        .hold("no lock", 15.0)
        .act("a new body each second", 45.0, |world, beat| {
            if beat.every(1.0) {
                let n = beat.count(1.0);
                spin_the_wheel(world, n, n + 7);
            }
        })
        .act("a new body every frame", 50.0, |world, beat| {
            spin_the_wheel(world, beat.frame, beat.frame + 5);
        })
        .check("one target inset at most", |world| {
            let insets = kit::count::<With<TargetInsetCameraMarker>>(world);
            let read = format!("{insets} inset cameras");
            kit::claim(insets <= 1, read)
        })
        .act("locked bodies die", 60.0, |world, beat| {
            if beat.every(0.5) {
                let n = beat.count(0.5);
                spin_the_wheel(world, n, n);
            }
            if beat.t % 0.5 >= 0.25 && beat.t % 0.5 - beat.dt < 0.25 {
                end_the_locked_body(world, beat.count(0.5) % 2 == 0);
            }
            if beat.every(2.0) {
                restock(world);
            }
        })
        .act("locks on the dead", 40.0, |world, beat| {
            if beat.every(0.1) {
                let ghost = world.resource::<Roulette>().ghost;
                write_locks(world, ghost, ghost);
            }
        })
        .act("the radar keys mashed", 50.0, |world, beat| {
            let pulse = |period: f32| ((beat.t / period) as u32).is_multiple_of(2);
            kit::drive(world, "radar_hold", pulse(0.4));
            kit::drive(world, "combat_stance", pulse(1.1));
            kit::drive(world, "component_next", pulse(0.1));
            kit::drive(world, "component_prev", pulse(0.17));
            kit::drive(world, "radar_clear", beat.t % 3.0 < 0.1);
            if beat.every(0.7) {
                spin_the_wheel(world, beat.count(0.7), beat.count(0.7) + 3);
            }
        })
        .hold("the locks let go", 30.0)
        .enter(|world| {
            for key in [
                "radar_hold",
                "combat_stance",
                "component_next",
                "component_prev",
                "radar_clear",
            ] {
                kit::release(world, key);
            }
            write_locks(world, None, None);
        })
        .check("no lock names the dead", |world| {
            let Some(player) = the_player(world) else {
                return Err("the player is gone".to_string());
            };
            let combat = world.get::<CombatLock>(player).and_then(|lock| lock.0);
            let travel = world.get::<TravelLock>(player).and_then(|lock| lock.0);
            let dead = [combat, travel]
                .into_iter()
                .flatten()
                .filter(|body| world.get_entity(*body).is_err())
                .count();
            let read = format!("combat {combat:?}, travel {travel:?}, {dead} dead");
            kit::claim(dead == 0, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .check("the unload took the inset", |world| {
            let insets = kit::count::<With<TargetInsetCameraMarker>>(world);
            let read = format!("{insets} inset cameras");
            kit::claim(insets == 0, read)
        })
        .run()
}

fn field_hull(i: u32, tag: u32) -> ScenarioObjectConfig {
    // Crewless, so an enemy hull is a lawful target that never shoots.
    let side = if i.is_multiple_of(2) {
        Allegiance::Enemy
    } else {
        Allegiance::Neutral
    };
    kit::ship(
        &format!("field_{i}_{tag}"),
        DESIGNS[i as usize % DESIGNS.len()],
        Some(side),
        SpaceshipController::None,
        kit::shell_point(i, HULLS, FIELD),
    )
}

fn field_rock(world: &World, i: u32, tag: u32) -> ScenarioObjectConfig {
    kit::rock(
        world,
        &format!("rock_{i}_{tag}"),
        kit::shell_point(i, ROCKS, Meters(1_100.0)),
        Meters(12.0),
        MetersPerSecond3::ZERO,
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![
        kit::player_ship("player", "base/interceptor", Meters3::ZERO),
        kit::station(
            "station",
            Allegiance::Neutral,
            Meters3::new(0.0, -500.0, -900.0),
        ),
    ];
    objects.extend((0..HULLS).map(|i| field_hull(i, 0)));
    objects.extend((0..ROCKS).map(|i| field_rock(world, i, 0)));
    kit::void_scene(world, NAME, objects)
}

fn write_locks(world: &mut World, combat: Option<Entity>, travel: Option<Entity>) {
    let Some(player) = the_player(world) else {
        return;
    };
    if let Some(mut lock) = world.get_mut::<CombatLock>(player) {
        lock.0 = combat;
    }
    if let Some(mut lock) = world.get_mut::<TravelLock>(player) {
        lock.0 = travel;
    }
}

/// Lock body `combat` and body `travel` of everything but the player.
fn spin_the_wheel(world: &mut World, combat: u32, travel: u32) {
    let bodies = kit::all::<(
        Or<(With<SpaceshipRootMarker>, With<AsteroidMarker>)>,
        Without<PlayerSpaceshipMarker>,
    )>(world);
    if bodies.is_empty() {
        return;
    }
    write_locks(
        world,
        Some(bodies[combat as usize % bodies.len()]),
        Some(bodies[travel as usize % bodies.len()]),
    );
}

/// End the body under the combat lock: with a collapse, or with a despawn.
fn end_the_locked_body(world: &mut World, collapse: bool) {
    let Some(target) = the_player(world)
        .and_then(|player| world.get::<CombatLock>(player))
        .and_then(|lock| lock.0)
    else {
        return;
    };
    let is_hull = world.get::<SpaceshipRootMarker>(target).is_some();
    let Ok(mut body) = world.get_entity_mut(target) else {
        return;
    };
    if collapse && is_hull {
        body.insert(StructuralCollapseMarker::default());
    } else {
        body.despawn();
        world.resource_mut::<Roulette>().ghost = Some(target);
    }
}

/// Put back what the act has ended.
fn restock(world: &mut World) {
    let tag = kit::next_number(world);
    let mut lost = 0;
    for i in 0..HULLS {
        if kit::hulls_named(world, &format!("field_{i}_")).is_empty() {
            let hull = field_hull(i, tag);
            kit::spawn(world, &hull);
            lost += 1;
        }
    }
    let rocks = kit::count::<With<AsteroidMarker>>(world) as u32;
    for i in rocks..ROCKS {
        let rock = field_rock(world, i, tag);
        kit::spawn(world, &rock);
        lost += 1;
    }
    if tag.is_multiple_of(5) {
        mark(world, format!("round {tag}: {lost} bodies put back"));
    }
}
