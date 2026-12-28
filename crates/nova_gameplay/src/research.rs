//! Research: the research tree, the research packs it spends, the set of
//! nodes a station holds of its own and the player's research.
//!
//! A [`ResearchNodeDesign`] is authored content keyed by its id. The merged
//! nodes, in merge order, are the [`GameResearchTree`]: one root, a spine
//! from T1 to T2 to T3, and branch nodes that open recipes, sections and
//! bonuses. [`research_tree_faults`] is the tree rule the merge and
//! content lint share. Each station root holds its own nodes as
//! [`StationResearch`], world content: a generated station holds
//! [`GameResearchTree::generated`]. The player researches once for the run
//! ([`PlayerResearch`]); each station the player owns adds that done set to
//! its own for what it builds, gains and makes in Production, never for the
//! player's Craft there. The queue runs on the play clock wherever the player is, docked
//! or not and with or without an owned station, and pays each unit's packs
//! from the [`ResearchPacks`] the player owns ([`PlayerResearch::settle`]).

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use bevy::prelude::*;
use nova_lang::{ast::Expr, expr::eval_expr};

use crate::{
    crafting::prelude::{CraftSpeed, GameRecipes, RecipeDesignId},
    inventory::prelude::{GameItems, ItemCategoryType, ItemDesignId},
};

/// Glob-import surface: `use nova_gameplay::research::prelude::*`.
pub mod prelude {
    pub use super::{
        research_queue_adds, research_queue_cancel, research_queue_fault, research_queue_move,
        research_tree_faults, GameResearchTree, HeldResearchFault, PlayerResearch,
        ResearchCostLine, ResearchEffectType, ResearchFault, ResearchMoveType, ResearchNodeDesign,
        ResearchNodeDesignId, ResearchNodePlace, ResearchPacks, ResearchSettle, ResearchStatType,
        ResearchUnlockRefusalType, SectionFitRefusalType, SectionFitting, StationResearch,
    };
}

/// The authored id of a research node, namespaced like a recipe:
/// `base/twin_pdc`. Saves and authored stations name it, so an id is a
/// promise.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct ResearchNodeDesignId(pub String);

impl ResearchNodeDesignId {
    /// The id as authored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ResearchNodeDesignId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for ResearchNodeDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

/// A stat a research node moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResearchStatType {
    /// The time of a recipe batch in the player craft queue or owned-station
    /// Production. Does not change research time.
    CraftTime,
    /// An extra duration multiplier for Ammo outputs in player Craft and
    /// owned-station Production. Never a weapon reload.
    AmmoTime,
    /// The time of one unit of the player's research. Read from the
    /// player's held research only, never a station's own.
    ResearchTime,
    /// The storage cap of a station that holds the node.
    StorageCap,
    /// The recoil impulse a railgun puts back through the ship the player
    /// pilots. Read from the player's held research only; never the slug's
    /// impact, an owned hull the player does not pilot, or an NPC ship.
    RailRecoil,
    /// The reload delay of a railgun on the ship the player pilots. Read
    /// from the player's held research only, at the reload tick; the saved
    /// delay stays the authored one.
    RailReload,
}

impl ResearchStatType {
    /// Every stat, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::CraftTime,
        Self::AmmoTime,
        Self::ResearchTime,
        Self::StorageCap,
        Self::RailRecoil,
        Self::RailReload,
    ];

    /// The furthest a falling stat may fall, as a change in percent: -60
    /// stops the time at 40% of the authored time, the scale
    /// [`GameResearchTree::scale`] stops at. The rail stats stop at their
    /// one fixed bonus. `None` for a stat that rises with no bound.
    pub const fn floor_percent(self) -> Option<i32> {
        match self {
            Self::CraftTime | Self::AmmoTime => Some(-60),
            Self::ResearchTime => Some(-50),
            Self::RailRecoil => Some(-25),
            Self::RailReload => Some(-15),
            Self::StorageCap => None,
        }
    }
}

/// One parallel cost line of a research node (`N x <item> duration <S>`).
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ResearchCostLine {
    /// Item consumed per unit along this cost line.
    pub item: ItemDesignId,
    /// Units required at level 0 (scaled by `repeat_scale` for higher levels).
    pub count: u32,
    /// Base game seconds per unit along this cost line.
    pub duration_secs: f32,
}

/// What a research node gives the station that holds it, and each station
/// the player owns once the player has done it.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResearchEffectType {
    /// Opens an item or section recipe once this node is held.
    UnlockRecipe(RecipeDesignId),
    /// A stat moves by `percent` per level held: negative for a time stat,
    /// positive for [`ResearchStatType::StorageCap`]. A time stat's bonus
    /// sits only on a node that does not repeat.
    Bonus {
        /// The stat.
        stat: ResearchStatType,
        /// The change in percent of the authored value.
        percent: i32,
    },
    /// Each level of a repeating node closes `percent` of the gap between a
    /// time stat's scale and its floor
    /// ([`ResearchStatType::floor_percent`]).
    Approach {
        /// The time stat.
        stat: ResearchStatType,
        /// The share of the gap one level closes, in `1..=99` percent.
        percent: u32,
    },
    /// A wreck Strip recovers `percent` of the parts it would lose, once per
    /// level held, each time of what the holdings before it leave lost
    /// ([`GameResearchTree::salvage_recovery`]). The Strip pays it by
    /// [`StripRecovery`](crate::inventory::StripRecovery); Remove and
    /// wreck drops do not.
    SalvageRecovery {
        /// The share of the lost parts recovered, in `1..=100` percent.
        percent: u32,
    },
}

impl ResearchEffectType {
    /// Effect text for Craft Speed and Ammo Craft Speed.
    pub fn craft_speed_text(&self) -> Option<String> {
        let what = |stat| match stat {
            ResearchStatType::CraftTime => Some("crafting"),
            ResearchStatType::AmmoTime => Some("ammo crafting"),
            _ => None,
        };
        match self {
            Self::Bonus { stat, percent } => Some(format!(
                "{}% faster {}",
                percent.unsigned_abs(),
                what(*stat)?
            )),
            Self::Approach { stat, percent } => {
                let what = what(*stat)?;
                let floor = 100 + stat.floor_percent().expect("craft duration floor");
                Some(format!(
                    "Each level closes {percent}% of the gap to {floor}% of base {what} time"
                ))
            }
            _ => None,
        }
    }
}

/// One authored research node.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ResearchNodeDesign {
    /// Its id.
    pub id: ResearchNodeDesignId,
    /// The player-facing name.
    pub name: String,
    /// One line on what it gives.
    pub about: String,
    /// Prerequisites. A node with no prerequisites has depth zero.
    pub needs: Vec<ResearchNodeDesignId>,
    /// Parallel pack cost lines. Empty only for a free starting node.
    pub costs: Vec<ResearchCostLine>,
    /// Unlocks and bonuses it provides.
    pub effects: Vec<ResearchEffectType>,
    /// Whether the player may research it again once done. A station holds
    /// one level of its own.
    pub repeats: bool,
    /// Optional formula scaling each cost line's `count` at 0-based `level`
    /// (`ceil(count * scale).max(1)`). Evaluated only when `repeats` is true.
    #[reflect(ignore)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub repeat_scale: Option<Expr>,
}

impl ResearchNodeDesign {
    /// Player-facing summary: the craft speed text of a node whose one
    /// effect is a Craft Speed stat, else its authored `about`.
    pub fn description(&self) -> std::borrow::Cow<'_, str> {
        if let [effect] = self.effects.as_slice() {
            if let Some(text) = effect.craft_speed_text() {
                return text.into();
            }
        }
        self.about.as_str().into()
    }

    /// The recipes it opens, in authored order.
    pub fn recipes(&self) -> impl Iterator<Item = &RecipeDesignId> {
        self.effects.iter().filter_map(|effect| match effect {
            ResearchEffectType::UnlockRecipe(recipe) => Some(recipe),
            _ => None,
        })
    }

    /// Cost lines scaled for 0-based `completed_levels`: `0` is the initial
    /// completion, `1` is the first repeat, and so on. Returns `None` when
    /// `repeat_scale` fails to evaluate, is non-positive/non-finite, or any
    /// scaled line count overflows a `u32`.
    pub fn costs_at(&self, completed_levels: u32) -> Option<Vec<ResearchCostLine>> {
        if self.costs.is_empty() {
            return Some(Vec::new());
        }
        let scale = if self.repeats {
            if let Some(formula) = &self.repeat_scale {
                let vars = BTreeMap::from([("level", f64::from(completed_levels))]);
                let value = eval_expr(formula, &vars).ok()?;
                if !(value.is_finite() && value > 0.0) {
                    return None;
                }
                value
            } else {
                1.0
            }
        } else {
            1.0
        };
        self.costs
            .iter()
            .map(|line| {
                let scaled = (f64::from(line.count) * scale).ceil().max(1.0);
                if !(scaled.is_finite() && scaled <= f64::from(u32::MAX)) {
                    return None;
                }
                Some(ResearchCostLine {
                    item: line.item.clone(),
                    count: scaled as u32,
                    duration_secs: line.duration_secs,
                })
            })
            .collect()
    }

    /// Total level-0 pack units across all cost lines (saturating).
    pub fn total_units(&self) -> u32 {
        self.costs
            .iter()
            .fold(0_u32, |acc, line| acc.saturating_add(line.count))
    }

    /// Whether this node spends no packs at all.
    pub fn is_free(&self) -> bool {
        self.costs.is_empty()
    }

    /// Distinct cost line items, in authored order.
    pub fn items(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.costs.iter().map(|line| &line.item)
    }
}

/// The position of a research node, ordered by complexity, depth, then merge
/// order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchNodePlace {
    /// The node.
    pub node: ResearchNodeDesignId,
    /// Maximum crafting complexity of the items it spends.
    pub band: usize,
    /// Longest prerequisite path from a root.
    pub depth: u32,
    /// Position among nodes with this band and depth, in merge order.
    pub row: u32,
}

/// The merged research tree, in merge order: base file order, then each
/// mod's file order; an override keeps the place of the node it replaces.
/// Inserted by the mod merge.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GameResearchTree {
    nodes: Vec<ResearchNodeDesign>,
    depths: BTreeMap<ResearchNodeDesignId, u32>,
    max_depth: u32,
    unlockers: BTreeMap<RecipeDesignId, BTreeSet<ResearchNodeDesignId>>,
    // Ordered so `Debug` reads the same in every run: the save continuity
    // test compares worlds by their `Debug` text.
    index: BTreeMap<ResearchNodeDesignId, usize>,
}

impl GameResearchTree {
    /// The tree of `nodes`, in this order; a later node with an id replaces
    /// the earlier one in place.
    pub fn new(nodes: impl IntoIterator<Item = ResearchNodeDesign>) -> Self {
        let mut tree = Self::default();
        for node in nodes {
            match tree.index.get(&node.id) {
                Some(at) => tree.nodes[*at] = node,
                None => {
                    tree.index.insert(node.id.clone(), tree.nodes.len());
                    tree.nodes.push(node);
                }
            }
        }
        // Merge builds this index before lint. Cyclic or missing needs stay
        // unresolved and are refused by research_tree_faults.
        loop {
            let before = tree.depths.len();
            for node in &tree.nodes {
                if tree.depths.contains_key(&node.id) {
                    continue;
                }
                if let Some(depths) = node
                    .needs
                    .iter()
                    .map(|need| tree.depths.get(need).copied())
                    .collect::<Option<Vec<_>>>()
                {
                    tree.depths.insert(
                        node.id.clone(),
                        depths.into_iter().max().map_or(0, |depth| depth + 1),
                    );
                }
            }
            if tree.depths.len() == before {
                break;
            }
        }
        tree.max_depth = tree.depths.values().copied().max().unwrap_or(0);
        for node in &tree.nodes {
            for recipe in node.recipes() {
                tree.unlockers
                    .entry(recipe.clone())
                    .or_default()
                    .insert(node.id.clone());
            }
        }
        tree
    }

    /// The node `id`, if the tree holds it.
    pub fn get(&self, id: &ResearchNodeDesignId) -> Option<&ResearchNodeDesign> {
        self.index.get(id).map(|at| &self.nodes[*at])
    }

    /// Whether the tree holds `id`.
    pub fn contains(&self, id: &ResearchNodeDesignId) -> bool {
        self.index.contains_key(id)
    }

    /// Every node, in merge order.
    pub fn iter(&self) -> impl Iterator<Item = &ResearchNodeDesign> {
        self.nodes.iter()
    }

    /// How many nodes the tree holds.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether the tree holds no node.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Zero-cost nodes completed for every player at the start.
    pub fn starting_nodes(&self) -> impl Iterator<Item = &ResearchNodeDesign> {
        self.nodes
            .iter()
            .filter(|node| node.needs.is_empty() && node.is_free())
    }

    /// `id` and every node it needs, directly or through others. Unknown
    /// ids are skipped: tree lint refuses them first.
    pub fn closure(&self, id: &ResearchNodeDesignId) -> BTreeSet<ResearchNodeDesignId> {
        let mut found = BTreeSet::new();
        let mut pending = vec![id];
        while let Some(next) = pending.pop() {
            if !found.insert(next.clone()) {
                continue;
            }
            if let Some(node) = self.get(next) {
                pending.extend(node.needs.iter());
            }
        }
        found
    }

    /// The first fault of `set` against the tree: a node the tree does not
    /// hold ([`HeldResearchFault::Unknown`]), or a node whose need the set
    /// lacks.
    pub fn set_fault(&self, set: &BTreeSet<ResearchNodeDesignId>) -> Option<HeldResearchFault> {
        for id in set {
            let Some(node) = self.get(id) else {
                return Some(HeldResearchFault::Unknown(id.clone()));
            };
            if let Some(need) = node.needs.iter().find(|need| !set.contains(*need)) {
                return Some(HeldResearchFault::Invalid(format!(
                    "holds the research node '{id}' without '{need}', which it needs"
                )));
            }
        }
        None
    }

    /// Whether a recipe has no unlocker or at least one held unlocker.
    pub fn recipe_unlocked(
        &self,
        recipe: &RecipeDesignId,
        held: &BTreeSet<ResearchNodeDesignId>,
    ) -> bool {
        self.unlockers
            .get(recipe)
            .is_none_or(|unlockers| !unlockers.is_disjoint(held))
    }

    /// All recipes still locked by `held`.
    pub fn locked_recipes(
        &self,
        held: &BTreeSet<ResearchNodeDesignId>,
    ) -> BTreeSet<RecipeDesignId> {
        self.unlockers
            .iter()
            .filter(|(_, unlockers)| unlockers.is_disjoint(held))
            .map(|(recipe, _)| recipe.clone())
            .collect()
    }

    /// The buildable sections unlocked by `held`.
    pub fn sections(
        &self,
        recipes: &GameRecipes,
        held: &BTreeSet<ResearchNodeDesignId>,
    ) -> Vec<String> {
        recipes
            .section_recipes()
            .filter(|(_, recipe)| self.recipe_unlocked(&recipe.id, held))
            .map(|(section, _)| section.to_string())
            .collect()
    }

    /// The longest prerequisite path to `id`, if the graph resolves it.
    pub fn node_depth(&self, id: &ResearchNodeDesignId) -> Option<u32> {
        self.depths.get(id).copied()
    }

    /// The normalized prerequisite depth, if the graph resolves `id`.
    pub fn node_advancement(&self, id: &ResearchNodeDesignId) -> Option<f32> {
        let depth = self.node_depth(id)?;
        let max = self.max_depth;
        Some(if max == 0 {
            0.0
        } else {
            depth as f32 / max as f32
        })
    }

    /// Earliest advancement at which the recipe may unlock.
    pub fn recipe_advancement(&self, recipe: &RecipeDesignId) -> f32 {
        self.unlockers
            .get(recipe)
            .into_iter()
            .flatten()
            .map(|node| {
                self.node_advancement(node)
                    .expect("validated unlocker resolves")
            })
            .min_by(f32::total_cmp)
            .unwrap_or(0.0)
    }

    /// Earliest advancement at which the section may unlock, if buildable.
    pub fn section_advancement(&self, recipes: &GameRecipes, section: &str) -> Option<f32> {
        Some(self.recipe_advancement(&recipes.section_recipe(section)?.id))
    }

    /// Each node of `set` with its level: 1, plus the levels past the
    /// first that `levels` keeps for it.
    fn leveled<'a>(
        &'a self,
        set: &'a BTreeSet<ResearchNodeDesignId>,
        levels: &'a BTreeMap<ResearchNodeDesignId, u32>,
    ) -> impl Iterator<Item = (&'a ResearchNodeDesign, u32)> + 'a {
        self.held(set).map(move |node| {
            let past = levels.get(&node.id).copied().unwrap_or(0);
            (node, past.saturating_add(1))
        })
    }

    /// The sum of the `stat` bonuses of `set`, each node's counted once per
    /// level, in percent: 0 for a set with none. A station's own research
    /// passes no `levels`; an owned station passes the player's.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold: lint and Load refuse it first.
    pub fn bonus(
        &self,
        set: &BTreeSet<ResearchNodeDesignId>,
        levels: &BTreeMap<ResearchNodeDesignId, u32>,
        stat: ResearchStatType,
    ) -> i32 {
        let sum: i64 = self
            .leveled(set, levels)
            .flat_map(|(node, level)| node.effects.iter().map(move |effect| (effect, level)))
            .filter_map(|(effect, level)| match effect {
                ResearchEffectType::Bonus {
                    stat: each,
                    percent,
                } if *each == stat => Some(i64::from(*percent) * i64::from(level)),
                _ => None,
            })
            .sum();
        i32::try_from(sum).unwrap_or(if sum < 0 { i32::MIN } else { i32::MAX })
    }

    /// The factor a falling `stat` multiplies its authored value by for
    /// `set` at `levels`: 1 plus the fixed bonuses, then each [`Approach`] level
    /// closing its share of the gap to the floor, never below the floor.
    ///
    /// [`Approach`]: ResearchEffectType::Approach
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold, or a `stat` with no floor.
    pub fn scale(
        &self,
        set: &BTreeSet<ResearchNodeDesignId>,
        levels: &BTreeMap<ResearchNodeDesignId, u32>,
        stat: ResearchStatType,
    ) -> f64 {
        let floor_percent = stat
            .floor_percent()
            .unwrap_or_else(|| panic!("{stat:?} is no time stat"));
        let floor = 1.0 + f64::from(floor_percent) / 100.0;
        let mut scale = (1.0 + f64::from(self.bonus(set, levels, stat)) / 100.0).max(floor);
        for (node, level) in self.leveled(set, levels) {
            for effect in &node.effects {
                if let ResearchEffectType::Approach {
                    stat: each,
                    percent,
                } = effect
                {
                    if *each == stat {
                        let keep = 1.0 - f64::from(*percent) / 100.0;
                        scale = floor + (scale - floor) * keep.powf(f64::from(level));
                    }
                }
            }
        }
        scale.max(floor)
    }

    /// The share of the parts a wreck Strip would lose that `set` at
    /// `levels` recovers, in `[0, 1]`: each [`SalvageRecovery`] level takes
    /// its share of what the levels before it leave lost.
    ///
    /// [`SalvageRecovery`]: ResearchEffectType::SalvageRecovery
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold.
    pub fn salvage_recovery(
        &self,
        set: &BTreeSet<ResearchNodeDesignId>,
        levels: &BTreeMap<ResearchNodeDesignId, u32>,
    ) -> f64 {
        let mut lost = 1.0;
        for (node, level) in self.leveled(set, levels) {
            for effect in &node.effects {
                if let ResearchEffectType::SalvageRecovery { percent } = effect {
                    let keep = 1.0 - f64::from(*percent).min(100.0) / 100.0;
                    lost *= keep.powf(f64::from(level));
                }
            }
        }
        (1.0 - lost).clamp(0.0, 1.0)
    }

    /// The research held by generated stations at advancement zero.
    pub fn universal(&self) -> BTreeSet<ResearchNodeDesignId> {
        self.generated(0.0)
    }

    /// All nodes whose normalized depths are at most `advancement`.
    pub fn generated(&self, advancement: f32) -> BTreeSet<ResearchNodeDesignId> {
        self.depths
            .keys()
            .filter(|id| {
                self.node_advancement(id)
                    .is_some_and(|depth| depth <= advancement)
            })
            .cloned()
            .collect()
    }

    /// Places grouped by item crafting complexity and sorted by prerequisite
    /// depth. Nodes of one band and depth keep merge order: the authored
    /// order is the row order the Research tree draws.
    pub fn layout(&self, recipes: &GameRecipes) -> Vec<ResearchNodePlace> {
        let complexity = recipes.item_complexity();
        let mut places: Vec<_> = self
            .nodes
            .iter()
            .map(|node| ResearchNodePlace {
                node: node.id.clone(),
                band: node
                    .costs
                    .iter()
                    .filter_map(|line| complexity.get(&line.item))
                    .copied()
                    .max()
                    .unwrap_or(0),
                depth: self
                    .node_depth(&node.id)
                    .expect("validated research graph resolves"),
                row: 0,
            })
            .collect();
        // Stable: ties keep the merge order of `self.nodes`.
        places.sort_by_key(|place| (place.band, place.depth));
        let mut rows = BTreeMap::new();
        for place in &mut places {
            let row = rows.entry((place.band, place.depth)).or_insert(0);
            place.row = *row;
            *row += 1;
        }
        places
    }

    /// The nodes of `set`, in tree order.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold.
    fn held<'t>(
        &'t self,
        set: &'t BTreeSet<ResearchNodeDesignId>,
    ) -> impl Iterator<Item = &'t ResearchNodeDesign> {
        for id in set {
            assert!(
                self.contains(id),
                "the research node '{id}' is not in the research tree"
            );
        }
        self.nodes.iter().filter(|node| set.contains(&node.id))
    }
}

/// The research nodes a station root holds of its own: world content, from
/// its design or [`GameResearchTree::generated`]. Inserted by the spawn and
/// by the thaw from its frozen record; nothing changes it after. It moves no
/// station tier: [`StationAdvancement`](crate::markers::StationAdvancement)
/// decides that. A station the player owns adds the [`PlayerResearch`] done
/// set to it for what it builds, gains and makes in Production
/// ([`PlayerResearch::at_station`]), not for the player's Craft there.
#[derive(Component, Clone, Debug, PartialEq, Eq, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct StationResearch(pub BTreeSet<ResearchNodeDesignId>);

/// What one [`PlayerResearch::settle`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResearchSettle {
    /// The units done.
    pub units: u32,
    /// The packs those units spent.
    pub spent: BTreeMap<ItemDesignId, u32>,
    /// Each node that completed, or gained a repeat level, in completion
    /// order.
    pub completed: Vec<ResearchNodeDesignId>,
}

/// Why a cheat unlock did not complete any research.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchUnlockRefusalType {
    /// The named repeatable's next level or its unit count does not fit a `u32`.
    NextLevelDoesNotFit,
}

/// The research packs the player owns, on every ship and station together:
/// what the queue may spend. A count, not a hold: `nova_world_base` counts it
/// each frame and takes what a settle spends out of the holds.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Default)]
pub struct ResearchPacks(BTreeMap<ItemDesignId, u32>);

impl ResearchPacks {
    /// How many of `item` the player owns.
    pub fn count(&self, item: &ItemDesignId) -> u32 {
        self.0.get(item).copied().unwrap_or(0)
    }

    /// Count `count` more of `item`.
    pub fn add(&mut self, item: &ItemDesignId, count: u32) {
        if count > 0 {
            let held = self.0.entry(item.clone()).or_insert(0);
            *held = held.saturating_add(count);
        }
    }

    /// Spend one of `item`.
    fn spend(&mut self, item: &ItemDesignId) {
        let held = self
            .0
            .get_mut(item)
            .filter(|held| **held > 0)
            .unwrap_or_else(|| panic!("player research: spends '{item}' with none left"));
        *held -= 1;
        if *held == 0 {
            self.0.remove(item);
        }
    }
}

/// The player's research: one done set and one queue for the whole run,
/// saved with the world.
///
/// The queue is global: no station runs it and no dock is needed. The head
/// runs one unit at a time on the play clock
/// ([`WorldClock::play_seconds`](crate::clock::WorldClock)) and pays each
/// unit's packs when the unit ends, from the [`ResearchPacks`] the player
/// owns on any ship or station ([`Self::settle`]). While those are short of a
/// unit's packs, the head pauses: no time banks and the time and units
/// already done stay. A Switch moves neither the queue nor its progress.
/// Every owned station adds the held nodes ([`Self::held`]) to its own
/// [`StationResearch`]: the sections, bonuses and Production recipes of the
/// union are the station's. The player's Craft there reads its own nodes
/// alone, and its tier stays the one its advancement gives.
///
/// The start role's grants (`granted`) are held from the New Game on, each
/// alone: a grant is not done research and holds none of the node's
/// prerequisites, so a Load does not read a missing prerequisite as done.
#[derive(Resource, Clone, Debug, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct PlayerResearch {
    /// The nodes done, the root among them; every node a done one needs is
    /// done or granted.
    pub done: BTreeSet<ResearchNodeDesignId>,
    /// The start role's research grants, none of them done. The world save
    /// holds the role's whole list.
    pub granted: BTreeSet<ResearchNodeDesignId>,
    /// The queue in the player's order, each node once; the first is the
    /// head and runs. Every node's prerequisites are done or ahead of it.
    pub queue: Vec<ResearchNodeDesignId>,
    /// Units done per cost item toward each node's next level, kept through a
    /// Cancel, a move, a pause or a Switch. Units of an item the level's cost
    /// no longer spends, as after changed content, stay inert: no cost,
    /// readiness or units total reads them until the cost spends the item
    /// again. A completion clears the node's units, inert ones too.
    pub progress: BTreeMap<ResearchNodeDesignId, BTreeMap<ItemDesignId, u32>>,
    /// The levels done past the first, per done node that repeats. A node
    /// with none is absent.
    pub levels: BTreeMap<ResearchNodeDesignId, u32>,
    /// Play seconds banked per active cost item toward the head's next unit.
    /// Kept through a pause; cleared when the head changes or the queue
    /// empties. Time banked for an item the head's cost no longer spends
    /// stays inert, as [`Self::progress`] units do.
    pub head_banked: BTreeMap<ItemDesignId, f64>,
    /// The play second the queue last settled to ([`Self::settle`]): never
    /// after the play clock, so a Load banks no time the save did not hold.
    pub settled_at: f64,
}

impl PlayerResearch {
    /// A run's research before any is done: the root of `tree` done, the
    /// start role's `grants` granted and nothing queued. A tree with no
    /// root (a rig that merged no content) gives an empty done set.
    pub fn new(tree: &GameResearchTree, grants: &[ResearchNodeDesignId]) -> Self {
        Self {
            done: tree.starting_nodes().map(|root| root.id.clone()).collect(),
            granted: grants.iter().cloned().collect(),
            ..Self::default()
        }
    }

    /// The nodes the player holds: the done ones and the granted ones.
    pub fn held(&self) -> BTreeSet<ResearchNodeDesignId> {
        self.done.union(&self.granted).cloned().collect()
    }

    /// The duration scales of both modes of the player craft queue.
    pub fn craft_speed(&self, tree: &GameResearchTree) -> CraftSpeed {
        CraftSpeed::from_research(tree, &self.held(), &self.levels)
    }

    /// Whether the player holds `node`, done or granted.
    pub fn holds(&self, node: &ResearchNodeDesignId) -> bool {
        self.done.contains(node) || self.granted.contains(node)
    }

    /// Its own and the player's held ones.
    pub fn at_station(&self, station: &StationResearch) -> BTreeSet<ResearchNodeDesignId> {
        station.0.union(&self.held()).cloned().collect()
    }

    /// The levels of `node` the player holds: 0 when not held, 1 for a
    /// grant, 1 plus the kept levels when done.
    pub fn level(&self, node: &ResearchNodeDesignId) -> u32 {
        if self.done.contains(node) {
            self.levels
                .get(node)
                .copied()
                .unwrap_or(0)
                .saturating_add(1)
        } else {
            u32::from(self.granted.contains(node))
        }
    }

    /// Whether `node` may be researched now: not held, or done and
    /// repeating with a next level whose costs fit a `u32`.
    pub fn researchable(&self, tree: &GameResearchTree, node: &ResearchNodeDesignId) -> bool {
        let Some(design) = tree.get(node) else {
            return false;
        };
        self.researchable_again(node, design) && self.next_costs(tree, node).is_some()
    }

    /// Cost lines `node`'s next level requires: `None` for a node not in the
    /// tree, a level past `u32::MAX`, or a scaled count that does not fit.
    pub fn next_costs(
        &self,
        tree: &GameResearchTree,
        node: &ResearchNodeDesignId,
    ) -> Option<Vec<ResearchCostLine>> {
        let current = self.level(node);
        current.checked_add(1)?;
        tree.get(node)?.costs_at(current)
    }

    /// Total units across all cost lines for `node`'s next level.
    pub fn next_units(&self, tree: &GameResearchTree, node: &ResearchNodeDesignId) -> Option<u32> {
        self.next_costs(tree, node)?
            .into_iter()
            .try_fold(0_u32, |acc, line| acc.checked_add(line.count))
    }

    /// Units done for a specific cost line `item` toward `node`'s next level:
    /// all of the line's level-0 count once granted or done and non-repeating,
    /// else the units kept.
    pub fn line_done(
        &self,
        tree: &GameResearchTree,
        node: &ResearchNodeDesignId,
        item: &ItemDesignId,
    ) -> u32 {
        if let Some(design) = tree.get(node) {
            if !self.researchable_again(node, design) && self.holds(node) {
                return design
                    .costs
                    .iter()
                    .find(|line| &line.item == item)
                    .map_or(0, |line| line.count);
            }
        }
        self.progress
            .get(node)
            .and_then(|lines| lines.get(item))
            .copied()
            .unwrap_or(0)
    }

    /// Total units done across all cost lines toward `node`'s next level.
    /// Inert units of an item the level does not spend do not count.
    pub fn units_of(&self, tree: &GameResearchTree, node: &ResearchNodeDesignId) -> u32 {
        match tree.get(node) {
            Some(design) if !self.researchable_again(node, design) && self.holds(node) => {
                design.total_units()
            }
            _ => {
                let (Some(lines), Some(targets)) =
                    (self.progress.get(node), self.next_costs(tree, node))
                else {
                    return 0;
                };
                lines
                    .iter()
                    .filter(|(item, _)| targets.iter().any(|line| &line.item == *item))
                    .map(|(_, units)| units)
                    .sum()
            }
        }
    }

    /// Every item the research keeps units or banked time of, inert ones too.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.progress
            .values()
            .flat_map(BTreeMap::keys)
            .chain(self.head_banked.keys())
    }

    /// Whether held or not, `node` may take more levels: not granted, and
    /// not done unless it repeats.
    fn researchable_again(&self, node: &ResearchNodeDesignId, design: &ResearchNodeDesign) -> bool {
        !self.granted.contains(node) && (design.repeats || !self.done.contains(node))
    }

    /// The player's current [`ResearchStatType::ResearchTime`] multiplier.
    pub fn time_scale(&self, tree: &GameResearchTree) -> f64 {
        tree.scale(&self.held(), &self.levels, ResearchStatType::ResearchTime)
    }

    /// Whether the queue head has at least one incomplete cost line whose pack
    /// is in `packs`.
    pub fn head_can_advance(&self, tree: &GameResearchTree, packs: &ResearchPacks) -> bool {
        let Some(id) = self.queue.first() else {
            return false;
        };
        let Some(targets) = self.next_costs(tree, id) else {
            return false;
        };
        targets.iter().any(|line| {
            let done = self.line_done(tree, id, &line.item);
            done < line.count && packs.count(&line.item) >= 1
        })
    }

    /// Parallel wall-clock seconds remaining for `node` at play time `now`
    /// under the player's current research time scale.
    pub fn node_left_secs(
        &self,
        now: f64,
        tree: &GameResearchTree,
        node: &ResearchNodeDesignId,
        packs: &ResearchPacks,
    ) -> f64 {
        let Some(targets) = self.next_costs(tree, node) else {
            return 0.0;
        };
        let scale = self.time_scale(tree);
        let is_head = self.queue.first() == Some(node);
        let live_dt = if is_head {
            (now - self.settled_at).max(0.0)
        } else {
            0.0
        };
        targets
            .iter()
            .map(|line| {
                let done = self.line_done(tree, node, &line.item).min(line.count);
                let left_units = line.count.saturating_sub(done);
                if left_units == 0 {
                    return 0.0;
                }
                let dur = f64::from(line.duration_secs) * scale;
                let banked = if is_head {
                    self.head_banked.get(&line.item).copied().unwrap_or(0.0)
                } else {
                    0.0
                };
                let active = is_head && packs.count(&line.item) >= 1;
                let live = if active { live_dt } else { 0.0 };
                let partial = (banked + live).min(dur);
                (f64::from(left_units) * dur - partial).max(0.0)
            })
            .fold(0.0_f64, f64::max)
    }

    /// Overall work-weighted completion fraction `[0, 1]` of `node` at play
    /// time `now`.
    pub fn node_fraction(
        &self,
        now: f64,
        tree: &GameResearchTree,
        node: &ResearchNodeDesignId,
        packs: &ResearchPacks,
    ) -> f32 {
        let Some(design) = tree.get(node) else {
            return 0.0;
        };
        if !self.researchable_again(node, design) && self.holds(node) {
            return 1.0;
        }
        let Some(targets) = self.next_costs(tree, node) else {
            return 1.0;
        };
        if targets.is_empty() {
            return 1.0;
        }
        let scale = self.time_scale(tree);
        let is_head = self.queue.first() == Some(node);
        let live_dt = if is_head {
            (now - self.settled_at).max(0.0)
        } else {
            0.0
        };
        let mut total_work = 0.0_f64;
        let mut done_work = 0.0_f64;
        for line in &targets {
            let dur = (f64::from(line.duration_secs) * scale).max(f64::EPSILON);
            let line_total = f64::from(line.count) * dur;
            total_work += line_total;
            let done = self.line_done(tree, node, &line.item).min(line.count);
            let banked = if is_head && done < line.count {
                self.head_banked.get(&line.item).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            let active = is_head && done < line.count && packs.count(&line.item) >= 1;
            let live = if active { live_dt } else { 0.0 };
            let partial = if done < line.count {
                (banked + live).min(dur)
            } else {
                0.0
            };
            done_work += (f64::from(done) * dur + partial).min(line_total);
        }
        if total_work <= 0.0 {
            1.0
        } else {
            (done_work / total_work).clamp(0.0, 1.0) as f32
        }
    }

    /// Put `queue` in place of the queue. A new head starts its active pack
    /// timers afresh: the time banked toward the old head's packs goes, while
    /// completed pack units stay.
    pub fn set_queue(&mut self, queue: Vec<ResearchNodeDesignId>) {
        if queue.first() != self.queue.first() {
            self.head_banked.clear();
        }
        self.queue = queue;
    }

    /// Finish `node` and its missing prerequisites without spending packs.
    /// An already done repeatable gains one level only when named directly.
    /// Grants stay grants. Returns the completed nodes in tree order.
    ///
    /// Each completion removes that node from the queue and clears its kept
    /// progress. `node` must be in `tree`.
    ///
    /// # Errors
    ///
    /// Refuses the whole unlock if the named repeatable's next level does not fit.
    pub fn unlock(
        &mut self,
        tree: &GameResearchTree,
        node: &ResearchNodeDesignId,
    ) -> Result<Vec<ResearchNodeDesignId>, ResearchUnlockRefusalType> {
        let repeat = self.done.contains(node)
            && tree
                .get(node)
                .is_some_and(|design| self.researchable_again(node, design));
        if repeat && self.next_costs(tree, node).is_none() {
            return Err(ResearchUnlockRefusalType::NextLevelDoesNotFit);
        }
        let needed = tree.closure(node);
        let unlocked: Vec<ResearchNodeDesignId> = tree
            .iter()
            .map(|node| &node.id)
            .filter(|id| needed.contains(*id) && (!self.holds(id) || (repeat && *id == node)))
            .cloned()
            .collect();
        if !unlocked.is_empty() {
            let queue = self
                .queue
                .iter()
                .filter(|id| !unlocked.contains(id))
                .cloned()
                .collect();
            self.set_queue(queue);
            for id in &unlocked {
                self.complete_level(id);
            }
        }
        Ok(unlocked)
    }

    /// Record one completion after the caller has checked that its level fits.
    fn complete_level(&mut self, node: &ResearchNodeDesignId) {
        self.progress.remove(node);
        if !self.done.insert(node.clone()) {
            *self.levels.entry(node.clone()).or_insert(0) += 1;
        }
    }

    /// The first fault of this research against `tree`. A node the tree does
    /// not hold, granted, done, levelled, queued or in progress, is
    /// [`HeldResearchFault::Unknown`]. Every other fault is
    /// [`HeldResearchFault::Invalid`]: a grant of a done node; a done set
    /// with no root; levels of a node that is not done or does not repeat, a
    /// level count of 0 or a level whose costs do not fit a `u32`; a queue
    /// [`research_queue_fault`] refuses against the held nodes, or that
    /// queues a grant or a node whose next level's costs do not fit;
    /// progress of a grant, a done node that does not repeat, or a node whose
    /// next level's costs do not fit; banked timers with no head, for a head
    /// whose next level's costs do not fit, or of non-finite/negative values;
    /// or a settle second that is not finite and non-negative.
    ///
    /// Changed content may leave a done node without a need, progress at or
    /// past a lowered count, or units and banked time of an item the cost no
    /// longer spends: all are earned state, not faults. A need gates only
    /// research not yet done; [`Self::settle`] finishes a level its kept
    /// units cover and leaves units of an unspent item inert. The caller
    /// checks each kept item against the item catalog ([`Self::item_ids`]).
    pub fn fault(&self, tree: &GameResearchTree) -> Option<HeldResearchFault> {
        let invalid = |fault: String| Some(HeldResearchFault::Invalid(fault));
        for id in &self.granted {
            if !tree.contains(id) {
                return Some(HeldResearchFault::Unknown(id.clone()));
            }
            if self.done.contains(id) {
                return invalid(format!("grants the research node '{id}', which is done"));
            }
        }
        let held = self.held();
        // A done node whose content gained a need stays done: a need gates
        // only research not yet done, and the queue check below still
        // refuses a queued node ahead of a need it lacks.
        if let Some(id) = self.done.iter().find(|id| !tree.contains(id)) {
            return Some(HeldResearchFault::Unknown(id.clone()));
        }
        if let Some(root) = tree
            .starting_nodes()
            .find(|root| !self.done.contains(&root.id))
        {
            return invalid(format!("holds no research root '{}'", root.id));
        }
        for (id, levels) in &self.levels {
            match tree.get(id) {
                None => return Some(HeldResearchFault::Unknown(id.clone())),
                Some(node) if !node.repeats => {
                    return invalid(format!("keeps levels of '{id}', which does not repeat"));
                }
                Some(_) if !self.done.contains(id) => {
                    return invalid(format!("keeps levels of '{id}', which is not done"));
                }
                Some(_) if *levels == 0 => return invalid(format!("keeps 0 levels of '{id}'")),
                Some(node)
                    if levels.checked_add(1).is_none() || node.costs_at(*levels).is_none() =>
                {
                    return invalid(format!(
                        "keeps {levels} levels of '{id}'; its level's costs do not fit"
                    ));
                }
                Some(_) => {}
            }
        }
        if let Some(fault) = research_queue_fault(tree, &held, &self.queue) {
            return Some(fault);
        }
        if let Some(id) = self.queue.iter().find(|id| self.granted.contains(*id)) {
            return invalid(format!(
                "queues the research node '{id}', which it is granted"
            ));
        }
        if let Some(id) = self
            .queue
            .iter()
            .find(|id| self.next_costs(tree, id).is_none())
        {
            return invalid(format!(
                "queues the research node '{id}', whose next level's costs do not fit"
            ));
        }
        for node in self.progress.keys() {
            let Some(design) = tree.get(node) else {
                return Some(HeldResearchFault::Unknown(node.clone()));
            };
            if held.contains(node) && !self.researchable_again(node, design) {
                return invalid(format!("keeps progress of '{node}', which it holds"));
            }
            if self.next_costs(tree, node).is_none() {
                return invalid(format!(
                    "keeps progress of '{node}'; its next level's costs do not fit"
                ));
            }
        }
        if !self.head_banked.is_empty() {
            let Some(head) = self.queue.first() else {
                return invalid("banks research time with an empty queue".to_string());
            };
            if self.next_costs(tree, head).is_none() {
                return invalid(format!(
                    "banks research time for '{head}', whose next level's costs do not fit"
                ));
            }
            for (item, banked) in &self.head_banked {
                if !(banked.is_finite() && *banked >= 0.0) {
                    return invalid(format!("banks {banked} s of research for '{item}'"));
                }
            }
        }
        let settled = self.settled_at;
        if !(settled.is_finite() && settled >= 0.0) {
            return invalid(format!("settled at {settled} s of play"));
        }
        None
    }

    /// Run the queue from [`Self::settled_at`] to play second `now`, advancing
    /// every incomplete cost line of the head node in parallel whenever `packs`
    /// holds at least one unit of that line's pack, paying each pack when
    /// its line timer completes.
    ///
    /// A line whose pack is missing pauses and keeps its banked time while
    /// other supplied lines of the same node keep running. When every line of
    /// the head completes, the node leaves the queue and joins `done` (or
    /// gains a repeat level), and any remaining time runs the next head. A
    /// head whose kept units already cover a cost lowered by changed content
    /// completes once on the first settle that runs time, paying no pack;
    /// its units past the lowered count go with the level. Units and banked
    /// time of an item the head's cost does not spend stay inert: no line
    /// reads them, no pack of that item moves, and they go with the level.
    ///
    /// # Panics
    ///
    /// When `now` is before [`Self::settled_at`], or on a queued node the tree
    /// does not hold or with no next level.
    pub fn settle(
        &mut self,
        now: f64,
        tree: &GameResearchTree,
        packs: &mut ResearchPacks,
    ) -> ResearchSettle {
        assert!(
            now >= self.settled_at,
            "player research: settling to {now} s, before its settle clock {} s",
            self.settled_at
        );
        let mut left = now - self.settled_at;
        self.settled_at = now;
        let mut done = ResearchSettle::default();
        loop {
            let Some(id) = self.queue.first().cloned() else {
                self.head_banked.clear();
                return done;
            };
            let targets = self.next_costs(tree, &id).unwrap_or_else(|| {
                panic!(
                    "player research: the queued research node '{id}' is missing or has no next level"
                )
            });
            if targets.is_empty() {
                self.queue.remove(0);
                self.head_banked.clear();
                self.complete_level(&id);
                done.completed.push(id);
                continue;
            }
            if left <= 0.0 {
                return done;
            }
            if self.progress_covers(&id, &targets) {
                // A cost lowered under kept units: the level is paid. Finish
                // it without packs; the next level starts from no units.
                self.queue.remove(0);
                self.head_banked.clear();
                self.complete_level(&id);
                done.completed.push(id);
                continue;
            }
            let scale = self.time_scale(tree);
            // Active lines: incomplete and currently supplied with at least one pack.
            let mut active: Vec<(ItemDesignId, u32, f64, f64)> = Vec::new();
            let mut min_need = f64::INFINITY;
            for line in &targets {
                let have_done = self
                    .progress
                    .get(&id)
                    .and_then(|lines| lines.get(&line.item))
                    .copied()
                    .unwrap_or(0);
                if have_done >= line.count || packs.count(&line.item) == 0 {
                    continue;
                }
                let dur = f64::from(line.duration_secs) * scale;
                let banked = self.head_banked.get(&line.item).copied().unwrap_or(0.0);
                let need = (dur - banked).max(0.0);
                min_need = min_need.min(need);
                active.push((line.item.clone(), line.count, dur, banked));
            }
            if active.is_empty() {
                return done;
            }
            if left + 1e-12 < min_need {
                for (item, _, _, banked) in active {
                    self.head_banked.insert(item, banked + left);
                }
                return done;
            }
            let step = min_need;
            left = (left - step).max(0.0);
            for (item, _, dur, banked) in active {
                if banked + step + 1e-12 >= dur {
                    packs.spend(&item);
                    *done.spent.entry(item.clone()).or_insert(0) += 1;
                    self.head_banked.remove(&item);
                    *self
                        .progress
                        .entry(id.clone())
                        .or_default()
                        .entry(item)
                        .or_insert(0) += 1;
                    done.units += 1;
                } else {
                    self.head_banked.insert(item, banked + step);
                }
            }
            if self.progress_covers(&id, &targets) {
                self.queue.remove(0);
                self.head_banked.clear();
                self.complete_level(&id);
                done.completed.push(id);
            }
        }
    }

    /// Whether the units kept toward `node` reach every line of `targets`.
    fn progress_covers(&self, node: &ResearchNodeDesignId, targets: &[ResearchCostLine]) -> bool {
        targets.iter().all(|line| {
            self.progress
                .get(node)
                .and_then(|lines| lines.get(&line.item))
                .copied()
                .unwrap_or(0)
                >= line.count
        })
    }

    /// Overall completion fraction `[0, 1]` of the queue head at play second
    /// `now` against `packs`.
    pub fn progress(&self, now: f64, tree: &GameResearchTree, packs: &ResearchPacks) -> f32 {
        let Some(head) = self.queue.first() else {
            return 0.0;
        };
        self.node_fraction(now, tree, head, packs)
    }
}

/// Sections available to the player at a Refit site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionFitting {
    /// Buildable section prototypes with unlocked recipes.
    pub blueprints: Vec<String>,
}

impl SectionFitting {
    /// Derives the available blueprints from the player's held research.
    pub fn at(tree: &GameResearchTree, recipes: &GameRecipes, player: &PlayerResearch) -> Self {
        Self {
            blueprints: tree.sections(recipes, &player.held()),
        }
    }

    /// Checks whether `section` has an unlocked recipe.
    pub fn allows(&self, section: &str) -> Result<(), SectionFitRefusalType> {
        if self.blueprints.iter().any(|id| id == section) {
            Ok(())
        } else {
            Err(SectionFitRefusalType::NotResearched)
        }
    }
}

/// Why [`SectionFitting::allows`] refuses a section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionFitRefusalType {
    /// The section has no recipe or its recipe is locked.
    NotResearched,
}

/// Where a [`research_queue_move`] puts a queued node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResearchMoveType {
    /// To the head, its queued prerequisites ahead of it in their order.
    First,
    /// Ahead of the nearest node ahead of it that it does not need, its
    /// queued prerequisites in between with it.
    Up,
    /// Behind the nearest node behind it that does not need it, the queued
    /// nodes in between that need it with it.
    Down,
}

/// The nodes Research on `node` adds to the end of `queue` at a station
/// that holds `done`: each node of its closure that is neither done nor
/// queued, its prerequisites first and otherwise in tree order, then
/// `node`, done or not: a done node that repeats queues its next level.
/// Empty when `node` is queued. Every queued node's prerequisites stay
/// done or ahead of it.
///
/// # Panics
///
/// On a node the tree does not hold: the ledger refuses it first.
pub fn research_queue_adds(
    tree: &GameResearchTree,
    done: &BTreeSet<ResearchNodeDesignId>,
    queue: &[ResearchNodeDesignId],
    node: &ResearchNodeDesignId,
) -> Vec<ResearchNodeDesignId> {
    assert!(
        tree.contains(node),
        "the research node '{node}' is not in the research tree"
    );
    let mut missing: BTreeSet<ResearchNodeDesignId> = tree
        .closure(node)
        .into_iter()
        .filter(|id| (id == node || !done.contains(id)) && !queue.contains(id))
        .collect();
    let mut adds = Vec::with_capacity(missing.len());
    while !missing.is_empty() {
        let next = tree
            .iter()
            .find(|each| {
                missing.contains(&each.id) && each.needs.iter().all(|need| !missing.contains(need))
            })
            .expect("a closure of an acyclic tree always has a node whose needs are met");
        missing.remove(&next.id);
        adds.push(next.id.clone());
    }
    adds
}

/// The nodes Cancel on `node` takes out of `queue` at a station that holds
/// `done`: `node` and every queued node that needs it, directly or through
/// others, in queue order. A done node queued for its next level takes
/// none with it: what needs it has the level it holds. Empty when `node` is
/// not queued.
pub fn research_queue_cancel(
    tree: &GameResearchTree,
    done: &BTreeSet<ResearchNodeDesignId>,
    queue: &[ResearchNodeDesignId],
    node: &ResearchNodeDesignId,
) -> Vec<ResearchNodeDesignId> {
    if !queue.contains(node) {
        return Vec::new();
    }
    queue
        .iter()
        .filter(|each| *each == node || needs_queued(tree, done, each, node))
        .cloned()
        .collect()
}

/// Whether queued node `each` waits on queued node `node` at a station that
/// holds `done`: `node` is in `each`'s closure and not done.
fn needs_queued(
    tree: &GameResearchTree,
    done: &BTreeSet<ResearchNodeDesignId>,
    each: &ResearchNodeDesignId,
    node: &ResearchNodeDesignId,
) -> bool {
    !done.contains(node) && tree.closure(each).contains(node)
}

/// `queue` with `node` moved `to` at a station that holds `done`, or `None`
/// when the move has no place to go: `node` is not queued, or the order
/// would not change. A move changes only the order and keeps every queued
/// node's prerequisites that are not done ahead of it.
pub fn research_queue_move(
    tree: &GameResearchTree,
    done: &BTreeSet<ResearchNodeDesignId>,
    queue: &[ResearchNodeDesignId],
    node: &ResearchNodeDesignId,
    to: ResearchMoveType,
) -> Option<Vec<ResearchNodeDesignId>> {
    let at = queue.iter().position(|each| each == node)?;
    let needs: BTreeSet<ResearchNodeDesignId> = tree
        .closure(node)
        .into_iter()
        .filter(|need| need == node || !done.contains(need))
        .collect();
    let moved: Vec<ResearchNodeDesignId> = match to {
        ResearchMoveType::First => {
            let (ahead, rest): (Vec<_>, Vec<_>) =
                queue.iter().cloned().partition(|each| needs.contains(each));
            ahead.into_iter().chain(rest).collect()
        }
        ResearchMoveType::Up => {
            // Every node between the jumped one and `node` is a need.
            let jumped = queue[..at].iter().rposition(|each| !needs.contains(each))?;
            let mut moved = queue[..jumped].to_vec();
            moved.extend_from_slice(&queue[jumped + 1..=at]);
            moved.push(queue[jumped].clone());
            moved.extend_from_slice(&queue[at + 1..]);
            moved
        }
        ResearchMoveType::Down => {
            // Every node between `node` and the passed one needs it.
            let passed = at
                + 1
                + queue[at + 1..]
                    .iter()
                    .position(|each| !needs_queued(tree, done, each, node))?;
            let mut moved = queue[..at].to_vec();
            moved.push(queue[passed].clone());
            moved.extend_from_slice(&queue[at..passed]);
            moved.extend_from_slice(&queue[passed + 1..]);
            moved
        }
    };
    (moved != queue).then_some(moved)
}

/// The first fault of a research `queue` at a station that holds `done`:
/// a node the tree does not hold ([`HeldResearchFault::Unknown`]), a done
/// node that does not repeat, a node listed twice, or a node ahead of a
/// prerequisite that is neither done nor ahead of it.
pub fn research_queue_fault(
    tree: &GameResearchTree,
    done: &BTreeSet<ResearchNodeDesignId>,
    queue: &[ResearchNodeDesignId],
) -> Option<HeldResearchFault> {
    let invalid = |fault: String| Some(HeldResearchFault::Invalid(fault));
    for (at, id) in queue.iter().enumerate() {
        let Some(node) = tree.get(id) else {
            return Some(HeldResearchFault::Unknown(id.clone()));
        };
        if done.contains(id) && !node.repeats {
            return invalid(format!("queues the research node '{id}', which it holds"));
        }
        if queue[..at].contains(id) {
            return invalid(format!("queues the research node '{id}' twice"));
        }
        if let Some(need) = node
            .needs
            .iter()
            .find(|need| !done.contains(*need) && !queue[..at].contains(*need))
        {
            return invalid(format!(
                "queues the research node '{id}' ahead of '{need}', which it needs"
            ));
        }
    }
    None
}

/// Why held research does not fit the tree: a station's set, or the
/// player's grants, done set, levels, queue or progress. A save refuses an
/// [`Self::Unknown`] node as a missing reference and anything else as a
/// record no session wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeldResearchFault {
    /// It names a node the tree does not hold.
    Unknown(ResearchNodeDesignId),
    /// The tree holds every node it names, but its rules refuse it.
    Invalid(String),
}

impl fmt::Display for HeldResearchFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(id) => {
                write!(
                    f,
                    "names the research node '{id}', which is not in the tree"
                )
            }
            Self::Invalid(fault) => f.write_str(fault),
        }
    }
}

/// One fault of the merged research tree, with what set it: the merge
/// charges the packs that last set those nodes, that section or that recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchFault {
    /// What is wrong.
    pub message: String,
    /// The nodes whose definitions cause it.
    pub nodes: Vec<ResearchNodeDesignId>,
    /// The recipe whose definition causes it, when one does.
    pub recipe: Option<RecipeDesignId>,
}

impl ResearchFault {
    fn nodes(message: String, nodes: &[&ResearchNodeDesignId]) -> Self {
        Self {
            message,
            nodes: nodes.iter().map(|node| (*node).clone()).collect(),
            recipe: None,
        }
    }
}

/// Validates research prerequisites, costs, and effects against merged content.
pub fn research_tree_faults(
    tree: &GameResearchTree,
    items: &GameItems,
    recipes: &GameRecipes,
) -> Vec<ResearchFault> {
    let mut faults = Vec::new();

    // Each node on its own.
    for node in tree.iter() {
        let id = &node.id;
        if id.0.trim().is_empty() {
            push(
                &mut faults,
                "a research node has an empty id".to_string(),
                &[id],
            );
        }
        if node.name.trim().is_empty() {
            push(
                &mut faults,
                format!("research node '{id}' has an empty name"),
                &[id],
            );
        }
        if node.about.trim().is_empty() {
            push(
                &mut faults,
                format!("research node '{id}' has an empty about"),
                &[id],
            );
        }
        let mut seen = BTreeSet::new();
        for need in &node.needs {
            if need == id {
                push(
                    &mut faults,
                    format!("research node '{id}' needs itself"),
                    &[id],
                );
            } else if !seen.insert(need) {
                push(
                    &mut faults,
                    format!("research node '{id}' needs '{need}' twice"),
                    &[id],
                );
            } else if !tree.contains(need) {
                push(
                    &mut faults,
                    format!("research node '{id}' needs '{need}', which is not in the tree"),
                    &[id],
                );
            }
        }
        let mut seen_cost_items = BTreeSet::new();
        for line in &node.costs {
            if !seen_cost_items.insert(&line.item) {
                push(
                    &mut faults,
                    format!("research node '{id}' lists cost item '{}' twice", line.item),
                    &[id],
                );
            }
            if items.get(&line.item).is_none() {
                push(
                    &mut faults,
                    format!("research node '{id}' spends unknown item '{}'", line.item),
                    &[id],
                );
            }
        }
        if node.needs.is_empty() && node.costs.is_empty() {
            if node.repeats || node.repeat_scale.is_some() {
                push(
                    &mut faults,
                    format!("starting research '{id}' must be free and non-repeating"),
                    &[id],
                );
            }
            continue;
        }
        if node.costs.is_empty() {
            push(
                &mut faults,
                format!("research node '{id}' spends no pack"),
                &[id],
            );
        }
        for line in &node.costs {
            if line.count == 0 {
                push(
                    &mut faults,
                    format!("research node '{id}' spends 0 of the pack '{}'", line.item),
                    &[id],
                );
            }
            if !(line.duration_secs.is_finite() && line.duration_secs > 0.0) {
                push(
                    &mut faults,
                    format!(
                        "research node '{id}' has a duration of {} for '{}'; a unit takes a \
                         finite time above 0",
                        line.duration_secs, line.item
                    ),
                    &[id],
                );
            }
        }
        if node.repeat_scale.is_some() {
            if !node.repeats {
                push(
                    &mut faults,
                    format!("research node '{id}' defines repeat_scale but does not repeat"),
                    &[id],
                );
            } else if node.costs_at(0).is_none() || node.costs_at(1).is_none() {
                push(
                    &mut faults,
                    format!("research node '{id}' has an invalid repeat_scale formula"),
                    &[id],
                );
            }
        }
    }

    // Cycles: a node in its own closure through a need.
    for node in tree.iter() {
        let reaches_self = node
            .needs
            .iter()
            .filter(|need| *need != &node.id)
            .any(|need| tree.closure(need).contains(&node.id));
        if reaches_self {
            push(
                &mut faults,
                format!("research node '{}' needs itself through a cycle", node.id),
                &[&node.id],
            );
        }
    }

    for node in tree.iter() {
        for item in node.items() {
            // No market stocks a research pack, so one whose only producers
            // all depend on the node itself cannot be had. Any other item
            // may be bought; `.nova` compile judges those by cargo tables.
            if items
                .get(item)
                .is_none_or(|item| item.category != ItemCategoryType::Research)
            {
                continue;
            }
            let mut producers = recipes
                .item_recipes()
                .filter(|recipe| recipe.output_item() == item)
                .peekable();
            if producers.peek().is_some()
                && producers.all(|recipe| {
                    tree.unlockers.get(&recipe.id).is_some_and(|unlockers| {
                        unlockers.len() == 1 && unlockers.contains(&node.id)
                    })
                })
            {
                push(
                    &mut faults,
                    format!(
                        "research node '{}' spends '{item}', whose recipes it alone unlocks",
                        node.id
                    ),
                    &[&node.id],
                );
            }
        }
        for opened in node.recipes() {
            if recipes.get(opened).is_none() {
                push(
                    &mut faults,
                    format!(
                        "research node '{}' opens the recipe '{opened}', which is not loaded",
                        node.id
                    ),
                    &[&node.id],
                );
            }
        }
    }

    // Stats and repeats.
    for node in tree.iter() {
        let id = &node.id;
        for effect in &node.effects {
            let fault = match effect {
                ResearchEffectType::UnlockRecipe(_) if node.repeats => Some(format!(
                    "research node '{id}' repeats and opens {effect:?}; a repeating node \
                         only moves a stat or salvage"
                )),
                ResearchEffectType::Bonus { stat, percent } => match stat.floor_percent() {
                    Some(_) if node.repeats => Some(format!(
                        "research node '{id}' repeats and moves {stat:?} by a bonus; a \
                         repeating node moves a time stat by Approach"
                    )),
                    Some(floor) if *percent >= 0 || *percent < floor => Some(format!(
                        "research node '{id}' moves {stat:?} by {percent}%; a time bonus is \
                         below 0 and at least {floor}%"
                    )),
                    None if *percent <= 0 => Some(format!(
                        "research node '{id}' moves {stat:?} by {percent}%; its bonus is \
                         above 0"
                    )),
                    _ => None,
                },
                ResearchEffectType::Approach { stat, percent } => {
                    if stat.floor_percent().is_none() {
                        Some(format!(
                            "research node '{id}' approaches {stat:?}, which has no floor"
                        ))
                    } else if !node.repeats {
                        Some(format!(
                            "research node '{id}' approaches {stat:?} and does not repeat"
                        ))
                    } else if !(1..=99).contains(percent) {
                        Some(format!(
                            "research node '{id}' closes {percent}% of the {stat:?} gap; a \
                             level closes 1% to 99%"
                        ))
                    } else {
                        None
                    }
                }
                ResearchEffectType::SalvageRecovery { percent } if !(1..=100).contains(percent) => {
                    Some(format!(
                        "research node '{id}' recovers {percent}% of salvage; a level \
                         recovers 1% to 100%"
                    ))
                }
                _ => None,
            };
            if let Some(message) = fault {
                push(&mut faults, message, &[id]);
            }
        }
    }
    faults
}

/// Push a fault of `message` set by `nodes`.
fn push(faults: &mut Vec<ResearchFault>, message: String, nodes: &[&ResearchNodeDesignId]) {
    faults.push(ResearchFault::nodes(message, nodes));
}

#[cfg(test)]
mod tests {
    use nova_lang::ast::BinaryOp;

    use super::*;

    fn pack_id() -> ItemDesignId {
        ItemDesignId::from("base/ResearchPack")
    }

    fn packs_of<const N: usize>(counts: [(ItemDesignId, u32); N]) -> ResearchPacks {
        ResearchPacks(counts.into())
    }

    fn linear_repeat_scale(slope: f64) -> Expr {
        Expr::Binary {
            lhs: Box::new(Expr::Number(1.0)),
            op: BinaryOp::Add,
            rhs: Box::new(Expr::Binary {
                lhs: Box::new(Expr::Number(slope)),
                op: BinaryOp::Mul,
                rhs: Box::new(Expr::Var("level".into())),
            }),
        }
    }

    /// A non-root node of `effects` that takes 20 units at 1 s each.
    fn node(id: &str, repeats: bool, effects: Vec<ResearchEffectType>) -> ResearchNodeDesign {
        ResearchNodeDesign {
            id: id.into(),
            name: id.to_string(),
            about: format!("{id} for tests."),
            needs: vec!["base/t1_core".into()],
            costs: vec![ResearchCostLine {
                item: pack_id(),
                count: 20,
                duration_secs: 1.0,
            }],
            effects,
            repeats,
            repeat_scale: repeats.then(|| linear_repeat_scale(0.25)),
        }
    }

    fn ids(ids: &[&str]) -> BTreeSet<ResearchNodeDesignId> {
        ids.iter()
            .map(|id| ResearchNodeDesignId::from(*id))
            .collect()
    }

    fn levels(levels: &[(&str, u32)]) -> BTreeMap<ResearchNodeDesignId, u32> {
        levels.iter().map(|(id, n)| ((*id).into(), *n)).collect()
    }

    #[test]
    fn layout_rows_of_one_column_keep_merge_order_not_id_order() {
        let root = ResearchNodeDesign {
            needs: vec![],
            costs: vec![],
            ..node("base/t1_core", false, vec![])
        };
        let tree = GameResearchTree::new([
            root,
            node("base/zeta", false, vec![]),
            node("base/alpha", false, vec![]),
            node("base/mid", false, vec![]),
        ]);
        let places = tree.layout(&GameRecipes::default());
        let rows: Vec<(&str, usize, u32, u32)> = places
            .iter()
            .map(|place| (place.node.as_str(), place.band, place.depth, place.row))
            .collect();
        assert_eq!(
            rows,
            [
                ("base/t1_core", 0, 0, 0),
                ("base/zeta", 0, 1, 0),
                ("base/alpha", 0, 1, 1),
                ("base/mid", 0, 1, 2),
            ]
        );
    }

    #[test]
    fn paid_roots_unlock_at_zero_advancement_for_stations_but_not_for_players() {
        let turret = RecipeDesignId::from("turret");
        let opens = || vec![ResearchEffectType::UnlockRecipe(turret.clone())];
        let tree = GameResearchTree::new([
            ResearchNodeDesign {
                needs: vec![],
                ..node("point_defence", false, opens())
            },
            ResearchNodeDesign {
                needs: vec!["point_defence".into()],
                ..node("alternative", false, opens())
            },
        ]);
        assert_eq!(tree.node_advancement(&"point_defence".into()), Some(0.0));
        assert_eq!(tree.node_advancement(&"alternative".into()), Some(1.0));
        assert_eq!(tree.recipe_advancement(&turret), 0.0);
        assert!(!tree.recipe_unlocked(&turret, &PlayerResearch::new(&tree, &[]).held()));
        assert!(tree.recipe_unlocked(&turret, &tree.generated(0.0)));
        assert!(tree.recipe_unlocked(&turret, &ids(&["alternative"])));
    }

    #[test]
    fn repeat_scale_scales_cost_lines_by_zero_based_level_and_refuses_overflow() {
        let speed = node("base/speed", true, Vec::new());
        // 20 * (1 + 0.25 * level) => level 0: 20, level 1: 25, level 2: 30, level 3: 35.
        assert_eq!(speed.costs_at(0).unwrap()[0].count, 20);
        assert_eq!(speed.costs_at(1).unwrap()[0].count, 25);
        assert_eq!(speed.costs_at(2).unwrap()[0].count, 30);
        assert_eq!(speed.costs_at(u32::MAX), None);

        let tree = GameResearchTree::new([speed]);
        let research = PlayerResearch {
            done: ids(&["base/speed"]),
            levels: levels(&[("base/speed", 2)]),
            ..PlayerResearch::default()
        };
        assert_eq!(research.level(&"base/speed".into()), 3);
        assert_eq!(research.next_units(&tree, &"base/speed".into()), Some(35));
    }

    #[test]
    fn parallel_cost_lines_advance_independently_and_pause_only_unsupplied_lines() {
        let pack_a = ItemDesignId::from("base/IronPlate");
        let pack_b = ItemDesignId::from("base/Steel");
        let tree = GameResearchTree::new([
            ResearchNodeDesign {
                needs: Vec::new(),
                costs: Vec::new(),
                ..node("base/t1_core", false, vec![])
            },
            ResearchNodeDesign {
                costs: vec![
                    ResearchCostLine {
                        item: pack_a.clone(),
                        count: 10,
                        duration_secs: 20.0,
                    },
                    ResearchCostLine {
                        item: pack_b.clone(),
                        count: 4,
                        duration_secs: 30.0,
                    },
                ],
                ..node("frontier/ion_drives", false, Vec::new())
            },
        ]);
        // Full supply: max(10 * 20s, 4 * 30s) = 200s wall-clock.
        let mut hold = packs_of([(pack_a.clone(), 10), (pack_b.clone(), 2)]);
        let mut research = PlayerResearch {
            done: ids(&["base/t1_core"]),
            queue: vec!["frontier/ion_drives".into()],
            ..PlayerResearch::default()
        };

        // After 60s: pack_a completes 3 units (60/20), pack_b completes 2 units (60/30) and runs out.
        let first = research.settle(60.0, &tree, &mut hold);
        assert_eq!(first.units, 5);
        assert!(first.completed.is_empty());
        assert_eq!(
            research.line_done(&tree, &"frontier/ion_drives".into(), &pack_a),
            3
        );
        assert_eq!(
            research.line_done(&tree, &"frontier/ion_drives".into(), &pack_b),
            2
        );
        assert_eq!((hold.count(&pack_a), hold.count(&pack_b)), (7, 0));

        // After 200s total: pack_a finishes all 10 units while pack_b stayed paused at 2/4.
        let second = research.settle(200.0, &tree, &mut hold);
        assert_eq!(second.units, 7);
        assert!(second.completed.is_empty());
        assert_eq!(
            research.line_done(&tree, &"frontier/ion_drives".into(), &pack_a),
            10
        );
        assert_eq!(
            research.line_done(&tree, &"frontier/ion_drives".into(), &pack_b),
            2
        );
        assert!(!research.head_can_advance(&tree, &hold));

        // Supply the final 2 pack_b: completes 60s later.
        hold.add(&pack_b, 2);
        assert!(research.head_can_advance(&tree, &hold));
        let finish = research.settle(260.0, &tree, &mut hold);
        assert_eq!(finish.units, 2);
        assert_eq!(finish.completed, ["frontier/ion_drives".into()]);
        assert!(research.progress.is_empty());
        assert!(research.head_banked.is_empty());
    }

    #[test]
    fn approach_levels_close_the_gap_to_the_time_floor_and_never_pass_it() {
        let craft = |percent| ResearchEffectType::Bonus {
            stat: ResearchStatType::CraftTime,
            percent,
        };
        let tree = GameResearchTree::new([
            node("base/one", false, vec![craft(-10)]),
            node("base/two", false, vec![craft(-10)]),
            node("base/deep", false, vec![craft(-50)]),
            node(
                "base/more",
                true,
                vec![ResearchEffectType::Approach {
                    stat: ResearchStatType::CraftTime,
                    percent: 10,
                }],
            ),
        ]);
        let scale = |set: &[&str], at: &[(&str, u32)]| {
            tree.scale(&ids(set), &levels(at), ResearchStatType::CraftTime)
        };
        assert!((scale(&["base/one", "base/two"], &[]) - 0.8).abs() < 1e-9);
        let first = scale(&["base/one", "base/two", "base/more"], &[]);
        assert!((first - 0.76).abs() < 1e-9, "{first}");
        let third = scale(&["base/one", "base/two", "base/more"], &[("base/more", 2)]);
        assert!(
            (third - (0.4 + 0.4 * 0.9_f64.powi(3))).abs() < 1e-9,
            "{third}"
        );
        let far = scale(
            &["base/one", "base/two", "base/more"],
            &[("base/more", 10_000)],
        );
        assert!((0.4..0.4 + 1e-9).contains(&far), "{far}");
        let past = scale(&["base/one", "base/two", "base/deep"], &[]);
        assert!((past - 0.4).abs() < 1e-9, "{past}");
    }

    #[test]
    fn salvage_recovery_takes_its_share_of_what_each_held_level_leaves_lost() {
        let salvage = |percent| vec![ResearchEffectType::SalvageRecovery { percent }];
        let tree = GameResearchTree::new([
            node("base/one", false, salvage(10)),
            node("base/two", false, salvage(10)),
            node("base/more", true, salvage(5)),
        ]);
        let recovery =
            |set: &[&str], at: &[(&str, u32)]| tree.salvage_recovery(&ids(set), &levels(at));
        assert_eq!(recovery(&[], &[]), 0.0);
        assert!((recovery(&["base/two"], &[]) - 0.1).abs() < 1e-9);
        assert!((recovery(&["base/one", "base/two"], &[]) - 0.19).abs() < 1e-9);
        let three = recovery(&["base/one", "base/two", "base/more"], &[("base/more", 1)]);
        assert!((three - (1.0 - 0.81 * 0.95 * 0.95)).abs() < 1e-9, "{three}");
        assert!(recovery(&["base/more"], &[("base/more", u32::MAX - 1)]) <= 1.0);
    }

    /// The root and `base/a`, three units of one second and one pack each.
    fn pack_tree() -> GameResearchTree {
        let root = ResearchNodeDesign {
            needs: Vec::new(),
            costs: Vec::new(),
            ..node("base/t1_core", false, vec![])
        };
        let a = ResearchNodeDesign {
            costs: vec![ResearchCostLine {
                item: pack_id(),
                count: 3,
                duration_secs: 1.0,
            }],
            ..node("base/a", false, Vec::new())
        };
        GameResearchTree::new([root, a])
    }

    #[test]
    fn research_pauses_without_a_hold_or_packs_and_pays_each_unit_once_when_it_ends() {
        let tree = pack_tree();
        let pack = pack_id();
        let mut hold = packs_of([(pack.clone(), 2)]);
        let mut empty = packs_of([]);
        let mut research = PlayerResearch {
            queue: vec!["base/a".into()],
            ..PlayerResearch::default()
        };

        assert_eq!(research.settle(0.5, &tree, &mut hold).units, 0);
        assert_eq!(
            (research.head_banked.get(&pack).copied(), hold.count(&pack)),
            (Some(0.5), 2)
        );
        assert_eq!(research.settle(1.0, &tree, &mut empty).units, 0);
        assert_eq!(
            research.head_banked.get(&pack).copied(),
            Some(0.5),
            "no hold: the head keeps its bank"
        );
        assert!((research.progress(9.0, &tree, &empty) - (0.5 / 3.0)).abs() < 1e-6);
        assert_eq!(research.settle(2.0, &tree, &mut empty).units, 0);
        assert_eq!(
            research.head_banked.get(&pack).copied(),
            Some(0.5),
            "no packs: the paused second banks nothing"
        );

        assert_eq!(research.settle(2.75, &tree, &mut hold).units, 1);
        assert_eq!(
            (research.head_banked.get(&pack).copied(), hold.count(&pack)),
            (Some(0.25), 1),
            "the unit ends at 2.5 s and pays one pack"
        );
        assert_eq!(research.settle(10.0, &tree, &mut hold).units, 1);
        assert_eq!(
            (
                research.line_done(&tree, &"base/a".into(), &pack),
                research.head_banked.is_empty()
            ),
            (2, true),
            "the second unit pays the last pack; the rest of the jump is paused"
        );
        assert_eq!((hold.count(&pack), research.settled_at), (0, 10.0));
    }

    #[test]
    fn kept_units_that_cover_a_lowered_cost_finish_the_level_once_without_packs() {
        let tree = pack_tree();
        let pack = pack_id();
        let a: ResearchNodeDesignId = "base/a".into();
        let mut hold = packs_of([(pack.clone(), 2)]);
        // A save kept 5 units toward 'base/a'; the content now asks for 3.
        let mut research = PlayerResearch {
            done: ids(&["base/t1_core"]),
            queue: vec![a.clone()],
            progress: [(a.clone(), [(pack.clone(), 5)].into())].into(),
            ..PlayerResearch::default()
        };
        assert_eq!(research.fault(&tree), None, "earned units are not a fault");
        assert_eq!(research.node_left_secs(0.0, &tree, &a, &hold), 0.0);

        let still = research.settle(0.0, &tree, &mut hold);
        assert!(
            still.completed.is_empty(),
            "no play time: nothing completes"
        );
        let first = research.settle(0.5, &tree, &mut ResearchPacks::default());
        assert_eq!((first.completed, first.units), (vec![a.clone()], 0));
        assert_eq!(
            (
                research.done.contains(&a),
                research.queue.is_empty(),
                research.progress.is_empty(),
                hold.count(&pack)
            ),
            (true, true, true, 2),
            "the level finishes from kept units and pays no pack"
        );
        let after = research.settle(5.0, &tree, &mut hold);
        assert_eq!(
            (after.completed.len(), after.units, hold.count(&pack)),
            (0, 0, 2)
        );
        assert_eq!(research.fault(&tree), None);

        // A repeat level takes one level per covered cost, never more.
        let repeat = ResearchNodeDesign {
            costs: vec![ResearchCostLine {
                item: pack.clone(),
                count: 2,
                duration_secs: 1.0,
            }],
            ..node("base/r", true, Vec::new())
        };
        let tree = GameResearchTree::new(tree.iter().cloned().chain([repeat]));
        let r: ResearchNodeDesignId = "base/r".into();
        let mut research = PlayerResearch {
            done: ids(&["base/t1_core", "base/r"]),
            queue: vec![r.clone()],
            progress: [(r.clone(), [(pack.clone(), 10)].into())].into(),
            ..PlayerResearch::default()
        };
        assert_eq!(research.fault(&tree), None);
        let settled = research.settle(1.0, &tree, &mut hold);
        assert_eq!((settled.completed, settled.units), (vec![r.clone()], 0));
        assert_eq!((research.level(&r), research.progress.get(&r)), (2, None));
        assert_eq!(hold.count(&pack), 2);
    }

    #[test]
    fn units_of_an_item_the_cost_no_longer_spends_stay_inert_until_the_cost_spends_it_again() {
        let pack = pack_id();
        let frame = ItemDesignId::from("base/Frame");
        let a: ResearchNodeDesignId = "base/a".into();
        let spent = pack_tree();
        let swapped = GameResearchTree::new(spent.iter().cloned().map(|mut node| {
            if node.id == a {
                node.costs[0].item = frame.clone();
            }
            node
        }));
        // A save kept 2 'pack' units and 0.5 s toward the next; the content
        // now asks 'base/a' for 3 'frame' units instead.
        let kept = PlayerResearch {
            done: ids(&["base/t1_core"]),
            queue: vec![a.clone()],
            progress: [(a.clone(), [(pack.clone(), 2)].into())].into(),
            head_banked: [(pack.clone(), 0.5)].into(),
            ..PlayerResearch::default()
        };
        assert_eq!(kept.fault(&swapped), None, "inert units are not a fault");
        let packs_only = packs_of([(pack.clone(), 4)]);
        assert_eq!(
            (
                kept.units_of(&swapped, &a),
                kept.line_done(&swapped, &a, &frame),
                kept.next_units(&swapped, &a),
                kept.node_fraction(0.0, &swapped, &a, &packs_only),
                kept.node_left_secs(0.0, &swapped, &a, &packs_only),
                kept.head_can_advance(&swapped, &packs_only),
            ),
            (0, 0, Some(3), 0.0, 3.0, false),
            "no cost, readiness or units total reads the 'pack' units"
        );

        let mut research = kept.clone();
        let mut hold = packs_only.clone();
        let idle = research.settle(5.0, &swapped, &mut hold);
        assert_eq!((idle.completed.len(), idle.units), (0, 0));
        assert_eq!(
            (hold.count(&pack), &research.progress, &research.head_banked),
            (4, &kept.progress, &kept.head_banked),
            "no 'pack' moves and the kept units and time stay"
        );

        hold.add(&frame, 5);
        let first = research.settle(6.0, &swapped, &mut hold);
        assert_eq!((first.completed.len(), first.units), (0, 1));
        assert_eq!(
            (
                research.progress.get(&a),
                research.head_banked.get(&pack),
                research.units_of(&swapped, &a),
            ),
            (
                Some(&[(pack.clone(), 2), (frame.clone(), 1)].into()),
                Some(&0.5),
                1
            ),
        );
        let last = research.settle(20.0, &swapped, &mut hold);
        assert_eq!((last.completed, last.units), (vec![a.clone()], 2));
        assert_eq!(
            (
                hold.count(&pack),
                hold.count(&frame),
                research.done.contains(&a),
                research.progress.is_empty(),
                research.head_banked.is_empty(),
            ),
            (4, 2, true, true, true),
            "only 'frame' packs pay; the inert units go with the level"
        );
        assert_eq!(research.fault(&swapped), None);

        // The content spends 'pack' again: the kept units and time count.
        let mut back = kept.clone();
        back.progress.get_mut(&a).unwrap().insert(frame.clone(), 1);
        assert_eq!(back.fault(&spent), None);
        let mut hold = packs_of([(pack.clone(), 4)]);
        assert_eq!(
            (
                back.units_of(&spent, &a),
                back.node_left_secs(0.0, &spent, &a, &hold)
            ),
            (2, 0.5)
        );
        let resumed = back.settle(0.5, &spent, &mut hold);
        assert_eq!((resumed.completed, resumed.units), (vec![a.clone()], 1));
        assert_eq!(
            (hold.count(&pack), back.progress.is_empty()),
            (3, true),
            "one 'pack' pays the last unit; the 'frame' unit goes with the level"
        );

        // Kept units past the returned cost finish the level once, no pack.
        let mut over = PlayerResearch {
            progress: [(a.clone(), [(pack.clone(), 5)].into())].into(),
            head_banked: BTreeMap::new(),
            ..kept
        };
        assert_eq!(over.units_of(&swapped, &a), 0);
        let covered = over.settle(1.0, &spent, &mut hold);
        assert_eq!((covered.completed, covered.units), (vec![a.clone()], 0));
        let after = over.settle(9.0, &spent, &mut hold);
        assert_eq!(
            (
                after.completed.len(),
                hold.count(&pack),
                over.progress.is_empty()
            ),
            (0, 3, true)
        );
    }

    #[test]
    fn a_done_node_keeps_a_need_the_content_added_but_a_queue_ahead_of_one_is_refused() {
        let mut tree_nodes: Vec<ResearchNodeDesign> = pack_tree().iter().cloned().collect();
        let gained = ResearchNodeDesign {
            needs: vec!["base/t1_core".into(), "base/a".into()],
            ..node("base/b", false, Vec::new())
        };
        tree_nodes.push(gained);
        let tree = GameResearchTree::new(tree_nodes);
        let research = PlayerResearch {
            done: ids(&["base/t1_core", "base/b"]),
            ..PlayerResearch::default()
        };
        assert_eq!(research.fault(&tree), None, "'base/b' stays done");
        assert_eq!(
            research_queue_adds(&tree, &research.done, &research.queue, &"base/a".into()),
            vec![ResearchNodeDesignId::from("base/a")],
            "the missing need is still researchable"
        );

        let queued = PlayerResearch {
            done: ids(&["base/t1_core"]),
            queue: vec!["base/b".into()],
            ..PlayerResearch::default()
        };
        assert!(matches!(
            queued.fault(&tree),
            Some(HeldResearchFault::Invalid(fault)) if fault.contains("ahead of 'base/a'")
        ));
        let unknown = PlayerResearch {
            done: ids(&["base/t1_core", "base/gone"]),
            ..PlayerResearch::default()
        };
        assert_eq!(
            unknown.fault(&tree),
            Some(HeldResearchFault::Unknown("base/gone".into()))
        );
    }

    #[test]
    fn an_unlock_finishes_every_need_and_leaves_the_queue_and_grants_sound() {
        let needs = |id: &str, needs: &[&str], repeats: bool| ResearchNodeDesign {
            needs: needs.iter().map(|id| (*id).into()).collect(),
            ..node(id, repeats, Vec::new())
        };
        let root = ResearchNodeDesign {
            needs: Vec::new(),
            costs: Vec::new(),
            ..node("base/t1_core", false, vec![])
        };
        let tree = GameResearchTree::new([
            root,
            needs("base/a", &["base/t1_core"], true),
            needs("base/b", &["base/a"], false),
            needs("base/c", &["base/b"], true),
            needs("base/d", &["base/t1_core"], false),
            needs("base/e", &["base/a"], false),
        ]);
        let mut research = PlayerResearch::new(&tree, &["base/b".into()]);
        research.queue = vec!["base/a".into(), "base/d".into(), "base/e".into()];
        research.progress = [
            ("base/a".into(), [(pack_id(), 3)].into()),
            ("base/d".into(), [(pack_id(), 4)].into()),
        ]
        .into();
        research.head_banked.insert(pack_id(), 0.5);
        assert_eq!(research.fault(&tree), None);

        // The granted need stays granted; the need behind it still comes.
        let c = ResearchNodeDesignId::from("base/c");
        let unlocked = research.unlock(&tree, &c).unwrap();
        assert_eq!(unlocked, ["base/a".into(), c.clone()]);
        assert_eq!(research.level(&c), 1);
        assert!(research.levels.is_empty());
        assert_eq!(research.fault(&tree), None);
        assert_eq!(research.done, ids(&["base/t1_core", "base/a", "base/c"]));
        assert_eq!(research.granted, ids(&["base/b"]));
        assert_eq!(research.queue, ["base/d".into(), "base/e".into()]);
        assert_eq!(
            research.progress,
            [("base/d".into(), [(pack_id(), 4)].into())].into()
        );
        assert!(research.head_banked.is_empty(), "the head changed");

        // Completing a later level leaves held prerequisites and the head alone.
        let a = ResearchNodeDesignId::from("base/a");
        research.set_queue(vec![a.clone(), c.clone(), "base/d".into(), "base/e".into()]);
        research.progress.extend([
            (a.clone(), [(pack_id(), 2)].into()),
            (c.clone(), [(pack_id(), 1)].into()),
        ]);
        research.head_banked.insert(pack_id(), 0.5);
        research.settled_at = 9.0;
        assert_eq!(
            research.unlock(&tree, &c).unwrap(),
            std::slice::from_ref(&c)
        );
        assert_eq!((research.level(&a), research.level(&c)), (1, 2));
        assert_eq!(
            research.queue,
            [a.clone(), "base/d".into(), "base/e".into()]
        );
        assert_eq!(
            research.progress,
            [
                (a, [(pack_id(), 2)].into()),
                ("base/d".into(), [(pack_id(), 4)].into()),
            ]
            .into()
        );
        assert_eq!(
            (
                research.head_banked.get(&pack_id()).copied(),
                research.settled_at
            ),
            (Some(0.5), 9.0)
        );
        assert_eq!(research.fault(&tree), None);
    }

    #[test]
    fn an_exhausted_repeat_unlock_does_not_finish_missing_prerequisites() {
        let a = ResearchNodeDesignId::from("base/a");
        let b = ResearchNodeDesignId::from("base/b");
        let limit = ResearchNodeDesignId::from("base/limit");
        let tree = GameResearchTree::new([
            ResearchNodeDesign {
                needs: vec![],
                costs: Vec::new(),
                ..node("base/t1_core", false, vec![])
            },
            node("base/a", false, Vec::new()),
            ResearchNodeDesign {
                needs: vec![a.clone()],
                ..node("base/b", true, Vec::new())
            },
            ResearchNodeDesign {
                needs: vec![b.clone()],
                costs: vec![ResearchCostLine {
                    item: pack_id(),
                    count: u32::MAX,
                    duration_secs: 1.0,
                }],
                ..node("base/limit", true, Vec::new())
            },
        ]);
        let mut research = PlayerResearch::new(&tree, &[b]);
        research.done.insert(limit.clone());
        research.queue = vec![a.clone()];
        research.progress.insert(a, [(pack_id(), 1)].into());
        research.head_banked.insert(pack_id(), 0.5);
        assert_eq!(research.fault(&tree), None);
        let before = research.clone();

        assert_eq!(
            research.unlock(&tree, &limit),
            Err(ResearchUnlockRefusalType::NextLevelDoesNotFit)
        );
        assert_eq!(research, before);
    }

    #[test]
    fn one_long_settle_does_what_many_frames_do() {
        let tree = pack_tree();
        let pack = pack_id();
        let start = PlayerResearch {
            queue: vec!["base/a".into()],
            ..PlayerResearch::default()
        };
        let full = packs_of([(pack, 4)]);
        let (mut jump, mut jump_hold) = (start.clone(), full.clone());
        assert_eq!(jump.settle(3.625, &tree, &mut jump_hold).units, 3);
        let (mut frames, mut frames_hold) = (start, full);
        let done: u32 = (1..=58)
            .map(|frame| {
                frames
                    .settle(f64::from(frame) / 16.0, &tree, &mut frames_hold)
                    .units
            })
            .sum();
        assert_eq!(done, 3);
        assert!(frames.done.contains(&ResearchNodeDesignId::from("base/a")));
        assert_eq!((frames, frames_hold), (jump, jump_hold));
    }

    #[test]
    fn a_storage_bonus_counts_once_per_level() {
        let tree = GameResearchTree::new([node(
            "base/storage",
            true,
            vec![ResearchEffectType::Bonus {
                stat: ResearchStatType::StorageCap,
                percent: 5,
            }],
        )]);
        let set = ids(&["base/storage"]);
        assert_eq!(
            tree.bonus(&set, &levels(&[]), ResearchStatType::StorageCap),
            5
        );
        assert_eq!(
            tree.bonus(
                &set,
                &levels(&[("base/storage", 3)]),
                ResearchStatType::StorageCap
            ),
            20
        );
    }
}
