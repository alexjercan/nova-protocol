//! Switch: hand the player's control to another hull of its own.
//!
//! A hull that is yours and together with the hull you control shows
//! Switch ([`SwitchTargets`]): a fleet ship, a parked or working ship, or a
//! living station you own, on its Ships or Stations row. A Switch raises a
//! [`ShipSwitchCommand`]; [`apply_ship_switch_commands`] raises the
//! [`ShipSwitchRequest`] the scenario crate moves the control by.
//!
//! Touch this module when changing what Switch moves.

use bevy::prelude::*;
use nova_events::prelude::Meters;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::{ShipSwitchRequest, SwitchTargets};
use nova_ship::prelude::*;

use super::DealsRuntime;
use crate::{hull::HullRuntime, pane::ActionOutcomeType};

/// A request to move the player's control to the hull `target`, raised by
/// Switch on a Ships or Stations row.
#[derive(Message, Clone, Debug)]
pub struct ShipSwitchCommand {
    /// The hull to control.
    pub target: Entity,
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

/// Apply a Switch by the [`SwitchTargets`] rule: it raises the
/// [`ShipSwitchRequest`] that moves the control. The Hull page's
/// selection, rebind, repair target and part in hand clear, as its hull
/// changes. A refusal changes nothing and plays the deny cue.
pub(crate) fn apply_ship_switch_commands(
    mut messages: MessageReader<ShipSwitchCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut ship: ResMut<HullRuntime>,
    mut held: ResMut<HeldPart>,
    mut commands: Commands,
    targets: SwitchTargets,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    // One Switch moves the control, so a second command this frame would
    // plan against a control already queued to move.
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
    ship.selected = None;
    ship.rebinding = None;
    ship.repair_target = None;
    held.0 = None;
    ship.reselect = None;
    runtime.cue.raise(ActionOutcomeType::Done);
}
