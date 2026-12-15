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
//!   ([`item_card`]) and the original batch. A filter
//!   matches the output's category. Rows sort by name. No row is picked at first. A
//!   click picks a row, a double click queues one batch and a Shift+click
//!   queues the most.
//! - In progress, at the foot of the side column, at most half its height
//!   and only while the queue holds a step: the craft queue in run order,
//!   including the parts a Rebuild queued. A step that feeds another is
//!   indented. The front step shows its bar; a step behind it is Waiting,
//!   and a station step away from a living station that can craft it shows
//!   Dock. A step the player asked for carries Cancel, disabled while what
//!   it holds would not fit the hold. The head shows Done in. A long queue
//!   scrolls under its head. Inventory, Hull Catalogue and Hull Sections
//!   use the same panel ([`spawn_job_panel`]). Repair and Rebuild jobs
//!   themselves show on their sections.
//! - The Craft panel over it, in place of the item detail: the output's
//!   head box, as the item detail draws it
//!   ([`spawn_item_head`]: icon, name, the crafting ship, category tag,
//!   description, Weight and Price), then RECIPE: one row, the asked
//!   recipe's live step for the asked batches, never a second authored
//!   copy. A divider separates it from Quantity and the amount row. Total
//!   time and Total cost describe the live plan and hover its calculation
//!   ([`PlanTotals`]), or read `-` and hover the reason when it cannot run.
//!   The Craft verb spans the panel. CRAFTING PLAN scrolls: the steps that
//!   feed the asked one, nearest first, then the market purchases. A plan
//!   that cannot run shows no CRAFTING PLAN: the recipe's red counts and the
//!   totals' hover say why. Each line counts what its own step holds, buys
//!   and crafts; a unit the plan buys reads in the accent tone. Every item
//!   line hovers its card, priced as this site deals it. At `0 / 0` the
//!   blocker describes one batch; Max and Craft stay disabled. Craft and both list gestures act only on counts
//!   [`craft_fits`] passes.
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
    ecs::{
        change_detection::Tick,
        system::{RunSystemOnce, SystemParam},
    },
    input::mouse::MouseWheel,
    picking::hover::Hovered,
    prelude::*,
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
        card_facts, category_label, clear_pick_under_rows, duration_text, item_card, list_column,
        spawn_column_head, spawn_dense_cell, InventoryListColumn, InventoryListType,
        InventoryPickType, InventoryRuntime, InventoryShips,
    },
    observe::{
        CraftCardView, CraftListView, CraftRowView, CraftStepView, FactView, PlanStepView, VerbView,
    },
    pane::{gated_verb, play_outcome_cue, ActionOutcomeType},
    price::{lot_price, unit_price_row, ItemPriceType},
};

/// Glob-import surface: `use nova_interface::craft::prelude::*`.
pub mod prelude {
    pub use super::{
        craft_cancel_name, craft_row_name, craft_step_name, player_recipe_ids, run_player_craft,
        CraftAskType, CraftRuntime, CraftStartCommand, CRAFT_BATCHES, CRAFT_BUTTON, CRAFT_CHAIN,
        CRAFT_COST, CRAFT_DONE_IN, CRAFT_MAX, CRAFT_PLAN, CRAFT_RECIPE, CRAFT_RECIPES,
        CRAFT_SLIDER,
    };
}

/// The name of the Recipes table.
pub const CRAFT_RECIPES: &str = "CraftRecipes";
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
/// Cancel. The rows stand under no head, so no column has a word.
const JOB_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(58.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(80.0)),
    TableColumn::new("", ColumnWidthType::Px(CANCEL_COLUMN_PX)).end(),
];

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

    /// The Craft list, with `shown` for whether it is on screen, and the
    /// picked recipe's panel, as last built; the list is `None` before it is
    /// built.
    pub(crate) fn observe(&self, shown: bool) -> (Option<CraftListView>, Option<CraftCardView>) {
        let list = self.view.table.as_ref().map(|table| CraftListView {
            shown,
            rows: table
                .rows
                .iter()
                .map(|row| CraftRowView {
                    row: craft_row_name(&row.recipe),
                    item: row.name.clone(),
                    category: category_label(row.category),
                    count: format!("x{}", cr_digits(row.units.into())),
                    picked: table.picked.as_ref() == Some(&row.recipe),
                    facts: card_facts(&row.card),
                })
                .collect(),
            queue: self
                .view
                .queue
                .iter()
                .flatten()
                .flat_map(QueueView::observe)
                .collect(),
        });
        let card = self.view.card.iter().flatten().next().and_then(|card| {
            let verb = VerbView::gated(
                "Craft",
                CRAFT_BUTTON.to_string(),
                &craft_gate(self.ready),
                String::new(),
            )?;
            let totals = card.plan.totals();
            Some(CraftCardView {
                item: card.presentation.item.name.clone(),
                verb,
                batches: craft_amount(self.batches, self.max_batches).value,
                max_batches: self.max_batches,
                field: CRAFT_BATCHES.to_string(),
                max: CRAFT_MAX.to_string(),
                recipe: card
                    .presentation
                    .recipes
                    .iter()
                    .map(PlanStepView::of)
                    .collect(),
                plan: card.plan.rows().iter().map(PlanStepView::of).collect(),
                totals: plan_total_facts(totals.as_deref().map_err(String::as_str))
                    .iter()
                    .map(FactView::of)
                    .collect(),
                blocked: totals.err(),
            })
        });
        (list, card)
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

/// One own stock a craft takes from on confirmation.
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
    /// The player's current duration scales in either mode.
    speed: CraftSpeed,
    /// The hold's load and capacity, in grams.
    load_g: (u64, u64),
    /// The hold's free room, which a Cancel's refund must fit.
    free_g: u32,
    /// What the docked market sells each item it offers at: a buy at its
    /// quote. An item it does not offer reads at reference.
    prices: BTreeMap<ItemDesignId, ItemPriceType>,
}

impl CraftSite {
    /// What a Craft here buys `item` at; no price at an owned station, which
    /// trades nothing, and the reference where the docked market does not
    /// sell it.
    pub(crate) fn price(&self, item: &ItemDesignId) -> ItemPriceType {
        match self.prices.get(item) {
            Some(price) => *price,
            None if self.owned() => ItemPriceType::Owned,
            None => ItemPriceType::Reference,
        }
    }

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
pub(crate) struct QueueView {
    ship: Entity,
    /// One row per queued step; the Hull catalogue hides its In progress
    /// while this is empty, as the Inventory pane does.
    pub(crate) steps: Vec<StepView>,
}

impl QueueView {
    /// The In progress rows as drawn ([`spawn_steps`]), in run order.
    pub(crate) fn observe(&self) -> Vec<CraftStepView> {
        self.steps
            .iter()
            .map(|step| CraftStepView {
                row: craft_step_name(step.id),
                item: step.name.clone(),
                progress: format!("{} / {}", step.done, step.queued),
                state: match step.state {
                    StepStateType::Run => "run",
                    StepStateType::Waiting => "waiting",
                    StepStateType::Dock => "dock",
                },
                cancel: step.cancel.as_ref().and_then(|gate| {
                    VerbView::gated("Cancel", craft_cancel_name(step.id), gate, String::new())
                }),
            })
            .collect()
    }
}

/// One step chain row as drawn: what a step uses and makes for the
/// batches, and the game seconds it runs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChainStepView {
    /// Each input: name, category, units.
    ins: Vec<PlanItem>,
    /// The output: name, category, units.
    out: (String, ItemCategoryType, u32),
    out_id: ItemDesignId,
    timing: CraftTiming,
    /// Units already allocated to the step, including any public buys.
    held: Option<BTreeMap<ItemDesignId, u32>>,
    /// The units of `held` the plan buys, by item.
    bought: BTreeMap<ItemDesignId, u32>,
}

/// The Craft panel as drawn; its amount and gate are written in place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardView {
    /// The output's head, as the item detail draws it, with one recipe: the
    /// asked recipe's live step for the asked batches.
    presentation: TooltipCard,
    plan: CardPlanType,
}

#[derive(Clone, Debug, PartialEq)]
enum CardPlanType {
    /// The plan runs: its steps other than the asked recipe's, and its
    /// purchases.
    Ready(LivePlan),
    /// The plan cannot run: no CRAFTING PLAN shows; the recipe's red counts
    /// and the totals' hover say why.
    Blocked(CraftBlockerType),
}

impl CardPlanType {
    /// The CRAFTING PLAN's rows ([`LivePlan::rows`]); none while the plan
    /// cannot run.
    fn rows(&self) -> Vec<RecipePlanStep> {
        match self {
            Self::Ready(live) => live.rows(),
            Self::Blocked(_) => Vec::new(),
        }
    }

    /// What Total time and Total cost read: the plan's totals, or why it
    /// cannot run.
    fn totals(&self) -> Result<&PlanTotals, String> {
        match self {
            Self::Ready(live) => Ok(&live.totals),
            Self::Blocked(blocker) => Err(blocker_text(blocker)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum CraftBlockerType {
    Inputs,
    Credits(u64),
    CreditOverflow,
    CargoRoom,
    BadBatches,
    NotAtCraftStation,
}

#[derive(Clone, Debug, PartialEq)]
struct PlanItem {
    id: ItemDesignId,
    name: String,
    count: u32,
}

impl PlanItem {
    fn new(items: &GameItems, item: &ItemDesignId, count: u32) -> Self {
        let design = items.design(item);
        Self {
            id: item.clone(),
            name: design.name.clone(),
            count,
        }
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
fn inputs_of(recipe: &RecipeDesign, items: &GameItems, batches: u32) -> Vec<PlanItem> {
    recipe
        .inputs
        .iter()
        .map(|(item, count)| PlanItem::new(items, item, count.saturating_mul(batches)))
        .collect()
}

/// The credit input of a compact recipe, hovering `tip`; absent for a free
/// operation.
pub(crate) fn recipe_credit(
    credits: u64,
    tip: TooltipSheet,
    icons: &InterfaceIcons,
) -> Option<RecipePlanCredit> {
    (credits > 0).then(|| RecipePlanCredit {
        icon: icons.credit(),
        figure: cr_digits(credits),
        tip,
    })
}

/// The hover of a step's fee: the station's fee per batch times the
/// batches.
fn fee_sheet(per_batch: u64, batches: u32) -> TooltipSheet {
    let per = format!("{} cr", cr_digits(per_batch));
    TooltipSheet {
        title: "Craft fee".to_string(),
        about: "The station's fee to run this recipe here.".to_string(),
        rows: vec![
            TooltipRow::new("Fee per batch", &per),
            TooltipRow::new("Batches", cr_digits(batches.into())),
        ],
        total: Some(TooltipRow::new(
            format!("{} × {per}", cr_digits(batches.into())),
            format!(
                "{} cr",
                cr_digits(per_batch.saturating_mul(u64::from(batches)))
            ),
        )),
    }
}

/// The hover of a purchase's credits: the units, the unit price as the
/// Price fact reads it and the credits the buy pays.
pub(crate) fn purchase_sheet(
    design: &ItemDesign,
    count: u32,
    price: &ItemPriceType,
    total_cr: u64,
) -> TooltipSheet {
    let units = cr_digits(count.into());
    let mut rows = vec![TooltipRow::new("Quantity", &units)];
    rows.extend(unit_price_row("Price", design, price));
    let formula = match lot_price(design, price) {
        Some((cr, 1)) => format!("{units} × {} cr", cr_digits(cr.into())),
        Some((cr, lot)) => format!(
            "{units} / {} × {} cr, rounded up",
            cr_digits(lot.into()),
            cr_digits(cr.into())
        ),
        None => "Total".to_string(),
    };
    TooltipSheet {
        title: format!("Buy {}", design.name),
        about: String::new(),
        rows,
        total: Some(TooltipRow::new(
            formula,
            format!("{} cr", cr_digits(total_cr)),
        )),
    }
}

/// One payment of a plan's Total cost: what it pays for, its credits and,
/// for a purchase, the unit price row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlanPayment {
    /// `Buy 2 × Stone ore`, `Fee, 1 × Capacitor`.
    pub(crate) label: String,
    /// The credits it pays.
    pub(crate) cr: u64,
    /// A purchase's unit price, as the Price fact reads it.
    pub(crate) unit: Option<TooltipRow>,
}

impl PlanPayment {
    /// A fee or other payment with no unit price.
    pub(crate) fn fee(label: impl Into<String>, cr: u64) -> Self {
        Self {
            label: label.into(),
            cr,
            unit: None,
        }
    }

    /// A buy of `count` of `design` at `price` for `cr`.
    pub(crate) fn buy(design: &ItemDesign, count: u32, price: &ItemPriceType, cr: u64) -> Self {
        Self {
            label: format!("Buy {} × {}", cr_digits(count.into()), design.name),
            cr,
            unit: unit_price_row("Price", design, price),
        }
    }
}

/// The Craft row of `recipe`, which can run `most` batches now, its output
/// priced as the Craft panel prices it at `site`.
fn recipe_row(
    recipe: &RecipeDesign,
    items: &GameItems,
    (icons, site): (&InterfaceIcons, &CraftSite),
    most: u32,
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
            vec![authored_recipe(recipe, items, icons)],
            &site.price(&output.id),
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

/// One original batch, independent of supply, location, fees and research.
pub(crate) fn authored_recipe(
    recipe: &RecipeDesign,
    items: &GameItems,
    icons: &InterfaceIcons,
) -> RecipePlanStep {
    let step = chain_step(recipe, items, 1, CraftSpeed::default());
    let line = |id: &ItemDesignId, count| {
        RecipeNeed::carded(
            item_card(
                items.design(id),
                icons,
                Vec::new(),
                &ItemPriceType::Reference,
            ),
            count,
            RecipeTallyType::Count,
        )
    };
    RecipePlanStep::counted(
        step.ins
            .iter()
            .map(|input| line(&input.id, input.count))
            .collect(),
        duration_text(recipe.duration_secs),
        line(&step.out_id, step.out.2),
    )
}

fn recipe_batch(
    recipe: &RecipeDesign,
    cards: &LiveCards,
    (batches, speed): (u32, CraftSpeed),
    availability: &[RecipeTallyType],
) -> RecipePlanStep {
    let mut row = plan_step(&chain_step(recipe, cards.items, batches, speed), cards);
    for ((need, (item, _)), tally) in row.needs.iter_mut().zip(&recipe.inputs).zip(availability) {
        *need = recipe_ingredient(cards.card(item), need.need, *tally, false);
    }
    row
}

/// The item cards a live plan's lines hover: each item priced where the
/// plan runs, with its original batches.
pub(crate) struct LiveCards<'a> {
    pub(crate) items: &'a GameItems,
    pub(crate) recipes: &'a GameRecipes,
    pub(crate) icons: &'a InterfaceIcons,
    pub(crate) site: &'a CraftSite,
}

impl LiveCards<'_> {
    /// The card of `item`, priced as a craft here buys it.
    pub(crate) fn card(&self, item: &ItemDesignId) -> TooltipCard {
        crate::inventory::catalog_item_card(
            self.items.design(item),
            self.items,
            Some(self.recipes),
            self.icons,
            &self.site.price(item),
        )
    }
}

/// The ingredient line of `count` hovering `card`, without restating its
/// ratio. Show a source split only for a live operation.
pub(crate) fn recipe_ingredient(
    mut card: TooltipCard,
    count: u32,
    tally: RecipeTallyType,
    show_sources: bool,
) -> RecipeNeed {
    let mut figures = Vec::new();
    if show_sources {
        match tally {
            RecipeTallyType::Availability { buy, craft, .. } => {
                if buy > 0 {
                    figures.push(format!("Buy {buy}"));
                }
                if craft > 0 {
                    figures.push(format!("Craft {craft}"));
                }
            }
            RecipeTallyType::CountPending { queued, craft, .. } => {
                if queued > 0 {
                    figures.push(format!("Queued {queued}"));
                }
                if craft > 0 {
                    figures.push(format!("Craft {craft}"));
                }
            }
            _ => {}
        }
    }
    if !figures.is_empty() {
        card.blocks.push(TooltipBlock {
            figures,
            ..default()
        });
    }
    RecipeNeed::carded(card, count, tally)
}

/// The selected batch count colours the authored inputs without scaling the
/// recipe row. Use the planner's ask-local sources, not merged chain counts.
pub(crate) fn ingredient_availability(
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
fn chain_step(
    recipe: &RecipeDesign,
    items: &GameItems,
    batches: u32,
    speed: CraftSpeed,
) -> ChainStepView {
    let output = items.design(recipe.output_item());
    ChainStepView {
        ins: inputs_of(recipe, items, batches),
        out: (
            output.name.clone(),
            output.category,
            recipe.output_count().saturating_mul(batches),
        ),
        out_id: output.id.clone(),
        timing: speed.timing(recipe, batches, items),
        held: None,
        bought: BTreeMap::new(),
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
/// Reserve the cargo and owned Storage that Place already covers. Other
/// docked ships can supply a craft, but not a Place. Output the craft queue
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
    (own, stock, storage): (&ShipInventory, &ShipInventory, Option<&StationStorage>),
    queue: Option<&ShipCraftQueue>,
    site: &CraftSite,
) -> PartsBuild<'r> {
    let mut stocks = site.stocks.clone();
    let mut asks = Vec::new();
    let mut uncraftable = Vec::new();
    for (item, &count) in parts {
        let from_own = own.count(item).min(count);
        let from_storage = storage
            .map_or(0, |storage| storage.count(item))
            .min(count - from_own);
        let from_stock = stock.count(item).min(count - from_own - from_storage);
        // Set aside what Place takes: the hull's hold is the Ship source, the
        // site's stock is the Station source and the market, both the same
        // hold.
        for (source, column) in site.sources.iter().zip(&mut stocks.stocks) {
            let set_aside = match source {
                CraftSourceType::Ship => from_own,
                CraftSourceType::Station => from_stock,
                CraftSourceType::Storage => from_storage,
                CraftSourceType::Fleet(_) => 0,
            };
            if let Some(held) = column.get_mut(item) {
                *held = held.saturating_sub(set_aside);
            }
        }
        if let Some(offer) = stocks.market.get_mut(item) {
            offer.stock = offer.stock.saturating_sub(from_stock);
        }
        let short = count - from_own - from_storage - from_stock;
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

/// What Hull can queue now, or the real refusal without a hypothetical chain.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PartsPlanView {
    Ready(LivePlan),
    Refused(String),
}

/// A plan the player can queue now, as its rows and its totals show it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LivePlan {
    /// One row per step, in run order, each with its fees.
    pub(crate) steps: Vec<RecipePlanStep>,
    /// One row per market purchase.
    pub(crate) purchases: Vec<RecipePlanStep>,
    /// What Total time and Total cost read and explain.
    pub(crate) totals: PlanTotals,
}

/// One step of a live plan, as the Total time hover lists it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StepTime {
    /// What the step makes: `4 × Iron plate`.
    label: String,
    /// The step makes ammunition, which both craft speeds scale.
    ammo: bool,
    timing: CraftTiming,
}

/// The figures behind a live plan's Total time and Total cost.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlanTotals {
    /// The units the player asked for; `None` where the plan makes parts for
    /// something else, such as a Hull section.
    pub(crate) quantity: Option<u32>,
    /// The work the plan's parts are for, such as a Hull Place or Repair,
    /// with its seconds: it runs after the steps and has no craft speed.
    /// `None` for a plan that is the whole job, such as Inventory Craft.
    lead: Option<(String, f64)>,
    /// Every step, in run order.
    steps: Vec<StepTime>,
    /// Each payment: a purchase or a step's fee.
    payments: Vec<PlanPayment>,
    /// What the plan charges at Craft.
    pub(crate) cost_cr: u64,
}

impl PlanTotals {
    /// The totals of `plan` at `site`.
    fn of(plan: &CraftPlan, recipes: &GameRecipes, items: &GameItems, site: &CraftSite) -> Self {
        let mut payments: Vec<PlanPayment> = plan
            .takes
            .iter()
            .filter(|take| take.bought > 0)
            .map(|take| {
                PlanPayment::buy(
                    items.design(&take.item),
                    take.bought,
                    &site.price(&take.item),
                    take.bought_cr,
                )
            })
            .collect();
        let steps = plan
            .steps
            .iter()
            .map(|step| {
                let recipe = recipes.design(&step.recipe);
                let output = items.design(recipe.output_item());
                let label = format!(
                    "{} × {}",
                    recipe.output_count().saturating_mul(step.batches),
                    output.name
                );
                let fee =
                    u64::from(recipe.fee_in(step.mode, site.owned())) * u64::from(step.batches);
                if fee > 0 {
                    payments.push(PlanPayment::fee(format!("Fee, {label}"), fee));
                }
                StepTime {
                    label,
                    ammo: output.category == ItemCategoryType::Ammo,
                    timing: site.speed.timing(recipe, step.batches, items),
                }
            })
            .collect();
        Self {
            quantity: None,
            lead: None,
            steps,
            payments,
            cost_cr: plan.cost_cr(),
        }
    }

    /// The totals of work `label` that takes `secs` and pays `payments`, with
    /// no craft step: a Place, a Repair or a Rebuild whose parts are there.
    pub(crate) fn lead(label: impl Into<String>, secs: f64, payments: Vec<PlanPayment>) -> Self {
        Self {
            quantity: None,
            lead: Some((label.into(), secs)),
            steps: Vec::new(),
            cost_cr: payments.iter().map(|payment| payment.cr).sum(),
            payments,
        }
    }

    /// These totals with `lead`'s work and payments first: what the work
    /// takes once this plan makes its parts.
    #[must_use]
    pub(crate) fn after(mut self, lead: Self) -> Self {
        self.lead = lead.lead;
        self.quantity = lead.quantity.or(self.quantity);
        self.cost_cr = self.cost_cr.saturating_add(lead.cost_cr);
        self.payments = lead.payments.into_iter().chain(self.payments).collect();
        self
    }

    /// The plan's game seconds: every step's and the lead work's, one after
    /// another.
    pub(crate) fn seconds(&self) -> f64 {
        let lead = self.lead.as_ref().map_or(0.0, |(_, secs)| *secs);
        lead + self
            .steps
            .iter()
            .map(|step| step.timing.seconds())
            .sum::<f64>()
    }

    /// The Total time hover: the lead work's time, each step's time, each
    /// craft-speed modifier the steps take, and the sum. One shared modifier
    /// over steps alone reads as the formula; steps at different speeds or
    /// after timed lead work read as their sum, never as one rate.
    pub(crate) fn time_sheet(&self) -> TooltipSheet {
        let mut rows: Vec<TooltipRow> = self.quantity.iter().map(quantity_row).collect();
        rows.extend(
            self.lead
                .iter()
                .map(|(label, secs)| TooltipRow::new(label, craft_time_text(*secs))),
        );
        rows.extend(
            self.steps
                .iter()
                .map(|step| TooltipRow::new(&step.label, craft_time_text(step.timing.seconds()))),
        );
        let mut modifiers: Vec<(bool, f64)> = Vec::new();
        for step in &self.steps {
            let modifier = (step.ammo, step.timing.scale);
            if !modifiers.contains(&modifier) {
                modifiers.push(modifier);
            }
        }
        rows.extend(
            modifiers
                .iter()
                .map(|&(ammo, scale)| speed_row(speed_label(ammo), scale)),
        );
        let total = craft_time_text(self.seconds());
        let timed_lead = self.lead.as_ref().is_some_and(|(_, secs)| *secs > 0.0);
        let label = match modifiers.as_slice() {
            [] => "Total".to_string(),
            [(_, scale)] if !timed_lead => {
                let base: f64 = self.steps.iter().map(|step| step.timing.base_secs).sum();
                format!("{} × {}", factor_text(*scale), craft_time_text(base))
            }
            _ => "Sum of steps".to_string(),
        };
        TooltipSheet {
            title: "Total time".to_string(),
            rows,
            total: Some(TooltipRow::new(label, total)),
            ..default()
        }
    }

    /// The Total cost hover: each purchase with its unit price as the Price
    /// fact reads it, each fee, and the sum.
    pub(crate) fn cost_sheet(&self) -> TooltipSheet {
        let mut rows: Vec<TooltipRow> = self.quantity.iter().map(quantity_row).collect();
        for payment in &self.payments {
            rows.push(TooltipRow::new(
                &payment.label,
                format!("{} cr", cr_digits(payment.cr)),
            ));
            rows.extend(payment.unit.clone());
        }
        TooltipSheet {
            title: "Total cost".to_string(),
            about: if self.payments.is_empty() {
                "No purchases or fees.".to_string()
            } else {
                String::new()
            },
            rows,
            total: Some(TooltipRow::new(
                "Total",
                format!("{} cr", cr_digits(self.cost_cr)),
            )),
        }
    }
}

fn quantity_row(quantity: &u32) -> TooltipRow {
    TooltipRow::new("Quantity", quantity.to_string())
}

/// The modifier a step's time takes: ammunition compounds both speeds.
fn speed_label(ammo: bool) -> &'static str {
    if ammo {
        "Ammo craft time"
    } else {
        "Craft time"
    }
}

/// A craft-speed modifier row: `−27.6%` green when work is faster, red when
/// slower, plain at no change.
fn speed_row(label: &str, scale: f64) -> TooltipRow {
    let row = TooltipRow::new(label, change_text(scale));
    if scale < 1.0 - SCALE_EPSILON {
        row.toned(UiColorType::Nominal)
    } else if scale > 1.0 + SCALE_EPSILON {
        row.toned(UiColorType::Danger)
    } else {
        row
    }
}

/// The smallest scale difference a time hover shows.
const SCALE_EPSILON: f64 = 0.00005;

/// A percent to at most two decimals, with no trailing zeros.
fn percent_text(percent: f64) -> String {
    let fixed = format!("{percent:.2}");
    fixed
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// How far `scale` moves work time: `−27.6%`, `+5%`, `0%`.
pub(crate) fn change_text(scale: f64) -> String {
    let change = (scale - 1.0) * 100.0;
    if change.abs() < SCALE_EPSILON * 100.0 {
        "0%".to_string()
    } else if change < 0.0 {
        format!("−{}%", percent_text(-change))
    } else {
        format!("+{}%", percent_text(change))
    }
}

/// `scale` as the share of base time work takes: `72.4%`.
fn factor_text(scale: f64) -> String {
    format!("{}%", percent_text(scale * 100.0))
}

impl LivePlan {
    /// Present only the purchases and steps of the accepted transaction.
    pub(crate) fn of(
        plan: &CraftPlan,
        recipes: &GameRecipes,
        items: &GameItems,
        site: &CraftSite,
        icons: &InterfaceIcons,
    ) -> Self {
        let cards = LiveCards {
            items,
            recipes,
            icons,
            site,
        };
        let buys = plan
            .takes
            .iter()
            .filter(|take| take.bought > 0)
            .map(|take| {
                let price = site.price(&take.item);
                let mut row = RecipePlanStep::counted(
                    vec![],
                    String::new(),
                    RecipeNeed::carded(cards.card(&take.item), take.bought, RecipeTallyType::Count),
                );
                row.credit = recipe_credit(
                    take.bought_cr,
                    purchase_sheet(
                        items.design(&take.item),
                        take.bought,
                        &price,
                        take.bought_cr,
                    ),
                    icons,
                );
                row
            });
        let steps = plan.steps.iter().map(|step| {
            let recipe = recipes.design(&step.recipe);
            let mut chain = chain_step(recipe, items, step.batches, site.speed);
            chain.held = Some(step.held.clone());
            chain.bought.clone_from(&step.bought);
            let mut row = plan_step(&chain, &cards);
            let per_batch = u64::from(recipe.fee_in(step.mode, site.owned()));
            row.credit = recipe_credit(
                per_batch * u64::from(step.batches),
                fee_sheet(per_batch, step.batches),
                icons,
            );
            row
        });
        Self {
            steps: steps.collect(),
            purchases: buys.collect(),
            totals: PlanTotals::of(plan, recipes, items, site),
        }
    }

    /// The CRAFTING PLAN's rows: the steps nearest first, then the
    /// purchases.
    pub(crate) fn rows(&self) -> Vec<RecipePlanStep> {
        self.steps
            .iter()
            .rev()
            .chain(&self.purchases)
            .cloned()
            .collect()
    }
}

/// A Hull plan's CRAFTING PLAN: the steps nearest first, then the
/// purchases, as Inventory Craft lists them. Read-only: Total time and Total
/// cost stand above it ([`PartsPlanView::totals`]). A refused plan shows
/// nothing; its red recipe quantities say what is missing.
pub(crate) fn spawn_parts_plan(area: &mut ChildSpawnerCommands, plan: &PartsPlanView) {
    let PartsPlanView::Ready(plan) = plan else {
        return;
    };
    area.spawn(section_heading("Crafting plan"));
    area.spawn((
        Name::new(CRAFT_CHAIN),
        recipe_plan(plan.rows(), RecipePlanColumns::PANEL),
    ));
}

/// What a refused Hull plan says when its refusal names no cause.
pub(crate) const NO_MATERIALS: &str = "Required materials cannot be obtained.";

/// `reason`, or [`NO_MATERIALS`] for a refusal that names no cause.
pub(crate) fn refusal_text(reason: &str) -> &str {
    if reason.is_empty() {
        NO_MATERIALS
    } else {
        reason
    }
}

impl PartsPlanView {
    /// The totals of work `lead` once this plan makes its parts, or the
    /// refusal while it cannot run.
    pub(crate) fn totals(&self, lead: PlanTotals) -> Result<PlanTotals, &str> {
        match self {
            Self::Ready(plan) => Ok(plan.totals.clone().after(lead)),
            Self::Refused(reason) => Err(refusal_text(reason)),
        }
    }
}

/// Total time and Total cost of a live plan, each hovering its calculation;
/// `-` with the reason on hover while the plan cannot run, never a zero.
pub(crate) fn plan_total_facts(totals: Result<&PlanTotals, &str>) -> [ItemFact; 2] {
    match totals {
        Ok(totals) => [
            ItemFact::new("Total time", craft_time_text(totals.seconds()), "")
                .tip(totals.time_sheet()),
            ItemFact::new("Total cost", cr_digits(totals.cost_cr), "cr")
                .credit()
                .tip(totals.cost_sheet()),
        ],
        Err(reason) => [
            ItemFact::new("Total time", "-", "")
                .toned(UiColorType::TextSecondary)
                .tip(TooltipSheet::note("Total time", reason)),
            ItemFact::new("Total cost", "-", "")
                .toned(UiColorType::TextSecondary)
                .tip(TooltipSheet::note("Total cost", reason)),
        ],
    }
}

/// Spawn the [`plan_total_facts`] of `totals`; `cost_mark` goes on the cost
/// figure.
pub(crate) fn spawn_plan_totals(
    area: &mut ChildSpawnerCommands,
    totals: Result<&PlanTotals, &str>,
    cost_mark: impl Bundle,
) {
    let [time, cost] = plan_total_facts(totals);
    spawn_fact(area, &time, ());
    spawn_fact(area, &cost, cost_mark);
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
}

/// Every value [`parts_build`] and [`PartsBuild::plan`] read off a craft
/// site and its queue, so a catalogue that compares two keys knows the
/// planning inputs are the same: the site's identity and sources, each
/// own stock (the hold less what repairs hold back, Storage, an owned
/// station's hold, own docked ships), the market's prices and stocks, the
/// station's recipes, tier and ownership (fees), both balances, the hold's
/// load and capacity, and each queue step's recipe and unmade output past
/// what it owes the steps it feeds. A step's elapsed time is left out: no
/// plan reads it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartsPlanKey {
    ship: Entity,
    partner: Option<Entity>,
    sources: Vec<CraftSourceType>,
    stocks: CraftStocks,
    speed: CraftSpeed,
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
            speed: self.speed,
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

/// Show the accepted plan or the reason these batches cannot queue.
fn card_plan(
    recipes: &GameRecipes,
    (recipe, batches): (&RecipeDesign, u32),
    items: &GameItems,
    site: &CraftSite,
    (pending_g, icons): (u64, &InterfaceIcons),
) -> (CardPlanType, Option<RecipePlanStep>) {
    let asks = [(recipe, batches)];
    let reason = match plan_craft(recipes, &asks, &site.stocks) {
        Ok(plan) if hold_after_g(&plan, recipes, items, site, pending_g) <= site.load_g.1 => {
            let mut live = LivePlan::of(&plan, recipes, items, site, icons);
            let asked = plan
                .steps
                .iter()
                .position(|step| step.recipe == recipe.id)
                .expect("a ready plan runs the asked recipe");
            let main = live.steps.remove(asked);
            live.totals.quantity = Some(recipe.output_count().saturating_mul(batches));
            return (CardPlanType::Ready(live), Some(main));
        }
        Ok(_) => CraftBlockerType::CargoRoom,
        Err(CraftRefusalType::ShortInput { .. }) => CraftBlockerType::Inputs,
        Err(CraftRefusalType::ShortCredits { need, have }) => {
            CraftBlockerType::Credits(need - u64::from(have))
        }
        Err(CraftRefusalType::CreditOverflow) => CraftBlockerType::CreditOverflow,
        Err(CraftRefusalType::BadBatches) => CraftBlockerType::BadBatches,
        Err(CraftRefusalType::NotAtCraftStation) => CraftBlockerType::NotAtCraftStation,
    };
    (CardPlanType::Blocked(reason), None)
}

/// What a blocked plan's totals and plan say: the first reason it cannot
/// run.
fn blocker_text(reason: &CraftBlockerType) -> String {
    match reason {
        CraftBlockerType::Inputs => "Required materials cannot be obtained.".to_string(),
        CraftBlockerType::Credits(cr) => format!("Short {} cr", cr_digits(*cr)),
        CraftBlockerType::CreditOverflow => "Station credit balance limit".to_string(),
        CraftBlockerType::CargoRoom => "Not enough cargo room".to_string(),
        CraftBlockerType::BadBatches => "Craft batch limit".to_string(),
        CraftBlockerType::NotAtCraftStation => "Recipe cannot run here".to_string(),
    }
}

/// The selected recipe and its live plan for the requested batches. The
/// head shows one recipe: the asked step of a plan that runs, else the
/// asked batches against the stocks, short inputs red.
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
    let (plan, main) = card_plan(recipes, (recipe, batches), items, site, (pending_g, icons));
    let main = main.unwrap_or_else(|| {
        let cards = LiveCards {
            items,
            recipes,
            icons,
            site,
        };
        recipe_batch(recipe, &cards, (batches, site.speed), availability)
    });
    let mut presentation = item_card(output, icons, vec![main], &site.price(&output.id));
    presentation.item.place = ship_name.to_string();
    CardView { presentation, plan }
}

/// Project the craft queue at `site` in run order. A Rebuild's label does
/// not change how any of its craft steps draw.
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
    let mut prices = BTreeMap::new();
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
                    prices.insert(
                        item.clone(),
                        ships.item_price(pair, item, ItemTradeType::Buy),
                    );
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
        speed: stations.speed(),
        load_g: (u64::from(hold.used_g(items)), u64::from(hold.capacity_g())),
        free_g: hold.free_g(items),
        prices,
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
        card.spawn(box_rows()).with_children(|action| {
            action
                .spawn((
                    CraftAmountLine,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: px(metrics::GAP_S),
                        flex_shrink: 0.0,
                        ..default()
                    },
                ))
                .with_children(|line| {
                    line.spawn(text("Quantity", TextRole::Label));
                    line.spawn((CraftBatchAmount, amount_row(AmountSpec::new(CRAFT_AMOUNT))))
                        .observe(on_craft_amount)
                        .entry::<Node>()
                        .and_modify(|mut node| node.min_width = px(0));
                });
            action.spawn((
                CardFoot,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            gated_verb(
                action,
                CRAFT_BUTTON.to_string(),
                ButtonSpec::control("Craft").primary(),
                VerbGate::Disabled,
            )
            .insert(CraftStartButton)
            .observe(on_craft_start)
            .entry::<Node>()
            .and_modify(|mut node| node.width = percent(100));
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
/// `rows` takes [`spawn_steps`] and scrolls. The panel holds at most half
/// the column. `panel`, `head` and `rows` mark the parts for their owner.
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
fn spawn_step_row(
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

/// The lines of one chain row, for a [`recipe_plan`].
/// A step's row: each input with what the stocks hold of it, what the plan
/// buys and what an earlier step makes, and the output; each line hovers
/// its card from `cards`.
fn plan_step(step: &ChainStepView, cards: &LiveCards) -> RecipePlanStep {
    let mut row = RecipePlanStep::counted(
        step.ins
            .iter()
            .map(|input| {
                let tally = step.held.as_ref().map_or(RecipeTallyType::Count, |held| {
                    let held = held.get(&input.id).copied().unwrap_or(0);
                    let buy = step.bought.get(&input.id).copied().unwrap_or(0);
                    RecipeTallyType::Availability {
                        total: input.count,
                        have: held.saturating_sub(buy),
                        buy,
                        craft: input.count.saturating_sub(held),
                    }
                });
                recipe_ingredient(cards.card(&input.id), input.count, tally, false)
            })
            .collect(),
        craft_time_text(step.timing.seconds()),
        RecipeNeed::carded(cards.card(&step.out_id), step.out.2, RecipeTallyType::Count),
    );
    row.time_tip = Some(craft_time_tip(
        step.timing,
        step.out.1 == ItemCategoryType::Ammo,
    ));
    row
}

/// The Craft panel's CRAFTING PLAN: the steps that feed the asked recipe,
/// nearest first, then the purchases. A plan that cannot run shows none:
/// the recipe's red counts and the totals' hover say why.
fn spawn_card_plan(area: &mut ChildSpawnerCommands, card: &CardView) {
    if let CardPlanType::Blocked(_) = card.plan {
        return;
    }
    let rows = card.plan.rows();
    if !rows.is_empty() {
        area.spawn(section_heading("Crafting plan"));
    }
    area.spawn((
        Name::new(CRAFT_CHAIN),
        recipe_plan(rows, RecipePlanColumns::PANEL),
    ));
}

/// Total time and Total cost of the live plan, or `-` with the reason.
fn spawn_card_foot(foot: &mut ChildSpawnerCommands, plan: &CardPlanType) {
    let totals = plan.totals();
    spawn_plan_totals(
        foot,
        totals.as_deref().map_err(String::as_str),
        Name::new(CRAFT_COST),
    );
}

/// Live work durations show fractional seconds; countdowns still round up.
pub(crate) fn craft_time_text(secs: f64) -> String {
    if secs > 0.0 && secs < 0.005 {
        return format!("{secs:.2e} s");
    }
    let fixed = format!("{secs:.2}");
    format!("{} s", fixed.trim_end_matches('0').trim_end_matches('.'))
}

/// The `Crafting time` hover of one live step: its base time, the
/// craft-speed modifier it takes, and the time it runs. `ammo` names the
/// modifier for ammunition, which compounds both speeds.
pub(crate) fn craft_time_tip(timing: CraftTiming, ammo: bool) -> TooltipSheet {
    TooltipSheet {
        title: "Crafting time".to_string(),
        rows: vec![
            TooltipRow::new("Base time", craft_time_text(timing.base_secs)),
            speed_row(speed_label(ammo), timing.scale),
        ],
        total: Some(TooltipRow::new(
            format!(
                "{} × {}",
                factor_text(timing.scale),
                craft_time_text(timing.base_secs)
            ),
            craft_time_text(timing.seconds()),
        )),
        ..default()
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
                recipe_row(recipe, items, (&icons, &site), most)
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
                    spawn_item_presentation(
                        head,
                        &card.presentation,
                        (TextRole::Title, metrics::DETAIL_ICON),
                        RecipePlanColumns::PANEL,
                        Some(CRAFT_RECIPE),
                    );
                });
            }
        }
        for entity in &parts.steps {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands.entity(entity).with_children(|block| {
                    spawn_card_plan(block, card);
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
    (recipes, items): (Option<Res<GameRecipes>>, Option<Res<GameItems>>),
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
    let (Some(recipes), Some(items)) = (recipes.as_deref(), items.as_deref()) else {
        return;
    };
    let Some(site) = player_site(&ships, &q_player, &stations) else {
        return;
    };
    let queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
    let left = queue.map_or_else(
        || "-".to_string(),
        |queue| duration_text(queue.remaining_secs(recipes, site.speed, items)),
    );
    let run = queue
        .and_then(|queue| queue.steps.first())
        .map_or_else(TimeBar::default, |front| {
            let design = recipes.design(&front.recipe);
            TimeBar {
                progress: front.progress(design),
                left_secs: Some(front.remaining_secs(design, site.speed, items)),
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
pub(crate) fn apply_craft_start_commands(
    mut starts: MessageReader<CraftStartCommand>,
    mut ops: CraftStartOps,
) {
    while let Some(start) = starts.read().next() {
        match ops.apply(&start.ask) {
            Ok(true) => return,
            Ok(false) => {}
            Err(refusal) => {
                info!("apply_craft_start_commands: {refusal}");
                ops.runtime.cue = Some(ActionOutcomeType::Refused);
            }
        }
    }
}

/// List recipes the controlled hull can run at its current Craft site.
pub fn player_recipe_ids(world: &mut World) -> Vec<RecipeDesignId> {
    world
        .run_system_once(
            |recipes: Option<Res<GameRecipes>>,
             ships: InventoryShips,
             q_player: PlayerCraftQuery,
             stations: CraftStations| {
                let (Some(recipes), Some(site)) =
                    (recipes, player_site(&ships, &q_player, &stations))
                else {
                    return Vec::new();
                };
                recipes
                    .iter()
                    .filter(|recipe| runs_here(recipe, &site))
                    .map(|recipe| recipe.id.clone())
                    .collect()
            },
        )
        .unwrap_or_default()
}

/// Queue one craft through the Inventory pane's production operation.
/// Returns only after the plan has paid its inputs and written its steps.
pub fn run_player_craft(
    world: &mut World,
    recipe: RecipeDesignId,
    batches: u32,
) -> Result<(), String> {
    world
        .run_system_once_with(
            |In((recipe, batches)): In<(RecipeDesignId, u32)>, mut ops: CraftStartOps| {
                if ops.apply(&CraftAskType::Recipe { recipe, batches })? {
                    Ok(())
                } else {
                    Err("no craft was queued".to_string())
                }
            },
            (recipe, batches),
        )
        .map_err(|_| "craft is unavailable".to_string())?
}

#[derive(SystemParam)]
pub(crate) struct CraftStartOps<'w, 's> {
    recipes: Option<Res<'w, GameRecipes>>,
    sections: Option<Res<'w, GameSections>>,
    ships: InventoryShips<'w, 's>,
    q_player: PlayerCraftQuery<'w, 's>,
    stations: CraftStations<'w, 's>,
    place: crate::hull::StationSite<'w, 's>,
    runtime: ResMut<'w, CraftRuntime>,
    commands: Commands<'w, 's>,
}

impl CraftStartOps<'_, '_> {
    fn apply(&mut self, ask: &CraftAskType) -> Result<bool, String> {
        let Self {
            recipes,
            sections,
            ships,
            q_player,
            stations,
            place,
            runtime,
            commands,
        } = self;
        let recipes = recipes.as_deref().ok_or("no recipes are loaded")?;
        let site = player_site(ships, q_player, stations)
            .ok_or("no craft site for the controlled hull")?;
        let planned = match ask {
            CraftAskType::Recipe { recipe, batches } => {
                let recipe = recipes
                    .get(recipe)
                    .ok_or_else(|| format!("unknown recipe '{recipe}'"))?;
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
                    section_parts_build(recipes, sections, prototype, ships, q_player, place, &site)
                }) else {
                    return Err(format!("{prototype} may not be fitted here"));
                };
                if !build.wants() {
                    // A second catalogue Craft of parts the first one queued.
                    info!(
                        "apply_craft_start_commands: the parts of {prototype} are held or queued"
                    );
                    return Ok(false);
                }
                let queue = q_player.get(site.ship).ok().and_then(|(_, queue, _)| queue);
                let pending_g =
                    queue.map_or(0, |queue| queue_pending_g(queue, recipes, ships.items()));
                build
                    .plan(recipes, ships.items(), &site, pending_g)
                    .map_err(|refusal| format!("the parts of {prototype} refused: {refusal:?}"))
            }
        };
        let plan = planned?;
        take_craft_inputs(ships, &site, &plan);
        let steps = plan.steps;
        commands
            .entity(site.ship)
            .entry::<ShipCraftQueue>()
            .or_default()
            .and_modify(move |mut queue| queue.push(&steps, None));
        runtime.batches = 1;
        runtime.cue = Some(ActionOutcomeType::Done);
        Ok(true)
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
        (
            own,
            stock,
            resolved
                .partner
                .and_then(|(at, ..)| ships.place_storage(at)),
        ),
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
    }
}

/// System set for the Craft list's and panel's per-frame work. Runs after the interface
/// builds its pane body (`InterfaceSystems`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CraftViewSystems;

#[cfg(test)]
mod tests;
