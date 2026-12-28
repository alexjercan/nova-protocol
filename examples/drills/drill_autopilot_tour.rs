//! drill_autopilot_tour: every autopilot verb, over and over.
//!
//! A patrol ship is flown by its autopilot keys only: GOTO round a ring of
//! beacons, GOTO past rocks that stand on the line, ORBIT about a planet, MATCH
//! on a ship that drifts by, and STOP from speed. Beside it a second picket
//! flies the one verb the player has no key for, the dock approach to a
//! station. Every arrival is counted from the marker the autopilot leaves.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_autopilot_tour";
/// Beacons on the ring and the ring's radius.
const STOPS: usize = 6;
const RING: f32 = 2_000.0;
/// A rock stands half way between the two marks of the detour lane.
const LANE: Meters3 = Meters3::new(0.0, -6_000.0, 0.0);
const LANE_HALF: f32 = 1_700.0;
/// Where the planet is, far enough that it does not bend the other legs.
const PLANET: Meters3 = Meters3::new(14_000.0, 0.0, 0.0);
const PLANET_RADIUS: Meters = Meters(200.0);
/// The same well the flight range orbits.
const PLANET_MASS: f32 = 1_200.0;
/// How far a hull may stop from its mark: the standoff, both bodies and the
/// slack the autopilot allows itself.
const PARKED: f32 = 900.0;
/// How fast a ship still is at rest, meters per second.
const REST: f32 = 6.0;
const DRIFT: f32 = 60.0;

/// What the autopilot did for the player and for the shuttle.
#[derive(Resource, Default)]
struct Tour {
    /// Completions, by verb.
    done: BTreeMap<&'static str, u32>,
    /// Where on the ring or lane the next leg ends.
    next: usize,
    /// A GOTO ended and is not yet read.
    landed: bool,
    /// GOTO ends far from the mark.
    strayed: u32,
    /// Frames a detour corner was held, and the legs that held one.
    corners: u32,
    bent_legs: u32,
    bent: bool,
    /// The least daylight to the lane's rock, meters.
    daylight: Option<f32>,
    /// Orbits asked for, and those that were held.
    orbits: u32,
    held: u32,
    /// MATCH rounds and those that ended at the drifter's velocity.
    matches: u32,
    matched: u32,
    stops: u32,
    rested: u32,
    /// Docks of the shuttle.
    docks: u32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Tour>();
            kit::keep_the_order_log(app);
            app.add_observer(
                |event: On<Insert<PlayerAutopilotCompleted>>,
                 ended: Query<&PlayerAutopilotCompleted>,
                 mut tour: ResMut<Tour>| {
                    let Ok(ended) = ended.get(event.entity) else {
                        return;
                    };
                    let verb = match ended.action {
                        AutopilotAction::Goto { .. } | AutopilotAction::GotoPos { .. } => "goto",
                        AutopilotAction::MatchTarget { .. } => "match",
                        AutopilotAction::Stop => "stop",
                        _ => "other",
                    };
                    tour.landed |= verb == "goto";
                    *tour.done.entry(verb).or_default() += 1;
                },
            );
        })
        .hold("at rest", 10.0)
        .act("round the ring", 120.0, |world, beat| {
            shuttle(world, beat);
            let marks: Vec<String> = (0..STOPS).map(|stop| format!("ring_{stop}")).collect();
            fly_the_marks(world, beat, &marks);
        })
        .check("the ring was flown", |world| {
            let tour = world.resource::<Tour>();
            let legs = tour.done.get("goto").copied().unwrap_or(0);
            let read = format!("{legs} legs, {} ended off their mark", tour.strayed);
            kit::claim(legs >= 4 && tour.strayed == 0, read)
        })
        .act("past the rock on the line", 90.0, |world, beat| {
            shuttle(world, beat);
            fly_the_lane(world);
            watch_the_corner(world);
        })
        .enter(|world| {
            let mut tour = world.resource_mut::<Tour>();
            tour.next = 1;
            tour.landed = false;
            put_the_player(world, LANE + Meters3::new(-LANE_HALF, 0.0, 0.0), Vec3::ZERO);
        })
        .check("legs past a rock bend and never touch it", |world| {
            let tour = world.resource::<Tour>();
            let daylight = tour.daylight.unwrap_or(-1.0);
            let read = format!(
                "{} legs bent, {} frames on a corner, least daylight {daylight:.0} m",
                tour.bent_legs, tour.corners
            );
            kit::claim(tour.bent_legs >= 2 && daylight > 0.0, read)
        })
        .act("about the planet", 90.0, |world, beat| {
            shuttle(world, beat);
            orbit(world, beat, 30.0);
        })
        .check("orbits are taken and held", |world| {
            let tour = world.resource::<Tour>();
            let read = format!("{} of {} orbits were held", tour.held, tour.orbits);
            kit::claim(tour.orbits >= 2 && tour.held == tour.orbits, read)
        })
        .act("alongside a drifter", 60.0, |world, beat| {
            shuttle(world, beat);
            match_the_drifter(world, beat, 12.0);
        })
        .enter(|world| {
            kit::release(world, "autopilot_orbit");
        })
        .check("the match takes the drifter's velocity", |world| {
            let tour = world.resource::<Tour>();
            let ended = tour.done.get("match").copied().unwrap_or(0);
            let read = format!(
                "{} of {} ended alongside, {ended} matches reported",
                tour.matched, tour.matches
            );
            let ok = tour.matches >= 4 && tour.matched == tour.matches && ended >= tour.matches;
            kit::claim(ok, read)
        })
        .act("to a stop", 40.0, |world, beat| {
            shuttle(world, beat);
            stop(world, beat, 10.0);
        })
        .check("stop brings the ship to rest", |world| {
            let tour = world.resource::<Tour>();
            let read = format!("{} of {} came to rest", tour.rested, tour.stops);
            kit::claim(tour.stops >= 3 && tour.rested == tour.stops, read)
        })
        .check("the shuttle docked again and again", |world| {
            let docks = world.resource::<Tour>().docks;
            let log = world.resource::<kit::OrderLog>();
            let read = format!("{docks} docks, {} orders failed", log.of("failed"));
            kit::claim(docks >= 3 && log.of("failed") == 0, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| {
            for key in ["autopilot_stop", "autopilot_goto", "rcs_modifier"] {
                kit::release(world, key);
            }
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![
        kit::player_ship("player", "base/patrol_picket", Meters3::ZERO),
        kit::beacon("lane_a", LANE + Meters3::new(-LANE_HALF, 0.0, 0.0)),
        kit::beacon("lane_b", LANE + Meters3::new(LANE_HALF, 0.0, 0.0)),
        kit::rock(
            world,
            "lane_rock",
            LANE,
            Meters(40.0),
            MetersPerSecond3::ZERO,
        ),
        kit::planet(
            "well",
            PLANET,
            PlanetType::BarrenRock,
            PLANET_RADIUS,
            7,
            PLANET_MASS,
        ),
        kit::drifter(
            "drifter",
            "base/light_freighter",
            Meters3::new(0.0, 9_000.0, 0.0),
        ),
        kit::station(
            "harbor",
            Allegiance::Player,
            Meters3::new(-12_000.0, 0.0, 0.0),
        ),
        kit::ai_ship(
            "shuttle",
            "base/patrol_picket",
            Allegiance::Player,
            Meters3::new(-12_000.0, 0.0, 1_200.0),
        ),
    ];
    for stop in 0..STOPS {
        objects.push(kit::beacon(&format!("ring_{stop}"), on_the_ring(stop)));
    }
    kit::void_scene(world, NAME, objects)
}

fn on_the_ring(stop: usize) -> Meters3 {
    let turn = stop as f32 / STOPS as f32 * std::f32::consts::TAU;
    Meters3::new(turn.cos() * RING, turn.sin() * 400.0, turn.sin() * RING)
}

/// Put the player's ship at `at` with its nose on -Z.
fn put_the_player(world: &mut World, at: Meters3, velocity: Vec3) {
    if let Some(player) = the_player(world) {
        world.entity_mut(player).remove::<Autopilot>();
        kit::place(
            world,
            player,
            at,
            Quat::IDENTITY,
            MetersPerSecond3(velocity),
        );
        set_look_rotation(world, Quat::IDENTITY);
    }
}

/// GOTO each of `marks` in turn, from key press to arrival, for ever.
fn fly_the_marks(world: &mut World, beat: Beat, marks: &[String]) {
    let Some(player) = the_player(world) else {
        return;
    };
    let next = world.resource::<Tour>().next % marks.len();
    let Some(goal) = kit::body_named(world, &marks[next]) else {
        return;
    };
    if std::mem::take(&mut world.resource_mut::<Tour>().landed) {
        let gap = kit::gap_between(world, player, goal);
        let mut tour = world.resource_mut::<Tour>();
        tour.next = next + 1;
        tour.bent = false;
        tour.strayed += u32::from(gap > PARKED);
        mark(world, format!("{} reached at {gap:.0} m", marks[next]));
        return;
    }
    // A second press would switch the trip off.
    if world.get::<Autopilot>(player).is_some() {
        kit::release(world, "autopilot_goto");
        return;
    }
    let locked = world
        .get::<TravelLock>(player)
        .is_some_and(|lock| lock.0 == Some(goal));
    if locked {
        kit::drive(world, "autopilot_goto", beat.frame.is_multiple_of(10));
    } else if let Err(why) = run_player_travel_lock(world, goal) {
        if beat.every(5.0) {
            mark(world, format!("no lock on {}: {why}", marks[next]));
        }
    }
}

/// Fly from one end of the lane to the other, for ever. By place and not by
/// lock: the rock hides each end from the radar at the other.
fn fly_the_lane(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    let end = |next: usize| {
        let side = if next.is_multiple_of(2) { -1.0 } else { 1.0 };
        LANE + Meters3::new(side * LANE_HALF, 0.0, 0.0)
    };
    let next = world.resource::<Tour>().next;
    if std::mem::take(&mut world.resource_mut::<Tour>().landed) {
        let gap = kit::centre_of(world, player).map_or(f32::MAX, |at| at.distance(end(next)).get());
        let mut tour = world.resource_mut::<Tour>();
        tour.next = next + 1;
        tour.bent = false;
        tour.strayed += u32::from(gap > PARKED);
        mark(
            world,
            format!("lane end {} reached at {gap:.0} m", next % 2),
        );
    } else if world.get::<Autopilot>(player).is_none() {
        let position = end(next).to_engine();
        world
            .entity_mut(player)
            .insert(Autopilot::engage(AutopilotAction::GotoPos { position }));
    }
}

/// Count detour corners, and the least daylight to the rock on the lane.
fn watch_the_corner(world: &mut World) {
    let (Some(player), Some(rock)) = (the_player(world), kit::body_named(world, "lane_rock"))
    else {
        return;
    };
    let size = |body| world.get::<BodyRadius>(body).map_or(0.0, |radius| radius.0);
    let hull = world
        .get::<HullRadius>(player)
        .map_or(0.0, |radius| radius.0);
    let bodies = Meters::from_engine(size(rock) + hull).get();
    let daylight = kit::gap_between(world, player, rock) - bodies;
    let corner = world
        .get::<Autopilot>(player)
        .is_some_and(|autopilot| autopilot.detour.is_some());
    let mut tour = world.resource_mut::<Tour>();
    tour.daylight = Some(tour.daylight.map_or(daylight, |least| least.min(daylight)));
    if corner {
        tour.corners += 1;
        if !tour.bent {
            tour.bent = true;
            tour.bent_legs += 1;
        }
    }
}

/// Put the ship in the well from a new side, press ORBIT, and read the ring.
fn orbit(world: &mut World, beat: Beat, round: f32) {
    if beat.every(round) {
        let side = kit::dice_direction(beat.count(round) + 3).with_y(0.0);
        let at = PLANET + Meters3(side.normalize_or(Vec3::X) * 450.0);
        put_the_player(world, at, Vec3::ZERO);
    }
    let into = beat.t % round;
    kit::drive(world, "autopilot_orbit", (1.0..1.3).contains(&into));
    if kit::moment(beat, round, round - 1.0) {
        let held = the_player(world).is_some_and(|player| {
            let gap = kit::body_named(world, "well")
                .map_or(0.0, |well| kit::gap_between(world, player, well));
            let holds = world.get::<Autopilot>(player).is_some_and(|autopilot| {
                matches!(autopilot.action, AutopilotAction::Orbit { .. })
                    && matches!(autopilot.phase, AutopilotPhase::Hold)
            });
            mark(world, format!("orbit at {gap:.0} m, held: {holds}"));
            // The well ends at 600 m; the ring lies between that and the ground.
            holds && gap > PLANET_RADIUS.get() && gap < 600.0
        });
        let mut tour = world.resource_mut::<Tour>();
        tour.orbits += 1;
        tour.held += u32::from(held);
    }
}

/// Send the drifter off a new way beside the ship and MATCH it.
fn match_the_drifter(world: &mut World, beat: Beat, round: f32) {
    let (Some(player), Some(drifter)) = (the_player(world), kit::hull_named(world, "drifter"))
    else {
        return;
    };
    let into = beat.t % round;
    if beat.every(round) {
        let middle = Meters3::new(0.0, 9_000.0, 0.0);
        put_the_player(world, middle + Meters3::new(0.0, 0.0, 700.0), Vec3::ZERO);
        // Never towards the ship, which waits at +Z.
        let mut way = kit::dice_direction(beat.count(round) + 40);
        way.z = -way.z.abs();
        let velocity = MetersPerSecond3(way.normalize_or(Vec3::NEG_Z) * DRIFT);
        kit::place(world, drifter, middle, Quat::IDENTITY, velocity);
        kit::sh(world, "cheats enable");
        kit::sh(world, "rcs @player refill");
    }
    if kit::moment(beat, round, 0.8) {
        if let Err(why) = run_player_travel_lock(world, drifter) {
            mark(world, format!("no lock on the drifter: {why}"));
        }
    }
    kit::drive(world, "rcs_modifier", (1.0..2.0).contains(&into));
    kit::drive(world, "autopilot_stop", (1.4..1.7).contains(&into));
    if kit::moment(beat, round, round - 0.5) {
        let apart = (kit::velocity_of(world, player) - kit::velocity_of(world, drifter)).length();
        let mut tour = world.resource_mut::<Tour>();
        tour.matches += 1;
        tour.matched += u32::from(apart < REST);
        mark(world, format!("{apart:.1} m/s apart after a match"));
    }
}

fn stop(world: &mut World, beat: Beat, round: f32) {
    if beat.every(round) {
        let way = kit::dice_direction(beat.count(round) + 80);
        put_the_player(world, Meters3::new(0.0, 9_000.0, 0.0), way * 100.0);
    }
    kit::drive(
        world,
        "autopilot_stop",
        (0.5..0.8).contains(&(beat.t % round)),
    );
    if kit::moment(beat, round, round - 0.5) {
        let speed =
            the_player(world).map_or(f32::MAX, |player| kit::velocity_of(world, player).length());
        let mut tour = world.resource_mut::<Tour>();
        tour.stops += 1;
        tour.rested += u32::from(speed < REST);
        mark(world, format!("{speed:.1} m/s after a stop"));
    }
}

/// The shuttle docks, lets go, backs away and docks again.
fn shuttle(world: &mut World, beat: Beat) {
    if !beat.every(1.0) {
        return;
    }
    let (Some(shuttle), Some(harbor)) = (
        kit::hull_named(world, "shuttle"),
        kit::hull_named(world, "harbor"),
    ) else {
        return;
    };
    // The waystation has one port and keeps it for the player.
    world.entity_mut(harbor).remove::<StationKeptPort>();
    if world.get::<DockedShip>(shuttle).is_some() {
        cancel_ship_order(world, shuttle);
        world.trigger(DockingReleaseRequest { entity: shuttle });
        world.resource_mut::<Tour>().docks += 1;
        mark(world, "the shuttle docked".to_string());
        return;
    }
    if world.get::<ShipHelmOrder>(shuttle).is_some() {
        if beat.every(15.0) {
            let read = format!(
                "the shuttle is {:.0} m out at {:.1} m/s: {:?}",
                kit::gap_between(world, shuttle, harbor),
                kit::velocity_of(world, shuttle).length(),
                world.get::<Autopilot>(shuttle)
            );
            mark(world, read);
        }
        return;
    }
    // Clear of the port again before the next approach.
    if kit::gap_between(world, shuttle, harbor) < 900.0 {
        let out = kit::dice_direction(beat.count(1.0));
        kit::place(
            world,
            shuttle,
            Meters3::new(-12_000.0, 0.0, 0.0) + Meters3(out * 1_200.0),
            Quat::IDENTITY,
            MetersPerSecond3::ZERO,
        );
        return;
    }
    kit::helm(
        world,
        shuttle,
        "shuttle_dock",
        ShipOrderDirective::Dock { station: harbor },
    );
}
