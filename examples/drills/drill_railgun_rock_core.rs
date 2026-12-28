//! drill_railgun_rock_core: lances against rocks with a hull hidden behind.
//!
//! In four lanes a lance fires without a pause down a line on which a rock
//! stands before a hull. A slug ends in rock, so the hull is safe until the
//! shots have cored the rock through; from then on the slugs fly through the
//! hole and rake it. The rocks grow, then plates stand before them, then three
//! rocks stand in a file, then the rocks spin so that no two shots meet the
//! same place. The shots it takes and the plates behind are counted.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeSet;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_railgun_rock_core";
const LANES: usize = 4;
const LANE: f32 = 900.0;
const KINDS: [&str; 4] = ["rock", "metal", "ice", "carbon"];
/// Nominal radii, meters: the surface stands about four times as far out.
const SIZES: [f32; 3] = [8.0, 14.0, 20.0];
/// Where things stand on the line, meters from the rock.
const MUZZLE: f32 = 380.0;
const FACE: f32 = 200.0;
const BACK: f32 = -300.0;
/// Plates before the rock, one behind the other.
const FACE_PLATES: usize = 5;
/// Shots a lane fires through a hole before it gets a new rock, and those
/// after which it gives a rock up.
const THROUGH: u32 = 3;
const ENOUGH: u32 = 40;

/// What stands in the lanes during one act.
#[derive(Clone, Copy)]
struct Setup {
    rocks: &'static [f32],
    sizes: &'static [f32],
    plates: bool,
    spin: f32,
}

const GROWING: Setup = Setup {
    rocks: &[0.0],
    sizes: &SIZES,
    plates: false,
    spin: 0.0,
};
const PLATED: Setup = Setup {
    plates: true,
    ..GROWING
};
const FILE: Setup = Setup {
    rocks: &[90.0, 0.0, -90.0],
    sizes: &[8.0],
    ..GROWING
};
const SPINNING: Setup = Setup {
    sizes: &[14.0],
    spin: 0.7,
    ..GROWING
};

/// One lane since its rock was set up.
#[derive(Clone, Default)]
struct Lane {
    tag: u32,
    size: f32,
    shots: u32,
    /// Plates the first slug to meet them struck before the rock. A lance is
    /// often charged when its lane is set up, and that slug is past the place
    /// of the plates before they stand.
    face: BTreeSet<Entity>,
    first_slug: Option<Entity>,
    /// Plates struck behind it, and the shot that struck the first.
    back: BTreeSet<Entity>,
    through: Option<u32>,
}

/// One rock that is done with.
struct Row {
    size: f32,
    through: Option<u32>,
    first_face: usize,
    back: usize,
    /// Share of the first rock that was cut away.
    gone: f32,
}

#[derive(Resource, Default)]
struct Cores {
    lanes: [Lane; LANES],
    /// The rocks of this act.
    rows: Vec<Row>,
    /// Mean shots through one small rock at rest, kept for the later acts.
    small: f32,
    middle: f32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Cores>();
            app.add_observer(count_the_shot);
            app.add_observer(count_the_plate);
        })
        .hold("four lances", 8.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(900.0, 1_200.0, 1_700.0), Meters3::ZERO);
        })
        .act("rocks that grow", 100.0, |world, _| core(world, GROWING))
        .enter(|world| set_up_all(world, GROWING))
        .check("a rock shields the hull until it is cored", |world| {
            let small = mean_shots(world, SIZES[0]);
            let middle = mean_shots(world, SIZES[1]);
            let large = mean_shots(world, SIZES[2]);
            let mut cores = world.resource_mut::<Cores>();
            cores.small = small;
            cores.middle = middle;
            let least = cores.rows.iter().filter_map(|row| row.through).min();
            let read = format!(
                "{} rocks, shots to the hull by size {small:.1}, {middle:.1}, {large:.1}, \
                 the least {least:?}",
                cores.rows.len()
            );
            mark(world, read.clone());
            let ok = least.is_some_and(|least| least >= 2) && small > 0.0 && large > small;
            kit::claim(ok, read)
        })
        .check("slugs rake the hull through the hole", |world| {
            let rows = &world.resource::<Cores>().rows;
            let cored = rows.iter().filter(|row| row.through.is_some()).count();
            let plates: usize = rows.iter().map(|row| row.back).sum();
            let read = format!("{plates} plates struck behind {cored} cored rocks");
            kit::claim(cored >= 6 && plates >= cored * 9, read)
        })
        .act("plates before the rock", 70.0, |world, _| {
            core(world, PLATED)
        })
        .enter(|world| set_up_all(world, PLATED))
        .check(
            "the first slug takes the plates and ends in the rock",
            |world| {
                let cores = world.resource::<Cores>();
                let faces: Vec<usize> = cores.rows.iter().map(|row| row.first_face).collect();
                let early = cores
                    .rows
                    .iter()
                    .filter(|row| row.through == Some(1))
                    .count();
                let read = format!("plates struck by each first shot {faces:?}, {early} went on");
                let ok = faces.len() >= 4
                    && faces.iter().all(|struck| *struck == FACE_PLATES)
                    && early == 0;
                kit::claim(ok, read)
            },
        )
        .act("three rocks in a file", 80.0, |world, _| core(world, FILE))
        .enter(|world| set_up_all(world, FILE))
        .check("a file of rocks takes more shots than one", |world| {
            let file = mean_shots(world, SIZES[0]);
            let cores = world.resource::<Cores>();
            let read = format!(
                "{file:.1} shots through a file, {:.1} through one, {} files",
                cores.small,
                cores.rows.len()
            );
            kit::claim(cores.rows.len() >= 4 && file > cores.small, read)
        })
        .act("rocks that spin", 60.0, |world, _| core(world, SPINNING))
        .enter(|world| set_up_all(world, SPINNING))
        .check("a rock that spins is cut from all sides", |world| {
            // The rocks that still stand count as well.
            for lane in 0..LANES {
                close_the_lane(world, lane);
            }
            let cores = world.resource::<Cores>();
            let gone: Vec<f32> = cores.rows.iter().map(|row| row.gone).collect();
            let through: Vec<u32> = cores.rows.iter().filter_map(|row| row.through).collect();
            let read = format!(
                "share cut away {gone:.2?}, through after {through:?} shots, {:.1} when still",
                cores.middle
            );
            let most = gone.iter().copied().fold(0.0, f32::max);
            kit::claim(gone.len() >= LANES && most > 0.1, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn on_the_line(lane: usize, z: f32) -> Meters3 {
    Meters3::new((lane as f32 - 1.5) * LANE, 0.0, z)
}

fn scene(world: &World) -> ScenarioConfig {
    let lances = (0..LANES)
        .map(|lane| {
            kit::lance_hull(
                world,
                &format!("lance_{lane}"),
                kit::LANCES[lane % kit::LANCES.len()],
                on_the_line(lane, MUZZLE),
            )
        })
        .collect();
    kit::void_scene(world, NAME, lances)
}

fn set_up_all(world: &mut World, setup: Setup) {
    world.resource_mut::<Cores>().rows.clear();
    for chunk in kit::all::<With<CarvedChunkMarker>>(world) {
        world.despawn(chunk);
    }
    for lane in 0..LANES {
        set_up(world, lane, setup);
    }
}

/// Clear the lane and stand a new rock and a new hull in it.
fn set_up(world: &mut World, lane: usize, setup: Setup) {
    for prefix in ["face_", "back_"] {
        for hull in kit::hulls_named(world, &format!("{prefix}{lane}_")) {
            world.despawn(hull);
        }
    }
    let middle = on_the_line(lane, 0.0);
    let rocks: Vec<Entity> = kit::all::<Or<(With<AsteroidMarker>, With<CarvedChunkMarker>)>>(world)
        .into_iter()
        .filter(|rock| {
            kit::centre_of(world, *rock).is_some_and(|at| at.distance(middle).get() < LANE / 2.0)
        })
        .collect();
    for rock in rocks {
        world.despawn(rock);
    }
    kit::clear_the_lanes(world);

    let tag = kit::next_number(world);
    let turn = tag as usize;
    let size = setup.sizes[turn % setup.sizes.len()];
    let mut objects = Vec::new();
    for (i, z) in setup.rocks.iter().enumerate() {
        objects.push(kit::rock_of(
            world,
            &rock_id(lane, tag, i),
            KINDS[(turn + i) % KINDS.len()],
            on_the_line(lane, *z),
            Meters(size),
        ));
    }
    objects.push(kit::solid_block(
        world,
        &format!("back_{lane}_{tag}"),
        on_the_line(lane, BACK),
        IVec3::new(3, 3, 6),
    ));
    if setup.plates {
        let plates: Vec<SectionSpec> = (0..FACE_PLATES)
            .map(|i| {
                SectionSpec::new(
                    format!("plate_{i}"),
                    "base/reinforced_hull_section",
                    Vec3::new(0.0, 0.0, -(i as f32)),
                )
            })
            .collect();
        objects.push(kit::built_ship(
            world,
            &format!("face_{lane}_{tag}"),
            Allegiance::Neutral,
            SpaceshipController::None,
            on_the_line(lane, FACE),
            &plates,
        ));
    }
    for object in &objects {
        kit::spawn(world, object);
    }
    world.resource_mut::<Cores>().lanes[lane] = Lane {
        tag,
        size,
        ..default()
    };
}

fn rock_id(lane: usize, tag: u32, i: usize) -> String {
    format!("core_{lane}_{tag}_{i}")
}

/// One frame: every lance fires as fast as it charges, and a lane that is
/// through gets its next rock.
fn core(world: &mut World, setup: Setup) {
    for lane in 0..LANES {
        let state = world.resource::<Cores>().lanes[lane].clone();
        for i in 0..setup.rocks.len() {
            kit::pin_rock(world, &rock_id(lane, state.tag, i), Vec3::Y * setup.spin);
        }
        let Some(hull) = kit::hull_named(world, &format!("lance_{lane}")) else {
            continue;
        };
        // The recoil is taken off, so that the bore stays on the line.
        kit::place(
            world,
            hull,
            on_the_line(lane, MUZZLE),
            Quat::IDENTITY,
            MetersPerSecond3::ZERO,
        );
        kit::pull::<RailgunSectionMarker, _>(world, &[hull], RailgunSectionInput(true));
        let done = state
            .through
            .is_some_and(|through| state.shots >= through + THROUGH);
        if done || state.shots >= ENOUGH {
            close_the_lane(world, lane);
            set_up(world, lane, setup);
        }
    }
}

/// Write down what the lane's rock came to.
fn close_the_lane(world: &mut World, lane: usize) {
    let state = world.resource::<Cores>().lanes[lane].clone();
    // A rock with nothing left is gone altogether.
    let gone = kit::read_rock(world, &rock_id(lane, state.tag, 0)).map_or(1.0, |rock| rock.gone);
    let mut cores = world.resource_mut::<Cores>();
    cores.rows.push(Row {
        size: state.size,
        through: state.through,
        first_face: state.face.len(),
        back: state.back.len(),
        gone,
    });
    mark(
        world,
        format!(
            "lane {lane}, {:.0} m rock: through at {:?} of {} shots, {} plates behind, {gone:.2} gone",
            state.size,
            state.through,
            state.shots,
            state.back.len()
        ),
    );
}

/// The mean shots it took to core a rock of this nominal size in this act.
fn mean_shots(world: &World, size: f32) -> f32 {
    let shots: Vec<u32> = world
        .resource::<Cores>()
        .rows
        .iter()
        .filter(|row| row.size == size)
        .filter_map(|row| row.through)
        .collect();
    shots.iter().sum::<u32>() as f32 / shots.len().max(1) as f32
}

fn count_the_shot(
    shot: On<RailgunFired>,
    parents: Query<&ChildOf>,
    names: Query<&EntityId>,
    mut cores: ResMut<Cores>,
) {
    let hull = parents.get(shot.entity).ok().map(ChildOf::parent);
    let lane = hull.and_then(|hull| lane_in(names.get(hull).ok()?, "lance_"));
    if let Some(lane) = lane {
        cores.lanes[lane].shots += 1;
    }
}

fn count_the_plate(
    hit: On<HealthApplyDamage>,
    slugs: Query<(), With<RailgunSlugProjectileMarker>>,
    plates: Query<&ChildOf, With<SectionMarker>>,
    names: Query<&EntityId>,
    mut cores: ResMut<Cores>,
) {
    let Some(slug) = hit.source.filter(|source| slugs.contains(*source)) else {
        return;
    };
    let Some(name) = plates
        .get(hit.entity)
        .ok()
        .and_then(|parent| names.get(parent.parent()).ok())
    else {
        return;
    };
    if let Some(lane) = lane_in(name, "face_") {
        let lane = &mut cores.lanes[lane];
        if *lane.first_slug.get_or_insert(slug) == slug {
            lane.face.insert(hit.entity);
        }
    } else if let Some(lane) = lane_in(name, "back_") {
        let lane = &mut cores.lanes[lane];
        let shot = lane.shots.max(1);
        lane.back.insert(hit.entity);
        lane.through.get_or_insert(shot);
    }
}

fn lane_in(name: &EntityId, prefix: &str) -> Option<usize> {
    name.0.strip_prefix(prefix)?.split('_').next()?.parse().ok()
}
