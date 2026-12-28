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

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::ColliderOf;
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
const THROUGH: usize = 3;
const ENOUGH: usize = 40;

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
    ready: bool,
    /// Each slug fired at the current rock, in the order it was fired.
    shots: BTreeMap<Entity, usize>,
    face: BTreeSet<Entity>,
    first_hit_rock: bool,
    /// Plates struck behind it, and the shot that struck the first.
    back: BTreeSet<Entity>,
    through: Option<usize>,
}

/// One rock that is done with.
struct Row {
    size: f32,
    through: Option<usize>,
    first_face: usize,
    first_hit_rock: bool,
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
            app.add_observer(count_the_impact);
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
                let reached_rock = cores.rows.iter().filter(|row| row.first_hit_rock).count();
                let read = format!(
                    "plates struck by each first shot {faces:?}, {reached_rock} hit rock, {early} went on"
                );
                let ok = faces.len() >= 4
                    && faces.iter().all(|struck| *struck == FACE_PLATES)
                    && reached_rock == faces.len()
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
            let through: Vec<usize> = cores.rows.iter().filter_map(|row| row.through).collect();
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
    // Releasing the trigger does not cancel a committed charge.
    if let Some(lance) = kit::hull_named(world, &format!("lance_{lane}")) {
        kit::pull::<RailgunSectionMarker, _>(
            world,
            &[lance],
            (RailgunSectionInput(false), RailgunCharge::Ready),
        );
        let slugs: Vec<_> = world
            .query_filtered::<(Entity, &ProjectileOwner), With<RailgunSlugProjectileMarker>>()
            .iter(world)
            .filter_map(|(slug, owner)| (owner.0 == lance).then_some(slug))
            .collect();
        for slug in slugs {
            world.despawn(slug);
        }
    }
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

fn lane_is_ready(world: &mut World, lane: usize, tag: u32, setup: Setup) -> bool {
    if (0..setup.rocks.len()).any(|i| kit::rock_named(world, &rock_id(lane, tag, i)).is_none()) {
        return false;
    }
    let Some(back) = kit::hull_named(world, &format!("back_{lane}_{tag}")) else {
        return false;
    };
    if kit::parts_of::<ColliderOf>(world, back).is_empty() {
        return false;
    }
    !setup.plates
        || kit::hull_named(world, &format!("face_{lane}_{tag}"))
            .is_some_and(|face| kit::parts_of::<ColliderOf>(world, face).len() == FACE_PLATES)
}

/// One frame: every lance fires as fast as it charges, and a lane that is
/// through gets its next rock.
fn core(world: &mut World, setup: Setup) {
    for lane in 0..LANES {
        let (tag, shots, through, ready) = {
            let state = &world.resource::<Cores>().lanes[lane];
            (state.tag, state.shots.len(), state.through, state.ready)
        };
        if through.is_some_and(|first| shots >= first + THROUGH) || shots >= ENOUGH {
            close_the_lane(world, lane);
            set_up(world, lane, setup);
            continue;
        }
        if !ready {
            if !lane_is_ready(world, lane, tag, setup) {
                continue;
            }
            world.resource_mut::<Cores>().lanes[lane].ready = true;
        }
        for i in 0..setup.rocks.len() {
            kit::pin_rock(world, &rock_id(lane, tag, i), Vec3::Y * setup.spin);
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
        first_hit_rock: state.first_hit_rock,
        back: state.back.len(),
        gone,
    });
    mark(
        world,
        format!(
            "lane {lane}, {:.0} m rock: through at {:?} of {} shots, {} plates behind, {gone:.2} gone",
            state.size,
            state.through,
            state.shots.len(),
            state.back.len()
        ),
    );
}

/// The mean shots it took to core a rock of this nominal size in this act.
fn mean_shots(world: &World, size: f32) -> f32 {
    let shots: Vec<usize> = world
        .resource::<Cores>()
        .rows
        .iter()
        .filter(|row| row.size == size)
        .filter_map(|row| row.through)
        .collect();
    shots.iter().sum::<usize>() as f32 / shots.len().max(1) as f32
}

fn count_the_shot(
    added: On<Add<RailgunSlugProjectileMarker>>,
    mut commands: Commands,
    owners: Query<&ProjectileOwner>,
    names: Query<&EntityId>,
    mut cores: ResMut<Cores>,
) {
    let Some(lane) = owners
        .get(added.entity)
        .ok()
        .and_then(|owner| lane_in(names.get(owner.0).ok()?, "lance_"))
    else {
        return;
    };
    let state = &mut cores.lanes[lane];
    let slug = added.entity;
    if !state.ready {
        debug!("Discarded slug {slug:?} while staging lane {lane}");
        commands.entity(slug).try_despawn();
        return;
    }
    let number = state.shots.len() + 1;
    state.shots.insert(slug, number);
    if number == 1 {
        debug!("First slug {slug:?} in lane {lane}, fixture {}", state.tag);
    }
}

fn count_the_impact(
    hit: On<SurfaceImpact>,
    owners: Query<&ProjectileOwner, With<RailgunSlugProjectileMarker>>,
    bodies: Query<&ColliderOf>,
    names: Query<&EntityId>,
    rocks: Query<(), With<AsteroidMarker>>,
    plates: Query<(), With<SectionMarker>>,
    mut cores: ResMut<Cores>,
) {
    let Some(slug) = hit.source else {
        return;
    };
    let Some(lane) = owners
        .get(slug)
        .ok()
        .and_then(|owner| lane_in(names.get(owner.0).ok()?, "lance_"))
    else {
        return;
    };
    let state = &mut cores.lanes[lane];
    let Some(&shot) = state.shots.get(&slug) else {
        return;
    };
    let body = bodies
        .get(hit.entity)
        .map_or(hit.entity, |collider| collider.body);
    let Ok(name) = names.get(body) else {
        return;
    };
    if shot == 1 && rocks.contains(body) && name.0 == rock_id(lane, state.tag, 0) {
        state.first_hit_rock = true;
    } else if plates.contains(hit.entity) {
        if shot == 1 && name.0 == format!("face_{lane}_{}", state.tag) {
            state.face.insert(hit.entity);
        } else if name.0 == format!("back_{lane}_{}", state.tag) {
            state.back.insert(hit.entity);
            state.through = Some(state.through.map_or(shot, |first| first.min(shot)));
        }
    }
}

fn lane_in(name: &EntityId, prefix: &str) -> Option<usize> {
    name.0.strip_prefix(prefix)?.split('_').next()?.parse().ok()
}
