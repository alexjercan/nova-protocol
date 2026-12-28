//! drill_station_siege: four stations under attack from all sides.
//!
//! Waves of raiders come at a square of friendly stations, a few pickets hold
//! the middle, and later crewless torpedo racks fire salvos at the stations
//! themselves. A station that is lost is rebuilt under the guns. It is after
//! big still structures inside a busy fight: every shot is tested against
//! them, every blast opens them, and each lost one is a collapse and a spawn
//! beside live AI.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_station_siege";
const STATIONS: u32 = 4;
/// Half the side of the square the stations stand on.
const SQUARE: f32 = 450.0;
const PICKETS: usize = 4;
/// The most raiders at once, whatever the act asks for.
const RAIDER_LIMIT: usize = 16;
const RACKS: u32 = 4;
/// Tubes along one side of a rack.
const RACK_SIDE: usize = 3;
/// More live torpedoes than this and the racks wait.
const TORPEDO_LIMIT: usize = 120;

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("four stations at peace", 20.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 1_100.0, 2_000.0), Meters3::ZERO);
        })
        .check("every station stands", |world| {
            let stations = kit::hulls_named(world, "station_").len();
            let read = format!("{stations} stations of {STATIONS}");
            kit::claim(stations == STATIONS as usize, read)
        })
        .act("scouts", 45.0, |world, beat| {
            if beat.every(5.0) {
                reinforce(world, 4, true);
            }
        })
        .act("full waves", 60.0, |world, beat| {
            if beat.every(6.0) {
                reinforce(world, 10, true);
                rebuild(world);
            }
        })
        .act("racks fire at the stations", 60.0, |world, beat| {
            if beat.frame == 1 {
                raise_the_racks(world);
            }
            if beat.every(1.5) {
                order_a_salvo(world, beat.count(1.5));
            }
            if beat.every(6.0) {
                reinforce(world, 8, true);
                rebuild(world);
            }
            steady_the_racks(world);
        })
        .act("nobody defends", 50.0, |world, beat| {
            if beat.every(1.0) {
                order_a_salvo(world, beat.count(1.0));
            }
            if beat.every(5.0) {
                reinforce(world, RAIDER_LIMIT, false);
                rebuild(world);
            }
            steady_the_racks(world);
        })
        .act("the siege is lifted", 50.0, |world, beat| {
            if beat.frame == 1 {
                for prefix in ["raider_", "rack_"] {
                    for hull in kit::hulls_named(world, prefix) {
                        world.despawn(hull);
                    }
                }
                rebuild(world);
            }
        })
        .check("the ordnance is spent", kit::no_round_flies)
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn corner(i: u32) -> Meters3 {
    Meters3::new(
        if i.is_multiple_of(2) { -SQUARE } else { SQUARE },
        0.0,
        if (i / 2).is_multiple_of(2) {
            -SQUARE
        } else {
            SQUARE
        },
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let stations = (0..STATIONS)
        .map(|i| kit::station(&format!("station_{i}"), Allegiance::Player, corner(i)))
        .collect();
    kit::void_scene(world, NAME, stations)
}

/// Bring the raiders up to `raiders`, and the pickets to full with `defended`.
fn reinforce(world: &mut World, raiders: usize, defended: bool) {
    for _ in kit::hulls_named(world, "raider_").len()..raiders.min(RAIDER_LIMIT) {
        let n = kit::next_number(world);
        let design = if n.is_multiple_of(3) {
            "base/patrol_picket"
        } else {
            "base/raider"
        };
        let from = Meters3(kit::dice_direction(n) * 2_200.0);
        let raider = kit::ai_ship(&format!("raider_{n}"), design, Allegiance::Enemy, from);
        kit::spawn(world, &raider);
    }
    if defended {
        for _ in kit::hulls_named(world, "picket_").len()..PICKETS {
            let n = kit::next_number(world);
            let at = Meters3(kit::dice_direction(n) * 200.0);
            let id = format!("picket_{n}");
            let picket = kit::ai_ship(&id, "base/patrol_picket", Allegiance::Player, at);
            kit::spawn(world, &picket);
        }
    }
    kit::trim_the_wrecks(world, 24);
}

/// Put a new station on every corner that has none.
fn rebuild(world: &mut World) {
    for i in 0..STATIONS {
        if kit::hulls_named(world, &format!("station_{i}")).is_empty() {
            let n = kit::next_number(world);
            let id = format!("station_{i}_{n}");
            let station = kit::station(&id, Allegiance::Player, corner(i));
            kit::spawn(world, &station);
            mark(world, format!("station {i} was lost and is rebuilt"));
        }
    }
}

/// Four square walls of tubes, one outside each side of the square.
fn raise_the_racks(world: &mut World) {
    for i in 0..RACKS {
        let angle = (i as f32 + 0.5) * std::f32::consts::FRAC_PI_2;
        let at = Meters3::new(angle.cos() * 2_400.0, 300.0, angle.sin() * 2_400.0);
        let id = format!("rack_{i}");
        let rack = kit::torpedo_rack(world, &id, Allegiance::Enemy, at, RACK_SIDE);
        kit::spawn(world, &kit::turned(rack, kit::facing_the_middle(at)));
    }
}

/// Order every idle tube to fire at a station, one station a salvo.
fn order_a_salvo(world: &mut World, n: u32) {
    let stations = kit::hulls_named(world, "station_");
    if stations.is_empty() || kit::count::<With<TorpedoProjectileMarker>>(world) > TORPEDO_LIMIT {
        return;
    }
    let target = stations[n as usize % stations.len()];
    let racks = kit::hulls_named(world, "rack_");
    let tubes: Vec<Entity> = world
        .query_filtered::<(Entity, &ChildOf), With<TorpedoSectionMarker>>()
        .iter(world)
        .filter(|(_, parent)| racks.contains(&parent.parent()))
        .map(|(tube, _)| tube)
        .collect();
    for tube in tubes {
        world
            .entity_mut(tube)
            .insert(ScriptedTorpedoOrder { target });
    }
}

/// Take the recoil off the racks.
fn steady_the_racks(world: &mut World) {
    let racks = kit::hulls_named(world, "rack_");
    kit::steady(world, &racks);
}
