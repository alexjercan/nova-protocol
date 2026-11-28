//! The interface the player left, as a save keeps it: the open tab, the
//! Map's view, layer, picks and camera, and the Jobs pane's pick and asks.
//!
//! `nova_interface` owns that state and writes it to [`InterfaceRecord`]
//! whenever it changes; the save reads the record and keeps the Map's Local
//! pick by the body's durable id. A Load checks the record against what the
//! save keeps, resolves the pick against the live window on the release
//! frame and hands the result to `nova_interface` as [`ResumedInterface`].

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    Chart, JobId, Jobs, PlayerSpaceshipMarker, SavedBodyRef, SavedTargetRef,
};
use nova_world::prelude::{SectorCoord, SectorSnapshotError};
use serde::{Deserialize, Serialize};

use super::{
    controls::{resolve_target, saved_target, Faults, LiveRef},
    transients::Resolve,
};

/// The tab the interface shows, and opens on next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedPaneType {
    /// The Map.
    #[default]
    Map,
    /// The player ship.
    Ship,
    /// The holds.
    Inventory,
    /// The jobs.
    Jobs,
    /// The fleet.
    Ships,
    /// The owned and the docked station.
    Stations,
    /// The owned stations' production slots.
    Production,
    /// The met civilizations.
    Factions,
}

/// The row the Jobs pane's detail reads.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedJobsPickType {
    /// An Available or an Assigned row.
    Job(JobId),
    /// A Goal row, by the step's index in the chain.
    Goal(usize),
}

/// The Jobs pane beyond the records: its pick and its waiting asks.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedJobsPane {
    /// The row the detail reads.
    pub picked: Option<SavedJobsPickType>,
    /// The held job whose Drop waits for Confirm or Back.
    pub confirm_drop: Option<JobId>,
    /// The board offer whose Drop waits for Confirm or Back.
    pub confirm_refresh: Option<JobId>,
}

/// A find the Map's Sectors view selects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedMapMarkType {
    /// A cell of the grid.
    Cell(SectorCoord),
    /// A charted station.
    Station(GeneratedBodyId),
    /// The job mark of a cell.
    Jobs(SectorCoord),
}

/// The Map camera's orbit: azimuth and elevation in radians, the distance
/// from the centre and the centre, in engine units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedMapOrbit {
    /// The azimuth.
    pub theta: f32,
    /// The elevation above the plane.
    pub phi: f32,
    /// The distance from the centre.
    pub radius: f32,
    /// The point the camera orbits.
    pub center: Vec3,
}

/// The Map's Local pick as a save keeps it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedMapPickType {
    /// The player's own ship.
    OwnShip,
    /// Another body, by its durable id.
    Body(SavedBodyRef),
}

/// The Map pane's state. `P` is the Local pick: the live entity in
/// [`InterfaceRecord`], a [`SavedMapPickType`] in the save.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedMapPane<P> {
    /// The contact the Local view picks.
    pub picked: Option<P>,
    /// The Sectors view shows instead of the Local view.
    pub chart: bool,
    /// The Sectors view's focused layer, in sector cells.
    pub chart_layer: i32,
    /// The find the Sectors view selects.
    pub chart_selected: Option<SavedMapMarkType>,
    /// The held job whose row the selected job mark lights.
    pub chart_job: Option<JobId>,
    /// The Map camera's orbit, while a Map camera stands or waits to.
    pub orbit: Option<SavedMapOrbit>,
}

/// The interface as the player left it. `P` is the Map's Local pick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedInterfaceState<P> {
    /// The tab the interface shows, and opens on next.
    pub pane: SavedPaneType,
    /// The Map pane.
    pub map: SavedMapPane<P>,
    /// The Jobs pane.
    pub jobs: SavedJobsPane,
}

/// The interface record a save writes.
pub type SavedInterface = SavedInterfaceState<SavedMapPickType>;

/// The live interface record: `nova_interface` writes it whenever its state
/// changes, and the save reads it. Empty outside a game with an interface.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct InterfaceRecord(pub SavedInterfaceState<Entity>);

/// A Load's interface record with its pick resolved to the live entity,
/// inserted on the release frame. `nova_interface` takes it and puts its
/// panes back.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct ResumedInterface(pub SavedInterfaceState<Entity>);

// By hand: a derive would ask `P: Default`, and a pick has no default.
impl<P> Default for SavedMapPane<P> {
    /// The Map as a new game opens it: the Local view, nothing picked.
    fn default() -> Self {
        Self {
            picked: None,
            chart: false,
            chart_layer: 0,
            chart_selected: None,
            chart_job: None,
            orbit: None,
        }
    }
}

impl<P> Default for SavedInterfaceState<P> {
    /// The interface as a new game opens it: the Map, nothing picked.
    fn default() -> Self {
        Self {
            pane: SavedPaneType::default(),
            map: SavedMapPane::default(),
            jobs: SavedJobsPane::default(),
        }
    }
}

impl<P> SavedInterfaceState<P> {
    /// The same record with the pick `pick` in place of this one's.
    fn with_pick<Q>(self, pick: Option<Q>) -> SavedInterfaceState<Q> {
        let Self { pane, map, jobs } = self;
        SavedInterfaceState {
            pane,
            map: SavedMapPane {
                picked: pick,
                chart: map.chart,
                chart_layer: map.chart_layer,
                chart_selected: map.chart_selected,
                chart_job: map.chart_job,
                orbit: map.orbit,
            },
            jobs,
        }
    }
}

/// The live interface record for the save, its pick by durable id.
///
/// # Errors
///
/// A pick that left the window or has no durable id: no Load could find it.
pub(super) fn freeze_interface(
    world: &World,
    player: Entity,
) -> Result<SavedInterface, SectorSnapshotError> {
    let record = world
        .get_resource::<InterfaceRecord>()
        .cloned()
        .unwrap_or_default()
        .0;
    let pick = match record.map.picked {
        None => None,
        Some(entity) if entity == player => Some(SavedMapPickType::OwnShip),
        Some(entity) => match saved_target(world, &Default::default(), "the Map pick", entity)? {
            SavedTargetRef::Body(body) => Some(SavedMapPickType::Body(body)),
            _ => {
                return Err(SectorSnapshotError::NoDurableId {
                    label: "the Map pick".to_string(),
                });
            }
        },
    };
    Ok(record.with_pick(pick))
}

/// The record names only what the save keeps: a picked body the save holds
/// (`body`) or the generator mints, a charted station, a held lit job and a
/// finite orbit.
///
/// # Errors
///
/// The first thing the record names that the save does not keep.
pub(super) fn validate_interface(
    interface: &SavedInterface,
    body: &dyn Fn(&str) -> bool,
    chart: &Chart,
    jobs: &Jobs,
) -> Result<(), String> {
    let map = &interface.map;
    if let Some(SavedMapPickType::Body(SavedBodyRef(id))) = &map.picked {
        if !body(&id.0) && id.0.parse::<GeneratedBodyId>().is_err() {
            return Err(format!("the Map pick '{}' is not saved", id.0));
        }
    }
    if let Some(SavedMapMarkType::Station(id)) = &map.chart_selected {
        if chart.station(id).is_none() {
            return Err(format!("the Map's selected station {id} is not charted"));
        }
    }
    if let Some(job) = &map.chart_job {
        if !jobs.held().iter().any(|held| held.id == *job) {
            return Err(format!("the Map's lit job {job:?} is not held"));
        }
    }
    if let Some(orbit) = &map.orbit {
        let finite = [orbit.theta, orbit.phi, orbit.radius]
            .iter()
            .all(|v| v.is_finite())
            && orbit.center.is_finite();
        if !finite || orbit.radius <= 0.0 {
            return Err(format!("the Map camera's orbit reads {orbit:?}"));
        }
    }
    Ok(())
}

/// The saved record with its pick resolved against the live window: the
/// own ship is the player, another body its live namesake. A body not in
/// the window yet waits; an ambiguous id refuses.
pub(super) fn resolve_interface(
    world: &mut World,
    interface: &SavedInterface,
) -> Result<SavedInterfaceState<Entity>, Resolve> {
    let mut faults = Faults::default();
    let pick = match &interface.map.picked {
        None => None,
        Some(SavedMapPickType::OwnShip) => {
            let players: Vec<Entity> = world
                .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
                .iter(world)
                .collect();
            match players[..] {
                [player] => Some(player),
                _ => {
                    faults.wait("the Map pick's own ship is not spawned yet".to_string());
                    None
                }
            }
        }
        Some(SavedMapPickType::Body(body)) => resolve_target(
            world,
            &mut faults,
            "the Map pick",
            &SavedTargetRef::Body(body.clone()),
        )
        .map(|live| match live {
            LiveRef::Entity(entity) => entity,
            LiveRef::Transient(_) => unreachable!("a body ref resolves to a body"),
        }),
    };
    faults.into_result()?;
    Ok(interface.clone().with_pick(pick))
}
