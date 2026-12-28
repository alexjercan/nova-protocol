//! drill_lock_shadow: the line of sight of the radar, broken and restored.
//!
//! A rock goes onto the line between the player and a locked hull and off it
//! again, round after round, at other sizes and other places. A hull does the
//! same, and the radar sees through it. A planet hides a hull that goes behind
//! it. Then a belt of rocks drifts across the line while the radar searches
//! without a pause. At last an enemy pilot loses the player behind a rock and
//! finds him again.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_lock_shadow";
/// The hull that is locked, and where it stands.
const MARK: &str = "mark";
const MARK_AT: Meters3 = Meters3::new(0.0, 0.0, -1_500.0);
/// Where covers wait: far to the side.
const ASIDE: Meters3 = Meters3::new(2_600.0, 0.0, 900.0);
/// Nominal radii, meters, and the places on the line, as a share of it.
const SIZES: [f32; 4] = [12.0, 20.0, 30.0, 40.0];
const PLACES: [f32; 3] = [0.3, 0.5, 0.7];
const ROUND: f32 = 8.0;
const PLANET_AT: Meters3 = Meters3::new(0.0, 0.0, -5_000.0);
/// The belt: how many rocks, meters between two, and meters per second.
const BELT: u32 = 8;
const GAP: f32 = 400.0;
const DRIFT: f32 = 120.0;
/// Seconds an enemy pilot has with a clear line and with a covered one.
const HUNT: f32 = 10.0;

/// What a round found, for a cover of one kind.
#[derive(Resource, Default)]
struct Shadow {
    rounds: u32,
    /// Locks taken on the clear line, and those gone under the cover.
    taken: u32,
    broken: u32,
    /// Rounds in which a search found no way through the cover.
    refused: u32,
    /// Locks that came back on the cleared line.
    restored: u32,
    /// Rocks of the belt that went over the line.
    crossed: u32,
    was_locked: bool,
    side: Vec<bool>,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Shadow>();
            kit::keep_the_lock_log(app);
        })
        .hold("the line is clear", 8.0)
        .act("rocks on the line", 9.0 * ROUND, |world, beat| {
            let n = beat.count(ROUND);
            let id = format!("cover_{n}");
            if beat.every(ROUND) {
                let size = SIZES[n as usize % SIZES.len()];
                let rock = kit::rock(world, &id, ASIDE, Meters(size), MetersPerSecond3::ZERO);
                kit::spawn(world, &rock);
            }
            let share = PLACES[n as usize % PLACES.len()];
            cover_round(world, beat, true, |world, covered| {
                put(world, &id, if covered { MARK_AT * share } else { ASIDE });
            });
            if kit::moment(beat, ROUND, ROUND - 0.1) {
                clear_the_rocks(world);
            }
        })
        .enter(new_act)
        .check("a rock breaks the lock and gives it back", |world| {
            stops(world, 9, CombatLockDrop::Occluded)
        })
        .act("hulls on the line", 6.0 * ROUND, |world, beat| {
            let n = beat.count(ROUND);
            let share = PLACES[n as usize % PLACES.len()];
            let wall = format!("wall_{}", n % 2);
            cover_round(world, beat, false, |world, covered| {
                let at = if covered {
                    MARK_AT * share
                } else {
                    wall_home(n % 2)
                };
                put(world, &wall, at);
            });
        })
        .enter(new_act)
        .check("a hull does not stop the radar", |world| {
            let shadow = world.resource::<Shadow>();
            let read = format!(
                "{} rounds, {} locks taken, {} broken",
                shadow.rounds, shadow.taken, shadow.broken
            );
            let ok = shadow.rounds == 6 && shadow.taken == 6 && shadow.broken == 0;
            kit::claim(ok, read)
        })
        .act("behind a planet", 6.0 * ROUND, |world, beat| {
            let n = beat.count(ROUND);
            let side = if n % 2 == 0 { 1.0 } else { -1.0 };
            cover_round(world, beat, true, |world, covered| {
                let at = if covered {
                    PLANET_AT + Meters3::new(0.0, 0.0, -1_600.0 - 100.0 * n as f32)
                } else {
                    PLANET_AT + Meters3::new(side * 1_800.0, 200.0, 400.0)
                };
                put(world, MARK, at);
            });
        })
        .enter(|world| {
            new_act(world);
            // Light, so that nothing falls to it.
            let planet = kit::planet(
                "planet",
                PLANET_AT,
                PlanetType::ALL[1],
                Meters(500.0),
                11,
                100.0,
            );
            kit::spawn(world, &planet);
        })
        .check("a planet hides what goes behind it", |world| {
            stops(world, 6, CombatLockDrop::Occluded)
        })
        .act("a belt across the line", 70.0, belt)
        .enter(|world| {
            new_act(world);
            for planet in kit::all::<With<PlanetMarker>>(world) {
                world.despawn(planet);
            }
            put(world, MARK, MARK_AT);
            for i in 0..BELT {
                let rock = kit::rock(
                    world,
                    &format!("belt_{i}"),
                    belt_place(i, 0.0),
                    Meters(14.0),
                    MetersPerSecond3::ZERO,
                );
                kit::spawn(world, &rock);
            }
        })
        .check("every rock of the belt breaks the lock", |world| {
            let shadow = world.resource::<Shadow>();
            let read = format!(
                "{} rocks crossed, {} locks broken, {} taken back",
                shadow.crossed, shadow.broken, shadow.restored
            );
            // One rock is on the line when the act begins, and one can reach it
            // as the act ends. Neither counts as crossed.
            let ok = shadow.crossed >= 15
                && shadow.broken >= shadow.crossed
                && shadow.broken <= shadow.crossed + 2
                && shadow.restored + 1 >= shadow.broken;
            kit::claim(ok, read)
        })
        .act("an enemy pilot behind a rock", 6.0 * HUNT, hunt)
        .enter(|world| {
            new_act(world);
            clear_the_rocks(world);
            kit::rest_the_radar(world);
            put(world, MARK, ASIDE * 2.0);
            let hunter = kit::ai_ship("hunter", "base/raider", Allegiance::Enemy, MARK_AT);
            kit::spawn(
                world,
                &kit::turned(hunter, Quat::from_rotation_y(std::f32::consts::PI)),
            );
            let rock = kit::rock(world, "screen", ASIDE, Meters(40.0), MetersPerSecond3::ZERO);
            kit::spawn(world, &rock);
            // A neutralized player is no target, so his controller has to last.
            if let Some(player) = the_player(world) {
                kit::toughen(world, player, 1_000.0);
            }
        })
        .check("cover blinds the enemy pilot as well", |world| {
            let shadow = world.resource::<Shadow>();
            let read = format!(
                "{} rounds: seen {}, lost behind the rock {}, seen again {}",
                shadow.rounds, shadow.taken, shadow.broken, shadow.restored
            );
            let all = [shadow.taken, shadow.broken, shadow.restored];
            kit::claim(shadow.rounds == 6 && all == [6; 3], read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| {
            kit::rest_the_radar(world);
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    // Crewless, so an enemy is a lawful target that never shoots.
    let mark = kit::ship(
        MARK,
        "base/raider",
        Some(Allegiance::Enemy),
        SpaceshipController::None,
        MARK_AT,
    );
    let mut objects = vec![
        kit::player_ship("player", "base/interceptor", Meters3::ZERO),
        mark,
    ];
    for i in 0..2 {
        objects.push(kit::solid_block(
            world,
            &format!("wall_{i}"),
            wall_home(i),
            IVec3::new(7, 7, 2),
        ));
    }
    kit::void_scene(world, NAME, objects)
}

fn wall_home(i: u32) -> Meters3 {
    ASIDE * 1.3 + Meters3::new(0.0, 400.0 * i as f32, 0.0)
}

fn new_act(world: &mut World) {
    world.insert_resource(Shadow::default());
    world.insert_resource(kit::LockLog::default());
}

fn clear_the_rocks(world: &mut World) {
    for rock in kit::all::<Or<(With<AsteroidMarker>, With<CarvedChunkMarker>)>>(world) {
        world.despawn(rock);
    }
}

/// Hold the body `id` at rest at `at`.
fn put(world: &mut World, id: &str, at: Meters3) {
    let body = kit::hull_named(world, id).or_else(|| kit::body_named(world, id));
    if let Some(body) = body {
        kit::place(world, body, at, Quat::IDENTITY, MetersPerSecond3::ZERO);
    }
}

/// One frame of a round: a lock on the clear line, the cover, a search under
/// it, the clear line again and a second lock.
fn cover_round(
    world: &mut World,
    beat: Beat,
    search_under_cover: bool,
    cover: impl Fn(&mut World, bool),
) {
    let into = beat.t % ROUND;
    cover(world, (2.8..5.8).contains(&into));
    let body = kit::hull_named(world, MARK);
    let search = (0.3..2.3).contains(&into)
        || (search_under_cover && (3.9..5.5).contains(&into))
        || (6.0..7.5).contains(&into);
    kit::reach_for(world, body, true, search);

    let on = body.is_some() && kit::the_locks(world).0 == body;
    let mut shadow = world.resource_mut::<Shadow>();
    if kit::moment(beat, ROUND, 2.6) {
        shadow.rounds += 1;
        shadow.taken += u32::from(on);
    }
    if kit::moment(beat, ROUND, 3.7) {
        shadow.broken += u32::from(!on);
    }
    if kit::moment(beat, ROUND, 5.6) {
        shadow.refused += u32::from(!on);
    }
    if kit::moment(beat, ROUND, 7.7) {
        shadow.restored += u32::from(on);
        let read = format!(
            "{} rounds: {} taken, {} broken, {} refused, {} restored",
            shadow.rounds, shadow.taken, shadow.broken, shadow.refused, shadow.restored
        );
        mark(world, read);
    }
}

/// Every one of `rounds` covers took the lock for `reason`, let no search
/// through and gave the lock back.
fn stops(world: &mut World, rounds: u32, reason: CombatLockDrop) -> Result<String, String> {
    let shadow = world.resource::<Shadow>();
    let dropped = world.resource::<kit::LockLog>().dropped_for(reason);
    let read = format!(
        "{} rounds: {} taken, {} broken, {} refused, {} restored, {dropped} {reason:?}",
        shadow.rounds, shadow.taken, shadow.broken, shadow.refused, shadow.restored
    );
    let all = [
        shadow.rounds,
        shadow.taken,
        shadow.broken,
        shadow.refused,
        shadow.restored,
    ];
    kit::claim(all == [rounds; 5] && dropped >= rounds, read)
}

/// Rock `i` of the belt after `t` seconds. The belt is out of radar range
/// itself: a rock is seen from 30 times its radius.
fn belt_place(i: u32, t: f32) -> Meters3 {
    let length = GAP * BELT as f32;
    let x = length / 2.0 - (t * DRIFT + i as f32 * GAP) % length;
    Meters3::new(x, 0.0, -650.0 - (i % 3) as f32 * 180.0)
}

fn belt(world: &mut World, beat: Beat) {
    let mut sides = Vec::new();
    for i in 0..BELT {
        let at = belt_place(i, beat.t);
        put(world, &format!("belt_{i}"), at);
        sides.push(at.x().get() > 0.0);
    }
    let body = kit::hull_named(world, MARK);
    // The search never ends, so a clear line is enough for the next lock.
    kit::reach_for(world, body, beat.t > 0.2, beat.t > 0.4);

    let on = body.is_some() && kit::the_locks(world).0 == body;
    let mut shadow = world.resource_mut::<Shadow>();
    let crossed = shadow
        .side
        .iter()
        .zip(&sides)
        .filter(|(before, now)| **before && !**now)
        .count() as u32;
    shadow.crossed += crossed;
    shadow.side = sides;
    if on != shadow.was_locked {
        if on {
            shadow.restored += 1;
        } else {
            shadow.broken += 1;
        }
        shadow.was_locked = on;
    }
    if beat.every(20.0) {
        let read = format!(
            "{} crossed, {} broken, {} taken",
            shadow.crossed, shadow.broken, shadow.restored
        );
        mark(world, read);
    }
}

/// The enemy pilot is held in place. He has the player as his target while
/// the line is clear, and none behind the rock.
fn hunt(world: &mut World, beat: Beat) {
    let into = beat.t % HUNT;
    let covered = (4.0..7.0).contains(&into);
    put(world, "screen", if covered { MARK_AT * 0.5 } else { ASIDE });
    let (Some(hunter), Some(player)) = (kit::hull_named(world, "hunter"), the_player(world)) else {
        return;
    };
    kit::place(
        world,
        hunter,
        MARK_AT,
        Quat::from_rotation_y(std::f32::consts::PI),
        MetersPerSecond3::ZERO,
    );
    // He shoots, and the player has to last.
    if beat.every(0.25) {
        kit::heal(world, player);
    }
    let sees = world
        .get::<AITarget>(hunter)
        .is_some_and(|target| target.0 == Some(player));
    let mut shadow = world.resource_mut::<Shadow>();
    if kit::moment(beat, HUNT, 3.8) {
        shadow.rounds += 1;
        shadow.taken += u32::from(sees);
    }
    if kit::moment(beat, HUNT, 6.8) {
        shadow.broken += u32::from(!sees);
    }
    if kit::moment(beat, HUNT, HUNT - 0.2) {
        shadow.restored += u32::from(sees);
        let read = format!(
            "{} rounds: {} seen, {} lost, {} seen again",
            shadow.rounds, shadow.taken, shadow.broken, shadow.restored
        );
        mark(world, read);
    }
}
