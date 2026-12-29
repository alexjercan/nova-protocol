//! Moving a live hull to another pose in one step: where it stands and how it
//! moves ([`HullPose`]), whether it fits where it is to stand
//! ([`body_in_the_way`]), and the move itself ([`move_hull`]).
//!
//! Everything here reads and writes avian's own pose. The spatial query trees,
//! the collider bounds and every `Transform` are as old as the last physics
//! step, and a command may run while the clock is stopped.

use avian3d::{
    collision::collider::{
        collider_transform::ColliderTransform, contact_query::intersection_test, ColliderDisabled,
    },
    parry::{math::Pose, query::Ray, shape::FeatureId},
    prelude::*,
};
use bevy::{ecs::entity::EntityHashMap, prelude::*};
use nova_gameplay::prelude::PlayerSpaceshipMarker;

use crate::camera::prelude::{point_rigs, shift_chase_cameras};

/// `HullPose`, `body_in_the_way`, `place_hull` and `move_hull`.
pub mod prelude {
    pub use super::{body_in_the_way, move_hull, place_hull, HullPose, HullTeleported};
}

/// Where a hull's root stands and how it moves, as avian holds it. Engine
/// units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HullPose {
    /// The root's world position.
    pub position: Vec3,
    /// The root's world rotation.
    pub rotation: Quat,
    /// The velocity of the centre of mass.
    pub velocity: Vec3,
    /// Angular velocity, radians per second.
    pub spin: Vec3,
    /// The centre of mass in the root's frame.
    pub centre_of_mass: Vec3,
}

impl HullPose {
    /// The pose of `hull`, or `None` for a body avian does not simulate.
    pub fn of(world: &World, hull: Entity) -> Option<Self> {
        Some(Self {
            position: world.get::<Position>(hull)?.0,
            rotation: world.get::<Rotation>(hull)?.0,
            velocity: world.get::<LinearVelocity>(hull)?.0,
            spin: world.get::<AngularVelocity>(hull)?.0,
            centre_of_mass: world.get::<ComputedCenterOfMass>(hull)?.0,
        })
    }

    /// The centre of mass in the world.
    pub fn centre(&self) -> Vec3 {
        self.position + self.rotation * self.centre_of_mass
    }

    /// This hull standing at `position` turned by `rotation`, moving as if it
    /// were one rigid body with `lead`.
    pub fn riding(self, lead: &Self, position: Vec3, rotation: Quat) -> Self {
        let there = Self {
            position,
            rotation,
            ..self
        };
        Self {
            velocity: lead.velocity + lead.spin.cross(there.centre() - lead.centre()),
            spin: lead.spin,
            ..there
        }
    }
}

/// A body that `hull` would stand in with its root at `position` turned by
/// `rotation`, or `None` when the hull fits there. A sensor takes no room.
pub fn body_in_the_way(
    world: &mut World,
    hull: Entity,
    position: Vec3,
    rotation: Quat,
) -> Option<Entity> {
    let mut own: Vec<(Collider, Vec3, Quat)> = Vec::new();
    let mut others: Vec<(Entity, Collider, Vec3, Quat)> = Vec::new();
    let mut colliders = world
        .query_filtered::<(&ColliderOf, &Collider, &ColliderTransform), (
            Without<Sensor>,
            Without<ColliderDisabled>,
        )>();
    let mut bodies = world.query::<(&Position, &Rotation)>();
    for (of, collider, local) in colliders.iter(world) {
        let (at, turn) = if of.body == hull {
            (position, rotation)
        } else {
            match bodies.get(world, of.body) {
                Ok((at, turn)) => (at.0, turn.0),
                Err(_) => continue,
            }
        };
        let (at, turn) = (at + turn * local.translation, turn * local.rotation);
        if of.body == hull {
            own.push((collider.clone(), at, turn));
        } else {
            others.push((of.body, collider.clone(), at, turn));
        }
    }
    let room = own
        .iter()
        .fold(ColliderAabb::INVALID, |room, (collider, at, turn)| {
            room.merged(collider.aabb(*at, *turn, 0.0))
        });
    let touched = others.iter().find(|(_, other, other_at, other_turn)| {
        other.aabb(*other_at, *other_turn, 0.0).intersects(&room)
            && own.iter().any(|(collider, at, turn)| {
                // A pair parry has no test for is a pair avian never collides.
                intersection_test(collider, *at, *turn, other, *other_at, *other_turn)
                    .unwrap_or(false)
            })
    });
    touched
        .map(|(body, ..)| *body)
        .or_else(|| body_around(&others, position))
}

/// The body whose mesh encloses `point`. A mesh is a surface with nothing
/// inside it, so a hull wholly inside a carved rock touches none of it; the
/// first face a ray out of the rock meets shows its back. One carved rock is
/// several meshes, so the nearest face over all of them decides.
fn body_around(others: &[(Entity, Collider, Vec3, Quat)], point: Vec3) -> Option<Entity> {
    let ray = Ray::new(point, Vec3::Y);
    let mut nearest = EntityHashMap::<(f32, bool)>::default();
    for (body, collider, at, turn) in others {
        if collider.shape_scaled().as_trimesh().is_none() {
            continue;
        }
        let Some(hit) = collider.shape_scaled().cast_ray_and_get_normal(
            &Pose::from_parts(*at, *turn),
            &ray,
            f32::MAX,
            false,
        ) else {
            continue;
        };
        // Parry names the back of a triangle face 1.
        let met = (hit.time_of_impact, hit.feature == FeatureId::Face(1));
        nearest
            .entry(*body)
            .and_modify(|held| {
                if met.0 < held.0 {
                    *held = met;
                }
            })
            .or_insert(met);
    }
    nearest
        .into_iter()
        .find(|(_, (_, back))| *back)
        .map(|(body, _)| body)
}

/// Records a discontinuous hull pose write until the camera has tracked it.
#[derive(Component)]
pub struct HullTeleported;

/// Clear the notification after PostUpdate, when the camera has read it.
pub(super) fn clear_hull_teleports(
    mut commands: Commands,
    teleported: Query<Entity, With<HullTeleported>>,
) {
    for hull in &teleported {
        commands.entity(hull).try_remove::<HullTeleported>();
    }
}

/// Write `pose` to `hull`, and nothing else: no camera and no rig follows
/// ([`move_hull`] brings those along). [`HullPose::centre_of_mass`] is read,
/// never written.
///
/// The `Transform` is written too. avian takes the pose of a body that has yet
/// to go through a physics step from there, whatever its [`Position`] says: a
/// ship docked in the frames before its first step was put back where it
/// spawned, and the joint threw it and its station at 67 km/s.
pub fn place_hull(world: &mut World, hull: Entity, pose: HullPose) {
    let mut hull = world.entity_mut(hull);
    hull.insert((
        Position(pose.position),
        Rotation(pose.rotation),
        LinearVelocity(pose.velocity),
        AngularVelocity(pose.spin),
        HullTeleported,
    ));
    if let Some(mut transform) = hull.get_mut::<Transform>() {
        transform.translation = pose.position;
        transform.rotation = pose.rotation;
    }
}

/// Put `hull` at `pose` and moving as it says, in one step. The chase cameras
/// and the mouse rigs follow the hull the player controls: a camera left
/// behind eases across the gap, and a rig left on the old heading turns the
/// hull back to it. [`HullPose::centre_of_mass`] is read, never written.
pub fn move_hull(world: &mut World, hull: Entity, pose: HullPose) {
    let from = HullPose::of(world, hull);
    place_hull(world, hull, pose);
    let Some(from) = from.filter(|_| world.get::<PlayerSpaceshipMarker>(hull).is_some()) else {
        return;
    };
    shift_chase_cameras(world, pose.position - from.position);
    if pose.rotation != from.rotation {
        point_rigs(world, pose.rotation);
    }
}
