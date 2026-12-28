//! drill_autopilot_minefield: autopilot legs through rocks that move.
//!
//! Six hulls cross a cloud of rocks from side to side, the player on the chart
//! GOTO and five AI ships on move orders, with a small avoid margin so that
//! they go between the rocks and not about the cloud. The rocks stand, then
//! drift, then stream across the lanes; a rock that leaves the cloud comes
//! back in on the other side, so it never thins. Legs, detour corners and
//! touches are counted for each act.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeSet;

use avian3d::prelude::{ContactGraph, LinearVelocity, Position};
use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_autopilot_minefield";
const FIELD: IVec3 = IVec3::new(8, 5, 8);
const PITCH: Meters = Meters(420.0);
const RADIUS: Meters = Meters(8.0);
/// Daylight a hull keeps to a rock.
const MARGIN: Meters = Meters(50.0);
/// Where the legs end, before and behind the cloud.
const END: f32 = 2_300.0;
/// The arrival standoff of every hull, and how near its mark one has to stop.
const STANDOFF: Meters = Meters(100.0);
const NEAR: f32 = 400.0;
const PILOTS: usize = 5;
const HULLS: [&str; PILOTS] = [
    "base/patrol_picket",
    "base/interceptor",
    "base/light_freighter",
    "base/mining_tug",
    "base/raider",
];

/// What the legs came to, over one act.
#[derive(Clone, Default)]
struct Tally {
    legs: u32,
    strayed: u32,
    corners: u32,
}

#[derive(Resource, Default)]
struct Field {
    now: Tally,
    /// The side each hull flies to, and whether it holds a corner.
    far: [bool; PILOTS + 1],
    bent: [bool; PILOTS + 1],
    orders: u32,
    /// Pairs of hull and rock in contact, and how often one began.
    touching: BTreeSet<(Entity, Entity)>,
    touches: u32,
    /// Rocks brought back in on the other side.
    wrapped: u32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Field>();
            app.add_systems(FixedLast, count_the_touches);
        })
        .hold("the cloud stands", 10.0)
        .enter(|world| {
            pose_camera(
                world,
                Meters3::new(2_600.0, 1_800.0, 2_600.0),
                Meters3::ZERO,
            );
            if let Some(player) = the_player(world) {
                world.entity_mut(player).insert((
                    FlightAvoidMargin(MARGIN.to_engine()),
                    FlightArrivalStandoff(STANDOFF.to_engine()),
                ));
            }
        })
        .check("the cloud is dense", |world| {
            let rocks = kit::count::<With<AsteroidMarker>>(world);
            kit::claim(rocks >= 300, format!("{rocks} rocks"))
        })
        .act("rocks at rest", 100.0, |world, beat| {
            fly_the_legs(world, beat);
        })
        .enter(|world| stream(world, 0.0))
        .check("legs through still rocks", |world| read_the_legs(world, 12))
        .act("rocks that drift", 100.0, |world, beat| {
            fly_the_legs(world, beat);
            wrap(world);
        })
        .enter(|world| stream(world, 12.0))
        .check("legs through drifting rocks", |world| {
            read_the_legs(world, 12)
        })
        .act("rocks that stream", 120.0, |world, beat| {
            fly_the_legs(world, beat);
            wrap(world);
        })
        .enter(|world| stream(world, 40.0))
        // The pilots fly many corners round these: a leg takes longer.
        .check("legs through streaming rocks", |world| {
            read_the_legs(world, 8)
        })
        .check("the cloud never thinned", |world| {
            let wrapped = world.resource::<Field>().wrapped;
            let outside = world
                .query_filtered::<&Position, With<AsteroidMarker>>()
                .iter(world)
                .filter(|at| (at.0.abs() - half_field()).max_element() > 20.0)
                .count();
            let read = format!("{wrapped} rocks came round, {outside} are outside");
            kit::claim(wrapped > 100 && outside == 0, read)
        })
        .check("every hull came through", |world| {
            let hulls = kit::count::<With<SpaceshipRootMarker>>(world);
            let flying = (0..=PILOTS)
                .filter(|&i| pilot(world, i).is_some_and(|hull| kit::fights_on(world, hull)))
                .count();
            let touches = world.resource::<Field>().touches;
            let read = format!("{flying} fly of {hulls} hulls, {touches} touches of a rock");
            kit::claim(flying == PILOTS + 1, read)
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = kit::rock_block(world, "rock_", FIELD, PITCH, RADIUS, 0.0, Meters::ZERO);
    objects.push(kit::player_ship("pilot_0", "base/patrol_picket", start(0)));
    for (i, design) in HULLS.iter().enumerate() {
        objects.push(kit::ship(
            &format!("pilot_{}", i + 1),
            design,
            Some(Allegiance::Player),
            SpaceshipController::AI(AIControllerConfig {
                avoid_margin: Some(MARGIN),
                arrival_standoff: Some(STANDOFF),
                ..default()
            }),
            start(i + 1),
        ));
    }
    kit::void_scene(world, NAME, objects)
}

/// Lanes 500 m apart, so that the hulls meet rocks and not each other.
fn lane(i: usize) -> Vec2 {
    Vec2::new(
        (i % 3) as f32 * 500.0 - 500.0,
        (i / 3) as f32 * 500.0 - 250.0,
    )
}

fn end(i: usize, far: bool) -> Meters3 {
    let lane = lane(i);
    Meters3::new(lane.x, lane.y, if far { -END } else { END })
}

fn start(i: usize) -> Meters3 {
    end(i, false)
}

/// Half the size of the cloud, in engine units, with a margin.
fn half_field() -> Vec3 {
    FIELD.as_vec3() * PITCH.to_engine() / 2.0
}

fn pilot(world: &mut World, i: usize) -> Option<Entity> {
    kit::hull_named(world, &format!("pilot_{i}"))
}

/// Set every rock moving across the lanes at up to `speed`, and begin a new
/// tally.
fn stream(world: &mut World, speed: f32) {
    let mut rocks = world.query_filtered::<&mut LinearVelocity, With<AsteroidMarker>>();
    for (n, mut velocity) in rocks.iter_mut(world).enumerate() {
        let n = n as u32;
        let side = if n.is_multiple_of(2) { 1.0 } else { -1.0 };
        let way = Vec3::new(side, 0.4 * (kit::dice(n, 21) - 0.5), 0.0);
        let pace = speed * (0.4 + 0.6 * kit::dice(n, 22));
        velocity.0 = MetersPerSecond3(way * pace).to_engine();
    }
    world.resource_mut::<Field>().now = Tally::default();
}

/// Bring a rock that left the cloud back in on the other side.
fn wrap(world: &mut World) {
    let half = half_field();
    let mut wrapped = 0;
    let mut rocks = world.query_filtered::<&mut Position, With<AsteroidMarker>>();
    for mut at in rocks.iter_mut(world) {
        let out = (at.0.abs() - half).cmpgt(Vec3::ZERO);
        if out.any() {
            let inside = at.0.signum() * -half * 0.99;
            at.0 = Vec3::select(out, inside, at.0);
            wrapped += 1;
        }
    }
    world.resource_mut::<Field>().wrapped += wrapped;
}

/// Send each hull that is at rest to the other end of its lane.
fn fly_the_legs(world: &mut World, beat: Beat) {
    for i in 0..=PILOTS {
        let Some(hull) = pilot(world, i) else {
            continue;
        };
        let corner = world
            .get::<Autopilot>(hull)
            .is_some_and(|autopilot| autopilot.detour.is_some());
        let mut field = world.resource_mut::<Field>();
        field.now.corners += u32::from(corner && !field.bent[i]);
        field.bent[i] = corner;
        if !beat.every(0.5) || flying(world, i, hull) {
            continue;
        }
        let far = world.resource::<Field>().far[i];
        let from = end(i, far);
        let gap = kit::centre_of(world, hull).map_or(f32::MAX, |at| at.distance(from).get());
        let mut field = world.resource_mut::<Field>();
        // The first leg starts from where the hull was put.
        if field.orders > PILOTS as u32 {
            field.now.legs += 1;
            field.now.strayed += u32::from(gap > NEAR);
        }
        field.orders += 1;
        field.far[i] = !far;
        send(world, i, hull, end(i, !far));
    }
}

fn flying(world: &World, i: usize, hull: Entity) -> bool {
    if i == 0 {
        return world.get::<Autopilot>(hull).is_some();
    }
    world.get::<ShipHelmOrder>(hull).is_some() && world.get::<ShipOrderReported>(hull).is_none()
}

/// The player goes by the GOTO its chart sets, the others by a move order.
fn send(world: &mut World, i: usize, hull: Entity, to: Meters3) {
    if i == 0 {
        world
            .entity_mut(hull)
            .insert(Autopilot::engage(AutopilotAction::GotoPos {
                position: to.to_engine(),
            }));
        return;
    }
    kit::helm(
        world,
        hull,
        &format!("leg_{i}"),
        ShipOrderDirective::Move {
            position: to.to_engine(),
            arrival_standoff: Some(STANDOFF.to_engine()),
        },
    );
}

/// Count each contact between a hull and a rock once, as it begins.
fn count_the_touches(
    graph: Res<ContactGraph>,
    rocks: Query<(), With<AsteroidMarker>>,
    hulls: Query<(), With<SpaceshipRootMarker>>,
    mut field: ResMut<Field>,
) {
    let touching: BTreeSet<(Entity, Entity)> = graph
        .iter_active_touching()
        .filter_map(|contact| Some((contact.body1?, contact.body2?)))
        .filter_map(|(one, two)| {
            if hulls.contains(one) && rocks.contains(two) {
                Some((one, two))
            } else if hulls.contains(two) && rocks.contains(one) {
                Some((two, one))
            } else {
                None
            }
        })
        .collect();
    let begun = touching.difference(&field.touching).count() as u32;
    field.touches += begun;
    field.touching = touching;
}

/// At least `least` legs were flown, each to its mark, and rocks bent some.
fn read_the_legs(world: &mut World, least: u32) -> Result<String, String> {
    let field = world.resource::<Field>();
    let (tally, touches) = (field.now.clone(), field.touches);
    let read = format!(
        "{} legs, {} ended off their mark, {} corners flown, {touches} touches so far",
        tally.legs, tally.strayed, tally.corners
    );
    mark(world, read.clone());
    kit::claim(
        tally.legs >= least && tally.strayed == 0 && tally.corners > 0,
        read,
    )
}
