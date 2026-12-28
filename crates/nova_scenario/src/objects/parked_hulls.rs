//! The ships the player owns and left at a station, docked at its ports.
//!
//! A parked hull is a ship root of its own and inert: nobody drives it, it
//! is Neutral, every capability is off and it is not lootable
//! ([`FrozenShip::parked`]). It is the player's ([`OwnedShipMarker`]). It is
//! no body of any cell: it freezes into the station's record
//! ([`freeze_parked_hulls`]) and despawns with the station
//! ([`ParkedHulls`]).
//!
//! A hull a Switch leaves asks to dock with the port it lies on
//! ([`dock_parked_hulls`]). A thawed station's hulls arrive as
//! [`PendingParkedHulls`]. [`park_pending_hulls`] spawns them once the
//! station's sections are live, each with the pose, motion and berth it
//! froze with, and a hull that froze docked gets its frozen connection back
//! ([`restore_parked_docks`]): the same ports, helm and joint frames, never a
//! new capture.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::{EntityId, GeneratedBodyId};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use crate::{
    loader::echo_restored_dock,
    objects::spaceship::{freeze_ship, prelude::FrozenShip, thaw_ship},
};

/// The parked hull records, the pending list and the plugin.
pub mod prelude {
    pub use super::{
        freeze_parked_hulls, parked_envelopes, FrozenParkedBerthType, FrozenParkedDock,
        FrozenParkedHull, ParkedHullsPlugin, PendingParkedHulls,
    };
}

/// How many frames a parked hull asks to dock before it gives up and drifts
/// inert, with a warning: a pair the capture gates refuse that long will not
/// pass them by waiting.
const BERTH_FRAMES: u32 = 30;

/// A parked hull frozen with its station: its id, its name, the station root's
/// pose and the hull's own pose and motion at the freeze, its ship record,
/// already parked ([`FrozenShip::parked`]), and its berth.
///
/// Poses are avian's `Position` and `Rotation`, engine units; the motion is
/// avian's `LinearVelocity` and `AngularVelocity`. A park on a station that
/// still stands where it froze puts them back bit for bit; a park on a
/// station that moved since carries them through the station's move.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenParkedHull {
    id: GeneratedBodyId,
    name: String,
    station_pose: Transform,
    pose: Transform,
    motion: (Vec3, Vec3),
    ship: FrozenShip,
    berth: FrozenParkedBerthType,
}

impl FrozenParkedHull {
    /// The hull's permanent id.
    pub fn id(&self) -> &GeneratedBodyId {
        &self.id
    }

    /// The name the list shows.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Name the hull `name`: the player renamed it while it stands frozen.
    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    /// The hull's ship record.
    pub fn ship(&self) -> &FrozenShip {
        &self.ship
    }

    /// The hold the hull froze with, to change: the player's research spends
    /// packs out of it.
    pub(crate) fn hold_mut(&mut self) -> &mut ShipInventory {
        self.ship.books_mut().0
    }

    /// Where the hull stood with the station's ports.
    pub fn berth(&self) -> &FrozenParkedBerthType {
        &self.berth
    }
}

impl FrozenParkedDock {
    /// The section id of the hull's port.
    pub fn hull_port(&self) -> &EntityId {
        &self.hull_port
    }

    /// The section id of the station's port.
    pub fn station_port(&self) -> &EntityId {
        &self.station_port
    }
}

/// Where a frozen parked hull stood with its station's ports.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FrozenParkedBerthType {
    /// Docked: the connection the capture built.
    Docked(FrozenParkedDock),
    /// Still asking to dock, after `frames` frames of the
    /// [`BERTH_FRAMES`] it may ask.
    Asking {
        /// The frames it asked.
        frames: u32,
    },
    /// It gave up asking and drifts inert.
    Adrift,
}

/// A parked hull's dock: the connection by the two ports' section ids, with
/// the fixed joint's local frames and the helm.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenParkedDock {
    /// Whether the station is the connection's first ship and the joint's
    /// first body.
    station_first: bool,
    hull_port: EntityId,
    station_port: EntityId,
    /// The joint frame on the hull, in its body frame.
    hull_frame: SavedJointFrame,
    /// The joint frame on the station, in its body frame.
    station_frame: SavedJointFrame,
    /// Whether the station holds the helm; otherwise nobody does.
    station_helm: bool,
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

/// Freeze every hull parked at `station` with its pose, motion and berth.
///
/// # Errors
///
/// [`UnsettledBody`] while the station still has hulls to park, or while a
/// parked hull is mid-process ([`freeze_ship`]).
///
/// # Panics
///
/// On a parked hull with no name or no generated id: the park names it and
/// keeps the id every hull of your own carries. On a parked hull
/// docked to a ship other than its station, through a connection with no
/// fixed joint, on a port with no section id, and on a helm a ship holds:
/// only the capture with its station docks a parked hull, and nobody flies
/// it.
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
    let station_pose = pose_transform(body_pose(world, station));
    hulls
        .iter()
        .map(|hull| {
            let body = world.entity(hull);
            let motion = (
                body.get::<LinearVelocity>().map_or(Vec3::ZERO, |v| v.0),
                body.get::<AngularVelocity>().map_or(Vec3::ZERO, |v| v.0),
            );
            let berth = match (body.get::<DockedShip>(), body.get::<ParkedHullBerth>()) {
                (Some(docked), _) => {
                    FrozenParkedBerthType::Docked(freeze_parked_dock(world, hull, station, docked))
                }
                (None, Some(berth)) => FrozenParkedBerthType::Asking {
                    frames: berth.frames,
                },
                (None, None) => FrozenParkedBerthType::Adrift,
            };
            Ok(FrozenParkedHull {
                id: body
                    .get::<GeneratedBodyId>()
                    .cloned()
                    .unwrap_or_else(|| panic!("freeze_parked_hulls: hull {hull} has no id")),
                name: body
                    .get::<Name>()
                    .unwrap_or_else(|| panic!("freeze_parked_hulls: hull {hull} has no name"))
                    .to_string(),
                station_pose,
                pose: pose_transform(body_pose(world, hull)),
                motion,
                ship: freeze_ship(world, hull)?.parked(),
                berth,
            })
        })
        .collect()
}

fn pose_transform((at, turn): (Vec3, Quat)) -> Transform {
    Transform::from_translation(at).with_rotation(turn)
}

/// The dock of parked `hull` with `station`, frozen.
fn freeze_parked_dock(
    world: &World,
    hull: Entity,
    station: Entity,
    docked: &DockedShip,
) -> FrozenParkedDock {
    let record = world
        .get::<DockingConnection>(docked.connection)
        .unwrap_or_else(|| panic!("freeze_parked_hulls: hull {hull} names no live connection"));
    assert!(
        record.joins(station),
        "freeze_parked_hulls: hull {hull} is docked, but not with its station {station}"
    );
    let joint = world
        .get::<FixedJoint>(docked.connection)
        .expect("a docking connection holds its fixed joint");
    let station_first = record.first_ship == station;
    let (station_port, hull_port, station_frame, hull_frame) = if station_first {
        (
            record.first_section,
            record.second_section,
            &joint.frame1,
            &joint.frame2,
        )
    } else {
        (
            record.second_section,
            record.first_section,
            &joint.frame2,
            &joint.frame1,
        )
    };
    let station_helm = match record.helm {
        DockedHelmType::Neutral => false,
        DockedHelmType::Station(hub) => {
            assert_eq!(hub, station, "a station helm is the station's own");
            true
        }
        DockedHelmType::Held(holder) => panic!(
            "freeze_parked_hulls: {holder} holds the helm of parked hull {hull}, which nobody \
             flies"
        ),
    };
    let port = |section: Entity| {
        world
            .get::<EntityId>(section)
            .cloned()
            .unwrap_or_else(|| panic!("freeze_parked_hulls: port {section} has no section id"))
    };
    FrozenParkedDock {
        station_first,
        hull_port: port(hull_port),
        station_port: port(station_port),
        hull_frame: SavedJointFrame::of(hull_frame),
        station_frame: SavedJointFrame::of(station_frame),
        station_helm,
    }
}

/// Spawn one parked hull of `station` at `pose`, the player's own, under
/// its permanent `id`, with the berth that docks it. The caller builds the
/// ship and sets its motion on the returned commands.
pub(crate) fn spawn_parked_hull<'a>(
    commands: &'a mut Commands,
    station: Entity,
    id: &GeneratedBodyId,
    name: &str,
    pose: Transform,
) -> EntityCommands<'a> {
    commands.spawn((
        EntityId::new(id.to_string()),
        id.clone(),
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
/// with the pose, motion and berth it froze with, and dock again the ones
/// that froze docked ([`restore_parked_docks`]).
///
/// A station that stands where it froze, avian's pose bit for bit, gets each
/// hull's frozen pose and motion bit for bit: a Load holds the clocks until
/// the park. A station that moved since (a sector thaw that stepped physics
/// before its sections were live) carries each hull through that move.
fn park_pending_hulls(
    mut commands: Commands,
    q_stations: Query<(
        Entity,
        &PendingParkedHulls,
        &Position,
        &Rotation,
        Has<ShipDesignSections>,
    )>,
) {
    for (station, pending, at, turn, sections) in &q_stations {
        // The section spawn has yet to run.
        if !sections {
            continue;
        }
        let mut docks = Vec::new();
        for frozen in &pending.0 {
            let (pose, motion) = if frozen.station_pose.translation == at.0
                && frozen.station_pose.rotation == turn.0
            {
                (frozen.pose, frozen.motion)
            } else {
                let moved = pose_transform((at.0, turn.0))
                    * Transform::from_matrix(frozen.station_pose.to_matrix().inverse());
                let rotation = moved.rotation;
                (
                    moved * frozen.pose,
                    (rotation * frozen.motion.0, rotation * frozen.motion.1),
                )
            };
            let mut hull =
                spawn_parked_hull(&mut commands, station, &frozen.id, &frozen.name, pose);
            thaw_ship(&mut hull, frozen.ship.clone());
            hull.insert((LinearVelocity(motion.0), AngularVelocity(motion.1)));
            match &frozen.berth {
                FrozenParkedBerthType::Docked(dock) => {
                    hull.remove::<ParkedHullBerth>();
                    docks.push((hull.id(), dock.clone()));
                }
                &FrozenParkedBerthType::Asking { frames } => {
                    hull.insert(ParkedHullBerth { frames });
                }
                FrozenParkedBerthType::Adrift => {
                    hull.remove::<ParkedHullBerth>();
                }
            }
        }
        commands.entity(station).remove::<PendingParkedHulls>();
        // Queued after the hulls' spawns: each spawn's section observer
        // applies in the flush after that spawn, so every port is live here,
        // and no physics step runs between the spawns and the dock.
        if !docks.is_empty() {
            commands.queue(move |world: &mut World| restore_parked_docks(world, station, docks));
        }
    }
}

/// Dock the hulls parked at `station` again, each with its frozen
/// connection, through `restore_docking_connection`, never a new capture.
///
/// # Panics
///
/// On a frozen port that is no live, free docking port of its hull or of the
/// station: a thaw of a record this session froze cannot fail it, and a Load
/// checks the record before it thaws.
fn restore_parked_docks(
    world: &mut World,
    station: Entity,
    docks: Vec<(Entity, FrozenParkedDock)>,
) {
    for (hull, dock) in docks {
        let station_port = live_port(world, station, &dock.station_port);
        let hull_port = live_port(world, hull, &dock.hull_port);
        let helm = if dock.station_helm {
            DockedHelmType::Station(station)
        } else {
            DockedHelmType::Neutral
        };
        let ends = [
            (station, station_port, dock.station_frame.frame()),
            (hull, hull_port, dock.hull_frame.frame()),
        ];
        let [first, second] = if dock.station_first {
            ends
        } else {
            [ends[1], ends[0]]
        };
        let connection = restore_docking_connection(
            world,
            DockingConnection {
                first_ship: first.0,
                first_section: first.1,
                second_ship: second.0,
                second_section: second.1,
                helm,
                measurement_fault: false,
            },
            [first.2, second.2],
        );
        echo_restored_dock(world, connection);
    }
}

/// The one section of `hull` with the id `id`.
///
/// # Panics
///
/// When `hull` holds no section, or more than one, with that id.
fn live_port(world: &mut World, hull: Entity, id: &EntityId) -> Entity {
    let matches: Vec<Entity> = world
        .query::<(Entity, &EntityId, &ChildOf)>()
        .iter(world)
        .filter(|(_, live, parent)| live.0 == id.0 && parent.parent() == hull)
        .map(|(entity, ..)| entity)
        .collect();
    let [port] = matches[..] else {
        panic!(
            "parked hulls: {hull} holds {} sections with the frozen dock port id '{}'",
            matches.len(),
            id.0
        );
    };
    port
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
