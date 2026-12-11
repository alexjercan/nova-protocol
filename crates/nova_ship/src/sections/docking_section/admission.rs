//! Whether a ship may open a NEW dock with a target, by what the target is
//! and the state it is in. The port search ([`super::port`]) answers whether
//! the geometry allows a pair; this answers whether the target lets one in.
//! The `DOCK` chip and the request read the same [`DockAdmission`], so the
//! offer and the act cannot disagree.
//!
//! A ship target is judged by its combat state. A station target is judged by
//! [`station_admission`]: a station with every port held refuses the next
//! hull, and an AI ship ([`AISpaceshipMarker`]) never counts the port the
//! station keeps for the player ([`StationKeptPort`],
//! [`DockAdmission::kept_port`]), so a station whose other ports are all held
//! refuses it while the player still finds that port; a hull parked at the
//! station ([`ParkedHull`]) is let in whatever
//! the sides; a station the player owns ([`OwnedStationMarker`]) refuses nobody
//! else; a derelict or neutralized station admits whoever comes to loot it; a
//! living station refuses while it is on the Enemy side (a civilization's
//! relation to the player, or a provoked one, decides that side), or while it
//! is hostile to the ship asking (by side, or answering its fire). No
//! station reads the hold of the ship asking. A ship
//! holds one connection: the port search names no pair for a docked ship. A
//! station holds one per port: a held port is no candidate, and the station
//! branch here names the reason the HUD shows when none is free.
//!
//! A dock already made is never judged again here: a ship under fire stays
//! docked, and the player hitting a docked Neutral is what forces the undock
//! (`input::ai::threat`).

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;

use super::{DockedPort, DockingSectionMarker};
use crate::{
    input::ai::prelude::{AIBehaviorState, AISpaceshipMarker},
    sections::parked_hull::ParkedHull,
};

/// Why a target refuses a dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum DockRefusalType {
    /// A ship target's combat state: hostile to the ship asking, on the Enemy
    /// side, answering fire, or its AI fighting.
    Combat,
    /// A living station of an Enemy civilization.
    EnemyStation,
    /// A living station hostile to the ship asking: their sides are hostile,
    /// or one answers the other's fire.
    HostileStation,
    /// A station whose every live port is already held, or, to an AI ship,
    /// whose only free port is the one it keeps for the player
    /// ([`DockAdmission::kept_port`]).
    StationOccupied,
}

/// A deliberate `DOCK` press did nothing, and why. Only the press writes it:
/// the HUD posts it as a notice, and the request stays the only judge of the
/// dock itself.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockPressRefusal(pub DockPressRefusalType);

/// Why a `DOCK` press did nothing. A target that refuses ([`DockRefusalType`])
/// is not here: a station says so at the lock, a ship by its dark chip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockPressRefusalType {
    /// No travel lock.
    NoLock,
    /// No pair of free live ports between the two hulls, which includes a
    /// target ship that already holds its one dock.
    NoFreePort,
    /// The nearest pair fails [`DockingPair::gap_holds`](super::DockingPair::gap_holds).
    TooFar,
    /// The nearest pair fails [`DockingPair::facing_holds`](super::DockingPair::facing_holds).
    NotFacing,
    /// The nearest pair fails [`DockingPair::motion_holds`](super::DockingPair::motion_holds),
    /// by relative speed or relative spin.
    TooFast,
}

/// The station branch of admission: what a station on `allegiance`'s side
/// answers, dead or alive, owned or not, with or without a free port, to a
/// ship that is `hostile` to it ([`ship_hostility`]). `dead` is a derelict or
/// a neutralized station.
///
/// # Errors
///
/// [`DockRefusalType::StationOccupied`] while the station is full to the ship
/// (`occupied`: no free live port the ship may take), whatever the station
/// is. An `owned` station then admits: it refuses nobody. A `dead`
/// station admits on any side: it is a hull to loot, and a `None` side is
/// hostile to no one. A living station refuses with [`DockRefusalType::EnemyStation`]
/// on the Enemy side, then with [`DockRefusalType::HostileStation`] while it
/// and the ship are hostile.
pub fn station_admission(
    allegiance: Option<Allegiance>,
    dead: bool,
    occupied: bool,
    owned: bool,
    hostile: bool,
) -> Result<(), DockRefusalType> {
    if occupied {
        return Err(DockRefusalType::StationOccupied);
    }
    if owned || dead {
        return Ok(());
    }
    if allegiance == Some(Allegiance::Enemy) {
        return Err(DockRefusalType::EnemyStation);
    }
    if hostile {
        return Err(DockRefusalType::HostileStation);
    }
    Ok(())
}

/// The combat state of every ship a dock could name, and the station facts
/// of every station.
#[derive(SystemParam)]
pub struct DockAdmission<'w, 's> {
    ships: Query<
        'w,
        's,
        (
            Option<&'static Allegiance>,
            HostilityTerms,
            Option<&'static AIBehaviorState>,
            Has<NeutralizedMarker>,
            Has<StationMarker>,
            Has<DerelictShipMarker>,
            Has<OwnedStationMarker>,
        ),
        With<SpaceshipRootMarker>,
    >,
    /// The hulls parked at a station, which berth there whatever its side.
    parked: Query<'w, 's, &'static ParkedHull>,
    /// The AI ships, which never take the port a station keeps.
    ai: Query<'w, 's, (), With<AISpaceshipMarker>>,
    /// The design section id of the port each station keeps for the player.
    kept: Query<'w, 's, &'static StationKeptPort>,
    /// The live ports, by the hull they are mounted on, with their design
    /// section id where the spawn gave one and whether a dock holds them.
    ports: Query<
        'w,
        's,
        (
            Entity,
            &'static ChildOf,
            Option<&'static EntityId>,
            Has<DockedPort>,
        ),
        (With<DockingSectionMarker>, Without<SectionInactiveMarker>),
    >,
}

impl DockAdmission<'_, '_> {
    /// Whether `target` lets `ship` dock: [`refusal`](Self::refusal) is
    /// `None`.
    pub fn admits(&self, ship: Entity, target: Entity) -> bool {
        self.refusal(ship, target).is_none()
    }

    /// Why `target` refuses `ship`, or `None` when it lets it dock.
    ///
    /// A station answers by [`station_admission`], and to a hull parked at
    /// it as an owned station does. It is full to a ship when no free live
    /// port is left but the one it keeps from that ship
    /// ([`Self::kept_port`]). A neutralized ship always admits: the
    /// dock is a boarding. Otherwise a ship refuses while it is hostile to
    /// `ship`, while it is on the Enemy side, while it answers any ship's
    /// fire, and while its AI is fighting; a calm Player-aligned or Neutral
    /// ship lets it in. A target that is not a ship root has no state to
    /// refuse with.
    pub fn refusal(&self, ship: Entity, target: Entity) -> Option<DockRefusalType> {
        self.judge(ship, target, true)
    }

    /// The port section `station` keeps from `ship`, held or free: the live
    /// docking section its [`StationKeptPort`] names, when `station` is a
    /// station and `ship` an AI ship that is not a hull parked there. The
    /// DOCK approach and the AI's request read it too: such a ship also never
    /// docks where its hull would stand in that port's DOCK corridor
    /// (`flight::dock_corridor`). `None` for any other ship, and for a
    /// station that keeps no port or whose kept port section is lost or
    /// switched off.
    pub fn kept_port(&self, ship: Entity, station: Entity) -> Option<Entity> {
        let is_station = self
            .ships
            .get(station)
            .is_ok_and(|(.., is_station, _, _)| is_station);
        let berth = self
            .parked
            .get(ship)
            .is_ok_and(|parked| parked.0 == station);
        if !is_station || !self.ai.contains(ship) || berth {
            return None;
        }
        let kept = self.kept.get(station).ok()?;
        self.ports
            .iter()
            .find(|(_, mount, id, _)| mount.0 == station && id.is_some_and(|id| id.0 == kept.0))
            .map(|(port, ..)| port)
    }

    /// Whether station `target` turns `ship` away for hostility
    /// ([`DockRefusalType::EnemyStation`] or
    /// [`DockRefusalType::HostileStation`]), whatever its ports hold:
    /// waiting for a port changes neither.
    /// [`refusal`](Self::refusal) answers [`DockRefusalType::StationOccupied`]
    /// first, so a full Enemy station would read as merely full there.
    pub fn turns_away(&self, ship: Entity, target: Entity) -> bool {
        match self.judge(ship, target, false) {
            Some(DockRefusalType::EnemyStation | DockRefusalType::HostileStation) => true,
            Some(DockRefusalType::Combat | DockRefusalType::StationOccupied) | None => false,
        }
    }

    /// [`refusal`](Self::refusal), with a station's held ports counted only
    /// when `count_occupied`.
    fn judge(&self, ship: Entity, target: Entity, count_occupied: bool) -> Option<DockRefusalType> {
        let Ok((
            allegiance,
            (answering, civilization),
            state,
            neutralized,
            station,
            derelict,
            owned,
        )) = self.ships.get(target)
        else {
            return None;
        };
        let (own_allegiance, (own_answering, own_civilization)) = self.ships.get(ship).map_or(
            (None, (None, None)),
            |(allegiance, terms, _, _, _, _, _)| (allegiance, terms),
        );
        let hostile = ship_hostility(
            HostilityParty {
                entity: ship,
                allegiance: own_allegiance,
                retaliation: own_answering,
                civilization: own_civilization,
            },
            HostilityParty {
                entity: target,
                allegiance,
                retaliation: answering,
                civilization,
            },
        ) == HostilityType::Hostile;
        if station {
            let berth = self.parked.get(ship).is_ok_and(|parked| parked.0 == target);
            let kept = self.kept_port(ship, target);
            let free = self
                .ports
                .iter()
                .any(|(port, mount, _, held)| mount.0 == target && !held && Some(port) != kept);
            let occupied = count_occupied && !free;
            return station_admission(
                allegiance.copied(),
                derelict || neutralized,
                occupied,
                owned || berth,
                hostile,
            )
            .err();
        }
        if neutralized {
            return None;
        }
        let enemy = allegiance == Some(&Allegiance::Enemy);
        let answers = answering.is_some_and(|answering| answering.is_some());
        let fighting = state.is_some_and(AIBehaviorState::engages);
        (hostile || enemy || answers || fighting).then_some(DockRefusalType::Combat)
    }
}
