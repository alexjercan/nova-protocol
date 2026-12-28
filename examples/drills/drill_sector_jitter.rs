//! drill_sector_jitter: one sector face crossed back and forth, then a corner.
//!
//! The current sector is a plain floor of the position, so a hull that sits on
//! a face changes sector as often as it moves. Every change re-aims the live
//! window, freezes and thaws a slab of 25 cells, and asks the saved world for
//! a save. At a corner three faces meet and each step swaps 61 cells. What it
//! is after is thrash: work that is redone because it was thrown away one
//! frame ago, and a save queue that never gets its quiet moment.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{
    encounter_range::{park_player, the_player},
    kit, mark, Boot, Drill,
};
use nova_protocol::prelude::*;
use nova_world::prelude::{CurrentSector, WorldConfig};

/// The start role of the saved world.
const ROLE: &str = "base/bounty_hunter";
/// How far each side of the face a hop lands.
const STEP: Meters = Meters(60.0);
/// How fast the hull flies through the face in the flown act.
const PASS_SPEED: MetersPerSecond = MetersPerSecond(120.0);

/// The corner the drill works at, its sector changes and its saves.
#[derive(Resource, Default)]
struct Jitter {
    /// The +X +Y +Z corner of the cell the drill opened in.
    corner: Option<Meters3>,
    /// The centre of the cell's +X face.
    face: Option<Meters3>,
    last: Option<SectorCoord>,
    changes: u32,
}

fn main() -> AppExit {
    Drill::new("drill_sector_jitter", Boot::saved_world())
        .setup(|app| {
            app.init_resource::<Jitter>();
            app.add_systems(Update, count_the_changes);
        })
        .hold("docked", 20.0)
        .hold("open space", 10.0)
        .enter(|world| {
            kit::go_to_open_space(world);
            find_the_corner(world);
        })
        .act("fly through the face and back", 50.0, |world, beat| {
            if beat.every(2.0) {
                let way = side(beat.count(2.0));
                hop_the_face(world, -way, Vec3::X * way, PASS_SPEED);
            }
        })
        .act("hop the face twice a second", 45.0, |world, beat| {
            if beat.every(0.5) {
                hop_the_face(world, side(beat.count(0.5)), Vec3::X, MetersPerSecond(0.0));
            }
        })
        .act("hop the face every frame", 40.0, |world, beat| {
            hop_the_face(world, side(beat.frame), Vec3::X, MetersPerSecond(0.0));
        })
        .check("the face was crossed many times", |world| {
            let changes = world.resource::<Jitter>().changes;
            let read = format!("{changes} sector changes");
            kit::claim(changes >= 100, read)
        })
        .act("hop the corner twice a second", 45.0, |world, beat| {
            if beat.every(0.5) {
                hop_the_corner(world, beat.count(0.5));
            }
        })
        .act("hop the corner every frame", 40.0, |world, beat| {
            hop_the_corner(world, beat.frame);
        })
        .hold("rest exactly on the corner", 20.0)
        .enter(|world| {
            if let (Some(corner), Some(_)) = (corner(world), the_player(world)) {
                park_player(world, corner, Vec3::X, MetersPerSecond(0.0));
            }
        })
        .act("settle in the middle", 40.0, |world, beat| {
            if beat.every(1.0) {
                kit::get_back_in_flight(world, ROLE, true);
            }
        })
        .enter(|world| {
            let changes = world.resource::<Jitter>().changes;
            mark(world, format!("{changes} sector changes in all"));
            kit::go_to_open_space(world);
        })
        .check("one window of sectors stands", kit::one_window_stands)
        .check("the world still saves", |world| {
            let Some(session) = world.get_resource::<WorldSaveSession>() else {
                return Err("no save session".into());
            };
            let read = format!("{:?}", session.status());
            match session.status() {
                WorldSaveStatus::Saved { .. } | WorldSaveStatus::Writing => Ok(read),
                _ => Err(read),
            }
        })
        .run()
}

/// `1` on even counts and `-1` on odd ones.
fn side(n: u32) -> f32 {
    if n.is_multiple_of(2) {
        1.0
    } else {
        -1.0
    }
}

fn count_the_changes(sector: Option<Res<CurrentSector>>, mut jitter: ResMut<Jitter>) {
    let Some(sector) = sector else {
        return;
    };
    if jitter.last.is_some_and(|last| last != sector.0) {
        jitter.changes += 1;
    }
    if jitter.last != Some(sector.0) {
        jitter.last = Some(sector.0);
    }
}

/// Remember the face and the corner of the cell the player is in.
fn find_the_corner(world: &mut World) {
    let edge = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()
        .map(|config| config.sector_edge);
    let (Some(edge), Some(at)) = (edge, kit::player_at(world)) else {
        return;
    };
    let centre = SectorCoord::containing(at, edge).centre(edge).get();
    let half = edge.get() * 0.5;
    let mut jitter = world.resource_mut::<Jitter>();
    jitter.face = Some(Meters3(centre + Vec3::X * half));
    jitter.corner = Some(Meters3(centre + Vec3::splat(half)));
}

fn corner(world: &World) -> Option<Meters3> {
    world.resource::<Jitter>().corner
}

/// Stand the player [`STEP`] off the face, on the `way` side of it.
fn hop_the_face(world: &mut World, way: f32, heading: Vec3, speed: MetersPerSecond) {
    let face = world.resource::<Jitter>().face;
    if let (Some(face), Some(_)) = (face, the_player(world)) {
        let at = Meters3(face.get() + Vec3::X * way * STEP.get());
        park_player(world, at, heading, speed);
    }
}

/// Stand the player in cell `n % 8` of the eight that meet at the corner. The
/// Gray code order crosses one face a hop; every ninth hop crosses all three.
fn hop_the_corner(world: &mut World, n: u32) {
    let n = n % 9;
    let cell = if n == 8 { 7 } else { n ^ (n >> 1) };
    let sign = |bit: u32| if cell & bit == 0 { 1.0 } else { -1.0 };
    let way = Vec3::new(sign(1), sign(2), sign(4));
    if let (Some(corner), Some(_)) = (corner(world), the_player(world)) {
        let at = Meters3(corner.get() + way * STEP.get());
        park_player(world, at, Vec3::X, MetersPerSecond(0.0));
    }
}
