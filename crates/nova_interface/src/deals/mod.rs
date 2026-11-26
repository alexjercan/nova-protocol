//! The docked station's deals: buy the station, buy a hull for sale, buy or
//! hire a worker, Switch to a ship the player owns, and the one cue each
//! result plays.
//!
//! The Ships pane (`crate::ships`) raises [`HullBuyCommand`],
//! [`WorkerDealCommand`] and [`ShipSwitchCommand`] from a row's detail; the
//! Stations pane
//! (`crate::stations`) raises [`StationBuyCommand`]. The handlers here plan
//! each deal with its rule, move the credits and raise the request the
//! scenario crate acts on. Every result (bought, hired, switched or refused)
//! plays one cue: the interface click for a result, the deny buzz for a
//! refusal ([`ActionCue`]); the deal buttons do not click on press.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `station_buy` | Buy station: its two-press confirm and its handler. |
//! | `hull_buy` | Buy a hull for sale, Switch to an owned ship, and their handlers. |
//! | `worker_deal` | Buy or hire a worker on offer, and the handler. |

mod hull_buy;
mod station_buy;
mod worker_deal;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;

pub(crate) use self::{hull_buy::*, station_buy::*, worker_deal::*};
pub use self::{
    hull_buy::{HullBuyCommand, ShipSwitchCommand},
    station_buy::{StationBuyCommand, STATION_BUY_ASK, STATION_BUY_BUTTON},
    worker_deal::WorkerDealCommand,
};
use crate::pane::ActionCue;

/// Glob-import surface: `use nova_interface::deals::prelude::*`.
pub mod prelude {
    pub use super::{
        DealsRuntime, HullBuyCommand, ShipSwitchCommand, StationBuyCommand, StationDealSystems,
        WorkerDealCommand, STATION_BUY_ASK, STATION_BUY_BUTTON,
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
        app.add_message::<HullBuyCommand>();
        app.add_message::<ShipSwitchCommand>();
        app.add_message::<WorkerDealCommand>();
        app.add_message::<HireContractCommand>();
        app.add_message::<StationBuyCommand>();
        app.add_observer(disarm_station_buy_on_other_press);
        app.add_systems(
            Update,
            (
                disarm_station_buy,
                apply_station_buy_commands,
                apply_station_hull_buy_commands,
                apply_station_worker_deal_commands,
                apply_ship_switch_commands,
                play_deal_cue,
            )
                .chain()
                .in_set(StationDealSystems),
        );
    }
}

/// System set for the deal handlers. It runs before `ShipPaneSystems`: a
/// Switch clears the Ship pane's selection, so the Ship pane does not read
/// it back the same frame from sections queued to go.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StationDealSystems;
