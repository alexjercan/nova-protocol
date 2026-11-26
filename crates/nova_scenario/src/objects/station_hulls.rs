//! A station's hull offers, and the Switch that moves the player to the
//! helm of another ship it owns.
//!
//! A generated living station's offers are [`StationHullOffer`]s: the hulls
//! for sale the world generator laid out for its civilization, as whole
//! inline designs. Its first spawn hands them to
//! `crate::objects::parked_hulls`, which holds each at a sale spot beside
//! the station. A buy takes one into the player's fleet
//! (`crate::objects::fleet`); the player stays in the ship it flies.
//!
//! [`switch_ship`] answers a [`ShipSwitchRequest`] by a hull swap
//! ([`swap_hulls`]). The ship root stays, so everything that keys on it (the
//! HUD, the world observer, the fleet, the scenario id) keeps its owner: it
//! takes the target's design, state and place and the start-role bindings
//! for it, and [`redock_switched_hull`] docks it where the target was
//! docked. The hull the player leaves stays the player's, its hold whole,
//! docked where it stood: at a station it parks there
//! ([`ParkedHullType::Owned`]); docked to the target it takes the target's
//! place in the fleet.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::{prelude::*, transform::prelude::PointRotationOutput};
use nova_ship::prelude::*;

use crate::objects::{
    fleet::spawn_fleet_escort,
    parked_hulls::spawn_parked_hull,
    ship_design::prelude::{ResolvedShipDesign, ShipDesign},
    spaceship::{freeze_ship, prelude::SpaceshipController, rehull_ship, thaw_ship},
    start_role::prelude::start_role_bindings,
};

/// The station hull offer and the Switch.
pub mod prelude {
    pub use super::{StationHullOffer, StationHullsPlugin};
}

/// How many frames a switched-to hull tries to dock where the target was
/// docked before it gives up and flies free: a pair the capture gates
/// refuse that long will not pass them by waiting.
const REDOCK_FRAMES: u32 = 30;

/// One hull a generated station sells: the name its list shows and the
/// whole design, inline, every section a prototype of the loaded catalog.
/// The station's first spawn holds it at a sale spot.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StationHullOffer {
    /// The name the list shows (`Vel civilian Mk 1`).
    pub name: String,
    /// The hull a buy spawns.
    pub design: ShipDesign,
}

/// Marks a ship that just switched hulls and whose new port has yet to dock
/// with `partner`: the station, or the hull it left on a docked pair.
/// `released` is the connection the old port held, which the old port's
/// despawn lets go.
///
/// `partner_asks`: the partner raises the dock request, not the ship. A
/// hull left on a docked pair is a fleet escort just spawned, whose AI
/// behavior starts at `Engage` and refuses a dock it is asked for as
/// Combat until its first behavior tick; the player's root has no AI to
/// refuse with.
#[derive(Component, Clone, Copy, Debug)]
struct SwitchRedock {
    partner: Entity,
    partner_asks: bool,
    released: Entity,
    frames: u32,
}

/// Registers the Switch and the redock.
pub struct StationHullsPlugin;

impl Plugin for StationHullsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(switch_ship);
        app.add_systems(Update, redock_switched_hull);
    }
}

/// Move the player to the helm of another ship it owns, as a Ships pane
/// Switch asks. The swap needs the whole world, so it runs as a queued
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
/// place, to dock where the target was ([`redock_switched_hull`]). The old
/// hull's record thaws where the ship root stood, its hold whole, as the
/// player's own:
///
/// - at a station, as a parked hull of the station
///   ([`FrozenShip::parked`](crate::objects::spaceship::prelude::FrozenShip),
///   [`ParkedHullType::Owned`]) that docks at the port the ship held;
/// - on a docked pair, as the fleet escort the target was, under its id
///   and on its side, and the ship root docks with it.
///
/// # Panics
///
/// On a target the player does not own or has hired, on a pair that is not
/// docked as `place` says, on a docked-pair target that is no fleet escort,
/// and on either hull mid-process: the pane raises a Switch only for a
/// target [`SwitchTargets`] allows.
fn swap_hulls(world: &mut World, request: ShipSwitchRequest) {
    let ShipSwitchRequest {
        entity: ship,
        target,
        place,
    } = request;
    assert!(
        world.get::<OwnedShipMarker>(target).is_some()
            && world.get::<HireContract>(target).is_none(),
        "swap_hulls: {target:?} is not a ship the player owns"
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
    let (place_motion, fleet_slot) = match place {
        SwitchPlaceType::Station(station) => {
            assert!(
                joined(world, ship, station) && joined(world, target, station),
                "swap_hulls: {ship:?} and {target:?} are not both docked at station {station:?}"
            );
            (station, None)
        }
        SwitchPlaceType::DockedPair => {
            assert!(
                joined(world, ship, target),
                "swap_hulls: {ship:?} is not docked with {target:?}"
            );
            let (Some(id), Some(follow)) = (
                world.get::<GeneratedBodyId>(target).cloned(),
                world.get::<AIFollow>(target).copied(),
            ) else {
                panic!("swap_hulls: {target:?} docked with the player is no fleet escort");
            };
            (ship, Some((id, follow.side)))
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
    info!("swap_hulls: ship {ship:?} switches to '{new_name}' at {place:?}, '{old_name}' stays the player's");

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
    let partner_asks = fleet_slot.is_some();
    let partner = match (place, fleet_slot) {
        (SwitchPlaceType::Station(station), _) => {
            let mut commands = world.commands();
            let mut parked = spawn_parked_hull(
                &mut commands,
                station,
                &old_name,
                ParkedHullType::Owned,
                old_pose,
            );
            thaw_ship(&mut parked, old.parked());
            parked.insert((velocity, spin));
            world.flush();
            station
        }
        (SwitchPlaceType::DockedPair, Some((id, side))) => {
            let follow = AIFollow { leader: ship, side };
            let escort = spawn_fleet_escort(world, (id, old_name), old_pose, old, follow, None);
            world.entity_mut(escort).insert((velocity, spin));
            escort
        }
        (SwitchPlaceType::DockedPair, None) => unreachable!("a docked pair reads its fleet slot"),
    };
    world.entity_mut(ship).insert(SwitchRedock {
        partner,
        partner_asks,
        released: docked.connection,
        frames: 0,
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

/// Dock a switched-to hull's port with its partner, once the port is live
/// and the old dock has let go. A pair the capture gates refuse for
/// [`REDOCK_FRAMES`] is left to fly free, with a warning.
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
