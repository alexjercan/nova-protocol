//! drill_long_haul: a saved New Game flown across forty sector faces.
//!
//! The player's own session, stretched: docked at the start, docked with a
//! station locked (the target inset's second camera), open space, then a
//! sector crossing every six seconds with the world saving at each one, and an
//! ambush at the far end of it. What it is after is GROWTH: the save copies
//! every sector ever visited, so crossing forty should cost what crossing one
//! does and this drill shows whether it does.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{
    encounter_range::{open_space, park_player, the_player},
    kit, Boot, Drill,
};
use nova_protocol::prelude::*;
use nova_world::prelude::{CurrentSector, SectorRoot};

/// The cells one window holds: a 5 by 5 by 5 cube.
const WINDOW_CELLS: usize = 125;
/// Sector faces the haul flies through.
const CROSSINGS: u32 = 40;
/// Seconds between two crossings: one window's cells stream in one a frame,
/// so the haul arrives before the last window has settled about half the time.
const CROSSING_PERIOD: f32 = 6.0;

/// Where the haul began, and how many times the player's sector has changed.
#[derive(Resource, Default)]
struct Haul {
    last: Option<SectorCoord>,
    crossed: u32,
}

fn main() -> AppExit {
    Drill::new("drill_long_haul", Boot::saved_world())
        .setup(|app| {
            app.init_resource::<Haul>();
            app.add_systems(Update, count_the_crossings);
        })
        .hold("docked", 15.0)
        .act("docked with a station locked", 15.0, |world, _| {
            lock_the_nearest_station(world);
        })
        .act("undock", 5.0, |world, beat| {
            if beat.frame == 1 {
                clear_the_lock(world);
                kit::undock(world);
            }
        })
        .hold("open space", 15.0)
        .enter(|world| {
            let (at, heading) = open_space(world).expect("drill: open space near the start");
            park_player(world, at, heading, MetersPerSecond(0.0));
        })
        .act(
            "cross forty sectors",
            CROSSINGS as f32 * CROSSING_PERIOD,
            |world, beat| {
                if beat.every(CROSSING_PERIOD) {
                    kit::aim_at_the_next_sector(world, Meters(300.0), MetersPerSecond(400.0));
                }
            },
        )
        .check("every crossing was flown", |world| {
            let crossed = world.resource::<Haul>().crossed;
            let read = format!("{crossed} sector changes for {CROSSINGS} approaches");
            if crossed >= CROSSINGS {
                Ok(read)
            } else {
                Err(read)
            }
        })
        .hold("settle in the far sector", 10.0)
        .enter(|world| {
            let at = kit::player_at(world).expect("drill: the player flies");
            park_player(world, at, Vec3::X, MetersPerSecond(0.0));
        })
        .check("one window of sectors stands", |world| {
            let live = kit::count::<With<SectorRoot>>(world);
            let read = format!("{live} live sectors, a window is {WINDOW_CELLS}");
            if live == WINDOW_CELLS {
                Ok(read)
            } else {
                Err(read)
            }
        })
        .act("ambush at the far end", 40.0, |world, beat| {
            if beat.frame == 1 {
                world
                    .resource_mut::<Messages<EncounterFireCommand>>()
                    .write(EncounterFireCommand {
                        design: "base/ambush".into(),
                    });
            }
            if beat.every(8.0) {
                kit::close_on_the_encounter(world, Meters(1_500.0));
            }
            kit::shoot(world, true);
        })
        .run()
}

fn count_the_crossings(sector: Option<Res<CurrentSector>>, mut haul: ResMut<Haul>) {
    let Some(sector) = sector else {
        return;
    };
    if haul.last.is_some_and(|last| last != sector.0) {
        haul.crossed += 1;
    }
    haul.last = Some(sector.0);
}

fn lock_the_nearest_station(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    let own = world
        .get::<GlobalTransform>(player)
        .map_or(Vec3::ZERO, |at| at.translation());
    let nearest = world
        .query_filtered::<(Entity, &GlobalTransform), With<StationMarker>>()
        .iter(world)
        .map(|(station, at)| (station, at.translation().distance_squared(own)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(station, _)| station);
    if let Some(mut lock) = world.get_mut::<TravelLock>(player) {
        lock.set_if_neq(TravelLock(nearest));
    }
}

fn clear_the_lock(world: &mut World) {
    if let Some(player) = the_player(world) {
        if let Some(mut lock) = world.get_mut::<TravelLock>(player) {
            lock.0 = None;
        }
    }
}
