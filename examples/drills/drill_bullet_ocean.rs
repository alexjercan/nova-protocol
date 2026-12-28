//! drill_bullet_ocean: more gun rounds in the air than any fight will hold.
//!
//! Four batteries of eight unlimited point-defense mounts fire without a pause:
//! first straight up into an empty sky, where a round lives out its two
//! seconds, then into a wall of rocks, then into hulls. The empty sky reads
//! what a round costs to spawn, sweep and expire. The rocks add carving and
//! sparks on every hit. The hulls add plate damage, severed sections and
//! wreckage. The recovery reads whether the sky gives the memory and the frame
//! time back.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_bullet_ocean";
const BATTERIES: usize = 4;
const MOUNTS_PER_BATTERY: usize = 8;
/// Between two batteries, along X.
const BATTERY_PITCH: f32 = 300.0;
/// How high the rocks and the hulls stand over the batteries: inside the two
/// seconds a round lives.
const TARGET_HEIGHT: f32 = 700.0;
const WALL_ROCKS: u32 = 16;
/// Fewer standing rocks than this and the wall is built again.
const WALL_FLOOR: usize = 6;
const TARGET_HULLS: u32 = 8;
/// Fewer standing hulls than this and a fresh row is brought up.
const HULL_FLOOR: usize = 4;

/// The most rounds the drill has seen in the air at once.
#[derive(Resource, Default)]
struct PeakRounds(usize);

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<PeakRounds>();
            app.add_systems(Update, watch_the_peak);
        })
        .hold("the batteries silent", 15.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(900.0, 700.0, 1_800.0),
                Meters3::new(0.0, 450.0, 0.0),
            )
        })
        .act("one battery into the sky", 30.0, |world, beat| {
            fire(world, 1, &sky_points(beat.t));
        })
        .act("two batteries into the sky", 30.0, |world, beat| {
            fire(world, 2, &sky_points(beat.t));
        })
        .act("four batteries sweep the sky", 55.0, |world, beat| {
            fire(world, BATTERIES, &sky_points(beat.t * 3.0));
        })
        .check("the sky filled", |world| {
            let peak = world.resource::<PeakRounds>().0;
            let read = format!("{peak} rounds at the peak");
            kit::claim(peak > 1_000, read)
        })
        .act("into a wall of rocks", 65.0, |world, beat| {
            if beat.every(5.0) && kit::count::<With<AsteroidMarker>>(world) < WALL_FLOOR {
                raise_the_wall(world, beat.count(5.0));
            }
            let rocks = places::<With<AsteroidMarker>>(world);
            fire(world, BATTERIES, &rocks);
        })
        .act("into hulls", 60.0, |world, beat| {
            if beat.frame == 1 {
                for rock in kit::all::<With<AsteroidMarker>>(world) {
                    world.despawn(rock);
                }
            }
            if beat.every(5.0) && kit::hulls_named(world, "target_").len() < HULL_FLOOR {
                bring_up_the_hulls(world, beat.count(5.0));
            }
            let hulls: Vec<Vec3> = kit::hulls_named(world, "target_")
                .into_iter()
                .filter_map(|hull| world.get::<GlobalTransform>(hull))
                .map(GlobalTransform::translation)
                .collect();
            fire(world, BATTERIES, &hulls);
        })
        .hold("cease fire", 40.0)
        .enter(|world| fire(world, 0, &[]))
        .check("the sky emptied", kit::no_round_flies)
        .hold("unloaded", 15.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let batteries = (0..BATTERIES).map(|i| battery(world, i)).collect();
    kit::void_scene(world, NAME, batteries)
}

/// Battery `index` of the row. Nobody is aboard, so nothing but the drill
/// writes its triggers.
fn battery(world: &World, index: usize) -> ScenarioObjectConfig {
    let x = (index as f32 - (BATTERIES as f32 - 1.0) / 2.0) * BATTERY_PITCH;
    kit::pdc_battery(
        world,
        &format!("battery_{index}"),
        Allegiance::Neutral,
        SpaceshipController::None,
        Meters3::new(x, 0.0, 0.0),
        MOUNTS_PER_BATTERY,
    )
}

/// Eight points turning overhead, in engine units.
fn sky_points(t: f32) -> Vec<Vec3> {
    (0..8)
        .map(|i| {
            let angle = t * 0.4 + i as f32 * std::f32::consts::FRAC_PI_4;
            Meters3::new(angle.cos() * 900.0, 1_500.0, angle.sin() * 900.0).to_engine()
        })
        .collect()
}

/// Hold the triggers of the first `armed` batteries, their mounts spread over
/// `targets`, and take the recoil off every battery so the lanes stay put.
fn fire(world: &mut World, armed: usize, targets: &[Vec3]) {
    let batteries = kit::hulls_named(world, "battery_");
    kit::steady(world, &batteries);
    let mut mounts = world.query_filtered::<(
        &ChildOf,
        &mut TurretSectionInput,
        &mut TurretSectionTargetInput,
    ), With<TurretSectionMarker>>();
    for (n, (parent, mut trigger, mut aim)) in mounts.iter_mut(world).enumerate() {
        let Some(at) = batteries.iter().position(|hull| *hull == parent.parent()) else {
            continue;
        };
        trigger.0 = at < armed && !targets.is_empty();
        aim.0 = (!targets.is_empty()).then(|| targets[n % targets.len()]);
    }
}

fn raise_the_wall(world: &mut World, round: u32) {
    for i in 0..WALL_ROCKS {
        let at = Meters3::new(
            ((i % 4) as f32 - 1.5) * 260.0,
            TARGET_HEIGHT,
            ((i / 4) as f32 - 1.5) * 260.0,
        );
        let radius = Meters(14.0 + 8.0 * kit::dice(round * WALL_ROCKS + i, 1));
        let rock = kit::rock(
            world,
            &format!("wall_{round}_{i}"),
            at,
            radius,
            MetersPerSecond3::ZERO,
        );
        kit::spawn(world, &rock);
    }
    mark(world, format!("wall {round}: {WALL_ROCKS} rocks up"));
}

fn bring_up_the_hulls(world: &mut World, round: u32) {
    for i in 0..TARGET_HULLS {
        let at = Meters3::new(
            (i as f32 - (TARGET_HULLS as f32 - 1.0) / 2.0) * 180.0,
            TARGET_HEIGHT,
            if i % 2 == 0 { -150.0 } else { 150.0 },
        );
        let hull = kit::drifter(&format!("target_{round}_{i}"), "base/light_freighter", at);
        kit::spawn(world, &hull);
    }
    mark(world, format!("row {round}: {TARGET_HULLS} hulls up"));
}

fn places<F: bevy::ecs::query::QueryFilter>(world: &mut World) -> Vec<Vec3> {
    world
        .query_filtered::<&GlobalTransform, F>()
        .iter(world)
        .map(GlobalTransform::translation)
        .collect()
}

fn watch_the_peak(
    rounds: Query<(), With<TurretBulletProjectileMarker>>,
    mut peak: ResMut<PeakRounds>,
) {
    peak.0 = peak.0.max(rounds.iter().count());
}
