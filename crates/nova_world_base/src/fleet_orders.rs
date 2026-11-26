//! Orders the player gives a fleet escort from the Ship pane's Fleet block,
//! from anywhere: follow, hold, and dock at a station the player owns.
//!
//! A fleet escort ([`PlayerFleetMarker`] with its [`AIFollow`] slot) flies
//! formation on the player while no helm order holds its helm. A
//! [`FleetOrderCommand`] puts one there or takes it off:
//!
//! - [`FleetOrderType::Hold`]: a [`ShipOrderDirective::Hold`] under
//!   [`FLEET_HOLD_KEY`]: the escort brakes to rest and stays there.
//! - [`FleetOrderType::Dock`]: a [`ShipOrderDirective::Dock`] at a live
//!   station the player owns, under [`FLEET_DOCK_KEY`]: the escort docks
//!   there and holds the dock.
//! - [`FleetOrderType::Follow`]: the fleet order comes off, and a docked
//!   escort lets go of its dock, so it flies formation again.
//!
//! The escort keeps its slot, its fleet marker and its hire through each
//! order. A helm order is not saved: a Load puts every escort back on
//! Follow. A docked escort's dock is no station record's: when the station
//! leaves the window the dock goes, the order retires and the escort flies
//! formation again.
//!
//! Mining is a run, not an order: the player puts an owned escort on a
//! station's roster (`StationLedgerCommand::Assign`), and the station pays
//! its job fee.

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{OwnedStationMarker, PlayerFleetMarker, StationMarker};
use nova_ship::prelude::{
    cancel_ship_order, AIFollow, DockedShip, DockingReleaseRequest, ShipHelmOrder,
    ShipOrderDirective, ShipOrderHelmAuthority, ShipOrderReports,
};

/// The helm order key a fleet escort's Hold carries.
pub const FLEET_HOLD_KEY: &str = "fleet_hold";

/// The helm order key a fleet escort's Dock carries.
pub const FLEET_DOCK_KEY: &str = "fleet_dock";

/// An order to the fleet escort `ship`.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct FleetOrderCommand {
    /// The escort's ship root.
    pub ship: Entity,
    /// What to do.
    pub order: FleetOrderType,
}

/// What a fleet escort is told to do.
#[derive(Clone, Debug, PartialEq)]
pub enum FleetOrderType {
    /// Fly formation on the player again.
    Follow,
    /// Brake to rest and hold there.
    Hold,
    /// Dock at the live station the player owns with this id, and hold the
    /// dock.
    Dock {
        /// The owned station.
        station: GeneratedBodyId,
    },
}

/// Register the command and its handler.
pub(crate) fn build(app: &mut App) {
    app.add_message::<FleetOrderCommand>();
    app.add_systems(
        Update,
        apply_fleet_orders.run_if(on_message::<FleetOrderCommand>),
    );
}

/// Apply each [`FleetOrderCommand`]. A command for a ship that is no fleet
/// escort, or a Dock at a station that is not a live one the player owns,
/// changes nothing and logs a warning.
pub(crate) fn apply_fleet_orders(
    mut orders: MessageReader<FleetOrderCommand>,
    mut commands: Commands,
    escorts: Query<
        (
            Option<&ShipHelmOrder>,
            Has<DockedShip>,
            Has<ShipOrderReports>,
        ),
        (With<PlayerFleetMarker>, With<AIFollow>),
    >,
    stations: Query<(Entity, &GeneratedBodyId), (With<StationMarker>, With<OwnedStationMarker>)>,
) {
    for command in orders.read() {
        let ship = command.ship;
        let Ok((held, docked, has_reports)) = escorts.get(ship) else {
            warn!("fleet orders: {command:?} refused: no fleet escort");
            continue;
        };
        let directive = match &command.order {
            FleetOrderType::Follow => None,
            FleetOrderType::Hold => Some((FLEET_HOLD_KEY, ShipOrderDirective::Hold)),
            FleetOrderType::Dock { station } => {
                let Some((station, _)) = stations.iter().find(|(_, id)| *id == station) else {
                    warn!("fleet orders: {command:?} refused: no live station of yours");
                    continue;
                };
                Some((FLEET_DOCK_KEY, ShipOrderDirective::Dock { station }))
            }
        };
        let ours = held.is_some_and(|order| is_fleet_key(&order.key));
        if held.is_some() && !ours {
            warn!("fleet orders: {command:?} refused: a script holds the escort's helm");
            continue;
        }
        info!("fleet orders: {ship:?} takes {:?}", command.order);
        commands.queue(move |world: &mut World| {
            cancel_ship_order(world, ship);
            if docked {
                world.trigger(DockingReleaseRequest { entity: ship });
            }
        });
        let Some((key, directive)) = directive else {
            continue;
        };
        if !has_reports {
            commands.entity(ship).insert(ShipOrderReports::default());
        }
        commands.entity(ship).insert((
            ShipHelmOrder::new(key.to_string(), directive),
            ShipOrderHelmAuthority,
        ));
    }
}

/// Whether `key` is a fleet order's.
pub fn is_fleet_key(key: &str) -> bool {
    key == FLEET_HOLD_KEY || key == FLEET_DOCK_KEY
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        build(&mut app);
        app
    }

    fn escort(app: &mut App) -> Entity {
        let leader = app.world_mut().spawn_empty().id();
        app.world_mut()
            .spawn((
                PlayerFleetMarker,
                AIFollow {
                    leader,
                    side: Vec3::X,
                },
            ))
            .id()
    }

    fn order(app: &mut App, ship: Entity, order: FleetOrderType) {
        app.world_mut()
            .write_message(FleetOrderCommand { ship, order });
        app.update();
    }

    fn held(app: &App, ship: Entity) -> Option<(String, ShipOrderDirective, bool)> {
        let body = app.world().entity(ship);
        body.get::<ShipHelmOrder>().map(|order| {
            (
                order.key.clone(),
                order.directive.clone(),
                body.contains::<ShipOrderHelmAuthority>(),
            )
        })
    }

    /// Hold puts a holding stop on the escort's helm and Follow takes it
    /// off again; the escort keeps its slot through both.
    #[test]
    fn hold_takes_the_helm_and_follow_gives_it_back() {
        let mut app = app();
        let ship = escort(&mut app);
        order(&mut app, ship, FleetOrderType::Hold);
        assert_eq!(
            held(&app, ship),
            Some((FLEET_HOLD_KEY.to_string(), ShipOrderDirective::Hold, true))
        );
        order(&mut app, ship, FleetOrderType::Follow);
        assert_eq!(held(&app, ship), None);
        assert!(app.world().entity(ship).contains::<AIFollow>());
        assert!(app.world().entity(ship).contains::<PlayerFleetMarker>());
    }

    /// Dock flies to a live station the player owns, found by its id; a
    /// station the player does not own refuses the order.
    #[test]
    fn dock_goes_only_to_a_live_station_the_player_owns() {
        let mut app = app();
        let ship = escort(&mut app);
        let id =
            |stem: &str| GeneratedBodyId::new(nova_events::prelude::SectorCoord::ORIGIN, stem, 0);
        let owned = app
            .world_mut()
            .spawn((StationMarker, OwnedStationMarker, id("home")))
            .id();
        app.world_mut().spawn((StationMarker, id("other")));

        order(
            &mut app,
            ship,
            FleetOrderType::Dock {
                station: id("other"),
            },
        );
        assert_eq!(held(&app, ship), None, "not the player's station");
        order(
            &mut app,
            ship,
            FleetOrderType::Dock {
                station: id("home"),
            },
        );
        assert_eq!(
            held(&app, ship),
            Some((
                FLEET_DOCK_KEY.to_string(),
                ShipOrderDirective::Dock { station: owned },
                true
            ))
        );
    }

    /// An escort under a script's order is the script's: no fleet order
    /// replaces it.
    #[test]
    fn a_script_order_is_left_alone() {
        let mut app = app();
        let ship = escort(&mut app);
        app.world_mut().entity_mut(ship).insert((
            ShipHelmOrder::new("beat".to_string(), ShipOrderDirective::Stop),
            ShipOrderHelmAuthority,
        ));
        order(&mut app, ship, FleetOrderType::Hold);
        assert_eq!(
            held(&app, ship).map(|(key, ..)| key),
            Some("beat".to_string())
        );
    }
}
