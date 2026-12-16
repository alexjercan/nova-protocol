//! How a marked rock is drawn: the craters its [`DamageMarks`] put on its
//! [`AsteroidBody`], and the chips each carve throws, after the
//! `asteroid_surface_craters` example.
//!
//! Nothing here is gameplay. A hit reaches a rock as a [`DamageMark`] that
//! `nova_gameplay` records on the node, and `asteroid_carve` subtracts every
//! mark from the field. This module reads the same marks and field:
//!
//! - [`RockRefresh`] rebuilds the drawn body whenever the node's marks or
//!   field change, once the field is seeded: a crater per mark, pulled in to
//!   the field wherever it has lost more ([`AsteroidBody::rebuild`]). A loaded save keeps the marks and
//!   the field, so it draws the same rock.
//! - Every [`CarveSpew`] on a rock throws chips in the kind's fresh colour
//!   off the drawn surface where the carve broke it. That is the same event
//!   `nova_gameplay` throws its dust on, so a graze that carved nothing
//!   throws nothing.
//!
//! Sparks are `nova_gameplay`'s juice burst, thrown at the round's contact.
//!
//! A landed field mesh replaces the body when the cut no longer fits radial
//! projection ([`AsteroidField::drawn_by_field`]). Chips then use that surface.
//!
//! The drawn mesh is rewritten at most every [`REFRESH_FRAMES`] simulated
//! frames. Headless apps add none of this.

use avian3d::prelude::Collider;
use bevy::{platform::collections::HashMap, prelude::*};
use nova_gameplay::prelude::*;

use super::{
    asteroid::{AsteroidMarker, AsteroidSeed, AsteroidTexture},
    asteroid_body::prelude::{AsteroidBody, RockContact, RockStyle},
    asteroid_carve::AsteroidField,
    asteroid_kind::prelude::{AsteroidKind, AsteroidKindId},
    asteroid_surface::prelude::asteroid_painted,
};

/// The chip marker, the body refresh and the plugin.
pub mod prelude {
    pub use super::{AsteroidImpactPlugin, RockChip, RockRefresh};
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

/// Least simulated frames between two rewrites of one rock's mesh. A held
/// burst marks a rock every frame; the crater may lag a tenth of a second,
/// and the GPU gets one upload per rock per tenth instead of one per round.
const REFRESH_FRAMES: u8 = 6;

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

/// What a marked rock's [`AsteroidBody`] owes: a rebuild from its marks and
/// field, and a write of its drawn mesh. A cache beside the body; never
/// saved.
#[derive(Component, Default)]
pub struct RockRefresh {
    rebuild: bool,
    wait: u8,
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

/// Give a drawn rock node a body, or a rebuild, when its marks or its field
/// changed. A rock nothing has marked or mined keeps the mesh it spawned
/// with. A marked rock waits for its seeded field: the body is drawn on that
/// field's surface, and the carve waits for it too, so the crater and the
/// collider change on the same frame.
#[expect(
    clippy::type_complexity,
    reason = "the node's marks, field, body and refresh"
)]
fn wake_rock_bodies(
    mut commands: Commands,
    mut q_nodes: Query<
        (
            Entity,
            Option<&AsteroidField>,
            Has<AsteroidBody>,
            Option<&mut RockRefresh>,
            &Transform,
            &ChildOf,
        ),
        (
            With<Mesh3d>,
            Or<(Changed<DamageMarks>, Changed<AsteroidField>)>,
        ),
    >,
    q_roots: Query<(&AsteroidSeed, &AsteroidKind, &AsteroidTexture), With<AsteroidMarker>>,
) {
    for (node, field, has_body, refresh, transform, ChildOf(root)) in &mut q_nodes {
        let Some(field) = field else {
            continue;
        };
        if field.drawn_by_field() {
            continue;
        }
        if let Some(mut refresh) = refresh {
            refresh.rebuild = true;
            continue;
        }
        let Ok((seed, kind, texture)) = q_roots.get(*root) else {
            continue;
        };
        let mut entity = commands.entity(node);
        if !has_body {
            entity.insert(AsteroidBody::new(
                seed.0,
                &kind.0,
                transform.scale.max_element(),
                asteroid_painted(&kind.0, &texture.0),
                field.pristine().clone(),
            ));
        }
        entity.insert(RockRefresh {
            rebuild: true,
            wait: 0,
        });
    }
}

/// Rebuild a marked rock's body and write its mesh, at most every
/// [`REFRESH_FRAMES`] simulated frames.
fn refresh_rock_bodies(
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut q_nodes: Query<(
        &mut AsteroidBody,
        &mut RockRefresh,
        &DamageMarks,
        Option<&AsteroidField>,
        &Mesh3d,
    )>,
) {
    if time.delta().is_zero() {
        return;
    }
    for (mut body, mut refresh, marks, field, mesh) in &mut q_nodes {
        // The remesh swap draws this rock now.
        if field.is_some_and(AsteroidField::drawn_by_field) {
            continue;
        }
        refresh.wait = refresh.wait.saturating_sub(1);
        if !refresh.rebuild || refresh.wait > 0 {
            continue;
        }
        body.rebuild(marks, field.map(AsteroidField::solid));
        refresh.rebuild = false;
        refresh.wait = REFRESH_FRAMES;
        if let Some(mut drawn) = meshes.get_mut(&mesh.0) {
            body.write_mesh(&mut drawn);
        }
    }
}

/// Throw the chips of every queued carve off the drawn surface where it broke
/// it.
fn throw_rock_spews(
    mut commands: Commands,
    mut spews: ResMut<RockSpews>,
    q_nodes: Query<(
        Option<&AsteroidBody>,
        Option<&AsteroidField>,
        &Collider,
        &GlobalTransform,
        &ChildOf,
    )>,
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
        let Ok((body, field, collider, frame, ChildOf(root))) = q_nodes.get(node) else {
            continue;
        };
        let Ok(rock) = q_roots.get(*root) else {
            continue;
        };
        let scale = frame.scale().max_element().max(f32::EPSILON);
        let local = frame.affine().inverse().transform_point3(at);
        let outward = local.normalize_or(Vec3::Y);
        let contact = if let Some(field) = field.filter(|field| field.drawn_by_field()) {
            let start = local + outward * (RAY_BACKOFF / scale + 2.0 * field.solid().cell_size());
            collider
                .cast_ray(
                    Vec3::ZERO,
                    Quat::IDENTITY,
                    start,
                    -outward,
                    start.length(),
                    false,
                )
                .map(|(distance, normal)| RockContact {
                    point: start - outward * distance,
                    normal,
                })
        } else {
            body.and_then(|body| {
                body.contact(
                    local + outward * (RAY_BACKOFF / scale + 2.0 * body.edge()),
                    -outward,
                )
            })
        }
        .unwrap_or(RockContact {
            point: local,
            normal: outward,
        });
        throw_chips(
            &mut commands,
            &mut art,
            &mut meshes,
            &mut materials,
            &rock.0,
            frame,
            frame.rotation(),
            contact,
            kind == DamageType::Explosive,
            &mut chips_alive,
        );
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the chip art, the rock's frame and the contact"
)]
fn throw_chips(
    commands: &mut Commands,
    art: &mut RockChipArt,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    kind: &AsteroidKindId,
    frame: &GlobalTransform,
    rotation: Quat,
    contact: RockContact,
    charge: bool,
    chips_alive: &mut usize,
) {
    let at = frame.transform_point(contact.point);
    let normal = (rotation * contact.normal).normalize_or(Vec3::Y);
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

/// Draws marked rocks: their craters and their chips.
///
/// Ordering: none against the carve systems. A body reads its node's marks
/// and field whenever they changed, so it lags a carve by at most a frame
/// plus [`REFRESH_FRAMES`].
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
        app.add_systems(
            Update,
            (
                wake_rock_bodies,
                refresh_rock_bodies,
                throw_rock_spews,
                fly_rock_chips,
            )
                .chain(),
        );
    }
}
