//! The station helm: the player's view of an owned station it is docked
//! at.
//!
//! A station Switch moves no body. The player's ship stays docked at its
//! port and keeps [`PlayerSpaceshipMarker`]; [`StationHelm`] names the
//! station, and the chase camera, the Hull page and the Inventory take it as
//! their subject. [`SwitchTargets::plan_station`] is the rule: an owned,
//! living station the player's ship is docked at. Switch on the docked
//! ship's row sets the helm back to `None`.

use bevy::prelude::*;
use nova_gameplay::prelude::PlayerSpaceshipMarker;

use super::prelude::*;

/// The helm, its subject and its guard.
pub mod prelude {
    pub use super::{clear_lost_station_helm, StationHelm};
}

/// The owned station root the player holds the helm of, or `None` while it
/// flies its ship. The save keeps it as the station's id.
///
/// [`clear_lost_station_helm`] sets it to `None` when the rule stops
/// holding: the station dies, is sold or despawns, or the player's ship is
/// no longer docked at it.
#[derive(Resource, Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Resource)]
pub struct StationHelm(pub Option<Entity>);

impl StationHelm {
    /// The root the player's view follows: the station while switched, else
    /// `player`.
    pub fn subject(&self, player: Entity) -> Entity {
        self.0.unwrap_or(player)
    }
}

/// Give the helm back to the player's ship when the station rule no longer
/// holds ([`SwitchTargets::plan_station`]): no player ship, or the station
/// is gone, dead, sold or apart from it.
pub fn clear_lost_station_helm(
    mut helm: ResMut<StationHelm>,
    players: Query<Entity, With<PlayerSpaceshipMarker>>,
    targets: SwitchTargets,
) {
    let Some(station) = helm.0 else {
        return;
    };
    let kept = players
        .single()
        .is_ok_and(|player| targets.plan_station(player, station).is_ok());
    if !kept {
        debug!("nova_ship: the station helm on {station} is lost; the ship takes it back");
        helm.0 = None;
    }
}
