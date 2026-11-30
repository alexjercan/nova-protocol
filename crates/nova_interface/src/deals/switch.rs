//! Switch to a ship of the player's fleet, or another ship it owns.
//!
//! A fleet ship (hired or owned) or an owned ship docked to the player's
//! ship, or docked at the station the player is docked at, shows Switch
//! ([`SwitchTargets`]). A Switch raises a [`ShipSwitchCommand`];
//! [`apply_ship_switch_commands`] raises the [`ShipSwitchRequest`] the
//! scenario crate swaps the hulls from. The ship left takes the target's
//! place: a fleet escort's id, side and hire, or a parked owned hull's port.
//!
//! An owned, living station the player's ship is docked at shows Switch on
//! the Stations pane ([`SwitchTargets::plan_station`]). It raises a
//! [`StationHelmCommand`]: [`apply_station_helm_commands`] sets the
//! [`StationHelm`], which moves no body. Switch on the docked ship's row
//! hands the helm back.
//!
//! Touch this module when changing what Switch moves.

use bevy::prelude::*;
use nova_events::prelude::Meters;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use super::DealsRuntime;
use crate::{pane::ActionOutcomeType, ship::ShipRuntime};

/// A request to move the player to the helm of the fleet or owned ship
/// `target`, raised by the Ships pane's Switch.
#[derive(Message, Clone, Debug)]
pub struct ShipSwitchCommand {
    /// The ship to fly.
    pub target: Entity,
}

/// A request to take the helm of an owned station or hand it back to the
/// docked ship, raised by Switch on the Stations pane's docked station or on
/// the docked ship's row.
#[derive(Message, Clone, Copy, Debug)]
pub struct StationHelmCommand {
    /// The owned station to take the helm of, or `None` for the ship.
    pub station: Option<Entity>,
}

/// The hull's length: the span of its section centres along its longest
/// axis, plus one cell, in metres: `50 m`.
pub(crate) fn hull_length_text(sections: &[DesignSection]) -> String {
    let (low, high) = sections.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(low, high), section| (low.min(section.position), high.max(section.position)),
    );
    let span = (high - low).max_element().max(0.0) + 1.0;
    format!("{:.0} m", Meters::from_engine(span).0)
}

/// Apply the Ships pane's Switch by the [`SwitchTargets`] rule: it raises
/// the [`ShipSwitchRequest`] that swaps the hulls. The selection and any
/// pending rebind or repair target clear, since every section goes. A
/// refusal changes nothing and plays the deny cue.
pub(crate) fn apply_ship_switch_commands(
    mut messages: MessageReader<ShipSwitchCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut ship: ResMut<ShipRuntime>,
    mut held: ResMut<HeldPart>,
    mut helm: ResMut<StationHelm>,
    mut commands: Commands,
    targets: SwitchTargets,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    // One Switch replaces every section, so a second command this frame
    // would plan against sections already queued to despawn.
    let Some(command) = messages.read().last().cloned() else {
        return;
    };
    let Ok(player) = q_player.single() else {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    };
    let place = match targets.plan(player, command.target) {
        Ok(place) => place,
        Err(refusal) => {
            debug!("nova_interface: Switch refused: {refusal:?}");
            runtime.cue.raise(ActionOutcomeType::Refused);
            return;
        }
    };
    commands.trigger(ShipSwitchRequest {
        entity: player,
        target: command.target,
        place,
    });
    // The redock would lose the helm a frame later; the new ship flies now.
    helm.0 = None;
    ship.selected = None;
    ship.rebinding = None;
    ship.repair_target = None;
    held.0 = None;
    ship.reselect = None;
    runtime.cue.raise(ActionOutcomeType::Done);
}

/// Apply a station Switch: set the [`StationHelm`] to the station by the
/// [`SwitchTargets::plan_station`] rule, or hand it back to the ship. The
/// Ship page's selection, rebind, repair target and part in hand clear, as
/// its subject changes.
///
/// # Panics
///
/// When the station fails the rule: the Stations pane offers Switch only
/// where it holds, so a refused helm is a pane fault.
pub(crate) fn apply_station_helm_commands(
    mut messages: MessageReader<StationHelmCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut ship: ResMut<ShipRuntime>,
    mut held: ResMut<HeldPart>,
    mut helm: ResMut<StationHelm>,
    targets: SwitchTargets,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    let Some(command) = messages.read().last().copied() else {
        return;
    };
    if let Some(station) = command.station {
        let player = q_player
            .single()
            .expect("station Switch: the Stations pane offers it to a docked player ship");
        if let Err(refusal) = targets.plan_station(player, station) {
            panic!("station Switch: the helm of {station} is refused ({refusal:?})");
        }
    }
    if helm.0 == command.station {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    }
    helm.0 = command.station;
    ship.selected = None;
    ship.rebinding = None;
    ship.repair_target = None;
    held.0 = None;
    ship.reselect = None;
    runtime.cue.raise(ActionOutcomeType::Done);
}
