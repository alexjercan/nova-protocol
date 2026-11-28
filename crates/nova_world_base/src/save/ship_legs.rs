//! The autopilot legs the window's ships fly on their own, as a save keeps
//! them: an AI ship's patrol leg, a follower's leg after its leader, an
//! evade or a STOP, and the AI's leg while it holds the helm over an order.
//!
//! A leg holds its phase, its flip marker and its detour corner, and an AI
//! engages a leg only when its plan changes. A Load that left the ship with
//! no leg would see the AI engage a fresh one from its turn, and the ship
//! would fly differently from the one saved. The player's leg is its
//! controls' ([`super::controls`]); a leg an order flies is the order's
//! ([`super::ship_orders`], [`super::fleet_orders`], `FrozenHelmOrder`).
//! [`order_flies`] says which.
//!
//! A Load puts each leg back after the orders, on the frame the window and
//! its transients are back, with its bodies by durable key.

use std::collections::HashMap;

use avian3d::prelude::RigidBody;
use bevy::{ecs::world::EntityRef, prelude::*};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{
    PlayerSpaceshipMarker, SavedBodyRef, SavedTargetRef, SpaceshipRootMarker, UnsettledBody,
};
use nova_ship::prelude::{
    AIOrderInterrupted, Autopilot, AutopilotAction, ShipHelmOrder, ShipOrderDirective,
    ShipOrderEngaged, ShipOrderHelmAuthority,
};
use nova_world::prelude::{CurrentSector, SectorSnapshotError};
use serde::{Deserialize, Serialize};

use super::{
    controls::{
        resolve_target, saved_target, Faults, LiveRef, SavedAutopilot, SavedAutopilotAction,
    },
    transients::{live_by_id, Resolve},
};

/// One ship's own autopilot leg, by the ship's id.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShipLeg {
    /// The ship.
    pub ship: EntityId,
    /// The leg, its bodies by durable key.
    pub autopilot: SavedAutopilot,
}

/// Whether the [`Autopilot`] on `ship` is its helm order's leg: the order
/// holds the helm, its AI does not, and an order the ship's frozen record
/// keeps has engaged its leg. Any other leg on a ship is the ship's own.
///
/// `FrozenHelmOrder::freeze` keeps the leg of a Move, an Align, a Stop, a
/// Patrol or an Orbit only once it engaged; before that the leg is the AI's,
/// and this record keeps it.
pub(crate) fn order_flies(ship: EntityRef<'_>) -> bool {
    let Some(order) = ship.get::<ShipHelmOrder>() else {
        return false;
    };
    let engages_first = match order.directive {
        ShipOrderDirective::Move { .. }
        | ShipOrderDirective::Align { .. }
        | ShipOrderDirective::Stop
        | ShipOrderDirective::Patrol { .. }
        | ShipOrderDirective::Orbit { .. } => true,
        ShipOrderDirective::Hold
        | ShipOrderDirective::Dock { .. }
        | ShipOrderDirective::Mine { .. } => false,
    };
    ship.contains::<ShipOrderHelmAuthority>()
        && !ship.contains::<AIOrderInterrupted>()
        && (!engages_first || ship.contains::<ShipOrderEngaged>())
}

/// # Errors
///
/// A leg of a ship the save does not keep, two legs of one ship, a body the
/// save does not keep and a number no session wrote.
pub(crate) fn validate_ship_legs(
    legs: &[SavedShipLeg],
    ship: &dyn Fn(&str) -> bool,
    target: &dyn Fn(&str, &SavedTargetRef) -> Result<(), String>,
) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for leg in legs {
        let id = leg.ship.0.as_str();
        if !ship(id) {
            return Err(format!("the autopilot leg of '{id}' names no saved ship"));
        }
        if !seen.insert(id) {
            return Err(format!("the ship '{id}' has two saved autopilot legs"));
        }
        let unit = |value: Vec3| value.is_finite() && value.is_normalized();
        let fault = |what: &str| Err(format!("the autopilot leg of '{id}' has {what}"));
        if leg
            .autopilot
            .detour
            .is_some_and(|corner| !corner.is_finite())
        {
            return fault("a detour corner no session wrote");
        }
        match &leg.autopilot.action {
            SavedAutopilotAction::Stop => {}
            SavedAutopilotAction::Goto { target: goal }
            | SavedAutopilotAction::MatchTarget { target: goal } => {
                target(&format!("the autopilot target of '{id}'"), goal)?;
            }
            SavedAutopilotAction::GotoPos { position } => {
                if !position.is_finite() {
                    return fault("a mark no session wrote");
                }
            }
            SavedAutopilotAction::Orbit { well, plan } => {
                target(
                    &format!("the ORBIT well of '{id}'"),
                    &SavedTargetRef::Body(well.clone()),
                )?;
                if plan.is_some_and(|plan| {
                    !(plan.radius.is_finite() && plan.radius > 0.0 && unit(plan.normal))
                }) {
                    return fault("an orbit plan with no ring");
                }
            }
            SavedAutopilotAction::MatchVelocity {
                velocity, facing, ..
            } => {
                if !velocity.is_finite() || facing.is_some_and(|facing| !unit(facing)) {
                    return fault("a held velocity or facing no session wrote");
                }
            }
        }
    }
    Ok(())
}

/// The own leg of every live ship root with an id but the player's, in id
/// order.
///
/// # Errors
///
/// [`saved_target`]'s, for a body a Load could not find again, and
/// [`SectorSnapshotError::Unsettled`] for a DOCK approach no order flies:
/// an order that let go of the helm is retiring it.
pub(crate) fn freeze_ship_legs(
    world: &mut World,
    transients: &HashMap<Entity, usize>,
) -> Result<Vec<SavedShipLeg>, SectorSnapshotError> {
    let mut ships: Vec<(Entity, EntityId)> = world
        .query_filtered::<(Entity, &EntityId), (
            With<SpaceshipRootMarker>,
            With<Autopilot>,
            Without<PlayerSpaceshipMarker>,
        )>()
        .iter(world)
        .map(|(entity, id)| (entity, id.clone()))
        .collect();
    ships.sort_by(|a, b| a.1 .0.cmp(&b.1 .0));
    let world: &World = world;
    let mut legs = Vec::new();
    for (ship, id) in ships {
        let body = world.entity(ship);
        if order_flies(body) {
            continue;
        }
        let autopilot = body
            .get::<Autopilot>()
            .expect("the query reads ships with a leg");
        let what = format!("the autopilot leg of '{}'", id.0);
        let target = |entity: Entity| saved_target(world, transients, &what, entity);
        let action = match autopilot.action {
            AutopilotAction::Stop => SavedAutopilotAction::Stop,
            AutopilotAction::Goto { target: goal } => SavedAutopilotAction::Goto {
                target: target(goal)?,
            },
            AutopilotAction::MatchTarget { target: goal } => SavedAutopilotAction::MatchTarget {
                target: target(goal)?,
            },
            AutopilotAction::GotoPos { position } => SavedAutopilotAction::GotoPos { position },
            AutopilotAction::Orbit { well, plan } => match target(well)? {
                SavedTargetRef::Body(well) => SavedAutopilotAction::Orbit { well, plan },
                _ => {
                    return Err(SectorSnapshotError::NoDurableId {
                        label: format!("the ORBIT well of '{}'", id.0),
                    })
                }
            },
            AutopilotAction::MatchVelocity {
                velocity,
                facing,
                rcs,
            } => SavedAutopilotAction::MatchVelocity {
                velocity,
                facing: facing.map(Vec3::from),
                rcs,
            },
            AutopilotAction::DockApproach { .. } => {
                return Err(SectorSnapshotError::Unsettled {
                    label: what,
                    coord: world.resource::<CurrentSector>().0,
                    reason: UnsettledBody {
                        reason: "its DOCK approach is retiring with the order that let go",
                    },
                });
            }
        };
        legs.push(SavedShipLeg {
            ship: id,
            autopilot: SavedAutopilot {
                action,
                phase: autopilot.phase,
                flip_marker_consumed: autopilot.flip_marker_consumed,
                detour: autopilot.detour,
            },
        });
    }
    Ok(legs)
}

/// One saved leg resolved against the live window: the ship, the leg and
/// the body it flies at.
pub(crate) struct ResolvedShipLeg {
    ship: Entity,
    autopilot: SavedAutopilot,
    body: Option<LiveRef>,
}

/// Resolve the saved legs of a Load against the live window.
///
/// # Errors
///
/// [`Resolve::Wait`] while a ship or a body is not in the window yet;
/// [`Resolve::Refuse`] for an ambiguous key.
pub(crate) fn resolve_ship_legs(
    world: &mut World,
    legs: &[SavedShipLeg],
) -> Result<Vec<ResolvedShipLeg>, Resolve> {
    let mut faults = Faults::default();
    let mut resolved = Vec::new();
    for saved in legs {
        let ship = faults.by_id(
            "a ship flying its own leg",
            &saved.ship,
            live_by_id::<With<SpaceshipRootMarker>>(world, &saved.ship),
        );
        let what = format!("the autopilot leg of '{}'", saved.ship.0);
        let body = match &saved.autopilot.action {
            SavedAutopilotAction::Goto { target }
            | SavedAutopilotAction::MatchTarget { target } => {
                resolve_target(world, &mut faults, &what, target)
            }
            SavedAutopilotAction::Orbit {
                well: SavedBodyRef(well),
                ..
            } => {
                let found = live_by_id::<With<RigidBody>>(world, well);
                faults.by_id(&what, well, found).map(LiveRef::Entity)
            }
            _ => None,
        };
        if let Some(ship) = ship {
            resolved.push(ResolvedShipLeg {
                ship,
                autopilot: saved.autopilot.clone(),
                body,
            });
        }
    }
    faults.into_result().map(|()| resolved)
}

/// Put each resolved leg back on its ship, after the orders put theirs, with
/// `spawned` the transients this frame spawned in save order.
pub(crate) fn apply_ship_legs(world: &mut World, legs: Vec<ResolvedShipLeg>, spawned: &[Entity]) {
    for ResolvedShipLeg {
        ship,
        autopilot,
        body,
    } in legs
    {
        let body = || {
            body.expect("resolve_ship_legs resolves every leg body")
                .entity(spawned)
        };
        let action = match autopilot.action {
            SavedAutopilotAction::Stop => AutopilotAction::Stop,
            SavedAutopilotAction::Goto { .. } => AutopilotAction::Goto { target: body() },
            SavedAutopilotAction::MatchTarget { .. } => {
                AutopilotAction::MatchTarget { target: body() }
            }
            SavedAutopilotAction::GotoPos { position } => AutopilotAction::GotoPos { position },
            SavedAutopilotAction::Orbit { plan, .. } => {
                AutopilotAction::Orbit { well: body(), plan }
            }
            SavedAutopilotAction::MatchVelocity {
                velocity,
                facing,
                rcs,
            } => AutopilotAction::MatchVelocity {
                velocity,
                facing: facing.map(|facing| Dir3::new(facing).expect("a saved facing is a unit")),
                rcs,
            },
        };
        world.entity_mut(ship).insert(Autopilot {
            action,
            phase: autopilot.phase,
            flip_marker_consumed: autopilot.flip_marker_consumed,
            detour: autopilot.detour,
        });
    }
}
