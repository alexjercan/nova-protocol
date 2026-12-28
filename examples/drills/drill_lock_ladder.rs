//! drill_lock_ladder: every lock the radar gives, taken by the pilot's keys.
//!
//! A field of hulls, rocks, beacons, a station and a planet stands round a
//! player at rest, on rungs from 600 m to 7 km. First a combat lock is taken
//! on one hull after another, then a travel lock on every kind of body, then
//! one held gesture sweeps the hulls. Then the sections of a locked hull are
//! stepped through one by one, both ways. At last the world takes locks away
//! by every road there is.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_lock_ladder";
const HULLS: u32 = 14;
const ROCKS: u32 = 6;
const BEACONS: u32 = 4;
/// Seconds for one lock: the search, and then a look at the slot.
const ROUND: f32 = 3.0;
const SEARCH: f32 = 2.2;
/// Seconds of one lost lock.
const LOSS: f32 = 6.0;
/// The hull whose sections are stepped through.
const LARGE: &str = "large";
const DESIGNS: [&str; 4] = [
    "base/interceptor",
    "base/light_freighter",
    "base/raider",
    "base/mining_tug",
];

/// How a combat lock is lost.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Loss {
    Despawned,
    Destroyed,
    Away,
    MadePeace,
    LetGo,
}

const LOSSES: [Loss; 5] = [
    Loss::Despawned,
    Loss::Destroyed,
    Loss::Away,
    Loss::MadePeace,
    Loss::LetGo,
];

/// The tallies of the act that runs.
#[derive(Resource, Default)]
struct Ladder {
    asked: u32,
    /// Locks that were on the body asked for, by kind of body.
    got: BTreeMap<&'static str, u32>,
    /// Bodies the radar did not give.
    refused: Vec<String>,
    /// The sections stepped to, in order.
    forward: Vec<Entity>,
    back: Vec<Entity>,
    /// Combat locks seen to go after each loss.
    lost: BTreeMap<String, u32>,
}

impl Ladder {
    fn total(&self) -> u32 {
        self.got.values().sum()
    }
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Ladder>();
            kit::keep_the_lock_log(app);
        })
        .hold("no lock", 8.0)
        .act("a combat lock on every hull", 66.0, |world, beat| {
            climb(world, beat, true);
        })
        .enter(new_act)
        .check("each combat lock went to its hull", |world| {
            let ladder = world.resource::<Ladder>();
            let read = format!(
                "{} of {}, refused {:?}",
                ladder.total(),
                ladder.asked,
                ladder.refused
            );
            kit::claim(ladder.asked >= 20 && ladder.total() == ladder.asked, read)
        })
        .act(
            "a travel lock on every kind of body",
            78.0,
            |world, beat| {
                climb(world, beat, false);
            },
        )
        .enter(new_act)
        .check("each travel lock went to its body", |world| {
            let ladder = world.resource::<Ladder>();
            let read = format!(
                "{:?} of {}, refused {:?}",
                ladder.got, ladder.asked, ladder.refused
            );
            let ok = ladder.asked >= 24 && ladder.total() == ladder.asked && ladder.got.len() == 5;
            kit::claim(ok, read)
        })
        .check("a travel lock leaves the combat lock", |world| {
            let (combat, travel) = kit::the_locks(world);
            let read = format!("combat {combat:?}, travel {travel:?}");
            kit::claim(
                combat.is_some() && travel.is_some() && combat != travel,
                read,
            )
        })
        .act("one gesture over all hulls", 45.0, sweep)
        .enter(new_act)
        .check("a held gesture moves the lock along", |world| {
            let ladder = world.resource::<Ladder>();
            let log = world.resource::<kit::LockLog>();
            let read = format!(
                "{} of {} hulls, {} gestures, {} moves",
                ladder.total(),
                ladder.asked,
                log.taken,
                log.moved
            );
            let ok = ladder.total() == ladder.asked && log.moved + 1 >= ladder.asked;
            kit::claim(ok && log.taken == 1, read)
        })
        .act("section by section", 60.0, step_the_sections)
        .enter(new_act)
        .check("the steps walked the whole hull", |world| {
            let hull = kit::hull_named(world, LARGE).ok_or("the large hull is gone")?;
            let mut sections = kit::parts_of::<SectionMarker>(world, hull);
            sections.sort();
            let ladder = world.resource::<Ladder>();
            let walked = |steps: &[Entity]| {
                let mut lap: Vec<Entity> = steps.iter().take(sections.len()).copied().collect();
                lap.sort();
                lap.dedup();
                lap == sections
            };
            let read = format!(
                "{} sections, {} steps on, {} steps back",
                sections.len(),
                ladder.forward.len(),
                ladder.back.len()
            );
            kit::claim(walked(&ladder.forward) && walked(&ladder.back), read)
        })
        .act("locks that are lost", 90.0, lose)
        .enter(new_act)
        .check("every road took the lock away", |world| {
            let ladder = world.resource::<Ladder>();
            let log = world.resource::<kit::LockLog>();
            let read = format!(
                "{} asked, lost {:?}, dropped {:?}, {} let go by hand",
                ladder.asked, ladder.lost, log.dropped, log.cleared
            );
            let lost = |loss: Loss| ladder.lost.get(&format!("{loss:?}")).copied().unwrap_or(0);
            let ok = LOSSES.iter().all(|loss| lost(*loss) >= 2)
                && ladder.lost.values().sum::<u32>() == ladder.asked
                && log.dropped_for(CombatLockDrop::OutOfRange) == lost(Loss::Away)
                && log.dropped_for(CombatLockDrop::AllegianceFlip) == lost(Loss::MadePeace)
                && log.dropped_for(CombatLockDrop::TargetGone) >= lost(Loss::Despawned)
                && log.cleared == lost(Loss::LetGo);
            kit::claim(ok, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| {
            kit::rest_the_radar(world);
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

/// Rung `i` of `count`: from 600 m to 7 km, each in a direction of its own.
fn rung(i: u32, count: u32) -> Meters3 {
    let far = 600.0 + 6_400.0 * i as f32 / (count - 1) as f32;
    kit::shell_point(i, count, Meters(far))
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![
        kit::player_ship("player", "base/interceptor", Meters3::ZERO),
        kit::ship(
            LARGE,
            "base/patrol_picket",
            Some(Allegiance::Enemy),
            SpaceshipController::None,
            Meters3::new(700.0, 0.0, -700.0),
        ),
        kit::station(
            "station",
            Allegiance::Neutral,
            Meters3::new(-1_800.0, 300.0, 1_800.0),
        ),
        // Light, so that nothing falls to it.
        kit::planet(
            "planet",
            Meters3::new(2_500.0, -300.0, 4_500.0),
            PlanetType::ALL[0],
            Meters(300.0),
            7,
            100.0,
        ),
    ];
    // Crewless, so an enemy is a lawful target that never shoots.
    objects.extend((0..HULLS).map(|i| {
        let side = if i % 2 == 0 {
            Allegiance::Enemy
        } else {
            Allegiance::Neutral
        };
        kit::ship(
            &format!("hull_{i}"),
            DESIGNS[i as usize % DESIGNS.len()],
            Some(side),
            SpaceshipController::None,
            rung(i, HULLS),
        )
    }));
    // A rock is seen from 30 times its radius.
    objects.extend((0..ROCKS).map(|i| {
        kit::rock(
            world,
            &format!("rock_{i}"),
            off_the_hulls(i, ROCKS) * 1_100.0,
            Meters(45.0),
            MetersPerSecond3::ZERO,
        )
    }));
    objects.extend((0..BEACONS).map(|i| {
        kit::beacon(
            &format!("beacon_{i}"),
            off_the_hulls(i + ROCKS, ROCKS + BEACONS) * 1_600.0,
        )
    }));
    kit::void_scene(world, NAME, objects)
}

/// One of `count` directions with no hull within 12 degrees, so that nothing
/// stands before the body put there.
fn off_the_hulls(i: u32, count: u32) -> Meters3 {
    let taken: Vec<Vec3> = (0..HULLS)
        .map(|hull| rung(hull, HULLS).get().normalize())
        .chain([Vec3::new(1.0, 0.0, -1.0).normalize()])
        .collect();
    let direction = (0..64)
        .map(|n| kit::dice_direction(i * 64 + n + count))
        .find(|way| taken.iter().all(|taken| taken.angle_between(*way) > 0.21))
        .expect("the sky has room between the hulls");
    Meters3(direction)
}

fn new_act(world: &mut World) {
    world.insert_resource(Ladder::default());
    world.insert_resource(kit::LockLog::default());
}

/// The body asked for in round `n`: hulls for combat, one of each kind in turn
/// for travel.
fn wanted(n: u32, combat: bool) -> (&'static str, String) {
    if combat {
        return ("hull", format!("hull_{}", n % HULLS));
    }
    let turn = n / 5;
    match n % 5 {
        0 => ("rock", format!("rock_{}", turn % ROCKS)),
        1 => ("beacon", format!("beacon_{}", turn % BEACONS)),
        2 => ("station", "station".to_string()),
        3 => ("planet", "planet".to_string()),
        _ => ("hull", format!("hull_{}", (turn * 5 + 3) % HULLS)),
    }
}

fn find(world: &mut World, id: &str) -> Option<Entity> {
    kit::hull_named(world, id).or_else(|| kit::body_named(world, id))
}

/// One lock after another, each with a gesture of its own.
fn climb(world: &mut World, beat: Beat, combat: bool) {
    let (kind, id) = wanted(beat.count(ROUND), combat);
    let body = find(world, &id);
    let into = beat.t % ROUND;
    // The keys rest at the start of each round, so a new gesture begins.
    let search = (0.2..SEARCH).contains(&into);
    kit::reach_for(world, body, combat && into < SEARCH, search);
    if kit::moment(beat, ROUND, ROUND - 0.3) {
        let (on_combat, on_travel) = kit::the_locks(world);
        let lock = if combat { on_combat } else { on_travel };
        let mut ladder = world.resource_mut::<Ladder>();
        ladder.asked += 1;
        if lock.is_some() && lock == body {
            *ladder.got.entry(kind).or_default() += 1;
        } else {
            ladder.refused.push(id);
        }
        if ladder.asked.is_multiple_of(8) {
            let read = format!("{} of {} locks", ladder.total(), ladder.asked);
            mark(world, read);
        }
    }
}

/// The radar stays on while the look goes from hull to hull.
fn sweep(world: &mut World, beat: Beat) {
    let n = beat.count(ROUND);
    let body = find(world, &format!("hull_{}", (n * 3 + 1) % HULLS));
    // The first half second is the end of the gesture before.
    kit::reach_for(world, body, beat.t > 0.3, beat.t > 0.5);
    if kit::moment(beat, ROUND, ROUND - 0.2) {
        let on = kit::the_locks(world).0;
        let mut ladder = world.resource_mut::<Ladder>();
        ladder.asked += 1;
        if on.is_some() && on == body {
            *ladder.got.entry("hull").or_default() += 1;
        }
    }
}

/// Lock the large hull, wait for the focus, then step on for half of the act
/// and back for the other half.
fn step_the_sections(world: &mut World, beat: Beat) {
    let hull = find(world, LARGE);
    let locked = beat.t > 5.0;
    kit::reach_for(world, hull, beat.t < 3.0, (0.3..3.0).contains(&beat.t));
    if !locked {
        return;
    }
    // Down for a tenth of a second and up for a tenth.
    let down = beat.t % 0.2 < 0.1;
    let on = beat.t < 32.0;
    kit::drive(world, "component_next", on && down);
    kit::drive(world, "component_prev", !on && down);

    let Some(section) = the_player(world)
        .and_then(|player| world.get::<ComponentLock>(player))
        // Until a key is pressed the lock follows the look.
        .filter(|lock| matches!(lock.mode, ComponentLockMode::Pinned { .. }))
        .and_then(|lock| lock.section)
    else {
        return;
    };
    let mut ladder = world.resource_mut::<Ladder>();
    let steps = if on {
        &mut ladder.forward
    } else {
        &mut ladder.back
    };
    if steps.last() != Some(&section) {
        steps.push(section);
    }
}

/// A new hull each round: it is locked, and then the lock is lost.
fn lose(world: &mut World, beat: Beat) {
    let n = beat.count(LOSS);
    let loss = LOSSES[n as usize % LOSSES.len()];
    let id = format!("prey_{n}");
    let into = beat.t % LOSS;
    if beat.every(LOSS) {
        for old in kit::hulls_named(world, "prey_") {
            world.despawn(old);
        }
        let prey = kit::ship(
            &id,
            DESIGNS[n as usize % DESIGNS.len()],
            Some(Allegiance::Enemy),
            SpaceshipController::None,
            Meters3::new(-500.0, 80.0, -900.0 - (n % 4) as f32 * 300.0),
        );
        kit::spawn(world, &prey);
    }
    let prey = kit::hull_named(world, &id);
    // The radar key held is a search, and tapped it lets go of the lock.
    let tap = loss == Loss::LetGo && (4.0..4.1).contains(&into);
    let search = (0.4..3.2).contains(&into);
    kit::reach_for(world, prey, into < 3.2, search || tap);

    if kit::moment(beat, LOSS, 3.9) {
        let locked = prey.is_some() && kit::the_locks(world).0 == prey;
        let mut ladder = world.resource_mut::<Ladder>();
        ladder.asked += 1;
        if !locked {
            ladder.refused.push(id.clone());
        }
    }
    if let (Some(prey), true) = (prey, kit::moment(beat, LOSS, 4.0)) {
        take_away(world, prey, &id, loss);
    }
    if kit::moment(beat, LOSS, LOSS - 0.4) {
        let was_locked = !world.resource::<Ladder>().refused.contains(&id);
        if was_locked && kit::the_locks(world).0.is_none() {
            let mut ladder = world.resource_mut::<Ladder>();
            *ladder.lost.entry(format!("{loss:?}")).or_default() += 1;
        }
        mark(world, format!("{id}: {loss:?}, was locked {was_locked}"));
    }
}

fn take_away(world: &mut World, prey: Entity, id: &str, loss: Loss) {
    match loss {
        Loss::Despawned => {
            world.despawn(prey);
        }
        Loss::Destroyed => {
            for section in kit::parts_of::<SectionMarker>(world, prey) {
                kit::kill(world, section);
            }
        }
        // No hull is seen from so far.
        Loss::Away => kit::place(
            world,
            prey,
            Meters3::new(0.0, 0.0, -90_000.0),
            Quat::IDENTITY,
            MetersPerSecond3::ZERO,
        ),
        Loss::MadePeace => kit::act_out(
            world,
            &SetAllegianceActionConfig {
                id: id.to_string(),
                allegiance: Allegiance::Neutral,
            },
        ),
        Loss::LetGo => {}
    }
}
