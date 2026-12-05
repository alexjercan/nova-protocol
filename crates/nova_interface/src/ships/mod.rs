//! The TAB interface's Ships pane: every ship the player owns or hires on
//! one table, and the docked station's offers.
//!
//! The page splits into the table panel and the detail panel of the picked
//! row. The table lists, under the same columns for every filter (Ship,
//! Hull, Station, Job, State, Where, Cargo, Hull %, Fee, Repeat):
//!
//! - each ship on an owned station's books, live or frozen with its sector;
//! - each ship in the player's fleet, own or hired;
//! - each owned hull parked at a station, under that station;
//! - while docked at a living station that refits, its workers for hire,
//!   muted at the end. Their Job reads For hire and their Fee one shift's
//!   fee.
//!
//! A filter only picks which rows show: a row reads the same under every
//! filter. The section head holds the Station select, the Job filter and
//! the State select. One row is picked at a time ([`ShipsRuntime::picked`]);
//! a row no longer shown hands the pick to the first. Every verb is in the detail
//! panel (`detail`): Assignment first for every ship the player owns or
//! hires, Follow or an owned station, with Hold and Dock at under it on
//! Follow; Job and Repeat for a ship homed at a station, with a trader's
//! Trade targets (`targets`); Repeat and Dismiss for a hired one; Switch,
//! in the detail's head, for a fleet or owned ship docked to the player's or
//! at the player's station; and Hire for an offer, with Info (`hull_info`).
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
//! | `hull_info` | An offer's Info: the hull in the Hull pane's view, read-only. |

mod detail;
mod hull_info;
mod targets;
#[cfg(test)]
mod tests;
mod view;

use bevy::{
    input::mouse::MouseWheel,
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::{max_scroll_y, wheel_delta},
    theme::UiColorType,
};
use nova_world_base::prelude::{
    FleetOrderCommand, HullRenameCommand, HullRenameTargetType, StationLedgerCommand,
};

pub(crate) use self::{
    detail::*,
    hull_info::*,
    targets::{submit_trade_targets, TypingTarget},
    view::*,
};
pub use self::{
    hull_info::HULL_INFO_CLOSE,
    view::{ShipJobFilterType, ShipKeyType},
};
use crate::{
    icons::InterfaceIcons,
    pane::{interface_shown, InterfacePaneType},
    rename::{editing, RenameEdits, RenamePlaceType},
    terminal::NovaOsCloseTransition,
};

/// Glob-import surface: `use nova_interface::ships::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{
            MINE_DRAFT_HINT, SHIPS_DISMISS, SHIPS_DOCK, SHIPS_HIRE, SHIPS_HIRE_REPEAT,
            SHIPS_HIRE_TERMS_REPEAT, SHIPS_HOLD, SHIPS_HOME_PREFIX, SHIPS_INFO, SHIPS_ORE,
            SHIPS_ORE_LABEL, SHIPS_REPEAT, SHIPS_SWITCH, SHIPS_WORKER_JOB_PREFIX,
        },
        hull_info::HULL_INFO_CLOSE,
        targets::{
            SHIPS_TARGET_ADD, SHIPS_TARGET_ADD_ROW_PREFIX, SHIPS_TARGET_PREFIX,
            SHIPS_TARGET_REMOVE_PREFIX,
        },
        view::{ShipJobFilterType, ShipKeyType},
        ShipsRuntime, SHIPS_DETAIL, SHIPS_JOB_PREFIX, SHIPS_PANE, SHIPS_ROW_PREFIX,
        SHIPS_ROW_REPEAT_PREFIX, SHIPS_STATE_FILTER, SHIPS_STATION_FILTER, SHIPS_TABLE,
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

/// The name prefix of a table row's Repeat box; the ship's name follows.
pub const SHIPS_ROW_REPEAT_PREFIX: &str = "ShipsRowRepeat-";

/// The name prefix of a Job filter option; its label follows.
pub const SHIPS_JOB_PREFIX: &str = "ShipsJob-";

/// The name of the Station filter select.
pub const SHIPS_STATION_FILTER: &str = "ShipsStationFilter";

/// The name of the State filter select.
pub const SHIPS_STATE_FILTER: &str = "ShipsStateFilter";

/// The Ships table's columns, the same under every filter.
pub(crate) const SHIP_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Ship", ColumnWidthType::Share(15.0)).sortable(),
    TableColumn::new("Hull", ColumnWidthType::Share(9.0)).sortable(),
    TableColumn::new("Station", ColumnWidthType::Share(10.0)).sortable(),
    TableColumn::new("Job", ColumnWidthType::Share(8.0)).sortable(),
    TableColumn::new("State", ColumnWidthType::Share(12.0)).sortable(),
    TableColumn::new("Where", ColumnWidthType::Share(13.0)).sortable(),
    TableColumn::new("Cargo", ColumnWidthType::Share(9.0))
        .end()
        .sortable(),
    TableColumn::new("Hull %", ColumnWidthType::Share(9.0)).sortable(),
    TableColumn::new("Fee", ColumnWidthType::Share(8.0))
        .end()
        .sortable(),
    TableColumn::new("Repeat", ColumnWidthType::Share(7.0)),
];

/// Hull health under this fraction paints its bar in the danger ink.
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
    /// The Repeat box of an offer's Hire, read when Hire raises the deal.
    pub(crate) hire_repeat: bool,
    /// The station ship whose Mine opened a draft of its Ore select
    /// ([`ShipRow::mine_draftable`]). Lives only while that ship is the
    /// picked row and can still draft, and until the pane opens again, an
    /// Ore pick or a Job click; never saved.
    pub(crate) mine_draft: Option<GeneratedBodyId>,
    /// The parts last built.
    pub(crate) view: ShipsView,
}

impl Default for ShipsRuntime {
    fn default() -> Self {
        Self {
            picked: None,
            filter: ShipFilter::default(),
            sort: Some(TableSort::ascending(0)),
            hire_repeat: false,
            mine_draft: None,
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

/// A scrolling viewport of the pane: the table, the detail, or a trader's
/// Add item list in the detail.
#[derive(Component)]
pub(crate) struct ShipsScroll;

/// A table row: a click picks it.
#[derive(Component, Clone, Debug)]
struct ShipsRow(ShipKeyType);

/// Build the Ships pane body: the table panel and the detail panel.
pub(crate) fn ships_body(body: &mut ChildSpawnerCommands) {
    body.spawn((ShipsPaneMarker, Name::new(SHIPS_PANE), page_split()))
        .with_children(|split| {
            split
                .spawn((
                    Name::new("ShipsTablePanel"),
                    page_panel(Val::Auto, Overflow::clip()),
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
            split.spawn((
                ShipsDetail,
                ShipsScroll,
                Name::new(SHIPS_DETAIL),
                detail_panel(Overflow::scroll_y()),
                ScrollPosition::default(),
                Hovered::default(),
            ));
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
    (q_typing, q_rename): (TypingTarget, RenameEdits),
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
        runtime.mine_draft = None;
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
        runtime.hire_repeat = false;
    }
    runtime.picked.clone_from(&picked);
    let shown: Vec<ShipRow> = shown.into_iter().cloned().collect();
    let picked_row = picked
        .as_ref()
        .and_then(|key| shown.iter().find(|row| row.key == *key));
    // A draft ends when its ship is no longer picked or can no longer draft:
    // it took a job, its kept ore came back in reach or no ore is left.
    let drafting = picked_row.is_some_and(|row| {
        matches!(&row.kind, ShipRowKindType::Worker { worker, .. }
            if runtime.mine_draft.as_ref() == Some(worker))
            && row.mine_draftable()
    });
    if !drafting {
        runtime.mine_draft = None;
    }
    let detail = picked_row.map(|row| DetailView {
        row: row.clone(),
        hire_repeat: runtime.hire_repeat,
        mine_draft: drafting,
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
    // Rename.
    let same_ship = runtime.view.detail.as_ref().map(|shown| &shown.row.key)
        == detail.as_ref().map(|next| &next.row.key);
    let typing = !q_typing.is_empty() || (same_ship && editing(&q_rename, RenamePlaceType::Ships));
    if runtime.view.detail != detail && !typing {
        if let Ok(panel) = q_parts.p2().single() {
            commands.entity(panel).despawn_children();
            if let Some(detail) = &detail {
                commands
                    .entity(panel)
                    .with_children(|panel| spawn_detail(panel, detail, &icons));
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

/// Fill the head's slot: the Station select, the Job filter, the State
/// select.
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
    slot.spawn(segmented_container()).with_children(|seg| {
        for (job, label) in ShipJobFilterType::ALL {
            if job == ShipJobFilterType::ForHire && !view.for_hire {
                continue;
            }
            let mut option = seg.spawn((
                Name::new(format!("{SHIPS_JOB_PREFIX}{label}")),
                segmented_option_fit(label),
                ButtonCueType::Owned,
            ));
            if job == view.job {
                option.insert(Selected);
            }
            option.observe(
                move |_activate: On<Activate>,
                      mut runtime: ResMut<ShipsRuntime>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    if runtime.filter.job != job {
                        runtime.filter.job = job;
                        play_menu_select(&mut commands, bank.as_deref());
                    }
                },
            );
        }
    });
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
        Name::new(format!("{SHIPS_ROW_PREFIX}{}", row.name)),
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
            if row.allies_only() {
                cell.spawn(tag("Allies", tag_tone(UiColorType::Accent)));
            }
        });
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(dash(&row.hull.class), CellInkType::Body));
        cells
            .spawn(table_cell(&cols[2]))
            .with_children(|cell| match &row.station {
                Some(station) => {
                    let tone = if station.owned.is_some() {
                        UiColorType::Nav
                    } else {
                        UiColorType::TextSecondary
                    };
                    cell.spawn(tag(&station.name, tag_tone(tone)));
                }
                None => {
                    cell.spawn(muted_text("None"));
                }
            });
        cells.spawn(table_cell(&cols[3])).with_children(|cell| {
            if row.job.is_offer() {
                cell.spawn(tag(row.job.word(), tag_tone(UiColorType::Accent)));
            } else {
                cell.spawn(cell_text(row.job.word(), CellInkType::Body));
                if row.hired {
                    cell.spawn(tag("Hired", tag_tone(UiColorType::Accent)));
                }
            }
        });
        cells
            .spawn(table_cell(&cols[4]))
            .with_child(state_chip(row.state, row.chip));
        cells.spawn(table_cell(&cols[5])).with_children(|cell| {
            if row.range.is_empty() {
                cell.spawn(cell_text(dash(&row.place), CellInkType::Body));
            } else {
                cell.spawn((
                    value_unit_toned(row.place.clone(), &row.range, UiColorType::TextBody),
                    CellInkType::Body,
                ));
            }
        });
        cells.spawn(table_cell(&cols[6])).with_children(|cell| {
            let (value, unit) = mass_text(row.cargo_g);
            cell.spawn((
                value_unit_toned(value, unit, UiColorType::TextBody),
                CellInkType::Body,
            ));
        });
        cells
            .spawn(table_cell(&cols[7]))
            .with_children(|cell| match row.condition {
                Some(condition) => {
                    let tone = if muted {
                        UiColorType::TextSecondary
                    } else if condition < HULL_SHORT {
                        UiColorType::Danger
                    } else {
                        UiColorType::Text
                    };
                    cell.spawn(bar(condition, tone));
                }
                None => {
                    cell.spawn(muted_text("-"));
                }
            });
        cells
            .spawn(table_cell(&cols[8]))
            .with_children(|cell| match row.fee {
                Some((fee, short)) => {
                    let tone = if short {
                        UiColorType::Danger
                    } else {
                        UiColorType::TextBody
                    };
                    if row.job.is_offer() {
                        let mut figure = cell.spawn(value_unit_toned(cr_digits(fee), "cr", tone));
                        if !short {
                            figure.insert(CellInkType::Body);
                        }
                    } else if short {
                        cell.spawn(text_toned(cr_digits(fee), TextRole::Value, tone));
                    } else {
                        cell.spawn(cell_text(cr_digits(fee), CellInkType::Body));
                    }
                }
                None => {
                    cell.spawn(muted_text("-"));
                }
            });
        cells
            .spawn(table_cell(&cols[9]))
            .with_children(|cell| match row.repeat {
                Some(on) => {
                    let mut check = cell.spawn((
                        Name::new(format!("{SHIPS_ROW_REPEAT_PREFIX}{}", row.name)),
                        checkbox(on),
                        Button,
                        Hovered::default(),
                        ButtonCueType::Owned,
                    ));
                    observe_repeat(&mut check, &row.kind, on);
                }
                None => {
                    cell.spawn(muted_text("-"));
                }
            });
    });
}

/// `value`, or `-` while it is empty.
fn dash(value: &str) -> String {
    if value.is_empty() {
        "-".to_string()
    } else {
        value.to_string()
    }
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

/// Make `check` flip the Repeat of the ship `kind` stands for: its station
/// run's or its hire's.
pub(crate) fn observe_repeat(check: &mut EntityCommands, kind: &ShipRowKindType, on: bool) {
    match kind {
        ShipRowKindType::Worker {
            station, worker, ..
        } => {
            check.observe(raise_clicked(StationLedgerCommand::Repeat {
                station: station.clone(),
                worker: worker.clone(),
                on: !on,
            }));
        }
        ShipRowKindType::Fleet { ship, .. } => {
            check.observe(raise_clicked(HireContractCommand {
                escort: *ship,
                order: HireOrderType::Repeat(!on),
            }));
        }
        _ => {}
    }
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

/// Wheel-scroll the viewport under the pointer: the table, the detail, or
/// a trader's Add item list. The list stands inside the detail. A list that
/// overflows takes the wheel over it, even at its end, so the detail around
/// it stays put; a list that fits passes the wheel to the detail, so it is
/// no dead spot in a detail that still scrolls.
pub(crate) fn scroll_ships_pane(
    mut wheel: MessageReader<MouseWheel>,
    mut q_panel: Query<
        (
            &mut ScrollPosition,
            Option<&ComputedNode>,
            &Hovered,
            Has<ShipsDetail>,
        ),
        With<ShipsScroll>,
    >,
) {
    let dy: f32 = wheel.read().map(|ev| wheel_delta(ev).y).sum();
    if dy == 0.0 {
        return;
    }
    // The detail is hovered too while the pointer is over the list in it.
    let inner = q_panel
        .iter()
        .any(|(_, node, hovered, detail)| hovered.get() && !detail && max_scroll_y(node) > 0.0);
    for (mut scroll, node, hovered, detail) in &mut q_panel {
        if !hovered.get() || (inner && detail) {
            continue;
        }
        scroll.0.y = (scroll.0.y - dy).clamp(0.0, max_scroll_y(node));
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
        app.add_message::<HireContractCommand>();
        app.add_message::<StationLedgerCommand>();
        app.add_systems(
            Update,
            (
                end_hull_info,
                sync_hull_info_header,
                scroll_ships_pane,
                submit_trade_targets,
                follow_parked_rename,
                update_ships_view,
                span_ships_rename_title,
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
