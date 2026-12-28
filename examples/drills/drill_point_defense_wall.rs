//! drill_point_defense_wall: rows of guns that decide for themselves.
//!
//! Four crewed batteries of eight unlimited mounts stand in a wall. Racks send
//! torpedoes past them without end, from one rack, then two, then four, and at
//! last straight at them. Every mount picks its own torpedo from its hull's
//! threat list each tick, leads it and fires, so the load is threats times
//! mounts, plus the rounds in the sky and the torpedoes they hit.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_point_defense_wall";
const BATTERIES: u32 = 4;
const MOUNTS: usize = 8;
/// How far out a battery engages ordnance, in engine units: the game's default.
const ENVELOPE: f32 = 150.0;
const RACKS: u32 = 4;
/// Tubes along one side of a rack.
const RACK_SIDE: usize = 3;
/// How far the racks stand: outside every battery's envelope.
const STANDOFF: f32 = 2_200.0;
/// More live torpedoes than this and the racks wait.
const SKY_LIMIT: usize = 260;

/// Whether the torpedoes fly over the wall or into it, and how many flew.
#[derive(Resource, Default)]
struct Stream {
    into_the_wall: bool,
    launched: u32,
    peak_rounds: usize,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Stream>();
            app.add_systems(Update, (arm_the_wall, commit_the_stream, watch_the_rounds));
        })
        .hold("the wall idle", 15.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(500.0, 600.0, -1_500.0),
                Meters3::new(0.0, 300.0, 700.0),
            );
        })
        .act("one rack over the wall", 45.0, |world, _| open(world, 1))
        .act("two racks over the wall", 50.0, |world, _| open(world, 2))
        .act("four racks over the wall", 60.0, |world, _| {
            open(world, RACKS as usize);
        })
        .check("the wall fired", |world| {
            let stream = world.resource::<Stream>();
            let read = format!(
                "{} rounds at the peak against {} torpedoes",
                stream.peak_rounds, stream.launched
            );
            kit::claim(stream.peak_rounds > 0, read)
        })
        .act("four racks into the wall", 60.0, |world, beat| {
            if beat.frame == 1 {
                world.resource_mut::<Stream>().into_the_wall = true;
            }
            if beat.every(4.0) {
                mend_the_wall(world, beat.count(4.0));
            }
            open(world, RACKS as usize);
        })
        .act("the tubes shut", 55.0, |world, _| open(world, 0))
        .check("the sky emptied", |world| {
            let torpedoes = kit::count::<With<TorpedoProjectileMarker>>(world);
            let rounds = kit::count::<With<TurretBulletProjectileMarker>>(world);
            let read = format!("{torpedoes} torpedoes and {rounds} rounds");
            kit::claim(torpedoes + rounds == 0, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

/// Where battery `i` stands: two rows of two.
fn post(i: u32) -> Meters3 {
    Meters3::new(
        if i.is_multiple_of(2) { -160.0 } else { 160.0 },
        0.0,
        if i / 2 == 0 { -120.0 } else { 120.0 },
    )
}

fn battery(world: &World, i: u32, tag: u32) -> ScenarioObjectConfig {
    kit::pdc_battery(
        world,
        &format!("battery_{i}_{tag}"),
        Allegiance::Player,
        SpaceshipController::AI(AIControllerConfig::default()),
        post(i),
        MOUNTS,
    )
}

fn rack(world: &World, i: u32) -> ScenarioObjectConfig {
    kit::torpedo_rack(
        world,
        &format!("rack_{i}"),
        Allegiance::Enemy,
        // The tubes face -Z, which is the way to the wall from here.
        Meters3::new((i as f32 - 1.5) * 200.0, 300.0, STANDOFF),
        RACK_SIDE,
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<_> = (0..BATTERIES).map(|i| battery(world, i, 0)).collect();
    objects.extend((0..RACKS).map(|i| rack(world, i)));
    kit::void_scene(world, NAME, objects)
}

/// Hold the triggers of the first `armed` racks, and hold every hull still.
fn open(world: &mut World, armed: usize) {
    let live = kit::count::<With<TorpedoProjectileMarker>>(world);
    let racks = kit::hulls_named(world, "rack_");
    let hulls = kit::all::<With<SpaceshipRootMarker>>(world);
    kit::steady(world, &hulls);
    let mut tubes =
        world.query_filtered::<(&ChildOf, &mut TorpedoSectionInput), With<TorpedoSectionMarker>>();
    for (parent, mut trigger) in tubes.iter_mut(world) {
        let armed = racks
            .iter()
            .position(|rack| *rack == parent.parent())
            .is_some_and(|at| at < armed);
        trigger.0 = armed && live < SKY_LIMIT;
    }
}

/// Stand a new battery on every post that has lost its own.
fn mend_the_wall(world: &mut World, round: u32) {
    for i in 0..BATTERIES {
        if kit::hulls_named(world, &format!("battery_{i}_")).is_empty() {
            let fresh = battery(world, i, round + 1);
            kit::spawn(world, &fresh);
            mark(world, format!("battery {i} was lost and is replaced"));
        }
    }
    kit::trim_the_wrecks(world, 0);
}

fn arm_the_wall(
    mut commands: Commands,
    bare: Query<Entity, (With<AISpaceshipMarker>, Without<AIPointDefenseRange>)>,
) {
    for hull in &bare {
        commands.entity(hull).insert(AIPointDefenseRange(ENVELOPE));
    }
}

#[expect(
    clippy::type_complexity,
    reason = "a torpedo that no targeting system has spoken for"
)]
fn commit_the_stream(
    mut commands: Commands,
    mut stream: ResMut<Stream>,
    fresh: Query<
        Entity,
        (
            With<TorpedoProjectileMarker>,
            Without<TorpedoTargetChosen>,
            Without<TorpedoTargetEntity>,
        ),
    >,
) {
    for torpedo in &fresh {
        stream.launched += 1;
        let n = stream.launched;
        let at = if stream.into_the_wall {
            post(n % BATTERIES)
        } else {
            // Above the wall: where every mount can bear, and further than
            // the blast reaches.
            Meters3::new(
                (kit::dice(n, 1) - 0.5) * 900.0,
                650.0 + 350.0 * kit::dice(n, 2),
                -600.0,
            )
        };
        commands
            .entity(torpedo)
            .insert((TorpedoTargetChosen, TorpedoTargetPosition(at.to_engine())));
    }
}

fn watch_the_rounds(
    rounds: Query<(), With<TurretBulletProjectileMarker>>,
    mut stream: ResMut<Stream>,
) {
    stream.peak_rounds = stream.peak_rounds.max(rounds.iter().count());
}
