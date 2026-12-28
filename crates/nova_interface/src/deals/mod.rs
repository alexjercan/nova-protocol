//! The docked station's deals: buy the station, hire a worker, Switch to a
//! hull of your own, move credits to one, and the one cue each result plays.
//!
//! The Ships pane (`crate::ships`) raises [`WorkerDealCommand`] and
//! [`ShipSwitchCommand`] from a row's detail; the Stations pane
//! (`crate::stations`) raises [`StationBuyCommand`] and
//! [`ShipSwitchCommand`]. The handlers here plan
//! each deal with its rule, move the credits and raise the request the
//! scenario crate acts on. Every result (bought, hired, switched or refused)
//! plays one cue: the interface click for a result, the deny buzz for a
//! refusal ([`ActionCue`]); the deal buttons do not click on press.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `ship_credits` | Move credits between the controlled hull and a ship of your own. |
//! | `station_buy` | Buy station: its two-press confirm and its handler. |
//! | `switch` | Switch to a hull of your own, and its handler. |
//! | `worker_deal` | Hire a worker on offer, and the handler. |

mod ship_credits;
mod station_buy;
mod switch;
mod worker_deal;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;

pub use self::{
    ship_credits::ShipCreditsCommand,
    station_buy::{StationBuyCommand, STATION_BUY_BUTTON, STATION_BUY_CANCEL_BUTTON},
    switch::ShipSwitchCommand,
    worker_deal::WorkerDealCommand,
};
pub(crate) use self::{ship_credits::*, station_buy::*, switch::*, worker_deal::*};
use crate::pane::ActionCue;

/// Glob-import surface: `use nova_interface::deals::prelude::*`.
pub mod prelude {
    pub use super::{
        DealsRuntime, ShipCreditsCommand, ShipSwitchCommand, StationBuyCommand, StationDealSystems,
        WorkerDealCommand, STATION_BUY_BUTTON, STATION_BUY_CANCEL_BUTTON,
    };
}

/// The deals' state that outlives a pane: the result cue and the armed
/// station buy.
#[derive(Resource, Default, Debug)]
pub struct DealsRuntime {
    /// The last deal result's cue.
    pub cue: ActionCue,
    /// The first press of Buy station armed it: the button reads Confirm and
    /// the next press buys. Escape, another button, a pane switch, closing
    /// the interface and a refused buy disarm it.
    pub(crate) confirm_buy: bool,
}

/// The living station the player ship is docked with, if any.
#[derive(SystemParam)]
pub(crate) struct StationDock<'w, 's> {
    player: Query<
        'w,
        's,
        &'static DockedShip,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations: Query<'w, 's, (), (With<StationMarker>, Without<DerelictShipMarker>)>,
}

impl StationDock<'_, '_> {
    /// The living station the player ship is docked with.
    pub(crate) fn station(&self) -> Option<Entity> {
        let docked = self.player.single().ok()?;
        let connection = self.connections.get(docked.connection).ok()?;
        [connection.first_ship, connection.second_ship]
            .into_iter()
            .find(|ship| self.stations.contains(*ship))
    }
}

/// Play the cue a result queued.
pub(crate) fn play_deal_cue(
    mut runtime: ResMut<DealsRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    runtime.cue.tick(bank.as_deref(), &mut commands);
}

/// Applies the docked station's deals and plays their cue.
pub(crate) struct StationDealsPlugin;

impl Plugin for StationDealsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DealsRuntime>();
        app.add_message::<ShipSwitchCommand>();
        app.add_message::<ShipCreditsCommand>();
        app.add_message::<WorkerDealCommand>();
        app.add_message::<HireDismissCommand>();
        app.add_message::<StationBuyCommand>();
        app.add_observer(disarm_station_buy_on_other_press);
        app.add_systems(
            Update,
            (
                disarm_station_buy,
                apply_station_buy_commands,
                apply_station_worker_deal_commands,
                apply_ship_credits_commands,
                apply_ship_switch_commands,
                play_deal_cue,
            )
                .chain()
                .in_set(StationDealSystems),
        );
    }
}

/// System set for the deal handlers. It runs before `HullPaneSystems`: a
/// Switch clears the Hull pane's selection, so the Hull pane does not read
/// it back the same frame from sections queued to go.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StationDealSystems;
