//! drill_reinforcement_waves: a brawl that is never allowed to end.
//!
//! Two sides of catalog warships fight over a rock field while a fresh wave
//! drops into the middle of them every ten seconds, whatever is still flying.
//! Every wave costs a spawn, a fight and a pile of wreckage, so the drill
//! reads three things at once: what a spawn costs mid-fight, what the wreckage
//! of twenty waves costs, and whether the field ever gives anything back.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::prelude::*;

/// The hulls the waves draw from, heaviest last.
const HULLS: [&str; 4] = [
    "base/interceptor",
    "base/raider",
    "base/patrol_picket",
    "base/line_warship",
];
const WAVE_SHIPS: u32 = 6;
const WAVE_PERIOD: f32 = 10.0;
/// The most hulls a wave may leave standing. Guns run dry and a dry fight never
/// thins out, so a wave that would pass this takes the oldest hulls away first.
const SKY_LIMIT: usize = 24;
const FIELD_ROCKS: u32 = 40;

fn main() -> AppExit {
    Drill::new("drill_reinforcement_waves", Boot::scene(scene))
        .hold("the field alone", 10.0)
        .act("waves", 200.0, |world, beat| {
            if beat.every(WAVE_PERIOD) {
                drop_a_wave(world, beat.count(WAVE_PERIOD));
            }
        })
        .check("the sky keeps its limit", |world| {
            let ships = kit::count::<With<SpaceshipRootMarker>>(world);
            let read = format!("{ships} hulls standing, the limit is {SKY_LIMIT}");
            if (1..=SKY_LIMIT).contains(&ships) {
                Ok(read)
            } else {
                Err(read)
            }
        })
        .hold("let them finish", 60.0)
        .hold("the wreckage alone", 30.0)
        .enter(|world| {
            for hull in kit::all::<(With<SpaceshipRootMarker>, With<AISpaceshipMarker>)>(world) {
                world.despawn(hull);
            }
        })
        .hold("unloaded", 10.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left no hull", |world| {
            let ships = kit::count::<With<SpaceshipRootMarker>>(world);
            let sections = kit::count::<With<SectionMarker>>(world);
            let read = format!("{ships} hulls and {sections} sections");
            if ships + sections == 0 {
                Ok(read)
            } else {
                Err(read)
            }
        })
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let rocks = (0..FIELD_ROCKS)
        .map(|i| {
            kit::rock(
                world,
                &format!("rock_{i}"),
                kit::shell_point(i, FIELD_ROCKS, Meters(2_500.0)),
                Meters(8.0 + 12.0 * kit::dice(i, 9)),
                MetersPerSecond3::ZERO,
            )
        })
        .collect();
    kit::void_scene(world, "drill_reinforcement_waves", rocks)
}

fn drop_a_wave(world: &mut World, wave: u32) {
    // An id is `wave_<wave>_<ship>`: the lowest wave is the oldest.
    let mut hulls: Vec<(u32, Entity)> = world
        .query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .iter(world)
        .filter_map(|(hull, id)| Some((id.0.split('_').nth(1)?.parse().ok()?, hull)))
        .collect();
    hulls.sort();
    let standing = hulls.len();
    let retired = (standing + WAVE_SHIPS as usize).saturating_sub(SKY_LIMIT);
    for (_, hull) in hulls.into_iter().take(retired) {
        world.despawn(hull);
    }
    for i in 0..WAVE_SHIPS {
        let n = wave * WAVE_SHIPS + i;
        let side = if i % 2 == 0 {
            Allegiance::Player
        } else {
            Allegiance::Enemy
        };
        let at = kit::dice_direction(n) * (600.0 + 900.0 * kit::dice(n, 4));
        let hull = HULLS[(kit::dice(n, 5) * HULLS.len() as f32) as usize];
        let ship = kit::ai_ship(&format!("wave_{wave}_{i}"), hull, side, Meters3(at));
        kit::spawn(world, &ship);
    }
    mark(
        world,
        format!("wave {wave}: {WAVE_SHIPS} into {standing}, {retired} retired"),
    );
}
