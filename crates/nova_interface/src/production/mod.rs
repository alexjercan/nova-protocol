//! The TAB interface's Production pane: every production slot of every
//! station the player owns, on one table, from anywhere.
//!
//! The page splits into the table panel and the detail panel of the picked
//! row. The table lists one row per slot, station then slot order, under the
//! same columns for every filter (Station, #, Recipe, State, an unlabeled
//! column that continues the State, Time left), then a `+` row per
//! station the Station select shows: the station, the slot it buys next and
//! its price. One press arms the buy and a second buys
//! ([`slot_buy`](crate::slot_buy)). The row is dim and takes no press while
//! the player's balance is short of the price, and a station whose next
//! price does not fit in a `u32` of credits has none. The `+` rows stay last
//! under every sort and State filter. A Running slot fills its time-left bar
//! and counts down its batch; a Blocked slot holds its bar, muted with no
//! time, and names in red, beside its State, the first input its station's
//! cargo is short of, or full cargo; an Empty slot reads Idle. The section
//! head holds the Station select and the State filter. One row is picked at
//! a time ([`ProductionRuntime::picked`]); a row no longer shown hands the
//! pick to the first.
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
//! moves the time-left bars and the card's arrow in place between rebuilds.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `view` | The rows, read live or frozen, the filter, the sort and the pick. |
//! | `detail` | The picked slot's detail panel and its verbs. |
//! | `observe` | The pane's block of the channel player view, read off what the pane built. |

mod detail;
mod observe;
mod view;

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, screen::drive_wheel_scroll, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

pub use self::view::{SlotKey, SlotStateType};
pub(crate) use self::{
    detail::*,
    observe::{observe_production, slot_view},
    view::*,
};
use crate::{
    craft::authored_recipe,
    icons::InterfaceIcons,
    inventory::item_card,
    pane::{interface_shown, no_button_held, InterfacePaneType},
    price::ItemPriceType,
    ships::close_pane_popups,
    slot_buy::{spawn_add_slot_row, AddSlotRow, SlotBuyRuntime},
    stations::StationsReads,
    terminal::NovaOsCloseTransition,
};

/// Glob-import surface: `use nova_interface::production::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{
            PRODUCTION_HEAD_STATE, PRODUCTION_RECIPE_NAME, PRODUCTION_RECIPE_ROW_PREFIX,
            PRODUCTION_STOP,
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

/// The name prefix of a station's `+` add-slot row; the station's name
/// follows.
pub const PRODUCTION_ADD_SLOT_PREFIX: &str = "ProductionAddSlot-";

/// The name of the Station filter select.
pub const PRODUCTION_STATION_FILTER: &str = "ProductionStationFilter";

/// The name prefix of a State filter option; its word follows.
pub const PRODUCTION_STATE_PREFIX: &str = "ProductionState-";

/// The Production table's columns, the same under every filter.
pub(crate) const SLOT_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Station", ColumnWidthType::Share(11.0))
        .sortable()
        .narrow(ColumnWidthType::Share(18.0)),
    TableColumn::new("#", ColumnWidthType::Px(36.0)).wide_only(),
    TableColumn::new("Recipe", ColumnWidthType::Share(30.0)).sortable(),
    TableColumn::new("State", ColumnWidthType::Px(90.0)).sortable(),
    // A Blocked slot's missing input, unlabeled so it reads on from State.
    TableColumn::new("", ColumnWidthType::Share(16.0)).wide_only(),
    // The batch's bar and its time left, as one time-left bar.
    TableColumn::new("Time left", ColumnWidthType::Px(240.0))
        .end()
        .narrow(ColumnWidthType::Px(100.0)),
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
    /// The parts last built.
    pub(crate) view: ProductionView,
    /// Each configured slot's run, read this frame: the time-left bars and
    /// the card's arrow move to it in place.
    pub(crate) runs: Vec<(SlotKey, SlotRun)>,
}

impl Default for ProductionRuntime {
    fn default() -> Self {
        Self {
            picked: None,
            filter: ProductionFilter::default(),
            sort: Some(TableSort::ascending(0)),
            view: ProductionView::default(),
            runs: Vec::new(),
        }
    }
}

impl ProductionRuntime {
    /// The run read this frame of slot `key` while it still runs `recipe`.
    pub(crate) fn run_of(&self, key: &SlotKey, recipe: &RecipeDesignId) -> Option<&SlotRun> {
        self.runs
            .iter()
            .find(|(each, run)| each == key && run.recipe == *recipe)
            .map(|(_, run)| run)
    }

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
    pub(crate) detail: Option<(SlotDetail, Option<CraftTiming>)>,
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

/// A row's time-left bar, moved in place by [`sync_slot_runs`].
#[derive(Component, Clone, Debug)]
struct SlotBar(SlotKey, RecipeDesignId);

/// The recipe and timing built into the detail card, for [`sync_slot_runs`].
#[derive(Component)]
struct SlotCard(SlotKey, RecipeDesignId, CraftTiming);

/// Build the Production pane body: the table panel and the detail panel.
pub(crate) fn production_body(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ProductionPaneMarker,
        Name::new(PRODUCTION_PANE),
        page_split(),
        NarrowFitType::Stack {
            gap: metrics::GAP_XL,
        },
    ))
    .with_children(|split| {
        split
            .spawn((
                Name::new("ProductionTablePanel"),
                page_panel(Val::Auto, Overflow::clip()),
                NarrowFitType::Tight,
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
        split
            .spawn((
                ProductionDetail,
                ProductionScroll,
                Name::new(PRODUCTION_DETAIL),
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

/// Read the slots, settle the books on open, and rebuild the head, the
/// table and the detail where their part changed.
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_production_view(
    mut commands: Commands,
    reads: StationsReads,
    (mut runtime, mut slot_buy): (ResMut<ProductionRuntime>, ResMut<SlotBuyRuntime>),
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
        slot_buy.keep(InterfacePaneType::Production, &[]);
        runtime.view = ProductionView::default();
        runtime.runs.clear();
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
    slot_buy.keep(
        InterfacePaneType::Production,
        if open { &adds } else { &[] },
    );
    let shown = shown_rows(&rows, &runtime.filter, runtime.sort);
    let picked = picked_row(&shown, runtime.picked.as_ref());
    runtime.picked.clone_from(&picked);
    let head_view = head_view(&stations, &runtime.filter);
    let shown: Vec<SlotRow> = shown.into_iter().cloned().collect();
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
            .map(|(_, run)| run)
    };
    let detail = picked
        .as_ref()
        .and_then(|key| shown.iter().find(|row| row.key == *key))
        .and_then(|row| reads.slot_detail(row))
        .map(|detail| {
            let timing = run_of(&detail.row.key).map(|run| run.timing);
            (detail, timing)
        });
    let cards = |id: &RecipeDesignId| {
        let recipe = reads.recipes.as_deref()?.design(id);
        let items = reads.items.as_deref()?;
        Some(item_card(
            items.design(recipe.output_item()),
            &icons,
            vec![authored_recipe(recipe, items, &icons)],
            &ItemPriceType::Owned,
        ))
    };
    let armed_station = slot_buy.armed_in(InterfacePaneType::Production).cloned();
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
                    &cards,
                );
            });
        }
        runtime.view.table = Some(table);
    }
    if runtime.view.detail != detail {
        if let Ok(panel) = q_parts.p2().single() {
            commands.entity(panel).despawn_scrolled();
            if let (Some((detail, _)), Some(items), Some(recipes)) =
                (&detail, reads.items.as_deref(), reads.recipes.as_deref())
            {
                let run = run_of(&detail.row.key);
                commands.entity(panel).with_children(|panel| {
                    spawn_detail(panel, detail, run, (items, recipes, &icons), &cards)
                });
            }
        }
        runtime.view.detail = detail;
    }
    runtime.runs = runs;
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
    // In a narrow UI the last states would run out of the panel.
    slot.spawn((head_label("Station"), NarrowFitType::Hidden));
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
    slot.spawn((head_label("State"), NarrowFitType::Hidden));
    slot.spawn(segmented_container()).with_children(|seg| {
        for (state, label) in state_options() {
            let mut option = seg.spawn((
                Name::new(state_option_name(label)),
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
/// armed.
fn spawn_table<'a>(
    scroll: &mut ChildSpawnerCommands,
    (rows, adds): (&[SlotRow], &[AddSlotRow]),
    (picked, armed): (Option<&SlotKey>, Option<&GeneratedBodyId>),
    sort: Option<TableSort>,
    run_of: &dyn Fn(&SlotKey) -> Option<&'a SlotRun>,
    icons: &InterfaceIcons,
    cards: &impl Fn(&RecipeDesignId) -> Option<TooltipCard>,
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
                    run_of(&row.key),
                    icons,
                    row.recipe.as_ref().and_then(|recipe| cards(&recipe.id)),
                );
            }
            for add in adds {
                spawn_add_slot_row(
                    table,
                    (InterfacePaneType::Production, add_slot_name(add)),
                    (SLOT_COLUMNS, true),
                    add,
                    armed == Some(&add.station),
                );
            }
        });
}

/// The name of `row`'s table row.
pub(crate) fn row_name(row: &SlotRow) -> String {
    format!(
        "{PRODUCTION_ROW_PREFIX}{}-{}",
        row.station,
        row.key.slot + 1
    )
}

/// The State filter's options, in order, with their words: `All`, then
/// each state.
pub(crate) fn state_options() -> impl Iterator<Item = (Option<SlotStateType>, &'static str)> {
    std::iter::once((None, "All")).chain(
        SlotStateType::ALL
            .into_iter()
            .map(|(state, word)| (Some(state), word)),
    )
}

/// The name of the State filter's option `label`.
pub(crate) fn state_option_name(label: &str) -> String {
    format!("{PRODUCTION_STATE_PREFIX}{label}")
}

/// The name of the `+` row `add`: the station's name, as a slot row names
/// it.
pub(crate) fn add_slot_name(add: &AddSlotRow) -> String {
    format!("{PRODUCTION_ADD_SLOT_PREFIX}{}", add.name)
}

/// A slot row's `#` and Recipe cells, here and in the Stations pane: the
/// slot from 1, and the recipe's name or [`EMPTY`].
pub(crate) fn slot_cells(row: &SlotRow) -> (String, &str) {
    (
        (row.key.slot + 1).to_string(),
        row.recipe
            .as_ref()
            .map_or(EMPTY, |recipe| recipe.name.as_str()),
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
    run: Option<&SlotRun>,
    icons: &InterfaceIcons,
    card: Option<TooltipCard>,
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
    if let Some(card) = card {
        entity.insert(card);
    }
    entity.observe(on_production_row);
    let (number, recipe_word) = slot_cells(row);
    entity.with_children(|cells| {
        let cols = SLOT_COLUMNS;
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(tag(&row.station, UiColorType::Nav));
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(number, CellInkType::Dim));
        cells
            .spawn(table_cell(&cols[2]))
            .with_children(|cell| match &row.recipe {
                Some(recipe) => {
                    cell.spawn(cell_icon(
                        icons.item_categories.icon(recipe.category),
                        recipe.category.tone(),
                    ));
                    cell.spawn(cell_text(recipe_word.to_string(), CellInkType::Body));
                }
                None => {
                    cell.spawn(cell_text(recipe_word.to_string(), CellInkType::Dim));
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
            if let Some(recipe) = &row.recipe {
                let run = run
                    .filter(|run| run.recipe == recipe.id)
                    .expect("a configured slot has a run for its recipe");
                cell.spawn((
                    SlotBar(row.key.clone(), recipe.id.clone()),
                    time_bar(slot_time_bar(run)),
                ));
            } else {
                cell.spawn(cell_text(NO_TIME, CellInkType::Dim));
            }
        });
    });
}

/// The Time left cell of an empty slot.
pub(crate) const NO_TIME: &str = "-";

/// The time-left bar of a slot's `run`: its batch's share and whole
/// seconds left while it runs, held while it is blocked.
pub(crate) fn slot_time_bar(run: &SlotRun) -> TimeBar {
    TimeBar {
        progress: run.progress,
        left_secs: run.left_secs.map(|secs| secs as f32),
    }
}

/// Move each row's time-left bar, and the detail card's arrow, to the
/// slot's run this frame ([`ProductionRuntime::runs`]): they move every
/// frame and a rebuild would drop an open select list.
fn sync_slot_runs(
    runtime: Res<ProductionRuntime>,
    mut q_bars: Query<(&SlotBar, &mut TimeBar)>,
    q_card: Query<(Entity, &SlotCard)>,
    q_children: Query<&Children>,
    mut q_arrow: Query<&mut RecipeArrow>,
    mut q_over: Query<&mut Text, With<RecipeArrowOver>>,
) {
    for (SlotBar(key, recipe), mut bar) in &mut q_bars {
        if let Some(run) = runtime.run_of(key, recipe) {
            bar.set_if_neq(slot_time_bar(run));
        }
    }
    let Some((card, SlotCard(key, recipe, timing))) = q_card.iter().next() else {
        return;
    };
    // The ledger can change after the view builds. Leave the old card intact
    // until the view can rebuild its recipe and time hover together.
    let Some(run) = runtime
        .run_of(key, recipe)
        .filter(|run| run.timing == *timing)
    else {
        return;
    };
    let progress = run.left_secs.map(|_| run.progress);
    let over = arrow_words(run);
    for child in q_children.iter_descendants(card) {
        if let Ok(mut arrow) = q_arrow.get_mut(child) {
            if arrow.progress != progress {
                arrow.progress = progress;
            }
        }
        if let Ok(mut text) = q_over.get_mut(child) {
            if text.0 != over {
                text.0.clone_from(&over);
            }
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
        app.add_systems(
            Update,
            (
                scroll_production_pane,
                update_production_view.run_if(no_button_held),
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
