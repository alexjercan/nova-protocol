//! The Research rows read off an owned station's books, live or frozen:
//! each node's state, units and queue place, the queue's time, the
//! station's bonuses and packs, and the station the tab opens on.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::GameSections;
use nova_ui::prelude::StateChipType;
use nova_world_base::prelude::StationLedger;

use crate::{icons::InterfaceIcons, stations::StationsReads};

/// What a node is at a station, as its chip and the detail head read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeStateType {
    /// The station holds it.
    Done,
    /// The queue head, and the hold covers a unit's packs.
    Running,
    /// The queue head, and the hold lacks a unit's packs: it waits.
    Blocked,
    /// Queued behind the head, at this place from 1.
    Queued(usize),
    /// Not queued, every node it needs done.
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

/// One node of the tree as the station holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeRow {
    pub(crate) id: ResearchNodeDesignId,
    pub(crate) name: String,
    pub(crate) tier: CraftTierType,
    pub(crate) state: NodeStateType,
    /// Units done: all of them on a Done node, the kept ones otherwise.
    pub(crate) units: u32,
    /// Units the node takes.
    pub(crate) total: u32,
    /// Seconds one unit takes.
    pub(crate) unit_secs: f32,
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

    /// Seconds to the node's end on the station's clock, with `head` the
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

/// One research pack in the station's hold against its whole queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackRow {
    pub(crate) item: ItemDesignId,
    pub(crate) name: String,
    /// The item's category, for its icon and tint.
    pub(crate) category: ItemCategoryType,
    /// In the station's hold.
    pub(crate) have: u32,
    /// What the units not done of every queued node still spend.
    pub(crate) queue: u32,
}

/// One owned station's research: its tree, queue, bonuses and packs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationResearchView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) tier: CraftTierType,
    /// Every node in tree order.
    pub(crate) nodes: Vec<NodeRow>,
    /// The queue, head first.
    pub(crate) queue: Vec<ResearchNodeDesignId>,
    /// Each stat's bonus, in [`ResearchStatType::ALL`] order.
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

/// The state of `id` at a station that holds `held`, with `ledger`'s queue
/// and the station's `hold`.
pub(crate) fn node_state(
    tree: &GameResearchTree,
    held: &StationResearch,
    ledger: &StationLedger,
    hold: &ShipInventory,
    id: &ResearchNodeDesignId,
) -> NodeStateType {
    if held.0.contains(id) {
        return NodeStateType::Done;
    }
    let Some(node) = tree.get(id) else {
        return NodeStateType::Locked;
    };
    match ledger.research_queue.iter().position(|each| each == id) {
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
        None if node.needs.iter().all(|need| held.0.contains(need)) => NodeStateType::Ready,
        None => NodeStateType::Locked,
    }
}

/// The research of a station `id` named `name` that holds `held`, with
/// `ledger`'s queue and units and its `hold`.
pub(crate) fn station_research(
    (tree, items): (&GameResearchTree, &GameItems),
    (id, name): (&GeneratedBodyId, String),
    (held, ledger, hold): (&StationResearch, &StationLedger, &ShipInventory),
) -> StationResearchView {
    let nodes: Vec<NodeRow> = tree
        .iter()
        .map(|node| NodeRow {
            id: node.id.clone(),
            name: node.name.clone(),
            tier: node.tier,
            state: node_state(tree, held, ledger, hold, &node.id),
            units: ledger.research_units_of(tree, held, &node.id),
            total: node.units,
            unit_secs: node.unit_secs,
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
    for id in &ledger.research_queue {
        let (Some(node), Some(row)) = (tree.get(id), nodes.iter().find(|row| row.id == *id)) else {
            continue;
        };
        let left = row.total.saturating_sub(row.units);
        for (item, count) in &node.packs {
            if let Some(pack) = packs.iter_mut().find(|pack| pack.item == *item) {
                pack.queue += count * left;
            }
        }
    }
    StationResearchView {
        id: id.clone(),
        name,
        tier: tree.tier(&held.0),
        nodes,
        queue: ledger.research_queue.clone(),
        bonuses: ResearchStatType::ALL
            .into_iter()
            .map(|stat| (stat, tree.bonus(&held.0, stat)))
            .collect(),
        packs,
    }
}

/// The station the tab opens on: the station the player flies (`helm`),
/// else the docked owned station, else the `last` one viewed, else the
/// first `owned` one. Each must still be owned.
pub(crate) fn default_station(
    helm: Option<&GeneratedBodyId>,
    docked: Option<&GeneratedBodyId>,
    last: Option<&GeneratedBodyId>,
    owned: &[GeneratedBodyId],
) -> Option<GeneratedBodyId> {
    [helm, docked, last]
        .into_iter()
        .flatten()
        .find(|id| owned.contains(id))
        .or_else(|| owned.first())
        .cloned()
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
        ResearchStatType::RefitCost => "Refit credits",
        ResearchStatType::StorageCap => "Storage cap",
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

/// What the Research tab reads beyond the Stations reads: the owned
/// station the player flies.
#[derive(SystemParam)]
pub(crate) struct ResearchReads<'w, 's> {
    pub(crate) stations: StationsReads<'w, 's>,
    sections: Option<Res<'w, GameSections>>,
    icons: Res<'w, InterfaceIcons>,
    helm: Query<
        'w,
        's,
        &'static GeneratedBodyId,
        (
            With<PlayerSpaceshipMarker>,
            With<StationMarker>,
            With<OwnedStationMarker>,
        ),
    >,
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

    /// The owned station the player flies.
    pub(crate) fn helm(&self) -> Option<GeneratedBodyId> {
        self.helm.single().ok().cloned()
    }

    /// The docked owned station.
    pub(crate) fn docked(&self) -> Option<GeneratedBodyId> {
        self.stations.docked().and_then(|(_, owned)| owned)
    }

    /// The research of owned station `id`, live or frozen. `None` before
    /// the tree and the items load, or for a station with no books.
    pub(crate) fn station(&self, id: &GeneratedBodyId) -> Option<StationResearchView> {
        let tree = self.stations.research.as_deref()?;
        let items = self.stations.items.as_deref()?;
        let ledger = self.stations.ledgers.as_deref()?.get(id)?;
        let station = self.stations.owned_station(id)?;
        Some(station_research(
            (tree, items),
            (id, station.name),
            (station.research, ledger, station.hold),
        ))
    }

    /// The running unit's share of station `id`'s queue head now, 0 to 1.
    pub(crate) fn head_progress(&self, id: &GeneratedBodyId) -> f32 {
        let (Some(tree), Some(ledgers)) = (
            self.stations.research.as_deref(),
            self.stations.ledgers.as_deref(),
        ) else {
            return 0.0;
        };
        let (Some(ledger), Some(station)) = (ledgers.get(id), self.stations.owned_station(id))
        else {
            return 0.0;
        };
        ledger.research_progress(station.hold, self.stations.now(), tree)
    }

    /// The queue `id`'s Move `to` on `node` leaves, or `None` with no
    /// place to go.
    pub(crate) fn moved(
        &self,
        id: &GeneratedBodyId,
        node: &ResearchNodeDesignId,
        to: ResearchMoveType,
    ) -> Option<Vec<ResearchNodeDesignId>> {
        let tree = self.stations.research.as_deref()?;
        let ledger = self.stations.ledgers.as_deref()?.get(id)?;
        research_queue_move(tree, &ledger.research_queue, node, to)
    }

    /// What Research on `node` adds to station `id`'s queue.
    pub(crate) fn adds(&self, id: &GeneratedBodyId, node: &ResearchNodeDesignId) -> usize {
        let (Some(tree), Some(ledger), Some(station)) = (
            self.stations.research.as_deref(),
            self.stations
                .ledgers
                .as_deref()
                .and_then(|ledgers| ledgers.get(id)),
            self.stations.owned_station(id),
        ) else {
            return 0;
        };
        if station.research.0.contains(node) || ledger.research_queue.contains(node) {
            return 0;
        }
        research_queue_adds(tree, &station.research.0, &ledger.research_queue, node).len()
    }

    /// The effects of `node`, each with its kind: what it gives the station.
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
        node.effects
            .iter()
            .map(|effect| match effect {
                ResearchEffectType::UnlockTier(tier) => {
                    (format!("Craft tier {}", tier.tag()), "Tier")
                }
                ResearchEffectType::UnlockRecipe(recipe) => {
                    let name = recipes
                        .and_then(|recipes| recipes.get(recipe))
                        .and_then(|recipe| items.get(recipe.output_item()))
                        .map_or_else(|| recipe.to_string(), |design| design.name.clone());
                    (name, "Recipe")
                }
                ResearchEffectType::UnlockSection(section) => {
                    let name = sections
                        .and_then(|sections| sections.get_section(section))
                        .map_or_else(|| section.clone(), |config| config.base.name.clone());
                    (name, "Section")
                }
                ResearchEffectType::Bonus { stat, percent } => (
                    format!("{} {}", stat_word(*stat), percent_text(*percent)),
                    "Bonus",
                ),
            })
            .collect()
    }

    /// The pack card's needs of `row` at station `id`: each pack one unit
    /// spends, times the units not done, against the hold.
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
                    need: count * left,
                    have: station.hold.count(item),
                }
            })
            .collect()
    }
}

/// One pack of a node's card: what the units not done spend, against the
/// station's hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackNeed {
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
    pub(crate) need: u32,
    pub(crate) have: u32,
}
