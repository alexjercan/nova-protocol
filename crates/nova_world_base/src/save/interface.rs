//! The interface the player left, as a save keeps it: the open tab and the
//! state every pane keeps while the interface is closed. That is the Map's
//! view, layer, picks and camera, the Jobs pane's pick and asks, the Ship
//! pane's Catalogue filter and sort and its SOS refusal, the Inventory and
//! Craft views' filters, sorts, picks and drafts, and the picks, filters and
//! sorts of Ships, Stations, Production and Factions.
//!
//! `nova_interface` owns that state and writes it to [`InterfaceRecord`]
//! whenever it changes; the save reads the record and keeps each picked body
//! by its durable id. A save waits while the interface is on screen: every
//! way out closes it first, and what a close clears is not saved. A Load
//! checks the record against what the save keeps, resolves the bodies
//! against the live window on the release frame and hands the result to
//! `nova_interface` as [`ResumedInterface`].

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    Chart, CivilizationId, CivilizationStances, GameItems, GameRecipes, ItemCategoryType,
    ItemDesignId, JobId, Jobs, PlayerSpaceshipMarker, RecipeDesignId, SavedBodyRef, SavedTargetRef,
    StanceType, UnsettledBody,
};
use nova_ship::prelude::GalleryCategory;
use nova_world::prelude::{CurrentSector, SectorCoord, SectorSnapshotError};
use serde::{Deserialize, Serialize};

use super::{
    controls::{resolve_target, saved_target, Faults, LiveRef},
    transients::Resolve,
};
use crate::station_ledger::StationLedgers;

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

/// The column a table is sorted by, and which way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedTableSort {
    /// The column index.
    pub column: usize,
    /// Largest first.
    pub descending: bool,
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

/// A body a pane picks, as a save keeps it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedBodyPickType {
    /// The player's own ship.
    OwnShip,
    /// Another body, by its durable id.
    Body(SavedBodyRef),
}

/// The Map pane's state. `P` is a picked body: the live entity in
/// [`InterfaceRecord`], a [`SavedBodyPickType`] in the save.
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

/// The Ship pane beyond the ship: the Catalogue view's filter and sort, and
/// the tag a refused SOS call leaves on Call SOS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShipPane {
    /// The Catalogue view's type filter.
    pub catalogue_filter: GalleryCategory,
    /// The Catalogue view's parts table sort.
    pub catalogue_sort: Option<SavedTableSort>,
    /// The last SOS call found no station; Call SOS reads `NO STATION`
    /// while the offer shows.
    pub rescue_refused: bool,
}

/// Which Inventory table a row belongs to, and for the partner table which
/// source. `P` is a picked body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedInventorySideType<P> {
    /// The player ship.
    Own,
    /// The hold of the ship or station the player ship is docked with.
    Partner,
    /// The storage of the living station the player ship is docked with.
    Storage,
    /// The hold of one of the player's own ships docked beside the player.
    Hold(P),
    /// A station the player owns and is not docked at.
    Station(GeneratedBodyId),
}

/// Where a Store puts items and a Withdraw takes them from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedInventoryStoreType<P> {
    /// The docked station's storage.
    Station,
    /// The hold of one of the player's own ships.
    Ship(P),
}

/// What an Inventory draft does with its items.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedInventoryActionType<P> {
    /// From the docked partner to the player ship.
    Take,
    /// From the player ship to the docked partner.
    Give,
    /// From the trading partner to the player ship, at its ask.
    Buy,
    /// From the player ship to the trading partner, at its bid.
    Sell,
    /// From the player ship out of its cargo intake.
    Jettison,
    /// From the player ship into a storage or an own ship's hold.
    Store(SavedInventoryStoreType<P>),
    /// From a storage or an own ship's hold to the player ship.
    Withdraw(SavedInventoryStoreType<P>),
}

/// The Inventory move waiting for its amount to be confirmed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedInventoryDraft<P> {
    /// What the move does.
    pub action: SavedInventoryActionType<P>,
    /// The item to move.
    pub item: ItemDesignId,
    /// The amount the amount row sets.
    pub quantity: u32,
}

/// The Inventory pane's Items view: the category filter, the partner source,
/// the picked row, the open draft and the two tables' sorts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedInventoryPane<P> {
    /// The one category the rows show; `None` shows every category.
    pub filter: Option<ItemCategoryType>,
    /// The partner table's source; `None` takes the first.
    pub source: Option<SavedInventorySideType<P>>,
    /// The row the detail panel shows.
    pub selected: Option<(SavedInventorySideType<P>, ItemDesignId)>,
    /// The move the picked row offers, with its amount.
    pub draft: Option<SavedInventoryDraft<P>>,
    /// The sort of Your ship's table.
    pub own_sort: Option<SavedTableSort>,
    /// The sort of the partner table.
    pub partner_sort: Option<SavedTableSort>,
}

/// The Inventory pane's Craft view.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedCraftPane {
    /// The Craft view shows in place of the Items view.
    pub open: bool,
    /// The picked recipe; the first shown row while none is.
    pub selected: Option<RecipeDesignId>,
    /// The batch count the amount row shows.
    pub batches: u32,
    /// The category the rows show; `None` shows every one.
    pub filter: Option<ItemCategoryType>,
    /// The Recipes table's sort.
    pub sort: Option<SavedTableSort>,
}

/// What a Ships row stands for. `P` is a picked body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedShipKeyType<P> {
    /// A live ship.
    Ship(P),
    /// A station worker frozen with its sector, by its generated id.
    Body(GeneratedBodyId),
    /// An owned hull parked at a frozen station.
    Parked {
        /// The station's name.
        station: String,
        /// The hull's name.
        name: String,
    },
}

/// The Job filter of the Ships table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedShipJobFilterType {
    /// Every ship.
    #[default]
    All,
    /// Station ships on a Mine run.
    Mine,
    /// Station ships on a Trade run.
    Trade,
    /// Station ships on a Patrol run.
    Patrol,
    /// Station ships on no run.
    Idle,
    /// The player's fleet and parked hulls.
    Fleet,
    /// The docked station's ships for hire.
    ForHire,
}

/// The Ships pane: its pick, filters, sort and the Repeat box of an
/// offer's Hire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShipsPane<P> {
    /// The picked row; `None` picks the first.
    pub picked: Option<SavedShipKeyType<P>>,
    /// The Job filter.
    pub job: SavedShipJobFilterType,
    /// The Station filter: only this owned station's ships.
    pub station: Option<GeneratedBodyId>,
    /// The State filter: only rows in this state word.
    pub state: Option<String>,
    /// The table's sort.
    pub sort: Option<SavedTableSort>,
    /// The Repeat box of the picked offer's Hire.
    pub hire_repeat: bool,
}

/// What a Stations row stands for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedStationPickType {
    /// The station the player ship is docked at, not owned.
    Docked,
    /// A station the player owns.
    Owned(GeneratedBodyId),
}

/// The Stations pane: its pick and the Credits amount.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedStationsPane {
    /// The picked row; `None` picks the first.
    pub picked: Option<SavedStationPickType>,
    /// The Credits amount.
    pub amount: u32,
}

/// What a production slot does now, as the State filter names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedSlotStateType {
    /// It runs a recipe the hold covers.
    Running,
    /// It runs a recipe the hold does not cover.
    Blocked,
    /// It runs nothing.
    Idle,
}

/// One production slot: its owned station and its place there, from 0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedSlotKey {
    /// The owned station.
    pub station: GeneratedBodyId,
    /// The slot, from 0.
    pub slot: usize,
}

/// The Production pane: its pick, filters and sort.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedProductionPane {
    /// The picked row; `None` picks the first.
    pub picked: Option<SavedSlotKey>,
    /// The Station filter: only this owned station's slots.
    pub station: Option<GeneratedBodyId>,
    /// The State filter.
    pub state: Option<SavedSlotStateType>,
    /// The table's sort.
    pub sort: Option<SavedTableSort>,
}

/// The Factions pane: its pick, Standing filter and sort.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedFactionsPane {
    /// The picked civilization; `None` picks the first row.
    pub picked: Option<CivilizationId>,
    /// The Standing filter: only this stance.
    pub standing: Option<StanceType>,
    /// The table's sort.
    pub sort: Option<SavedTableSort>,
}

/// The interface as the player left it. `P` is a picked body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedInterfaceState<P> {
    /// The tab the interface shows, and opens on next.
    pub pane: SavedPaneType,
    /// The Map pane.
    pub map: SavedMapPane<P>,
    /// The Ship pane.
    pub ship: SavedShipPane,
    /// The Inventory pane's Items view.
    pub inventory: SavedInventoryPane<P>,
    /// The Inventory pane's Craft view.
    pub craft: SavedCraftPane,
    /// The Jobs pane.
    pub jobs: SavedJobsPane,
    /// The Ships pane.
    pub ships: SavedShipsPane<P>,
    /// The Stations pane.
    pub stations: SavedStationsPane,
    /// The Production pane.
    pub production: SavedProductionPane,
    /// The Factions pane.
    pub factions: SavedFactionsPane,
}

/// The interface record a save writes.
pub type SavedInterface = SavedInterfaceState<SavedBodyPickType>;

/// The live interface record: `nova_interface` writes it whenever its state
/// changes, and the save reads it. Empty outside a game with an interface.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct InterfaceRecord {
    /// The interface is on screen. A save waits for it to close: the way
    /// out closes it, and the close clears what the panes do not keep.
    pub shown: bool,
    /// The panes' state.
    pub state: SavedInterfaceState<Entity>,
}

/// A Load's interface record with its bodies resolved to the live entities,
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

impl<P> Default for SavedInventoryPane<P> {
    /// Every category, the first source, nothing picked, no sort.
    fn default() -> Self {
        Self {
            filter: None,
            source: None,
            selected: None,
            draft: None,
            own_sort: None,
            partner_sort: None,
        }
    }
}

impl<P> Default for SavedShipsPane<P> {
    /// Every row, nothing picked, no sort.
    fn default() -> Self {
        Self {
            picked: None,
            job: SavedShipJobFilterType::All,
            station: None,
            state: None,
            sort: None,
            hire_repeat: false,
        }
    }
}

impl<P> Default for SavedInterfaceState<P> {
    /// The record of a game with no interface: the Map, nothing picked, no
    /// filter and no sort.
    fn default() -> Self {
        Self {
            pane: SavedPaneType::default(),
            map: SavedMapPane::default(),
            ship: SavedShipPane::default(),
            inventory: SavedInventoryPane::default(),
            craft: SavedCraftPane::default(),
            jobs: SavedJobsPane::default(),
            ships: SavedShipsPane::default(),
            stations: SavedStationsPane::default(),
            production: SavedProductionPane::default(),
            factions: SavedFactionsPane::default(),
        }
    }
}

impl<P> SavedInventorySideType<P> {
    fn map_body<Q, E>(
        self,
        f: &mut impl FnMut(&str, P) -> Result<Option<Q>, E>,
    ) -> Result<Option<SavedInventorySideType<Q>>, E> {
        Ok(Some(match self {
            Self::Own => SavedInventorySideType::Own,
            Self::Partner => SavedInventorySideType::Partner,
            Self::Storage => SavedInventorySideType::Storage,
            Self::Station(id) => SavedInventorySideType::Station(id),
            Self::Hold(body) => match f("the Inventory hold", body)? {
                Some(body) => SavedInventorySideType::Hold(body),
                None => return Ok(None),
            },
        }))
    }

    fn station(&self) -> Option<&GeneratedBodyId> {
        match self {
            Self::Station(id) => Some(id),
            Self::Own | Self::Partner | Self::Storage | Self::Hold(_) => None,
        }
    }
}

impl<P> SavedInventoryStoreType<P> {
    fn map_body<Q, E>(
        self,
        f: &mut impl FnMut(&str, P) -> Result<Option<Q>, E>,
    ) -> Result<Option<SavedInventoryStoreType<Q>>, E> {
        Ok(Some(match self {
            Self::Station => SavedInventoryStoreType::Station,
            Self::Ship(body) => match f("the Inventory draft's hold", body)? {
                Some(body) => SavedInventoryStoreType::Ship(body),
                None => return Ok(None),
            },
        }))
    }
}

impl<P> SavedInventoryDraft<P> {
    fn map_body<Q, E>(
        self,
        f: &mut impl FnMut(&str, P) -> Result<Option<Q>, E>,
    ) -> Result<Option<SavedInventoryDraft<Q>>, E> {
        use SavedInventoryActionType as Action;
        let action = match self.action {
            Action::Take => Action::Take,
            Action::Give => Action::Give,
            Action::Buy => Action::Buy,
            Action::Sell => Action::Sell,
            Action::Jettison => Action::Jettison,
            Action::Store(store) => match store.map_body(f)? {
                Some(store) => Action::Store(store),
                None => return Ok(None),
            },
            Action::Withdraw(store) => match store.map_body(f)? {
                Some(store) => Action::Withdraw(store),
                None => return Ok(None),
            },
        };
        Ok(Some(SavedInventoryDraft {
            action,
            item: self.item,
            quantity: self.quantity,
        }))
    }
}

impl<P> SavedInterfaceState<P> {
    /// The same record with every picked body `f` turns into `Some`. A body
    /// `f` turns into `None` takes the pick, source or draft that holds it
    /// with it, as a pane drops one that names a body no row shows.
    fn map_bodies<Q, E>(
        self,
        mut f: impl FnMut(&str, P) -> Result<Option<Q>, E>,
    ) -> Result<SavedInterfaceState<Q>, E> {
        let Self {
            pane,
            map,
            ship,
            inventory,
            craft,
            jobs,
            ships,
            stations,
            production,
            factions,
        } = self;
        let map_picked = match map.picked {
            Some(body) => f("the Map pick", body)?,
            None => None,
        };
        let source = match inventory.source {
            Some(side) => side.map_body(&mut f)?,
            None => None,
        };
        let selected = match inventory.selected {
            Some((side, item)) => side.map_body(&mut f)?.map(|side| (side, item)),
            None => None,
        };
        let draft = match inventory.draft {
            Some(draft) => draft.map_body(&mut f)?,
            None => None,
        };
        let ships_picked = match ships.picked {
            Some(SavedShipKeyType::Ship(body)) => {
                f("the Ships pick", body)?.map(SavedShipKeyType::Ship)
            }
            Some(SavedShipKeyType::Body(id)) => Some(SavedShipKeyType::Body(id)),
            Some(SavedShipKeyType::Parked { station, name }) => {
                Some(SavedShipKeyType::Parked { station, name })
            }
            None => None,
        };
        Ok(SavedInterfaceState {
            pane,
            map: SavedMapPane {
                picked: map_picked,
                chart: map.chart,
                chart_layer: map.chart_layer,
                chart_selected: map.chart_selected,
                chart_job: map.chart_job,
                orbit: map.orbit,
            },
            ship,
            inventory: SavedInventoryPane {
                filter: inventory.filter,
                source,
                selected,
                draft,
                own_sort: inventory.own_sort,
                partner_sort: inventory.partner_sort,
            },
            craft,
            jobs,
            ships: SavedShipsPane {
                picked: ships_picked,
                job: ships.job,
                station: ships.station,
                state: ships.state,
                sort: ships.sort,
                hire_repeat: ships.hire_repeat,
            },
            stations,
            production,
            factions,
        })
    }

    /// Drop every owned-station reference `owned` does not hold, every slot
    /// past its station's slots, and a civilization pick `met` does not
    /// hold: the panes show such a pick, source or filter as none.
    fn drop_unowned(
        &mut self,
        owned: &dyn Fn(&GeneratedBodyId) -> Option<usize>,
        met: &dyn Fn(&CivilizationId) -> bool,
    ) {
        let is_owned = |id: &GeneratedBodyId| owned(id).is_some();
        let inventory = &mut self.inventory;
        if inventory
            .source
            .as_ref()
            .and_then(SavedInventorySideType::station)
            .is_some_and(|id| !is_owned(id))
        {
            inventory.source = None;
        }
        if inventory
            .selected
            .as_ref()
            .and_then(|(side, _)| side.station())
            .is_some_and(|id| !is_owned(id))
        {
            inventory.selected = None;
        }
        if self.ships.station.as_ref().is_some_and(|id| !is_owned(id)) {
            self.ships.station = None;
        }
        if let Some(SavedStationPickType::Owned(id)) = &self.stations.picked {
            if !is_owned(id) {
                self.stations.picked = None;
            }
        }
        let production = &mut self.production;
        if production
            .picked
            .as_ref()
            .is_some_and(|key| owned(&key.station).is_none_or(|slots| key.slot >= slots))
        {
            production.picked = None;
        }
        if production.station.as_ref().is_some_and(|id| !is_owned(id)) {
            production.station = None;
        }
        if self.factions.picked.as_ref().is_some_and(|civ| !met(civ)) {
            self.factions.picked = None;
        }
    }
}

/// The live interface record for the save, each picked body by its durable
/// id. A picked body that is gone, an owned station the player lost and a
/// civilization not met are dropped: the panes show them as no pick.
///
/// # Errors
///
/// The interface is on screen, a picked body leaves the window, or one has
/// no durable id: no Load could find it.
pub(super) fn freeze_interface(
    world: &World,
    player: Entity,
) -> Result<SavedInterface, SectorSnapshotError> {
    let record = world
        .get_resource::<InterfaceRecord>()
        .cloned()
        .unwrap_or_default();
    if record.shown {
        return Err(SectorSnapshotError::Unsettled {
            label: "the interface".to_string(),
            coord: world.resource::<CurrentSector>().0,
            reason: UnsettledBody {
                reason: "it is on screen",
            },
        });
    }
    let mut interface = record.state.map_bodies(|what, entity| {
        if entity == player {
            return Ok(Some(SavedBodyPickType::OwnShip));
        }
        if world.get_entity(entity).is_err() {
            return Ok(None);
        }
        match saved_target(world, &Default::default(), what, entity)? {
            SavedTargetRef::Body(body) => Ok(Some(SavedBodyPickType::Body(body))),
            _ => Err(SectorSnapshotError::NoDurableId {
                label: what.to_string(),
            }),
        }
    })?;
    let ledgers = world.get_resource::<StationLedgers>();
    let stances = world.get_resource::<CivilizationStances>();
    interface.drop_unowned(
        &|id| {
            ledgers
                .and_then(|ledgers| ledgers.get(id))
                .map(|ledger| ledger.slots.len())
        },
        &|civ| stances.is_some_and(|stances| stances.met().contains(civ)),
    );
    Ok(interface)
}

/// What a saved interface record may name: a saved body (`body`) or one the
/// generator mints, a charted station, a held job, an owned station and its
/// slots, and a met civilization.
pub(super) struct SavedInterfaceReferents<'a> {
    /// A body the save holds, by its id.
    pub(super) body: &'a dyn Fn(&str) -> bool,
    /// The player's chart.
    pub(super) chart: &'a Chart,
    /// The jobs.
    pub(super) jobs: &'a Jobs,
    /// The owned stations' books.
    pub(super) ledgers: &'a StationLedgers,
    /// The civilizations the player met.
    pub(super) stances: &'a CivilizationStances,
}

/// The record names only what the save keeps (see
/// [`SavedInterfaceReferents`]) and a finite orbit.
///
/// # Errors
///
/// The first thing the record names that the save does not keep.
pub(super) fn validate_interface(
    interface: &SavedInterface,
    saved: &SavedInterfaceReferents<'_>,
) -> Result<(), String> {
    let mut bodies = Vec::new();
    interface
        .clone()
        .map_bodies(|what, body| {
            bodies.push((what.to_string(), body));
            Ok::<_, ()>(None::<()>)
        })
        .expect("collecting the bodies cannot fail");
    for (what, body) in &bodies {
        if let SavedBodyPickType::Body(SavedBodyRef(id)) = body {
            if !(saved.body)(&id.0) && id.0.parse::<GeneratedBodyId>().is_err() {
                return Err(format!("{what} '{}' is not saved", id.0));
            }
        }
    }
    let map = &interface.map;
    if let Some(SavedMapMarkType::Station(id)) = &map.chart_selected {
        if saved.chart.station(id).is_none() {
            return Err(format!("the Map's selected station {id} is not charted"));
        }
    }
    if let Some(job) = &map.chart_job {
        if !saved.jobs.held().iter().any(|held| held.id == *job) {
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
    let owned = |what: &str, id: &GeneratedBodyId| match saved.ledgers.get(id) {
        Some(ledger) => Ok(ledger.slots.len()),
        None => Err(format!("{what} {id} is not an owned station")),
    };
    let inventory = &interface.inventory;
    let sides = inventory
        .source
        .iter()
        .chain(inventory.selected.iter().map(|(side, _)| side));
    for id in sides.filter_map(SavedInventorySideType::station) {
        owned("the Inventory station", id)?;
    }
    if let Some(id) = &interface.ships.station {
        owned("the Ships station filter", id)?;
    }
    if let Some(SavedStationPickType::Owned(id)) = &interface.stations.picked {
        owned("the Stations pick", id)?;
    }
    let production = &interface.production;
    if let Some(key) = &production.picked {
        let slots = owned("the Production pick", &key.station)?;
        if key.slot >= slots {
            return Err(format!(
                "the Production pick's slot {} of {} is past its {slots} slots",
                key.slot, key.station
            ));
        }
    }
    if let Some(id) = &production.station {
        owned("the Production station filter", id)?;
    }
    if let Some(civ) = &interface.factions.picked {
        if !saved.stances.met().contains(civ) {
            return Err(format!("the Factions pick {civ:?} is not met"));
        }
    }
    Ok(())
}

/// The record's item and recipe designs are in the catalogs.
///
/// # Errors
///
/// The first design the catalogs do not hold.
pub(super) fn validate_interface_designs(
    interface: &SavedInterface,
    items: &GameItems,
    recipes: &GameRecipes,
) -> Result<(), String> {
    let inventory = &interface.inventory;
    let named = inventory
        .selected
        .iter()
        .map(|(_, item)| item)
        .chain(inventory.draft.iter().map(|draft| &draft.item));
    for item in named {
        if items.get(item).is_none() {
            return Err(format!(
                "the Inventory names the item '{item}', which is not in the catalog"
            ));
        }
    }
    if let Some(recipe) = &interface.craft.selected {
        if recipes.get(recipe).is_none() {
            return Err(format!(
                "the Craft pick '{}' is not in the recipe catalog",
                recipe.0
            ));
        }
    }
    Ok(())
}

/// The saved record with its bodies resolved against the live window: the
/// own ship is the player, another body its live namesake. A body not in
/// the window yet waits; an ambiguous id refuses.
pub(super) fn resolve_interface(
    world: &mut World,
    interface: &SavedInterface,
) -> Result<SavedInterfaceState<Entity>, Resolve> {
    let mut faults = Faults::default();
    let players: Vec<Entity> = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .collect();
    let resolved = interface
        .clone()
        .map_bodies(|what, body| {
            Ok::<_, ()>(match body {
                SavedBodyPickType::OwnShip => match players[..] {
                    [player] => Some(player),
                    _ => {
                        faults.wait(format!("{what}'s own ship is not spawned yet"));
                        None
                    }
                },
                SavedBodyPickType::Body(body) => {
                    resolve_target(world, &mut faults, what, &SavedTargetRef::Body(body)).map(
                        |live| match live {
                            LiveRef::Entity(entity) => entity,
                            LiveRef::Transient(_) => unreachable!("a body ref resolves to a body"),
                        },
                    )
                }
            })
        })
        .expect("resolving keeps its faults");
    faults.into_result()?;
    Ok(resolved)
}
