//! The connection: what `DOCK` builds, what holds it, who flies it, and what
//! takes it away.
//!
//! One accepted pair becomes ONE entity carrying a
//! [`DockingConnection`] and the avian [`FixedJoint`] that does the actual
//! work. Releasing despawns that one entity - no query sweeps a joint it did
//! not create. The joint holds the pair rigid, so the two hulls do not
//! collide while docked ([`JointCollisionDisabled`]): a skin plate or a
//! greeble that reaches past a port face would otherwise press on the other
//! hull every step and wear both down while they sit still.
//!
//! The same plate still reaches into the other hull the step after the
//! release, so a contact there would shove both hulls apart. The release
//! therefore leaves an [`UndockSeparation`] that keeps the pair free of
//! collisions until no collider of one hull overlaps the other, or until
//! either hull's body leaves.
//!
//! # Ships hold one dock, a station is a hub
//!
//! A ship holds at most one connection ([`DockedShip`]). A station holds one
//! per port: each connection to it carries [`StationDock`], the station
//! lists them in [`StationDocks`] and carries [`DockedStation`] while it
//! holds any. The station and every hull docked at it are one assembly
//! ([`DockedAssembly`](super::DockedAssembly)), measured and flown as one
//! body. A dock between two stations is refused: a station is never the
//! ship that issues `DOCK`, and two hubs would join two assemblies.
//!
//! # One helm per pair
//!
//! The connection owns the pair's helm ([`DockedHelmType`]). A dock between
//! two ships starts NEUTRAL: the player's hull is held and the partner flies
//! the pair - its autopilot, its AI and its scripted order keep working.
//! `HELM` takes the pair ([`DockedHelmType::Held`]): the player flies it and
//! the partner is held instead, its maneuver and its order frozen rather than
//! retired. `HELM` again hands it back. Neither touches the joint; `DOCK`
//! pressed again is still what ends a dock, from either side.
//!
//! The partner decides the helm at capture ([`helm_on_capture`]) and the
//! joint is the same one. A LIVING station owns every connection to it
//! ([`DockedHelmType::Station`]): `HELM` is refused, every docked hull is
//! held, and the station's own flight computer drives the whole assembly. A
//! station has no thruster, so the assembly never translates; the computer's
//! attitude torque, spread over every root as the helm wrench, is all that
//! acts, and it holds the assembly level on the station's parked attitude. A
//! DEAD hull, ship or station ([`DerelictShipMarker`] or
//! [`NeutralizedMarker`]), hands the docked player the helm of the player's
//! own connection the instant the dock is made, as `HELM` would on a living
//! ship, because nobody is left at its helm; the player then flies the whole
//! assembly. Neutralization never inserts [`DerelictShipMarker`] on a ship,
//! so the helm rule reads both markers.
//!
//! Exactly one root drives an assembly ([`DockedShip::drives`],
//! [`DockedStation::drives`]) and every actuator skips the others. The
//! driver flies the ASSEMBLY rather than its own hull: see
//! [`DockedAssembly`](super::DockedAssembly).
//!
//! # A docked pair and the active window
//!
//! The player is always inside the active window, so the player's own dock
//! never meets a retiring cell. A ship docked at a station with a durable id
//! on both hulls and both ports freezes inside the station's record and
//! thaws docked. A pair of NPC hulls at retirement is a fault
//! (`nova_world::freeze_body` under `DockPolicy::Refuse`), and so is a station
//! hub with any other hull docked.
//!
//! A world save keeps the player's dock, a station's parked hulls and those
//! station docks, and refuses every other one. A Load or a thaw rebuilds a
//! kept connection with [`restore_docking_connection`].

use avian3d::{
    collision::{
        contact_types::ContactId,
        narrow_phase::{ContactStatusChange, ContactStatusChangeQueue},
    },
    data_structures::pair_key::PairKey,
    prelude::*,
};
use bevy::{
    ecs::{
        entity::EntityHashMap, entity_disabling::Disabled, relationship::RelationshipTarget,
        storage::TableId, system::SystemParam,
    },
    prelude::*,
};
use nova_gameplay::prelude::*;

use super::{DockAdmission, DockingPair, DockingPorts, DockingSectionMarker, DockingSectionState};
use crate::prelude::*;

/// Ordering handle for docking's own fixed-clock work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum DockingSystems {
    /// Takes a connection away when an endpoint is destroyed. Ahead of
    /// [`Assembly`](Self::Assembly), so a pair that just lost a hull is not
    /// measured or flown as one.
    Release,
    /// Measures every pair ([`DockedAssembly`](super::DockedAssembly)),
    /// decides its one driver ([`DockedShip::drives`]) and parks the helms of
    /// the held roots. Ahead of the controller stack, which tunes against the
    /// assembly, and so ahead of the flight layer and the PD.
    Assembly,
}

/// Who flies a docked pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum DockedHelmType {
    /// The player's hull is held; the partner flies the pair. Every dock
    /// between two ships starts here.
    #[default]
    Neutral,
    /// The player ship named here flies the pair; the partner is held.
    Held(Entity),
    /// The living station named here owns the pair: its flight computer is
    /// the driver, and `HELM` is refused. Set at capture and never toggled.
    Station(Entity),
}

/// What the hull on the other end of a dock is, for the helm rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockPartnerType {
    /// A living ship: the helm starts neutral and `HELM` toggles it.
    Ship,
    /// A station that is neither derelict nor neutralized: it owns the helm.
    LivingStation,
    /// A derelict or neutralized hull, ship or station: the docked player
    /// takes the helm at capture.
    Dead,
}

/// The helm a new connection opens with.
///
/// `player` is the player ship in the pair, if either endpoint is one.
/// `station` is read only for a living station, which holds its own pair. A
/// dead hull hands it to the player, or leaves it neutral when no player is
/// in the pair; two living ships start neutral.
pub fn helm_on_capture(
    partner: DockPartnerType,
    station: Entity,
    player: Option<Entity>,
) -> DockedHelmType {
    match (partner, player) {
        (DockPartnerType::LivingStation, _) => DockedHelmType::Station(station),
        (DockPartnerType::Dead, Some(player)) => DockedHelmType::Held(player),
        (DockPartnerType::Dead | DockPartnerType::Ship, _) => DockedHelmType::Neutral,
    }
}

/// Whether `HELM` may change `helm`: never while a living station holds it.
pub fn helm_request_admitted(helm: DockedHelmType) -> bool {
    !matches!(helm, DockedHelmType::Station(_))
}

/// A live docking connection, on its own entity beside the [`FixedJoint`].
///
/// The canonical record of one pair. `first` is the ship that issued the
/// command. Who is in charge is [`helm`](Self::helm), never the order of the
/// two ships.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
pub struct DockingConnection {
    /// The ship that issued `DOCK`.
    pub first_ship: Entity,
    /// Its reserved port.
    pub first_section: Entity,
    /// The ship it docked with.
    pub second_ship: Entity,
    /// Its reserved port.
    pub second_section: Entity,
    /// Who flies the pair. The only record of it: [`DockedShip::drives`] is
    /// derived from it every fixed tick.
    pub helm: DockedHelmType,
    /// Whether the last `measure_docked_assemblies` pass could not measure
    /// the pair, so neither root drives. False on a new connection; the next
    /// pass that measures the pair clears it. The HUD reads it as `HELM
    /// FAULT`, because `drives` alone cannot tell a fault from a held hull.
    /// While it is set the helm can be handed back but not taken.
    pub measurement_fault: bool,
}

impl DockingConnection {
    /// Whether `ship` is either root of this pair. Says nothing about who
    /// flies it: that is [`DockedShip::drives`].
    pub fn joins(&self, ship: Entity) -> bool {
        self.first_ship == ship || self.second_ship == ship
    }
}

/// On a port that is spoken for, naming the connection that holds it. Its
/// ABSENCE is what makes a port a candidate, which is the whole of the
/// one-connection-per-port rule.
#[derive(Component, Clone, Copy, Debug, Deref, Reflect)]
#[reflect(Component)]
pub struct DockedPort(pub Entity);

/// On a docked ship root, naming its one connection and whether this root is
/// the one that flies the assembly. A station holds [`DockedStation`]
/// instead.
///
/// Its presence takes the root's torque off the normal PD path (see
/// `sync_controller_section_forces`): the driver's attitude loop is spread
/// over every root by `apply_docked_helm_wrench`, and a held root's loop is
/// not applied at all. One connection per ship - a second `DOCK` onto an
/// already docked ship is refused; only a station is a hub.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct DockedShip {
    /// The connection holding this ship.
    pub connection: Entity,
    /// The attitude command a HELD root is parked on: its live attitude,
    /// every tick. It is what makes taking the helm, handing it back and
    /// undocking clean, because the command a root resumes is the direction
    /// it already points rather than the order it was flying when it was
    /// held.
    pub helm: Quat,
    /// Whether this root flies the pair this tick. True on exactly one root
    /// of a measured pair and on neither of an unmeasured one. Written only
    /// by `measure_docked_assemblies` from [`DockingConnection::helm`]; every
    /// actuator, maneuver and order driver skips a root where it is false.
    pub drives: bool,
}

/// On a connection to a station, naming the station hub that holds it.
///
/// A relationship: the station lists every connection it holds in
/// [`StationDocks`], kept by Bevy as connections spawn and despawn, so a
/// release is still the despawn of one connection entity.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
#[relationship(relationship_target = StationDocks)]
pub struct StationDock(pub Entity);

/// On a station, every connection docked at its ports, in the order they
/// were made. Absent while no hull is docked: Bevy removes it with the last
/// connection.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component)]
#[relationship_target(relationship = StationDock)]
pub struct StationDocks(Vec<Entity>);

/// On a station holding at least one connection: the station side of
/// [`DockedShip`], with no connection of its own because it holds several
/// ([`StationDocks`]).
///
/// Its presence takes the station's torque off the normal PD path exactly as
/// [`DockedShip`] does for a ship.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct DockedStation {
    /// The attitude command the station is parked on while it is held: its
    /// live attitude, every tick, as [`DockedShip::helm`].
    pub helm: Quat,
    /// Whether the station flies its assembly this tick. Written only by
    /// `measure_docked_assemblies`.
    pub drives: bool,
}

/// On its own entity beside a slack [`DistanceJoint`] and
/// [`JointCollisionDisabled`]: a pair that was just released while its hulls
/// may still overlap. A skin plate or greeble that reached past a port face
/// would otherwise start a contact the step after the undock and shove both
/// hulls apart. [`end_undock_separations`] despawns it once no collider of
/// one hull overlaps the other, which gives the pair its collisions back,
/// and once either hull has left.
///
/// The joint is what filters the pair: avian3d 0.8 filters a pair only
/// through a joint in its joint graph, and `JointDisabled` takes a joint out of
/// the graph. Its distance limits never bind, so it applies no impulse.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct UndockSeparation {
    /// One hull of the released pair.
    pub first_ship: Entity,
    /// The other hull.
    pub second_ship: Entity,
}

/// Asks for a connection between the ship that issued `DOCK` and its locked
/// target. The pair itself is chosen HERE, when the command executes, so the
/// offer the HUD made a frame ago can never be the pair that is built.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct DockingConnectionRequest {
    /// The ship issuing the command.
    pub entity: Entity,
    /// The ship it is docking with - the current lock.
    pub target: Entity,
}

/// Asks to take the helm of the pair `entity` is docked in, or to hand it back
/// when `entity` already holds it.
///
/// Only the player may hold a helm ([`DockedHelmType::Held`]): a request from
/// any other ship is refused. Taking is never negotiated with the partner,
/// and is refused while the pair has a
/// [`measurement_fault`](DockingConnection::measurement_fault), because the
/// player could not fly it, and while a living station holds the pair
/// ([`DockedHelmType::Station`]). Handing the helm back is never refused.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct DockingHelmRequest {
    /// The player ship asking.
    pub entity: Entity,
}

/// Asks for the connection holding `entity` to be let go.
///
/// Addressed to a SHIP, not to a connection, because that is what the pilot
/// who presses `DOCK` again knows about. Either end of a ship pair may ask,
/// whoever holds the helm: neither hull needs the other's permission to
/// leave. A station holds several connections and names none, so a request
/// addressed to a station does nothing; the ship docked at it asks.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct DockingReleaseRequest {
    /// The ship asking to be free.
    pub entity: Entity,
}

/// A clamp closed: the joint holds and both sleeves are starting out.
///
/// Fired ONCE per capture, from the `DOCK` that built it, on the port of the
/// hull that pressed the key. A dock a Load or a sector thaw rebuilds
/// (`restore_docking_connection`) fires nothing: the clamp closed in an
/// earlier session, and the feedback for it was given then.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct DockClamped {
    /// The port on the hull that issued `DOCK`.
    pub entity: Entity,
    /// The hull root the port clamped to.
    pub partner: Entity,
}

/// A clamp let go on a request: `DOCK` pressed again or an AI release.
///
/// Fired ONCE per request, on the port of the hull that asked to be free.
/// The damage paths - a destroyed port, a lost hull - fire nothing: the
/// section coming apart is its own feedback, and half the entities a release
/// names are already on their way out.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct DockReleased {
    /// The port on the hull that asked to be free.
    pub entity: Entity,
    /// The hull root it was clamped to.
    pub partner: Entity,
}

/// Execute `DOCK`: pick the pair and capture it ([`DockCapture::capture`]).
/// An AI ship whose pair is the port a station keeps for the player
/// ([`DockAdmission::kept_port`]) is refused.
pub(super) fn on_docking_connection_request(
    request: On<DockingConnectionRequest>,
    admission: DockAdmission,
    mut capture: DockCapture,
) {
    let (first_ship, second_ship) = (request.entity, request.target);
    trace!("on_docking_connection_request: {first_ship:?} -> {second_ship:?}");

    if let Some(refusal) = admission.refusal(first_ship, second_ship) {
        debug!("on_docking_connection_request: {second_ship:?} refuses a dock now ({refusal:?})");
        return;
    }
    let Some(candidate) = capture.ports.best_candidate(first_ship, second_ship) else {
        debug!("on_docking_connection_request: no eligible port pair, refused");
        return;
    };
    if admission.kept_port(first_ship, second_ship) == Some(candidate.second_section) {
        debug!(
            "on_docking_connection_request: {second_ship:?} keeps port {:?} for the player, \
             refused",
            candidate.second_section
        );
        return;
    }
    capture.capture(&candidate);
}

/// What building one connection reads and writes.
#[derive(SystemParam)]
pub(super) struct DockCapture<'w, 's> {
    commands: Commands<'w, 's>,
    ports: DockingPorts<'w, 's>,
    roots: Query<
        'w,
        's,
        (
            Has<StationMarker>,
            Has<DerelictShipMarker>,
            Has<NeutralizedMarker>,
            Has<PlayerSpaceshipMarker>,
        ),
    >,
    states: Query<'w, 's, &'static mut DockingSectionState>,
    controllers: Query<
        'w,
        's,
        (&'static ChildOf, &'static ControllerSectionRotationInput),
        (
            With<ControllerSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
}

impl DockCapture<'_, '_> {
    /// Reserve both ports of `pair` and lock its two hulls together with one
    /// fixed joint, where they stand. The caller has judged the pair. `None`
    /// for two stations, which never dock.
    ///
    /// The joint is created BEFORE the sleeves move, and its frames hold the
    /// pose the two ships are in right now: both anchors on the midpoint of
    /// the two faces, and the second body's basis equal to the relative
    /// rotation the hulls met at, roll included. A joint left on
    /// `JointFrame::IDENTITY` would instead drive both origins and both bases
    /// together and yank the ships into each other.
    ///
    /// The frames are LOCAL, computed here. avian3d 0.8 converts a global
    /// basis (`FixedJoint::with_basis`) as `basis * rot.inverse()` where its
    /// solver needs `rot.inverse() * basis`, so a global frame holds the
    /// capture pose only when the two hull rotations commute. A belly-up hull
    /// against a yawed one does not, and the joint then swings the partner
    /// through the error in one step.
    pub(super) fn capture(&mut self, pair: &DockingPair) -> Option<DockingConnection> {
        let (first_ship, second_ship) = (pair.first_ship, pair.second_ship);
        let (first_position, first_rotation) = self.ports.body_pose(first_ship)?;
        let (second_position, second_rotation) = self.ports.body_pose(second_ship)?;
        let anchor = pair.first.face.midpoint(pair.second.face);

        let is_station = |ship: Entity| self.roots.get(ship).is_ok_and(|(station, ..)| station);
        let hub = match (is_station(first_ship), is_station(second_ship)) {
            (true, true) => {
                debug!("DockCapture::capture: two stations never dock, refused");
                return None;
            }
            (true, false) => Some(first_ship),
            (false, true) => Some(second_ship),
            (false, false) => None,
        };
        let helm = pair_helm_on_capture([first_ship, second_ship], &self.roots);
        // Queued ahead of the joint spawn so the pair holds no contact when
        // avian's own `JointCollisionDisabled` observer runs.
        self.commands.queue(move |world: &mut World| {
            let id = world.resource::<DropPairContacts>().0;
            if let Err(error) = world.run_system_with(id, (first_ship, second_ship)) {
                error!("DockCapture::capture: dropping the pair's contacts failed: {error}");
            }
        });
        let record = DockingConnection {
            first_ship,
            first_section: pair.first_section,
            second_ship,
            second_section: pair.second_section,
            helm,
            measurement_fault: false,
        };
        let joint = FixedJoint::new(first_ship, second_ship)
            .with_local_anchor1(first_rotation.inverse() * (anchor - first_position))
            .with_local_anchor2(second_rotation.inverse() * (anchor - second_position))
            .with_local_basis2(second_rotation.inverse() * first_rotation);
        let helms = [(first_ship, first_rotation), (second_ship, second_rotation)].map(
            |(ship, rotation)| {
                (
                    ship,
                    helm_command(ship, &self.controllers).unwrap_or(rotation),
                )
            },
        );
        let connection = connect(&mut self.commands, record, joint, hub, helms);
        debug!("DockCapture::capture: connection {connection:?} {record:?}");
        for section in [record.first_section, record.second_section] {
            if let Ok(mut state) = self.states.get_mut(section) {
                *state = DockingSectionState::Extending;
            }
        }
        self.commands.trigger(DockClamped {
            entity: record.first_section,
            partner: second_ship,
        });
        Some(record)
    }
}

/// The point compliance of every docking joint, in avian's solver units
/// (engine units per newton). The angle constraint stays rigid.
///
/// TODO: avian 0.8's XPBD point constraint projects each error along its own
/// direction with the scalar inverse mass `n . W n`. The step then moves the
/// bodies along `W n`, so for an effective inverse mass `W` with a condition
/// number above `3 + 2 sqrt(2)` one rigid projection leaves a LARGER error
/// than it found. A station is a light hub: the lever from its centre of
/// mass to a port makes `W` that ill-conditioned (8.5 for a visitor of mass
/// 117 at a station of mass 117). With three hulls at one station the serial
/// joint pass grows the error every substep, and about a second after the
/// third dock the assembly spins up and throws the ships apart. This
/// compliance turns each projection into a damped step that converges; the
/// joint gives 1e-4 units (1 mm) under a 100 N load. The angle constraint's
/// `W` is the two inverse inertias with no lever, and the station crush
/// holds with it rigid; an angle compliance of the same size let a docked
/// pair under thrust bend 0.2 deg at the joint, three times the rigid
/// joint's. Delete it when avian solves each fixed-joint constraint as a
/// 3x3 block.
const DOCKING_JOINT_POINT_COMPLIANCE: f32 = 1e-6;

/// Spawn the connection `record` held by `joint`, reserve both ports and put
/// each hull on its docked record with the attitude command `helms` names for
/// it. `hub` is the station endpoint, if one is. The caller starts both
/// sleeves out.
///
/// No root drives until the assembly pass has measured the pair. A hub that
/// already holds a dock keeps the record it has.
fn connect(
    commands: &mut Commands,
    record: DockingConnection,
    joint: FixedJoint,
    hub: Option<Entity>,
    helms: [(Entity, Quat); 2],
) -> Entity {
    let joint = joint.with_point_compliance(DOCKING_JOINT_POINT_COMPLIANCE);
    let mut connection = commands.spawn((
        Name::new("Docking Connection"),
        record,
        joint,
        JointCollisionDisabled,
    ));
    if let Some(station) = hub {
        connection.insert(StationDock(station));
    }
    let connection = connection.id();
    for section in [record.first_section, record.second_section] {
        commands.entity(section).try_insert(DockedPort(connection));
    }
    for (ship, helm) in helms {
        if hub == Some(ship) {
            commands.entity(ship).try_insert_if_new(DockedStation {
                helm,
                drives: false,
            });
        } else {
            commands.entity(ship).try_insert(DockedShip {
                connection,
                helm,
                drives: false,
            });
        }
    }
    connection
}

/// One body's local docking joint frame as a record keeps it. Engine units.
/// Every docking joint is built with local frames, so the record holds no
/// global one.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedJointFrame {
    /// The anchor.
    pub anchor: Vec3,
    /// The basis.
    pub basis: Quat,
}

impl SavedJointFrame {
    /// The record of a docking joint's `frame`.
    ///
    /// # Panics
    ///
    /// On a global anchor or basis: a docking joint is built with local
    /// frames.
    pub fn of(frame: &JointFrame) -> Self {
        let (JointAnchor::Local(anchor), JointBasis::Local(basis)) = (frame.anchor, frame.basis)
        else {
            panic!("a docking joint is built with local frames, but a frame is global");
        };
        Self { anchor, basis }
    }

    /// The local joint frame this record holds.
    pub fn frame(self) -> JointFrame {
        JointFrame {
            anchor: JointAnchor::Local(self.anchor),
            basis: JointBasis::Local(self.basis),
        }
    }
}

/// Rebuild a saved connection: `record` held by a fixed joint with the local
/// frames `frames` (first body, second body), both ports reserved, both
/// sleeves started out and both hulls docked, exactly as `DOCK` left them.
/// Returns the connection.
///
/// It is not a capture. It judges no envelope and asks no admission, it
/// builds the joint from the saved frames rather than from where the hulls
/// stand, and it fires nothing. It drops no contact between the hulls, so
/// call it before the first physics step with both: a Load holds the clocks
/// from before either spawned, and a sector thaw restores in the frame that
/// spawns both.
///
/// # Panics
///
/// When either endpoint is not a live ship root or either port is not a
/// free, live docking port of its endpoint, or when a ship endpoint is
/// already docked. The caller checks each before it restores.
pub fn restore_docking_connection(
    world: &mut World,
    record: DockingConnection,
    frames: [JointFrame; 2],
) -> Entity {
    for (ship, port) in [
        (record.first_ship, record.first_section),
        (record.second_ship, record.second_section),
    ] {
        let root = world.entity(ship);
        assert!(
            root.contains::<SpaceshipRootMarker>(),
            "restore_docking_connection: {ship} is not a ship root"
        );
        assert!(
            root.contains::<StationMarker>() || !root.contains::<DockedShip>(),
            "restore_docking_connection: ship {ship} is already docked"
        );
        let section = world.entity(port);
        assert!(
            section.get::<ChildOf>().map(ChildOf::parent) == Some(ship)
                && section.contains::<DockingSectionMarker>()
                && !section.contains::<SectionInactiveMarker>()
                && !section.contains::<DockedPort>(),
            "restore_docking_connection: {port} is no free, live docking port of {ship}"
        );
    }
    let ships = [record.first_ship, record.second_ship];
    let hub = ships
        .into_iter()
        .find(|ship| world.entity(*ship).contains::<StationMarker>());
    let mut q_controllers = world.query_filtered::<(&ChildOf, &ControllerSectionRotationInput), (
        With<ControllerSectionMarker>,
        Without<SectionInactiveMarker>,
    )>();
    let rotations = ships.map(|ship| {
        *world
            .get::<Rotation>(ship)
            .unwrap_or_else(|| panic!("restore_docking_connection: ship {ship} has no rotation"))
    });
    let helms = [0, 1].map(|end| {
        let ship = ships[end];
        let command = q_controllers
            .iter(world)
            .find(|(mount, _)| mount.0 == ship)
            .map(|(_, command)| command.0);
        (ship, command.unwrap_or(rotations[end].0))
    });
    let [frame1, mut frame2] = frames;
    // TODO: avian 0.8's fixed-angle constraint takes its error from
    // `(rot1 * basis1) * (rot2 * basis2)^-1` without folding a negative `w`,
    // so on that cover every correction pushes the wrong way and the dock
    // spins itself apart. A Load can flip one hull's cover: avian rebuilds
    // the thawed `Rotation` from the global transform matrix, while the
    // saved basis was taken against the quaternion the dock saw. Negating
    // the basis keeps the saved rotation. Delete when avian folds the cover
    // in `FixedAngleConstraintShared::prepare`.
    let [JointBasis::Local(basis1), JointBasis::Local(basis2)] =
        JointBasis::compute_local(frame1.basis, frame2.basis, rotations[0].0, rotations[1].0)
    else {
        unreachable!("JointBasis::compute_local returns local bases");
    };
    if ((rotations[0].0 * basis1) * (rotations[1].0 * basis2).inverse()).w < 0.0 {
        frame2.basis = JointBasis::Local(-basis2);
    }
    let joint = FixedJoint {
        frame1,
        frame2,
        ..FixedJoint::new(record.first_ship, record.second_ship)
    };
    let mut commands = world.commands();
    let connection = connect(&mut commands, record, joint, hub, helms);
    for section in [record.first_section, record.second_section] {
        commands
            .entity(section)
            .insert(DockingSectionState::Extending);
    }
    world.flush();
    debug!("restore_docking_connection: connection {connection:?} {record:?}");
    connection
}

/// Moves a docking connection to the end of its table in
/// [`order_docking_joints`]; held for no time.
#[derive(Component)]
struct JointReorder;

/// Put the docking joints in one order that the world's state decides, not
/// its history, before avian solves them.
///
/// avian solves the joints one after another in its query order, which is
/// each joint entity's table row. Two joints on one hull (a station with two
/// hulls docked) pull on each other's result, so their order changes the
/// step's result in the low bits. A Load restores the docks in its own order,
/// so a loaded world and the world that saved it solved the same joints in
/// another order and drifted apart from the first step. This pass sorts each
/// table's docking joints by their local anchors, saved bit for bit, so both
/// worlds solve in the same order. Two joints on one hull hold that hull's
/// anchor at two ports, so their keys differ; joints with equal keys share
/// no body, and their order changes nothing.
///
/// The sort is inside one table only, and the query walks tables in the
/// order each world made them. That order is canonical only because joints
/// that share a body always share a table: a ship holds one dock, so only a
/// station's joints share a body, and each of those carries [`StationDock`].
/// A joint updates only its own two bodies, so joints in two tables share
/// none and commute. The pass panics when two joints that share a body sit
/// in two tables, because their solve order would then depend on how each
/// world made its tables.
///
/// A joint goes to the end of its table when a marker is inserted and taken
/// away again. That moves no joint to another table and fires no joint hook.
///
/// A station's [`StationDocks`] list, in the order its docks were made, gets
/// the same order: the assembly pass sums the station's hulls in that list's
/// order, and a float sum depends on its order.
///
/// It runs at the start of the fixed tick, for a Load that restored docks in
/// a frame, and again before the step, for a dock the tick made.
pub(super) fn order_docking_joints(world: &mut World) {
    fn key(anchor: JointAnchor) -> [u32; 3] {
        let (JointAnchor::Local(at) | JointAnchor::FromGlobal(at)) = anchor;
        at.to_array().map(f32::to_bits)
    }
    let mut tables: Vec<(TableId, Vec<(Entity, [[u32; 3]; 2])>)> = Vec::new();
    let joints: Vec<(Entity, [[u32; 3]; 2], [Entity; 2])> = world
        .query_filtered::<(Entity, &FixedJoint), With<DockingConnection>>()
        .iter(world)
        .map(|(entity, joint)| {
            (
                entity,
                [key(joint.frame1.anchor), key(joint.frame2.anchor)],
                [joint.body1, joint.body2],
            )
        })
        .collect();
    let keys: EntityHashMap<[[u32; 3]; 2]> = joints
        .iter()
        .map(|&(entity, key, _)| (entity, key))
        .collect();
    let hubs: Vec<Entity> = world
        .query_filtered::<Entity, With<StationDocks>>()
        .iter(world)
        .collect();
    for hub in hubs {
        let mut docks = world
            .get_mut::<StationDocks>(hub)
            .expect("a queried hub holds its docks");
        let order = |entity: &Entity| keys.get(entity).copied().unwrap_or_default();
        if !docks.0.is_sorted_by_key(order) {
            docks.collection_mut_risky().sort_by_key(order);
        }
    }
    let mut body_tables: EntityHashMap<(TableId, Entity)> = EntityHashMap::default();
    for (entity, key, bodies) in joints {
        let table = world
            .entities()
            .get(entity)
            .ok()
            .flatten()
            .expect("a queried joint is live")
            .table_id;
        for body in bodies {
            let (other_table, other) = *body_tables.entry(body).or_insert((table, entity));
            assert!(
                other_table == table,
                "order_docking_joints: docking joints {other} and {entity} share body {body} \
                 but sit in two tables, so their solve order is not canonical"
            );
        }
        match tables.iter_mut().find(|(id, _)| *id == table) {
            Some((_, rows)) => rows.push((entity, key)),
            None => tables.push((table, vec![(entity, key)])),
        }
    }
    for (_, rows) in tables {
        if rows.is_sorted_by_key(|(_, key)| *key) {
            continue;
        }
        let mut sorted = rows;
        sorted.sort_by_key(|(_, key)| *key);
        for (entity, _) in sorted {
            world
                .entity_mut(entity)
                .insert(JointReorder)
                .remove::<JointReorder>();
        }
    }
}

/// The id of [`drop_pair_contacts`], registered when the docking plugin
/// builds.
///
/// Not `run_system_cached`: that registers the system on the first dock and
/// adds its id resource then, so a world that has docked would hold engine
/// state that the same world loaded from its save lacks.
#[derive(Resource)]
pub(super) struct DropPairContacts(bevy::ecs::system::SystemId<In<(Entity, Entity)>>);

/// Register [`drop_pair_contacts`] and keep its id in [`DropPairContacts`].
pub(super) fn register_drop_pair_contacts(app: &mut App) {
    let id = app.world_mut().register_system(drop_pair_contacts);
    app.insert_resource(DropPairContacts(id));
}

/// Drop every contact between two bodies that are about to be joined with
/// [`JointCollisionDisabled`], and queue each touching one for the solver to
/// unlink from its constraint graph and island.
///
/// TODO(avian#1076): avian3d 0.8's `on_disable_joint_collision` removes the
/// pair key built from the BODY indices, where the narrow phase keys by
/// COLLIDER, so the broad phase would never recreate the pair after undock.
/// It also sends no `CollisionEnd` and leaves `CollidingEntities` stale.
/// Delete this function and its call when avian keys the removal by collider.
fn drop_pair_contacts(
    In((body1, body2)): In<(Entity, Entity)>,
    q_colliders: Query<&RigidBodyColliders>,
    mut contact_graph: ResMut<ContactGraph>,
    mut status_changes: ResMut<ContactStatusChangeQueue>,
    mut colliding: Query<&mut CollidingEntities, Allow<Disabled>>,
    mut collision_ended: MessageWriter<CollisionEnd>,
) {
    let Ok(colliders) = q_colliders.get(body1) else {
        return;
    };
    let contacts: Vec<ContactId> = colliders
        .iter()
        .flat_map(|collider| contact_graph.contact_edges_with(collider))
        .filter(|edge| edge.body1 == Some(body2) || edge.body2 == Some(body2))
        .map(|edge| edge.id)
        .collect();

    for contact_id in contacts {
        let Some(edge) = contact_graph.get_edge_mut_by_id(contact_id) else {
            continue;
        };
        let (collider1, collider2) = (edge.collider1, edge.collider2);
        let (edge_body1, edge_body2) = (edge.body1, edge.body2);

        if edge.is_touching() {
            if edge.events_enabled() {
                collision_ended.write(CollisionEnd {
                    collider1,
                    collider2,
                    body1: edge_body1,
                    body2: edge_body2,
                });
            }
            for (entity, other) in [(collider1, collider2), (collider2, collider1)] {
                if let Ok(mut entities) = colliding.get_mut(entity) {
                    entities.remove(&other);
                }
            }
            if let (Some(body1), Some(body2)) = (edge_body1, edge_body2) {
                status_changes.push(ContactStatusChange::StoppedGeneratingConstraints {
                    contact_id,
                    body1,
                    body2,
                });
            }
        }
        let pair_key = PairKey::new(collider1.index_u32(), collider2.index_u32());
        contact_graph.remove_edge_by_id(&pair_key, contact_id);
    }
}

/// Take the docked record and the assembly off a station whose last
/// connection has just gone.
pub(super) fn on_station_docks_emptied(removed: On<Remove<StationDocks>>, mut commands: Commands) {
    commands
        .entity(removed.entity)
        .try_remove::<(DockedStation, super::DockedAssembly)>();
}

/// Free the partner of a port that has just been destroyed.
///
/// Reaches the surviving port in the same frame the dead one leaves, rather
/// than a tick later through [`release_broken_docking_connections`]. Both
/// paths end in [`release_connection`], so a ship that dies whole (every
/// section removed at once) releases exactly once either way.
pub(super) fn on_docking_port_removed_release(
    removed: On<Remove<DockingSectionMarker>>,
    mut commands: Commands,
    q_docked: Query<&DockedPort>,
    q_connections: Query<(&DockingConnection, Option<&StationDock>)>,
    mut q_states: Query<&mut DockingSectionState>,
) {
    let Ok(&DockedPort(connection)) = q_docked.get(removed.entity) else {
        return;
    };
    let Ok((record, hub)) = q_connections.get(connection) else {
        return;
    };
    debug!(
        "on_docking_port_removed_release: port {:?} died",
        removed.entity
    );
    release_connection(&mut commands, connection, record, hub, &mut q_states);
}

/// Drop any connection whose endpoints are no longer a live pair of ports on
/// a live pair of hulls.
pub(super) fn release_broken_docking_connections(
    mut commands: Commands,
    q_connections: Query<(Entity, &DockingConnection, Option<&StationDock>)>,
    q_ships: Query<(), With<SpaceshipRootMarker>>,
    q_ports: Query<(), (With<DockingSectionMarker>, Without<SectionInactiveMarker>)>,
    mut q_states: Query<&mut DockingSectionState>,
) {
    for (entity, connection, hub) in &q_connections {
        let intact = q_ships.contains(connection.first_ship)
            && q_ships.contains(connection.second_ship)
            && q_ports.contains(connection.first_section)
            && q_ports.contains(connection.second_section);
        if !intact {
            debug!("release_broken_docking_connections: {entity:?} lost an endpoint");
            release_connection(&mut commands, entity, connection, hub, &mut q_states);
        }
    }
}

/// Despawn every [`UndockSeparation`] whose hulls no longer overlap. A hull
/// with no collider overlaps nothing.
///
/// The hulls overlap while any non-sensor collider box of one meets the
/// merged collider box of the other, taken from the hull with fewer colliders
/// so the merged box stays tight. No hit against the merged box means no hit
/// against any of its colliders, so the narrow phase finds no penetration
/// once the pair collides again. A hull parked overlapping stays filtered
/// until it moves clear; there is no timeout.
pub(super) fn end_undock_separations(
    mut commands: Commands,
    q_separations: Query<(Entity, &UndockSeparation)>,
    q_roots: Query<&RigidBodyColliders>,
    q_aabbs: Query<&ColliderAabb, Without<Sensor>>,
) {
    for (entity, separation) in &q_separations {
        let (first, second) = (separation.first_ship, separation.second_ship);
        let Ok([first_colliders, second_colliders]) = q_roots.get_many([first, second]) else {
            debug!("end_undock_separations: {first:?}/{second:?} has a hull with no colliders");
            commands.entity(entity).try_despawn();
            continue;
        };
        let (merged, other) = if first_colliders.len() <= second_colliders.len() {
            (first_colliders, second_colliders)
        } else {
            (second_colliders, first_colliders)
        };
        // `INVALID` is empty: a hull with no solid collider meets nothing.
        let merged = q_aabbs
            .iter_many(merged.iter())
            .matched()
            .fold(ColliderAabb::INVALID, |merged, aabb| merged.merged(*aabb));
        let overlapping = q_aabbs
            .iter_many(other.iter())
            .matched()
            .any(|aabb| aabb.intersects(&merged));
        if !overlapping {
            debug!("end_undock_separations: {first:?}/{second:?} separated, collisions restored");
            commands.entity(entity).try_despawn();
        }
    }
}

/// Let a docked ship go, on its own request.
///
/// Ungated: `DOCK` pressed again always works, exactly as `ORBIT` pressed
/// again always disengages. A capability withdrawn while docked must never be
/// able to strand a hull clamped to something.
pub(super) fn on_docking_release_request(
    request: On<DockingReleaseRequest>,
    mut commands: Commands,
    q_docked: Query<&DockedShip>,
    q_connections: Query<(&DockingConnection, Option<&StationDock>)>,
    mut q_states: Query<&mut DockingSectionState>,
) {
    let Ok(docked) = q_docked.get(request.entity) else {
        debug!(
            "on_docking_release_request: {:?} is not docked",
            request.entity
        );
        return;
    };
    let Ok((record, hub)) = q_connections.get(docked.connection) else {
        return;
    };
    debug!(
        "on_docking_release_request: {:?} lets go of {:?}",
        request.entity, docked.connection
    );
    let (port, partner) = if record.first_ship == request.entity {
        (record.first_section, record.second_ship)
    } else {
        (record.second_section, record.first_ship)
    };
    release_connection(&mut commands, docked.connection, record, hub, &mut q_states);
    commands.trigger(DockReleased {
        entity: port,
        partner,
    });
}

/// Take or hand back the helm of the pair the player is docked in.
///
/// Flips [`DockingConnection::helm`] only. The roots' `drives` follow on the
/// next fixed tick, from `measure_docked_assemblies`, which is the one place
/// that decides who actuates - so a toggle and a lost player can never write
/// two different answers.
pub(super) fn on_docking_helm_request(
    request: On<DockingHelmRequest>,
    q_player: Query<&DockedShip, With<PlayerSpaceshipMarker>>,
    mut q_connections: Query<&mut DockingConnection>,
) {
    let ship = request.entity;
    let Ok(docked) = q_player.get(ship) else {
        debug!("on_docking_helm_request: {ship:?} is not a docked player ship, refused");
        return;
    };
    let Ok(mut connection) = q_connections.get_mut(docked.connection) else {
        return;
    };
    if !helm_request_admitted(connection.helm) {
        debug!(
            "on_docking_helm_request: {:?} is held by its station ({:?}), refused",
            docked.connection, connection.helm
        );
        return;
    }
    connection.helm = match connection.helm {
        DockedHelmType::Held(holder) if holder == ship => DockedHelmType::Neutral,
        _ if connection.measurement_fault => {
            debug!(
                "on_docking_helm_request: {:?} cannot be measured, refused",
                docked.connection
            );
            return;
        }
        _ => DockedHelmType::Held(ship),
    };
    debug!(
        "on_docking_helm_request: {ship:?} sets {:?} to {:?}",
        docked.connection, connection.helm
    );
}

/// Hand a docked player the helm of a station that has just died.
///
/// A living station owns every connection to it ([`DockedHelmType::Station`]);
/// its flight computer goes inactive when it turns derelict, so the assembly
/// would be held by nobody. Each connection takes the helm a dead station
/// opens with ([`helm_on_capture`]), as if its hull had docked at it dead: the
/// player's connection is the player's, every other one is neutral.
pub(super) fn on_station_derelict_release_helm(
    added: On<Add<DerelictShipMarker>>,
    q_station: Query<&StationDocks, With<StationMarker>>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut q_connections: Query<&mut DockingConnection>,
) {
    let station = added.entity;
    let Ok(docks) = q_station.get(station) else {
        return;
    };
    for entity in docks.iter() {
        let Ok(mut connection) = q_connections.get_mut(entity) else {
            continue;
        };
        if connection.helm != DockedHelmType::Station(station) {
            continue;
        }
        let player = [connection.first_ship, connection.second_ship]
            .into_iter()
            .find(|ship| q_player.contains(*ship));
        connection.helm = helm_on_capture(DockPartnerType::Dead, station, player);
        debug!(
            "on_station_derelict_release_helm: station {station:?} died, {entity:?} is now {:?}",
            connection.helm
        );
    }
}

/// Hold every HELD docked root's command on the attitude it actually has.
///
/// A held root's attitude loop is not applied, so a command left where it
/// was would be a stale order its PD snaps to the instant the root drives
/// again - on taking or handing back the helm, and on undock. Re-parking it on
/// the root's live attitude every tick means the command a root resumes is
/// the direction it already points. The driver's command is its pilot's, and
/// its helm reads that command: a Load seeds a restored helm from the
/// command, and a root that took the helm mid-dock (a station the player
/// switched onto) would otherwise keep the attitude it held on.
pub(super) fn park_suppressed_docked_helms(
    mut q_ships: Query<(
        Entity,
        &Rotation,
        Option<&mut DockedShip>,
        Option<&mut DockedStation>,
    )>,
    mut q_controllers: Query<
        (&ChildOf, &mut ControllerSectionRotationInput),
        (
            With<ControllerSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
) {
    for (root, rotation, ship, station) in &mut q_ships {
        let (helm, drives) = match (ship, station) {
            (Some(ship), _) => {
                let drives = ship.drives;
                (ship.map_unchanged(|ship| &mut ship.helm), drives)
            }
            (_, Some(station)) => {
                let drives = station.drives;
                (station.map_unchanged(|station| &mut station.helm), drives)
            }
            _ => continue,
        };
        if drives {
            let mut helm = helm;
            if let Some((_, command)) = q_controllers.iter().find(|(mount, _)| mount.0 == root) {
                let command = command.0;
                helm.set_if_neq(command);
            }
            continue;
        }
        for (mount, mut command) in &mut q_controllers {
            if mount.0 == root {
                **command = rotation.0;
            }
        }
        *helm.into_inner() = rotation.0;
    }
}

/// The helm a pair of `ships` opens with, through [`helm_on_capture`]: a
/// station endpoint decides, living or dead; otherwise a dead ship endpoint
/// (the one that is not the player) decides; two living ships start neutral.
fn pair_helm_on_capture(
    ships: [Entity; 2],
    q_roots: &Query<(
        Has<StationMarker>,
        Has<DerelictShipMarker>,
        Has<NeutralizedMarker>,
        Has<PlayerSpaceshipMarker>,
    )>,
) -> DockedHelmType {
    let player = ships
        .into_iter()
        .find(|ship| q_roots.get(*ship).is_ok_and(|(.., player)| player));
    let station = ships.into_iter().find_map(|ship| {
        let (station, derelict, neutralized, _) = q_roots.get(ship).ok()?;
        station.then_some((
            ship,
            if derelict || neutralized {
                DockPartnerType::Dead
            } else {
                DockPartnerType::LivingStation
            },
        ))
    });
    if let Some((station, partner)) = station {
        return helm_on_capture(partner, station, player);
    }
    let dead_partner = ships.into_iter().any(|ship| {
        Some(ship) != player
            && q_roots
                .get(ship)
                .is_ok_and(|(_, derelict, neutralized, _)| derelict || neutralized)
    });
    let partner = if dead_partner {
        DockPartnerType::Dead
    } else {
        DockPartnerType::Ship
    };
    helm_on_capture(partner, Entity::PLACEHOLDER, player)
}

/// The attitude command `ship` is holding, from its first live controller.
/// `None` for a hull with no working computer - which is a hull that cannot
/// express rotation intent, not an error.
fn helm_command(
    ship: Entity,
    q_controllers: &Query<
        (&ChildOf, &ControllerSectionRotationInput),
        (
            With<ControllerSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
) -> Option<Quat> {
    q_controllers
        .iter()
        .find(|(mount, _)| mount.0 == ship)
        .map(|(_, command)| command.0)
}

/// Despawn `connection` (and with it the joint and its helm), free both
/// ports, start both surviving sleeves back in, and keep the pair free of
/// collisions with an [`UndockSeparation`] until the hulls separate.
///
/// The ship side loses its docked record and its assembly. The `hub` side,
/// a station, keeps both while it holds other connections: its record goes
/// with the last one (`on_station_docks_emptied`), and its assembly is
/// re-measured without this hull on the next tick.
///
/// Every removal is a `try_`: this runs on the destruction path too, where
/// half the entities it names are already on their way out.
fn release_connection(
    commands: &mut Commands,
    entity: Entity,
    connection: &DockingConnection,
    hub: Option<&StationDock>,
    q_states: &mut Query<&mut DockingSectionState>,
) {
    commands.entity(entity).try_despawn();
    let (first_ship, second_ship) = (connection.first_ship, connection.second_ship);
    commands.queue(move |world: &mut World| {
        // A hull destroyed with its dock leaves no pair to keep apart.
        if world.get_entity(first_ship).is_err() || world.get_entity(second_ship).is_err() {
            return;
        }
        // A pair docked and released again before it separated still holds
        // its separation, which ends once.
        let pair = [first_ship, second_ship];
        if world
            .query::<&UndockSeparation>()
            .iter(world)
            .any(|held| pair.contains(&held.first_ship) && pair.contains(&held.second_ship))
        {
            return;
        }
        debug!(
            "release_connection: {first_ship:?}/{second_ship:?} stay collision-free until the \
             hulls separate"
        );
        world.spawn((
            Name::new("Undock Separation"),
            UndockSeparation {
                first_ship,
                second_ship,
            },
            DistanceJoint::new(first_ship, second_ship).with_limits(0.0, f32::MAX),
            JointCollisionDisabled,
        ));
    });
    for section in [connection.first_section, connection.second_section] {
        commands.entity(section).try_remove::<DockedPort>();
        if let Ok(mut state) = q_states.get_mut(section) {
            *state = DockingSectionState::Retracting;
        }
    }
    for ship in [connection.first_ship, connection.second_ship] {
        if hub.is_some_and(|hub| hub.0 == ship) {
            continue;
        }
        commands
            .entity(ship)
            .try_remove::<(DockedShip, super::DockedAssembly)>();
    }
}
