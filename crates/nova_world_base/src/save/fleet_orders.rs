//! The orders the player gave its fleet escorts, as a save keeps them: each
//! escort's Hold or Dock helm order (`crate::fleet_orders`), the latches the
//! helm driver set on it, the leg its autopilot flies and the dock a Dock
//! holds at its station.
//!
//! An escort on Follow carries no order and saves none. A Load puts each
//! saved order back on the frame the player's controls come back
//! ([`super::controls`]), when the station a Dock names is live: the same
//! directive under the same key, the same engaged, completed and
//! interrupted state, the same STOP or DOCK approach with its pair,
//! deadline, clocks and detour corner, and the same dock with its ports,
//! helm and joint frames. The restored dock fires no `OnDocked`. The
//! escort's report queue rides its frozen ship record, so an outcome the
//! scenario layer had not drained at the save is drained on the first tick
//! after the Load.
//!
//! A script's order on an escort rides the escort's frozen ship record
//! ([`FrozenHelmOrder`](nova_ship::prelude::FrozenHelmOrder)), as it does on
//! any AI ship, so this record keeps none.
//!
//! A save waits while an order is between two states: a failed order, which
//! the fleet retires on the next frame, and a Dock whose station is gone or
//! leaves the window, which the fleet releases on the next frame. An escort
//! docked to anything but the player ship or its Dock order's station fails
//! the save ([`SectorSnapshotError::UnsavedDock`]).

use std::collections::{BTreeMap, BTreeSet};

use avian3d::prelude::{JointFrame, RigidBody};
use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{PlayerFleetMarker, SavedBodyRef, StationMarker, UnsettledBody};
use nova_scenario::prelude::echo_restored_dock;
use nova_ship::prelude::{
    restore_docking_connection, AIOrderInterrupted, Autopilot, AutopilotAction, AutopilotPhase,
    DockPlan, DockedShip, DockingConnection, ShipHelmOrder, ShipOrderDirective, ShipOrderEngaged,
    ShipOrderHelmAuthority, ShipOrderReported, ShipOrderReports,
};
use nova_world::prelude::{
    desired_sectors, CurrentSector, SectorRoot, SectorSnapshotError, WorldConfig,
};
use serde::{Deserialize, Serialize};

use super::{
    controls::{freeze_dock, live_section, restorable_dock, Faults, SavedDock, SavedDockHelm},
    ship_legs::order_flies,
    transients::{live_by_id, Resolve},
};
use crate::{
    fleet_orders::{is_fleet_key, FLEET_DOCK_KEY, FLEET_HOLD_KEY},
    NovaLayeredWorld,
};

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
    /// Whether the order reached its completion: the Hold at rest, the Dock
    /// captured.
    pub completed: bool,
    /// Whether the escort's own AI holds the helm for now and the order
    /// waits to take it back.
    pub interrupted: bool,
    /// The leg the autopilot flies; `None` before the order engages, after
    /// the leg ends and while the AI holds the helm.
    pub autopilot: Option<SavedFleetAutopilot>,
    /// The dock a completed Dock holds at its station; `None` on a Hold, and
    /// on a Dock that is not docked there.
    pub dock: Option<SavedDock>,
}

/// A saved fleet order.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedFleetOrderType {
    /// Brake to rest and hold there.
    Hold,
    /// Dock at the station with this id and hold the dock.
    Dock {
        /// The station.
        station: EntityId,
    },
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

/// A saved fleet order leg. Engine units and seconds.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedFleetLegType {
    /// A Hold's brake to rest.
    Stop,
    /// A Dock's approach to the order's station.
    DockApproach {
        /// The selected pair and its corridor; `None` before the first
        /// engaged tick picks one.
        plan: Option<SavedDockPlan>,
        /// Seconds left before the pair's approach overruns.
        deadline: Option<f32>,
        /// Whether the deadline had its one re-arm.
        settled: bool,
        /// Seconds the approach has been engaged.
        engaged_s: f32,
        /// Seconds the approach has held with no clear corridor, in all.
        blocked_s: Option<f32>,
    },
}

/// A saved [`DockPlan`], its ports by section id.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedDockPlan {
    /// The escort's docking section.
    pub own_port: EntityId,
    /// The station's docking section.
    pub station_port: EntityId,
    /// Where the corridor starts on the station port's axis, engine units.
    pub entry: f32,
    /// How far off the axis the escort's port may sit, engine units.
    pub lateral: f32,
}

/// What the save keeps that a fleet order can name.
pub(crate) struct SavedFleetReferents<'a> {
    /// Whether the saved fleet holds an escort with this id.
    pub escort: &'a dyn Fn(&str) -> bool,
    /// Whether a saved station has this id.
    pub station: &'a dyn Fn(&str) -> bool,
    /// Whether the saved ship or station with this id holds this section;
    /// `None` when no ship or station has the id.
    pub section: &'a dyn Fn(&str, &str) -> Option<bool>,
}

/// # Errors
///
/// An order on an escort the fleet does not keep, two orders on one
/// escort, a Dock at a station the save does not keep, a leg of the other
/// order, a leg while the AI holds the helm, a number no session wrote, a
/// pair or dock port no saved ship holds, a dock on a Hold or on a Dock that
/// is not complete, and a dock whose helm the escort holds.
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
        let station = match &order.order {
            SavedFleetOrderType::Hold => None,
            SavedFleetOrderType::Dock { station } => {
                if !(saved.station)(&station.0) {
                    return Err(format!(
                        "the escort '{escort}' docks at '{}', which is no saved station",
                        station.0
                    ));
                }
                Some(station.0.as_str())
            }
        };
        let port = |ship: &str, port: &EntityId| {
            if (saved.section)(ship, &port.0) == Some(true) {
                Ok(())
            } else {
                Err(format!(
                    "the fleet order of '{escort}' names the port '{}' of '{ship}', which is not \
                     saved",
                    port.0
                ))
            }
        };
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
            match (&autopilot.leg, station) {
                (SavedFleetLegType::Stop, None) => {}
                (
                    SavedFleetLegType::DockApproach {
                        plan,
                        deadline,
                        engaged_s,
                        blocked_s,
                        ..
                    },
                    Some(station),
                ) => {
                    let clock = |value: f32| value.is_finite() && value >= 0.0;
                    if !(clock(*engaged_s)
                        && deadline.is_none_or(f32::is_finite)
                        && blocked_s.is_none_or(clock))
                    {
                        return Err(format!(
                            "the dock approach of '{escort}' has a clock no session wrote"
                        ));
                    }
                    if let Some(plan) = plan {
                        if !(plan.entry.is_finite() && plan.lateral.is_finite()) {
                            return Err(format!(
                                "the dock approach of '{escort}' has a corridor no session wrote"
                            ));
                        }
                        port(escort, &plan.own_port)?;
                        port(station, &plan.station_port)?;
                    }
                }
                _ => {
                    return Err(format!(
                        "the escort '{escort}' flies a leg its fleet order does not fly"
                    ));
                }
            }
        }
        if let Some(dock) = &order.dock {
            let (Some(station), true) = (station, order.completed) else {
                return Err(format!(
                    "the escort '{escort}' keeps a dock no completed Dock order holds"
                ));
            };
            if dock.partner.0 .0 != station {
                return Err(format!(
                    "the escort '{escort}' is docked at '{}', not at its order's station",
                    dock.partner.0 .0
                ));
            }
            if dock.helm == SavedDockHelm::Player {
                return Err(format!(
                    "the dock of '{escort}' has a helm the escort holds"
                ));
            }
            for frame in [dock.ship_frame, dock.partner_frame] {
                if !(frame.anchor.is_finite()
                    && frame.basis.is_finite()
                    && frame.basis.is_normalized())
                {
                    return Err(format!(
                        "the dock of '{escort}' has a joint frame no dock built"
                    ));
                }
            }
            port(escort, &dock.ship_port)?;
            port(station, &dock.partner_port)?;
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
/// but the player ship or its Dock order's station.
///
/// # Panics
///
/// On a fleet order whose directive is no Hold or Dock: the fleet installs
/// only those, see [`crate::fleet_orders`].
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
    let radius = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .active_radius;
    let desired = desired_sectors(coord, radius);
    let label = |entity: Entity| {
        world
            .get::<EntityId>(entity)
            .map(|id| id.0.clone())
            .or_else(|| world.get::<Name>(entity).map(ToString::to_string))
            .unwrap_or_else(|| entity.to_string())
    };
    let mut orders = Vec::new();
    for (id, escort) in escorts {
        let unsettled = |reason: &'static str| SectorSnapshotError::Unsettled {
            label: format!("the fleet order of '{id}'"),
            coord,
            reason: UnsettledBody { reason },
        };
        let unsaved_dock = |connection: &DockingConnection| SectorSnapshotError::UnsavedDock {
            first: label(connection.first_ship),
            second: label(connection.second_ship),
        };
        let body = world.entity(escort);
        // The player's controls keep the player ship's dock.
        let dock = body
            .get::<DockedShip>()
            .map(|docked| {
                let connection = world
                    .get::<DockingConnection>(docked.connection)
                    .expect("a docked ship names its live connection");
                (docked.connection, *connection)
            })
            .filter(|(_, connection)| !connection.joins(player));
        // A script's order rides the escort's frozen ship record.
        let Some(order) = body
            .get::<ShipHelmOrder>()
            .filter(|order| is_fleet_key(&order.key))
        else {
            if let Some((_, connection)) = dock {
                return Err(unsaved_dock(&connection));
            }
            continue;
        };
        let interrupted = body.contains::<AIOrderInterrupted>();
        if !(interrupted || body.contains::<ShipOrderHelmAuthority>()) {
            return Err(unsettled("its failed order retires on the next frame"));
        }
        let (saved_order, station) = match order.directive {
            ShipOrderDirective::Hold => (SavedFleetOrderType::Hold, None),
            ShipOrderDirective::Dock { station } => {
                let Ok(live) = world.get_entity(station) else {
                    return Err(unsettled("its dock station is gone"));
                };
                // A Load streams back only the window.
                let cell = live
                    .get::<ChildOf>()
                    .and_then(|parent| world.get::<SectorRoot>(parent.parent()));
                if cell.is_none_or(|cell| !desired.contains(&cell.0)) {
                    return Err(unsettled("its dock station is leaving the window"));
                }
                let station_id = live.get::<EntityId>().cloned().ok_or_else(|| {
                    SectorSnapshotError::NoDurableId {
                        label: format!("the dock station of '{id}'"),
                    }
                })?;
                (
                    SavedFleetOrderType::Dock {
                        station: station_id,
                    },
                    Some(station),
                )
            }
            ref other => panic!(
                "freeze_fleet_orders: the fleet order '{}' of '{id}' is {other:?}, no Hold or Dock",
                order.key
            ),
        };
        let section_id = |section: Entity| world.get::<EntityId>(section).cloned();
        // A leg the escort's own AI flies is saved with the ship's own legs.
        let autopilot = match body.get::<Autopilot>().filter(|_| order_flies(body)) {
            None => None,
            Some(autopilot) => {
                let leg = match (autopilot.action, station) {
                    (AutopilotAction::Stop, None) => SavedFleetLegType::Stop,
                    (
                        AutopilotAction::DockApproach {
                            station: flown,
                            plan,
                            deadline,
                            settled,
                            engaged_s,
                            blocked_s,
                        },
                        Some(station),
                    ) if flown == station => SavedFleetLegType::DockApproach {
                        plan: plan
                            .map(|plan: DockPlan| {
                                let ports = section_id(plan.own_port)
                                    .zip(section_id(plan.station_port))
                                    .ok_or_else(|| unsettled("a port of its dock pair is gone"))?;
                                Ok(SavedDockPlan {
                                    own_port: ports.0,
                                    station_port: ports.1,
                                    entry: plan.entry,
                                    lateral: plan.lateral,
                                })
                            })
                            .transpose()?,
                        deadline,
                        settled,
                        engaged_s,
                        blocked_s,
                    },
                    _ => return Err(unsettled("its autopilot flies no leg of its order")),
                };
                Some(SavedFleetAutopilot {
                    leg,
                    phase: autopilot.phase,
                    flip_marker_consumed: autopilot.flip_marker_consumed,
                    detour: autopilot.detour,
                })
            }
        };
        let completed = body.contains::<ShipOrderReported>();
        let dock = match (dock, station) {
            (None, _) => None,
            (Some((connection, record)), Some(station)) if completed && record.joins(station) => {
                let partner = SavedBodyRef(
                    world
                        .get::<EntityId>(station)
                        .cloned()
                        .expect("the station's id is read above"),
                );
                Some(freeze_dock(world, escort, connection, |_| Ok(partner))?)
            }
            (Some((_, record)), _) => return Err(unsaved_dock(&record)),
        };
        orders.push(SavedFleetOrder {
            escort: EntityId(id.clone()),
            order: saved_order,
            engaged: body.contains::<ShipOrderEngaged>(),
            completed,
            interrupted,
            autopilot,
            dock,
        });
    }
    Ok(orders)
}

/// One saved fleet order resolved against the live window.
pub(crate) struct ResolvedFleetOrder {
    escort: Entity,
    saved: SavedFleetOrder,
    station: Option<Entity>,
    plan: Option<DockPlan>,
    dock: Option<(DockingConnection, [JointFrame; 2])>,
}

/// Resolve the saved fleet `orders` of a Load against the live window.
///
/// # Errors
///
/// [`Resolve::Wait`] while an escort or a station is not live yet.
/// [`Resolve::Refuse`] for an ambiguous id, a pair port that is not live,
/// and a dock [`restorable_dock`] refuses.
pub(crate) fn resolve_saved_fleet_orders(
    world: &mut World,
    orders: &[SavedFleetOrder],
) -> Result<Vec<ResolvedFleetOrder>, Resolve> {
    let mut faults = Faults::default();
    let mut resolved = Vec::with_capacity(orders.len());
    for saved in orders {
        let found = live_by_id::<With<PlayerFleetMarker>>(world, &saved.escort);
        let escort = faults.by_id("the fleet escort", &saved.escort, found);
        let station = match &saved.order {
            SavedFleetOrderType::Hold => None,
            SavedFleetOrderType::Dock { station } => {
                let found = live_by_id::<(With<RigidBody>, With<StationMarker>)>(world, station);
                let what = format!("the dock station of '{}'", saved.escort.0);
                match faults.by_id(&what, station, found) {
                    Some(station) => Some(station),
                    None => continue,
                }
            }
        };
        let Some(escort) = escort else { continue };
        let what = format!("the fleet escort '{}'", saved.escort.0);
        let plan = match (&saved.autopilot, station) {
            (
                Some(SavedFleetAutopilot {
                    leg:
                        SavedFleetLegType::DockApproach {
                            plan: Some(plan), ..
                        },
                    ..
                }),
                Some(station),
            ) => {
                let ports = live_section(world, escort, &plan.own_port).and_then(|own_port| {
                    Ok((own_port, live_section(world, station, &plan.station_port)?))
                });
                match ports {
                    Ok((own_port, station_port)) => Some(DockPlan {
                        own_port,
                        station_port,
                        entry: plan.entry,
                        lateral: plan.lateral,
                    }),
                    Err(reason) => {
                        faults.refuse(format!("the dock pair of {what}: {reason}"));
                        continue;
                    }
                }
            }
            _ => None,
        };
        let dock = match (&saved.dock, station) {
            (Some(dock), Some(station)) => {
                match restorable_dock(world, (escort, &what, false), station, dock) {
                    Ok(dock) => Some(dock),
                    Err(reason) => {
                        faults.refuse(reason);
                        continue;
                    }
                }
            }
            _ => None,
        };
        resolved.push(ResolvedFleetOrder {
            escort,
            saved: saved.clone(),
            station,
            plan,
            dock,
        });
    }
    faults.into_result()?;
    Ok(resolved)
}

/// Put each resolved fleet order back on its escort: the dock, the order,
/// its helm and latches, and its leg.
pub(crate) fn apply_saved_fleet_orders(world: &mut World, resolved: Vec<ResolvedFleetOrder>) {
    for ResolvedFleetOrder {
        escort,
        saved,
        station,
        plan,
        dock,
    } in resolved
    {
        if let Some((record, frames)) = dock {
            let connection = restore_docking_connection(world, record, frames);
            echo_restored_dock(world, connection);
        }
        let resolved = "resolve_saved_fleet_orders resolves a Dock's station";
        let (key, directive) = match saved.order {
            SavedFleetOrderType::Hold => (FLEET_HOLD_KEY, ShipOrderDirective::Hold),
            SavedFleetOrderType::Dock { .. } => (
                FLEET_DOCK_KEY,
                ShipOrderDirective::Dock {
                    station: station.expect(resolved),
                },
            ),
        };
        let mut body = world.entity_mut(escort);
        body.insert(ShipHelmOrder::new(key.to_string(), directive));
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
                let action = match autopilot.leg {
                    SavedFleetLegType::Stop => AutopilotAction::Stop,
                    SavedFleetLegType::DockApproach {
                        deadline,
                        settled,
                        engaged_s,
                        blocked_s,
                        ..
                    } => AutopilotAction::DockApproach {
                        station: station.expect(resolved),
                        plan,
                        deadline,
                        settled,
                        engaged_s,
                        blocked_s,
                    },
                };
                body.insert(Autopilot {
                    action,
                    phase: autopilot.phase,
                    flip_marker_consumed: autopilot.flip_marker_consumed,
                    detour: autopilot.detour,
                });
            }
        }
        info!(
            "nova_world_base: fleet escort '{}' takes its saved {key} order back",
            saved.escort.0
        );
    }
}
