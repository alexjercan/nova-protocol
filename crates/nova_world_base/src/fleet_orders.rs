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
//! order. A save keeps each escort's order with its leg and its dock, and a
//! Load puts them back as they stood (`crate::save`).
//!
//! [`retire_fleet_orders`] takes an order off on the frame it can no longer
//! hold, and the escort flies formation again: an order that failed, and a
//! Dock whose station is gone or whose cell leaves the window. A docked
//! escort lets go of its dock first: its dock is no station record's, so a
//! station's cell does not freeze while a fleet escort is docked there
//! (`nova_world::freeze_body`).
//!
//! Mining is a run, not an order: the player puts an owned escort on a
//! station's roster (`StationLedgerCommand::Assign`), and the station pays
//! its job fee.

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{OwnedStationMarker, PlayerFleetMarker, StationMarker};
use nova_ship::prelude::{
    cancel_ship_order, AIFollow, AIOrderInterrupted, DockedShip, DockingReleaseRequest,
    ShipHelmOrder, ShipOrderDirective, ShipOrderHelmAuthority, ShipOrderReported, ShipOrderReports,
};
use nova_world::prelude::{desired_sectors, CurrentSector, SectorRoot, WorldConfig};

use crate::NovaLayeredWorld;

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

/// Register the command, its handler and the retire pass after it.
pub(crate) fn build(app: &mut App) {
    app.add_message::<FleetOrderCommand>();
    app.add_systems(
        Update,
        (
            apply_fleet_orders.run_if(on_message::<FleetOrderCommand>),
            retire_fleet_orders,
        )
            .chain(),
    );
}

/// Take off each fleet order that can no longer hold, and let go of the
/// escort's dock: an order that failed (reported, with no helm and no AI
/// interruption), and a Dock whose station is gone or stands in a cell
/// outside the window. Without an armed world only the first two apply.
pub(crate) fn retire_fleet_orders(
    mut commands: Commands,
    escorts: Query<
        (
            Entity,
            &ShipHelmOrder,
            (
                Has<ShipOrderReported>,
                Has<ShipOrderHelmAuthority>,
                Has<AIOrderInterrupted>,
                Has<DockedShip>,
            ),
        ),
        With<PlayerFleetMarker>,
    >,
    stations: Query<Option<&ChildOf>, With<StationMarker>>,
    roots: Query<&SectorRoot>,
    window: Option<(Res<CurrentSector>, Res<WorldConfig<NovaLayeredWorld>>)>,
) {
    let desired = window.map(|(sector, config)| desired_sectors(sector.0, config.active_radius));
    for (ship, order, (reported, authority, interrupted, docked)) in &escorts {
        if !is_fleet_key(&order.key) {
            continue;
        }
        let why = if reported && !authority && !interrupted {
            Some("it failed")
        } else if let ShipOrderDirective::Dock { station } = order.directive {
            match stations.get(station) {
                Err(_) => Some("its station is gone"),
                Ok(cell) => cell
                    .and_then(|parent| roots.get(parent.parent()).ok())
                    .zip(desired.as_ref())
                    .is_some_and(|(cell, desired)| !desired.contains(&cell.0))
                    .then_some("its station leaves the window"),
            }
        } else {
            None
        };
        let Some(why) = why else { continue };
        info!(
            "fleet orders: {ship:?} drops its {} order: {why}",
            order.key
        );
        commands.queue(move |world: &mut World| {
            cancel_ship_order(world, ship);
            if docked {
                world.trigger(DockingReleaseRequest { entity: ship });
            }
        });
    }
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

    /// A failed fleet order comes off on the next frame, so the escort
    /// flies formation and shows Follow again; a held order and an order its
    /// AI interrupted stay.
    #[test]
    fn a_failed_fleet_order_comes_off_and_the_escort_follows() {
        let mut app = app();
        let [failed, held_on, interrupted] = [(); 3].map(|()| escort(&mut app));
        for ship in [failed, held_on, interrupted] {
            order(&mut app, ship, FleetOrderType::Hold);
        }
        let world = app.world_mut();
        world
            .entity_mut(failed)
            .insert(ShipOrderReported)
            .remove::<ShipOrderHelmAuthority>();
        world.entity_mut(held_on).insert(ShipOrderReported);
        world
            .entity_mut(interrupted)
            .insert(AIOrderInterrupted)
            .remove::<ShipOrderHelmAuthority>();
        app.update();
        assert_eq!(held(&app, failed), None);
        assert!(app.world().entity(failed).contains::<AIFollow>());
        assert!(held(&app, held_on).is_some());
        assert!(held(&app, interrupted).is_some());
    }

    /// A Dock whose station is gone comes off.
    #[test]
    fn a_dock_order_at_a_gone_station_comes_off() {
        let mut app = app();
        let ship = escort(&mut app);
        let id = GeneratedBodyId::new(nova_events::prelude::SectorCoord::ORIGIN, "home", 0);
        let station = app
            .world_mut()
            .spawn((StationMarker, OwnedStationMarker, id.clone()))
            .id();
        order(&mut app, ship, FleetOrderType::Dock { station: id });
        assert!(held(&app, ship).is_some());
        app.world_mut().entity_mut(station).despawn();
        app.update();
        assert_eq!(held(&app, ship), None);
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
