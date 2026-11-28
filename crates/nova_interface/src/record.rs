//! The interface's part of the world save: [`record_interface`] writes the
//! open tab, the Map's view, layer, picks and camera, and the Jobs pane's
//! pick and asks to the [`InterfaceRecord`] the save reads, and
//! [`apply_resumed_interface`] puts a Load's [`ResumedInterface`] back.
//!
//! Native only, as the world save is.

use bevy::prelude::*;
use nova_gameplay::prelude::InterfaceFeatures;
use nova_world_base::prelude::{
    InterfaceRecord, ResumedInterface, SavedInterfaceState, SavedJobsPane, SavedJobsPickType,
    SavedMapMarkType, SavedMapOrbit, SavedMapPane, SavedPaneType,
};

use crate::{
    jobs::{JobsPickType, JobsRuntime},
    map::{MapCameraMarker, MapChartMarkType, MapOrbit, MapRuntime},
    pane::InterfacePaneType,
};

impl From<InterfacePaneType> for SavedPaneType {
    fn from(pane: InterfacePaneType) -> Self {
        match pane {
            InterfacePaneType::Map => Self::Map,
            InterfacePaneType::Ship => Self::Ship,
            InterfacePaneType::Inventory => Self::Inventory,
            InterfacePaneType::Jobs => Self::Jobs,
            InterfacePaneType::Ships => Self::Ships,
            InterfacePaneType::Stations => Self::Stations,
            InterfacePaneType::Production => Self::Production,
            InterfacePaneType::Factions => Self::Factions,
        }
    }
}

impl From<SavedPaneType> for InterfacePaneType {
    fn from(pane: SavedPaneType) -> Self {
        match pane {
            SavedPaneType::Map => Self::Map,
            SavedPaneType::Ship => Self::Ship,
            SavedPaneType::Inventory => Self::Inventory,
            SavedPaneType::Jobs => Self::Jobs,
            SavedPaneType::Ships => Self::Ships,
            SavedPaneType::Stations => Self::Stations,
            SavedPaneType::Production => Self::Production,
            SavedPaneType::Factions => Self::Factions,
        }
    }
}

impl From<&JobsPickType> for SavedJobsPickType {
    fn from(pick: &JobsPickType) -> Self {
        match pick {
            JobsPickType::Job(id) => Self::Job(id.clone()),
            JobsPickType::Goal(step) => Self::Goal(*step),
        }
    }
}

impl From<SavedJobsPickType> for JobsPickType {
    fn from(pick: SavedJobsPickType) -> Self {
        match pick {
            SavedJobsPickType::Job(id) => Self::Job(id),
            SavedJobsPickType::Goal(step) => Self::Goal(step),
        }
    }
}

impl From<&MapChartMarkType> for SavedMapMarkType {
    fn from(mark: &MapChartMarkType) -> Self {
        match mark {
            MapChartMarkType::Cell(cell) => Self::Cell(*cell),
            MapChartMarkType::Station(id) => Self::Station(id.clone()),
            MapChartMarkType::Jobs(cell) => Self::Jobs(*cell),
        }
    }
}

impl From<SavedMapMarkType> for MapChartMarkType {
    fn from(mark: SavedMapMarkType) -> Self {
        match mark {
            SavedMapMarkType::Cell(cell) => Self::Cell(cell),
            SavedMapMarkType::Station(id) => Self::Station(id),
            SavedMapMarkType::Jobs(cell) => Self::Jobs(cell),
        }
    }
}

impl From<&MapOrbit> for SavedMapOrbit {
    fn from(orbit: &MapOrbit) -> Self {
        Self {
            theta: orbit.theta,
            phi: orbit.phi,
            radius: orbit.radius,
            center: orbit.center,
        }
    }
}

impl From<SavedMapOrbit> for MapOrbit {
    fn from(orbit: SavedMapOrbit) -> Self {
        Self {
            theta: orbit.theta,
            phi: orbit.phi,
            radius: orbit.radius,
            center: orbit.center,
        }
    }
}

/// Write the interface's state to the record the save reads, only on a
/// difference. The orbit is the standing Map camera's, or the one a Load
/// left for the next Map camera.
pub(crate) fn record_interface(
    pane: Res<InterfacePaneType>,
    map: Res<MapRuntime>,
    jobs: Res<JobsRuntime>,
    q_orbit: Query<&MapOrbit, With<MapCameraMarker>>,
    mut record: ResMut<InterfaceRecord>,
) {
    let orbit = q_orbit
        .single()
        .ok()
        .or(map.resumed_orbit.as_ref())
        .map(SavedMapOrbit::from);
    record.set_if_neq(InterfaceRecord(SavedInterfaceState {
        pane: (*pane).into(),
        map: SavedMapPane {
            picked: map.selected,
            chart: map.chart,
            chart_layer: map.chart_layer,
            chart_selected: map.chart_selected.as_ref().map(SavedMapMarkType::from),
            chart_job: map.chart_job.clone(),
            orbit,
        },
        jobs: SavedJobsPane {
            picked: jobs.picked.as_ref().map(SavedJobsPickType::from),
            confirm_drop: jobs.confirm_drop.clone(),
            confirm_refresh: jobs.confirm_refresh.clone(),
        },
    }));
}

/// Put a Load's interface back: the tab, the Map's view, layer, picks and
/// camera, and the Jobs pane's pick and asks. The Map's view is already
/// centred on its pick, as it was when the save was taken. A Load opens no
/// Map camera, so its orbit waits for the next one
/// ([`MapRuntime::resumed_orbit`]).
///
/// # Panics
///
/// When the run's [`InterfaceFeatures`] hide the saved tab. Only the open
/// world saves, and it shows every feature, so this is a broken load path,
/// not a bad save.
pub(crate) fn apply_resumed_interface(
    mut commands: Commands,
    resumed: Res<ResumedInterface>,
    mut pane: ResMut<InterfacePaneType>,
    mut map: ResMut<MapRuntime>,
    mut jobs: ResMut<JobsRuntime>,
    features: Option<Res<InterfaceFeatures>>,
) {
    let SavedInterfaceState {
        pane: saved_pane,
        map: saved_map,
        jobs: saved_jobs,
    } = resumed.0.clone();
    commands.remove_resource::<ResumedInterface>();
    let saved_pane = InterfacePaneType::from(saved_pane);
    assert!(
        InterfaceFeatures::shown(features.as_deref(), saved_pane.feature()),
        "a Load resumes on the {saved_pane:?} tab, which this run's interface features \
         {features:?} hide: only the open world saves, and it shows every feature",
        features = features.as_deref(),
    );
    *pane = saved_pane;
    map.selected = saved_map.picked;
    map.focused_on = saved_map.picked;
    map.chart = saved_map.chart;
    map.chart_layer = saved_map.chart_layer;
    map.chart_selected = saved_map.chart_selected.map(MapChartMarkType::from);
    map.chart_job = saved_map.chart_job;
    map.resumed_orbit = saved_map.orbit.map(MapOrbit::from);
    jobs.picked = saved_jobs.picked.map(JobsPickType::from);
    jobs.confirm_drop = saved_jobs.confirm_drop;
    jobs.confirm_refresh = saved_jobs.confirm_refresh;
}
