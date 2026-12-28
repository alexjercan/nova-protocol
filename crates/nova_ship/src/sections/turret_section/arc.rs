//! What a turret can BEAR ON: the slice of sky its joint tree can actually
//! swing the muzzle through, derived once from the tree at spawn.

use bevy::prelude::*;

use super::*;

/// Elevation band a turret's muzzle can reach, in the turret section's own
/// frame. Built from the joint tree by [`TurretSectionArc::from_tree`] and
/// carried on the turret section entity.
///
/// Whether an articulated chain can reach a given direction is in general an
/// inverse-kinematics question. Every shipped turret has the same shape though -
/// one UNLIMITED traverse hinge carrying one LIMITED elevation hinge - and that
/// shape has a closed form: because traversing does not change a direction's
/// elevation off the traverse plane, the reachable set is exactly the
/// directions whose elevation lies inside the elevation hinge's limits.
///
/// That is not a simplification of the real problem, it IS the real problem. A
/// PDC is bolted to a hull, and the reason it cannot cover the whole sky is the
/// depression floor that stops its barrel swinging back into its own ship. A
/// turret told to engage something under the hull contributes nothing while a
/// torpedo it COULD have hit goes unengaged.
///
/// A tree that does not match the shape yields `None` and gets no component, so
/// consumers treat it as able to bear anywhere. Fail-open is deliberate: a mod
/// turret with an exotic chain keeps the pre-arc behavior rather than silently
/// refusing to defend its ship.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
pub struct TurretSectionArc {
    /// Unit axis, turret-local, that the barrel rises TOWARD at a positive
    /// elevation angle. Elevation of a direction `d` is `asin(d . up)`.
    up: Vec3,
    /// Lowest reachable elevation, radians (negative = below the mount plane).
    min: f32,
    /// Highest reachable elevation, radians.
    max: f32,
}

/// How closely the elevation hinge's derived "up" must line up with the
/// traverse axis for the closed form to hold. Below this the two hinges are not
/// the traverse/elevation pair the solve assumes, and the tree is unrecognised.
const ARC_AXIS_ALIGNMENT: f32 = 0.99;

impl TurretSectionArc {
    /// The arc of a turret built from `root`, or `None` when the tree is not
    /// the traverse-then-elevation shape the closed form covers.
    pub fn from_tree(root: &TurretJoint) -> Option<Self> {
        let mut hinges = Vec::new();
        if !hinges_to_first_muzzle(root, &mut hinges) {
            return None;
        }
        // Exactly two hinges: an unlimited traverse, then a limited elevation.
        let [(traverse, traverse_min, traverse_max), (elevation, min, max)] = hinges[..] else {
            return None;
        };
        if traverse_min.is_some() || traverse_max.is_some() {
            return None;
        }
        let traverse = traverse.try_normalize()?;
        let elevation = elevation.try_normalize()?;

        // The barrel's REST direction is the section's own -Z: every joint in a
        // shipped tree is a pure offset, so the muzzle inherits the section's
        // orientation before any hinge turns. Rotating that rest direction
        // about the elevation axis by a positive angle moves it toward
        // `elevation x rest`, which is therefore the axis elevation is measured
        // along.
        let up = elevation.cross(Vec3::NEG_Z).try_normalize()?;
        // The closed form only holds while traversing leaves elevation alone,
        // which needs the two axes parallel.
        if up.dot(traverse).abs() < ARC_AXIS_ALIGNMENT {
            return None;
        }

        // An unauthored limit is unlimited, and elevation saturates at
        // straight up or straight down whatever the hinge says.
        let limit = std::f32::consts::FRAC_PI_2;
        Some(Self {
            up,
            min: min.unwrap_or(-limit).clamp(-limit, limit),
            max: max.unwrap_or(limit).clamp(-limit, limit),
        })
    }

    /// Whether a turret whose section sits at `section_rotation` can swing its
    /// muzzle onto `direction` (world space, need not be normalized), with
    /// `margin` radians shaved off both ends of the band.
    ///
    /// Pass a margin when ACQUIRING and zero when holding: a target sitting
    /// exactly on the depression floor would otherwise be picked up and dropped
    /// on alternate frames as it drifts across the limit.
    pub fn bears_on(&self, section_rotation: Quat, direction: Vec3, margin: f32) -> bool {
        let Some(direction) = direction.try_normalize() else {
            // Target on the muzzle: nothing to slew to.
            return true;
        };
        let local = section_rotation.inverse() * direction;
        let elevation = local.dot(self.up).clamp(-1.0, 1.0).asin();
        (self.min + margin..=self.max - margin).contains(&elevation)
    }
}

/// Collect the hinge (axis, min, max) of every articulated joint on the path
/// from `joint` down to the FIRST muzzle, in root-to-muzzle order. Returns
/// whether a muzzle was found below `joint`.
fn hinges_to_first_muzzle(
    joint: &TurretJoint,
    hinges: &mut Vec<(Vec3, Option<f32>, Option<f32>)>,
) -> bool {
    let mark = hinges.len();
    if let Some(axis) = joint.axis {
        hinges.push((axis, joint.min, joint.max));
    }
    if joint.muzzle.is_some() {
        return true;
    }
    for child in &joint.children {
        if hinges_to_first_muzzle(child, hinges) {
            return true;
        }
    }
    // Not on the path after all: unwind what this branch contributed.
    hinges.truncate(mark);
    false
}
