//! The TAB interface's Ships pane: every ship the player owns or hires on
//! one table, and the docked station's offers.
//!
//! The page splits into the table panel and the detail panel of the picked
//! row. The table lists, under the same columns for every filter (Ship,
//! Station, Job, State, Where, Cargo, Integrity, Fee):
//!
//! - the ship the player controls, once, its State `PLAYER`: a ship on an
//!   owned station's books keeps its worker row and verbs, any other gets
//!   its own row first. A controlled station is no ship and has no row;
//! - each ship on an owned station's books, live or frozen with its sector;
//! - each ship in the player's fleet, own or hired;
//! - each owned hull parked at a station, under that station;
//! - while docked at a living station that refits, its workers for hire,
//!   muted at the end. Their Job reads For hire and their Fee one shift's
//!   fee.
//!
//! Station and Job read as tags: an owned station in the nav tone, another
//! station dim, `Fleet` for a fleet ship and `None` for a ship with no
//! station; a job, `For hire` for an offer, and `None` for the controlled
//! ship off the books or a parked hull. A hire's name carries a `Hired` tag.
//! Cargo reads the load over the capacity in kilograms; Integrity a bar and
//! its percent; Fee credits per run of a station job or per shift of a hire
//! or an offer, which the Fee head's hover says.
//!
//! A filter only picks which rows show: a row reads the same under every
//! filter. The section head holds the Station, Job and State selects. One
//! row is picked at a time ([`ShipsRuntime::picked`]); a row no longer shown
//! hands the pick to the first. Every verb is in the detail panel
//! (`detail`), under a head of the ship's name and state: Info, and Switch
//! for a fleet or owned ship docked to the player's or at the player's
//! station, first; then Job for every ship the player owns or hires: a
//! station job or Fleet, with, between owned stations, Station for a ship
//! homed at a station, and the Follow / Hold Order for a fleet ship; a
//! trader's Trade targets (`targets`); Dismiss for a hired one; and Hire for
//! an offer, which asks once inline before it pays.
//!
//! Each frame [`update_ships_view`] reads the world into rows and rebuilds
//! the head, the table or the detail only where its part changed.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `view` | The rows, read live or frozen, the filter and the pick. |
//! | `detail` | The picked row's detail panel and its verbs. |
//! | `targets` | A trader's Trade targets: its station's target list. |
//! | `hull_info` | Info: a ship's hull in the Hull pane's view, read-only. |
//! | `observe` | The pane's block of the channel player view, read off what the pane built. |

mod detail;
mod hull_info;
mod observe;
mod targets;
mod view;

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::{max_scroll_y, wheel_delta},
    theme::UiColorType,
    widget::TextFieldFocused,
};
use nova_world_base::prelude::{
    FleetOrderCommand, HullRenameCommand, HullRenameTargetType, StationLedgerCommand,
};

pub(crate) use self::{
    detail::*,
    hull_info::*,
    observe::observe_ships,
    targets::{submit_trade_targets, TypingTarget},
    view::*,
};
pub use self::{
    hull_info::HULL_INFO_CLOSE,
    view::{ShipJobFilterType, ShipKeyType},
};
use crate::{
    credits::sync_credits,
    icons::InterfaceIcons,
    pane::{interface_shown, no_button_held, InterfacePaneType},
    rename::{editing, RenameEdits, RenamePlaceType},
    terminal::NovaOsCloseTransition,
};

/// Glob-import surface: `use nova_interface::ships::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{
            SHIPS_CREDITS, SHIPS_CREDITS_IN, SHIPS_CREDITS_OUT, SHIPS_DISMISS, SHIPS_HIRE,
            SHIPS_HIRE_CANCEL, SHIPS_HIRE_CONFIRM, SHIPS_INFO, SHIPS_ORDER_PREFIX,
            SHIPS_ORE_PREFIX, SHIPS_STATION, SHIPS_SWITCH, SHIPS_WORKER_JOB_PREFIX,
        },
        hull_info::HULL_INFO_CLOSE,
        targets::{
            KEEP_ADD_COUNT, SHIPS_TARGETS, SHIPS_TARGET_ADD, SHIPS_TARGET_PREFIX,
            SHIPS_TARGET_REMOVE_PREFIX,
        },
        view::{ShipJobFilterType, ShipKeyType},
        ShipsRuntime, SHIPS_DETAIL, SHIPS_JOB_FILTER, SHIPS_PANE, SHIPS_ROW_PREFIX,
        SHIPS_STATE_FILTER, SHIPS_STATION_FILTER, SHIPS_TABLE,
    };
}

/// The name of the Ships pane's body.
pub const SHIPS_PANE: &str = "ShipsPane";

/// The name of the Ships table.
pub const SHIPS_TABLE: &str = "ShipsTable";

/// The name of the Ships detail panel.
pub const SHIPS_DETAIL: &str = "ShipsDetail";

/// The name prefix of a table row; the ship's name follows.
pub const SHIPS_ROW_PREFIX: &str = "ShipsRow-";

/// The name of the Job filter select.
pub const SHIPS_JOB_FILTER: &str = "ShipsJobFilter";

/// The name of the Station filter select.
pub const SHIPS_STATION_FILTER: &str = "ShipsStationFilter";

/// The name of the State filter select.
pub const SHIPS_STATE_FILTER: &str = "ShipsStateFilter";

/// The Ships table's columns, the same under every filter.
pub(crate) const SHIP_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Ship", ColumnWidthType::Share(15.0)).sortable(),
    TableColumn::new("Station", ColumnWidthType::Share(12.0))
        .sortable()
        .wide_only(),
    TableColumn::new("Job", ColumnWidthType::Share(9.0))
        .sortable()
        .wide_only(),
    TableColumn::new("State", ColumnWidthType::Share(11.0)).sortable(),
    TableColumn::new("Where", ColumnWidthType::Share(13.0)).sortable(),
    TableColumn::new("Cargo", ColumnWidthType::Share(12.0))
        .wide_only()
        .end()
        .sortable(),
    TableColumn::new("Integrity", ColumnWidthType::Share(12.0)).sortable(),
    TableColumn::new("Fee", ColumnWidthType::Share(8.0))
        .wide_only()
        .end()
        .sortable()
        .hint("Per run for a station job, per shift for a hire or an offer"),
];

/// Integrity under this fraction paints its bar in the danger ink.
pub(crate) const HULL_SHORT: f32 = 0.5;

/// The Ships pane's state that outlives its body.
#[derive(Resource, Debug)]
pub struct ShipsRuntime {
    /// The picked row. `None`, or a row no longer shown, picks the first.
    pub picked: Option<ShipKeyType>,
    /// The filter over the rows.
    pub(crate) filter: ShipFilter,
    /// The table's sort.
    pub(crate) sort: Option<TableSort>,
    /// The picked offer's Hire asks: its confirm and cancel stand in its
    /// place.
    pub(crate) hire_confirm: bool,
    /// The amount of the picked ship's Credits row.
    pub(crate) amount: u32,
    /// The parts last built.
    pub(crate) view: ShipsView,
}

impl Default for ShipsRuntime {
    fn default() -> Self {
        Self {
            picked: None,
            filter: ShipFilter::default(),
            sort: Some(TableSort::ascending(0)),
            hire_confirm: false,
            amount: 0,
            view: ShipsView::default(),
        }
    }
}

impl ShipsRuntime {
    /// Show only `job` rows of the station `station` (any for `None`), and
    /// pick the first.
    pub fn show(&mut self, job: ShipJobFilterType, station: Option<GeneratedBodyId>) {
        self.filter = ShipFilter {
            job,
            station,
            state: None,
        };
        self.picked = None;
    }
}

/// The section head as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HeadView {
    pub(crate) stations: Vec<(Option<GeneratedBodyId>, String)>,
    pub(crate) station_at: usize,
    pub(crate) job: ShipJobFilterType,
    pub(crate) for_hire: bool,
    pub(crate) states: Vec<String>,
    pub(crate) state_at: usize,
}

impl HeadView {
    /// The Job select's options, For hire only while the docked station
    /// offers a worker, and the one picked.
    pub(crate) fn job_options(&self) -> (Vec<(ShipJobFilterType, &'static str)>, usize) {
        let jobs: Vec<(ShipJobFilterType, &str)> = ShipJobFilterType::ALL
            .into_iter()
            .filter(|(job, _)| *job != ShipJobFilterType::ForHire || self.for_hire)
            .collect();
        let at = jobs
            .iter()
            .position(|(job, _)| *job == self.job)
            .unwrap_or(0);
        (jobs, at)
    }
}

/// The head, the table and the detail, as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShipsView {
    /// The body the parts were built into: a body rebuilt in one frame
    /// (a pane set again) holds none of them.
    pub(crate) body: Option<Entity>,
    pub(crate) head: Option<HeadView>,
    pub(crate) table: Option<(Vec<ShipRow>, Option<ShipKeyType>, Option<TableSort>)>,
    pub(crate) detail: Option<DetailView>,
}

/// The Ships pane's body.
#[derive(Component)]
pub(crate) struct ShipsPaneMarker;

/// The table panel's section head.
#[derive(Component)]
pub(crate) struct ShipsHead;

/// The scrolling container the table rebuilds into.
#[derive(Component)]
pub(crate) struct ShipsTableScroll;

/// The detail panel.
#[derive(Component)]
pub(crate) struct ShipsDetail;

/// A scrolling viewport of the pane: the table or the detail.
#[derive(Component)]
pub(crate) struct ShipsScroll;

/// A table row: a click picks it.
#[derive(Component, Clone, Debug)]
struct ShipsRow(ShipKeyType);

/// Build the Ships pane body: the table panel and the detail panel.
pub(crate) fn ships_body(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ShipsPaneMarker,
        Name::new(SHIPS_PANE),
        page_split(),
        NarrowFitType::Stack {
            gap: metrics::GAP_XL,
        },
    ))
    .with_children(|split| {
        split
            .spawn((
                Name::new("ShipsTablePanel"),
                page_panel(Val::Auto, Overflow::clip()),
                NarrowFitType::Tight,
            ))
            .with_children(|panel| {
                panel.spawn((
                    ShipsHead,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.0,
                        ..default()
                    },
                ));
                panel.spawn((
                    ShipsTableScroll,
                    ShipsScroll,
                    Node {
                        flex_grow: 1.0,
                        min_height: px(0),
                        flex_direction: FlexDirection::Column,
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollPosition::default(),
                    Hovered::default(),
                ));
            });
        split
            .spawn((
                ShipsDetail,
                ShipsScroll,
                Name::new(SHIPS_DETAIL),
                detail_panel(Overflow::scroll_y()),
                NarrowFitType::Detail {
                    width: metrics::SIDE_PANEL_W,
                },
                ScrollPosition::default(),
                Hovered::default(),
            ))
            .with_edge_scroll_bar();
    });
}

/// Read the world into rows, settle the books on open, and rebuild the
/// head, the table and the detail where their part changed.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the world, the pane state and the containers it fills"
)]
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_ships_view(
    mut commands: Commands,
    reads: ShipsReads,
    mut runtime: ResMut<ShipsRuntime>,
    (pause, close, pane, icons): (
        Res<State<PauseStates>>,
        Res<NovaOsCloseTransition>,
        Res<InterfacePaneType>,
        Res<InterfaceIcons>,
    ),
    (q_typing, q_amount, q_rename, q_popups): (
        TypingTarget,
        Query<(), (With<AmountField>, With<TextFieldFocused>)>,
        RenameEdits,
        Query<(), With<PopupRoot>>,
    ),
    mut settle: MessageWriter<StationLedgerCommand>,
    mut q_parts: ParamSet<(
        Query<Entity, With<ShipsHead>>,
        Query<Entity, With<ShipsTableScroll>>,
        Query<Entity, With<ShipsDetail>>,
    )>,
    mut was_open: Local<bool>,
) {
    let open = interface_shown(&pause, &close) && *pane == InterfacePaneType::Ships;
    let Ok(head) = q_parts.p0().single() else {
        *was_open = false;
        runtime.view = ShipsView::default();
        return;
    };
    if runtime.view.body != Some(head) {
        runtime.view = ShipsView {
            body: Some(head),
            ..default()
        };
    }
    if open && !*was_open {
        for station in reads.ledger_ids() {
            settle.write(StationLedgerCommand::Settle { station });
        }
    }
    *was_open = open;
    let rows = reads.rows();
    let has_offers = rows.iter().any(|row| row.job.is_offer());
    if runtime.filter.job == ShipJobFilterType::ForHire && !has_offers {
        runtime.filter.job = ShipJobFilterType::All;
    }
    // A station the player lost shows every station, as its select does.
    if runtime
        .filter
        .station
        .as_ref()
        .is_some_and(|station| !reads.ledger_ids().contains(station))
    {
        runtime.filter.station = None;
    }
    let head_view = head_view(&reads, &rows, &runtime.filter, has_offers);
    let runtime = &mut *runtime;
    if runtime.filter.state.is_some() && head_view.state_at == 0 {
        runtime.filter.state = None;
    }
    let shown = shown_rows(&rows, &runtime.filter, runtime.sort);
    let picked = picked_row(&shown, runtime.picked.as_ref());
    // A new pick, by a row press or by the pane, starts the detail's own
    // state afresh: the last detail drawn names the row it was for.
    let detail_key = runtime.view.detail.as_ref().map(|detail| &detail.row.key);
    if detail_key.is_some() && picked.as_ref() != detail_key {
        runtime.hire_confirm = false;
        runtime.amount = 0;
    }
    runtime.picked.clone_from(&picked);
    let shown: Vec<ShipRow> = shown.into_iter().cloned().collect();
    let picked_row = picked
        .as_ref()
        .and_then(|key| shown.iter().find(|row| row.key == *key));
    let detail = picked_row.map(|row| DetailView {
        row: row.clone(),
        hire_confirm: runtime.hire_confirm,
        credits: reads.credits(row),
    });
    if runtime.view.head.as_ref() != Some(&head_view) {
        commands.entity(head).despawn_children();
        commands.entity(head).with_children(|head| {
            spawn_block_header(head, "Ships", "", |slot| {
                spawn_head_slot(slot, &head_view);
            });
        });
        runtime.view.head = Some(head_view);
    }
    let table = (shown, picked, runtime.sort);
    if runtime.view.table.as_ref() != Some(&table) {
        if let Ok(scroll) = q_parts.p1().single() {
            commands.entity(scroll).despawn_children();
            commands
                .entity(scroll)
                .with_children(|scroll| spawn_table(scroll, &table.0, table.1.as_ref(), table.2));
        }
        runtime.view.table = Some(table);
    }
    // A rebuild would drop what the player is typing into a Target field,
    // and a name typed into the shown ship's Name field and the press on its
    // Rename. An open option list, such as Add item's, names the detail
    // entity its pick goes to, so a rebuild under it would lose the pick.
    let same_ship = runtime.view.detail.as_ref().map(|shown| &shown.row.key)
        == detail.as_ref().map(|next| &next.row.key);
    // A changed balance, or a ship no longer at hand, rebuilds the Credits
    // block even under a typed amount: its verbs read the balances.
    let same_credits = runtime.view.detail.as_ref().map(|shown| &shown.credits)
        == detail.as_ref().map(|next| &next.credits);
    let typing = !q_typing.is_empty()
        || !q_popups.is_empty()
        || (same_ship && same_credits && !q_amount.is_empty())
        || (same_ship && editing(&q_rename, RenamePlaceType::Ships));
    if runtime.view.detail != detail && !typing {
        if let Some((_, picker)) = detail.as_ref().and_then(|detail| detail.credits) {
            runtime.amount = runtime.amount.min(picker.max());
        }
        let amount = runtime.amount;
        if let Ok(panel) = q_parts.p2().single() {
            commands.entity(panel).despawn_scrolled();
            if let Some(detail) = &detail {
                commands
                    .entity(panel)
                    .with_children(|panel| spawn_detail(panel, detail, amount, &icons));
            }
        }
        runtime.view.detail = detail;
    }
}

/// The section head of the table: the filters' options.
fn head_view(
    reads: &ShipsReads,
    rows: &[ShipRow],
    filter: &ShipFilter,
    has_offers: bool,
) -> HeadView {
    let mut stations: Vec<(Option<GeneratedBodyId>, String)> = vec![(None, "All".to_string())];
    stations.extend(
        reads
            .ledger_ids()
            .into_iter()
            .map(|id| (Some(id.clone()), reads.station_id_name(&id))),
    );
    let station_at = stations
        .iter()
        .position(|(id, _)| *id == filter.station)
        .unwrap_or(0);
    let mut states: Vec<String> = rows
        .iter()
        .filter(|row| !row.job.is_offer())
        .map(|row| row.state.to_string())
        .collect();
    states.sort();
    states.dedup();
    states.insert(0, "All".to_string());
    let state_at = filter
        .state
        .as_ref()
        .and_then(|word| states.iter().position(|each| each == word))
        .unwrap_or(0);
    HeadView {
        stations,
        station_at,
        job: filter.job,
        for_hire: has_offers,
        states,
        state_at,
    }
}

/// Fill the head's slot: the Station, Job and State selects. Job lists For
/// hire only while the docked station offers a worker.
fn spawn_head_slot(slot: &mut ChildSpawnerCommands, view: &HeadView) {
    slot.spawn(head_label("Station"));
    let stations: Vec<Option<GeneratedBodyId>> =
        view.stations.iter().map(|(id, _)| id.clone()).collect();
    slot.spawn((
        Name::new(SHIPS_STATION_FILTER),
        select_row(
            view.stations.iter().map(|(_, name)| name.clone()).collect(),
            view.station_at,
            MENU_POPUP_Z,
        ),
    ))
    .observe(
        move |change: On<SelectChanged>, mut runtime: ResMut<ShipsRuntime>| {
            if let Some(station) = stations.get(change.chosen) {
                runtime.filter.station.clone_from(station);
            }
        },
    );
    slot.spawn(head_label("Job"));
    let (jobs, job_at) = view.job_options();
    let labels = jobs.iter().map(|(_, label)| (*label).to_string()).collect();
    let jobs: Vec<ShipJobFilterType> = jobs.into_iter().map(|(job, _)| job).collect();
    slot.spawn((
        Name::new(SHIPS_JOB_FILTER),
        select_row(labels, job_at, MENU_POPUP_Z),
    ))
    .observe(
        move |change: On<SelectChanged>, mut runtime: ResMut<ShipsRuntime>| {
            if let Some(job) = jobs.get(change.chosen) {
                runtime.filter.job = *job;
            }
        },
    );
    slot.spawn(head_label("State"));
    let states: Vec<Option<String>> = view
        .states
        .iter()
        .enumerate()
        .map(|(at, word)| (at > 0).then(|| word.clone()))
        .collect();
    slot.spawn((
        Name::new(SHIPS_STATE_FILTER),
        select_row(view.states.clone(), view.state_at, MENU_POPUP_Z),
    ))
    .observe(
        move |change: On<SelectChanged>, mut runtime: ResMut<ShipsRuntime>| {
            if let Some(state) = states.get(change.chosen) {
                runtime.filter.state.clone_from(state);
            }
        },
    );
}

/// Spawn the table into its scroll container: the head, then `rows`.
fn spawn_table(
    scroll: &mut ChildSpawnerCommands,
    rows: &[ShipRow],
    picked: Option<&ShipKeyType>,
    sort: Option<TableSort>,
) {
    scroll
        .spawn((Name::new(SHIPS_TABLE), data_table(SHIP_COLUMNS, sort)))
        .observe(
            |change: On<TableSortChanged>, mut runtime: ResMut<ShipsRuntime>| {
                runtime.sort = Some(change.sort);
            },
        )
        .with_children(|table| {
            for row in rows {
                spawn_table_row(table, row, picked == Some(&row.key));
            }
        });
}

/// One table row: a cell per column. An offer reads muted: it is the docked
/// station's ship, not the player's. Nothing here reads the filter.
fn spawn_table_row(table: &mut ChildSpawnerCommands, row: &ShipRow, picked: bool) {
    let muted = row.job.is_offer();
    let mut entity = table.spawn((
        Name::new(row_name(row)),
        ShipsRow(row.key.clone()),
        table_row(),
        ButtonCueType::Owned,
    ));
    if picked {
        entity.insert(Selected);
    }
    if muted {
        entity.insert(TableRow { muted: true });
    }
    entity.observe(on_ships_row);
    let tag_tone = |tone: UiColorType| {
        if muted {
            UiColorType::TextSecondary
        } else {
            tone
        }
    };
    entity.with_children(|cells| {
        let cols = SHIP_COLUMNS;
        cells.spawn(table_cell(&cols[0])).with_children(|cell| {
            cell.spawn(cell_text(row.name.clone(), CellInkType::Body));
            for word in name_tags(row) {
                cell.spawn(tag(word, tag_tone(UiColorType::Accent)));
            }
        });
        cells.spawn(table_cell(&cols[1])).with_children(|cell| {
            let (word, tone) = station_tag(row);
            cell.spawn(tag(&word, tag_tone(tone)));
        });
        cells.spawn(table_cell(&cols[2])).with_children(|cell| {
            cell.spawn(tag(row.job.word(), tag_tone(job_tone(row.job))));
        });
        cells.spawn(table_cell(&cols[3])).with_children(|cell| {
            let mut chip = cell.spawn(state_chip(row.state, row.chip));
            // The chip spawns unpickable; the hover takes it and lets the
            // row press through.
            if let Some(hint) = &row.state_hint {
                chip.insert((
                    Tooltip(hint.clone()),
                    Pickable {
                        should_block_lower: false,
                        is_hoverable: true,
                    },
                ));
            }
        });
        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
            let (place, range) = where_cell(row);
            if range.is_empty() {
                cell.spawn(cell_text(place, CellInkType::Body));
            } else {
                cell.spawn((
                    value_unit_toned(place, range, UiColorType::TextBody),
                    CellInkType::Body,
                ));
            }
        });
        cells
            .spawn(table_cell(&cols[5]))
            .with_children(|cell| match cargo_cell(row) {
                Some((figure, unit)) => {
                    cell.spawn((
                        value_unit_toned(figure, unit, UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                }
                None => {
                    cell.spawn(muted_text("-"));
                }
            });
        cells
            .spawn(table_cell(&cols[6]))
            .with_children(|cell| match row.condition {
                Some(condition) => {
                    let tone = if muted {
                        UiColorType::TextSecondary
                    } else if condition < HULL_SHORT {
                        UiColorType::Danger
                    } else {
                        UiColorType::Text
                    };
                    spawn_condition(cell, condition, tone);
                }
                None => {
                    cell.spawn(muted_text("-"));
                }
            });
        cells
            .spawn(table_cell(&cols[7]))
            .with_children(|cell| match fee_cell(row) {
                Some((fee, short)) => {
                    let tone = if short {
                        UiColorType::Danger
                    } else {
                        UiColorType::TextBody
                    };
                    let mut figure = cell.spawn(value_unit_toned(fee, CR_UNIT, tone));
                    if !short {
                        figure.insert(CellInkType::Body);
                    }
                }
                None => {
                    cell.spawn(muted_text("-"));
                }
            });
    });
}

/// `value`, or `-` while it is empty.
pub(crate) fn dash(value: &str) -> String {
    if value.is_empty() {
        "-".to_string()
    } else {
        value.to_string()
    }
}

/// The `Name` of the table row of `row`: [`SHIPS_ROW_PREFIX`] and the
/// ship's name.
pub(crate) fn row_name(row: &ShipRow) -> String {
    format!("{SHIPS_ROW_PREFIX}{}", row.name)
}

/// The tags after a row's name: `Hired` for a hire, `Allies` for an offer
/// the station keeps for its allies.
pub(crate) fn name_tags(row: &ShipRow) -> Vec<&'static str> {
    [(row.hired, "Hired"), (row.allies_only(), "Allies")]
        .into_iter()
        .filter_map(|(shows, word)| shows.then_some(word))
        .collect()
}

/// The Where cell: the place, `-` for none, then how far from it, empty
/// when at it.
pub(crate) fn where_cell(row: &ShipRow) -> (String, &str) {
    if row.range.is_empty() {
        (dash(&row.place), "")
    } else {
        (row.place.clone(), &row.range)
    }
}

/// The Cargo cell's figure and unit; `None` for a hull with no hold, which
/// reads `-`.
pub(crate) fn cargo_cell(row: &ShipRow) -> Option<(String, &'static str)> {
    (row.capacity_g > 0).then(|| (cargo_text(row.cargo_g, row.capacity_g), "kg"))
}

/// An Integrity cell's percent: `87%`.
pub(crate) fn condition_text(condition: f32) -> String {
    format!("{:.0}%", condition * 100.0)
}

/// The unit of a Fee figure.
pub(crate) const CR_UNIT: &str = "cr";

/// The Fee cell's figure, `1,200`, and whether the payer is short of it;
/// `None` reads `-`.
pub(crate) fn fee_cell(row: &ShipRow) -> Option<(String, bool)> {
    row.fee.map(|(fee, short)| (cr_digits(fee), short))
}

/// The Station tag of `row` and its tone: an owned station in the nav tone,
/// another station dim, `Fleet` for a fleet ship, `None` with no station.
pub(crate) fn station_tag(row: &ShipRow) -> (String, UiColorType) {
    match (&row.station, &row.kind) {
        (Some(station), _) if station.owned.is_some() => (station.name.clone(), UiColorType::Nav),
        (Some(station), _) => (station.name.clone(), UiColorType::TextSecondary),
        (None, ShipRowKindType::Fleet { .. }) => ("Fleet".to_string(), UiColorType::Nav),
        (None, _) => ("None".to_string(), UiColorType::TextSecondary),
    }
}

/// The tone of a Job tag: a job in the info tone, Idle and None dim, an
/// offer's For hire in the accent.
fn job_tone(job: ShipJobType) -> UiColorType {
    match job {
        ShipJobType::Mine | ShipJobType::Trade | ShipJobType::Patrol | ShipJobType::Fleet => {
            UiColorType::Info
        }
        ShipJobType::Idle | ShipJobType::None => UiColorType::TextSecondary,
        ShipJobType::ForHire => UiColorType::Accent,
    }
}

/// The width of an Integrity cell's percent, `100%` whole, so every bar ends at
/// one place.
const CONDITION_FIGURE_W: f32 = 36.0;

/// An Integrity cell's bar and its percent after it, both in `tone`.
fn spawn_condition(cell: &mut ChildSpawnerCommands, condition: f32, tone: UiColorType) {
    cell.spawn((
        Node {
            flex_grow: 1.0,
            min_width: px(0),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_child(bar(condition, tone));
    cell.spawn((
        Node {
            width: px(CONDITION_FIGURE_W),
            flex_shrink: 0.0,
            justify_content: JustifyContent::FlexEnd,
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_child((
        text_toned(condition_text(condition), TextRole::Value, tone),
        TextLayout::new(Justify::Right, LineBreak::NoWrap),
        Pickable::IGNORE,
    ));
}

/// A dim cell word: a column with nothing to show.
fn muted_text(value: &str) -> impl Bundle {
    (
        text_toned(
            value.to_string(),
            TextRole::Body,
            UiColorType::TextSecondary,
        ),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Pickable::IGNORE,
    )
}

/// Raise `command` when the button is activated. For a deal whose handler
/// plays the result's cue ([`DealsRuntime`](crate::deals::DealsRuntime)), so
/// the press plays nothing.
pub(crate) fn raise<M: Message + Clone>(command: M) -> impl FnMut(On<Activate>, MessageWriter<M>) {
    move |_activate, mut writer| {
        writer.write(command.clone());
    }
}

/// Raise `command` and click when the button is activated. For a command
/// whose handler reports no result, so the press is its one cue.
pub(crate) fn raise_clicked<M: Message + Clone>(
    command: M,
) -> impl FnMut(On<Activate>, MessageWriter<M>, Option<Res<SoundBank<UiSfx>>>, Commands) {
    move |_activate, mut writer, bank, mut commands| {
        writer.write(command.clone());
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// Pick the clicked row.
fn on_ships_row(
    activate: On<Activate>,
    q_row: Query<&ShipsRow>,
    mut runtime: ResMut<ShipsRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(ShipsRow(key)) = q_row.get(activate.entity) else {
        return;
    };
    if runtime.picked.as_ref() != Some(key) {
        runtime.picked = Some(key.clone());
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// Wheel-scroll the viewport under the pointer: the table or the detail.
pub(crate) fn scroll_ships_pane(
    mut wheel: MessageReader<MouseWheel>,
    mut q_panel: Query<(&mut ScrollPosition, Option<&ComputedNode>, &Hovered), With<ShipsScroll>>,
) {
    let dy: f32 = wheel.read().map(|ev| wheel_delta(ev).y).sum();
    if dy == 0.0 {
        return;
    }
    for (mut scroll, node, hovered) in &mut q_panel {
        if hovered.get() {
            scroll.0.y = (scroll.0.y - dy).clamp(0.0, max_scroll_y(node));
        }
    }
}

/// Close the open option lists when the pane `pane` leaves the screen: a
/// list is its own root, so the pane's despawn does not take it.
pub(crate) fn close_pane_popups(
    pane: InterfacePaneType,
) -> impl FnMut(
    Commands,
    Res<State<PauseStates>>,
    Res<NovaOsCloseTransition>,
    Res<InterfacePaneType>,
    Query<Entity, With<PopupRoot>>,
    Local<bool>,
) {
    move |mut commands, pause, close, shown, roots, mut was_open| {
        let open = interface_shown(&pause, &close) && *shown == pane;
        if *was_open && !open {
            close_popups(&mut commands, &roots);
        }
        *was_open = open;
    }
}

/// Drives the Ships pane's table, detail and verbs.
pub(crate) struct ShipsPanePlugin;

impl Plugin for ShipsPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShipsRuntime>();
        app.init_resource::<HullInfoLine>();
        app.add_message::<FleetOrderCommand>();
        app.add_message::<HireDismissCommand>();
        app.add_message::<StationLedgerCommand>();
        app.add_systems(
            Update,
            (
                end_hull_info,
                sync_hull_info_header,
                scroll_ships_pane,
                submit_trade_targets,
                follow_parked_rename,
                update_ships_view.run_if(no_button_held),
                sync_credits,
                close_pane_popups(InterfacePaneType::Ships),
            )
                .chain()
                .in_set(ShipsPaneSystems),
        );
    }
}

/// Keep the pick on a hull parked at a frozen station as it is renamed: its
/// row is keyed by its name.
fn follow_parked_rename(
    mut renames: MessageReader<HullRenameCommand>,
    mut runtime: ResMut<ShipsRuntime>,
) {
    for rename in renames.read() {
        let (HullRenameTargetType::Parked { .. }, Some(ShipKeyType::Parked { name, .. })) =
            (&rename.target, runtime.picked.as_mut())
        else {
            continue;
        };
        rename.name.trim().clone_into(name);
    }
}

/// System set for the Ships pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShipsPaneSystems;
