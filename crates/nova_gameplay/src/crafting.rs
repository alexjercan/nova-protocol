//! Item recipes, craft availability, and batch planning.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use bevy::prelude::*;

use crate::{
    inventory::prelude::{GameItems, ItemCategoryType, ItemDesignId, ShipInventory},
    market::ItemPrice,
    research::prelude::{
        GameResearchTree, PlayerResearch, ResearchNodeDesignId, ResearchStatType, StationResearch,
    },
};

/// Glob-import surface: `use nova_gameplay::crafting::prelude::*`.
pub mod prelude {
    pub use super::{
        craft_batches_max, plan_craft, plan_craft_preview, plan_craft_short,
        plan_recipe_requirements, recipe_faults, recipe_making, recipe_output_faults,
        recipe_shape_faults, recipe_value_faults, ship_recipes, CraftInputSource, CraftModeType,
        CraftOffer, CraftPlan, CraftPlanStep, CraftRefusalType, CraftSpeed, CraftStationAt,
        CraftStocks, CraftTake, CraftTiming, GameRecipes, RecipeDesign, RecipeDesignId,
        RecipeOutput, RecipeRequirements, CRAFT_BATCHES_MAX,
    };
}

/// The most batches one craft may queue. Bounds the batch count a player
/// types or a Max press picks, so a step's totals stay small.
pub const CRAFT_BATCHES_MAX: u32 = 999;

/// The authored id of a recipe, namespaced like a cargo table:
/// `base/pdc_round`. A running craft job and a save name it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct RecipeDesignId(pub String);

impl RecipeDesignId {
    /// The id as authored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RecipeDesignId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for RecipeDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

/// How one queued step runs: the mode a craft picked
/// ([`RecipeDesign::mode_at`]), saved with the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CraftModeType {
    /// On the ship, free: a recipe in [`ship_recipes`]. It runs only while
    /// the recipe stays there.
    Ship,
    /// At the station: a recipe not in [`ship_recipes`] when the craft
    /// planned it. It runs only while the hull is docked at, or is, a living
    /// station that [`RecipeDesign::runs_at`]. The fee left at Craft.
    Station,
}

/// The recipes of `recipes` a player hull runs on board with the research
/// nodes `held`, the player's done and granted nodes: each recipe no node of
/// `tree` opens, and each one any node in `held` opens, regardless of depth.
pub fn ship_recipes(
    recipes: &GameRecipes,
    tree: &GameResearchTree,
    held: &BTreeSet<ResearchNodeDesignId>,
) -> BTreeSet<RecipeDesignId> {
    recipes
        .item_recipes()
        .filter(|recipe| tree.recipe_unlocked(&recipe.id, held))
        .map(|recipe| recipe.id.clone())
        .collect()
}

/// One authored recipe, for item crafting or section assembly.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RecipeDesign {
    /// Its id.
    pub id: RecipeDesignId,
    /// What one batch takes from the hold, as `(item, count)` pairs in
    /// authored order: at least one, each count above zero, no item twice.
    pub inputs: Vec<(ItemDesignId, u32)>,
    /// What one batch produces and which pane handles it.
    pub output: RecipeOutput,
    /// Game seconds per item batch. `None` means instant section assembly.
    pub duration_secs: Option<f32>,
}

/// The result of one recipe batch.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RecipeOutput {
    /// A positive quantity of an item, delivered by Craft.
    Item(ItemDesignId, u32),
    /// One section prototype, assembled by Hull.
    Section(String),
}

/// Research duration scales for player Craft and owned-station Production.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CraftSpeed {
    general: f64,
    ammo: f64,
}

impl Default for CraftSpeed {
    fn default() -> Self {
        Self {
            general: 1.0,
            ammo: 1.0,
        }
    }
}

impl CraftSpeed {
    /// Resolve each stat and its floor from the caller's held research.
    pub fn from_research(
        tree: &GameResearchTree,
        held: &BTreeSet<ResearchNodeDesignId>,
        levels: &BTreeMap<ResearchNodeDesignId, u32>,
    ) -> Self {
        Self {
            general: tree.scale(held, levels, ResearchStatType::CraftTime),
            ammo: tree.scale(held, levels, ResearchStatType::AmmoTime),
        }
    }

    /// Timing of a recipe. Only an Ammo output compounds both scales.
    pub fn timing(self, recipe: &RecipeDesign, batches: u32, items: &GameItems) -> CraftTiming {
        let scale = if items.design(recipe.output_item()).category == ItemCategoryType::Ammo {
            self.general * self.ammo
        } else {
            self.general
        };
        recipe.timing(batches, scale)
    }
}

/// Authored work and its duration scale, for a batch or a chain of batches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CraftTiming {
    /// The work in unmodified recipe seconds.
    pub base_secs: f64,
    /// Game seconds per unmodified recipe second.
    pub scale: f64,
}

impl CraftTiming {
    /// Game seconds this work takes at the current speed.
    pub fn seconds(self) -> f64 {
        self.base_secs * self.scale
    }
}

impl RecipeDesign {
    fn timing(&self, batches: u32, scale: f64) -> CraftTiming {
        CraftTiming {
            base_secs: f64::from(self.batch_secs()) * f64::from(batches),
            scale,
        }
    }

    /// Whether research at this living station permits crafting this item.
    pub fn runs_at(&self, station: &CraftStationAt) -> bool {
        self.item_output().is_some() && !station.locked_recipes.contains(&self.id)
    }

    /// The mode a step of the recipe runs in: on the ship when `ship`, the
    /// [`ship_recipes`] the player may run on board, holds it, docked or
    /// not; else at `station`, the living station the ship is docked at or
    /// is, when it [`Self::runs_at`] there. `None` when it runs in neither.
    pub fn mode_at(
        &self,
        ship: &BTreeSet<RecipeDesignId>,
        station: Option<&CraftStationAt>,
    ) -> Option<CraftModeType> {
        self.item_output()?;
        if ship.contains(&self.id) {
            Some(CraftModeType::Ship)
        } else if station.is_some_and(|station| self.runs_at(station)) {
            Some(CraftModeType::Station)
        } else {
            None
        }
    }

    /// The item and quantity delivered by Craft, if this is an item recipe.
    pub fn item_output(&self) -> Option<(&ItemDesignId, u32)> {
        match &self.output {
            RecipeOutput::Item(item, count) => Some((item, *count)),
            RecipeOutput::Section(_) => None,
        }
    }

    /// The output item. Panics if called on a section recipe.
    pub fn output_item(&self) -> &ItemDesignId {
        self.item_output().expect("Craft requires an item recipe").0
    }

    /// Units per item batch. Panics if called on a section recipe.
    pub fn output_count(&self) -> u32 {
        self.item_output().expect("Craft requires an item recipe").1
    }

    /// Game seconds per item batch. Panics if the recipe has no duration.
    pub fn batch_secs(&self) -> f32 {
        self.duration_secs.expect("Craft requires a timed recipe")
    }
}

/// The merged recipes, by id. Inserted by the mod merge.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GameRecipes(pub BTreeMap<RecipeDesignId, RecipeDesign>);

impl GameRecipes {
    /// The catalog of `recipes`; a later recipe with an id replaces an
    /// earlier one.
    pub fn new(recipes: impl IntoIterator<Item = RecipeDesign>) -> Self {
        Self(
            recipes
                .into_iter()
                .map(|recipe| (recipe.id.clone(), recipe))
                .collect(),
        )
    }

    /// The recipe `id`, if the catalog holds it.
    pub fn get(&self, id: &RecipeDesignId) -> Option<&RecipeDesign> {
        self.0.get(id)
    }

    /// The recipe `id`, for an id a save check or the pane already resolved.
    ///
    /// # Panics
    ///
    /// When no recipe has the id: a running job named a recipe the loaded
    /// content lacks, which the save check refuses first.
    pub fn design(&self, id: &RecipeDesignId) -> &RecipeDesign {
        self.get(id)
            .unwrap_or_else(|| panic!("recipe '{id}' is not in the loaded recipe catalog"))
    }

    /// Every recipe, in id order.
    pub fn iter(&self) -> impl Iterator<Item = &RecipeDesign> {
        self.0.values()
    }

    /// Smallest crafting complexity for each output with an acyclic route.
    /// Raw items and outputs with no such route have complexity zero.
    pub fn item_complexity(&self) -> BTreeMap<ItemDesignId, usize> {
        let producers: BTreeSet<_> = self.item_recipes().map(RecipeDesign::output_item).collect();
        let mut complexity = BTreeMap::<ItemDesignId, usize>::new();
        // Resolve only routes with known inputs. Cycles without a raw route
        // must not feed subsequent recipes as if they were raw inputs.
        loop {
            let mut changed = false;
            for recipe in self.item_recipes() {
                let mut max = 0;
                let known = recipe.inputs.iter().all(|(item, _)| {
                    if let Some(depth) = complexity.get(item) {
                        max = max.max(*depth);
                        true
                    } else {
                        !producers.contains(item)
                    }
                });
                if known
                    && complexity
                        .get(recipe.output_item())
                        .is_none_or(|depth| max + 1 < *depth)
                {
                    complexity.insert(recipe.output_item().clone(), max + 1);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        complexity
    }

    /// The item recipes, in recipe id order.
    pub fn item_recipes(&self) -> impl Iterator<Item = &RecipeDesign> {
        self.iter().filter(|recipe| recipe.item_output().is_some())
    }

    /// The section prototypes with assembly recipes, in recipe id order.
    pub fn section_recipes(&self) -> impl Iterator<Item = (&str, &RecipeDesign)> {
        self.iter().filter_map(|recipe| match &recipe.output {
            RecipeOutput::Section(id) => Some((id.as_str(), recipe)),
            RecipeOutput::Item(..) => None,
        })
    }

    /// The assembly recipe for a section prototype, if that section is buildable.
    pub fn section_recipe(&self, id: &str) -> Option<&RecipeDesign> {
        self.section_recipes()
            .find_map(|(section, recipe)| (section == id).then_some(recipe))
    }
}

/// Every fault of `recipe` against `items`: the
/// [`recipe_shape_faults`], then the [`recipe_value_faults`].
pub fn recipe_faults(recipe: &RecipeDesign, items: &GameItems) -> Vec<String> {
    let mut faults = recipe_shape_faults(recipe, items);
    faults.extend(recipe_value_faults(recipe, items));
    faults
}

/// The faults of `recipe` that the recipe alone causes, keyed in the
/// message by the recipe id: an empty id, no inputs, an input count of
/// zero, an input listed twice, an input that is the output, an unknown
/// input or output item, an output count of zero, and a duration that is
/// not finite or not above zero. The pack that defines the recipe owns them.
pub fn recipe_shape_faults(recipe: &RecipeDesign, items: &GameItems) -> Vec<String> {
    let id = &recipe.id;
    let mut faults = Vec::new();
    if id.0.trim().is_empty() {
        faults.push("a recipe has an empty id".to_string());
    }
    if recipe.inputs.is_empty() {
        faults.push(format!("the recipe '{id}' has no inputs"));
    }
    let output = recipe.item_output();
    let mut seen = Vec::new();
    for (input, count) in &recipe.inputs {
        if *count == 0 {
            faults.push(format!("the recipe '{id}' takes 0 of '{input}'"));
        }
        if seen.contains(&input) {
            faults.push(format!("the recipe '{id}' lists the input '{input}' twice"));
        }
        seen.push(input);
        if output.is_some_and(|(output, _)| input == output) {
            faults.push(format!("the recipe '{id}' takes its own output '{input}'"));
        }
        if items.get(input).is_none() {
            faults.push(format!(
                "the recipe '{id}' takes '{input}', which is no item"
            ));
        }
    }
    if let Some((output, count)) = output {
        if count == 0 {
            faults.push(format!("the recipe '{id}' makes 0 of '{output}'"));
        }
        if items.get(output).is_none() {
            faults.push(format!(
                "the recipe '{id}' makes '{output}', which is no item"
            ));
        }
        match recipe.duration_secs {
            Some(secs) if secs.is_finite() && secs > 0.0 => {}
            Some(secs) => faults.push(format!(
                "the recipe '{id}' runs {secs} s a batch; it must be finite and above 0"
            )),
            None => faults.push(format!("the item recipe '{id}' requires a duration")),
        }
    } else if recipe.duration_secs.is_some() {
        // TODO(20261212-090057): Timed Hull assembly jobs are not implemented. Remove
        // this rejection once timed Hull assembly jobs exist.
        faults.push(format!(
            "the section recipe '{id}' cannot specify a duration"
        ));
    }
    faults
}

/// The faults of `recipe` that the market forms, prices and masses of its
/// items cause: an unpriced input, which
/// has no ask to price a batch by; a batch whose inputs at ask are worth
/// less than its output at bid; a rule a craft-only
/// output is exempt from, since no market buys it; and an output heavier
/// than the inputs. Empty when an input or the output is no item in
/// `items`. A pack that last set one of those items can cause them as well
/// as the pack that defines the recipe.
pub fn recipe_value_faults(recipe: &RecipeDesign, items: &GameItems) -> Vec<String> {
    let id = &recipe.id;
    let Some((output, output_count)) = recipe.item_output() else {
        return Vec::new();
    };
    let Some(output_design) = items.get(output) else {
        return Vec::new();
    };
    let Some(inputs) = recipe
        .inputs
        .iter()
        .map(|(input, count)| items.get(input).map(|design| (design, *count)))
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    let mut faults = Vec::new();
    let mut priced_inputs = Vec::new();
    for (design, count) in &inputs {
        match design.reference_price() {
            Some(price) => priced_inputs.push((price, *count)),
            None => faults.push(format!(
                "the recipe '{id}' takes '{}', a craft-only item; a recipe must not take an item \
                 no market prices",
                design.id
            )),
        }
    }
    if let (Some(output_price), true) = (
        output_design.reference_price(),
        priced_inputs.len() == inputs.len(),
    ) {
        if let Some(message) = price_fault(id, output_price, output_count, &priced_inputs) {
            faults.push(message);
        }
    }
    let mass_in: u64 = inputs
        .iter()
        .map(|(design, count)| design.stack_mass_g(*count))
        .sum();
    let mass_out = output_design.stack_mass_g(output_count);
    if mass_out > mass_in {
        faults.push(format!(
            "the recipe '{id}' makes {mass_out} g from {mass_in} g of inputs; an output must not \
             weigh more than its inputs"
        ));
    }
    faults
}

/// The fault of a recipe that pays: its `inputs` (each with its count) at
/// their reference ask are worth less than `output_count` of
/// `output` at its reference bid, so buying the inputs, crafting and
/// selling the output would gain credits. `None` when a batch costs at
/// least what it sells for.
///
fn price_fault(
    id: &RecipeDesignId,
    output: ItemPrice,
    output_count: u32,
    inputs: &[(ItemPrice, u32)],
) -> Option<String> {
    let cost: u128 = inputs
        .iter()
        .map(|(input, count)| u128::from(input.buy_cr(*count)))
        .sum();
    let earns = u128::from(output.sell_cr(output_count));
    (cost < earns).then(|| {
        format!(
            "the recipe '{id}' costs {} cr (its inputs at ask) and its output sells for {} cr at \
             bid; a recipe must not cost less than its output sells for",
            cost, earns,
        )
    })
}

/// Why a craft queues nothing, in check order.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CraftRefusalType {
    /// A batch count of zero, or a step of the chain above
    /// [`CRAFT_BATCHES_MAX`] batches.
    BadBatches,
    /// The recipe runs neither on the ship nor at the station
    /// ([`RecipeDesign::mode_at`]): a node the player does not hold opens
    /// it, and the ship is not docked at a living station that crafts the
    /// recipe. The view shows such a
    /// recipe dim, with Craft disabled.
    NotAtCraftStation,
    /// Neither the own stocks, nor a recipe that runs here, nor the docked
    /// market cover an input.
    ShortInput {
        /// The first input, depth first in authored order, nothing covers.
        item: ItemDesignId,
        /// How many of it the step takes.
        need: u64,
        /// What the own stocks and the market still had of it.
        have: u64,
    },
    /// The ship holds fewer credits than the market purchases.
    ShortCredits {
        /// Credits paid for market inputs.
        need: u64,
        /// What the ship holds.
        have: u32,
    },
    /// The docked station's balance after the market purchases would not
    /// fit in a `u32`.
    CreditOverflow,
}

/// Research locks at the living station serving Craft or Production.
#[derive(Clone, Debug, PartialEq)]
pub struct CraftStationAt {
    /// Recipes with unlockers, none of which the station holds.
    pub locked_recipes: BTreeSet<RecipeDesignId>,
    /// Whether the player owns the station.
    pub owned: bool,
}

impl CraftStationAt {
    /// Uses the station's research. Owned-station Production can also grant
    /// the player's held research.
    pub fn new(
        tree: &GameResearchTree,
        research: &StationResearch,
        owned: bool,
        grant: Option<&PlayerResearch>,
    ) -> Self {
        let held = grant.map(|player| player.at_station(research));
        Self {
            locked_recipes: tree.locked_recipes(held.as_ref().unwrap_or(&research.0)),
            owned,
        }
    }
}

/// What the docked market sells one item at, as a craft buy reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CraftOffer {
    /// Its price; a buy pays the ask for the whole count at one lot price,
    /// as [`plan_item_trade`](crate::inventory::plan_item_trade) does.
    pub price: ItemPrice,
    /// What the market holds of it.
    pub stock: u32,
}

/// Everything a craft reads: the site, the stocks the player owns here, the
/// docked market and the balances.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CraftStocks {
    /// The recipes the player's hull runs on board ([`ship_recipes`]).
    pub ship: BTreeSet<RecipeDesignId>,
    /// The living station the ship is docked at; `None` at none.
    pub station: Option<CraftStationAt>,
    /// Each own stock, in source order: the ship's hold less what running
    /// repair jobs hold back, then the docked station's Storage, then the
    /// owned holds docked here. The Takes table has one column per stock.
    pub stocks: Vec<BTreeMap<ItemDesignId, u32>>,
    /// The docked market's offers, by item; empty with no market to buy
    /// from.
    pub market: BTreeMap<ItemDesignId, CraftOffer>,
    /// The docked station's balance, which takes the market purchases;
    /// `None` when the ship is docked at no station.
    pub station_cr: Option<u32>,
    /// The ship's balance.
    pub own_cr: u32,
}

/// One step a craft queues: `batches` batches of `recipe`, the only step of
/// that recipe in the chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftPlanStep {
    /// The recipe.
    pub recipe: RecipeDesignId,
    /// How it runs.
    pub mode: CraftModeType,
    /// Batches, above zero: what every step it feeds takes, summed.
    pub batches: u32,
    /// The steps whose inputs this one makes, by index in
    /// [`CraftPlan::steps`], each with the units of the output it takes; the
    /// rest goes to the hold. Empty for a step only the player asked for.
    pub feeds: BTreeMap<usize, u32>,
    /// The inputs that leave the stocks and the market into this step at
    /// Craft, by item. A sub-step's output joins the steps it feeds at run
    /// time.
    pub held: BTreeMap<ItemDesignId, u32>,
    /// The units of [`held`](Self::held) the market sells to this step, by
    /// item; the rest of `held` comes from the own stocks.
    pub bought: BTreeMap<ItemDesignId, u32>,
}

/// Where the units of one item a chain takes come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftTake {
    /// The item.
    pub item: ItemDesignId,
    /// Units from each own stock, in [`CraftStocks::stocks`] order.
    pub from: Vec<u32>,
    /// Units a sub-step makes first.
    pub made: u32,
    /// Units bought from the docked market.
    pub bought: u32,
    /// What the bought units pay: [`ItemPrice::buy_cr`] of `bought` at the
    /// docked market's quote, the one price a craft charges for them. 0 with
    /// none bought.
    pub bought_cr: u64,
    /// Units nothing covers. Zero in a plan [`plan_craft`] passes;
    /// [`plan_craft_short`] counts them.
    pub short: u32,
}

/// A planned craft: the steps it queues, where every input comes from, and
/// what it pays.
#[derive(Clone, Debug, PartialEq)]
pub struct CraftPlan {
    /// The steps in run order, one per recipe: every step after the steps
    /// that feed it.
    pub steps: Vec<CraftPlanStep>,
    /// Every item the chain takes, by item id.
    pub takes: Vec<CraftTake>,
    /// What the buys cost, paid to the docked market at Craft.
    pub buy_cr: u64,
    /// Unmodified recipe seconds across all steps.
    pub base_secs: f64,
}

impl CraftPlan {
    /// Timing of the whole chain, weighting the scale by each step's work.
    pub fn timing(
        &self,
        speed: CraftSpeed,
        recipes: &GameRecipes,
        items: &GameItems,
    ) -> CraftTiming {
        let seconds = self
            .steps
            .iter()
            .map(|step| {
                speed
                    .timing(recipes.design(&step.recipe), step.batches, items)
                    .seconds()
            })
            .sum::<f64>();
        CraftTiming {
            base_secs: self.base_secs,
            scale: if self.base_secs > 0.0 {
                seconds / self.base_secs
            } else {
                1.0
            },
        }
    }

    /// Credits paid for market inputs.
    pub fn cost_cr(&self) -> u64 {
        self.buy_cr
    }

    /// Units of `item` bought, by the takes.
    pub fn bought(&self) -> impl Iterator<Item = (&ItemDesignId, u32)> + '_ {
        self.takes
            .iter()
            .filter(|take| take.bought > 0)
            .map(|take| (&take.item, take.bought))
    }
}

/// How the planner covers one input of a requested recipe, before merging steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CraftInputSource {
    /// Units taken from the player's eligible stocks.
    pub on_hand: u32,
    /// Units allocated from the market, before balance checks.
    pub bought: u32,
    /// Units allocated from a sub-craft with no uncovered inputs.
    pub crafted: u32,
}

/// One step of a chain as [`CraftPlanner`] sources it: the batches of one
/// recipe that one input of one parent step needs. [`merge_steps`] merges
/// the steps of each recipe into one [`CraftPlanStep`].
#[derive(Clone)]
struct SourcedStep {
    recipe: RecipeDesignId,
    mode: CraftModeType,
    batches: u32,
    /// The index of the step whose input this one makes; `None` for the
    /// asked step.
    parent: Option<usize>,
    /// Units of the output the parent takes.
    feeds: u32,
    held: BTreeMap<ItemDesignId, u32>,
    bought: BTreeMap<ItemDesignId, u32>,
}

/// The working state of one [`plan_craft`].
#[derive(Clone)]
struct CraftPlanner<'a> {
    recipes: &'a GameRecipes,
    ship: &'a BTreeSet<RecipeDesignId>,
    station: Option<&'a CraftStationAt>,
    stocks: Vec<BTreeMap<ItemDesignId, u32>>,
    market: BTreeMap<ItemDesignId, CraftOffer>,
    /// The steps in source order: every step after the steps that feed it.
    steps: Vec<SourcedStep>,
    /// Every `(maker, taker)` pair of recipes where a step of the maker
    /// feeds a step of the taker, so a merged chain keeps an order.
    feeds: BTreeSet<(RecipeDesignId, RecipeDesignId)>,
    takes: BTreeMap<ItemDesignId, CraftTake>,
    /// An input nothing covers counts in [`CraftTake::short`] instead of
    /// refusing the plan.
    count_short: bool,
}

impl CraftPlanner<'_> {
    /// Units nothing covers, over every take.
    fn short_units(&self) -> u64 {
        self.takes.values().map(|take| u64::from(take.short)).sum()
    }

    /// Queue `batches` of `recipe` in `mode` after the steps that make what
    /// the own stocks lack; returns its index.
    fn step(
        &mut self,
        recipe: &RecipeDesign,
        mode: CraftModeType,
        batches: u32,
        mut preview: Option<&mut Vec<CraftInputSource>>,
    ) -> Result<usize, CraftRefusalType> {
        let mut held = BTreeMap::new();
        let mut bought = BTreeMap::new();
        let mut children = Vec::new();
        for (item, count) in &recipe.inputs {
            let need = count.saturating_mul(batches);
            let input = preview.as_mut().map(|inputs| {
                inputs.push(CraftInputSource::default());
                inputs.last_mut().expect("just added this input")
            });
            let (direct, sold, child) = self.source(&recipe.id, item, need, input)?;
            if direct > 0 {
                held.insert(item.clone(), direct);
            }
            if sold > 0 {
                bought.insert(item.clone(), sold);
            }
            children.extend(child);
        }
        let index = self.steps.len();
        self.steps.push(SourcedStep {
            recipe: recipe.id.clone(),
            mode,
            batches,
            parent: None,
            feeds: 0,
            held,
            bought,
        });
        for child in children {
            self.steps[child].parent = Some(index);
        }
        Ok(index)
    }

    /// Whether `from` is `into`, or a step of `from` already feeds a step of
    /// `into` at any depth. A step of `into` that fed `from` then would
    /// close a loop, which one step per recipe cannot run.
    fn feeds_into(&self, from: &RecipeDesignId, into: &RecipeDesignId) -> bool {
        let mut seen = BTreeSet::new();
        let mut open = vec![from];
        while let Some(at) = open.pop() {
            if at == into {
                return true;
            }
            if seen.insert(at) {
                open.extend(
                    self.feeds
                        .iter()
                        .filter(|(from, _)| from == at)
                        .map(|(_, to)| to),
                );
            }
        }
        false
    }

    /// Cover `need` of `item` for a step of `taker`: the own stocks in
    /// order, then a step of the recipe that makes it here, then the market.
    /// Returns the units that leave the stocks and the market, the part of
    /// them the market sells, and the feeding step. A maker that `taker` already feeds is not crafted, so a
    /// recipe loop buys instead of recursing.
    fn source(
        &mut self,
        taker: &RecipeDesignId,
        item: &ItemDesignId,
        need: u32,
        mut preview: Option<&mut CraftInputSource>,
    ) -> Result<(u32, u32, Option<usize>), CraftRefusalType> {
        let columns = self.stocks.len();
        let mut left = need;
        let mut from = vec![0; columns];
        for (column, stock) in self.stocks.iter_mut().enumerate() {
            let Some(count) = stock.get_mut(item) else {
                continue;
            };
            let taken = left.min(*count);
            *count -= taken;
            from[column] = taken;
            left -= taken;
        }
        let take = self.takes.entry(item.clone()).or_insert_with(|| CraftTake {
            item: item.clone(),
            from: vec![0; columns],
            made: 0,
            bought: 0,
            bought_cr: 0,
            short: 0,
        });
        for (sum, taken) in take.from.iter_mut().zip(&from) {
            *sum += taken;
        }
        let own = need - left;
        if let Some(input) = &mut preview {
            input.on_hand = own;
        }
        if left == 0 {
            return Ok((need, 0, None));
        }
        let maker = self.recipes.iter().find_map(|recipe| {
            let mode = recipe.mode_at(self.ship, self.station)?;
            (recipe.output_item() == item && !self.feeds_into(taker, &recipe.id))
                .then_some((recipe, mode))
        });
        if let Some((maker, mode)) = maker {
            let before = self.clone();
            let market_covers = self.market.get(item).map_or(0, |offer| offer.stock) >= left;
            self.feeds.insert((maker.id.clone(), taker.clone()));
            let batches = left.div_ceil(maker.output_count().max(1));
            match self.step(maker, mode, batches, None) {
                Ok(child) => {
                    // A sub-craft that falls short gives way to a market that
                    // covers the item, as a refused sub-craft does.
                    let covered = (!market_covers && preview.is_none())
                        || self.short_units() == before.short_units();
                    if !market_covers || covered {
                        self.steps[child].feeds = left;
                        if let Some(take) = self.takes.get_mut(item) {
                            take.made += left;
                        }
                        if let Some(input) = preview {
                            input.crafted = if covered { left } else { 0 };
                        }
                        return Ok((own, 0, Some(child)));
                    }
                    *self = before;
                }
                Err(refusal) => {
                    *self = before;
                    if !market_covers {
                        return Err(refusal);
                    }
                }
            }
        }
        let have = self.market.get(item).map_or(0, |offer| offer.stock);
        if have < left && !self.count_short {
            return Err(CraftRefusalType::ShortInput {
                item: item.clone(),
                need: u64::from(need),
                have: u64::from(own) + u64::from(have),
            });
        }
        let bought = left.min(have);
        if let Some(input) = preview {
            input.bought = bought;
        }
        if let Some(offer) = self.market.get_mut(item) {
            offer.stock -= bought;
        }
        if let Some(take) = self.takes.get_mut(item) {
            take.bought += bought;
            take.short += left - bought;
        }
        Ok((need, bought, None))
    }
}

/// Merge the sourced steps of each recipe into one step: the batches, the
/// held inputs and the units fed to each step summed. The steps run in
/// the order their recipes were first sourced, each after every step that
/// feeds it. An asked recipe that also feeds another ask merges with that
/// sub-step: it feeds what the other ask takes, and the rest goes to the
/// hold.
///
/// # Panics
///
/// When the recipes feed each other in a loop: [`CraftPlanner::source`]
/// crafts no maker its taker already feeds.
fn merge_steps(sourced: &[SourcedStep]) -> Vec<CraftPlanStep> {
    let mut recipes: Vec<&RecipeDesignId> = Vec::new();
    let group: Vec<usize> = sourced
        .iter()
        .map(|step| {
            recipes
                .iter()
                .position(|recipe| **recipe == step.recipe)
                .unwrap_or_else(|| {
                    recipes.push(&step.recipe);
                    recipes.len() - 1
                })
        })
        .collect();
    let mut merged: Vec<CraftPlanStep> = recipes
        .iter()
        .map(|recipe| CraftPlanStep {
            recipe: (*recipe).clone(),
            mode: CraftModeType::Station,
            batches: 0,
            feeds: BTreeMap::new(),
            held: BTreeMap::new(),
            bought: BTreeMap::new(),
        })
        .collect();
    for (index, step) in sourced.iter().enumerate() {
        let into = &mut merged[group[index]];
        // A recipe has one mode within a plan: `mode_at` reads one site.
        into.mode = step.mode;
        into.batches = into.batches.saturating_add(step.batches);
        for (item, count) in &step.held {
            *into.held.entry(item.clone()).or_insert(0) += count;
        }
        for (item, count) in &step.bought {
            *into.bought.entry(item.clone()).or_insert(0) += count;
        }
        if let Some(parent) = step.parent {
            *into.feeds.entry(group[parent]).or_insert(0) += step.feeds;
        }
    }
    let mut order: Vec<usize> = Vec::with_capacity(merged.len());
    while order.len() < merged.len() {
        let next = (0..merged.len())
            .find(|candidate| {
                !order.contains(candidate)
                    && merged.iter().enumerate().all(|(feeder, step)| {
                        order.contains(&feeder) || !step.feeds.contains_key(candidate)
                    })
            })
            .expect("plan_craft: the recipes of a chain feed each other in no loop");
        order.push(next);
    }
    let mut position = vec![0; merged.len()];
    for (at, group) in order.iter().enumerate() {
        position[*group] = at;
    }
    order
        .into_iter()
        .map(|group| {
            let mut step = merged[group].clone();
            step.feeds = step
                .feeds
                .into_iter()
                .map(|(taker, units)| (position[taker], units))
                .collect();
            step
        })
        .collect()
}

/// Plan a craft of `asks`, each `batches` batches of a recipe, with `stocks`:
/// the steps it queues (craftable prerequisites first, one step per recipe),
/// where each input comes from and what it pays. The asks are planned in
/// order over the same stocks, so an earlier ask's inputs are gone for a
/// later one. Inputs come from the own stocks in order, then from a step of
/// the recipe that makes them here, then from the docked market at its
/// quote. Checks run in [`CraftRefusalType`] order; planning changes
/// nothing.
pub fn plan_craft(
    recipes: &GameRecipes,
    asks: &[(&RecipeDesign, u32)],
    stocks: &CraftStocks,
) -> Result<CraftPlan, CraftRefusalType> {
    let plan = plan_chain(recipes, asks, stocks, false, None)?;
    let cost = plan.cost_cr();
    if cost > u64::from(stocks.own_cr) {
        return Err(CraftRefusalType::ShortCredits {
            need: cost,
            have: stocks.own_cr,
        });
    }
    if stocks
        .station_cr
        .is_some_and(|balance| u64::from(balance) + cost > u64::from(u32::MAX))
    {
        return Err(CraftRefusalType::CreditOverflow);
    }
    Ok(plan)
}

/// Plan a craft that [`plan_craft`] refuses, so the Craft panel can show what
/// it takes: an input that nothing covers counts in [`CraftTake::short`]
/// instead of refusing, and the balances are not checked. A sub-craft that
/// falls short gives way to a market that covers its item. Refuses only
/// [`CraftRefusalType::BadBatches`] and
/// [`CraftRefusalType::NotAtCraftStation`]; a plan with no short take is
/// the plan [`plan_craft`] makes.
pub fn plan_craft_short(
    recipes: &GameRecipes,
    asks: &[(&RecipeDesign, u32)],
    stocks: &CraftStocks,
) -> Result<CraftPlan, CraftRefusalType> {
    plan_chain(recipes, asks, stocks, true, None)
}

/// Plan a single ask as [`plan_craft_short`] does and report the sources of
/// its own inputs in authored order. This does not assign a chain-wide take
/// to any step, or approve any cost or cargo use.
pub fn plan_craft_preview(
    recipes: &GameRecipes,
    ask: (&RecipeDesign, u32),
    stocks: &CraftStocks,
) -> Result<(CraftPlan, Vec<CraftInputSource>), CraftRefusalType> {
    let mut inputs = Vec::with_capacity(ask.0.inputs.len());
    let plan = plan_chain(recipes, &[ask], stocks, true, Some(&mut inputs))?;
    Ok((plan, inputs))
}

/// The recipe that makes `item` on the ship (`ship`, the [`ship_recipes`])
/// or at `station`: the first by id that runs in a mode there
/// ([`RecipeDesign::mode_at`]). Each output has one recipe
/// ([`recipe_output_faults`]), so this is the one maker or none.
pub fn recipe_making<'a>(
    recipes: &'a GameRecipes,
    item: &ItemDesignId,
    ship: &BTreeSet<RecipeDesignId>,
    station: Option<&CraftStationAt>,
) -> Option<&'a RecipeDesign> {
    recipes
        .item_recipes()
        .find(|recipe| recipe.output_item() == item && recipe.mode_at(ship, station).is_some())
}

/// What a recipe of `parts` takes on the ship and at the station when
/// nothing is held and nothing is bought: the plan of the parts a recipe
/// makes there, and the parts none makes there.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeRequirements {
    /// The plan of the parts a recipe makes at the station, each in the
    /// fewest whole batches; its takes count every input no step makes as
    /// [`CraftTake::short`]. `None` when no part has a maker there.
    pub plan: Option<CraftPlan>,
    /// The parts no recipe makes at the station, at their counts, in id
    /// order.
    pub terminal: Vec<(ItemDesignId, u32)>,
}

/// The full requirements of `parts` with the on-board recipes `ship` and the
/// living station `station`, independent of what any hold, queue or market
/// has: [`plan_craft_short`] of one ask per part [`recipe_making`] makes
/// there, over empty stocks and no market. Refuses
/// as [`plan_craft_short`] does; with no stocks and no market only
/// [`CraftRefusalType::BadBatches`] can come back: a part count of zero, or
/// a step past [`CRAFT_BATCHES_MAX`] batches.
pub fn plan_recipe_requirements(
    recipes: &GameRecipes,
    parts: &BTreeMap<ItemDesignId, u32>,
    ship: &BTreeSet<RecipeDesignId>,
    station: Option<&CraftStationAt>,
) -> Result<RecipeRequirements, CraftRefusalType> {
    let mut asks = Vec::new();
    let mut terminal = Vec::new();
    for (item, &count) in parts {
        match recipe_making(recipes, item, ship, station) {
            Some(maker) => asks.push((maker, count.div_ceil(maker.output_count().max(1)))),
            None => terminal.push((item.clone(), count)),
        }
    }
    let plan = if asks.is_empty() {
        None
    } else {
        let stocks = CraftStocks {
            ship: ship.clone(),
            station: station.cloned(),
            stocks: Vec::new(),
            market: BTreeMap::new(),
            station_cr: None,
            own_cr: 0,
        };
        Some(plan_craft_short(recipes, &asks, &stocks)?)
    };
    Ok(RecipeRequirements { plan, terminal })
}

/// The steps, takes, buys and time of a craft, before the balance
/// checks of [`plan_craft`]; `count_short` counts an input nothing covers
/// instead of refusing. No asks, or an ask of no batches, is
/// [`CraftRefusalType::BadBatches`].
fn plan_chain(
    recipes: &GameRecipes,
    asks: &[(&RecipeDesign, u32)],
    stocks: &CraftStocks,
    count_short: bool,
    mut preview: Option<&mut Vec<CraftInputSource>>,
) -> Result<CraftPlan, CraftRefusalType> {
    if asks.is_empty()
        || asks
            .iter()
            .any(|(_, batches)| *batches == 0 || *batches > CRAFT_BATCHES_MAX)
    {
        return Err(CraftRefusalType::BadBatches);
    }
    let mut modes = Vec::with_capacity(asks.len());
    for (recipe, _) in asks {
        let Some(mode) = recipe.mode_at(&stocks.ship, stocks.station.as_ref()) else {
            return Err(CraftRefusalType::NotAtCraftStation);
        };
        modes.push(mode);
    }
    let mut planner = CraftPlanner {
        recipes,
        ship: &stocks.ship,
        station: stocks.station.as_ref(),
        stocks: stocks.stocks.clone(),
        market: stocks.market.clone(),
        steps: Vec::new(),
        feeds: BTreeSet::new(),
        takes: BTreeMap::new(),
        count_short,
    };
    for ((recipe, batches), mode) in asks.iter().zip(modes) {
        planner.step(recipe, mode, *batches, preview.as_deref_mut())?;
    }
    let steps = merge_steps(&planner.steps);
    if steps.iter().any(|step| step.batches > CRAFT_BATCHES_MAX) {
        return Err(CraftRefusalType::BadBatches);
    }
    for take in planner.takes.values_mut().filter(|take| take.bought > 0) {
        take.bought_cr = stocks.market[&take.item].price.buy_cr(take.bought);
    }
    let buy_cr: u64 = planner.takes.values().map(|take| take.bought_cr).sum();
    let base_secs = steps
        .iter()
        .map(|step| {
            recipes
                .design(&step.recipe)
                .timing(step.batches, 1.0)
                .base_secs
        })
        .sum();
    Ok(CraftPlan {
        steps,
        takes: planner.takes.into_values().collect(),
        buy_cr,
        base_secs,
    })
}

/// One fault per recipe after the first that makes an output an earlier
/// recipe of `recipes` makes, keyed by the later recipe's id: a craft picks
/// its sub-craft by output, so each output has one recipe.
pub fn recipe_output_faults<'a>(
    recipes: impl IntoIterator<Item = &'a RecipeDesign>,
) -> Vec<(RecipeDesignId, String)> {
    let mut first = BTreeMap::new();
    let mut faults = Vec::new();
    for recipe in recipes {
        let key = match &recipe.output {
            RecipeOutput::Item(item, _) => (false, item.as_str()),
            RecipeOutput::Section(id) => (true, id.as_str()),
        };
        let (_, output) = key;
        match first.get(&key) {
            Some(earlier) => faults.push((
                recipe.id.clone(),
                format!(
                    "recipe '{}' makes '{output}', which recipe '{earlier}' makes: one recipe per output",
                    recipe.id
                ),
            )),
            None => {
                first.insert(key, &recipe.id);
            }
        }
    }
    faults
}

/// Whole batches the hold covers, at most [`CRAFT_BATCHES_MAX`].
pub fn craft_batches_max(recipe: &RecipeDesign, hold: &ShipInventory) -> u32 {
    recipe
        .inputs
        .iter()
        .map(|(item, count)| hold.count(item) / (*count).max(1))
        .min()
        .unwrap_or(0)
        .min(CRAFT_BATCHES_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        research::prelude::{ResearchEffectType, ResearchNodeDesign},
        test_support::test_items,
    };

    fn recipe(id: &str, inputs: &[(&str, u32)], output: (&str, u32)) -> RecipeDesign {
        RecipeDesign {
            id: RecipeDesignId::from(id),
            inputs: inputs
                .iter()
                .map(|(item, count)| (ItemDesignId::from(*item), *count))
                .collect(),
            output: RecipeOutput::Item(ItemDesignId::from(output.0), output.1),
            duration_secs: Some(8.0),
        }
    }

    #[test]
    fn section_recipes_are_instant_and_do_not_route_to_craft() {
        let mut section = RecipeDesign {
            output: RecipeOutput::Section("test/hull".into()),
            duration_secs: None,
            ..pdc()
        };
        let items = test_items();
        assert!(recipe_shape_faults(&section, &items).is_empty());
        let recipes = GameRecipes::new([section.clone()]);
        assert_eq!(recipes.section_recipe("test/hull"), Some(&section));
        assert_eq!(recipes.item_recipes().count(), 0);
        assert_eq!(
            section.mode_at(&BTreeSet::from([section.id.clone()]), None),
            None
        );

        section.duration_secs = Some(1.0);
        assert!(recipe_shape_faults(&section, &items)[0].contains("cannot specify a duration"));
    }

    /// The base PDC recipe: one iron plate and one graphite to 40 rounds.
    fn pdc() -> RecipeDesign {
        recipe(
            "base/pdc_round",
            &[("base/IronPlate", 1), ("base/Graphite", 1)],
            ("base/PdcRound", 40),
        )
    }

    /// The base iron plate: two iron ore and 2 cr at any station.
    fn iron_plate() -> RecipeDesign {
        recipe(
            "base/iron_plate",
            &[("base/IronOre", 2)],
            ("base/IronPlate", 1),
        )
    }

    /// The base steel: two iron plates, one graphite and 8 cr, at a T2
    /// station.
    fn steel() -> RecipeDesign {
        recipe(
            "base/steel",
            &[("base/IronPlate", 2), ("base/Graphite", 1)],
            ("base/Steel", 1),
        )
    }

    /// The base rail slug: one steel and 20 cr to two slugs, at a T3
    /// station, the railgun lance's.
    fn slug() -> RecipeDesign {
        recipe("base/rail_slug", &[("base/Steel", 1)], ("base/RailSlug", 2))
    }

    /// A test tree over the recipes of this module: the spine marks T1, T2
    /// and T3; `plates` opens iron plates, `smelting` after T2 opens steel
    /// and the railgun branch after T2 opens rail slugs, a T3 recipe. No
    /// node opens the PDC round or the repair kit chain.
    fn tree() -> GameResearchTree {
        let opener = |id: &str, recipe: &str| ResearchNodeDesign {
            id: id.into(),
            name: id.into(),
            about: id.into(),
            needs: vec![],
            costs: vec![crate::research::ResearchCostLine {
                item: "base/IronPlate".into(),
                count: 1,
                duration_secs: 1.0,
            }],
            effects: vec![ResearchEffectType::UnlockRecipe(recipe.into())],
            repeats: false,
            repeat_scale: None,
        };
        GameResearchTree::new([
            opener("steel", "base/steel"),
            opener("slug", "base/rail_slug"),
        ])
    }

    fn station_holding(held: &[&str], owned: bool) -> CraftStationAt {
        CraftStationAt::new(
            &tree(),
            &StationResearch(held.iter().map(|id| (*id).into()).collect()),
            owned,
            None,
        )
    }

    fn t1_station() -> CraftStationAt {
        station_holding(&[], false)
    }
    fn t2_station() -> CraftStationAt {
        station_holding(&["steel"], false)
    }

    fn hold(stacks: &[(&str, u32)]) -> ShipInventory {
        ShipInventory::new(
            &test_items(),
            1_000_000,
            stacks
                .iter()
                .filter(|(_, count)| *count > 0)
                .map(|(item, count)| (ItemDesignId::from(*item), *count)),
        )
    }

    #[test]
    fn the_base_recipes_pass_the_rules() {
        let items = test_items();
        for recipe in [pdc(), iron_plate(), steel(), slug()] {
            assert_eq!(recipe_faults(&recipe, &items), Vec::<String>::new());
        }
    }

    /// A station reads as the tier of its advancement, and runs every
    /// recipe through that tier with no branch node: a T3 station
    /// runs rail slugs, a T3 recipe. Below T3 only the railgun branch, which
    /// opens them, does. Holding a band's marker moves no tier.
    #[test]
    fn item_complexity_uses_the_shortest_production_route_and_ignores_cycles() {
        let recipes = GameRecipes::new([
            recipe("smelt", &[("Ore", 1)], ("Plate", 1)),
            recipe("assemble", &[("Plate", 1)], ("Part", 1)),
            recipe("cheap", &[("Ore", 1)], ("Part", 1)),
            recipe("combine", &[("Part", 1), ("Plate", 1)], ("Kit", 1)),
            recipe("cycle_a", &[("B", 1)], ("A", 1)),
            recipe("cycle_b", &[("A", 1)], ("B", 1)),
            recipe("cycle_kit", &[("A", 1)], ("AnotherKit", 1)),
        ]);
        assert_eq!(
            recipes.item_complexity(),
            BTreeMap::from([("Plate".into(), 1), ("Part".into(), 1), ("Kit".into(), 2),])
        );
    }

    #[test]
    fn station_recipes_use_held_unlockers() {
        assert!(pdc().runs_at(&t1_station()));
        assert!(!steel().runs_at(&t1_station()));
        assert!(steel().runs_at(&t2_station()));
        assert!(!slug().runs_at(&t2_station()));
        assert!(slug().runs_at(&station_holding(&["slug"], false)));
    }

    #[test]
    fn recipe_faults_name_every_broken_rule() {
        let items = test_items();
        let mut bad = recipe(
            "",
            &[
                ("base/Graphite", 0),
                ("base/Graphite", 1),
                ("Unobtainium", 1),
                ("base/Rations", 1),
            ],
            ("base/Rations", 0),
        );
        bad.duration_secs = Some(f32::NAN);
        assert_eq!(
            recipe_faults(&bad, &items),
            [
                "a recipe has an empty id",
                "the recipe '' takes 0 of 'base/Graphite'",
                "the recipe '' lists the input 'base/Graphite' twice",
                "the recipe '' takes 'Unobtainium', which is no item",
                "the recipe '' takes its own output 'base/Rations'",
                "the recipe '' makes 0 of 'base/Rations'",
                "the recipe '' runs NaN s a batch; it must be finite and above 0",
            ]
        );
        let none = recipe("x", &[], ("Nothing", 1));
        assert_eq!(
            recipe_faults(
                &RecipeDesign {
                    duration_secs: Some(0.0),
                    ..none
                },
                &items
            ),
            [
                "the recipe 'x' has no inputs",
                "the recipe 'x' makes 'Nothing', which is no item",
                "the recipe 'x' runs 0 s a batch; it must be finite and above 0",
            ]
        );
    }

    /// Inputs at ask must be worth at least the output at bid: steel from
    /// two ceramic costs less at ask than one steel sells for at bid.
    #[test]
    fn a_recipe_that_costs_less_than_its_output_sells_for_is_refused() {
        let items = test_items();
        let cheap = RecipeDesign {
            inputs: vec![("base/Ceramic".into(), 2)],
            ..steel()
        };
        let cost = items
            .design(&"base/Ceramic".into())
            .traded_price()
            .buy_cr(2);
        let earns = items.design(&"base/Steel".into()).traded_price().sell_cr(1);
        assert_eq!(
            recipe_faults(&cheap, &items),
            [format!(
                "the recipe 'base/steel' costs {cost} cr (its inputs at ask) and its output sells \
                 for {earns} cr at bid; a recipe must not cost less than its output sells for"
            )]
        );
    }

    /// No market buys a craft-only output, so the value rule does not judge
    /// it: the research pack's 103 cr of inputs at ask make an item with no
    /// bid, and the recipe is clean.
    #[test]
    fn a_craft_only_output_passes_the_value_rule() {
        let pack = recipe(
            "base/research_pack",
            &[
                ("base/IronPlate", 1),
                ("base/Ceramic", 1),
                ("base/Silicon", 1),
            ],
            ("base/ResearchPack", 1),
        );
        assert_eq!(recipe_faults(&pack, &test_items()), Vec::<String>::new());
    }

    /// A craft-only item has no ask to cost a recipe with, so no recipe may
    /// take one.
    #[test]
    fn a_recipe_that_takes_a_craft_only_item_is_refused() {
        let spend = recipe(
            "mod/spend_pack",
            &[("base/ResearchPack", 16)],
            ("base/IronPlate", 1),
        );
        assert_eq!(
            recipe_faults(&spend, &test_items()),
            [
                "the recipe 'mod/spend_pack' takes 'base/ResearchPack', a craft-only item; a recipe \
                 must not take an item no market prices"
            ]
        );
    }

    /// An output never weighs more than its inputs, so it always fits the
    /// hold they leave: 32 kg of materials makes at most 160 rounds of 0.2
    /// kg.
    #[test]
    fn a_recipe_whose_output_outweighs_its_inputs_is_refused() {
        let items = test_items();
        let heavy = RecipeDesign {
            output: RecipeOutput::Item("base/PdcRound".into(), 161),
            ..pdc()
        };
        assert!(recipe_faults(&heavy, &items).contains(
            &"the recipe 'base/pdc_round' makes 32200 g from 32000 g of inputs; an output must \
              not weigh more than its inputs"
                .to_string()
        ));
    }

    #[test]
    fn the_max_batches_are_what_the_hold_covers() {
        let stock = hold(&[("base/IronPlate", 7), ("base/Graphite", 5)]);
        assert_eq!(craft_batches_max(&pdc(), &stock), 5);
        assert_eq!(craft_batches_max(&steel(), &stock), 3);
        assert_eq!(
            craft_batches_max(&pdc(), &hold(&[("base/IronPlate", 7)])),
            0
        );
    }

    /// The chain a repair kit makes from ore: iron plates at a station,
    /// hull plates and a panel from plates on the ship, a kit from both.
    fn chain() -> GameRecipes {
        GameRecipes::new([
            iron_plate(),
            recipe(
                "base/hull_plate",
                &[("base/IronPlate", 1)],
                ("base/HullPlate", 1),
            ),
            recipe(
                "base/panel",
                &[("base/IronPlate", 1), ("base/Ceramic", 1)],
                ("base/Panel", 1),
            ),
            recipe(
                "base/repair_kit",
                &[("base/HullPlate", 2), ("base/Panel", 1)],
                ("base/RepairKit", 1),
            ),
            steel(),
            pdc(),
        ])
    }

    /// The recipes of `recipes` a hull runs on board with no node held:
    /// every one [`tree`] does not open.
    fn aboard(recipes: &GameRecipes) -> BTreeSet<RecipeDesignId> {
        ship_recipes(recipes, &tree(), &BTreeSet::new())
    }

    fn stock(stacks: &[(&str, u32)]) -> BTreeMap<ItemDesignId, u32> {
        stacks
            .iter()
            .map(|(item, count)| (ItemDesignId::from(*item), *count))
            .collect()
    }

    fn offer(item: &str, stock: u32) -> (ItemDesignId, CraftOffer) {
        let item = ItemDesignId::from(item);
        let price = test_items().get(&item).unwrap().traded_price();
        (item, CraftOffer { price, stock })
    }

    fn take<'a>(plan: &'a CraftPlan, item: &str) -> &'a CraftTake {
        plan.takes
            .iter()
            .find(|take| take.item.as_str() == item)
            .unwrap()
    }

    /// One craft of a kit with ore and a ceramic aboard, docked at a T1
    /// station, queues one step per recipe, each after the steps that feed
    /// it: the iron plates for the hull plates and the panel in one step,
    /// the hull plates, the panel, then the kit. Every input leaves at Craft.
    #[test]
    fn a_make_queues_the_craftable_prerequisites_first_one_step_per_recipe() {
        let recipes = chain();
        let stocks = CraftStocks {
            ship: aboard(&recipes),
            station: Some(t1_station()),
            stocks: vec![stock(&[("base/IronOre", 6), ("base/Ceramic", 1)])],
            station_cr: Some(0),
            own_cr: 6,
            ..default()
        };
        let plan = plan_craft(
            &recipes,
            &[(recipes.design(&"base/repair_kit".into()), 1)],
            &stocks,
        )
        .expect("ore covers the chain");
        let order: Vec<(&str, u32, Vec<(usize, u32)>)> = plan
            .steps
            .iter()
            .map(|step| {
                let feeds = step.feeds.iter().map(|(at, units)| (*at, *units));
                (step.recipe.as_str(), step.batches, feeds.collect())
            })
            .collect();
        assert_eq!(
            order,
            vec![
                ("base/iron_plate", 3, vec![(1, 2), (2, 1)]),
                ("base/hull_plate", 2, vec![(3, 2)]),
                ("base/panel", 1, vec![(3, 1)]),
                ("base/repair_kit", 1, vec![]),
            ]
        );
        assert_eq!(plan.steps[0].held, stock(&[("base/IronOre", 6)]));
        assert_eq!(plan.steps[1].held, BTreeMap::new());
        assert_eq!(plan.steps[2].held, stock(&[("base/Ceramic", 1)]));
        assert_eq!(plan.steps[3].held, BTreeMap::new());
        assert_eq!(take(&plan, "base/IronOre").from, vec![6]);
        assert_eq!(take(&plan, "base/IronPlate").made, 3);
        assert_eq!(take(&plan, "base/HullPlate").made, 2);
        assert_eq!((plan.cost_cr(), plan.base_secs), (0, 56.0));
    }

    /// A merged step may not pass the batch cap: a craft whose chain needs
    /// more batches of one recipe than [`CRAFT_BATCHES_MAX`] is refused, and
    /// one batch fewer passes.
    #[test]
    fn a_merged_step_past_the_batch_cap_is_refused() {
        let recipes = chain();
        let kit = recipes.design(&"base/repair_kit".into());
        let stocks = CraftStocks {
            ship: aboard(&recipes),
            station: Some(station_holding(&["t1"], true)),
            stocks: vec![stock(&[("base/IronOre", 10_000), ("base/Ceramic", 1_000)])],
            station_cr: Some(0),
            ..default()
        };
        assert_eq!(
            plan_craft(&recipes, &[(kit, 334)], &stocks),
            Err(CraftRefusalType::BadBatches)
        );
        assert!(plan_craft(&recipes, &[(kit, 333)], &stocks).is_ok());
    }

    /// An input comes from the ship, then Storage, then an own docked ship,
    /// then a sub-craft, then the market: a later source covers only what
    /// the earlier ones lack.
    #[test]
    fn an_input_comes_from_the_own_stocks_in_order_then_a_sub_craft_then_the_market() {
        let recipes = chain();
        let kit = recipes.design(&"base/repair_kit".into());
        let mut stocks = CraftStocks {
            ship: aboard(&recipes),
            stocks: vec![
                stock(&[("base/HullPlate", 1)]),
                stock(&[("base/HullPlate", 1)]),
                stock(&[
                    ("base/HullPlate", 1),
                    ("base/IronPlate", 1),
                    ("base/Ceramic", 1),
                ]),
            ],
            market: BTreeMap::from([offer("base/IronPlate", 10)]),
            own_cr: 1_000,
            ..default()
        };
        let plan = plan_craft(&recipes, &[(kit, 1)], &stocks).unwrap();
        assert_eq!(take(&plan, "base/HullPlate").from, vec![1, 1, 0]);
        assert_eq!(take(&plan, "base/HullPlate").made, 0);
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(take(&plan, "base/Panel").made, 1);

        stocks.stocks[0] = stock(&[]);
        stocks.stocks[1] = stock(&[]);
        let plan = plan_craft(&recipes, &[(kit, 1)], &stocks).unwrap();
        let plate = take(&plan, "base/IronPlate");
        assert_eq!((plate.from.clone(), plate.bought), (vec![0, 0, 1], 1));
        assert_eq!(take(&plan, "base/HullPlate").made, 1);
        assert_eq!(
            plan.buy_cr,
            test_items()
                .design(&"base/IronPlate".into())
                .traded_price()
                .buy_cr(1)
        );
    }

    /// What the own stocks and the sub-crafts lack is bought at the quote
    /// with the fees; a market that holds too little refuses the craft by
    /// the first short input, and a balance short of the buys refuses it.
    #[test]
    fn a_buy_covers_the_shortfall_and_refuses_past_the_market_or_the_balance() {
        let recipes = chain();
        let stocks = CraftStocks {
            ship: aboard(&recipes),
            station: Some(t2_station()),
            stocks: vec![stock(&[("base/IronPlate", 2)])],
            market: BTreeMap::from([offer("base/IronPlate", 3), offer("base/Graphite", 1)]),
            station_cr: Some(0),
            own_cr: 1_000,
        };
        let plan = plan_craft(&recipes, &[(&steel(), 1)], &stocks).unwrap();
        let buy_cr = plan.buy_cr;
        assert!(buy_cr > 0);
        assert_eq!(
            plan_craft(&recipes, &[(&steel(), 2)], &stocks),
            Err(CraftRefusalType::ShortInput {
                item: ItemDesignId::from("base/Graphite"),
                need: 2,
                have: 1,
            })
        );
        let poor = CraftStocks {
            own_cr: buy_cr as u32 - 1,
            ..stocks.clone()
        };
        assert_eq!(
            plan_craft(&recipes, &[(&steel(), 1)], &poor),
            Err(CraftRefusalType::ShortCredits {
                need: buy_cr,
                have: poor.own_cr
            })
        );
        let full = CraftStocks {
            station_cr: Some(u32::MAX - buy_cr as u32 + 1),
            ..stocks
        };
        assert_eq!(
            plan_craft(&recipes, &[(&steel(), 1)], &full),
            Err(CraftRefusalType::CreditOverflow)
        );
    }

    /// A craft checks the batch count and the site before it sources; a
    /// station below the tier of a recipe the player does not run on board
    /// refuses it, and a station of its tier takes it with no branch node.
    /// A recipe no node opens runs on board.
    #[test]
    fn a_make_refuses_bad_batches_and_a_locked_recipe() {
        use CraftRefusalType::*;
        let recipes = GameRecipes::new([slug(), pdc()]);
        let at = |held: &[&str]| CraftStocks {
            ship: aboard(&recipes),
            station: Some(station_holding(held, false)),
            stocks: vec![stock(&[
                ("base/Steel", 4),
                ("base/IronPlate", 1),
                ("base/Graphite", 1),
            ])],
            station_cr: Some(0),
            own_cr: 100,
            ..default()
        };
        let t1 = at(&[]);
        assert_eq!(plan_craft(&recipes, &[(&pdc(), 0)], &t1), Err(BadBatches));
        assert_eq!(
            plan_craft(&recipes, &[(&pdc(), CRAFT_BATCHES_MAX + 1)], &t1),
            Err(BadBatches)
        );
        assert_eq!(
            plan_craft(&recipes, &[(&slug(), 1)], &CraftStocks::default()),
            Err(NotAtCraftStation)
        );
        assert_eq!(
            plan_craft(&recipes, &[(&slug(), 1)], &at(&["steel"])),
            Err(NotAtCraftStation)
        );
        assert!(plan_craft(&recipes, &[(&slug(), 1)], &at(&["steel", "slug"])).is_ok());
        assert!(plan_craft(&recipes, &[(&pdc(), 1)], &t1).is_ok());
    }

    /// A recipe a node opens runs free on board once the player holds
    /// the node. Without it a step runs at a living station for the station
    /// fee, and away from one the craft is refused.
    #[test]
    fn a_gated_recipe_runs_free_on_board_only_with_its_node() {
        use CraftModeType::{Ship, Station};

        use crate::research::prelude::{ResearchEffectType::UnlockRecipe, ResearchNodeDesign};
        let mut nodes: Vec<ResearchNodeDesign> = tree().iter().cloned().collect();
        nodes.push(ResearchNodeDesign {
            id: "point_defence".into(),
            needs: vec!["t1".into()],
            effects: vec![UnlockRecipe("base/pdc_round".into())],
            ..nodes[0].clone()
        });
        let gated = GameResearchTree::new(nodes);
        let recipes = GameRecipes::new([pdc()]);
        let without = ship_recipes(&recipes, &gated, &BTreeSet::from(["t1".into()]));
        let with = ship_recipes(
            &recipes,
            &gated,
            &BTreeSet::from(["t1".into(), "point_defence".into()]),
        );
        assert!(without.is_empty());
        assert_eq!(pdc().mode_at(&with, None), Some(Ship));
        assert_eq!(pdc().mode_at(&without, None), None);
        assert_eq!(pdc().mode_at(&without, Some(&t1_station())), Some(Station));
        let at = |ship| CraftStocks {
            ship,
            station: Some(t1_station()),
            stocks: vec![stock(&[("base/IronPlate", 1), ("base/Graphite", 1)])],
            station_cr: Some(0),
            own_cr: 2,
            ..default()
        };
        let station_plan = plan_craft(&recipes, &[(&pdc(), 1)], &at(without.clone())).unwrap();
        assert_eq!(
            (station_plan.steps[0].mode, station_plan.cost_cr()),
            (Station, 0)
        );
        let free = plan_craft(&recipes, &[(&pdc(), 1)], &at(with)).unwrap();
        assert_eq!((free.steps[0].mode, free.cost_cr()), (Ship, 0));
        let undocked = CraftStocks {
            station: None,
            ..at(without)
        };
        assert_eq!(
            plan_craft(&recipes, &[(&pdc(), 1)], &undocked),
            Err(CraftRefusalType::NotAtCraftStation)
        );
    }

    /// At a station the player owns a station-mode step takes no fee.
    #[test]
    fn an_owned_station_crafts_station_steps_for_no_fee() {
        let recipes = chain();
        let stocks = CraftStocks {
            ship: aboard(&recipes),
            station: Some(station_holding(&["steel"], true)),
            stocks: vec![stock(&[("base/IronPlate", 6), ("base/Graphite", 3)])],
            station_cr: Some(40),
            ..default()
        };
        let plan = plan_craft(&recipes, &[(&steel(), 3)], &stocks).unwrap();
        assert_eq!(plan.cost_cr(), 0);
    }

    /// A recipe the player unlocks runs on board even at a station that
    /// also runs it. Bought inputs still cost credits.
    #[test]
    fn a_held_opener_runs_its_recipe_on_board_while_docked_and_pays_its_buys() {
        let recipes = chain();
        let held = BTreeSet::from(["steel".into()]);
        let stocks = CraftStocks {
            ship: ship_recipes(&recipes, &tree(), &held),
            station: Some(t2_station()),
            stocks: vec![stock(&[("base/IronPlate", 2)])],
            market: BTreeMap::from([offer("base/IronPlate", 3), offer("base/Graphite", 1)]),
            station_cr: Some(0),
            own_cr: 1_000,
        };
        let plan = plan_craft(&recipes, &[(&steel(), 1)], &stocks).unwrap();
        assert_eq!(plan.steps[0].mode, CraftModeType::Ship);
        assert_eq!(plan.buy_cr, take(&plan, "base/Graphite").bought_cr);
    }

    /// Two recipes for one output are a fault on the later one: a craft
    /// picks its sub-craft by output.
    #[test]
    fn two_recipes_for_one_output_are_refused() {
        let twin = recipe(
            "mod/pdc_round",
            &[("base/IronPlate", 2)],
            ("base/PdcRound", 100),
        );
        let faults = recipe_output_faults([&pdc(), &steel(), &twin]);
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].0, RecipeDesignId::from("mod/pdc_round"));
        assert!(faults[0].1.contains("base/pdc_round"));
    }
}
