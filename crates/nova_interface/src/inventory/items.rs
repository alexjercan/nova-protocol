//! The Inventory pane's Items view: the head with the Items and Craft
//! switch and the category filter, Your ship's table and the Target table
//! with its Target select, and the detail panel: the picked row with its
//! move section, or with nothing picked the hold summary. Under the detail
//! stands the craft queue's In progress panel, which the Craft view's systems
//! fill and scroll.
//!
//! The view opens with nothing picked. A click picks a row; the pick lasts
//! until its row leaves the shown rows (sold, moved, filtered out) or a
//! click lands on a table's area under its rows.
//!
//! Each frame [`update_inventory_view`] reads the holds into view structs
//! and rebuilds the head, a table or the detail only where its part
//! changed; [`sync_inventory_draft`] writes the open draft's amount, figures
//! and verb gate in place between rebuilds, so a typed amount or a slider
//! drag is never dropped.
//!
//! Touch this module when changing what the Items view shows or how a row
//! is picked.

use bevy::{
    input::mouse::MouseWheel,
    picking::{events::PointerClick, hover::Hovered},
    prelude::*,
    ui_widgets::Activate,
};
use nova_gameplay::prelude::*;
use nova_ship::prelude::{GameStyles, ShipStyle};
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::drive_wheel_scroll,
    theme::UiColorType,
    widget::{TextFieldFocused, ThemedText},
};
use nova_world_base::prelude::CivilizationField;

use super::{
    action_word, confirm_inventory_draft, offered_action, on_inventory_draft_amount,
    partner_sources, spawn_inventory_use_button, spawn_strip_block, CreditTakeCommand,
    DraftBlockType, InventoryActionCommand, InventoryActionType, InventoryDraft, InventoryPair,
    InventoryRuntime, InventoryShips, InventorySideType, InventoryStoreType, PartnerTerms,
    TakeAllCommand,
};
use crate::{
    craft::{
        craft_body, over_job_panel, side_column, spawn_job_panel, CraftRuntime, CraftViewport,
        JobHead, JobPanel, JobRows,
    },
    icons::InterfaceIcons,
    pane::{gated_verb, interface_shown, InterfacePaneType},
    ships::{mass_pair, mass_text},
    stations::StationsReads,
    terminal::{NovaOsAppInput, NovaOsCloseTransition},
    viewer::cycle_index,
};

/// The name of the Inventory pane's body.
pub const INVENTORY_PANE: &str = "InventoryPane";
/// The name of the Items view's detail panel.
pub const INVENTORY_DETAIL: &str = "InventoryDetail";
/// The name prefix of an Items and Craft switch option; `Items` or `Craft`
/// follows.
pub const INVENTORY_VIEW_PREFIX: &str = "InventoryView-";
/// The name prefix of a category filter option; `All` or the category's
/// word follows.
pub const INVENTORY_FILTER_PREFIX: &str = "InventoryFilter-";
/// The name of the Target select in the Target table's head; its options
/// read `Select Option <label>`.
pub const INVENTORY_TARGET: &str = "InventoryTarget";
/// The name of the Target table's Take all verb.
pub const INVENTORY_TAKE_ALL: &str = "InventoryTakeAll";
/// The name of the Target table's Take credits verb.
pub const INVENTORY_TAKE_CREDITS: &str = "InventoryTakeCredits";
/// The name of the draft's Weight figure.
pub const INVENTORY_TOTAL_WEIGHT: &str = "InventoryTotalWeight";
/// The name of the draft's price figure: what a trade pays or earns.
pub const INVENTORY_DRAFT_PRICE: &str = "InventoryDraftPrice";
/// The name prefix of the draft's amount row: `InventoryDraftField`,
/// `InventoryDraftSlider`, `InventoryDraftMax`.
const DRAFT: &str = "InventoryDraft";
/// The name of the draft's verb at the end of the amount line.
pub const INVENTORY_DRAFT_CONFIRM: &str = "InventoryDraftConfirm";

/// The width of Your ship's hold meter in its head, in logical px.
const METER_W: f32 = 110.0;

/// The categories the filter lists, in its order.
pub(crate) const FILTER_ORDER: [ItemCategoryType; 8] = [
    ItemCategoryType::Raw,
    ItemCategoryType::Material,
    ItemCategoryType::Repair,
    ItemCategoryType::Parts,
    ItemCategoryType::Ammo,
    ItemCategoryType::Food,
    ItemCategoryType::Contraband,
    ItemCategoryType::Research,
];

/// The hold summary's Categories table: one row per category of
/// [`FILTER_ORDER`].
const CATEGORY_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Category", ColumnWidthType::Share(1.0)),
    TableColumn::new("Items", ColumnWidthType::Px(52.0)).end(),
    TableColumn::new("Weight", ColumnWidthType::Px(84.0)).end(),
    TableColumn::new("Value", ColumnWidthType::Px(84.0)).end(),
];

/// Your ship's table: the same columns under every filter.
const OWN_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)).sortable(),
    TableColumn::new("Have", ColumnWidthType::Px(64.0))
        .sortable()
        .end(),
    TableColumn::new("Weight", ColumnWidthType::Px(84.0))
        .sortable()
        .end(),
    TableColumn::new("Value", ColumnWidthType::Px(84.0))
        .sortable()
        .end(),
];

/// The partner table: the same columns for every source.
const PARTNER_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)).sortable(),
    TableColumn::new("Stock", ColumnWidthType::Px(64.0))
        .sortable()
        .end(),
    TableColumn::new("Price", ColumnWidthType::Px(84.0))
        .sortable()
        .end(),
    TableColumn::new("vs Ref", ColumnWidthType::Px(72.0))
        .sortable()
        .end(),
];

/// The word a category reads in the filter and the detail's tag.
pub(crate) fn category_label(category: ItemCategoryType) -> &'static str {
    match category {
        ItemCategoryType::Food => "Food",
        ItemCategoryType::Ammo => "Ammo",
        ItemCategoryType::Repair => "Repair",
        ItemCategoryType::Raw => "Raw",
        ItemCategoryType::Material => "Material",
        ItemCategoryType::Parts => "Parts",
        ItemCategoryType::Contraband => "Contraband",
        ItemCategoryType::Research => "Research",
    }
}

/// The tone a category's icon takes.
pub fn category_color(category: ItemCategoryType) -> UiColorType {
    match category {
        ItemCategoryType::Raw => UiColorType::TextSecondary,
        ItemCategoryType::Material => UiColorType::Text,
        ItemCategoryType::Repair => UiColorType::Nominal,
        ItemCategoryType::Ammo => UiColorType::Info,
        ItemCategoryType::Food => UiColorType::Accent,
        ItemCategoryType::Parts => UiColorType::AccentLight,
        ItemCategoryType::Contraband => UiColorType::DangerText,
        ItemCategoryType::Research => UiColorType::Research,
    }
}

/// A station the player owns and is not docked at, as the partner table
/// reads it: live, or frozen in a sector the player left.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct OwnedStock {
    pub(crate) id: nova_events::prelude::GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) credits_cr: u32,
    pub(crate) stacks: Vec<(ItemDesignId, u32)>,
}

/// Every station the player owns and is not docked at, read by
/// [`read_owned_stocks`] while the pane is up, in id order.
#[derive(Resource, Clone, PartialEq, Debug, Default)]
pub(crate) struct OwnedStocks(pub(crate) Vec<OwnedStock>);

/// Read the stations the player owns and is not docked at into
/// [`OwnedStocks`] while the Inventory pane is up. A separate pass, since
/// their holds are read where [`InventoryShips`] writes.
pub(crate) fn read_owned_stocks(
    reads: StationsReads,
    (pause, close, pane): (
        Res<State<PauseStates>>,
        Res<NovaOsCloseTransition>,
        Res<InterfacePaneType>,
    ),
    mut stocks: ResMut<OwnedStocks>,
) {
    if !interface_shown(&pause, &close) || *pane != InterfacePaneType::Inventory {
        return;
    }
    let docked = reads.docked().and_then(|(_, id)| id);
    let read: Vec<OwnedStock> = reads
        .ships
        .ledger_ids()
        .into_iter()
        .filter(|id| Some(id) != docked.as_ref())
        .filter_map(|id| {
            let station = reads.owned_station(&id)?;
            Some(OwnedStock {
                name: station.name,
                credits_cr: station.credits_cr,
                stacks: station
                    .hold
                    .stacks()
                    .map(|(item, count)| (item.clone(), count))
                    .collect(),
                id,
            })
        })
        .collect();
    if stocks.0 != read {
        stocks.0 = read;
    }
}

/// The Items view's head as last built.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeadView {
    filter: Option<ItemCategoryType>,
    /// Whether the run shows Craft, so the head holds the Items and Craft
    /// switch.
    craft: bool,
}

/// One figure cell of a table row.
#[derive(Clone, Debug, PartialEq)]
enum CellView {
    /// A count.
    Count(u32),
    /// A mass in grams.
    Mass(u64),
    /// Credits.
    Cr(u64),
    /// A lot price: credits for `lot` items.
    Price { cr: u32, lot: u32 },
    /// Percent off the reference: dim at zero and under.
    Delta(i32),
    /// No figure.
    Dash,
}

impl CellView {
    /// The sort key of the cell.
    fn key(&self) -> i64 {
        match *self {
            Self::Count(count) => i64::from(count),
            Self::Mass(grams) => grams as i64,
            Self::Cr(cr) => cr as i64,
            Self::Price { cr, lot } => i64::from(cr) * 1000 / i64::from(lot.max(1)),
            Self::Delta(delta) => i64::from(delta),
            Self::Dash => i64::MIN,
        }
    }
}

/// One table row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowView {
    pub(crate) side: InventorySideType,
    pub(crate) item: ItemDesignId,
    name: String,
    category: ItemCategoryType,
    cells: [CellView; 3],
}

/// One table's section as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SectionView {
    title: String,
    /// Your ship's hold meter: fill, figure and unit.
    meter: Option<(u32, String, String)>,
    /// The Target select's places, with the shown one; empty for Your ship.
    sources: Vec<(InventorySideType, String)>,
    source_at: usize,
    /// The partner's civilization refuses the player.
    refused: bool,
    /// At a wreck the player may loot: the Take credits and Take all gates.
    loot: Option<(VerbGate, VerbGate)>,
    rows: Vec<RowView>,
    picked: Option<ItemDesignId>,
    sort: Option<TableSort>,
}

/// The move section of the detail as built; its amount, figures and gate
/// are written in place by [`sync_inventory_draft`].
#[derive(Clone, Debug, PartialEq)]
struct DraftShape {
    action: InventoryActionType,
    /// The verb: the section title and the word on the button that ends
    /// the amount line.
    word: &'static str,
    /// The Target's label, beside the title; empty for a Jettison.
    target: String,
    /// The balance the move runs against, in the section head: its label,
    /// figure and unit (the payer's credits, or the receiver's room).
    balance: Option<(String, String, &'static str)>,
    /// For a trade: the price label.
    price: Option<&'static str>,
}

/// The stacks of one category in a hold: one row of the hold summary's
/// Categories table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CategoryTally {
    pub(crate) category: ItemCategoryType,
    /// The stacks: the rows the category shows in Your ship's table.
    pub(crate) items: usize,
    /// The mass of the stacks in grams.
    pub(crate) grams: u64,
    /// The stacks at the reference bid, as Your ship's Value column reads
    /// them.
    pub(crate) value_cr: u64,
}

/// The tally of `stacks` per category, in [`FILTER_ORDER`]: a category with
/// no stack reads zeros.
pub(crate) fn hold_tally<'a>(
    items: &GameItems,
    stacks: impl IntoIterator<Item = (&'a ItemDesignId, u32)>,
) -> [CategoryTally; FILTER_ORDER.len()] {
    let mut tally = FILTER_ORDER.map(|category| CategoryTally {
        category,
        items: 0,
        grams: 0,
        value_cr: 0,
    });
    for (item, count) in stacks {
        let design = items.design(item);
        for row in tally
            .iter_mut()
            .filter(|row| row.category == design.category)
        {
            row.items += 1;
            row.grams += design.stack_mass_g(count);
            // A craft-only item has no price, so it adds no value.
            row.value_cr += design
                .reference_price()
                .map_or(0, |price| price.sell_cr(count));
        }
    }
    tally
}

/// The detail panel with nothing picked: the player ship's hold.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HoldView {
    name: String,
    /// The hull's class, as the Ships table's Hull column reads it; empty
    /// for a hull with no style.
    class: String,
    used_g: u64,
    capacity_g: u64,
    categories: [CategoryTally; FILTER_ORDER.len()],
}

/// The detail panel as built.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DetailView {
    /// Nothing picked.
    Hold(HoldView),
    /// A row picked.
    Item(ItemDetailView),
}

/// The detail of the picked row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ItemDetailView {
    side: InventorySideType,
    item: ItemDesignId,
    name: String,
    category: ItemCategoryType,
    about: String,
    sub: String,
    kv: Vec<(String, String, String)>,
    draft: Option<DraftShape>,
}

/// The parts of the Items view as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ItemsView {
    /// The head the parts were built into: a body rebuilt in one frame
    /// holds none of them.
    pub(crate) body: Option<Entity>,
    head: Option<HeadView>,
    own: Option<SectionView>,
    partner: Option<Option<SectionView>>,
    detail: Option<DetailView>,
}

/// Which table a section holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TableSideType {
    Own,
    Partner,
}

/// The Inventory pane's body.
#[derive(Component)]
pub(crate) struct InventoryPaneMarker;

/// The Items view's page, hidden while the Craft view shows.
#[derive(Component)]
pub(crate) struct ItemsPage;

/// The Items view's head.
#[derive(Component)]
pub(crate) struct ItemsHead;

/// A table section, hidden while it has nothing to show.
#[derive(Component)]
pub(crate) struct ItemsSection(pub(crate) TableSideType);

/// A table section's head.
#[derive(Component)]
pub(crate) struct SectionHead(pub(crate) TableSideType);

/// A table section's scrolling table.
#[derive(Component)]
pub(crate) struct SectionScroll(pub(crate) TableSideType);

/// The detail panel.
#[derive(Component)]
pub(crate) struct ItemsDetail;

/// A table or detail viewport of the Items view, which
/// [`scroll_inventory_pane`] scrolls.
#[derive(Component)]
pub(crate) struct ItemsScroll;

/// A table row: a click picks it, a double click moves its stack.
#[derive(Component, Clone, Debug)]
pub(crate) struct InventoryRow {
    pub(crate) side: InventorySideType,
    pub(crate) item: ItemDesignId,
}

/// The draft's amount row.
#[derive(Component)]
pub(crate) struct InventoryDraftAmount;

/// The draft's verb.
#[derive(Component)]
pub(crate) struct InventoryDraftConfirm;

/// A draft figure written in place.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DraftFigureType {
    /// The mass the amount moves.
    Weight,
    /// What a trade of the amount pays or earns.
    Price,
}

/// Build the Inventory pane body: the Items view and the Craft view, one
/// shown at a time.
pub(crate) fn inventory_body(body: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    body.spawn((
        InventoryPaneMarker,
        Name::new(INVENTORY_PANE),
        Node {
            flex_grow: 1.0,
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
    ))
    .with_children(|pane| {
        pane.spawn((ItemsPage, page_split()))
            .with_children(|split| {
                split
                    .spawn((
                        Name::new("InventoryTablePanel"),
                        page_panel(Val::Auto, Overflow::clip()),
                    ))
                    .with_children(|panel| {
                        panel.spawn((
                            ItemsHead,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        spawn_strip_block(panel);
                        panel
                            .spawn(Node {
                                flex_grow: 1.0,
                                min_height: px(0),
                                flex_direction: FlexDirection::Row,
                                column_gap: px(metrics::GAP_XL),
                                ..default()
                            })
                            .with_children(|cols| {
                                for side in [TableSideType::Own, TableSideType::Partner] {
                                    spawn_section(cols, side);
                                }
                            });
                    });
                split.spawn(side_column()).with_children(|column| {
                    column
                        .spawn((
                            ItemsDetail,
                            ItemsScroll,
                            Name::new(INVENTORY_DETAIL),
                            detail_panel(Overflow::scroll_y()),
                            ScrollPosition::default(),
                            Hovered::default(),
                        ))
                        .entry::<Node>()
                        // A zero basis keeps a tall detail from squeezing
                        // the queue: the detail takes what the queue leaves,
                        // at least half, and scrolls the rest.
                        .and_modify(|mut node| {
                            node.flex_grow = 1.0;
                            node.flex_basis = px(0);
                        })
                        .and_modify(over_job_panel);
                    spawn_job_panel(
                        column,
                        (JobPanel, Name::new("InventoryProgressPanel")),
                        JobHead,
                        (JobRows, CraftViewport),
                    );
                });
            });
        craft_body(pane, icons);
    });
}

/// One table section: its head and its scrolling table.
fn spawn_section(cols: &mut ChildSpawnerCommands, side: TableSideType) {
    cols.spawn((
        ItemsSection(side),
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(metrics::GAP),
            ..default()
        },
    ))
    .with_children(|section| {
        section.spawn((
            SectionHead(side),
            Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                ..default()
            },
        ));
        section
            .spawn((
                SectionScroll(side),
                ItemsScroll,
                Node {
                    flex_grow: 1.0,
                    min_height: px(0),
                    flex_direction: FlexDirection::Column,
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollPosition::default(),
                Hovered::default(),
            ))
            .observe(clear_pick_under_rows);
    });
}

/// A primary click on a table's area under its rows clears the pick, so the
/// detail shows the hold again. A click on a row or a head stops at that
/// node.
fn clear_pick_under_rows(
    click: On<PointerClick>,
    mut runtime: ResMut<InventoryRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if click.button != PointerButton::Primary
        || click.original_event_target() != click.entity
        || runtime.selected.is_none()
    {
        return;
    }
    runtime.selected = None;
    play_menu_select(&mut commands, bank.as_deref());
}

/// The Items and Craft switch, shared by both views' heads.
pub(crate) fn spawn_view_switch(head: &mut ChildSpawnerCommands, craft: bool) {
    head.spawn(segmented_container()).with_children(|seg| {
        for (label, is_craft) in [("Items", false), ("Craft", true)] {
            let mut option = seg.spawn((
                Name::new(format!("{INVENTORY_VIEW_PREFIX}{label}")),
                segmented_option_fit(label),
                ButtonCueType::Owned,
            ));
            if is_craft == craft {
                option.insert(Selected);
            }
            option.observe(
                move |_activate: On<Activate>,
                      mut runtime: ResMut<CraftRuntime>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    if runtime.is_open() != is_craft {
                        if is_craft {
                            runtime.open();
                        } else {
                            runtime.close();
                        }
                        play_menu_select(&mut commands, bank.as_deref());
                    }
                },
            );
        }
    });
}

/// A head row: the view switch, then the head's filters, [`metrics::GAP`]
/// apart with a wider gap after the switch.
pub(crate) fn head_row() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP_XL),
        min_height: px(metrics::CONTROL_H),
        flex_shrink: 0.0,
        ..default()
    }
}

/// Spawn the Items view's head: the switch while the run shows Craft, and
/// the category filter.
fn spawn_head(head: &mut ChildSpawnerCommands, view: &HeadView) {
    head.spawn(head_row()).with_children(|row| {
        if view.craft {
            spawn_view_switch(row, false);
        }
        row.spawn(segmented_container()).with_children(|seg| {
            let options = std::iter::once((None, "All")).chain(
                FILTER_ORDER
                    .iter()
                    .map(|category| (Some(*category), category_label(*category))),
            );
            for (category, label) in options {
                let mut option = seg.spawn((
                    Name::new(format!("{INVENTORY_FILTER_PREFIX}{label}")),
                    segmented_option_fit(label),
                    ButtonCueType::Owned,
                ));
                if category == view.filter {
                    option.insert(Selected);
                }
                option.observe(
                    move |_activate: On<Activate>,
                          mut runtime: ResMut<InventoryRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        if runtime.filter != category {
                            runtime.filter = category;
                            play_menu_select(&mut commands, bank.as_deref());
                        }
                    },
                );
            }
        });
    });
}

/// The label a place reads in the Target select: the docked partner's
/// `<name> Market` while it trades, the bare name of a station the player
/// owns, `<name> Hold` for any other ship or wreck; `<name> Storage`; an own
/// ship hold and a station away read their names.
fn source_label(
    source: &InventorySideType,
    terms: Option<&PartnerTerms>,
    pair: InventoryPair,
    ships: &InventoryShips,
    stocks: &OwnedStocks,
) -> String {
    let partner = || {
        pair.partner
            .map_or_else(String::new, |partner| ships.name_or(partner, "Docked"))
    };
    match source {
        InventorySideType::Partner if terms.is_some_and(|terms| terms.trades) => {
            format!("{} Market", partner())
        }
        InventorySideType::Partner if terms.is_some_and(|terms| terms.owned) => partner(),
        InventorySideType::Partner => format!("{} Hold", partner()),
        InventorySideType::Storage => format!("{} Storage", partner()),
        InventorySideType::Hold(ship) => ships.name_or(*ship, "Ship"),
        InventorySideType::Station(id) => stocks
            .0
            .iter()
            .find(|stock| stock.id == *id)
            .map_or_else(|| id.to_string(), |stock| stock.name.clone()),
        InventorySideType::Own => ships.own_label(pair),
    }
}

/// The stacks of a source, its owner's name and balance: the docked
/// partner's, its storage's (under the partner's name), an own ship's, or
/// a remote station's.
fn source_stacks(
    source: &InventorySideType,
    pair: InventoryPair,
    ships: &InventoryShips,
    stocks: &OwnedStocks,
) -> Option<(String, Option<u32>, Vec<(ItemDesignId, u32)>)> {
    match source {
        InventorySideType::Station(id) => {
            let stock = stocks.0.iter().find(|stock| stock.id == *id)?;
            Some((
                stock.name.clone(),
                Some(stock.credits_cr),
                stock.stacks.clone(),
            ))
        }
        InventorySideType::Hold(ship) => Some((
            ships.name_or(*ship, "Ship"),
            None,
            ships.side_stacks(pair, source)?,
        )),
        InventorySideType::Partner | InventorySideType::Storage => {
            let partner = pair.partner?;
            let credits = (*source == InventorySideType::Partner).then(|| ships.ship(partner).3);
            Some((
                ships.name_or(partner, "Docked"),
                credits,
                ships.side_stacks(pair, source)?,
            ))
        }
        InventorySideType::Own => None,
    }
}

/// The rows of `stacks` under `filter`, in `sort` order.
fn sorted_rows(mut rows: Vec<RowView>, sort: Option<TableSort>) -> Vec<RowView> {
    let Some(sort) = sort else {
        return rows;
    };
    let order = if sort.column == 0 {
        sort.order(&rows.iter().map(|row| row.name.clone()).collect::<Vec<_>>())
    } else {
        sort.order(
            &rows
                .iter()
                .map(|row| (row.cells[sort.column - 1].key(), row.name.clone()))
                .collect::<Vec<_>>(),
        )
    };
    let mut taken: Vec<Option<RowView>> = rows.drain(..).map(Some).collect();
    order
        .into_iter()
        .filter_map(|index| taken[index].take())
        .collect()
}

/// Read the holds, settle the pick, the source and the draft, and rebuild
/// the head, a table or the detail where its part changed.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the holds, the pane state and the containers it fills"
)]
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_inventory_view(
    mut commands: Commands,
    ships: InventoryShips,
    stocks: Res<OwnedStocks>,
    mut runtime: ResMut<InventoryRuntime>,
    craft: Res<CraftRuntime>,
    icons: Res<InterfaceIcons>,
    (stances, clock, features, styles): (
        Option<Res<CivilizationStances>>,
        Option<Res<WorldClock>>,
        Option<Res<InterfaceFeatures>>,
        Option<Res<GameStyles>>,
    ),
    q_style: Query<&ShipStyle>,
    mut q_page: Query<&mut Node, With<ItemsPage>>,
    mut q_sections: Query<(&ItemsSection, &mut Node), Without<ItemsPage>>,
    mut q_parts: ParamSet<(
        Query<Entity, With<ItemsHead>>,
        Query<(Entity, &SectionHead)>,
        Query<(Entity, &SectionScroll)>,
        Query<Entity, With<ItemsDetail>>,
    )>,
) {
    let Ok(head) = q_parts.p0().single() else {
        runtime.view = ItemsView::default();
        return;
    };
    let display = if craft.is_open() {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut q_page {
        if node.display != display {
            node.display = display;
        }
    }
    if runtime.view.body != Some(head) {
        runtime.view = ItemsView {
            body: Some(head),
            ..default()
        };
    }
    let Some(pair) = ships.pair() else {
        return;
    };
    let items = ships.items();
    let runtime = &mut *runtime;
    let filter = runtime.filter;
    let shown =
        |item: &ItemDesignId| filter.is_none_or(|category| items.design(item).category == category);
    let terms = ships.partner_terms(pair);
    let has_intake = ships.intake(pair.own).is_some();
    let sources = partner_sources(
        terms.as_ref(),
        stocks
            .0
            .iter()
            .map(|stock| InventorySideType::Station(stock.id.clone())),
    );
    let source = runtime
        .source
        .clone()
        .filter(|source| sources.contains(source))
        .or_else(|| sources.first().cloned());
    runtime.source.clone_from(&source);

    // Your ship's rows.
    let (_, own_hold, _, _) = ships.ship(pair.own);
    let own_rows: Vec<RowView> = own_hold
        .stacks()
        .filter(|(item, _)| shown(item))
        .map(|(item, count)| {
            let design = items.design(item);
            RowView {
                side: InventorySideType::Own,
                item: item.clone(),
                name: design.name.clone(),
                category: design.category,
                cells: [
                    CellView::Count(count),
                    CellView::Mass(design.stack_mass_g(count)),
                    design
                        .reference_price()
                        .map_or(CellView::Dash, |price| CellView::Cr(price.sell_cr(count))),
                ],
            }
        })
        .collect();
    let own_rows = sorted_rows(own_rows, runtime.own_sort);
    let used = u64::from(own_hold.used_g(items));
    let capacity = u64::from(own_hold.capacity_g());
    let (load, load_unit) = mass_pair(used, capacity);

    // The partner's rows, from the shown source.
    let partner = source.as_ref().and_then(|source| {
        let (owner, credits, stacks) = source_stacks(source, pair, &ships, &stocks)?;
        let market = *source == InventorySideType::Partner
            && terms.as_ref().is_some_and(|terms| terms.trades);
        let rows: Vec<RowView> = stacks
            .iter()
            .filter(|(item, _)| shown(item))
            .map(|(item, count)| {
                let design = items.design(item);
                let price = market
                    .then(|| ships.deals_in(pair, item))
                    .filter(|deals| *deals)
                    .and_then(|_| ships.quote(pair, item));
                let (price, delta) = match price {
                    Some(quote) => (
                        CellView::Price {
                            cr: quote.price.ask_cr,
                            lot: quote.price.lot,
                        },
                        CellView::Delta(delta_percent(
                            quote.price.ask_cr,
                            design.traded_price().ask_cr,
                        )),
                    ),
                    None => (CellView::Dash, CellView::Dash),
                };
                RowView {
                    side: source.clone(),
                    item: item.clone(),
                    name: design.name.clone(),
                    category: design.category,
                    cells: [CellView::Count(*count), price, delta],
                }
            })
            .collect();
        Some((owner, credits, sorted_rows(rows, runtime.partner_sort)))
    });

    // The pick lasts while its row shows; nothing picked shows the hold.
    let picked = runtime.selected.clone().filter(|(side, item)| {
        own_rows
            .iter()
            .chain(partner.iter().flat_map(|(_, _, rows)| rows.iter()))
            .any(|row| row.side == *side && row.item == *item)
    });
    if runtime.selected != picked {
        runtime.selected.clone_from(&picked);
    }
    settle_draft(runtime, &ships, pair, terms.as_ref(), has_intake);

    // Head.
    let head_view = HeadView {
        filter,
        craft: InterfaceFeatures::shown(features.as_deref(), InterfaceFeatureType::Craft),
    };
    if runtime.view.head.as_ref() != Some(&head_view) {
        commands.entity(head).despawn_children();
        commands
            .entity(head)
            .with_children(|head| spawn_head(head, &head_view));
        runtime.view.head = Some(head_view);
    }

    // Your ship.
    let own_name = ships.name_or(pair.own, "Your ship");
    let own_view = SectionView {
        title: ships.own_label(pair),
        meter: Some((
            u32::try_from(used * 1000 / capacity.max(1)).unwrap_or(1000),
            load,
            load_unit,
        )),
        sources: Vec::new(),
        source_at: 0,
        refused: false,
        loot: None,
        picked: picked
            .as_ref()
            .filter(|(side, _)| *side == InventorySideType::Own)
            .map(|(_, item)| item.clone()),
        rows: own_rows,
        sort: runtime.own_sort,
    };
    if runtime.view.own.as_ref() != Some(&own_view) {
        rebuild_section(
            &mut commands,
            &mut q_parts,
            TableSideType::Own,
            &own_view,
            &icons,
        );
        runtime.view.own = Some(own_view);
    }

    // The partner.
    let partner_view = partner.map(|(_, credits, rows)| {
        let source = source.clone().expect("a Target table has a source");
        let lootable = source == InventorySideType::Partner
            && terms.as_ref().is_some_and(|terms| terms.lootable);
        let loot = credits.filter(|_| lootable).map(|credits| {
            let partner = pair.partner.expect("a lootable source is docked");
            let (_, _, _, own_cr) = ships.ship(pair.own);
            let credits_gate = match plan_credit_take(true, own_cr, credits) {
                _ if credits == 0 => VerbGate::Hidden,
                Ok(_) => VerbGate::Ready,
                Err(_) => VerbGate::Disabled,
            };
            let all_gate = if ships.loot(items, pair.own, partner).is_empty() {
                VerbGate::Disabled
            } else {
                VerbGate::Ready
            };
            (credits_gate, all_gate)
        });
        let refused = source == InventorySideType::Partner
            && ships
                .pair()
                .and_then(|pair| ships.trader_market(pair))
                .zip(stances.as_deref().zip(clock.as_deref()))
                .is_some_and(|((_, market, _), (stances, clock))| {
                    let seeded = CivilizationField::new(market.civilization.world_seed)
                        .civilization(market.civilization.node)
                        .stance;
                    refusal(stances, &market.civilization, seeded, clock.play_seconds).is_some()
                });
        let labels: Vec<(InventorySideType, String)> = sources
            .iter()
            .map(|each| {
                (
                    each.clone(),
                    source_label(each, terms.as_ref(), pair, &ships, &stocks),
                )
            })
            .collect();
        SectionView {
            title: "Target".to_string(),
            meter: None,
            source_at: sources.iter().position(|each| *each == source).unwrap_or(0),
            sources: labels,
            refused,
            loot,
            picked: picked
                .as_ref()
                .filter(|(side, _)| *side == source)
                .map(|(_, item)| item.clone()),
            rows,
            sort: runtime.partner_sort,
        }
    });
    for (section, mut node) in &mut q_sections {
        if section.0 == TableSideType::Partner {
            let display = if partner_view.is_some() {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
        }
    }
    if runtime.view.partner.as_ref() != Some(&partner_view) {
        match &partner_view {
            Some(view) => rebuild_section(
                &mut commands,
                &mut q_parts,
                TableSideType::Partner,
                view,
                &icons,
            ),
            None => clear_section(&mut commands, &mut q_parts, TableSideType::Partner),
        }
        runtime.view.partner = Some(partner_view);
    }

    // The detail.
    let detail = match &picked {
        Some((side, item)) => DetailView::Item(detail_view(
            side,
            item,
            runtime,
            &ships,
            pair,
            terms.as_ref(),
            &stocks,
            &own_name,
        )),
        None => DetailView::Hold(HoldView {
            name: own_name.clone(),
            class: q_style
                .get(pair.own)
                .ok()
                .and_then(|style| style.style.as_deref())
                .zip(styles.as_deref())
                .and_then(|(id, styles)| styles.get_style(id))
                .map_or_else(String::new, |style| style.name.clone()),
            used_g: used,
            capacity_g: capacity,
            categories: hold_tally(items, own_hold.stacks()),
        }),
    };
    if runtime.view.detail.as_ref() != Some(&detail) {
        if let Ok(panel) = q_parts.p3().single() {
            commands.entity(panel).despawn_children();
            match &detail {
                DetailView::Item(view) => {
                    // The amount row spawns at the draft's amount, so the
                    // rebuilt meter never shows a frame at the kit's 1 / 1.
                    let start = runtime.draft.as_ref().map_or_else(
                        || draft_amount(1, 1),
                        |draft| draft_amount(draft.quantity, ships.check_draft(pair, draft).have),
                    );
                    commands
                        .entity(panel)
                        .with_children(|panel| spawn_detail(panel, view, start));
                }
                DetailView::Hold(view) => {
                    commands
                        .entity(panel)
                        .with_children(|panel| spawn_hold(panel, view, &icons));
                }
            }
        }
        runtime.view.detail = Some(detail);
    }
}

/// Keep the draft on what the picked row offers toward the shown source: a
/// new pick or a new verb opens a draft of one; the same pick and verb keep
/// the amount.
fn settle_draft(
    runtime: &mut InventoryRuntime,
    ships: &InventoryShips,
    pair: InventoryPair,
    terms: Option<&PartnerTerms>,
    has_intake: bool,
) {
    let offered = runtime.selected.as_ref().and_then(|(side, item)| {
        offered_action(side, runtime.source.as_ref(), terms, has_intake)
            .map(|action| (action, item.clone()))
    });
    let kept = match (&runtime.draft, &offered) {
        (Some(draft), Some((action, item))) => draft.action == *action && draft.item == *item,
        (None, None) => true,
        _ => false,
    };
    if !kept {
        runtime.draft = offered.map(|(action, item)| InventoryDraft {
            action,
            item,
            quantity: 1,
        });
    }
    let _ = (ships, pair);
}

/// The detail of the row of `item` on `side`.
#[expect(
    clippy::too_many_arguments,
    reason = "the row, the pane state and the reads that name its figures"
)]
fn detail_view(
    side: &InventorySideType,
    item: &ItemDesignId,
    runtime: &InventoryRuntime,
    ships: &InventoryShips,
    pair: InventoryPair,
    terms: Option<&PartnerTerms>,
    stocks: &OwnedStocks,
    own_name: &str,
) -> ItemDetailView {
    let items = ships.items();
    let design = items.design(item);
    let reference = design.reference_price();
    let own_row = *side == InventorySideType::Own;
    let count = if own_row {
        ships.ship(pair.own).1.count(item)
    } else {
        source_stacks(side, pair, ships, stocks)
            .and_then(|(_, _, stacks)| {
                stacks
                    .into_iter()
                    .find(|(each, _)| each == item)
                    .map(|(_, count)| count)
            })
            .unwrap_or(0)
    };
    let (each, each_unit) = mass_text(u64::from(design.mass_g));
    let lot_unit = |lot: u32| {
        if lot == 1 {
            "cr".to_string()
        } else {
            format!("cr / {}", cr_digits(lot.into()))
        }
    };
    let mut kv = vec![
        (
            if own_row { "Have" } else { "Stock" }.to_string(),
            count.to_string(),
            String::new(),
        ),
        ("Each".to_string(), each, each_unit.to_string()),
    ];
    // A craft-only item has no reference price and shows no price row.
    if let Some(reference) = reference {
        let ref_cr = if own_row {
            reference.bid_cr
        } else {
            reference.ask_cr
        };
        kv.push((
            "Ref price".to_string(),
            cr_digits(ref_cr.into()),
            lot_unit(reference.lot),
        ));
    }
    let partner_name = pair.partner.map(|partner| ships.name_or(partner, "Docked"));
    let trades = terms.is_some_and(|terms| terms.trades);
    let market_row = own_row || *side == InventorySideType::Partner;
    if trades && market_row && ships.deals_in(pair, item) {
        if let (Some(quote), Some(name)) = (ships.quote(pair, item), partner_name.as_ref()) {
            let (word, cr) = if own_row {
                ("pays", quote.price.bid_cr)
            } else {
                ("asks", quote.price.ask_cr)
            };
            kv.push((
                format!("{name} {word}"),
                cr_digits(cr.into()),
                lot_unit(quote.price.lot),
            ));
        }
    }
    let sub = if own_row {
        own_name.to_string()
    } else {
        source_label(side, terms, pair, ships, stocks)
    };
    let target = runtime
        .source
        .as_ref()
        .map(|source| source_label(source, terms, pair, ships, stocks))
        .unwrap_or_default();
    let draft = runtime
        .draft
        .as_ref()
        .filter(|draft| draft.item == *item)
        .map(|draft| {
            let room = |free_g: u32| {
                let (value, unit) = mass_text(u64::from(free_g));
                Some(("Room".to_string(), value, unit))
            };
            let own_free = || ships.ship(pair.own).1.free_g(items);
            let balance = match draft.action {
                InventoryActionType::Sell => pair.partner.map(|partner| {
                    (
                        partner_name.clone().unwrap_or_default(),
                        cr_digits(u64::from(ships.ship(partner).3)),
                        "cr",
                    )
                }),
                InventoryActionType::Buy => Some((
                    "You".to_string(),
                    cr_digits(u64::from(ships.ship(pair.own).3)),
                    "cr",
                )),
                InventoryActionType::Give => pair
                    .partner
                    .and_then(|partner| room(ships.ship(partner).1.free_g(items))),
                InventoryActionType::Store(InventoryStoreType::Station) => ships
                    .storage(pair)
                    .and_then(|storage| room(storage.free_g(items))),
                InventoryActionType::Store(InventoryStoreType::Ship(ship)) => {
                    room(ships.ship(ship).1.free_g(items))
                }
                InventoryActionType::Take | InventoryActionType::Withdraw(_) => room(own_free()),
                InventoryActionType::Jettison => None,
            };
            DraftShape {
                action: draft.action,
                word: action_word(draft.action),
                target: if draft.action == InventoryActionType::Jettison {
                    String::new()
                } else {
                    target.clone()
                },
                balance,
                price: draft.action.trade().map(|trade| match trade {
                    ItemTradeType::Sell => "You get",
                    ItemTradeType::Buy => "You pay",
                }),
            }
        });
    ItemDetailView {
        side: side.clone(),
        item: item.clone(),
        name: design.name.clone(),
        category: design.category,
        about: design.about.clone(),
        sub,
        kv,
        draft,
    }
}

/// Empty a section's head and table.
#[expect(clippy::type_complexity, reason = "the containers in one set")]
fn clear_section(
    commands: &mut Commands,
    q_parts: &mut ParamSet<(
        Query<Entity, With<ItemsHead>>,
        Query<(Entity, &SectionHead)>,
        Query<(Entity, &SectionScroll)>,
        Query<Entity, With<ItemsDetail>>,
    )>,
    side: TableSideType,
) {
    let mut parts = Vec::new();
    parts.extend(
        q_parts
            .p1()
            .iter()
            .filter(|(_, part)| part.0 == side)
            .map(|(e, _)| e),
    );
    parts.extend(
        q_parts
            .p2()
            .iter()
            .filter(|(_, part)| part.0 == side)
            .map(|(e, _)| e),
    );
    for part in parts {
        commands.entity(part).despawn_children();
    }
}

/// Rebuild a section's head and table from `view`.
#[expect(clippy::type_complexity, reason = "the containers in one set")]
fn rebuild_section(
    commands: &mut Commands,
    q_parts: &mut ParamSet<(
        Query<Entity, With<ItemsHead>>,
        Query<(Entity, &SectionHead)>,
        Query<(Entity, &SectionScroll)>,
        Query<Entity, With<ItemsDetail>>,
    )>,
    side: TableSideType,
    view: &SectionView,
    icons: &InterfaceIcons,
) {
    clear_section(commands, q_parts, side);
    let head = q_parts
        .p1()
        .iter()
        .find(|(_, part)| part.0 == side)
        .map(|(e, _)| e);
    let scroll = q_parts
        .p2()
        .iter()
        .find(|(_, part)| part.0 == side)
        .map(|(e, _)| e);
    if let Some(head) = head {
        commands.entity(head).with_children(|head| match side {
            TableSideType::Own => {
                spawn_block_header(head, view.title.clone(), "", |slot| {
                    spawn_section_slot(slot, view);
                });
            }
            TableSideType::Partner => spawn_target_head(head, view),
        });
    }
    if let Some(scroll) = scroll {
        commands.entity(scroll).with_children(|scroll| {
            spawn_table(scroll, side, view, icons);
        });
    }
}

/// A section head's right slot: Your ship's hold meter, or the Target's
/// refusal chip, and at a wreck Take credits and Take all.
fn spawn_section_slot(slot: &mut ChildSpawnerCommands, view: &SectionView) {
    if let Some((fill, value, unit)) = &view.meter {
        slot.spawn(Node {
            width: px(METER_W),
            flex_shrink: 0.0,
            ..default()
        })
        .with_child(bar(*fill as f32 / 1000.0, UiColorType::Text));
        slot.spawn(value_unit_toned(
            value.clone(),
            unit,
            UiColorType::TextSecondary,
        ));
    }
    if view.refused {
        slot.spawn(state_chip("Refused", StateChipType::Fault));
    }
    let Some((take_credits, take_all)) = &view.loot else {
        return;
    };
    gated_verb(
        slot,
        INVENTORY_TAKE_CREDITS.to_string(),
        ButtonSpec::row("Take credits"),
        take_credits.clone(),
    )
    .observe(
        |activate: On<Activate>,
         q_gate: Query<&VerbGate>,
         mut actions: MessageWriter<CreditTakeCommand>| {
            if q_gate.get(activate.entity) == Ok(&VerbGate::Ready) {
                actions.write(CreditTakeCommand);
            }
        },
    );
    gated_verb(
        slot,
        INVENTORY_TAKE_ALL.to_string(),
        ButtonSpec::row("Take all"),
        take_all.clone(),
    )
    .observe(
        |activate: On<Activate>,
         q_gate: Query<&VerbGate>,
         mut actions: MessageWriter<TakeAllCommand>| {
            if q_gate.get(activate.entity) == Ok(&VerbGate::Ready) {
                actions.write(TakeAllCommand);
            }
        },
    );
}

/// The Target table's head: the title, the Target select of every place
/// the player can move to or read, then the right slot.
fn spawn_target_head(head: &mut ChildSpawnerCommands, view: &SectionView) {
    head.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP),
        min_height: px(metrics::ROW_H),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|row| {
        row.spawn((
            BlockTitle,
            text(view.title.clone(), TextRole::Heading),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
        let places: Vec<InventorySideType> = view
            .sources
            .iter()
            .map(|(place, _)| place.clone())
            .collect();
        row.spawn((
            Name::new(INVENTORY_TARGET),
            select_row(
                view.sources
                    .iter()
                    .map(|(_, label)| label.clone())
                    .collect(),
                view.source_at,
                MENU_POPUP_Z,
            ),
        ))
        .observe(
            move |change: On<SelectChanged>, mut runtime: ResMut<InventoryRuntime>| {
                if let Some(place) = places.get(change.chosen) {
                    if runtime.source.as_ref() != Some(place) {
                        runtime.source = Some(place.clone());
                    }
                }
            },
        );
        row.spawn((
            BlockHead,
            Node {
                flex_grow: 1.0,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP_S),
                ..default()
            },
        ))
        .with_children(|slot| spawn_section_slot(slot, view));
    });
}

/// The name of a table row.
pub(crate) fn row_name(side: &InventorySideType, item: &ItemDesignId) -> String {
    format!("InventoryRow{side:?}{item}")
}

/// One section's table: the head, then the rows.
fn spawn_table(
    scroll: &mut ChildSpawnerCommands,
    side: TableSideType,
    view: &SectionView,
    icons: &InterfaceIcons,
) {
    let columns = match side {
        TableSideType::Own => OWN_COLUMNS,
        TableSideType::Partner => PARTNER_COLUMNS,
    };
    scroll
        .spawn((
            Name::new(match side {
                TableSideType::Own => "InventoryOwnTable",
                TableSideType::Partner => "InventoryPartnerTable",
            }),
            data_table(columns, view.sort),
        ))
        .observe(
            move |change: On<TableSortChanged>, mut runtime: ResMut<InventoryRuntime>| match side {
                TableSideType::Own => runtime.own_sort = Some(change.sort),
                TableSideType::Partner => runtime.partner_sort = Some(change.sort),
            },
        )
        .with_children(|table| {
            for row in &view.rows {
                let mut entity = table.spawn((
                    Name::new(row_name(&row.side, &row.item)),
                    InventoryRow {
                        side: row.side.clone(),
                        item: row.item.clone(),
                    },
                    table_row(),
                    ButtonCueType::Owned,
                ));
                if view.picked.as_ref() == Some(&row.item) {
                    entity.insert(Selected);
                }
                entity.observe(on_inventory_row);
                entity.with_children(|cells| {
                    cells.spawn(table_cell(&columns[0])).with_children(|cell| {
                        cell.spawn(cell_icon(
                            icons.category(row.category),
                            category_color(row.category),
                        ));
                        cell.spawn(cell_text(row.name.clone(), CellInkType::Body));
                    });
                    for (column, value) in columns[1..].iter().zip(&row.cells) {
                        cells
                            .spawn(table_cell(column))
                            .with_children(|cell| spawn_cell(cell, value));
                    }
                });
            }
        });
}

/// One figure cell.
fn spawn_cell(cell: &mut ChildSpawnerCommands, value: &CellView) {
    let figure = |value: String, unit: &str| {
        (
            value_unit_toned(value, unit, UiColorType::TextBody),
            CellInkType::Body,
        )
    };
    match value {
        CellView::Count(count) => {
            cell.spawn(cell_text(cr_digits(u64::from(*count)), CellInkType::Body));
        }
        CellView::Mass(grams) => {
            let (value, unit) = mass_text(*grams);
            cell.spawn(figure(value, unit));
        }
        CellView::Cr(cr) => {
            cell.spawn(figure(cr_digits(*cr), "cr"));
        }
        CellView::Price { cr, lot } => {
            let unit = if *lot == 1 {
                "cr".to_string()
            } else {
                format!("cr / {}", cr_digits(u64::from(*lot)))
            };
            cell.spawn(figure(cr_digits(u64::from(*cr)), &unit));
        }
        CellView::Delta(delta) => {
            let (word, ink) = match *delta {
                0 => ("0%".to_string(), CellInkType::Dim),
                delta if delta < 0 => (format!("{delta}%"), CellInkType::Dim),
                delta => (format!("+{delta}%"), CellInkType::Body),
            };
            cell.spawn(cell_text(word, ink));
        }
        CellView::Dash => {
            cell.spawn(cell_text("-", CellInkType::Dim));
        }
    }
}

/// The amount row's [`Amount`] for a draft of `quantity` from a source
/// that holds `have`: from one to `have`, or `0 / 0` with an empty meter and
/// Max disabled when the source holds none.
pub(crate) fn draft_amount(quantity: u32, have: u32) -> Amount {
    if have == 0 {
        Amount {
            value: 0,
            min: 1,
            max: 0,
        }
    } else {
        Amount {
            value: quantity,
            min: 1,
            max: have,
        }
    }
}

/// Spawn the detail of `view` into the panel, its amount row at `start`.
fn spawn_detail(panel: &mut ChildSpawnerCommands, view: &ItemDetailView, start: Amount) {
    panel
        .spawn(detail_head(&view.name, &view.sub))
        .with_children(|head| {
            head.spawn(tag(
                category_label(view.category),
                category_color(view.category),
            ))
            .entry::<Node>()
            .and_modify(|mut node| node.margin.left = Val::Auto);
        });
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|kv| {
            for (label, value, unit) in &view.kv {
                if unit.is_empty() {
                    spawn_kv(kv, label, text(value.clone(), TextRole::Value));
                } else {
                    spawn_kv(kv, label, value_unit(value.clone(), unit));
                }
            }
        });
    if !view.about.is_empty() {
        panel.spawn((
            text(view.about.clone(), TextRole::Label),
            TextLayout::new(Justify::Left, LineBreak::WordBoundary),
            Node {
                flex_shrink: 0.0,
                ..default()
            },
        ));
    }
    if let Some(draft) = &view.draft {
        panel
            .spawn(block())
            .with_children(|block| spawn_draft(block, draft, start));
    }
    if view.side == InventorySideType::Own {
        panel.spawn(detail_verbs()).with_children(|verbs| {
            spawn_inventory_use_button(verbs);
        });
    }
}

/// Spawn the hold summary into the panel: the ship's name and hull class
/// with the Hold tag, Hold, Items and Value, the hold bar at the panel's
/// width, then the Categories table with each zero dim.
fn spawn_hold(panel: &mut ChildSpawnerCommands, view: &HoldView, icons: &InterfaceIcons) {
    panel
        .spawn(detail_head(&view.name, &view.class))
        .with_children(|head| {
            head.spawn(tag("Hold", UiColorType::TextSecondary))
                .entry::<Node>()
                .and_modify(|mut node| node.margin.left = Val::Auto);
        });
    let (load, load_unit) = mass_pair(view.used_g, view.capacity_g);
    let stacks: usize = view.categories.iter().map(|row| row.items).sum();
    let value: u64 = view.categories.iter().map(|row| row.value_cr).sum();
    panel.spawn(stat_row()).with_children(|stats| {
        stats.spawn(stat("Hold", load, &load_unit, false));
        stats.spawn(stat("Items", cr_digits(stacks as u64), "", false));
        stats.spawn(stat("Value", cr_digits(value), "cr", false));
    });
    let fill = if view.capacity_g == 0 {
        0.0
    } else {
        view.used_g as f32 / view.capacity_g as f32
    };
    panel.spawn(bar(fill, UiColorType::Text));
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header(
            "Categories",
            view.categories.len().to_string(),
        ));
        block
            .spawn(data_table(CATEGORY_COLUMNS, None))
            .with_children(|table| {
                for row in &view.categories {
                    let ink = if row.items == 0 {
                        CellInkType::Dim
                    } else {
                        CellInkType::Body
                    };
                    let (grams, grams_unit) = mass_text(row.grams);
                    table
                        .spawn((table_row(), Pickable::IGNORE))
                        .with_children(|cells| {
                            cells
                                .spawn(table_cell(&CATEGORY_COLUMNS[0]))
                                .with_children(|cell| {
                                    cell.spawn(cell_icon(
                                        icons.category(row.category),
                                        category_color(row.category),
                                    ));
                                    cell.spawn(cell_text(
                                        category_label(row.category),
                                        CellInkType::Body,
                                    ));
                                });
                            cells
                                .spawn(table_cell(&CATEGORY_COLUMNS[1]))
                                .with_child(cell_text(cr_digits(row.items as u64), ink));
                            cells.spawn(table_cell(&CATEGORY_COLUMNS[2])).with_child((
                                value_unit_toned(grams, grams_unit, UiColorType::TextBody),
                                ink,
                            ));
                            cells.spawn(table_cell(&CATEGORY_COLUMNS[3])).with_child((
                                value_unit_toned(
                                    cr_digits(row.value_cr),
                                    "cr",
                                    UiColorType::TextBody,
                                ),
                                ink,
                            ));
                        });
                }
            });
    });
}

/// The move section: the head names the verb and the Target, with the
/// balance the move runs against at its right; the amount line ends in the
/// verb; under it, what a trade pays or earns and the Weight.
fn spawn_draft(block: &mut ChildSpawnerCommands, draft: &DraftShape, start: Amount) {
    spawn_block_header(block, draft.word, draft.target.clone(), |slot| {
        if let Some((label, value, unit)) = &draft.balance {
            slot.spawn(dim_line(label.clone()));
            slot.spawn(value_unit(value.clone(), unit));
        }
    });
    block
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|line| {
            line.spawn((
                InventoryDraftAmount,
                amount_row(AmountSpec::new(DRAFT).start(start)),
            ))
            .observe(on_inventory_draft_amount)
            .entry::<Node>()
            .and_modify(|mut node| {
                node.flex_grow = 1.0;
                node.min_width = px(0);
            });
            gated_verb(
                line,
                INVENTORY_DRAFT_CONFIRM.to_string(),
                ButtonSpec::control(draft.word).primary(),
                VerbGate::Disabled,
            )
            .insert(InventoryDraftConfirm)
            .observe(confirm_inventory_draft);
        });
    block
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|kv| {
            if let Some(price) = draft.price {
                spawn_kv(
                    kv,
                    price,
                    (
                        Name::new(INVENTORY_DRAFT_PRICE),
                        DraftFigureType::Price,
                        value_unit("0", "cr"),
                    ),
                );
            }
            spawn_kv(
                kv,
                "Weight",
                (
                    Name::new(INVENTORY_TOTAL_WEIGHT),
                    DraftFigureType::Weight,
                    value_unit("0", "kg"),
                ),
            );
        });
}

/// Write the open draft's amount, Weight, price and verb gate in place: the
/// amount runs from one to the source stock ([`draft_amount`]); the part that blocks the move
/// turns to the danger tone and the verb is disabled while the plan rule
/// would refuse it.
pub(crate) fn sync_inventory_draft(
    mut commands: Commands,
    ships: InventoryShips,
    runtime: Res<InventoryRuntime>,
    mut q_amount: Query<(Entity, &mut Amount), With<InventoryDraftAmount>>,
    q_children: Query<&Children>,
    q_top: Query<Option<&Short>, With<AmountTop>>,
    q_focused: Query<(), (With<AmountField>, With<TextFieldFocused>)>,
    mut q_figure: Query<(&DraftFigureType, &mut Text, &Children, &mut ThemedText)>,
    mut q_unit: Query<&mut TextSpan>,
    mut q_confirm: Query<&mut VerbGate, With<InventoryDraftConfirm>>,
) {
    if q_amount.is_empty() && q_confirm.is_empty() {
        return;
    }
    let (Some(pair), Some(draft)) = (ships.pair(), runtime.draft.as_ref()) else {
        for (row, _) in &q_amount {
            for part in q_children.iter_descendants(row) {
                if q_focused.contains(part) {
                    commands.entity(part).remove::<TextFieldFocused>();
                }
            }
        }
        return;
    };
    let check = ships.check_draft(pair, draft);
    for (row, mut amount) in &mut q_amount {
        let wanted = draft_amount(draft.quantity, check.have);
        if *amount != wanted {
            *amount = wanted;
        }
        let short = Short(check.block == Some(DraftBlockType::Stock));
        for part in q_children.iter_descendants(row) {
            if let Ok(current) = q_top.get(part) {
                if current != Some(&short) {
                    commands.entity(part).insert(short);
                }
            }
        }
    }
    let grams = ships
        .items()
        .design(&draft.item)
        .stack_mass_g(draft.quantity);
    for (figure, mut text, children, mut themed) in &mut q_figure {
        let (value, unit, danger) = match figure {
            DraftFigureType::Weight => {
                let (value, unit) = mass_text(grams);
                (
                    value,
                    unit.to_string(),
                    matches!(check.block, Some(DraftBlockType::Room { .. })),
                )
            }
            DraftFigureType::Price => (
                check.price_cr.map_or_else(|| "-".to_string(), cr_digits),
                "cr".to_string(),
                check.block == Some(DraftBlockType::Price),
            ),
        };
        if text.0 != value {
            text.0 = value;
        }
        let tone = if danger {
            UiColorType::Danger
        } else {
            UiColorType::Text
        };
        if themed.color != tone {
            themed.color = tone;
        }
        for child in children {
            if let Ok(mut span) = q_unit.get_mut(*child) {
                let wanted = format!(" {unit}");
                if span.0 != wanted {
                    span.0 = wanted;
                }
            }
        }
    }
    let gate = if check.block.is_none() {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    };
    for mut verb in &mut q_confirm {
        verb.set_if_neq(gate.clone());
    }
}

/// Pick the clicked row; the second click of a double click moves its whole
/// stack, or one with Shift held, by the verb the row offers.
#[expect(
    clippy::too_many_arguments,
    reason = "the row, its ships, the pane state, the click clock and Shift, the cue and the command"
)]
fn on_inventory_row(
    activate: On<Activate>,
    q_row: Query<&InventoryRow>,
    ships: InventoryShips,
    time: Res<Time<Real>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut runtime: ResMut<InventoryRuntime>,
    mut actions: MessageWriter<InventoryActionCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(row) = q_row.get(activate.entity) else {
        return;
    };
    let double = runtime
        .click
        .press((row.side.clone(), row.item.clone()), time.elapsed_secs());
    if pick_row(&mut runtime, &ships, row) {
        play_menu_select(&mut commands, bank.as_deref());
    }
    if double {
        let one = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
        if let Some(command) = quick_inventory_action(&mut runtime, &ships, &row.item, one) {
            actions.write(command);
        }
    }
}

/// Pick `row` and open the draft it offers toward the shown source; returns
/// whether the pick changed.
fn pick_row(runtime: &mut InventoryRuntime, ships: &InventoryShips, row: &InventoryRow) -> bool {
    let picked = Some((row.side.clone(), row.item.clone()));
    if runtime.selected == picked {
        return false;
    }
    runtime.selected = picked;
    if let Some(pair) = ships.pair() {
        let terms = ships.partner_terms(pair);
        let has_intake = ships.intake(pair.own).is_some();
        settle_draft(runtime, ships, pair, terms.as_ref(), has_intake);
    }
    true
}

/// The command a double click on the row of `item` sends: the draft's verb
/// at the whole source stack, or at one with `one` (Shift held). It is the
/// same [`InventoryActionCommand`] the verb writes, so it refuses exactly as
/// the verb would. `None` while the row offers nothing, and for Jettison:
/// dumping cargo is not a transaction.
fn quick_inventory_action(
    runtime: &mut InventoryRuntime,
    ships: &InventoryShips,
    item: &ItemDesignId,
    one: bool,
) -> Option<InventoryActionCommand> {
    let draft = runtime
        .draft
        .as_mut()
        .filter(|draft| draft.item == *item && draft.action != InventoryActionType::Jettison)?;
    let quantity = if one { 1 } else { ships.draft_stock(draft) };
    draft.quantity = quantity;
    Some(InventoryActionCommand {
        action: draft.action,
        item: draft.item.clone(),
        quantity,
    })
}

/// The pane's keys while it owns the interface and the Items view shows:
/// `viewer_next` and `viewer_prev` step the pick through the shown rows,
/// Your ship's first, as a click would. The plugin runs it in
/// `InputMode::Normal` only, so the amount field types the key instead.
pub(crate) fn inventory_keys(
    input: NovaOsAppInput,
    ships: InventoryShips,
    mut runtime: ResMut<InventoryRuntime>,
    craft: Option<Res<CraftRuntime>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if !input.app_is_active(InterfacePaneType::Inventory)
        || craft.is_some_and(|craft| craft.is_open())
    {
        return;
    }
    let forward = input.just_pressed("viewer_next");
    if !forward && !input.just_pressed("viewer_prev") {
        return;
    }
    let rows: Vec<InventoryRow> = [&runtime.view.own, &runtime.view.partner.clone().flatten()]
        .into_iter()
        .flatten()
        .flat_map(|section| section.rows.iter())
        .map(|row| InventoryRow {
            side: row.side.clone(),
            item: row.item.clone(),
        })
        .collect();
    let current = runtime.selected.as_ref().and_then(|(side, item)| {
        rows.iter()
            .position(|row| row.side == *side && row.item == *item)
    });
    if let Some(next) = cycle_index(current, rows.len(), forward) {
        if pick_row(&mut runtime, &ships, &rows[next]) {
            play_menu_select(&mut commands, bank.as_deref());
        }
    }
}

/// Wheel-scroll a table or the detail while the pointer is over it.
pub(crate) fn scroll_inventory_pane(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<ItemsScroll>,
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
