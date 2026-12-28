//! drill_long_snake: a hundred sections bolted on one after another.
//!
//! The player's patrol ship stands docked at its station and grows a tail of
//! hull blocks through the Hull pane's own add, one section on the end of the
//! last, with a drive, a gun or a flight computer every few links. What stands
//! in the end is a hull near a kilometer long. Then it leaves the station and
//! flies: it burns, turns, rolls, brakes and shoots. The drill is after an add
//! that loses count, a chain that is two bodies, and a hull too long to fly.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::prelude::*;

/// The start role of the world.
const ROLE: &str = "base/military";
/// The block the tail starts from: it stands in the middle of the start hull
/// with nothing below it.
const ROOT: &str = "plate_4";
/// Sections the drill adds.
const GOAL: u32 = 100;
/// Seconds from one add to the next.
const STEP: f32 = 0.8;
/// The ways the tail grows, best first. The docking ports look along X, so the
/// tail never does.
const WAYS: [&str; 3] = ["negative_y", "negative_z", "positive_z"];
/// The parts a snake is made of, and what the hold keeps of them.
const PARTS: [&str; 5] = [
    "base/Frame",
    "base/Panel",
    "base/Nozzle",
    "base/Circuit",
    "base/Mechanism",
];
const LOT: u32 = 4;

/// The snake as it grows.
#[derive(Resource)]
struct Snake {
    /// The section the next link goes on.
    tail: String,
    links: u32,
    added: u32,
    refused: u32,
    /// Sections before the first add.
    start: usize,
    /// Meters per second at the end of the burn.
    burnt: f32,
    /// Radians the nose and the wings have swept.
    turned: f32,
    rolled: f32,
    last: Option<Quat>,
}

impl Default for Snake {
    fn default() -> Self {
        Self {
            tail: ROOT.to_string(),
            links: 0,
            added: 0,
            refused: 0,
            start: 0,
            burnt: 0.0,
            turned: 0.0,
            rolled: 0.0,
            last: None,
        }
    }
}

fn main() -> AppExit {
    Drill::new(
        "drill_long_snake",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Snake>();
        kit::keep_the_fire_log(app);
    })
    .hold("docked, whole", 15.0)
    .act("a hundred sections go on", 130.0, |world, beat| {
        if beat.frame == 1 {
            open_the_yard(world);
        }
        if beat.every(STEP) {
            grow(world);
        }
        if beat.every(20.0) {
            let snake = world.resource::<Snake>();
            let read = format!("{} added, {} refused", snake.added, snake.refused);
            mark(world, read);
        }
    })
    .check("a hundred sections went on", |world| {
        let live = kit::section_ids(world).len();
        let snake = world.resource::<Snake>();
        let read = format!(
            "{} at the start, {} added, {live} now, {} adds refused",
            snake.start, snake.added, snake.refused
        );
        kit::claim(
            snake.added >= GOAL && live == snake.start + snake.added as usize,
            read,
        )
    })
    .check("the snake is one body", one_body)
    .check("the snake is long", |world| {
        let long = length(world);
        let read = format!("{long:.0} m from end to end");
        // Ten meters a link; the drives, guns and computers take a fifth.
        kit::claim(long > 600.0, read)
    })
    .act("the snake burns", 45.0, |world, beat| {
        fly(world);
        kit::drive(world, "main_drive", beat.t < 42.0);
    })
    .enter(kit::go_to_open_space)
    .check("the drives push it", |world| {
        let speed = speed(world);
        world.resource_mut::<Snake>().burnt = speed;
        let flown = world.resource::<kit::Odometer>().flown("snake");
        let read = format!("{speed:.0} m/s after {flown:.0} m");
        kit::claim(speed > 20.0 && flown > 200.0, read)
    })
    .act("the snake turns", 45.0, |world, beat| {
        fly(world);
        // A quarter turn each way round, one after the other.
        let yaw = [0.0, 1.5, 0.0, -1.5][(beat.count(11.0) % 4) as usize];
        set_look_rotation(world, Quat::from_rotation_y(yaw));
        kit::drive(world, "main_drive", beat.t % 11.0 > 8.0);
    })
    .check("the snake turned", |world| {
        let turned = world.resource::<Snake>().turned.to_degrees();
        kit::claim(turned > 90.0, format!("the nose swept {turned:.0} degrees"))
    })
    .act("the snake rolls", 35.0, |world, beat| {
        if beat.frame == 1 {
            kit::release(world, "main_drive");
        }
        fly(world);
        kit::drive(world, "roll_left", beat.t < 16.0);
        kit::drive(world, "roll_right", beat.t >= 18.0);
    })
    .check("the snake rolled", |world| {
        let rolled = world.resource::<Snake>().rolled.to_degrees();
        kit::claim(rolled > 45.0, format!("it rolled {rolled:.0} degrees"))
    })
    .act("the snake brakes", 50.0, |world, beat| {
        if beat.frame == 1 {
            kit::release(world, "roll_right");
        }
        fly(world);
        kit::drive(world, "autopilot_stop", beat.t % 10.0 < 0.1);
    })
    .check("the snake slowed down", |world| {
        let now = speed(world);
        let before = world.resource::<Snake>().burnt;
        let read = format!("{now:.0} m/s, {before:.0} m/s after the burn");
        kit::claim(now < before * 0.5, read)
    })
    .act("the snake shoots", 40.0, |world, beat| {
        fly(world);
        kit::shoot(world, beat.t % 4.0 < 3.0);
    })
    .check("the snake shot", |world| {
        let rounds = world.resource::<kit::FireLog>().rounds;
        kit::claim(rounds > 100, format!("{rounds} rounds left its guns"))
    })
    .hold("the snake rests", 20.0)
    .enter(kit::hold_fire)
    .check("the snake held together", one_body)
    .run()
}

/// Learn the parts, fill the purse, and count the hull as it stands.
fn open_the_yard(world: &mut World) {
    kit::sh(world, "cheats enable");
    kit::sh(world, "research unlock base/pdc_ammo");
    kit::sh(world, "credits @player set 1000000");
    let start = kit::section_ids(world).len();
    world.resource_mut::<Snake>().start = start;
}

/// Add the next section: a link on the tail, and every few links a drive or a
/// gun on the side of it.
fn grow(world: &mut World) {
    kit::stock(world, &PARTS, LOT);
    let (tail, links, added) = {
        let snake = world.resource::<Snake>();
        (snake.tail.clone(), snake.links, snake.added)
    };
    if added >= GOAL {
        return;
    }
    let part = if links % 25 == 24 {
        "base/basic_controller_section"
    } else {
        "base/light_hull_section"
    };
    let mut refusals = Vec::new();
    let mut link = None;
    for way in WAYS {
        match kit::mount_part(world, &tail, way, part) {
            Ok(id) => {
                link = Some(id);
                break;
            }
            Err(why) => refusals.push(format!("{way}: {why}")),
        }
    }
    let Some(link) = link else {
        world.resource_mut::<Snake>().refused += 1;
        mark(world, format!("no link on '{tail}': {refusals:?}"));
        return;
    };
    // The drive pushes the hull forward, so its flame leaves over the stern.
    let side = if links % 8 == 7 {
        Some(("positive_z", "base/basic_thruster_section"))
    } else if links % 16 == 3 {
        Some(("negative_z", "base/pdc_kinetic_turret_section"))
    } else {
        None
    };
    let mut gained = 1;
    if let Some((socket, part)) = side.filter(|_| added + 1 < GOAL) {
        match kit::mount_part(world, &link, socket, part) {
            Ok(_) => gained += 1,
            Err(why) => {
                world.resource_mut::<Snake>().refused += 1;
                mark(world, format!("no '{part}' on '{link}': {why}"));
            }
        }
    }
    let mut snake = world.resource_mut::<Snake>();
    snake.tail = link;
    snake.links += 1;
    snake.added += gained;
}

/// Read the way, the turn and the roll of this frame.
fn fly(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    kit::log_the_way(world, player, "snake");
    let Some(now) = world.get::<Transform>(player).map(|t| t.rotation) else {
        return;
    };
    let mut snake = world.resource_mut::<Snake>();
    if let Some(last) = snake.last {
        let (nose, roll) = kit::swept(last, now);
        snake.turned += nose;
        snake.rolled += roll;
    }
    snake.last = Some(now);
}

fn speed(world: &World) -> f32 {
    the_player(world).map_or(0.0, |player| kit::velocity_of(world, player).length())
}

/// Every live section hangs together with every other one.
fn one_body(world: &mut World) -> Result<String, String> {
    let Some(player) = the_player(world) else {
        return Err("the player is gone".to_string());
    };
    let (sections, joined) = kit::joined_sections(world, player);
    let wrecks = kit::count::<With<ShipWreckFragmentMarker>>(world);
    let read = format!("{joined} of {sections} sections hang together, {wrecks} pieces off");
    kit::claim(sections > GOAL as usize && joined == sections, read)
}

/// The longest side of the hull, in meters.
fn length(world: &mut World) -> f32 {
    let Some(player) = the_player(world) else {
        return 0.0;
    };
    let places: Vec<Vec3> = live_ship_sections(world, player)
        .into_iter()
        .filter_map(|section| world.get::<Transform>(section).map(|t| t.translation))
        .collect();
    let least = places.iter().copied().reduce(Vec3::min);
    let most = places.iter().copied().reduce(Vec3::max);
    match (least, most) {
        (Some(least), Some(most)) => Meters::from_engine((most - least).max_element()).get(),
        _ => 0.0,
    }
}
