//! drill_carve_orbit: gunships circle a rock and fire at it all the way round.
//!
//! What a pilot does who strafes round a rock: the hits walk. Each act flies
//! another path: one ring, two crossing rings, a spiral from pole to pole and
//! back, four ships on four tilted rings, and a ring faster than the others.
//! The groove has to follow the path all the way round, and the rock off the
//! path has to stay whole. No path is slow: a ship that always has fresh rock
//! ahead never stops firing, and saws the rock in two. In the last act nobody
//! lets go of the trigger, on a smaller rock, until it is cut to pieces.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, screen::snap, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_carve_orbit";
const SHIPS: usize = 4;
const RADIUS: Meters = Meters(40.0);
const SMALL: Meters = Meters(24.0);
const STANDOFF: f32 = 340.0;
const ACT: f32 = 52.0;
/// A ship holds its fire where the groove under it is this deep, meters.
const GROOVE: f32 = 9.0;
/// How far from its path a groove may still reach, radians.
const OFF_PATH: f32 = 0.35;

/// Where ship `ship` stands at `t`, as a direction from the rock.
type Path = fn(usize, f32) -> Vec3;

fn main() -> AppExit {
    let paths: [(&str, Path); 5] = [
        ("one ring", |ship, t| ring(0.0, 0.0, phase(ship, t, 1.4))),
        ("two crossing rings", |ship, t| {
            ring(
                if ship % 2 == 0 { 0.0 } else { 1.2 },
                0.0,
                phase(ship, t, 1.4),
            )
        }),
        ("a spiral", |ship, t| {
            let height = 0.8 * (t * 1.4).cos();
            let turn = phase(ship, height, 1.0);
            let flat = (1.0 - height * height).sqrt();
            Vec3::new(turn.cos() * flat, height, turn.sin() * flat)
        }),
        ("four tilted rings", |ship, t| {
            ring(ship as f32 * 0.785, 0.4, phase(ship, t, 1.4))
        }),
        ("a fast ring", |ship, t| ring(0.5, 0.0, phase(ship, t, 2.0))),
    ];
    let mut drill = Drill::new(NAME, Boot::scene(scene));
    for (index, (name, path)) in paths.into_iter().enumerate() {
        drill = drill
            .act(name, ACT, move |world, beat| {
                let id = format!("rock_{index}");
                if beat.frame == 1 {
                    fresh_rock(world, &id, RADIUS);
                }
                circle(world, beat, &id, GROOVE, path);
                if beat.every(17.0) {
                    snap(world, &format!("ring-{index}-{}", beat.count(17.0)));
                }
            })
            .check("the groove follows the path", move |world| {
                groove(world, index, path)
            })
            .check("the rock is drawn as it is", move |world| {
                let id = format!("rock_{index}");
                let lines = kit::spread(400);
                let Some((wrong, worst)) = kit::drawn_wrong(world, &id, &lines, 6.0) else {
                    return Err(format!("{id} is gone"));
                };
                kit::claim(
                    wrong * 20 <= lines.len(),
                    format!("{wrong} of 400 lines off by more than 6 m, worst {worst:.1} m"),
                )
            });
    }
    drill
        .act("nobody lets go", ACT, |world, beat| {
            if beat.frame == 1 {
                fresh_rock(world, "ruin", SMALL);
                world.insert_resource(Loose(0));
            }
            let loose = kit::count::<With<CarvedChunkMarker>>(world);
            let mut most = world.resource_mut::<Loose>();
            most.0 = most.0.max(loose);
            circle(world, beat, "ruin", f32::INFINITY, |ship, t| {
                ring(ship as f32 * 0.785, 0.4, phase(ship, t, 0.3))
            });
            if beat.every(13.0) {
                snap(world, &format!("ruin-{}", beat.count(13.0)));
            }
        })
        .check("the ruin came apart", |world| {
            let loose = world.resource::<Loose>().0;
            let reading = kit::read_rock(world, "ruin");
            kit::claim(
                loose > 0 && reading.is_none_or(|rock| rock.gone > 0.3),
                format!("{loose} loose pieces at once, {reading:?}"),
            )
        })
        .run()
}

/// The most loose pieces seen at once.
#[derive(Resource)]
struct Loose(usize);

fn fresh_rock(world: &mut World, id: &str, radius: Meters) {
    for old in kit::all::<Or<(With<AsteroidMarker>, With<CarvedChunkMarker>)>>(world) {
        world.despawn(old);
    }
    let rock = kit::rock_of(world, id, "rock", Meters3::ZERO, radius);
    kit::spawn(world, &rock);
}

fn scene(world: &World) -> ScenarioConfig {
    let objects = (0..SHIPS)
        .map(|i| {
            let at = kit::shell_point(i as u32, SHIPS as u32, Meters(STANDOFF));
            kit::gunship(world, &format!("gun_{i}"), at, Meters3::ZERO, 0.0)
        })
        .collect();
    kit::void_scene(world, NAME, objects)
}

fn phase(ship: usize, t: f32, rate: f32) -> f32 {
    ship as f32 * std::f32::consts::FRAC_PI_2 + t * rate
}

/// A point of the circle tilted by `tilt` about X and `lean` about Z.
fn ring(tilt: f32, lean: f32, turn: f32) -> Vec3 {
    Quat::from_rotation_x(tilt)
        * Quat::from_rotation_z(lean)
        * Vec3::new(turn.cos(), 0.0, turn.sin())
}

/// Fly every ship along `path` round the rock `id`, each firing at the middle
/// while the rock under it is dug less than `depth` meters.
fn circle(world: &mut World, beat: Beat, id: &str, depth: f32, path: Path) {
    kit::pin_rock(world, id, Vec3::ZERO);
    let mut open = Vec::new();
    for (ship, hull) in kit::hulls_named(world, "gun_").into_iter().enumerate() {
        let line = path(ship, beat.t).normalize();
        kit::place_gunship(world, hull, Meters3(line * STANDOFF), Meters3::ZERO, beat.t);
        open.push(kit::dug(world, id, line).is_none_or(|deep| deep < depth));
    }
    kit::fire_guns(world, "gun_", |ship, _| open[ship].then_some(Vec3::ZERO));
    let turn = beat.t * 0.1;
    pose_camera(
        world,
        Meters3::new(turn.cos() * 400.0, 200.0, turn.sin() * 400.0),
        Meters3::ZERO,
    );
}

/// Four in five places on the path are dug, and the places far off it are not.
fn groove(world: &mut World, index: usize, path: Path) -> Result<String, String> {
    let id = format!("rock_{index}");
    let on: Vec<Vec3> = (0..SHIPS)
        .flat_map(|ship| (0..60).map(move |i| path(ship, i as f32 * ACT / 60.0).normalize()))
        .collect();
    let off: Vec<Vec3> = kit::spread(300)
        .into_iter()
        .filter(|line| on.iter().all(|at| at.dot(*line) < OFF_PATH.cos()))
        .collect();
    let dug = |world: &mut World, lines: &[Vec3], least: f32| {
        lines
            .iter()
            .filter(|line| kit::depth(world, &id, **line).is_some_and(|deep| deep >= least))
            .count()
    };
    let hit = dug(world, &on, 4.0);
    let stray = dug(world, &off, 4.0);
    let reading = kit::read_rock(world, &id);
    kit::claim(
        hit * 5 >= on.len() * 4 && off.len() >= 20 && stray * 20 <= off.len(),
        format!(
            "{hit}/{} places on the path dug 4 m, {stray}/{} off it, {reading:?}",
            on.len(),
            off.len()
        ),
    )
}
