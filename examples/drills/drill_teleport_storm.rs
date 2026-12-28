//! drill_teleport_storm: the player jumped to a new sector before the last one
//! has streamed in.
//!
//! A flown crossing moves the live window by one face, and the streamer has
//! seconds to fill it. A jump throws the whole window away: 125 cells leave
//! and 125 cells are wanted, while the jobs of the last jump still run. What
//! it is after is the cost of a cancelled window, stale generation jobs that
//! land late, and what the coordinates do very far from the origin.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{
    encounter_range::{park_player, the_player},
    kit, mark, Boot, Drill, DRILL_SEED,
};
use nova_protocol::prelude::*;
use nova_world::prelude::WorldConfig;

/// The start role the storm flies.
const ROLE: &str = "base/bounty_hunter";
/// Cells a near jump may move along one axis: the new window overlaps the old.
const NEAR_CELLS: i32 = 3;
/// Cells a far jump may move along one axis: no cell of the window is kept.
const FAR_CELLS: i32 = 200;
/// Cells to the rim: 128,000 km out, where an `f32` position still resolves
/// about one engine unit.
const RIM_CELLS: i32 = 4_000;
/// The two cells the shuttle act flips between.
const SHUTTLE: [SectorCoord; 2] = [SectorCoord::new(40, 0, 0), SectorCoord::new(-40, 7, 3)];
/// How far off a cell's centre a jump lands.
const LANDING: Meters = Meters(9_000.0);

fn main() -> AppExit {
    Drill::new(
        "drill_teleport_storm",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: ROLE,
            save: false,
        },
    )
    .hold("docked", 20.0)
    .hold("open space", 10.0)
    .enter(kit::go_to_open_space)
    .act("near jumps", 60.0, |world, beat| {
        if beat.every(2.0) {
            let n = beat.count(2.0);
            jump(world, dice_cell(n, 0, NEAR_CELLS), n);
        }
    })
    .act("far jumps", 60.0, |world, beat| {
        if beat.every(1.5) {
            let n = beat.count(1.5);
            jump(world, dice_cell(n, 10, FAR_CELLS), n);
        }
    })
    .act("near and far, one a second", 60.0, |world, beat| {
        if beat.every(1.0) {
            let n = beat.count(1.0);
            let reach = if n % 3 == 0 { FAR_CELLS } else { NEAR_CELLS };
            jump(world, dice_cell(n, 20, reach), n);
        }
    })
    .act("the rim of the world", 40.0, |world, beat| {
        if beat.every(4.0) {
            let n = beat.count(4.0);
            jump(world, dice_cell(n, 30, RIM_CELLS), n);
        }
    })
    .act("shuttle between two far cells", 30.0, |world, beat| {
        if beat.every(0.5) {
            let n = beat.count(0.5);
            jump(world, SHUTTLE[(n % 2) as usize], n);
        }
    })
    .act("settle at home", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::get_back_in_flight(world, ROLE, false);
        }
    })
    .enter(|world| {
        jump(world, SectorCoord::ORIGIN, 1);
        mark(world, "the storm is over");
    })
    .check("one window of sectors stands", kit::one_window_stands)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// A cell up to `reach` cells off the origin along each axis.
fn dice_cell(n: u32, lane: u32, reach: i32) -> SectorCoord {
    let along = |axis: u32| ((kit::dice(n, lane + axis) * 2.0 - 1.0) * reach as f32) as i32;
    SectorCoord::new(along(0), along(1), along(2))
}

/// Put the player near the centre of `cell`, flying.
fn jump(world: &mut World, cell: SectorCoord, n: u32) {
    let Some(edge) = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()
        .map(|config| config.sector_edge)
    else {
        return;
    };
    if the_player(world).is_none() {
        return;
    }
    let heading = kit::dice_direction(n);
    let at = Meters3(cell.centre(edge).get() + heading * LANDING.get());
    park_player(world, at, heading, MetersPerSecond(300.0));
}
