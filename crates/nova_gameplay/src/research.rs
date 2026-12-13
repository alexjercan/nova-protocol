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
//! from the hold of the hull the player controls ([`PlayerResearch::settle`]).
//!
//! A [`ResearchPackDesign`] is authored content keyed by the item it makes a
//! pack. It names the pack's [`CraftTierType`]: the tier of research the pack
//! serves. The mod merge publishes the effective packs as
//! [`GameResearchPacks`]; [`research_pack_faults`] is the rule the merge and
//! content lint share.
//!
//! A pack item is filed under [`ItemCategoryType::Research`] and is
//! [`ItemMarketType::CraftOnly`](crate::inventory::prelude::ItemMarketType): no market buys or sells it and no station
//! stock lists it. Item lint refuses a Research item without a pack design,
//! a craft-only item outside Research and a Research item that is not
//! craft-only.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fmt,
};

use bevy::prelude::*;

use crate::{
    civilization::CivilizationId,
    crafting::prelude::{CraftSpeed, CraftTierType, GameRecipes, RecipeDesignId},
    hash::{Fnv32, SeedStream},
    inventory::prelude::{GameItems, ItemCategoryType, ItemDesignId, ShipInventory},
};

/// Glob-import surface: `use nova_gameplay::research::prelude::*`.
pub mod prelude {
    pub use super::{
        research_pack_faults, research_queue_adds, research_queue_cancel, research_queue_fault,
        research_queue_move, research_tree_faults, research_unit_fits, GameResearchPacks,
        GameResearchTree, PlayerResearch, ResearchEffectType, ResearchFault,
        ResearchGenerationType, ResearchMoveType, ResearchNodeDesign, ResearchNodeDesignId,
        ResearchNodePlace, ResearchPackDesign, ResearchSectionFacts, ResearchSettle,
        ResearchStatType, ResearchUnlockRefusalType, SectionFitRefusalType, SectionFitting,
        StationResearch, KNOWN_CHANCE,
    };
}

/// The chance that a civilization knows a drawn branch node, drawn once per
/// civilization and node, see [`GameResearchTree::generated`].
pub const KNOWN_CHANCE: f32 = 0.5;

/// One authored research pack: the item a station's research spends and the
/// tier it serves. Every field is required.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ResearchPackDesign {
    /// The pack item; also the pack's id. An [`ItemCategoryType::Research`]
    /// item.
    pub item: ItemDesignId,
    /// The research tier the pack serves.
    pub tier: CraftTierType,
}

/// The merged research packs, by item. Inserted by the mod merge.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct GameResearchPacks(BTreeMap<ItemDesignId, ResearchPackDesign>);

impl GameResearchPacks {
    /// The catalog of `packs`; a later pack for an item replaces an earlier
    /// one.
    pub fn new(packs: impl IntoIterator<Item = ResearchPackDesign>) -> Self {
        Self(
            packs
                .into_iter()
                .map(|pack| (pack.item.clone(), pack))
                .collect(),
        )
    }

    /// The pack design of `item`, if the item is a pack.
    pub fn get(&self, item: &ItemDesignId) -> Option<&ResearchPackDesign> {
        self.0.get(item)
    }

    /// Every pack, in item id order.
    pub fn iter(&self) -> impl Iterator<Item = &ResearchPackDesign> {
        self.0.values()
    }
}

/// Every fault of `pack` on its own against `items`, keyed in the message by
/// its item: an unknown item, and an item outside
/// [`ItemCategoryType::Research`].
pub fn research_pack_faults(pack: &ResearchPackDesign, items: &GameItems) -> Vec<String> {
    let item = &pack.item;
    match items.get(item) {
        None => vec![format!("the research pack '{item}' names no item")],
        Some(design) if design.category != ItemCategoryType::Research => vec![format!(
            "the research pack '{item}' names an item filed under {:?}; a research pack must \
             be a Research item",
            design.category
        )],
        Some(_) => Vec::new(),
    }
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

/// The units each level of a repeating node takes past the level before.
pub const REPEAT_STEP_UNITS: u32 = 5;

/// What a research node gives the station that holds it, and each station
/// the player owns once the player has done it.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResearchEffectType {
    /// Marks the first node of a research band: the root marks T1, and one
    /// node each marks T2 and T3. Every other node of the band needs its
    /// marker. It opens nothing: a station's craft tier comes from its
    /// advancement ([`CraftTierType::at_advancement`]).
    ResearchTier(CraftTierType),
    /// Opens a recipe. The player's hulls run it on board once the player
    /// holds the node ([`ship_recipes`](crate::crafting::prelude::ship_recipes));
    /// a recipe no node opens runs on board from the start. A station that
    /// holds the node crafts it at any tier; a station crafts every recipe
    /// at or below its tier with no node. In the Production of an owned
    /// station the player's held node opens it too; the player's Craft at a
    /// station reads the station's own nodes only.
    UnlockRecipe(RecipeDesignId),
    /// Opens a section by its prototype id. A station that holds the node
    /// builds it ([`StationBuilds`](crate::markers::prelude::StationBuilds)); the
    /// player who holds it has its blueprint ([`SectionFitting`]).
    UnlockSection(String),
    /// The holder opens `section` once it also holds `with`, in either
    /// order. Neither node alone opens it, and it adds no node or cost.
    UnlockSectionWith {
        /// The section's prototype id.
        section: String,
        /// The other node the holder must hold.
        with: ResearchNodeDesignId,
    },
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

/// How a generated station comes to hold a node.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResearchGenerationType {
    /// Every civilization at `threshold` or above holds it, once its
    /// prerequisites are held. Every spine node is Always.
    Always {
        /// The lowest civilization advancement, in `[0, 1]`.
        threshold: f32,
    },
    /// A civilization at `threshold` or above holds it with
    /// [`KNOWN_CHANCE`], drawn once per civilization and node, once its
    /// prerequisites are held.
    Drawn {
        /// The lowest civilization advancement, in `[0, 1]`.
        threshold: f32,
    },
}

impl ResearchGenerationType {
    /// The lowest advancement that may hold the node.
    pub const fn threshold(self) -> f32 {
        match self {
            Self::Always { threshold } | Self::Drawn { threshold } => threshold,
        }
    }
}

/// One authored research node. Every field is required.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ResearchNodeDesign {
    /// Its id.
    pub id: ResearchNodeDesignId,
    /// The authored name. Use [`Self::display_name`] in player views.
    pub name: String,
    /// One line on what it gives.
    pub about: String,
    /// The band the Research tab shows it in: at least the highest tier its
    /// closure opens and each need's band. A band above that tier opens no
    /// station tier and asks for no station of that tier.
    pub tier: CraftTierType,
    /// The nodes it needs. Empty only at the root.
    pub needs: Vec<ResearchNodeDesignId>,
    /// How many units it takes. Zero only at the root.
    pub units: u32,
    /// Game seconds one unit takes on the station's research clock. Zero
    /// only at the root.
    pub unit_secs: f32,
    /// The packs one unit spends, by pack item. Empty only at the root.
    pub packs: BTreeMap<ItemDesignId, u32>,
    /// What it gives the station. At least one.
    pub effects: Vec<ResearchEffectType>,
    /// Whether the player may research it again once done. Level `n` takes
    /// [`REPEAT_STEP_UNITS`] more units per level past the first. A
    /// station holds one level of its own.
    pub repeats: bool,
    /// How a generated station comes to hold it.
    pub generation: ResearchGenerationType,
}

impl ResearchNodeDesign {
    /// Player-facing name. Keep the original base copy in the catalog so
    /// existing saves still match its digest. Mod-authored titles stay intact.
    pub fn display_name(&self) -> &str {
        match (self.id.as_str(), self.name.as_str()) {
            ("base/ammo_time_1", "Ammo time I") => "Ammo Craft Speed I",
            ("base/ammo_time_2", "Ammo time II") => "Ammo Craft Speed II",
            ("base/ammo_time_3", "Ammo time III+") => "Ammo Craft Speed III+",
            (_, name) => name,
        }
    }

    /// Player-facing summary. Derive a standalone craft speed description
    /// from its effect without changing the catalog digest.
    pub fn description(&self) -> std::borrow::Cow<'_, str> {
        if let [effect] = self.effects.as_slice() {
            if let Some(text) = effect.craft_speed_text() {
                return text.into();
            }
        }
        self.about.as_str().into()
    }

    /// The sections it opens, in authored order, each with the other node
    /// a conditional grant also needs.
    pub fn section_grants(&self) -> impl Iterator<Item = (&str, Option<&ResearchNodeDesignId>)> {
        self.effects.iter().filter_map(|effect| match effect {
            ResearchEffectType::UnlockSection(section) => Some((section.as_str(), None)),
            ResearchEffectType::UnlockSectionWith { section, with } => {
                Some((section.as_str(), Some(with)))
            }
            _ => None,
        })
    }

    /// The recipes it opens, in authored order.
    pub fn recipes(&self) -> impl Iterator<Item = &RecipeDesignId> {
        self.effects.iter().filter_map(|effect| match effect {
            ResearchEffectType::UnlockRecipe(recipe) => Some(recipe),
            _ => None,
        })
    }

    /// The units level `level` takes, from 1: `None` when the count does
    /// not fit a `u32`.
    pub fn units_at(&self, level: u32) -> Option<u32> {
        let past = level.checked_sub(1)?;
        REPEAT_STEP_UNITS
            .checked_mul(past)
            .and_then(|step| self.units.checked_add(step))
    }

    /// The research bands it marks.
    pub fn tiers(&self) -> impl Iterator<Item = CraftTierType> + '_ {
        self.effects.iter().filter_map(|effect| match effect {
            ResearchEffectType::ResearchTier(tier) => Some(*tier),
            _ => None,
        })
    }
}

/// Where the Research tab draws a node: a column per tier band and depth
/// inside it, a row by merge order inside the column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchNodePlace {
    /// The node.
    pub node: ResearchNodeDesignId,
    /// Its band.
    pub tier: CraftTierType,
    /// One more than the deepest need in the same band. With no need in the
    /// band: 0 for the root and a band marker, else 1.
    pub depth: u32,
    /// Its place in the column, from 0, in merge order.
    pub row: u32,
}

/// The merged research tree, in merge order: base file order, then each
/// mod's file order; an override keeps the place of the node it replaces.
/// Inserted by the mod merge.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct GameResearchTree {
    nodes: Vec<ResearchNodeDesign>,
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

    /// The root: the first node with no prerequisite. Tree lint holds the
    /// tree to exactly one.
    pub fn root(&self) -> Option<&ResearchNodeDesign> {
        self.nodes.iter().find(|node| node.needs.is_empty())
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
    /// hold, or a node whose need the set lacks.
    pub fn set_fault(&self, set: &BTreeSet<ResearchNodeDesignId>) -> Option<String> {
        for id in set {
            let Some(node) = self.get(id) else {
                return Some(format!(
                    "names the research node '{id}', which is not in the tree"
                ));
            };
            if let Some(need) = node.needs.iter().find(|need| !set.contains(*need)) {
                return Some(format!(
                    "holds the research node '{id}' without '{need}', which it needs"
                ));
            }
        }
        None
    }

    /// The sections `set` opens, in tree order: a conditional grant opens
    /// only when `set` also holds its other node. A station's builds, the
    /// player's blueprints and the generated parts all ask here.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold: lint and Load refuse it first.
    pub fn sections(&self, set: &BTreeSet<ResearchNodeDesignId>) -> Vec<String> {
        self.held(set)
            .flat_map(|node| {
                node.section_grants()
                    .filter(|(_, with)| with.is_none_or(|with| set.contains(with)))
                    .map(|(section, _)| section.to_string())
            })
            .collect()
    }

    /// The blueprint tier of `section`: the band of the node that opens it,
    /// the higher of the two for a pair. `None` when no node opens it.
    ///
    /// # Panics
    ///
    /// On a pair that names a node the tree does not hold: lint refuses it
    /// first.
    pub fn section_tier(&self, section: &str) -> Option<CraftTierType> {
        self.nodes.iter().find_map(|node| {
            let (_, with) = node
                .section_grants()
                .find(|(opened, _)| *opened == section)?;
            Some(with.map_or(node.tier, |with| {
                let other = self.get(with).unwrap_or_else(|| {
                    panic!("section '{section}' pairs with '{with}', which is not in the tree")
                });
                node.tier.max(other.tier)
            }))
        })
    }

    /// The recipes `set` opens.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold: lint and Load refuse it first.
    pub fn recipes(&self, set: &BTreeSet<ResearchNodeDesignId>) -> BTreeSet<RecipeDesignId> {
        self.held(set)
            .flat_map(|node| node.recipes().cloned())
            .collect()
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

    /// The node that opens `section`, if one does.
    pub fn section_node(&self, section: &str) -> Option<&ResearchNodeDesign> {
        self.nodes
            .iter()
            .find(|node| node.section_grants().any(|(opened, _)| opened == section))
    }

    /// The node that opens `recipe`, if one does.
    pub fn recipe_node(&self, recipe: &RecipeDesignId) -> Option<&ResearchNodeDesign> {
        self.nodes
            .iter()
            .find(|node| node.recipes().any(|opened| opened == recipe))
    }

    /// The nodes every generated set holds, whatever the civilization and
    /// its advancement: each [`ResearchGenerationType::Always`] node of
    /// threshold 0 or below whose needs are all such nodes. Holds the root.
    pub fn universal(&self) -> BTreeSet<ResearchNodeDesignId> {
        let mut set = BTreeSet::new();
        // Repeat until nothing joins: a node may stand before a need in
        // merge order.
        loop {
            let before = set.len();
            for node in &self.nodes {
                if matches!(node.generation, ResearchGenerationType::Always { threshold } if threshold <= 0.0)
                    && node.needs.iter().all(|need| set.contains(need))
                {
                    set.insert(node.id.clone());
                }
            }
            if set.len() == before {
                return set;
            }
        }
    }

    /// The set a station of `civilization` generated at `advancement`
    /// holds. Pure: the same tree, civilization and advancement give the
    /// same set.
    ///
    /// A node joins when its threshold is at most `advancement`, every node
    /// it needs has joined, and it is [`ResearchGenerationType::Always`] or
    /// its draw for the civilization is below [`KNOWN_CHANCE`]. The draw is
    /// FNV-1a 32 over the civilization's identity and the node id, so a
    /// node is known or not from every cell and at any advancement that
    /// reaches it. The set is closed under prerequisites.
    pub fn generated(
        &self,
        civilization: CivilizationId,
        advancement: f32,
    ) -> BTreeSet<ResearchNodeDesignId> {
        let mut set = BTreeSet::new();
        // Repeat until nothing joins: a node may stand before a need in
        // merge order.
        loop {
            let before = set.len();
            for node in &self.nodes {
                if set.contains(&node.id)
                    || node.generation.threshold() > advancement
                    || !node.needs.iter().all(|need| set.contains(need))
                {
                    continue;
                }
                let joins = match node.generation {
                    ResearchGenerationType::Always { .. } => true,
                    ResearchGenerationType::Drawn { .. } => {
                        research_draw(civilization, &node.id) < KNOWN_CHANCE
                    }
                };
                if joins {
                    set.insert(node.id.clone());
                }
            }
            if set.len() == before {
                return set;
            }
        }
    }

    /// Where the Research tab draws each node, in merge order. Unknown
    /// needs count as no need: tree lint refuses them first.
    pub fn layout(&self) -> Vec<ResearchNodePlace> {
        let mut depths: HashMap<ResearchNodeDesignId, u32> = HashMap::new();
        let mut rows: HashMap<(CraftTierType, u32), u32> = HashMap::new();
        let mut places = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let depth = self.depth(node, &mut depths, &mut Vec::new());
            let row = rows.entry((node.tier, depth)).or_default();
            places.push(ResearchNodePlace {
                node: node.id.clone(),
                tier: node.tier,
                depth,
                row: *row,
            });
            *row += 1;
        }
        places
    }

    /// The depth of `node` in its band, memoized in `depths`. `stack` holds
    /// the walk's path; a cycle, a lint fault, ends the walk.
    fn depth(
        &self,
        node: &ResearchNodeDesign,
        depths: &mut HashMap<ResearchNodeDesignId, u32>,
        stack: &mut Vec<ResearchNodeDesignId>,
    ) -> u32 {
        if let Some(depth) = depths.get(&node.id) {
            return *depth;
        }
        if node.needs.is_empty() || stack.contains(&node.id) {
            return 0;
        }
        stack.push(node.id.clone());
        let deepest = node
            .needs
            .iter()
            .filter_map(|need| self.get(need))
            .filter(|need| need.tier == node.tier)
            .map(|need| self.depth(need, depths, stack))
            .max();
        stack.pop();
        // A band's marker starts it; every other node of the band needs the
        // marker, so it comes after.
        let start = if node.tiers().next().is_some() { 0 } else { 1 };
        let depth = deepest.map_or(start, |deepest| deepest + 1);
        depths.insert(node.id.clone(), depth);
        depth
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

/// The unit draw that decides whether `civilization` knows the drawn node
/// `id`: FNV-1a 32 over the civilization's identity and the id, so it is the
/// same from every cell and does not depend on the other nodes loaded.
fn research_draw(civilization: CivilizationId, id: &ResearchNodeDesignId) -> f32 {
    let mut hash = Fnv32::new().write(&civilization.world_seed.to_le_bytes());
    for axis in civilization.node {
        hash = hash.write(&axis.to_le_bytes());
    }
    SeedStream::new(
        hash.write(b"research_node")
            .write(id.as_str().as_bytes())
            .finish(),
    )
    .unit()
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

/// The player's research: one done set and one queue for the whole run,
/// saved with the world.
///
/// The queue is global: no station runs it and no dock is needed. The head
/// runs one unit at a time on the play clock
/// ([`WorldClock::play_seconds`](crate::clock::WorldClock)) and pays each
/// unit's packs when the unit ends, from the hold of the hull the player
/// controls ([`Self::settle`]). While there is no controlled hold, or it is
/// short of a unit's packs, the head pauses: no time banks and the time and
/// units already done stay. A Switch moves neither the queue nor its
/// progress; the next unit pays from the newly controlled hull's hold.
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
    /// Units done toward each node's next level, kept through a Cancel, a
    /// move, a pause or a Switch.
    pub units: BTreeMap<ResearchNodeDesignId, u32>,
    /// The levels done past the first, per done node that repeats. A node
    /// with none is absent.
    pub levels: BTreeMap<ResearchNodeDesignId, u32>,
    /// Play seconds banked toward the head's next unit. Kept through a
    /// pause; back to zero when the head changes or the queue empties.
    pub banked_seconds: f64,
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
            done: tree
                .root()
                .map(|root| root.id.clone())
                .into_iter()
                .collect(),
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

    /// The highest band whose marker ([`ResearchEffectType::ResearchTier`])
    /// the player holds; T1 with none. A granted node does not raise it
    /// without its band's marker.
    pub fn tier(&self, tree: &GameResearchTree) -> CraftTierType {
        tree.iter()
            .filter(|node| self.holds(&node.id))
            .flat_map(ResearchNodeDesign::tiers)
            .max()
            .unwrap_or(CraftTierType::T1)
    }

    /// The nodes an owned station that holds `station` of its own gives:
    /// its own and the player's held ones.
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
    /// repeating with a next level whose units fit a `u32`.
    pub fn researchable(&self, tree: &GameResearchTree, node: &ResearchNodeDesignId) -> bool {
        let Some(design) = tree.get(node) else {
            return false;
        };
        self.researchable_again(node, design) && self.next_units(tree, node).is_some()
    }

    /// The units `node`'s next level takes: `None` for a node not in the
    /// tree, or a level count past what a `u32` holds.
    pub fn next_units(&self, tree: &GameResearchTree, node: &ResearchNodeDesignId) -> Option<u32> {
        let next = self.level(node).checked_add(1)?;
        tree.get(node)?.units_at(next)
    }

    /// The units done toward `node`'s next level: all of the node's once it
    /// is granted, or done and does not repeat, else the ones kept.
    pub fn units_of(&self, tree: &GameResearchTree, node: &ResearchNodeDesignId) -> u32 {
        match tree.get(node) {
            Some(design) if !self.researchable_again(node, design) && self.holds(node) => {
                design.units
            }
            _ => self.units.get(node).copied().unwrap_or(0),
        }
    }

    /// Whether held or not, `node` may take more levels: not granted, and
    /// not done unless it repeats.
    fn researchable_again(&self, node: &ResearchNodeDesignId, design: &ResearchNodeDesign) -> bool {
        !self.granted.contains(node) && (design.repeats || !self.done.contains(node))
    }

    /// The seconds one unit of `node` takes: its authored unit time scaled
    /// by the player's [`ResearchStatType::ResearchTime`]. The research
    /// clock and the Research view's estimate both read it.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold.
    pub fn unit_secs(&self, tree: &GameResearchTree, node: &ResearchNodeDesign) -> f64 {
        f64::from(node.unit_secs)
            * tree.scale(&self.held(), &self.levels, ResearchStatType::ResearchTime)
    }

    /// Put `queue` in place of the queue. A new head starts its next unit
    /// afresh: the time banked toward the old head's unit goes, its units
    /// and the packs stay.
    pub fn set_queue(&mut self, queue: Vec<ResearchNodeDesignId>) {
        if queue.first() != self.queue.first() {
            self.banked_seconds = 0.0;
        }
        self.queue = queue;
    }

    /// Finish `node` and its missing prerequisites without spending packs.
    /// An already done repeatable gains one level only when named directly.
    /// Grants stay grants. Returns the completed nodes in tree order.
    ///
    /// Each completion removes that node from the queue and clears its kept
    /// units. `node` must be in `tree`.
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
        if repeat && self.next_units(tree, node).is_none() {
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
        self.units.remove(node);
        if !self.done.insert(node.clone()) {
            *self.levels.entry(node.clone()).or_insert(0) += 1;
        }
    }

    /// The first fault of this research against `tree`: a grant of an
    /// unknown or done node; a done set with an unknown node, a node whose
    /// need is neither done nor granted, or no root; levels of a node that
    /// is not done or does not repeat, a level count of 0 or a level whose
    /// units do not fit a `u32`; a queue [`research_queue_fault`] refuses
    /// against the held nodes, or that queues a grant or a node whose next
    /// level's units do not fit; units of an unknown
    /// node, a grant, a done node that does not repeat, a node whose next
    /// level's units do not fit, or as many as that level takes; a banked
    /// clock or settle second that is not finite and non-negative. A granted
    /// node's own needs are not checked: the grant holds that node alone.
    /// The grants are the start role's to check, the settle second against
    /// the play clock the save's.
    pub fn fault(&self, tree: &GameResearchTree) -> Option<String> {
        for id in &self.granted {
            if !tree.contains(id) {
                return Some(format!(
                    "grants the research node '{id}', which is not in the tree"
                ));
            }
            if self.done.contains(id) {
                return Some(format!("grants the research node '{id}', which is done"));
            }
        }
        let held = self.held();
        for id in &self.done {
            let Some(node) = tree.get(id) else {
                return Some(format!(
                    "names the research node '{id}', which is not in the tree"
                ));
            };
            if let Some(need) = node.needs.iter().find(|need| !held.contains(*need)) {
                return Some(format!(
                    "holds the research node '{id}' without '{need}', which it needs"
                ));
            }
        }
        if let Some(root) = tree.root().filter(|root| !self.done.contains(&root.id)) {
            return Some(format!("holds no research root '{}'", root.id));
        }
        for (id, levels) in &self.levels {
            match tree.get(id) {
                None => {
                    return Some(format!(
                        "keeps levels of the research node '{id}', which is not in the tree"
                    ));
                }
                Some(node) if !node.repeats => {
                    return Some(format!("keeps levels of '{id}', which does not repeat"));
                }
                Some(_) if !self.done.contains(id) => {
                    return Some(format!("keeps levels of '{id}', which is not done"));
                }
                Some(_) if *levels == 0 => return Some(format!("keeps 0 levels of '{id}'")),
                Some(node) if node.units_at(levels.saturating_add(1)).is_none() => {
                    return Some(format!(
                        "keeps {levels} levels of '{id}'; its level's units do not fit"
                    ));
                }
                Some(_) => {}
            }
        }
        if let Some(fault) = research_queue_fault(tree, &held, &self.queue) {
            return Some(fault);
        }
        if let Some(id) = self.queue.iter().find(|id| self.granted.contains(*id)) {
            return Some(format!(
                "queues the research node '{id}', which it is granted"
            ));
        }
        if let Some(id) = self
            .queue
            .iter()
            .find(|id| self.next_units(tree, id).is_none())
        {
            return Some(format!(
                "queues the research node '{id}', whose next level's units do not fit"
            ));
        }
        for (node, units) in &self.units {
            match tree.get(node) {
                None => {
                    return Some(format!(
                        "keeps units of the research node '{node}', which is not in the tree"
                    ));
                }
                Some(design) if held.contains(node) && !self.researchable_again(node, design) => {
                    return Some(format!("keeps units of '{node}', which it holds"));
                }
                Some(_) => match self.next_units(tree, node) {
                    Some(next) if *units >= next => {
                        return Some(format!(
                            "keeps {units} units of '{node}', whose next level takes {next}"
                        ));
                    }
                    None => {
                        return Some(format!(
                            "keeps units of '{node}'; its next level's units do not fit"
                        ));
                    }
                    Some(_) => {}
                },
            }
        }
        let banked = self.banked_seconds;
        if !(banked.is_finite() && banked >= 0.0) {
            return Some(format!("banks {banked} s of research"));
        }
        let settled = self.settled_at;
        if !(settled.is_finite() && settled >= 0.0) {
            return Some(format!("settled at {settled} s of play"));
        }
        None
    }

    /// Run the queue from [`Self::settled_at`] to play second `now`, paying
    /// each unit's packs from `hold`, the controlled hull's, when the unit
    /// ends, and return the units done and the nodes completed.
    ///
    /// The head banks time only while `hold` is present and covers one
    /// unit's packs ([`research_unit_fits`]); otherwise it pauses and keeps
    /// what it banked. A unit takes [`Self::unit_secs`]. A node whose next
    /// level's units ([`Self::next_units`]) are done leaves the queue and
    /// joins the done set, or gains a level when done; the time after it
    /// ended runs the next head.
    ///
    /// # Panics
    ///
    /// When `now` is before [`Self::settled_at`]: the play clock never runs
    /// backwards, and the world reset sets both back together. On a queued
    /// node the tree does not hold, or with no next level: the commands and
    /// Load refuse those first.
    pub fn settle(
        &mut self,
        now: f64,
        tree: &GameResearchTree,
        mut hold: Option<&mut ShipInventory>,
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
                self.banked_seconds = 0.0;
                return done;
            };
            let node = tree.get(&id).unwrap_or_else(|| {
                panic!("player research: the queued research node '{id}' is not in the tree")
            });
            let target = self.next_units(tree, &id).unwrap_or_else(|| {
                panic!("player research: the queued research node '{id}' has no next level")
            });
            let Some(hold) = hold
                .as_deref_mut()
                .filter(|hold| research_unit_fits(&node.packs, Some(&**hold)))
            else {
                // No controlled hold, or it is short of packs: the head
                // pauses, and what it banked stays.
                return done;
            };
            let unit = self.unit_secs(tree, node);
            if self.banked_seconds + left < unit {
                self.banked_seconds += left;
                return done;
            }
            left -= unit - self.banked_seconds;
            self.banked_seconds = 0.0;
            for (item, count) in &node.packs {
                hold.remove(item, *count);
            }
            done.units += 1;
            let units = self.units.entry(id.clone()).or_insert(0);
            *units += 1;
            if *units >= target {
                self.queue.remove(0);
                self.complete_level(&id);
                done.completed.push(id);
            }
        }
    }

    /// How far the head is through its running unit, 0 to 1: the banked
    /// time, plus the time since [`Self::settled_at`] to play second `now`
    /// while `hold` covers a unit's packs. The Research pane reads it.
    pub fn progress(&self, now: f64, tree: &GameResearchTree, hold: Option<&ShipInventory>) -> f32 {
        let Some(node) = self.queue.first().and_then(|id| tree.get(id)) else {
            return 0.0;
        };
        let running = if research_unit_fits(&node.packs, hold) {
            (now - self.settled_at).max(0.0)
        } else {
            0.0
        };
        let unit = self.unit_secs(tree, node).max(f64::EPSILON);
        ((self.banked_seconds + running) / unit).min(1.0) as f32
    }
}

/// What the player may fit at one Refit site: the one gate of a Place, its
/// catalogue row, its part preparation and the pick key. The blueprint and
/// the tier are separate tests. Fitting only: Rebuild reads the station's
/// [`StationBuilds`](crate::markers::prelude::StationBuilds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionFitting {
    /// `tree.sections(&player.held())` in tree order, each with its section
    /// tier ([`GameResearchTree::section_tier`]).
    pub blueprints: Vec<(String, CraftTierType)>,
    /// Owned site: the player tier alone. Public site: the station's native
    /// tier alone.
    pub tier: CraftTierType,
}

impl SectionFitting {
    /// The fitting of `player` in `tree` at a site of native tier `station`
    /// ([`CraftTierType::at_advancement`]), `owned` by the player or not.
    ///
    /// # Panics
    ///
    /// On a held node the tree does not hold: lint and Load refuse it first.
    pub fn at(
        tree: &GameResearchTree,
        player: &PlayerResearch,
        station: CraftTierType,
        owned: bool,
    ) -> Self {
        let blueprints = tree
            .sections(&player.held())
            .into_iter()
            .map(|section| {
                let tier = tree
                    .section_tier(&section)
                    .expect("a node opens every section the tree lists");
                (section, tier)
            })
            .collect();
        Self {
            blueprints,
            tier: if owned { player.tier(tree) } else { station },
        }
    }

    /// Whether `section` may be fitted here: the player holds its blueprint
    /// and its tier is not above [`Self::tier`].
    pub fn allows(&self, section: &str) -> Result<(), SectionFitRefusalType> {
        let &(_, needs) = self
            .blueprints
            .iter()
            .find(|(held, _)| held == section)
            .ok_or(SectionFitRefusalType::NotResearched)?;
        if needs > self.tier {
            return Err(SectionFitRefusalType::AboveTier {
                needs,
                fits: self.tier,
            });
        }
        Ok(())
    }
}

/// Why [`SectionFitting::allows`] refuses a section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionFitRefusalType {
    /// The player holds no blueprint of it.
    NotResearched,
    /// Its tier is above what the site fits.
    AboveTier {
        /// The section's tier.
        needs: CraftTierType,
        /// The tier the site fits ([`SectionFitting::tier`]).
        fits: CraftTierType,
    },
}

/// Whether `hold`, the controlled hull's, covers the packs of one research
/// unit. No hold covers none. [`PlayerResearch::settle`] and the Research
/// pane share it, so the pane shows a pause exactly when the queue pauses.
pub fn research_unit_fits(
    packs: &BTreeMap<ItemDesignId, u32>,
    hold: Option<&ShipInventory>,
) -> bool {
    hold.is_some_and(|hold| packs.iter().all(|(item, count)| hold.count(item) >= *count))
}

/// What the tree rule reads of one section the merge keeps.
#[derive(Clone, Debug)]
pub struct ResearchSectionFacts<'a> {
    /// The section prototype id.
    pub id: &'a str,
    /// The lowest advancement that builds it.
    pub advancement: f32,
    /// Its build parts.
    pub parts: Vec<&'a ItemDesignId>,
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
/// a node the tree does not hold, a done node that does not repeat, a node
/// listed twice, or a node ahead of a prerequisite that is neither done nor
/// ahead of it.
pub fn research_queue_fault(
    tree: &GameResearchTree,
    done: &BTreeSet<ResearchNodeDesignId>,
    queue: &[ResearchNodeDesignId],
) -> Option<String> {
    for (at, id) in queue.iter().enumerate() {
        let Some(node) = tree.get(id) else {
            return Some(format!(
                "queues the research node '{id}', which is not in the tree"
            ));
        };
        if done.contains(id) && !node.repeats {
            return Some(format!("queues the research node '{id}', which it holds"));
        }
        if queue[..at].contains(id) {
            return Some(format!("queues the research node '{id}' twice"));
        }
        if let Some(need) = node
            .needs
            .iter()
            .find(|need| !done.contains(*need) && !queue[..at].contains(*need))
        {
            return Some(format!(
                "queues the research node '{id}' ahead of '{need}', which it needs"
            ));
        }
    }
    None
}

/// One fault of the merged research tree, with what set it: the merge
/// charges the packs that last set those nodes, that section or that recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchFault {
    /// What is wrong.
    pub message: String,
    /// The nodes whose definitions cause it.
    pub nodes: Vec<ResearchNodeDesignId>,
    /// The section whose definition causes it, when one does.
    pub section: Option<String>,
    /// The recipe whose definition causes it, when one does.
    pub recipe: Option<RecipeDesignId>,
}

impl ResearchFault {
    fn nodes(message: String, nodes: &[&ResearchNodeDesignId]) -> Self {
        Self {
            message,
            nodes: nodes.iter().map(|node| (*node).clone()).collect(),
            section: None,
            recipe: None,
        }
    }
}

/// Every fault of the merged `tree` against the merged `packs`, `recipes`
/// and `sections`:
///
/// - a node with an empty id, name or about, no effect, a need that is
///   unknown, repeated or itself, a cycle;
/// - not exactly one root (the node with no need); a root that is not
///   `Always(threshold: 0.0)`, costs anything or does not mark T1;
/// - a non-root node with no units, no unit time or no packs, a pack the
///   merge has no research pack for, a pack count of 0, a pack above the
///   node's tier;
/// - a threshold out of `[0, 1]`, below a need's, below an opened section's
///   advancement (for a conditional grant, the higher of both nodes'
///   thresholds) or an opened recipe's tier floor;
/// - a band marked by no node or twice, T1 marked off the root, a band
///   below the highest its closure marks or below a need's band, a node of
///   a band that does not need the band's marker, a marker that needs a node
///   of its own band or above, a spine node (the root, a marker and all a
///   marker needs) that is not Always;
/// - an unknown recipe opened, a recipe opened by two nodes, a section
///   opened by no node or by two, an unknown section opened;
/// - a conditional section grant with an unknown node, with itself or with
///   a node it already needs;
/// - a recipe or a section whose inputs or parts a station
///   that holds its node does not craft: one above the highest band the
///   node's closure marks that no node of the closure opens (for a
///   conditional grant, both nodes' closures);
/// - a time bonus that is not below 0 or is below its stat's floor, or
///   sits on a repeating node; a storage bonus not above 0; an Approach on a
///   stat with no floor, on a node that does not repeat, or outside
///   `1..=99`; a salvage recovery outside `1..=100`;
/// - a repeating root, and a repeating node that marks a band, or opens a
///   recipe or a section.
///
/// The root guarantees (a part of every family, a turret and a cube hull)
/// need section families and are judged by the generator's part snapshot.
pub fn research_tree_faults(
    tree: &GameResearchTree,
    packs: &GameResearchPacks,
    recipes: &GameRecipes,
    sections: &[ResearchSectionFacts<'_>],
) -> Vec<ResearchFault> {
    let mut faults = Vec::new();
    let sections_by_id: BTreeMap<&str, &ResearchSectionFacts<'_>> = sections
        .iter()
        .map(|section| (section.id, section))
        .collect();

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
        if node.effects.is_empty() {
            push(
                &mut faults,
                format!("research node '{id}' has no effect"),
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
        let threshold = node.generation.threshold();
        if !(0.0..=1.0).contains(&threshold) {
            push(
                &mut faults,
                format!("research node '{id}' has a threshold of {threshold}, outside [0, 1]"),
                &[id],
            );
        }
        if node.needs.is_empty() {
            continue;
        }
        if node.units == 0 {
            push(
                &mut faults,
                format!("research node '{id}' takes 0 units"),
                &[id],
            );
        }
        if !(node.unit_secs.is_finite() && node.unit_secs > 0.0) {
            push(
                &mut faults,
                format!(
                    "research node '{id}' has a unit_secs of {}; a unit takes a finite time \
                     above 0",
                    node.unit_secs
                ),
                &[id],
            );
        }
        if node.packs.is_empty() {
            push(
                &mut faults,
                format!("research node '{id}' spends no pack"),
                &[id],
            );
        }
        for (item, count) in &node.packs {
            if *count == 0 {
                push(
                    &mut faults,
                    format!("research node '{id}' spends 0 of the pack '{item}'"),
                    &[id],
                );
            }
            match packs.get(item) {
                None => push(
                    &mut faults,
                    format!("research node '{id}' spends '{item}', which is no research pack"),
                    &[id],
                ),
                Some(pack) if pack.tier > node.tier => push(
                    &mut faults,
                    format!(
                        "research node '{id}' is {} and spends the {} pack '{item}'; a node \
                         spends no pack above its tier",
                        node.tier, pack.tier
                    ),
                    &[id],
                ),
                Some(_) => {}
            }
        }
    }

    // The root.
    let roots: Vec<&ResearchNodeDesign> =
        tree.iter().filter(|node| node.needs.is_empty()).collect();
    match roots.as_slice() {
        [] => push(
            &mut faults,
            "the research tree has no root: every node needs another".to_string(),
            &[],
        ),
        [root] => {
            let id = &root.id;
            if root.generation != (ResearchGenerationType::Always { threshold: 0.0 }) {
                push(
                    &mut faults,
                    format!(
                        "the research root '{id}' is generated {:?}; the root is Always at \
                         threshold 0.0",
                        root.generation
                    ),
                    &[id],
                );
            }
            if root.units != 0 || root.unit_secs != 0.0 || !root.packs.is_empty() {
                push(
                    &mut faults,
                    format!(
                        "the research root '{id}' costs units, time or packs; the root costs \
                         nothing"
                    ),
                    &[id],
                );
            }
            if !root.tiers().any(|tier| tier == CraftTierType::T1) {
                push(
                    &mut faults,
                    format!("the research root '{id}' does not mark T1"),
                    &[id],
                );
            }
        }
        many => {
            let ids: Vec<&ResearchNodeDesignId> = many.iter().map(|node| &node.id).collect();
            push(
                &mut faults,
                format!(
                    "the research tree has {} roots ({}); exactly one node needs nothing",
                    many.len(),
                    ids.iter()
                        .map(|id| format!("'{id}'"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                &ids,
            );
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

    // Thresholds against needs.
    for node in tree.iter() {
        for need in node.needs.iter().filter_map(|need| tree.get(need)) {
            if node.generation.threshold() < need.generation.threshold() {
                push(
                    &mut faults,
                    format!(
                        "research node '{}' has a threshold of {} below the {} of '{}', which it \
                         needs",
                        node.id,
                        node.generation.threshold(),
                        need.generation.threshold(),
                        need.id
                    ),
                    &[&node.id, &need.id],
                );
            }
        }
    }

    // Tiers.
    let mut tier_nodes: BTreeMap<CraftTierType, Vec<&ResearchNodeDesignId>> = BTreeMap::new();
    for node in tree.iter() {
        for tier in node.tiers() {
            tier_nodes.entry(tier).or_default().push(&node.id);
            if tier == CraftTierType::T1 && !node.needs.is_empty() {
                push(
                    &mut faults,
                    format!(
                        "research node '{}' marks T1; only the root marks T1",
                        node.id
                    ),
                    &[&node.id],
                );
            }
        }
    }
    for tier in [CraftTierType::T2, CraftTierType::T3] {
        match tier_nodes.get(&tier).map(Vec::as_slice) {
            None | Some([]) => push(&mut faults, format!("no research node marks {tier}"), &[]),
            Some([_]) => {}
            Some(many) => push(
                &mut faults,
                format!(
                    "{} research nodes mark {tier}; exactly one does",
                    many.len()
                ),
                &many[1..],
            ),
        }
    }
    let closure_tier = |id: &ResearchNodeDesignId| -> CraftTierType {
        tree.closure(id)
            .iter()
            .filter_map(|member| tree.get(member))
            .flat_map(ResearchNodeDesign::tiers)
            .max()
            .unwrap_or(CraftTierType::T1)
    };
    for node in tree.iter() {
        let highest = closure_tier(&node.id);
        if node.tier < highest {
            let closure: Vec<ResearchNodeDesignId> = tree.closure(&node.id).into_iter().collect();
            let mut set_by: Vec<&ResearchNodeDesignId> = closure.iter().collect();
            set_by.retain(|member| {
                *member == &node.id
                    || tree
                        .get(member)
                        .is_some_and(|member| member.tiers().any(|tier| tier == highest))
            });
            push(
                &mut faults,
                format!(
                    "research node '{}' is {} and its closure marks {highest}; a node is at \
                     least the highest band its closure marks",
                    node.id, node.tier
                ),
                &set_by,
            );
        }
        for need in node.needs.iter().filter_map(|need| tree.get(need)) {
            if need.tier > node.tier {
                push(
                    &mut faults,
                    format!(
                        "research node '{}' is {} and needs '{}', which is {}; a node is at \
                         least the band of each node it needs",
                        node.id, node.tier, need.id, need.tier
                    ),
                    &[&node.id],
                );
            }
        }
    }
    // A marker starts its band: every other node of the band needs it, and
    // it needs only nodes of lower bands.
    let markers: BTreeMap<CraftTierType, &ResearchNodeDesignId> = tier_nodes
        .iter()
        .filter_map(|(tier, ids)| match ids.as_slice() {
            [id] => Some((*tier, *id)),
            _ => None,
        })
        .collect();
    for node in tree.iter() {
        let Some(marker) = markers.get(&node.tier) else {
            continue;
        };
        if *marker == &node.id {
            for need in node.needs.iter().filter_map(|need| tree.get(need)) {
                if need.tier >= node.tier {
                    push(
                        &mut faults,
                        format!(
                            "research node '{}' marks {} and needs '{}', which is {}; a \
                             marker needs only nodes of lower bands",
                            node.id, node.tier, need.id, need.tier
                        ),
                        &[&node.id],
                    );
                }
            }
        } else if !tree.closure(&node.id).contains(*marker) {
            push(
                &mut faults,
                format!(
                    "research node '{}' is {} and does not need '{marker}', which marks {}; \
                     every other node of a band needs its marker",
                    node.id, node.tier, node.tier
                ),
                &[&node.id],
            );
        }
    }
    let mut spine: BTreeSet<ResearchNodeDesignId> =
        roots.iter().map(|root| root.id.clone()).collect();
    for ids in tier_nodes.values() {
        for id in ids {
            spine.extend(tree.closure(id));
        }
    }
    for id in &spine {
        let Some(node) = tree.get(id) else {
            continue;
        };
        if !matches!(node.generation, ResearchGenerationType::Always { .. }) {
            push(
                &mut faults,
                format!(
                    "research node '{id}' is on the spine and generated Drawn; a node the root \
                     or a band marker is, or needs, is Always"
                ),
                &[id],
            );
        }
    }

    // Recipes. A node gates a recipe on board for the player, and opens it
    // at a station below the recipe's tier.
    let mut recipe_openers: BTreeMap<&RecipeDesignId, Vec<&ResearchNodeDesignId>> = BTreeMap::new();
    for node in tree.iter() {
        for opened in node.recipes() {
            match recipes.get(opened) {
                None => push(
                    &mut faults,
                    format!(
                        "research node '{}' opens the recipe '{opened}', which is not loaded",
                        node.id
                    ),
                    &[&node.id],
                ),
                Some(recipe) => {
                    recipe_openers.entry(opened).or_default().push(&node.id);
                    if node.generation.threshold() < recipe.tier.floor() {
                        push(
                            &mut faults,
                            format!(
                                "research node '{}' has a threshold of {} and opens the {} \
                                 recipe '{opened}', whose floor is {}",
                                node.id,
                                node.generation.threshold(),
                                recipe.tier,
                                recipe.tier.floor()
                            ),
                            &[&node.id],
                        );
                    }
                }
            }
        }
    }
    for (recipe, openers) in &recipe_openers {
        if openers.len() > 1 {
            push(
                &mut faults,
                format!(
                    "the recipe '{recipe}' is opened by {} research nodes; at most one \
                     opens it",
                    openers.len()
                ),
                &openers[1..],
            );
        }
    }
    // The recipes an item takes to make, through every recipe that makes it
    // or one of its inputs.
    let makers: BTreeMap<&ItemDesignId, &crate::crafting::prelude::RecipeDesign> = recipes
        .iter()
        .map(|recipe| (recipe.output_item(), recipe))
        .collect();
    let recipes_for = |item: &ItemDesignId| -> Vec<&crate::crafting::prelude::RecipeDesign> {
        let mut found = Vec::new();
        let mut seen = BTreeSet::new();
        let mut pending = vec![item];
        while let Some(next) = pending.pop() {
            if !seen.insert(next) {
                continue;
            }
            let Some(recipe) = makers.get(next) else {
                continue;
            };
            found.push(*recipe);
            pending.extend(recipe.inputs.iter().map(|(input, _)| input));
        }
        found
    };
    // Whether every station that holds `closure`, whose highest marked band
    // is `tier`, crafts `recipe`: it is at or below the band, or a node of
    // the closure opens it.
    let crafts = |closure: &BTreeSet<ResearchNodeDesignId>,
                  tier: CraftTierType,
                  recipe: &crate::crafting::prelude::RecipeDesign| {
        recipe.tier <= tier
            || recipe_openers
                .get(&recipe.id)
                .is_some_and(|openers| openers.iter().any(|opener| closure.contains(*opener)))
    };
    for node in tree.iter() {
        let closure = tree.closure(&node.id);
        let node_tier = closure_tier(&node.id);
        for opened in node.recipes() {
            let Some(recipe) = recipes.get(opened) else {
                continue;
            };
            if recipe.tier <= node_tier {
                continue;
            }
            for (input, _) in &recipe.inputs {
                for needed in recipes_for(input) {
                    if !crafts(&closure, node_tier, needed) {
                        faults.push(ResearchFault {
                            message: format!(
                                "research node '{}' opens the recipe '{opened}', which takes \
                                 '{input}', made through the {} recipe '{}', which a \
                                 {node_tier} station that holds it does not craft",
                                node.id, needed.tier, needed.id
                            ),
                            nodes: vec![node.id.clone()],
                            section: None,
                            recipe: Some(needed.id.clone()),
                        });
                    }
                }
            }
        }
    }

    // Sections. A conditional grant opens for a holder of both nodes, so its
    // threshold and its craftable parts are judged over both.
    let mut section_openers: BTreeMap<&str, Vec<&ResearchNodeDesignId>> = BTreeMap::new();
    for node in tree.iter() {
        for (opened, with) in node.section_grants() {
            let Some(section) = sections_by_id.get(opened) else {
                push(
                    &mut faults,
                    format!(
                        "research node '{}' opens the section '{opened}', which is not loaded",
                        node.id
                    ),
                    &[&node.id],
                );
                continue;
            };
            section_openers.entry(opened).or_default().push(&node.id);
            let other = match with {
                None => None,
                Some(with) => {
                    let fault = if *with == node.id {
                        Some("itself; a conditional grant names another node".to_string())
                    } else if !tree.contains(with) {
                        Some(format!("'{with}', which is not in the tree"))
                    } else if tree.closure(&node.id).contains(with) {
                        Some(format!("'{with}', which it already needs"))
                    } else {
                        None
                    };
                    if let Some(fault) = fault {
                        push(
                            &mut faults,
                            format!(
                                "research node '{}' opens the section '{opened}' with {fault}",
                                node.id
                            ),
                            &[&node.id],
                        );
                        continue;
                    }
                    tree.get(with)
                }
            };
            let mut closure = tree.closure(&node.id);
            let mut node_tier = closure_tier(&node.id);
            let mut threshold = node.generation.threshold();
            let mut holder = format!("research node '{}'", node.id);
            if let Some(other) = other {
                closure.extend(tree.closure(&other.id));
                node_tier = node_tier.max(closure_tier(&other.id));
                threshold = threshold.max(other.generation.threshold());
                holder = format!("{holder} with '{}'", other.id);
            }
            if threshold < section.advancement {
                faults.push(ResearchFault {
                    message: format!(
                        "{holder} has a threshold of {threshold} and opens the section \
                         '{opened}', which opens at advancement {}",
                        section.advancement
                    ),
                    nodes: vec![node.id.clone()],
                    section: Some(opened.to_string()),
                    recipe: None,
                });
            }
            for part in &section.parts {
                for needed in recipes_for(part) {
                    if !crafts(&closure, node_tier, needed) {
                        faults.push(ResearchFault {
                            message: format!(
                                "{holder} opens the section '{opened}', which takes \
                                 '{part}', made through the {} recipe '{}', which a \
                                 {node_tier} station that holds it does not craft",
                                needed.tier, needed.id
                            ),
                            nodes: vec![node.id.clone()],
                            section: Some(opened.to_string()),
                            recipe: Some(needed.id.clone()),
                        });
                    }
                }
            }
        }
    }
    for section in sections {
        match section_openers.get(section.id).map(Vec::as_slice) {
            None | Some([]) => faults.push(ResearchFault {
                message: format!("the section '{}' is opened by no research node", section.id),
                nodes: Vec::new(),
                section: Some(section.id.to_string()),
                recipe: None,
            }),
            Some([_]) => {}
            Some(many) => faults.push(ResearchFault::nodes(
                format!(
                    "the section '{}' is opened by {} research nodes; exactly one opens it",
                    section.id,
                    many.len()
                ),
                &many[1..],
            )),
        }
    }

    // Stats and repeats.
    for node in tree.iter() {
        let id = &node.id;
        if node.repeats && node.needs.is_empty() {
            push(
                &mut faults,
                format!("the research root '{id}' repeats"),
                &[id],
            );
        }
        for effect in &node.effects {
            let fault = match effect {
                ResearchEffectType::ResearchTier(_)
                | ResearchEffectType::UnlockRecipe(_)
                | ResearchEffectType::UnlockSection(_)
                | ResearchEffectType::UnlockSectionWith { .. }
                    if node.repeats =>
                {
                    Some(format!(
                        "research node '{id}' repeats and opens {effect:?}; a repeating node \
                         only moves a stat or salvage"
                    ))
                }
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
    use super::*;
    use crate::{crafting::prelude::CraftStationAt, markers::prelude::StationAdvancement};

    /// A non-root node of `effects` that takes 20 units.
    fn node(id: &str, repeats: bool, effects: Vec<ResearchEffectType>) -> ResearchNodeDesign {
        ResearchNodeDesign {
            id: id.into(),
            name: id.to_string(),
            about: format!("{id} for tests."),
            tier: CraftTierType::T1,
            needs: vec!["base/t1_core".into()],
            units: 20,
            unit_secs: 1.0,
            packs: [(ItemDesignId::from("ResearchPack"), 1)].into(),
            effects,
            repeats,
            generation: ResearchGenerationType::Always { threshold: 0.0 },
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

    /// The root, then `base/pierce`, which opens `single` and `twin_pierce`
    /// with `with`, and `base/twin`, which opens `twin`; `twin_first` puts
    /// `base/twin` before `base/pierce` in merge order.
    fn pierce_tree(with: &str, twin_first: bool) -> GameResearchTree {
        let root = ResearchNodeDesign {
            needs: Vec::new(),
            units: 0,
            unit_secs: 0.0,
            packs: BTreeMap::new(),
            ..node(
                "base/t1_core",
                false,
                vec![ResearchEffectType::ResearchTier(CraftTierType::T1)],
            )
        };
        let pierce = node(
            "base/pierce",
            false,
            vec![
                ResearchEffectType::UnlockSection("single".to_string()),
                ResearchEffectType::UnlockSectionWith {
                    section: "twin_pierce".to_string(),
                    with: with.into(),
                },
            ],
        );
        let twin = node(
            "base/twin",
            false,
            vec![ResearchEffectType::UnlockSection("twin".to_string())],
        );
        if twin_first {
            GameResearchTree::new([root, twin, pierce])
        } else {
            GameResearchTree::new([root, pierce, twin])
        }
    }

    #[test]
    fn a_conditional_section_opens_only_when_both_nodes_are_held_in_either_order() {
        for twin_first in [false, true] {
            let tree = pierce_tree("base/twin", twin_first);
            let opened = |set: &[&str]| {
                let mut sections = tree.sections(&ids(set));
                sections.sort();
                sections
            };
            assert_eq!(opened(&["base/t1_core"]), Vec::<String>::new());
            assert_eq!(opened(&["base/t1_core", "base/pierce"]), ["single"]);
            assert_eq!(opened(&["base/t1_core", "base/twin"]), ["twin"]);
            assert_eq!(
                opened(&["base/t1_core", "base/pierce", "base/twin"]),
                ["single", "twin", "twin_pierce"],
                "twin first in merge order: {twin_first}"
            );
        }
        // Done in either order, or one done and the other granted.
        let tree = pierce_tree("base/twin", false);
        for (done, granted) in [
            (&["base/pierce", "base/twin"][..], &[][..]),
            (&["base/twin"][..], &["base/pierce"][..]),
            (&["base/pierce"][..], &["base/twin"][..]),
        ] {
            let mut research = PlayerResearch::new(&tree, &[]);
            for id in done {
                research.done.insert((*id).into());
            }
            for id in granted {
                research.granted.insert((*id).into());
            }
            assert!(
                tree.sections(&research.held())
                    .contains(&"twin_pierce".to_string()),
                "done {done:?}, granted {granted:?}"
            );
        }
    }

    #[test]
    fn a_conditional_section_grant_names_a_known_node_it_does_not_already_need() {
        let facts: Vec<ResearchSectionFacts<'_>> = ["single", "twin", "twin_pierce"]
            .into_iter()
            .map(|id| ResearchSectionFacts {
                id,
                advancement: 0.0,
                parts: Vec::new(),
            })
            .collect();
        let grant_faults = |with: &str| -> Vec<String> {
            research_tree_faults(
                &pierce_tree(with, false),
                &GameResearchPacks::new([]),
                &GameRecipes::new([]),
                &facts,
            )
            .into_iter()
            .map(|fault| fault.message)
            .filter(|message| message.contains("'twin_pierce' with"))
            .collect()
        };
        assert_eq!(grant_faults("base/twin"), Vec::<String>::new());
        assert_eq!(
            grant_faults("base/nowhere"),
            [
                "research node 'base/pierce' opens the section 'twin_pierce' with \
              'base/nowhere', which is not in the tree"
            ]
        );
        assert_eq!(
            grant_faults("base/pierce"),
            [
                "research node 'base/pierce' opens the section 'twin_pierce' with itself; a \
              conditional grant names another node"
            ]
        );
        assert_eq!(
            grant_faults("base/t1_core"),
            [
                "research node 'base/pierce' opens the section 'twin_pierce' with \
              'base/t1_core', which it already needs"
            ]
        );
    }

    /// A band marker starts its band: it needs only nodes of lower bands,
    /// and every other node of the band needs it.
    #[test]
    fn a_band_marker_needs_only_lower_bands_and_the_rest_of_its_band_needs_it() {
        use CraftTierType::{T1, T2};
        let banded = |id: &str, tier, needs: &[&str], effect| ResearchNodeDesign {
            tier,
            needs: needs.iter().map(|need| (*need).into()).collect(),
            ..node(id, false, vec![effect])
        };
        let section = |id: &str| ResearchEffectType::UnlockSection(id.to_string());
        let boundary_faults = |marker_needs: &[&str], plate_needs: &[&str]| -> Vec<String> {
            let root = ResearchNodeDesign {
                needs: Vec::new(),
                units: 0,
                unit_secs: 0.0,
                packs: BTreeMap::new(),
                ..node(
                    "base/t1_core",
                    false,
                    vec![ResearchEffectType::ResearchTier(T1)],
                )
            };
            let tree = GameResearchTree::new([
                root,
                banded("base/early", T1, &["base/t1_core"], section("early")),
                banded(
                    "base/t2",
                    T2,
                    marker_needs,
                    ResearchEffectType::ResearchTier(T2),
                ),
                banded("base/plate", T2, plate_needs, section("plate")),
            ]);
            research_tree_faults(
                &tree,
                &GameResearchPacks::new([]),
                &GameRecipes::new([]),
                &[],
            )
            .into_iter()
            .map(|fault| fault.message)
            .filter(|message| message.contains("marker"))
            .collect()
        };
        assert_eq!(
            boundary_faults(&["base/early"], &["base/t2"]),
            Vec::<String>::new()
        );
        assert_eq!(
            boundary_faults(&["base/early"], &["base/early"]),
            [
                "research node 'base/plate' is T2 and does not need 'base/t2', which marks T2; \
                 every other node of a band needs its marker"
            ]
        );
        assert_eq!(
            boundary_faults(&["base/plate"], &["base/early"]),
            [
                "research node 'base/t2' marks T2 and needs 'base/plate', which is T2; a marker \
                 needs only nodes of lower bands",
                "research node 'base/plate' is T2 and does not need 'base/t2', which marks T2; \
                 every other node of a band needs its marker",
            ]
        );
    }

    #[test]
    fn each_repeat_level_takes_five_more_units_and_an_unfit_level_takes_none() {
        let speed = node("base/speed", true, Vec::new());
        assert_eq!(speed.units_at(0), None);
        assert_eq!(speed.units_at(1), Some(20));
        assert_eq!(speed.units_at(3), Some(30));
        assert_eq!(speed.units_at(u32::MAX), None);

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
            units: 0,
            unit_secs: 0.0,
            packs: BTreeMap::new(),
            ..node(
                "base/t1_core",
                false,
                vec![ResearchEffectType::ResearchTier(CraftTierType::T1)],
            )
        };
        let a = ResearchNodeDesign {
            units: 3,
            ..node("base/a", false, Vec::new())
        };
        GameResearchTree::new([root, a])
    }

    #[test]
    fn research_pauses_without_a_hold_or_packs_and_pays_each_unit_once_when_it_ends() {
        let tree = pack_tree();
        let items = crate::test_support::test_items();
        let pack = ItemDesignId::from("ResearchPack");
        let mut hold = ShipInventory::new(&items, 1_000_000, [(pack.clone(), 2)]);
        let mut empty = ShipInventory::new(&items, 1_000_000, []);
        let mut research = PlayerResearch {
            queue: vec!["base/a".into()],
            ..PlayerResearch::default()
        };

        assert_eq!(research.settle(0.5, &tree, Some(&mut hold)).units, 0);
        assert_eq!((research.banked_seconds, hold.count(&pack)), (0.5, 2));
        assert_eq!(research.settle(1.0, &tree, None).units, 0);
        assert_eq!(
            research.banked_seconds, 0.5,
            "no hold: the head keeps its bank"
        );
        assert_eq!(research.progress(9.0, &tree, None), 0.5);
        assert_eq!(research.settle(2.0, &tree, Some(&mut empty)).units, 0);
        assert_eq!(
            research.banked_seconds, 0.5,
            "no packs: the paused second banks nothing"
        );

        assert_eq!(research.settle(2.75, &tree, Some(&mut hold)).units, 1);
        assert_eq!(
            (research.banked_seconds, hold.count(&pack)),
            (0.25, 1),
            "the unit ends at 2.5 s and pays one pack"
        );
        assert_eq!(research.settle(10.0, &tree, Some(&mut hold)).units, 1);
        assert_eq!(
            (
                research.units.get(&"base/a".into()),
                research.banked_seconds
            ),
            (Some(&2), 0.0),
            "the second unit pays the last pack; the rest of the jump is paused"
        );
        assert_eq!((hold.count(&pack), research.settled_at), (0, 10.0));
    }

    #[test]
    fn an_unlock_finishes_every_need_and_leaves_the_queue_and_grants_sound() {
        let needs = |id: &str, needs: &[&str], repeats: bool| ResearchNodeDesign {
            needs: needs.iter().map(|id| (*id).into()).collect(),
            ..node(id, repeats, Vec::new())
        };
        let root = ResearchNodeDesign {
            needs: Vec::new(),
            units: 0,
            unit_secs: 0.0,
            packs: BTreeMap::new(),
            ..node(
                "base/t1_core",
                false,
                vec![ResearchEffectType::ResearchTier(CraftTierType::T1)],
            )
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
        research.units = [("base/a".into(), 3), ("base/d".into(), 4)].into();
        research.banked_seconds = 0.5;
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
        assert_eq!(research.units, [("base/d".into(), 4)].into());
        assert_eq!(research.banked_seconds, 0.0, "the head changed");

        // Completing a later level leaves held prerequisites and the head alone.
        let a = ResearchNodeDesignId::from("base/a");
        research.set_queue(vec![a.clone(), c.clone(), "base/d".into(), "base/e".into()]);
        research.units.extend([(a.clone(), 2), (c.clone(), 1)]);
        research.banked_seconds = 0.5;
        research.settled_at = 9.0;
        assert_eq!(research.unlock(&tree, &c).unwrap(), [c.clone()]);
        assert_eq!((research.level(&a), research.level(&c)), (1, 2));
        assert_eq!(
            research.queue,
            [a.clone(), "base/d".into(), "base/e".into()]
        );
        assert_eq!(research.units, [(a, 2), ("base/d".into(), 4)].into());
        assert_eq!((research.banked_seconds, research.settled_at), (0.5, 9.0));
        assert_eq!(research.fault(&tree), None);
    }

    #[test]
    fn an_exhausted_repeat_unlock_does_not_finish_missing_prerequisites() {
        let a = ResearchNodeDesignId::from("base/a");
        let b = ResearchNodeDesignId::from("base/b");
        let limit = ResearchNodeDesignId::from("base/limit");
        let tree = GameResearchTree::new([
            ResearchNodeDesign {
                needs: Vec::new(),
                ..node("base/t1_core", false, Vec::new())
            },
            node("base/a", false, Vec::new()),
            ResearchNodeDesign {
                needs: vec![a.clone()],
                ..node("base/b", true, Vec::new())
            },
            ResearchNodeDesign {
                needs: vec![b.clone()],
                units: u32::MAX,
                ..node("base/limit", true, Vec::new())
            },
        ]);
        let mut research = PlayerResearch::new(&tree, &[b]);
        research.done.insert(limit.clone());
        research.queue = vec![a.clone()];
        research.units.insert(a, 1);
        research.banked_seconds = 0.5;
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
        let items = crate::test_support::test_items();
        let pack = ItemDesignId::from("ResearchPack");
        let start = PlayerResearch {
            queue: vec!["base/a".into()],
            ..PlayerResearch::default()
        };
        let full = ShipInventory::new(&items, 1_000_000, [(pack, 4)]);
        let (mut jump, mut jump_hold) = (start.clone(), full.clone());
        assert_eq!(jump.settle(3.625, &tree, Some(&mut jump_hold)).units, 3);
        let (mut frames, mut frames_hold) = (start, full);
        let done: u32 = (1..=58)
            .map(|frame| {
                frames
                    .settle(f64::from(frame) / 16.0, &tree, Some(&mut frames_hold))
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

    /// The root, which marks T1 and opens `hull`; `t2`, which marks T2;
    /// `pdc`, T1, which opens `pdc` and, with `heavy`, `paired`; `heavy`, T2,
    /// which opens `heavy`; and `grant`, T1, which opens `granted`.
    fn fitting_tree() -> GameResearchTree {
        let opens = |section: &str| ResearchEffectType::UnlockSection(section.to_string());
        let marks = ResearchEffectType::ResearchTier;
        let t2 = |design| ResearchNodeDesign {
            tier: CraftTierType::T2,
            ..design
        };
        let root = ResearchNodeDesign {
            needs: Vec::new(),
            units: 0,
            unit_secs: 0.0,
            packs: BTreeMap::new(),
            ..node("root", false, vec![marks(CraftTierType::T1), opens("hull")])
        };
        GameResearchTree::new([
            root,
            t2(node("t2", false, vec![marks(CraftTierType::T2)])),
            node(
                "pdc",
                false,
                vec![
                    opens("pdc"),
                    ResearchEffectType::UnlockSectionWith {
                        section: "paired".to_string(),
                        with: "heavy".into(),
                    },
                ],
            ),
            t2(node("heavy", false, vec![opens("heavy")])),
            node("grant", false, vec![opens("granted")]),
        ])
    }

    #[test]
    fn a_public_refit_fits_a_blueprint_up_to_the_station_tier_alone() {
        let tree = fitting_tree();
        let above = Err(SectionFitRefusalType::AboveTier {
            needs: CraftTierType::T2,
            fits: CraftTierType::T1,
        });
        let mut player = PlayerResearch::new(&tree, &["grant".into()]);
        player.done.extend(ids(&["t2", "pdc", "heavy"]));
        assert_eq!(player.tier(&tree), CraftTierType::T2);

        let low_station = SectionFitting::at(&tree, &player, CraftTierType::T1, false);
        assert_eq!(low_station.tier, CraftTierType::T1);
        assert_eq!(low_station.allows("pdc"), Ok(()));
        assert_eq!(low_station.allows("granted"), Ok(()));
        assert_eq!(low_station.allows("heavy"), above);
        assert_eq!(tree.section_tier("paired"), Some(CraftTierType::T2));
        assert_eq!(low_station.allows("paired"), above);
        assert_eq!(
            low_station.allows("unknown"),
            Err(SectionFitRefusalType::NotResearched)
        );

        // A T2 blueprint held without the T2 marker leaves the player at T1;
        // a public T2 station still fits it, and a public T1 one does not.
        player.done.remove(&ResearchNodeDesignId::from("t2"));
        assert_eq!(player.tier(&tree), CraftTierType::T1);
        let low_player = SectionFitting::at(&tree, &player, CraftTierType::T2, false);
        assert_eq!(low_player.tier, CraftTierType::T2);
        assert_eq!(low_player.allows("pdc"), Ok(()));
        assert_eq!(low_player.allows("heavy"), Ok(()));
        let owned_low = SectionFitting::at(&tree, &player, CraftTierType::T3, true);
        assert_eq!(owned_low.tier, CraftTierType::T1);
        assert_eq!(owned_low.allows("heavy"), above);
    }

    #[test]
    fn an_owned_refit_fits_up_to_the_player_tier_and_keeps_its_native_tier() {
        let tree = fitting_tree();
        let mut player = PlayerResearch::new(&tree, &[]);
        player.done.extend(ids(&["t2", "heavy"]));
        let advancement = StationAdvancement(CraftTierType::T1.floor());
        let station = CraftStationAt::new(
            &tree,
            &StationResearch(ids(&["root"])),
            advancement,
            true,
            Some(&player),
        );

        let owned = SectionFitting::at(&tree, &player, station.tier, true);

        assert_eq!(owned.tier, CraftTierType::T2);
        assert_eq!(owned.allows("heavy"), Ok(()));
        assert_eq!(station.tier, CraftTierType::T1);
    }
}
