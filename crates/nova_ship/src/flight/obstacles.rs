//! What a leg routes around: every sized body and every hull, read live.
//!
//! One source for every planner: the autopilot's GOTO, GotoPos and DOCK leg A,
//! for the player and the AI alike, the flight prediction the Map and HUD draw
//! the GOTO line from, and the AI formation leg. A sized body is a rock or a
//! world, which publishes a geometric [`BodyRadius`]. A hull is every ship and
//! station root, wrecks included, sized by its [`HullEnvelopeRadius`] about its
//! live centre of mass. A ship and a station are the same thing here.
//!
//! One filter, [`LegExclusion`], says which of them a mover's leg never routes
//! round: its own docked assembly, its target and the hulls docked to the
//! target, its leader, and its own followers. A torpedo is never an obstacle.
//!
//! Engine units throughout.

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::*;

use super::{dock_forecast::FieldBody, state::BodyRadius};
use crate::{prelude::*, sections::docking_section::assembly_roots};

/// The sized bodies a leg routes around: everything that publishes a geometric
/// [`BodyRadius`] - field rocks, planetoids - except a nav beacon (a mark to
/// fly TO, whose volume stops nothing) and a ship or station root, which is a
/// hull ([`HullObstacleQuery`]) sized by its envelope instead.
/// Avian `Position` where the body has one, the render pose otherwise; a
/// static body, or one with no `LinearVelocity`, does not move.
pub(crate) type ObstacleQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static Position>,
        &'static GlobalTransform,
        &'static BodyRadius,
        (
            Option<&'static RigidBody>,
            Option<&'static LinearVelocity>,
            Has<GravityAffected>,
            Has<GravityWell>,
        ),
        (Option<&'static Rotation>, Option<&'static AngularVelocity>),
    ),
    (
        Without<BeaconMarker>,
        Without<SpaceshipRootMarker>,
        Without<StationMarker>,
    ),
>;

/// The hulls a leg routes around: every ship and station root with a measured
/// [`HullEnvelopeRadius`], centred on its live centre of mass. A root with no
/// live section has no envelope and stops nothing. A torpedo is a weapon on
/// its way to a hull, not a hull to route round.
pub(crate) type HullObstacleQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        (
            &'static Position,
            &'static Rotation,
            &'static ComputedCenterOfMass,
        ),
        &'static HullEnvelopeRadius,
        (
            Option<&'static RigidBody>,
            Option<&'static LinearVelocity>,
            Option<&'static AngularVelocity>,
            Has<GravityAffected>,
            Has<GravityWell>,
        ),
    ),
    (With<SpaceshipRootMarker>, Without<TorpedoProjectileMarker>),
>;

/// Whether `action` plans its leg around obstacles. GOTO, GotoPos and a DOCK
/// approach's leg A do; ORBIT, STOP and MatchVelocity never read the field.
pub(crate) fn routes_around_bodies(action: AutopilotAction) -> bool {
    matches!(
        action,
        AutopilotAction::Goto { .. }
            | AutopilotAction::GotoPos { .. }
            | AutopilotAction::DockApproach { .. }
    )
}

/// The entity a leg flies to: a GOTO's target or a DOCK approach's station.
/// `None` for a mark and for every action that has no target.
pub(crate) fn leg_target(action: AutopilotAction) -> Option<Entity> {
    match action {
        AutopilotAction::Goto { target } => Some(target),
        AutopilotAction::DockApproach { station, .. } => Some(station),
        _ => None,
    }
}

/// Every obstacle one planner pass reads, in query order.
#[derive(Clone, Debug, Default)]
pub(crate) struct LegField {
    /// The sized bodies ([`ObstacleQuery`]).
    pub(crate) bodies: Vec<FieldBody>,
    /// The hulls ([`HullObstacleQuery`]).
    pub(crate) hulls: Vec<FieldBody>,
}

/// The `(centre, radius)` of every body in `field` that `exclusion` keeps.
pub(crate) fn kept_spheres(field: &[FieldBody], exclusion: &LegExclusion) -> Vec<(Vec3, f32)> {
    field
        .iter()
        .filter(|body| exclusion.keeps(body.entity))
        .map(|body| (body.center, body.radius))
        .collect()
}

/// The bodies and hulls one mover's leg never routes round. See the module
/// docs for who they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LegExclusion(Vec<Entity>);

impl LegExclusion {
    /// Whether the leg routes round `entity`.
    pub(crate) fn keeps(&self, entity: Entity) -> bool {
        !self.0.contains(&entity)
    }
}

/// The one obstacle source: the live sized bodies and hulls, and the reads
/// [`LegExclusion`] is built from.
#[derive(SystemParam)]
pub(crate) struct LegObstacles<'w, 's> {
    bodies: ObstacleQuery<'w, 's>,
    hulls: HullObstacleQuery<'w, 's>,
    docked: Query<'w, 's, &'static DockedShip>,
    hubs: Query<'w, 's, &'static StationDocks>,
    connections: Query<'w, 's, (&'static DockingConnection, Option<&'static StationDock>)>,
    follows: Query<'w, 's, (Entity, &'static AIFollow)>,
}

impl LegObstacles<'_, '_> {
    /// Every sized body and hull as it stands now.
    pub(crate) fn field(&self) -> LegField {
        let bodies = self
            .bodies
            .iter()
            .map(
                |(
                    entity,
                    position,
                    transform,
                    radius,
                    (body, velocity, affected, well),
                    (rotation, spin),
                )| {
                    let moves = !body.is_some_and(RigidBody::is_static);
                    FieldBody {
                        entity,
                        center: position.map_or_else(|| transform.translation(), |p| p.0),
                        radius: **radius,
                        velocity: velocity.filter(|_| moves).map(|velocity| velocity.0),
                        // The physics pulls an affected body that is no well
                        // itself.
                        feels_wells: affected && !well,
                        rotation: rotation.map_or_else(|| transform.rotation(), |r| r.0),
                        spin: spin.filter(|_| moves).map_or(Vec3::ZERO, |spin| spin.0),
                    }
                },
            )
            .collect();
        let hulls = self
            .hulls
            .iter()
            .map(
                |(
                    entity,
                    (position, rotation, center_of_mass),
                    envelope,
                    (body, velocity, spin, affected, well),
                )| {
                    let moves = !body.is_some_and(RigidBody::is_static);
                    FieldBody {
                        entity,
                        center: position.0 + rotation.0 * center_of_mass.0,
                        radius: **envelope,
                        velocity: velocity.filter(|_| moves).map(|velocity| velocity.0),
                        feels_wells: affected && !well,
                        rotation: rotation.0,
                        spin: spin.filter(|_| moves).map_or(Vec3::ZERO, |spin| spin.0),
                    }
                },
            )
            .collect();
        LegField { bodies, hulls }
    }

    /// What `mover`'s leg to `target` never routes round.
    pub(crate) fn exclusion(&self, mover: Entity, target: Option<Entity>) -> LegExclusion {
        let mut excluded = self.assembly(mover);
        if let Some(target) = target {
            excluded.extend(self.assembly(target));
        }
        if let Ok((_, follow)) = self.follows.get(mover) {
            excluded.push(follow.leader);
        }
        excluded.extend(
            self.follows
                .iter()
                .filter(|(_, follow)| follow.leader == mover)
                .map(|(follower, _)| follower),
        );
        LegExclusion(excluded)
    }

    /// Every root docked together with `root`, `root` included: one body.
    fn assembly(&self, root: Entity) -> Vec<Entity> {
        let connection = self
            .docked
            .get(root)
            .ok()
            .map(|docked| docked.connection)
            .or_else(|| {
                self.hubs
                    .get(root)
                    .ok()
                    .and_then(|docks| docks.iter().next())
            });
        let mut roots = connection
            .and_then(|connection| assembly_roots(connection, &self.connections, &self.hubs))
            .unwrap_or_default();
        if !roots.contains(&root) {
            roots.push(root);
        }
        roots
    }
}
