//! A ship root with no live flight computer lets its tumble settle.
//!
//! Only a live flight computer turns a hull: its PD holds the commanded
//! attitude, and with none nothing applies attitude torque, so a wreck kept
//! the spin it died with for good and no port on it could be docked. This
//! rule halves that spin every [`FlightSettings::dead_spin_half_life`]
//! seconds. Spin only: the hull keeps its drift, which MATCH already handles.
//!
//! The set is every ship root with a docking port and no live flight computer
//! that is not docked: a neutralized ship that lost its computer, a spawned
//! derelict, a dead station and the player's own hull after its last computer
//! dies. A hull with no port has nothing to dock with and keeps its tumble.
//! Rocks, wreck fragments and explode pieces are no ship roots and keep their
//! tumble. A docked pair is turned by its driver's computer, so neither root
//! of an assembly is settled.
//!
//! A frozen hull does not settle while it stands frozen, and the thaw pays it
//! nothing for that time. The thaw catches up stores only (the RCS magazine,
//! a station's PDC reserve, a trader's hold); motion resumes as it froze, the
//! drift and the neutralized brake included, and this rule is motion.

use avian3d::prelude::*;
use bevy::{ecs::entity::EntityHashSet, prelude::*};
use nova_gameplay::prelude::*;

use super::{capability::LiveFlightComputers, FlightSettings};
use crate::prelude::*;

/// `spin` after `seconds` of settling at `half_life`. Exact for any step:
/// two steps of `dt` give the same spin as one step of `2 * dt`.
pub(super) fn settled_spin(spin: Vec3, seconds: f32, half_life: f32) -> Vec3 {
    spin * 0.5_f32.powf(seconds / half_life)
}

/// Whether `half_life` is a usable settle time: finite and above zero.
fn is_valid_half_life(half_life: f32) -> bool {
    half_life.is_finite() && half_life > 0.0
}

/// Settle the spin of every undocked ship root that has a docking port and no
/// live flight computer. A bad [`FlightSettings::dead_spin_half_life`] settles nothing
/// and logs one error until the value is good again.
#[expect(
    clippy::type_complexity,
    reason = "one query over undocked ship roots and their spin"
)]
pub(super) fn settle_dead_hull_spin(
    time: Res<Time>,
    settings: Res<FlightSettings>,
    mut reported: Local<bool>,
    mut q_root: Query<
        (Entity, &mut AngularVelocity),
        (
            With<SpaceshipRootMarker>,
            Without<DockedShip>,
            Without<DockedStation>,
        ),
    >,
    q_computer: LiveFlightComputers,
    q_port: Query<&ChildOf, With<DockingSectionMarker>>,
) {
    let half_life = settings.dead_spin_half_life;
    if !is_valid_half_life(half_life) {
        if !*reported {
            error!(
                "settle_dead_hull_spin: FlightSettings::dead_spin_half_life is {half_life}, not \
                 a finite number of seconds above zero; no hull settles its spin"
            );
            *reported = true;
        }
        return;
    }
    *reported = false;
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let flown: EntityHashSet = q_computer.iter().map(|(_, &ChildOf(root))| root).collect();
    let dockable: EntityHashSet = q_port.iter().map(|&ChildOf(root)| root).collect();
    for (root, mut spin) in &mut q_root {
        if spin.0 == Vec3::ZERO || flown.contains(&root) || !dockable.contains(&root) {
            continue;
        }
        spin.0 = settled_spin(spin.0, dt, half_life);
    }
}
