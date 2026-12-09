//! The Dock and Mine helm orders the window's own ships fly, as a save keeps
//! them: a station worker's run order and a visitor's Dock, with the latches
//! the helm driver set on it, the leg its autopilot flies, a Mine's phase and
//! the arrival standoff it displaced.
//!
//! A Dock names a station and a Mine a rock, both live entities, so the ship's
//! frozen record cannot hold them. Without this record a Load would leave the
//! ship with no order: its installer orders it again on the next frame, the
//! leg starts over from its turn and the dock approach picks its pair again,
//! and the ship flies differently from the one saved. A fleet escort's order
//! is the fleet's ([`super::fleet_orders`]); a Move, an Align, a Stop, a
//! Patrol and an Orbit are the ship's own record (`FrozenHelmOrder`).
//!
//! A Load puts each order back on the frame the player's controls come back,
//! when its ship and the station or rock it names are live: the same
//! directive under the same key, the same latches, the same leg with its
//! pair, deadline, clocks and detour corner. A ship's dock rides its
//! station's frozen record.
//!
//! A save waits while an order is between two states: a failed order, which
//! its installer retires on the next frame, a target that is gone or leaves
//! the window, and a leg its order does not fly.

use std::collections::BTreeSet;

use avian3d::prelude::RigidBody;
use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{
    PlayerFleetMarker, PlayerSpaceshipMarker, SpaceshipRootMarker, StationMarker, UnsettledBody,
};
use nova_scenario::prelude::AsteroidMarker;
use nova_ship::prelude::{
    AIOrderInterrupted, Autopilot, AutopilotAction, AutopilotPhase, DockPlan,
    FlightArrivalStandoff, ShipHelmOrder, ShipMining, ShipMiningPhaseType, ShipOrderDirective,
    ShipOrderEngaged, ShipOrderHelmAuthority, ShipOrderReported, ShipOrderReports,
    SuspendedArrivalStandoff,
};
use nova_world::prelude::{
    desired_sectors, CurrentSector, SectorRoot, SectorSnapshotError, WorldConfig,
};
use serde::{Deserialize, Serialize};

use super::{
    controls::{live_section, Faults},
    ship_legs::order_flies,
    transients::{live_by_id, Resolve},
};
use crate::NovaLayeredWorld;

/// One window ship's Dock or Mine helm order as saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShipOrder {
    /// The ship.
    pub ship: EntityId,
    /// The key the order reports under.
    pub key: String,
    /// What the ship was told.
    pub order: SavedShipOrderType,
    /// Whether the order holds the helm ([`ShipOrderHelmAuthority`]).
    pub authority: bool,
    /// Whether the ship's own AI holds the helm for now
    /// ([`AIOrderInterrupted`]).
    pub interrupted: bool,
    /// Whether the helm driver engaged the order's leg
    /// ([`ShipOrderEngaged`]).
    pub engaged: bool,
    /// Whether the order reported its end ([`ShipOrderReported`]).
    pub completed: bool,
    /// The arrival standoff an engaged Mine flies, and the ship's own one it
    /// displaced ([`SuspendedArrivalStandoff`]); `None` while the order
    /// displaces none.
    pub standoff: Option<SavedOrderStandoff>,
    /// The leg an engaged Mine flies ([`ShipMining`]); `None` on a Dock and
    /// before a Mine engages.
    pub mining: Option<SavedMiningPhaseType>,
    /// The leg the autopilot flies; `None` before the order engages, after
    /// the leg ends and while the AI holds the helm (`order_flies`).
    pub autopilot: Option<SavedShipAutopilot>,
}

/// A saved Dock or Mine directive.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedShipOrderType {
    /// Dock at the station with this id and hold the dock.
    Dock {
        /// The station.
        station: EntityId,
    },
    /// Mine the rock with this id.
    Mine {
        /// The rock.
        rock: EntityId,
    },
}

/// The arrival standoff an engaged order flies and the one it displaced.
/// Engine units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedOrderStandoff {
    /// The standoff the order flies ([`FlightArrivalStandoff`]).
    pub flies: f32,
    /// The ship's own standoff; `None` when it had none.
    pub displaced: Option<f32>,
}

/// A saved [`ShipMiningPhaseType`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedMiningPhaseType {
    /// The GOTO to the rock.
    Approach,
    /// Beside the rock, the beam turned onto it.
    Hold,
}

/// The autopilot leg a ship order flies, as saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShipAutopilot {
    /// What the computer does.
    pub leg: SavedShipLegType,
    /// Where the maneuver is.
    pub phase: AutopilotPhase,
    /// Whether the arrival leg's flip is behind the ship.
    pub flip_marker_consumed: bool,
    /// The detour corner the leg flies round a body, world engine units.
    pub detour: Option<Vec3>,
}

/// A saved ship order leg. Engine units and seconds.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedShipLegType {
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
    /// A Mine's GOTO to the order's rock.
    Goto,
    /// A Mine's hold beside the rock.
    MatchVelocity {
        /// The velocity held, world engine units per second.
        velocity: Vec3,
        /// The nose held, a unit vector; `None` holds none.
        facing: Option<Vec3>,
        /// Whether the RCS trims the hold.
        rcs: bool,
    },
}

/// A saved [`DockPlan`], its ports by section id.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedDockPlan {
    /// The ship's docking section.
    pub own_port: EntityId,
    /// The station's docking section.
    pub station_port: EntityId,
    /// Where the corridor starts on the station port's axis, engine units.
    pub entry: f32,
    /// How far off the axis the ship's port may sit, engine units.
    pub lateral: f32,
}

/// What the save keeps that a ship order can name.
pub(crate) struct SavedShipReferents<'a> {
    /// Whether a saved ship has this id.
    pub ship: &'a dyn Fn(&str) -> bool,
    /// Whether a saved station has this id.
    pub station: &'a dyn Fn(&str) -> bool,
    /// Whether a saved body has this id.
    pub body: &'a dyn Fn(&str) -> bool,
    /// Whether the saved ship or station with this id holds this section;
    /// `None` when no ship or station has the id.
    pub section: &'a dyn Fn(&str, &str) -> Option<bool>,
}

/// # Errors
///
/// An order on a ship the save does not keep, two orders on one ship, a
/// Dock at a station or a Mine of a rock the save does not keep, a leg or a
/// mining phase of the other order, a leg while the AI holds the helm, a
/// number no session wrote and a pair port no saved ship holds.
pub(crate) fn validate_ship_orders(
    orders: &[SavedShipOrder],
    saved: &SavedShipReferents<'_>,
) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for order in orders {
        let ship = order.ship.0.as_str();
        if !(saved.ship)(ship) {
            return Err(format!("the helm order of '{ship}' names no saved ship"));
        }
        if !seen.insert(ship) {
            return Err(format!("the ship '{ship}' has two saved helm orders"));
        }
        let station = match &order.order {
            SavedShipOrderType::Dock { station } => {
                if !(saved.station)(&station.0) {
                    return Err(format!(
                        "the ship '{ship}' docks at '{}', which is no saved station",
                        station.0
                    ));
                }
                Some(station.0.as_str())
            }
            SavedShipOrderType::Mine { rock } => {
                if !(saved.body)(&rock.0) {
                    return Err(format!(
                        "the ship '{ship}' mines '{}', which is no saved body",
                        rock.0
                    ));
                }
                None
            }
        };
        if order.mining.is_some() && station.is_some() {
            return Err(format!("the Dock of '{ship}' has a mining phase"));
        }
        if let Some(standoff) = order.standoff {
            let length = |value: f32| value.is_finite() && value >= 0.0;
            if !(length(standoff.flies) && standoff.displaced.is_none_or(length)) {
                return Err(format!(
                    "the order of '{ship}' has a standoff no session wrote"
                ));
            }
        }
        let Some(autopilot) = &order.autopilot else {
            continue;
        };
        if order.interrupted {
            return Err(format!(
                "the ship '{ship}' flies its order's leg while its AI holds the helm"
            ));
        }
        if autopilot.detour.is_some_and(|corner| !corner.is_finite()) {
            return Err(format!(
                "the leg of '{ship}' has a detour corner no session wrote"
            ));
        }
        match (&autopilot.leg, station) {
            (
                SavedShipLegType::DockApproach {
                    plan,
                    deadline,
                    engaged_s,
                    blocked_s,
                    ..
                },
                Some(station),
            ) => {
                let clock = |value: f32| value.is_finite() && value >= 0.0;
                if !(clock(*engaged_s) && deadline.is_none_or(f32::is_finite))
                    || blocked_s.is_some_and(|blocked| !clock(blocked))
                {
                    return Err(format!(
                        "the dock approach of '{ship}' has a clock no session wrote"
                    ));
                }
                if let Some(plan) = plan {
                    if !(plan.entry.is_finite() && plan.lateral.is_finite()) {
                        return Err(format!(
                            "the dock approach of '{ship}' has a corridor no session wrote"
                        ));
                    }
                    for (owner, port) in [(ship, &plan.own_port), (station, &plan.station_port)] {
                        if (saved.section)(owner, &port.0) != Some(true) {
                            return Err(format!(
                                "the dock approach of '{ship}' names the port '{}' of \
                                 '{owner}', which is not saved",
                                port.0
                            ));
                        }
                    }
                }
            }
            (SavedShipLegType::Goto, None) => {}
            (
                SavedShipLegType::MatchVelocity {
                    velocity, facing, ..
                },
                None,
            ) => {
                let unit = |facing: Vec3| facing.is_finite() && facing.is_normalized();
                if !(velocity.is_finite() && facing.is_none_or(unit)) {
                    return Err(format!(
                        "the mining hold of '{ship}' has a reading no session wrote"
                    ));
                }
            }
            _ => {
                return Err(format!(
                    "the ship '{ship}' flies a leg its order does not fly"
                ));
            }
        }
    }
    Ok(())
}

/// The Dock and Mine helm orders of every live ship with an id that is
/// neither the player's nor in its fleet, in id order.
///
/// # Errors
///
/// [`SectorSnapshotError::Unsettled`] while an order is between two states
/// (see the module docs); [`SectorSnapshotError::NoDurableId`] for a target
/// or a pair port with no id.
pub(crate) fn freeze_ship_orders(
    world: &mut World,
) -> Result<Vec<SavedShipOrder>, SectorSnapshotError> {
    let mut ships: Vec<(Entity, EntityId)> = world
        .query_filtered::<(Entity, &EntityId), (
            With<SpaceshipRootMarker>,
            With<ShipHelmOrder>,
            Without<PlayerSpaceshipMarker>,
            Without<PlayerFleetMarker>,
        )>()
        .iter(world)
        .map(|(entity, id)| (entity, id.clone()))
        .collect();
    ships.sort_by(|a, b| a.1 .0.cmp(&b.1 .0));
    let world: &World = world;
    let coord = world.resource::<CurrentSector>().0;
    let desired = desired_sectors(
        coord,
        world
            .resource::<WorldConfig<NovaLayeredWorld>>()
            .active_radius,
    );
    let mut orders = Vec::new();
    for (ship, id) in ships {
        let unsettled = |reason: &'static str| SectorSnapshotError::Unsettled {
            label: format!("the helm order of '{}'", id.0),
            coord,
            reason: UnsettledBody { reason },
        };
        let body = world.entity(ship);
        let order = body
            .get::<ShipHelmOrder>()
            .expect("the query reads ships with an order");
        let target = match order.directive {
            ShipOrderDirective::Dock { station } => station,
            ShipOrderDirective::Mine { rock } => rock,
            // A Move, an Align, a Stop, a Patrol and an Orbit are the ship's
            // own record (`FrozenHelmOrder`); a worker's shift Hold is
            // derived again from its saved run.
            _ => continue,
        };
        let authority = body.contains::<ShipOrderHelmAuthority>();
        let interrupted = body.contains::<AIOrderInterrupted>();
        let completed = body.contains::<ShipOrderReported>();
        if completed && !(authority || interrupted) {
            return Err(unsettled("its failed order retires on the next frame"));
        }
        let Ok(live) = world.get_entity(target) else {
            return Err(unsettled("the body its order names is gone"));
        };
        // A Load streams back only the window.
        let cell = live
            .get::<ChildOf>()
            .and_then(|parent| world.get::<SectorRoot>(parent.parent()));
        if cell.is_none_or(|cell| !desired.contains(&cell.0)) {
            return Err(unsettled("the body its order names is leaving the window"));
        }
        let target_id =
            live.get::<EntityId>()
                .cloned()
                .ok_or_else(|| SectorSnapshotError::NoDurableId {
                    label: format!("the body the order of '{}' names", id.0),
                })?;
        let saved_order = match order.directive {
            ShipOrderDirective::Dock { .. } => SavedShipOrderType::Dock { station: target_id },
            _ => SavedShipOrderType::Mine { rock: target_id },
        };
        let mining = body
            .get::<ShipMining>()
            .filter(|mining| mining.rock == target)
            .map(|mining| match mining.phase {
                ShipMiningPhaseType::Approach => SavedMiningPhaseType::Approach,
                ShipMiningPhaseType::Hold => SavedMiningPhaseType::Hold,
            });
        let standoff = body
            .get::<SuspendedArrivalStandoff>()
            .map(|displaced| SavedOrderStandoff {
                flies: body
                    .get::<FlightArrivalStandoff>()
                    .expect("an order that displaced a standoff flies its own")
                    .0,
                displaced: displaced.0,
            });
        let section_id = |section: Entity| world.get::<EntityId>(section).cloned();
        // A leg the ship's own AI flies is saved with the ship's own legs.
        let autopilot = match body.get::<Autopilot>().filter(|_| order_flies(body)) {
            None => None,
            Some(autopilot) => {
                let leg = match (autopilot.action, &saved_order) {
                    (
                        AutopilotAction::DockApproach {
                            station,
                            plan,
                            deadline,
                            settled,
                            engaged_s,
                            blocked_s,
                        },
                        SavedShipOrderType::Dock { .. },
                    ) if station == target => SavedShipLegType::DockApproach {
                        plan: plan
                            .map(|plan: DockPlan| {
                                let (own_port, station_port) = section_id(plan.own_port)
                                    .zip(section_id(plan.station_port))
                                    .ok_or_else(|| unsettled("a port of its dock pair is gone"))?;
                                Ok(SavedDockPlan {
                                    own_port,
                                    station_port,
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
                    (AutopilotAction::Goto { target: rock }, SavedShipOrderType::Mine { .. })
                        if rock == target =>
                    {
                        SavedShipLegType::Goto
                    }
                    (
                        AutopilotAction::MatchVelocity {
                            velocity,
                            facing,
                            rcs,
                        },
                        SavedShipOrderType::Mine { .. },
                    ) => SavedShipLegType::MatchVelocity {
                        velocity,
                        facing: facing.map(Vec3::from),
                        rcs,
                    },
                    _ => return Err(unsettled("its autopilot flies no leg of its order")),
                };
                Some(SavedShipAutopilot {
                    leg,
                    phase: autopilot.phase,
                    flip_marker_consumed: autopilot.flip_marker_consumed,
                    detour: autopilot.detour,
                })
            }
        };
        orders.push(SavedShipOrder {
            ship: id,
            key: order.key.clone(),
            order: saved_order,
            authority,
            interrupted,
            engaged: body.contains::<ShipOrderEngaged>(),
            completed,
            standoff,
            mining,
            autopilot,
        });
    }
    Ok(orders)
}

/// One saved ship order resolved against the live window.
pub(crate) struct ResolvedShipOrder {
    ship: Entity,
    target: Entity,
    plan: Option<DockPlan>,
    saved: SavedShipOrder,
}

/// Resolve the saved ship `orders` of a Load against the live window.
///
/// # Errors
///
/// [`Resolve::Wait`] while a ship, station or rock is not live yet.
/// [`Resolve::Refuse`] for an ambiguous id and a pair port that is not live.
pub(crate) fn resolve_ship_orders(
    world: &mut World,
    orders: &[SavedShipOrder],
) -> Result<Vec<ResolvedShipOrder>, Resolve> {
    let mut faults = Faults::default();
    let mut resolved = Vec::with_capacity(orders.len());
    for saved in orders {
        let found = live_by_id::<With<SpaceshipRootMarker>>(world, &saved.ship);
        let ship = faults.by_id("an ordered ship", &saved.ship, found);
        let target = match &saved.order {
            SavedShipOrderType::Dock { station } => {
                let found = live_by_id::<(With<RigidBody>, With<StationMarker>)>(world, station);
                faults.by_id(
                    &format!("the dock station of '{}'", saved.ship.0),
                    station,
                    found,
                )
            }
            SavedShipOrderType::Mine { rock } => {
                let found = live_by_id::<With<AsteroidMarker>>(world, rock);
                faults.by_id(&format!("the rock '{}' mines", saved.ship.0), rock, found)
            }
        };
        let (Some(ship), Some(target)) = (ship, target) else {
            continue;
        };
        let plan = match &saved.autopilot {
            Some(SavedShipAutopilot {
                leg:
                    SavedShipLegType::DockApproach {
                        plan: Some(plan), ..
                    },
                ..
            }) => {
                let ports = live_section(world, ship, &plan.own_port).and_then(|own_port| {
                    Ok((own_port, live_section(world, target, &plan.station_port)?))
                });
                match ports {
                    Ok((own_port, station_port)) => Some(DockPlan {
                        own_port,
                        station_port,
                        entry: plan.entry,
                        lateral: plan.lateral,
                    }),
                    Err(reason) => {
                        faults.refuse(format!(
                            "the dock pair of the ship '{}': {reason}",
                            saved.ship.0
                        ));
                        continue;
                    }
                }
            }
            _ => None,
        };
        resolved.push(ResolvedShipOrder {
            ship,
            target,
            plan,
            saved: saved.clone(),
        });
    }
    faults.into_result()?;
    Ok(resolved)
}

/// Put each resolved order back on its ship: the order, its latches, a
/// Mine's phase and standoff, and its leg. What the frame before the
/// restore put on the ship gives way.
pub(crate) fn apply_ship_orders(world: &mut World, resolved: Vec<ResolvedShipOrder>) {
    for ResolvedShipOrder {
        ship,
        target,
        plan,
        saved,
    } in resolved
    {
        let directive = match saved.order {
            SavedShipOrderType::Dock { .. } => ShipOrderDirective::Dock { station: target },
            SavedShipOrderType::Mine { .. } => ShipOrderDirective::Mine { rock: target },
        };
        let mut body = world.entity_mut(ship);
        body.remove::<(
            ShipOrderHelmAuthority,
            AIOrderInterrupted,
            ShipOrderEngaged,
            ShipOrderReported,
            ShipMining,
            SuspendedArrivalStandoff,
            Autopilot,
        )>();
        body.insert(ShipHelmOrder::new(saved.key.clone(), directive));
        if !body.contains::<ShipOrderReports>() {
            body.insert(ShipOrderReports::default());
        }
        if saved.authority {
            body.insert(ShipOrderHelmAuthority);
        }
        if saved.interrupted {
            body.insert(AIOrderInterrupted);
        }
        if saved.engaged {
            body.insert(ShipOrderEngaged);
        }
        if saved.completed {
            body.insert(ShipOrderReported);
        }
        if let Some(standoff) = saved.standoff {
            body.insert((
                FlightArrivalStandoff(standoff.flies),
                SuspendedArrivalStandoff(standoff.displaced),
            ));
        }
        if let Some(phase) = saved.mining {
            body.insert(ShipMining {
                rock: target,
                phase: match phase {
                    SavedMiningPhaseType::Approach => ShipMiningPhaseType::Approach,
                    SavedMiningPhaseType::Hold => ShipMiningPhaseType::Hold,
                },
            });
        }
        if let Some(autopilot) = saved.autopilot {
            let action = match autopilot.leg {
                SavedShipLegType::DockApproach {
                    deadline,
                    settled,
                    engaged_s,
                    blocked_s,
                    ..
                } => AutopilotAction::DockApproach {
                    station: target,
                    plan,
                    deadline,
                    settled,
                    engaged_s,
                    blocked_s,
                },
                SavedShipLegType::Goto => AutopilotAction::Goto { target },
                SavedShipLegType::MatchVelocity {
                    velocity,
                    facing,
                    rcs,
                } => AutopilotAction::MatchVelocity {
                    velocity,
                    facing: facing
                        .map(|facing| Dir3::new(facing).expect("a saved facing is a unit")),
                    rcs,
                },
            };
            body.insert(Autopilot {
                action,
                phase: autopilot.phase,
                flip_marker_consumed: autopilot.flip_marker_consumed,
                detour: autopilot.detour,
            });
        }
        info!(
            "nova_world_base: ship '{}' takes its saved '{}' order back",
            saved.ship.0, saved.key
        );
    }
}
