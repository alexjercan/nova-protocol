//! The Inventory pane's Craft view: the recipes that run where the player
//! ship is, its craft queue, and the card of the picked recipe.
//!
//! The view sits behind the Items and Craft switch of the Inventory pane's
//! head (`crate::inventory`); Esc returns to the Items view. The page splits
//! into the recipe panel and a side column:
//!
//! - The recipe panel's head holds the switch, the site chip (`SHIP`, or
//!   `STATION T1` with the highest tier the station's research opens) and the
//!   category filter (All, then each category a listed recipe's output is
//!   in). A filter changes the rows, never the columns.
//! - The Recipes table lists only the recipes that run where the ship is
//!   ([`runs_here`]): every ship recipe, and a station recipe only while the
//!   ship is docked at a living station that offers Craft and whose research
//!   opens the recipe. Its head counts the listed rows. Columns: Makes,
//!   Recipe (each input's icon, name and count for one batch), Time (of one
//!   batch), Tier (the recipe's chip) and Cost (the fee of a batch, dim `-`
//!   for a ship recipe or at a station the player owns).
//! - In progress, on top of the side column: the craft queue in run order,
//!   any number of steps, a step that feeds another indented under the
//!   steps before it. The front step shows its bar; a step behind it is
//!   Waiting, and a station step away from a Craft station whose research
//!   opens it shows Dock. A step the player asked for carries Cancel, disabled
//!   while what it holds would not fit the hold. The head shows Done in. A
//!   long queue scrolls under its head.
//! - The Craft panel under it: the picked recipe's head, Total time and
//!   Cost (each non-zero part of fees and buys), the amount row (field,
//!   "/ most", meter, Max) with Make, then the step chain and the Raw table.
//!   The chain is one row per step [`plan_craft`] queues, in run order like
//!   the Raw table: the first step on top, the asked step last. A row shows
//!   what the step uses, its time on the arrow, what it makes, each as the
//!   count for the batches. The Raw table runs in craft order: each input
//!   no step makes, then each made input in the order its step runs, then
//!   the item the Make asks for, last; a row shows where the units come from (one column per own stock, Hull
//!   first, then Make and Buy). Both gain rows as the batches need crafts
//!   first, so they sit under the amount row, in a part that scrolls: every
//!   part above the row keeps its height at any batch count, and Max never
//!   moves from under the pointer. The amount runs
//!   to [`batch_max`]: what the stocks, the market and the balance cover, and
//!   what the hold has room for once the queue and the Make put their outputs
//!   in it. A recipe the ship can make none of reads `0 / 0`: a short row
//!   with an empty meter, Max and Make disabled. Make is disabled while
//!   [`plan_craft`] would refuse the batches. The chain and the Raw table
//!   then show what one craft takes by [`plan_craft_short`]: a short row's
//!   Buy holds the units nothing covers, and its counts take the danger
//!   tone.
//!
//! The view writes no result line: the queue, the rows and the hold show a
//! Make and a refusal. Make and a refused Make play the outcome cue.
//!
//! Make writes a [`CraftStartCommand`]; [`apply_craft_start_commands`]
//! plans it again by [`plan_craft`], takes every input from the stocks and
//! the market, pays the fees and the buys to the docked station and pushes
//! the chain onto the [`ShipCraftQueue`]. The queue runs in `nova_ship` on
//! the game clock, which the interface holds, so a step moves only while
//! the player flies. The ship's own stock is the hold less what running
//! repair jobs hold back.
//!
//! Touch this module when changing what the Craft view shows or how a Make
//! queues a craft.

use std::collections::BTreeSet;

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::drive_wheel_scroll,
    theme::UiColorType,
    widget::{TextFieldFocused, ThemedRadius},
};

use crate::{
    icons::InterfaceIcons,
    inventory::{
        category_color, category_label, duration_text, head_row, spawn_view_switch, InventoryShips,
        FILTER_ORDER,
    },
    pane::{gated_verb, play_outcome_cue, ActionOutcomeType},
};

/// Glob-import surface: `use nova_interface::craft::prelude::*`.
pub mod prelude {
    pub use super::{
        craft_cancel_name, craft_row_name, craft_step_name, CraftRuntime, CraftStartCommand,
        CRAFT_BATCHES, CRAFT_BUTTON, CRAFT_CHAIN, CRAFT_COST, CRAFT_DONE_IN, CRAFT_FILTER_PREFIX,
        CRAFT_MAX, CRAFT_PAGE, CRAFT_RAW, CRAFT_RECIPES, CRAFT_SITE_CHIP, CRAFT_SLIDER,
        CRAFT_TIER_CHIP,
    };
}

/// The name of the Craft view's page.
pub const CRAFT_PAGE: &str = "CraftPage";
/// The name of the Recipes table.
pub const CRAFT_RECIPES: &str = "CraftRecipes";
/// The name of the Raw table.
pub const CRAFT_RAW: &str = "CraftRaw";
/// The name of the Craft panel's step chain.
pub const CRAFT_CHAIN: &str = "CraftChain";
/// The name of the head's site chip: `SHIP`, or `STATION` and the tier the
/// docked station reaches.
pub const CRAFT_SITE_CHIP: &str = "CraftSiteChip";
/// The name of a Recipes row's tier chip.
pub const CRAFT_TIER_CHIP: &str = "CraftTierChip";
/// The name of the Craft panel's Cost figure.
pub const CRAFT_COST: &str = "CraftCost";
/// The name of the In progress head's Done in figure.
pub const CRAFT_DONE_IN: &str = "CraftDoneIn";
/// The name of the Craft panel's Make verb.
pub const CRAFT_BUTTON: &str = "CraftMake";
/// The name of the batch amount row's field.
pub const CRAFT_BATCHES: &str = "CraftField";
/// The name of the batch amount row's slider.
pub const CRAFT_SLIDER: &str = "CraftSlider";
/// The name of the batch amount row's Max verb.
pub const CRAFT_MAX: &str = "CraftMax";
/// The name prefix of a category filter option; `All` or the category's
/// word follows.
pub const CRAFT_FILTER_PREFIX: &str = "CraftFilter-";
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

/// The Recipes table: the same columns under every filter.
const RECIPE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Makes", ColumnWidthType::Share(1.0)).sortable(),
    TableColumn::new("Recipe", ColumnWidthType::Share(2.0)),
    TableColumn::new("Time", ColumnWidthType::Px(64.0))
        .sortable()
        .end(),
    TableColumn::new("Tier", ColumnWidthType::Px(48.0)).sortable(),
    TableColumn::new("Cost", ColumnWidthType::Px(64.0))
        .sortable()
        .end(),
];

/// The In progress verb column: the row-size Cancel (its 6-glyph label at
/// 6 px a glyph, `PAD_X` sides and a border each side, 54 px) inside the
/// cell's `PAD_X` sides. A narrower column clips the verb's left edge, as an
/// end-held cell lays what overflows out past its start.
const CANCEL_COLUMN_PX: f32 = 72.0;

/// An In progress row: output, Count (batches done of all), run state,
/// Cancel.
const JOB_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)),
    TableColumn::new("Count", ColumnWidthType::Px(58.0)).end(),
    TableColumn::new("Run", ColumnWidthType::Px(80.0)),
    TableColumn::new("", ColumnWidthType::Px(CANCEL_COLUMN_PX)).end(),
];

/// A Raw column: its head word and width.
const fn raw_column(label: &'static str) -> TableColumn {
    TableColumn::new(label, ColumnWidthType::Px(52.0)).end()
}

/// The Raw table's columns for each set of own stock columns between
/// Hull and Make, indexed by [`RawColumnsType::index`].
const RAW_COLUMNS: [&[TableColumn]; 8] = {
    const ITEM: TableColumn = TableColumn::new("Item", ColumnWidthType::Share(1.0));
    const SHIP: TableColumn = raw_column("Hull");
    const STORAGE: TableColumn = raw_column("Storage");
    const STATION: TableColumn = raw_column("Station");
    const SHIPS: TableColumn = raw_column("Ships");
    const MAKE: TableColumn = raw_column("Make");
    const BUY: TableColumn = raw_column("Buy");
    [
        &[ITEM, SHIP, MAKE, BUY],
        &[ITEM, SHIP, STORAGE, MAKE, BUY],
        &[ITEM, SHIP, STATION, MAKE, BUY],
        &[ITEM, SHIP, STORAGE, STATION, MAKE, BUY],
        &[ITEM, SHIP, SHIPS, MAKE, BUY],
        &[ITEM, SHIP, STORAGE, SHIPS, MAKE, BUY],
        &[ITEM, SHIP, STATION, SHIPS, MAKE, BUY],
        &[ITEM, SHIP, STORAGE, STATION, SHIPS, MAKE, BUY],
    ]
};

/// The Craft view's state.
#[derive(Resource, Debug)]
pub struct CraftRuntime {
    /// The Craft view shows in place of the Items view. Set by the switch;
    /// cleared by the switch and Esc.
    pub(crate) open: bool,
    /// The cue the last Make or Cancel owes: Done for a chain queued or
    /// cancelled, Refused for a Make [`plan_craft`] refused. Taken by
    /// [`play_craft_cue`] once the sound bank lands.
    cue: Option<ActionOutcomeType>,
    /// The picked recipe; the first shown row while none is.
    pub(crate) selected: Option<RecipeDesignId>,
    /// The batch count the amount row shows, from 1 to `max_batches`; 0
    /// while `max_batches` is.
    pub(crate) batches: u32,
    /// The category the rows show; `None` shows every one.
    pub(crate) filter: Option<ItemCategoryType>,
    /// The Recipes table's sort.
    pub(crate) sort: Option<TableSort>,
    /// The amount row's top: the [`batch_max`] of the picked recipe, at most
    /// [`CRAFT_BATCHES_MAX`]; 0 when it covers none. Written each frame the
    /// view draws.
    max_batches: u32,
    /// The parts last built.
    view: CraftView,
}

impl Default for CraftRuntime {
    fn default() -> Self {
        Self {
            open: false,
            cue: None,
            selected: None,
            batches: 1,
            filter: None,
            sort: Some(TableSort::ascending(0)),
            max_batches: 0,
            view: CraftView::default(),
        }
    }
}

impl CraftRuntime {
    /// Whether the Craft view shows.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Show the Craft view.
    pub(crate) fn open(&mut self) {
        self.open = true;
    }

    /// Show the Items view. Returns whether the Craft view showed.
    pub(crate) fn close(&mut self) -> bool {
        std::mem::take(&mut self.open)
    }

    /// The picked recipe.
    pub fn selected(&self) -> Option<&RecipeDesignId> {
        self.selected.as_ref()
    }

    /// The batch count the amount row shows: 0 when the ship can make none.
    pub fn batches(&self) -> u32 {
        self.batches
    }
}

/// Start `batches` batches of `recipe` on the player ship, written by the
/// Craft panel's Make and applied by [`apply_craft_start_commands`].
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct CraftStartCommand {
    /// The recipe.
    pub recipe: RecipeDesignId,
    /// Batches to run.
    pub batches: u32,
}

/// One own stock a Make takes from, a column of the Raw table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CraftSourceType {
    /// The player ship's hold, less what running repair jobs hold back: the
    /// Hull column.
    Ship,
    /// The docked station's Storage.
    Storage,
    /// The hold of the docked station, which the player owns.
    Station,
    /// The hold of an own ship docked at the same station, or the docked
    /// own ship itself.
    Fleet(Entity),
}

/// The sets of own stock columns the Raw table draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RawColumnsType {
    storage: bool,
    station: bool,
    ships: bool,
}

impl RawColumnsType {
    /// The columns `sources` need: one per kind, every own ship in one.
    fn of(sources: &[CraftSourceType]) -> Self {
        Self {
            storage: sources.contains(&CraftSourceType::Storage),
            station: sources.contains(&CraftSourceType::Station),
            ships: sources
                .iter()
                .any(|source| matches!(source, CraftSourceType::Fleet(_))),
        }
    }

    /// The index of these columns in [`RAW_COLUMNS`].
    fn index(self) -> usize {
        usize::from(self.storage) | usize::from(self.station) << 1 | usize::from(self.ships) << 2
    }

    /// The column of `source`, counted from Hull.
    fn column(self, source: CraftSourceType) -> usize {
        match source {
            CraftSourceType::Ship => 0,
            CraftSourceType::Storage => 1,
            CraftSourceType::Station => 1 + usize::from(self.storage),
            CraftSourceType::Fleet(_) => 1 + usize::from(self.storage) + usize::from(self.station),
        }
    }

    /// The own stock columns, Hull included.
    fn count(self) -> usize {
        1 + usize::from(self.storage) + usize::from(self.station) + usize::from(self.ships)
    }
}

/// What the view's checks read off the player ship and where it is docked.
pub(crate) struct CraftSite {
    /// The player ship.
    ship: Entity,
    /// The docked partner: the station or ship whose market sells and whose
    /// balance takes the fees and the buys.
    partner: Option<Entity>,
    /// Each own stock, in [`CraftStocks::stocks`] order.
    sources: Vec<CraftSourceType>,
    /// What a Make reads.
    stocks: CraftStocks,
    /// The hold's load and capacity, in grams.
    load_g: (u64, u64),
    /// The hold's free room, which a Cancel's refund must fit.
    free_g: u32,
}

impl CraftSite {
    /// The ship is docked at a station the player owns: its recipes take no
    /// fee.
    fn owned(&self) -> bool {
        self.stocks.station.as_ref().is_some_and(|at| at.owned)
    }
}

/// The head as built.
#[derive(Clone, Debug, PartialEq)]
struct HeadView {
    /// The highest tier the station's research opens; `None` off a Craft
    /// station.
    station: Option<CraftTierType>,
    categories: Vec<ItemCategoryType>,
    filter: Option<ItemCategoryType>,
}

/// One Recipes row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RecipeRow {
    recipe: RecipeDesignId,
    /// The output, with the count one batch makes past one: `PDC round x100`.
    makes: String,
    category: ItemCategoryType,
    /// Each input: name, category, what one batch takes.
    needs: Vec<(String, ItemCategoryType, u32)>,
    /// The game seconds of one batch.
    secs: u32,
    /// The recipe's tier.
    tier: CraftTierType,
    /// The fee of one batch here; `None` for none.
    fee_cr: Option<u32>,
}

/// The Recipes table as drawn.
#[derive(Clone, Debug, PartialEq)]
struct TableView {
    rows: Vec<RecipeRow>,
    picked: Option<RecipeDesignId>,
    sort: Option<TableSort>,
}

/// What a queue step does now, as its Run cell shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StepStateType {
    /// The front step, running: its bar, written in place.
    Run,
    /// A step behind the front.
    Waiting,
    /// A station step away from a Craft station whose research opens it.
    Dock,
}

/// One In progress row as drawn; the front bar and Done in are written in
/// place.
#[derive(Clone, Debug, PartialEq)]
struct StepView {
    id: u32,
    name: String,
    category: ItemCategoryType,
    /// Steps above it that it feeds, at any depth.
    depth: usize,
    done: u32,
    queued: u32,
    state: StepStateType,
    /// `Some` on a step the player asked for: its Cancel's gate.
    cancel: Option<VerbGate>,
}

/// The In progress block as drawn.
#[derive(Clone, Debug, PartialEq)]
struct QueueView {
    ship: Entity,
    steps: Vec<StepView>,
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

/// One Raw row as drawn.
#[derive(Clone, Debug, PartialEq)]
struct RawRow {
    name: String,
    category: ItemCategoryType,
    /// Units from each own stock column, Hull first.
    from: Vec<u32>,
    made: u32,
    bought: u32,
    /// Units nothing covers: the Buy column counts them with the bought
    /// units, and the row's counts take the danger tone.
    short: u32,
}

/// The Raw table as drawn.
#[derive(Clone, Debug, PartialEq)]
struct RawView {
    columns: RawColumnsType,
    /// Each input the chain takes in craft order, then the item the Make
    /// asks for last.
    rows: Vec<RawRow>,
}

/// The Craft panel as drawn; its amount and gate are written in place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardView {
    name: String,
    /// The site's tag: `SHIP` or `STATION`.
    site: &'static str,
    /// The fee of one batch here; 0 for a ship recipe or an owned station.
    batch_fee_cr: u32,
    /// The step chain in run order, the asked step last; the asked recipe
    /// alone while [`plan_craft_short`] refuses too.
    chain: Vec<ChainStepView>,
    /// Where the inputs come from and the asked item; `None` while
    /// [`plan_craft_short`] refuses too.
    raw: Option<RawView>,
    /// Game seconds the chain runs.
    secs: f32,
    /// The fees and the buys.
    fee_cr: u64,
    buy_cr: u64,
    /// The ship's balance, which the Cost turns red past.
    own_cr: u32,
}

/// The parts of the Craft view as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CraftView {
    /// The head the parts were built into.
    body: Option<Entity>,
    head: Option<HeadView>,
    table: Option<TableView>,
    queue: Option<Option<QueueView>>,
    card: Option<Option<CardView>>,
}

/// The Craft view's page, shown while the view is open.
#[derive(Component)]
pub(crate) struct CraftPage;

/// The Craft view's head.
#[derive(Component)]
pub(crate) struct CraftHead;

/// The Recipes block's head.
#[derive(Component)]
pub(crate) struct RecipesHead;

/// The Recipes table's scrolling viewport.
#[derive(Component)]
pub(crate) struct RecipesScroll;

/// The In progress block's rows.
#[derive(Component)]
pub(crate) struct JobRows;

/// The In progress block's head.
#[derive(Component)]
pub(crate) struct JobHead;

/// A part of the queue written in place.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum JobFieldType {
    /// The time the queue has left, in the head.
    Left,
    /// The front step's bar.
    Run,
}

/// The Craft panel's rebuilt head.
#[derive(Component)]
pub(crate) struct CardHead;

/// The Craft panel's rebuilt step chain and Raw table, under the amount
/// line: their rows grow with the batches, and the part scrolls.
#[derive(Component)]
pub(crate) struct CardSteps;

/// The Craft panel's rebuilt figures: Total time and Cost.
#[derive(Component)]
pub(crate) struct CardFoot;

/// A Craft view viewport the wheel scrolls while the pointer is over it:
/// the Recipes table, the In progress rows, the chain and Raw part.
#[derive(Component)]
pub(crate) struct CraftViewport;

/// The Craft panel's amount line, shown while a recipe is picked.
#[derive(Component)]
pub(crate) struct CraftAmountLine;

/// The batch amount row.
#[derive(Component)]
pub(crate) struct CraftBatchAmount;

/// The Make verb.
#[derive(Component)]
pub(crate) struct CraftStartButton;

/// Whether `recipe` runs where the ship is, so the Recipes table lists it:
/// a ship recipe always; a station recipe only while the ship is docked at,
/// or is, a living station that offers Craft and whose research opens the
/// recipe. A missing input leaves a listed recipe at `0 / 0`.
pub(crate) fn runs_here(recipe: &RecipeDesign, site: &CraftSite) -> bool {
    recipe.runs_at(site.stocks.station.as_ref())
}

/// The highest tier the station's research opens, as the head's chip shows
/// it; `None` off a Craft station.
fn station_tier(site: &CraftSite) -> Option<CraftTierType> {
    site.stocks.station.as_ref().map(|at| at.tier)
}

/// The tone of a tier chip: the ink at T1, the accent at T2, the nav tone
/// at T3.
fn tier_tone(tier: CraftTierType) -> UiColorType {
    match tier {
        CraftTierType::T1 => UiColorType::Text,
        CraftTierType::T2 => UiColorType::Accent,
        CraftTierType::T3 => UiColorType::Nav,
    }
}

/// The categories, in filter order, the outputs of the recipes listed at
/// `site` are in.
fn craft_categories(
    recipes: &GameRecipes,
    items: &GameItems,
    site: &CraftSite,
) -> Vec<ItemCategoryType> {
    let present: BTreeSet<usize> = recipes
        .iter()
        .filter(|recipe| runs_here(recipe, site))
        .filter_map(|recipe| {
            let category = items.design(recipe.output_item()).category;
            FILTER_ORDER.iter().position(|each| *each == category)
        })
        .collect();
    present
        .into_iter()
        .map(|index| FILTER_ORDER[index])
        .collect()
}

/// The recipes the rows show at `site`: those that run there and whose
/// output is in `filter`, ship recipes first, each by id.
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
    shown.sort_by_key(|recipe| (recipe.site.fee_cr() > 0, recipe.id.clone()));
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

/// The Recipes row of `recipe` at `site`.
fn recipe_row(recipe: &RecipeDesign, items: &GameItems, site: &CraftSite) -> RecipeRow {
    let fee = recipe.site.fee_at(site.owned());
    RecipeRow {
        recipe: recipe.id.clone(),
        makes: makes_name(recipe, items),
        category: items.design(recipe.output_item()).category,
        needs: inputs_of(recipe, items, 1),
        secs: recipe.duration_secs.ceil() as u32,
        tier: recipe.tier,
        fee_cr: (fee > 0).then_some(fee),
    }
}

/// The rows in `sort` order.
fn sorted_rows(rows: Vec<RecipeRow>, sort: Option<TableSort>) -> Vec<RecipeRow> {
    let Some(sort) = sort else {
        return rows;
    };
    let keys: Vec<(i64, String)> = rows
        .iter()
        .map(|row| {
            let key = match sort.column {
                2 => i64::from(row.secs),
                3 => CraftTierType::ALL
                    .iter()
                    .position(|tier| *tier == row.tier)
                    .map_or(0, |index| index as i64),
                4 => row.fee_cr.map_or(-1, i64::from),
                _ => 0,
            };
            (key, row.makes.clone())
        })
        .collect();
    let mut taken: Vec<Option<RecipeRow>> = rows.into_iter().map(Some).collect();
    sort.order(&keys)
        .into_iter()
        .filter_map(|index| taken[index].take())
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
fn queue_pending_g(queue: &ShipCraftQueue, recipes: &GameRecipes, items: &GameItems) -> u64 {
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

/// The most batches of `recipe` the amount row offers at `site`: what
/// [`craft_max`] covers, cut to the most whose outputs still fit the hold
/// with the `pending_g` the queue owes it. A Make from the hold's own stock
/// never grows the load, as no output outweighs its inputs; one from
/// Storage, an own ship or the market does. Zero when one batch does not
/// fit.
pub(crate) fn batch_max(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    items: &GameItems,
    site: &CraftSite,
    pending_g: u64,
) -> u32 {
    let fits = |batches| {
        plan_craft(recipes, recipe, batches, &site.stocks)
            .is_ok_and(|plan| hold_after_g(&plan, recipes, items, site, pending_g) <= site.load_g.1)
    };
    let most = craft_max(recipes, recipe, &site.stocks);
    if most == 0 || !fits(1) {
        return 0;
    }
    // Past what the hold covers the load only grows with the batches, so
    // the batches that fit run from 1 up to one count.
    let (mut low, mut high) = (1, most);
    while low < high {
        let mid = (low + high).div_ceil(2);
        if fits(mid) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}

/// The items of `plan` in craft order: each input no step makes, in the
/// order the steps first take it (run order, each recipe's inputs as
/// authored), then each made input in the order its step runs. The asked
/// item, made by the last step, is not among them.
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
    let feeders = &plan.steps[..plan.steps.len().saturating_sub(1)];
    for step in feeders {
        if let Some(take) = take(recipes.design(&step.recipe).output_item()) {
            if !order.contains(&take) {
                order.push(take);
            }
        }
    }
    order
}

/// The Craft panel of `batches` batches of `recipe` at `site`, with the
/// step chain and the Raw table in craft order: where each input comes
/// from, then the output's units the Make asks for, as made, last. While
/// [`plan_craft`] refuses, the chain and the Raw table show what
/// [`plan_craft_short`] plans, with the units nothing covers.
pub(crate) fn card_view(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    items: &GameItems,
    site: &CraftSite,
    batches: u32,
) -> CardView {
    let plan = plan_craft(recipes, recipe, batches, &site.stocks)
        .or_else(|_| plan_craft_short(recipes, recipe, batches, &site.stocks))
        .ok();
    let columns = RawColumnsType::of(&site.sources);
    let (chain, raw, secs, fee_cr, buy_cr) = match &plan {
        Some(plan) => {
            let output = items.design(recipe.output_item());
            let asked = RawRow {
                name: output.name.clone(),
                category: output.category,
                from: vec![0; columns.count()],
                made: recipe.output_count().saturating_mul(batches),
                bought: 0,
                short: 0,
            };
            let inputs = craft_order(plan, recipes).into_iter().map(|take| {
                let design = items.design(&take.item);
                let mut from = vec![0; columns.count()];
                for (source, count) in site.sources.iter().zip(&take.from) {
                    from[columns.column(*source)] += count;
                }
                RawRow {
                    name: design.name.clone(),
                    category: design.category,
                    from,
                    made: take.made,
                    bought: take.bought,
                    short: take.short,
                }
            });
            let rows = inputs.chain(std::iter::once(asked)).collect();
            let chain = plan
                .steps
                .iter()
                .map(|step| chain_step(recipes.design(&step.recipe), items, step.batches))
                .collect();
            (
                chain,
                Some(RawView { columns, rows }),
                plan.secs,
                plan.fee_cr,
                plan.buy_cr,
            )
        }
        None => (
            vec![chain_step(recipe, items, batches)],
            None,
            recipe.duration_secs * batches as f32,
            u64::from(recipe.site.fee_at(site.owned())) * u64::from(batches),
            0,
        ),
    };
    CardView {
        name: makes_name(recipe, items),
        site: recipe.site.tag(),
        batch_fee_cr: recipe.site.fee_at(site.owned()),
        chain,
        raw,
        secs,
        fee_cr,
        buy_cr,
        own_cr: site.stocks.own_cr,
    }
}

/// The In progress block of `queue` at `site`.
fn queue_view(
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
type PlayerCraftQuery<'w, 's> = Query<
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
fn player_site(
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
            station: stations.site(pair.own, docked).map(|(_, at)| at),
            stocks,
            market,
            station_cr: pair.partner.map(|partner| ships.ship(partner).3),
            own_cr,
        },
        load_g: (u64::from(hold.used_g(items)), u64::from(hold.capacity_g())),
        free_g: hold.free_g(items),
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

/// Build the Craft view's page into the Inventory pane: the recipe panel
/// beside the side column of In progress over the Craft panel. The
/// reconcilers fill them.
pub(crate) fn craft_body(pane: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    let _ = icons;
    pane.spawn((
        CraftPage,
        Name::new(CRAFT_PAGE),
        Node {
            display: Display::None,
            ..page_split()
        },
    ))
    .with_children(|split| {
        split
            .spawn((
                Name::new("CraftRecipePanel"),
                page_panel(Val::Auto, Overflow::clip()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    CraftHead,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.0,
                        ..default()
                    },
                ));
                panel
                    .spawn(Node {
                        flex_grow: 1.0,
                        min_height: px(0),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(metrics::GAP),
                        ..default()
                    })
                    .with_children(|section| {
                        section.spawn((
                            RecipesHead,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        section.spawn((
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
                        ));
                    });
            });
        split
            .spawn(Node {
                width: px(metrics::SIDE_PANEL_W),
                flex_shrink: 0.0,
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(metrics::GAP_L),
                ..default()
            })
            .with_children(|column| {
                // Both panels give way when the column overflows, down to
                // their heads and the amount row: a long queue and a long
                // chain scroll in their own viewports.
                let yield_to_column = |mut node: Mut<Node>| {
                    node.flex_shrink = 1.0;
                    node.min_height = Val::Auto;
                };
                column
                    .spawn((Name::new("CraftProgressPanel"), side_panel(false)))
                    .entry::<Node>()
                    .and_modify(yield_to_column)
                    .entity()
                    .with_children(|panel| {
                        panel.spawn((
                            JobHead,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        panel.spawn((
                            JobRows,
                            CraftViewport,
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
                column
                    .spawn((Name::new("CraftCardPanel"), side_panel(true)))
                    .entry::<Node>()
                    .and_modify(yield_to_column)
                    .entity()
                    .with_children(|panel| {
                        panel.spawn((
                            CardHead,
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(metrics::GAP),
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        panel.spawn((
                            CardFoot,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        panel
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
                                line.spawn((
                                    CraftBatchAmount,
                                    amount_row(AmountSpec::new(CRAFT_AMOUNT)),
                                ))
                                .observe(on_craft_amount)
                                .entry::<Node>()
                                .and_modify(|mut node| {
                                    node.flex_grow = 1.0;
                                    node.min_width = px(0);
                                });
                                gated_verb(
                                    line,
                                    CRAFT_BUTTON.to_string(),
                                    ButtonSpec::control("Make").primary(),
                                    VerbGate::Disabled,
                                )
                                .insert(CraftStartButton)
                                .observe(on_craft_start);
                            });
                        panel.spawn((
                            CardSteps,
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
                        ));
                    });
            });
    });
}

/// Spawn the head: the switch, the category filter and the Where filter.
fn spawn_head(head: &mut ChildSpawnerCommands, view: &HeadView) {
    head.spawn(head_row()).with_children(|row| {
        spawn_view_switch(row, true);
        row.spawn(Node {
            width: px(metrics::GAP),
            ..default()
        });
        let (word, tone) = match view.station {
            Some(tier) => (format!("STATION {}", tier.tag()), tier_tone(tier)),
            None => ("SHIP".to_string(), UiColorType::Text),
        };
        row.spawn((Name::new(CRAFT_SITE_CHIP), tag(&word, tone)));
        row.spawn(Node {
            width: px(metrics::GAP_L),
            ..default()
        });
        row.spawn(segmented_container()).with_children(|seg| {
            let options = std::iter::once((None, "All")).chain(
                view.categories
                    .iter()
                    .map(|category| (Some(*category), category_label(*category))),
            );
            for (category, label) in options {
                let mut option = seg.spawn((
                    Name::new(format!("{CRAFT_FILTER_PREFIX}{label}")),
                    segmented_option_fit(label),
                    ButtonCueType::Owned,
                ));
                if category == view.filter {
                    option.insert(Selected);
                }
                option.observe(
                    move |_activate: On<Activate>,
                          mut runtime: ResMut<CraftRuntime>,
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

/// Spawn the Recipes table.
fn spawn_table(scroll: &mut ChildSpawnerCommands, view: &TableView, icons: &InterfaceIcons) {
    let cols = RECIPE_COLUMNS;
    scroll
        .spawn((Name::new(CRAFT_RECIPES), data_table(cols, view.sort)))
        .observe(
            |change: On<TableSortChanged>, mut runtime: ResMut<CraftRuntime>| {
                runtime.sort = Some(change.sort);
            },
        )
        .with_children(|table| {
            for row in &view.rows {
                let mut entity = table.spawn((
                    Name::new(craft_row_name(&row.recipe)),
                    table_row(),
                    ButtonCueType::Owned,
                ));
                if view.picked.as_ref() == Some(&row.recipe) {
                    entity.insert(Selected);
                }
                let recipe = row.recipe.clone();
                entity.observe(
                    move |_activate: On<Activate>,
                          mut runtime: ResMut<CraftRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        if runtime.selected.as_ref() != Some(&recipe) {
                            runtime.selected = Some(recipe.clone());
                            runtime.batches = 1;
                            play_menu_select(&mut commands, bank.as_deref());
                        }
                    },
                );
                entity.with_children(|cells| {
                    cells.spawn(table_cell(&cols[0])).with_children(|cell| {
                        cell.spawn(cell_icon(
                            icons.category(row.category),
                            category_color(row.category),
                        ));
                        cell.spawn(cell_text(row.makes.clone(), CellInkType::Body));
                    });
                    cells.spawn(table_cell(&cols[1])).with_children(|cell| {
                        for (index, (name, category, count)) in row.needs.iter().enumerate() {
                            if index > 0 {
                                cell.spawn(Node {
                                    width: px(metrics::GAP),
                                    flex_shrink: 0.0,
                                    ..default()
                                });
                            }
                            cell.spawn(cell_icon(
                                icons.category(*category),
                                category_color(*category),
                            ));
                            cell.spawn(cell_text(format!("{name} x{count}"), CellInkType::Body));
                        }
                    });
                    cells.spawn(table_cell(&cols[2])).with_child((
                        value_unit_toned(row.secs.to_string(), "s", UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                    cells.spawn(table_cell(&cols[3])).with_child((
                        Name::new(CRAFT_TIER_CHIP),
                        tag(row.tier.tag(), tier_tone(row.tier)),
                    ));
                    cells
                        .spawn(table_cell(&cols[4]))
                        .with_children(|cell| match row.fee_cr {
                            Some(fee) => {
                                cell.spawn((
                                    value_unit_toned(
                                        cr_digits(u64::from(fee)),
                                        "cr",
                                        UiColorType::TextBody,
                                    ),
                                    CellInkType::Body,
                                ));
                            }
                            None => {
                                cell.spawn(cell_text("-", CellInkType::Dim));
                            }
                        });
                });
            }
        });
}

/// Spawn the In progress rows of `queue`.
fn spawn_steps(rows: &mut ChildSpawnerCommands, queue: &QueueView, icons: &InterfaceIcons) {
    let cols = JOB_COLUMNS;
    rows.spawn(data_table(cols, None)).with_children(|table| {
        for step in &queue.steps {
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
                            icons.category(step.category),
                            category_color(step.category),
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
                                cell.spawn((JobFieldType::Run, bar(0.0, UiColorType::Accent)));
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
                        let (ship, id) = (queue.ship, step.id);
                        gated_verb(cell, craft_cancel_name(id), ButtonSpec::row("Cancel"), gate)
                            .observe(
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
    });
}

/// Spawn the Craft panel's head: the recipe's output, its site and the fee
/// of a batch.
fn spawn_card(head: &mut ChildSpawnerCommands, card: &CardView) {
    spawn_block_header(head, "Craft", card.name.clone(), |slot| {
        slot.spawn(tag(card.site, UiColorType::TextSecondary));
        if card.batch_fee_cr > 0 {
            slot.spawn(value_unit_toned(
                cr_digits(u64::from(card.batch_fee_cr)),
                "cr each",
                UiColorType::TextSecondary,
            ));
        }
    });
}

/// Spawn the Craft block's step chain under the amount line, one row per
/// step; then the Raw table in craft order: one row per item the chain
/// takes, the units from each own stock, made first and bought, a dim `-`
/// for none, then the asked item's row. A short row's Buy adds the units
/// nothing covers, and its counts take the danger tone.
fn spawn_steps_and_raw(block: &mut ChildSpawnerCommands, card: &CardView, icons: &InterfaceIcons) {
    let item = |(name, category, count): &(String, ItemCategoryType, u32)| {
        (
            name.clone(),
            icons.category(*category),
            category_color(*category),
            *count,
        )
    };
    block.spawn((
        Name::new(CRAFT_CHAIN),
        recipe_chain(
            card.chain
                .iter()
                .map(|step| {
                    let (name, icon, tone, count) = item(&step.out);
                    RecipeChainStep {
                        needs: step
                            .ins
                            .iter()
                            .map(|input| {
                                let (name, icon, tone, count) = item(input);
                                RecipeNeed::count(&name, icon, tone, count)
                            })
                            .collect(),
                        over: format!("{} s", step.secs),
                        out: RecipeOut::count(&name, icon, tone, count),
                    }
                })
                .collect(),
        ),
    ));
    let Some(raw) = &card.raw else {
        return;
    };
    block.spawn(divider());
    block.spawn(block_header("Raw", ""));
    let cols = RAW_COLUMNS[raw.columns.index()];
    block
        .spawn((Name::new(CRAFT_RAW), data_table(cols, None)))
        .with_children(|table| {
            for row in &raw.rows {
                table.spawn(table_row()).with_children(|cells| {
                    cells.spawn(table_cell(&cols[0])).with_children(|cell| {
                        cell.spawn(cell_icon(
                            icons.category(row.category),
                            category_color(row.category),
                        ));
                        cell.spawn(cell_text(row.name.clone(), CellInkType::Body));
                    });
                    let buy = row.bought + row.short;
                    let counts = row.from.iter().chain([&row.made, &buy]);
                    for (column, count) in cols[1..].iter().zip(counts) {
                        let mut cell = cells.spawn(table_cell(column));
                        if *count == 0 {
                            cell.with_child(cell_text("-", CellInkType::Dim));
                        } else if row.short > 0 {
                            cell.with_child((
                                text_toned(
                                    cr_digits(u64::from(*count)),
                                    TextRole::Body,
                                    UiColorType::Danger,
                                ),
                                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                                Pickable::IGNORE,
                            ));
                        } else {
                            cell.with_child(cell_text(
                                cr_digits(u64::from(*count)),
                                CellInkType::Body,
                            ));
                        }
                    }
                });
            }
        });
}

/// The unit after the Cost figure: `cr`, then each non-zero part of the
/// split, `fees` then `buy`, so `2 cr, fees 2` shows where a lone part goes.
fn cost_unit(fee_cr: u64, buy_cr: u64) -> String {
    let mut unit = "cr".to_string();
    for (word, part) in [("fees", fee_cr), ("buy", buy_cr)] {
        if part > 0 {
            unit.push_str(&format!(", {word} {}", cr_digits(part)));
        }
    }
    unit
}

/// Spawn the Craft panel's figures: Total time and Cost (the fees and the
/// buys, red past the balance).
fn spawn_card_foot(foot: &mut ChildSpawnerCommands, card: &CardView) {
    spawn_kv(
        foot,
        "Total time",
        text(duration_text(card.secs), TextRole::Value),
    );
    let cost = card.fee_cr + card.buy_cr;
    let tone = if u64::from(card.own_cr) < cost {
        UiColorType::Danger
    } else {
        UiColorType::Text
    };
    spawn_kv(
        foot,
        "Cost",
        (
            Name::new(CRAFT_COST),
            value_unit_toned(cr_digits(cost), &cost_unit(card.fee_cr, card.buy_cr), tone),
        ),
    );
}

/// The containers the view fills, in one set.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CraftParts<'w, 's> {
    page: Query<'w, 's, &'static mut Node, With<CraftPage>>,
    head: Query<'w, 's, Entity, With<CraftHead>>,
    recipes_head: Query<'w, 's, Entity, With<RecipesHead>>,
    scroll: Query<'w, 's, Entity, With<RecipesScroll>>,
    jobs: Query<'w, 's, Entity, With<JobRows>>,
    job_head: Query<'w, 's, Entity, With<JobHead>>,
    card: Query<'w, 's, Entity, With<CardHead>>,
    steps: Query<'w, 's, Entity, With<CardSteps>>,
    foot: Query<'w, 's, Entity, With<CardFoot>>,
    line: Query<'w, 's, &'static mut Node, (With<CraftAmountLine>, Without<CraftPage>)>,
}

/// Fill the head, the Recipes table, the queue rows and the Craft panel
/// from the recipes and the player ship, rebuilding each only when what it
/// shows changes. A page a new body spawned starts with nothing drawn, so
/// it fills on its first frame. A run that hides Craft builds none.
#[expect(
    clippy::too_many_arguments,
    reason = "the catalogs, the ships, the stations and the containers"
)]
pub(crate) fn update_craft_view(
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    icons: Res<InterfaceIcons>,
    mut runtime: ResMut<CraftRuntime>,
    ships: InventoryShips,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut parts: CraftParts,
    features: Option<Res<InterfaceFeatures>>,
) {
    // A run that hides Craft has no Craft view: one left open by the last
    // run shuts, and a body the feature change respawned builds no parts.
    let craft = InterfaceFeatures::shown(features.as_deref(), InterfaceFeatureType::Craft);
    if runtime.open && !craft {
        runtime.open = false;
    }
    let Ok(head) = parts.head.single() else {
        runtime.view = CraftView::default();
        return;
    };
    let display = if runtime.open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut parts.page {
        if node.display != display {
            node.display = display;
        }
    }
    if runtime.view.body != Some(head) {
        runtime.view = CraftView {
            body: Some(head),
            ..default()
        };
    }
    if !craft {
        return;
    }
    let (Some(items), Some(recipes)) = (items.as_deref(), recipes.as_deref()) else {
        return;
    };
    let Some(site) = player_site(&ships, &q_player, &stations) else {
        return;
    };
    let runtime = &mut *runtime;
    let categories = craft_categories(recipes, items, &site);
    if runtime
        .filter
        .is_some_and(|filter| !categories.contains(&filter))
    {
        runtime.filter = None;
    }
    let shown = shown_recipes(recipes, items, &site, runtime.filter);
    let rows = sorted_rows(
        shown
            .iter()
            .map(|recipe| recipe_row(recipe, items, &site))
            .collect(),
        runtime.sort,
    );
    if !runtime
        .selected
        .as_ref()
        .is_some_and(|selected| rows.iter().any(|row| row.recipe == *selected))
    {
        runtime.selected = rows.first().map(|row| row.recipe.clone());
        runtime.batches = 1;
    }
    let picked = runtime
        .selected
        .as_ref()
        .map(|selected| recipes.design(selected));
    let player_queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
    let pending_g = player_queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    runtime.max_batches = picked.map_or(0, |recipe| {
        batch_max(recipes, recipe, items, &site, pending_g)
    });
    runtime.batches = craft_amount(runtime.batches.max(1), runtime.max_batches).value;

    let head_view = HeadView {
        station: station_tier(&site),
        categories,
        filter: runtime.filter,
    };
    if runtime.view.head.as_ref() != Some(&head_view) {
        commands.entity(head).despawn_children();
        commands
            .entity(head)
            .with_children(|head| spawn_head(head, &head_view));
        runtime.view.head = Some(head_view);
    }

    let table = TableView {
        rows,
        picked: runtime.selected.clone(),
        sort: runtime.sort,
    };
    if runtime.view.table.as_ref() != Some(&table) {
        for entity in &parts.recipes_head {
            commands.entity(entity).despawn_children();
            let count = table.rows.len().to_string();
            commands.entity(entity).with_children(|head| {
                head.spawn(block_header("Recipes", count));
            });
        }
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
            commands.entity(entity).with_children(|head| {
                spawn_block_header(head, "In progress", "", |slot| {
                    slot.spawn(head_label("Done in"));
                    slot.spawn((
                        Name::new(CRAFT_DONE_IN),
                        JobFieldType::Left,
                        text("-", TextRole::Value),
                    ));
                });
            });
        }
        runtime.view.queue = Some(queue);
    }

    // At `0 / 0` the card shows one batch, so the chain reads what one
    // takes, never `x0`.
    let card =
        picked.map(|recipe| card_view(recipes, recipe, items, &site, runtime.batches.max(1)));
    if runtime.view.card.as_ref() != Some(&card) {
        for entity in &parts.card {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands
                    .entity(entity)
                    .with_children(|head| spawn_card(head, card));
            }
        }
        for entity in &parts.steps {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands
                    .entity(entity)
                    .with_children(|block| spawn_steps_and_raw(block, card, &icons));
            }
        }
        for entity in &parts.foot {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands
                    .entity(entity)
                    .with_children(|foot| spawn_card_foot(foot, card));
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

/// Write the front step's bar, the queue's time left, the amount row and
/// the Make gate in place, so a drag keeps its slider. The amount is
/// written only on a difference, so it does not fight a drag.
#[expect(
    clippy::too_many_arguments,
    reason = "the catalogs, the ships, the stations and the parts written in place"
)]
pub(crate) fn sync_craft_view(
    mut commands: Commands,
    recipes: Option<Res<GameRecipes>>,
    runtime: Res<CraftRuntime>,
    ships: InventoryShips,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut q_field: Query<(&JobFieldType, Option<&mut Text>, Option<&mut Bar>)>,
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
        .map_or(0.0, |front| front.progress(recipes.design(&front.recipe)));
    for (field, text, bar) in &mut q_field {
        match (field, text, bar) {
            (JobFieldType::Left, Some(mut text), _) if text.0 != left => text.0.clone_from(&left),
            (JobFieldType::Run, _, Some(mut bar)) => {
                bar.set_if_neq(Bar(run));
            }
            _ => {}
        }
    }
    let picked = runtime
        .selected
        .as_ref()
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
    let gate = match picked {
        Some(recipe) if plan_craft(recipes, recipe, runtime.batches(), &site.stocks).is_ok() => {
            VerbGate::Ready
        }
        _ => VerbGate::Disabled,
    };
    for mut make in &mut q_make {
        make.set_if_neq(gate.clone());
    }
}

/// The batch amount row for `batches` of the [`batch_max`] `max`:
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
/// 1 to the [`batch_max`], and the kit row ticks.
fn on_craft_amount(changed: On<AmountChanged>, mut runtime: ResMut<CraftRuntime>) {
    let batches = craft_amount(changed.value, runtime.max_batches).value;
    if runtime.batches != batches {
        runtime.batches = batches;
    }
}

/// Start the amount row's count of the picked recipe. A disabled Make
/// starts nothing; the button widget drops a press on it, and this guard
/// reads the gate, so it also drops an `Activate` triggered directly.
fn on_craft_start(
    activate: On<Activate>,
    q_gate: Query<&VerbGate>,
    runtime: Res<CraftRuntime>,
    mut starts: MessageWriter<CraftStartCommand>,
) {
    if q_gate
        .get(activate.entity)
        .is_ok_and(|gate| *gate != VerbGate::Ready)
    {
        return;
    }
    if let Some(recipe) = runtime.selected.clone() {
        starts.write(CraftStartCommand {
            recipe,
            batches: runtime.batches(),
        });
    }
}

/// Apply each [`CraftStartCommand`]: plan it again by [`plan_craft`]
/// against the live stocks, take every input out of its stock and the
/// market, pay the fees and the buys to the docked partner, and push the
/// chain onto the player ship's [`ShipCraftQueue`]; or refuse it with the
/// deny cue. Make is disabled on the same check, so a refusal here means
/// the stocks changed between the draw and the press.
///
/// A buy moves its items out of the partner's hold and is reported on the
/// player ship as a [`ShipInventoryReport::Traded`] Buy, as the Items
/// view's Buy is; the fee is a [`CreditChangeCauseType::Craft`] change.
pub(crate) fn apply_craft_start_commands(
    mut starts: MessageReader<CraftStartCommand>,
    recipes: Option<Res<GameRecipes>>,
    mut ships: InventoryShips,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut runtime: ResMut<CraftRuntime>,
    mut commands: Commands,
) {
    let Some(recipes) = recipes.as_deref() else {
        starts.clear();
        return;
    };
    for start in starts.read() {
        let Some(site) = player_site(&ships, &q_player, &stations) else {
            continue;
        };
        let Some(recipe) = recipes.get(&start.recipe) else {
            continue;
        };
        match plan_craft(recipes, recipe, start.batches, &site.stocks) {
            Ok(plan) => {
                take_craft_inputs(&mut ships, &site, &plan);
                let steps = plan.steps;
                commands
                    .entity(site.ship)
                    .entry::<ShipCraftQueue>()
                    .or_default()
                    .and_modify(move |mut queue| queue.push(&steps));
                runtime.batches = 1;
                runtime.cue = Some(ActionOutcomeType::Done);
                // One Make a pass: the query does not see the steps pushed
                // above, so a second Make would count a stale queue.
                starts.clear();
                return;
            }
            Err(refusal) => {
                info!(
                    "apply_craft_start_commands: {} refused: {refusal:?}",
                    recipe.id
                );
                runtime.cue = Some(ActionOutcomeType::Refused);
            }
        }
    }
}

/// Take what `plan` takes out of the own stocks of `site` and buy the rest
/// from its partner, and move the fees and the buys from the player ship's
/// balance to the partner's.
fn take_craft_inputs(ships: &mut InventoryShips, site: &CraftSite, plan: &CraftPlan) {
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
        let price_cr = site.stocks.market[&take.item].price.buy_cr(take.bought);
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

/// Wheel-scroll the Craft view viewport under the pointer: the Recipes
/// table, the In progress rows or the chain and Raw part.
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

/// Drives the Craft view.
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
    }
}

/// System set for the Craft view's per-frame work. Runs after the interface
/// builds its pane body (`InterfaceSystems`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CraftViewSystems;

#[cfg(test)]
mod tests;
