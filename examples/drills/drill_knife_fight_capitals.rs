//! drill_knife_fight_capitals: warships broadside to broadside around a
//! station.
//!
//! Four line warships, two a side, fight at a few hundred meters with
//! everything they carry, and a station stands in the middle of the crossfire.
//! It is nobody's first. Then it is the enemy's, and a fresh line of four lays
//! siege to it. At last two sides form again and escorts join in. Warships and stations that fall are replaced. The
//! drill is after thousands of sections hit at once by three kinds of weapon.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_knife_fight_capitals";
const WARSHIPS: u32 = 4;
const ESCORTS: u32 = 6;
const ESCORT_HULLS: [&str; 3] = ["base/interceptor", "base/raider", "base/patrol_picket"];
/// How far off the station the warships and the escorts start.
const LINE: f32 = 900.0;
const SCREEN: Meters = Meters(1_300.0);
/// How far a hull may stray from where it started.
const LEASH: Meters = Meters(1_800.0);

/// What was fired and what the station took.
#[derive(Resource, Default)]
struct Broadside {
    torpedoes: u32,
    slugs: u32,
    station_hits: u32,
    stations_felled: u32,
    refills: u32,
    /// The station is the enemy's, not nobody's.
    hostile: bool,
    /// Every warship is on one side, against the station.
    siege: bool,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Broadside>();
            kit::keep_the_fire_log(app);
            app.add_observer(|_: On<TorpedoLaunched>, mut fired: ResMut<Broadside>| {
                fired.torpedoes += 1
            });
            app.add_observer(|_: On<RailgunFired>, mut fired: ResMut<Broadside>| fired.slugs += 1);
            app.add_observer(count_the_station);
            app.add_observer(
                |fallen: On<Add<StructuralCollapseMarker>>,
                 stations: Query<(), With<StationMarker>>,
                 mut fired: ResMut<Broadside>| {
                    fired.stations_felled += u32::from(stations.contains(fallen.entity));
                },
            );
        })
        .hold("the line forms", 10.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(1_100.0, 1_300.0, 2_000.0),
                Meters3::ZERO,
            );
        })
        .act("broadside to broadside", 90.0, |world, beat| {
            if beat.every(3.0) {
                refill(world, 0);
            }
            if beat.every(6.0) {
                kit::reload_the_fight(world, "war_");
            }
        })
        .check("the warships hurt each other", |world| {
            let log = world.resource::<kit::FireLog>();
            let read = log.read();
            kit::claim(log.hull_hits > 1_000 && log.sections_lost > 50, read)
        })
        .act("the station takes a side", 90.0, |world, beat| {
            if beat.every(3.0) {
                refill(world, 0);
            }
            if beat.every(6.0) {
                kit::reload_the_fight(world, "war_");
            }
        })
        .enter(|world| {
            let mut fired = world.resource_mut::<Broadside>();
            fired.hostile = true;
            fired.siege = true;
            a_fresh_line(world);
            for hub in kit::hulls_named(world, "hub_") {
                world.entity_mut(hub).insert(Allegiance::Enemy);
            }
        })
        .check("the station was in the crossfire", |world| {
            let fired = world.resource::<Broadside>();
            let read = format!(
                "{} hits on the station, {} stations felled",
                fired.station_hits, fired.stations_felled
            );
            kit::claim(fired.station_hits > 100, read)
        })
        .act("the escorts join", 80.0, |world, beat| {
            if beat.every(3.0) {
                refill(world, ESCORTS);
            }
            if beat.every(6.0) {
                kit::reload_the_fight(world, "war_");
                kit::reload_the_fight(world, "escort_");
            }
        })
        .enter(|world| {
            world.resource_mut::<Broadside>().siege = false;
            a_fresh_line(world);
        })
        .check("every weapon fired", |world| {
            let fired = world.resource::<Broadside>();
            let rounds = world.resource::<kit::FireLog>().rounds;
            let read = format!(
                "{rounds} rounds, {} torpedoes, {} slugs",
                fired.torpedoes, fired.slugs
            );
            kit::claim(
                rounds > 1_000 && fired.torpedoes > 5 && fired.slugs > 0,
                read,
            )
        })
        .check("hulls fell and were replaced", |world| {
            let felled = world.resource::<kit::FireLog>().hulls_felled.len();
            let refills = world.resource::<Broadside>().refills;
            let read = format!("{felled} hulls felled, {refills} new ones");
            kit::claim(felled >= 6 && refills >= ESCORTS, read)
        })
        .hold("unloaded", 30.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn count_the_station(
    hit: On<SurfaceImpact>,
    parents: Query<&ChildOf>,
    stations: Query<(), With<StationMarker>>,
    mut fired: ResMut<Broadside>,
) {
    if parents
        .iter_ancestors(hit.entity)
        .any(|body| stations.contains(body))
    {
        fired.station_hits += 1;
    }
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![kit::station("hub_0_0", Allegiance::Neutral, Meters3::ZERO)];
    objects.extend((0..WARSHIPS).map(|slot| warship(world, &format!("war_{slot}_0"), slot)));
    kit::void_scene(world, NAME, objects)
}

fn pilot() -> SpaceshipController {
    SpaceshipController::AI(AIControllerConfig {
        leash: Some(LEASH),
        standoff_clearance: Some(Meters(300.0)),
        ..default()
    })
}

fn side(slot: u32) -> Allegiance {
    if slot.is_multiple_of(2) {
        Allegiance::Player
    } else {
        Allegiance::Enemy
    }
}

/// Take every warship away, however far it drifted; the next refill puts a new
/// line around the station.
fn a_fresh_line(world: &mut World) {
    for hull in kit::hulls_named(world, "war_") {
        world.despawn(hull);
    }
}

fn warship(world: &World, id: &str, slot: u32) -> ScenarioObjectConfig {
    let turn = slot as f32 / WARSHIPS as f32 * std::f32::consts::TAU;
    let at = Meters3::new(turn.cos() * LINE, 0.0, turn.sin() * LINE);
    let side = if world.resource::<Broadside>().siege {
        Allegiance::Player
    } else {
        side(slot)
    };
    let ship = kit::ship(id, "base/line_warship", Some(side), pilot(), at);
    kit::turned(ship, kit::facing_the_middle(at))
}

fn escort(_: &World, id: &str, slot: u32) -> ScenarioObjectConfig {
    let at = kit::shell_point(slot, ESCORTS, SCREEN);
    let hull = ESCORT_HULLS[slot as usize % ESCORT_HULLS.len()];
    let ship = kit::ship(id, hull, Some(side(slot)), pilot(), at);
    kit::turned(ship, kit::facing_the_middle(at))
}

/// Replace every warship, station and escort that is out of the fight.
fn refill(world: &mut World, escorts: u32) {
    let hostile = world.resource::<Broadside>().hostile;
    let fresh = kit::refill_the_fight(world, "war_", WARSHIPS, warship)
        + kit::refill_the_fight(world, "escort_", escorts, escort)
        + kit::refill_the_fight(world, "hub_", 1, move |_, id, _| {
            let side = if hostile {
                Allegiance::Enemy
            } else {
                Allegiance::Neutral
            };
            kit::station(id, side, Meters3::ZERO)
        });
    kit::trim_the_wrecks(world, 20);
    world.resource_mut::<Broadside>().refills += fresh;
    if fresh > 0 {
        let log = world.resource::<kit::FireLog>().read();
        mark(world, format!("{fresh} new hulls; {log}"));
    }
}
