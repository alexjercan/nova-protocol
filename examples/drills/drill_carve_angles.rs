//! drill_carve_angles: the same spot shot straight on, slanted and grazing,
//! and then pictures drawn in holes.
//!
//! Five rocks stand in a row, and five gunships hit each one 0, 20, 40, 60 and
//! 75 degrees off the straight line. The hole has to open where the rounds
//! land at every angle. Then the guns stitch lines of single holes across
//! fresh rocks: a cross, a ring, a dotted line and a face. Every dot has to
//! come out as its own hole.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, screen::snap, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_carve_angles";
const ANGLES: [f32; 5] = [0.0, 20.0, 40.0, 60.0, 75.0];
const PITCH: f32 = 330.0;
const RADIUS: Meters = Meters(24.0);
/// The rock a picture is drawn on, 390 m across: a bored hole is up to 40 m
/// wide, and the dots are 0.28 radians apart at the closest.
const PICTURE: Meters = Meters(50.0);
const STANDOFF: f32 = 280.0;
const DOT_DEPTH: f32 = 9.0;

fn main() -> AppExit {
    let mut drill = Drill::new(NAME, Boot::scene(scene))
        .act("five angles, short bursts", 40.0, |world, beat| {
            slant(world, beat, "short", |t| t % 4.0 < 0.5);
        })
        .check("every angle opened a hole", |world| {
            opened(world, "short", 4.0)
        })
        .act("five angles, held fire", 50.0, |world, beat| {
            slant(world, beat, "held", |t| t % 10.0 < 3.0);
        })
        .check("held fire dug deep at every angle", |world| {
            opened(world, "held", 15.0)
        });
    let pictures: [(&str, fn() -> Vec<Vec3>); 4] = [
        ("cross", cross),
        ("ring", ring),
        ("line", line),
        ("face", face),
    ];
    for (name, dots) in pictures {
        drill = drill
            .act(format!("a {name} of holes"), 55.0, move |world, beat| {
                draw(world, beat, name, &dots());
            })
            .check("every dot is its own hole", move |world| {
                let dots = dots();
                let (deep, standing) = kit::count_holes(world, name, &dots, DOT_DEPTH);
                let reading = kit::read_rock(world, name);
                kit::claim(
                    deep == dots.len() && standing * 10 >= dots.len() * 9,
                    format!(
                        "{name}: {deep}/{} dots, {standing} walls stand, {reading:?}",
                        dots.len()
                    ),
                )
            });
    }
    drill.run()
}

fn scene(world: &World) -> ScenarioConfig {
    let objects = (0..ANGLES.len())
        .map(|i| {
            let at = middle(i) + Meters3::new(0.0, 0.0, STANDOFF);
            kit::gunship(world, &format!("gun_{i}"), at, middle(i), 0.0)
        })
        .collect();
    kit::void_scene(world, NAME, objects)
}

fn middle(rock: usize) -> Meters3 {
    Meters3::new((rock as f32 - 2.0) * PITCH, 0.0, 0.0)
}

fn clear(world: &mut World) {
    for old in kit::all::<Or<(With<AsteroidMarker>, With<CarvedChunkMarker>)>>(world) {
        world.despawn(old);
    }
}

/// Shoot the +Z spot of each rock from its own angle.
fn slant(world: &mut World, beat: Beat, name: &str, open: impl Fn(f32) -> bool) {
    if beat.frame == 1 {
        clear(world);
        for i in 0..ANGLES.len() {
            let rock = kit::rock_of(world, &format!("{name}_{i}"), "rock", middle(i), RADIUS);
            kit::spawn(world, &rock);
        }
    }
    let hulls = kit::hulls_named(world, "gun_");
    let mut spots = Vec::new();
    for (i, hull) in hulls.iter().enumerate() {
        let id = format!("{name}_{i}");
        kit::pin_rock(world, &id, Vec3::ZERO);
        let spot = kit::skin_point(world, &id, Vec3::Z)
            .filter(|spot| spot.distance(middle(i).to_engine()) > 0.1)
            .unwrap_or(middle(i).to_engine() + Vec3::Z * 9.0);
        let line = Quat::from_rotation_x(-ANGLES[i].to_radians()) * Vec3::Z;
        let at = Meters3::from_engine(spot);
        kit::place_gunship(world, *hull, at + Meters3(line * STANDOFF), at, 0.0);
        spots.push(spot);
    }
    let fire = open(beat.t);
    kit::fire_guns(world, "gun_", |ship, _| fire.then(|| spots[ship]));
    pose_camera(
        world,
        Meters3::new(0.0, 120.0, 900.0),
        Meters3::new(0.0, 0.0, 0.0),
    );
    if beat.every(19.0) {
        snap(world, &format!("{name}-{}", beat.count(19.0)));
    }
}

fn opened(world: &mut World, name: &str, least: f32) -> Result<String, String> {
    let mut held = true;
    let mut read = Vec::new();
    for (i, angle) in ANGLES.iter().enumerate() {
        let id = format!("{name}_{i}");
        // The deepest place within a hand of the spot: a slanted hole goes in
        // sideways.
        let deep = kit::spread(4000)
            .into_iter()
            .filter(|line| line.z > 0.95)
            .filter_map(|line| kit::depth(world, &id, line))
            .fold(0.0f32, f32::max);
        // A round that comes in aslant goes that much less straight down.
        held &= deep >= least * angle.to_radians().cos();
        read.push(format!("{angle} deg: {deep:.1} m"));
    }
    kit::claim(held, read.join(", "))
}

/// Bore `dots` into one fresh rock with all five ships.
fn draw(world: &mut World, beat: Beat, id: &str, dots: &[Vec3]) {
    if beat.frame == 1 {
        clear(world);
        let rock = kit::rock_of(world, id, "rock", Meters3::ZERO, PICTURE);
        kit::spawn(world, &rock);
    }
    kit::pin_rock(world, id, Vec3::ZERO);
    kit::bore(world, "gun_", id, dots, DOT_DEPTH, Meters(340.0));
    let sway = (beat.t * 0.3).sin() * 0.5;
    pose_camera(
        world,
        Meters3::new(sway.sin() * 460.0, 90.0, sway.cos() * 460.0),
        Meters3::ZERO,
    );
    if beat.every(18.0) {
        snap(world, &format!("{id}-{}", beat.count(18.0)));
    }
}

/// A dot `x` and `y` radians off the +Z spot.
fn dot(x: f32, y: f32) -> Vec3 {
    Quat::from_rotation_y(x) * Quat::from_rotation_x(-y) * Vec3::Z
}

fn cross() -> Vec<Vec3> {
    (-3..=3)
        .map(|i| dot(i as f32 * 0.28, 0.0))
        .chain(
            (-3..=3)
                .filter(|i| *i != 0)
                .map(|i| dot(0.0, i as f32 * 0.28)),
        )
        .collect()
}

fn ring() -> Vec<Vec3> {
    (0..12)
        .map(|i| {
            let turn = i as f32 * std::f32::consts::TAU / 12.0;
            dot(turn.cos() * 0.75, turn.sin() * 0.75)
        })
        .collect()
}

fn line() -> Vec<Vec3> {
    (0..20)
        .map(|i| {
            let turn = i as f32 * std::f32::consts::TAU / 20.0;
            Vec3::new(turn.sin(), 0.0, turn.cos())
        })
        .collect()
}

fn face() -> Vec<Vec3> {
    let mut dots = vec![dot(-0.35, 0.35), dot(0.35, 0.35), dot(0.0, 0.02)];
    dots.extend((-3..=3).map(|i| {
        let x = i as f32 * 0.32;
        dot(x, -0.6 + 0.35 * x * x)
    }));
    dots
}
