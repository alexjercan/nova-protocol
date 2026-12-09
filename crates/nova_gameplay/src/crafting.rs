//! Crafting recipes: what a ship makes from items in its hold, where, and
//! the rules a craft job plans each batch by.
//!
//! A [`RecipeDesign`] is authored content keyed by a [`RecipeDesignId`]. It
//! names the items one batch takes, the one stack it makes, the game
//! seconds a batch runs, its site and its [`CraftTierType`]. Each step of a
//! craft runs in one [`CraftModeType`] ([`RecipeDesign::mode_at`]):
//!
//! - On the ship, free, on any player hull anywhere: a
//!   [`CraftSiteType::Ship`] recipe that no research node opens, or one a
//!   node the player holds opens ([`ship_recipes`]).
//! - At the station, while the ship is docked at, or is, a living station
//!   that offers
//!   [`StationServiceType::Craft`](crate::markers::StationServiceType::Craft)
//!   and crafts the recipe ([`RecipeDesign::runs_at`]): the recipe's tier
//!   is at most the station's tier, or research there opens it: the
//!   station's own [`StationResearch`], and at a station the player owns
//!   the [`PlayerResearch`] too. The station takes the recipe's station fee
//!   per batch, none at a station the player owns
//!   ([`CraftStationAt::owned`]) and none for a recipe the player's research
//!   opens ([`CraftStationAt::researched`]), which the station must still
//!   run. A ship recipe whose node the player does not hold runs here too,
//!   for its `station_fee_cr`.
//!
//! A ship recipe is [`CraftTierType::T1`]. The mod merge publishes the effective
//! recipes as [`GameRecipes`]; [`recipe_faults`], [`recipe_floor_fault`]
//! and [`recipe_tier_faults`] are the rules the merge and content lint
//! share. Which station may build a section is the research tree's rule
//! (`crate::research`).
//!
//! A craft queues a chain of steps on the ship's craft queue (`nova_ship`'s
//! `ShipCraftQueue`, which holds any number of steps). [`plan_craft`]
//! plans it: each input comes from the own stocks in source order, then
//! from a step of the recipe that makes it where the ship is (queued
//! first, as in Factorio), then from the docked market at its quote. The
//! chain holds one step per recipe: the batches every input of the recipe's
//! output needs, summed, after every step that feeds it. Every input
//! leaves at Craft, and the fees and buys are paid then; a step only turns
//! held inputs into its output over game time. Each output has one recipe
//! ([`recipe_output_faults`]), so a sub-craft is never a choice.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use bevy::prelude::*;

use crate::{
    inventory::prelude::{GameItems, ItemDesignId, ShipInventory},
    markers::StationAdvancement,
    market::ItemPrice,
    research::prelude::{GameResearchTree, PlayerResearch, ResearchNodeDesignId, StationResearch},
};

/// Glob-import surface: `use nova_gameplay::crafting::prelude::*`.
pub mod prelude {
    pub use super::{
        craft_batches_max, craft_max, plan_craft, plan_craft_short, plan_recipe_requirements,
        recipe_faults, recipe_floor_fault, recipe_making, recipe_output_faults,
        recipe_shape_faults, recipe_tier_faults, recipe_value_faults, ship_recipes, CraftModeType,
        CraftOffer, CraftPlan, CraftPlanStep, CraftRefusalType, CraftSiteType, CraftStationAt,
        CraftStocks, CraftTake, CraftTierType, GameRecipes, RecipeDesign, RecipeDesignId,
        RecipeRequirements, CRAFT_BATCHES_MAX,
    };
}

/// The most batches one craft may queue. Bounds the batch count a player
/// types or a Max press picks, so a step's totals stay small.
pub const CRAFT_BATCHES_MAX: u32 = 999;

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

/// The tier of a recipe, a station or a research band: the chip the Craft
/// view shows. A station's tier comes from its advancement
/// ([`Self::at_advancement`]); it crafts every station recipe at or below
/// it, and any station recipe research there opens
/// ([`CraftStationAt::recipes`]). A recipe's tier
/// is never below the tier of a recipe that makes one of its inputs
/// ([`recipe_tier_faults`]), so a station that crafts a recipe can craft its
/// whole chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CraftTierType {
    /// Every station, and every ship recipe.
    T1,
    /// A station from advancement 0.25.
    T2,
    /// A station from advancement 0.5.
    T3,
}

impl CraftTierType {
    /// Every tier, lowest first.
    pub const ALL: [Self; 3] = [Self::T1, Self::T2, Self::T3];

    /// The lowest advancement of a station of the tier. Lint holds the
    /// threshold of a node that opens a recipe of this tier at or above it.
    pub const fn floor(self) -> f32 {
        match self {
            Self::T1 => 0.0,
            Self::T2 => 0.25,
            Self::T3 => 0.5,
        }
    }

    /// The native tier of a station at `advancement`: the highest tier whose
    /// [`Self::floor`] it reaches. Research never moves it.
    pub fn at_advancement(advancement: f32) -> Self {
        Self::ALL
            .into_iter()
            .rev()
            .find(|tier| advancement >= tier.floor())
            .unwrap_or(Self::T1)
    }

    /// The chip a row shows: `T1`, `T2` or `T3`.
    pub const fn tag(self) -> &'static str {
        match self {
            Self::T1 => "T1",
            Self::T2 => "T2",
            Self::T3 => "T3",
        }
    }
}

impl fmt::Display for CraftTierType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.tag())
    }
}

/// Where a recipe runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub enum CraftSiteType {
    /// On the ship itself, free, on every player hull, anywhere, docked or
    /// not, once the player may ([`ship_recipes`]); else at a station like
    /// a station recipe, for `station_fee_cr`. A ship recipe is
    /// [`CraftTierType::T1`] ([`recipe_shape_faults`]).
    Ship {
        /// Credits a station takes per finished batch when the step runs
        /// there ([`CraftModeType::Station`]).
        station_fee_cr: u32,
    },
    /// Docked at a living station that offers Craft and crafts the recipe
    /// ([`RecipeDesign::runs_at`]); the station takes `fee_cr` from the ship
    /// per batch.
    Station {
        /// Credits the station takes per finished batch.
        fee_cr: u32,
    },
}

impl CraftSiteType {
    /// The fee one batch run in `mode` pays: none on the ship, none where
    /// the station waives it (`waived`, [`CraftStationAt::waives`]), else
    /// the station fee.
    pub fn fee_in(self, mode: CraftModeType, waived: bool) -> u32 {
        match (mode, self) {
            (CraftModeType::Ship, _) => 0,
            (CraftModeType::Station, _) if waived => 0,
            (
                CraftModeType::Station,
                Self::Ship {
                    station_fee_cr: fee,
                },
            )
            | (CraftModeType::Station, Self::Station { fee_cr: fee }) => fee,
        }
    }

    /// The tag a tile and the focus card show: `SHIP` or `STATION`.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Ship { .. } => "SHIP",
            Self::Station { .. } => "STATION",
        }
    }
}

/// How one queued step runs: the mode a craft picked
/// ([`RecipeDesign::mode_at`]), saved with the step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CraftModeType {
    /// On the ship, free: a [`CraftSiteType::Ship`] recipe in
    /// [`ship_recipes`]. It runs only while the recipe stays there.
    Ship,
    /// At the station: it runs only while the hull is docked at, or is, a
    /// living Craft station that [`RecipeDesign::runs_at`]. The fee left at
    /// Craft.
    Station,
}

/// The ship recipes of `recipes` a player hull runs on board with the
/// research nodes `held`: each [`CraftSiteType::Ship`] recipe no node of
/// `tree` opens, and each one a node in `held` opens. Research lint holds
/// each ship recipe to one opener at most.
pub fn ship_recipes(
    recipes: &GameRecipes,
    tree: &GameResearchTree,
    held: &BTreeSet<ResearchNodeDesignId>,
) -> BTreeSet<RecipeDesignId> {
    let gated: BTreeMap<&RecipeDesignId, &ResearchNodeDesignId> = tree
        .iter()
        .flat_map(|node| node.recipes().map(move |recipe| (recipe, &node.id)))
        .collect();
    recipes
        .iter()
        .filter(|recipe| matches!(recipe.site, CraftSiteType::Ship { .. }))
        .filter(|recipe| {
            gated
                .get(&recipe.id)
                .is_none_or(|node| held.contains(*node))
        })
        .map(|recipe| recipe.id.clone())
        .collect()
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
    /// Its research band; a ship recipe is [`CraftTierType::T1`].
    pub tier: CraftTierType,
}

impl RecipeDesign {
    /// Whether the recipe runs at the living Craft station `station`, the
    /// one the ship is docked at or is: at a station of its tier or above
    /// with no research node, and at a station whose research opens it. A
    /// ship recipe is T1, so every Craft station runs it.
    pub fn runs_at(&self, station: &CraftStationAt) -> bool {
        self.tier <= station.tier || station.recipes.contains(&self.id)
    }

    /// The mode a step of the recipe runs in: on the ship when `ship`, the
    /// [`ship_recipes`] the player may run on board, holds it; else at
    /// `station`, the living Craft station the ship is docked at or is,
    /// when it [`Self::runs_at`] there. `None` when it runs in neither.
    pub fn mode_at(
        &self,
        ship: &BTreeSet<RecipeDesignId>,
        station: Option<&CraftStationAt>,
    ) -> Option<CraftModeType> {
        if matches!(self.site, CraftSiteType::Ship { .. }) && ship.contains(&self.id) {
            Some(CraftModeType::Ship)
        } else if station.is_some_and(|station| self.runs_at(station)) {
            Some(CraftModeType::Station)
        } else {
            None
        }
    }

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
/// input or output item, an output count of zero, a duration that is not
/// finite or not above zero, and a ship recipe above [`CraftTierType::T1`].
/// The pack that defines the recipe owns them.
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
    if matches!(recipe.site, CraftSiteType::Ship { .. }) && recipe.tier != CraftTierType::T1 {
        faults.push(format!(
            "the ship recipe '{id}' is {}; a ship recipe must be T1",
            recipe.tier
        ));
    }
    faults
}

/// The fault of a station recipe whose tier floor is below `fired_from`:
/// the lowest advancement among the sections that fire its output from the
/// hold, `None` when no section fires it. A station that could not build
/// such a section must not make its ammo, so rail slugs need a station that
/// builds railguns. `None` for a ship recipe, which has no floor.
pub fn recipe_floor_fault(recipe: &RecipeDesign, fired_from: Option<f32>) -> Option<String> {
    let CraftSiteType::Station { .. } = recipe.site else {
        return None;
    };
    let tier = fired_from?;
    let floor = recipe.tier.floor();
    (floor < tier).then(|| {
        format!(
            "the recipe '{}' makes '{}' at {} (station advancement {floor}), below {tier}, the \
             lowest advancement of a section that fires it; a station must not make ammo for a \
             section it cannot build",
            recipe.id,
            recipe.output_item(),
            recipe.tier
        )
    })
}

/// One fault per recipe of `recipes` whose tier is below the tier of the
/// recipe that makes one of its inputs, keyed by the lower recipe's id, with
/// the id of the input's recipe: a station that crafts a recipe must be
/// able to craft what it takes. The first recipe of an output stands for it,
/// as [`recipe_output_faults`] refuses a second.
pub fn recipe_tier_faults<'a>(
    recipes: impl IntoIterator<Item = &'a RecipeDesign>,
) -> Vec<(RecipeDesignId, RecipeDesignId, String)> {
    let recipes: Vec<&RecipeDesign> = recipes.into_iter().collect();
    let mut makers: BTreeMap<&ItemDesignId, &RecipeDesign> = BTreeMap::new();
    for recipe in &recipes {
        makers.entry(recipe.output_item()).or_insert(recipe);
    }
    let mut faults = Vec::new();
    for recipe in &recipes {
        for (input, _) in &recipe.inputs {
            let Some(maker) = makers.get(input) else {
                continue;
            };
            if maker.tier > recipe.tier {
                faults.push((
                    recipe.id.clone(),
                    maker.id.clone(),
                    format!(
                        "the recipe '{}' is {} and takes '{input}', which the {} recipe '{}' \
                         makes; a recipe must not be below the tier of an input's recipe",
                        recipe.id, recipe.tier, maker.tier, maker.id
                    ),
                ));
            }
        }
    }
    faults
}

/// The faults of `recipe` that the market forms, prices and masses of its
/// items cause: a craft-only input
/// ([`ItemMarketType::CraftOnly`](crate::inventory::prelude::ItemMarketType)), which
/// has no ask to price a batch by; a batch whose inputs at ask plus the fee
/// are worth less than its output at bid (lot-exact), a rule a craft-only
/// output is exempt from, since no market buys it; and an output heavier
/// than the inputs. Empty when an input or the output is no item in
/// `items`. A pack that last set one of those items can cause them as well
/// as the pack that defines the recipe.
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
        if let Some(message) = price_fault(
            id,
            output_price,
            output_count,
            // A ship recipe runs free on board, the cheapest way it runs.
            recipe.site.fee_in(
                match recipe.site {
                    CraftSiteType::Ship { .. } => CraftModeType::Ship,
                    CraftSiteType::Station { .. } => CraftModeType::Station,
                },
                false,
            ),
            &priced_inputs,
        ) {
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
/// their reference ask plus `fee_cr` are worth less than `output_count` of
/// `output` at its reference bid, so buying the inputs, crafting and
/// selling the output would gain credits. `None` when a batch costs at
/// least what it sells for.
///
/// Compared exactly over the price lots, since one item of a lot of 100 is
/// worth a fraction of a credit; the message rounds the two figures.
fn price_fault(
    id: &RecipeDesignId,
    output: ItemPrice,
    output_count: u32,
    fee_cr: u32,
    inputs: &[(ItemPrice, u32)],
) -> Option<String> {
    fn gcd(a: u128, b: u128) -> u128 {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    // A lot of 0 is the item's own fault; the rule cannot price it.
    if output.lot == 0 || inputs.iter().any(|(input, _)| input.lot == 0) {
        return None;
    }
    // Every u32 lot divides `scale`, so each side below is a whole number
    // of credits times `scale`.
    let scale = inputs
        .iter()
        .map(|(input, _)| u128::from(input.lot))
        .fold(u128::from(output.lot), |scale, lot| {
            scale / gcd(scale, lot) * lot
        });
    let cost = inputs
        .iter()
        .map(|(input, count)| {
            u128::from(input.ask_cr) * u128::from(*count) * (scale / u128::from(input.lot))
        })
        .sum::<u128>()
        + u128::from(fee_cr) * scale;
    let earns =
        u128::from(output.bid_cr) * u128::from(output_count) * (scale / u128::from(output.lot));
    (cost < earns).then(|| {
        format!(
            "the recipe '{id}' costs {} cr (its inputs at ask plus the {fee_cr} cr fee) and its \
             output sells for {} cr at bid; a recipe must not cost less than its output sells for",
            cost as f64 / scale as f64,
            earns as f64 / scale as f64,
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
    /// ([`RecipeDesign::mode_at`]): a station recipe, or a ship recipe whose
    /// node the player does not hold, and the ship is not docked at a living
    /// station that offers Craft and crafts the recipe. The view shows such a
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

/// The living station that offers Craft a ship is docked at, or the
/// station the player controls, as a craft reads it: its tier and the
/// recipes research opens there ([`CraftStationAt::new`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CraftStationAt {
    /// The station recipes research opens there: its own
    /// [`StationResearch`]'s, and at a station the player owns the
    /// [`PlayerResearch`] done set's too.
    pub recipes: BTreeSet<RecipeDesignId>,
    /// Its native tier, from its [`StationAdvancement`], as the Craft view's
    /// chip shows it. The station crafts every station recipe at or below
    /// it; no research moves it.
    pub tier: CraftTierType,
    /// The player owns it: its recipes take no fee.
    pub owned: bool,
    /// The recipes the player's held research opens
    /// ([`PlayerResearch::held`]): a station-mode step of one takes no fee
    /// here, though the station must still run it
    /// ([`RecipeDesign::runs_at`]). [`Self::new`] leaves it empty; the
    /// player's craft site fills it.
    pub researched: BTreeSet<RecipeDesignId>,
}

impl CraftStationAt {
    /// The station at `advancement` that holds `research` of its own in
    /// `tree`. `player` is the player's research at a station the player
    /// owns, `None` at any other.
    ///
    /// # Panics
    ///
    /// On a node `tree` does not hold: the station lint and Load refuse it
    /// first.
    pub fn new(
        tree: &GameResearchTree,
        research: &StationResearch,
        advancement: StationAdvancement,
        player: Option<&PlayerResearch>,
    ) -> Self {
        let recipes = match player {
            Some(player) => tree.recipes(&player.at_station(research)),
            None => tree.recipes(&research.0),
        };
        Self {
            recipes,
            tier: CraftTierType::at_advancement(advancement.0),
            owned: player.is_some(),
            researched: BTreeSet::new(),
        }
    }

    /// The station takes no fee for a station-mode step of `recipe`: the
    /// player owns it, or the player's research opens `recipe`.
    pub fn waives(&self, recipe: &RecipeDesignId) -> bool {
        self.owned || self.researched.contains(recipe)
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
    /// The ship recipes the player's hull runs on board ([`ship_recipes`]).
    pub ship: BTreeSet<RecipeDesignId>,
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
    /// The fees of every station-mode step, paid to the docked station at
    /// Craft.
    pub fee_cr: u64,
    /// What the buys cost, paid to the docked market at Craft.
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
    fee_cr: u64,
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
    ) -> Result<usize, CraftRefusalType> {
        let mut held = BTreeMap::new();
        let mut children = Vec::new();
        for (item, count) in &recipe.inputs {
            let need = count.saturating_mul(batches);
            let (direct, child) = self.source(&recipe.id, item, need)?;
            if direct > 0 {
                held.insert(item.clone(), direct);
            }
            children.extend(child);
        }
        let waived = self.station.is_some_and(|at| at.waives(&recipe.id));
        self.fee_cr += u64::from(recipe.site.fee_in(mode, waived)) * u64::from(batches);
        let index = self.steps.len();
        self.steps.push(SourcedStep {
            recipe: recipe.id.clone(),
            mode,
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
    /// Returns the units that leave the stocks and the market, and the
    /// feeding step. A maker that `taker` already feeds is not crafted, so a
    /// recipe loop buys instead of recursing.
    fn source(
        &mut self,
        taker: &RecipeDesignId,
        item: &ItemDesignId,
        need: u32,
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
            bought_cr: 0,
            short: 0,
        });
        for (sum, taken) in take.from.iter_mut().zip(&from) {
            *sum += taken;
        }
        if left == 0 {
            return Ok((need, None));
        }
        let own = need - left;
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
            match self.step(maker, mode, batches) {
                // A sub-craft that falls short gives way to a market that
                // covers the item, as a refused sub-craft does.
                Ok(child) if !market_covers || self.short_units() == before.short_units() => {
                    self.steps[child].feeds = left;
                    if let Some(take) = self.takes.get_mut(item) {
                        take.made += left;
                    }
                    return Ok((own, Some(child)));
                }
                Ok(_) => *self = before,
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
        if let Some(offer) = self.market.get_mut(item) {
            offer.stock -= bought;
        }
        if let Some(take) = self.takes.get_mut(item) {
            take.bought += bought;
            take.short += left - bought;
        }
        Ok((need, None))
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
    let plan = plan_chain(recipes, asks, stocks, false)?;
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
    plan_chain(recipes, asks, stocks, true)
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
        .iter()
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

/// The full requirements of `parts` with the ship recipes `ship` and the
/// Craft station `station`, independent of what any hold, queue or market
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

/// The steps, takes, fees, buys and time of a craft, before the balance
/// checks of [`plan_craft`]; `count_short` counts an input nothing covers
/// instead of refusing. No asks, or an ask of no batches, is
/// [`CraftRefusalType::BadBatches`].
fn plan_chain(
    recipes: &GameRecipes,
    asks: &[(&RecipeDesign, u32)],
    stocks: &CraftStocks,
    count_short: bool,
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
        fee_cr: 0,
        count_short,
    };
    for ((recipe, batches), mode) in asks.iter().zip(modes) {
        planner.step(recipe, mode, *batches)?;
    }
    let steps = merge_steps(&planner.steps);
    if steps.iter().any(|step| step.batches > CRAFT_BATCHES_MAX) {
        return Err(CraftRefusalType::BadBatches);
    }
    for take in planner.takes.values_mut().filter(|take| take.bought > 0) {
        take.bought_cr = stocks.market[&take.item].price.buy_cr(take.bought);
    }
    let buy_cr: u64 = planner.takes.values().map(|take| take.bought_cr).sum();
    let secs = steps
        .iter()
        .map(|step| recipes.design(&step.recipe).duration_secs * step.batches as f32)
        .sum();
    Ok(CraftPlan {
        steps,
        takes: planner.takes.into_values().collect(),
        fee_cr: planner.fee_cr,
        buy_cr,
        secs,
    })
}

/// The most batches of `recipe` a craft can queue with `stocks`, at most
/// [`CRAFT_BATCHES_MAX`]: what the own stocks, the sub-crafts, the market
/// and the balance cover. Zero when one batch is refused.
pub fn craft_max(recipes: &GameRecipes, recipe: &RecipeDesign, stocks: &CraftStocks) -> u32 {
    let passes = |batches| plan_craft(recipes, &[(recipe, batches)], stocks).is_ok();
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
/// recipe of `recipes` makes, keyed by the later recipe's id: a craft picks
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

/// The whole batches of `recipe` run in `mode` the hold `hold` and the
/// balance `own_cr` cover, at most [`CRAFT_BATCHES_MAX`], with no fee where
/// the station waives it (`waived`). Zero when one input or the fee is
/// short.
pub fn craft_batches_max(
    recipe: &RecipeDesign,
    mode: CraftModeType,
    waived: bool,
    hold: &ShipInventory,
    own_cr: u32,
) -> u32 {
    let by_inputs = recipe
        .inputs
        .iter()
        .map(|(item, count)| hold.count(item) / (*count).max(1))
        .min()
        .unwrap_or(0);
    let by_fee = match recipe.site.fee_in(mode, waived) {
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
        tier: CraftTierType,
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
            tier,
        }
    }

    /// The base PDC recipe: one iron plate and one graphite to 150 rounds.
    fn pdc() -> RecipeDesign {
        recipe(
            "base/pdc_round",
            &[("IronPlate", 1), ("Graphite", 1)],
            ("PdcRound", 150),
            CraftSiteType::Ship { station_fee_cr: 2 },
            CraftTierType::T1,
        )
    }

    /// The base iron plate: two iron ore and 2 cr at any station.
    fn iron_plate() -> RecipeDesign {
        recipe(
            "base/iron_plate",
            &[("IronOre", 2)],
            ("IronPlate", 1),
            CraftSiteType::Station { fee_cr: 2 },
            CraftTierType::T1,
        )
    }

    /// The base steel: two iron plates, one graphite and 8 cr, at a T2
    /// station.
    fn steel() -> RecipeDesign {
        recipe(
            "base/steel",
            &[("IronPlate", 2), ("Graphite", 1)],
            ("Steel", 1),
            CraftSiteType::Station { fee_cr: 8 },
            CraftTierType::T2,
        )
    }

    /// The base rail slug: one steel and 20 cr to two slugs, at a T3
    /// station, the railgun lance's.
    fn slug() -> RecipeDesign {
        recipe(
            "base/rail_slug",
            &[("Steel", 1)],
            ("RailSlug", 2),
            CraftSiteType::Station { fee_cr: 20 },
            CraftTierType::T3,
        )
    }

    /// A test tree over the station recipes of this module: the spine
    /// marks T1, T2 and T3, and the railgun branch after T2 opens rail
    /// slugs, a T3 recipe.
    fn tree() -> GameResearchTree {
        use crate::research::prelude::{
            ResearchEffectType::{ResearchTier, UnlockRecipe},
            ResearchGenerationType, ResearchNodeDesign, ResearchNodeDesignId,
        };
        let node = |id: &str, needs: &[&str], effects| ResearchNodeDesign {
            id: ResearchNodeDesignId::from(id),
            name: id.to_string(),
            about: id.to_string(),
            tier: CraftTierType::T1,
            needs: needs.iter().map(|need| (*need).into()).collect(),
            units: 1,
            unit_secs: 1.0,
            packs: BTreeMap::new(),
            effects,
            repeats: false,
            generation: ResearchGenerationType::Always { threshold: 0.0 },
        };
        GameResearchTree::new([
            node("t1", &[], vec![ResearchTier(CraftTierType::T1)]),
            node("t2", &["t1"], vec![ResearchTier(CraftTierType::T2)]),
            node("t3", &["t2"], vec![ResearchTier(CraftTierType::T3)]),
            node(
                "railgun",
                &["t2"],
                vec![UnlockRecipe("base/rail_slug".into())],
            ),
        ])
    }

    /// A living Craft station at `advancement` that holds the [`tree`]
    /// nodes `held`, as a craft reads it; the player owns it when `owned`.
    fn station_holding(held: &[&str], advancement: f32, owned: bool) -> CraftStationAt {
        let research = StationResearch(held.iter().map(|id| (*id).into()).collect());
        let player = PlayerResearch::new(&tree(), &[]);
        CraftStationAt::new(
            &tree(),
            &research,
            StationAdvancement(advancement),
            owned.then_some(&player),
        )
    }

    /// A living T1 Craft station the player does not own.
    fn t1_station() -> CraftStationAt {
        station_holding(&["t1"], 0.0, false)
    }

    /// A living T2 Craft station the player does not own.
    fn t2_station() -> CraftStationAt {
        station_holding(&["t1", "t2"], 0.25, false)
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
    /// station recipe through that tier with no branch node: a T3 station
    /// runs rail slugs, a T3 recipe. Below T3 only the railgun branch, which
    /// opens them, does. Holding a band's marker moves no tier.
    #[test]
    fn a_station_runs_every_station_recipe_through_its_tier_and_those_its_research_opens() {
        let t3 = station_holding(&["t1", "t2", "t3"], 0.5, false);
        assert_eq!(
            (t1_station().tier, t2_station().tier, t3.tier),
            (CraftTierType::T1, CraftTierType::T2, CraftTierType::T3)
        );
        assert!(iron_plate().runs_at(&t1_station()));
        assert!(!steel().runs_at(&t1_station()));
        assert!(steel().runs_at(&t2_station()));
        assert!(slug().runs_at(&t3));
        assert!(!slug().runs_at(&t2_station()));
        assert!(slug().runs_at(&station_holding(&["t1", "t2", "railgun"], 0.25, false)));
        assert_eq!(
            station_holding(&["t1", "t2", "t3"], 0.0, false).tier,
            CraftTierType::T1
        );
        assert_eq!(
            [0.0, 0.24, 0.25, 0.49, 0.5, 1.0].map(CraftTierType::at_advancement),
            [
                CraftTierType::T1,
                CraftTierType::T1,
                CraftTierType::T2,
                CraftTierType::T2,
                CraftTierType::T3,
                CraftTierType::T3
            ]
        );
    }

    #[test]
    fn an_owned_station_adds_the_player_research_but_keeps_its_own_tier() {
        let own = StationResearch(BTreeSet::from(["t1".into()]));
        let mut player = PlayerResearch::new(&tree(), &[]);
        player.done.extend(["t2".into(), "railgun".into()]);
        let owned = CraftStationAt::new(&tree(), &own, StationAdvancement(0.0), Some(&player));
        assert_eq!(owned.tier, CraftTierType::T1);
        assert!(owned.owned);
        assert!(slug().runs_at(&owned));
        assert!(!steel().runs_at(&owned));
        let foreign = CraftStationAt::new(&tree(), &own, StationAdvancement(0.0), None);
        assert!(!slug().runs_at(&foreign));
    }

    #[test]
    fn recipe_faults_name_every_broken_rule() {
        let items = test_items();
        let mut bad = recipe(
            "",
            &[
                ("Graphite", 0),
                ("Graphite", 1),
                ("Unobtainium", 1),
                ("Rations", 1),
            ],
            ("Rations", 0),
            CraftSiteType::Ship { station_fee_cr: 2 },
            CraftTierType::T1,
        );
        bad.duration_secs = f32::NAN;
        assert_eq!(
            recipe_faults(&bad, &items),
            [
                "a recipe has an empty id",
                "the recipe '' takes 0 of 'Graphite'",
                "the recipe '' lists the input 'Graphite' twice",
                "the recipe '' takes 'Unobtainium', which is no item",
                "the recipe '' takes its own output 'Rations'",
                "the recipe '' makes 0 of 'Rations'",
                "the recipe '' runs NaN s a batch; it must be finite and above 0",
            ]
        );
        let none = recipe(
            "x",
            &[],
            ("Nothing", 1),
            CraftSiteType::Ship { station_fee_cr: 2 },
            CraftTierType::T1,
        );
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

    /// A ship recipe above T1 is refused, and the same recipe at a station
    /// is not. Ore is no fault: a ship refines it as a station does.
    #[test]
    fn a_ship_recipe_above_t1_is_refused_and_one_that_takes_ore_is_not() {
        let items = test_items();
        let ore_plate = recipe(
            "mod/ore_plate",
            &[("IronOre", 2)],
            ("HullPlate", 1),
            CraftSiteType::Ship { station_fee_cr: 2 },
            CraftTierType::T2,
        );
        assert_eq!(
            recipe_shape_faults(&ore_plate, &items),
            ["the ship recipe 'mod/ore_plate' is T2; a ship recipe must be T1"]
        );
        let at_t1 = RecipeDesign {
            tier: CraftTierType::T1,
            ..ore_plate.clone()
        };
        assert_eq!(recipe_shape_faults(&at_t1, &items), Vec::<String>::new());
        let at_station = RecipeDesign {
            site: CraftSiteType::Station { fee_cr: 2 },
            ..ore_plate
        };
        assert_eq!(
            recipe_shape_faults(&at_station, &items),
            Vec::<String>::new()
        );
    }

    /// Inputs at ask plus the fee must be worth at least the output at bid:
    /// steel from two ceramic costs 56 cr at ask and sells for 93, so a
    /// 36 cr fee would pay and a 37 cr fee does not.
    #[test]
    fn a_recipe_that_costs_less_than_its_output_sells_for_is_refused() {
        let items = test_items();
        let cheap = |fee_cr| RecipeDesign {
            inputs: vec![("Ceramic".into(), 2)],
            site: CraftSiteType::Station { fee_cr },
            ..steel()
        };
        assert_eq!(
            recipe_faults(&cheap(36), &items),
            [
                "the recipe 'base/steel' costs 92 cr (its inputs at ask plus the 36 cr fee) and \
                 its output sells for 93 cr at bid; a recipe must not cost less than its output \
                 sells for"
            ]
        );
        assert!(recipe_faults(&cheap(37), &items).is_empty());
    }

    /// One PDC round is a share of a lot of 100: 858 rounds at 7 cr a
    /// hundred sell for 60.06 cr, more than 60 cr of materials, and 857 for
    /// 59.99.
    #[test]
    fn the_price_rule_counts_a_share_of_a_price_lot() {
        let items = test_items();
        let rounds = |count| RecipeDesign {
            output: (ItemRoleType::PdcRound.into(), count),
            ..pdc()
        };
        assert!(recipe_faults(&rounds(857), &items)
            .iter()
            .all(|fault| !fault.contains("sells for")));
        assert!(recipe_faults(&rounds(858), &items)
            .iter()
            .any(|fault| fault.contains("costs 60 cr") && fault.contains("sells for 60.06 cr")));
    }

    /// No market buys a craft-only output, so the value rule does not judge
    /// it: the research pack's 103 cr of inputs at ask make an item with no
    /// bid, and the recipe is clean.
    #[test]
    fn a_craft_only_output_passes_the_value_rule() {
        let pack = recipe(
            "base/research_pack",
            &[("IronPlate", 1), ("Ceramic", 1), ("Silicon", 1)],
            ("ResearchPack", 1),
            CraftSiteType::Ship { station_fee_cr: 2 },
            CraftTierType::T1,
        );
        assert_eq!(recipe_faults(&pack, &test_items()), Vec::<String>::new());
    }

    /// A craft-only item has no ask to cost a recipe with, so no recipe may
    /// take one.
    #[test]
    fn a_recipe_that_takes_a_craft_only_item_is_refused() {
        let spend = recipe(
            "mod/spend_pack",
            &[("ResearchPack", 1)],
            ("IronPlate", 1),
            CraftSiteType::Ship { station_fee_cr: 2 },
            CraftTierType::T1,
        );
        assert_eq!(
            recipe_faults(&spend, &test_items()),
            [
                "the recipe 'mod/spend_pack' takes 'ResearchPack', a craft-only item; a recipe \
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
            output: (ItemRoleType::PdcRound.into(), 161),
            ..pdc()
        };
        assert!(recipe_faults(&heavy, &items).contains(
            &"the recipe 'base/pdc_round' makes 32200 g from 32000 g of inputs; an output must \
              not weigh more than its inputs"
                .to_string()
        ));
    }

    #[test]
    fn the_max_batches_are_what_the_hold_and_the_balance_cover() {
        let stock = hold(&[("IronPlate", 7), ("Graphite", 5), ("CarbonOre", 9)]);
        assert_eq!(
            craft_batches_max(&pdc(), CraftModeType::Ship, false, &stock, 0),
            5
        );
        assert_eq!(
            craft_batches_max(&steel(), CraftModeType::Station, false, &stock, 1_000),
            3
        );
        assert_eq!(
            craft_batches_max(&steel(), CraftModeType::Station, false, &stock, 15),
            1
        );
        assert_eq!(
            craft_batches_max(
                &pdc(),
                CraftModeType::Ship,
                false,
                &hold(&[("IronPlate", 7)]),
                0
            ),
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
                &[("IronPlate", 1)],
                ("HullPlate", 1),
                CraftSiteType::Ship { station_fee_cr: 2 },
                CraftTierType::T1,
            ),
            recipe(
                "base/panel",
                &[("IronPlate", 1), ("Ceramic", 1)],
                ("Panel", 1),
                CraftSiteType::Ship { station_fee_cr: 2 },
                CraftTierType::T1,
            ),
            recipe(
                "base/repair_kit",
                &[("HullPlate", 2), ("Panel", 1)],
                ("RepairKit", 1),
                CraftSiteType::Ship { station_fee_cr: 2 },
                CraftTierType::T1,
            ),
            steel(),
            pdc(),
        ])
    }

    /// The ship recipes of `recipes` a hull runs on board: all of them,
    /// since [`tree`] opens none.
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
            stocks: vec![stock(&[("IronOre", 6), ("Ceramic", 1)])],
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
        assert_eq!(plan.steps[0].held, stock(&[("IronOre", 6)]));
        assert_eq!(plan.steps[1].held, BTreeMap::new());
        assert_eq!(plan.steps[2].held, stock(&[("Ceramic", 1)]));
        assert_eq!(plan.steps[3].held, BTreeMap::new());
        assert_eq!(take(&plan, "IronOre").from, vec![6]);
        assert_eq!(take(&plan, "IronPlate").made, 3);
        assert_eq!(take(&plan, "HullPlate").made, 2);
        assert_eq!((plan.cost_cr(), plan.secs), (6, 56.0));
    }

    /// A merged step may not pass the batch cap: a craft whose chain needs
    /// more batches of one recipe than [`CRAFT_BATCHES_MAX`] is refused, and
    /// the max stops below it.
    #[test]
    fn a_merged_step_past_the_batch_cap_is_refused() {
        let recipes = chain();
        let kit = recipes.design(&"base/repair_kit".into());
        let stocks = CraftStocks {
            ship: aboard(&recipes),
            station: Some(station_holding(&["t1"], 0.0, true)),
            stocks: vec![stock(&[("IronOre", 10_000), ("Ceramic", 1_000)])],
            station_cr: Some(0),
            ..default()
        };
        assert_eq!(
            plan_craft(&recipes, &[(kit, 334)], &stocks),
            Err(CraftRefusalType::BadBatches)
        );
        assert_eq!(craft_max(&recipes, kit, &stocks), 333);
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
                stock(&[("HullPlate", 1)]),
                stock(&[("HullPlate", 1)]),
                stock(&[("HullPlate", 1), ("IronPlate", 1), ("Ceramic", 1)]),
            ],
            market: BTreeMap::from([offer("IronPlate", 10)]),
            own_cr: 1_000,
            ..default()
        };
        let plan = plan_craft(&recipes, &[(kit, 1)], &stocks).unwrap();
        assert_eq!(take(&plan, "HullPlate").from, vec![1, 1, 0]);
        assert_eq!(take(&plan, "HullPlate").made, 0);
        assert_eq!(plan.steps.len(), 2);
        assert_eq!(take(&plan, "Panel").made, 1);

        stocks.stocks[0] = stock(&[]);
        stocks.stocks[1] = stock(&[]);
        let plan = plan_craft(&recipes, &[(kit, 1)], &stocks).unwrap();
        let plate = take(&plan, "IronPlate");
        assert_eq!((plate.from.clone(), plate.bought), (vec![0, 0, 1], 1));
        assert_eq!(take(&plan, "HullPlate").made, 1);
        assert_eq!(plan.buy_cr, 40);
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
            stocks: vec![stock(&[("IronPlate", 2)])],
            market: BTreeMap::from([offer("IronPlate", 3), offer("Graphite", 1)]),
            station_cr: Some(0),
            own_cr: 1_000,
        };
        let plan = plan_craft(&recipes, &[(&steel(), 1)], &stocks).unwrap();
        assert_eq!((plan.fee_cr, plan.buy_cr), (8, 20));
        assert_eq!(
            plan_craft(&recipes, &[(&steel(), 2)], &stocks),
            Err(CraftRefusalType::ShortInput {
                item: ItemDesignId::from("Graphite"),
                need: 2,
                have: 1,
            })
        );
        let poor = CraftStocks {
            own_cr: 27,
            ..stocks.clone()
        };
        assert_eq!(
            plan_craft(&recipes, &[(&steel(), 1)], &poor),
            Err(CraftRefusalType::ShortCredits { need: 28, have: 27 })
        );
        assert_eq!(craft_max(&recipes, &steel(), &stocks), 1);
        let full = CraftStocks {
            station_cr: Some(u32::MAX - 27),
            ..stocks
        };
        assert_eq!(
            plan_craft(&recipes, &[(&steel(), 1)], &full),
            Err(CraftRefusalType::CreditOverflow)
        );
    }

    /// A craft checks the batch count and the site before it sources; a
    /// station below a station recipe's tier refuses it, and a station of
    /// its tier takes it with no branch node. A ship recipe needs no node.
    #[test]
    fn a_make_refuses_bad_batches_and_a_station_recipe_above_the_station_tier() {
        use CraftRefusalType::*;
        let recipes = GameRecipes::new([slug(), pdc()]);
        let at = |held: &[&str], advancement| CraftStocks {
            ship: aboard(&recipes),
            station: Some(station_holding(held, advancement, false)),
            stocks: vec![stock(&[("Steel", 4), ("IronPlate", 1), ("Graphite", 1)])],
            station_cr: Some(0),
            own_cr: 100,
            ..default()
        };
        let t1 = at(&["t1"], 0.0);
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
            plan_craft(&recipes, &[(&slug(), 1)], &at(&["t1", "t2"], 0.25)),
            Err(NotAtCraftStation)
        );
        assert!(plan_craft(&recipes, &[(&slug(), 1)], &at(&["t1", "t2", "t3"], 0.5)).is_ok());
        assert!(plan_craft(&recipes, &[(&pdc(), 1)], &t1).is_ok());
    }

    /// A ship recipe a node opens runs free on board once the player holds
    /// the node. Without it a step runs at a Craft station for the station
    /// fee, and away from one the craft is refused.
    #[test]
    fn a_gated_ship_recipe_runs_free_on_board_only_with_its_node() {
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
            stocks: vec![stock(&[("IronPlate", 1), ("Graphite", 1)])],
            station_cr: Some(0),
            own_cr: 2,
            ..default()
        };
        let paid = plan_craft(&recipes, &[(&pdc(), 1)], &at(without.clone())).unwrap();
        assert_eq!((paid.steps[0].mode, paid.fee_cr), (Station, 2));
        let free = plan_craft(&recipes, &[(&pdc(), 1)], &at(with)).unwrap();
        assert_eq!((free.steps[0].mode, free.fee_cr), (Ship, 0));
        let undocked = CraftStocks {
            station: None,
            ..at(without)
        };
        assert_eq!(
            plan_craft(&recipes, &[(&pdc(), 1)], &undocked),
            Err(CraftRefusalType::NotAtCraftStation)
        );
    }

    /// At a station the player owns a station recipe takes no fee.
    #[test]
    fn an_owned_station_crafts_station_recipes_for_no_fee() {
        let recipes = chain();
        let stocks = CraftStocks {
            ship: aboard(&recipes),
            station: Some(station_holding(&["t1", "t2"], 0.25, true)),
            stocks: vec![stock(&[("IronPlate", 6), ("Graphite", 3)])],
            station_cr: Some(40),
            ..default()
        };
        let plan = plan_craft(&recipes, &[(&steel(), 3)], &stocks).unwrap();
        assert_eq!(plan.cost_cr(), 0);
        assert_eq!(craft_max(&recipes, &steel(), &stocks), 3);
    }

    /// At a station that runs it, a station recipe the player's research
    /// opens takes no fee; what the craft buys still costs credits.
    #[test]
    fn a_researched_station_recipe_takes_no_fee_but_pays_its_buys() {
        let recipes = chain();
        let mut station = t2_station();
        station.researched.insert(steel().id);
        let stocks = CraftStocks {
            ship: aboard(&recipes),
            station: Some(station),
            stocks: vec![stock(&[("IronPlate", 2)])],
            market: BTreeMap::from([offer("IronPlate", 3), offer("Graphite", 1)]),
            station_cr: Some(0),
            own_cr: 1_000,
        };
        let plan = plan_craft(&recipes, &[(&steel(), 1)], &stocks).unwrap();
        assert_eq!((plan.fee_cr, plan.buy_cr), (0, 20));
    }

    /// Two recipes for one output are a fault on the later one: a craft
    /// picks its sub-craft by output.
    #[test]
    fn two_recipes_for_one_output_are_refused() {
        let twin = recipe(
            "mod/pdc_round",
            &[("IronPlate", 2)],
            ("PdcRound", 100),
            CraftSiteType::Ship { station_fee_cr: 2 },
            CraftTierType::T1,
        );
        let faults = recipe_output_faults([&pdc(), &steel(), &twin]);
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].0, RecipeDesignId::from("mod/pdc_round"));
        assert!(faults[0].1.contains("base/pdc_round"));
    }

    /// A station recipe of ammo sits at or above the lowest advancement
    /// among the sections that fire it: slugs at T2, below the railgun's
    /// 0.5, are refused, at T3 they pass. A ship recipe and an output no
    /// section fires have no floor to meet.
    #[test]
    fn a_station_ammo_recipe_below_the_sections_that_fire_it_is_refused() {
        let low = RecipeDesign {
            tier: CraftTierType::T2,
            ..slug()
        };
        assert_eq!(
            recipe_floor_fault(&low, Some(0.5)).as_deref(),
            Some(
                "the recipe 'base/rail_slug' makes 'RailSlug' at T2 (station advancement 0.25), \
                 below 0.5, the lowest advancement of a section that fires it; a station must \
                 not make ammo for a section it cannot build"
            )
        );
        assert_eq!(recipe_floor_fault(&slug(), Some(0.5)), None);
        assert_eq!(recipe_floor_fault(&low, None), None);
        assert_eq!(recipe_floor_fault(&pdc(), Some(0.5)), None);
    }

    /// A recipe below the tier of an input's recipe is refused, keyed by the
    /// lower recipe: a T1 torpedo from T2 steel could run at a station that
    /// cannot make the steel.
    #[test]
    fn a_recipe_below_an_input_recipe_tier_is_refused() {
        let cheap = recipe(
            "mod/torpedo",
            &[("Steel", 2)],
            ("Torpedo", 1),
            CraftSiteType::Station { fee_cr: 8 },
            CraftTierType::T1,
        );
        let faults = recipe_tier_faults([&iron_plate(), &steel(), &slug(), &cheap]);
        assert_eq!(
            faults,
            [(
                RecipeDesignId::from("mod/torpedo"),
                RecipeDesignId::from("base/steel"),
                "the recipe 'mod/torpedo' is T1 and takes 'Steel', which the T2 recipe \
                 'base/steel' makes; a recipe must not be below the tier of an input's recipe"
                    .to_string()
            )]
        );
        assert_eq!(
            recipe_tier_faults(chain().iter().chain([&slug()])),
            Vec::new()
        );
    }
}

#[cfg(all(test, feature = "serde"))]
mod serde_tests {
    use super::*;

    /// A recipe reads with its tier and fails without one, and a station
    /// site that still names an advancement fails: the tier holds it.
    #[test]
    fn a_recipe_without_a_tier_fails_to_read() {
        let authored = r#"(
            id: "base/steel",
            inputs: [("IronPlate", 2), ("Graphite", 1)],
            output: ("Steel", 1),
            duration_secs: 12.0,
            site: Station(fee_cr: 8),
            tier: T2,
        )"#;
        let design: RecipeDesign = ron::from_str(authored).unwrap();
        assert_eq!(
            (design.site, design.tier),
            (CraftSiteType::Station { fee_cr: 8 }, CraftTierType::T2)
        );
        let untiered = authored.replace("tier: T2,", "");
        assert!(ron::from_str::<RecipeDesign>(&untiered).is_err());
        let advanced = authored.replace(
            "Station(fee_cr: 8)",
            "Station(fee_cr: 8, advancement: 0.25)",
        );
        assert!(ron::from_str::<RecipeDesign>(&advanced).is_err());
    }
}
