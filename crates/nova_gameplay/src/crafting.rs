//! Crafting recipes: what a ship makes from items in its hold, where, and
//! the rules a craft job plans each batch by.
//!
//! A [`RecipeDesign`] is authored content keyed by a [`RecipeDesignId`]. It
//! names the items one batch takes, the one stack it makes, the game
//! seconds a batch runs and its site: [`CraftSiteType::Ship`] runs on any
//! player hull anywhere, [`CraftSiteType::Station`] only while the ship is
//! docked at a living station that offers
//! [`StationServiceType::Craft`](crate::markers::StationServiceType::Craft)
//! and whose [`StationAdvancement`](crate::markers::StationAdvancement)
//! reaches the recipe's floor, which takes the recipe's fee per batch, none
//! at a station the player owns ([`CraftStationAt::owned`]). The
//! mod merge publishes the effective recipes as [`GameRecipes`];
//! [`recipe_faults`] and [`recipe_floor_fault`] are the rules the merge and
//! content lint share.
//!
//! A Make queues a chain of steps on the ship's craft queue (`nova_ship`'s
//! `ShipCraftQueue`, at most [`CRAFT_QUEUE_MAX`] entries). [`plan_craft`]
//! plans it: each input comes from the own stocks in source order, then
//! from a step of the recipe that makes it where the ship is (queued
//! first, as in Factorio), then from the docked market at its quote. Every
//! input leaves at Make, and the fees and buys are paid then; a step only
//! turns held inputs into its output over game time. Each output has one
//! recipe ([`recipe_output_faults`]), so a sub-craft is never a choice.

use std::{collections::BTreeMap, fmt};

use bevy::prelude::*;

use crate::{
    inventory::prelude::{GameItems, ItemDesign, ItemDesignId, ShipInventory},
    market::ItemPrice,
};

/// Glob-import surface: `use nova_gameplay::crafting::prelude::*`.
pub mod prelude {
    pub use super::{
        craft_batches_max, craft_max, plan_craft, recipe_faults, recipe_floor_fault,
        recipe_output_faults, recipe_shape_faults, recipe_value_faults, CraftOffer, CraftPlan,
        CraftPlanStep, CraftRefusalType, CraftSiteType, CraftStationAt, CraftStocks, CraftTake,
        GameRecipes, RecipeDesign, RecipeDesignId, CRAFT_BATCHES_MAX, CRAFT_QUEUE_MAX,
    };
}

/// The most batches one Make may queue. Bounds the batch count a player
/// types or a Max press picks, so a step's totals stay small.
pub const CRAFT_BATCHES_MAX: u32 = 999;

/// The most entries a ship's craft queue holds: every step of every chain,
/// the prerequisites a Make queues included.
pub const CRAFT_QUEUE_MAX: usize = 8;

/// The authored id of a recipe, namespaced like a trade profile:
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

/// Where a recipe runs.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CraftSiteType {
    /// On the ship itself: every player hull runs it, anywhere, docked or
    /// not. No fee and no advancement floor.
    Ship,
    /// Docked at a living station that offers Craft and whose advancement is
    /// at least `advancement`; the station takes `fee_cr` from the ship per
    /// batch.
    Station {
        /// Credits the station takes per finished batch.
        fee_cr: u32,
        /// The lowest station advancement, in `[0, 1]`, that crafts the
        /// recipe. A recipe whose output is ammo starts at the lowest
        /// advancement among the sections that fire it
        /// ([`recipe_floor_fault`]), so a station that cannot build a
        /// railgun cannot make its slugs.
        advancement: f32,
    },
}

impl CraftSiteType {
    /// The fee one batch pays: zero on the ship.
    pub fn fee_cr(self) -> u32 {
        match self {
            Self::Ship => 0,
            Self::Station { fee_cr, .. } => fee_cr,
        }
    }

    /// The fee one batch pays at a station the player owns when `owned`:
    /// nothing, the station's stock and work are the owner's. Otherwise
    /// [`Self::fee_cr`].
    pub fn fee_at(self, owned: bool) -> u32 {
        if owned {
            0
        } else {
            self.fee_cr()
        }
    }

    /// Whether the recipe runs with `station`, the advancement of the living
    /// Craft station the ship is docked at, `None` when it is docked at none:
    /// a ship recipe always does, a station recipe at a station whose
    /// advancement reaches its floor.
    pub fn runs_at(self, station: Option<f32>) -> bool {
        match self {
            Self::Ship => true,
            Self::Station { advancement, .. } => {
                station.is_some_and(|station| station >= advancement)
            }
        }
    }

    /// The tag a tile and the focus card show: `SHIP` or `STATION`.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Ship => "SHIP",
            Self::Station { .. } => "STATION",
        }
    }
}

/// One authored recipe. Every field is required.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RecipeDesign {
    /// Its id.
    pub id: RecipeDesignId,
    /// What one batch takes from the hold, as `(item, count)` pairs in
    /// authored order: at least one, each count above zero, no item twice.
    pub inputs: Vec<(ItemDesignId, u32)>,
    /// What one batch adds to the hold: an item that is not an input, and a
    /// count above zero.
    pub output: (ItemDesignId, u32),
    /// Game seconds one batch runs, finite and above zero.
    pub duration_secs: f32,
    /// Where it runs.
    pub site: CraftSiteType,
}

impl RecipeDesign {
    /// The output item.
    pub fn output_item(&self) -> &ItemDesignId {
        &self.output.0
    }

    /// Units of the output one batch makes.
    pub fn output_count(&self) -> u32 {
        self.output.1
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
    let (output, output_count) = (&recipe.output.0, recipe.output.1);
    let mut seen = Vec::new();
    for (input, count) in &recipe.inputs {
        if *count == 0 {
            faults.push(format!("the recipe '{id}' takes 0 of '{input}'"));
        }
        if seen.contains(&input) {
            faults.push(format!("the recipe '{id}' lists the input '{input}' twice"));
        }
        seen.push(input);
        if input == output {
            faults.push(format!("the recipe '{id}' takes its own output '{input}'"));
        }
        if items.get(input).is_none() {
            faults.push(format!(
                "the recipe '{id}' takes '{input}', which is no item"
            ));
        }
    }
    if output_count == 0 {
        faults.push(format!("the recipe '{id}' makes 0 of '{output}'"));
    }
    if items.get(output).is_none() {
        faults.push(format!(
            "the recipe '{id}' makes '{output}', which is no item"
        ));
    }
    if !recipe.duration_secs.is_finite() || recipe.duration_secs <= 0.0 {
        faults.push(format!(
            "the recipe '{id}' runs {} s a batch; it must be finite and above 0",
            recipe.duration_secs
        ));
    }
    if let CraftSiteType::Station { advancement, .. } = recipe.site {
        if !(0.0..=1.0).contains(&advancement) {
            faults.push(format!(
                "the recipe '{id}' needs station advancement {advancement}; it must be a \
                 finite number in [0, 1]"
            ));
        }
    }
    faults
}

/// The fault of a station recipe whose floor is below `fired_from`: the
/// lowest advancement among the sections that fire its output from the
/// hold, `None` when no section fires it. A station that could not build
/// such a section must not make its ammo, so rail slugs need a station that
/// builds railguns. `None` for a ship recipe, which has no floor.
pub fn recipe_floor_fault(recipe: &RecipeDesign, fired_from: Option<f32>) -> Option<String> {
    let CraftSiteType::Station { advancement, .. } = recipe.site else {
        return None;
    };
    let tier = fired_from?;
    (advancement < tier).then(|| {
        format!(
            "the recipe '{}' makes '{}' at station advancement {advancement}, below {tier}, the \
             lowest advancement of a section that fires it; a station must not make ammo for a \
             section it cannot build",
            recipe.id,
            recipe.output_item()
        )
    })
}

/// The faults of `recipe` that the prices and masses of its items cause:
/// a batch whose inputs at ask plus the fee are worth less than its output
/// at bid (lot-exact), and an output heavier than the inputs. Empty when an
/// input or the output is no item in `items`. A pack that last set one of
/// those items can cause them as well as the pack that defines the recipe.
pub fn recipe_value_faults(recipe: &RecipeDesign, items: &GameItems) -> Vec<String> {
    let id = &recipe.id;
    let (output, output_count) = (&recipe.output.0, recipe.output.1);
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
    if let Some(message) = price_fault(
        id,
        output_design,
        output_count,
        recipe.site.fee_cr(),
        &inputs,
    ) {
        faults.push(message);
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
/// their reference ask plus `fee_cr` are worth less than `output_count` of
/// `output` at its reference bid, so buying the inputs, crafting and
/// selling the output would gain credits. `None` when a batch costs at
/// least what it sells for.
///
/// Compared exactly over the price lots, since one item of a lot of 100 is
/// worth a fraction of a credit; the message rounds the two figures.
fn price_fault(
    id: &RecipeDesignId,
    output: &ItemDesign,
    output_count: u32,
    fee_cr: u32,
    inputs: &[(&ItemDesign, u32)],
) -> Option<String> {
    fn gcd(a: u128, b: u128) -> u128 {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    // A price_lot of 0 is the item's own fault; the rule cannot price it.
    if output.price_lot == 0 || inputs.iter().any(|(input, _)| input.price_lot == 0) {
        return None;
    }
    // Every u32 lot divides `scale`, so each side below is a whole number
    // of credits times `scale`.
    let scale = inputs
        .iter()
        .map(|(input, _)| u128::from(input.price_lot))
        .fold(u128::from(output.price_lot), |scale, lot| {
            scale / gcd(scale, lot) * lot
        });
    let cost = inputs
        .iter()
        .map(|(input, count)| {
            u128::from(input.ask_cr) * u128::from(*count) * (scale / u128::from(input.price_lot))
        })
        .sum::<u128>()
        + u128::from(fee_cr) * scale;
    let earns = u128::from(output.bid_cr)
        * u128::from(output_count)
        * (scale / u128::from(output.price_lot));
    (cost < earns).then(|| {
        format!(
            "the recipe '{id}' costs {} cr (its inputs at ask plus the {fee_cr} cr fee) and its \
             output sells for {} cr at bid; a recipe must not cost less than its output sells for",
            cost as f64 / scale as f64,
            earns as f64 / scale as f64,
        )
    })
}

/// Why a Make queues nothing, in check order.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CraftRefusalType {
    /// A batch count of zero, or above [`CRAFT_BATCHES_MAX`].
    BadBatches,
    /// A station recipe, and the ship is not docked at a living station that
    /// offers Craft and whose advancement reaches the recipe's floor. The
    /// view hides such a recipe.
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
    /// The chain has more steps than the queue has free entries.
    QueueFull {
        /// Steps the chain needs.
        need: usize,
        /// Entries free in the queue.
        free: usize,
    },
    /// The ship holds fewer credits than the fees and the buys.
    ShortCredits {
        /// The fees and the buys.
        need: u64,
        /// What the ship holds.
        have: u32,
    },
    /// The docked station's balance after the fees and the buys would not
    /// fit in a `u32`.
    CreditOverflow,
}

/// The living station that offers Craft a ship is docked at, as a Make
/// reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CraftStationAt {
    /// Its [`StationAdvancement`](crate::markers::StationAdvancement).
    pub advancement: f32,
    /// The player owns it: its recipes take no fee.
    pub owned: bool,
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

/// Everything a Make reads: the site, the stocks the player owns here, the
/// docked market, the balances and the queue.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CraftStocks {
    /// The living Craft station the ship is docked at; `None` at none.
    pub station: Option<CraftStationAt>,
    /// Each own stock, in source order: the ship's hold less what running
    /// repair jobs hold back, then the docked station's Storage, then the
    /// owned holds docked here. The Takes table has one column per stock.
    pub stocks: Vec<BTreeMap<ItemDesignId, u32>>,
    /// The docked market's offers, by item; empty with no market to buy
    /// from.
    pub market: BTreeMap<ItemDesignId, CraftOffer>,
    /// The docked station's balance, which takes the fees and the buys;
    /// `None` when the ship is docked at no station.
    pub station_cr: Option<u32>,
    /// The ship's balance.
    pub own_cr: u32,
    /// Entries the ship's queue holds already.
    pub queued: usize,
}

/// One step a Make queues: `batches` batches of `recipe`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CraftPlanStep {
    /// The recipe.
    pub recipe: RecipeDesignId,
    /// Batches, above zero.
    pub batches: u32,
    /// The index in [`CraftPlan::steps`] of the step whose input this one
    /// makes; `None` for the step the player asked for.
    pub parent: Option<usize>,
    /// Units of the output the parent takes; the rest goes to the hold.
    pub feeds: u32,
    /// The inputs that leave the stocks and the market into this step at
    /// Make, by item. A sub-step's output joins its parent's at run time.
    pub held: BTreeMap<ItemDesignId, u32>,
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
}

/// A planned Make: the steps it queues, where every input comes from, and
/// what it pays.
#[derive(Clone, Debug, PartialEq)]
pub struct CraftPlan {
    /// The steps in run order: every step after the steps that feed it, the
    /// asked step last.
    pub steps: Vec<CraftPlanStep>,
    /// Every item the chain takes, by item id.
    pub takes: Vec<CraftTake>,
    /// The fees of every station step, paid to the docked station at Make.
    pub fee_cr: u64,
    /// What the buys cost, paid to the docked market at Make.
    pub buy_cr: u64,
    /// Game seconds the steps run, one after another.
    pub secs: f32,
}

impl CraftPlan {
    /// The fees and the buys.
    pub fn cost_cr(&self) -> u64 {
        self.fee_cr + self.buy_cr
    }

    /// Units of `item` bought, by the takes.
    pub fn bought(&self) -> impl Iterator<Item = (&ItemDesignId, u32)> + '_ {
        self.takes
            .iter()
            .filter(|take| take.bought > 0)
            .map(|take| (&take.item, take.bought))
    }
}

/// The working state of one [`plan_craft`].
#[derive(Clone)]
struct CraftPlanner<'a> {
    recipes: &'a GameRecipes,
    station: Option<CraftStationAt>,
    stocks: Vec<BTreeMap<ItemDesignId, u32>>,
    market: BTreeMap<ItemDesignId, CraftOffer>,
    steps: Vec<CraftPlanStep>,
    takes: BTreeMap<ItemDesignId, CraftTake>,
    fee_cr: u64,
}

impl CraftPlanner<'_> {
    /// Queue `batches` of `recipe` after the steps that make what the own
    /// stocks lack; returns its index. `making` holds the recipes above it,
    /// so a recipe loop buys instead of recursing.
    fn step(
        &mut self,
        recipe: &RecipeDesign,
        batches: u32,
        making: &mut Vec<RecipeDesignId>,
    ) -> Result<usize, CraftRefusalType> {
        making.push(recipe.id.clone());
        let mut held = BTreeMap::new();
        let mut children = Vec::new();
        for (item, count) in &recipe.inputs {
            let need = count.saturating_mul(batches);
            let (direct, child) = self.source(item, need, making)?;
            if direct > 0 {
                held.insert(item.clone(), direct);
            }
            children.extend(child);
        }
        making.pop();
        let owned = self.station.is_some_and(|at| at.owned);
        self.fee_cr += u64::from(recipe.site.fee_at(owned)) * u64::from(batches);
        let index = self.steps.len();
        self.steps.push(CraftPlanStep {
            recipe: recipe.id.clone(),
            batches,
            parent: None,
            feeds: 0,
            held,
        });
        for child in children {
            self.steps[child].parent = Some(index);
        }
        Ok(index)
    }

    /// Cover `need` of `item`: the own stocks in order, then a step of the
    /// recipe that makes it here, then the market. Returns the units that
    /// leave the stocks and the market, and the feeding step.
    fn source(
        &mut self,
        item: &ItemDesignId,
        need: u32,
        making: &mut Vec<RecipeDesignId>,
    ) -> Result<(u32, Option<usize>), CraftRefusalType> {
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
        });
        for (sum, taken) in take.from.iter_mut().zip(&from) {
            *sum += taken;
        }
        if left == 0 {
            return Ok((need, None));
        }
        let own = need - left;
        let advancement = self.station.map(|at| at.advancement);
        let maker = self.recipes.iter().find(|recipe| {
            recipe.output_item() == item
                && recipe.site.runs_at(advancement)
                && !making.contains(&recipe.id)
        });
        if let Some(maker) = maker {
            let before = self.clone();
            let batches = left.div_ceil(maker.output_count().max(1));
            match self.step(maker, batches, making) {
                Ok(child) => {
                    self.steps[child].feeds = left;
                    if let Some(take) = self.takes.get_mut(item) {
                        take.made += left;
                    }
                    return Ok((own, Some(child)));
                }
                Err(refusal) => {
                    *self = before;
                    if self.market.get(item).map_or(0, |offer| offer.stock) < left {
                        return Err(refusal);
                    }
                }
            }
        }
        let have = self.market.get(item).map_or(0, |offer| offer.stock);
        if have < left {
            return Err(CraftRefusalType::ShortInput {
                item: item.clone(),
                need: u64::from(need),
                have: u64::from(own) + u64::from(have),
            });
        }
        if let Some(offer) = self.market.get_mut(item) {
            offer.stock -= left;
        }
        if let Some(take) = self.takes.get_mut(item) {
            take.bought += left;
        }
        Ok((need, None))
    }
}

/// Plan a Make of `batches` batches of `recipe` with `stocks`: the steps it
/// queues (craftable prerequisites first), where each input comes from and
/// what it pays. Inputs come from the own stocks in order, then from a
/// step of the recipe that makes them here, then from the docked market at
/// its quote. Checks run in [`CraftRefusalType`] order; planning changes
/// nothing.
pub fn plan_craft(
    recipes: &GameRecipes,
    recipe: &RecipeDesign,
    batches: u32,
    stocks: &CraftStocks,
) -> Result<CraftPlan, CraftRefusalType> {
    if batches == 0 || batches > CRAFT_BATCHES_MAX {
        return Err(CraftRefusalType::BadBatches);
    }
    if !recipe.site.runs_at(stocks.station.map(|at| at.advancement)) {
        return Err(CraftRefusalType::NotAtCraftStation);
    }
    let mut planner = CraftPlanner {
        recipes,
        station: stocks.station,
        stocks: stocks.stocks.clone(),
        market: stocks.market.clone(),
        steps: Vec::new(),
        takes: BTreeMap::new(),
        fee_cr: 0,
    };
    planner.step(recipe, batches, &mut Vec::new())?;
    let free = CRAFT_QUEUE_MAX.saturating_sub(stocks.queued);
    if planner.steps.len() > free {
        return Err(CraftRefusalType::QueueFull {
            need: planner.steps.len(),
            free,
        });
    }
    let buy_cr: u64 = planner
        .takes
        .values()
        .filter(|take| take.bought > 0)
        .map(|take| stocks.market[&take.item].price.buy_cr(take.bought))
        .sum();
    let cost = planner.fee_cr + buy_cr;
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
    let secs = planner
        .steps
        .iter()
        .map(|step| recipes.design(&step.recipe).duration_secs * step.batches as f32)
        .sum();
    Ok(CraftPlan {
        steps: planner.steps,
        takes: planner.takes.into_values().collect(),
        fee_cr: planner.fee_cr,
        buy_cr,
        secs,
    })
}

/// The most batches of `recipe` a Make can queue with `stocks`, at most
/// [`CRAFT_BATCHES_MAX`]: what the own stocks, the sub-crafts, the market,
/// the balance and the free queue entries cover. Zero when one batch is
/// refused.
pub fn craft_max(recipes: &GameRecipes, recipe: &RecipeDesign, stocks: &CraftStocks) -> u32 {
    let passes = |batches| plan_craft(recipes, recipe, batches, stocks).is_ok();
    if !passes(1) {
        return 0;
    }
    let (mut low, mut high) = (1, CRAFT_BATCHES_MAX);
    while low < high {
        let mid = (low + high).div_ceil(2);
        if passes(mid) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}

/// One fault per recipe after the first that makes an output an earlier
/// recipe of `recipes` makes, keyed by the later recipe's id: a Make picks
/// its sub-craft by output, so each output has one recipe.
pub fn recipe_output_faults<'a>(
    recipes: impl IntoIterator<Item = &'a RecipeDesign>,
) -> Vec<(RecipeDesignId, String)> {
    let mut first: BTreeMap<&ItemDesignId, &RecipeDesignId> = BTreeMap::new();
    let mut faults = Vec::new();
    for recipe in recipes {
        match first.get(recipe.output_item()) {
            Some(earlier) => faults.push((
                recipe.id.clone(),
                format!(
                    "recipe '{}' makes '{}', which recipe '{earlier}' makes: one recipe per \
                     output",
                    recipe.id,
                    recipe.output_item()
                ),
            )),
            None => {
                first.insert(recipe.output_item(), &recipe.id);
            }
        }
    }
    faults
}

/// The whole batches of `recipe` the hold `hold` and the balance `own_cr`
/// cover, at most [`CRAFT_BATCHES_MAX`], with no fee at a station the player
/// owns (`owned`). Zero when one input or the fee is short.
pub fn craft_batches_max(
    recipe: &RecipeDesign,
    owned: bool,
    hold: &ShipInventory,
    own_cr: u32,
) -> u32 {
    let by_inputs = recipe
        .inputs
        .iter()
        .map(|(item, count)| hold.count(item) / (*count).max(1))
        .min()
        .unwrap_or(0);
    let by_fee = match recipe.site.fee_at(owned) {
        0 => u32::MAX,
        fee => own_cr / fee,
    };
    by_inputs.min(by_fee).min(CRAFT_BATCHES_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{inventory::prelude::ItemRoleType, test_support::test_items};

    fn recipe(
        id: &str,
        inputs: &[(&str, u32)],
        output: (&str, u32),
        site: CraftSiteType,
    ) -> RecipeDesign {
        RecipeDesign {
            id: RecipeDesignId::from(id),
            inputs: inputs
                .iter()
                .map(|(item, count)| (ItemDesignId::from(*item), *count))
                .collect(),
            output: (ItemDesignId::from(output.0), output.1),
            duration_secs: 8.0,
            site,
        }
    }

    /// The base PDC recipe: one iron and one stone ore to 100 rounds.
    fn pdc() -> RecipeDesign {
        recipe(
            "base/pdc_round",
            &[("IronOre", 1), ("StoneOre", 1)],
            ("PdcRound", 100),
            CraftSiteType::Ship,
        )
    }

    /// The base alloy plate: two iron and one carbon ore and 30 cr, at a
    /// station of advancement 0.25 or more.
    fn alloy() -> RecipeDesign {
        recipe(
            "base/alloy_plate",
            &[("IronOre", 2), ("CarbonOre", 1)],
            ("AlloyPlate", 1),
            CraftSiteType::Station {
                fee_cr: 30,
                advancement: 0.25,
            },
        )
    }

    /// The base rail slug: two iron ore and 10 cr, at a station of
    /// advancement 0.5 or more, the railgun lance's.
    fn slug() -> RecipeDesign {
        recipe(
            "base/rail_slug",
            &[("IronOre", 2)],
            ("RailSlug", 1),
            CraftSiteType::Station {
                fee_cr: 10,
                advancement: 0.5,
            },
        )
    }

    /// A living Craft station of `advancement` the player does not own, as a
    /// Make reads it.
    fn at_station(advancement: f32) -> CraftStationAt {
        CraftStationAt {
            advancement,
            owned: false,
        }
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
        assert!(recipe_faults(&pdc(), &items).is_empty());
        assert!(recipe_faults(&alloy(), &items).is_empty());
    }

    #[test]
    fn recipe_faults_name_every_broken_rule() {
        let items = test_items();
        let mut bad = recipe(
            "",
            &[
                ("IronOre", 0),
                ("IronOre", 1),
                ("Unobtainium", 1),
                ("Rations", 1),
            ],
            ("Rations", 0),
            CraftSiteType::Ship,
        );
        bad.duration_secs = f32::NAN;
        assert_eq!(
            recipe_faults(&bad, &items),
            [
                "a recipe has an empty id",
                "the recipe '' takes 0 of 'IronOre'",
                "the recipe '' lists the input 'IronOre' twice",
                "the recipe '' takes 'Unobtainium', which is no item",
                "the recipe '' takes its own output 'Rations'",
                "the recipe '' makes 0 of 'Rations'",
                "the recipe '' runs NaN s a batch; it must be finite and above 0",
            ]
        );
        let none = recipe("x", &[], ("Nothing", 1), CraftSiteType::Ship);
        assert_eq!(
            recipe_faults(
                &RecipeDesign {
                    duration_secs: 0.0,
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

    /// Inputs at ask plus the fee must be worth at least the output at bid:
    /// the alloy plate costs 70 cr and sells for 68 at 30 cr, and a 27 cr
    /// fee would pay.
    #[test]
    fn a_recipe_that_costs_less_than_its_output_sells_for_is_refused() {
        let items = test_items();
        let cheap = RecipeDesign {
            site: CraftSiteType::Station {
                fee_cr: 27,
                advancement: 0.25,
            },
            ..alloy()
        };
        assert_eq!(
            recipe_faults(&cheap, &items),
            [
                "the recipe 'base/alloy_plate' costs 67 cr (its inputs at ask plus the 27 cr fee) \
              and its output sells for 68 cr at bid; a recipe must not cost less than its output \
              sells for"
            ]
        );
        let even = RecipeDesign {
            site: CraftSiteType::Station {
                fee_cr: 28,
                advancement: 0.25,
            },
            ..alloy()
        };
        assert!(recipe_faults(&even, &items).is_empty());
    }

    /// One PDC round is a share of a lot of 100: 300 rounds at 7 cr a
    /// hundred sell for 21 cr, more than 20 cr of ore, and 280 for 19.6.
    #[test]
    fn the_price_rule_counts_a_share_of_a_price_lot() {
        let items = test_items();
        let rounds = |count| RecipeDesign {
            output: (ItemRoleType::PdcRound.into(), count),
            ..pdc()
        };
        assert!(recipe_faults(&rounds(280), &items)
            .iter()
            .all(|fault| !fault.contains("sells for")));
        assert!(recipe_faults(&rounds(300), &items)
            .iter()
            .any(|fault| fault.contains("costs 20 cr") && fault.contains("sells for 21 cr")));
    }

    /// An output never weighs more than its inputs, so it always fits the
    /// hold they leave: 20 kg of ore makes at most 100 rounds of 0.2 kg.
    #[test]
    fn a_recipe_whose_output_outweighs_its_inputs_is_refused() {
        let items = test_items();
        let heavy = RecipeDesign {
            output: (ItemRoleType::PdcRound.into(), 101),
            ..pdc()
        };
        assert!(recipe_faults(&heavy, &items).contains(
            &"the recipe 'base/pdc_round' makes 20200 g from 20000 g of inputs; an output must \
              not weigh more than its inputs"
                .to_string()
        ));
    }

    #[test]
    fn the_max_batches_are_what_the_hold_and_the_balance_cover() {
        let ore = hold(&[("IronOre", 7), ("StoneOre", 5), ("CarbonOre", 9)]);
        assert_eq!(craft_batches_max(&pdc(), false, &ore, 0), 5);
        assert_eq!(craft_batches_max(&alloy(), false, &ore, 1_000), 3);
        assert_eq!(craft_batches_max(&alloy(), false, &ore, 59), 1);
        assert_eq!(
            craft_batches_max(&pdc(), false, &hold(&[("IronOre", 7)]), 0),
            0
        );
    }

    /// The chain a repair kit makes from ore: hull plates from iron, a
    /// panel from plates, a kit from a panel and plates.
    fn chain() -> GameRecipes {
        GameRecipes::new([
            recipe(
                "base/hull_plate",
                &[("IronOre", 2)],
                ("HullPlate", 1),
                CraftSiteType::Ship,
            ),
            recipe(
                "base/section_panel",
                &[("HullPlate", 2)],
                ("SectionPanel", 1),
                CraftSiteType::Ship,
            ),
            recipe(
                "base/repair_kit",
                &[("SectionPanel", 1), ("HullPlate", 1)],
                ("RepairKit", 1),
                CraftSiteType::Ship,
            ),
            alloy(),
            pdc(),
        ])
    }

    fn stock(stacks: &[(&str, u32)]) -> BTreeMap<ItemDesignId, u32> {
        stacks
            .iter()
            .map(|(item, count)| (ItemDesignId::from(*item), *count))
            .collect()
    }

    fn offer(item: &str, stock: u32) -> (ItemDesignId, CraftOffer) {
        let item = ItemDesignId::from(item);
        let price = test_items().get(&item).unwrap().reference_price();
        (item, CraftOffer { price, stock })
    }

    fn take<'a>(plan: &'a CraftPlan, item: &str) -> &'a CraftTake {
        plan.takes
            .iter()
            .find(|take| take.item.as_str() == item)
            .unwrap()
    }

    /// One Make of a kit with only ore aboard queues the plates, then the
    /// panel, then the kit, each after the steps that feed it, and every
    /// input leaves at Make.
    #[test]
    fn a_make_queues_the_craftable_prerequisites_first() {
        let recipes = chain();
        let stocks = CraftStocks {
            stocks: vec![stock(&[("IronOre", 6)])],
            own_cr: 0,
            ..default()
        };
        let plan = plan_craft(
            &recipes,
            recipes.design(&"base/repair_kit".into()),
            1,
            &stocks,
        )
        .expect("ore covers the chain");
        let order: Vec<(&str, u32, Option<usize>, u32)> = plan
            .steps
            .iter()
            .map(|step| (step.recipe.as_str(), step.batches, step.parent, step.feeds))
            .collect();
        assert_eq!(
            order,
            vec![
                ("base/hull_plate", 2, Some(1), 2),
                ("base/section_panel", 1, Some(3), 1),
                ("base/hull_plate", 1, Some(3), 1),
                ("base/repair_kit", 1, None, 0),
            ]
        );
        assert_eq!(plan.steps[0].held, stock(&[("IronOre", 4)]));
        assert_eq!(plan.steps[1].held, BTreeMap::new());
        assert_eq!(plan.steps[3].held, BTreeMap::new());
        assert_eq!(take(&plan, "IronOre").from, vec![6]);
        assert_eq!(take(&plan, "HullPlate").made, 3);
        assert_eq!((plan.cost_cr(), plan.secs), (0, 40.0));
    }

    /// An input comes from the ship, then Storage, then an own docked ship,
    /// then a sub-craft, then the market: a later source covers only what
    /// the earlier ones lack.
    #[test]
    fn an_input_comes_from_the_own_stocks_in_order_then_a_sub_craft_then_the_market() {
        let recipes = chain();
        let kit = recipes.design(&"base/repair_kit".into());
        let mut stocks = CraftStocks {
            stocks: vec![
                stock(&[("HullPlate", 1)]),
                stock(&[("HullPlate", 1)]),
                stock(&[("HullPlate", 1), ("IronOre", 1)]),
            ],
            market: BTreeMap::from([offer("IronOre", 10)]),
            own_cr: 1_000,
            ..default()
        };
        let plan = plan_craft(&recipes, kit, 1, &stocks).unwrap();
        assert_eq!(take(&plan, "HullPlate").from, vec![1, 1, 1]);
        assert_eq!(take(&plan, "HullPlate").made, 0);
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(take(&plan, "SectionPanel").made, 1);

        stocks.stocks[0] = stock(&[("HullPlate", 0)]);
        let plan = plan_craft(&recipes, kit, 1, &stocks).unwrap();
        let ore = take(&plan, "IronOre");
        assert_eq!((ore.from.clone(), ore.bought), (vec![0, 0, 1], 1));
        assert_eq!(take(&plan, "HullPlate").made, 1);
        assert_eq!(plan.buy_cr, 16);
    }

    /// What the own stocks and the sub-crafts lack is bought at the quote
    /// with the fees; a market that holds too little refuses the Make by
    /// the first short input, and a balance short of the buys refuses it.
    #[test]
    fn a_buy_covers_the_shortfall_and_refuses_past_the_market_or_the_balance() {
        let recipes = chain();
        let station = Some(CraftStationAt {
            advancement: 0.25,
            owned: false,
        });
        let stocks = CraftStocks {
            station,
            stocks: vec![stock(&[("IronOre", 2)])],
            market: BTreeMap::from([offer("IronOre", 3), offer("CarbonOre", 1)]),
            station_cr: Some(0),
            own_cr: 1_000,
            queued: 0,
        };
        let plan = plan_craft(&recipes, &alloy(), 1, &stocks).unwrap();
        assert_eq!((plan.fee_cr, plan.buy_cr), (30, 8));
        assert_eq!(
            plan_craft(&recipes, &alloy(), 2, &stocks),
            Err(CraftRefusalType::ShortInput {
                item: ItemDesignId::from("CarbonOre"),
                need: 2,
                have: 1,
            })
        );
        let poor = CraftStocks {
            own_cr: 37,
            ..stocks.clone()
        };
        assert_eq!(
            plan_craft(&recipes, &alloy(), 1, &poor),
            Err(CraftRefusalType::ShortCredits { need: 38, have: 37 })
        );
        assert_eq!(craft_max(&recipes, &alloy(), &stocks), 1);
        let full = CraftStocks {
            station_cr: Some(u32::MAX - 37),
            ..stocks
        };
        assert_eq!(
            plan_craft(&recipes, &alloy(), 1, &full),
            Err(CraftRefusalType::CreditOverflow)
        );
    }

    /// The queue holds eight entries: a chain that needs more than the
    /// free entries is refused whole, and the max counts only what fits.
    #[test]
    fn a_make_past_the_eight_entry_queue_is_refused_whole() {
        let recipes = chain();
        let kit = recipes.design(&"base/repair_kit".into());
        let stocks = CraftStocks {
            stocks: vec![stock(&[("IronOre", 600)])],
            queued: CRAFT_QUEUE_MAX - 3,
            ..default()
        };
        assert_eq!(
            plan_craft(&recipes, kit, 1, &stocks),
            Err(CraftRefusalType::QueueFull { need: 4, free: 3 })
        );
        assert_eq!(craft_max(&recipes, kit, &stocks), 0);
        let room = CraftStocks {
            queued: CRAFT_QUEUE_MAX - 4,
            ..stocks
        };
        assert_eq!(craft_max(&recipes, kit, &room), 100);
    }

    /// A Make checks the batch count and the site before it sources; a
    /// station below a recipe's advancement refuses it, one at the floor
    /// takes it, and a ship recipe has no floor.
    #[test]
    fn a_make_refuses_bad_batches_and_a_site_below_the_floor() {
        use CraftRefusalType::*;
        let recipes = GameRecipes::new([slug(), pdc()]);
        let at = |advancement| CraftStocks {
            station: Some(at_station(advancement)),
            stocks: vec![stock(&[("IronOre", 4), ("StoneOre", 1)])],
            station_cr: Some(0),
            own_cr: 100,
            ..default()
        };
        assert_eq!(plan_craft(&recipes, &pdc(), 0, &at(0.0)), Err(BadBatches));
        assert_eq!(
            plan_craft(&recipes, &pdc(), CRAFT_BATCHES_MAX + 1, &at(0.0)),
            Err(BadBatches)
        );
        assert_eq!(
            plan_craft(&recipes, &slug(), 1, &CraftStocks::default()),
            Err(NotAtCraftStation)
        );
        assert_eq!(
            plan_craft(&recipes, &slug(), 1, &at(0.49)),
            Err(NotAtCraftStation)
        );
        assert!(plan_craft(&recipes, &slug(), 1, &at(0.5)).is_ok());
        assert!(plan_craft(&recipes, &pdc(), 1, &at(0.0)).is_ok());
    }

    /// At a station the player owns a station recipe takes no fee.
    #[test]
    fn an_owned_station_crafts_station_recipes_for_no_fee() {
        let recipes = chain();
        let stocks = CraftStocks {
            station: Some(CraftStationAt {
                advancement: 0.25,
                owned: true,
            }),
            stocks: vec![stock(&[("IronOre", 6), ("CarbonOre", 3)])],
            station_cr: Some(40),
            ..default()
        };
        let plan = plan_craft(&recipes, &alloy(), 3, &stocks).unwrap();
        assert_eq!(plan.cost_cr(), 0);
        assert_eq!(craft_max(&recipes, &alloy(), &stocks), 3);
    }

    /// Two recipes for one output are a fault on the later one: a Make
    /// picks its sub-craft by output.
    #[test]
    fn two_recipes_for_one_output_are_refused() {
        let twin = recipe(
            "mod/pdc_round",
            &[("IronOre", 2)],
            ("PdcRound", 100),
            CraftSiteType::Ship,
        );
        let faults = recipe_output_faults([&pdc(), &alloy(), &twin]);
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].0, RecipeDesignId::from("mod/pdc_round"));
        assert!(faults[0].1.contains("base/pdc_round"));
    }

    /// A station recipe of ammo starts at the lowest advancement among the
    /// sections that fire it: slugs below the railgun's 0.5 are refused, at
    /// it they pass. A ship recipe and an output no section fires have no
    /// floor to meet, and a floor outside [0, 1] is a shape fault.
    #[test]
    fn a_station_ammo_recipe_below_the_sections_that_fire_it_is_refused() {
        let low = RecipeDesign {
            site: CraftSiteType::Station {
                fee_cr: 10,
                advancement: 0.25,
            },
            ..slug()
        };
        assert_eq!(
            recipe_floor_fault(&low, Some(0.5)).as_deref(),
            Some(
                "the recipe 'base/rail_slug' makes 'RailSlug' at station advancement 0.25, below \
                 0.5, the lowest advancement of a section that fires it; a station must not make \
                 ammo for a section it cannot build"
            )
        );
        assert_eq!(recipe_floor_fault(&slug(), Some(0.5)), None);
        assert_eq!(recipe_floor_fault(&low, None), None);
        assert_eq!(recipe_floor_fault(&pdc(), Some(0.5)), None);
        let unbounded = RecipeDesign {
            site: CraftSiteType::Station {
                fee_cr: 10,
                advancement: 1.5,
            },
            ..slug()
        };
        assert!(recipe_faults(&unbounded, &test_items()).contains(
            &"the recipe 'base/rail_slug' needs station advancement 1.5; it must be a finite \
              number in [0, 1]"
                .to_string()
        ));
    }
}
