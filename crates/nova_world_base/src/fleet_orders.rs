//! Orders the player gives a fleet escort from the Hull pane's Fleet block,
//! from anywhere: follow and hold.
//!
//! A fleet escort ([`PlayerFleetMarker`] with its [`AIFollow`] slot) flies
//! formation on the player while no helm order holds its helm. A
//! [`FleetOrderCommand`] puts one there or takes it off:
//!
//! - [`FleetOrderType::Hold`]: a [`ShipOrderDirective::Hold`] under
//!   [`FLEET_HOLD_KEY`]: the escort brakes to rest and stays there.
//! - [`FleetOrderType::Follow`]: the fleet order comes off, so the escort
//!   flies formation again.
//!
//! Either order lets go of a dock the escort holds. The escort keeps its
//! slot, its fleet marker and its hire through each order. A save keeps each
//! escort's order with its leg, and a Load puts them back as they stood
//! (`crate::save`).
//!
//! [`retire_fleet_orders`] takes a failed order off on the next frame, and
//! the escort flies formation again.
//!
//! A station job is a run, not an order: the player puts an owned escort on
//! a station's roster (`StationLedgerCommand::Assign`), and the station pays
//! its job fee.

use bevy::{
    ecs::system::{RunSystemOnce, SystemParam},
    prelude::*,
};
use nova_gameplay::prelude::PlayerFleetMarker;
use nova_scenario::prelude::FleetOrdered;
use nova_ship::prelude::{
    cancel_ship_order, AIFollow, AIOrderInterrupted, DockedShip, DockingReleaseRequest,
    ShipHelmOrder, ShipOrderDirective, ShipOrderHelmAuthority, ShipOrderReported, ShipOrderReports,
};

/// The helm order key a fleet escort's Hold carries.
pub const FLEET_HOLD_KEY: &str = "fleet_hold";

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

/// Take off each fleet order that failed (reported, with no helm and no AI
/// interruption), and let go of the escort's dock.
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
) {
    for (ship, order, (reported, authority, interrupted, docked)) in &escorts {
        if order.key != FLEET_HOLD_KEY || !reported || authority || interrupted {
            continue;
        }
        info!(
            "fleet orders: {ship:?} drops its {} order: it failed",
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
/// escort changes nothing and logs a warning.
pub(crate) fn apply_fleet_orders(
    mut orders: MessageReader<FleetOrderCommand>,
    mut ops: FleetOrderOps,
) {
    for command in orders.read() {
        if let Err(why) = ops.apply(command) {
            warn!("fleet orders: {command:?} refused: {why}");
        }
    }
}

/// Apply the same fleet order as the Ships pane and return its actual ruling.
pub fn run_fleet_order(world: &mut World, command: FleetOrderCommand) -> Result<(), &'static str> {
    world
        .run_system_once_with(
            |In(command): In<FleetOrderCommand>, mut ops: FleetOrderOps| ops.apply(&command),
            command,
        )
        .expect("the fleet order system has no required resources")
}

#[derive(SystemParam)]
pub(crate) struct FleetOrderOps<'w, 's> {
    commands: Commands<'w, 's>,
    escorts: Query<
        'w,
        's,
        (
            Option<&'static ShipHelmOrder>,
            Has<DockedShip>,
            Has<ShipOrderReports>,
        ),
        (With<PlayerFleetMarker>, With<AIFollow>),
    >,
}

impl FleetOrderOps<'_, '_> {
    fn apply(&mut self, command: &FleetOrderCommand) -> Result<(), &'static str> {
        let ship = command.ship;
        let (held, docked, has_reports) = self.escorts.get(ship).map_err(|_| "no fleet escort")?;
        let directive = match &command.order {
            FleetOrderType::Follow => None,
            FleetOrderType::Hold => Some((FLEET_HOLD_KEY, ShipOrderDirective::Hold)),
        };
        let ours = held.is_some_and(|order| order.key == FLEET_HOLD_KEY);
        if held.is_some() && !ours {
            return Err("a script holds the escort's helm");
        }
        info!("fleet orders: {ship:?} takes {:?}", command.order);
        self.commands.queue(move |world: &mut World| {
            cancel_ship_order(world, ship);
            if docked {
                world.trigger(DockingReleaseRequest { entity: ship });
            }
        });
        if let Some((key, directive)) = directive {
            if !has_reports {
                self.commands
                    .entity(ship)
                    .insert(ShipOrderReports::default());
            }
            self.commands.entity(ship).insert((
                ShipHelmOrder::new(key.to_string(), directive),
                ShipOrderHelmAuthority,
            ));
        }
        self.commands.trigger(FleetOrdered {
            ship,
            order: match command.order {
                FleetOrderType::Follow => "Follow",
                FleetOrderType::Hold => "Hold",
            },
        });
        Ok(())
    }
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
        run_fleet_order(
            app.world_mut(),
            FleetOrderCommand {
                ship,
                order: FleetOrderType::Hold,
            },
        )
        .unwrap();
        assert_eq!(
            held(&app, ship),
            Some((FLEET_HOLD_KEY.to_string(), ShipOrderDirective::Hold, true))
        );
        run_fleet_order(
            app.world_mut(),
            FleetOrderCommand {
                ship,
                order: FleetOrderType::Follow,
            },
        )
        .unwrap();
        assert_eq!(held(&app, ship), None);
        assert!(app.world().entity(ship).contains::<AIFollow>());
        assert!(app.world().entity(ship).contains::<PlayerFleetMarker>());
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
        assert!(run_fleet_order(
            app.world_mut(),
            FleetOrderCommand {
                ship,
                order: FleetOrderType::Hold
            }
        )
        .is_err());
        assert_eq!(
            held(&app, ship).map(|(key, ..)| key),
            Some("beat".to_string())
        );
    }
}
