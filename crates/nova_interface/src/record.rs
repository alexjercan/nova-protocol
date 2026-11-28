//! The interface's part of the world save: [`record_interface`] writes the
//! open tab and what every pane keeps while the interface is closed to the
//! [`InterfaceRecord`] the save reads, and [`apply_resumed_interface`] puts a
//! Load's [`ResumedInterface`] back.
//!
//! Native only, as the world save is.

use bevy::prelude::*;
use nova_gameplay::{prelude::InterfaceFeatures, PauseStates};
use nova_ui::prelude::TableSort;
use nova_world_base::prelude::{
    InterfaceRecord, ResumedInterface, SavedCraftPane, SavedFactionsPane, SavedInterfaceState,
    SavedInventoryActionType, SavedInventoryDraft, SavedInventoryPane, SavedInventorySideType,
    SavedInventoryStoreType, SavedJobsPane, SavedJobsPickType, SavedMapMarkType, SavedMapOrbit,
    SavedMapPane, SavedPaneType, SavedProductionPane, SavedShipJobFilterType, SavedShipKeyType,
    SavedShipPane, SavedShipsPane, SavedSlotKey, SavedSlotStateType, SavedStationPickType,
    SavedStationsPane, SavedTableSort,
};

use crate::{
    craft::CraftRuntime,
    factions::{FactionsFilter, FactionsRuntime},
    inventory::{
        InventoryActionType, InventoryDraft, InventoryRuntime, InventorySideType,
        InventoryStoreType,
    },
    jobs::{JobsPickType, JobsRuntime},
    map::{MapCameraMarker, MapChartMarkType, MapOrbit, MapRuntime},
    pane::{interface_shown, InterfacePaneType},
    production::{ProductionFilter, ProductionRuntime, SlotKey, SlotStateType},
    ship::{ShipRuntime, RESCUE_NO_STATION},
    ships::{ShipFilter, ShipJobFilterType, ShipKeyType, ShipsRuntime},
    stations::{StationPickType, StationsRuntime},
    terminal::NovaOsCloseTransition,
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

/// The saved form of a table sort.
fn saved_sort(sort: Option<TableSort>) -> Option<SavedTableSort> {
    sort.map(|sort| SavedTableSort {
        column: sort.column,
        descending: sort.descending,
    })
}

/// A saved table sort, live.
fn live_sort(sort: Option<SavedTableSort>) -> Option<TableSort> {
    sort.map(|sort| TableSort {
        column: sort.column,
        descending: sort.descending,
    })
}

impl From<&InventorySideType> for SavedInventorySideType<Entity> {
    fn from(side: &InventorySideType) -> Self {
        match side {
            InventorySideType::Own => Self::Own,
            InventorySideType::Partner => Self::Partner,
            InventorySideType::Storage => Self::Storage,
            InventorySideType::Hold(ship) => Self::Hold(*ship),
            InventorySideType::Station(id) => Self::Station(id.clone()),
        }
    }
}

impl From<SavedInventorySideType<Entity>> for InventorySideType {
    fn from(side: SavedInventorySideType<Entity>) -> Self {
        match side {
            SavedInventorySideType::Own => Self::Own,
            SavedInventorySideType::Partner => Self::Partner,
            SavedInventorySideType::Storage => Self::Storage,
            SavedInventorySideType::Hold(ship) => Self::Hold(ship),
            SavedInventorySideType::Station(id) => Self::Station(id),
        }
    }
}

impl From<InventoryStoreType> for SavedInventoryStoreType<Entity> {
    fn from(store: InventoryStoreType) -> Self {
        match store {
            InventoryStoreType::Station => Self::Station,
            InventoryStoreType::Ship(ship) => Self::Ship(ship),
        }
    }
}

impl From<SavedInventoryStoreType<Entity>> for InventoryStoreType {
    fn from(store: SavedInventoryStoreType<Entity>) -> Self {
        match store {
            SavedInventoryStoreType::Station => Self::Station,
            SavedInventoryStoreType::Ship(ship) => Self::Ship(ship),
        }
    }
}

impl From<&InventoryDraft> for SavedInventoryDraft<Entity> {
    fn from(draft: &InventoryDraft) -> Self {
        Self {
            action: match draft.action {
                InventoryActionType::Take => SavedInventoryActionType::Take,
                InventoryActionType::Give => SavedInventoryActionType::Give,
                InventoryActionType::Buy => SavedInventoryActionType::Buy,
                InventoryActionType::Sell => SavedInventoryActionType::Sell,
                InventoryActionType::Jettison => SavedInventoryActionType::Jettison,
                InventoryActionType::Store(store) => SavedInventoryActionType::Store(store.into()),
                InventoryActionType::Withdraw(store) => {
                    SavedInventoryActionType::Withdraw(store.into())
                }
            },
            item: draft.item.clone(),
            quantity: draft.quantity,
        }
    }
}

impl From<SavedInventoryDraft<Entity>> for InventoryDraft {
    fn from(draft: SavedInventoryDraft<Entity>) -> Self {
        Self {
            action: match draft.action {
                SavedInventoryActionType::Take => InventoryActionType::Take,
                SavedInventoryActionType::Give => InventoryActionType::Give,
                SavedInventoryActionType::Buy => InventoryActionType::Buy,
                SavedInventoryActionType::Sell => InventoryActionType::Sell,
                SavedInventoryActionType::Jettison => InventoryActionType::Jettison,
                SavedInventoryActionType::Store(store) => InventoryActionType::Store(store.into()),
                SavedInventoryActionType::Withdraw(store) => {
                    InventoryActionType::Withdraw(store.into())
                }
            },
            item: draft.item,
            quantity: draft.quantity,
        }
    }
}

impl From<&ShipKeyType> for SavedShipKeyType<Entity> {
    fn from(key: &ShipKeyType) -> Self {
        match key {
            ShipKeyType::Ship(ship) => Self::Ship(*ship),
            ShipKeyType::Body(id) => Self::Body(id.clone()),
            ShipKeyType::Parked { station, name } => Self::Parked {
                station: station.clone(),
                name: name.clone(),
            },
        }
    }
}

impl From<SavedShipKeyType<Entity>> for ShipKeyType {
    fn from(key: SavedShipKeyType<Entity>) -> Self {
        match key {
            SavedShipKeyType::Ship(ship) => Self::Ship(ship),
            SavedShipKeyType::Body(id) => Self::Body(id),
            SavedShipKeyType::Parked { station, name } => Self::Parked { station, name },
        }
    }
}

impl From<ShipJobFilterType> for SavedShipJobFilterType {
    fn from(job: ShipJobFilterType) -> Self {
        match job {
            ShipJobFilterType::All => Self::All,
            ShipJobFilterType::Mine => Self::Mine,
            ShipJobFilterType::Trade => Self::Trade,
            ShipJobFilterType::Patrol => Self::Patrol,
            ShipJobFilterType::Idle => Self::Idle,
            ShipJobFilterType::Fleet => Self::Fleet,
            ShipJobFilterType::ForHire => Self::ForHire,
        }
    }
}

impl From<SavedShipJobFilterType> for ShipJobFilterType {
    fn from(job: SavedShipJobFilterType) -> Self {
        match job {
            SavedShipJobFilterType::All => Self::All,
            SavedShipJobFilterType::Mine => Self::Mine,
            SavedShipJobFilterType::Trade => Self::Trade,
            SavedShipJobFilterType::Patrol => Self::Patrol,
            SavedShipJobFilterType::Idle => Self::Idle,
            SavedShipJobFilterType::Fleet => Self::Fleet,
            SavedShipJobFilterType::ForHire => Self::ForHire,
        }
    }
}

impl From<&StationPickType> for SavedStationPickType {
    fn from(pick: &StationPickType) -> Self {
        match pick {
            StationPickType::Docked => Self::Docked,
            StationPickType::Owned(id) => Self::Owned(id.clone()),
        }
    }
}

impl From<SavedStationPickType> for StationPickType {
    fn from(pick: SavedStationPickType) -> Self {
        match pick {
            SavedStationPickType::Docked => Self::Docked,
            SavedStationPickType::Owned(id) => Self::Owned(id),
        }
    }
}

impl From<SlotStateType> for SavedSlotStateType {
    fn from(state: SlotStateType) -> Self {
        match state {
            SlotStateType::Running => Self::Running,
            SlotStateType::Blocked => Self::Blocked,
            SlotStateType::Idle => Self::Idle,
        }
    }
}

impl From<SavedSlotStateType> for SlotStateType {
    fn from(state: SavedSlotStateType) -> Self {
        match state {
            SavedSlotStateType::Running => Self::Running,
            SavedSlotStateType::Blocked => Self::Blocked,
            SavedSlotStateType::Idle => Self::Idle,
        }
    }
}

/// The panes whose state outlives a close, read.
type PaneReads<'w> = (
    Res<'w, ShipRuntime>,
    Res<'w, InventoryRuntime>,
    Res<'w, CraftRuntime>,
    Res<'w, ShipsRuntime>,
    Res<'w, StationsRuntime>,
    Res<'w, ProductionRuntime>,
    Res<'w, FactionsRuntime>,
);

/// The panes whose state outlives a close, to put back.
type PaneWrites<'w> = (
    ResMut<'w, ShipRuntime>,
    ResMut<'w, InventoryRuntime>,
    ResMut<'w, CraftRuntime>,
    ResMut<'w, ShipsRuntime>,
    ResMut<'w, StationsRuntime>,
    ResMut<'w, ProductionRuntime>,
    ResMut<'w, FactionsRuntime>,
);

/// Write the interface's state to the record the save reads, only on a
/// difference. The orbit is the standing Map camera's, or the one a Load
/// left for the next Map camera.
pub(crate) fn record_interface(
    (pause, close, pane): (
        Res<State<PauseStates>>,
        Res<NovaOsCloseTransition>,
        Res<InterfacePaneType>,
    ),
    (map, jobs): (Res<MapRuntime>, Res<JobsRuntime>),
    (ship, inventory, craft, ships, stations, production, factions): PaneReads,
    q_orbit: Query<&MapOrbit, With<MapCameraMarker>>,
    mut record: ResMut<InterfaceRecord>,
) {
    let orbit = q_orbit
        .single()
        .ok()
        .or(map.resumed_orbit.as_ref())
        .map(SavedMapOrbit::from);
    record.set_if_neq(InterfaceRecord {
        shown: interface_shown(&pause, &close),
        state: SavedInterfaceState {
            pane: (*pane).into(),
            map: SavedMapPane {
                picked: map.selected,
                chart: map.chart,
                chart_layer: map.chart_layer,
                chart_selected: map.chart_selected.as_ref().map(SavedMapMarkType::from),
                chart_job: map.chart_job.clone(),
                orbit,
            },
            ship: SavedShipPane {
                catalogue_filter: ship.catalogue.filter,
                catalogue_sort: saved_sort(ship.catalogue.sort),
                rescue_refused: ship.rescue_refused.is_some(),
            },
            inventory: SavedInventoryPane {
                filter: inventory.filter,
                source: inventory.source.as_ref().map(SavedInventorySideType::from),
                selected: inventory
                    .selected
                    .as_ref()
                    .map(|(side, item)| (side.into(), item.clone())),
                draft: inventory.draft.as_ref().map(SavedInventoryDraft::from),
                own_sort: saved_sort(inventory.own_sort),
                partner_sort: saved_sort(inventory.partner_sort),
            },
            craft: SavedCraftPane {
                open: craft.open,
                selected: craft.selected.clone(),
                batches: craft.batches,
                filter: craft.filter,
                sort: saved_sort(craft.sort),
            },
            jobs: SavedJobsPane {
                picked: jobs.picked.as_ref().map(SavedJobsPickType::from),
                confirm_drop: jobs.confirm_drop.clone(),
                confirm_refresh: jobs.confirm_refresh.clone(),
            },
            ships: SavedShipsPane {
                picked: ships.picked.as_ref().map(SavedShipKeyType::from),
                job: ships.filter.job.into(),
                station: ships.filter.station.clone(),
                state: ships.filter.state.clone(),
                sort: saved_sort(ships.sort),
                hire_repeat: ships.hire_repeat,
            },
            stations: SavedStationsPane {
                picked: stations.picked.as_ref().map(SavedStationPickType::from),
                amount: stations.amount,
            },
            production: SavedProductionPane {
                picked: production.picked.as_ref().map(|key| SavedSlotKey {
                    station: key.station.clone(),
                    slot: key.slot,
                }),
                station: production.filter.station.clone(),
                state: production.filter.state.map(SavedSlotStateType::from),
                sort: saved_sort(production.sort),
            },
            factions: SavedFactionsPane {
                picked: factions.picked,
                standing: factions.filter.0,
                sort: saved_sort(factions.sort),
            },
        },
    });
}

/// Put a Load's interface back: the tab and what every pane keeps while the
/// interface is closed. The Map's view is already centred on its pick, as it
/// was when the save was taken. A Load opens no Map camera, so its orbit
/// waits for the next one ([`MapRuntime::resumed_orbit`]).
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
    (mut map, mut jobs): (ResMut<MapRuntime>, ResMut<JobsRuntime>),
    (
        mut ship,
        mut inventory,
        mut craft,
        mut ships,
        mut stations,
        mut production,
        mut factions,
    ): PaneWrites,
    features: Option<Res<InterfaceFeatures>>,
) {
    let SavedInterfaceState {
        pane: saved_pane,
        map: saved_map,
        ship: saved_ship,
        inventory: saved_inventory,
        craft: saved_craft,
        jobs: saved_jobs,
        ships: saved_ships,
        stations: saved_stations,
        production: saved_production,
        factions: saved_factions,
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
    ship.catalogue.filter = saved_ship.catalogue_filter;
    ship.catalogue.sort = live_sort(saved_ship.catalogue_sort);
    ship.rescue_refused = saved_ship.rescue_refused.then_some(RESCUE_NO_STATION);
    inventory.filter = saved_inventory.filter;
    inventory.source = saved_inventory.source.map(InventorySideType::from);
    inventory.selected = saved_inventory
        .selected
        .map(|(side, item)| (side.into(), item));
    inventory.draft = saved_inventory.draft.map(InventoryDraft::from);
    inventory.own_sort = live_sort(saved_inventory.own_sort);
    inventory.partner_sort = live_sort(saved_inventory.partner_sort);
    craft.open = saved_craft.open;
    craft.selected = saved_craft.selected;
    craft.batches = saved_craft.batches;
    craft.filter = saved_craft.filter;
    craft.sort = live_sort(saved_craft.sort);
    jobs.picked = saved_jobs.picked.map(JobsPickType::from);
    jobs.confirm_drop = saved_jobs.confirm_drop;
    jobs.confirm_refresh = saved_jobs.confirm_refresh;
    ships.picked = saved_ships.picked.map(ShipKeyType::from);
    ships.filter = ShipFilter {
        job: saved_ships.job.into(),
        station: saved_ships.station,
        state: saved_ships.state,
    };
    ships.sort = live_sort(saved_ships.sort);
    ships.hire_repeat = saved_ships.hire_repeat;
    stations.picked = saved_stations.picked.map(StationPickType::from);
    stations.amount = saved_stations.amount;
    production.picked = saved_production.picked.map(|key| SlotKey {
        station: key.station,
        slot: key.slot,
    });
    production.filter = ProductionFilter {
        station: saved_production.station,
        state: saved_production.state.map(SlotStateType::from),
    };
    production.sort = live_sort(saved_production.sort);
    factions.picked = saved_factions.picked;
    factions.filter = FactionsFilter(saved_factions.standing);
    factions.sort = live_sort(saved_factions.sort);
}
