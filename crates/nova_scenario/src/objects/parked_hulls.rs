//! The ships the player owns and left at a station, docked at its ports.
//!
//! A parked hull is a ship root of its own and inert: nobody drives it, it
//! is Neutral, every capability is off and it is not lootable
//! ([`FrozenShip::parked`]). It is the player's ([`OwnedShipMarker`]). It is
//! no body of any cell: it freezes into the station's record
//! ([`freeze_parked_hulls`]) and despawns with the station
//! ([`ParkedHulls`]).
//!
//! A thawed station's hulls arrive as [`PendingParkedHulls`].
//! [`park_pending_hulls`] spawns them once the station's sections are live,
//! each where it froze relative to the station, moving as the station
//! moves, and [`dock_parked_hulls`] docks each with the port it lies on.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use crate::objects::spaceship::{freeze_ship, prelude::FrozenShip, thaw_ship};

/// The parked hull records, the pending list and the plugin.
pub mod prelude {
    pub use super::{
        freeze_parked_hulls, parked_envelopes, FrozenParkedHull, ParkedHullsPlugin,
        PendingParkedHulls,
    };
}

/// How many frames a parked hull asks to dock before it gives up and drifts
/// inert, with a warning: a pair the capture gates refuse that long will not
/// pass them by waiting.
const BERTH_FRAMES: u32 = 30;

/// A parked hull frozen with its station: its name, where it lay in the
/// station root's frame and its ship record, already parked
/// ([`FrozenShip::parked`]). It moves with the station, so it keeps no
/// motion of its own.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenParkedHull {
    name: String,
    pose: Transform,
    ship: FrozenShip,
}

impl FrozenParkedHull {
    /// The name the list shows.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the hull lay in the station root's frame, engine units.
    pub fn pose(&self) -> Transform {
        self.pose
    }

    /// The hull's ship record.
    pub fn ship(&self) -> &FrozenShip {
        &self.ship
    }
}

/// The hulls a station root has yet to park, inserted by a thaw.
/// [`park_pending_hulls`] takes it once the station's ports are live.
#[derive(Component, Clone, Debug)]
pub struct PendingParkedHulls(pub Vec<FrozenParkedHull>);

/// A parked hull that has yet to dock, and how many frames it has
/// asked.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct ParkedHullBerth {
    frames: u32,
}

/// Parks and docks the hulls a station holds.
pub struct ParkedHullsPlugin;

impl Plugin for ParkedHullsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (park_pending_hulls, dock_parked_hulls).chain());
    }
}

/// A body's pose as avian holds it, or its `Transform` before avian has
/// seen it.
fn body_pose(world: &World, entity: Entity) -> (Vec3, Quat) {
    let body = world.entity(entity);
    match (body.get::<Position>(), body.get::<Rotation>()) {
        (Some(position), Some(rotation)) => (position.0, rotation.0),
        _ => {
            let transform = body
                .get::<Transform>()
                .unwrap_or_else(|| panic!("parked hulls: {entity} has no pose"));
            (transform.translation, transform.rotation)
        }
    }
}

/// Freeze every hull parked at `station`, each where it lies in the station
/// root's frame.
///
/// # Errors
///
/// [`UnsettledBody`] while the station still has hulls to park, or while a
/// parked hull is mid-process ([`freeze_ship`]).
///
/// # Panics
///
/// On a parked hull with no name: the park names it.
pub fn freeze_parked_hulls(
    world: &World,
    station: Entity,
) -> Result<Vec<FrozenParkedHull>, UnsettledBody> {
    let root = world.entity(station);
    if root.contains::<PendingParkedHulls>() {
        return Err(UnsettledBody {
            reason: "the station has hulls still to park",
        });
    }
    let Some(hulls) = root.get::<ParkedHulls>() else {
        return Ok(Vec::new());
    };
    let (at, turn) = body_pose(world, station);
    let inverse = turn.inverse();
    hulls
        .iter()
        .map(|hull| {
            let body = world.entity(hull);
            let (position, rotation) = body_pose(world, hull);
            let pose = Transform::from_translation(inverse * (position - at))
                .with_rotation((inverse * rotation).normalize());
            Ok(FrozenParkedHull {
                name: body
                    .get::<Name>()
                    .unwrap_or_else(|| panic!("freeze_parked_hulls: hull {hull} has no name"))
                    .to_string(),
                pose,
                ship: freeze_ship(world, hull)?.parked(),
            })
        })
        .collect()
}

/// Spawn one parked hull of `station` at `pose`, the player's own, with
/// the berth that docks it. The caller builds the ship and sets its motion
/// on the returned commands.
pub(crate) fn spawn_parked_hull<'a>(
    commands: &'a mut Commands,
    station: Entity,
    name: &str,
    pose: Transform,
) -> EntityCommands<'a> {
    commands.spawn((
        Name::new(name.to_string()),
        pose,
        GlobalTransform::from(pose),
        Visibility::Visible,
        ParkedHull(station),
        ParkedHullBerth::default(),
        OwnedShipMarker,
    ))
}

/// Park every station's pending hulls once its sections are live, each
/// where it froze relative to the station, moving as the station moves, to
/// dock there.
///
/// The station's pose is its `Transform`: a station spawned this frame has
/// no avian pose yet, and the thaw sets the `Transform`.
fn park_pending_hulls(
    mut commands: Commands,
    q_stations: Query<(
        Entity,
        &PendingParkedHulls,
        &Transform,
        Option<&LinearVelocity>,
        Option<&AngularVelocity>,
        Has<ShipDesignSections>,
    )>,
) {
    for (station, pending, transform, velocity, spin, sections) in &q_stations {
        // The section spawn has yet to run.
        if !sections {
            continue;
        }
        let velocity = velocity.copied().unwrap_or_default();
        let spin = spin.copied().unwrap_or_default();
        for frozen in &pending.0 {
            let pose = *transform * frozen.pose;
            let mut hull = spawn_parked_hull(&mut commands, station, &frozen.name, pose);
            thaw_ship(&mut hull, frozen.ship.clone());
            // The hull rides the station's spin about its root: a port at an
            // arm's tip moves at `spin x arm` on top of the station's
            // velocity, and the dock's motion gate measures it.
            let arm = pose.translation - transform.translation;
            hull.insert((LinearVelocity(velocity.0 + spin.0.cross(arm)), spin));
        }
        commands.entity(station).remove::<PendingParkedHulls>();
    }
}

/// The envelope ([`design_envelope`]) of every hull parked at a port of
/// `station`, the player's owned hulls, in the station root's frame: what a
/// ship berthed at a free port must stand clear of.
///
/// # Panics
///
/// On a station or a parked hull at a port with no pose, no design sections
/// or no [`ShipSkin`]: a parked hull's spawn and its section spawn give it
/// all three.
pub fn parked_envelopes(world: &World, station: Entity) -> Vec<PlacedSectionCollider> {
    let pose = |entity: Entity| -> (Vec3, Quat) {
        match (world.get::<Position>(entity), world.get::<Rotation>(entity)) {
            (Some(position), Some(rotation)) => (position.0, rotation.0),
            _ => panic!("parked_envelopes: {entity:?} has no pose"),
        }
    };
    let (station_at, station_turn) = pose(station);
    let into_station = station_turn.inverse();
    world
        .get::<ParkedHulls>(station)
        .into_iter()
        .flat_map(|parked| parked.iter())
        .flat_map(|hull| {
            let (Some(design), Some(&ShipSkin(skin))) = (
                world.get::<ShipDesignSections>(hull),
                world.get::<ShipSkin>(hull),
            ) else {
                panic!("parked_envelopes: parked hull {hull:?} has no design sections or skin");
            };
            let (at, turn) = pose(hull);
            design_envelope(
                &design.0,
                skin,
                (into_station * (at - station_at), into_station * turn),
            )
        })
        .collect()
}

/// Dock every parked hull that has yet to with its station, once its
/// port is live, for at most [`BERTH_FRAMES`] frames. A hull that gives up
/// reports the nearest port pair's measurements, the gates that refused it.
fn dock_parked_hulls(
    mut commands: Commands,
    ports: DockingPorts,
    mut q_hulls: Query<(
        Entity,
        &ParkedHull,
        &mut ParkedHullBerth,
        Has<DockedShip>,
        Option<&Children>,
    )>,
    q_ports: Query<
        (),
        (
            With<DockingSectionMarker>,
            Without<DockedPort>,
            Without<SectionInactiveMarker>,
        ),
    >,
) {
    for (hull, parked, mut berth, docked, children) in &mut q_hulls {
        if docked {
            commands.entity(hull).remove::<ParkedHullBerth>();
            continue;
        }
        if !children
            .into_iter()
            .flatten()
            .any(|child| q_ports.contains(*child))
        {
            continue;
        }
        if berth.frames >= BERTH_FRAMES {
            let nearest = ports.nearest_pair(hull, parked.0).map(|pair| {
                (
                    pair.gap,
                    pair.opposition,
                    pair.relative_speed,
                    pair.relative_spin,
                )
            });
            warn!(
                "dock_parked_hulls: hull {hull:?} could not dock with station {:?}; it drifts \
                 inert (nearest pair gap, opposition, relative speed, relative spin: \
                 {nearest:?})",
                parked.0
            );
            commands.entity(hull).remove::<ParkedHullBerth>();
            continue;
        }
        berth.frames += 1;
        commands.trigger(DockingConnectionRequest {
            entity: hull,
            target: parked.0,
        });
    }
}
