//! drill_carve_swiss_cheese: rocks shot so full of separate holes that they
//! are mostly hole.
//!
//! Eight gunships share a list of places spread over a rock and hold point
//! defense fire on each until it is as deep as asked, then move on to the
//! next. The holes have to stay SEPARATE: the rock between two neighbours has
//! to stand. The first rock takes 48 holes, then the same holes again to
//! three times the depth. A rock near the size cap takes 96, a boulder takes
//! 12, and one of each kind takes 24.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, screen::snap, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_carve_swiss_cheese";
const SHIPS: usize = 8;
const CHEESE_HOLES: usize = 48;
const BIG_HOLES: usize = 96;
const SMALL_HOLES: usize = 12;
const KIND_HOLES: usize = 24;
const KINDS: [&str; 4] = ["rock", "metal", "ice", "carbon"];
/// A shallow hole, and one that goes well into the rock, meters.
const SHALLOW: f32 = 10.0;
const DEEP: f32 = 30.0;

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .act("48 holes", 80.0, |world, beat| {
            look(world, "cheese", 330.0, beat.t * 0.08);
            work(world, "cheese", CHEESE_HOLES, SHALLOW, Meters(220.0));
            if beat.every(20.0) {
                snap(world, &format!("cheese-{}", beat.count(20.0)));
            }
        })
        .check("the cheese has its holes", |world| {
            judge(world, "cheese", CHEESE_HOLES, SHALLOW)
        })
        .act("the same holes, deep", 80.0, |world, beat| {
            look(world, "cheese", 330.0, 6.4 + beat.t * 0.08);
            work(world, "cheese", CHEESE_HOLES, DEEP, Meters(220.0));
            if beat.every(20.0) {
                snap(world, &format!("deep-{}", beat.count(20.0)));
            }
        })
        .check("the deep holes are still separate", |world| {
            judge(world, "cheese", CHEESE_HOLES, DEEP)
        })
        .check("the cheese is drawn as it is", |world| {
            drawn_right(world, "cheese")
        })
        .act("96 holes in a big rock", 70.0, |world, beat| {
            if beat.frame == 1 {
                swap_rock(world, "big", "rock", Meters(70.0));
            }
            look(world, "big", 720.0, beat.t * 0.08);
            work(world, "big", BIG_HOLES, SHALLOW, Meters(620.0));
            if beat.every(20.0) {
                snap(world, &format!("big-{}", beat.count(20.0)));
            }
        })
        .check("the big rock has its holes", |world| {
            judge(world, "big", BIG_HOLES, SHALLOW)
        })
        .check("the big rock is drawn as it is", |world| {
            drawn_right(world, "big")
        })
        .act("12 holes in a boulder", 20.0, |world, beat| {
            if beat.frame == 1 {
                swap_rock(world, "small", "rock", Meters(20.0));
            }
            look(world, "small", 160.0, beat.t * 0.2);
            work(world, "small", SMALL_HOLES, 5.0, Meters(200.0));
            if beat.every(9.0) {
                snap(world, &format!("small-{}", beat.count(9.0)));
            }
        })
        .check("the boulder has its holes", |world| {
            judge(world, "small", SMALL_HOLES, 5.0)
        })
        .act("every kind", 80.0, |world, beat| {
            let turn = (beat.t / 20.0) as usize;
            let kind = KINDS[turn.min(KINDS.len() - 1)];
            let id = format!("kind_{kind}");
            if beat.every(20.0) {
                swap_rock(world, &id, kind, Meters(28.0));
            }
            look(world, &id, 280.0, beat.t * 0.1);
            work(world, &id, KIND_HOLES, SHALLOW, Meters(210.0));
            if beat.t % 20.0 > 19.0 && beat.every(1.0) {
                snap(world, &id);
                let read = judge(world, &id, KIND_HOLES, SHALLOW);
                mark(world, format!("{kind}: {read:?}"));
            }
        })
        .check("the last kind has its holes", |world| {
            judge(world, "kind_carbon", KIND_HOLES, SHALLOW)
        })
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![kit::rock_of(
        world,
        "cheese",
        "rock",
        Meters3::ZERO,
        Meters(30.0),
    )];
    for i in 0..SHIPS {
        let at = kit::shell_point(i as u32, SHIPS as u32, Meters(400.0));
        objects.push(kit::gunship(
            world,
            &format!("gun_{i}"),
            at,
            Meters3::ZERO,
            0.0,
        ));
    }
    kit::void_scene(world, NAME, objects)
}

/// Take the last rock away and put a fresh one in its place.
fn swap_rock(world: &mut World, id: &str, kind: &str, radius: Meters) {
    for old in kit::all::<
        Or<(
            With<AsteroidMarker>,
            With<CarvedChunkMarker>,
            With<TurretBulletProjectileMarker>,
        )>,
    >(world)
    {
        world.despawn(old);
    }
    let rock = kit::rock_of(world, id, kind, Meters3::ZERO, radius);
    kit::spawn(world, &rock);
}

fn work(world: &mut World, id: &str, holes: usize, goal: f32, standoff: Meters) {
    kit::pin_rock(world, id, Vec3::ZERO);
    kit::bore(world, "gun_", id, &kit::spread(holes), goal, standoff);
}

/// The camera turning about the rock at `distance` meters.
fn look(world: &mut World, _id: &str, distance: f32, angle: f32) {
    pose_camera(
        world,
        Meters3::new(
            angle.cos() * distance,
            distance * 0.35,
            angle.sin() * distance,
        ),
        Meters3::ZERO,
    );
}

/// Nine holes in ten made, and the rock between nine pairs in ten standing.
fn judge(world: &mut World, id: &str, count: usize, goal: f32) -> Result<String, String> {
    let (deep, standing) = kit::count_holes(world, id, &kit::spread(count), goal);
    let reading = kit::read_rock(world, id);
    let read = format!("{deep}/{count} holes {goal} m deep, {standing} walls stand, {reading:?}");
    kit::claim(deep * 10 >= count * 9 && standing * 10 >= count * 9, read)
}

/// The drawn rock stands within 6 m of the solid along 500 lines.
fn drawn_right(world: &mut World, id: &str) -> Result<String, String> {
    let lines = kit::spread(500);
    let Some((wrong, worst)) = kit::drawn_wrong(world, id, &lines, 6.0) else {
        return Err(format!("{id} is gone"));
    };
    kit::claim(
        wrong * 20 <= lines.len(),
        format!("{wrong} of 500 lines off by more than 6 m, worst {worst:.1} m"),
    )
}
