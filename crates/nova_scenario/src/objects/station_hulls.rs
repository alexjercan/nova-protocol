//! The Switch that moves the player to the helm of another ship of its
//! fleet.
//!
//! [`switch_ship`] answers a [`ShipSwitchRequest`] by a hull swap
//! ([`swap_hulls`]). The ship root stays, so everything that keys on it (the
//! HUD, the world observer, the fleet, the scenario id) keeps its owner: it
//! takes the target's design, state and place and the start-role bindings
//! for it, and [`redock_switched_hull`] docks it where the target was
//! docked. The hull the player leaves takes the target's place and terms,
//! its hold whole: a fleet ship's place is its fleet slot, so the hull left
//! is that escort, under its id, side, hire and helm order; a parked hull's
//! place is its berth, so the hull left parks there ([`ParkedHull`]), the
//! player's own.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::{prelude::*, transform::prelude::PointRotationOutput};
use nova_ship::prelude::*;

use crate::objects::{
    fleet::spawn_fleet_escort,
    parked_hulls::spawn_parked_hull,
    ship_design::prelude::ResolvedShipDesign,
    spaceship::{freeze_ship, prelude::SpaceshipController, rehull_ship, thaw_ship},
    start_role::prelude::start_role_bindings,
};

/// The Switch.
pub mod prelude {
    pub use super::StationHullsPlugin;
}

/// How many frames a switched-to hull tries to dock where the target was
/// docked before it gives up and flies free: a pair the capture gates
/// refuse that long will not pass them by waiting.
const REDOCK_FRAMES: u32 = 30;

/// Marks a ship whose port has yet to dock with `partner` after a Switch:
/// the switched-to hull with the station or the hull it left on a docked
/// pair, or the hull left at a station with that station. `released` is the
/// connection the old port held, which the old port's despawn lets go; a
/// left hull is a fresh root and released nothing.
///
/// `partner_asks`: the partner raises the dock request, not the ship. A
/// hull left by a Switch is a fleet escort just spawned, whose AI behavior
/// starts at `Engage` and refuses a dock it is asked for as Combat until its
/// first behavior tick; the player's root has no AI to refuse with. A
/// station that asks reserves no port against its own request, so a left
/// hull docks at the port the player kept as well.
///
/// `order` is the fleet slot's helm order a left hull takes once the redock
/// ends, docked or not: a Dock installed earlier would fly the hull off the
/// port it lies on, and one installed on the dock holds it there.
///
/// A save waits while it runs ([`freeze_ship`](super::spaceship::freeze_ship)):
/// it lasts a few frames, and a Load could not rebuild it.
#[derive(Component, Clone, Debug)]
pub(crate) struct SwitchRedock {
    partner: Entity,
    partner_asks: bool,
    released: Entity,
    frames: u32,
    order: Option<(ShipHelmOrder, bool)>,
}

/// The fleet slot a fleet ship target holds, which the hull the player
/// leaves takes: its id, follow order, hire, and helm order with whether
/// that order holds the helm.
struct FleetSlot {
    id: GeneratedBodyId,
    follow: AIFollow,
    contract: Option<HireContract>,
    order: Option<(ShipHelmOrder, bool)>,
}

/// Registers the Switch and the redock.
pub struct StationHullsPlugin;

impl Plugin for StationHullsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(switch_ship);
        app.add_systems(Update, redock_switched_hull);
    }
}

/// Move the player to the helm of another ship it owns or hires, as a
/// Ships pane Switch asks. The swap needs the whole world, so it runs as a queued
/// command ([`swap_hulls`]).
fn switch_ship(request: On<ShipSwitchRequest>, mut commands: Commands) {
    let request = request.event().clone();
    commands.queue(move |world: &mut World| swap_hulls(world, request));
}

/// The swap a [`ShipSwitchRequest`] asks for.
///
/// Both hulls freeze. The target despawns, and the ship root is rebuilt
/// from its record where it lay ([`rehull_ship`]), with the start-role
/// bindings for its design ([`switch_controller`]), at the motion of the
/// place, to dock where the target was ([`redock_switched_hull`]). The root
/// takes no job of the target: no hire and no roster entry. The old hull's
/// record thaws where the ship root stood, its hold whole, in the target's
/// place and terms:
///
/// - a fleet ship target: as the fleet escort the target was, under its id,
///   on its side, under its hire and on its station's roster when it was
///   hired ([`FrozenShip::left_in_place`]), and under the helm order the
///   target held, its leg fresh. On a docked pair the ship root docks with
///   it. At a station it docks at the port it lies on when the target held
///   its dock there under a Dock order, and takes that order; else it flies
///   with the fleet from where it stood;
/// - any other target, docked at a station: as a parked hull of the station
///   ([`FrozenShip::parked`]), the player's own, that docks at the port the
///   ship held.
///
/// # Panics
///
/// On a target the player neither owns nor hires, on a pair that is not
/// docked as `place` says, on a docked-pair target that is no fleet escort,
/// and on either hull mid-process: the pane raises a Switch only for a
/// target [`SwitchTargets`] allows.
///
/// [`FrozenShip::left_in_place`]: crate::objects::spaceship::prelude::FrozenShip
/// [`FrozenShip::parked`]: crate::objects::spaceship::prelude::FrozenShip
fn swap_hulls(world: &mut World, request: ShipSwitchRequest) {
    let ShipSwitchRequest {
        entity: ship,
        target,
        place,
    } = request;
    assert!(
        world.get::<OwnedShipMarker>(target).is_some()
            || world.get::<HireContract>(target).is_some(),
        "swap_hulls: {target:?} is not a ship the player owns or hires"
    );
    let Some(docked) = world.get::<DockedShip>(ship).copied() else {
        panic!("swap_hulls: ship {ship:?} is not docked");
    };
    let joined = |world: &World, entity: Entity, partner: Entity| {
        world.get::<DockedShip>(entity).is_some_and(|docked| {
            world
                .get::<DockingConnection>(docked.connection)
                .is_some_and(|connection| connection.joins(partner))
        })
    };
    // The fleet slot the target holds: its id, follow, hire and helm order.
    // A fleet escort docked at a station holds a Dock order there, which
    // the frozen record does not keep.
    let fleet_place = world.get::<PlayerFleetMarker>(target).is_some().then(|| {
        let (Some(id), Some(follow)) = (
            world.get::<GeneratedBodyId>(target).cloned(),
            world.get::<AIFollow>(target).copied(),
        ) else {
            panic!("swap_hulls: fleet ship {target:?} has no id or follow order");
        };
        let order = world
            .get::<ShipHelmOrder>(target)
            .cloned()
            .map(|order| (order, world.get::<ShipOrderHelmAuthority>(target).is_some()));
        FleetSlot {
            id,
            follow,
            contract: world.get::<HireContract>(target).copied(),
            order,
        }
    });
    let place_motion = match place {
        SwitchPlaceType::Station(station) => {
            assert!(
                joined(world, ship, station) && joined(world, target, station),
                "swap_hulls: {ship:?} and {target:?} are not both docked at station {station:?}"
            );
            station
        }
        SwitchPlaceType::DockedPair => {
            assert!(
                joined(world, ship, target),
                "swap_hulls: {ship:?} is not docked with {target:?}"
            );
            assert!(
                fleet_place.is_some(),
                "swap_hulls: {target:?} docked with the player is no fleet escort"
            );
            ship
        }
    };
    let pose = |world: &World, entity: Entity| {
        (
            world
                .get::<Position>(entity)
                .map_or(Vec3::ZERO, |position| position.0),
            world
                .get::<Rotation>(entity)
                .map_or(Quat::IDENTITY, |rotation| rotation.0),
        )
    };
    let (old_at, old_turn) = pose(world, ship);
    let (new_at, new_turn) = pose(world, target);
    let velocity = world
        .get::<LinearVelocity>(place_motion)
        .copied()
        .unwrap_or_default();
    let spin = world
        .get::<AngularVelocity>(place_motion)
        .copied()
        .unwrap_or_default();
    let pilot = world
        .get::<SpaceshipController>(ship)
        .cloned()
        .unwrap_or_else(|| panic!("swap_hulls: ship {ship:?} has no controller"));
    let old_name = world
        .get::<Name>(ship)
        .map_or_else(|| "Former hull".to_string(), ToString::to_string);
    let new_name = world
        .get::<Name>(target)
        .map_or_else(String::new, ToString::to_string);
    let unsettled = |what: &str, unsettled: UnsettledBody| -> ! {
        panic!("swap_hulls: the {what} cannot freeze: {unsettled}")
    };
    let taken = freeze_ship(world, target).unwrap_or_else(|reason| unsettled("target", reason));
    let old = freeze_ship(world, ship).unwrap_or_else(|reason| unsettled("ship", reason));
    let old = old.left_in_place(&taken);
    info!(
        "swap_hulls: ship {ship:?} switches to '{new_name}' at {place:?}, '{old_name}' takes its \
         place"
    );

    world.entity_mut(target).despawn();
    // Posed before the rebuild: each new flight computer seeds its attitude
    // command from the root's Transform as it spawns
    // (`insert_controller_section_target`), and a seed from the old pose
    // turns the new hull off its port before it redocks.
    let new_pose = Transform::from_translation(new_at).with_rotation(new_turn);
    world
        .entity_mut(ship)
        .insert((Position(new_at), Rotation(new_turn), new_pose));
    rehull_ship(world, ship, taken, |resolved| {
        switch_controller(&pilot, resolved)
    });
    // The root takes the new hull's name, so a later Switch leaves this hull
    // under it.
    world
        .entity_mut(ship)
        .insert((Name::new(new_name), velocity, spin));
    // Undocked, the player's hull slews toward the chase camera's aim; aim it
    // along the new hull, or the hull turns toward where the old one looked.
    for mut aim in world.query::<&mut PointRotationOutput>().iter_mut(world) {
        **aim = new_turn;
    }

    let old_pose = Transform::from_translation(old_at).with_rotation(old_turn);
    let partner_asks = place == SwitchPlaceType::DockedPair;
    let partner = match (place, fleet_place) {
        (_, Some(slot)) => {
            let escort = spawn_fleet_escort(
                world,
                (slot.id, old_name),
                old_pose,
                old,
                slot.follow,
                slot.contract,
            );
            world.entity_mut(escort).insert((velocity, spin));
            match place {
                SwitchPlaceType::DockedPair => {
                    if let Some(order) = slot.order {
                        install_slot_order(&mut world.commands(), escort, order);
                        world.flush();
                    }
                    escort
                }
                SwitchPlaceType::Station(station) => {
                    // The target held its dock here under its Dock order,
                    // so the left hull docks at the port it lies on and
                    // takes the order there.
                    let docks_here = slot.order.as_ref().is_some_and(|(order, _)| {
                        order.directive == ShipOrderDirective::Dock { station }
                    });
                    if docks_here {
                        world.entity_mut(escort).insert(SwitchRedock {
                            partner: station,
                            partner_asks: true,
                            released: Entity::PLACEHOLDER,
                            frames: 0,
                            order: slot.order,
                        });
                    } else if let Some(order) = slot.order {
                        install_slot_order(&mut world.commands(), escort, order);
                        world.flush();
                    }
                    station
                }
            }
        }
        (SwitchPlaceType::Station(station), None) => {
            let mut commands = world.commands();
            let mut parked = spawn_parked_hull(&mut commands, station, &old_name, old_pose);
            thaw_ship(&mut parked, old.parked());
            parked.insert((velocity, spin));
            world.flush();
            station
        }
        (SwitchPlaceType::DockedPair, None) => unreachable!("a docked pair reads its fleet slot"),
    };
    world.entity_mut(ship).insert(SwitchRedock {
        partner,
        partner_asks,
        released: docked.connection,
        frames: 0,
        order: None,
    });
}

/// The driver a switched-to hull flies with: the pilot's, its binding table
/// replaced by the start-role scheme for `hull` ([`start_role_bindings`]).
/// No old binding carries over.
///
/// # Panics
///
/// On a pilot that is not player-driven: only the player's pane raises a
/// Switch.
fn switch_controller(
    pilot: &SpaceshipController,
    hull: &ResolvedShipDesign,
) -> SpaceshipController {
    let SpaceshipController::Player(config) = pilot else {
        panic!("switch_ship: the pilot is not player-driven: {pilot:?}");
    };
    let mut config = config.clone();
    config.input_mapping = start_role_bindings(hull);
    SpaceshipController::Player(config)
}

/// Give the hull a Switch left the helm order of its fleet slot, `order`
/// with whether it holds the helm, on a fresh leg.
fn install_slot_order(
    commands: &mut Commands,
    ship: Entity,
    (order, authority): (ShipHelmOrder, bool),
) {
    let mut entity = commands.entity(ship);
    entity.insert(ShipHelmOrder::new(order.key, order.directive));
    entity.insert_if_new(ShipOrderReports::default());
    if authority {
        entity.insert(ShipOrderHelmAuthority);
    }
}

/// Dock a switched-to or left hull's port with its partner, once the port
/// is live and the old dock has let go, then give a left hull its slot's
/// order. A pair the capture gates refuse for [`REDOCK_FRAMES`] is left to
/// fly free, with a warning; a left hull's Dock order then docks it at a
/// free port.
fn redock_switched_hull(
    mut commands: Commands,
    mut q_ships: Query<(Entity, &mut SwitchRedock, &Children, Option<&DockedShip>)>,
    q_ports: Query<
        (),
        (
            With<DockingSectionMarker>,
            Without<DockedPort>,
            Without<SectionInactiveMarker>,
        ),
    >,
) {
    for (ship, mut redock, children, docked) in &mut q_ships {
        match docked {
            Some(docked) if docked.connection != redock.released => {
                debug!("redock_switched_hull: ship {ship:?} docked its new hull");
                commands.entity(ship).remove::<SwitchRedock>();
                if let Some(order) = redock.order.take() {
                    install_slot_order(&mut commands, ship, order);
                }
                continue;
            }
            // The old connection has yet to let go.
            Some(_) => continue,
            None => {}
        }
        if !children.iter().any(|child| q_ports.contains(child)) {
            continue;
        }
        if redock.frames >= REDOCK_FRAMES {
            warn!(
                "redock_switched_hull: ship {ship:?} could not dock its new hull with {:?}",
                redock.partner
            );
            commands.entity(ship).remove::<SwitchRedock>();
            if let Some(order) = redock.order.take() {
                install_slot_order(&mut commands, ship, order);
            }
            continue;
        }
        redock.frames += 1;
        let (entity, target) = if redock.partner_asks {
            (redock.partner, ship)
        } else {
            (ship, redock.partner)
        };
        commands.trigger(DockingConnectionRequest { entity, target });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use nova_events::prelude::Meters;
    use nova_input::prelude::InputSource;

    use super::*;
    use crate::objects::{
        ship_design::prelude::ResolvedSection, spaceship::prelude::PlayerControllerConfig,
    };

    fn section(id: &str, kind: SectionKind) -> ResolvedSection {
        ResolvedSection {
            id: id.to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            config: SectionConfig {
                base: BaseSectionConfig {
                    id: id.to_string(),
                    ..default()
                },
                kind,
            },
        }
    }

    /// A switched-to hull binds its weapons and mining emitters as a start
    /// role's hull does, and keeps none of the old hull's bindings, a rebind
    /// included.
    #[test]
    fn a_switched_to_hull_takes_the_start_role_bindings_and_drops_the_old_ones() {
        let beam = SectionKind::Mining(MiningSectionConfig {
            render_mesh: default(),
            render_mesh_transform: None,
            pulse_sound: default(),
            refusal_sound: default(),
            door_open_sound: default(),
            door_close_sound: default(),
            reach: Meters(100.0),
            pulse_interval_seconds: 1.0,
            carve_radius_cells: 1.5,
        });
        let hull = ResolvedShipDesign {
            sections: vec![
                section("plate", SectionKind::Hull(HullSectionConfig::default())),
                section(
                    "drive",
                    SectionKind::Thruster(ThrusterSectionConfig::default()),
                ),
                section("pdc", SectionKind::Turret(TurretSectionConfig::default())),
                section(
                    "spinal",
                    SectionKind::Railgun(RailgunSectionConfig::default()),
                ),
                section("bay", SectionKind::Torpedo(TorpedoSectionConfig::default())),
                section("beam_a", beam.clone()),
                section("beam_b", beam),
            ],
            ..default()
        };
        let old = SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: BTreeMap::from([
                (
                    "pdc".to_string(),
                    vec![InputSource::Keyboard(KeyCode::KeyQ)],
                ),
                (
                    "old_beam".to_string(),
                    vec![InputSource::Keyboard(KeyCode::KeyB)],
                ),
            ]),
        });

        let SpaceshipController::Player(config) = switch_controller(&old, &hull) else {
            panic!("a switched-to hull stays player-driven");
        };

        assert_eq!(config.input_mapping, start_role_bindings(&hull));
        assert_eq!(
            config.input_mapping.keys().collect::<Vec<_>>(),
            ["bay", "beam_a", "beam_b", "pdc", "spinal"],
            "every weapon and emitter of the new hull is bound and no old section is"
        );
    }
}
