//! The chips each carve throws off a rock.
//!
//! Nothing here is gameplay. Every [`CarveSpew`] on a rock throws chips in the
//! kind's fresh colour off the surface where the carve broke it. That is the
//! same event `nova_gameplay` throws its dust on, so a graze that carved
//! nothing throws nothing. Sparks are `nova_gameplay`'s juice burst, thrown at
//! the round's contact.
//!
//! Headless apps add none of this.

use avian3d::prelude::Collider;
use bevy::{platform::collections::HashMap, prelude::*};
use nova_gameplay::prelude::*;

use super::{
    asteroid::AsteroidMarker,
    asteroid_body::prelude::RockStyle,
    asteroid_kind::prelude::{AsteroidKind, AsteroidKindId},
};

/// The chip marker and the plugin.
pub mod prelude {
    pub use super::{AsteroidImpactPlugin, RockChip};
}

/// How far out from the carve, along the line from the rock's centre, the
/// surface cast for its chips starts, world units. A blast's carve centre
/// stands off the surface; a round's sits on or under it.
const RAY_BACKOFF: f32 = 1.5;

/// Chips a round's carve knocks off, and a warhead's.
const CHIPS_PER_ROUND: u32 = 2;
const CHIPS_PER_CHARGE: u32 = 20;

/// Most chips in flight at once, across every rock.
const MAX_CHIPS: usize = 260;

/// Carves waiting to throw their chips, oldest first: the node, the carve
/// centre in world space and the weapon class.
#[derive(Resource, Default)]
struct RockSpews(Vec<(Entity, Vec3, DamageType)>);

/// A rock chip in flight. Visual only, never saved.
#[derive(Component, Clone, Copy, Debug)]
pub struct RockChip {
    velocity: Vec3,
    spin: Vec3,
    age: f32,
    life: f32,
    size: f32,
}

/// The shared chip mesh and one material per kind.
#[derive(Resource, Default)]
struct RockChipArt {
    mesh: Option<Handle<Mesh>>,
    materials: HashMap<AsteroidKindId, Handle<StandardMaterial>>,
    /// Carves that threw chips, for the chip seed stream.
    landed: u32,
}

/// Queue the chips of a carve on a rock node.
fn record_rock_spew(
    spew: On<CarveSpew>,
    q_nodes: Query<&ChildOf, With<DamageMarks>>,
    q_roots: Query<(), With<AsteroidMarker>>,
    mut spews: ResMut<RockSpews>,
) {
    let Ok(ChildOf(root)) = q_nodes.get(spew.entity) else {
        return;
    };
    if q_roots.contains(*root) {
        spews.0.push((spew.entity, spew.at, spew.kind));
    }
}

/// Throw the chips of every queued carve off the rock's surface where it broke
/// it.
fn throw_rock_spews(
    mut commands: Commands,
    mut spews: ResMut<RockSpews>,
    q_nodes: Query<(&Collider, &GlobalTransform, &ChildOf)>,
    q_roots: Query<&AsteroidKind, With<AsteroidMarker>>,
    q_chips: Query<(), With<RockChip>>,
    mut art: ResMut<RockChipArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if spews.0.is_empty() {
        return;
    }
    let mut chips_alive = q_chips.iter().count();
    for (node, at, kind) in std::mem::take(&mut spews.0) {
        // A rock exhausted or frozen with a carve queued throws nothing.
        let Ok((collider, frame, ChildOf(root))) = q_nodes.get(node) else {
            continue;
        };
        let Ok(rock) = q_roots.get(*root) else {
            continue;
        };
        let (_, rotation, centre) = frame.to_scale_rotation_translation();
        let outward = (at - centre).normalize_or(Vec3::Y);
        let start = at + outward * RAY_BACKOFF;
        let (contact, normal) = collider
            .cast_ray(
                centre,
                rotation,
                start,
                -outward,
                start.distance(centre),
                false,
            )
            .map_or((at, outward), |(distance, normal)| {
                (start - outward * distance, normal)
            });
        throw_chips(
            &mut commands,
            &mut art,
            &mut meshes,
            &mut materials,
            &rock.0,
            contact,
            normal.normalize_or(outward),
            kind == DamageType::Explosive,
            &mut chips_alive,
        );
    }
}

#[expect(clippy::too_many_arguments, reason = "the chip art and the contact")]
fn throw_chips(
    commands: &mut Commands,
    art: &mut RockChipArt,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: &AsteroidKindId,
    at: Vec3,
    normal: Vec3,
    charge: bool,
    chips_alive: &mut usize,
) {
    let count = if charge {
        CHIPS_PER_CHARGE
    } else {
        CHIPS_PER_ROUND
    };
    art.landed = art.landed.wrapping_add(1);
    let mut stream = SeedStream::new(art.landed.wrapping_mul(0x2545_f491));
    let mesh = art
        .mesh
        .get_or_insert_with(|| meshes.add(Tetrahedron::default()))
        .clone();
    let material = art
        .materials
        .entry(kind.clone())
        .or_insert_with(|| materials.add(RockStyle::of(kind).chip_material()))
        .clone();
    for _ in 0..count {
        if *chips_alive >= MAX_CHIPS {
            break;
        }
        *chips_alive += 1;
        let spray = (normal + unit_sphere_point(stream.next_u32()) * 0.75).normalize_or(normal);
        let size = (0.12 + 0.22 * stream.unit()) * if charge { 1.8 } else { 1.0 };
        commands.spawn((
            Name::new("Rock chip"),
            RockChip {
                velocity: spray * (3.0 + 9.0 * stream.unit()) * if charge { 1.5 } else { 1.0 },
                spin: unit_sphere_point(stream.next_u32()) * (2.0 + 6.0 * stream.unit()),
                age: 0.0,
                life: 0.6 + 0.8 * stream.unit(),
                size,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at + normal * 0.1)
                .with_rotation(Quat::from_scaled_axis(
                    unit_sphere_point(stream.next_u32()) * 3.0,
                ))
                .with_scale(Vec3::splat(size)),
        ));
    }
}

fn fly_rock_chips(
    time: Res<Time>,
    mut commands: Commands,
    mut q_chips: Query<(Entity, &mut Transform, &mut RockChip)>,
) {
    let dt = time.delta_secs();
    for (entity, mut transform, mut chip) in &mut q_chips {
        chip.age += dt;
        if chip.age >= chip.life {
            commands.entity(entity).despawn();
            continue;
        }
        transform.translation += chip.velocity * dt;
        transform.rotate(Quat::from_scaled_axis(chip.spin * dt));
        let fade = ((chip.life - chip.age) / (0.3 * chip.life)).min(1.0);
        transform.scale = Vec3::splat(chip.size * fade);
    }
}

/// Draws the chips carves throw off rocks.
#[derive(Default, Clone, Debug)]
pub struct AsteroidImpactPlugin {
    /// Whether rocks are drawn at all. A headless app adds nothing.
    pub render: bool,
}

impl Plugin for AsteroidImpactPlugin {
    fn build(&self, app: &mut App) {
        trace!("AsteroidImpactPlugin: build");

        if !self.render {
            return;
        }
        app.init_resource::<RockSpews>();
        app.init_resource::<RockChipArt>();
        app.add_observer(record_rock_spew);
        app.add_systems(Update, (throw_rock_spews, fly_rock_chips).chain());
    }
}
