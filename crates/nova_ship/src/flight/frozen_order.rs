//! Freeze/thaw of a ship's helm Move order and the cruise cap it flies
//! under, for a streamed sector that despawns a live ship and later rebuilds
//! it, and for a save.
//!
//! A Move names no other body: its mark is a world position. So the order,
//! the latches the helm driver set on it and the `GotoPos` leg its autopilot
//! flies come back whole, with no reference to resolve. An escort job's
//! hauler and a station visitor that flies clear each fly one. Without the
//! record a thaw would leave the ship with no order: its installer orders it
//! again from where it stands, the leg starts over from its turn, and a
//! visitor's mark moves.
//!
//! The other directives are not kept here. A Dock and a Mine name a live
//! entity, so `nova_world_base` saves them by id: a fleet escort's Dock with
//! the fleet orders, and a live AI ship's Dock and Mine with the world's
//! ship orders. A thawed station worker's Dock and Mine are derived again
//! from its saved run. A fleet
//! escort's Hold is saved with its Dock. An Align, Stop, Patrol or Orbit is a
//! scenario script's order, and open-world content installs none.

use bevy::prelude::*;
use nova_gameplay::prelude::UnsettledBody;

use super::{
    order::{
        AIOrderInterrupted, ShipHelmOrder, ShipOrderDirective, ShipOrderEngaged,
        ShipOrderHelmAuthority, ShipOrderReported, ShipOrderReports, SuspendedArrivalStandoff,
    },
    Autopilot, AutopilotAction, AutopilotPhase, FlightArrivalStandoff,
};

/// A ship's helm Move order when its body froze. Engine units and seconds.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenMoveOrder {
    /// The key the order reports under.
    key: String,
    /// The mark, world position.
    position: Vec3,
    /// The arrival standoff the order flies, replacing the ship's own.
    arrival_standoff: Option<f32>,
    /// Whether the order holds the helm ([`ShipOrderHelmAuthority`]).
    authority: bool,
    /// Whether the ship's own AI holds the helm for now
    /// ([`AIOrderInterrupted`]).
    interrupted: bool,
    /// Whether the leg engaged ([`ShipOrderEngaged`]).
    engaged: bool,
    /// Whether the order reported its end ([`ShipOrderReported`]).
    reported: bool,
    /// The ship's own standoff the engaged order displaced
    /// ([`SuspendedArrivalStandoff`]); `None` while it displaces none.
    displaced_standoff: Option<SuspendedArrivalStandoff>,
    /// The `GotoPos` leg the autopilot flies to the mark; `None` before the
    /// leg engages, after it ends and while the AI holds the helm.
    leg: Option<FrozenMoveLeg>,
}

/// The autopilot leg of a [`FrozenMoveOrder`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenMoveLeg {
    phase: AutopilotPhase,
    flip_marker_consumed: bool,
    detour: Option<Vec3>,
}

impl FrozenMoveOrder {
    /// Capture `ship`'s helm order when it is a Move; `None` for no order or
    /// another directive (see the module docs).
    ///
    /// # Errors
    ///
    /// [`UnsettledBody`] while the engaged order holds the helm and the
    /// autopilot flies something other than its mark: a replacement is
    /// landing, and the next frame settles it.
    pub fn freeze(world: &World, ship: Entity) -> Result<Option<Self>, UnsettledBody> {
        let root = world.entity(ship);
        let Some(order) = root.get::<ShipHelmOrder>() else {
            return Ok(None);
        };
        let ShipOrderDirective::Move {
            position,
            arrival_standoff,
        } = order.directive
        else {
            return Ok(None);
        };
        let authority = root.contains::<ShipOrderHelmAuthority>();
        let engaged = root.contains::<ShipOrderEngaged>();
        // Only an engaged leg that holds the helm flies the order's
        // autopilot; any other maneuver is the AI's own, derived again.
        let leg = match root.get::<Autopilot>() {
            Some(autopilot) if authority && engaged => match autopilot.action {
                AutopilotAction::GotoPos { position: flown } if flown == position => {
                    Some(FrozenMoveLeg {
                        phase: autopilot.phase,
                        flip_marker_consumed: autopilot.flip_marker_consumed,
                        detour: autopilot.detour,
                    })
                }
                _ => {
                    return Err(UnsettledBody {
                        reason: "its Move order's autopilot flies no leg to its mark",
                    });
                }
            },
            _ => None,
        };
        Ok(Some(Self {
            key: order.key.clone(),
            position,
            arrival_standoff,
            authority,
            interrupted: root.contains::<AIOrderInterrupted>(),
            engaged,
            reported: root.contains::<ShipOrderReported>(),
            displaced_standoff: root.get::<SuspendedArrivalStandoff>().copied(),
            leg,
        }))
    }

    /// # Errors
    ///
    /// A record no helm wrote: a mark, standoff, displaced standoff or
    /// detour corner that is not finite, a standoff below zero, an order
    /// that holds the helm while the AI holds it, a leg on an order that
    /// does not hold the helm, has not engaged or has reported, and a
    /// displaced standoff on an order that flies none.
    pub fn validate(&self) -> Result<(), String> {
        let key = &self.key;
        let finite =
            |value: Option<f32>| value.is_none_or(|value| value.is_finite() && value >= 0.0);
        if !self.position.is_finite() || !finite(self.arrival_standoff) {
            return Err(format!(
                "the Move order '{key}' has a mark or standoff no helm wrote"
            ));
        }
        if self.authority && self.interrupted {
            return Err(format!(
                "the Move order '{key}' holds the helm while the AI holds it"
            ));
        }
        if let Some(leg) = &self.leg {
            if !(self.authority && self.engaged && !self.reported) {
                return Err(format!(
                    "the Move order '{key}' flies a leg it does not hold the helm for"
                ));
            }
            if leg.detour.is_some_and(|corner| !corner.is_finite()) {
                return Err(format!(
                    "the Move order '{key}' has a detour corner no helm wrote"
                ));
            }
        }
        if let Some(SuspendedArrivalStandoff(displaced)) = self.displaced_standoff {
            if self.arrival_standoff.is_none() || !finite(displaced) {
                return Err(format!(
                    "the Move order '{key}' displaced a standoff it does not fly"
                ));
            }
        }
        Ok(())
    }

    /// Put the order back on `ship`, a ship root spawned in the same command
    /// batch, with its latches, its displaced standoff and its leg. A ship
    /// with no report queue gets an empty one, as an installer gives it.
    pub fn thaw(self, ship: &mut EntityCommands) {
        ship.insert(ShipHelmOrder::new(
            self.key,
            ShipOrderDirective::Move {
                position: self.position,
                arrival_standoff: self.arrival_standoff,
            },
        ));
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
        if let (Some(displaced), Some(standoff)) = (self.displaced_standoff, self.arrival_standoff)
        {
            ship.insert((displaced, FlightArrivalStandoff(standoff)));
        }
        if let Some(leg) = self.leg {
            ship.insert(Autopilot {
                action: AutopilotAction::GotoPos {
                    position: self.position,
                },
                phase: leg.phase,
                flip_marker_consumed: leg.flip_marker_consumed,
                detour: leg.detour,
            });
        }
        ship.entry::<ShipOrderReports>().or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engaged() -> FrozenMoveOrder {
        FrozenMoveOrder {
            key: "leg".to_string(),
            position: Vec3::new(10.0, 0.0, -40.0),
            arrival_standoff: Some(2.0),
            authority: true,
            interrupted: false,
            engaged: true,
            reported: false,
            displaced_standoff: Some(SuspendedArrivalStandoff(None)),
            leg: Some(FrozenMoveLeg {
                phase: AutopilotPhase::Burn,
                flip_marker_consumed: false,
                detour: None,
            }),
        }
    }

    /// A Load refuses a Move record no helm wrote, rather than fly a mark
    /// no session set or a leg nothing holds the helm for.
    #[test]
    fn a_move_record_no_helm_wrote_is_refused() {
        assert_eq!(engaged().validate(), Ok(()));
        let refused = [
            FrozenMoveOrder {
                position: Vec3::new(f32::NAN, 0.0, 0.0),
                ..engaged()
            },
            FrozenMoveOrder {
                arrival_standoff: Some(-1.0),
                ..engaged()
            },
            FrozenMoveOrder {
                interrupted: true,
                ..engaged()
            },
            FrozenMoveOrder {
                reported: true,
                ..engaged()
            },
            FrozenMoveOrder {
                arrival_standoff: None,
                ..engaged()
            },
        ];
        for record in refused {
            assert!(record.validate().is_err(), "{record:?}");
        }
    }
}
