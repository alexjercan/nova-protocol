//! Freeze/thaw of a ship's helm order, for a streamed sector that despawns a
//! live ship and later rebuilds it, and for a save.
//!
//! A Move, an Align, a Stop, a Patrol and an Orbit come back whole: the
//! order, the latches the helm driver set on it, the cursor of a Patrol, the
//! aim an Align holds and the leg its autopilot flies. An escort job's hauler,
//! a station visitor that flies clear and every scenario script's helm order
//! fly one. Without the record a thaw would leave the ship with no order: its
//! installer orders it again from where it stands, the leg starts over from
//! its turn, a visitor's mark moves and a script's beat waits for an outcome
//! that never comes.
//!
//! An Orbit's leg names its well, which is another body. The record keeps the
//! well by its [`EntityId`]; the thaw holds the leg until
//! `resolve_thawed_orbit_legs` finds the live well with that id, on the first
//! fixed tick after the thaw, before the helm driver judges the order.
//!
//! A Hold, a Dock and a Mine are not kept here. A Dock and a Mine name a live
//! entity, so `nova_world_base` saves them by id: a fleet escort's Dock and
//! Hold with the fleet orders, and a live AI ship's Dock and Mine with the
//! world's ship orders. A thawed station worker's Dock, Mine and shift Hold
//! are derived again from its saved run. No script installs a Hold, a Dock or
//! a Mine.

use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{GravityWell, UnsettledBody};

use super::{
    order::{
        patrol_leg_count, AIOrderInterrupted, ScriptedAlign, ScriptedAlignSettled, ShipHelmOrder,
        ShipOrderDirective, ShipOrderEngaged, ShipOrderHelmAuthority, ShipOrderReported,
        ShipOrderReports, SuspendedArrivalStandoff,
    },
    Autopilot, AutopilotAction, AutopilotPhase, FlightArrivalStandoff, OrbitPlan, WellTargetType,
};

/// A ship's helm order when its body froze. Engine units, radians and
/// seconds.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenHelmOrder {
    /// The key the order reports under.
    key: String,
    /// What the order tells the helm, with a Patrol's cursor.
    directive: FrozenHelmDirective,
    /// Whether the order holds the helm ([`ShipOrderHelmAuthority`]).
    authority: bool,
    /// Whether the ship's own AI holds the helm for now
    /// ([`AIOrderInterrupted`]).
    interrupted: bool,
    /// Whether the leg engaged ([`ShipOrderEngaged`]).
    engaged: bool,
    /// Whether the order reported its end ([`ShipOrderReported`]).
    reported: bool,
    /// The ship's own standoff the engaged Move displaced
    /// ([`SuspendedArrivalStandoff`]); `None` while it displaces none.
    displaced_standoff: Option<SuspendedArrivalStandoff>,
    /// Whether the Align's turn holds the helm ([`ScriptedAlign`]).
    aligning: bool,
    /// Whether the Align reached its tolerance ([`ScriptedAlignSettled`]).
    align_settled: bool,
    /// The autopilot leg the order flies; `None` before the leg engages,
    /// after it ends, for an Align and while the AI holds the helm.
    leg: Option<FrozenHelmLeg>,
}

/// The directive of a [`FrozenHelmOrder`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum FrozenHelmDirective {
    Move {
        position: Vec3,
        arrival_standoff: Option<f32>,
    },
    Align {
        look_at: Vec3,
        tolerance: f32,
    },
    Stop,
    Patrol {
        waypoints: Vec<Vec3>,
        leg: usize,
    },
    Orbit {
        well: WellTargetType,
    },
}

/// The autopilot leg of a [`FrozenHelmOrder`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenHelmLeg {
    action: FrozenLegAction,
    phase: AutopilotPhase,
    flip_marker_consumed: bool,
    detour: Option<Vec3>,
}

/// What the leg of a [`FrozenHelmOrder`] flies.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum FrozenLegAction {
    /// To a mark: a Move's, or a Patrol's waypoint.
    GotoPos { position: Vec3 },
    /// To rest: a Stop's.
    Stop,
    /// Round a well, by the well's id, with the plan the maneuver made.
    Orbit {
        /// The well's [`EntityId`].
        well: String,
        plan: Option<OrbitPlan>,
    },
}

/// A thawed Orbit leg waiting for the live well its record names.
#[derive(Component, Clone, Debug)]
pub(crate) struct ThawedOrbitLeg {
    /// The well's [`EntityId`].
    well: String,
    plan: Option<OrbitPlan>,
    phase: AutopilotPhase,
    flip_marker_consumed: bool,
    detour: Option<Vec3>,
}

impl FrozenHelmOrder {
    /// Capture `ship`'s helm order; `None` for no order, a Hold, a Dock or a
    /// Mine (see the module docs).
    ///
    /// # Errors
    ///
    /// [`UnsettledBody`] while the engaged order holds the helm and the
    /// autopilot flies something other than its leg: a replacement is
    /// landing, and the next frame settles it. The same while an Orbit leg
    /// circles a well with no id.
    pub fn freeze(world: &World, ship: Entity) -> Result<Option<Self>, UnsettledBody> {
        let root = world.entity(ship);
        let Some(order) = root.get::<ShipHelmOrder>() else {
            return Ok(None);
        };
        let directive = match &order.directive {
            ShipOrderDirective::Move {
                position,
                arrival_standoff,
            } => FrozenHelmDirective::Move {
                position: *position,
                arrival_standoff: *arrival_standoff,
            },
            ShipOrderDirective::Align { look_at, tolerance } => FrozenHelmDirective::Align {
                look_at: *look_at,
                tolerance: *tolerance,
            },
            ShipOrderDirective::Stop => FrozenHelmDirective::Stop,
            ShipOrderDirective::Patrol { waypoints, leg } => FrozenHelmDirective::Patrol {
                waypoints: waypoints.clone(),
                leg: *leg,
            },
            ShipOrderDirective::Orbit { well } => FrozenHelmDirective::Orbit { well: well.clone() },
            ShipOrderDirective::Hold
            | ShipOrderDirective::Dock { .. }
            | ShipOrderDirective::Mine { .. } => return Ok(None),
        };
        let authority = root.contains::<ShipOrderHelmAuthority>();
        let engaged = root.contains::<ShipOrderEngaged>();
        let pending_orbit = root.get::<ThawedOrbitLeg>();
        // Only an engaged leg that holds the helm flies the order's
        // autopilot; any other maneuver is the AI's own, derived again.
        let leg = match (root.get::<Autopilot>(), pending_orbit) {
            (_, Some(pending)) => Some(FrozenHelmLeg {
                action: FrozenLegAction::Orbit {
                    well: pending.well.clone(),
                    plan: pending.plan,
                },
                phase: pending.phase,
                flip_marker_consumed: pending.flip_marker_consumed,
                detour: pending.detour,
            }),
            (Some(autopilot), None) if authority && engaged => {
                let action = match (&directive, autopilot.action) {
                    (
                        FrozenHelmDirective::Move { position, .. },
                        AutopilotAction::GotoPos { position: flown },
                    ) if flown == *position => FrozenLegAction::GotoPos { position: flown },
                    (
                        FrozenHelmDirective::Patrol { waypoints, leg },
                        AutopilotAction::GotoPos { position: flown },
                    ) if waypoints
                        .get(leg % waypoints.len().max(1))
                        .is_some_and(|waypoint| *waypoint == flown) =>
                    {
                        FrozenLegAction::GotoPos { position: flown }
                    }
                    (FrozenHelmDirective::Stop, AutopilotAction::Stop) => FrozenLegAction::Stop,
                    (FrozenHelmDirective::Orbit { .. }, AutopilotAction::Orbit { well, plan }) => {
                        let Some(id) = world.get::<EntityId>(well) else {
                            return Err(UnsettledBody {
                                reason: "its Orbit order circles a well with no id",
                            });
                        };
                        FrozenLegAction::Orbit {
                            well: id.0.clone(),
                            plan,
                        }
                    }
                    _ => {
                        return Err(UnsettledBody {
                            reason: "its helm order's autopilot flies no leg of the order",
                        });
                    }
                };
                Some(FrozenHelmLeg {
                    action,
                    phase: autopilot.phase,
                    flip_marker_consumed: autopilot.flip_marker_consumed,
                    detour: autopilot.detour,
                })
            }
            _ => None,
        };
        Ok(Some(Self {
            key: order.key.clone(),
            directive,
            authority,
            interrupted: root.contains::<AIOrderInterrupted>(),
            engaged,
            reported: root.contains::<ShipOrderReported>(),
            displaced_standoff: root.get::<SuspendedArrivalStandoff>().copied(),
            aligning: root.contains::<ScriptedAlign>(),
            align_settled: root.contains::<ScriptedAlignSettled>(),
            leg,
        }))
    }

    /// # Errors
    ///
    /// A record no helm wrote: a mark, aim, waypoint, standoff, displaced
    /// standoff or detour corner that is not finite, a standoff or tolerance
    /// below zero, a Patrol with no waypoints or a cursor past its last leg,
    /// an order that holds the helm while the AI holds it, a leg on an order
    /// that does not hold the helm, has not engaged or has reported, a leg
    /// that flies no leg of its directive, an Align turn on another
    /// directive, and a displaced standoff on an order that flies none.
    pub fn validate(&self) -> Result<(), String> {
        let key = &self.key;
        let finite =
            |value: Option<f32>| value.is_none_or(|value| value.is_finite() && value >= 0.0);
        let bad = |what: &str| Err(format!("the helm order '{key}' {what}"));
        match &self.directive {
            FrozenHelmDirective::Move {
                position,
                arrival_standoff,
            } => {
                if !position.is_finite() || !finite(*arrival_standoff) {
                    return bad("has a mark or standoff no helm wrote");
                }
            }
            FrozenHelmDirective::Align { look_at, tolerance } => {
                if !look_at.is_finite() || !finite(Some(*tolerance)) {
                    return bad("has an aim or tolerance no helm wrote");
                }
            }
            FrozenHelmDirective::Stop | FrozenHelmDirective::Orbit { .. } => {}
            FrozenHelmDirective::Patrol { waypoints, leg } => {
                if waypoints.is_empty()
                    || waypoints.iter().any(|waypoint| !waypoint.is_finite())
                    || *leg > patrol_leg_count(waypoints)
                {
                    return bad("has a route or cursor no helm wrote");
                }
            }
        }
        if self.authority && self.interrupted {
            return bad("holds the helm while the AI holds it");
        }
        let aligns = matches!(self.directive, FrozenHelmDirective::Align { .. });
        if (self.aligning || self.align_settled) && !aligns {
            return bad("turns an aim it does not hold");
        }
        if let Some(leg) = &self.leg {
            // A completed Orbit holds its ring; every other leg ends with
            // its report.
            let holds_ring = matches!(self.directive, FrozenHelmDirective::Orbit { .. });
            if !(self.authority && self.engaged) || (self.reported && !holds_ring) {
                return bad("flies a leg it does not hold the helm for");
            }
            let fits = match (&self.directive, &leg.action) {
                (
                    FrozenHelmDirective::Move { position, .. },
                    FrozenLegAction::GotoPos { position: flown },
                ) => position == flown,
                (
                    FrozenHelmDirective::Patrol { waypoints, .. },
                    FrozenLegAction::GotoPos { position },
                ) => waypoints.contains(position),
                (FrozenHelmDirective::Stop, FrozenLegAction::Stop)
                | (FrozenHelmDirective::Orbit { .. }, FrozenLegAction::Orbit { .. }) => true,
                _ => false,
            };
            if !fits {
                return bad("flies a leg of another order");
            }
            if leg.detour.is_some_and(|corner| !corner.is_finite()) {
                return bad("has a detour corner no helm wrote");
            }
        }
        if let Some(SuspendedArrivalStandoff(displaced)) = self.displaced_standoff {
            let flies = matches!(
                self.directive,
                FrozenHelmDirective::Move {
                    arrival_standoff: Some(_),
                    ..
                }
            );
            if !flies || !finite(displaced) {
                return bad("displaced a standoff it does not fly");
            }
        }
        Ok(())
    }

    /// Put the order back on `ship`, a ship root spawned in the same command
    /// batch, with its latches, its displaced standoff, its aim and its leg.
    /// A ship with no report queue gets an empty one, as an installer gives
    /// it.
    pub fn thaw(self, ship: &mut EntityCommands) {
        let directive = match self.directive {
            FrozenHelmDirective::Move {
                position,
                arrival_standoff,
            } => ShipOrderDirective::Move {
                position,
                arrival_standoff,
            },
            FrozenHelmDirective::Align { look_at, tolerance } => {
                if self.aligning {
                    ship.insert(ScriptedAlign { look_at, tolerance });
                }
                if self.align_settled {
                    ship.insert(ScriptedAlignSettled);
                }
                ShipOrderDirective::Align { look_at, tolerance }
            }
            FrozenHelmDirective::Stop => ShipOrderDirective::Stop,
            FrozenHelmDirective::Patrol { waypoints, leg } => {
                ShipOrderDirective::Patrol { waypoints, leg }
            }
            FrozenHelmDirective::Orbit { well } => ShipOrderDirective::Orbit { well },
        };
        if let (
            Some(displaced),
            ShipOrderDirective::Move {
                arrival_standoff: Some(standoff),
                ..
            },
        ) = (self.displaced_standoff, &directive)
        {
            ship.insert((displaced, FlightArrivalStandoff(*standoff)));
        }
        ship.insert(ShipHelmOrder::new(self.key, directive));
        if self.authority {
            ship.insert(ShipOrderHelmAuthority);
        }
        if self.interrupted {
            ship.insert(AIOrderInterrupted);
        }
        if self.engaged {
            ship.insert(ShipOrderEngaged);
        }
        if self.reported {
            ship.insert(ShipOrderReported);
        }
        if let Some(leg) = self.leg {
            let action = match leg.action {
                FrozenLegAction::GotoPos { position } => AutopilotAction::GotoPos { position },
                FrozenLegAction::Stop => AutopilotAction::Stop,
                FrozenLegAction::Orbit { well, plan } => {
                    ship.insert(ThawedOrbitLeg {
                        well,
                        plan,
                        phase: leg.phase,
                        flip_marker_consumed: leg.flip_marker_consumed,
                        detour: leg.detour,
                    });
                    ship.entry::<ShipOrderReports>().or_default();
                    return;
                }
            };
            ship.insert(Autopilot {
                action,
                phase: leg.phase,
                flip_marker_consumed: leg.flip_marker_consumed,
                detour: leg.detour,
            });
        }
        ship.entry::<ShipOrderReports>().or_default();
    }
}

/// Fly every thawed Orbit leg round the live well its record names, with
/// the plan, phase and detour it froze with. A well no live body holds the
/// id of is gone: the leg drops, and the helm driver fails the order as it
/// fails any orbit that lost its well. Two live wells with one id name
/// neither.
pub(crate) fn resolve_thawed_orbit_legs(
    mut commands: Commands,
    q_pending: Query<(Entity, &ThawedOrbitLeg)>,
    q_wells: Query<(Entity, &EntityId), With<GravityWell>>,
) {
    for (ship, pending) in &q_pending {
        let mut matches = q_wells.iter().filter(|(_, id)| id.0 == pending.well);
        let well = match (matches.next(), matches.next()) {
            (Some((well, _)), None) => well,
            _ => {
                warn!(
                    "resolve_thawed_orbit_legs: ship {ship:?} froze orbiting '{}', which no \
                     one live well holds; the leg drops",
                    pending.well
                );
                commands.entity(ship).remove::<ThawedOrbitLeg>();
                continue;
            }
        };
        commands
            .entity(ship)
            .remove::<ThawedOrbitLeg>()
            .insert(Autopilot {
                action: AutopilotAction::Orbit {
                    well,
                    plan: pending.plan,
                },
                phase: pending.phase,
                flip_marker_consumed: pending.flip_marker_consumed,
                detour: pending.detour,
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engaged() -> FrozenHelmOrder {
        FrozenHelmOrder {
            key: "leg".to_string(),
            directive: FrozenHelmDirective::Move {
                position: Vec3::new(10.0, 0.0, -40.0),
                arrival_standoff: Some(2.0),
            },
            authority: true,
            interrupted: false,
            engaged: true,
            reported: false,
            displaced_standoff: Some(SuspendedArrivalStandoff(None)),
            aligning: false,
            align_settled: false,
            leg: Some(FrozenHelmLeg {
                action: FrozenLegAction::GotoPos {
                    position: Vec3::new(10.0, 0.0, -40.0),
                },
                phase: AutopilotPhase::Burn,
                flip_marker_consumed: false,
                detour: None,
            }),
        }
    }

    /// A Load refuses a helm record no helm wrote, rather than fly a mark
    /// no session set or a leg nothing holds the helm for.
    #[test]
    fn a_helm_record_no_helm_wrote_is_refused() {
        assert_eq!(engaged().validate(), Ok(()));
        let refused = [
            FrozenHelmOrder {
                directive: FrozenHelmDirective::Move {
                    position: Vec3::new(f32::NAN, 0.0, 0.0),
                    arrival_standoff: Some(2.0),
                },
                ..engaged()
            },
            FrozenHelmOrder {
                directive: FrozenHelmDirective::Move {
                    position: Vec3::new(10.0, 0.0, -40.0),
                    arrival_standoff: Some(-1.0),
                },
                ..engaged()
            },
            FrozenHelmOrder {
                interrupted: true,
                ..engaged()
            },
            FrozenHelmOrder {
                reported: true,
                ..engaged()
            },
            FrozenHelmOrder {
                directive: FrozenHelmDirective::Move {
                    position: Vec3::new(10.0, 0.0, -40.0),
                    arrival_standoff: None,
                },
                ..engaged()
            },
            FrozenHelmOrder {
                directive: FrozenHelmDirective::Stop,
                displaced_standoff: None,
                ..engaged()
            },
            FrozenHelmOrder {
                aligning: true,
                ..engaged()
            },
            FrozenHelmOrder {
                directive: FrozenHelmDirective::Patrol {
                    waypoints: vec![Vec3::X],
                    leg: 2,
                },
                displaced_standoff: None,
                leg: None,
                ..engaged()
            },
        ];
        for record in refused {
            assert!(record.validate().is_err(), "{record:?}");
        }
    }

    /// A script's Orbit order saved on its ring loads on the same ring: the
    /// thaw holds the leg until the live well with the saved id stands, then
    /// flies it round that well with the plan and phase it froze with. A
    /// second save equals the first.
    #[test]
    fn an_orbit_order_saved_on_its_ring_loads_round_the_same_well() {
        use bevy::ecs::system::RunSystemOnce;
        use nova_gameplay::prelude::GravitySettings;

        let mut world = World::new();
        let well_body = || {
            (
                EntityId::new("moon"),
                GravityWell::from_mass(5_000.0, 40.0, &GravitySettings::default()),
            )
        };
        let well = world.spawn(well_body()).id();
        let plan = OrbitPlan {
            radius: 120.0,
            normal: Vec3::Y,
        };
        let ring = Autopilot {
            action: AutopilotAction::Orbit {
                well,
                plan: Some(plan),
            },
            phase: AutopilotPhase::Hold,
            flip_marker_consumed: false,
            detour: None,
        };
        let ship = world
            .spawn((
                ShipHelmOrder::new(
                    "circle".to_string(),
                    ShipOrderDirective::Orbit {
                        well: WellTargetType::Authored("moon".to_string()),
                    },
                ),
                ShipOrderHelmAuthority,
                ShipOrderEngaged,
                ShipOrderReported,
                ring,
            ))
            .id();
        let frozen = FrozenHelmOrder::freeze(&world, ship)
            .expect("a settled ring freezes")
            .expect("an Orbit order is kept");
        assert_eq!(frozen.validate(), Ok(()));
        world.entity_mut(ship).despawn();
        world.entity_mut(well).despawn();

        let ship = {
            let mut commands = world.commands();
            let mut ship = commands.spawn_empty();
            frozen.clone().thaw(&mut ship);
            ship.id()
        };
        world.flush();
        assert_eq!(
            FrozenHelmOrder::freeze(&world, ship).unwrap(),
            Some(frozen.clone()),
            "a save before the well stands keeps the leg"
        );
        let well = world.spawn(well_body()).id();
        world.run_system_once(resolve_thawed_orbit_legs).unwrap();
        world.flush();
        assert_eq!(
            world.get::<Autopilot>(ship),
            Some(&Autopilot {
                action: AutopilotAction::Orbit {
                    well,
                    plan: Some(plan),
                },
                ..ring
            }),
            "the ship holds the same ring round the new well entity"
        );
        assert!(world.entity(ship).contains::<ShipOrderReported>());
        assert_eq!(
            FrozenHelmOrder::freeze(&world, ship).unwrap(),
            Some(frozen),
            "a second save equals the first"
        );
    }
}
