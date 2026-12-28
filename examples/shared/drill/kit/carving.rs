//! Guns on rocks: gunships that hold their fire on chosen points of a rock,
//! and the readings that tell a hole from a dent.
//!
//! Every depth here is read off the surface a round meets, the rock's
//! collider, against its pristine field, along a line towards the rock's
//! centre, in METERS.

use avian3d::prelude::{AngularVelocity, Collider, LinearVelocity, Position, Rotation};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use nova_protocol::prelude::*;

use super::{hulls_named, pdc_battery, rock, shell_point, turned};

/// The guns one gunship carries.
pub const GUNS: usize = 4;

/// A gunship at `position` whose guns look at `middle`, rolled by `roll` about
/// that line. Nobody is aboard, so only the drill writes its triggers.
pub fn gunship(
    world: &World,
    id: &str,
    position: Meters3,
    middle: Meters3,
    roll: f32,
) -> ScenarioObjectConfig {
    turned(
        pdc_battery(
            world,
            id,
            Allegiance::Neutral,
            SpaceshipController::None,
            position,
            GUNS,
        ),
        guns_towards(position, middle, roll),
    )
}

/// The rotation that turns a gunship's guns (+Y) from `position` at `middle`.
pub fn guns_towards(position: Meters3, middle: Meters3, roll: f32) -> Quat {
    let line = (middle.get() - position.get()).normalize();
    Quat::from_axis_angle(line, roll) * Quat::from_rotation_arc(Vec3::Y, line)
}

/// Put `hull` at `position` with its guns on `middle`, at rest.
pub fn place_gunship(
    world: &mut World,
    hull: Entity,
    position: Meters3,
    middle: Meters3,
    roll: f32,
) {
    let rotation = guns_towards(position, middle, roll);
    let at = position.to_engine();
    let mut hull = world.entity_mut(hull);
    hull.insert((
        Position(at),
        Rotation(rotation),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    if let Some(mut transform) = hull.get_mut::<Transform>() {
        transform.translation = at;
        transform.rotation = rotation;
    }
}

/// Hold the guns of every hull whose id starts with `prefix` on what `aim`
/// says for (hull, gun), in engine units. `None` holds that gun's fire.
pub fn fire_guns(world: &mut World, prefix: &str, aim: impl Fn(usize, usize) -> Option<Vec3>) {
    aim_guns(world, prefix, |hull, gun| {
        aim(hull, gun).map(|at| (at, true))
    });
}

/// [`fire_guns`] with the trigger beside each aim: a gun that is to fire in
/// short bursts has to follow its target in between, or it never gets there.
pub fn aim_guns(
    world: &mut World,
    prefix: &str,
    aim: impl Fn(usize, usize) -> Option<(Vec3, bool)>,
) {
    let hulls = hulls_named(world, prefix);
    let mut next = vec![0usize; hulls.len()];
    let mut mounts = world.query_filtered::<(
        &ChildOf,
        &mut TurretSectionInput,
        &mut TurretSectionTargetInput,
    ), With<TurretSectionMarker>>();
    for (parent, mut trigger, mut target) in mounts.iter_mut(world) {
        let Some(hull) = hulls.iter().position(|hull| *hull == parent.parent()) else {
            continue;
        };
        let at = aim(hull, next[hull]);
        next[hull] += 1;
        trigger.0 = at.is_some_and(|(_, fire)| fire);
        target.0 = at.map(|(at, _)| at);
    }
}

/// A still rock of the stock `kind` (`rock`, `metal`, `ice`, `carbon`).
pub fn rock_of(
    world: &World,
    id: &str,
    kind: &str,
    position: Meters3,
    radius: Meters,
) -> ScenarioObjectConfig {
    let mut rock = rock(world, id, position, radius, MetersPerSecond3::ZERO);
    if let ScenarioObjectKind::Asteroid(config) = &mut rock.kind {
        config.design = format!("base/{kind}").as_str().into();
        config.kind = kind.into();
    }
    rock
}

/// The root and the drawn node of the rock `id`, while it stands.
pub fn rock_named(world: &mut World, id: &str) -> Option<(Entity, Entity)> {
    let root = world
        .query_filtered::<(Entity, &EntityId), With<AsteroidMarker>>()
        .iter(world)
        .find(|(_, name)| name.0 == id)?
        .0;
    let node = world
        .query_filtered::<(Entity, &ChildOf), With<DamageMarks>>()
        .iter(world)
        .find(|(_, parent)| parent.parent() == root)?
        .0;
    Some((root, node))
}

/// Hold the rock `id` in place, turning at `spin` radians per second.
pub fn pin_rock(world: &mut World, id: &str, spin: Vec3) {
    if let Some((root, _)) = rock_named(world, id) {
        world
            .entity_mut(root)
            .insert((LinearVelocity::ZERO, AngularVelocity(spin)));
    }
}

/// `count` directions spread evenly over a sphere.
pub fn spread(count: usize) -> Vec<Vec3> {
    (0..count)
        .map(|i| shell_point(i as u32, count as u32, Meters(1.0)).get())
        .map(Vec3::normalize)
        .collect()
}

/// How far from the centre `field` is still solid along `direction`, in unit
/// space: the outermost surface a line towards the centre meets.
pub fn outermost(field: &SignedField, direction: Vec3) -> f32 {
    let step = field.cell_size() * 0.1;
    let mut at = field.half_extent() * 1.7;
    while at > 0.0 && field.value_at(direction * at) > 0.0 {
        at -= step;
    }
    at.max(0.0)
}

/// Where the pristine surface of the rock `id` stands along `direction` of the
/// rock's own frame, in engine units of the world; `None` before its first hit
/// built a field, and then the caller aims at the centre.
pub fn skin_point(world: &mut World, id: &str, direction: Vec3) -> Option<Vec3> {
    let (_, node) = rock_named(world, id)?;
    let frame = *world.get::<GlobalTransform>(node)?;
    let reach = world
        .get::<AsteroidField>(node)
        .map_or(0.0, |field| outermost(field.pristine(), direction));
    Some(frame.transform_point(direction * reach))
}

/// How deep the rock `id` is dug along `direction`, meters.
pub fn depth(world: &mut World, id: &str, direction: Vec3) -> Option<f32> {
    let (_, node) = rock_named(world, id)?;
    let scale = world.get::<GlobalTransform>(node)?.scale().max_element();
    let field = world.get::<AsteroidField>(node)?;
    let stood = outermost(field.pristine(), direction) * scale;
    let stands = met(world, node, direction)?;
    Some(Meters::from_engine(stood - stands).get())
}

/// How deep the rock `id` is dug along `direction`, meters, with the craters
/// that are not cut yet. A big rock shows a hole up to a second late, and guns
/// that wait to see it dig on through the walls between two holes. The craters
/// alone are not enough: those of guns that stand apart open beside the line.
pub fn dug(world: &mut World, id: &str, direction: Vec3) -> Option<f32> {
    let (_, node) = rock_named(world, id)?;
    let scale = world.get::<GlobalTransform>(node)?.scale().max_element();
    let stood = outermost(world.get::<AsteroidField>(node)?.pristine(), direction);
    let marks = &world.get::<DamageMarks>(node)?.0;
    let mut stands = stood;
    // Each pass takes the way in past one crater more.
    for _ in 0..marks.len() {
        let here = direction * stands;
        let next = marks
            .iter()
            .filter_map(|mark| {
                let from = here - mark.at;
                // The flat sides of a hollow stand inside its ball.
                let open = 0.85 * mark.radius;
                let inside = open * open - from.length_squared();
                let middle = from.dot(-direction);
                (inside >= 0.0).then(|| (middle * middle + inside).sqrt() - middle)
            })
            .fold(0.0, f32::max);
        if next <= 1.0e-4 {
            break;
        }
        stands -= next;
    }
    let coming = Meters::from_engine((stood - stands) * scale).get();
    Some(depth(world, id, direction)?.max(coming))
}

/// How far from the centre of the rock node `node` a round flying straight in
/// along `direction` lands, in engine units; 0 when it flies through.
pub fn met(world: &World, node: Entity, direction: Vec3) -> Option<f32> {
    let collider = world.get::<Collider>(node)?;
    let ball = collider.shape_scaled().compute_local_bounding_sphere();
    let far = 4.0 * ball.radius;
    let hit = collider.cast_ray(
        Vec3::ZERO,
        Quat::IDENTITY,
        direction * far,
        -direction,
        far,
        false,
    );
    Some(hit.map_or(0.0, |(distance, _)| far - distance))
}

/// What is left of a rock, and how it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct RockReading {
    /// Craters its body remembers.
    pub craters: usize,
    /// Share of the pristine solid that is gone, 0 to 1.
    pub gone: f32,
    /// Triangles drawn.
    pub triangles: usize,
}

/// Read the rock `id`; `None` once it is gone or before its first hit.
pub fn read_rock(world: &mut World, id: &str) -> Option<RockReading> {
    let (_, node) = rock_named(world, id)?;
    let field = world.get::<AsteroidField>(node)?;
    let gone = 1.0 - field.solid().solid_volume() / field.pristine().solid_volume();
    let craters = world.get::<DamageMarks>(node)?.0.len();
    let triangles = drawn_triangles(world, node).len();
    Some(RockReading {
        craters,
        gone,
        triangles,
    })
}

/// The triangles `node` draws, in its own unit space.
fn drawn_triangles(world: &World, node: Entity) -> Vec<[Vec3; 3]> {
    let Some(mesh) = world
        .get::<Mesh3d>(node)
        .and_then(|mesh| world.resource::<Assets<Mesh>>().get(&mesh.0))
    else {
        return Vec::new();
    };
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Vec::new();
    };
    let order: Vec<usize> = mesh
        .indices()
        .map_or_else(|| (0..points.len()).collect(), |list| list.iter().collect());
    order
        .as_chunks::<3>()
        .0
        .iter()
        .map(|corner| corner.map(|k| Vec3::from_array(points[k])))
        .collect()
}

/// How many of `directions` show the rock `id` drawn more than `slack` meters
/// away from the solid a round would meet, and the worst of them.
pub fn drawn_wrong(
    world: &mut World,
    id: &str,
    directions: &[Vec3],
    slack: f32,
) -> Option<(usize, f32)> {
    let (_, node) = rock_named(world, id)?;
    let scale = world.get::<GlobalTransform>(node)?.scale().max_element();
    let triangles = drawn_triangles(world, node);
    let mut wrong = 0;
    let mut worst = 0.0f32;
    for direction in directions {
        let drawn = triangles
            .iter()
            .filter_map(|corners| meets(*corners, *direction))
            .fold(0.0f32, f32::max);
        let off = Meters::from_engine(drawn * scale - met(world, node, *direction)?).get();
        wrong += usize::from(off.abs() > slack);
        if off.abs() > worst.abs() {
            worst = off;
        }
    }
    Some((wrong, worst))
}

/// How far along `direction` from the origin the triangle is met.
fn meets([a, b, c]: [Vec3; 3], direction: Vec3) -> Option<f32> {
    let (e1, e2) = (b - a, c - a);
    let p = direction.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1.0e-12 {
        return None;
    }
    let s = -a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = direction.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0).then_some(t)
}

/// Bore `holes` (directions of the rock's own frame) into the rock `id` until
/// each is `goal` meters deep. Hole `i` belongs to gunship `i % ships`; each
/// ship sits straight over its first unfinished hole, `standoff` from the
/// centre, and moves on when that hole is done. Returns how many are left.
pub fn bore(
    world: &mut World,
    prefix: &str,
    id: &str,
    holes: &[Vec3],
    goal: f32,
    standoff: Meters,
) -> usize {
    let hulls = hulls_named(world, prefix);
    let Some((_, node)) = rock_named(world, id) else {
        fire_guns(world, prefix, |_, _| None);
        return 0;
    };
    let frame = *world
        .get::<GlobalTransform>(node)
        .expect("a rock node has a place");
    let middle = Meters3::from_engine(frame.translation());
    let open: Vec<bool> = holes
        .iter()
        .map(|hole| dug(world, id, *hole).is_none_or(|deep| deep < goal))
        .collect();
    let mut aims = vec![None; hulls.len()];
    for (ship, hull) in hulls.iter().enumerate() {
        let Some(hole) = (ship..holes.len())
            .step_by(hulls.len())
            .find(|hole| open[*hole])
        else {
            continue;
        };
        let line = frame.rotation() * holes[hole];
        let from = middle + Meters3(line * standoff.get());
        place_gunship(world, *hull, from, middle, hole as f32);
        // Straight down the hole, so a round always meets its floor.
        aims[ship] = Some(frame.translation());
    }
    fire_guns(world, prefix, |ship, _| aims[ship]);
    open.iter().filter(|open| **open).count()
}

/// What `holes` came out as: how many are at least `goal` meters deep, and how
/// many of the places halfway between two neighbours still stand (dug less
/// than half as deep).
pub fn count_holes(world: &mut World, id: &str, holes: &[Vec3], goal: f32) -> (usize, usize) {
    let deep = holes
        .iter()
        .filter(|hole| depth(world, id, **hole).is_some_and(|deep| deep >= goal))
        .count();
    let standing = holes
        .iter()
        .enumerate()
        .filter(|(i, hole)| {
            let near = holes
                .iter()
                .enumerate()
                .filter(|(other, _)| other != i)
                .max_by(|a, b| a.1.dot(**hole).total_cmp(&b.1.dot(**hole)))
                .expect("two holes or more")
                .1;
            depth(world, id, (**hole + *near).normalize()).is_some_and(|deep| deep < goal * 0.5)
        })
        .count();
    (deep, standing)
}
