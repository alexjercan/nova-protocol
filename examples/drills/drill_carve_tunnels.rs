//! drill_carve_tunnels: holes bored right through rocks, and rocks sawn in
//! half with point defense guns.
//!
//! One tunnel, then three that cross in the middle, then six side by side,
//! then a saw cut that walks across a rock until it falls apart. A tunnel is
//! open only when a straight line through the whole rock meets nothing solid,
//! and the drawn rock has to show it open too.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::Collider;
use bevy::prelude::*;
use drill::{kit, screen::snap, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_carve_tunnels";
const SHIPS: usize = 6;
const RADIUS: Meters = Meters(22.0);
const STANDOFF: f32 = 280.0;

/// A straight bore: a point it goes through and its direction, engine units.
type Bore = (Vec3, Vec3);

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .act("one tunnel", 80.0, |world, beat| {
            tunnel(world, beat, "one", &one())
        })
        .check("one tunnel is open", |world| open(world, "one", &one()))
        .act("three crossing tunnels", 80.0, |world, beat| {
            tunnel(world, beat, "three", &three());
        })
        .check("three tunnels are open", |world| {
            open(world, "three", &three())
        })
        .act("six tunnels side by side", 120.0, |world, beat| {
            tunnel(world, beat, "six", &six());
        })
        .check("six tunnels are open", |world| open(world, "six", &six()))
        .act("sawn in half", 80.0, saw)
        .check("the saw cut the rock in two", |world| {
            let pieces = world.get_resource::<Sawn>().map_or(0, |sawn| sawn.0);
            let reading = kit::read_rock(world, "sawn");
            kit::claim(pieces > 0, format!("{pieces} pieces, {reading:?}"))
        })
        .run()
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

fn one() -> Vec<Bore> {
    vec![(Vec3::ZERO, Vec3::Z)]
}

fn three() -> Vec<Bore> {
    [Vec3::X, Vec3::Y, Vec3::Z]
        .map(|line| (Vec3::ZERO, line))
        .to_vec()
}

fn six() -> Vec<Bore> {
    (0..6)
        .map(|i| {
            let at = Vec3::new((i % 3) as f32 - 1.0, (i / 3) as f32 - 0.5, 0.0) * 4.0;
            (at, Vec3::Z)
        })
        .collect()
}

fn fresh_rock(world: &mut World, id: &str) {
    for old in kit::all::<Or<(With<AsteroidMarker>, With<CarvedChunkMarker>)>>(world) {
        world.despawn(old);
    }
    let rock = kit::rock_of(world, id, "rock", Meters3::ZERO, RADIUS);
    kit::spawn(world, &rock);
}

/// The solid of the rock `id` a round meets along `bore`, in meters.
fn solid_left(world: &mut World, id: &str, (at, line): Bore) -> f32 {
    let Some((_, node)) = kit::rock_named(world, id) else {
        return 0.0;
    };
    let Some(rock) = world.get::<Collider>(node) else {
        return f32::INFINITY;
    };
    let far = 25.0;
    let meet = |from: Vec3, along: Vec3| {
        rock.cast_ray(Vec3::ZERO, Quat::IDENTITY, from, along, 2.0 * far, false)
            .map(|(distance, _)| distance)
    };
    let (Some(near), Some(back)) = (meet(at - line * far, line), meet(at + line * far, -line))
    else {
        return 0.0;
    };
    Meters::from_engine(2.0 * far - near - back).get()
}

/// Bore every tunnel from its near end, one ship to a tunnel. Nobody stands at
/// the far end: a round that goes through an open tunnel flies on.
fn tunnel(world: &mut World, beat: Beat, id: &str, bores: &[Bore]) {
    if beat.frame == 1 {
        fresh_rock(world, id);
    }
    kit::pin_rock(world, id, Vec3::ZERO);
    let mut aims = Vec::new();
    for (ship, hull) in kit::hulls_named(world, "gun_").into_iter().enumerate() {
        let Some((at, line)) = bores.get(ship).copied() else {
            let aside = Meters3::new(0.0, 900.0, 100.0 * ship as f32);
            kit::place_gunship(world, hull, aside, Meters3::ZERO, 0.0);
            aims.push(None);
            continue;
        };
        // The second row stands further back, clear of the first.
        let off = STANDOFF + (ship / 3) as f32 * 80.0;
        let middle = Meters3::from_engine(at);
        kit::place_gunship(world, hull, middle + Meters3(line * off), middle, 0.0);
        aims.push((solid_left(world, id, (at, line)) > 0.0).then_some(at));
    }
    kit::fire_guns(world, "gun_", |ship, _| aims[ship]);
    let turn = 0.35 + (beat.t * 0.15).sin() * 0.4;
    pose_camera(
        world,
        Meters3::new(turn.sin() * 260.0, 40.0, turn.cos() * 260.0),
        Meters3::ZERO,
    );
    if beat.every(19.0) {
        snap(world, &format!("{id}-{}", beat.count(19.0)));
    }
}

fn open(world: &mut World, id: &str, bores: &[Bore]) -> Result<String, String> {
    let left: Vec<f32> = bores
        .iter()
        .map(|bore| solid_left(world, id, *bore))
        .collect();
    let reading = kit::read_rock(world, id);
    kit::claim(
        reading.is_some() && left.iter().all(|left| *left == 0.0),
        format!("solid left along each bore {left:.1?} m, {reading:?}"),
    )
}

/// The most loose pieces seen at once. A piece fades on its own, so a count at
/// the end of the act can miss it.
#[derive(Resource, Default)]
struct Sawn(usize);

/// All guns walk up and down one plane until the rock falls apart.
fn saw(world: &mut World, beat: Beat) {
    if beat.frame == 1 {
        fresh_rock(world, "sawn");
    }
    kit::pin_rock(world, "sawn", Vec3::ZERO);
    let loose = kit::count::<With<CarvedChunkMarker>>(world);
    let mut sawn = world.get_resource_or_insert_with(Sawn::default);
    sawn.0 = sawn.0.max(loose);
    let done = sawn.0 > 0;
    let mut aims = Vec::new();
    for (ship, hull) in kit::hulls_named(world, "gun_").into_iter().enumerate() {
        let turn = ship as f32 * std::f32::consts::TAU / SHIPS as f32;
        let line = Vec3::new(0.0, turn.sin(), turn.cos());
        let walk = (beat.t * 0.7 + ship as f32).sin() * 9.0;
        let at = Vec3::X.cross(line) * walk;
        let middle = Meters3::from_engine(at);
        kit::place_gunship(world, hull, middle + Meters3(line * STANDOFF), middle, 0.0);
        aims.push((!done).then_some(at));
    }
    kit::fire_guns(world, "gun_", |ship, _| aims[ship]);
    pose_camera(world, Meters3::new(260.0, 130.0, 190.0), Meters3::ZERO);
    if beat.every(19.0) {
        snap(world, &format!("saw-{}", beat.count(19.0)));
    }
}
