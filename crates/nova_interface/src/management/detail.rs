//! The Management pane's list and the detail of its picked row.
//!
//! The list, on the left, names in order: the station the player ship is
//! docked at, owned or not, with a `DOCKED` tag; every other station the
//! player owns, with its roster size and balance; then the player's ships
//! on no station's roster: fleet escorts, owned or hired, and owned hulls
//! parked at a station, live or frozen. A click picks a row
//! ([`ManagementRuntime::picked`]); while nothing is picked, or the picked
//! row is gone, the first row is.
//!
//! The detail, on the right, shows the picked row:
//!
//! - The docked station the player does not own: its name and Trade. The
//!   docked blocks under the detail (sale hulls, Workers, Buy station) do
//!   the rest.
//! - A station the player owns, docked at it or not: its balance with In
//!   and Out ([`StationLedgerCommand::Transfer`]), its hold, MAKE and KEEP,
//!   and the roster with each worker's run and Repeat. Docked at it, Trade
//!   switches to the Inventory pane and the docked blocks follow; not
//!   docked, Trade, Buy, Hire and Board show disabled.
//! - A fleet escort: Follow and Hold ([`FleetOrderCommand`]), a hired
//!   escort's Repeat and Dismiss ([`HireContractCommand`]), and per owned
//!   station Dock (live stations only) and, for the player's own ship, the
//!   Mine, Trade and Patrol runs Assign puts it on that station's roster
//!   with ([`StationLedgerCommand::Assign`]), each labelled with its fee.
//! - A parked hull: its name and where it lies. Board is in the docked
//!   station's "Your ships" block.
//!
//! Each frame [`update_management_view`] reads the world into a
//! [`ManagementView`] and rebuilds the list or the detail only when its
//! part changed. The books of every owned station settle on read: each
//! time the pane opens and each time the pick changes, the pane raises a
//! [`StationLedgerCommand::Settle`] per ledger.

use bevy::{
    ecs::system::SystemParam,
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world::prelude::{FrozenBodyType, FrozenSectors};
use nova_world_base::prelude::{
    roster_run, FleetOrderCommand, FleetOrderType, StationLedger, StationLedgerCommand,
    StationLedgers, FLEET_DOCK_KEY, FLEET_HOLD_KEY,
};

use super::{ManagementRuntime, StationDock};
use crate::{
    icons::InterfaceIcons,
    pane::{gated_verb, interface_shown, spawn_credit_figure, InterfacePaneType},
    terminal::NovaOsCloseTransition,
};

/// Credits one In or Out press moves, or what the giver holds when less.
pub(crate) const TRANSFER_STEP_CR: u32 = 1_000;

/// Units one KEEP `-` or `+` press moves a target by.
const KEEP_STEP: u32 = 10;

/// Stacks the hold line names, largest first.
const HOLD_STACKS_SHOWN: usize = 6;

/// Width of the list column, in logical px.
pub(crate) const LIST_PX: f32 = 300.0;

/// The name prefix of a list row; the row's index follows.
pub const MANAGEMENT_ROW_PREFIX: &str = "ManagementRow-";

/// The name of the detail's Trade button.
pub const MANAGEMENT_TRADE: &str = "ManagementTrade";

/// The name of the detail's In button.
pub const MANAGEMENT_TRANSFER_IN: &str = "ManagementTransferIn";

/// The name of the detail's Out button.
pub const MANAGEMENT_TRANSFER_OUT: &str = "ManagementTransferOut";

/// The name prefix of a roster row's Repeat toggle; the row's index follows.
pub const MANAGEMENT_REPEAT_PREFIX: &str = "ManagementRepeat-";

/// The name of a fleet escort's Follow button.
pub const MANAGEMENT_FOLLOW: &str = "ManagementFollow";

/// The name of a fleet escort's Hold button.
pub const MANAGEMENT_HOLD: &str = "ManagementHold";

/// The name prefix of a fleet escort's Dock button; the station row's index
/// follows.
pub const MANAGEMENT_DOCK_PREFIX: &str = "ManagementDock-";

/// The name prefix of a fleet escort's Assign run button: the station row's
/// index, a dash, and the run word follow (`ManagementAssign-0-Trade`).
pub const MANAGEMENT_ASSIGN_PREFIX: &str = "ManagementAssign-";

/// What a list row stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManagementPickType {
    /// The station the player ship is docked at, owned or not.
    Docked,
    /// A station the player owns and is not docked at.
    Station(GeneratedBodyId),
    /// A live ship of the player's: a fleet escort or a parked hull.
    Ship(Entity),
    /// An owned hull parked at a frozen station: the station's id and the
    /// hull's name.
    Parked {
        /// The frozen station's id.
        station: String,
        /// The hull's name.
        name: String,
    },
}

/// One list row as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListRowView {
    pub(crate) pick: ManagementPickType,
    pub(crate) name: String,
    pub(crate) kind: ListRowType,
}

/// What a list row shows beside its name.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ListRowType {
    /// The docked station: a `DOCKED` tag, and its roster and balance when
    /// the player owns it.
    Docked(Option<(usize, u32)>),
    /// An owned station: its roster size and balance.
    Station(usize, u32),
    /// A ship: its state word, and whether it is hired.
    Ship(&'static str, bool),
}

/// What the detail shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DetailView {
    /// No row: the player owns nothing and is docked nowhere.
    Empty,
    /// The docked station the player does not own.
    Docked(String),
    /// A station the player owns.
    Station(Box<StationView>),
    /// A ship of the player's.
    Ship(Box<ShipView>),
}

/// An owned station as the detail shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) docked: bool,
    pub(crate) credits_cr: u32,
    pub(crate) player_cr: u64,
    /// Used and whole capacity, grams.
    pub(crate) hold_g: (u64, u64),
    /// The largest stacks: item name and count.
    pub(crate) stacks: Vec<(String, u32)>,
    pub(crate) make: Vec<MakeView>,
    pub(crate) keep: Vec<KeepView>,
    pub(crate) roster: Vec<RosterView>,
}

/// One recipe the station's line can run.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MakeView {
    pub(crate) id: RecipeDesignId,
    pub(crate) label: String,
    pub(crate) on: bool,
}

/// One KEEP target.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KeepView {
    pub(crate) item: ItemDesignId,
    pub(crate) label: String,
    pub(crate) count: u32,
}

/// One worker on the station's books.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RosterView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) run: &'static str,
    pub(crate) repeat: bool,
    /// Its next run waits on a short balance.
    pub(crate) short: bool,
}

/// A ship as the detail shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShipView {
    pub(crate) name: String,
    pub(crate) state: &'static str,
    /// The fleet escort's orders, or `None` for a parked hull.
    pub(crate) fleet: Option<FleetView>,
}

/// A fleet escort's order verbs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FleetView {
    pub(crate) ship: Entity,
    /// The fleet order it flies.
    pub(crate) order: FleetOrderType,
    /// A hired escort's Repeat, or `None` for the player's own ship.
    pub(crate) hire: Option<bool>,
    /// Each station the player owns, with Dock and the Assign runs.
    pub(crate) stations: Vec<StationOrderView>,
}

/// One owned station in a fleet escort's detail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationOrderView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    /// Whether the station is live, so the escort can dock there.
    pub(crate) live: bool,
    /// The run fee, and each run word with the run it would fly; `None`
    /// for a hired escort, which no station can assign.
    pub(crate) assign: Option<(u32, bool, Vec<(&'static str, Option<WorkerRunType>)>)>,
}

/// The list, the pick and the detail, as last built.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ManagementView {
    pub(crate) rows: Vec<ListRowView>,
    pub(crate) picked: Option<ManagementPickType>,
    pub(crate) detail: Option<DetailView>,
}

/// The list's rows container.
#[derive(Component)]
pub(crate) struct ManagementList;

/// The list's head line: the counts.
#[derive(Component)]
pub(crate) struct ManagementListHead;

/// The detail's container.
#[derive(Component)]
pub(crate) struct ManagementDetail;

/// The container of the docked station's blocks, shown only while the
/// picked row is the docked station.
#[derive(Component)]
pub(crate) struct ManagementDockedBlocks;

/// A list row: a click picks it.
#[derive(Component, Clone, Debug)]
struct ManagementRow(ManagementPickType);

/// Everything the view reads.
#[derive(SystemParam)]
pub(crate) struct ManagementReads<'w, 's> {
    items: Option<Res<'w, GameItems>>,
    recipes: Option<Res<'w, GameRecipes>>,
    table: Option<Res<'w, GamePriceTable>>,
    ledgers: Option<Res<'w, StationLedgers>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    dock: StationDock<'w, 's>,
    player: Query<'w, 's, (Entity, &'static ShipCredits), With<PlayerSpaceshipMarker>>,
    docked: Query<
        'w,
        's,
        (Option<&'static Name>, Option<&'static GeneratedBodyId>),
        With<StationMarker>,
    >,
    stations: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            Option<&'static Name>,
            &'static ShipCredits,
            &'static ShipInventory,
            Option<&'static StationAdvancement>,
        ),
        (With<StationMarker>, With<OwnedStationMarker>),
    >,
    workers: Query<
        'w,
        's,
        (
            &'static GeneratedBodyId,
            Option<&'static Name>,
            &'static StationAssignment,
        ),
        Without<StationMarker>,
    >,
    fleet: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static Name>,
            &'static AIFollow,
            Option<&'static HireContract>,
            Option<&'static ShipHelmOrder>,
            Has<DockedShip>,
            Has<OwnedShipMarker>,
            Option<&'static ShipDesignSections>,
        ),
        With<PlayerFleetMarker>,
    >,
    parked: Query<
        'w,
        's,
        (Entity, Option<&'static Name>),
        (
            With<OwnedShipMarker>,
            Without<PlayerFleetMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<StationAssignment>,
            Without<StationMarker>,
        ),
    >,
}

/// An owned station's books and standing, live or frozen.
struct OwnedStation<'a> {
    name: String,
    credits_cr: u32,
    hold: &'a ShipInventory,
    advancement: f32,
    live: Option<Entity>,
}

impl ManagementReads<'_, '_> {
    /// The live or frozen record of the owned station `id`. `None` while no
    /// record holds it: a ledger the world has not loaded yet.
    fn owned_station(&self, id: &GeneratedBodyId) -> Option<OwnedStation<'_>> {
        if let Some((entity, _, name, credits, hold, advancement)) =
            self.stations.iter().find(|(_, station, ..)| *station == id)
        {
            return Some(OwnedStation {
                name: name.map_or_else(|| id.to_string(), ToString::to_string),
                credits_cr: credits.0,
                hold,
                advancement: advancement.map_or(0.0, |advancement| advancement.0),
                live: Some(entity),
            });
        }
        let (body, station) = self.sectors.as_ref()?.station(&id.to_string())?;
        Some(OwnedStation {
            name: body.name().map_or_else(|| id.to_string(), str::to_string),
            credits_cr: station.ship().credits(),
            hold: station.ship().inventory(),
            advancement: station.advancement(),
            live: None,
        })
    }

    /// The name and run of the worker `id`, live or frozen.
    fn worker(&self, id: &GeneratedBodyId) -> (String, Option<WorkerRunType>) {
        if let Some((_, name, assignment)) = self.workers.iter().find(|(worker, ..)| *worker == id)
        {
            return (
                name.map_or_else(|| id.to_string(), ToString::to_string),
                Some(assignment.run.clone()),
            );
        }
        self.sectors
            .as_ref()
            .and_then(|sectors| sectors.ship(&id.to_string()))
            .map_or_else(
                || (id.to_string(), None),
                |(body, ship)| {
                    (
                        body.name().map_or_else(|| id.to_string(), str::to_string),
                        ship.assignment().map(|assignment| assignment.run.clone()),
                    )
                },
            )
    }

    /// The runs the roster of the station `ledger` flies.
    fn roster_runs(&self, ledger: &StationLedger) -> Vec<WorkerRunType> {
        ledger
            .workers
            .keys()
            .filter_map(|id| self.worker(id).1)
            .collect()
    }

    /// The docked station: its entity, name and owned id.
    fn docked_station(&self) -> Option<(Entity, String, Option<GeneratedBodyId>)> {
        let station = self.dock.station()?;
        let (name, id) = self.docked.get(station).ok()?;
        let owned = id
            .filter(|id| self.stations.iter().any(|(_, owned, ..)| owned == *id))
            .cloned();
        Some((
            station,
            name.map_or_else(|| "This station".to_string(), ToString::to_string),
            owned,
        ))
    }

    /// The list rows, in order.
    pub(crate) fn rows(&self) -> Vec<ListRowView> {
        let mut rows = Vec::new();
        let docked = self.docked_station();
        let ledgers = self.ledgers.as_deref();
        let books = |id: &GeneratedBodyId| {
            let workers = ledgers
                .and_then(|ledgers| ledgers.get(id))
                .map_or(0, |ledger| ledger.workers.len());
            let credits = self
                .owned_station(id)
                .map_or(0, |station| station.credits_cr);
            (workers, credits)
        };
        if let Some((_, name, owned)) = &docked {
            rows.push(ListRowView {
                pick: ManagementPickType::Docked,
                name: name.clone(),
                kind: ListRowType::Docked(owned.as_ref().map(books)),
            });
        }
        let docked_id = docked.and_then(|(_, _, owned)| owned);
        for (id, _) in ledgers.into_iter().flat_map(StationLedgers::iter) {
            if docked_id.as_ref() == Some(id) {
                continue;
            }
            let Some(station) = self.owned_station(id) else {
                continue;
            };
            let (workers, credits) = books(id);
            rows.push(ListRowView {
                pick: ManagementPickType::Station(id.clone()),
                name: station.name,
                kind: ListRowType::Station(workers, credits),
            });
        }
        let mut fleet: Vec<_> = self.fleet.iter().collect();
        fleet.sort_by_key(|(_, name, ..)| name.map(ToString::to_string));
        for (ship, name, _, hire, order, docked, ..) in fleet {
            rows.push(ListRowView {
                pick: ManagementPickType::Ship(ship),
                name: name.map_or_else(|| "Escort".to_string(), ToString::to_string),
                kind: ListRowType::Ship(fleet_state(order, docked), hire.is_some()),
            });
        }
        let mut parked: Vec<_> = self.parked.iter().collect();
        parked.sort_by_key(|(_, name)| name.map(ToString::to_string));
        for (ship, name) in parked {
            rows.push(ListRowView {
                pick: ManagementPickType::Ship(ship),
                name: name.map_or_else(|| "Hull".to_string(), ToString::to_string),
                kind: ListRowType::Ship("PARKED", false),
            });
        }
        for (station, hull) in self.frozen_parked() {
            rows.push(ListRowView {
                pick: ManagementPickType::Parked {
                    station,
                    name: hull.clone(),
                },
                name: hull,
                kind: ListRowType::Ship("PARKED", false),
            });
        }
        rows
    }

    /// Every owned hull parked at a frozen station: the station's id and
    /// the hull's name.
    fn frozen_parked(&self) -> Vec<(String, String)> {
        let Some(sectors) = self.sectors.as_deref() else {
            return Vec::new();
        };
        sectors
            .iter()
            .flat_map(|(_, sector)| sector.bodies())
            .filter_map(|body| match body.body() {
                FrozenBodyType::Station(station, _) => Some((body.id()?, station)),
                _ => None,
            })
            .flat_map(|(id, station)| {
                station
                    .parked()
                    .iter()
                    .filter(|hull| hull.terms() == ParkedHullType::Owned)
                    .map(move |hull| (id.to_string(), hull.name().to_string()))
            })
            .collect()
    }

    /// The detail of `pick`.
    pub(crate) fn detail(&self, pick: Option<&ManagementPickType>) -> DetailView {
        match pick {
            None => DetailView::Empty,
            Some(ManagementPickType::Docked) => match self.docked_station() {
                Some((_, _, Some(id))) => self.station_view(&id, true),
                Some((_, name, None)) => DetailView::Docked(name),
                None => DetailView::Empty,
            },
            Some(ManagementPickType::Station(id)) => self.station_view(id, false),
            Some(ManagementPickType::Ship(ship)) => self.ship_view(*ship),
            Some(ManagementPickType::Parked { name, .. }) => DetailView::Ship(Box::new(ShipView {
                name: name.clone(),
                state: "PARKED",
                fleet: None,
            })),
        }
    }

    /// The detail of the owned station `id`.
    fn station_view(&self, id: &GeneratedBodyId, docked: bool) -> DetailView {
        let (Some(items), Some(station)) = (self.items.as_deref(), self.owned_station(id)) else {
            return DetailView::Empty;
        };
        let ledger = self.ledgers.as_deref().and_then(|ledgers| ledgers.get(id));
        let label = |item: &ItemDesignId| {
            items
                .get(item)
                .map_or_else(|| item.to_string(), |design| design.name.clone())
        };
        let mut stacks: Vec<(String, u32)> = station
            .hold
            .stacks()
            .map(|(item, count)| (label(item), count))
            .collect();
        stacks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        stacks.truncate(HOLD_STACKS_SHOWN);
        let mut make: Vec<MakeView> = self
            .recipes
            .as_deref()
            .into_iter()
            .flat_map(GameRecipes::iter)
            .filter(|recipe| recipe.site.runs_at(Some(station.advancement)))
            .map(|recipe| MakeView {
                id: recipe.id.clone(),
                label: label(recipe.output_item()),
                on: ledger.is_some_and(|ledger| ledger.make.contains(&recipe.id)),
            })
            .collect();
        make.sort_by(|a, b| a.label.cmp(&b.label));
        let mut keep: Vec<KeepView> = ledger
            .into_iter()
            .flat_map(|ledger| &ledger.keep)
            .map(|(item, count)| KeepView {
                item: item.clone(),
                label: label(item),
                count: *count,
            })
            .collect();
        keep.sort_by(|a, b| a.label.cmp(&b.label));
        let roster = ledger
            .into_iter()
            .flat_map(|ledger| &ledger.workers)
            .map(|(worker, record)| {
                let (name, run) = self.worker(worker);
                RosterView {
                    id: worker.clone(),
                    name,
                    run: run.as_ref().map_or("IDLE", run_word),
                    repeat: record.repeat,
                    short: record.short,
                }
            })
            .collect();
        DetailView::Station(Box::new(StationView {
            id: id.clone(),
            name: station.name,
            docked,
            credits_cr: station.credits_cr,
            player_cr: self
                .player
                .single()
                .map_or(0, |(_, credits)| u64::from(credits.0)),
            hold_g: (
                u64::from(station.hold.used_g(items)),
                u64::from(station.hold.capacity_g()),
            ),
            stacks,
            make,
            keep,
            roster,
        }))
    }

    /// The detail of the live ship `ship`.
    fn ship_view(&self, ship: Entity) -> DetailView {
        if let Ok((_, name)) = self.parked.get(ship) {
            return DetailView::Ship(Box::new(ShipView {
                name: name.map_or_else(|| "Hull".to_string(), ToString::to_string),
                state: "PARKED",
                fleet: None,
            }));
        }
        let Ok((_, name, _, hire, helm, docked, owned, design)) = self.fleet.get(ship) else {
            return DetailView::Empty;
        };
        let fee = match (owned, design, self.items.as_deref(), self.table.as_deref()) {
            (true, Some(design), Some(items), Some(table)) => {
                Some(worker_hire_fee_cr(&table.0.stations, items, &design.0))
            }
            _ => None,
        };
        let stations = self
            .ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
            .filter_map(|(id, ledger)| {
                let station = self.owned_station(id)?;
                let assign = fee.map(|fee_cr| {
                    let peers = self.roster_runs(ledger);
                    let runs = StationWorkerType::ALL
                        .iter()
                        .map(|worker| (worker_word(*worker), roster_run(*worker, &peers)))
                        .collect();
                    (fee_cr, station.credits_cr < fee_cr, runs)
                });
                Some(StationOrderView {
                    id: id.clone(),
                    name: station.name,
                    live: station.live.is_some(),
                    assign,
                })
            })
            .collect();
        let order = match helm.map(|helm| (helm.key.as_str(), &helm.directive)) {
            Some((FLEET_HOLD_KEY, _)) => FleetOrderType::Hold,
            Some((FLEET_DOCK_KEY, ShipOrderDirective::Dock { station })) => self
                .stations
                .get(*station)
                .map_or(FleetOrderType::Follow, |(_, id, ..)| FleetOrderType::Dock {
                    station: id.clone(),
                }),
            _ => FleetOrderType::Follow,
        };
        DetailView::Ship(Box::new(ShipView {
            name: name.map_or_else(|| "Escort".to_string(), ToString::to_string),
            state: fleet_state(helm, docked),
            fleet: Some(FleetView {
                ship,
                order,
                hire: hire.map(|contract| contract.repeat),
                stations,
            }),
        }))
    }
}

/// A fleet escort's state word, read off its helm order.
fn fleet_state(order: Option<&ShipHelmOrder>, docked: bool) -> &'static str {
    match order.map(|order| order.key.as_str()) {
        Some(FLEET_HOLD_KEY) => "HOLD",
        Some(FLEET_DOCK_KEY) if docked => "DOCKED",
        Some(FLEET_DOCK_KEY) => "DOCK",
        _ => "FOLLOW",
    }
}

/// A run's word.
fn run_word(run: &WorkerRunType) -> &'static str {
    match run {
        WorkerRunType::Mine { .. } => "MINE",
        WorkerRunType::Trade => "TRADE",
        WorkerRunType::Patrol { .. } => "PATROL",
        WorkerRunType::Idle => "IDLE",
    }
}

/// The verb of a run a worker type flies.
fn worker_word(worker: StationWorkerType) -> &'static str {
    match worker {
        StationWorkerType::Miner => "Mine",
        StationWorkerType::Trader => "Trade",
        StationWorkerType::Patrol => "Patrol",
    }
}

/// Build the pane body: the list card on the left, the scrolling detail
/// panel on the right with the docked station's blocks under the detail.
pub(crate) fn spawn_management_split(
    split: &mut ChildSpawnerCommands,
    docked_blocks: impl FnOnce(&mut ChildSpawnerCommands),
) {
    split
        .spawn((
            Name::new("ManagementListCard"),
            crate::pane::card_frame(Node {
                width: px(LIST_PX),
                flex_shrink: 0.0,
                min_height: px(0),
                overflow: Overflow::clip(),
                ..crate::pane::card_node()
            }),
        ))
        .with_children(|card| {
            card.spawn((ManagementListHead, control_row(JustifyContent::FlexStart)));
            card.spawn((
                ManagementList,
                super::ManagementScroll,
                Name::new("ManagementList"),
                Node {
                    flex_grow: 1.0,
                    min_height: px(0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(metrics::GAP_S),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollPosition::default(),
                Hovered::default(),
            ));
        });
    split
        .spawn((
            super::ManagementPanelMarker,
            super::ManagementScroll,
            Name::new(super::MANAGEMENT_PANEL),
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                min_width: px(0),
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(metrics::GAP_L),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            Hovered::default(),
        ))
        .with_children(|panel| {
            panel.spawn((
                ManagementDetail,
                Name::new("ManagementDetail"),
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(metrics::GAP_L),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            panel
                .spawn((
                    ManagementDockedBlocks,
                    Node {
                        width: percent(100),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(metrics::GAP_L),
                        flex_shrink: 0.0,
                        display: Display::None,
                        ..default()
                    },
                ))
                .with_children(docked_blocks);
        });
}

/// Read the world into the view, settle the books on read, and rebuild the
/// list and the detail where their part changed.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the world, the pane state and the three containers it fills"
)]
#[expect(clippy::type_complexity, reason = "the three containers in one set")]
pub(crate) fn update_management_view(
    mut commands: Commands,
    reads: ManagementReads,
    mut runtime: ResMut<ManagementRuntime>,
    icons: Res<InterfaceIcons>,
    (pause, close, pane): (
        Res<State<PauseStates>>,
        Res<NovaOsCloseTransition>,
        Res<InterfacePaneType>,
    ),
    mut settle: MessageWriter<StationLedgerCommand>,
    mut q_parts: ParamSet<(
        Query<Entity, With<ManagementList>>,
        Query<Entity, With<ManagementListHead>>,
        Query<Entity, With<ManagementDetail>>,
        Query<&mut Node, With<ManagementDockedBlocks>>,
    )>,
    mut was_open: Local<bool>,
) {
    let open = interface_shown(&pause, &close) && *pane == InterfacePaneType::Management;
    let Ok(list) = q_parts.p0().single() else {
        *was_open = false;
        runtime.view = ManagementView::default();
        return;
    };
    let rows = reads.rows();
    let picked = runtime
        .picked
        .clone()
        .filter(|pick| rows.iter().any(|row| row.pick == *pick))
        .or_else(|| rows.first().map(|row| row.pick.clone()));
    let picked_changed = picked != runtime.view.picked;
    if open && (!*was_open || picked_changed) {
        if let Some(ledgers) = reads.ledgers.as_deref() {
            for (station, _) in ledgers.iter() {
                settle.write(StationLedgerCommand::Settle {
                    station: station.clone(),
                });
            }
        }
    }
    *was_open = open;
    runtime.picked.clone_from(&picked);
    let detail = reads.detail(picked.as_ref());
    let shows_docked = picked == Some(ManagementPickType::Docked);
    for mut node in &mut q_parts.p3() {
        let display = if shows_docked {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    if rows != runtime.view.rows || picked_changed {
        commands.entity(list).despawn_children();
        commands.entity(list).with_children(|list| {
            for (index, row) in rows.iter().enumerate() {
                spawn_list_row(list, index, row, picked.as_ref() == Some(&row.pick), &icons);
            }
        });
        let stations = rows
            .iter()
            .filter(|row| !matches!(row.kind, ListRowType::Ship(..)))
            .count();
        let ships = rows.len() - stations;
        if let Ok(head) = q_parts.p1().single() {
            commands.entity(head).despawn_children();
            commands.entity(head).with_children(|head| {
                head.spawn(text("STATIONS", TextRole::Label));
                head.spawn(text(stations.to_string(), TextRole::Value));
                head.spawn(text("SHIPS", TextRole::Label));
                head.spawn(text(ships.to_string(), TextRole::Value));
            });
        }
    }
    if runtime.view.detail.as_ref() != Some(&detail) {
        if let Ok(container) = q_parts.p2().single() {
            commands.entity(container).despawn_children();
            commands
                .entity(container)
                .with_children(|detail_root| spawn_detail(detail_root, &detail, &icons));
        }
    }
    runtime.view = ManagementView {
        rows,
        picked,
        detail: Some(detail),
    };
}

/// A text that never wraps and takes no clicks, so a row's click lands on
/// the row.
fn row_text(value: &str, role: TextRole, tone: UiColorType) -> impl Bundle {
    (
        text_toned(value.to_string(), role, tone),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Pickable::IGNORE,
    )
}

/// One list row: its name, then its tag or state word, then the station's
/// roster size and balance.
fn spawn_list_row(
    list: &mut ChildSpawnerCommands,
    index: usize,
    row: &ListRowView,
    selected: bool,
    icons: &InterfaceIcons,
) {
    let mut entity = list.spawn((
        Name::new(format!("{MANAGEMENT_ROW_PREFIX}{index}")),
        ManagementRow(row.pick.clone()),
        tool_list_row(),
        Button,
        Hovered::default(),
        ButtonCueType::Owned,
    ));
    entity.observe(on_management_row);
    if selected {
        entity.insert(Selected);
    }
    entity.with_children(|cells| {
        cells
            .spawn(Node {
                flex_grow: 1.0,
                min_width: px(0),
                overflow: Overflow::clip(),
                ..default()
            })
            .insert(Pickable::IGNORE)
            .with_child(row_text(&row.name, TextRole::Value, UiColorType::Text));
        let books = match &row.kind {
            ListRowType::Docked(books) => {
                cells.spawn((tag("DOCKED", UiColorType::Accent), Pickable::IGNORE));
                *books
            }
            ListRowType::Station(workers, credits) => Some((*workers, *credits)),
            ListRowType::Ship(state, hired) => {
                if *hired {
                    cells.spawn((tag("HIRED", UiColorType::Info), Pickable::IGNORE));
                }
                cells.spawn(row_text(state, TextRole::Label, UiColorType::TextSecondary));
                None
            }
        };
        if let Some((workers, credits)) = books {
            cells.spawn(row_text(
                &workers.to_string(),
                TextRole::Label,
                UiColorType::TextSecondary,
            ));
            spawn_credit_figure(
                cells,
                icons,
                u64::from(credits),
                TextRole::Label,
                UiColorType::Accent,
                (),
            );
        }
    });
}

/// Pick the clicked row.
fn on_management_row(
    activate: On<Activate>,
    q_row: Query<&ManagementRow>,
    mut runtime: ResMut<ManagementRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(ManagementRow(pick)) = q_row.get(activate.entity) else {
        return;
    };
    if runtime.picked.as_ref() != Some(pick) {
        runtime.picked = Some(pick.clone());
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// A row of controls that wraps, kit gaps apart.
fn wrap_row() -> Node {
    Node {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(metrics::GAP_S),
        ..control_row(JustifyContent::FlexStart)
    }
}

/// The detail's head: the name, its tags, and the verbs at its end.
fn spawn_head(
    detail: &mut ChildSpawnerCommands,
    name: &str,
    tags: &[(&'static str, UiColorType)],
    verbs: impl FnOnce(&mut ChildSpawnerCommands),
) {
    detail
        .spawn(Node {
            width: percent(100),
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(metrics::GAP_S),
            ..control_row(JustifyContent::SpaceBetween)
        })
        .with_children(|head| {
            head.spawn(control_row(JustifyContent::FlexStart))
                .with_children(|title| {
                    title.spawn(text(name, TextRole::Title));
                    for (word, tone) in tags {
                        title.spawn(tag(word, *tone));
                    }
                });
            head.spawn(verb_row(RowAlign::End)).with_children(verbs);
        });
}

/// The Trade verb: switches to the Inventory pane, where the docked
/// station's market is; disabled while not docked there.
fn spawn_trade(verbs: &mut ChildSpawnerCommands, docked: bool) {
    let gate = if docked {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    };
    gated_verb(
        verbs,
        MANAGEMENT_TRADE.to_string(),
        ButtonSpec::control("Trade"),
        gate,
    )
    .observe(
        |_activate: On<Activate>, mut pane: ResMut<InterfacePaneType>| {
            *pane = InterfacePaneType::Inventory;
        },
    );
}

/// Spawn `detail` into the detail container.
fn spawn_detail(root: &mut ChildSpawnerCommands, detail: &DetailView, icons: &InterfaceIcons) {
    match detail {
        DetailView::Empty => {
            root.spawn(text("Empty", TextRole::Label));
        }
        DetailView::Docked(name) => {
            spawn_head(root, name, &[("DOCKED", UiColorType::Accent)], |verbs| {
                spawn_trade(verbs, true);
            });
        }
        DetailView::Station(station) => spawn_station_detail(root, station, icons),
        DetailView::Ship(ship) => spawn_ship_detail(root, ship),
    }
}

/// Raise `command` when the button is activated.
fn raise<M: Message + Clone>(command: M) -> impl FnMut(On<Activate>, MessageWriter<M>) {
    move |_activate, mut writer| {
        writer.write(command.clone());
    }
}

/// An owned station's detail.
fn spawn_station_detail(
    root: &mut ChildSpawnerCommands,
    view: &StationView,
    icons: &InterfaceIcons,
) {
    let tags: &[(&'static str, UiColorType)] = if view.docked {
        &[
            ("DOCKED", UiColorType::Accent),
            ("OWNED", UiColorType::Nominal),
        ]
    } else {
        &[("OWNED", UiColorType::Nominal)]
    };
    spawn_head(root, &view.name, tags, |verbs| {
        spawn_trade(verbs, view.docked);
        if !view.docked {
            for word in ["Buy", "Hire", "Board"] {
                gated_verb(
                    verbs,
                    format!("Management{word}"),
                    ButtonSpec::control(word),
                    VerbGate::Disabled,
                );
            }
        }
    });

    let short = view.roster.iter().any(|row| row.short && row.repeat);
    spawn_block(root, "Credits", ()).with_children(|block| {
        block.spawn(wrap_row()).with_children(|row| {
            let tone = if short {
                UiColorType::Danger
            } else {
                UiColorType::Accent
            };
            spawn_credit_figure(
                row,
                icons,
                u64::from(view.credits_cr),
                TextRole::Value,
                tone,
                (),
            );
            let step_in = u32::try_from(view.player_cr.min(u64::from(TRANSFER_STEP_CR)))
                .expect("the step fits a u32");
            let step_out = view.credits_cr.min(TRANSFER_STEP_CR);
            let gate = |step: u32| {
                if step == 0 {
                    VerbGate::Disabled
                } else {
                    VerbGate::Ready
                }
            };
            gated_verb(
                row,
                MANAGEMENT_TRANSFER_IN.to_string(),
                ButtonSpec::control(format!("In {}", cr_text(step_in))),
                gate(step_in),
            )
            .observe(raise(StationLedgerCommand::Transfer {
                station: view.id.clone(),
                credits_cr: i64::from(step_in),
            }));
            gated_verb(
                row,
                MANAGEMENT_TRANSFER_OUT.to_string(),
                ButtonSpec::control(format!("Out {}", cr_text(step_out))),
                gate(step_out),
            )
            .observe(raise(StationLedgerCommand::Transfer {
                station: view.id.clone(),
                credits_cr: -i64::from(step_out),
            }));
        });
    });

    spawn_block(root, "Hold", ()).with_children(|block| {
        block.spawn(wrap_row()).with_children(|row| {
            let tons = |grams: u64| format!("{:.1}", grams as f64 / 1_000_000.0);
            row.spawn(text(
                format!("{} / {} t", tons(view.hold_g.0), tons(view.hold_g.1)),
                TextRole::Value,
            ));
            for (name, count) in &view.stacks {
                row.spawn(text(name, TextRole::Label));
                row.spawn(text(count.to_string(), TextRole::Value));
            }
        });
    });

    spawn_block(root, "Make", ()).with_children(|block| {
        block.spawn(wrap_row()).with_children(|row| {
            let on: Vec<RecipeDesignId> = view
                .make
                .iter()
                .filter(|recipe| recipe.on)
                .map(|recipe| recipe.id.clone())
                .collect();
            for (index, recipe) in view.make.iter().enumerate() {
                let spec = ButtonSpec::control(recipe.label.clone());
                let spec = if recipe.on { spec.primary() } else { spec };
                let recipes = if recipe.on {
                    on.iter().filter(|id| **id != recipe.id).cloned().collect()
                } else {
                    let mut recipes = on.clone();
                    recipes.push(recipe.id.clone());
                    recipes
                };
                gated_verb(
                    row,
                    format!("ManagementMake-{index}"),
                    spec,
                    VerbGate::Ready,
                )
                .observe(raise(StationLedgerCommand::Make {
                    station: view.id.clone(),
                    recipes,
                }));
            }
        });
    });

    spawn_block(root, "Keep", ()).with_children(|block| {
        block.spawn(wrap_row()).with_children(|row| {
            for (index, keep) in view.keep.iter().enumerate() {
                row.spawn(control_row(JustifyContent::FlexStart))
                    .with_children(|entry| {
                        entry.spawn(text(&keep.label, TextRole::Label));
                        entry.spawn(text(keep.count.to_string(), TextRole::Value));
                        gated_verb(
                            entry,
                            format!("ManagementKeepLess-{index}"),
                            ButtonSpec::control("-"),
                            VerbGate::Ready,
                        )
                        .observe(raise(StationLedgerCommand::Keep {
                            station: view.id.clone(),
                            item: keep.item.clone(),
                            count: keep.count.saturating_sub(KEEP_STEP),
                        }));
                        gated_verb(
                            entry,
                            format!("ManagementKeepMore-{index}"),
                            ButtonSpec::control("+"),
                            VerbGate::Ready,
                        )
                        .observe(raise(StationLedgerCommand::Keep {
                            station: view.id.clone(),
                            item: keep.item.clone(),
                            count: keep.count.saturating_add(KEEP_STEP),
                        }));
                    });
            }
        });
    });

    spawn_block(root, "Roster", ()).with_children(|block| {
        for (index, worker) in view.roster.iter().enumerate() {
            block
                .spawn(control_row(JustifyContent::SpaceBetween))
                .with_children(|row| {
                    let tone = if worker.short {
                        UiColorType::TextMuted
                    } else {
                        UiColorType::Text
                    };
                    row.spawn(control_row(JustifyContent::FlexStart))
                        .with_children(|cells| {
                            cells.spawn(text_toned(worker.name.clone(), TextRole::Value, tone));
                            cells.spawn(text_toned(
                                worker.run.to_string(),
                                TextRole::Label,
                                UiColorType::TextSecondary,
                            ));
                        });
                    let spec = ButtonSpec::control("Repeat");
                    let spec = if worker.repeat { spec.primary() } else { spec };
                    gated_verb(
                        row,
                        format!("{MANAGEMENT_REPEAT_PREFIX}{index}"),
                        spec,
                        VerbGate::Ready,
                    )
                    .observe(raise(StationLedgerCommand::Repeat {
                        station: view.id.clone(),
                        worker: worker.id.clone(),
                        on: !worker.repeat,
                    }));
                });
        }
    });
}

/// A ship's detail.
fn spawn_ship_detail(root: &mut ChildSpawnerCommands, view: &ShipView) {
    let mut tags = vec![(view.state, UiColorType::Accent)];
    if view
        .fleet
        .as_ref()
        .is_some_and(|fleet| fleet.hire.is_some())
    {
        tags.push(("HIRED", UiColorType::Info));
    }
    spawn_head(root, &view.name, &tags, |_| {});
    let Some(fleet) = &view.fleet else {
        return;
    };
    let ship = fleet.ship;
    spawn_block(root, "Orders", ()).with_children(|block| {
        block.spawn(wrap_row()).with_children(|row| {
            for (name, word, order) in [
                (MANAGEMENT_FOLLOW, "Follow", FleetOrderType::Follow),
                (MANAGEMENT_HOLD, "Hold", FleetOrderType::Hold),
            ] {
                let spec = ButtonSpec::control(word);
                let spec = if fleet.order == order {
                    spec.primary()
                } else {
                    spec
                };
                gated_verb(row, name.to_string(), spec, VerbGate::Ready)
                    .observe(raise(FleetOrderCommand { ship, order }));
            }
            if let Some(repeat) = fleet.hire {
                let spec = ButtonSpec::control("Repeat");
                let spec = if repeat { spec.primary() } else { spec };
                gated_verb(row, "EscortRepeat".to_string(), spec, VerbGate::Ready).observe(raise(
                    HireContractCommand {
                        escort: ship,
                        order: HireOrderType::Repeat(!repeat),
                    },
                ));
                gated_verb(
                    row,
                    "EscortDismiss".to_string(),
                    ButtonSpec::control("Dismiss"),
                    VerbGate::Ready,
                )
                .observe(raise(HireContractCommand {
                    escort: ship,
                    order: HireOrderType::Dismiss,
                }));
            }
        });
    });
    if fleet.stations.is_empty() {
        return;
    }
    spawn_block(root, "Stations", ()).with_children(|block| {
        for (index, station) in fleet.stations.iter().enumerate() {
            block.spawn(wrap_row()).with_children(|row| {
                row.spawn(text(&station.name, TextRole::Value));
                let docking = fleet.order
                    == FleetOrderType::Dock {
                        station: station.id.clone(),
                    };
                let spec = ButtonSpec::control("Dock");
                let spec = if docking { spec.primary() } else { spec };
                let gate = if station.live {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                };
                gated_verb(row, format!("{MANAGEMENT_DOCK_PREFIX}{index}"), spec, gate).observe(
                    raise(FleetOrderCommand {
                        ship,
                        order: FleetOrderType::Dock {
                            station: station.id.clone(),
                        },
                    }),
                );
                let Some((fee_cr, short, runs)) = &station.assign else {
                    return;
                };
                for (word, run) in runs {
                    let gate = match run {
                        Some(_) if !short => VerbGate::Ready,
                        _ => VerbGate::Disabled,
                    };
                    let mut button = gated_verb(
                        row,
                        format!("{MANAGEMENT_ASSIGN_PREFIX}{index}-{word}"),
                        ButtonSpec::control(format!("{word} {}", cr_text(*fee_cr))),
                        gate,
                    );
                    if let Some(run) = run {
                        button.observe(raise(StationLedgerCommand::Assign {
                            station: station.id.clone(),
                            ship,
                            run: run.clone(),
                        }));
                    }
                }
            });
        }
    });
}
