//! Docking a ship from wherever it stands: put it at a clear berth of the
//! target and capture that pair, or leave both hulls as they are.
//!
//! The `DOCK` verb ([`DockingConnectionRequest`](super::DockingConnectionRequest))
//! joins two hulls a pilot brought together. This brings them together first,
//! for a command that flies nothing. It docks under the same rules
//! ([`DockAdmission`], the port the station keeps, the pair's capture
//! envelope) and builds the same connection.

use bevy::prelude::*;
use nova_gameplay::prelude::StationMarker;

use super::{
    connection::DockCapture, DockAdmission, DockRefusalType, DockedPort, DockedShip,
    DockingConnection, DockingPair, DockingPorts,
};
use crate::sections::{
    hull_move::{body_in_the_way, move_hull, HullPose},
    parked_hull::{parked_hull_poses, ParkedHull},
};

/// Why [`dock_at_clear_port`] left both hulls where they were.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearDockRefusalType {
    /// The ship and the target are one hull.
    SameHull,
    /// The ship to move is a station.
    MovesStation,
    /// This ship holds its one dock already.
    Docked(Entity),
    /// This hull is parked at a station other than the one it would dock at.
    Parked(Entity),
    /// The target turns the ship away.
    Admission(DockRefusalType),
    /// This hull has no free docking port.
    NoFreePort(Entity),
    /// The named port of the target holds a dock already.
    PortHeld,
    /// The station keeps the only port left for the player.
    PortKept,
    /// The ship fits at no free pair of ports.
    NoClearPose,
}

/// One pose that docks a ship: where it stands, and the pair of ports it
/// captures there.
struct Berth {
    pair: DockingPair,
    pose: HullPose,
}

/// Move `ship` to a clear berth at `target`, matched to the target's motion,
/// and dock it there. `port` is the docking section of `target` to dock at;
/// any free port serves without one. The nearest pair of free ports whose
/// berth is clear wins, at the first clear roll of
/// [`parked_hull_poses`].
///
/// # Errors
///
/// Why there is no such berth. Neither hull has moved then.
pub fn dock_at_clear_port(
    world: &mut World,
    ship: Entity,
    target: Entity,
    port: Option<Entity>,
) -> Result<DockingConnection, ClearDockRefusalType> {
    if ship == target {
        return Err(ClearDockRefusalType::SameHull);
    }
    if world.get::<StationMarker>(ship).is_some() {
        return Err(ClearDockRefusalType::MovesStation);
    }
    for hull in [ship, target] {
        if world.get::<DockedShip>(hull).is_some() {
            return Err(ClearDockRefusalType::Docked(hull));
        }
    }
    // A parked hull's record keeps a dock with its own station and no other.
    let parked_elsewhere = |hull: Entity, other: Entity| {
        world
            .get::<ParkedHull>(hull)
            .is_some_and(|parked| parked.0 != other)
    };
    for (hull, other) in [(ship, target), (target, ship)] {
        if parked_elsewhere(hull, other) {
            return Err(ClearDockRefusalType::Parked(hull));
        }
    }
    let stances = HullPose::of(world, ship).zip(HullPose::of(world, target));
    let berths = world
        .run_system_cached_with(berths, (ship, target, port, stances))
        .expect("dock_at_clear_port: the berth search reads the world")?;
    for Berth { pair, pose } in berths {
        if body_in_the_way(world, ship, pose.position, pose.rotation).is_some() {
            continue;
        }
        move_hull(world, ship, pose);
        return Ok(world
            .run_system_cached_with(capture, pair)
            .expect("dock_at_clear_port: the capture reads the world")
            .expect("dock_at_clear_port: a judged pair of bodies captures"));
    }
    Err(ClearDockRefusalType::NoClearPose)
}

/// Every berth that passes the pair's capture envelope, best pair first.
fn berths(
    In((ship, target, port, stances)): In<(
        Entity,
        Entity,
        Option<Entity>,
        Option<(HullPose, HullPose)>,
    )>,
    ports: DockingPorts,
    admission: DockAdmission,
    q_held: Query<(), With<DockedPort>>,
) -> Result<Vec<Berth>, ClearDockRefusalType> {
    if let Some(refusal) = admission.refusal(ship, target) {
        return Err(ClearDockRefusalType::Admission(refusal));
    }
    if port.is_some_and(|port| q_held.contains(port)) {
        return Err(ClearDockRefusalType::PortHeld);
    }
    for hull in [ship, target] {
        if !ports.has_free_port(hull) {
            return Err(ClearDockRefusalType::NoFreePort(hull));
        }
    }
    let kept = admission.kept_port(ship, target);
    if kept.is_some() && port == kept {
        return Err(ClearDockRefusalType::PortKept);
    }
    let (from, lead) = stances.ok_or(ClearDockRefusalType::NoClearPose)?;
    Ok(ports
        .ranked_pairs(ship, target)
        .into_iter()
        .filter(|pair| {
            port.is_none_or(|port| pair.second_section == port) && Some(pair.second_section) != kept
        })
        .filter_map(|pair| {
            let hull_port = ports.mount(pair.first_section, ship)?;
            let target_port = ports.mount(pair.second_section, target)?;
            Some((pair, hull_port, target_port))
        })
        .flat_map(|(pair, hull_port, target_port)| {
            parked_hull_poses((lead.position, lead.rotation), target_port, hull_port)
                .map(|(at, turn)| (pair, from.riding(&lead, at, turn)))
        })
        .filter_map(|(pair, pose)| {
            let pair = ports.pair_posed(&pair, &pose)?;
            pair.is_eligible().then_some(Berth { pair, pose })
        })
        .collect())
}

/// Capture `pair` where its hulls stand.
fn capture(In(pair): In<DockingPair>, mut capture: DockCapture) -> Option<DockingConnection> {
    capture.capture(&pair)
}
