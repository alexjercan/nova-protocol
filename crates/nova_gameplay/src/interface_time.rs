//! Whether the world runs while the TAB interface is open.
//!
//! The interface takes the player's helm: every flight and weapon key is off
//! while it is up ([`PauseStates::blocks_flight`]). It does not have to stop
//! the world, and [`InterfaceTimeType`] is the player's answer. The pause
//! menu, the command modal and the debug window always stop it.

use bevy::prelude::*;

use crate::PauseStates;

/// Glob-import surface: `use nova_gameplay::interface_time::prelude::*`.
pub mod prelude {
    pub use super::{world_runs, InterfaceTimeType};
}

/// What time does while the TAB interface is open.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[reflect(Resource)]
pub enum InterfaceTimeType {
    /// The world goes on at normal speed.
    #[default]
    Runs,
    /// The world stops until the interface closes.
    Stops,
}

impl InterfaceTimeType {
    /// The options, in row order.
    pub const ALL: [Self; 2] = [Self::Runs, Self::Stops];

    /// What the option reads.
    pub fn label(self) -> &'static str {
        match self {
            Self::Runs => "Runs",
            Self::Stops => "Stops",
        }
    }
}

impl PauseStates {
    /// Whether the world moves in this state.
    pub fn world_runs(self, interface: InterfaceTimeType) -> bool {
        match self {
            Self::Unpaused => true,
            Self::Interface => interface == InterfaceTimeType::Runs,
            Self::Paused | Self::Commands | Self::Debug => false,
        }
    }
}

/// Run condition: the world moves. An app with no pause state has nothing
/// that can stop it.
pub fn world_runs(
    pause: Option<Res<State<PauseStates>>>,
    interface: Option<Res<InterfaceTimeType>>,
) -> bool {
    let interface = interface.map_or_else(InterfaceTimeType::default, |interface| *interface);
    pause.is_none_or(|pause| pause.get().world_runs(interface))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_flight_and_an_interface_that_runs_move_the_world() {
        for (state, runs, stops) in [
            (PauseStates::Unpaused, true, true),
            (PauseStates::Interface, true, false),
            (PauseStates::Paused, false, false),
            (PauseStates::Commands, false, false),
            (PauseStates::Debug, false, false),
        ] {
            assert_eq!(
                state.world_runs(InterfaceTimeType::Runs),
                runs,
                "{state:?}, runs"
            );
            assert_eq!(
                state.world_runs(InterfaceTimeType::Stops),
                stops,
                "{state:?}, stops"
            );
        }
    }
}
