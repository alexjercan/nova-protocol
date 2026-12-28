//! drill_encounter_carousel: the four encounters back to back, abandoned
//! halfway and fired again.
//!
//! An encounter designs its hulls, places them in empty space and watches
//! them until it is settled or left behind. The drill fires one after the
//! other, fires on top of a live one, and jumps away while the hulls are still
//! coming up. What it is after is the spike of a hull that is generated in one
//! frame, wrecks and pilots that nobody owns after the player has gone, and a
//! director that thinks an encounter is live for ever.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{
    encounter_range::{park_player, the_player},
    kit, mark, Boot, Drill, DRILL_SEED,
};
use nova_protocol::prelude::*;
use nova_world::prelude::WorldConfig;

/// The start role of the world.
const ROLE: &str = "base/military";
/// The four encounters the base content ships.
const ENCOUNTERS: [&str; 4] = [
    "base/distress_call",
    "base/supply_call",
    "base/ambush",
    "base/derelict_find",
];

/// Encounters that came up, told apart by the clock reading they fired at.
#[derive(Resource, Default)]
struct Seen {
    live: Option<String>,
    count: u32,
}

fn main() -> AppExit {
    Drill::new(
        "drill_encounter_carousel",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Seen>();
        app.add_systems(Update, count_the_encounters);
    })
    .hold("docked", 20.0)
    .hold("open space", 10.0)
    .enter(|world| {
        kit::sh(world, "cheats enable");
        kit::go_to_open_space(world);
    })
    .act("each one, met", 88.0, |world, beat| {
        // 22 s each: fire, close in after 6 s, leave for clear space at 20 s.
        let n = beat.count(22.0) as usize;
        if beat.every(22.0) {
            kit::fire_encounter(world, ENCOUNTERS[n % ENCOUNTERS.len()]);
        }
        if beat.every(2.0) && (6.0..20.0).contains(&(beat.t % 22.0)) {
            kit::close_on_the_encounter(world, Meters(1_200.0));
        }
        if beat.every(1.0) && beat.t % 22.0 > 20.0 {
            jump_away(world, 3);
        }
        stay_alive(world, beat.every(2.0));
    })
    .act("each one, left halfway", 60.0, |world, beat| {
        let n = beat.count(5.0);
        if beat.every(5.0) {
            jump_away(world, 2);
            kit::fire_encounter(world, ENCOUNTERS[n as usize % ENCOUNTERS.len()]);
        }
    })
    .enter(|world| report(world, "after one of each"))
    .act("one on top of the other", 45.0, |world, beat| {
        if beat.every(0.5) {
            let n = beat.count(0.5);
            kit::fire_encounter(world, ENCOUNTERS[n as usize % ENCOUNTERS.len()]);
        }
        if beat.every(9.0) {
            jump_away(world, 1);
        }
        stay_alive(world, beat.every(2.0));
    })
    .enter(|world| report(world, "after the ones left halfway"))
    .act("ambush after ambush, fought", 50.0, |world, beat| {
        if beat.every(3.0) {
            kit::fire_encounter(world, "base/ambush");
            kit::close_on_the_encounter(world, Meters(800.0));
        }
        kit::shoot(world, beat.t % 2.0 < 1.5);
        stay_alive(world, beat.every(1.0));
    })
    .act("nobody calls", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::get_back_in_flight(world, ROLE, false);
        }
    })
    .enter(|world| {
        kit::hold_fire(world);
        report(world, "at the end");
        jump_away(world, 6);
    })
    .check("encounters came up", |world| {
        let seen = world.resource::<Seen>().count;
        let read = format!("{seen} encounters came up");
        kit::claim(seen >= 4, read)
    })
    .check("one window of sectors stands", kit::one_window_stands)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn count_the_encounters(encounters: Option<Res<Encounters>>, mut seen: ResMut<Seen>) {
    let live = encounters.and_then(|encounters| {
        encounters
            .live
            .as_ref()
            .map(|live| format!("{:?}", live.started_at))
    });
    if live == seen.live {
        return;
    }
    if live.is_some() {
        seen.count += 1;
    }
    seen.live = live;
}

fn report(world: &mut World, when: &str) {
    let seen = world.resource::<Seen>().count;
    mark(world, format!("{when}: {seen} encounters came up"));
}

/// Keep the hull whole and its magazines full, on the frames `now` says so.
fn stay_alive(world: &mut World, now: bool) {
    if now {
        kit::sh(world, "cheats enable");
        kit::sh(world, "repair @player");
        kit::sh(world, "ammo @player infinite on");
    }
}

/// Jump `cells` cells along +Z, out of the live window from 3 on.
fn jump_away(world: &mut World, cells: i32) {
    let edge = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()
        .map(|config| config.sector_edge);
    let (Some(edge), Some(at)) = (edge, kit::player_at(world)) else {
        return;
    };
    if the_player(world).is_some() {
        kit::undock(world);
        let to = Meters3(at.get() + Vec3::Z * cells as f32 * edge.get());
        park_player(world, to, Vec3::Z, MetersPerSecond(50.0));
    }
}
