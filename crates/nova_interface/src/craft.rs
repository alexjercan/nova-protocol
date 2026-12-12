//! The Inventory pane's Craft list, Craft panel and craft queue: the
//! recipes that run where the player ship is, the card of the picked
//! recipe, and the queue's In progress panel.
//!
//! The Craft list stands beside the item lists of the Inventory pane
//! (`crate::inventory`), which owns the one category filter and the one
//! pick ([`InventoryRuntime`]):
//!
//! - The list holds only the recipes that run where the ship is
//!   ([`runs_here`]): every recipe the player may run on board, docked or
//!   not, and any other only while the ship is docked at a living station
//!   that crafts the recipe: one of its tier or above, or one whose research
//!   opens it. A row is dense: the output's icon and name, then `xN`, the output units
//!   of [`craft_most`] batches, dim at `x0`. Its hover is the output's card
//!   ([`item_card`]) and the same authored operation as the panel. A filter
//!   matches the output's category. Rows sort by name. No row is picked at first. A
//!   click picks a row, a double click queues one batch and a Shift+click
//!   queues the most.
//! - In progress, at the foot of the side column, at most half its height
//!   and only while the queue holds a step: the craft queue in run order,
//!   any number of steps, a step that feeds another indented under the
//!   steps before it. The front step shows its bar; a step behind it is
//!   Waiting, and a station step away from a living station whose research
//!   opens it shows Dock. A step the player asked for carries Cancel, disabled
//!   while what it holds would not fit the hold. The head shows Done in. A
//!   long queue scrolls under its head. The Inventory pane mounts it once,
//!   and the Hull catalogue and Sections view show the same panel
//!   ([`spawn_job_panel`]); the Sections view adds the ship's repair jobs.
//! - The Craft panel over it, in place of the item detail: the output's
//!   head box, as the item detail draws it
//!   ([`spawn_item_head`]: icon, name, the crafting ship, category tag,
//!   Weight each, Ref price and the description); then the Recipe box: the
//!   recipe as authored, with one batch's inputs, time and output. Craft
//!   sits over the amount row. Total time and Total cost describe the live
//!   plan, or read `-` when it cannot run. Below them, the plan scrolls:
//!   buys from the market and steps in run order, or the real blocker.
//!   Buys and shortages are for the whole plan, not for individual steps.
//!   At `0 / 0` the blocker describes one batch; Max and Craft stay disabled.
//!   Craft and both list gestures act only on counts [`craft_fits`] passes.
//!
//! The view writes no result line: the queue, the rows and the hold show a
//! craft and a refusal. Craft and a refused craft play the outcome cue.
//!
//! Craft writes a [`CraftStartCommand`]; [`apply_craft_start_commands`]
//! plans the batches once by [`plan_craft`], refuses with nothing moved when
//! that plan's outputs do not fit the hold with the live queue, takes every
//! input of that plan from the stocks and the market, pays the fees and the
//! buys to the docked station and pushes the chain onto the
//! [`ShipCraftQueue`]. The queue runs in `nova_ship` on
//! the game clock, which the interface holds, so a step moves only while
//! the player flies. The ship's own stock is the hold less what running
//! repair jobs hold back.
//!
//! Touch this module when changing what the Craft list and panel show or
//! how Craft queues a craft.

use std::collections::{BTreeMap, BTreeSet};

use bevy::{
    ecs::change_detection::Tick, input::mouse::MouseWheel, picking::hover::Hovered, prelude::*,
    ui_widgets::Activate,
};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::drive_wheel_scroll,
    theme::UiColorType,
    widget::{DoubleClick, TextFieldFocused, ThemedRadius},
};

use crate::{
    icons::InterfaceIcons,
    inventory::{
        clear_pick_under_rows, duration_text, item_card, item_head, list_column, ref_price_fact,
        spawn_column_head, spawn_dense_cell, InventoryListColumn, InventoryListType,
        InventoryPickType, InventoryRuntime, InventoryShips,
    },
    pane::{gated_verb, play_outcome_cue, ActionOutcomeType},
};

/// Glob-import surface: `use nova_interface::craft::prelude::*`.
pub mod prelude {
    pub use super::{
        craft_cancel_name, craft_row_name, craft_step_name, CraftAskType, CraftRuntime,
        CraftStartCommand, CRAFT_BATCHES, CRAFT_BUTTON, CRAFT_CHAIN, CRAFT_COST, CRAFT_DONE_IN,
        CRAFT_MAX, CRAFT_PLAN, CRAFT_RAW, CRAFT_RECIPE, CRAFT_RECIPES, CRAFT_SLIDER,
    };
}

/// The name of the Recipes table.
pub const CRAFT_RECIPES: &str = "CraftRecipes";
/// The name of the Hull Raw table.
pub const CRAFT_RAW: &str = "CraftRaw";
/// The name of the Craft panel's scrolling plan.
pub const CRAFT_PLAN: &str = "CraftPlan";
/// The name of the Craft panel's step chain.
pub const CRAFT_CHAIN: &str = "CraftChain";
/// The name of the Craft panel's Recipe box: the recipe as authored.
pub const CRAFT_RECIPE: &str = "CraftRecipe";
/// The name of the Craft panel's Cost figure.
pub const CRAFT_COST: &str = "CraftCost";
/// The name of the In progress head's Done in figure.
pub const CRAFT_DONE_IN: &str = "CraftDoneIn";
/// The name of the Craft panel's Craft verb.
pub const CRAFT_BUTTON: &str = "CraftStart";
/// The name of the batch amount row's field.
pub const CRAFT_BATCHES: &str = "CraftField";
/// The name of the batch amount row's slider.
pub const CRAFT_SLIDER: &str = "CraftSlider";
/// The name of the batch amount row's Max verb.
pub const CRAFT_MAX: &str = "CraftMax";
/// The name prefix of the batch amount row's parts.
const CRAFT_AMOUNT: &str = "Craft";

/// The name of the Recipes row of `recipe`.
pub fn craft_row_name(recipe: &RecipeDesignId) -> String {
    format!("CraftRow-{recipe}")
}

/// The name of the In progress row of queue step `id`.
pub fn craft_step_name(id: u32) -> String {
    format!("CraftStep-{id}")
}

/// The name of the Cancel verb of queue step `id`.
pub fn craft_cancel_name(id: u32) -> String {
    format!("CraftCancel-{id}")
}

/// The Craft list: one column, sorted by what a row makes. The recipe, its
/// tier and its cost are in each row's hover.
const RECIPE_COLUMNS: &[TableColumn] =
    &[TableColumn::new("Craft", ColumnWidthType::Share(1.0)).sortable()];

/// The In progress verb column: the row-size Cancel (its 6-glyph label at
/// 6 px a glyph, `PAD_X` sides and a border each side, 54 px) inside the
/// cell's `PAD_X` sides. A narrower column clips the verb's left edge, as an
/// end-held cell lays what overflows out past its start.
const CANCEL_COLUMN_PX: f32 = 72.0;

/// An In progress row: output, Count (batches done of all), run state,
/// Cancel. The rows stand under no head, so no column has a word. The Hull
/// Sections view's job rows use the same columns.
pub(crate) const JOB_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(58.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(80.0)),
    TableColumn::new("", ColumnWidthType::Px(CANCEL_COLUMN_PX)).end(),
];

/// A Raw count column: its head word and its width in logical px.
const fn raw_column(label: &'static str, px: f32) -> TableColumn {
    TableColumn::new(label, ColumnWidthType::Px(px)).end()
}

/// The width of a Raw count column with a head of up to five glyphs. Each
/// count column takes its head's width, so the Item column keeps room for a
/// name such as `Iron plate` in the side column with every count shown.
const RAW_SHORT_PX: f32 = 40.0;

/// The width of a Raw count column with a seven-glyph head.
const RAW_LONG_PX: f32 = 48.0;

/// The width of the Buy column while a Credits Buy part of six or seven
/// glyphs, such as `24,800`, stands in it.
const RAW_BUY_WIDE_PX: f32 = 52.0;

/// The Buy column, and the Buy column at [`RAW_BUY_WIDE_PX`].
const RAW_BUY: TableColumn = raw_column("Buy", RAW_SHORT_PX);
const RAW_BUY_WIDE: TableColumn = raw_column("Buy", RAW_BUY_WIDE_PX);

/// The advance of one glyph of a Raw figure: the monospace face at body
/// size.
const RAW_GLYPH_PX: f32 = 6.0;

/// What a count cell shows while its count is wider than its column and
/// stands in full on the row's labeled line instead: a mark that is no
/// figure, so no cut or rounded number reads as the count.
const RAW_SPILLED: &str = "*";

/// The most glyphs of a figure a fixed Raw `column` shows whole: its width
/// less the cell's [`metrics::PAD_X`] at its end, at [`RAW_GLYPH_PX`] a
/// glyph. A figure held at the column's end runs into the start padding,
/// which the cell's clip still holds. A longer count stands on a line of
/// the row's own instead; a longer Credits Buy part widens Buy to
/// [`RAW_BUY_WIDE_PX`], or past that both Credits parts stand after the
/// label, as they do for a Missing part wider than Missing.
fn raw_glyphs(column: TableColumn) -> usize {
    let ColumnWidthType::Px(width) = column.width else {
        unreachable!("a Raw figure column has a fixed width");
    };
    ((width - metrics::PAD_X) / RAW_GLYPH_PX) as usize
}

/// The Raw table's columns, indexed by [`RawColumnsType::index`]: Ships
/// while own ships are docked here; Buy while the docked partner trades, at
/// [`RAW_BUY_WIDE_PX`] while the Credits Buy part needs it.
const RAW_COLUMNS: [&[TableColumn]; 6] = {
    const ITEM: TableColumn = TableColumn::new("Item", ColumnWidthType::Share(1.0));
    const NEED: TableColumn = raw_column("Need", RAW_SHORT_PX);
    const STORAGE: TableColumn = raw_column("Storage", RAW_LONG_PX);
    const SHIPS: TableColumn = raw_column("Ships", RAW_SHORT_PX);
    const CRAFT: TableColumn = raw_column("Craft", RAW_SHORT_PX);
    const MISSING: TableColumn = raw_column("Missing", RAW_LONG_PX);
    [
        &[ITEM, NEED, STORAGE, CRAFT, MISSING],
        &[ITEM, NEED, STORAGE, SHIPS, CRAFT, MISSING],
        &[ITEM, NEED, STORAGE, CRAFT, RAW_BUY, MISSING],
        &[ITEM, NEED, STORAGE, SHIPS, CRAFT, RAW_BUY, MISSING],
        &[ITEM, NEED, STORAGE, CRAFT, RAW_BUY_WIDE, MISSING],
        &[ITEM, NEED, STORAGE, SHIPS, CRAFT, RAW_BUY_WIDE, MISSING],
    ]
};

/// The Craft list's and panel's state.
#[derive(Resource, Debug)]
pub struct CraftRuntime {
    /// The cue the last Craft or Cancel owes: Done for a chain queued or
    /// cancelled, Refused for a craft whose outputs do not fit or one [`plan_craft`]
    /// refused. Taken by
    /// [`play_craft_cue`] once the sound bank lands.
    cue: Option<ActionOutcomeType>,
    /// The batch count the amount row shows, from 1 to `max_batches`; 0
    /// while `max_batches` is.
    pub(crate) batches: u32,
    /// The recipe rows run from Z to A.
    pub(crate) descending: bool,
    /// The recipe row the last click landed on, for a double click.
    click: DoubleClick<RecipeDesignId>,
    /// The amount row's top: the [`craft_most`] of the picked recipe; 0 when
    /// it covers none or no recipe is picked. Written each frame the view
    /// draws.
    max_batches: u32,
    /// Whether `batches` of the picked recipe pass [`craft_fits`]: Craft's
    /// gate. Written each frame the view draws.
    ready: bool,
    /// The [`craft_most`] and [`craft_fits`] the view last read.
    most: CraftMostCache,
    /// The parts last built.
    view: CraftView,
}

impl Default for CraftRuntime {
    fn default() -> Self {
        Self {
            cue: None,
            batches: 1,
            descending: false,
            click: DoubleClick::default(),
            max_batches: 0,
            ready: false,
            most: CraftMostCache::default(),
            view: CraftView::default(),
        }
    }
}

/// Everything [`craft_most`] and [`craft_fits`] read: the catalogs by
/// their last change, the stocks and balances, the hold's load and
/// capacity, and what the queue owes the hold. Two equal keys give the
/// same counts.
#[derive(Debug, PartialEq)]
struct CraftMostKey {
    recipes_changed: Tick,
    items_changed: Tick,
    stocks: CraftStocks,
    load_g: (u64, u64),
    pending_g: u64,
}

/// The view caches [`craft_most`] for each listed recipe and [`craft_fits`]
/// for the selected count until the inputs in [`CraftMostKey`] change.
#[derive(Debug, Default)]
struct CraftMostCache {
    key: Option<CraftMostKey>,
    most: BTreeMap<RecipeDesignId, u32>,
    fits: Option<(RecipeDesignId, u32, bool)>,
    availability: BTreeMap<RecipeDesignId, (u32, Vec<RecipeTallyType>)>,
}

impl CraftMostCache {
    /// Keep the counts read under `key`, else drop them for it.
    fn observe(&mut self, key: CraftMostKey) {
        if self.key.as_ref() != Some(&key) {
            *self = Self {
                key: Some(key),
                ..default()
            };
        }
    }

    /// The [`craft_most`] of `recipe` under the observed key.
    fn most(
        &mut self,
        recipes: &GameRecipes,
        recipe: &RecipeDesign,
        items: &GameItems,
        site: &CraftSite,
        pending_g: u64,
    ) -> u32 {
        if let Some(most) = self.most.get(&recipe.id) {
            return *most;
        }
        let most = craft_most(recipes, recipe, items, site, pending_g);
        self.most.insert(recipe.id.clone(), most);
        most
    }

    fn availability(
        &mut self,
        recipes: &GameRecipes,
        recipe: &RecipeDesign,
        items: &GameItems,
        site: &CraftSite,
        (batches, pending_g): (u32, u64),
    ) -> &[RecipeTallyType] {
        let at = self.availability.entry(recipe.id.clone()).or_default();
        if at.0 != batches {
            *at = (
                batches,
                ingredient_availability(recipes, recipe, items, site, batches, pending_g),
            );
        }
        &at.1
    }

    /// The [`craft_fits`] of `batches` of `recipe` under the observed key.
    fn fits(
        &mut self,
        recipes: &GameRecipes,
        recipe: &RecipeDesign,
        items: &GameItems,
        site: &CraftSite,
        pending_g: u64,
        batches: u32,
    ) -> bool {
        if let Some((id, at, fits)) = &self.fits {
            if *id == recipe.id && *at == batches {
                return *fits;
            }
        }
        let fits = craft_fits(recipes, recipe, items, site, pending_g, batches);
        self.fits = Some((recipe.id.clone(), batches, fits));
        fits
    }
}

impl CraftRuntime {
    /// The batch count the amount row shows: 0 when the ship can make none.
    pub fn batches(&self) -> u32 {
        self.batches
    }
}

/// Start a craft on the player ship, written by the Craft panel's Craft or
/// the Hull catalogue's Craft and applied by [`apply_craft_start_commands`].
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct CraftStartCommand {
    /// What to craft.
    pub ask: CraftAskType,
}

/// What a [`CraftStartCommand`] asks the craft queue for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CraftAskType {
    /// `batches` batches of `recipe`: the Craft panel's Craft.
    Recipe {
        /// The recipe.
        recipe: RecipeDesignId,
        /// Batches to run.
        batches: u32,
    },
    /// The recipe items of the section `prototype` that Place cannot source
    /// now and the queue does not already make: the Hull catalogue's Craft.
    /// Never the section itself.
    SectionParts {
        /// A section prototype id the player may fit at the Refit site.
        prototype: String,
    },
}

/// One own stock a craft takes from: the Raw table's Storage column sums
/// every one but [`CraftSourceType::Fleet`], its Ships column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CraftSourceType {
    /// The player ship's hold, less what running repair jobs hold back.
    Ship,
    /// The docked station's Storage.
    Storage,
    /// The hold of the docked station, which the player owns.
    Station,
    /// The hold of an own ship docked at the same station, or the docked
    /// own ship itself.
    Fleet(Entity),
}

/// The optional columns the Raw table draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawColumnsType {
    /// Own ships docked here are a source.
    ships: bool,
    /// The Buy column: a craft plan can buy while the docked partner trades;
    /// [`place_raw`] always draws it.
    buy: bool,
}

impl RawColumnsType {
    /// The columns `site` needs.
    fn of(site: &CraftSite) -> Self {
        Self {
            ships: site
                .sources
                .iter()
                .any(|source| matches!(source, CraftSourceType::Fleet(_))),
            buy: site.trades,
        }
    }

    /// The index of these columns in [`RAW_COLUMNS`], the Buy column at
    /// [`RAW_BUY_WIDE_PX`] when `wide_buy`.
    fn index(self, wide_buy: bool) -> usize {
        usize::from(self.ships)
            | usize::from(self.buy && !wide_buy) << 1
            | usize::from(self.buy && wide_buy) << 2
    }
}

/// What the view's checks read off the player ship and where it is docked.
pub(crate) struct CraftSite {
    /// The player ship.
    pub(crate) ship: Entity,
    /// The docked partner: the station or ship whose market sells and whose
    /// balance takes the fees and the buys.
    partner: Option<Entity>,
    /// Each own stock, in [`CraftStocks::stocks`] order.
    sources: Vec<CraftSourceType>,
    /// What a craft reads.
    stocks: CraftStocks,
    /// The hold's load and capacity, in grams.
    load_g: (u64, u64),
    /// The hold's free room, which a Cancel's refund must fit.
    free_g: u32,
    /// The docked partner trades: the plan can buy from its market.
    trades: bool,
}

impl CraftSite {
    /// The player owns the docked station, which takes no fee
    /// ([`CraftStationAt::owned`](nova_gameplay::prelude::CraftStationAt::owned)).
    fn owned(&self) -> bool {
        self.stocks.station.as_ref().is_some_and(|at| at.owned)
    }

    /// The mode a step of `recipe` runs in here ([`RecipeDesign::mode_at`]);
    /// `None` when it runs nowhere here.
    fn mode(&self, recipe: &RecipeDesign) -> Option<CraftModeType> {
        recipe.mode_at(&self.stocks.ship, self.stocks.station.as_ref())
    }
}

/// One Craft row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RecipeRow {
    recipe: RecipeDesignId,
    /// The output's name.
    name: String,
    category: ItemCategoryType,
    /// The output units of [`craft_most`] batches: the row's `xN`, dim at 0.
    units: u32,
    /// The hover: the output's card over one batch of the recipe.
    card: TooltipCard,
}

/// The Recipes table as drawn.
#[derive(Clone, Debug, PartialEq)]
struct TableView {
    rows: Vec<RecipeRow>,
    picked: Option<RecipeDesignId>,
    sort: TableSort,
}

/// What a queue step does now, as its Run cell shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepStateType {
    /// The front step, running: its bar, written in place.
    Run,
    /// A step behind the front.
    Waiting,
    /// A station step away from a living station that crafts its recipe.
    Dock,
}

/// One In progress row as drawn; the front bar and Done in are written in
/// place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StepView {
    id: u32,
    name: String,
    category: ItemCategoryType,
    /// Steps above it that it feeds, at any depth; the Hull Sections view
    /// adds one under the job a step's group serves.
    pub(crate) depth: usize,
    done: u32,
    queued: u32,
    state: StepStateType,
    /// `Some` on a step the player asked for: its Cancel's gate.
    cancel: Option<VerbGate>,
}

/// The In progress block as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct QueueView {
    ship: Entity,
    /// One row per queued step; the Hull catalogue hides its In progress
    /// while this is empty, as the Inventory pane does.
    pub(crate) steps: Vec<StepView>,
}

/// One step chain row as drawn: what a step uses and makes for the
/// batches, and the game seconds it runs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChainStepView {
    /// Each input: name, category, units.
    ins: Vec<(String, ItemCategoryType, u32)>,
    /// The output: name, category, units.
    out: (String, ItemCategoryType, u32),
    secs: u32,
}

/// One Raw row as drawn: where the units of one item come from. Each count
/// is what the plan takes, not what a stock holds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawRow {
    name: String,
    category: ItemCategoryType,
    /// Units from the hull, the station's Storage and an owned station's
    /// hold.
    storage: u32,
    /// Units from own ships docked here.
    ships: u32,
    made: u32,
    bought: u32,
    /// Units nothing covers, in the danger tone.
    short: u32,
}

impl RawRow {
    /// Every unit the row takes, from wherever it comes.
    fn need(&self) -> u32 {
        self.storage + self.ships + self.made + self.bought + self.short
    }
}

/// The Raw table as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RawView {
    columns: RawColumnsType,
    /// A craft plan's rows: each item the chain takes in craft order, each
    /// item the craft asks for, then each uncraftable one. [`place_raw`]'s
    /// rows: the recipe parts in id order, with no asked item.
    rows: Vec<RawRow>,
    /// What the action pays in all, as it charges it, for the Credits row: a
    /// craft's Cost (its fees and buys, [`CraftPlan::fee_cr`] and
    /// [`CraftPlan::buy_cr`]), Place's price ([`RecipePayment::price_cr`]).
    /// `None` while a unit is short, so no partial sum reads as a price.
    cost: Option<u64>,
    /// The payer's balance the action checks: the Credits row splits `cost`
    /// into the part it covers, under Buy, and the rest, under Missing.
    balance_cr: u64,
    /// The action can charge credits: Place always, a craft while
    /// [`charges`] holds. The Credits row and the Cost show only then, so a
    /// free ship-mode craft shows neither, docked or not.
    pub(crate) charges: bool,
}

/// The Craft panel as drawn; its amount and gate are written in place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardView {
    /// The output's head, as the item detail draws it.
    head: ItemHeadSpec,
    /// The recipe as authored: what one batch takes and makes, and its time.
    recipe: RecipePlanStep,
    plan: CardPlanType,
}

#[derive(Clone, Debug, PartialEq)]
enum CardPlanType {
    Ready {
        chain: Vec<ChainStepView>,
        buys: Vec<(PlanItem, u64)>,
        secs: f32,
        cost_cr: u64,
    },
    Blocked {
        reason: CraftBlockerType,
        would_buy: Vec<PlanItem>,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum CraftBlockerType {
    Inputs {
        missing: Vec<PlanShortage>,
        requested: PlanItem,
    },
    Credits(u64),
    CreditOverflow,
    CargoRoom,
    BadBatches,
    NotAtCraftStation,
}

#[derive(Clone, Debug, PartialEq)]
struct PlanShortage {
    needed: PlanItem,
    // Strict refusals can report covered units without the stock/market split.
    have: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
struct PlanItem {
    name: String,
    category: ItemCategoryType,
    count: u32,
}

impl PlanItem {
    fn new(items: &GameItems, item: &ItemDesignId, count: u32) -> Self {
        let design = items.design(item);
        Self {
            name: design.name.clone(),
            category: design.category,
            count,
        }
    }

    fn quantity(&self) -> String {
        format!("{} x {}", cr_digits(u64::from(self.count)), self.name)
    }

    fn line(&self, icons: &InterfaceIcons, tally: RecipeTallyType) -> RecipeNeed {
        icons.recipe_need(&self.name, self.category, self.count, tally)
    }
}

/// The parts of the Craft list and panel as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CraftView {
    /// The head the parts were built into.
    body: Option<Entity>,
    table: Option<TableView>,
    queue: Option<Option<QueueView>>,
    card: Option<Option<CardView>>,
}

/// The Craft panel: the picked recipe's card in the detail column, shown
/// by `inventory::fit_inventory_pane` in place of the item detail.
#[derive(Component)]
pub(crate) struct CraftCard;

/// The Craft list's column head.
#[derive(Component)]
pub(crate) struct CraftHead;

/// The Recipes table's scrolling viewport.
#[derive(Component)]
pub(crate) struct RecipesScroll;

/// The rows of an In progress panel of the Inventory pane.
#[derive(Component)]
pub(crate) struct JobRows;

/// The head of an In progress panel of the Inventory pane.
#[derive(Component)]
pub(crate) struct JobHead;

/// The In progress panel at the foot of the Inventory pane's detail column,
/// shown only while the queue holds a step. [`update_craft_view`] fills it.
#[derive(Component)]
pub(crate) struct JobPanel;

/// A part of the queue written in place.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum JobFieldType {
    /// The time the queue has left, in the head.
    Left,
    /// The front step's time-left bar.
    Run,
}

/// The Craft panel's head box, rebuilt.
#[derive(Component)]
pub(crate) struct CardHead;

/// The Craft panel's Recipe box, rebuilt: the picked recipe as authored.
#[derive(Component)]
pub(crate) struct CardRecipe;

/// The Craft panel's scrolling plan or blocker.
#[derive(Component)]
pub(crate) struct CardSteps;

/// The Craft panel's rebuilt figures: Total time and Total cost.
#[derive(Component)]
pub(crate) struct CardFoot;

/// A viewport [`scroll_craft_recipes`] scrolls while the pointer is over it:
/// the Craft list, the live plan, and the In progress rows.
#[derive(Component)]
pub(crate) struct CraftViewport;

/// The Craft panel's amount line, shown while a recipe is picked.
#[derive(Component)]
pub(crate) struct CraftAmountLine;

/// The batch amount row, shown while a recipe is picked.
#[derive(Component)]
pub(crate) struct CraftBatchAmount;

/// The Craft verb.
#[derive(Component)]
pub(crate) struct CraftStartButton;

/// Whether `recipe` runs where the ship is, so the Craft list lists it
/// ([`RecipeDesign::mode_at`]): on board, a recipe no node opens or one the
/// player's research opens; else at the station, while the ship is docked
/// at, or is, a living station that crafts the recipe. A missing
/// input leaves a listed recipe at `0 / 0`.
pub(crate) fn runs_here(recipe: &RecipeDesign, site: &CraftSite) -> bool {
    site.mode(recipe).is_some()
}

/// The recipes the rows show at `site`: those that run there and whose
/// output is in `filter`, those that run on board first, each by id.
fn shown_recipes<'a>(
    recipes: &'a GameRecipes,
    items: &GameItems,
    site: &CraftSite,
    filter: Option<ItemCategoryType>,
) -> Vec<&'a RecipeDesign> {
    let mut shown: Vec<&RecipeDesign> = recipes
        .iter()
        .filter(|recipe| {
            runs_here(recipe, site)
                && filter
                    .is_none_or(|category| items.design(recipe.output_item()).category == category)
        })
        .collect();
    shown.sort_by_key(|recipe| {
        (
            site.mode(recipe) != Some(CraftModeType::Ship),
            recipe.id.clone(),
        )
    });
    shown
}

/// The output's name, with the count one batch makes past one.
fn makes_name(recipe: &RecipeDesign, items: &GameItems) -> String {
    let name = &items.design(recipe.output_item()).name;
    match recipe.output_count() {
        1 => name.clone(),
        count => format!("{name} x{count}"),
    }
}

/// Each input of `recipe` for `batches` batches: name, category, units.
fn inputs_of(
    recipe: &RecipeDesign,
    items: &GameItems,
    batches: u32,
) -> Vec<(String, ItemCategoryType, u32)> {
    recipe
        .inputs
        .iter()
        .map(|(item, count)| {
            let design = items.design(item);
            (
                design.name.clone(),
                design.category,
                count.saturating_mul(batches),
            )
        })
        .collect()
}

/// A hover's block for `recipe`: its tier, and what one batch takes and
/// makes. It asks no plan, so it reads the same at every site.
pub(crate) fn recipe_block(
    recipe: &RecipeDesign,
    items: &GameItems,
    icons: &InterfaceIcons,
) -> TooltipBlock {
    TooltipBlock {
        title: "Recipe".to_string(),
        tag: recipe.tier.tag().to_string(),
        recipe: Some(TooltipRecipeType::Tiles(step_tiles(
            &chain_step(recipe, items, 1),
            icons,
        ))),
        ..default()
    }
}

/// The Craft row of `recipe`, which can run `most` batches now.
fn recipe_row(
    recipe: &RecipeDesign,
    items: &GameItems,
    icons: &InterfaceIcons,
    most: u32,
    availability: &[RecipeTallyType],
) -> RecipeRow {
    let output = items.design(recipe.output_item());
    RecipeRow {
        recipe: recipe.id.clone(),
        name: output.name.clone(),
        category: output.category,
        units: most.saturating_mul(recipe.output_count()),
        card: item_card(
            output,
            icons,
            vec![TooltipBlock {
                title: "Recipe".to_string(),
                recipe: Some(TooltipRecipeType::Authored(authored_recipe(
                    recipe,
                    items,
                    icons,
                    availability,
                ))),
                ..default()
            }],
        ),
    }
}

/// The rows by what they make, in `sort`'s direction: Craft is the one
/// sortable column.
fn sorted_rows(rows: Vec<RecipeRow>, sort: TableSort) -> Vec<RecipeRow> {
    let keys: Vec<String> = rows.iter().map(|row| row.name.clone()).collect();
    let mut taken: Vec<Option<RecipeRow>> = rows.into_iter().map(Some).collect();
    sort.order(&keys)
        .into_iter()
        .filter_map(|index| taken[index].take())
        .collect()
}

fn authored_recipe(
    recipe: &RecipeDesign,
    items: &GameItems,
    icons: &InterfaceIcons,
    availability: &[RecipeTallyType],
) -> RecipePlanStep {
    let mut row = plan_step(&chain_step(recipe, items, 1), icons);
    for (need, tally) in row.needs.iter_mut().zip(availability) {
        need.tally = *tally;
    }
    row
}

/// The selected batch count colours the authored inputs without scaling the
/// recipe row. Use the planner's ask-local sources, not merged chain counts.
fn ingredient_availability(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    items: &GameItems,
    site: &CraftSite,
    batches: u32,
    pending_g: u64,
) -> Vec<RecipeTallyType> {
    let Ok((plan, sources)) = plan_craft_preview(recipes, (recipe, batches), &site.stocks) else {
        // A planner limit can prevent an ingredient allocation altogether.
        // The plan reports that refusal; the recipe still reads as authored.
        return vec![];
    };
    let price = plan.cost_cr();
    let payable = price <= u64::from(site.stocks.own_cr)
        && site
            .stocks
            .station_cr
            .is_none_or(|balance| price + u64::from(balance) <= u64::from(u32::MAX));
    let fits = hold_after_g(&plan, recipes, items, site, pending_g) <= site.load_g.1;
    recipe
        .inputs
        .iter()
        .zip(sources)
        .map(|((_, count), source)| RecipeTallyType::Availability {
            total: count.saturating_mul(batches),
            have: source.on_hand,
            buy: if payable && fits { source.bought } else { 0 },
            craft: if payable && fits { source.crafted } else { 0 },
        })
        .collect()
}

/// The step chain row of `batches` batches of `recipe`.
fn chain_step(recipe: &RecipeDesign, items: &GameItems, batches: u32) -> ChainStepView {
    let output = items.design(recipe.output_item());
    ChainStepView {
        ins: inputs_of(recipe, items, batches),
        out: (
            output.name.clone(),
            output.category,
            recipe.output_count().saturating_mul(batches),
        ),
        secs: (recipe.duration_secs * batches as f32).ceil() as u32,
    }
}

/// The grams the hold of `site` carries once the queue and `plan` have put
/// every output in it: its load, `pending_g` the queue still owes it, each
/// step's output past what it feeds, less what the plan takes from the
/// hold.
fn hold_after_g(
    plan: &CraftPlan,
    recipes: &GameRecipes,
    items: &GameItems,
    site: &CraftSite,
    pending_g: u64,
) -> u64 {
    let made_g: u64 = plan
        .steps
        .iter()
        .map(|step| {
            let recipe = recipes.design(&step.recipe);
            let made = recipe.output_count().saturating_mul(step.batches);
            let fed: u32 = step.feeds.values().sum();
            items
                .design(recipe.output_item())
                .stack_mass_g(made.saturating_sub(fed))
        })
        .sum();
    let taken_g: u64 = plan
        .takes
        .iter()
        .map(|take| items.design(&take.item).stack_mass_g(take.from[0]))
        .sum();
    (site.load_g.0 + pending_g + made_g).saturating_sub(taken_g)
}

/// The grams of output the steps of `queue` still owe the hold: each
/// step's unmade batches past what it owes the steps it feeds.
pub(crate) fn queue_pending_g(
    queue: &ShipCraftQueue,
    recipes: &GameRecipes,
    items: &GameItems,
) -> u64 {
    queue
        .steps
        .iter()
        .map(|step| {
            let recipe = recipes.design(&step.recipe);
            let left = recipe
                .output_count()
                .saturating_mul(step.queued.saturating_sub(step.done));
            items
                .design(recipe.output_item())
                .stack_mass_g(left.saturating_sub(step.owed()))
        })
        .sum()
}

/// Whether a craft of `batches` batches of `recipe` may queue at `site`:
/// [`plan_craft`] passes it and its outputs fit the hold once the queue
/// lands the `pending_g` it owes. One plan.
pub(crate) fn craft_fits(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    items: &GameItems,
    site: &CraftSite,
    pending_g: u64,
    batches: u32,
) -> bool {
    plan_craft(recipes, &[(recipe, batches)], &site.stocks)
        .is_ok_and(|plan| hold_after_g(&plan, recipes, items, site, pending_g) <= site.load_g.1)
}

/// A batch count no [`craft_fits`] of `recipe` at `site` passes above,
/// without planning. Each bound is one [`plan_craft`] or [`hold_after_g`]
/// enforces:
/// - [`CRAFT_BATCHES_MAX`], and 0 where the recipe runs in no mode.
/// - The fee of the asked step: a plan pays at least its batches times it,
///   and [`plan_craft`] refuses fees past the balance.
/// - Each input: a plan uses no more of it than [`obtainable`] gives.
/// - Room: the asked step's whole output lands, as no step of its chain
///   feeds it, and the plan frees at most the mass of the hold stock it
///   takes from. Skipped for an output of no mass.
///
/// An input count of 0, or an input or output count whose product with
/// [`CRAFT_BATCHES_MAX`] overflows, bounds nothing: the planner needs none
/// of it, or saturates it.
fn craft_ceiling(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    items: &GameItems,
    site: &CraftSite,
    pending_g: u64,
) -> u32 {
    let stocks = &site.stocks;
    let station = stocks.station.as_ref();
    let Some(mode) = recipe.mode_at(&stocks.ship, station) else {
        return 0;
    };
    let mut ceiling = u64::from(CRAFT_BATCHES_MAX);
    let fee = recipe.fee_in(mode, site.owned());
    if fee > 0 {
        ceiling = ceiling.min(u64::from(stocks.own_cr) / u64::from(fee));
    }
    let (mut known, mut open) = (BTreeMap::new(), BTreeSet::new());
    for (item, count) in &recipe.inputs {
        if *count == 0 || count.checked_mul(CRAFT_BATCHES_MAX).is_none() {
            continue;
        }
        let units = obtainable(recipes, stocks, item, &mut known, &mut open);
        ceiling = ceiling.min(units / u64::from(*count));
    }
    let count = recipe.output_count();
    let out_g = items.design(recipe.output_item()).stack_mass_g(count);
    if count.checked_mul(CRAFT_BATCHES_MAX).is_some() && out_g > 0 {
        let freed_g: u128 = stocks.stocks.first().map_or(0, |hold| {
            hold.iter()
                .map(|(item, count)| u128::from(items.design(item).stack_mass_g(*count)))
                .sum()
        });
        let room_g = (u128::from(site.load_g.1) + freed_g)
            .saturating_sub(u128::from(site.load_g.0) + u128::from(pending_g));
        ceiling = ceiling.min(u64::try_from(room_g / u128::from(out_g)).unwrap_or(u64::MAX));
    }
    u32::try_from(ceiling).expect("the ceiling is at most CRAFT_BATCHES_MAX")
}

/// An upper bound on the units of `item` one [`plan_craft`] at `stocks` can
/// use, `u64::MAX` for none. A plan covers an input from the own stocks,
/// then a step of a recipe that makes it here, then the market, and takes
/// no more of a stock or an offer than it holds. A plan merges the steps of
/// one recipe and refuses a merged step past [`CRAFT_BATCHES_MAX`], so each
/// recipe that runs here and makes `item` adds at most that many batches
/// times its output count, a leftover unit counted. Its batches times an
/// input count is what the plan uses of that input, so the input's own
/// bound bounds them too. Every such recipe counts, also one the planner
/// skips to break a loop. An input count of 0, or one whose product with
/// [`CRAFT_BATCHES_MAX`] overflows, bounds nothing: the planner needs none
/// of it, or saturates it. An item already `open` lies on a recipe loop
/// and bounds nothing. `known` keeps each bound found: one found while a
/// loop was cut is looser, and still a bound for any caller.
fn obtainable(
    recipes: &GameRecipes,
    stocks: &CraftStocks,
    item: &ItemDesignId,
    known: &mut BTreeMap<ItemDesignId, u64>,
    open: &mut BTreeSet<ItemDesignId>,
) -> u64 {
    if let Some(units) = known.get(item) {
        return *units;
    }
    if !open.insert(item.clone()) {
        return u64::MAX;
    }
    let held: u64 = stocks
        .stocks
        .iter()
        .filter_map(|stock| stock.get(item))
        .map(|count| u64::from(*count))
        .sum();
    let market = stocks
        .market
        .get(item)
        .map_or(0, |offer| u64::from(offer.stock));
    let mut units = held.saturating_add(market);
    for maker in recipes.iter().filter(|recipe| {
        recipe.output_item() == item
            && recipe
                .mode_at(&stocks.ship, stocks.station.as_ref())
                .is_some()
    }) {
        let mut batches = u64::from(CRAFT_BATCHES_MAX);
        for (input, count) in &maker.inputs {
            if *count == 0 || count.checked_mul(CRAFT_BATCHES_MAX).is_none() {
                continue;
            }
            let have = obtainable(recipes, stocks, input, known, open);
            batches = batches.min(have / u64::from(*count));
        }
        units = units.saturating_add(batches * u64::from(maker.output_count().max(1)));
    }
    open.remove(item);
    known.insert(item.clone(), units);
    units
}

/// The most batches of `recipe` a craft may queue at `site` with the
/// `pending_g` the queue owes the hold: the largest count [`craft_fits`]
/// passes, 0 for none. A refused count can lie under a passing one: more
/// batches from the hold free more room than their outputs take, and an
/// input can come from Storage first and from a sub-craft out of the hold
/// past it. So each count from [`craft_ceiling`] down is tried until one
/// passes: at most that many plans.
pub(crate) fn craft_most(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    items: &GameItems,
    site: &CraftSite,
    pending_g: u64,
) -> u32 {
    (1..=craft_ceiling(recipes, recipe, items, site, pending_g))
        .rev()
        .find(|batches| craft_fits(recipes, recipe, items, site, pending_g, *batches))
        .unwrap_or(0)
}

/// Units of `item` the steps of `queue` still owe the hold: each step that
/// makes it, its unmade output past what it owes the steps it feeds. The
/// queue's own estimate, the one [`queue_pending_g`] weighs; a later craft
/// may still take them.
pub(crate) fn queue_output_units(
    queue: &ShipCraftQueue,
    recipes: &GameRecipes,
    item: &ItemDesignId,
) -> u32 {
    queue
        .steps
        .iter()
        .filter_map(|step| {
            let recipe = recipes.design(&step.recipe);
            (recipe.output_item() == item).then(|| {
                recipe
                    .output_count()
                    .saturating_mul(step.queued.saturating_sub(step.done))
                    .saturating_sub(step.owed())
            })
        })
        .fold(0, u32::saturating_add)
}

/// What the Hull catalogue's Craft plans for a section's recipe parts.
///
/// Place pays a part from the controlled hull's hold, then buys the rest
/// from the docked site's stock ([`plan_recipe_payment`]); those two are the
/// only sources that count as held. A recipe part in the station's Storage
/// or an own docked ship's hold does not count, as Place cannot pay with
/// it; a craft step may still take it as an input. Output the craft queue
/// still owes the hold only keeps that Craft from queueing the same part
/// twice; it never counts as held. Craft checks the balance against its own
/// fees and buys, and Place against its price; nothing checks the two
/// together.
#[derive(Clone, Debug)]
pub(crate) struct PartsBuild<'r> {
    /// One ask per missing item the queue does not already make, by the
    /// recipe that makes it where the ship is, in the fewest batches.
    asks: Vec<(&'r RecipeDesign, u32)>,
    /// Missing units no recipe here makes: the catalogue's Craft cannot
    /// craft them.
    uncraftable: Vec<(ItemDesignId, u32)>,
    /// The site's stocks with what Place takes set aside, so a component
    /// craft never eats a part Place pays with. Planning only; nothing is
    /// reserved.
    stocks: CraftStocks,
}

/// The [`PartsBuild`] of `parts` with Place's sources `own` (the controlled
/// hull's hold) and `stock` (the docked site's), the player's craft `site`
/// and `queue`.
pub(crate) fn parts_build<'r>(
    recipes: &'r GameRecipes,
    parts: &std::collections::BTreeMap<ItemDesignId, u32>,
    (own, stock): (&ShipInventory, &ShipInventory),
    queue: Option<&ShipCraftQueue>,
    site: &CraftSite,
) -> PartsBuild<'r> {
    let mut stocks = site.stocks.clone();
    let mut asks = Vec::new();
    let mut uncraftable = Vec::new();
    for (item, &count) in parts {
        let from_own = own.count(item).min(count);
        let from_stock = stock.count(item).min(count - from_own);
        // Set aside what Place takes: the hull's hold is the Ship source, the
        // site's stock is the Station source and the market, both the same
        // hold.
        for (source, column) in site.sources.iter().zip(&mut stocks.stocks) {
            let set_aside = match source {
                CraftSourceType::Ship => from_own,
                CraftSourceType::Station => from_stock,
                CraftSourceType::Storage | CraftSourceType::Fleet(_) => 0,
            };
            if let Some(held) = column.get_mut(item) {
                *held = held.saturating_sub(set_aside);
            }
        }
        if let Some(offer) = stocks.market.get_mut(item) {
            offer.stock = offer.stock.saturating_sub(from_stock);
        }
        let short = count - from_own - from_stock;
        let pending = queue.map_or(0, |queue| queue_output_units(queue, recipes, item));
        let build = short.saturating_sub(pending);
        if build == 0 {
            continue;
        }
        match recipe_making(recipes, item, &stocks.ship, stocks.station.as_ref()) {
            Some(maker) => asks.push((maker, build.div_ceil(maker.output_count().max(1)))),
            None => uncraftable.push((item.clone(), build)),
        }
    }
    PartsBuild {
        asks,
        uncraftable,
        stocks,
    }
}

/// Why the Hull catalogue cannot make a section's parts ready now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PartsRefusalType {
    /// No recipe that runs here makes a missing part: the first, in id
    /// order, with its missing units.
    Uncraftable { item: ItemDesignId, count: u32 },
    /// [`plan_craft`] refuses the plan of the missing parts.
    Planner(CraftRefusalType),
    /// The plan's outputs would not fit the hold with what the queue still
    /// owes it.
    HoldFull { need_g: u64, capacity_g: u64 },
}

/// The step chain, the Raw table and the totals of what the catalogue's
/// Craft would queue for a section's missing parts, as [`PartsBuild::rows`]
/// builds them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartsRowsView {
    pub(crate) chain: Vec<ChainStepView>,
    pub(crate) raw: RawView,
    /// The plan's game seconds, and its fees and buys while it prices every
    /// unit (no input short, no part uncraftable); `None` while no plan of
    /// the craftable parts can be made, even one short of inputs.
    pub(crate) totals: Option<(f32, Option<(u64, u64)>)>,
}

impl PartsBuild<'_> {
    /// Some recipe item is missing that the queue does not already make.
    pub(crate) fn wants(&self) -> bool {
        !self.asks.is_empty() || !self.uncraftable.is_empty()
    }

    /// The units of `item` the asks would craft, in whole batches, and the
    /// missing units of it no recipe here makes. Both are 0 for an item that
    /// is held or queued in full. An ask is no promise: count the crafted
    /// units only while [`Self::plan`] is `Ok`, which is when the Hull
    /// Catalogue shows Craft rather than Unavailable.
    pub(crate) fn units(&self, item: &ItemDesignId) -> (u32, u32) {
        let crafted = self
            .asks
            .iter()
            .filter(|(recipe, _)| recipe.output_item() == item)
            .map(|(recipe, batches)| recipe.output_count().saturating_mul(*batches))
            .fold(0, u32::saturating_add);
        let uncraftable = self
            .uncraftable
            .iter()
            .filter(|(missing, _)| missing == item)
            .map(|(_, count)| *count)
            .fold(0, u32::saturating_add);
        (crafted, uncraftable)
    }

    /// The plan the catalogue's Craft queues: every ask in one
    /// [`plan_craft`] over the stocks with Place's parts set aside. Refuses
    /// while a missing part has no recipe here, while [`plan_craft`]
    /// refuses, or while the outputs would not fit the hold with the
    /// `pending_g` the queue owes it. Call it only while [`Self::wants`]:
    /// with nothing to build [`plan_craft`] refuses as
    /// [`CraftRefusalType::BadBatches`].
    pub(crate) fn plan(
        &self,
        recipes: &GameRecipes,
        items: &GameItems,
        site: &CraftSite,
        pending_g: u64,
    ) -> Result<CraftPlan, PartsRefusalType> {
        if let Some((item, count)) = self.uncraftable.first() {
            return Err(PartsRefusalType::Uncraftable {
                item: item.clone(),
                count: *count,
            });
        }
        let plan =
            plan_craft(recipes, &self.asks, &self.stocks).map_err(PartsRefusalType::Planner)?;
        let need_g = hold_after_g(&plan, recipes, items, site, pending_g);
        if need_g > site.load_g.1 {
            return Err(PartsRefusalType::HoldFull {
                need_g,
                capacity_g: site.load_g.1,
            });
        }
        Ok(plan)
    }

    /// The step chain and the Raw table of the missing parts alone, from the
    /// plan [`Self::plan`] makes, or, while [`plan_craft`] refuses, from
    /// what [`plan_craft_short`] plans with the units nothing covers, as
    /// the Craft panel shows a refused craft. Each missing part no recipe
    /// here makes follows as a Raw row of Missing units. Nothing held,
    /// bought for Place or owed by the queue counts. `None` while nothing is
    /// to build, or while no plan at all can be made, so no empty Raw table
    /// shows.
    pub(crate) fn rows(
        &self,
        recipes: &GameRecipes,
        items: &GameItems,
        site: &CraftSite,
    ) -> Option<PartsRowsView> {
        if !self.wants() {
            return None;
        }
        let plan = (!self.asks.is_empty())
            .then(|| {
                plan_craft(recipes, &self.asks, &self.stocks)
                    .or_else(|_| plan_craft_short(recipes, &self.asks, &self.stocks))
                    .ok()
            })
            .flatten();
        let (chain, mut raw, totals) = match &plan {
            Some(plan) => {
                let (chain, mut raw) = plan_rows(plan, &self.asks, recipes, items, site);
                let cost = (self.uncraftable.is_empty() && priced(plan))
                    .then_some((plan.fee_cr, plan.buy_cr));
                raw.cost = cost.map(|(fee_cr, buy_cr)| fee_cr + buy_cr);
                (chain, raw, Some((plan.secs, cost)))
            }
            None => (
                Vec::new(),
                RawView {
                    columns: RawColumnsType::of(site),
                    rows: Vec::new(),
                    cost: None,
                    balance_cr: u64::from(self.stocks.own_cr),
                    charges: false,
                },
                None,
            ),
        };
        raw.rows
            .extend(self.uncraftable.iter().map(|(item, count)| {
                let design = items.design(item);
                RawRow {
                    name: design.name.clone(),
                    category: design.category,
                    storage: 0,
                    ships: 0,
                    made: 0,
                    bought: 0,
                    short: *count,
                }
            }));
        if chain.is_empty() && raw.rows.is_empty() {
            return None;
        }
        Some(PartsRowsView { chain, raw, totals })
    }
}

/// Every value [`parts_build`] and [`PartsBuild::plan`] read off a craft
/// site and its queue, so a catalogue that compares two keys knows the
/// planning inputs are the same: the site's identity and sources, each
/// own stock (the hold less what repairs hold back, Storage, an owned
/// station's hold, own docked ships), the market's prices and stocks, the
/// station's recipes, tier and ownership (fees), both balances, the hold's
/// load and capacity, and each queue step's recipe and unmade output past
/// what it owes the steps it feeds. A step's elapsed time is left out: no
/// plan reads it. The partner's trade flag is left out too: only
/// [`PartsBuild::rows`] reads it, for its Raw columns, so a key that also
/// covers the rows must add it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartsPlanKey {
    ship: Entity,
    partner: Option<Entity>,
    sources: Vec<CraftSourceType>,
    stocks: CraftStocks,
    load_g: (u64, u64),
    queue: Vec<(RecipeDesignId, u32, u32, u32)>,
}

impl CraftSite {
    /// The [`PartsPlanKey`] of this site with the player ship's `queue`.
    pub(crate) fn parts_key(&self, queue: Option<&ShipCraftQueue>) -> PartsPlanKey {
        PartsPlanKey {
            ship: self.ship,
            partner: self.partner,
            sources: self.sources.clone(),
            stocks: self.stocks.clone(),
            load_g: self.load_g,
            queue: queue.map_or_else(Vec::new, |queue| {
                queue
                    .steps
                    .iter()
                    .map(|step| (step.recipe.clone(), step.queued, step.done, step.owed()))
                    .collect()
            }),
        }
    }
}

/// The Raw table of what Place takes and buys by `payment` for `recipe` at
/// `site`: one row per part, in id order, with the units from the ship's
/// hold under Storage, the units from the station's stock under Buy, and
/// Place's whole price, the recipe's credits and the bought units, as the
/// Credits row's quote. The Buy column shows whether or not the docked partner
/// trades, as Place buys from its stock.
pub(crate) fn place_raw(payment: &RecipePayment, items: &GameItems, site: &CraftSite) -> RawView {
    let parts: BTreeSet<&ItemDesignId> = payment
        .from_hold
        .keys()
        .chain(payment.bought.keys())
        .collect();
    let units = |taken: &std::collections::BTreeMap<ItemDesignId, u32>, item: &ItemDesignId| {
        taken.get(item).copied().unwrap_or(0)
    };
    RawView {
        columns: RawColumnsType {
            buy: true,
            ..RawColumnsType::of(site)
        },
        rows: parts
            .into_iter()
            .map(|item| {
                let design = items.design(item);
                RawRow {
                    name: design.name.clone(),
                    category: design.category,
                    storage: units(&payment.from_hold, item),
                    ships: 0,
                    made: 0,
                    bought: units(&payment.bought, item),
                    short: 0,
                }
            })
            .collect(),
        cost: Some(u64::from(payment.price_cr)),
        balance_cr: u64::from(site.stocks.own_cr),
        charges: true,
    }
}

/// `plan` prices every unit it takes: no input is short.
fn priced(plan: &CraftPlan) -> bool {
    plan.takes.iter().all(|take| take.short == 0)
}

/// `plan` can charge credits: a step runs at the station, which takes its
/// fee or waives it to 0, or the plan buys from the market. A plan of ship
/// steps that buys nothing is free, docked or not.
fn charges(plan: &CraftPlan) -> bool {
    plan.takes.iter().any(|take| take.bought > 0)
        || plan
            .steps
            .iter()
            .any(|step| step.mode == CraftModeType::Station)
}

/// The items of `plan` in craft order: each input no step makes, in the
/// order the steps first take it (run order, each recipe's inputs as
/// authored), then each made input in the order its step runs. An asked
/// item no other step takes is not among them.
fn craft_order<'a>(plan: &'a CraftPlan, recipes: &'a GameRecipes) -> Vec<&'a CraftTake> {
    let take = |item: &ItemDesignId| plan.takes.iter().find(|take| take.item == *item);
    let mut order: Vec<&CraftTake> = Vec::with_capacity(plan.takes.len());
    for step in &plan.steps {
        for (item, _) in &recipes.design(&step.recipe).inputs {
            if let Some(take) = take(item).filter(|take| take.made == 0) {
                if !order.contains(&take) {
                    order.push(take);
                }
            }
        }
    }
    for step in &plan.steps {
        let output = recipes.design(&step.recipe).output_item();
        if let Some(take) = take(output).filter(|take| take.made > 0) {
            if !order.contains(&take) {
                order.push(take);
            }
        }
    }
    order
}

/// The step chain and the Raw table of `plan`, planned for `asks` at
/// `site`: the chain in run order; the Raw rows in craft order, then each
/// asked item's units as made, in ask order; the plan's Cost while it
/// prices every unit.
fn plan_rows(
    plan: &CraftPlan,
    asks: &[(&RecipeDesign, u32)],
    recipes: &GameRecipes,
    items: &GameItems,
    site: &CraftSite,
) -> (Vec<ChainStepView>, RawView) {
    let inputs = craft_order(plan, recipes).into_iter().map(|take| {
        let design = items.design(&take.item);
        let (mut storage, mut ships) = (0, 0);
        for (source, count) in site.sources.iter().zip(&take.from) {
            match source {
                CraftSourceType::Fleet(_) => ships += count,
                CraftSourceType::Ship | CraftSourceType::Storage | CraftSourceType::Station => {
                    storage += count;
                }
            }
        }
        RawRow {
            name: design.name.clone(),
            category: design.category,
            storage,
            ships,
            made: take.made,
            bought: take.bought,
            short: take.short,
        }
    });
    let asked = asks.iter().map(|(recipe, batches)| {
        let output = items.design(recipe.output_item());
        RawRow {
            name: output.name.clone(),
            category: output.category,
            storage: 0,
            ships: 0,
            made: recipe.output_count().saturating_mul(*batches),
            bought: 0,
            short: 0,
        }
    });
    let chain = plan
        .steps
        .iter()
        .map(|step| chain_step(recipes.design(&step.recipe), items, step.batches))
        .collect();
    let cost = priced(plan).then_some(plan.cost_cr());
    (
        chain,
        RawView {
            columns: RawColumnsType::of(site),
            rows: inputs.chain(asked).collect(),
            cost,
            balance_cr: u64::from(site.stocks.own_cr),
            charges: charges(plan),
        },
    )
}

/// Show the accepted plan or the reason these batches cannot queue.
fn card_plan(
    recipes: &GameRecipes,
    (recipe, batches): (&RecipeDesign, u32),
    items: &GameItems,
    site: &CraftSite,
    pending_g: u64,
) -> CardPlanType {
    let asks = [(recipe, batches)];
    let diagnostic = || plan_craft_short(recipes, &asks, &site.stocks).ok();
    let (reason, blocked_plan) = match plan_craft(recipes, &asks, &site.stocks) {
        Ok(plan) if hold_after_g(&plan, recipes, items, site, pending_g) <= site.load_g.1 => {
            return CardPlanType::Ready {
                chain: plan
                    .steps
                    .iter()
                    .map(|step| chain_step(recipes.design(&step.recipe), items, step.batches))
                    .collect(),
                buys: plan
                    .takes
                    .iter()
                    .filter(|take| take.bought > 0)
                    .map(|take| {
                        (
                            PlanItem::new(items, &take.item, take.bought),
                            take.bought_cr,
                        )
                    })
                    .collect(),
                secs: plan.secs,
                cost_cr: plan.cost_cr(),
            };
        }
        Ok(plan) => (CraftBlockerType::CargoRoom, Some(plan)),
        Err(CraftRefusalType::ShortInput { item, need, have }) => {
            let short = diagnostic();
            let mut missing: Vec<_> = short
                .iter()
                .flat_map(|plan| &plan.takes)
                .filter(|take| take.short > 0)
                .map(|take| {
                    let have = take.from.iter().copied().fold(0u32, u32::saturating_add);
                    let need = have
                        .saturating_add(take.made)
                        .saturating_add(take.bought)
                        .saturating_add(take.short);
                    PlanShortage {
                        needed: PlanItem::new(items, &take.item, need),
                        have: Some(have),
                    }
                })
                .collect();
            // If the diagnostic hits the batch limit, keep the strict planner's
            // first shortage. Its need is bounded by the planner's u32 input count.
            if missing.is_empty() {
                missing.push(PlanShortage {
                    needed: PlanItem::new(
                        items,
                        &item,
                        u32::try_from(need - have).expect("craft input count fits u32"),
                    ),
                    have: None,
                });
            }
            let requested = PlanItem::new(
                items,
                recipe.output_item(),
                recipe.output_count().saturating_mul(batches),
            );
            (CraftBlockerType::Inputs { missing, requested }, short)
        }
        Err(CraftRefusalType::ShortCredits { need, have }) => (
            CraftBlockerType::Credits(need - u64::from(have)),
            diagnostic(),
        ),
        Err(CraftRefusalType::CreditOverflow) => (CraftBlockerType::CreditOverflow, diagnostic()),
        Err(CraftRefusalType::BadBatches) => (CraftBlockerType::BadBatches, None),
        Err(CraftRefusalType::NotAtCraftStation) => (CraftBlockerType::NotAtCraftStation, None),
    };
    let would_buy = blocked_plan
        .iter()
        .flat_map(CraftPlan::bought)
        .map(|(item, units)| PlanItem::new(items, item, units))
        .collect();
    CardPlanType::Blocked { reason, would_buy }
}

/// The selected recipe and its live plan for the requested batches.
pub(crate) fn card_view(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    items: &GameItems,
    site: &CraftSite,
    (batches, pending_g, availability): (u32, u64, &[RecipeTallyType]),
    ship_name: &str,
    icons: &InterfaceIcons,
) -> CardView {
    let output = items.design(recipe.output_item());
    let mut head = item_head(output, icons);
    head.name = makes_name(recipe, items);
    head.place = ship_name.to_string();
    head.facts.push(ref_price_fact(output));
    CardView {
        head,
        recipe: authored_recipe(recipe, items, icons, availability),
        plan: card_plan(recipes, (recipe, batches), items, site, pending_g),
    }
}

/// The In progress block of `queue` at `site`: every step in run order.
pub(crate) fn queue_view(
    queue: &ShipCraftQueue,
    recipes: &GameRecipes,
    items: &GameItems,
    site: &CraftSite,
) -> QueueView {
    // A step stands one deeper than the deepest step it feeds; every fed
    // step is queued after its feeders, so a pass from the back sees it.
    let mut depths: std::collections::BTreeMap<u32, usize> = default();
    for step in queue.steps.iter().rev() {
        let depth = step
            .feeds
            .keys()
            .filter_map(|taker| depths.get(taker))
            .map(|depth| depth + 1)
            .max()
            .unwrap_or(0);
        depths.insert(step.id, depth);
    }
    let steps = queue
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let recipe = recipes.design(&step.recipe);
            let depth = depths.get(&step.id).copied().unwrap_or(0);
            let state = if !runs_here(recipe, site) {
                StepStateType::Dock
            } else if index == 0 {
                StepStateType::Run
            } else {
                StepStateType::Waiting
            };
            let cancel = step.is_top().then(|| {
                let refund_g: u64 = queue
                    .refund_of(step.id)
                    .iter()
                    .map(|(item, count)| items.design(item).stack_mass_g(*count))
                    .sum();
                if refund_g <= u64::from(site.free_g) {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                }
            });
            StepView {
                id: step.id,
                name: makes_name(recipe, items),
                category: items.design(recipe.output_item()).category,
                depth,
                done: step.done,
                queued: step.queued,
                state,
                cancel,
            }
        })
        .collect();
    QueueView {
        ship: site.ship,
        steps,
    }
}

/// The player ship's jobs and dock, as the view reads them.
pub(crate) type PlayerCraftQuery<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static ShipRepairJobs>,
        Option<&'static ShipCraftQueue>,
        Option<&'static DockedShip>,
    ),
    (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
>;

/// The stacks of `stacks` as a stock.
fn stock_of<'a>(
    stacks: impl Iterator<Item = (&'a ItemDesignId, u32)>,
) -> std::collections::BTreeMap<ItemDesignId, u32> {
    stacks.map(|(item, count)| (item.clone(), count)).collect()
}

/// The player ship's [`CraftSite`], or `None` with no player ship or more
/// than one. The own stocks are the hold less what repair jobs hold back,
/// the docked station's Storage, the hold of a docked station the player
/// owns, and the holds of own ships docked with it; the market is the docked
/// partner's while it trades, at its quote, for what it holds and deals in.
pub(crate) fn player_site(
    ships: &InventoryShips,
    q_player: &PlayerCraftQuery,
    stations: &CraftStations,
) -> Option<CraftSite> {
    // The controlled hull's own pair: the craft queue is the hull the player
    // controls, a station too.
    let pair = ships.ship_pair()?;
    let (repairs, _, docked) = q_player.get(pair.own).ok()?;
    let items = ships.items();
    let (_, hold, _, own_cr) = ships.ship(pair.own);
    let free = repairs.map_or_else(|| hold.clone(), |repairs| repairs.free_hold(hold));
    let mut sources = vec![CraftSourceType::Ship];
    let mut stocks = vec![stock_of(free.stacks())];
    let terms = ships.partner_terms(pair);
    if let Some(storage) = ships.storage(pair) {
        sources.push(CraftSourceType::Storage);
        stocks.push(stock_of(storage.stacks()));
    }
    let mut market = std::collections::BTreeMap::new();
    if let (Some(terms), Some(partner)) = (&terms, pair.partner) {
        if terms.owned && !terms.own {
            sources.push(CraftSourceType::Station);
            stocks.push(stock_of(ships.ship(partner).1.stacks()));
        }
        for &own in &terms.holds {
            sources.push(CraftSourceType::Fleet(own));
            stocks.push(stock_of(ships.ship(own).1.stacks()));
        }
        if terms.trades {
            for (item, stock) in ships.ship(partner).1.stacks() {
                if !ships.deals_in(pair, item) {
                    continue;
                }
                if let Some(quote) = ships.quote(pair, item) {
                    market.insert(
                        item.clone(),
                        CraftOffer {
                            price: quote.price,
                            stock,
                        },
                    );
                }
            }
        }
    }
    Some(CraftSite {
        ship: pair.own,
        partner: pair.partner,
        sources,
        stocks: CraftStocks {
            ship: stations.ship_recipes(),
            station: stations.site(pair.own, docked).map(|(_, at)| at),
            stocks,
            market,
            station_cr: pair.partner.map(|partner| ships.ship(partner).3),
            own_cr,
        },
        load_g: (u64::from(hold.used_g(items)), u64::from(hold.capacity_g())),
        free_g: hold.free_g(items),
        trades: terms.as_ref().is_some_and(|terms| terms.trades),
    })
}

/// A panel of the side column: the panel surface, [`metrics::GAP_L`]
/// padding and gaps; `grow` takes the column's height the others leave.
pub(crate) fn side_panel(grow: bool) -> impl Bundle {
    (
        Node {
            flex_grow: if grow { 1.0 } else { 0.0 },
            flex_shrink: 0.0,
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(metrics::GAP_L),
            padding: UiRect::all(px(metrics::GAP_L)),
            border: UiRect::all(px(nova_ui::theme::BORDER_W)),
            overflow: Overflow::clip(),
            ..default()
        },
        panel(),
        ThemedRadius::panel(),
    )
}

/// Spawn the Craft list's column into the Inventory pane's lists: its head
/// (the title alone) in the heads row and its scrolling list in the tables
/// row, both of `(heads, bodies)`. The view fills the list.
pub(crate) fn spawn_craft_column(commands: &mut Commands, (heads, bodies): (Entity, Entity)) {
    commands
        .spawn((
            InventoryListColumn(InventoryListType::Craft),
            CraftHead,
            list_column(),
            ChildOf(heads),
        ))
        .with_children(|head| spawn_column_head(head, "Craft", |_| {}));
    commands
        .spawn((
            InventoryListColumn(InventoryListType::Craft),
            list_column(),
            ChildOf(bodies),
        ))
        .with_children(|section| {
            section
                .spawn((
                    RecipesScroll,
                    CraftViewport,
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

/// Spawn the Craft panel's item head, authored recipe and action, with
/// the scrolling plan below its controls and totals.
pub(crate) fn spawn_craft_card(column: &mut ChildSpawnerCommands) {
    let mut card = column.spawn((CraftCard, Name::new("CraftCardPanel"), side_panel(true)));
    card.entry::<Node>()
        .and_modify(|mut node| {
            node.display = Display::None;
            node.flex_basis = px(0);
        })
        .and_modify(over_job_panel);
    card.with_children(|card| {
        card.spawn((CardHead, box_rows()));
        card.spawn(divider());
        card.spawn((CardRecipe, box_rows()));
        card.spawn(divider());
        card.spawn(box_rows()).with_children(|action| {
            spawn_block_header(action, "Craft", "", |slot| {
                gated_verb(
                    slot,
                    CRAFT_BUTTON.to_string(),
                    ButtonSpec::control("Craft").primary(),
                    VerbGate::Disabled,
                )
                .insert(CraftStartButton)
                .observe(on_craft_start);
            });
            action
                .spawn((
                    CraftAmountLine,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(metrics::GAP),
                        flex_shrink: 0.0,
                        ..default()
                    },
                ))
                .with_children(|line| {
                    line.spawn((CraftBatchAmount, amount_row(AmountSpec::new(CRAFT_AMOUNT))))
                        .observe(on_craft_amount)
                        .entry::<Node>()
                        .and_modify(|mut node| {
                            node.flex_grow = 1.0;
                            node.min_width = px(0);
                        });
                });
            action.spawn((
                CardFoot,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
        });
        // Keep the plan scroll independent of its controls and the job queue.
        card.spawn((
            CardSteps,
            Name::new(CRAFT_PLAN),
            CraftViewport,
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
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
}

/// The rows of one part of a [`side_panel`], [`metrics::GAP`] apart.
pub(crate) fn box_rows() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(metrics::GAP),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The side column of a list-and-detail page whose detail stands over an In
/// progress panel: the Inventory pane's and the Hull page's two views'.
pub(crate) fn side_column() -> Node {
    Node {
        width: px(metrics::SIDE_PANEL_W),
        flex_shrink: 0.0,
        min_height: px(0),
        flex_direction: FlexDirection::Column,
        row_gap: px(metrics::GAP_L),
        ..default()
    }
}

/// Make the [`side_panel`] over a [`spawn_job_panel`] give way when the
/// column overflows, and keep at least half the column. Both panels shrink:
/// a long queue and a long detail scroll in their own viewports. An auto
/// minimum would be the whole content's height, and a long detail would
/// push the queue off the column; a long queue, held at half, gives up the
/// gap between them.
pub(crate) fn over_job_panel(mut node: Mut<Node>) {
    node.flex_shrink = 1.0;
    node.min_height = percent(50);
}

/// Spawn the In progress panel at the foot of a [`side_column`], hidden
/// until its owner shows it for a row: `head` takes [`spawn_job_head`],
/// `rows` takes [`spawn_steps`] or [`spawn_step_row`] rows and scrolls; the panel
/// holds at most half the column. `panel`, `head` and `rows` mark the parts
/// for their owner's queries.
pub(crate) fn spawn_job_panel(
    column: &mut ChildSpawnerCommands,
    panel: impl Bundle,
    head: impl Bundle,
    rows: impl Bundle,
) {
    column
        .spawn((panel, side_panel(false)))
        .entry::<Node>()
        .and_modify(|mut node| {
            node.flex_shrink = 1.0;
            node.min_height = px(0);
            node.max_height = percent(50);
            node.display = Display::None;
        })
        .entity()
        .with_children(|panel| {
            panel.spawn((
                head,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            panel.spawn((
                rows,
                Node {
                    flex_direction: FlexDirection::Column,
                    min_height: px(0),
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollPosition::default(),
                Hovered::default(),
            ));
        });
}

/// Spawn the In progress head: its title and the queue's Done in, which
/// [`sync_craft_view`] writes in place.
pub(crate) fn spawn_job_head(head: &mut ChildSpawnerCommands) {
    spawn_block_header(head, "In progress", "", |slot| {
        slot.spawn(head_label("Done in"));
        slot.spawn((
            Name::new(CRAFT_DONE_IN),
            JobFieldType::Left,
            text("-", TextRole::Value),
        ));
    });
}

/// Spawn the Craft list's table: one dense row a recipe, its figures in
/// the row's hover. A click picks a row, a double click queues one batch and
/// a Shift+click queues the most.
fn spawn_table(scroll: &mut ChildSpawnerCommands, view: &TableView, icons: &InterfaceIcons) {
    let cols = RECIPE_COLUMNS;
    scroll
        .spawn((Name::new(CRAFT_RECIPES), data_table(cols, Some(view.sort))))
        .observe(
            |change: On<TableSortChanged>, mut runtime: ResMut<CraftRuntime>| {
                runtime.descending = change.sort.descending;
            },
        )
        .with_children(|table| {
            for row in &view.rows {
                let mut entity = table.spawn((
                    Name::new(craft_row_name(&row.recipe)),
                    table_row(),
                    row.card.clone(),
                    ButtonCueType::Owned,
                ));
                if view.picked.as_ref() == Some(&row.recipe) {
                    entity.insert(Selected);
                }
                let recipe = row.recipe.clone();
                entity.observe(
                    move |_activate: On<Activate>,
                          (time, keys): (Res<Time<Real>>, Res<ButtonInput<KeyCode>>),
                          (mut runtime, mut inventory): (
                        ResMut<CraftRuntime>,
                        ResMut<InventoryRuntime>,
                    ),
                          recipes: Option<Res<GameRecipes>>,
                          (ships, q_player, stations): (
                        InventoryShips,
                        PlayerCraftQuery,
                        CraftStations,
                    ),
                          mut starts: MessageWriter<CraftStartCommand>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        let most = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
                        // A Shift+click is no half of a double click.
                        let double = if most {
                            runtime.click = DoubleClick::default();
                            false
                        } else {
                            runtime.click.press(recipe.clone(), time.elapsed_secs())
                        };
                        if inventory.picked_recipe() != Some(&recipe) {
                            inventory.pick(InventoryPickType::Recipe(recipe.clone()));
                            runtime.batches = 1;
                            play_menu_select(&mut commands, bank.as_deref());
                        } else if !inventory.detail_shown {
                            inventory.detail_shown = true;
                        }
                        let Some(recipes) = recipes.as_deref() else {
                            return;
                        };
                        if most || double {
                            let site = player_site(&ships, &q_player, &stations);
                            let batches = (!most).then_some(1);
                            start_craft(
                                recipes,
                                site.as_ref(),
                                &q_player,
                                ships.items(),
                                &recipe,
                                batches,
                                &mut starts,
                            );
                        }
                    },
                );
                entity.with_children(|cells| {
                    cells.spawn(table_cell(&cols[0])).with_children(|cell| {
                        spawn_dense_cell(
                            cell,
                            icons.item_categories.icon(row.category),
                            row.category.tone(),
                            &row.name,
                            row.units,
                        );
                    });
                });
            }
        });
}

/// Spawn the In progress rows of `queue`: the Inventory pane's and the Hull
/// catalogue's, each with Cancel on the steps the player asked for.
pub(crate) fn spawn_steps(
    rows: &mut ChildSpawnerCommands,
    queue: &QueueView,
    icons: &InterfaceIcons,
) {
    rows.spawn(table_rows()).with_children(|table| {
        for step in &queue.steps {
            spawn_step_row(table, queue.ship, step, icons);
        }
    });
}

/// Spawn one In progress row of a step of `ship`'s queue under `table`, in
/// [`JOB_COLUMNS`]: its output indented by its depth, the batches done of all,
/// its run state and, on a step the player asked for, Cancel.
pub(crate) fn spawn_step_row(
    table: &mut ChildSpawnerCommands,
    ship: Entity,
    step: &StepView,
    icons: &InterfaceIcons,
) {
    let cols = JOB_COLUMNS;
    table
        .spawn((Name::new(craft_step_name(step.id)), table_row()))
        .with_children(|cells| {
            cells.spawn(table_cell(&cols[0])).with_children(|cell| {
                if step.depth > 0 {
                    cell.spawn(Node {
                        width: px(metrics::GAP_L * step.depth as f32),
                        flex_shrink: 0.0,
                        ..default()
                    });
                }
                cell.spawn(cell_icon(
                    icons.item_categories.icon(step.category),
                    step.category.tone(),
                ));
                cell.spawn(cell_text(step.name.clone(), CellInkType::Body));
            });
            cells.spawn(table_cell(&cols[1])).with_child((
                value_unit_toned(
                    step.done.to_string(),
                    &format!("/ {}", step.queued),
                    UiColorType::TextBody,
                ),
                CellInkType::Body,
            ));
            cells
                .spawn(table_cell(&cols[2]))
                .with_children(|cell| match step.state {
                    StepStateType::Run => {
                        cell.spawn((JobFieldType::Run, time_bar(TimeBar::default())));
                    }
                    StepStateType::Waiting => {
                        cell.spawn(state_chip("Waiting", StateChipType::Waiting));
                    }
                    StepStateType::Dock => {
                        cell.spawn(state_chip("Dock", StateChipType::Fault));
                    }
                });
            cells.spawn(table_cell(&cols[3])).with_children(|cell| {
                let Some(gate) = step.cancel.clone() else {
                    return;
                };
                let id = step.id;
                gated_verb(cell, craft_cancel_name(id), ButtonSpec::row("Cancel"), gate).observe(
                    move |activate: On<Activate>,
                          q_gate: Query<&VerbGate>,
                          mut runtime: ResMut<CraftRuntime>,
                          mut commands: Commands| {
                        if q_gate
                            .get(activate.entity)
                            .is_ok_and(|gate| *gate != VerbGate::Ready)
                        {
                            return;
                        }
                        commands.trigger(CraftJobCancelRequest {
                            entity: ship,
                            step: id,
                        });
                        runtime.cue = Some(ActionOutcomeType::Done);
                    },
                );
            });
        });
}

/// The tiles of one chain row.
fn step_tiles(step: &ChainStepView, icons: &InterfaceIcons) -> RecipeChainStep {
    let (name, category, count) = &step.out;
    RecipeChainStep {
        needs: step
            .ins
            .iter()
            .map(|(name, category, count)| {
                icons.recipe_need(name, *category, *count, RecipeTallyType::Count)
            })
            .collect(),
        over: format!("{} s", step.secs),
        out: icons.recipe_out(name, *category, *count),
    }
}

/// The lines of one chain row, for a [`recipe_plan`].
fn plan_step(step: &ChainStepView, icons: &InterfaceIcons) -> RecipePlanStep {
    let (name, category, count) = &step.out;
    RecipePlanStep {
        needs: step
            .ins
            .iter()
            .map(|(name, category, count)| {
                icons.recipe_need(name, *category, *count, RecipeTallyType::Count)
            })
            .collect(),
        over: format!("{} s", step.secs),
        out: icons.recipe_need(name, *category, *count, RecipeTallyType::Count),
    }
}

/// Spawn the same authored row as the Craft tooltip.
fn spawn_card_recipe(block: &mut ChildSpawnerCommands, recipe: &RecipePlanStep) {
    block.spawn(block_header("Recipe", ""));
    block.spawn((Name::new(CRAFT_RECIPE), recipe_plan(vec![recipe.clone()])));
}

/// Show market orders and runnable steps, or a plan-level refusal.
fn spawn_card_plan(area: &mut ChildSpawnerCommands, plan: &CardPlanType, icons: &InterfaceIcons) {
    match plan {
        CardPlanType::Ready { chain, buys, .. } => {
            for (item, cr) in buys {
                area.spawn(text(
                    format!("Buy {} for {} cr", item.quantity(), cr_digits(*cr)),
                    TextRole::Label,
                ));
            }
            area.spawn((
                Name::new(CRAFT_CHAIN),
                recipe_plan(chain.iter().map(|step| plan_step(step, icons)).collect()),
            ));
        }
        CardPlanType::Blocked { reason, would_buy } => {
            for item in would_buy {
                area.spawn(text(
                    format!("Would buy {}", item.quantity()),
                    TextRole::Label,
                ));
            }
            let message = match reason {
                CraftBlockerType::Inputs { missing, requested } => {
                    // The planner reports shortages across the plan, not per step.
                    // Pair them with the request, never with a recipe or a time.
                    area.spawn(recipe_plan(vec![RecipePlanStep {
                        needs: missing
                            .iter()
                            .map(|short| {
                                short.needed.line(
                                    icons,
                                    short.have.map_or(RecipeTallyType::CountShort, |have| {
                                        RecipeTallyType::Availability {
                                            total: short.needed.count,
                                            have,
                                            buy: 0,
                                            craft: 0,
                                        }
                                    }),
                                )
                            })
                            .collect(),
                        over: "Blocked".to_string(),
                        out: requested.line(icons, RecipeTallyType::Count),
                    }]));
                    return;
                }
                CraftBlockerType::Credits(cr) => format!("Short {} cr", cr_digits(*cr)),
                CraftBlockerType::CreditOverflow => "Station credit balance limit".to_string(),
                CraftBlockerType::CargoRoom => "Not enough cargo room".to_string(),
                CraftBlockerType::BadBatches => "Craft batch limit".to_string(),
                CraftBlockerType::NotAtCraftStation => "Recipe cannot run here".to_string(),
            };
            area.spawn(text_toned(message, TextRole::Body, UiColorType::Danger));
        }
    }
}

/// Spawn a step chain, one row per step; then the Raw table under its
/// head, its rows in [`RawView`] order. A row reads the units it takes
/// (Need), then where they come from: Storage, Ships, made by a step
/// (Craft), bought (Buy: a craft plan's estimate, exact from [`place_raw`]),
/// and covered by nothing (Missing, in the danger tone), a dim `-` for
/// none. While the Buy column shows or the [`RawView::cost`] is a quote
/// above 0, the Credits row ([`spawn_raw_credits`]) heads the rows with the
/// cost split by [`RawView::balance_cr`] under Buy and Missing. The
/// column heads name each source; the head has no hover. A row
/// whose name does not fit the Item column beside the counts wraps: its
/// name takes the first line and the counts the second, so nothing is cut.
/// A count wider than its column wraps the row too: it stands in full on a
/// labeled line between the two, and its cell shows [`RAW_SPILLED`].
pub(crate) fn spawn_steps_and_raw(
    block: &mut ChildSpawnerCommands,
    chain: &[ChainStepView],
    raw: Option<&RawView>,
    icons: &InterfaceIcons,
) {
    // An empty chain draws no well: the Hull catalogue's missing parts can
    // all lack a recipe here, so only their Raw rows show.
    if !chain.is_empty() {
        block.spawn((
            Name::new(CRAFT_CHAIN),
            recipe_chain(chain.iter().map(|step| step_tiles(step, icons)).collect()),
        ));
    }
    if let Some(raw) = raw {
        spawn_raw(block, raw, icons);
    }
}

/// Spawn the Raw table under a divider and its head, its rows in
/// [`RawView`] order, as [`spawn_steps_and_raw`] tells.
fn spawn_raw(block: &mut ChildSpawnerCommands, raw: &RawView, icons: &InterfaceIcons) {
    block.spawn(divider());
    block.spawn(block_header("Raw", ""));
    // One line of a row: at least a one-line row's height inside its border.
    let line_h = px(metrics::LIST_ROW_H - 2.0 * nova_ui::theme::BORDER_W);
    // The Credits row's split while a quote prices the action: the part the
    // payer's balance covers (Buy) and the rest (Missing).
    let split = raw.cost.map(|cost| {
        let buy = cost.min(raw.balance_cr);
        (buy, cost - buy)
    });
    let glyphs = |cr: u64| cr_digits(cr).chars().count();
    let (short_buy, wide_buy_glyphs) = (raw_glyphs(RAW_BUY), raw_glyphs(RAW_BUY_WIDE));
    // Missing is the last column of every Raw table.
    let missing_glyphs = raw_glyphs(RAW_COLUMNS[0][RAW_COLUMNS[0].len() - 1]);
    // Both parts stand after the label while one does not fit its column;
    // Buy then keeps its narrow width, as it holds no Credits part.
    let after_label = !raw.columns.buy
        || split.is_some_and(|(buy, missing)| {
            glyphs(buy) > wide_buy_glyphs || glyphs(missing) > missing_glyphs
        });
    let wide_buy = !after_label
        && split.is_some_and(|(buy, _)| (short_buy + 1..=wide_buy_glyphs).contains(&glyphs(buy)));
    let cols = RAW_COLUMNS[raw.columns.index(wide_buy)];
    block
        .spawn((Name::new(CRAFT_RAW), data_table(cols, None)))
        .with_children(|table| {
            // With no Buy column the quote stands after the label, so no
            // material column changes for it.
            if raw.charges {
                spawn_raw_credits(
                    table,
                    cols,
                    (split, after_label, raw.columns.buy),
                    line_h,
                    icons,
                );
            }
            for row in &raw.rows {
                // Each count beside its column, and whether it is Missing.
                let mut figures = vec![row.need(), row.storage];
                if raw.columns.ships {
                    figures.push(row.ships);
                }
                figures.push(row.made);
                if raw.columns.buy {
                    figures.push(row.bought);
                }
                figures.push(row.short);
                let short_at = figures.len() - 1;
                let counts: Vec<(TableColumn, u32, bool, bool)> = cols[1..]
                    .iter()
                    .zip(figures)
                    .enumerate()
                    .map(|(at, (column, count))| {
                        let spilled =
                            cr_digits(u64::from(count)).chars().count() > raw_glyphs(*column);
                        (*column, count, at == short_at, spilled)
                    })
                    .collect();
                // The row wraps: the name part takes the Item column while it
                // fits there beside the counts; else it takes the whole first
                // line and wraps its name, and the counts move under it, still
                // under their heads. A count wider than its column moves them
                // too: it stands in full on a labeled line under the name, and
                // its cell shows [`RAW_SPILLED`].
                let spill = counts.iter().any(|(_, _, _, spilled)| *spilled);
                let mut line = spawn_raw_line(table);
                line.with_children(|parts| {
                    let mut name = parts.spawn(table_cell(&cols[0]));
                    name.entry::<Node>().and_modify(move |mut node| {
                        node.flex_basis = if spill { percent(100) } else { Val::Auto };
                        node.min_height = line_h;
                    });
                    name.insert((
                        Tooltip(row.name.clone()),
                        Pickable {
                            should_block_lower: false,
                            is_hoverable: true,
                        },
                    ));
                    name.with_children(|cell| {
                        cell.spawn(cell_icon(
                            icons.item_categories.icon(row.category),
                            row.category.tone(),
                        ));
                        cell.spawn(cell_text(&row.name, CellInkType::Body))
                            .insert(TextLayout::new(Justify::Left, LineBreak::WordBoundary));
                    });
                    if spill {
                        parts
                            .spawn((
                                Node {
                                    flex_basis: percent(100),
                                    flex_wrap: FlexWrap::Wrap,
                                    align_items: AlignItems::Center,
                                    column_gap: px(metrics::GAP_L),
                                    padding: UiRect::axes(px(metrics::PAD_X), px(0)),
                                    min_height: line_h,
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ))
                            .with_children(|spilled_line| {
                                for (column, count, danger, _) in
                                    counts.iter().filter(|(_, _, _, spilled)| *spilled)
                                {
                                    spilled_line
                                        .spawn((
                                            Node {
                                                column_gap: px(metrics::GAP_S),
                                                ..default()
                                            },
                                            Pickable::IGNORE,
                                        ))
                                        .with_children(|entry| {
                                            entry.spawn(cell_text(column.label, CellInkType::Dim));
                                            spawn_raw_count(entry, *count, *danger);
                                        });
                                }
                            });
                    }
                    parts.spawn(raw_cells(line_h)).with_children(|cells| {
                        for (column, count, danger, spilled) in &counts {
                            let mut cell = cells.spawn(table_cell(column));
                            if *spilled {
                                cell.with_child(cell_text(RAW_SPILLED, CellInkType::Body));
                            } else {
                                cell.with_children(|cell| {
                                    spawn_raw_count(cell, *count, *danger);
                                });
                            }
                        }
                    });
                });
            }
        });
}

/// Spawn a Raw row into `table`: one line at least, its parts wrapping onto
/// more lines from the row's end.
fn spawn_raw_line<'a>(table: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    let mut line = table.spawn(table_row());
    line.entry::<Node>().and_modify(|mut node| {
        node.height = Val::Auto;
        node.min_height = px(metrics::LIST_ROW_H);
        node.flex_wrap = FlexWrap::Wrap;
        node.justify_content = JustifyContent::FlexEnd;
    });
    line
}

/// The part of a Raw row that holds its count cells, one line of `line_h`.
fn raw_cells(line_h: Val) -> impl Bundle {
    (
        Node {
            flex_shrink: 0.0,
            min_height: line_h,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// Spawn the Raw table's Credits row into `table` of `cols`, over the item
/// rows: the credit mark and `Credits`, then the action's whole quote split
/// by the payer's balance, the `split` of the part it covers and the rest.
/// The covered part stands under Buy in Body ink, such as `100`, and `0`
/// while the balance is empty; the rest stands under Missing in Danger ink,
/// as a Missing count does, and the cell is blank while it is 0. A dim `-`
/// under Buy reads no quote, so no partial sum reads as a price. With no
/// Buy column, or a part wider than its column, both parts stand
/// `after_label` instead, each with its column's word, such as
/// `Buy 100  Missing 55`; parts that fit their columns move there by
/// [`place_raw_prices`] while the row wraps, the cells hidden.
fn spawn_raw_credits(
    table: &mut ChildSpawnerCommands,
    cols: &[TableColumn],
    (split, after_label, buys): (Option<(u64, u64)>, bool, bool),
    line_h: Val,
    icons: &InterfaceIcons,
) {
    // Buy is the column before Missing, the last.
    let (buy_at, missing_at) = (cols.len() - 2, cols.len() - 1);
    let mut line = spawn_raw_line(table);
    let mut placed = None;
    line.with_children(|parts| {
        let mut name = parts.spawn(table_cell(&cols[0]));
        name.entry::<Node>().and_modify(move |mut node| {
            node.flex_basis = if after_label { percent(100) } else { Val::Auto };
            node.flex_wrap = FlexWrap::Wrap;
            node.min_height = line_h;
        });
        let name_id = name.id();
        let mut labeled = None;
        name.with_children(|cell| {
            cell.spawn(cell_icon(icons.credit(), UiColorType::Accent));
            cell.spawn(cell_text("Credits", CellInkType::Body));
            if let Some((buy, missing)) = split {
                labeled = Some(spawn_raw_labeled_cr(
                    cell,
                    (buy, missing),
                    (after_label, buys),
                ));
            } else if after_label {
                // No quote prices the craft and no Buy column holds its
                // dash: the dash stands after the label.
                cell.spawn((
                    cell_text("-", CellInkType::Dim),
                    Node {
                        margin: UiRect::left(Val::Auto),
                        ..default()
                    },
                ));
            }
        });
        if after_label {
            return;
        }
        let mut cells = parts.spawn(raw_cells(line_h));
        let counts_id = cells.id();
        cells.with_children(|cells| {
            for (at, column) in cols.iter().enumerate().skip(1) {
                let mut cell = cells.spawn(table_cell(column));
                match split {
                    Some((buy, _)) if at == buy_at => {
                        cell.with_children(|cell| {
                            spawn_raw_price(cell, &cr_digits(buy), false);
                        });
                    }
                    Some((_, missing)) if at == missing_at && missing > 0 => {
                        cell.with_children(|cell| {
                            spawn_raw_price(cell, &cr_digits(missing), true);
                        });
                    }
                    None if at == buy_at => {
                        cell.with_child(cell_text("-", CellInkType::Dim));
                    }
                    _ => {}
                }
            }
        });
        placed = labeled.map(|labeled| RawPricePlace {
            name: name_id,
            counts: counts_id,
            labeled,
            wrapped_at: None,
        });
    });
    if let Some(placed) = placed {
        line.insert(placed);
    }
}

/// Spawn the Credits row's labeled parts into its name cell `parent`, after
/// the label and pushed to the row's end: the covered part, after `Buy`
/// while a market sells (`buys`), then `Missing` and the rest while it is
/// not 0, each word dim and each figure in its column's ink. With no market
/// the quote is fees alone, so no `Buy` word names it. The two parts wrap
/// apart, the second under the first, so no figure is cut. Shown while
/// `shown`; [`place_raw_prices`] shows it while the row wraps.
fn spawn_raw_labeled_cr(
    parent: &mut ChildSpawnerCommands,
    (buy, missing): (u64, u64),
    (shown, buys): (bool, bool),
) -> Entity {
    parent
        .spawn((
            Node {
                display: if shown { Display::Flex } else { Display::None },
                margin: UiRect::left(Val::Auto),
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP_L),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|group| {
            for (word, cr, danger) in [("Buy", buy, false), ("Missing", missing, true)] {
                if danger && cr == 0 {
                    continue;
                }
                group
                    .spawn((
                        Node {
                            flex_shrink: 0.0,
                            column_gap: px(metrics::GAP_S),
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|part| {
                        if danger || buys {
                            part.spawn(cell_text(word, CellInkType::Dim));
                        }
                        spawn_raw_price(part, &cr_digits(cr), danger);
                    });
            }
        })
        .id()
}

/// Spawn a Raw count into `parent`: a dim `-` for 0, else the count, in
/// Danger ink while `danger` (Missing).
fn spawn_raw_count(parent: &mut ChildSpawnerCommands, count: u32, danger: bool) {
    if count == 0 {
        parent.spawn(cell_text("-", CellInkType::Dim));
    } else if danger {
        parent.spawn((
            text_toned(
                cr_digits(u64::from(count)),
                TextRole::Body,
                UiColorType::Danger,
            ),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
    } else {
        parent.spawn(cell_text(cr_digits(u64::from(count)), CellInkType::Body));
    }
}

/// Spawn a Credits row figure, such as `270`, into `parent`, pushed to its
/// end: in Danger ink while `danger` (Missing), as [`spawn_raw_count`] draws
/// a Missing count, else in Body ink.
fn spawn_raw_price(parent: &mut ChildSpawnerCommands, price: &str, danger: bool) {
    let node = Node {
        margin: UiRect::left(Val::Auto),
        flex_shrink: 0.0,
        ..default()
    };
    if danger {
        parent.spawn((
            text_toned(price.to_string(), TextRole::Body, UiColorType::Danger),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
            node,
        ));
    } else {
        parent.spawn((cell_text(price.to_string(), CellInkType::Body), node));
    }
}

/// The Credits row whose parts fit their cells: [`place_raw_prices`] shows
/// the labeled parts after the label and hides the cells while the row
/// wraps, and undoes both once it does not.
#[derive(Component, Debug)]
pub(crate) struct RawPricePlace {
    /// The name part: the credit mark and the label.
    name: Entity,
    /// The count cells.
    counts: Entity,
    /// The labeled parts after the label, `Buy 100  Missing 55`.
    labeled: Entity,
    /// The row's width, in physical px, when its name part did not fit
    /// beside the cells, the labeled parts showed and the cells hid; `None`
    /// while the parts stand in their cells.
    wrapped_at: Option<f32>,
}

/// Show each [`RawPricePlace`]'s labeled parts after its row's label once
/// the cells wrap under the name part, and hide the cells, so the row is
/// the label and the labeled parts on a line of their own, which wrap
/// apart; once the row is wider
/// than when it wrapped, hide the labeled parts and show the cells, and
/// the next layout decides again. Only one of the two shows, so no figure
/// reads twice. The hidden cells do not change the row's width, so the row
/// does not flip back and forth. It reads this frame's layout, so the
/// switch draws one frame later.
pub(crate) fn place_raw_prices(
    mut rows: Query<(&mut RawPricePlace, &ComputedNode)>,
    nodes: Query<(&ComputedNode, &UiGlobalTransform)>,
    mut cells: Query<&mut Node>,
) {
    for (mut place, row) in &mut rows {
        let width = row.size().x;
        let (Ok((name, name_at)), Ok((counts, counts_at))) =
            (nodes.get(place.name), nodes.get(place.counts))
        else {
            continue;
        };
        if width <= 0.0 {
            continue;
        }
        let wrapped = counts_at.translation.y - counts.size().y / 2.0
            >= name_at.translation.y + name.size().y / 2.0 - 0.5;
        let shown = match place.wrapped_at {
            None if wrapped => {
                place.wrapped_at = Some(width);
                true
            }
            Some(at) if width > at + 0.5 => {
                place.wrapped_at = None;
                false
            }
            _ => continue,
        };
        for (entity, on) in [(place.labeled, shown), (place.counts, !shown)] {
            if let Ok(mut node) = cells.get_mut(entity) {
                node.display = if on { Display::Flex } else { Display::None };
            }
        }
        // The name part takes the whole line while the labeled parts show,
        // so they wrap apart within it rather than push the label out.
        if let Ok(mut node) = cells.get_mut(place.name) {
            node.flex_basis = if shown { percent(100) } else { Val::Auto };
        }
    }
}

/// The unit after the Cost figure: `cr`, then each non-zero part of the
/// split, `fees` then `buy`, so `2 cr, fees 2` shows where a lone part goes.
pub(crate) fn cost_unit(fee_cr: u64, buy_cr: u64) -> String {
    let mut unit = "cr".to_string();
    for (word, part) in [("fees", fee_cr), ("buy", buy_cr)] {
        if part > 0 {
            unit.push_str(&format!(", {word} {}", cr_digits(part)));
        }
    }
    unit
}

/// Put both totals on the same right edge, including an unquoted dash.
fn spawn_card_foot(foot: &mut ChildSpawnerCommands, plan: &CardPlanType) {
    let (time, cost, tone) = match plan {
        CardPlanType::Ready { secs, cost_cr, .. } => (
            duration_text(*secs),
            format!("{} cr", cr_digits(*cost_cr)),
            TextRole::Value.tone(),
        ),
        CardPlanType::Blocked { .. } => {
            ("-".to_string(), "-".to_string(), UiColorType::TextSecondary)
        }
    };
    spawn_kv(foot, "Total time", text_toned(time, TextRole::Value, tone));
    spawn_kv(
        foot,
        "Total cost",
        (
            Name::new(CRAFT_COST),
            text_toned(cost, TextRole::Value, tone),
        ),
    );
}

/// The Cost figure of `cost`, the fees and the buys: red while the action
/// does not take it now and it is above 0, `-` while no quote prices every
/// unit. A Cost of 0 stays neutral while a gate other than credits, such as
/// room, refuses the action.
pub(crate) fn cost_value(cost: Option<(u64, u64)>, actionable: bool) -> impl Bundle {
    match cost {
        Some((fee_cr, buy_cr)) => {
            let tone = if actionable || fee_cr + buy_cr == 0 {
                UiColorType::Text
            } else {
                UiColorType::Danger
            };
            value_unit_toned(cr_digits(fee_cr + buy_cr), &cost_unit(fee_cr, buy_cr), tone)
        }
        None => value_unit_toned("-".to_string(), "", UiColorType::TextSecondary),
    }
}

/// The containers the view fills, in one set.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CraftParts<'w, 's> {
    head: Query<'w, 's, Entity, With<CraftHead>>,
    scroll: Query<'w, 's, Entity, With<RecipesScroll>>,
    jobs: Query<'w, 's, Entity, With<JobRows>>,
    job_head: Query<'w, 's, Entity, With<JobHead>>,
    card: Query<'w, 's, Entity, With<CardHead>>,
    recipe: Query<'w, 's, Entity, With<CardRecipe>>,
    steps: Query<'w, 's, Entity, With<CardSteps>>,
    foot: Query<'w, 's, Entity, With<CardFoot>>,
    line: Query<'w, 's, &'static mut Node, With<CraftAmountLine>>,
    job_panel: Query<'w, 's, &'static mut Node, (With<JobPanel>, Without<CraftAmountLine>)>,
}

/// Fill the Craft column's head and list, the queue rows and the Craft
/// panel from the recipes and the player ship, rebuilding each only when
/// what it shows changes. A column a new body spawned starts with nothing
/// drawn, so it fills on its first frame. A run that hides Craft builds
/// none and drops a recipe pick, so a restored one never shows.
#[expect(
    clippy::too_many_arguments,
    reason = "the catalogs, the ships, the stations and the containers"
)]
pub(crate) fn update_craft_view(
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    icons: Res<InterfaceIcons>,
    (mut runtime, mut inventory): (ResMut<CraftRuntime>, ResMut<InventoryRuntime>),
    ships: InventoryShips,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut parts: CraftParts,
    features: Option<Res<InterfaceFeatures>>,
) {
    let craft = InterfaceFeatures::shown(features.as_deref(), InterfaceFeatureType::Craft);
    if !craft && inventory.picked_recipe().is_some() {
        inventory.selected = None;
    }
    let Ok(head) = parts.head.single() else {
        runtime.view = CraftView::default();
        return;
    };
    if runtime.view.body != Some(head) {
        runtime.view = CraftView {
            body: Some(head),
            ..default()
        };
    }
    if !craft {
        return;
    }
    let (Some(items), Some(recipes)) = (items, recipes) else {
        return;
    };
    let (items_changed, recipes_changed) = (items.last_changed(), recipes.last_changed());
    let (items, recipes) = (&*items, &*recipes);
    let Some(site) = player_site(&ships, &q_player, &stations) else {
        return;
    };
    let runtime = &mut *runtime;
    let shown = shown_recipes(recipes, items, &site, inventory.filter);
    let sort = TableSort {
        column: 0,
        descending: runtime.descending,
    };
    let player_queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
    let pending_g = player_queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    runtime.most.observe(CraftMostKey {
        recipes_changed,
        items_changed,
        stocks: site.stocks.clone(),
        load_g: site.load_g,
        pending_g,
    });
    // A recipe pick lasts while its row shows; the view never picks a row
    // by itself.
    if inventory
        .picked_recipe()
        .is_some_and(|picked| !shown.iter().any(|recipe| recipe.id == *picked))
    {
        inventory.selected = None;
    }
    let picked = inventory
        .picked_recipe()
        .map(|selected| recipes.design(selected));
    runtime.max_batches = picked.map_or(0, |recipe| {
        runtime.most.most(recipes, recipe, items, &site, pending_g)
    });
    if picked.is_some() {
        runtime.batches = craft_amount(runtime.batches.max(1), runtime.max_batches).value;
    }
    runtime.ready = picked.is_some_and(|recipe| {
        runtime.batches > 0
            && runtime
                .most
                .fits(recipes, recipe, items, &site, pending_g, runtime.batches)
    });

    let rows = sorted_rows(
        shown
            .iter()
            .map(|recipe| {
                let most = runtime.most.most(recipes, recipe, items, &site, pending_g);
                let batches = if picked.is_some_and(|at| at.id == recipe.id) {
                    runtime.batches.max(1)
                } else {
                    1
                };
                let availability =
                    runtime
                        .most
                        .availability(recipes, recipe, items, &site, (batches, pending_g));
                recipe_row(recipe, items, &icons, most, availability)
            })
            .collect(),
        sort,
    );
    let table = TableView {
        rows,
        picked: inventory.picked_recipe().cloned(),
        sort,
    };
    if runtime.view.table.as_ref() != Some(&table) {
        for entity in &parts.scroll {
            commands.entity(entity).despawn_children();
            commands
                .entity(entity)
                .with_children(|scroll| spawn_table(scroll, &table, &icons));
        }
        runtime.view.table = Some(table);
    }

    let queue = player_queue.map(|queue| queue_view(queue, recipes, items, &site));
    if runtime.view.queue.as_ref() != Some(&queue) {
        for entity in &parts.jobs {
            commands.entity(entity).despawn_children();
            if let Some(queue) = &queue {
                commands
                    .entity(entity)
                    .with_children(|rows| spawn_steps(rows, queue, &icons));
            }
        }
        for entity in &parts.job_head {
            commands.entity(entity).despawn_children();
            commands.entity(entity).with_children(spawn_job_head);
        }
        let display = if queue.as_ref().is_some_and(|queue| !queue.steps.is_empty()) {
            Display::Flex
        } else {
            Display::None
        };
        for mut node in &mut parts.job_panel {
            if node.display != display {
                node.display = display;
            }
        }
        runtime.view.queue = Some(queue);
    }

    // At `0 / 0` the card shows one batch, so the chain reads what one
    // takes, never `x0`.
    let ship_name = ships.name_or(site.ship, "Your ship");
    let card = picked.map(|recipe| {
        let batches = runtime.batches.max(1);
        let availability =
            runtime
                .most
                .availability(recipes, recipe, items, &site, (batches, pending_g));
        card_view(
            recipes,
            recipe,
            items,
            &site,
            (batches, pending_g, availability),
            &ship_name,
            &icons,
        )
    });
    if runtime.view.card.as_ref() != Some(&card) {
        for entity in &parts.card {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands.entity(entity).with_children(|head| {
                    spawn_item_head(head, &card.head, TextRole::Title, metrics::DETAIL_ICON);
                });
            }
        }
        for entity in &parts.recipe {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands
                    .entity(entity)
                    .with_children(|block| spawn_card_recipe(block, &card.recipe));
            }
        }
        for entity in &parts.steps {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands.entity(entity).with_children(|block| {
                    spawn_card_plan(block, &card.plan, &icons);
                });
            }
        }
        for entity in &parts.foot {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands
                    .entity(entity)
                    .with_children(|foot| spawn_card_foot(foot, &card.plan));
            }
        }
        let display = if card.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        for mut node in &mut parts.line {
            if node.display != display {
                node.display = display;
            }
        }
        runtime.view.card = Some(card);
    }
}

/// Write the front step's time-left bar, the queue's time left, the amount
/// row and the Craft gate in place, so a drag keeps its slider. The amount
/// is written only on a difference, so it does not fight a drag.
#[expect(
    clippy::too_many_arguments,
    reason = "the catalogs, the ships, the stations and the parts written in place"
)]
pub(crate) fn sync_craft_view(
    mut commands: Commands,
    recipes: Option<Res<GameRecipes>>,
    (runtime, inventory): (Res<CraftRuntime>, Res<InventoryRuntime>),
    ships: InventoryShips,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut q_field: Query<(&JobFieldType, Option<&mut Text>, Option<&mut TimeBar>)>,
    mut q_amount: Query<(Entity, &mut Amount), With<CraftBatchAmount>>,
    q_children: Query<&Children>,
    q_focused: Query<(), (With<AmountField>, With<TextFieldFocused>)>,
    mut q_make: Query<&mut VerbGate, With<CraftStartButton>>,
) {
    let Some(recipes) = recipes.as_deref() else {
        return;
    };
    let Some(site) = player_site(&ships, &q_player, &stations) else {
        return;
    };
    let queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
    let left = queue.map_or_else(
        || "-".to_string(),
        |queue| duration_text(queue.remaining_secs(recipes)),
    );
    let run = queue
        .and_then(|queue| queue.steps.first())
        .map_or_else(TimeBar::default, |front| {
            let design = recipes.design(&front.recipe);
            TimeBar {
                progress: front.progress(design),
                left_secs: Some(front.remaining_secs(design)),
            }
        });
    for (field, text, run_bar) in &mut q_field {
        match (field, text, run_bar) {
            (JobFieldType::Left, Some(mut text), _) if text.0 != left => text.0.clone_from(&left),
            (JobFieldType::Run, _, Some(mut run_bar)) => {
                run_bar.set_if_neq(run);
            }
            _ => {}
        }
    }
    let picked = inventory
        .picked_recipe()
        .and_then(|selected| recipes.get(selected));
    for (row, mut amount) in &mut q_amount {
        if picked.is_some() {
            let wanted = craft_amount(runtime.batches, runtime.max_batches);
            if *amount != wanted {
                *amount = wanted;
            }
        } else {
            for part in q_children.iter_descendants(row) {
                if q_focused.contains(part) {
                    commands.entity(part).remove::<TextFieldFocused>();
                }
            }
        }
    }
    // `ready` is this frame's `craft_fits`: false with no recipe picked.
    let gate = craft_gate(runtime.ready);
    for mut make in &mut q_make {
        make.set_if_neq(gate.clone());
    }
}

/// The batch amount row for `batches` of the [`craft_most`] `max`:
/// from 1 to `max`, or `0 / 0`, a short row, when `max` is 0.
pub(crate) fn craft_amount(batches: u32, max: u32) -> Amount {
    if max == 0 {
        Amount {
            value: 0,
            min: 1,
            max: 0,
        }
    } else {
        Amount {
            value: batches.clamp(1, max),
            min: 1,
            max,
        }
    }
}

/// Take a move of the amount row as the batch count. The row clamps it from
/// 1 to the [`craft_most`], and the kit row ticks.
fn on_craft_amount(changed: On<AmountChanged>, mut runtime: ResMut<CraftRuntime>) {
    let batches = craft_amount(changed.value, runtime.max_batches).value;
    if runtime.batches != batches {
        runtime.batches = batches;
    }
}

/// Start the amount row's count of the picked recipe. A disabled Craft
/// starts nothing; the button widget drops a press on it, and
/// [`start_craft`] reads the gate live, so it also drops an `Activate`
/// triggered directly.
fn on_craft_start(
    _activate: On<Activate>,
    recipes: Option<Res<GameRecipes>>,
    (ships, q_player, stations): (InventoryShips, PlayerCraftQuery, CraftStations),
    (runtime, inventory): (Res<CraftRuntime>, Res<InventoryRuntime>),
    mut starts: MessageWriter<CraftStartCommand>,
) {
    let (Some(recipes), Some(recipe)) = (recipes.as_deref(), inventory.picked_recipe()) else {
        return;
    };
    let site = player_site(&ships, &q_player, &stations);
    start_craft(
        recipes,
        site.as_ref(),
        &q_player,
        ships.items(),
        recipe,
        Some(runtime.batches()),
        &mut starts,
    );
}

/// Craft's gate for a count whose [`craft_fits`] reads `fits`: Ready only
/// for a count that queues. A count under the most can still be refused.
fn craft_gate(fits: bool) -> VerbGate {
    if fits {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    }
}

/// Write a [`CraftStartCommand`] for `batches` batches of `recipe` while
/// they pass [`craft_fits`] against the live `site` and queue, or for its
/// [`craft_most`] with `None`, read on demand: Craft's press, a double
/// click on a recipe row (one batch) and a Shift+click (the most). No site,
/// a count that does not fit, or a most of 0 writes nothing.
/// [`apply_craft_start_commands`] plans the command once more and applies
/// that plan.
fn start_craft(
    recipes: &GameRecipes,
    site: Option<&CraftSite>,
    q_player: &PlayerCraftQuery,
    items: &GameItems,
    recipe: &RecipeDesignId,
    batches: Option<u32>,
    starts: &mut MessageWriter<CraftStartCommand>,
) {
    let (Some(site), Some(design)) = (site, recipes.get(recipe)) else {
        return;
    };
    let queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
    let pending_g = queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    let batches = match batches {
        Some(batches) => {
            craft_fits(recipes, design, items, site, pending_g, batches).then_some(batches)
        }
        None => Some(craft_most(recipes, design, items, site, pending_g)).filter(|most| *most > 0),
    };
    if let Some(batches) = batches {
        starts.write(CraftStartCommand {
            ask: CraftAskType::Recipe {
                recipe: recipe.clone(),
                batches,
            },
        });
    }
}

/// Apply each [`CraftStartCommand`]: plan it again against the live stocks,
/// take every input out of its stock and the market, pay the fees and the
/// buys to the docked partner, and push the chain onto the player ship's
/// [`ShipCraftQueue`]; or refuse it with the deny cue. Both Craft buttons
/// are disabled on the same checks, so a refusal here means the stocks
/// changed between the draw and the press.
///
/// The Craft panel's Craft plans its recipe once by [`plan_craft`], checks
/// that plan's outputs against the hold as [`craft_fits`] does, and applies
/// that same plan. The Hull catalogue's Craft plans its section's [`PartsBuild`] again from Place's
/// live sources and the live queue, so a second press for parts already
/// queued finds nothing to build and queues nothing.
///
/// One push a pass: the query does not see the steps pushed this pass, so a
/// second command would plan against a stale queue. The commands after a
/// push stay unread and apply on the next pass, against the queue it sees.
///
/// A buy moves its items out of the partner's hold and is reported on the
/// player ship as a [`ShipInventoryReport::Traded`] Buy, as the Items
/// view's Buy is; the fee is a [`CreditChangeCauseType::Craft`] change.
#[expect(
    clippy::too_many_arguments,
    reason = "the catalogs, the ships, both sites and the runtime"
)]
pub(crate) fn apply_craft_start_commands(
    mut starts: MessageReader<CraftStartCommand>,
    recipes: Option<Res<GameRecipes>>,
    sections: Option<Res<GameSections>>,
    mut ships: InventoryShips,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    place: crate::hull::StationSite,
    mut runtime: ResMut<CraftRuntime>,
    mut commands: Commands,
) {
    let Some(recipes) = recipes.as_deref() else {
        starts.clear();
        return;
    };
    while let Some(start) = starts.read().next() {
        let Some(site) = player_site(&ships, &q_player, &stations) else {
            continue;
        };
        let planned = match &start.ask {
            CraftAskType::Recipe { recipe, batches } => {
                let Some(recipe) = recipes.get(recipe) else {
                    continue;
                };
                let queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
                let pending_g =
                    queue.map_or(0, |queue| queue_pending_g(queue, recipes, ships.items()));
                // The one plan the command reads: the hold check and the
                // queue below take this plan, as `craft_fits` would.
                match plan_craft(recipes, &[(recipe, *batches)], &site.stocks) {
                    Ok(plan) => {
                        let after_g = hold_after_g(&plan, recipes, ships.items(), &site, pending_g);
                        if after_g <= site.load_g.1 {
                            Ok(plan)
                        } else {
                            Err(format!(
                                "{} refused: {batches} batches leave {after_g} g in a hold of {} g",
                                recipe.id, site.load_g.1
                            ))
                        }
                    }
                    Err(refusal) => Err(format!("{} refused: {refusal:?}", recipe.id)),
                }
            }
            CraftAskType::SectionParts { prototype } => {
                let Some(build) = sections.as_deref().and_then(|sections| {
                    section_parts_build(
                        recipes, sections, prototype, &ships, &q_player, &place, &site,
                    )
                }) else {
                    info!("apply_craft_start_commands: {prototype} may not be fitted here");
                    runtime.cue = Some(ActionOutcomeType::Refused);
                    continue;
                };
                if !build.wants() {
                    // A second catalogue Craft of parts the first one queued.
                    info!(
                        "apply_craft_start_commands: the parts of {prototype} are held or queued"
                    );
                    continue;
                }
                let queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
                let pending_g =
                    queue.map_or(0, |queue| queue_pending_g(queue, recipes, ships.items()));
                build
                    .plan(recipes, ships.items(), &site, pending_g)
                    .map_err(|refusal| format!("the parts of {prototype} refused: {refusal:?}"))
            }
        };
        match planned {
            Ok(plan) => {
                take_craft_inputs(&mut ships, &site, &plan);
                let steps = plan.steps;
                commands
                    .entity(site.ship)
                    .entry::<ShipCraftQueue>()
                    .or_default()
                    .and_modify(move |mut queue| queue.push(&steps, None));
                runtime.batches = 1;
                runtime.cue = Some(ActionOutcomeType::Done);
                return;
            }
            Err(refusal) => {
                info!("apply_craft_start_commands: {refusal}");
                runtime.cue = Some(ActionOutcomeType::Refused);
            }
        }
    }
}

/// The [`PartsBuild`] of the section `prototype` at the player's Refit
/// site: Place's sources are the controlled hull's hold and the site's
/// stock. `None` while `prototype` may not be fitted there
/// ([`SectionFitting::allows`]).
pub(crate) fn section_parts_build<'r>(
    recipes: &'r GameRecipes,
    sections: &GameSections,
    prototype: &str,
    ships: &InventoryShips,
    q_player: &PlayerCraftQuery,
    place: &crate::hull::StationSite,
    site: &CraftSite,
) -> Option<PartsBuild<'r>> {
    if !place.gate(crate::hull::StationSiteType::Refit) {
        return None;
    }
    let resolved = place.resolve(crate::hull::StationSiteType::Refit)?;
    resolved.fitting.as_deref()?.allows(prototype).ok()?;
    let offered = sections.get_section(prototype)?;
    let (_, own, ..) = ships.ship(resolved.player);
    let (stock, _) = resolved.site_stock(|at| {
        let (_, stock, _, credits) = ships.ship(at);
        Some((stock, credits))
    })?;
    let queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
    Some(parts_build(
        recipes,
        &offered.base.build.parts,
        (own, stock),
        queue,
        site,
    ))
}

/// Take what `plan` takes out of the own stocks of `site` and buy the rest
/// from its partner, and move the fees and the buys from the player ship's
/// balance to the partner's.
pub(crate) fn take_craft_inputs(ships: &mut InventoryShips, site: &CraftSite, plan: &CraftPlan) {
    let partner = site.partner;
    for take in &plan.takes {
        for (source, &count) in site.sources.iter().zip(&take.from) {
            if count == 0 {
                continue;
            }
            match source {
                CraftSourceType::Ship => ships.hold_mut(site.ship).0.remove(&take.item, count),
                CraftSourceType::Storage => ships
                    .storage_mut(partner.expect("a Storage stock is the docked partner's"))
                    .remove(&take.item, count),
                CraftSourceType::Station => ships
                    .hold_mut(partner.expect("a Station stock is the docked partner's"))
                    .0
                    .remove(&take.item, count),
                CraftSourceType::Fleet(own) => ships.hold_mut(*own).0.remove(&take.item, count),
            }
        }
        if take.bought == 0 {
            continue;
        }
        let partner = partner.expect("a buy is from the docked partner");
        let price_cr = take.bought_cr;
        ships.hold_mut(partner).0.remove(&take.item, take.bought);
        let (mut credits, mut reports) = ships.credits_mut(site.ship);
        let paid =
            credits.0 - u32::try_from(price_cr).expect("plan_craft caps buys at the balance");
        reports.change_credits(&mut credits, paid, CreditChangeCauseType::Trade);
        reports.0.push(ShipInventoryReport::Traded {
            partner,
            trade: ItemTradeType::Buy,
            item: take.item.clone(),
            count: take.bought,
            price_cr: u32::try_from(price_cr).expect("plan_craft caps buys at the balance"),
        });
        let (mut credits, mut reports) = ships.credits_mut(partner);
        let earned =
            credits.0 + u32::try_from(price_cr).expect("plan_craft caps buys at the balance");
        reports.change_credits(&mut credits, earned, CreditChangeCauseType::Trade);
    }
    if plan.fee_cr > 0 {
        let partner = partner.expect("a fee is paid at the docked station");
        let fee = u32::try_from(plan.fee_cr).expect("plan_craft caps fees at the balance");
        let (mut credits, mut reports) = ships.credits_mut(site.ship);
        let paid = credits.0 - fee;
        reports.change_credits(&mut credits, paid, CreditChangeCauseType::Craft);
        let (mut credits, mut reports) = ships.credits_mut(partner);
        let earned = credits.0 + fee;
        reports.change_credits(&mut credits, earned, CreditChangeCauseType::Craft);
    }
}

/// Wheel-scroll the [`CraftViewport`] under the pointer.
pub(crate) fn scroll_craft_recipes(
    mut wheel: MessageReader<MouseWheel>,
    q_scroll: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<CraftViewport>,
    >,
) {
    if !q_scroll
        .iter()
        .any(|(_, _, hovered)| hovered.is_some_and(Hovered::get))
    {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_scroll);
}

/// Play the cue the last start owes once the sound bank lands.
pub(crate) fn play_craft_cue(
    mut runtime: ResMut<CraftRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if bank.is_none() {
        return;
    }
    if let Some(outcome) = runtime.cue.take() {
        play_outcome_cue(&mut commands, bank.as_deref(), outcome);
    }
}

/// Drives the Craft list and panel.
pub(crate) struct CraftViewPlugin;

impl Plugin for CraftViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CraftRuntime>();
        app.add_message::<CraftStartCommand>();
        // Every view system reads the item and recipe catalogs, which land
        // only at the mod merge.
        app.configure_sets(
            Update,
            CraftViewSystems
                .run_if(resource_exists::<GameItems>)
                .run_if(resource_exists::<GameRecipes>),
        );
        app.add_systems(
            Update,
            (
                apply_craft_start_commands,
                scroll_craft_recipes,
                update_craft_view,
                sync_craft_view,
                play_craft_cue,
            )
                .chain()
                .in_set(CraftViewSystems),
        );
        // Reads the frame's Raw layout, which the UI writes in PostLayout.
        app.add_systems(
            PostUpdate,
            place_raw_prices.after(bevy::ui::UiSystems::PostLayout),
        );
    }
}

/// System set for the Craft list's and panel's per-frame work. Runs after the interface
/// builds its pane body (`InterfaceSystems`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CraftViewSystems;

#[cfg(test)]
mod tests;
