//! The TAB interface's Production pane: every production slot of every
//! station the player owns, on one table, from anywhere.
//!
//! The page splits into the table panel and the detail panel of the picked
//! row. The table lists one row per slot, station then slot order, under the
//! same columns for every filter (Station, #, Recipe, State, an unlabeled
//! column that continues the State, Progress, Time left), then a `+` row per
//! station the Station select shows: the station, the slot it buys next and
//! its price. A press arms the buy and spends nothing: the end of the row
//! then holds an accept and an X, and only the accept or a second press on
//! the armed row buys the slot ([`StationLedgerCommand::BuySlot`] at the
//! armed price, which the ledger refuses if the price has changed), after it
//! reads the station's next slot, its price and the balance again and finds
//! them as armed. Esc, the X, any other button, a pane switch, closing the
//! interface, a change of the slot or the price and a balance short of it
//! disarm it ([`ProductionRuntime::armed`]). The row is dim and takes no
//! press while the player's balance is short of the price, and a station
//! whose next price does not fit in a `u32` of credits has none. The `+`
//! rows stay last under every sort and State filter. A Running slot fills its
//! bar and counts down its batch; a Blocked slot names in red, beside its
//! State, the first input its station's cargo is short of, or full cargo; an
//! Empty slot reads Idle. The section head holds the Station select and the
//! State filter. One row is picked at a time ([`ProductionRuntime::picked`]);
//! a row no longer shown hands the pick to the first.
//!
//! Every slot verb is in the detail panel (`detail`), above the slot's recipe
//! card: on an empty slot the table of the recipes its station runs, else the
//! recipe's name and Stop ([`StationLedgerCommand::Make`]), so a recipe
//! changes only by Stop and a new pick. A slot takes its station's stock only
//! and never uses the ship's Craft queue.
//!
//! The books of every owned station settle each time the pane opens. Each
//! frame [`update_production_view`] reads the slots and rebuilds the head,
//! the table or the detail only where its part changed; [`sync_slot_runs`]
//! moves the bars, the time left and the card's arrow in place between
//! rebuilds.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `view` | The rows, read live or frozen, the filter, the sort and the pick. |
//! | `detail` | The picked slot's detail panel and its verbs, and the slot buy. |

mod detail;
#[cfg(test)]
mod tests;
mod view;

use bevy::{
    input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui::InteractionDisabled,
    ui_widgets::Activate,
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, screen::drive_wheel_scroll, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

pub use self::view::{SlotKey, SlotStateType};
pub(crate) use self::{detail::*, view::*};
use crate::{
    icons::InterfaceIcons,
    inventory::category_color,
    pane::{interface_shown, InterfacePaneType},
    ships::close_pane_popups,
    stations::StationsReads,
    terminal::NovaOsCloseTransition,
};

/// Glob-import surface: `use nova_interface::production::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{
            PRODUCTION_BUY_CANCEL, PRODUCTION_BUY_CONFIRM, PRODUCTION_HEAD_STATE,
            PRODUCTION_RECIPE_NAME, PRODUCTION_RECIPE_ROW_PREFIX, PRODUCTION_STOP,
        },
        view::{SlotKey, SlotStateType},
        ProductionRuntime, PRODUCTION_ADD_SLOT_PREFIX, PRODUCTION_DETAIL, PRODUCTION_PANE,
        PRODUCTION_ROW_PREFIX, PRODUCTION_STATE_PREFIX, PRODUCTION_STATION_FILTER,
        PRODUCTION_TABLE,
    };
}

/// The name of the Production pane's body.
pub const PRODUCTION_PANE: &str = "ProductionPane";

/// The name of the Production table.
pub const PRODUCTION_TABLE: &str = "ProductionTable";

/// The name of the Production detail panel.
pub const PRODUCTION_DETAIL: &str = "ProductionDetail";

/// The name prefix of a table row; `<station>-<slot>` follows, the slot
/// from 1.
pub const PRODUCTION_ROW_PREFIX: &str = "ProductionRow-";

/// The name prefix of a station's `+` add-slot row; the station id follows.
pub const PRODUCTION_ADD_SLOT_PREFIX: &str = "ProductionAddSlot-";

/// The name of the Station filter select.
pub const PRODUCTION_STATION_FILTER: &str = "ProductionStationFilter";

/// The name prefix of a State filter option; its word follows.
pub const PRODUCTION_STATE_PREFIX: &str = "ProductionState-";

/// The Production table's columns, the same under every filter.
pub(crate) const SLOT_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Station", ColumnWidthType::Share(11.0)).sortable(),
    TableColumn::new("#", ColumnWidthType::Px(36.0)),
    TableColumn::new("Recipe", ColumnWidthType::Share(30.0)).sortable(),
    TableColumn::new("State", ColumnWidthType::Px(90.0)).sortable(),
    // A Blocked slot's missing input, unlabeled so it reads on from State.
    TableColumn::new("", ColumnWidthType::Share(16.0)),
    TableColumn::new("Progress", ColumnWidthType::Px(150.0)),
    TableColumn::new("Time left", ColumnWidthType::Px(90.0)).end(),
];

/// The Production pane's state that outlives its body.
#[derive(Resource, Debug)]
pub struct ProductionRuntime {
    /// The picked row. `None`, or a row no longer shown, picks the first.
    pub picked: Option<SlotKey>,
    /// The filter over the rows.
    pub(crate) filter: ProductionFilter,
    /// The table's sort.
    pub(crate) sort: Option<TableSort>,
    /// The slot buy a `+` row's press armed, as that row read: the accept
    /// buys it only while the station's live row still reads the same.
    pub(crate) armed: Option<AddSlotRow>,
    /// The parts last built.
    pub(crate) view: ProductionView,
}

impl Default for ProductionRuntime {
    fn default() -> Self {
        Self {
            picked: None,
            filter: ProductionFilter::default(),
            sort: Some(TableSort::ascending(0)),
            armed: None,
            view: ProductionView::default(),
        }
    }
}

impl ProductionRuntime {
    /// Show only the slots of `station` (every station for `None`) in any
    /// state, and pick the first.
    pub fn show(&mut self, station: Option<GeneratedBodyId>) {
        self.filter = ProductionFilter {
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
    pub(crate) state: Option<SlotStateType>,
}

/// The head, the table and the detail, as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ProductionView {
    /// The body the parts were built into: a body rebuilt in one frame
    /// (a pane set again) holds none of them.
    pub(crate) body: Option<Entity>,
    pub(crate) head: Option<HeadView>,
    pub(crate) table: Option<(
        Vec<SlotRow>,
        Option<SlotKey>,
        Option<TableSort>,
        Vec<AddSlotRow>,
        Option<GeneratedBodyId>,
    )>,
    pub(crate) detail: Option<SlotDetail>,
}

/// The Production pane's body.
#[derive(Component)]
pub(crate) struct ProductionPaneMarker;

/// The table panel's section head.
#[derive(Component)]
pub(crate) struct ProductionHead;

/// The scrolling container the table rebuilds into.
#[derive(Component)]
pub(crate) struct ProductionTableScroll;

/// The detail panel.
#[derive(Component)]
pub(crate) struct ProductionDetail;

/// A scrolling viewport of the pane: the table or the detail.
#[derive(Component)]
pub(crate) struct ProductionScroll;

/// A table row: a click picks it.
#[derive(Component, Clone, Debug)]
struct ProductionRow(SlotKey);

/// A row's Progress bar, moved in place by [`sync_slot_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct SlotBar(SlotKey);

/// A row's Time left figure, written in place by [`sync_slot_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct SlotLeft(SlotKey);

/// The slot whose card the detail panel shows, for [`sync_slot_runs`].
#[derive(Component, Clone, Debug)]
pub(crate) struct SlotCard(SlotKey);

/// Build the Production pane body: the table panel and the detail panel.
pub(crate) fn production_body(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ProductionPaneMarker,
        Name::new(PRODUCTION_PANE),
        page_split(),
    ))
    .with_children(|split| {
        split
            .spawn((
                Name::new("ProductionTablePanel"),
                page_panel(Val::Auto, Overflow::clip()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    ProductionHead,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.0,
                        ..default()
                    },
                ));
                panel.spawn((
                    ProductionTableScroll,
                    ProductionScroll,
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
            ProductionDetail,
            ProductionScroll,
            Name::new(PRODUCTION_DETAIL),
            detail_panel(Overflow::scroll_y()),
            ScrollPosition::default(),
            Hovered::default(),
        ));
    });
}

/// Read the slots, settle the books on open, and rebuild the head, the
/// table and the detail where their part changed.
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_production_view(
    mut commands: Commands,
    reads: StationsReads,
    mut runtime: ResMut<ProductionRuntime>,
    (pause, close, pane, icons): (
        Res<State<PauseStates>>,
        Res<NovaOsCloseTransition>,
        Res<InterfacePaneType>,
        Res<InterfaceIcons>,
    ),
    mut settle: MessageWriter<StationLedgerCommand>,
    mut q_parts: ParamSet<(
        Query<Entity, With<ProductionHead>>,
        Query<Entity, With<ProductionTableScroll>>,
        Query<Entity, With<ProductionDetail>>,
    )>,
    mut was_open: Local<bool>,
) {
    let open = interface_shown(&pause, &close) && *pane == InterfacePaneType::Production;
    let Ok(head) = q_parts.p0().single() else {
        // A pane switch or a close despawns the body before this runs, so
        // the armed buy disarms here.
        *was_open = false;
        runtime.armed = None;
        runtime.view = ProductionView::default();
        return;
    };
    if runtime.view.body != Some(head) {
        runtime.view = ProductionView {
            body: Some(head),
            ..default()
        };
    }
    if open && !*was_open {
        for station in reads.ships.ledger_ids() {
            settle.write(StationLedgerCommand::Settle { station });
        }
    }
    *was_open = open;
    let runtime = &mut *runtime;
    let rows = reads.slot_rows();
    let stations = reads.slot_stations();
    if runtime
        .filter
        .station
        .as_ref()
        .is_some_and(|station| !stations.iter().any(|(id, _)| id == station))
    {
        runtime.filter.station = None;
    }
    let mut adds = reads.add_slot_rows();
    adds.retain(|add| {
        runtime
            .filter
            .station
            .as_ref()
            .is_none_or(|station| add.station == *station)
    });
    // A buy armed for a slot, a price or a balance that no longer holds, or
    // for a station the filter hides, disarms; so does leaving the pane.
    if runtime
        .armed
        .as_ref()
        .is_some_and(|armed| !open || !adds.contains(armed))
    {
        runtime.armed = None;
    }
    let shown = shown_rows(&rows, &runtime.filter, runtime.sort);
    let picked = picked_row(&shown, runtime.picked.as_ref());
    runtime.picked.clone_from(&picked);
    let head_view = head_view(&stations, &runtime.filter);
    let shown: Vec<SlotRow> = shown.into_iter().cloned().collect();
    let detail = picked
        .as_ref()
        .and_then(|key| shown.iter().find(|row| row.key == *key))
        .and_then(|row| reads.slot_detail(row));
    if runtime.view.head.as_ref() != Some(&head_view) {
        commands.entity(head).despawn_children();
        commands.entity(head).with_children(|head| {
            spawn_block_header(head, "Production", "", |slot| {
                spawn_head_slot(slot, &head_view);
            });
        });
        runtime.view.head = Some(head_view);
    }
    let runs = reads.slot_runs();
    let run_of = |key: &SlotKey| {
        runs.iter()
            .find(|(each, _)| each == key)
            .map(|(_, run)| *run)
            .unwrap_or_default()
    };
    let armed_station = runtime.armed.as_ref().map(|armed| armed.station.clone());
    let table = (shown, picked, runtime.sort, adds, armed_station);
    if runtime.view.table.as_ref() != Some(&table) {
        if let Ok(scroll) = q_parts.p1().single() {
            commands.entity(scroll).despawn_children();
            commands.entity(scroll).with_children(|scroll| {
                spawn_table(
                    scroll,
                    (&table.0, &table.3),
                    (table.1.as_ref(), table.4.as_ref()),
                    table.2,
                    &run_of,
                    &icons,
                );
            });
        }
        runtime.view.table = Some(table);
    }
    if runtime.view.detail != detail {
        if let Ok(panel) = q_parts.p2().single() {
            commands.entity(panel).despawn_children();
            if let Some(detail) = &detail {
                let key = detail.row.key.clone();
                let run = run_of(&key);
                commands.entity(panel).insert(SlotCard(key));
                commands
                    .entity(panel)
                    .with_children(|panel| spawn_detail(panel, detail, &run, &icons));
            }
        }
        runtime.view.detail = detail;
    }
}

/// The section head of the table: the filters' options.
fn head_view(stations: &[(GeneratedBodyId, String)], filter: &ProductionFilter) -> HeadView {
    let mut options: Vec<(Option<GeneratedBodyId>, String)> = vec![(None, "All".to_string())];
    options.extend(
        stations
            .iter()
            .map(|(id, name)| (Some(id.clone()), name.clone())),
    );
    let station_at = options
        .iter()
        .position(|(id, _)| *id == filter.station)
        .unwrap_or(0);
    HeadView {
        stations: options,
        station_at,
        state: filter.state,
    }
}

/// Fill the head's slot: the Station select and the State filter.
fn spawn_head_slot(slot: &mut ChildSpawnerCommands, view: &HeadView) {
    slot.spawn(head_label("Station"));
    let stations: Vec<Option<GeneratedBodyId>> =
        view.stations.iter().map(|(id, _)| id.clone()).collect();
    slot.spawn((
        Name::new(PRODUCTION_STATION_FILTER),
        select_row(
            view.stations.iter().map(|(_, name)| name.clone()).collect(),
            view.station_at,
            MENU_POPUP_Z,
        ),
    ))
    .observe(
        move |change: On<SelectChanged>, mut runtime: ResMut<ProductionRuntime>| {
            if let Some(station) = stations.get(change.chosen) {
                runtime.filter.station.clone_from(station);
            }
        },
    );
    slot.spawn(head_label("State"));
    slot.spawn(segmented_container()).with_children(|seg| {
        let options = std::iter::once((None, "All")).chain(
            SlotStateType::ALL
                .into_iter()
                .map(|(state, word)| (Some(state), word)),
        );
        for (state, label) in options {
            let mut option = seg.spawn((
                Name::new(format!("{PRODUCTION_STATE_PREFIX}{label}")),
                segmented_option_fit(label),
                ButtonCueType::Owned,
            ));
            if state == view.state {
                option.insert(Selected);
            }
            option.observe(
                move |_activate: On<Activate>,
                      mut runtime: ResMut<ProductionRuntime>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    if runtime.filter.state != state {
                        runtime.filter.state = state;
                        play_menu_select(&mut commands, bank.as_deref());
                    }
                },
            );
        }
    });
}

/// Spawn the table into its scroll container: the head, then `rows` with the
/// `picked` one selected, then the `+` rows `adds`, the `armed` station's one
/// with its accept and X.
fn spawn_table(
    scroll: &mut ChildSpawnerCommands,
    (rows, adds): (&[SlotRow], &[AddSlotRow]),
    (picked, armed): (Option<&SlotKey>, Option<&GeneratedBodyId>),
    sort: Option<TableSort>,
    run_of: &dyn Fn(&SlotKey) -> SlotRun,
    icons: &InterfaceIcons,
) {
    scroll
        .spawn((Name::new(PRODUCTION_TABLE), data_table(SLOT_COLUMNS, sort)))
        .observe(
            |change: On<TableSortChanged>, mut runtime: ResMut<ProductionRuntime>| {
                runtime.sort = Some(change.sort);
            },
        )
        .with_children(|table| {
            for row in rows {
                spawn_table_row(
                    table,
                    row,
                    picked == Some(&row.key),
                    &run_of(&row.key),
                    icons,
                );
            }
            for add in adds {
                spawn_add_slot_row(table, add, armed == Some(&add.station));
            }
        });
}

/// One station's `+` row: the station, `+`, Buy slot, and its price under
/// State, as the Stations pane writes it, red while the balance is short. A
/// press arms the buy and spends nothing; while `armed`, the row ends in an
/// accept, lit at rest, and an X, and a second press on the row buys as the
/// accept does. A row the balance does not cover is dim and takes no press.
fn spawn_add_slot_row(table: &mut ChildSpawnerCommands, add: &AddSlotRow, armed: bool) {
    let mut entity = table.spawn((
        Name::new(format!("{PRODUCTION_ADD_SLOT_PREFIX}{}", add.station)),
        table_row(),
        ButtonCueType::Owned,
    ));
    entity.with_children(|cells| {
        let cols = SLOT_COLUMNS;
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(tag(&add.name, UiColorType::Nav));
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text("+", CellInkType::Body));
        cells.spawn(table_cell(&cols[2])).with_child(cell_text(
            format!("Buy slot {}", add.slot + 1),
            CellInkType::Body,
        ));
        cells
            .spawn(table_cell(&cols[3]))
            .with_child(value_unit_toned(
                cr_digits(u64::from(add.price_cr)),
                "cr",
                if add.affordable {
                    UiColorType::TextBody
                } else {
                    UiColorType::Danger
                },
            ));
        for col in &cols[4..6] {
            cells.spawn(table_cell(col));
        }
        cells.spawn(table_cell(&cols[6])).with_children(|cell| {
            if !armed {
                return;
            }
            cell.spawn((
                Name::new(PRODUCTION_BUY_CONFIRM),
                icon_button(IconButtonType::Confirm, CHECK_GLYPH, "Confirm"),
                ButtonCueType::Owned,
                IconButtonArmed,
            ))
            .observe(on_buy_slot_confirm);
            // Any press but the accept or a `+` row disarms, so the X needs
            // no handler of its own.
            cell.spawn((
                Name::new(PRODUCTION_BUY_CANCEL),
                icon_button(IconButtonType::Dismiss, CLOSE_GLYPH, "Cancel"),
                ButtonCueType::Back,
            ));
        });
    });
    if !add.affordable {
        entity.insert((TableRow { muted: true }, InteractionDisabled));
        return;
    }
    let add = add.clone();
    entity.observe(
        move |_activate: On<Activate>,
              reads: StationsReads,
              mut runtime: ResMut<ProductionRuntime>,
              mut writer: MessageWriter<StationLedgerCommand>,
              bank: Option<Res<SoundBank<UiSfx>>>,
              mut commands: Commands| {
            // The second press confirms here, not only through the accept:
            // a quick double press can land before the accept spawns.
            if runtime
                .armed
                .as_ref()
                .is_some_and(|armed| armed.station == add.station)
            {
                buy_armed_slot(
                    &reads,
                    &mut runtime,
                    &mut writer,
                    bank.as_deref(),
                    &mut commands,
                );
                return;
            }
            runtime.armed = Some(add.clone());
            play_menu_select(&mut commands, bank.as_deref());
        },
    );
}

/// Disarm the slot buy when the player presses any button but its accept
/// or a `+` row, which arms its own station's buy.
pub(crate) fn disarm_slot_buy_on_other_press(
    activate: On<Activate>,
    q_names: Query<&Name>,
    mut runtime: ResMut<ProductionRuntime>,
) {
    if runtime.armed.is_none() {
        return;
    }
    let keeps = q_names.get(activate.entity).is_ok_and(|name| {
        name.as_str() == PRODUCTION_BUY_CONFIRM || name.starts_with(PRODUCTION_ADD_SLOT_PREFIX)
    });
    if !keeps {
        runtime.armed = None;
    }
}

/// The name of `row`'s table row.
pub(crate) fn row_name(row: &SlotRow) -> String {
    format!(
        "{PRODUCTION_ROW_PREFIX}{}-{}",
        row.station,
        row.key.slot + 1
    )
}

/// A Blocked slot's missing input, or full cargo, in red on one line: the
/// cell that continues its State, here and in the Stations pane.
pub(crate) fn missing_input(item: &str) -> impl Bundle {
    (
        text_toned(item.to_owned(), TextRole::Body, UiColorType::Danger),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Pickable::IGNORE,
    )
}

/// One table row: a cell per column.
fn spawn_table_row(
    table: &mut ChildSpawnerCommands,
    row: &SlotRow,
    picked: bool,
    run: &SlotRun,
    icons: &InterfaceIcons,
) {
    let mut entity = table.spawn((
        Name::new(row_name(row)),
        ProductionRow(row.key.clone()),
        table_row(),
        ButtonCueType::Owned,
    ));
    if picked {
        entity.insert(Selected);
    }
    let empty = row.recipe.is_none();
    if empty {
        entity.insert(TableRow { muted: true });
    }
    entity.observe(on_production_row);
    entity.with_children(|cells| {
        let cols = SLOT_COLUMNS;
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(tag(&row.station, UiColorType::Nav));
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text((row.key.slot + 1).to_string(), CellInkType::Dim));
        cells
            .spawn(table_cell(&cols[2]))
            .with_children(|cell| match &row.recipe {
                Some(recipe) => {
                    cell.spawn(cell_icon(
                        icons.category(recipe.category),
                        category_color(recipe.category),
                    ));
                    cell.spawn(cell_text(recipe.name.clone(), CellInkType::Body));
                }
                None => {
                    cell.spawn(cell_text(EMPTY, CellInkType::Dim));
                }
            });
        cells
            .spawn(table_cell(&cols[3]))
            .with_child(state_chip(row.state.word(), row.state.chip()));
        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
            if let Some(item) = &row.missing {
                cell.spawn(missing_input(item));
            }
        });
        cells.spawn(table_cell(&cols[5])).with_children(|cell| {
            if !empty {
                cell.spawn((
                    SlotBar(row.key.clone()),
                    bar(run.progress, UiColorType::Text),
                ));
            }
        });
        cells
            .spawn(table_cell(&cols[6]))
            .with_children(|cell| match run.left_secs {
                Some(left) if row.state == SlotStateType::Running => {
                    cell.spawn((
                        SlotLeft(row.key.clone()),
                        value_unit_toned(left.to_string(), "s", UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                }
                _ => {
                    cell.spawn(cell_text("-", CellInkType::Dim));
                }
            });
    });
}

/// Move each row's bar and time left, and the detail card's arrow, to the
/// slot's run now: they move every frame and a rebuild would drop an open
/// select list.
pub(crate) fn sync_slot_runs(
    reads: StationsReads,
    mut q_bars: Query<(&SlotBar, &mut Bar)>,
    mut q_left: Query<(&SlotLeft, &mut Text), Without<RecipeArrowOver>>,
    q_card: Query<&SlotCard>,
    mut q_arrow: Query<&mut RecipeArrow>,
    mut q_over: Query<&mut Text, With<RecipeArrowOver>>,
) {
    if q_bars.is_empty() && q_left.is_empty() && q_card.is_empty() {
        return;
    }
    let runs = reads.slot_runs();
    let run_of = |key: &SlotKey| {
        runs.iter()
            .find(|(each, _)| each == key)
            .map(|(_, run)| *run)
    };
    for (SlotBar(key), mut bar) in &mut q_bars {
        if let Some(run) = run_of(key) {
            if bar.0 != run.progress {
                bar.0 = run.progress;
            }
        }
    }
    for (SlotLeft(key), mut text) in &mut q_left {
        if let Some(left) = run_of(key).and_then(|run| run.left_secs) {
            let want = left.to_string();
            if text.0 != want {
                text.0 = want;
            }
        }
    }
    let Some(run) = q_card.iter().next().and_then(|SlotCard(key)| run_of(key)) else {
        return;
    };
    let progress = run.left_secs.map(|_| run.progress);
    for mut arrow in &mut q_arrow {
        if arrow.progress != progress {
            arrow.progress = progress;
        }
    }
    let over = arrow_words(&run);
    for mut text in &mut q_over {
        if text.0 != over {
            text.0.clone_from(&over);
        }
    }
}

/// Pick the clicked row.
fn on_production_row(
    activate: On<Activate>,
    q_row: Query<&ProductionRow>,
    mut runtime: ResMut<ProductionRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(ProductionRow(key)) = q_row.get(activate.entity) else {
        return;
    };
    if runtime.picked.as_ref() != Some(key) {
        runtime.picked = Some(key.clone());
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// Wheel-scroll the table or the detail while the pointer is over it.
pub(crate) fn scroll_production_pane(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<ProductionScroll>,
    >,
) {
    if !q_panel
        .iter()
        .any(|(_, _, hovered)| hovered.is_some_and(Hovered::get))
    {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_panel);
}

/// Drives the Production pane's table, detail and verbs.
pub(crate) struct ProductionPanePlugin;

impl Plugin for ProductionPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProductionRuntime>();
        app.add_message::<StationLedgerCommand>();
        app.add_observer(disarm_slot_buy_on_other_press);
        app.add_systems(
            Update,
            (
                scroll_production_pane,
                update_production_view,
                sync_slot_runs,
                close_pane_popups(InterfacePaneType::Production),
            )
                .chain()
                .in_set(ProductionPaneSystems),
        );
    }
}

/// System set for the Production pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProductionPaneSystems;
