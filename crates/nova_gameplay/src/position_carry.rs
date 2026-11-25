//! Exact motion for a body far from the world origin.
//!
//! avian keeps a body's [`Position`] in `f32` and adds each step's motion to
//! it once, at the end of the step. A step whose motion along an axis is
//! under half the `f32` quantum of that axis rounds away, and the body does
//! not move. The quantum grows with the distance from the origin: 0.002 u at
//! 25,000 u, 0.0156 u at 190,000 u (a civilization with two stations) and
//! 0.031 u at 400,000 u (where advancement saturates). At 64 Hz, a body at
//! 190,000 u that moves slower than 0.5 u/s along that axis does not move at
//! all, whatever its [`LinearVelocity`] reads. A DOCK final close, an RCS
//! hold and a contact that the solver pushes apart all move that slowly.
//!
//! [`PositionCarryPlugin`] keeps the part of each step's motion that the
//! rounding drops, and adds it to the next step's motion, before the solver
//! runs. Over many steps a body moves exactly as its velocity says, one
//! quantum at a time. The contact and joint constraints read the body's
//! motion from the solver body's delta, so they also see the carried part.
//!
//! A position written outside the solver (a jump, a scripted pose, a held
//! sale spot) is a new pose. The carry of that body is dropped.

use avian3d::{
    dynamics::solver::solver_body::{SolverBodies, SolverBodyIndex},
    prelude::*,
};
use bevy::prelude::*;

/// The position carry plugin.
pub mod prelude {
    pub use super::{PositionCarry, PositionCarryPlugin};
}

/// Carries the motion that `f32` rounding drops from one physics step to the
/// next, for every rigid body. Add it after `PhysicsPlugins`.
pub struct PositionCarryPlugin;

impl Plugin for PositionCarryPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<RigidBody, PositionCarry>();
        app.add_systems(
            PhysicsSchedule,
            (
                carry_into_the_step
                    .after(SolverSystems::PrepareSolverBodies)
                    .before(SolverSystems::PrepareJoints),
                carry_out_of_the_step
                    .after(SolverSystems::Finalize)
                    .before(SolverSystems::StoreContactImpulses),
            )
                .in_set(PhysicsStepSystems::Solver),
        );
    }
}

/// The motion a body's last step lost to `f32` rounding, and the pose the
/// step started from.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component)]
pub struct PositionCarry {
    /// The motion the last step dropped, engine units. Each axis is at most
    /// half that axis's quantum at the body's position.
    pub remainder: Vec3,
    /// The position the solver wrote at the end of the last step. A different
    /// [`Position`] at the next step was written by someone else.
    written: Vec3,
    /// The position at the start of the running step.
    start: Vec3,
    /// The rotation at the start of the running step.
    start_rotation: Rotation,
    /// The step's start was kept for this body: the solver moves it this
    /// step.
    in_step: bool,
}

/// Add each body's carried motion to its solver body before the solver runs,
/// and keep the pose the step starts from. A body whose position was written
/// since the last step drops its carry.
fn carry_into_the_step(
    mut solver_bodies: ResMut<SolverBodies>,
    mut q_bodies: Query<(
        Entity,
        &SolverBodyIndex,
        &Position,
        &Rotation,
        &mut PositionCarry,
    )>,
) {
    for (entity, index, position, rotation, mut carry) in &mut q_bodies {
        // A body that fell asleep keeps its index until avian's commands
        // remove it, and another body may hold that slot by then.
        if solver_bodies.get_entity(*index) != Some(entity) {
            continue;
        }
        let Some(body) = solver_bodies.get_mut(*index) else {
            continue;
        };
        if position.0 != carry.written {
            carry.remainder = Vec3::ZERO;
        }
        carry.start = position.0;
        carry.start_rotation = *rotation;
        carry.in_step = true;
        body.delta_position += carry.remainder;
    }
}

/// Keep the motion the solver's write-back rounded away. The write-back adds
/// the solver body's delta and the shift of the centre of mass under the
/// step's rotation to the position (avian3d 0.8 `writeback_solver_bodies`);
/// the same sum, less the position's actual change, is the remainder. Far
/// out the two positions lie within a factor of two of each other, so their
/// difference is exact. A remainder past one quantum on an axis is no
/// rounding (the step did not move the body as its delta says) and that
/// axis drops it, so the carry never moves a body by more than rounding.
fn carry_out_of_the_step(
    solver_bodies: Res<SolverBodies>,
    mut q_bodies: Query<(
        Entity,
        &SolverBodyIndex,
        &Position,
        &Rotation,
        &ComputedCenterOfMass,
        &mut PositionCarry,
    )>,
) {
    for (entity, index, position, rotation, center_of_mass, mut carry) in &mut q_bodies {
        if !std::mem::take(&mut carry.in_step) || solver_bodies.get_entity(*index) != Some(entity) {
            continue;
        }
        let Some(body) = solver_bodies.get(*index) else {
            continue;
        };
        let old_world_com = carry.start_rotation * center_of_mass.0;
        let new_world_com = *rotation * center_of_mass.0;
        let motion = body.delta_position + (old_world_com - new_world_com);
        let remainder = motion - (position.0 - carry.start);
        let quantum = position.0.abs() * f32::EPSILON;
        carry.remainder = Vec3::select(remainder.abs().cmple(quantum), remainder, Vec3::ZERO);
        carry.written = position.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{integrity_physics_app, settle};

    /// How far a body at `at` moving at `velocity` travels in `ticks`
    /// updates.
    fn crawl(at: Vec3, velocity: Vec3, ticks: usize) -> Vec3 {
        let mut app = integrity_physics_app();
        let body = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::from_translation(at),
                Collider::cuboid(1.0, 1.0, 1.0),
            ))
            .id();
        settle(&mut app);
        app.world_mut()
            .entity_mut(body)
            .insert((Position(at), LinearVelocity(velocity)));
        for _ in 0..ticks {
            app.update();
        }
        app.world().get::<Position>(body).unwrap().0 - at
    }

    /// At 190,000 u the `f32` quantum is 0.0156 u. A 0.2 u/s crawl moves
    /// 0.0031 u per 64 Hz step, under half the quantum, and without the
    /// carry the body never moves. With it, the body covers the distance its
    /// velocity says, to within one quantum.
    #[test]
    fn a_slow_body_far_from_the_origin_moves_as_its_velocity_says() {
        let at = Vec3::new(0.0, 190_000.0, 0.0);
        let quantum = f32::from_bits(at.y.to_bits() + 1) - at.y;
        let velocity = Vec3::new(0.0, -0.2, 0.0);
        assert!(
            (velocity.y / 64.0).abs() < quantum / 2.0,
            "the step is under half the quantum"
        );
        let moved = crawl(at, velocity, 600);
        let expected = velocity * 10.0;
        assert!(
            (moved - expected).length() <= quantum,
            "moved {moved:?} in 10 s, expected {expected:?} within {quantum}"
        );
    }

    /// A position written outside the solver drops the carry: the body
    /// starts again from exactly the written pose.
    #[test]
    fn a_written_position_drops_the_carry() {
        let mut app = integrity_physics_app();
        let at = Vec3::new(0.0, 190_000.0, 0.0);
        let body = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::from_translation(at),
                Collider::cuboid(1.0, 1.0, 1.0),
                LinearVelocity(Vec3::new(0.0, 0.1, 0.0)),
            ))
            .id();
        for _ in 0..30 {
            app.update();
        }
        assert_ne!(
            app.world().get::<PositionCarry>(body).unwrap().remainder,
            Vec3::ZERO,
            "a crawl far out carries motion"
        );
        app.world_mut()
            .entity_mut(body)
            .insert((Position(at), LinearVelocity::ZERO));
        app.update();
        assert_eq!(app.world().get::<Position>(body).unwrap().0, at);
        assert_eq!(
            app.world().get::<PositionCarry>(body).unwrap().remainder,
            Vec3::ZERO
        );
    }
}
