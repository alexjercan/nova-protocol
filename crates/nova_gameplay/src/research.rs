//! Station research: the research tree, the research packs it spends, and
//! the set of nodes a station holds.
//!
//! A [`ResearchNodeDesign`] is authored content keyed by its id. The merged
//! nodes, in merge order, are the [`GameResearchTree`]: one root, a spine
//! from T1 to T2 to T3, and branch nodes that open station recipes, sections
//! and bonuses. [`research_tree_faults`] is the tree rule the merge and
//! content lint share. Each station root holds the nodes it has researched as
//! [`StationResearch`]; a generated station starts with
//! [`GameResearchTree::generated`].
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
    crafting::prelude::{CraftSiteType, CraftTierType, GameRecipes, RecipeDesignId},
    hash::{Fnv32, SeedStream},
    inventory::prelude::{GameItems, ItemCategoryType, ItemDesignId},
};

/// Glob-import surface: `use nova_gameplay::research::prelude::*`.
pub mod prelude {
    pub use super::{
        research_pack_faults, research_queue_adds, research_queue_cancel, research_queue_fault,
        research_queue_move, research_tree_faults, GameResearchPacks, GameResearchTree,
        ResearchEffectType, ResearchFault, ResearchGenerationType, ResearchMoveType,
        ResearchNodeDesign, ResearchNodeDesignId, ResearchNodePlace, ResearchPackDesign,
        ResearchSectionFacts, ResearchStatType, StationResearch, KNOWN_CHANCE,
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

/// A station stat a research node raises or lowers at the station that
/// holds it. Each stat has one reader at one station.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResearchStatType {
    /// The time of a station recipe batch in this station's Production
    /// slots. Never research time.
    CraftTime,
    /// The time of a recipe batch whose output is Ammo, in this station's
    /// Production slots.
    AmmoTime,
    /// The credits a section costs at this station.
    RefitCost,
    /// The station's storage cap.
    StorageCap,
}

impl ResearchStatType {
    /// Every stat, in declaration order.
    pub const ALL: [Self; 4] = [
        Self::CraftTime,
        Self::AmmoTime,
        Self::RefitCost,
        Self::StorageCap,
    ];

    /// The furthest the whole tree may move the stat, in percent. Its sign
    /// is the only sign a node's bonus of the stat may have: times and
    /// costs fall, storage rises.
    pub const fn cap_percent(self) -> i32 {
        match self {
            Self::CraftTime => -50,
            Self::AmmoTime => -60,
            Self::RefitCost => -50,
            Self::StorageCap => 100,
        }
    }
}

/// What a research node gives the station that holds it.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ResearchEffectType {
    /// The station reaches a craft tier. The root opens T1; T2 and T3 are
    /// each opened by one node.
    UnlockTier(CraftTierType),
    /// The station crafts a station recipe. A ship recipe runs on any ship,
    /// so no node opens one.
    UnlockRecipe(RecipeDesignId),
    /// The station builds a section: its catalogue lists the prototype id.
    UnlockSection(String),
    /// A station stat moves by `percent`.
    Bonus {
        /// The stat.
        stat: ResearchStatType,
        /// The change in percent, with the sign of the stat's cap.
        percent: i32,
    },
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
    /// The name the Research tab shows.
    pub name: String,
    /// One line on what it gives.
    pub about: String,
    /// The band the Research tab shows it in: the highest tier its closure
    /// opens.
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
    /// How a generated station comes to hold it.
    pub generation: ResearchGenerationType,
}

impl ResearchNodeDesign {
    /// The sections it opens, in authored order.
    pub fn sections(&self) -> impl Iterator<Item = &str> {
        self.effects.iter().filter_map(|effect| match effect {
            ResearchEffectType::UnlockSection(section) => Some(section.as_str()),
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

    /// The tiers it opens.
    pub fn tiers(&self) -> impl Iterator<Item = CraftTierType> + '_ {
        self.effects.iter().filter_map(|effect| match effect {
            ResearchEffectType::UnlockTier(tier) => Some(*tier),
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
    /// 0 for the root and a tier node; else one more than the deepest need
    /// in the same band, 1 when no need is in the band.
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

    /// The sections `set` opens, in tree order.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold: lint and Load refuse it first.
    pub fn sections(&self, set: &BTreeSet<ResearchNodeDesignId>) -> Vec<String> {
        self.held(set)
            .flat_map(|node| node.sections().map(ToString::to_string))
            .collect()
    }

    /// The station recipes `set` opens.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold: lint and Load refuse it first.
    pub fn recipes(&self, set: &BTreeSet<ResearchNodeDesignId>) -> BTreeSet<RecipeDesignId> {
        self.held(set)
            .flat_map(|node| node.recipes().cloned())
            .collect()
    }

    /// The highest craft tier `set` opens; T1 for a set that opens none.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold: lint and Load refuse it first.
    pub fn tier(&self, set: &BTreeSet<ResearchNodeDesignId>) -> CraftTierType {
        self.held(set)
            .flat_map(ResearchNodeDesign::tiers)
            .max()
            .unwrap_or(CraftTierType::T1)
    }

    /// The sum of the `stat` bonuses of `set`, in percent: 0 for a set
    /// with none.
    ///
    /// # Panics
    ///
    /// On a node the tree does not hold: lint and Load refuse it first.
    pub fn bonus(&self, set: &BTreeSet<ResearchNodeDesignId>, stat: ResearchStatType) -> i32 {
        self.held(set)
            .flat_map(|node| &node.effects)
            .filter_map(|effect| match effect {
                ResearchEffectType::Bonus {
                    stat: each,
                    percent,
                } if *each == stat => Some(*percent),
                _ => None,
            })
            .sum()
    }

    /// The node that opens `section`, if one does.
    pub fn section_node(&self, section: &str) -> Option<&ResearchNodeDesign> {
        self.nodes
            .iter()
            .find(|node| node.sections().any(|opened| opened == section))
    }

    /// The node that opens `recipe`, if one does.
    pub fn recipe_node(&self, recipe: &RecipeDesignId) -> Option<&ResearchNodeDesign> {
        self.nodes
            .iter()
            .find(|node| node.recipes().any(|opened| opened == recipe))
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
        if node.needs.is_empty() || node.tiers().next().is_some() || stack.contains(&node.id) {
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
        let depth = deepest.map_or(1, |deepest| deepest + 1);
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

/// The research nodes a station root holds. Inserted by the spawn from its
/// design and by the thaw from its frozen record. A buy keeps it; only
/// research adds to it. The station's catalogue
/// ([`StationBuilds`](crate::markers::StationBuilds)) is the sections it
/// opens.
#[derive(Component, Clone, Debug, PartialEq, Eq, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct StationResearch(pub BTreeSet<ResearchNodeDesignId>);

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
/// `node`. Empty when `node` is done or queued. Every queued node's
/// prerequisites stay done or ahead of it.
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
        .filter(|id| !done.contains(id) && !queue.contains(id))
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

/// The nodes Cancel on `node` takes out of `queue`: `node` and every queued
/// node that needs it, directly or through others, in queue order. Empty
/// when `node` is not queued.
pub fn research_queue_cancel(
    tree: &GameResearchTree,
    queue: &[ResearchNodeDesignId],
    node: &ResearchNodeDesignId,
) -> Vec<ResearchNodeDesignId> {
    if !queue.contains(node) {
        return Vec::new();
    }
    queue
        .iter()
        .filter(|each| *each == node || tree.closure(each).contains(node))
        .cloned()
        .collect()
}

/// `queue` with `node` moved `to`, or `None` when the move has no place to
/// go: `node` is not queued, or the order would not change. A move changes
/// only the order and keeps every queued node's prerequisites ahead of it.
pub fn research_queue_move(
    tree: &GameResearchTree,
    queue: &[ResearchNodeDesignId],
    node: &ResearchNodeDesignId,
    to: ResearchMoveType,
) -> Option<Vec<ResearchNodeDesignId>> {
    let at = queue.iter().position(|each| each == node)?;
    let needs = tree.closure(node);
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
                    .position(|each| !tree.closure(each).contains(node))?;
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
/// a node the tree does not hold, a done node, a node listed twice, or a
/// node ahead of a prerequisite that is neither done nor ahead of it.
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
        if done.contains(id) {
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
///   `Always(threshold: 0.0)`, costs anything or does not open T1;
/// - a non-root node with no units, no unit time or no packs, a pack the
///   merge has no research pack for, a pack count of 0, a pack above the
///   node's tier;
/// - a threshold out of `[0, 1]`, below a need's, below an opened section's
///   advancement or an opened recipe's tier floor;
/// - a tier opened by no node or twice, T1 opened off the root, a tier that
///   is not the highest its closure opens, a spine node (the root, a tier
///   node and all a tier node needs) that is not Always;
/// - an unknown or ship recipe opened, a station recipe or a section opened
///   by no node or by two, an unknown section opened;
/// - a recipe whose tier node or whose station-made inputs' nodes are not in
///   the closure of its node, a section whose station-made parts' nodes are
///   not in the closure of its node;
/// - a bonus of 0, of the wrong sign or past its cap, and a stat whose sum
///   over the tree is past its cap.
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
                    format!("the research root '{id}' does not open T1"),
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
                        "research node '{}' opens T1; only the root opens T1",
                        node.id
                    ),
                    &[&node.id],
                );
            }
        }
    }
    for tier in [CraftTierType::T2, CraftTierType::T3] {
        match tier_nodes.get(&tier).map(Vec::as_slice) {
            None | Some([]) => push(&mut faults, format!("no research node opens {tier}"), &[]),
            Some([_]) => {}
            Some(many) => push(
                &mut faults,
                format!(
                    "{} research nodes open {tier}; exactly one does",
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
        if node.tier != highest {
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
                    "research node '{}' is {} and its closure opens {highest}; a node is the \
                     highest tier its closure opens",
                    node.id, node.tier
                ),
                &set_by,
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
                     or a tier node is, or needs, is Always"
                ),
                &[id],
            );
        }
    }

    // Recipes.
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
                Some(recipe) if recipe.site == CraftSiteType::Ship => push(
                    &mut faults,
                    format!(
                        "research node '{}' opens the ship recipe '{opened}'; a ship recipe \
                         runs on any ship, so no node opens one",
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
    for recipe in recipes.iter() {
        if recipe.site == CraftSiteType::Ship {
            continue;
        }
        match recipe_openers.get(&recipe.id).map(Vec::as_slice) {
            None | Some([]) => faults.push(ResearchFault {
                message: format!(
                    "the station recipe '{}' is opened by no research node",
                    recipe.id
                ),
                nodes: Vec::new(),
                section: None,
                recipe: Some(recipe.id.clone()),
            }),
            Some([_]) => {}
            Some(many) => faults.push(ResearchFault::nodes(
                format!(
                    "the station recipe '{}' is opened by {} research nodes; exactly one opens \
                     it",
                    recipe.id,
                    many.len()
                ),
                &many[1..],
            )),
        }
    }
    // The station recipes an item takes to make, through every recipe that
    // makes it or one of its inputs.
    let makers: BTreeMap<&ItemDesignId, &crate::crafting::prelude::RecipeDesign> = recipes
        .iter()
        .map(|recipe| (recipe.output_item(), recipe))
        .collect();
    let station_recipes_for = |item: &ItemDesignId| -> BTreeSet<&RecipeDesignId> {
        let mut found = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut pending = vec![item];
        while let Some(next) = pending.pop() {
            if !seen.insert(next) {
                continue;
            }
            let Some(recipe) = makers.get(next) else {
                continue;
            };
            if recipe.site != CraftSiteType::Ship {
                found.insert(&recipe.id);
            }
            pending.extend(recipe.inputs.iter().map(|(input, _)| input));
        }
        found
    };
    let opener = |recipe: &RecipeDesignId| {
        recipe_openers
            .get(recipe)
            .and_then(|openers| openers.first())
            .copied()
    };
    let tier_node = |tier: CraftTierType| {
        tier_nodes
            .get(&tier)
            .and_then(|nodes| nodes.first())
            .copied()
    };
    for node in tree.iter() {
        let closure = tree.closure(&node.id);
        for opened in node.recipes() {
            let Some(recipe) = recipes.get(opened) else {
                continue;
            };
            if recipe.site == CraftSiteType::Ship {
                continue;
            }
            if let Some(tier_id) = tier_node(recipe.tier) {
                if !closure.contains(tier_id) {
                    push(
                        &mut faults,
                        format!(
                            "research node '{}' opens the {} recipe '{opened}' without '{tier_id}', \
                             which opens {}, in its closure",
                            node.id, recipe.tier, recipe.tier
                        ),
                        &[&node.id, tier_id],
                    );
                }
            }
            for (input, _) in &recipe.inputs {
                for needed in station_recipes_for(input) {
                    let Some(needed_node) = opener(needed) else {
                        continue;
                    };
                    if !closure.contains(needed_node) {
                        push(
                            &mut faults,
                            format!(
                                "research node '{}' opens the recipe '{opened}', which takes \
                                 '{input}', without '{needed_node}', which opens '{needed}', in \
                                 its closure",
                                node.id
                            ),
                            &[&node.id, needed_node],
                        );
                    }
                }
            }
        }
    }

    // Sections.
    let mut section_openers: BTreeMap<&str, Vec<&ResearchNodeDesignId>> = BTreeMap::new();
    for node in tree.iter() {
        let closure = tree.closure(&node.id);
        for opened in node.sections() {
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
            if node.generation.threshold() < section.advancement {
                faults.push(ResearchFault {
                    message: format!(
                        "research node '{}' has a threshold of {} and opens the section \
                         '{opened}', which opens at advancement {}",
                        node.id,
                        node.generation.threshold(),
                        section.advancement
                    ),
                    nodes: vec![node.id.clone()],
                    section: Some(opened.to_string()),
                    recipe: None,
                });
            }
            for part in &section.parts {
                for needed in station_recipes_for(part) {
                    let Some(needed_node) = opener(needed) else {
                        continue;
                    };
                    if !closure.contains(needed_node) {
                        faults.push(ResearchFault {
                            message: format!(
                                "research node '{}' opens the section '{opened}', which takes \
                                 '{part}', without '{needed_node}', which opens '{needed}', in \
                                 its closure",
                                node.id
                            ),
                            nodes: vec![node.id.clone(), needed_node.clone()],
                            section: Some(opened.to_string()),
                            recipe: None,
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

    // Bonuses.
    let mut sums: BTreeMap<ResearchStatType, (i32, Vec<&ResearchNodeDesignId>)> = BTreeMap::new();
    for node in tree.iter() {
        for effect in &node.effects {
            let ResearchEffectType::Bonus { stat, percent } = effect else {
                continue;
            };
            let cap = stat.cap_percent();
            if *percent == 0 || percent.signum() != cap.signum() || percent.abs() > cap.abs() {
                faults.push(ResearchFault::nodes(
                    format!(
                        "research node '{}' moves {stat:?} by {percent}%; a bonus is not 0, has \
                         the sign of its cap and reaches at most {cap}%",
                        node.id
                    ),
                    &[&node.id],
                ));
            }
            let sum = sums.entry(*stat).or_default();
            sum.0 = sum.0.saturating_add(*percent);
            sum.1.push(&node.id);
        }
    }
    for (stat, (sum, nodes)) in sums {
        if sum.abs() > stat.cap_percent().abs() {
            faults.push(ResearchFault::nodes(
                format!(
                    "the research tree moves {stat:?} by {sum}% in all, past its cap of {}%",
                    stat.cap_percent()
                ),
                &nodes,
            ));
        }
    }
    faults
}

/// Push a fault of `message` set by `nodes`.
fn push(faults: &mut Vec<ResearchFault>, message: String, nodes: &[&ResearchNodeDesignId]) {
    faults.push(ResearchFault::nodes(message, nodes));
}
