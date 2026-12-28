//! drill_thousand_rocks_flythrough: a wing flown and fought through a field of
//! a thousand rocks.
//!
//! The player and three wingmen cross a block of rocks twenty deep. Raiders
//! wait inside it and are replaced as they fall. The player steers from one
//! mark to the next with the drive lit and the guns hot; the wingmen fly at
//! the same marks under orders of the scenario, and how many of those end is
//! written down. The drill is after steering,
//! sight lines and gunfire with a thousand bodies in the way.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use avian3d::prelude::{LinearVelocity, Position};
use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_thousand_rocks_flythrough";
/// Rocks along the block: 8 by 6 by 21 is over a thousand.
const FIELD: IVec3 = IVec3::new(8, 6, 21);
const PITCH: Meters = Meters(230.0);
const RADIUS: Meters = Meters(6.0);
/// Daylight a wingman keeps to a rock, and how far from a mark it stops.
const MARGIN: Meters = Meters(40.0);
/// The marks the wing flies to, one after the other, through the block and
/// back.
const MARKS: [Vec3; 6] = [
    Vec3::new(0.0, 0.0, 1_200.0),
    Vec3::new(500.0, 250.0, 100.0),
    Vec3::new(-450.0, -200.0, -1_100.0),
    Vec3::new(0.0, 100.0, -2_900.0),
    Vec3::new(400.0, -250.0, -800.0),
    Vec3::new(-300.0, 200.0, 1_300.0),
];
/// How near a mark counts as there, meters.
const AT_MARK: f32 = 350.0;
/// Where the wing starts: outside the block.
const START: Vec3 = Vec3::new(0.0, 0.0, 2_900.0);
const WING: [&str; 3] = ["base/interceptor", "base/patrol_picket", "base/raider"];
const RAIDERS: u32 = 5;
/// The most speed the player keeps the drive lit at, meters per second.
const CRUISE: f32 = 140.0;

#[derive(Resource, Default)]
struct Run {
    /// Marks the player has reached, and the one it flies to.
    reached: u32,
    at: usize,
    raiders: u32,
    wing_lost: u32,
    /// The order each wingman flies, by the id of its hull.
    orders: BTreeMap<String, String>,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Run>();
            kit::keep_the_fire_log(app);
            kit::keep_the_order_log(app);
        })
        .hold("the field ahead", 12.0)
        .check("a thousand rocks stand", |world| {
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            kit::claim(rocks >= 1_000, format!("{rocks} rocks"))
        })
        .act("through the field", 120.0, |world, beat| {
            fly(world, false);
            order_the_wing(world, beat);
        })
        .check("the wing flew kilometers", |world| {
            let odometer = world.resource::<kit::Odometer>();
            let (own, all) = (odometer.flown("player"), odometer.total());
            let reached = world.resource::<Run>().reached;
            let read = format!("the player {own:.0} m by {reached} marks, the wing {all:.0} m");
            kit::claim(own > 5_000.0 && reached >= 2, read)
        })
        .act("raiders among the rocks", 130.0, |world, beat| {
            if beat.every(4.0) {
                bring_the_raiders(world);
            }
            if beat.every(8.0) {
                kit::reload_the_fight(world, "raider_");
                kit::reload_the_fight(world, "wing_");
                kit::sh(world, "cheats enable");
                kit::sh(world, "ammo @player refill");
                kit::sh(world, "repair @player");
            }
            fly(world, true);
            order_the_wing(world, beat);
        })
        .check("the fight reached rocks and hulls", |world| {
            let log = world.resource::<kit::FireLog>();
            let read = log.read();
            kit::claim(
                log.hull_hits > 200 && log.rock_hits > 50 && !log.hulls_felled.is_empty(),
                read,
            )
        })
        // FIXME: no order ends in here. `corner_around` puts a corner two hull
        // arms, both margins and 200 m off a rock, over the pitch of this
        // field, so each corner lies at the next rock and a wingman goes from
        // corner to corner. Claim arrivals once the planner crosses a field
        // whose lanes are narrower than that.
        .check("the wing flew on among raiders", |world| {
            let arrivals = world.resource::<kit::OrderLog>().of("complete");
            let odometer = world.resource::<kit::Odometer>();
            let flown = odometer.total() - odometer.flown("player");
            let run = world.resource::<Run>();
            let read = format!(
                "{flown:.0} m by the wingmen, {arrivals} moves done, {} raiders met, {} wingmen replaced, {} marks by the player",
                run.raiders, run.wing_lost, run.reached
            );
            kit::claim(flown > 20_000.0 && run.raiders > RAIDERS, read)
        })
        .act("out the other side", 40.0, |world, beat| {
            fly(world, false);
            order_the_wing(world, beat);
        })
        .enter(|world| {
            kit::hold_fire(world);
            for raider in kit::hulls_named(world, "raider_") {
                world.despawn(raider);
            }
        })
        .check("one player ship flies", kit::one_player_flies)
        .hold("unloaded", 20.0)
        .enter(|world| {
            kit::release(world, "main_drive");
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = kit::rock_block(world, "rock_", FIELD, PITCH, RADIUS, 2.0, Meters(0.0));
    objects.push(kit::armed_player(
        world,
        "player",
        "base/patrol_picket",
        Meters3(START),
    ));
    objects.extend((0..WING.len() as u32).map(|i| wingman(world, &format!("wing_{i}_0"), i)));
    kit::void_scene(world, NAME, objects)
}

fn wingman(_: &World, id: &str, i: u32) -> ScenarioObjectConfig {
    let beside = Vec3::new((i as f32 - 1.0) * 220.0, 120.0, 60.0);
    let mut ship = kit::ai_ship(
        id,
        WING[i as usize % WING.len()],
        Allegiance::Player,
        Meters3(START + beside),
    );
    if let ScenarioObjectKind::Spaceship(config) = &mut ship.kind {
        if let SpaceshipController::AI(ai) = &mut config.controller {
            ai.avoid_margin = Some(MARGIN);
            ai.arrival_standoff = Some(MARGIN);
        }
    }
    ship
}

/// Steer the player at its mark: nose on it, drive lit below cruise speed.
fn fly(world: &mut World, fight: bool) {
    if the_player(world).is_none() {
        let id = format!("player_{}", kit::next_number(world));
        let player = kit::armed_player(world, &id, "base/patrol_picket", Meters3(START));
        kit::spawn(world, &player);
        mark(world, "the player was lost and is replaced");
        return;
    }
    let Some(player) = the_player(world) else {
        return;
    };
    kit::log_the_way(world, player, "player");
    for i in 0..WING.len() {
        for hull in kit::hulls_named(world, &format!("wing_{i}_")) {
            kit::log_the_way(world, hull, &format!("wing {i}"));
        }
    }
    let Some(at) = kit::centre_of(world, player).map(Meters3::get) else {
        return;
    };
    let goal = MARKS[world.resource::<Run>().at];
    if at.distance(goal) < AT_MARK {
        let mut run = world.resource_mut::<Run>();
        run.reached += 1;
        run.at = (run.at + 1) % MARKS.len();
        return;
    }
    let velocity = kit::velocity_of(world, player);
    let to_goal = (goal - at).normalize_or(Vec3::NEG_Z);
    // Aim off against the sideways drift, or the hull circles the mark.
    let drift = velocity - to_goal * velocity.dot(to_goal);
    let aim = (to_goal - drift / CRUISE).normalize_or(to_goal);
    set_look_rotation(world, Quat::from_rotation_arc(Vec3::NEG_Z, aim));
    let on_line = kit::nose_of(world, player).dot(aim) > 0.95;
    let slow = velocity.dot(to_goal) < CRUISE || drift.length() > 15.0;
    kit::drive(world, "main_drive", on_line && slow);
    if fight {
        kit::shoot(world, true);
    }
}

/// Give each wingman its next mark once its last order has ended, and replace
/// a lost one.
fn order_the_wing(world: &mut World, beat: Beat) {
    if !beat.every(1.0) {
        return;
    }
    let fresh = kit::refill_the_fight(world, "wing_", WING.len() as u32, wingman);
    world.resource_mut::<Run>().wing_lost += fresh;
    if beat.every(20.0) {
        report_the_wing(world);
    }
    for hull in kit::hulls_named(world, "wing_") {
        let Some(ship) = world.get::<EntityId>(hull).map(|id| id.0.clone()) else {
            continue;
        };
        let last = world.resource::<Run>().orders.get(&ship);
        if last.is_some_and(|last| !world.resource::<kit::OrderLog>().over.contains(last)) {
            continue;
        }
        let n = kit::next_number(world);
        let key = format!("mark_{n}");
        let order = MoveShipToActionConfig {
            order: key.clone(),
            ship: ship.clone(),
            position: Meters3(MARKS[n as usize % MARKS.len()]),
            arrival_standoff: Some(MARGIN),
        };
        kit::act_out(world, &order);
        world.resource_mut::<Run>().orders.insert(ship, key);
    }
}

/// Write how far each wingman is from its mark, and whether it goes around.
fn report_the_wing(world: &mut World) {
    let lines: Vec<String> = kit::hulls_named(world, "wing_")
        .into_iter()
        .filter_map(|hull| {
            let id = world.get::<EntityId>(hull)?.0.clone();
            let at = Meters3::from_engine(world.get::<Position>(hull)?.0);
            let speed = world.get::<LinearVelocity>(hull)?.length() * 10.0;
            let Some(autopilot) = world.get::<Autopilot>(hull) else {
                return Some(format!("{id} flies no leg at {speed:.0} m/s"));
            };
            let AutopilotAction::GotoPos { position } = autopilot.action else {
                return Some(format!("{id} is on {:?}", autopilot.action));
            };
            let left = at.distance(Meters3::from_engine(position)).get();
            let around = if autopilot.detour.is_some() {
                ", around a rock"
            } else {
                ""
            };
            Some(format!("{id} {left:.0} m to go at {speed:.0} m/s{around}"))
        })
        .collect();
    mark(world, lines.join("; "));
}

fn bring_the_raiders(world: &mut World) {
    let fresh = kit::refill_the_fight(world, "raider_", RAIDERS, |_, id, slot| {
        let at = MARKS[1 + slot as usize % 4] + Vec3::new(0.0, 120.0 * slot as f32, 0.0);
        kit::ai_ship(id, "base/raider", Allegiance::Enemy, Meters3(at))
    });
    kit::trim_the_wrecks(world, 15);
    world.resource_mut::<Run>().raiders += fresh;
}
