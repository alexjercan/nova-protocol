//! The orders the player gave its fleet escorts, as a save keeps them: each
//! escort's Hold helm order (`crate::fleet_orders`), the latches the helm
//! driver set on it and the leg its autopilot flies.
//!
//! An escort on Follow carries no order and saves none. A Load puts each
//! saved order back on the frame the player's controls come back
//! ([`super::controls`]): the same directive under the same key, the same
//! engaged, completed and interrupted state, and the same STOP leg with its
//! detour corner. The escort's report queue rides its frozen ship record, so
//! an outcome the scenario layer had not drained at the save is drained on
//! the first tick after the Load.
//!
//! A script's order on an escort rides the escort's frozen ship record
//! ([`FrozenHelmOrder`](nova_ship::prelude::FrozenHelmOrder)), as it does on
//! any AI ship, so this record keeps none.
//!
//! A save waits while a failed order is between two states: the fleet
//! retires it on the next frame. An escort docked to anything but the player
//! ship fails the save ([`SectorSnapshotError::UnsavedDock`]).

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{PlayerFleetMarker, UnsettledBody};
use nova_ship::prelude::{
    AIOrderInterrupted, Autopilot, AutopilotAction, AutopilotPhase, DockedShip, DockingConnection,
    ShipHelmOrder, ShipOrderDirective, ShipOrderEngaged, ShipOrderHelmAuthority, ShipOrderReported,
    ShipOrderReports,
};
use nova_world::prelude::{CurrentSector, SectorSnapshotError};
use serde::{Deserialize, Serialize};

use super::{
    controls::Faults,
    ship_legs::order_flies,
    transients::{live_by_id, Resolve},
};
use crate::fleet_orders::FLEET_HOLD_KEY;

/// One fleet escort's helm order as saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedFleetOrder {
    /// The escort, by its id in the saved fleet.
    pub escort: EntityId,
    /// What the escort was told.
    pub order: SavedFleetOrderType,
    /// Whether the helm driver engaged the order's leg.
    pub engaged: bool,
    /// Whether the order reached its completion: the Hold at rest.
    pub completed: bool,
    /// Whether the escort's own AI holds the helm for now and the order
    /// waits to take it back.
    pub interrupted: bool,
    /// The leg the autopilot flies; `None` before the order engages, after
    /// the leg ends and while the AI holds the helm.
    pub autopilot: Option<SavedFleetAutopilot>,
}

/// A saved fleet order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedFleetOrderType {
    /// Brake to rest and hold there.
    Hold,
}

/// The autopilot leg a fleet order flies, as saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedFleetAutopilot {
    /// What the computer does.
    pub leg: SavedFleetLegType,
    /// Where the maneuver is.
    pub phase: AutopilotPhase,
    /// Whether the arrival leg's flip is behind the escort.
    pub flip_marker_consumed: bool,
    /// The detour corner the leg flies round a body, world engine units.
    pub detour: Option<Vec3>,
}

/// A saved fleet order leg.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedFleetLegType {
    /// A Hold's brake to rest.
    Stop,
}

/// What the save keeps that a fleet order can name.
pub(crate) struct SavedFleetReferents<'a> {
    /// Whether the saved fleet holds an escort with this id.
    pub escort: &'a dyn Fn(&str) -> bool,
}

/// # Errors
///
/// An order on an escort the fleet does not keep, two orders on one escort,
/// a leg while the AI holds the helm and a detour corner no session wrote.
pub(crate) fn validate_fleet_orders(
    orders: &[SavedFleetOrder],
    saved: &SavedFleetReferents<'_>,
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for order in orders {
        let escort = order.escort.0.as_str();
        if !(saved.escort)(escort) {
            return Err(format!(
                "the fleet order of '{escort}' names no saved escort"
            ));
        }
        if !seen.insert(escort) {
            return Err(format!("the escort '{escort}' has two fleet orders"));
        }
        if let Some(autopilot) = &order.autopilot {
            if order.interrupted {
                return Err(format!(
                    "the escort '{escort}' flies its order's leg while its AI holds the helm"
                ));
            }
            if autopilot.detour.is_some_and(|corner| !corner.is_finite()) {
                return Err(format!(
                    "the leg of '{escort}' has a detour corner no session wrote"
                ));
            }
        }
    }
    Ok(())
}

/// Every fleet escort's order, frozen, in escort id order.
///
/// # Errors
///
/// [`SectorSnapshotError::Unsettled`] while an order is between states, see
/// the module docs.
/// [`SectorSnapshotError::UnsavedDock`] for an escort docked to anything
/// but the player ship.
///
/// # Panics
///
/// On a fleet order whose directive is no Hold: the fleet installs only
/// that, see [`crate::fleet_orders`].
pub(crate) fn freeze_fleet_orders(
    world: &mut World,
    player: Entity,
) -> Result<Vec<SavedFleetOrder>, SectorSnapshotError> {
    let escorts: BTreeMap<String, Entity> = world
        .query_filtered::<(Entity, &EntityId), With<PlayerFleetMarker>>()
        .iter(world)
        .map(|(entity, id)| (id.0.clone(), entity))
        .collect();
    let world: &World = world;
    let coord = world.resource::<CurrentSector>().0;
    let label = |entity: Entity| {
        world
            .get::<EntityId>(entity)
            .map(|id| id.0.clone())
            .or_else(|| world.get::<Name>(entity).map(ToString::to_string))
            .unwrap_or_else(|| entity.to_string())
    };
    let mut orders = Vec::new();
    for (id, escort) in escorts {
        let body = world.entity(escort);
        // The player's controls keep the player ship's dock.
        if let Some(docked) = body.get::<DockedShip>() {
            let connection = world
                .get::<DockingConnection>(docked.connection)
                .expect("a docked ship names its live connection");
            if !connection.joins(player) {
                return Err(SectorSnapshotError::UnsavedDock {
                    first: label(connection.first_ship),
                    second: label(connection.second_ship),
                });
            }
        }
        // A script's order rides the escort's frozen ship record.
        let Some(order) = body
            .get::<ShipHelmOrder>()
            .filter(|order| order.key == FLEET_HOLD_KEY)
        else {
            continue;
        };
        let unsettled = |reason: &'static str| SectorSnapshotError::Unsettled {
            label: format!("the fleet order of '{id}'"),
            coord,
            reason: UnsettledBody { reason },
        };
        let interrupted = body.contains::<AIOrderInterrupted>();
        if !(interrupted || body.contains::<ShipOrderHelmAuthority>()) {
            return Err(unsettled("its failed order retires on the next frame"));
        }
        assert!(
            order.directive == ShipOrderDirective::Hold,
            "freeze_fleet_orders: the fleet order '{}' of '{id}' is {:?}, no Hold",
            order.key,
            order.directive
        );
        // A leg the escort's own AI flies is saved with the ship's own legs.
        let autopilot = match body.get::<Autopilot>().filter(|_| order_flies(body)) {
            None => None,
            Some(autopilot) => {
                let AutopilotAction::Stop = autopilot.action else {
                    return Err(unsettled("its autopilot flies no leg of its order"));
                };
                Some(SavedFleetAutopilot {
                    leg: SavedFleetLegType::Stop,
                    phase: autopilot.phase,
                    flip_marker_consumed: autopilot.flip_marker_consumed,
                    detour: autopilot.detour,
                })
            }
        };
        orders.push(SavedFleetOrder {
            escort: EntityId(id.clone()),
            order: SavedFleetOrderType::Hold,
            engaged: body.contains::<ShipOrderEngaged>(),
            completed: body.contains::<ShipOrderReported>(),
            interrupted,
            autopilot,
        });
    }
    Ok(orders)
}

/// One saved fleet order resolved against the live window.
pub(crate) struct ResolvedFleetOrder {
    escort: Entity,
    saved: SavedFleetOrder,
}

/// Resolve the saved fleet `orders` of a Load against the live window.
///
/// # Errors
///
/// [`Resolve::Wait`] while an escort is not live yet.
/// [`Resolve::Refuse`] for an ambiguous id.
pub(crate) fn resolve_saved_fleet_orders(
    world: &mut World,
    orders: &[SavedFleetOrder],
) -> Result<Vec<ResolvedFleetOrder>, Resolve> {
    let mut faults = Faults::default();
    let mut resolved = Vec::with_capacity(orders.len());
    for saved in orders {
        let found = live_by_id::<With<PlayerFleetMarker>>(world, &saved.escort);
        let Some(escort) = faults.by_id("the fleet escort", &saved.escort, found) else {
            continue;
        };
        resolved.push(ResolvedFleetOrder {
            escort,
            saved: saved.clone(),
        });
    }
    faults.into_result()?;
    Ok(resolved)
}

/// Put each resolved fleet order back on its escort: the order, its helm
/// and latches, and its leg.
pub(crate) fn apply_saved_fleet_orders(world: &mut World, resolved: Vec<ResolvedFleetOrder>) {
    for ResolvedFleetOrder { escort, saved } in resolved {
        let SavedFleetOrderType::Hold = saved.order;
        let mut body = world.entity_mut(escort);
        body.insert(ShipHelmOrder::new(
            FLEET_HOLD_KEY.to_string(),
            ShipOrderDirective::Hold,
        ));
        if saved.interrupted {
            body.insert(AIOrderInterrupted);
        } else {
            body.insert(ShipOrderHelmAuthority);
        }
        if !body.contains::<ShipOrderReports>() {
            body.insert(ShipOrderReports::default());
        }
        if saved.engaged {
            body.insert(ShipOrderEngaged);
        }
        if saved.completed {
            body.insert(ShipOrderReported);
        }
        match saved.autopilot {
            None => {
                body.remove::<Autopilot>();
            }
            Some(autopilot) => {
                let SavedFleetLegType::Stop = autopilot.leg;
                body.insert(Autopilot {
                    action: AutopilotAction::Stop,
                    phase: autopilot.phase,
                    flip_marker_consumed: autopilot.flip_marker_consumed,
                    detour: autopilot.detour,
                });
            }
        }
        info!(
            "nova_world_base: fleet escort '{}' takes its saved {FLEET_HOLD_KEY} order back",
            saved.escort.0
        );
    }
}
