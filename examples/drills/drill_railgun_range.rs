//! drill_railgun_range: both lances at growing ranges and target depths.
//!
//! Four lanes fire one shot at a time: each lance of the catalog at strong
//! plates and at another kind. A slug has a power that each plate it crosses
//! takes its health off. The cladding on the open sides of a plate has health
//! of its own and is paid for too, so all that a slug struck has to add up to
//! its power, unless a plate that broke loose stopped it. The range grows to the end of the slug's flight, then the target
//! grows deeper than the slug can go, then it is cut into plates with room
//! between, then it is made wide, and at last it stands out of reach.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::ColliderOf;
use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_railgun_range";
/// The lance of each lane, as an index of `kit::LANCES`, and its plates.
const LANES: [(usize, &str); 4] = [
    (0, "reinforced_hull"),
    (0, "capital_bulkhead"),
    (1, "reinforced_hull"),
    (1, "capital_bulkhead"),
];
const LANE: f32 = 700.0;
/// Seconds from one shot of a lane to the next: the targets stand up, the
/// lance charges, the slug flies, the hits are read.
const ROUND: f32 = 6.0;
/// The ranges, meters. A slug is spent at 18 km.
const RANGES: [f32; 7] = [
    400.0, 1_500.0, 4_000.0, 7_000.0, 10_000.0, 13_000.0, 16_500.0,
];
const DEPTHS: [usize; 7] = [6, 12, 18, 24, 32, 40, 48];
/// How far off its line a slug still pays for a cladding, in cells, to the
/// middle of the cladding: the front of a corner plate of a wide hull is in,
/// the outer side of a plate beside the middle is out.
const CLADDING_REACH: f32 = 1.45;
/// Room between two spaced plates, in cells.
const ROOM: f32 = 7.0;

#[derive(Clone, Copy)]
enum Target {
    /// Plates one behind the other, as one hull.
    Column(usize),
    /// Plates one behind the other, each a hull of its own.
    Spaced(usize),
    /// A hull three by three plates wide and so many deep.
    Wide(usize),
}

impl Target {
    fn plates(self) -> usize {
        match self {
            Target::Column(deep) | Target::Spaced(deep) => deep,
            Target::Wide(deep) => deep * 9,
        }
    }

    fn name(self) -> String {
        match self {
            Target::Column(deep) => format!("column of {deep}"),
            Target::Spaced(deep) => format!("{deep} apart"),
            Target::Wide(deep) => format!("3 by 3 by {deep}"),
        }
    }
}

/// One shot that was read.
struct Shot {
    lane: usize,
    fired: bool,
    /// Plates struck, of how many.
    struck: usize,
    plates: usize,
    /// The health of all it struck, cladding too, and the power it had.
    paid: f32,
    power: f32,
    /// The health of the dearest plate with its cladding: the last layer may
    /// cost more than is left.
    layer: f32,
    /// A plate that broke off its hull stopped the slug: it has no health, so
    /// it is a wall to every round.
    walled: bool,
}

impl Shot {
    /// The slug went through all there was, or it paid with all its power. A
    /// hull with too little left falls to pieces before the slug's next step,
    /// so the last plates may be gone when it gets there.
    fn adds_up(&self) -> bool {
        let left = self.plates.saturating_sub(self.struck) as f32;
        let through = left < self.plates as f32 * DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD;
        self.struck > 0
            && (through || self.walled || self.paid >= self.power * 0.99)
            && self.paid <= self.power * 1.01 + self.layer
    }
}

#[derive(Resource, Default)]
struct Log {
    /// Plates each lane struck since its targets stood up.
    struck: [BTreeSet<Entity>; LANES.len()],
    /// The health of each plate with the cladding a slug on the lane meets,
    /// read as the lance fires: a plate that dies takes its cladding along.
    cost: [BTreeMap<Entity, f32>; LANES.len()],
    fired: [bool; LANES.len()],
    /// A loose piece stood in the slug's way.
    walled: [bool; LANES.len()],
    /// The shots of this act.
    shots: Vec<Shot>,
    penetrated: usize,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Log>();
            app.add_observer(count_the_plate);
            app.add_observer(count_the_shot);
        })
        .hold("four lances", 8.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(0.0, 1_100.0, 1_100.0),
                Meters3::new(0.0, 0.0, -900.0),
            );
        })
        .act("growing range", 84.0, |world, beat| {
            range(world, beat, |n| {
                (RANGES[n % RANGES.len()], Target::Column(12))
            });
        })
        .enter(new_act)
        .check("range takes nothing off the slug", |world| judge(world, 40))
        .act("growing depth", 84.0, |world, beat| {
            range(world, beat, |n| {
                (900.0, Target::Column(DEPTHS[n % DEPTHS.len()]))
            });
        })
        .enter(new_act)
        .check("a slug goes as deep as its power", |world| judge(world, 40))
        .act("plates with room between", 48.0, |world, beat| {
            range(world, beat, |n| {
                (700.0, Target::Spaced([10, 20, 30, 44][n % 4]))
            });
        })
        .enter(new_act)
        .check("room between plates costs no power", |world| {
            judge(world, 24)
        })
        .act("wide hulls", 48.0, |world, beat| {
            range(world, beat, |n| (900.0, Target::Wide([2, 4, 6, 8][n % 4])));
        })
        .enter(new_act)
        .check("a wide hull is paid from the same power", |world| {
            judge(world, 24)
        })
        .act("past the end of the flight", 30.0, |world, beat| {
            range(world, beat, |_| (20_000.0, Target::Column(12)));
        })
        .enter(new_act)
        .check("no slug flies past its end", |world| {
            let log = world.resource::<Log>();
            let fired = log.shots.iter().filter(|shot| shot.fired).count();
            let struck: usize = log.shots.iter().map(|shot| shot.struck).sum();
            let read = format!("{struck} plates struck by {fired} shots at 20 km");
            kit::claim(fired >= 12 && struck == 0, read)
        })
        .check("the lances went through a thousand plates", |world| {
            let penetrated = world.resource::<Log>().penetrated;
            kit::claim(penetrated >= 1_000, format!("{penetrated} plates"))
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn muzzle(lane: usize) -> Meters3 {
    Meters3::new((lane as f32 - 1.5) * LANE, 0.0, 0.0)
}

fn scene(world: &World) -> ScenarioConfig {
    let lances = LANES
        .iter()
        .enumerate()
        .map(|(lane, (lance, _))| {
            kit::lance_hull(
                world,
                &format!("lance_{lane}"),
                kit::LANCES[*lance],
                muzzle(lane),
            )
        })
        .collect();
    kit::void_scene(world, NAME, lances)
}

fn new_act(world: &mut World) {
    let mut log = world.resource_mut::<Log>();
    log.shots.clear();
    log.struck = default();
    log.cost = default();
    log.fired = default();
    log.walled = default();
}

/// One frame of the range. `next` gives the range and the target of round `n`.
fn range(world: &mut World, beat: Beat, next: impl Fn(usize) -> (f32, Target)) {
    let (far, target) = next(beat.count(ROUND) as usize);
    if beat.every(ROUND) {
        set_up(world, far, target);
    }
    let into = beat.t % ROUND;
    for lane in 0..LANES.len() {
        // The recoil is taken off, so that the bore stays on the lane.
        let Some(hull) = kit::hull_named(world, &format!("lance_{lane}")) else {
            continue;
        };
        kit::place(
            world,
            hull,
            muzzle(lane),
            Quat::IDENTITY,
            MetersPerSecond3::ZERO,
        );
        // A tap is enough: the lance ends its charge without the trigger.
        let tap = (1.0..1.3).contains(&into);
        kit::pull::<RailgunSectionMarker, _>(world, &[hull], RailgunSectionInput(tap));
    }
    if kit::moment(beat, ROUND, ROUND - 0.4) {
        read_the_round(world, far, target);
    }
}

fn set_up(world: &mut World, far: f32, target: Target) {
    for hull in kit::hulls_named(world, "mark_") {
        world.despawn(hull);
    }
    kit::clear_the_lanes(world);
    let tag = kit::next_number(world);
    for (lane, (_, plate)) in LANES.iter().enumerate() {
        let part = format!("base/{plate}_section");
        let front = muzzle(lane) + Meters3::new(0.0, 0.0, -far);
        let plate_at = |x: i32, y: i32, deep: usize| {
            SectionSpec::new(
                format!("plate_{x}_{y}_{deep}"),
                part.clone(),
                Vec3::new(x as f32, y as f32, -(deep as f32)),
            )
        };
        let hulls: Vec<(Meters3, Vec<SectionSpec>)> = match target {
            Target::Column(deep) => {
                vec![(front, (0..deep).map(|i| plate_at(0, 0, i)).collect())]
            }
            Target::Spaced(count) => (0..count)
                .map(|i| {
                    let back = Meters::from_engine(i as f32 * ROOM).get();
                    let at = front + Meters3::new(0.0, 0.0, -back);
                    (at, vec![plate_at(0, 0, 0)])
                })
                .collect(),
            Target::Wide(deep) => {
                let plates = (0..deep * 9)
                    .map(|i| plate_at((i % 3) as i32 - 1, (i / 3 % 3) as i32 - 1, i / 9))
                    .collect();
                vec![(front, plates)]
            }
        };
        for (i, (at, plates)) in hulls.iter().enumerate() {
            let hull = kit::built_ship(
                world,
                &format!("mark_{lane}_{tag}_{i}"),
                Allegiance::Neutral,
                SpaceshipController::None,
                *at,
                plates,
            );
            kit::spawn(world, &hull);
        }
    }
    let mut log = world.resource_mut::<Log>();
    log.struck = default();
    log.cost = default();
    log.fired = default();
    log.walled = default();
}

fn read_the_round(world: &mut World, far: f32, target: Target) {
    let mut read = Vec::new();
    for (lane, (lance, _)) in LANES.iter().enumerate() {
        let (power, _) = kit::lance_figures(world, kit::LANCES[*lance]);
        let mut log = world.resource_mut::<Log>();
        let (struck, fired) = (log.struck[lane].len(), log.fired[lane]);
        let walled = log.walled[lane];
        let paid = log.struck[lane]
            .iter()
            .filter_map(|plate| log.cost[lane].get(plate))
            .sum();
        let layer = log.cost[lane].values().copied().fold(0.0, f32::max);
        let plates = target.plates();
        log.penetrated += struck;
        log.shots.push(Shot {
            lane,
            fired,
            struck,
            plates,
            paid,
            power,
            layer,
            walled,
        });
        let wall = if walled {
            ", a loose plate in the way"
        } else {
            ""
        };
        read.push(format!(
            "lane {lane} {struck} of {plates} for {paid:.0} of {power:.0}{wall}"
        ));
    }
    mark(
        world,
        format!("{far:.0} m, {}: {}", target.name(), read.join(", ")),
    );
}

fn count_the_shot(
    shot: On<RailgunFired>,
    parents: Query<&ChildOf>,
    names: Query<&EntityId>,
    plates: Query<(Entity, &Health, &ChildOf), With<SectionMarker>>,
    cladding: Query<(&Health, &ChildOf, &GlobalTransform), With<SectionFixture>>,
    mut log: ResMut<Log>,
) {
    let hull = parents.get(shot.entity).ok().map(ChildOf::parent);
    let Some(lane) = hull.and_then(|hull| lane_in(names.get(hull).ok()?, "lance_")) else {
        return;
    };
    log.fired[lane] = true;
    let of_the_lane = |hull: Entity| {
        names
            .get(hull)
            .is_ok_and(|name| lane_in(name, "mark_") == Some(lane))
    };
    log.cost[lane] = plates
        .iter()
        .filter(|(.., hull)| of_the_lane(hull.parent()))
        .map(|(plate, health, _)| (plate, health.max))
        .collect();
    let axis = muzzle(lane).to_engine().truncate();
    for (health, plate, place) in &cladding {
        if place.translation().truncate().distance(axis) > CLADDING_REACH {
            continue;
        }
        if let Some(cost) = log.cost[lane].get_mut(&plate.parent()) {
            *cost += health.max;
        }
    }
}

/// A hull that falls to pieces hurts itself too; only the slug's hits count.
fn count_the_plate(
    hit: On<HealthApplyDamage>,
    slugs: Query<&Transform, With<RailgunSlugProjectileMarker>>,
    plates: Query<&ChildOf, With<SectionMarker>>,
    bodies: Query<&ColliderOf>,
    loose: Query<(), Or<(With<ShipWreckFragmentMarker>, With<DetachedPieceMarker>)>>,
    names: Query<&EntityId>,
    mut log: ResMut<Log>,
) {
    let Some(slug) = hit.source.and_then(|source| slugs.get(source).ok()) else {
        return;
    };
    let body = bodies.get(hit.entity).map_or(hit.entity, |of| of.body);
    if loose.contains(body) {
        let lane = (0..LANES.len()).min_by_key(|lane| {
            let off = slug.translation.x - muzzle(*lane).to_engine().x;
            off.abs() as i32
        });
        log.walled[lane.expect("the range has lanes")] = true;
        return;
    }
    let hull = plates.get(hit.entity).ok().map(ChildOf::parent);
    if let Some(lane) = hull.and_then(|hull| lane_in(names.get(hull).ok()?, "mark_")) {
        log.struck[lane].insert(hit.entity);
    }
}

fn lane_in(name: &EntityId, prefix: &str) -> Option<usize> {
    name.0.strip_prefix(prefix)?.split('_').next()?.parse().ok()
}

/// Every lane fired in every round, `least` shots in all, and what each slug
/// struck adds up to its power.
fn judge(world: &mut World, least: usize) -> Result<String, String> {
    let log = world.resource::<Log>();
    let fired = log.shots.iter().filter(|shot| shot.fired).count();
    let struck: usize = log.shots.iter().map(|shot| shot.struck).sum();
    let spent = log
        .shots
        .iter()
        .filter(|shot| shot.struck < shot.plates)
        .count();
    let walled = log.shots.iter().filter(|shot| shot.walled).count();
    let off: Vec<String> = log
        .shots
        .iter()
        .filter(|shot| !shot.adds_up())
        .map(|shot| {
            format!(
                "lane {} {} of {} for {:.0} of {:.0}",
                shot.lane, shot.struck, shot.plates, shot.paid, shot.power
            )
        })
        .collect();
    let read = format!(
        "{struck} plates by {fired} of {} shots, {spent} slugs spent, {walled} met a loose plate, \
         off: {off:?}",
        log.shots.len()
    );
    kit::claim(
        fired >= least
            && fired == log.shots.len()
            && off.is_empty()
            && walled * 4 <= log.shots.len(),
        read,
    )
}
