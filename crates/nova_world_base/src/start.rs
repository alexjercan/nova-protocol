//! The start, and the station berth a fresh or rescued player ship takes.
//!
//! New Game picks the station once per seed ([`starting_station`]): the
//! living station nearest the origin whose civilization's seeded stance is
//! Ally, of the civilizations in the 3x3x3 lattice block round the origin.
//! A seed with no such station is refused at generation, before anything
//! streams; nothing falls back to a Neutral station or to open space. The
//! session and the world save carry the pick; `SpawnStartRole` spawns the
//! fresh player ship in the station's open space with a [`StationBerth`],
//! and [`berth_at_station`] puts it on the station's outward port and docks
//! it once the station stands. An answered rescue call berths the rescued
//! ship the same way (`crate::rescue`).

#[cfg(not(target_arch = "wasm32"))]
use std::collections::BTreeSet;

#[cfg(not(target_arch = "wasm32"))]
use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::{
    prelude::*,
    tasks::{AsyncComputeTaskPool, Task},
};
use nova_assets::prelude::LoadedSectionPacks;
#[cfg(not(target_arch = "wasm32"))]
use nova_events::prelude::{EntityId, GeneratedBodyId};
use nova_events::prelude::{Meters3, SectorCoord, WorldExtentType};
use nova_gameplay::prelude::{
    CivilizationId, ClusterType, GameConsumables, GameItems, GameRecipes, GameResearchTree,
    GameTradeProfiles, StanceType,
};
#[cfg(not(target_arch = "wasm32"))]
use nova_gameplay::prelude::{
    PointRotation, PointRotationOutput, SectionInactiveMarker, SectionMarker, StationKeptPort,
};
#[cfg(not(target_arch = "wasm32"))]
use nova_scenario::prelude::{
    parked_envelopes, PendingParkedHulls, StationBerth, StationBerthType,
};
use nova_scenario::prelude::{OpenWorldSession, StartRoleDesignId, StartingStation};
use nova_ship::prelude::GameStyles;
#[cfg(not(target_arch = "wasm32"))]
use nova_ship::prelude::{
    design_envelope, design_reach, outward_berth, shift_chase_cameras, DesignSection, DockedPort,
    DockedShip, DockingConnectionRequest, DockingSectionMarker, ParkedHulls, PlacedSectionCollider,
    RescueCallEnded, RescueEndType, ShipDesignSections, ShipSkin, BERTH_GAP,
};
use nova_world::prelude::{
    sector_id, SectorFault, SectorGenerationInput, SectorGenerator, SectorManifest, WorldGeometry,
};

use crate::{
    civilizations::{Civilization, CivilizationField, CivilizationStatusType},
    clusters::{cluster_at, station_pose, Cluster},
    environment::EnvironmentFields,
    layered::{NovaLayeredWorld, CLEARANCE_MARGIN},
    sector_stations::StationClaims,
    OPEN_WORLD_SECTOR_EDGE,
};

/// How many civilization lattice steps out from the origin the start looks
/// for an allied civilization: the 3x3x3 block, 27 civilizations, of which
/// about six are living allies.
const START_CIVILIZATION_SEARCH: i32 = 1;

/// Every station the civilizations of the 3x3x3 lattice block round lattice
/// node `centre` keep, of those `keep` accepts, each with its keeper. The
/// stations are the ones `plan_sector` places: each node is one its
/// civilization claims, with the pose the plan gives it. Each spawn point
/// stands past the station on its open side, two clearance margins clear of
/// it.
///
/// # Errors
///
/// Whatever the station claims or the clusters refuse for one of the kept
/// civilizations.
pub(crate) fn block_stations(
    seed: u32,
    generator: &NovaLayeredWorld,
    centre: [i32; 3],
    mut keep: impl FnMut(&Civilization) -> bool,
) -> Result<Vec<(StartingStation, CivilizationId)>, SectorFault> {
    let edge = OPEN_WORLD_SECTOR_EDGE;
    let fields = EnvironmentFields::new(seed);
    let civilizations = CivilizationField::new(seed);
    let mut claims = StationClaims::new(
        generator.parts(),
        generator.items(),
        generator.consumables(),
        generator.recipes(),
    );
    let mut hosts = |clearance, node| {
        Ok(cluster_at(&fields, seed, edge, node)?
            .is_some_and(|cluster| station_pose(&cluster, edge, clearance, seed).is_some()))
    };
    let mut stations = Vec::new();
    let span = -START_CIVILIZATION_SEARCH..=START_CIVILIZATION_SEARCH;
    for x in span.clone() {
        for y in span.clone() {
            for z in span.clone() {
                let civilization =
                    civilizations.civilization([centre[0] + x, centre[1] + y, centre[2] + z]);
                if !keep(&civilization) {
                    continue;
                }
                let clearance = claims.station(&civilization)?.clearance;
                for node in claims.nodes(&civilization, &mut hosts)?.to_vec() {
                    let Some(cluster) = cluster_at(&fields, seed, edge, node)? else {
                        continue;
                    };
                    let claimed = claims.claim(&civilizations, cluster.anchor, node, &mut hosts)?;
                    if claimed.is_none_or(|owner| owner.id != civilization.id) {
                        continue;
                    }
                    let Some(pose) = station_pose(&cluster, edge, clearance, seed) else {
                        continue;
                    };
                    let coord = SectorCoord::containing(pose.position, edge);
                    let id = sector_id(coord, &format!("{}_station", Cluster::slug(node)), 0);
                    let standoff = (clearance + CLEARANCE_MARGIN + CLEARANCE_MARGIN).get();
                    let spawn = Meters3(pose.position.get() + pose.open * standoff);
                    stations.push((
                        StartingStation {
                            id,
                            position: pose.position,
                            spawn,
                        },
                        civilization.id,
                    ));
                }
            }
        }
    }
    Ok(stations)
}

/// The station of `stations` nearest `from`, ties by station id.
pub(crate) fn nearest_station(
    stations: impl IntoIterator<Item = (StartingStation, CivilizationId)>,
    from: Meters3,
) -> Option<(StartingStation, CivilizationId)> {
    stations.into_iter().min_by(|(a, _), (b, _)| {
        a.position
            .distance(from)
            .get()
            .total_cmp(&b.position.distance(from).get())
            .then_with(|| a.id.cmp(&b.id))
    })
}

/// The station the player starts docked at for `seed`: the station nearest
/// the origin among those the living Ally civilizations of the 3x3x3 lattice
/// block round the origin keep, ties by station id ([`block_stations`]).
///
/// # Errors
///
/// [`SectorFault::Generation`] with the seed when no living Ally civilization
/// of the block keeps a station, and whatever the station claims or the
/// clusters refuse for one of its civilizations.
pub fn starting_station(
    seed: u32,
    generator: &NovaLayeredWorld,
) -> Result<StartingStation, SectorFault> {
    let stations = block_stations(seed, generator, [0, 0, 0], |civilization| {
        civilization.status == CivilizationStatusType::Living
            && civilization.stance == StanceType::Ally
    })?;
    nearest_station(stations, Meters3::ZERO)
        .map(|(start, _)| start)
        .ok_or_else(|| SectorFault::Generation {
            id: format!("seed {seed}"),
            field: "start",
            value: "no living Ally civilization of the 3x3x3 lattice block round the origin \
                    keeps a station"
                .to_string(),
        })
}

/// How many cells out from the start's cell on each horizontal axis New
/// Game's seed preview describes: a 5 by 5 grid, a quarter of the chart
/// view's 7 by 7 at a glance.
pub const START_PREVIEW_REACH: i32 = 2;

/// What New Game's seed preview draws for a seed: the start and the cells
/// round it, as the generator describes them without streaming anything.
#[derive(Clone, Debug, PartialEq)]
pub struct StartPreview {
    /// The station the player starts docked at.
    pub start: StartingStation,
    /// Every cell within [`START_PREVIEW_REACH`] of the start's cell on its
    /// layer, in row order, each with the type of every cluster with a body
    /// in it, as the chart records a visited cell.
    pub cells: Vec<(SectorCoord, Vec<ClusterType>)>,
    /// Every station those cells place, in cell order: the cell and whether
    /// it is dead. The start is among them.
    pub stations: Vec<(SectorCoord, bool)>,
}

impl StartPreview {
    /// The cell the start stands in.
    pub fn cell(&self) -> SectorCoord {
        self.start.id.origin
    }

    /// Where the starting station stands in its cell, as a share of the
    /// cell's edge on each axis, `-0.5` to `0.5`: a chart drawn at any cell
    /// scale puts the start there.
    pub fn start_within_cell(&self) -> Vec3 {
        (self.start.position - self.cell().centre(OPEN_WORLD_SECTOR_EDGE)).0
            / OPEN_WORLD_SECTOR_EDGE.0
    }
}

/// The seed preview of `seed`: the starting station and the generator's
/// description of the cells round it, the same plan `plan_sector` streams.
///
/// For a worker: New Game runs it on `AsyncComputeTaskPool`, so the menu
/// keeps its frame while a seed is described. The start is found here, then
/// each cell is described in a task of its own on that pool, and the cells
/// are read back in row order, so the preview does not depend on which
/// worker finished first. Dropping the returned future drops the cell tasks
/// not yet run, so a superseded seed stops costing workers.
///
/// # Errors
///
/// What [`starting_station`] refuses, and whatever the generator refuses one
/// of the cells for.
///
/// # Panics
///
/// When `AsyncComputeTaskPool` is not initialized.
pub async fn start_preview(
    seed: u32,
    generator: NovaLayeredWorld,
) -> Result<StartPreview, SectorFault> {
    let start = starting_station(seed, &generator)?;
    let centre = start.id.origin;
    let pool = AsyncComputeTaskPool::get();
    let described: Vec<(SectorCoord, Task<Result<SectorManifest, SectorFault>>)> =
        (-START_PREVIEW_REACH..=START_PREVIEW_REACH)
            .flat_map(|dz| (-START_PREVIEW_REACH..=START_PREVIEW_REACH).map(move |dx| (dx, dz)))
            .map(|(dx, dz)| {
                let coord = SectorCoord::new(centre.x + dx, centre.y, centre.z + dz);
                let generator = generator.clone();
                let task = pool.spawn(async move {
                    generator.generate(SectorGenerationInput {
                        seed,
                        geometry: WorldGeometry {
                            sector_edge: OPEN_WORLD_SECTOR_EDGE,
                        },
                        coord,
                    })
                });
                (coord, task)
            })
            .collect();
    let mut cells = Vec::new();
    let mut stations = Vec::new();
    for (coord, task) in described {
        let manifest = task.await?;
        cells.push((coord, manifest.cluster_types));
        stations.extend(
            manifest
                .stations
                .iter()
                .map(|station| (coord, station.spawn.derelict)),
        );
    }
    Ok(StartPreview {
        start,
        cells,
        stations,
    })
}

/// The session New Game's Create inserts for `seed` and `role`: the world
/// built from the loaded content and the starting station it picks.
///
/// # Errors
///
/// One line naming every fault the loaded content leaves the generator
/// with, or the refusal of [`starting_station`].
pub fn start_session(
    seed: u32,
    role: StartRoleDesignId,
    loaded: &LoadedSectionPacks,
    styles: &GameStyles,
    items: &GameItems,
    consumables: &GameConsumables,
    recipes: &GameRecipes,
    research: &GameResearchTree,
    profiles: &GameTradeProfiles,
) -> Result<OpenWorldSession, String> {
    let generator = NovaLayeredWorld::from_loaded(
        loaded,
        styles,
        items,
        consumables,
        recipes,
        research,
        profiles,
        WorldExtentType::Unbounded,
    )
    .map_err(|faults| {
        faults
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    let start = starting_station(seed, &generator).map_err(|fault| fault.to_string())?;
    Ok(OpenWorldSession { seed, role, start })
}

/// Berth each [`StationBerth`] ship at its station and dock it.
///
/// Each frame the ship's station stands, with every hull it parks docked
/// round the berth the parking reserved for a start, the ship is put on the
/// berth [`outward_berth`] picks for its live sections at the station's free
/// ports, clear of the station and the parked hulls, plating included
/// ([`clear_berth`]), moving with the station, the mouse rigs are pointed
/// where the berth points the hull, and the dock is asked for. The berth
/// comes off once the ship is docked.
///
/// A start ship that stands clear at no free port is logged as an error and
/// stays where it spawned, undocked: never berthed into a hull. A rescued
/// ship that stands clear at no free port, of the station and of every hull
/// round it, waits where the answer put it, off the station, for a port to
/// free. It gives up there, undocked, when it is not docked within its frame
/// budget, counted only in frames the game clock runs: a full or refusing
/// station is a runtime condition, so it is a notice
/// ([`RescueEndType::NoBerth`]), not an error.
/// The answer already took the bill and rebuilt the chain, so that ship is
/// fixed and docks by itself. A rescued ship jumps to its berth with the
/// chase camera ([`shift_chase_cameras`]).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn berth_at_station(world: &mut World) {
    let ships: Vec<(Entity, StationBerth)> = world
        .query::<(Entity, &StationBerth)>()
        .iter(world)
        .map(|(entity, berth)| (entity, berth.clone()))
        .collect();
    for (ship, berth) in ships {
        let rescue = matches!(berth.purpose, StationBerthType::Rescue { .. });
        if world.get::<DockedShip>(ship).is_some() {
            world.entity_mut(ship).remove::<StationBerth>();
            if rescue {
                info!(
                    "berth_at_station: the rescued ship docked at {}",
                    berth.station
                );
            }
            continue;
        }
        if let StationBerthType::Rescue { frames_left } = berth.purpose {
            if frames_left == 0 {
                give_up_rescue_berth(world, ship, &berth.station);
                continue;
            }
            // TAB and the pause menu stop the game clock; a frozen frame
            // spends none of the budget.
            if world.resource::<Time<Virtual>>().delta_secs() > 0.0 {
                world.entity_mut(ship).insert(StationBerth {
                    station: berth.station.clone(),
                    purpose: StationBerthType::Rescue {
                        frames_left: frames_left - 1,
                    },
                });
            }
        }
        let Some(station) = world
            .query::<(Entity, &GeneratedBodyId)>()
            .iter(world)
            .find(|(_, id)| **id == berth.station)
            .map(|(entity, _)| entity)
        else {
            continue;
        };
        // Every parked hull docks first, so the berth sees the ports it holds.
        let stands = world.get::<Position>(station).is_some()
            && world.get::<PendingParkedHulls>(station).is_none()
            && world.get::<ParkedHulls>(station).is_none_or(|parked| {
                parked
                    .iter()
                    .all(|hull| world.get::<DockedShip>(hull).is_some())
            });
        if !stands {
            continue;
        }
        let free = free_ports(world, station);
        let Some((at, turn)) = clear_berth(world, station, &free, ship, &berth) else {
            // A rescued ship waits where the answer put it, off the station,
            // for a port to free; its frame budget ends the wait.
            if !rescue {
                error!(
                    "berth_at_station: the player ship stands clear of starting station {} \
                     and its parked hulls at no free port and roll; the ship stays undocked \
                     where it spawned",
                    berth.station
                );
                world.entity_mut(ship).remove::<StationBerth>();
            }
            continue;
        };
        let position = world.get::<Position>(station).map_or(Vec3::ZERO, |p| p.0);
        let rotation = world
            .get::<Rotation>(station)
            .map_or(Quat::IDENTITY, |r| r.0);
        let velocity = world
            .get::<LinearVelocity>(station)
            .map_or(Vec3::ZERO, |v| v.0);
        let spin = world
            .get::<AngularVelocity>(station)
            .map_or(Vec3::ZERO, |w| w.0);
        let (at, turn) = (position + rotation * at, (rotation * turn).normalize());
        if rescue {
            let from = world.get::<Position>(ship).map_or(at, |p| p.0);
            shift_chase_cameras(world, at - from);
        }
        world.entity_mut(ship).insert((
            Position(at),
            Rotation(turn),
            LinearVelocity(velocity),
            AngularVelocity(spin),
        ));
        // Left on the spawn heading, the rig turns the hull back through the
        // station the moment it undocks.
        point_rigs(world, turn);
        world.trigger(DockingConnectionRequest {
            entity: ship,
            target: station,
        });
    }
}

/// Point every mouse flight rig at `turn`, so a hull put on that heading is
/// not turned back the moment it flies.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn point_rigs(world: &mut World, turn: Quat) {
    let rigs: Vec<Entity> = world
        .query_filtered::<Entity, With<PointRotationOutput>>()
        .iter(world)
        .collect();
    for rig in rigs {
        world.entity_mut(rig).insert((
            PointRotation {
                initial_rotation: turn,
            },
            PointRotationOutput(turn),
        ));
    }
}

/// End the berth of rescued `ship` at `station` undocked, as
/// [`RescueEndType::NoBerth`]: the ship stays where it is, beside the
/// station, and flies on.
#[cfg(not(target_arch = "wasm32"))]
fn give_up_rescue_berth(world: &mut World, ship: Entity, station: &GeneratedBodyId) {
    warn!(
        "berth_at_station: the rescued ship is not docked in time at station {station}: it \
         stood clear at no free port, the station did not stand or the dock did not take; it \
         stays undocked beside the station, fixed, to dock by itself"
    );
    world.entity_mut(ship).remove::<StationBerth>();
    world.write_message(RescueCallEnded {
        ship,
        end: RescueEndType::NoBerth,
    });
}

/// The free, live docking ports mounted under `root`, lowest first.
#[cfg(not(target_arch = "wasm32"))]
fn free_ports(world: &mut World, root: Entity) -> Vec<Entity> {
    let ports: Vec<Entity> = world
        .query_filtered::<Entity, (
            With<DockingSectionMarker>,
            Without<DockedPort>,
            Without<SectionInactiveMarker>,
        )>()
        .iter(world)
        .collect();
    let mut ports: Vec<Entity> = ports
        .into_iter()
        .filter(|port| {
            let mut at = *port;
            while let Some(parent) = world.get::<ChildOf>(at).map(ChildOf::parent) {
                if parent == root {
                    return true;
                }
                at = parent;
            }
            false
        })
        .collect();
    ports.sort();
    ports
}

/// The berth `ship` takes at `station`, as `(position, rotation)` in the
/// station root's frame: [`outward_berth`] at the station's `free` ports, or
/// `None` when it stands clear at none. A start takes only the port the
/// station keeps for the player ([`StationKeptPort`]), clear of the owned
/// hulls docked there ([`parked_envelopes`]); a station that keeps none
/// offers every free port. A rescue takes the kept port, and with it taken
/// or blocked any free port, clear of every hull round the station
/// ([`hull_envelopes_round`]): an AI ship docked at a port beside the berth
/// fills part of it, and a berth is a teleport.
///
/// # Panics
///
/// When the station or the ship has no design sections or no [`ShipSkin`],
/// or a free port has no design section: the section spawn gives each root
/// both and each port its [`EntityId`].
#[cfg(not(target_arch = "wasm32"))]
fn clear_berth(
    world: &World,
    station: Entity,
    free: &[Entity],
    ship: Entity,
    berth: &StationBerth,
) -> Option<(Vec3, Quat)> {
    let design = |root: Entity| {
        let (Some(design), Some(&ShipSkin(skin))) = (
            world.get::<ShipDesignSections>(root),
            world.get::<ShipSkin>(root),
        ) else {
            panic!("berth_at_station: {root:?} has no design sections or skin");
        };
        (&design.0, skin)
    };
    let ((station_sections, station_skin), (ship_design, ship_skin)) =
        (design(station), design(ship));
    // Only the ship's live sections: a lost port cannot dock, and a lost
    // hull plate takes no room.
    let live: BTreeSet<&str> = world
        .get::<Children>(ship)
        .into_iter()
        .flatten()
        .filter(|child| world.get::<SectionMarker>(**child).is_some())
        .filter_map(|child| world.get::<EntityId>(*child))
        .map(|id| id.0.as_str())
        .collect();
    let ship_sections: Vec<DesignSection> = ship_design
        .iter()
        .filter(|section| live.contains(section.id.as_str()))
        .cloned()
        .collect();
    let ship_sections = ship_sections.as_slice();
    // A port that holds a dock or does not work cannot take this one; it
    // still takes room.
    let ship_taken: Vec<usize> = world
        .get::<Children>(ship)
        .into_iter()
        .flatten()
        .filter(|child| {
            world.get::<DockingSectionMarker>(**child).is_some()
                && (world.get::<DockedPort>(**child).is_some()
                    || world.get::<SectionInactiveMarker>(**child).is_some())
        })
        .filter_map(|child| world.get::<EntityId>(*child))
        .filter_map(|id| ship_sections.iter().position(|section| section.id == id.0))
        .collect();
    let free: Vec<usize> = free
        .iter()
        .map(|&port| {
            world
                .get::<EntityId>(port)
                .and_then(|id| {
                    station_sections
                        .iter()
                        .position(|section| section.id == id.0)
                })
                .unwrap_or_else(|| panic!("berth_at_station: port {port:?} has no design section"))
        })
        .collect();
    // The port the station keeps for the player, which no AI ship takes.
    let kept = world.get::<StationKeptPort>(station).map(|kept| {
        station_sections
            .iter()
            .position(|section| section.id == kept.0)
            .unwrap_or_else(|| {
                panic!(
                    "berth_at_station: station {} keeps port '{}', which is no section of its \
                     design",
                    berth.station, kept.0
                )
            })
    });
    // `only` limits the berth to that one port.
    let at_ports = |only: Option<usize>, obstacles: &[PlacedSectionCollider]| {
        let taken: Vec<usize> = (0..station_sections.len())
            .filter(|index| !free.contains(index) || only.is_some_and(|only| only != *index))
            .collect();
        outward_berth(
            station_sections,
            station_skin,
            ship_sections,
            ship_skin,
            &taken,
            &ship_taken,
            obstacles,
        )
        .map(|(_, _, at, turn)| (at, turn))
    };
    match berth.purpose {
        // A start takes only the kept port.
        StationBerthType::Start => at_ports(kept, &parked_envelopes(world, station)),
        // A rescue takes the kept port, and with it taken or blocked any
        // free port, clear of every hull round the station: the ships
        // docked at its other ports, not only the owned ones.
        StationBerthType::Rescue { .. } => {
            let obstacles = hull_envelopes_round(world, station, ship, ship_sections);
            kept.and_then(|kept| at_ports(Some(kept), &obstacles))
                .or_else(|| at_ports(None, &obstacles))
        }
    }
}

/// The reach (engine units, cells) a design's derived skin adds past its
/// sections' boxes: a plate stands in a cell next to a section, so its
/// corners stand within a cell's diagonal, under two.
#[cfg(not(target_arch = "wasm32"))]
const SKIN_REACH: f32 = 2.0;

/// The envelope ([`design_envelope`]) of every hull but `station` and
/// `ship` that a berth of `ship` (its live `ship_sections`) at a port of
/// `station` could reach, in the station root's frame: every root with a
/// design within the station's, the ship's twice (its port to its root and
/// its root to its far side) and its own reach ([`design_reach`]), skins
/// and the berth gap included.
///
/// # Panics
///
/// When the station has no pose: the caller found it standing.
#[cfg(not(target_arch = "wasm32"))]
fn hull_envelopes_round(
    world: &World,
    station: Entity,
    ship: Entity,
    ship_sections: &[DesignSection],
) -> Vec<PlacedSectionCollider> {
    let (Some(station_at), Some(station_turn), Some(station_design)) = (
        world.get::<Position>(station),
        world.get::<Rotation>(station),
        world.get::<ShipDesignSections>(station),
    ) else {
        panic!("berth_at_station: station {station:?} has no pose or design sections");
    };
    let (station_at, into_station) = (station_at.0, station_turn.0.inverse());
    let reach = design_reach(&station_design.0)
        + 2.0 * design_reach(ship_sections)
        + 3.0 * SKIN_REACH
        + BERTH_GAP;
    let Some(mut hulls) =
        world.try_query::<(Entity, &Position, &Rotation, &ShipDesignSections, &ShipSkin)>()
    else {
        return Vec::new();
    };
    hulls
        .iter(world)
        .filter(|(hull, ..)| *hull != station && *hull != ship)
        .filter(|(_, at, _, design, _)| {
            at.0.distance(station_at) <= reach + design_reach(&design.0)
        })
        .flat_map(|(_, at, turn, design, &ShipSkin(skin))| {
            design_envelope(
                &design.0,
                skin,
                (into_station * (at.0 - station_at), into_station * turn.0),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::StanceType;

    use super::*;
    use crate::{civilizations::CivilizationStatusType, tests::fixture_world};

    const SEED: u32 = 20_260_923;

    #[test]
    fn the_start_is_the_living_ally_station_nearest_the_origin() {
        let start = starting_station(SEED, &fixture_world()).expect("the fixture seed starts");
        let civilizations = CivilizationField::new(SEED);
        let span = -START_CIVILIZATION_SEARCH..=START_CIVILIZATION_SEARCH;
        let mut allies = 0;
        for x in span.clone() {
            for y in span.clone() {
                for z in span.clone() {
                    let civilization = civilizations.civilization([x, y, z]);
                    if civilization.status == CivilizationStatusType::Living
                        && civilization.stance == StanceType::Ally
                    {
                        allies += 1;
                    }
                }
            }
        }
        assert!(
            allies > 0,
            "the fixture seed has a living ally near the origin"
        );
        assert!(
            start.id.to_string().ends_with("_station_0"),
            "a station id, got {}",
            start.id
        );
        assert!(start.position.get().is_finite() && start.spawn.get().is_finite());
        let standoff = start.spawn.distance(start.position).get();
        assert!(
            standoff > 2.0 * CLEARANCE_MARGIN.get(),
            "the spawn stands past the station's clearance, got {standoff} m"
        );
        assert_eq!(
            starting_station(SEED, &fixture_world()).expect("the pick is seeded"),
            start,
            "the same seed picks the same station"
        );
    }

    /// The seed preview on the worker pool, as New Game runs it.
    fn preview_on_the_pool(seed: u32) -> Result<StartPreview, SectorFault> {
        let pool = AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
        bevy::tasks::block_on(pool.spawn(start_preview(seed, fixture_world())))
    }

    /// The seed preview describes the 5 by 5 cells round the start's cell on
    /// its layer, lists the start's cell among its stations, and is seeded.
    #[test]
    fn the_seed_preview_describes_the_cells_round_the_start_and_places_its_station() {
        let preview = preview_on_the_pool(SEED).expect("the fixture seed previews");
        let span = (2 * START_PREVIEW_REACH + 1) as usize;
        assert_eq!(preview.cells.len(), span * span);
        let centre = preview.cell();
        assert!(preview.cells.iter().all(|(coord, _)| {
            coord.y == centre.y
                && (coord.x - centre.x).abs() <= START_PREVIEW_REACH
                && (coord.z - centre.z).abs() <= START_PREVIEW_REACH
        }));
        assert!(
            preview
                .stations
                .iter()
                .any(|(cell, dead)| *cell == centre && !dead),
            "the start's cell places its living station, got {:?}",
            preview.stations
        );
        assert_eq!(
            preview_on_the_pool(SEED).expect("the preview is seeded"),
            preview
        );
    }

    /// The preview's cells are described on the pool in parallel and read
    /// back in row order: the start is the one Create's session takes, and
    /// each cell is the one the generator describes for it alone.
    #[test]
    fn the_seed_preview_on_the_pool_matches_the_generator_cell_by_cell() {
        let preview = preview_on_the_pool(SEED).expect("the fixture seed previews");
        let generator = fixture_world();
        assert_eq!(
            preview.start,
            starting_station(SEED, &generator).expect("the fixture seed starts")
        );
        let centre = preview.cell();
        let mut cells = Vec::new();
        for dz in -START_PREVIEW_REACH..=START_PREVIEW_REACH {
            for dx in -START_PREVIEW_REACH..=START_PREVIEW_REACH {
                let coord = SectorCoord::new(centre.x + dx, centre.y, centre.z + dz);
                let manifest = generator
                    .generate(SectorGenerationInput {
                        seed: SEED,
                        geometry: WorldGeometry {
                            sector_edge: OPEN_WORLD_SECTOR_EDGE,
                        },
                        coord,
                    })
                    .expect("the fixture cells generate");
                cells.push((coord, manifest.cluster_types));
            }
        }
        assert_eq!(preview.cells, cells);
    }

    /// A station fixture with four ports and the real roots `berth_at_station`
    /// reads: two side by side on its -Z face, so a hull docked at one fills
    /// the berth of the other, and two apart on its +Z face, the one at +X
    /// the port it keeps. The -Z pair faces most squarely away from the
    /// station root, so the outward-first order tries them first.
    mod rescue_berth {
        use nova_ship::prelude::{
            design_envelope, section_colliders_overlap, BaseSectionConfig, DockingSectionConfig,
            HullSectionConfig, PlacedSectionCollider, SectionCollider, SectionConfig, SectionKind,
        };

        use super::*;

        /// The station's ports by id, in design order after its core.
        const PORTS: [&str; 4] = ["near_a", "near_b", "far", "kept"];
        /// Where the rescued ship waits for its berth, off the station.
        const SPAWN: Vec3 = Vec3::new(0.0, 0.0, 60.0);

        fn part(id: &str, position: Vec3, rotation: Quat, size: Vec3) -> DesignSection {
            DesignSection {
                id: id.to_string(),
                position,
                rotation,
                config: SectionConfig {
                    base: BaseSectionConfig {
                        id: id.to_string(),
                        collider: Some(SectionCollider::Cuboid { size }),
                        ..default()
                    },
                    kind: SectionKind::Hull(HullSectionConfig::default()),
                },
            }
        }

        fn port(id: &str, position: Vec3, rotation: Quat) -> DesignSection {
            let mut port = part(id, position, rotation, Vec3::ONE);
            port.config.kind = SectionKind::Docking(DockingSectionConfig::default());
            port
        }

        fn station_design() -> Vec<DesignSection> {
            let back = Quat::from_rotation_y(std::f32::consts::PI);
            vec![
                part("core", Vec3::ZERO, Quat::IDENTITY, Vec3::new(7.0, 3.0, 3.0)),
                port(PORTS[0], Vec3::new(-1.0, 0.0, -2.0), Quat::IDENTITY),
                port(PORTS[1], Vec3::new(1.0, 0.0, -2.0), Quat::IDENTITY),
                port(PORTS[2], Vec3::new(-3.0, 0.0, 2.0), back),
                port(PORTS[3], Vec3::new(3.0, 0.0, 2.0), back),
            ]
        }

        /// A port and a 3 by 3 by 3 hull behind it: square across its port
        /// axis, so no roll takes it out of a neighbour's berth two cells
        /// over.
        fn ship_design() -> Vec<DesignSection> {
            vec![
                port("dock", Vec3::ZERO, Quat::IDENTITY),
                part(
                    "body",
                    Vec3::new(0.0, 0.0, 2.0),
                    Quat::IDENTITY,
                    Vec3::splat(3.0),
                ),
            ]
        }

        /// The pose a ship of [`ship_design`] takes at station port `index`
        /// alone, in the station's frame, which is the world's.
        fn berth_pose(index: usize) -> (Vec3, Quat) {
            let taken: Vec<usize> = (0..station_design().len())
                .filter(|other| *other != index)
                .collect();
            let (_, _, at, turn) = outward_berth(
                &station_design(),
                false,
                &ship_design(),
                false,
                &taken,
                &[],
                &[],
            )
            .unwrap_or_else(|| panic!("the ship stands clear at port {index} alone"));
            (at, turn)
        }

        fn station_id() -> GeneratedBodyId {
            GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "cluster_station", 0)
        }

        /// A world holding the fixture station, a hull docked at each port in
        /// `docked` and the rescued ship waiting at [`SPAWN`] with
        /// `frames_left` frames of berth. Returns the world, the docked hulls
        /// and the ship.
        fn rescue_world(docked: &[usize], frames_left: u32) -> (World, Vec<Entity>, Entity) {
            let mut world = World::new();
            world.insert_resource(Time::<Virtual>::default());
            world.init_resource::<Messages<RescueCallEnded>>();
            let station = world
                .spawn((
                    station_id(),
                    Position(Vec3::ZERO),
                    Rotation(Quat::IDENTITY),
                    ShipDesignSections(station_design()),
                    ShipSkin(false),
                    StationKeptPort(PORTS[3].to_string()),
                ))
                .id();
            let mut hulls = Vec::new();
            for (offset, id) in PORTS.iter().enumerate() {
                let index = offset + 1;
                let port = world
                    .spawn((
                        DockingSectionMarker,
                        EntityId(id.to_string()),
                        ChildOf(station),
                    ))
                    .id();
                if docked.contains(&index) {
                    let (at, turn) = berth_pose(index);
                    let hull = world
                        .spawn((
                            Position(at),
                            Rotation(turn),
                            ShipDesignSections(ship_design()),
                            ShipSkin(false),
                        ))
                        .id();
                    world.entity_mut(port).insert(DockedPort(hull));
                    hulls.push(hull);
                }
            }
            let ship = world
                .spawn((
                    Position(SPAWN),
                    Rotation(Quat::IDENTITY),
                    ShipDesignSections(ship_design()),
                    ShipSkin(false),
                    StationBerth {
                        station: station_id(),
                        purpose: StationBerthType::Rescue { frames_left },
                    },
                ))
                .id();
            world.spawn((
                SectionMarker,
                DockingSectionMarker,
                EntityId("dock".to_string()),
                ChildOf(ship),
            ));
            world.spawn((SectionMarker, EntityId("body".to_string()), ChildOf(ship)));
            (world, hulls, ship)
        }

        /// One frame of berthing in which the game clock runs.
        fn frame(world: &mut World) {
            world
                .resource_mut::<Time<Virtual>>()
                .advance_by(std::time::Duration::from_millis(16));
            berth_at_station(world);
        }

        fn pose(world: &World, body: Entity) -> (Vec3, Quat) {
            (
                world.get::<Position>(body).expect("a posed body").0,
                world.get::<Rotation>(body).expect("a posed body").0,
            )
        }

        fn envelope(world: &World, body: Entity) -> Vec<PlacedSectionCollider> {
            design_envelope(&ship_design(), false, pose(world, body))
        }

        /// The docked hulls the ship's berth crushes into.
        fn crushed(world: &World, ship: Entity, hulls: &[Entity]) -> Vec<Entity> {
            let own = envelope(world, ship);
            hulls
                .iter()
                .copied()
                .filter(|&hull| {
                    let other = envelope(world, hull);
                    own.iter()
                        .any(|&a| other.iter().any(|&b| section_colliders_overlap(a, b)))
                })
                .collect()
        }

        fn ended(world: &World) -> Vec<RescueEndType> {
            let messages = world.resource::<Messages<RescueCallEnded>>();
            let mut cursor = messages.get_cursor();
            cursor
                .read(messages)
                .map(|ended| ended.end.clone())
                .collect()
        }

        fn at_port(world: &World, ship: Entity, index: usize) -> bool {
            let (at, turn) = pose(world, ship);
            let (want_at, want_turn) = berth_pose(index);
            at.distance(want_at) < 1e-3 && turn.angle_between(want_turn) < 1e-3
        }

        /// The owner's report: an SOS answered at a station with a ship
        /// docked put the rescued hull inside it. A rescue takes the port the
        /// station keeps for the player, which no AI ship takes, even where
        /// the outward-first order would try a free port beside the docked
        /// hull first.
        #[test]
        fn a_rescue_berth_takes_the_kept_port_clear_of_a_docked_hull() {
            let (mut world, hulls, ship) = rescue_world(&[1], 10);
            frame(&mut world);
            assert_eq!(crushed(&world, ship, &hulls), Vec::<Entity>::new());
            assert!(
                at_port(&world, ship, 4),
                "the rescued ship berths at the kept port, got {:?}",
                pose(&world, ship)
            );
        }

        /// With the kept port taken, a rescue takes the next free port whose
        /// berth meets no docked hull, past a free port a docked neighbour
        /// fills.
        #[test]
        fn a_rescue_berth_skips_a_free_port_a_docked_neighbour_fills() {
            let (mut world, hulls, ship) = rescue_world(&[1, 4], 10);
            frame(&mut world);
            assert_eq!(crushed(&world, ship, &hulls), Vec::<Entity>::new());
            assert!(
                at_port(&world, ship, 3),
                "the rescued ship berths at the clear far port, got {:?}",
                pose(&world, ship)
            );
        }

        /// With no free port clear of the docked hulls, the rescued ship
        /// waits where it stands off the station, its berth counting down,
        /// and gives up undocked there when the count runs out.
        #[test]
        fn a_rescue_berth_with_no_clear_port_waits_off_the_station_then_gives_up() {
            let (mut world, hulls, ship) = rescue_world(&[1, 3, 4], 2);
            frame(&mut world);
            assert_eq!(
                pose(&world, ship).0,
                SPAWN,
                "the ship waits off the station"
            );
            assert_eq!(crushed(&world, ship, &hulls), Vec::<Entity>::new());
            assert_eq!(
                world.get::<StationBerth>(ship).map(|berth| berth.purpose),
                Some(StationBerthType::Rescue { frames_left: 1 }),
                "the berth waits and counts the frame"
            );
            assert_eq!(ended(&world), Vec::new(), "the call has not ended");
            frame(&mut world);
            frame(&mut world);
            assert_eq!(pose(&world, ship).0, SPAWN);
            assert!(world.get::<StationBerth>(ship).is_none());
            assert_eq!(ended(&world), vec![RescueEndType::NoBerth]);
        }
    }
}
