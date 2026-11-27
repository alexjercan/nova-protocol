//! Switch: the player moves to the helm of another ship of its fleet.
//!
//! A ship joins the fleet one way: a hire ([`FleetJoinRequest`]). The
//! player keeps flying the ship it flies, and takes another one only by a
//! Switch, which needs the two ships together:
//!
//! - the target is docked to the player's ship
//!   ([`SwitchPlaceType::DockedPair`]), or
//! - both are docked at the same station ([`SwitchPlaceType::Station`]):
//!   an owned ship parked there ([`ParkedHull`]) or a fleet ship docked
//!   there.
//!
//! A target is the player's: its own ship ([`OwnedShipMarker`]) or a ship
//! it hires ([`HireContract`]). [`plan_switch`] is the rule and
//! [`SwitchTargets`] reads it off the world. A [`ShipSwitchRequest`] asks
//! the scenario crate to swap the hulls: the player's root takes the
//! target's hull, and the hull it leaves takes the target's place and
//! terms. A fleet ship's place is its fleet slot: the hull left is that
//! escort, under its id, side and hire. A parked hull's place is its berth:
//! the hull left parks there, the player's own.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::{HireContract, OwnedShipMarker, StationMarker};

use super::prelude::*;

/// The rule, its reading and the request.
pub mod prelude {
    pub use super::{
        plan_switch, ShipSwitchRequest, SwitchPlaceType, SwitchRefusalType, SwitchTargets,
    };
}

/// Where a Switch happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchPlaceType {
    /// The target is docked to the player's ship.
    DockedPair,
    /// The player's ship and the target are both docked at this station
    /// root.
    Station(Entity),
}

/// Why a ship is no Switch target, in check order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchRefusalType {
    /// The ship is neither the player's own nor hired by it.
    NotYours,
    /// The ship is neither docked to the player's ship nor at the station
    /// the player's ship is docked at.
    Apart,
}

/// Asks to move the player from the ship root `entity` to the ship
/// `target` it owns or hires, which stands at `place`. Raised by the Ships
/// pane's Switch after [`plan_switch`] allowed it; the scenario crate
/// observes it.
#[derive(EntityEvent, Clone, Debug)]
pub struct ShipSwitchRequest {
    /// The player's ship root.
    pub entity: Entity,
    /// The owned or hired ship the player moves to.
    pub target: Entity,
    /// Where the two ships stand together.
    pub place: SwitchPlaceType,
}

/// Whether the player's ship may switch to `target`.
///
/// `player_dock` is the root the player's ship is docked with and whether it
/// is a station; `target_dock` is the root the target is docked with.
/// `yours` says the target is the player's own ship or a ship it hires.
///
/// # Errors
///
/// The first [`SwitchRefusalType`] that holds.
pub fn plan_switch(
    player: Entity,
    player_dock: Option<(Entity, bool)>,
    target: Entity,
    target_dock: Option<Entity>,
    yours: bool,
) -> Result<SwitchPlaceType, SwitchRefusalType> {
    if !yours {
        return Err(SwitchRefusalType::NotYours);
    }
    match (player_dock, target_dock) {
        (Some((partner, _)), Some(back)) if partner == target && back == player => {
            Ok(SwitchPlaceType::DockedPair)
        }
        (Some((station, true)), Some(at)) if at == station => Ok(SwitchPlaceType::Station(station)),
        _ => Err(SwitchRefusalType::Apart),
    }
}

/// The world as [`plan_switch`] reads it: each ship's dock partner, whether
/// a root is a station, and whether a ship is owned or hired.
#[derive(SystemParam)]
pub struct SwitchTargets<'w, 's> {
    ships: Query<
        'w,
        's,
        (
            Option<&'static DockedShip>,
            Has<OwnedShipMarker>,
            Has<HireContract>,
        ),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations: Query<'w, 's, (), With<StationMarker>>,
}

impl SwitchTargets<'_, '_> {
    /// The root `ship` is docked with, if any.
    fn partner(&self, ship: Entity) -> Option<Entity> {
        let (dock, ..) = self.ships.get(ship).ok()?;
        let connection = self.connections.get(dock?.connection).ok()?;
        Some(if connection.first_ship == ship {
            connection.second_ship
        } else {
            connection.first_ship
        })
    }

    /// Whether the player's ship `player` may switch to `target`, and
    /// where.
    ///
    /// # Errors
    ///
    /// The first [`SwitchRefusalType`] that holds; a target that is no
    /// ship is [`SwitchRefusalType::NotYours`].
    pub fn plan(
        &self,
        player: Entity,
        target: Entity,
    ) -> Result<SwitchPlaceType, SwitchRefusalType> {
        let Ok((_, owned, hired)) = self.ships.get(target) else {
            return Err(SwitchRefusalType::NotYours);
        };
        let player_dock = self
            .partner(player)
            .map(|partner| (partner, self.stations.contains(partner)));
        plan_switch(
            player,
            player_dock,
            target,
            self.partner(target),
            owned || hired,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entities() -> (Entity, Entity, Entity, Entity) {
        let mut world = World::new();
        (
            world.spawn_empty().id(),
            world.spawn_empty().id(),
            world.spawn_empty().id(),
            world.spawn_empty().id(),
        )
    }

    #[test]
    fn a_ship_of_the_player_docked_to_it_is_a_switch_target() {
        let (player, target, ..) = entities();
        assert_eq!(
            plan_switch(player, Some((target, false)), target, Some(player), true),
            Ok(SwitchPlaceType::DockedPair)
        );
    }

    #[test]
    fn a_ship_of_the_player_docked_at_its_station_is_a_switch_target() {
        let (player, target, station, _) = entities();
        assert_eq!(
            plan_switch(player, Some((station, true)), target, Some(station), true),
            Ok(SwitchPlaceType::Station(station))
        );
    }

    #[test]
    fn a_ship_the_player_neither_owns_nor_hires_is_no_switch_target() {
        let (player, target, station, _) = entities();
        assert_eq!(
            plan_switch(player, Some((station, true)), target, Some(station), false),
            Err(SwitchRefusalType::NotYours)
        );
    }

    #[test]
    fn a_ship_of_the_player_apart_from_it_is_no_switch_target() {
        let (player, target, station, other) = entities();
        // Undocked target, player docked at a station.
        assert_eq!(
            plan_switch(player, Some((station, true)), target, None, true),
            Err(SwitchRefusalType::Apart)
        );
        // Docked at another station.
        assert_eq!(
            plan_switch(player, Some((station, true)), target, Some(other), true),
            Err(SwitchRefusalType::Apart)
        );
        // Both docked to the same ship that is not a station.
        assert_eq!(
            plan_switch(player, Some((other, false)), target, Some(other), true),
            Err(SwitchRefusalType::Apart)
        );
        // The player undocked.
        assert_eq!(
            plan_switch(player, None, target, Some(station), true),
            Err(SwitchRefusalType::Apart)
        );
    }
}
