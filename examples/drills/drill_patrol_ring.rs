//! drill_patrol_ring: four patrols on their rings, drawn off and let go.
//!
//! Four crewed ships fly rings of four marks, each round a middle of its own.
//! First nothing disturbs them. Then a crewless bait stands near each ring,
//! round after round: the patrol leaves its ring for it, and when the bait is
//! gone it goes back to its marks. Then the bait runs and pulls the patrol to
//! the end of its leash. At last a bait holds its nose on the patrol, which
//! has to weave out of the line again and again.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_patrol_ring";
const RINGS: usize = 4;
const HULLS: [&str; RINGS] = [
    "base/patrol_picket",
    "base/interceptor",
    "base/raider",
    "base/interceptor",
];
/// From the middle of the field to that of a ring: out of the engage range of
/// the other patrols.
const SPREAD: f32 = 6_000.0;
const RADIUS: f32 = 700.0;
const ENGAGE: Meters = Meters(3_000.0);
const LEASH: Meters = Meters(2_500.0);
/// Seconds for one bait.
const ROUND: f32 = 30.0;
/// Meters per second of a bait that runs.
const FLIGHT: f32 = 110.0;

/// What one patrol did in the act that runs.
#[derive(Clone, Copy, Default)]
struct Watch {
    /// Marks reached.
    marks: u32,
    mark: usize,
    state: Option<AIBehaviorState>,
    /// Times it went into a fight, back to its ring, and into a weave.
    engaged: u32,
    resumed: u32,
    evaded: u32,
    /// The farthest it was from the middle of its ring, meters.
    strayed: f32,
}

#[derive(Resource, Default)]
struct Patrols {
    watch: [Watch; RINGS],
    /// Rounds in which a patrol had let go of a bait it could still see.
    let_go: [u32; RINGS],
}

impl Patrols {
    fn read(&self, what: impl Fn(&Watch) -> u32) -> [u32; RINGS] {
        self.watch.map(|watch| what(&watch))
    }
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Patrols>();
            app.init_resource::<kit::Odometer>();
        })
        .hold("four patrols", 8.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 9_000.0, 12_000.0), Meters3::ZERO);
        })
        .act("round the rings", 90.0, |world, _| watch(world))
        .enter(new_act)
        .check("every patrol flew its marks", |world| {
            let marks = world.resource::<Patrols>().read(|watch| watch.marks);
            let engaged = world.resource::<Patrols>().read(|watch| watch.engaged);
            let odometer = world.resource::<kit::Odometer>();
            let flown: Vec<f32> = (0..RINGS)
                .map(|i| odometer.flown(&format!("patrol_{i}")))
                .collect();
            let read = format!("marks {marks:?}, flown {flown:.0?} m, engaged {engaged:?}");
            let ok = marks.iter().all(|marks| *marks >= 4)
                && flown.iter().all(|flown| *flown > 2_500.0)
                && engaged == [0; RINGS];
            kit::claim(ok, read)
        })
        .act("a bait by each ring", 3.0 * ROUND, |world, beat| {
            watch(world);
            bait(world, beat, 16.0, |i, _| {
                (
                    middle(i) + Meters3::new(0.0, 200.0, -1_600.0),
                    Quat::from_rotation_x(1.5),
                )
            });
        })
        .enter(new_act)
        .check("each bait drew its patrol and let it go", |world| {
            let patrols = world.resource::<Patrols>();
            let engaged = patrols.read(|watch| watch.engaged);
            let resumed = patrols.read(|watch| watch.resumed);
            let marks = patrols.read(|watch| watch.marks);
            let read = format!("engaged {engaged:?}, resumed {resumed:?}, marks {marks:?}");
            let ok = engaged.iter().all(|times| *times >= 3)
                && resumed.iter().all(|times| *times >= 3)
                && marks.iter().all(|marks| *marks >= 1);
            kit::claim(ok, read)
        })
        .act("to the end of the leash", 2.0 * ROUND, |world, beat| {
            watch(world);
            bait(world, beat, ROUND - 1.0, |i, into| {
                let out = 1_600.0 + into * FLIGHT;
                let way = if i % 2 == 0 { -1.0 } else { 1.0 };
                (
                    middle(i) + Meters3::new(way * out, 150.0, 0.0),
                    Quat::from_rotation_x(1.5),
                )
            });
            if kit::moment(beat, ROUND, ROUND - 1.5) {
                look_at_the_leash(world);
            }
        })
        .enter(new_act)
        .check("a patrol leaves a bait that runs", |world| {
            let patrols = world.resource::<Patrols>();
            let strayed = patrols.watch.map(|watch| watch.strayed);
            let resumed = patrols.read(|watch| watch.resumed);
            let read = format!(
                "strayed {strayed:.0?} m, back on the ring {resumed:?} times, let go {:?}",
                patrols.let_go
            );
            let pulled = strayed.iter().filter(|far| **far > LEASH.get()).count();
            let ok = pulled >= 3
                && strayed.iter().all(|far| *far < LEASH.get() * 2.0)
                && patrols
                    .let_go
                    .iter()
                    .zip(strayed)
                    .all(|(let_go, far)| *let_go >= 1 || far <= LEASH.get());
            kit::claim(ok, read)
        })
        .act("a nose on the patrol", 60.0, |world, beat| {
            watch(world);
            aim_at_the_patrols(world, beat);
        })
        .enter(new_act)
        .check("a patrol weaves when it is aimed at", |world| {
            let evaded = world.resource::<Patrols>().read(|watch| watch.evaded);
            let read = format!("weaves by patrol {evaded:?}");
            kit::claim(evaded.iter().all(|times| *times >= 2), read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn middle(i: usize) -> Meters3 {
    let x = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
    let z = if i < 2 { -1.0 } else { 1.0 };
    Meters3::new(x * SPREAD, 0.0, z * SPREAD)
}

fn scene(world: &World) -> ScenarioConfig {
    let patrols = HULLS
        .iter()
        .enumerate()
        .map(|(i, hull)| {
            let marks = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z]
                .map(|way| middle(i) + Meters3(way * RADIUS))
                .to_vec();
            kit::ship(
                &format!("patrol_{i}"),
                hull,
                Some(Allegiance::Enemy),
                SpaceshipController::AI(AIControllerConfig {
                    patrol: marks,
                    leash: Some(LEASH),
                    engage_range: Some(ENGAGE),
                    // Small, so that a mark is a place and not a region.
                    waypoint_slack: Some(Meters(80.0)),
                    arrival_standoff: Some(Meters(40.0)),
                    ..default()
                }),
                middle(i),
            )
        })
        .collect();
    kit::void_scene(world, NAME, patrols)
}

fn new_act(world: &mut World) {
    world.insert_resource(Patrols::default());
    for bait in kit::hulls_named(world, "bait_") {
        world.despawn(bait);
    }
}

/// Write down every change of state and every mark reached.
fn watch(world: &mut World) {
    for i in 0..RINGS {
        let name = format!("patrol_{i}");
        let Some(hull) = kit::hull_named(world, &name) else {
            continue;
        };
        kit::log_the_way(world, hull, &name);
        let (Some(state), Some(mark), Some(at)) = (
            world.get::<AIBehaviorState>(hull).copied(),
            world.get::<AIPatrolRoute>(hull).map(|route| route.current),
            kit::centre_of(world, hull),
        ) else {
            continue;
        };
        let watch = &mut world.resource_mut::<Patrols>().watch[i];
        if let Some(last) = watch.state {
            let fights = |state| state != AIBehaviorState::Patrol;
            if watch.mark != mark {
                watch.marks += 1;
            }
            watch.engaged += u32::from(!fights(last) && fights(state));
            watch.resumed += u32::from(fights(last) && !fights(state));
            watch.evaded +=
                u32::from(last != AIBehaviorState::Evade && state == AIBehaviorState::Evade);
        }
        watch.state = Some(state);
        watch.mark = mark;
        watch.strayed = watch.strayed.max(at.distance(middle(i)).get());
    }
}

/// One crewless bait by each ring from 1 s into a round until `until`. `pose`
/// gives its place and turn for ring `i` so many seconds into the round. The
/// picket's torpedo fells a bait in one blow, so a new one takes its place.
fn bait(world: &mut World, beat: Beat, until: f32, pose: impl Fn(usize, f32) -> (Meters3, Quat)) {
    let into = beat.t % ROUND;
    if (1.0..until).contains(&into) {
        for i in 0..RINGS {
            if kit::hulls_named(world, &format!("bait_{i}_")).is_empty() {
                let (at, _) = pose(i, into);
                spawn_bait(world, i, at);
            }
        }
    }
    if kit::moment(beat, ROUND, until) {
        for bait in kit::hulls_named(world, "bait_") {
            world.despawn(bait);
        }
        let patrols = world.resource::<Patrols>();
        let engaged = patrols.read(|watch| watch.engaged);
        mark(world, format!("engaged so far {engaged:?}"));
    }
    for i in 0..RINGS {
        for bait in kit::hulls_named(world, &format!("bait_{i}_")) {
            let (at, turn) = pose(i, into);
            kit::place(world, bait, at, turn, MetersPerSecond3::ZERO);
            // It is shot at and has to last.
            kit::heal(world, bait);
        }
    }
}

/// Crewless, on the side the patrols fight.
fn spawn_bait(world: &mut World, i: usize, at: Meters3) {
    let n = kit::next_number(world);
    let bait = kit::ship(
        &format!("bait_{i}_{n}"),
        "base/light_freighter",
        Some(Allegiance::Player),
        SpaceshipController::None,
        at,
    );
    kit::spawn(world, &bait);
}

/// Near the end of a round: has the patrol gone back to its marks while the
/// bait still stands inside its engage range?
fn look_at_the_leash(world: &mut World) {
    let mut gaps = Vec::new();
    for i in 0..RINGS {
        let patrol = kit::hull_named(world, &format!("patrol_{i}"));
        let bait = kit::hulls_named(world, &format!("bait_{i}_")).pop();
        let (Some(patrol), Some(bait)) = (patrol, bait) else {
            continue;
        };
        let gap = kit::gap_between(world, patrol, bait);
        let calm = world.get::<AIBehaviorState>(patrol) == Some(&AIBehaviorState::Patrol);
        world.resource_mut::<Patrols>().let_go[i] += u32::from(calm);
        gaps.push(format!(
            "{gap:.0} m {}",
            if calm { "calm" } else { "in a fight" }
        ));
    }
    mark(world, gaps.join(", "));
}

/// A bait in the middle of each ring that turns its nose after the patrol.
fn aim_at_the_patrols(world: &mut World, beat: Beat) {
    if beat.frame == 1 {
        for i in 0..RINGS {
            spawn_bait(world, i, middle(i));
        }
    }
    for i in 0..RINGS {
        let Some(patrol) = kit::hull_named(world, &format!("patrol_{i}")) else {
            continue;
        };
        let Some(target) = kit::centre_of(world, patrol) else {
            continue;
        };
        let way = (target.get() - middle(i).get()).normalize_or(Vec3::X);
        let turn = Quat::from_rotation_arc(Vec3::NEG_Z, way);
        for bait in kit::hulls_named(world, &format!("bait_{i}_")) {
            kit::place(world, bait, middle(i), turn, MetersPerSecond3::ZERO);
            kit::heal(world, bait);
        }
    }
    if beat.every(15.0) {
        let evaded = world.resource::<Patrols>().read(|watch| watch.evaded);
        mark(world, format!("weaves so far {evaded:?}"));
    }
}
