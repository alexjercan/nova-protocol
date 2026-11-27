//! The Ceasefire action: the price that returns an Enemy civilization to
//! Neutral, paid at a docked station.
//!
//! The Factions detail raises a [`CeasefireCommand`] for a table Enemy while
//! the ship is docked at a station that takes it: a station whose
//! civilization has the Enemy as a neighbour. [`apply_ceasefire_commands`]
//! charges the price ([`ceasefire_cr`](nova_world_base::prelude::ceasefire_cr))
//! with a `Ceasefire` credit change on the player ship, pays it to the
//! docked station, and returns the civilization to Neutral ([`ceasefire`]).
//! A frozen station has no live balance to pay, so a Ceasefire is never
//! bought undocked. A station the player owns keeps no civilization's book,
//! and the docked station's own civilization cannot be Enemy, or it would
//! not have admitted the ship. Every result, done or refused, plays its one
//! cue through the Factions pane's [`FactionsRuntime`], where the button is.
//!
//! Touch this module when changing what a Ceasefire moves.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::CreditChangeCauseType;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_world_base::prelude::{ceasefire, enemy_neighbours};

use super::FactionsRuntime;
use crate::pane::ActionOutcomeType;

/// A request to buy a Ceasefire with `civilization` at the docked station,
/// raised by the Factions detail's Ceasefire button.
#[derive(Message, Clone, Debug)]
pub struct CeasefireCommand {
    /// The civilization to end the war with: a living neighbour of the
    /// docked station's that stands Enemy to the player.
    pub civilization: CivilizationId,
}

/// The player ship and the station it is docked with, with the
/// civilization the station keeps the book for.
#[derive(SystemParam)]
pub(crate) struct CeasefireDock<'w, 's> {
    player: Query<
        'w,
        's,
        (Entity, &'static DockedShip),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations: Query<
        'w,
        's,
        &'static TraderMarket,
        (
            With<StationMarker>,
            Without<DerelictShipMarker>,
            Without<OwnedStationMarker>,
        ),
    >,
}

impl CeasefireDock<'_, '_> {
    /// The player ship, the docked station and its civilization, or `None`
    /// while the ship is not docked at a station a civilization keeps.
    pub(crate) fn docked(&self) -> Option<(Entity, Entity, CivilizationId)> {
        let (player, docked) = self.player.single().ok()?;
        let connection = self.connections.get(docked.connection).ok()?;
        let station = if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        };
        let market = self.stations.get(station).ok()?;
        Some((player, station, market.civilization))
    }
}

/// Apply [`CeasefireCommand`]s: a civilization that is an Enemy neighbour of
/// the docked station's and whose price the ship holds returns to Neutral,
/// the price moving with `Ceasefire` credit changes on both sides and the
/// step raising one [`StanceChanged`]. A refusal changes nothing and plays
/// the deny cue.
pub(crate) fn apply_ceasefire_commands(
    mut messages: MessageReader<CeasefireCommand>,
    mut runtime: ResMut<FactionsRuntime>,
    dock: CeasefireDock,
    mut stances: ResMut<CivilizationStances>,
    clock: Res<WorldClock>,
    mut q_credits: Query<(&mut ShipCredits, &mut ShipInventoryReports)>,
    mut commands: Commands,
) {
    for command in messages.read() {
        let Some((player, station, home)) = dock.docked() else {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let name = command.civilization.name();
        let Some((_, price)) = enemy_neighbours(home, &stances)
            .into_iter()
            .find(|(civilization, _)| *civilization == command.civilization)
        else {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let Ok([(mut own_cr, mut own_reports), (mut station_cr, mut station_reports)]) =
            q_credits.get_many_mut([player, station])
        else {
            panic!("ceasefire: the player ship and station {station:?} each carry credits");
        };
        if own_cr.0 < price {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        }
        let Some(paid) = station_cr.0.checked_add(price) else {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let left = own_cr.0 - price;
        own_reports.change_credits(&mut own_cr, left, CreditChangeCauseType::Ceasefire);
        station_reports.change_credits(&mut station_cr, paid, CreditChangeCauseType::Ceasefire);
        let step = ceasefire(&mut stances, command.civilization, clock.play_seconds);
        if let Some(step) = step {
            commands.trigger(StanceChanged(step));
        }
        info!(
            "stance: ceasefire with {name} for {price} cr at {:.1} s of play: {step:?}",
            clock.play_seconds
        );
        runtime.cue.raise(ActionOutcomeType::Done);
    }
}
