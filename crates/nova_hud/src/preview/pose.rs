//! The target inset's pose rule, shared by every camera that films one live
//! body: the flight HUD's target inset and the Map's pick camera. Both show
//! the face the player sees, from the same distance and height, against the
//! same dark clear.

use avian3d::prelude::{ColliderAabb, Sensor};
use bevy::prelude::*;
use nova_gameplay::prelude::subtree_bounding_sphere;

/// Glob-import surface: `use nova_hud::preview::pose::prelude::*`.
pub mod prelude {
    pub use super::{inset_camera_pose, zoomable_framing_radius, INSET_CLEAR_COLOR};
}

/// The clear behind a filmed body: no skybox, so the body stands out and
/// the scenario cubemap stays out of gameplay. A deep near-black blue.
pub const INSET_CLEAR_COLOR: Color = Color::srgb(0.02, 0.02, 0.035);

/// Half the size of a section's unit box (`Collider::cuboid(1,1,1)` /
/// `Cuboid::new(1,1,1)`, sections/base_section.rs): the framing radius pads the
/// section-center spread by this so the hull edge, not its center, frames.
const SECTION_HALF_EXTENT: f32 = 0.5;

/// Camera pull-back as a multiple of the target's framing radius: how much of
/// the image the body fills. A feel knob.
const INSET_FRAME_PADDING: f32 = 2.2;

/// Floor on the camera distance (world units), so a tiny single-section
/// wreck does not clip into the near plane. A feel knob.
const INSET_MIN_DISTANCE: f32 = 6.0;

/// Camera elevation as a fraction of its distance: a slight top-down tilt so
/// the hull reads instead of an edge-on silhouette. A feel knob.
const INSET_ELEVATION: f32 = 0.3;

/// The scope-like camera pose: sit on the line from the target toward the
/// player (so the image shows the face the player sees), pulled back by the
/// framing distance and lifted a little for a readable hull angle.
pub fn inset_camera_pose(target_anchor: Vec3, player_anchor: Vec3, radius: f32) -> Transform {
    let bearing = (player_anchor - target_anchor)
        .try_normalize()
        .unwrap_or(Vec3::Z);
    let distance = (radius * INSET_FRAME_PADDING).max(INSET_MIN_DISTANCE);
    let eye = target_anchor + bearing * distance + Vec3::Y * (distance * INSET_ELEVATION);
    Transform::from_translation(eye).looking_at(target_anchor, Vec3::Y)
}

/// Framing radius of the target from `anchor`: the distance from the anchor to
/// the farthest corner of the body's solid-collider bounding sphere
/// ([`subtree_bounding_sphere`], which walks the subtree so a ship's section
/// colliders and a section-less torpedo/asteroid's own collider are both
/// covered). Falls back to the section half-extent when the body has no
/// collider AABB (test entities, or a body that has not built its colliders
/// yet), keeping the pose finite.
pub fn zoomable_framing_radius(
    target: Entity,
    anchor: Vec3,
    q_children: &Query<&Children>,
    q_aabb: &Query<&ColliderAabb, Without<Sensor>>,
) -> f32 {
    match subtree_bounding_sphere(target, q_children, q_aabb) {
        Some((center, radius)) => anchor.distance(center) + radius,
        None => SECTION_HALF_EXTENT,
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    /// The camera frames what the player SEES. A beacon-shaped body - a small
    /// solid orb inside a huge authored trigger sphere - must be framed off
    /// the orb: the shared walk skips sensors, so the pose cannot be pulled
    /// back to hold a trigger volume the player cannot see.
    #[test]
    fn a_trigger_volume_never_sets_the_inset_framing_radius() {
        let mut world = World::new();
        // 4 x 4 x 4 of visible orb, wrapped in 100 x 100 x 100 of trigger.
        let orb = world
            .spawn(ColliderAabb::from_min_max(
                Vec3::splat(-2.0),
                Vec3::splat(2.0),
            ))
            .id();
        let trigger = world
            .spawn((
                ColliderAabb::from_min_max(Vec3::splat(-50.0), Vec3::splat(50.0)),
                Sensor,
            ))
            .id();
        let body = world.spawn_empty().add_children(&[orb, trigger]).id();

        let radius = world
            .run_system_once(
                move |q_children: Query<&Children>,
                      q_aabb: Query<&ColliderAabb, Without<Sensor>>| {
                    zoomable_framing_radius(body, Vec3::ZERO, &q_children, &q_aabb)
                },
            )
            .expect("the system runs");

        // Anchored on the orb's own centre: half the orb box's diagonal.
        let orb_radius = (48.0_f32).sqrt() * 0.5;
        assert!(
            (radius - orb_radius).abs() < 1e-4,
            "framed on the orb's {orb_radius}, not the trigger's: {radius}"
        );
    }

    #[test]
    fn framing_radius_is_finite_for_a_section_less_body() {
        // A zoomable body with no collider AABB (a test torpedo/asteroid stand-in)
        // still yields a finite framing radius via the fallback, so the pose is
        // never NaN/degenerate.
        let mut world = World::new();
        let target = world.spawn_empty().id();
        let radius = world
            .run_system_once(
                move |q_children: Query<&Children>,
                      q_aabb: Query<&ColliderAabb, Without<Sensor>>| {
                    zoomable_framing_radius(target, Vec3::ZERO, &q_children, &q_aabb)
                },
            )
            .unwrap();
        assert!(radius.is_finite() && radius > 0.0);
    }
}
