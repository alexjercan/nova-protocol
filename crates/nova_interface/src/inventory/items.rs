//! The Inventory pane's body and its item parts: the head with the category
//! filter, Your ship's list and the Target list with its Target select, and
//! the item detail: the picked row with its move section, or with nothing
//! picked the hold summary. The Craft list, the Craft panel and the queue's
//! In progress panel come from `crate::craft`; `layout` fits the parts to the
//! window.
//!
//! A row is dense: icon, name, `xN`. Its hover is the item's card
//! ([`item_card`]). Its Price is what the trader deals the item at on that
//! side: the bid on Your ship, the ask on the Target, with the reference
//! and the trader's percent; the reference alone, said to be one, where no
//! trader quotes the item ([`crate::price`]).
//!
//! The pane opens with nothing picked. A click picks a row; the pick lasts
//! until its row leaves the shown rows (sold, moved, filtered out) or a
//! click lands on a list's area under its rows.
//!
//! Each frame [`update_inventory_view`] reads the holds into view structs
//! and rebuilds the head, a table or the detail only where its part
//! changed; [`sync_inventory_draft`] writes the open draft's amount, figures
//! and verb gate in place between rebuilds, so a typed amount or a slider
//! drag is never dropped.
//!
//! Touch this module when changing what the item lists show or how a row
//! is picked.

use bevy::{
    ecs::system::RunSystemOnce,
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
    widget::{DoubleClick, TextFieldFocused, ThemedText},
};
use nova_world_base::prelude::CivilizationField;

use super::{
    action_word, confirm_inventory_draft, detail_on_screen, head_slot, list_on_screen,
    offered_action, on_inventory_draft_amount, partner_sources, read_use_gate, run_lists,
    selected_consumable, spawn_column_head, spawn_inventory_use_button, spawn_strip_block,
    switch_options, CreditTakeCommand, DraftBlockType, DraftCheck, InventoryActionCommand,
    InventoryActionType, InventoryDraft, InventoryItemDetail, InventoryLayoutType,
    InventoryListColumn, InventoryListType, InventoryListsPanel, InventoryPair, InventoryPickType,
    InventoryRuntime, InventoryShips, InventorySideColumn, InventorySideType, InventorySplit,
    InventorySwitchBar, PartnerTerms, SwitchView, TakeAllCommand, INVENTORY_USE_BUTTON,
};
use crate::{
    craft::{
        authored_recipe, box_rows, over_job_panel, side_column, side_panel, spawn_craft_card,
        spawn_craft_column, spawn_job_panel, CraftCard, CraftRuntime, CraftViewport, JobHead,
        JobPanel, JobRows,
    },
    icons::InterfaceIcons,
    observe::{
        DraftFigureView, DraftView, FactView, HoldCategoryView, HoldSummaryView,
        InventoryDetailView, InventoryPaneView, ItemListView, ItemRowView, OptionView,
        PickedItemView, SelectView, VerbView,
    },
    pane::{gated_verb, interface_shown, InterfacePaneType},
    price::{price_fact, unit_price_row, ItemPriceType},
    ships::{mass_pair, mass_text},
    stations::StationsReads,
    terminal::{NovaOsAppInput, NovaOsCloseTransition},
    viewer::cycle_index,
};

/// The name of the Inventory pane's body.
pub const INVENTORY_PANE: &str = "InventoryPane";
/// The name of the item detail: its boxes' viewport.
pub const INVENTORY_DETAIL: &str = "InventoryDetail";
/// The name prefix of a category filter option; `All` or the category's
/// word follows.
pub const INVENTORY_FILTER_PREFIX: &str = "InventoryFilter-";
/// The name of the Target select in the Target table's head; its options
/// read `Select Option <label>`.
pub const INVENTORY_TARGET: &str = "InventoryTarget";
/// The name of the loot row's Take all verb.
pub const INVENTORY_TAKE_ALL: &str = "InventoryTakeAll";
/// The name of the loot row's Take credits verb.
pub const INVENTORY_TAKE_CREDITS: &str = "InventoryTakeCredits";
pub(super) const TAKE_CREDITS_LABEL: &str = "Take credits";
/// The name of the draft's Weight figure.
pub const INVENTORY_TOTAL_WEIGHT: &str = "InventoryTotalWeight";
/// The name of the draft's price figure: what a trade pays or earns.
pub const INVENTORY_DRAFT_PRICE: &str = "InventoryDraftPrice";
/// The name prefix of the draft's amount row: `InventoryDraftField`,
/// `InventoryDraftSlider`, `InventoryDraftMax`.
const DRAFT: &str = "InventoryDraft";
/// The name of the draft's verb at the end of the amount line.
pub const INVENTORY_DRAFT_CONFIRM: &str = "InventoryDraftConfirm";

/// The width of a hold meter in its list head, in logical px.
const METER_W: f32 = 110.0;

/// The categories the filter lists, in its order.
pub(crate) const FILTER_ORDER: [ItemCategoryType; 9] = [
    ItemCategoryType::Raw,
    ItemCategoryType::Material,
    ItemCategoryType::Repair,
    ItemCategoryType::Medical,
    ItemCategoryType::Parts,
    ItemCategoryType::Ammo,
    ItemCategoryType::Food,
    ItemCategoryType::Contraband,
    ItemCategoryType::Research,
];

/// The hold summary's category table: one row per category of
/// [`FILTER_ORDER`].
const CATEGORY_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Category", ColumnWidthType::Share(1.0)),
    TableColumn::new("Items", ColumnWidthType::Px(52.0)).end(),
    TableColumn::new("Weight", ColumnWidthType::Px(84.0)).end(),
    TableColumn::new("Value", ColumnWidthType::Px(84.0)).end(),
];

/// An item list: one column, sorted by name. The figures are in each row's
/// hover.
const ITEM_COLUMNS: &[TableColumn] =
    &[TableColumn::new("Item", ColumnWidthType::Share(1.0)).sortable()];

/// The word a category reads in the filter and the detail's tag.
pub(crate) fn category_label(category: ItemCategoryType) -> &'static str {
    match category {
        ItemCategoryType::Food => "Food",
        ItemCategoryType::Ammo => "Ammo",
        ItemCategoryType::Repair => "Repair",
        ItemCategoryType::Medical => "Medical",
        ItemCategoryType::Raw => "Raw",
        ItemCategoryType::Material => "Material",
        ItemCategoryType::Parts => "Parts",
        ItemCategoryType::Contraband => "Contraband",
        ItemCategoryType::Research => "Research",
    }
}

/// A station the player owns and is not docked at, as the partner table
/// reads it: live, or frozen in a sector the player left.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct OwnedStock {
    pub(crate) id: nova_events::prelude::GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) credits_cr: u32,
    /// The hold's capacity in grams.
    pub(crate) capacity_g: u32,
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
                capacity_g: station.hold.capacity_g(),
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

/// The lists' head as last built.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeadView {
    filter: Option<ItemCategoryType>,
}

/// One list row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowView {
    pub(crate) side: InventorySideType,
    pub(crate) item: ItemDesignId,
    name: String,
    category: ItemCategoryType,
    count: u32,
    /// The hover.
    card: TooltipCard,
}

/// One table's section as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SectionView {
    title: String,
    /// The shown hold's meter: fill in thousandths, used mass figure, and
    /// `/ <capacity> <unit>`.
    meter: Option<(u32, String, String)>,
    /// The Target select's places, with the shown one; empty for Your ship.
    sources: Vec<(InventorySideType, String)>,
    source_at: usize,
    /// The shown source's balance: the docked partner's, an own ship's or a
    /// station's read away. `None` for Your ship, whose balance the title row
    /// shows, and for a Storage, which keeps the player's items and no
    /// balance; the head then shows no figure.
    credits: Option<u32>,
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
    /// For a trade: the price label.
    price: Option<&'static str>,
}

/// The stacks of one category in a hold: one row of the hold summary's
/// category table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CategoryTally {
    pub(crate) category: ItemCategoryType,
    /// The stacks: the rows the category shows in Your ship's table.
    pub(crate) items: usize,
    /// The mass of the stacks in grams.
    pub(crate) grams: u64,
    /// The stacks at the reference bid.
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
            row.value_cr += design.reference_price().sell_cr(count);
            row.items += 1;
            row.grams += design.stack_mass_g(count);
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
    presentation: TooltipCard,
    draft: Option<DraftShape>,
    /// The player's own row of an item Use takes.
    usable: bool,
}

/// The item parts of the pane as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ItemsView {
    /// The head the parts were built into: a body rebuilt in one frame
    /// holds none of them.
    pub(crate) body: Option<Entity>,
    head: Option<HeadView>,
    own: Option<SectionView>,
    partner: Option<Option<SectionView>>,
    detail: Option<DetailView>,
    /// The list switch, built by `layout`.
    pub(crate) switch: Option<SwitchView>,
}

impl ItemsView {
    /// Whether no part of the pane is cached as built.
    fn is_empty(&self) -> bool {
        self.body.is_none()
            && self.head.is_none()
            && self.own.is_none()
            && self.partner.is_none()
            && self.detail.is_none()
            && self.switch.is_none()
    }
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

/// The lists' head: the category filter.
#[derive(Component)]
pub(crate) struct ItemsHead;

/// A table section's head.
#[derive(Component)]
pub(crate) struct SectionHead(pub(crate) TableSideType);

/// The row under the strip block that holds a wreck's [`LootPart`]s while
/// the block is hidden: the balance, Take credits and Take all, in that
/// order. [`place_loot_row`](super::place_loot_row) shows it.
#[derive(Component)]
pub(crate) struct LootRow;

/// One of a wreck's loot verbs and its balance, spawned while the Target
/// view has loot. [`place_loot_row`](super::place_loot_row) puts each in its
/// strip block cell while the block shows, else in the [`LootRow`].
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LootPart(pub(crate) LootPartType);

/// A [`LootPart`]'s kind, in its [`LootRow`] order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum LootPartType {
    /// The wreck's balance, hidden with Take credits.
    Balance,
    TakeCredits,
    TakeAll,
}

/// A table section's scrolling table.
#[derive(Component)]
pub(crate) struct SectionScroll(pub(crate) TableSideType);

/// The item detail's viewport, which holds its boxes.
#[derive(Component)]
pub(crate) struct ItemsDetail;

/// An item list or detail viewport of the pane, which
/// [`scroll_inventory_pane`] scrolls.
#[derive(Component)]
pub(crate) struct ItemsScroll;

/// A table row: a click picks it.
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

/// A draft total's row, whose calculation hover is written in place.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DraftSheet(DraftFigureType);

/// A draft figure written in place.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DraftFigureType {
    /// The mass the amount moves.
    Weight,
    /// What a trade of the amount pays or earns.
    Price,
}

/// Build the Inventory pane body: the list switch's bar over the page split
/// of the lists panel and the detail column. The lists panel holds the
/// filter head, the strip block and one column per list; the detail column
/// holds the item detail or the Craft panel over the one In progress panel.
/// `fit_inventory_pane` shows and sizes them.
pub(crate) fn inventory_body(body: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    body.spawn((
        InventoryPaneMarker,
        Name::new(INVENTORY_PANE),
        // A zero minimum width: the fit measures the width the window gives,
        // not the width the widest layout asks for.
        Node {
            flex_grow: 1.0,
            min_width: px(0),
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(metrics::GAP_L),
            ..default()
        },
    ))
    .with_children(|pane| {
        pane.spawn((
            InventorySwitchBar,
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Row,
                flex_shrink: 0.0,
                ..default()
            },
        ));
        pane.spawn((
            InventorySplit,
            Node {
                min_width: px(0),
                ..page_split()
            },
        ))
        .with_children(|split| {
            split
                .spawn((
                    InventoryListsPanel,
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
                    spawn_strip_block(panel, icons);
                    // `place_loot_row` fills and shows it.
                    panel.spawn((
                        LootRow,
                        Node {
                            display: Display::None,
                            flex_shrink: 0.0,
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::FlexEnd,
                            align_items: AlignItems::Center,
                            column_gap: px(metrics::GAP_S),
                            row_gap: px(metrics::GAP_S),
                            ..default()
                        },
                    ));
                    // The heads share one row and the tables the row under
                    // it, so the three tables start at one height however
                    // a head wraps.
                    panel
                        .spawn(Node {
                            flex_grow: 1.0,
                            min_height: px(0),
                            flex_direction: FlexDirection::Column,
                            row_gap: px(metrics::GAP),
                            ..default()
                        })
                        .with_children(|lists| {
                            let row = || Node {
                                min_height: px(0),
                                column_gap: px(metrics::GAP_XL),
                                ..default()
                            };
                            let heads = lists
                                .spawn(Node {
                                    flex_shrink: 0.0,
                                    ..row()
                                })
                                .id();
                            let bodies = lists
                                .spawn(Node {
                                    flex_grow: 1.0,
                                    ..row()
                                })
                                .id();
                            let commands = lists.commands_mut();
                            for side in [TableSideType::Own, TableSideType::Partner] {
                                spawn_section(commands, (heads, bodies), side);
                            }
                            spawn_craft_column(commands, (heads, bodies));
                        });
                });
            split
                .spawn((InventorySideColumn, side_column()))
                .with_children(|column| {
                    column
                        .spawn((
                            InventoryItemDetail,
                            ItemsDetail,
                            ItemsScroll,
                            Name::new(INVENTORY_DETAIL),
                            side_panel(true),
                            ScrollPosition::default(),
                            Hovered::default(),
                        ))
                        .entry::<Node>()
                        .and_modify(|mut node| {
                            node.flex_basis = px(0);
                            node.overflow = Overflow::scroll_y();
                        })
                        .and_modify(over_job_panel)
                        .entity()
                        .with_edge_scroll_bar();
                    spawn_craft_card(column);
                    spawn_job_panel(
                        column,
                        (JobPanel, Name::new("InventoryProgressPanel")),
                        JobHead,
                        (JobRows, CraftViewport),
                    );
                });
        });
    });
}

/// One item list's column: its head in the heads row and its scrolling
/// list in the tables row, both of `(heads, bodies)`.
fn spawn_section(commands: &mut Commands, (heads, bodies): (Entity, Entity), side: TableSideType) {
    let list = match side {
        TableSideType::Own => InventoryListType::Ship,
        TableSideType::Partner => InventoryListType::Target,
    };
    commands.spawn((
        InventoryListColumn(list),
        SectionHead(side),
        list_column(),
        ChildOf(heads),
    ));
    commands
        .spawn((InventoryListColumn(list), list_column(), ChildOf(bodies)))
        .with_children(|section| {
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

/// A list's column: an equal share of the lists panel.
pub(crate) fn list_column() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        min_width: px(0),
        min_height: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: px(metrics::GAP),
        ..default()
    }
}

/// A primary click on a table's area under its rows clears the pick, so the
/// detail shows the hold again. A click on a row or a head stops at that
/// node.
pub(crate) fn clear_pick_under_rows(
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

/// Spawn the lists' head: the category filter, which wraps in a narrow
/// pane rather than clipping.
fn spawn_head(head: &mut ChildSpawnerCommands, view: &HeadView) {
    head.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        min_height: px(metrics::CONTROL_H),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|row| {
        row.spawn(segmented_container_wrapping())
            .with_children(|seg| {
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
/// `<name> Market` while it trades, else its bare name, a ship's or a
/// wreck's `Faction / Ship` with no status; `<name> Storage`; an own ship
/// hold and a station away read their names. Each name is the hull's
/// [`ContactName`].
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
        InventorySideType::Partner => partner(),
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

/// The stacks of a source, its owner's balance and its capacity in grams:
/// the docked partner's hold, its storage, an own ship's hold, or a remote
/// station's hold.
fn source_stacks(
    source: &InventorySideType,
    pair: InventoryPair,
    ships: &InventoryShips,
    stocks: &OwnedStocks,
) -> Option<(Option<u32>, u32, Vec<(ItemDesignId, u32)>)> {
    match source {
        InventorySideType::Station(id) => {
            let stock = stocks.0.iter().find(|stock| stock.id == *id)?;
            Some((
                Some(stock.credits_cr),
                stock.capacity_g,
                stock.stacks.clone(),
            ))
        }
        InventorySideType::Hold(ship) => {
            let (_, hold, _, credits) = ships.ship(*ship);
            Some((
                Some(credits),
                hold.capacity_g(),
                ships.side_stacks(pair, source)?,
            ))
        }
        InventorySideType::Partner => {
            let partner = pair.partner?;
            let (_, hold, _, credits) = ships.ship(partner);
            Some((
                Some(credits),
                hold.capacity_g(),
                ships.side_stacks(pair, source)?,
            ))
        }
        InventorySideType::Storage => Some((
            None,
            ships.storage(pair)?.cap_g(),
            ships.side_stacks(pair, source)?,
        )),
        InventorySideType::Own => None,
    }
}

/// `rows` by name, in `sort`'s direction: the Item column is the one sortable
/// column.
fn sorted_rows(mut rows: Vec<RowView>, sort: TableSort) -> Vec<RowView> {
    let order = sort.order(&rows.iter().map(|row| row.name.clone()).collect::<Vec<_>>());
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
    icons: Res<InterfaceIcons>,
    (relations, clock, styles, consumables, recipes): (
        Option<Res<CivilizationRelations>>,
        Option<Res<WorldClock>>,
        Option<Res<GameStyles>>,
        Option<Res<ActiveEngineRules>>,
        Option<Res<GameRecipes>>,
    ),
    q_style: Query<&ShipStyle>,
    mut q_parts: ParamSet<(
        Query<Entity, With<ItemsHead>>,
        Query<(Entity, &SectionHead)>,
        Query<(Entity, &SectionScroll)>,
        Query<Entity, With<ItemsDetail>>,
        Query<Entity, With<LootRow>>,
        Query<Entity, With<LootPart>>,
    )>,
) {
    let Ok(head) = q_parts.p0().single() else {
        if !runtime.view.is_empty() {
            runtime.view = ItemsView::default();
        }
        return;
    };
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
    let market = terms.as_ref().is_some_and(|terms| terms.trades);
    // Docked at an owned station or ship, nothing trades: no Price. Else
    // an item no market deals here reads its reference.
    let at_own = terms.as_ref().is_some_and(|terms| terms.owned);
    let unquoted = |owned: bool| {
        if owned {
            ItemPriceType::Owned
        } else {
            ItemPriceType::Reference
        }
    };
    let own_rows: Vec<RowView> = own_hold
        .stacks()
        .filter(|(item, _)| shown(item))
        .map(|(item, count)| {
            let design = items.design(item);
            let price = if market {
                ships.item_price(pair, item, ItemTradeType::Sell)
            } else {
                unquoted(at_own)
            };
            let card = catalog_item_card(design, items, recipes.as_deref(), &icons, &price);
            RowView {
                side: InventorySideType::Own,
                item: item.clone(),
                name: design.name.clone(),
                category: design.category,
                count,
                card,
            }
        })
        .collect();
    let own_sort = TableSort {
        column: 0,
        descending: runtime.own_descending,
    };
    let own_rows = sorted_rows(own_rows, own_sort);
    let used = own_hold.used_g(items);
    let capacity = u64::from(own_hold.capacity_g());

    // The partner's rows, from the shown source.
    let partner = source.as_ref().and_then(|source| {
        let (credits, capacity_g, stacks) = source_stacks(source, pair, &ships, &stocks)?;
        let used_g = stacks
            .iter()
            .map(|(item, count)| items.design(item).stack_mass_g(*count))
            .try_fold(0_u64, u64::checked_add)
            .expect("inventory source mass exceeds u64 grams");
        let market = *source == InventorySideType::Partner
            && terms.as_ref().is_some_and(|terms| terms.trades);
        let rows: Vec<RowView> = stacks
            .iter()
            .filter(|(item, _)| shown(item))
            .map(|(item, count)| {
                let design = items.design(item);
                let price = if market {
                    ships.item_price(pair, item, ItemTradeType::Buy)
                } else {
                    unquoted(at_own || matches!(source, InventorySideType::Station(_)))
                };
                let card = catalog_item_card(design, items, recipes.as_deref(), &icons, &price);
                RowView {
                    side: source.clone(),
                    item: item.clone(),
                    name: design.name.clone(),
                    category: design.category,
                    count: *count,
                    card,
                }
            })
            .collect();
        Some((
            credits,
            (used_g, u64::from(capacity_g)),
            sorted_rows(
                rows,
                TableSort {
                    column: 0,
                    descending: runtime.partner_descending,
                },
            ),
        ))
    });

    // An item pick lasts while its row shows; nothing picked shows the hold.
    let shows = |side: &InventorySideType, item: &ItemDesignId| {
        own_rows
            .iter()
            .chain(partner.iter().flat_map(|(_, _, rows)| rows.iter()))
            .any(|row| row.side == *side && row.item == *item)
    };
    if runtime
        .picked_item()
        .is_some_and(|(side, item)| !shows(side, item))
    {
        runtime.selected = None;
    }
    let picked = runtime
        .picked_item()
        .map(|(side, item)| (side.clone(), item.clone()));
    settle_draft(runtime, &ships, pair, terms.as_ref(), has_intake);

    // Head.
    let head_view = HeadView { filter };
    if runtime.view.head.as_ref() != Some(&head_view) {
        commands.entity(head).despawn_children();
        commands
            .entity(head)
            .with_children(|head| spawn_head(head, &head_view));
        runtime.view.head = Some(head_view);
    }

    // A hold's meter, as both list heads show it.
    let hold_meter = |used: u64, capacity: u64| {
        let (load, load_unit) = mass_pair(used, capacity);
        (
            u32::try_from((u128::from(used) * 1000 / u128::from(capacity.max(1))).min(1000))
                .expect("meter is at most 1000"),
            load,
            load_unit,
        )
    };

    // Your ship.
    let own_name = ships.name_or(pair.own, "Your ship");
    let own_view = SectionView {
        title: ships.own_label(pair),
        meter: Some(hold_meter(used, capacity)),
        sources: Vec::new(),
        source_at: 0,
        credits: None,
        refused: false,
        loot: None,
        picked: picked
            .as_ref()
            .filter(|(side, _)| *side == InventorySideType::Own)
            .map(|(_, item)| item.clone()),
        rows: own_rows,
        sort: Some(own_sort),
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
    let partner_view = partner.map(|(credits, (used_g, capacity_g), rows)| {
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
                .and_then(|pair| ships.affiliated_market(pair))
                .zip(relations.as_deref().zip(clock.as_deref()))
                .is_some_and(|(market, (relations, clock))| {
                    let seeded = CivilizationField::new(market.civilization.world_seed)
                        .civilization(market.civilization.node)
                        .relation;
                    refusal(relations, &market.civilization, seeded, clock.play_seconds).is_some()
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
            meter: Some(hold_meter(used_g, capacity_g)),
            source_at: sources.iter().position(|each| *each == source).unwrap_or(0),
            sources: labels,
            credits,
            refused,
            loot,
            picked: picked
                .as_ref()
                .filter(|(side, _)| *side == source)
                .map(|(_, item)| item.clone()),
            rows,
            sort: Some(TableSort {
                column: 0,
                descending: runtime.partner_descending,
            }),
        }
    });
    if runtime.view.partner.as_ref() != Some(&partner_view) {
        match &partner_view {
            Some(view) => rebuild_section(
                &mut commands,
                &mut q_parts,
                TableSideType::Partner,
                view,
                &icons,
            ),
            None => {
                clear_section(&mut commands, &mut q_parts, TableSideType::Partner);
                if let Some((head, _)) = q_parts
                    .p1()
                    .iter()
                    .find(|(_, part)| part.0 == TableSideType::Partner)
                {
                    commands
                        .entity(head)
                        .with_child(text("No target.", TextRole::Body));
                }
            }
        }
        runtime.view.partner = Some(partner_view);
    }

    // The detail.
    let detail = match &picked {
        Some((side, item)) => {
            let row = runtime
                .view
                .own
                .iter()
                .chain(runtime.view.partner.iter().flatten())
                .flat_map(|section| &section.rows)
                .find(|row| row.side == *side && row.item == *item)
                .expect("an item pick has a visible row");
            let place = if *side == InventorySideType::Own {
                own_name.clone()
            } else {
                source_label(side, terms.as_ref(), pair, &ships, &stocks)
            };
            DetailView::Item(detail_view(row, place, runtime, consumables.as_deref()))
        }
        None => DetailView::Hold(HoldView {
            name: own_name.clone(),
            class: q_style
                .get(pair.own)
                .ok()
                .and_then(|style| style.style.as_deref())
                .zip(styles.as_deref())
                .and_then(|(id, styles)| styles.get_style(id))
                .map_or_else(String::new, |style| style.name.clone()),
            categories: hold_tally(items, own_hold.stacks()),
        }),
    };
    if runtime.view.detail.as_ref() != Some(&detail) {
        if let Ok(panel) = q_parts.p3().single() {
            commands.entity(panel).despawn_scrolled();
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
                        .with_children(|boxes| spawn_detail(boxes, view, start));
                }
                DetailView::Hold(view) => {
                    commands.entity(panel).with_children(|boxes| {
                        spawn_hold(boxes, view, &icons);
                    });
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
    let offered = runtime.picked_item().and_then(|(side, item)| {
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

/// The visible row's presentation, with a place instead of hover quotes.
fn detail_view(
    row: &RowView,
    place: String,
    runtime: &InventoryRuntime,
    consumables: Option<&ActiveEngineRules>,
) -> ItemDetailView {
    let mut presentation = row.card.clone();
    presentation.item.place = place;
    presentation.blocks.clear();
    let item = &row.item;
    let draft = runtime
        .draft
        .as_ref()
        .filter(|draft| draft.item == *item)
        .map(|draft| DraftShape {
            action: draft.action,
            word: action_word(draft.action),
            price: draft.action.trade().map(|trade| match trade {
                ItemTradeType::Sell => "Total income",
                ItemTradeType::Buy => "Total cost",
            }),
        });
    ItemDetailView {
        side: row.side.clone(),
        item: item.clone(),
        presentation,
        draft,
        usable: consumables
            .is_some_and(|consumables| selected_consumable(runtime, consumables).is_some()),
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
        Query<Entity, With<LootRow>>,
        Query<Entity, With<LootPart>>,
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
    // The loot parts may stand in the strip block's cells.
    if side == TableSideType::Partner {
        for part in q_parts.p5().iter() {
            commands.entity(part).despawn();
        }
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
        Query<Entity, With<LootRow>>,
        Query<Entity, With<LootPart>>,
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
            TableSideType::Own => spawn_column_head(head, view.title.clone(), |row| {
                row.spawn(head_slot()).with_children(|slot| {
                    spawn_section_slot(slot, view);
                });
            }),
            TableSideType::Partner => spawn_target_head(head, view),
        });
    }
    if let (Some((take_credits, take_all)), Some(balance), Ok(row)) =
        (&view.loot, view.credits, q_parts.p4().single())
    {
        commands.entity(row).with_children(|row| {
            if *take_credits != VerbGate::Hidden {
                row.spawn((
                    LootPart(LootPartType::Balance),
                    value_unit_toned(
                        cr_digits(u64::from(balance)),
                        "cr",
                        UiColorType::TextSecondary,
                    ),
                ));
                gated_verb(
                    row,
                    INVENTORY_TAKE_CREDITS.to_string(),
                    ButtonSpec::row(TAKE_CREDITS_LABEL),
                    take_credits.clone(),
                )
                .insert(LootPart(LootPartType::TakeCredits))
                .observe(
                    |activate: On<Activate>,
                     q_gate: Query<&VerbGate>,
                     mut actions: MessageWriter<CreditTakeCommand>| {
                        if q_gate.get(activate.entity) == Ok(&VerbGate::Ready) {
                            actions.write(CreditTakeCommand);
                        }
                    },
                );
            }
            gated_verb(
                row,
                INVENTORY_TAKE_ALL.to_string(),
                ButtonSpec::row("Take all"),
                take_all.clone(),
            )
            .insert(LootPart(LootPartType::TakeAll))
            .observe(
                |activate: On<Activate>,
                 q_gate: Query<&VerbGate>,
                 mut actions: MessageWriter<TakeAllCommand>| {
                    if q_gate.get(activate.entity) == Ok(&VerbGate::Ready) {
                        actions.write(TakeAllCommand);
                    }
                },
            );
        });
    }
    if let Some(scroll) = scroll {
        commands.entity(scroll).with_children(|scroll| {
            spawn_table(scroll, side, view, icons);
        });
    }
}

/// Your ship's head slot: the hold's meter at the right edge.
fn spawn_section_slot(slot: &mut ChildSpawnerCommands, view: &SectionView) {
    if let Some((fill, value, unit)) = &view.meter {
        slot.spawn(Node {
            // The bar grows from nothing to its full width, so it gives way
            // before the figure leaves the head's row.
            flex_grow: 1.0,
            max_width: px(METER_W),
            ..default()
        })
        .with_child(bar(*fill as f32 / 1000.0, UiColorType::Text));
        slot.spawn(value_unit_toned(
            value.clone(),
            unit,
            UiColorType::TextSecondary,
        ));
    }
}

/// The Target table's head: the title, the Target select of every place
/// the player can move to or read, then the right slot: the refusal chip,
/// the shown source's balance and the shown hold's meter.
fn spawn_target_head(head: &mut ChildSpawnerCommands, view: &SectionView) {
    spawn_column_head(head, view.title.clone(), |row| {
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
        // The slot keeps its whole width: where it cannot stand beside the
        // select, the head row wraps it to a line of its own, at the right
        // edge. A meter squeezed beside the select read as a stub. Only a
        // line too narrow for it puts the balance over the meter.
        row.spawn((
            BlockHead,
            Node {
                flex_grow: 1.0,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP_S),
                row_gap: px(metrics::GAP_S),
                ..default()
            },
        ))
        .with_children(|slot| {
            if view.refused {
                slot.spawn(state_chip("Refused", StateChipType::Fault));
            }
            if let Some(credits) = view.credits {
                let balance = |credits| {
                    value_unit_toned(
                        cr_digits(u64::from(credits)),
                        "cr",
                        UiColorType::TextSecondary,
                    )
                };
                if view.loot.is_some() {
                    // A change in the balance must not move the Target meter
                    // to a different line when the wreck is looted.
                    let cell = || Node {
                        grid_row: GridPlacement::start(1),
                        grid_column: GridPlacement::start(1),
                        ..default()
                    };
                    slot.spawn(Node {
                        display: Display::Grid,
                        justify_items: JustifyItems::End,
                        ..default()
                    })
                    .with_children(|digits| {
                        digits.spawn((cell(), balance(credits)));
                        digits.spawn((cell(), balance(u32::MAX), Visibility::Hidden));
                    });
                } else {
                    slot.spawn(balance(credits));
                }
            }
            if let Some((fill, value, unit)) = &view.meter {
                slot.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: px(metrics::GAP_S),
                    ..default()
                })
                .with_children(|meter| {
                    meter
                        .spawn(Node {
                            width: px(METER_W),
                            flex_shrink: 0.0,
                            ..default()
                        })
                        .with_child(bar(*fill as f32 / 1000.0, UiColorType::Text));
                    meter.spawn(value_unit_toned(
                        value.clone(),
                        unit,
                        UiColorType::TextSecondary,
                    ));
                });
            }
        });
    });
}

/// The name of a table row: `InventoryRow<side><item>`, the side as a word
/// (`Own`, `Partner`, `Storage`, `Hold`, `Station`). The Target table shows
/// one source at a time, so the word is enough; it names no entity and no
/// station id.
pub(crate) fn row_name(side: &InventorySideType, item: &ItemDesignId) -> String {
    let side = match side {
        InventorySideType::Own => "Own",
        InventorySideType::Partner => "Partner",
        InventorySideType::Storage => "Storage",
        InventorySideType::Hold(_) => "Hold",
        InventorySideType::Station(_) => "Station",
    };
    format!("InventoryRow{side}{item}")
}

/// What `design` is, priced at `price`. The one place that reads the item,
/// so every list, hover and detail shows the same facts of it.
fn item_head(design: &ItemDesign, icons: &InterfaceIcons, price: &ItemPriceType) -> ItemHeadSpec {
    // `mass_text` drops the part of a kilogram, so a round would weigh 0 kg.
    let each = kg_text(design.mass_g.into());
    let each = each.trim_end_matches(" kg").to_string();
    ItemHeadSpec {
        icon: icons.item_categories.icon(design.category),
        tone: design.category.tone(),
        name: design.name.clone(),
        category: category_label(design.category).to_string(),
        facts: std::iter::once(ItemFact::new("Weight", each, "kg").tip(TooltipSheet::note(
            "Weight",
            "Weight per unit of this item.",
        )))
        .chain(price_fact(design, price))
        .collect(),
        place: String::new(),
        about: design.about.clone(),
    }
}

/// Build the item presentation shared by details and hover cards, priced
/// at `price`.
pub(crate) fn item_card(
    design: &ItemDesign,
    icons: &InterfaceIcons,
    recipes: Vec<RecipePlanStep>,
    price: &ItemPriceType,
) -> TooltipCard {
    TooltipCard {
        item: item_head(design, icons, price),
        recipes,
        blocks: Vec::new(),
    }
}

/// Present the item, priced at `price`, with each original batch that
/// produces it.
pub(crate) fn catalog_item_card(
    design: &ItemDesign,
    items: &GameItems,
    recipes: Option<&GameRecipes>,
    icons: &InterfaceIcons,
    price: &ItemPriceType,
) -> TooltipCard {
    let batches = recipes
        .into_iter()
        .flat_map(GameRecipes::item_recipes)
        .filter(|recipe| recipe.output_item() == &design.id)
        .map(|recipe| authored_recipe(recipe, items, icons))
        .collect();
    item_card(design, icons, batches, price)
}

/// A plan line of `count` of `design` with `tally`, hovering the item's
/// card priced at `price`, with its original batches where `recipes` is
/// given.
pub(crate) fn item_need(
    design: &ItemDesign,
    (items, recipes): (&GameItems, Option<&GameRecipes>),
    icons: &InterfaceIcons,
    price: &ItemPriceType,
    (count, tally): (u32, RecipeTallyType),
) -> RecipeNeed {
    RecipeNeed::carded(
        catalog_item_card(design, items, recipes, icons, price),
        count,
        tally,
    )
}

/// One section's table: the head, then the dense rows.
fn spawn_table(
    scroll: &mut ChildSpawnerCommands,
    side: TableSideType,
    view: &SectionView,
    icons: &InterfaceIcons,
) {
    scroll
        .spawn((
            Name::new(match side {
                TableSideType::Own => "InventoryOwnTable",
                TableSideType::Partner => "InventoryPartnerTable",
            }),
            data_table(ITEM_COLUMNS, view.sort),
        ))
        .observe(
            move |change: On<TableSortChanged>, mut runtime: ResMut<InventoryRuntime>| match side {
                TableSideType::Own => runtime.own_descending = change.sort.descending,
                TableSideType::Partner => runtime.partner_descending = change.sort.descending,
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
                    row.card.clone(),
                    ButtonCueType::Owned,
                ));
                if view.picked.as_ref() == Some(&row.item) {
                    entity.insert(Selected);
                }
                entity.observe(on_inventory_row);
                entity.with_children(|cells| {
                    cells
                        .spawn(table_cell(&ITEM_COLUMNS[0]))
                        .with_children(|cell| {
                            spawn_dense_cell(
                                cell,
                                icons.item_categories.icon(row.category),
                                row.category.tone(),
                                &row.name,
                                row.count,
                            );
                        });
                });
            }
        });
}

/// A dense row's cell: the icon, the name, then `xN` after the name; `x0`
/// reads dim. In a narrow column the name gives way to `xN` and ends in
/// `...`. A hidden copy of the whole name sizes the name's clip, so the clip
/// grows back to the whole name when the column widens.
pub(crate) fn spawn_dense_cell(
    cell: &mut ChildSpawnerCommands,
    icon: Handle<Image>,
    color: UiColorType,
    name: &str,
    count: u32,
) {
    cell.spawn(cell_icon(icon, color));
    cell.spawn((
        Node {
            flex_shrink: 1.0,
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|clip| {
        clip.spawn((
            cell_text(name.to_string(), CellInkType::Body),
            Visibility::Hidden,
        ));
        clip.spawn((
            cell_text(name.to_string(), CellInkType::Body),
            EllipsisText(name.to_string()),
        ))
        .entry::<Node>()
        .and_modify(|mut node| {
            node.position_type = PositionType::Absolute;
            node.left = px(0);
            node.top = px(0);
        });
    });
    cell.spawn(cell_text(
        format!("x{}", cr_digits(count.into())),
        if count == 0 {
            CellInkType::Dim
        } else {
            CellInkType::Body
        },
    ));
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

/// Spawn the item identity and its visible actions on the detail surface.
fn spawn_detail(panel: &mut ChildSpawnerCommands, view: &ItemDetailView, start: Amount) {
    spawn_item_presentation(
        panel,
        &view.presentation,
        (TextRole::Title, metrics::DETAIL_ICON),
        RecipePlanColumns::PANEL,
        None,
    );
    if view.draft.is_none() && !view.usable {
        return;
    }
    panel.spawn(divider());
    panel.spawn(box_rows()).with_children(|rows| {
        if let Some(draft) = &view.draft {
            spawn_draft(rows, draft, start);
        }
        if view.usable {
            rows.spawn(detail_verbs())
                .with_children(spawn_inventory_use_button);
        }
    });
}

/// Spawn the hold summary into the panel: the ship's name and hull class,
/// then the category table with each zero dim. The list heads carry the
/// hold meters, so the summary repeats no hold total.
fn spawn_hold(panel: &mut ChildSpawnerCommands, view: &HoldView, icons: &InterfaceIcons) {
    panel.spawn(detail_head(&view.name, &view.class));
    panel.spawn(block()).with_children(|block| {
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
                                        icons.item_categories.icon(row.category),
                                        row.category.tone(),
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

/// The move section: the Quantity label over the amount, Total weight and,
/// for a trade, Total cost or Total income, each hovering its calculation,
/// then the verb across the panel. A refusal by room or by credits adds the
/// limit to the figure it tones ([`sync_inventory_draft`]).
fn spawn_draft(block: &mut ChildSpawnerCommands, draft: &DraftShape, start: Amount) {
    block
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(metrics::GAP_S),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|line| {
            line.spawn(text("Quantity", TextRole::Label));
            line.spawn((
                InventoryDraftAmount,
                amount_row(AmountSpec::new(DRAFT).start(start)),
            ))
            .observe(on_inventory_draft_amount)
            .entry::<Node>()
            .and_modify(|mut node| node.min_width = px(0));
        });
    block
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|kv| {
            spawn_fact(
                kv,
                &ItemFact::new("Total weight", "0", "kg").tip(TooltipSheet::default()),
                (Name::new(INVENTORY_TOTAL_WEIGHT), DraftFigureType::Weight),
            )
            .insert(DraftSheet(DraftFigureType::Weight));
            if let Some(price) = draft.price {
                spawn_fact(
                    kv,
                    &ItemFact::new(price, "0", "cr").tip(TooltipSheet::default()),
                    (Name::new(INVENTORY_DRAFT_PRICE), DraftFigureType::Price),
                )
                .insert(DraftSheet(DraftFigureType::Price));
            }
        });
    gated_verb(
        block,
        INVENTORY_DRAFT_CONFIRM.to_string(),
        ButtonSpec::control(draft.word).primary(),
        VerbGate::Disabled,
    )
    .insert(InventoryDraftConfirm)
    .observe(confirm_inventory_draft)
    .entry::<Node>()
    .and_modify(|mut node| node.width = percent(100));
}

/// The Total weight hover of `quantity` units of `grams_each`.
fn weight_sheet(quantity: u32, grams_each: u64, grams: u64) -> TooltipSheet {
    let each = kg_text(grams_each);
    TooltipSheet {
        title: "Total weight".to_string(),
        rows: vec![
            TooltipRow::new("Quantity", cr_digits(quantity.into())),
            TooltipRow::new("Weight per unit", each.clone()),
        ],
        total: Some(TooltipRow::new(
            format!("{} × {each}", cr_digits(quantity.into())),
            kg_text(grams),
        )),
        ..default()
    }
}

/// The Total cost or income hover: the quantity, the unit price as the
/// Price fact reads it, and the formula the trade pays by. A scarcity
/// market prices each further unit at the stock the units before it leave,
/// so its total is no product of one unit price.
fn price_sheet(
    title: &str,
    quantity: u32,
    (unit_cr, scarce): (u32, bool),
    total_cr: u64,
    unit: Option<TooltipRow>,
) -> TooltipSheet {
    let count = cr_digits(quantity.into());
    let price = format!("{} cr", cr_digits(unit_cr.into()));
    let per = "Price per unit";
    let formula = if scarce && quantity > 1 {
        format!("{count} units at their stock prices")
    } else {
        format!("{count} × {price}")
    };
    let unit = unit.map_or_else(
        || TooltipRow::new(per, &price),
        |row| TooltipRow {
            label: per.to_string(),
            ..row
        },
    );
    TooltipSheet {
        title: title.to_string(),
        rows: vec![TooltipRow::new("Quantity", count), unit],
        total: Some(TooltipRow::new(
            formula,
            format!("{} cr", cr_digits(total_cr)),
        )),
        ..default()
    }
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
    mut q_unit: Query<(&mut TextSpan, &mut ThemedText), Without<DraftFigureType>>,
    mut q_sheet: Query<(&DraftSheet, &mut TooltipSheet)>,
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
    let design = ships.items().design(&draft.item);
    let grams = design.stack_mass_g(draft.quantity);
    for (DraftSheet(figure), mut sheet) in &mut q_sheet {
        let wanted = match figure {
            DraftFigureType::Weight => {
                weight_sheet(draft.quantity, u64::from(design.mass_g), grams)
            }
            DraftFigureType::Price => {
                match (check.unit_price, check.price_cr, draft.action.trade()) {
                    (Some(unit_price), Some(total_cr), Some(trade)) => price_sheet(
                        match trade {
                            ItemTradeType::Sell => "Total income",
                            ItemTradeType::Buy => "Total cost",
                        },
                        draft.quantity,
                        unit_price,
                        total_cr,
                        unit_price_row("", design, &ships.item_price(pair, &draft.item, trade)),
                    ),
                    _ => TooltipSheet::default(),
                }
            }
        };
        sheet.set_if_neq(wanted);
    }
    for (figure, mut text, children, mut themed) in &mut q_figure {
        let (value, unit, danger) = draft_figure(*figure, &check, grams);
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
        // Credits read as one figure in the value ink; a weight's unit
        // stays dim.
        let unit_tone = match figure {
            DraftFigureType::Price => tone,
            DraftFigureType::Weight => UiColorType::TextSecondary,
        };
        for child in children {
            if let Ok((mut span, mut span_tone)) = q_unit.get_mut(*child) {
                let wanted = format!(" {unit}");
                if span.0 != wanted {
                    span.0 = wanted;
                }
                if span_tone.color != unit_tone {
                    span_tone.color = unit_tone;
                }
            }
        }
    }
    let gate = draft_gate(&check);
    for mut verb in &mut q_confirm {
        verb.set_if_neq(gate.clone());
    }
}

/// The figure, its unit and whether it reads red, of one figure of a draft
/// that moves `grams` under `check`. The move head names no balance, so a
/// refusal by room or by credits shows its limit after the figure it tones.
pub(crate) fn draft_figure(
    figure: DraftFigureType,
    check: &DraftCheck,
    grams: u64,
) -> (String, String, bool) {
    match figure {
        DraftFigureType::Weight => {
            let (value, unit) = mass_text(grams);
            match check.block {
                Some(DraftBlockType::Room { free_g }) => {
                    let (room, room_unit) = mass_text(u64::from(free_g));
                    (value, format!("{unit}, room {room} {room_unit}"), true)
                }
                _ => (value, unit.to_string(), false),
            }
        }
        DraftFigureType::Price => {
            let value = check.price_cr.map_or_else(|| "-".to_string(), cr_digits);
            match check.block {
                Some(DraftBlockType::Credits { credits }) => (
                    value,
                    format!("cr, balance {}", cr_digits(u64::from(credits))),
                    true,
                ),
                Some(DraftBlockType::Price | DraftBlockType::ZeroCredits) => {
                    (value, "cr".to_string(), true)
                }
                _ => (value, "cr".to_string(), false),
            }
        }
    }
}

/// The draft verb's gate: ready while nothing blocks the move.
pub(crate) fn draft_gate(check: &DraftCheck) -> VerbGate {
    if check.block.is_none() {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    }
}

/// Pick the clicked row. A double click also moves one of its item by the
/// verb the pick offers, and a Shift+click the most
/// ([`InventoryShips::most_quantity`]), each only while the detail's verb
/// would pass the same check; the command applies as the verb's does. No
/// verb (a station read away), or Jettison, moves nothing on a click.
#[expect(
    clippy::too_many_arguments,
    reason = "one observer: the row, the clock, the keys, the pane and the command it writes"
)]
fn on_inventory_row(
    activate: On<Activate>,
    q_row: Query<&InventoryRow>,
    ships: InventoryShips,
    mut runtime: ResMut<InventoryRuntime>,
    (time, keys): (Res<Time<Real>>, Res<ButtonInput<KeyCode>>),
    mut actions: MessageWriter<InventoryActionCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(row) = q_row.get(activate.entity) else {
        return;
    };
    let most = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    // A Shift+click is no half of a double click.
    let double = if most {
        runtime.click = DoubleClick::default();
        false
    } else {
        runtime
            .click
            .press((row.side.clone(), row.item.clone()), time.elapsed_secs())
    };
    if pick_row(&mut runtime, &ships, row) {
        play_menu_select(&mut commands, bank.as_deref());
    }
    if !(most || double) {
        return;
    }
    let Some(pair) = ships.pair() else {
        return;
    };
    let Some(draft) = runtime
        .draft
        .clone()
        .filter(|draft| draft.item == row.item && draft.action != InventoryActionType::Jettison)
    else {
        return;
    };
    let quantity = if most {
        ships.most_quantity(pair, &draft)
    } else {
        1
    };
    let quick = InventoryDraft { quantity, ..draft };
    if ships.check_draft(pair, &quick).block.is_none() {
        actions.write(InventoryActionCommand {
            action: quick.action,
            item: quick.item,
            quantity: quick.quantity,
        });
    }
}

/// Pick `row`, show its detail, and open the draft it offers toward the
/// shown source; returns whether the pick or the shown part changed. The
/// same pick keeps its draft.
fn pick_row(runtime: &mut InventoryRuntime, ships: &InventoryShips, row: &InventoryRow) -> bool {
    let picked = InventoryPickType::Item(row.side.clone(), row.item.clone());
    if runtime.selected.as_ref() == Some(&picked) {
        let hidden = !runtime.detail_shown;
        runtime.detail_shown = true;
        return hidden && runtime.layout == InventoryLayoutType::OneColumn;
    }
    runtime.pick(picked);
    if let Some(pair) = ships.pair() {
        let terms = ships.partner_terms(pair);
        let has_intake = ships.intake(pair.own).is_some();
        settle_draft(runtime, ships, pair, terms.as_ref(), has_intake);
    }
    true
}

/// The pane's keys while it owns the interface: `viewer_next` and `viewer_prev` step the pick through the shown rows,
/// Your ship's first, as a click would. The plugin runs it in
/// `InputMode::Normal` only, so the amount field types the key instead.
pub(crate) fn inventory_keys(
    input: NovaOsAppInput,
    ships: InventoryShips,
    mut runtime: ResMut<InventoryRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if !input.app_is_active(InterfacePaneType::Inventory) {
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
    let current = runtime.picked_item().and_then(|(side, item)| {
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

/// Scroll the item detail and the Craft panel back to their top when the pick
/// changes. Both stay spawned while their content changes, so they would keep
/// the offset the last pick was read at.
pub(crate) fn show_new_pick_from_top(
    runtime: Res<InventoryRuntime>,
    mut shown: Local<Option<InventoryPickType>>,
    mut q_detail: Query<&mut ScrollPosition, Or<(With<InventoryItemDetail>, With<CraftCard>)>>,
) {
    if *shown == runtime.selected {
        return;
    }
    shown.clone_from(&runtime.selected);
    for mut scroll in &mut q_detail {
        scroll.0 = Vec2::ZERO;
    }
}

/// The Inventory pane as last built, for the player view, with `craft` for
/// whether the run shows Craft; `None` before the pane has built its lists.
pub(crate) fn observe_inventory(world: &mut World, craft: bool) -> Option<InventoryPaneView> {
    let use_gate = world.run_system_once(read_use_gate).ok()?;
    world
        .run_system_once_with(read_inventory, (craft, use_gate))
        .ok()
        .flatten()
}

/// The pane's last-built view with the draft's live figures, read as
/// [`sync_inventory_draft`] writes them.
fn read_inventory(
    In((craft, use_gate)): In<(bool, VerbGate)>,
    ships: InventoryShips,
    runtime: Res<InventoryRuntime>,
    craft_runtime: Option<Res<CraftRuntime>>,
) -> Option<InventoryPaneView> {
    let view = &runtime.view;
    let head = view.head.as_ref()?;
    let own = view.own.as_ref()?;
    let lists = run_lists(craft);
    let draft = ships
        .pair()
        .zip(runtime.draft.as_ref())
        .map(|(pair, draft)| {
            let check = ships.check_draft(pair, draft);
            let grams = ships
                .items()
                .design(&draft.item)
                .stack_mass_g(draft.quantity);
            (draft.quantity, check, grams)
        });
    let (craft_list, recipe) = match craft_runtime.as_deref().filter(|_| craft) {
        Some(craft_runtime) => {
            craft_runtime.observe(list_on_screen(&runtime, &lists, InventoryListType::Craft))
        }
        None => (None, None),
    };
    let target = view.partner.as_ref()?.as_ref();
    let loot = target
        .and_then(|section| section.loot.as_ref().zip(section.credits))
        .map(|((take_credits, take_all), _)| {
            [
                VerbView::gated(
                    TAKE_CREDITS_LABEL,
                    INVENTORY_TAKE_CREDITS.to_string(),
                    take_credits,
                    String::new(),
                ),
                VerbView::gated(
                    "Take all",
                    INVENTORY_TAKE_ALL.to_string(),
                    take_all,
                    String::new(),
                ),
            ]
            .into_iter()
            .flatten()
            .collect()
        })
        .unwrap_or_default();
    let recipe_picked = craft && runtime.picked_recipe().is_some();
    let detail = InventoryDetailView {
        shown: detail_on_screen(&runtime),
        hold: match &view.detail {
            Some(DetailView::Hold(hold)) if !recipe_picked => Some(hold.observe()),
            _ => None,
        },
        item: match &view.detail {
            Some(DetailView::Item(item)) if !recipe_picked => Some(item.observe(draft, use_gate)),
            _ => None,
        },
        recipe: recipe.filter(|_| recipe_picked),
    };
    Some(InventoryPaneView {
        filter: std::iter::once((None, "All"))
            .chain(
                FILTER_ORDER
                    .iter()
                    .map(|category| (Some(*category), category_label(*category))),
            )
            .map(|(category, label)| OptionView {
                label: label.to_string(),
                button: format!("{INVENTORY_FILTER_PREFIX}{label}"),
                selected: category == head.filter,
            })
            .collect(),
        layout: runtime.layout.word(),
        switch: switch_options(&runtime),
        ship: own.observe(list_on_screen(&runtime, &lists, InventoryListType::Ship)),
        target: target.map(|section| {
            section.observe(list_on_screen(&runtime, &lists, InventoryListType::Target))
        }),
        loot,
        craft: craft_list,
        detail,
    })
}

/// The hover facts of `card`, as the card prints them.
pub(crate) fn card_facts(card: &TooltipCard) -> Vec<FactView> {
    card.item
        .facts
        .iter()
        .map(|fact| FactView {
            label: fact.label.clone(),
            value: fact.value.clone(),
            unit: fact.unit.clone(),
            note: fact.note.text(),
        })
        .collect()
}

impl SectionView {
    /// The list as built, with `shown` for whether it is on screen.
    fn observe(&self, shown: bool) -> ItemListView {
        ItemListView {
            title: self.title.clone(),
            shown,
            load: self
                .meter
                .as_ref()
                .map(|(_, value, unit)| format!("{value} {unit}")),
            balance: self
                .credits
                .map(|credits| format!("{} cr", cr_digits(u64::from(credits)))),
            refused: self.refused,
            source: (!self.sources.is_empty()).then(|| SelectView {
                select: INVENTORY_TARGET.to_string(),
                options: self
                    .sources
                    .iter()
                    .enumerate()
                    .map(|(at, (_, label))| OptionView {
                        label: label.clone(),
                        button: select_option_name(label),
                        selected: at == self.source_at,
                    })
                    .collect(),
            }),
            rows: self
                .rows
                .iter()
                .map(|row| ItemRowView {
                    row: row_name(&row.side, &row.item),
                    item: row.name.clone(),
                    category: category_label(row.category),
                    count: format!("x{}", cr_digits(row.count.into())),
                    picked: self.picked.as_ref() == Some(&row.item),
                    facts: card_facts(&row.card),
                })
                .collect(),
        }
    }
}

impl HoldView {
    /// The hold summary as built.
    fn observe(&self) -> HoldSummaryView {
        HoldSummaryView {
            name: self.name.clone(),
            class: self.class.clone(),
            categories: self
                .categories
                .iter()
                .map(|row| {
                    let (grams, unit) = mass_text(row.grams);
                    HoldCategoryView {
                        category: category_label(row.category),
                        items: cr_digits(row.items as u64),
                        weight: format!("{grams} {unit}"),
                        value: format!("{} cr", cr_digits(row.value_cr)),
                    }
                })
                .collect(),
        }
    }
}

impl ItemDetailView {
    /// The picked item's detail as built, with the open draft's amount, check
    /// and moved grams and the Use gate, as [`sync_inventory_draft`] and
    /// `update_inventory_use_button` write them in place.
    fn observe(&self, draft: Option<(u32, DraftCheck, u64)>, use_gate: VerbGate) -> PickedItemView {
        let head = &self.presentation.item;
        let action =
            self.draft
                .as_ref()
                .zip(draft)
                .and_then(|(shape, (quantity, check, grams))| {
                    let figure = |label, figure| {
                        let (value, unit, danger) = draft_figure(figure, &check, grams);
                        DraftFigureView {
                            label,
                            value,
                            unit,
                            danger,
                        }
                    };
                    let amount = draft_amount(quantity, check.have);
                    Some(DraftView {
                        verb: VerbView::gated(
                            shape.word,
                            INVENTORY_DRAFT_CONFIRM.to_string(),
                            &draft_gate(&check),
                            String::new(),
                        )?,
                        quantity: amount.value,
                        stock: amount.max,
                        stock_short: check.block == Some(DraftBlockType::Stock),
                        field: format!("{DRAFT}Field"),
                        max: format!("{DRAFT}Max"),
                        weight: figure("Total weight", DraftFigureType::Weight),
                        price: shape
                            .price
                            .map(|label| figure(label, DraftFigureType::Price)),
                    })
                });
        PickedItemView {
            item: head.name.clone(),
            category: head.category.clone(),
            place: head.place.clone(),
            about: head.about.clone(),
            facts: card_facts(&self.presentation),
            action,
            use_item: self
                .usable
                .then(|| {
                    VerbView::gated(
                        "Use",
                        INVENTORY_USE_BUTTON.to_string(),
                        &use_gate,
                        String::new(),
                    )
                })
                .flatten(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_pick_scrolls_the_detail_and_the_craft_panel_to_their_top() {
        let mut app = App::new();
        app.init_resource::<InventoryRuntime>()
            .add_systems(Update, show_new_pick_from_top);
        let world = app.world_mut();
        let read_down = || ScrollPosition(Vec2::new(0.0, 80.0));
        let detail = world.spawn((InventoryItemDetail, read_down())).id();
        let craft = world.spawn((CraftCard, read_down())).id();
        let list = world.spawn((ItemsScroll, read_down())).id();
        let item =
            |id: &str| InventoryPickType::Item(InventorySideType::Own, ItemDesignId::from(id));
        let recipe = |id: &str| InventoryPickType::Recipe(RecipeDesignId::from(id));

        let picks = [
            Some(item("ore")),
            Some(item("plate")),
            Some(recipe("frame")),
            Some(recipe("hull")),
            None,
        ];
        for pick in picks {
            for panel in [detail, craft] {
                *app.world_mut().get_mut(panel).unwrap() = read_down();
            }
            app.world_mut().resource_mut::<InventoryRuntime>().selected = pick.clone();
            app.update();
            let offset = |app: &App, node| app.world().get::<ScrollPosition>(node).unwrap().y;
            assert_eq!(
                [detail, craft].map(|panel| offset(&app, panel)),
                [0.0; 2],
                "{pick:?} opens at the top"
            );

            for panel in [detail, craft] {
                *app.world_mut().get_mut(panel).unwrap() = read_down();
            }
            app.world_mut()
                .resource_mut::<InventoryRuntime>()
                .set_changed();
            app.update();
            assert_eq!(
                [detail, craft, list].map(|panel| offset(&app, panel)),
                [80.0; 3],
                "{pick:?} stays where the player scrolled, and so does the list"
            );
        }
    }
}
