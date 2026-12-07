//! The Research rows read off the player's research and its site's books,
//! live or frozen: each node's state, level, units and queue place, the
//! queue's time, the bonuses at the site and the packs in its hold.

use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::GameSections;
use nova_ui::prelude::StateChipType;
use nova_world_base::prelude::research_progress;

use crate::{icons::InterfaceIcons, stations::StationsReads};

/// What a node is to the player, as its chip and the detail head read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeStateType {
    /// The player holds it and cannot research it again.
    Done,
    /// The queue head, and the site's hold covers a unit's packs.
    Running,
    /// The queue head, and the site's hold lacks a unit's packs: it waits.
    Blocked,
    /// Queued behind the head, at this place from 1.
    Queued(usize),
    /// Not queued, and either not held with every node it needs held, or
    /// done and repeating with a next level.
    Ready,
    /// Not queued, a node it needs not done.
    Locked,
}

impl NodeStateType {
    /// The word the chip reads.
    pub(crate) fn word(self) -> String {
        match self {
            Self::Done => "Done".to_string(),
            Self::Running => "Running".to_string(),
            Self::Blocked => "Blocked".to_string(),
            Self::Queued(place) => format!("Queued {place}"),
            Self::Ready => "Ready".to_string(),
            Self::Locked => "Locked".to_string(),
        }
    }

    /// The chip's state.
    pub(crate) fn chip(self) -> StateChipType {
        match self {
            Self::Done => StateChipType::Nav,
            Self::Running => StateChipType::Working,
            Self::Blocked => StateChipType::Fault,
            Self::Queued(_) => StateChipType::Waiting,
            Self::Ready | Self::Locked => StateChipType::Off,
        }
    }

    /// The node's place in the queue, from 1, while it is queued.
    pub(crate) fn place(self) -> Option<usize> {
        match self {
            Self::Running | Self::Blocked => Some(1),
            Self::Queued(place) => Some(place),
            Self::Done | Self::Ready | Self::Locked => None,
        }
    }

    /// Whether the detail offers the Research verb in this state, and a
    /// double click on the node starts it: not Done, and not queued.
    pub(crate) fn startable(self) -> bool {
        self != Self::Done && self.place().is_none()
    }
}

/// One node of the tree as the player holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeRow {
    pub(crate) id: ResearchNodeDesignId,
    pub(crate) name: String,
    pub(crate) tier: CraftTierType,
    pub(crate) state: NodeStateType,
    /// The levels the player holds.
    pub(crate) level: u32,
    /// Units done: all of them on a grant or a done node that does not
    /// repeat, the ones kept toward the next level otherwise.
    pub(crate) units: u32,
    /// Units its next level takes while it may be researched, else the
    /// node's units.
    pub(crate) total: u32,
    /// Seconds one unit takes under the player's research; on a queued
    /// node, under the research the queue ahead of it leaves done.
    pub(crate) unit_secs: f32,
    /// Whether the node repeats.
    pub(crate) repeats: bool,
}

impl NodeRow {
    /// The share of the node done, 0 to 1, with `head` the running unit's
    /// share while the node is the running head.
    pub(crate) fn fraction(&self, head: f32) -> f32 {
        if self.total == 0 {
            return 1.0;
        }
        let running = if self.state == NodeStateType::Running {
            head
        } else {
            0.0
        };
        ((self.units as f32 + running) / self.total as f32).min(1.0)
    }

    /// Seconds to the node's end on the site's clock, with `head` the
    /// running unit's share while the node is the running head.
    pub(crate) fn left_secs(&self, head: f32) -> f32 {
        let running = if self.state == NodeStateType::Running {
            head
        } else {
            0.0
        };
        ((self.total.saturating_sub(self.units)) as f32 - running).max(0.0) * self.unit_secs
    }
}

/// The tooltip of a research work time: it is no finish time.
pub(crate) const WORK_TIME_TIP: &str =
    "Work at one unit at a time, with the packs on hand. Time waiting for packs is not counted.";

/// One research pack in the site's hold against the whole queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackRow {
    pub(crate) item: ItemDesignId,
    pub(crate) name: String,
    /// The item's category, for its icon and tint.
    pub(crate) category: ItemCategoryType,
    /// In the site's hold.
    pub(crate) have: u32,
    /// What the units not done of every queued node still spend.
    pub(crate) queue: u32,
}

/// The player's research as its site runs it: the tree, the queue, the
/// bonuses at the site and the packs in its hold.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationResearchView {
    /// The site.
    pub(crate) id: GeneratedBodyId,
    /// The site's name.
    pub(crate) name: String,
    /// The site's own tier.
    pub(crate) tier: CraftTierType,
    /// Every node in tree order.
    pub(crate) nodes: Vec<NodeRow>,
    /// The queue, head first.
    pub(crate) queue: Vec<ResearchNodeDesignId>,
    /// Each stat's effective change in percent, in
    /// [`ResearchStatType::ALL`] order: at the site, except
    /// [`ResearchStatType::ResearchTime`] and the rail stats, which are the
    /// player's alone.
    pub(crate) bonuses: Vec<(ResearchStatType, i32)>,
    /// Each pack a node of the tree spends, in the order the tree first
    /// spends it.
    pub(crate) packs: Vec<PackRow>,
}

impl StationResearchView {
    /// The row of `id`.
    pub(crate) fn node(&self, id: &ResearchNodeDesignId) -> Option<&NodeRow> {
        self.nodes.iter().find(|row| row.id == *id)
    }

    /// The queued rows, head first.
    pub(crate) fn queued(&self) -> impl Iterator<Item = &NodeRow> {
        self.queue.iter().filter_map(|id| self.node(id))
    }

    /// Seconds to the queue's end, one unit at a time, with `head` the
    /// running unit's share.
    pub(crate) fn queue_secs(&self, head: f32) -> f32 {
        self.queued().map(|row| row.left_secs(head)).sum()
    }
}

/// The state of `id` in the player's `research`, with the site's `hold`. A
/// queued node reads its queue state, done or not. A start role grant reads
/// as done.
pub(crate) fn node_state(
    tree: &GameResearchTree,
    research: &PlayerResearch,
    hold: &ShipInventory,
    id: &ResearchNodeDesignId,
) -> NodeStateType {
    let Some(node) = tree.get(id) else {
        return NodeStateType::Locked;
    };
    match research.queue.iter().position(|each| each == id) {
        Some(0)
            if node
                .packs
                .iter()
                .all(|(item, count)| hold.count(item) >= *count) =>
        {
            NodeStateType::Running
        }
        Some(0) => NodeStateType::Blocked,
        Some(at) => NodeStateType::Queued(at + 1),
        None if research.holds(id) => {
            if research.researchable(tree, id) {
                NodeStateType::Ready
            } else {
                NodeStateType::Done
            }
        }
        None if node.needs.iter().all(|need| research.holds(need)) => NodeStateType::Ready,
        None => NodeStateType::Locked,
    }
}

/// The player's `research` at its site `id` named `name`, which holds
/// `own` of its own and `hold`, its craft tier from `advancement`.
pub(crate) fn station_research(
    (tree, items): (&GameResearchTree, &GameItems),
    (id, name): (&GeneratedBodyId, String),
    (own, advancement, hold): (&StationResearch, StationAdvancement, &ShipInventory),
    research: &PlayerResearch,
) -> StationResearchView {
    // Each queued node's unit time is the one the queue ahead of it leaves:
    // a Research Speed level ahead shortens the units behind it, as the
    // research clock runs them.
    let mut ahead = research.clone();
    let mut queued_secs: BTreeMap<&ResearchNodeDesignId, f64> = BTreeMap::new();
    for id in &research.queue {
        let Some(node) = tree.get(id) else {
            continue;
        };
        queued_secs.insert(id, ahead.unit_secs(tree, node));
        if !ahead.done.insert(id.clone()) {
            let levels = ahead.levels.entry(id.clone()).or_insert(0);
            *levels = levels.saturating_add(1);
        }
    }
    let nodes: Vec<NodeRow> = tree
        .iter()
        .map(|node| NodeRow {
            id: node.id.clone(),
            name: node.name.clone(),
            tier: node.tier,
            state: node_state(tree, research, hold, &node.id),
            level: research.level(&node.id),
            units: research.units_of(tree, &node.id),
            total: if research.researchable(tree, &node.id) {
                research.next_units(tree, &node.id).unwrap_or(node.units)
            } else {
                node.units
            },
            unit_secs: queued_secs
                .get(&node.id)
                .copied()
                .unwrap_or_else(|| research.unit_secs(tree, node)) as f32,
            repeats: node.repeats,
        })
        .collect();
    let mut packs: Vec<PackRow> = Vec::new();
    for node in tree.iter() {
        for item in node.packs.keys() {
            if !packs.iter().any(|row| row.item == *item) {
                let design = items.get(item);
                packs.push(PackRow {
                    item: item.clone(),
                    name: design.map_or_else(|| item.to_string(), |design| design.name.clone()),
                    category: design.map_or(ItemCategoryType::Research, |design| design.category),
                    have: hold.count(item),
                    queue: 0,
                });
            }
        }
    }
    for id in &research.queue {
        let (Some(node), Some(row)) = (tree.get(id), nodes.iter().find(|row| row.id == *id)) else {
            continue;
        };
        let left = row.total.saturating_sub(row.units);
        for (item, count) in &node.packs {
            if let Some(pack) = packs.iter_mut().find(|pack| pack.item == *item) {
                pack.queue = pack.queue.saturating_add(count.saturating_mul(left));
            }
        }
    }
    let at_site = research.at_station(own);
    StationResearchView {
        id: id.clone(),
        name,
        tier: CraftTierType::at_advancement(advancement.0),
        nodes,
        queue: research.queue.clone(),
        bonuses: ResearchStatType::ALL
            .into_iter()
            .map(|stat| {
                let percent = match stat {
                    ResearchStatType::CraftTime | ResearchStatType::AmmoTime => {
                        let scale = tree.scale(&at_site, &research.levels, stat);
                        ((scale - 1.0) * 100.0).round() as i32
                    }
                    ResearchStatType::ResearchTime
                    | ResearchStatType::RailRecoil
                    | ResearchStatType::RailReload => {
                        let scale = tree.scale(&research.held(), &research.levels, stat);
                        ((scale - 1.0) * 100.0).round() as i32
                    }
                    ResearchStatType::StorageCap => tree.bonus(&at_site, &research.levels, stat),
                };
                (stat, percent)
            })
            .collect(),
        packs,
    }
}

/// The station select's order: the docked owned station first, then the
/// others in Stations list order.
pub(crate) fn select_order(
    docked: Option<&GeneratedBodyId>,
    owned: &[GeneratedBodyId],
) -> Vec<GeneratedBodyId> {
    let mut order: Vec<GeneratedBodyId> = docked
        .filter(|id| owned.contains(id))
        .into_iter()
        .cloned()
        .collect();
    order.extend(owned.iter().filter(|id| Some(*id) != docked).cloned());
    order
}

/// Play seconds as `22:48`, or `1:02:05` past an hour.
pub(crate) fn clock_text(secs: f32) -> String {
    let secs = secs.ceil().max(0.0) as u32;
    if secs >= 3_600 {
        return format!("{}:{:02}:{:02}", secs / 3_600, secs / 60 % 60, secs % 60);
    }
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The word of a bonus stat on the station panel.
pub(crate) fn stat_word(stat: ResearchStatType) -> &'static str {
    match stat {
        ResearchStatType::CraftTime => "Recipe time",
        ResearchStatType::AmmoTime => "Ammo recipe time",
        ResearchStatType::ResearchTime => "Research time",
        ResearchStatType::StorageCap => "Storage cap",
        ResearchStatType::RailRecoil => "Rail recoil",
        ResearchStatType::RailReload => "Rail reload",
    }
}

/// A bonus as the panel writes it: `-10 %`, `+25 %`, `0 %`.
pub(crate) fn percent_text(percent: i32) -> String {
    if percent > 0 {
        format!("+{percent} %")
    } else {
        format!("{percent} %")
    }
}

/// What the Research tab reads beyond the Stations reads: the sections and
/// the icons.
#[derive(SystemParam)]
pub(crate) struct ResearchReads<'w, 's> {
    pub(crate) stations: StationsReads<'w, 's>,
    sections: Option<Res<'w, GameSections>>,
    icons: Res<'w, InterfaceIcons>,
}

impl ResearchReads<'_, '_> {
    /// Every owned station with books, in Stations list order.
    pub(crate) fn owned(&self) -> Vec<GeneratedBodyId> {
        self.stations.ships.ledger_ids()
    }

    /// The merged tree; a rig that merged no content has none.
    pub(crate) fn tree(&self) -> Option<&GameResearchTree> {
        self.stations.research.as_deref()
    }

    /// The interface's icons.
    pub(crate) fn icons(&self) -> &InterfaceIcons {
        &self.icons
    }

    /// The docked owned station.
    pub(crate) fn docked(&self) -> Option<GeneratedBodyId> {
        self.stations.docked().and_then(|(_, owned)| owned)
    }

    /// The player's research; `None` in a rig with no station ledger.
    pub(crate) fn research(&self) -> Option<&PlayerResearch> {
        self.stations.player_research.as_deref()
    }

    /// The player's research at its site, live or frozen. `None` before
    /// the tree and the items load, and while no owned station is the site.
    pub(crate) fn view(&self) -> Option<StationResearchView> {
        let research = self.research()?;
        let id = research.site.as_ref()?;
        self.site_view(id)
    }

    /// The player's research as owned station `id` would run it, live or
    /// frozen: its tier and its hold. `None` before the tree and the items
    /// load, or for a station with no books.
    pub(crate) fn site_view(&self, id: &GeneratedBodyId) -> Option<StationResearchView> {
        let tree = self.stations.research.as_deref()?;
        let items = self.stations.items.as_deref()?;
        let research = self.research()?;
        self.stations.ledgers.as_deref()?.get(id)?;
        let station = self.stations.owned_station(id)?;
        Some(station_research(
            (tree, items),
            (id, station.name),
            (station.research, station.advancement, station.hold),
            research,
        ))
    }

    /// The running unit's share of the queue head now, 0 to 1.
    pub(crate) fn head_progress(&self) -> f32 {
        let (Some(tree), Some(ledgers), Some(research)) = (
            self.stations.research.as_deref(),
            self.stations.ledgers.as_deref(),
            self.research(),
        ) else {
            return 0.0;
        };
        let Some(site) = research.site.as_ref() else {
            return 0.0;
        };
        let (Some(ledger), Some(station)) = (ledgers.get(site), self.stations.owned_station(site))
        else {
            return 0.0;
        };
        research_progress(research, (ledger, station.hold), self.stations.now(), tree)
    }

    /// The queue a Move `to` on `node` leaves, or `None` with no place to
    /// go.
    pub(crate) fn moved(
        &self,
        node: &ResearchNodeDesignId,
        to: ResearchMoveType,
    ) -> Option<Vec<ResearchNodeDesignId>> {
        let tree = self.stations.research.as_deref()?;
        let research = self.research()?;
        research_queue_move(tree, &research.held(), &research.queue, node, to)
    }

    /// What Research on `node` adds to the queue.
    pub(crate) fn adds(&self, node: &ResearchNodeDesignId) -> usize {
        let (Some(tree), Some(research)) = (self.stations.research.as_deref(), self.research())
        else {
            return 0;
        };
        if research.queue.contains(node) || !research.researchable(tree, node) {
            return 0;
        }
        research_queue_adds(tree, &research.held(), &research.queue, node).len()
    }

    /// The effects of `node`, each with its kind: what it gives an owned
    /// station.
    pub(crate) fn effects(&self, node: &ResearchNodeDesignId) -> Vec<(String, &'static str)> {
        let (Some(tree), Some(items)) = (
            self.stations.research.as_deref(),
            self.stations.items.as_deref(),
        ) else {
            return Vec::new();
        };
        let Some(node) = tree.get(node) else {
            return Vec::new();
        };
        let recipes = self.stations.recipes.as_deref();
        let sections = self.sections.as_deref();
        let section_name = |section: &String| {
            sections
                .and_then(|sections| sections.get_section(section))
                .map_or_else(|| section.clone(), |config| config.base.name.clone())
        };
        node.effects
            .iter()
            .map(|effect| match effect {
                ResearchEffectType::ResearchTier(tier) => {
                    (format!("Research {}", tier.tag()), "Band")
                }
                ResearchEffectType::UnlockRecipe(recipe) => {
                    let name = recipes
                        .and_then(|recipes| recipes.get(recipe))
                        .and_then(|recipe| items.get(recipe.output_item()))
                        .map_or_else(|| recipe.to_string(), |design| design.name.clone());
                    (name, "Recipe")
                }
                ResearchEffectType::UnlockSection(section) => (section_name(section), "Section"),
                ResearchEffectType::UnlockSectionWith { section, with } => {
                    let with = tree
                        .get(with)
                        .map_or_else(|| with.to_string(), |node| node.name.clone());
                    (format!("{} with {with}", section_name(section)), "Section")
                }
                ResearchEffectType::Bonus { stat, percent } => (
                    format!("{} {}", stat_word(*stat), percent_text(*percent)),
                    "Bonus",
                ),
                ResearchEffectType::Approach { stat, percent } => (
                    format!(
                        "{} closes {percent}% of the gap to its floor per level",
                        stat_word(*stat)
                    ),
                    "Bonus",
                ),
                ResearchEffectType::SalvageRecovery { percent } => (
                    format!("Strip recovers {percent}% of the parts it would lose"),
                    "Salvage",
                ),
            })
            .collect()
    }

    /// The pack card's needs of `row` at site `id`: each pack one unit
    /// spends, times the units not done, against the site's hold.
    pub(crate) fn unit_packs(&self, id: &GeneratedBodyId, row: &NodeRow) -> Vec<PackNeed> {
        let (Some(tree), Some(items), Some(station)) = (
            self.stations.research.as_deref(),
            self.stations.items.as_deref(),
            self.stations.owned_station(id),
        ) else {
            return Vec::new();
        };
        let Some(node) = tree.get(&row.id) else {
            return Vec::new();
        };
        let left = row.total.saturating_sub(row.units);
        node.packs
            .iter()
            .map(|(item, count)| {
                let design = items.get(item);
                PackNeed {
                    name: design.map_or_else(|| item.to_string(), |design| design.name.clone()),
                    category: design.map_or(ItemCategoryType::Research, |design| design.category),
                    need: count.saturating_mul(left),
                    have: station.hold.count(item),
                }
            })
            .collect()
    }
}

/// One pack of a node's card: what the units not done spend, against the
/// site's hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackNeed {
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
    pub(crate) need: u32,
    pub(crate) have: u32,
}
