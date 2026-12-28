//! drill_wing_orders: two escorts under every order a fleet knows.
//!
//! A fleet escort takes two orders, Follow and Hold. The player leads the wing
//! over long legs, then holds one escort back while the other flies on, in
//! turn, then gives the same orders in a fight that is refilled, then finds
//! his orders refused while a script has the helm, and at last gathers the
//! wing round a leader at rest. What each escort did is measured from where it
//! is, not from the order it carries.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_wing_orders";
const WING: [&str; 2] = ["wing_0", "wing_1"];
/// Seconds for one leg of the leader.
const LEG: f32 = 20.0;
/// Seconds one pair of orders stands.
const SHIFT: f32 = 15.0;
/// Seconds of one script that takes the helm.
const SCRIPT: f32 = 8.0;
const FOES: u32 = 3;
/// How many times its health a ship of the wing gets for the fight.
const TOUGH: f32 = 50.0;
/// The corners the leader flies to.
const CORNERS: [Meters3; 4] = [
    Meters3::new(0.0, 0.0, -2_400.0),
    Meters3::new(2_400.0, 300.0, -2_400.0),
    Meters3::new(2_400.0, 0.0, 0.0),
    Meters3::new(0.0, -300.0, 0.0),
];

#[derive(Resource, Default)]
struct Wing {
    /// Orders given, and those the game refused.
    given: u32,
    refused: u32,
    /// Held escorts found at rest, of so many looked at.
    at_rest: u32,
    held: u32,
    /// Following escorts found under way with the leader, of so many.
    along: u32,
    following: u32,
    /// Hits on foes by the rounds of each escort.
    hits: [u32; WING.len()],
    ships: [Option<Entity>; WING.len()],
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Wing>();
            app.init_resource::<kit::Odometer>();
            app.add_observer(count_the_hit);
            kit::keep_the_fire_log(app);
        })
        .hold("the wing forms up", 8.0)
        .act("follow the leader", 80.0, |world, beat| {
            lead(world, beat);
            for ship in WING {
                if let Some(hull) = kit::hull_named(world, ship) {
                    kit::log_the_way(world, hull, ship);
                }
            }
        })
        .enter(|world| {
            enlist(world);
            for ship in WING {
                order(world, ship, FleetOrderType::Follow);
            }
        })
        .check("both escorts flew the whole way", |world| {
            let flown = WING.map(|ship| world.resource::<kit::Odometer>().flown(ship));
            let gaps = gaps(world);
            let read = format!("flown {flown:.0?} m, now {gaps:.0?} m from the leader");
            let ok =
                flown.iter().all(|flown| *flown > 4_000.0) && gaps.iter().all(|gap| *gap < 2_000.0);
            kit::claim(ok, read)
        })
        .act("one holds, one follows", 5.0 * SHIFT, |world, beat| {
            lead(world, beat);
            take_turns(world, beat);
            if kit::moment(beat, SHIFT, SHIFT - 0.5) {
                look_at_the_wing(world, beat.count(SHIFT) as usize % 2);
            }
        })
        .enter(new_act)
        .check("a held escort rests and the other flies on", |world| {
            let wing = world.resource::<Wing>();
            let read = format!(
                "{} of {} held at rest, {} of {} under way",
                wing.at_rest, wing.held, wing.along, wing.following
            );
            let ok =
                wing.held == 5 && wing.at_rest == wing.held && wing.along + 1 >= wing.following;
            kit::claim(ok, read)
        })
        .act("orders in a fight", 5.0 * SHIFT, |world, beat| {
            lead(world, beat);
            take_turns(world, beat);
            if beat.every(3.0) {
                kit::refill_the_fight(world, "foe_", FOES, foe);
                kit::reload_the_fight(world, "wing_");
            }
            if beat.every(0.5) {
                let own = kit::hulls_named(world, "wing_");
                for hull in own.into_iter().chain(the_player(world)) {
                    kit::heal(world, hull);
                }
            }
            if beat.every(SHIFT) {
                let hits = world.resource::<Wing>().hits;
                let felled = world.resource::<kit::FireLog>().hulls_felled.len();
                let state = WING.map(|ship| {
                    kit::hull_named(world, ship).map_or_else(
                        || "gone".into(),
                        |hull| kit::fighting_state(world, hull, "foe_"),
                    )
                });
                mark(
                    world,
                    format!("hits by escort {hits:?}, {felled} hulls felled; {state:?}"),
                );
            }
        })
        .enter(|world| {
            new_act(world);
            // The wing and its leader have to last, or there is nobody to order.
            let own = kit::hulls_named(world, "wing_");
            for hull in own.into_iter().chain(the_player(world)) {
                kit::toughen(world, hull, TOUGH);
            }
        })
        .check("both escorts fought", |world| {
            let wing = world.resource::<Wing>();
            let felled = world.resource::<kit::FireLog>().hulls_felled.len();
            let read = format!(
                "hits by escort {:?}, {felled} hulls felled, {} orders",
                wing.hits, wing.given
            );
            let ok = wing.hits.iter().all(|hits| *hits >= 20) && felled >= 2;
            kit::claim(ok && wing.refused == 0, read)
        })
        .act("a script has the helm", 5.0 * SCRIPT, script)
        .enter(|world| {
            new_act(world);
            for foe in kit::hulls_named(world, "foe_") {
                world.despawn(foe);
            }
            kit::trim_the_wrecks(world, 0);
        })
        .check("no order goes past a script", |world| {
            let wing = world.resource::<Wing>();
            let read = format!("{} given, {} refused", wing.given, wing.refused);
            // Two to a helm that is taken, one to a stranger, two that pass.
            kit::claim(wing.given == 25 && wing.refused == 15, read)
        })
        .act("round a leader at rest", 40.0, |world, beat| {
            if beat.every(10.0) {
                let gaps = gaps(world);
                mark(world, format!("{gaps:.0?} m from the leader"));
            }
            // The orders come again and again, and change nothing.
            if beat.every(1.0) {
                for ship in WING {
                    order(world, ship, FleetOrderType::Follow);
                }
            }
        })
        .enter(|world| {
            new_act(world);
            if let Err(why) = run_player_stop(world) {
                mark(world, format!("no stop: {why}"));
            }
        })
        .check("the wing stands by the leader", |world| {
            let gaps = gaps(world);
            let speeds = WING.map(|ship| speed_of(world, ship));
            let refused = world.resource::<Wing>().refused;
            let read = format!("{gaps:.0?} m off at {speeds:.1?} m/s, {refused} orders refused");
            let near = gaps.iter().all(|gap| (100.0..=900.0).contains(gap));
            let still = speeds.iter().all(|speed| *speed < 25.0);
            kit::claim(near && still && refused == 0, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![kit::player_ship(
        "player",
        "base/interceptor",
        Meters3::ZERO,
    )];
    for (i, ship) in WING.iter().enumerate() {
        let side = if i == 0 { 1.0 } else { -1.0 };
        let mut hull = kit::ai_ship(
            ship,
            "base/interceptor",
            Allegiance::Player,
            Meters3::new(side * 320.0, 0.0, 100.0),
        );
        // The leash the game gives an escort.
        if let ScenarioObjectKind::Spaceship(config) = &mut hull.kind {
            config.controller = SpaceshipController::AI(AIControllerConfig {
                leash: Some(ESCORT_LEASH),
                ..default()
            });
        }
        objects.push(hull);
    }
    kit::void_scene(world, NAME, objects)
}

fn foe(_: &World, id: &str, slot: u32) -> ScenarioObjectConfig {
    let turn = kit::dice(slot, id.len() as u32);
    let way = Quat::from_rotation_y(turn * std::f32::consts::TAU) * Vec3::NEG_Z;
    // Round the middle of the leader's square.
    let at = Meters3::new(1_200.0, 200.0, -1_200.0) + Meters3(way * 900.0);
    kit::ai_ship(id, "base/raider", Allegiance::Enemy, at)
}

/// Both ships join the fleet of the player, one on each side, as a hire puts
/// them there.
fn enlist(world: &mut World) {
    let leader = the_player(world).expect("drill: the player leads the wing");
    for (i, ship) in WING.iter().enumerate() {
        let Some(hull) = kit::hull_named(world, ship) else {
            continue;
        };
        world.entity_mut(hull).insert((
            PlayerFleetMarker,
            OwnedShipMarker,
            AIFollow {
                leader,
                side: FLEET_SIDES[i],
            },
        ));
        world.resource_mut::<Wing>().ships[i] = Some(hull);
    }
}

fn new_act(world: &mut World) {
    let ships = world.resource::<Wing>().ships;
    world.insert_resource(Wing { ships, ..default() });
    world.insert_resource(kit::FireLog::default());
}

fn order(world: &mut World, ship: &str, order: FleetOrderType) {
    let ruling = match kit::hull_named(world, ship) {
        Some(ship) => run_fleet_order(world, FleetOrderCommand { ship, order }),
        None => Err("the ship is gone"),
    };
    let mut wing = world.resource_mut::<Wing>();
    wing.given += 1;
    if ruling.is_err() {
        wing.refused += 1;
    }
}

/// The player flies round the square on the GOTO its chart sets.
fn lead(world: &mut World, beat: Beat) {
    if !beat.every(LEG) {
        return;
    }
    let corner = CORNERS[beat.count(LEG) as usize % CORNERS.len()];
    if let Some(player) = the_player(world) {
        world
            .entity_mut(player)
            .insert(Autopilot::engage(AutopilotAction::GotoPos {
                position: corner.to_engine(),
            }));
    }
}

/// Each shift the escorts change over: one holds and the other follows.
fn take_turns(world: &mut World, beat: Beat) {
    if beat.every(SHIFT) {
        let holds = beat.count(SHIFT) as usize % 2;
        order(world, WING[holds], FleetOrderType::Hold);
        order(world, WING[1 - holds], FleetOrderType::Follow);
    }
}

/// At the end of a shift: is the held one at rest, and is the other one under
/// way or beside the leader?
fn look_at_the_wing(world: &mut World, holds: usize) {
    let speeds = WING.map(|ship| speed_of(world, ship));
    let gaps = gaps(world);
    let follows = 1 - holds;
    let mut wing = world.resource_mut::<Wing>();
    wing.held += 1;
    wing.at_rest += u32::from(speeds[holds] < 5.0);
    wing.following += 1;
    wing.along += u32::from(speeds[follows] > 15.0 || gaps[follows] < 900.0);
    mark(
        world,
        format!(
            "held {:.1} m/s, following {:.0} m/s at {:.0} m",
            speeds[holds], speeds[follows], gaps[follows]
        ),
    );
}

/// A scenario order takes both helms, the player's orders come to nothing,
/// and once the script lets go they pass again.
fn script(world: &mut World, beat: Beat) {
    let n = beat.count(SCRIPT);
    if beat.every(SCRIPT) {
        for (i, ship) in WING.iter().enumerate() {
            let Some(hull) = kit::hull_named(world, ship) else {
                continue;
            };
            let side = if (n as usize + i).is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            let to = Meters3::new(side * 900.0, 150.0 * i as f32, 600.0);
            kit::helm(
                world,
                hull,
                &format!("script_{n}_{i}"),
                ShipOrderDirective::Move {
                    position: to.to_engine(),
                    arrival_standoff: None,
                },
            );
        }
    }
    if kit::moment(beat, SCRIPT, 3.0) {
        order(world, WING[0], FleetOrderType::Hold);
        order(world, WING[1], FleetOrderType::Follow);
        // The player's own ship is no escort.
        order(world, "player", FleetOrderType::Hold);
    }
    if kit::moment(beat, SCRIPT, 5.0) {
        for ship in WING {
            if let Some(hull) = kit::hull_named(world, ship) {
                cancel_ship_order(world, hull);
            }
            order(world, ship, FleetOrderType::Hold);
        }
        let wing = world.resource::<Wing>();
        let read = format!("{} given, {} refused", wing.given, wing.refused);
        mark(world, read);
    }
    // Off again, or the next script would meet a Hold of the fleet.
    if kit::moment(beat, SCRIPT, 7.0) {
        for ship in WING {
            if let Some(hull) = kit::hull_named(world, ship) {
                cancel_ship_order(world, hull);
            }
        }
    }
}

fn speed_of(world: &mut World, id: &str) -> f32 {
    kit::hull_named(world, id).map_or(f32::INFINITY, |hull| kit::velocity_of(world, hull).length())
}

/// How far each escort is from the leader, meters.
fn gaps(world: &mut World) -> [f32; WING.len()] {
    let leader = the_player(world);
    WING.map(|ship| match (leader, kit::hull_named(world, ship)) {
        (Some(leader), Some(hull)) => kit::gap_between(world, leader, hull),
        _ => f32::INFINITY,
    })
}

fn count_the_hit(hit: On<SurfaceImpact>, owners: Query<&ProjectileOwner>, mut wing: ResMut<Wing>) {
    let owner = hit.source.and_then(|round| owners.get(round).ok());
    let escort = owner.and_then(|owner| wing.ships.iter().position(|ship| *ship == Some(owner.0)));
    if let Some(escort) = escort {
        wing.hits[escort] += 1;
    }
}
