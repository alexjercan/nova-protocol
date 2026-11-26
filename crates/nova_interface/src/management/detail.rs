//! The Management pane's station list and the detail of its picked row.
//!
//! The list, on the left, holds stations only: the station the player ship
//! is docked at, owned or not, with a `DOCKED` tag, then every other
//! station the player owns. An owned station's row reads its ships at work
//! over its ships, its hold fill and its balance. A click picks a row
//! ([`ManagementRuntime::picked`]); while nothing is picked, or the picked
//! row is gone, the first row is. The player's fleet is in the Ship pane
//! (`crate::ship::fleet`).
//!
//! The detail, on the right, shows the picked row:
//!
//! - The docked station the player does not own: its name and Trade. The
//!   docked blocks under the detail (sale hulls, Workers, Buy station) do
//!   the rest.
//! - A station the player owns, docked at it or not, in two columns:
//!   - Credits: its balance with a step picker, In and Out
//!     ([`StationLedgerCommand::Transfer`]).
//!   - Ships: a table, one row per ship on its books: its job, what it does
//!     now, its cargo, its run fee, and a Repeat box
//!     ([`StationLedgerCommand::Repeat`]).
//!   - Production: the one recipe its line runs, picked from a list
//!     ([`StationLedgerCommand::Make`]), its progress, and its inputs and
//!     output against the hold.
//!   - Stock: a table, one row per item held or kept: the count, the keep
//!     target with `-` and `+` ([`StationLedgerCommand::Keep`]), and what its
//!     traders sell over the target and buy under it; an Add list keeps an
//!     item it does not hold.
//!
//!   Docked at it, Trade switches to the Inventory pane and the docked blocks
//!   follow. Away from it, the docked verbs are hidden: Trade, Buy, Hire and
//!   Board need the dock.
//!
//! Each frame [`update_management_view`] reads the world into a
//! [`ManagementView`] and rebuilds the list or the detail only when its
//! part changed. The production bar moves in place
//! ([`ManagementLineBar`]), so its progress never rebuilds the detail. The
//! books of every owned station settle on read: each time the pane opens
//! and each time the pick changes, the pane raises a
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
use nova_world::prelude::FrozenSectors;
use nova_world_base::prelude::{StationLedger, StationLedgerCommand, StationLedgers};

use super::{ManagementRuntime, StationDock};
use crate::{
    icons::InterfaceIcons,
    pane::{gated_verb, interface_shown, spawn_credit_figure, InterfacePaneType},
    terminal::NovaOsCloseTransition,
};

/// The amounts the Credits step picker offers. In and Out move the picked
/// one, or what the giver holds when less.
pub(crate) const TRANSFER_STEPS_CR: [u32; 3] = [1_000, 10_000, 100_000];

/// Units one Stock `-` or `+` press moves a keep target by, and the target
/// an Add sets.
pub(crate) const KEEP_STEP: u32 = 10;

/// Width of the list column, in logical px.
pub(crate) const LIST_PX: f32 = 300.0;

/// Least width of one detail column before the two wrap into one.
const DETAIL_COLUMN_PX: f32 = 420.0;

/// The name prefix of a list row; the row's index follows.
pub const MANAGEMENT_ROW_PREFIX: &str = "ManagementRow-";

/// The name of the detail's Trade button.
pub const MANAGEMENT_TRADE: &str = "ManagementTrade";

/// The name of the detail's In button.
pub const MANAGEMENT_TRANSFER_IN: &str = "ManagementTransferIn";

/// The name of the detail's Out button.
pub const MANAGEMENT_TRANSFER_OUT: &str = "ManagementTransferOut";

/// The name prefix of a Credits step option; the step's index follows.
pub const MANAGEMENT_STEP_PREFIX: &str = "ManagementStep-";

/// The name prefix of a Ships row's Repeat box; the row's index follows.
pub const MANAGEMENT_REPEAT_PREFIX: &str = "ManagementRepeat-";

/// The name of the Production recipe list.
pub const MANAGEMENT_MAKE: &str = "ManagementMake";

/// The name prefix of a Stock row's `-`; the row's item id follows.
pub const MANAGEMENT_KEEP_LESS_PREFIX: &str = "ManagementKeepLess-";

/// The name prefix of a Stock row's `+`; the row's item id follows.
pub const MANAGEMENT_KEEP_MORE_PREFIX: &str = "ManagementKeepMore-";

/// The name of the Stock Add list.
pub const MANAGEMENT_KEEP_ADD: &str = "ManagementKeepAdd";

/// The name of the Production progress bar.
pub const MANAGEMENT_LINE_BAR: &str = "ManagementLineBar";

/// The Production list's first option: the line runs nothing.
pub const MAKE_NONE: &str = "None";

/// The Stock Add list's first option, shown while nothing is picked.
pub const KEEP_ADD_LABEL: &str = "Add item";

/// What a list row stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManagementPickType {
    /// The station the player ship is docked at, owned or not.
    Docked,
    /// A station the player owns and is not docked at.
    Station(GeneratedBodyId),
}

/// One list row as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListRowView {
    pub(crate) pick: ManagementPickType,
    pub(crate) name: String,
    pub(crate) docked: bool,
    /// An owned station's figures; `None` for a docked station the player
    /// does not own.
    pub(crate) books: Option<ListBooks>,
}

/// An owned station's figures on its list row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ListBooks {
    /// Ships out on a run.
    pub(crate) working: usize,
    /// Ships on its books.
    pub(crate) ships: usize,
    /// Hold fill, percent.
    pub(crate) hold_pct: u32,
    pub(crate) credits_cr: u32,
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
}

/// An owned station as the detail shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) docked: bool,
    pub(crate) credits_cr: u32,
    pub(crate) player_cr: u64,
    /// The picked index into [`TRANSFER_STEPS_CR`].
    pub(crate) step: usize,
    /// Used and whole capacity, grams.
    pub(crate) hold_g: (u64, u64),
    pub(crate) ships: Vec<ShipRowView>,
    /// A trader is on its books, so the Sell and Buy columns happen.
    pub(crate) trades: bool,
    pub(crate) stock: Vec<StockRowView>,
    /// Items the Stock Add list offers: known, neither held nor kept.
    pub(crate) addable: Vec<(ItemDesignId, String)>,
    /// The recipes its line can run, by output name.
    pub(crate) recipes: Vec<(RecipeDesignId, String)>,
    /// The recipe the line runs.
    pub(crate) line: Option<LineView>,
}

/// One ship on a station's books.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShipRowView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) job: &'static str,
    pub(crate) state: &'static str,
    pub(crate) cargo_g: u64,
    /// One run's fee: its last paid one, or its hull's while it has none.
    pub(crate) fee_cr: Option<u32>,
    /// The balance is short of the fee.
    pub(crate) short: bool,
    pub(crate) repeat: bool,
}

/// One Stock row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StockRowView {
    pub(crate) item: ItemDesignId,
    pub(crate) label: String,
    pub(crate) held: u32,
    pub(crate) keep: u32,
    /// What its traders sell: the count over the target.
    pub(crate) sell: u32,
    /// What its traders buy: the count under the target.
    pub(crate) buy: u32,
}

/// The recipe the line runs, against the hold.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineView {
    pub(crate) recipe: RecipeDesignId,
    pub(crate) seconds: u32,
    /// Each input: its name, a batch's count and the count held.
    pub(crate) inputs: Vec<(String, u32, u32)>,
    /// The output: its name, a batch's count and the count held.
    pub(crate) output: (String, u32, u32),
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

/// The detail's container.
#[derive(Component)]
pub(crate) struct ManagementDetail;

/// The container of the docked station's blocks, shown only while the
/// picked row is the docked station.
#[derive(Component)]
pub(crate) struct ManagementDockedBlocks;

/// The Production bar of the station with this id, moved in place.
#[derive(Component)]
pub(crate) struct ManagementLineBar(GeneratedBodyId);

/// A list row: a click picks it.
#[derive(Component, Clone, Debug)]
struct ManagementRow(ManagementPickType);

/// A station worker as the world holds it.
type WorkerItem<'a> = (
    Entity,
    &'a GeneratedBodyId,
    Option<&'a Name>,
    &'a StationAssignment,
    Option<&'a DockedShip>,
    Option<&'a ShipHelmOrder>,
    Option<&'a ShipInventory>,
    Option<&'a ShipDesignSections>,
);

/// Everything the view reads.
#[derive(SystemParam)]
pub(crate) struct ManagementReads<'w, 's> {
    items: Option<Res<'w, GameItems>>,
    recipes: Option<Res<'w, GameRecipes>>,
    table: Option<Res<'w, GamePriceTable>>,
    ledgers: Option<Res<'w, StationLedgers>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    clock: Option<Res<'w, WorldClock>>,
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
            Entity,
            &'static GeneratedBodyId,
            Option<&'static Name>,
            &'static StationAssignment,
            Option<&'static DockedShip>,
            Option<&'static ShipHelmOrder>,
            Option<&'static ShipInventory>,
            Option<&'static ShipDesignSections>,
        ),
        Without<StationMarker>,
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
}

/// An owned station's books and standing, live or frozen.
struct OwnedStation<'a> {
    name: String,
    credits_cr: u32,
    hold: &'a ShipInventory,
    advancement: f32,
    live: Option<Entity>,
}

/// One worker of an owned station, live or frozen, as the Ships table and
/// the list read it.
struct WorkerRead {
    name: String,
    run: Option<WorkerRunType>,
    state: &'static str,
    cargo_g: u64,
    /// Its hull's run fee, read off a live worker's design.
    hull_fee_cr: Option<u32>,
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

    /// The worker `id` of the station whose live root is `home`, live or
    /// frozen; `busy` says whether its frozen run is in flight.
    fn worker(&self, id: &GeneratedBodyId, home: Option<Entity>, busy: bool) -> WorkerRead {
        let items = self.items.as_deref();
        if let Some(worker) = self.workers.iter().find(|(_, worker, ..)| *worker == id) {
            return self.live_worker(id, home, worker, items);
        }
        let frozen = self
            .sectors
            .as_ref()
            .and_then(|sectors| sectors.ship(&id.to_string()));
        let Some((body, ship)) = frozen else {
            return WorkerRead {
                name: id.to_string(),
                run: None,
                state: "Gone",
                cargo_g: 0,
                hull_fee_cr: None,
            };
        };
        WorkerRead {
            name: body.name().map_or_else(|| id.to_string(), str::to_string),
            run: ship.assignment().map(|assignment| assignment.run.clone()),
            state: if busy { "On run" } else { "Docked" },
            cargo_g: items.map_or(0, |items| u64::from(ship.inventory().used_g(items))),
            hull_fee_cr: None,
        }
    }

    /// A live worker's read: its state from its dock and its helm order.
    fn live_worker(
        &self,
        id: &GeneratedBodyId,
        home: Option<Entity>,
        (worker, _, name, assignment, dock, helm, hold, design): WorkerItem<'_>,
        items: Option<&GameItems>,
    ) -> WorkerRead {
        let docked_at = dock
            .and_then(|dock| self.connections.get(dock.connection).ok())
            .map(|connection| {
                if connection.first_ship == worker {
                    connection.second_ship
                } else {
                    connection.first_ship
                }
            });
        let state = match (docked_at, helm.map(|helm| &helm.directive)) {
            (Some(at), _) if Some(at) == home => "Docked",
            (Some(_), _) => "Selling",
            (None, Some(ShipOrderDirective::Dock { station })) if Some(*station) == home => {
                "Returning"
            }
            (None, Some(ShipOrderDirective::Dock { .. })) => "Flying out",
            (None, Some(ShipOrderDirective::Mine { .. })) => "Mining",
            (None, _) => match assignment.run {
                WorkerRunType::Patrol { .. } => "Patrolling",
                _ => "Waiting",
            },
        };
        let hull_fee_cr = match (design, items, self.table.as_deref()) {
            (Some(design), Some(items), Some(table)) => {
                Some(worker_hire_fee_cr(&table.0.stations, items, &design.0))
            }
            _ => None,
        };
        WorkerRead {
            name: name.map_or_else(|| id.to_string(), ToString::to_string),
            run: Some(assignment.run.clone()),
            state,
            cargo_g: match (hold, items) {
                (Some(hold), Some(items)) => u64::from(hold.used_g(items)),
                _ => 0,
            },
            hull_fee_cr,
        }
    }

    /// Whether the frozen run of `record` is in flight at the ledger's
    /// settle time.
    fn busy(ledger: &StationLedger, busy_until: Option<f64>) -> bool {
        busy_until.is_some_and(|until| until > ledger.settled_at)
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

    /// The list figures of the owned station `id`.
    fn books(&self, id: &GeneratedBodyId) -> Option<ListBooks> {
        let station = self.owned_station(id)?;
        let ledger = self.ledgers.as_deref()?.get(id)?;
        let working = ledger
            .workers
            .iter()
            .filter(|(worker, record)| {
                let read = self.worker(worker, station.live, Self::busy(ledger, record.busy_until));
                !matches!(read.state, "Docked" | "Waiting" | "Gone")
            })
            .count();
        let hold_pct = self.items.as_deref().map_or(0, |items| {
            let capacity = u64::from(station.hold.capacity_g()).max(1);
            u32::try_from(u64::from(station.hold.used_g(items)) * 100 / capacity).unwrap_or(100)
        });
        Some(ListBooks {
            working,
            ships: ledger.workers.len(),
            hold_pct,
            credits_cr: station.credits_cr,
        })
    }

    /// The list rows, in order.
    pub(crate) fn rows(&self) -> Vec<ListRowView> {
        let mut rows = Vec::new();
        let docked = self.docked_station();
        if let Some((_, name, owned)) = &docked {
            rows.push(ListRowView {
                pick: ManagementPickType::Docked,
                name: name.clone(),
                docked: true,
                books: owned.as_ref().and_then(|id| self.books(id)),
            });
        }
        let docked_id = docked.and_then(|(_, _, owned)| owned);
        for (id, _) in self
            .ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
        {
            if docked_id.as_ref() == Some(id) {
                continue;
            }
            let Some(station) = self.owned_station(id) else {
                continue;
            };
            rows.push(ListRowView {
                pick: ManagementPickType::Station(id.clone()),
                name: station.name,
                docked: false,
                books: self.books(id),
            });
        }
        rows
    }

    /// The detail of `pick`, with `step` the picked transfer step.
    pub(crate) fn detail(&self, pick: Option<&ManagementPickType>, step: usize) -> DetailView {
        match pick {
            None => DetailView::Empty,
            Some(ManagementPickType::Docked) => match self.docked_station() {
                Some((_, _, Some(id))) => self.station_view(&id, true, step),
                Some((_, name, None)) => DetailView::Docked(name),
                None => DetailView::Empty,
            },
            Some(ManagementPickType::Station(id)) => self.station_view(id, false, step),
        }
    }

    /// The detail of the owned station `id`.
    fn station_view(&self, id: &GeneratedBodyId, docked: bool, step: usize) -> DetailView {
        let (Some(items), Some(station)) = (self.items.as_deref(), self.owned_station(id)) else {
            return DetailView::Empty;
        };
        // A station bought this frame has its books opened a frame later:
        // until then it shows as books with no worker, keep target or recipe.
        let unopened;
        let ledger = match self.ledgers.as_deref().and_then(|ledgers| ledgers.get(id)) {
            Some(ledger) => ledger,
            None => {
                unopened = StationLedger::open(0.0, Default::default());
                &unopened
            }
        };
        let label = |item: &ItemDesignId| {
            items
                .get(item)
                .map_or_else(|| item.to_string(), |design| design.name.clone())
        };
        let mut ships: Vec<ShipRowView> = ledger
            .workers
            .iter()
            .map(|(worker, record)| {
                let read = self.worker(worker, station.live, Self::busy(ledger, record.busy_until));
                let fee_cr = Some(record.fee_cr)
                    .filter(|fee| *fee > 0)
                    .or(read.hull_fee_cr);
                ShipRowView {
                    id: worker.clone(),
                    name: read.name,
                    job: read.run.as_ref().map_or("Idle", job_word),
                    state: read.state,
                    cargo_g: read.cargo_g,
                    fee_cr,
                    short: record.short || fee_cr.is_some_and(|fee| station.credits_cr < fee),
                    repeat: record.repeat,
                }
            })
            .collect();
        ships.sort_by(|a, b| a.name.cmp(&b.name));
        let trades = ships.iter().any(|ship| ship.job == "Trade");
        let surplus = station_surplus(station.hold, &ledger.keep);
        let shortfall = keep_shortfall(station.hold, &ledger.keep);
        let count_of = |list: &[(ItemDesignId, u32)], item: &ItemDesignId| {
            list.iter()
                .find(|(each, _)| each == item)
                .map_or(0, |(_, count)| *count)
        };
        let mut listed: Vec<ItemDesignId> = station
            .hold
            .stacks()
            .map(|(item, _)| item.clone())
            .chain(ledger.keep.keys().cloned())
            .collect();
        listed.sort();
        listed.dedup();
        let mut stock: Vec<StockRowView> = listed
            .into_iter()
            .map(|item| StockRowView {
                label: label(&item),
                held: station.hold.count(&item),
                keep: ledger.keep.get(&item).copied().unwrap_or(0),
                sell: count_of(&surplus, &item),
                buy: count_of(&shortfall, &item),
                item,
            })
            .collect();
        stock.sort_by(|a, b| a.label.cmp(&b.label));
        let mut addable: Vec<(ItemDesignId, String)> = items
            .iter()
            .filter(|design| !stock.iter().any(|row| row.item == design.id))
            .map(|design| (design.id.clone(), design.name.clone()))
            .collect();
        addable.sort_by(|a, b| a.1.cmp(&b.1));
        let mut recipes: Vec<(RecipeDesignId, String)> = self
            .recipes
            .as_deref()
            .into_iter()
            .flat_map(GameRecipes::iter)
            .filter(|recipe| recipe.site.runs_at(Some(station.advancement)))
            .map(|recipe| (recipe.id.clone(), label(recipe.output_item())))
            .collect();
        recipes.sort_by(|a, b| a.1.cmp(&b.1));
        let line = ledger
            .make
            .as_ref()
            .and_then(|id| self.recipes.as_deref()?.get(id))
            .map(|recipe| LineView {
                recipe: recipe.id.clone(),
                seconds: recipe.duration_secs.round() as u32,
                inputs: recipe
                    .inputs
                    .iter()
                    .map(|(item, count)| (label(item), *count, station.hold.count(item)))
                    .collect(),
                output: (
                    label(&recipe.output.0),
                    recipe.output.1,
                    station.hold.count(&recipe.output.0),
                ),
            });
        DetailView::Station(Box::new(StationView {
            id: id.clone(),
            name: station.name,
            docked,
            credits_cr: station.credits_cr,
            player_cr: self
                .player
                .single()
                .map_or(0, |(_, credits)| u64::from(credits.0)),
            step,
            hold_g: (
                u64::from(station.hold.used_g(items)),
                u64::from(station.hold.capacity_g()),
            ),
            ships,
            trades,
            stock,
            addable,
            recipes,
            line,
        }))
    }

    /// How far the line of the owned station `id` is through its batch.
    fn line_progress(&self, id: &GeneratedBodyId) -> f32 {
        let (Some(items), Some(recipes), Some(ledger), Some(station)) = (
            self.items.as_deref(),
            self.recipes.as_deref(),
            self.ledgers.as_deref().and_then(|ledgers| ledgers.get(id)),
            self.owned_station(id),
        ) else {
            return 0.0;
        };
        let now = self
            .clock
            .as_ref()
            .map_or(ledger.settled_at, |clock| clock.play_seconds);
        ledger.line_progress(station.hold, now, recipes, items)
    }
}

/// A run's job word.
fn job_word(run: &WorkerRunType) -> &'static str {
    match run {
        WorkerRunType::Mine { .. } => "Mine",
        WorkerRunType::Trade => "Trade",
        WorkerRunType::Patrol { .. } => "Patrol",
        WorkerRunType::Idle => "Idle",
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
            card.spawn(control_row(JustifyContent::FlexStart))
                .with_child(text("Stations", TextRole::Heading));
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

/// Read the world into the view, settle the books on read, rebuild the
/// list and the detail where their part changed, and move the Production
/// bar.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the world, the pane state and the containers it fills"
)]
#[expect(clippy::type_complexity, reason = "the containers in one set")]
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
        Query<Entity, With<ManagementDetail>>,
        Query<&mut Node, With<ManagementDockedBlocks>>,
    )>,
    mut q_bar: Query<(&ManagementLineBar, &mut Bar)>,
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
    let detail = reads.detail(picked.as_ref(), runtime.transfer_step);
    let shows_docked = picked == Some(ManagementPickType::Docked);
    for mut node in &mut q_parts.p2() {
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
    }
    if runtime.view.detail.as_ref() != Some(&detail) {
        if let Ok(container) = q_parts.p1().single() {
            commands.entity(container).despawn_children();
            commands
                .entity(container)
                .with_children(|detail_root| spawn_detail(detail_root, &detail, &icons));
        }
    }
    for (line, mut bar) in &mut q_bar {
        let progress = reads.line_progress(&line.0);
        if bar.0 != progress {
            bar.0 = progress;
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

/// One list row: its name and `DOCKED` tag on the first line; an owned
/// station's ships at work over its ships, its hold fill and its balance on
/// the second.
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
            .spawn((
                Node {
                    flex_grow: 1.0,
                    min_width: px(0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(metrics::GAP_S),
                    padding: UiRect::axes(px(0), px(metrics::GAP_S)),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|lines| {
                lines
                    .spawn((
                        Node {
                            column_gap: px(metrics::GAP_S),
                            align_items: AlignItems::Center,
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|head| {
                        head.spawn((
                            Node {
                                flex_grow: 1.0,
                                min_width: px(0),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(row_text(
                            &row.name,
                            TextRole::Value,
                            UiColorType::Text,
                        ));
                        if row.docked {
                            head.spawn((tag("DOCKED", UiColorType::Accent), Pickable::IGNORE));
                        }
                    });
                let Some(books) = row.books else {
                    return;
                };
                lines
                    .spawn((
                        Node {
                            column_gap: px(metrics::GAP_L),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|figures| {
                        let pair = |figures: &mut ChildSpawnerCommands, value: String, word| {
                            figures
                                .spawn((
                                    Node {
                                        column_gap: px(metrics::GAP_S),
                                        align_items: AlignItems::Center,
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ))
                                .with_children(|pair| {
                                    pair.spawn(row_text(
                                        &value,
                                        TextRole::Value,
                                        UiColorType::Text,
                                    ));
                                    pair.spawn(row_text(
                                        word,
                                        TextRole::Label,
                                        UiColorType::TextSecondary,
                                    ));
                                });
                        };
                        pair(
                            figures,
                            format!("{}/{}", books.working, books.ships),
                            "ships",
                        );
                        pair(figures, format!("{}%", books.hold_pct), "hold");
                        figures
                            .spawn((
                                Node {
                                    flex_grow: 1.0,
                                    justify_content: JustifyContent::FlexEnd,
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ))
                            .with_children(|end| {
                                spawn_credit_figure(
                                    end,
                                    icons,
                                    u64::from(books.credits_cr),
                                    TextRole::Value,
                                    UiColorType::Accent,
                                    (),
                                );
                            });
                    });
            });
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

/// A table: `columns` tracks, kit gaps apart, each row's cells on one
/// centre line.
fn table(columns: Vec<RepeatedGridTrack>) -> Node {
    Node {
        display: Display::Grid,
        width: percent(100),
        grid_template_columns: columns,
        column_gap: px(metrics::GAP_L),
        row_gap: px(metrics::GAP_S),
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A table cell's text, `end` aligning it to the cell's end.
fn cell_text(
    value: impl Into<String>,
    role: TextRole,
    tone: UiColorType,
    end: bool,
) -> impl Bundle {
    (
        text_toned(value, role, tone),
        TextLayout::new(
            if end { Justify::Right } else { Justify::Left },
            LineBreak::NoWrap,
        ),
        Node {
            justify_self: if end {
                JustifySelf::End
            } else {
                JustifySelf::Start
            },
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
    )
}

/// A table's head row: each column's word, `end` columns aligned to the end.
fn spawn_table_head(table: &mut ChildSpawnerCommands, heads: &[(&str, bool)]) {
    for (word, end) in heads {
        table.spawn(cell_text(
            *word,
            TextRole::Label,
            UiColorType::TextSecondary,
            *end,
        ));
    }
}

/// A count cell: muted at zero.
fn count_cell(count: u32) -> impl Bundle {
    let tone = if count == 0 {
        UiColorType::TextMuted
    } else {
        UiColorType::Text
    };
    cell_text(count.to_string(), TextRole::Value, tone, true)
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
/// station's market is. Shown only while docked there.
fn spawn_trade(verbs: &mut ChildSpawnerCommands) {
    gated_verb(
        verbs,
        MANAGEMENT_TRADE.to_string(),
        ButtonSpec::control("Trade"),
        VerbGate::Ready,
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
        DetailView::Empty => {}
        DetailView::Docked(name) => {
            spawn_head(root, name, &[("DOCKED", UiColorType::Accent)], spawn_trade);
        }
        DetailView::Station(station) => spawn_station_detail(root, station, icons),
    }
}

/// Raise `command` when the button is activated.
fn raise<M: Message + Clone>(command: M) -> impl FnMut(On<Activate>, MessageWriter<M>) {
    move |_activate, mut writer| {
        writer.write(command.clone());
    }
}

/// One detail column: it shares the width with its neighbour and wraps
/// under it below [`DETAIL_COLUMN_PX`].
fn detail_column() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(DETAIL_COLUMN_PX),
        min_width: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: px(metrics::GAP_L),
        ..default()
    }
}

/// An owned station's detail: the head, then Credits and Ships beside
/// Production and Stock.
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
        if view.docked {
            spawn_trade(verbs);
        }
    });
    root.spawn(Node {
        width: percent(100),
        flex_wrap: FlexWrap::Wrap,
        column_gap: px(metrics::GAP_XL),
        row_gap: px(metrics::GAP_L),
        align_items: AlignItems::FlexStart,
        ..default()
    })
    .with_children(|columns| {
        columns.spawn(detail_column()).with_children(|column| {
            spawn_credits_block(column, view, icons);
            spawn_ships_block(column, view);
        });
        columns.spawn(detail_column()).with_children(|column| {
            spawn_production_block(column, view);
            spawn_stock_block(column, view);
        });
    });
}

/// Credits: the balance, the step picker, In and Out.
fn spawn_credits_block(
    root: &mut ChildSpawnerCommands,
    view: &StationView,
    icons: &InterfaceIcons,
) {
    let short = view.ships.iter().any(|ship| ship.short && ship.repeat);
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
            row.spawn(segmented_container()).with_children(|steps| {
                for (index, step_cr) in TRANSFER_STEPS_CR.iter().enumerate() {
                    let mut option = steps.spawn((
                        Name::new(format!("{MANAGEMENT_STEP_PREFIX}{index}")),
                        segmented_option_fit(&cr_digits(u64::from(*step_cr))),
                        ButtonCueType::Owned,
                    ));
                    if index == view.step {
                        option.insert(Selected);
                    }
                    option.observe(
                        move |_activate: On<Activate>,
                              mut runtime: ResMut<ManagementRuntime>,
                              bank: Option<Res<SoundBank<UiSfx>>>,
                              mut commands: Commands| {
                            if runtime.transfer_step != index {
                                runtime.transfer_step = index;
                                play_menu_select(&mut commands, bank.as_deref());
                            }
                        },
                    );
                }
            });
            let step_cr = TRANSFER_STEPS_CR[view.step.min(TRANSFER_STEPS_CR.len() - 1)];
            let step_in =
                u32::try_from(view.player_cr.min(u64::from(step_cr))).expect("the step fits a u32");
            let step_out = view.credits_cr.min(step_cr);
            let gate = |step: u32| {
                if step == 0 {
                    VerbGate::Disabled
                } else {
                    VerbGate::Ready
                }
            };
            row.spawn(verb_row(RowAlign::Start)).with_children(|verbs| {
                gated_verb(
                    verbs,
                    MANAGEMENT_TRANSFER_IN.to_string(),
                    ButtonSpec::control("In"),
                    gate(step_in),
                )
                .observe(raise(StationLedgerCommand::Transfer {
                    station: view.id.clone(),
                    credits_cr: i64::from(step_in),
                }));
                gated_verb(
                    verbs,
                    MANAGEMENT_TRANSFER_OUT.to_string(),
                    ButtonSpec::control("Out"),
                    gate(step_out),
                )
                .observe(raise(StationLedgerCommand::Transfer {
                    station: view.id.clone(),
                    credits_cr: -i64::from(step_out),
                }));
            });
        });
    });
}

/// Ships: one row per ship on the books, with its Repeat box.
fn spawn_ships_block(root: &mut ChildSpawnerCommands, view: &StationView) {
    spawn_block(root, "Ships", ()).with_children(|block| {
        block
            .spawn(table(vec![
                GridTrack::flex(1.0),
                GridTrack::auto(),
                GridTrack::auto(),
                GridTrack::auto(),
                GridTrack::auto(),
                GridTrack::auto(),
            ]))
            .with_children(|table| {
                spawn_table_head(
                    table,
                    &[
                        ("Ship", false),
                        ("Job", false),
                        ("State", false),
                        ("Cargo", true),
                        ("Fee", true),
                        ("Repeat", false),
                    ],
                );
                for (index, ship) in view.ships.iter().enumerate() {
                    table.spawn(cell_text(
                        ship.name.clone(),
                        TextRole::Value,
                        UiColorType::Text,
                        false,
                    ));
                    table.spawn(cell_text(
                        ship.job,
                        TextRole::Body,
                        UiColorType::TextBody,
                        false,
                    ));
                    table.spawn(cell_text(
                        ship.state,
                        TextRole::Body,
                        UiColorType::TextBody,
                        false,
                    ));
                    let cargo_tone = if ship.cargo_g == 0 {
                        UiColorType::TextMuted
                    } else {
                        UiColorType::Text
                    };
                    table.spawn(cell_text(
                        kg_text(ship.cargo_g),
                        TextRole::Value,
                        cargo_tone,
                        true,
                    ));
                    let fee_tone = if ship.short {
                        UiColorType::Danger
                    } else if ship.repeat && ship.job != "Idle" {
                        UiColorType::Accent
                    } else {
                        UiColorType::TextMuted
                    };
                    table.spawn(cell_text(
                        ship.fee_cr.map_or_else(String::new, cr_text),
                        TextRole::Value,
                        fee_tone,
                        true,
                    ));
                    table
                        .spawn(Node {
                            justify_self: JustifySelf::Center,
                            ..default()
                        })
                        .with_children(|cell| {
                            cell.spawn((
                                Name::new(format!("{MANAGEMENT_REPEAT_PREFIX}{index}")),
                                checkbox(ship.repeat),
                                Button,
                                Hovered::default(),
                                ButtonCueType::Owned,
                            ))
                            .observe(raise(
                                StationLedgerCommand::Repeat {
                                    station: view.id.clone(),
                                    worker: ship.id.clone(),
                                    on: !ship.repeat,
                                },
                            ));
                        });
                }
            });
    });
}

/// Production: the recipe list, the batch time and progress, and the
/// batch's inputs and output against the hold.
fn spawn_production_block(root: &mut ChildSpawnerCommands, view: &StationView) {
    spawn_block(root, "Production", ()).with_children(|block| {
        let mut options: Vec<String> = vec![MAKE_NONE.to_string()];
        options.extend(view.recipes.iter().map(|(_, label)| label.clone()));
        let picks: Vec<Option<RecipeDesignId>> = std::iter::once(None)
            .chain(view.recipes.iter().map(|(id, _)| Some(id.clone())))
            .collect();
        let chosen = view
            .line
            .as_ref()
            .and_then(|line| {
                picks
                    .iter()
                    .position(|pick| pick.as_ref() == Some(&line.recipe))
            })
            .unwrap_or(0);
        block
            .spawn(control_row(JustifyContent::FlexStart))
            .with_children(|row| {
                let station = view.id.clone();
                row.spawn((
                    Name::new(MANAGEMENT_MAKE),
                    select(options, chosen, MENU_POPUP_Z),
                    ButtonCueType::Owned,
                ))
                .observe(
                    move |change: On<SelectChanged>,
                          mut writer: MessageWriter<StationLedgerCommand>| {
                        if let Some(recipe) = picks.get(change.chosen) {
                            writer.write(StationLedgerCommand::Make {
                                station: station.clone(),
                                recipe: recipe.clone(),
                            });
                        }
                    },
                );
                let Some(line) = &view.line else {
                    return;
                };
                row.spawn(text_toned(
                    format!("{} s", line.seconds),
                    TextRole::Body,
                    UiColorType::TextBody,
                ));
                row.spawn(Node {
                    flex_grow: 1.0,
                    min_width: px(0),
                    ..default()
                })
                .with_child((
                    Name::new(MANAGEMENT_LINE_BAR),
                    ManagementLineBar(view.id.clone()),
                    bar(0.0, UiColorType::Accent),
                ));
            });
        let Some(line) = &view.line else {
            return;
        };
        block
            .spawn(table(vec![
                GridTrack::auto(),
                GridTrack::flex(1.0),
                GridTrack::auto(),
                GridTrack::auto(),
            ]))
            .with_children(|table| {
                spawn_table_head(
                    table,
                    &[
                        ("", false),
                        ("Item", false),
                        ("Batch", true),
                        ("Held", true),
                    ],
                );
                for (index, (name, need, held)) in line.inputs.iter().enumerate() {
                    let word = if index == 0 { "In" } else { "" };
                    table.spawn(cell_text(
                        word,
                        TextRole::Label,
                        UiColorType::TextSecondary,
                        false,
                    ));
                    table.spawn(cell_text(
                        name.clone(),
                        TextRole::Value,
                        UiColorType::Text,
                        false,
                    ));
                    table.spawn(cell_text(
                        need.to_string(),
                        TextRole::Value,
                        UiColorType::Text,
                        true,
                    ));
                    let tone = if held < need {
                        UiColorType::Danger
                    } else {
                        UiColorType::Text
                    };
                    table.spawn(cell_text(held.to_string(), TextRole::Value, tone, true));
                }
                let (name, count, held) = &line.output;
                table.spawn(cell_text(
                    "Out",
                    TextRole::Label,
                    UiColorType::TextSecondary,
                    false,
                ));
                table.spawn(cell_text(
                    name.clone(),
                    TextRole::Value,
                    UiColorType::Text,
                    false,
                ));
                table.spawn(cell_text(
                    count.to_string(),
                    TextRole::Value,
                    UiColorType::Text,
                    true,
                ));
                table.spawn(count_cell(*held));
            });
    });
}

/// Stock: one row per item held or kept, its keep target with `-` and `+`,
/// what the traders sell and buy, and the Add list.
fn spawn_stock_block(root: &mut ChildSpawnerCommands, view: &StationView) {
    let tons = |grams: u64| format!("{:.1}", grams as f64 / 1_000_000.0);
    let hold = format!("{} / {} t", tons(view.hold_g.0), tons(view.hold_g.1));
    spawn_block_noted(root, "Stock", &hold).with_children(|block| {
        block
            .spawn(table(vec![
                GridTrack::flex(1.0),
                GridTrack::auto(),
                GridTrack::auto(),
                GridTrack::auto(),
                GridTrack::auto(),
            ]))
            .with_children(|table| {
                spawn_table_head(
                    table,
                    &[
                        ("Item", false),
                        ("Held", true),
                        ("Keep", true),
                        ("Sell", true),
                        ("Buy", true),
                    ],
                );
                for row in &view.stock {
                    table.spawn(cell_text(
                        row.label.clone(),
                        TextRole::Value,
                        UiColorType::Text,
                        false,
                    ));
                    table.spawn(count_cell(row.held));
                    table
                        .spawn(Node {
                            justify_self: JustifySelf::End,
                            column_gap: px(metrics::GAP_S),
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|keep| {
                            gated_verb(
                                keep,
                                format!("{MANAGEMENT_KEEP_LESS_PREFIX}{}", row.item),
                                ButtonSpec::glyph("-").ghost(),
                                if row.keep == 0 {
                                    VerbGate::Disabled
                                } else {
                                    VerbGate::Ready
                                },
                            )
                            .observe(raise(
                                StationLedgerCommand::Keep {
                                    station: view.id.clone(),
                                    item: row.item.clone(),
                                    count: row.keep.saturating_sub(KEEP_STEP),
                                },
                            ));
                            keep.spawn(Node {
                                min_width: px(metrics::AMOUNT_FIELD_W * 0.5),
                                justify_content: JustifyContent::FlexEnd,
                                ..default()
                            })
                            .with_child(count_cell(row.keep));
                            gated_verb(
                                keep,
                                format!("{MANAGEMENT_KEEP_MORE_PREFIX}{}", row.item),
                                ButtonSpec::glyph("+").ghost(),
                                VerbGate::Ready,
                            )
                            .observe(raise(
                                StationLedgerCommand::Keep {
                                    station: view.id.clone(),
                                    item: row.item.clone(),
                                    count: row.keep.saturating_add(KEEP_STEP),
                                },
                            ));
                        });
                    let trade_cell = |count: u32| {
                        let tone = if count == 0 || !view.trades {
                            UiColorType::TextMuted
                        } else {
                            UiColorType::Text
                        };
                        cell_text(count.to_string(), TextRole::Value, tone, true)
                    };
                    table.spawn(trade_cell(row.sell));
                    table.spawn(trade_cell(row.buy));
                }
            });
        if view.addable.is_empty() {
            return;
        }
        let mut options = vec![KEEP_ADD_LABEL.to_string()];
        options.extend(view.addable.iter().map(|(_, name)| name.clone()));
        let picks: Vec<ItemDesignId> = view.addable.iter().map(|(id, _)| id.clone()).collect();
        let station = view.id.clone();
        block
            .spawn(control_row(JustifyContent::FlexStart))
            .with_children(|row| {
                row.spawn((
                    Name::new(MANAGEMENT_KEEP_ADD),
                    select(options, 0, MENU_POPUP_Z),
                    ButtonCueType::Owned,
                ))
                .observe(
                    move |change: On<SelectChanged>,
                          mut writer: MessageWriter<StationLedgerCommand>| {
                        let Some(item) = change.chosen.checked_sub(1).and_then(|at| picks.get(at))
                        else {
                            return;
                        };
                        writer.write(StationLedgerCommand::Keep {
                            station: station.clone(),
                            item: item.clone(),
                            count: KEEP_STEP,
                        });
                    },
                );
            });
    });
}

/// A section [`block`] whose header carries `note` at its end.
fn spawn_block_noted<'a>(
    root: &'a mut ChildSpawnerCommands,
    title: &str,
    note: &str,
) -> EntityCommands<'a> {
    let mut block = root.spawn(block());
    block.with_children(|block| {
        block
            .spawn((
                Node {
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    column_gap: px(metrics::GAP_S),
                    min_height: px(metrics::ROW_H),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|head| {
                head.spawn((BlockTitle, text(title, TextRole::Heading)));
                head.spawn(text_toned(
                    note.to_string(),
                    TextRole::Value,
                    UiColorType::TextSecondary,
                ));
            });
    });
    block
}
