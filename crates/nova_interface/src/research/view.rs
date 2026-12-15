//! The Research rows read off the player's research and the hold of the
//! hull the player controls, the one the queue pays its packs from: each
//! node's state, level, units and queue place, the queue's time, the
//! player's bonuses and the packs in that hold.

use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::prelude::GameSections;
use nova_ui::{
    prelude::{StateChipType, TimeBar, TooltipCard, TooltipSheet},
    theme::UiColorType,
};

use crate::{
    craft::authored_recipe,
    hull::section_card,
    icons::InterfaceIcons,
    inventory::{catalog_item_card, item_card},
    price::ItemPriceType,
    stations::StationsReads,
};

/// What a node is to the player, as its chip and the detail head read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeStateType {
    /// The player holds it and cannot research it again.
    Done,
    /// The queue head, and the controlled hull's hold covers a unit's
    /// packs.
    Running,
    /// The queue head, with no controlled hull or one whose hold lacks a
    /// unit's packs: it pauses.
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
    /// Original work time before research effects.
    pub(crate) base_unit_secs: f32,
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

    /// Seconds to the node's end on the play clock, with `head` the
    /// running unit's share while the node is the running head.
    pub(crate) fn left_secs(&self, head: f32) -> f32 {
        self.left_units(head) * self.unit_secs
    }

    fn left_units(&self, head: f32) -> f32 {
        let running = if self.state == NodeStateType::Running {
            head
        } else {
            0.0
        };
        ((self.total.saturating_sub(self.units)) as f32 - running).max(0.0)
    }

    /// Explain the projected work time and the duration scale of one unit.
    pub(crate) fn work_time_tip(&self) -> String {
        let units = self.total.saturating_sub(self.units);
        let scale = self.unit_secs / self.base_unit_secs;
        format!("Base: {} s per unit\nResearch duration: {scale:.2}x ({:+.1}%)\nEffective: {:.2} s per unit\n{units} remaining units: {:.2} s before current progress\n{WORK_TIME_TIP}",
            self.base_unit_secs, (scale - 1.0) * 100.0, self.unit_secs, units as f32 * self.unit_secs)
    }

    /// The node's progress and its time left while it runs.
    pub(crate) fn time_bar(&self, head: f32) -> TimeBar {
        TimeBar {
            progress: self.fraction(head),
            left_secs: (self.state == NodeStateType::Running).then(|| self.left_secs(head)),
        }
    }

    /// Whether the node's chip draws its units bar: not Done, with units
    /// done or running.
    pub(crate) fn chip_bar(&self) -> bool {
        self.state != NodeStateType::Done
            && (self.units > 0 || self.state == NodeStateType::Running)
    }

    /// The node's work time as its first pack row prints it: `1:18`.
    pub(crate) fn left_text(&self, head: f32) -> String {
        clock_text(self.left_secs(head))
    }
}

/// The tooltip of a research work time: it is no finish time.
pub(crate) const WORK_TIME_TIP: &str =
    "Work at one unit at a time, with the packs on hand. Time waiting for packs is not counted.";

/// One research pack in the controlled hull's hold against the whole queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PackRow {
    pub(crate) item: ItemDesignId,
    /// In the controlled hull's hold; 0 with no controlled hull.
    pub(crate) have: u32,
    /// What the units not done of every queued node still spend.
    pub(crate) queue: u32,
}

/// The player's research: the tree, the queue, the player's bonuses and
/// the packs in the controlled hull's hold.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlayerResearchView {
    /// A hull is controlled: the queue has a hold to pay from.
    pub(crate) controlled: bool,
    /// Every node in tree order.
    pub(crate) nodes: Vec<NodeRow>,
    /// The queue, head first.
    pub(crate) queue: Vec<ResearchNodeDesignId>,
    /// Each stat's effective change in percent from the player's held
    /// nodes, in [`ResearchStatType::ALL`] order. An owned station adds its
    /// own nodes to the station stats.
    pub(crate) bonuses: Vec<(ResearchStatType, i32)>,
    /// Each pack a node of the tree spends, in the order the tree first
    /// spends it.
    pub(crate) packs: Vec<PackRow>,
}

impl PlayerResearchView {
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

    /// The Queue overlay's Work time: [`Self::queue_secs`] as a clock.
    pub(crate) fn queue_time(&self, head: f32) -> String {
        clock_text(self.queue_secs(head))
    }

    /// Whether the Queue overlay stands over the tree: the queue holds a
    /// node.
    pub(crate) fn queue_shown(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Explain the queue estimate without treating different node modifiers as one effect.
    pub(crate) fn queue_time_tip(&self, head: f32) -> String {
        let base: f32 = self
            .queued()
            .map(|row| row.left_units(head) * row.base_unit_secs)
            .sum();
        let effective = self.queue_secs(head);
        format!("Base remaining: {}\nEffective remaining: {}\nEach node uses the Research duration modifier when it reaches the front.\n{WORK_TIME_TIP}", clock_text(base), clock_text(effective))
    }
}

/// The state of `id` in the player's `research`, with the controlled
/// hull's `hold`: the head runs exactly when [`PlayerResearch::settle`]
/// banks time ([`research_unit_fits`]). A queued node reads its queue
/// state, done or not. A start role grant reads as done.
pub(crate) fn node_state(
    tree: &GameResearchTree,
    research: &PlayerResearch,
    hold: Option<&ShipInventory>,
    id: &ResearchNodeDesignId,
) -> NodeStateType {
    let Some(node) = tree.get(id) else {
        return NodeStateType::Locked;
    };
    match research.queue.iter().position(|each| each == id) {
        Some(0) if research_unit_fits(&node.packs, hold) => NodeStateType::Running,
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

/// The player's `research`, its packs paid from `hold`, the controlled
/// hull's.
pub(crate) fn player_research(
    tree: &GameResearchTree,
    hold: Option<&ShipInventory>,
    research: &PlayerResearch,
) -> PlayerResearchView {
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
            name: node.display_name().to_owned(),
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
            base_unit_secs: node.unit_secs,
            repeats: node.repeats,
        })
        .collect();
    let mut packs: Vec<PackRow> = Vec::new();
    for node in tree.iter() {
        for item in node.packs.keys() {
            if !packs.iter().any(|row| row.item == *item) {
                packs.push(PackRow {
                    item: item.clone(),
                    have: hold.map_or(0, |hold| hold.count(item)),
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
    let held = research.held();
    PlayerResearchView {
        controlled: hold.is_some(),
        nodes,
        queue: research.queue.clone(),
        bonuses: ResearchStatType::ALL
            .into_iter()
            .map(|stat| {
                let percent = if stat == ResearchStatType::StorageCap {
                    tree.bonus(&held, &research.levels, stat)
                } else {
                    let scale = tree.scale(&held, &research.levels, stat);
                    ((scale - 1.0) * 100.0).round() as i32
                };
                (stat, percent)
            })
            .collect(),
        packs,
    }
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
        ResearchStatType::CraftTime => "Crafting time",
        ResearchStatType::AmmoTime => "Ammo crafting time",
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

/// What the Research tab reads beyond the Stations reads: the controlled
/// hull's hold, the sections and the icons.
#[derive(SystemParam)]
pub(crate) struct ResearchReads<'w, 's> {
    pub(crate) stations: StationsReads<'w, 's>,
    controlled: Query<'w, 's, &'static ShipInventory, With<PlayerSpaceshipMarker>>,
    sections: Option<Res<'w, GameSections>>,
    icons: Res<'w, InterfaceIcons>,
}

impl ResearchReads<'_, '_> {
    /// The hold of the hull the player controls, the one the queue pays
    /// from; `None` while no hull is controlled.
    pub(crate) fn hold(&self) -> Option<&ShipInventory> {
        self.controlled.single().ok()
    }

    /// The merged tree; a rig that merged no content has none.
    pub(crate) fn tree(&self) -> Option<&GameResearchTree> {
        self.stations.research.as_deref()
    }

    /// What the detail's icons and hovers read. `None` before the content
    /// loads.
    fn content(&self) -> Option<ResearchContent<'_>> {
        Some(ResearchContent {
            tree: self.stations.research.as_deref()?,
            items: self.stations.items.as_deref()?,
            recipes: self.stations.recipes.as_deref()?,
            sections: self.sections.as_deref()?,
            icons: &self.icons,
        })
    }

    /// The player's research; `None` in a rig with no station ledger.
    pub(crate) fn research(&self) -> Option<&PlayerResearch> {
        self.stations.player_research.as_deref()
    }

    /// The player's research. `None` before the tree loads.
    pub(crate) fn view(&self) -> Option<PlayerResearchView> {
        Some(player_research(self.tree()?, self.hold(), self.research()?))
    }

    /// The running unit's share of the queue head now, 0 to 1.
    pub(crate) fn head_progress(&self) -> f32 {
        let (Some(tree), Some(research)) = (self.stations.research.as_deref(), self.research())
        else {
            return 0.0;
        };
        research.progress(self.stations.now(), tree, self.hold())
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

    /// The effects of `node`: what it gives the player and every owned
    /// station.
    pub(crate) fn effects(&self, node: &ResearchNodeDesignId) -> Vec<EffectRow> {
        self.content()
            .map_or_else(Vec::new, |content| content.effects(node))
    }

    /// The Packs rows of `view`: what the queue spends of each pack.
    pub(crate) fn queue_packs(&self, view: &PlayerResearchView) -> Vec<PackNeed> {
        let Some(content) = self.content() else {
            return Vec::new();
        };
        view.packs
            .iter()
            .map(|row| PackNeed {
                card: content.pack_card(&row.item),
                need: row.queue,
                have: row.have,
            })
            .collect()
    }

    /// The pack card's needs of `row`: each pack one unit spends, times
    /// the units not done, against the controlled hull's hold. A Done node
    /// has no units left, so it reads every unit: what it took.
    pub(crate) fn unit_packs(&self, row: &NodeRow) -> Vec<PackNeed> {
        let Some(content) = self.content() else {
            return Vec::new();
        };
        let Some(node) = content.tree.get(&row.id) else {
            return Vec::new();
        };
        let hold = self.hold();
        let left = if row.state == NodeStateType::Done {
            row.total
        } else {
            row.total.saturating_sub(row.units)
        };
        node.packs
            .iter()
            .map(|(item, count)| PackNeed {
                card: content.pack_card(item),
                need: count.saturating_mul(left),
                have: hold.map_or(0, |hold| hold.count(item)),
            })
            .collect()
    }
}

/// The loaded content the detail's icons and hovers read. The merge refuses
/// a tree that names a recipe, a section or a pack no catalog holds, so each
/// lookup of one panics on an unknown id.
pub(crate) struct ResearchContent<'a> {
    pub(crate) tree: &'a GameResearchTree,
    pub(crate) items: &'a GameItems,
    pub(crate) recipes: &'a GameRecipes,
    pub(crate) sections: &'a GameSections,
    pub(crate) icons: &'a InterfaceIcons,
}

impl ResearchContent<'_> {
    /// The effects of `node`, in their authored order.
    pub(crate) fn effects(&self, node: &ResearchNodeDesignId) -> Vec<EffectRow> {
        let Some(node) = self.tree.get(node) else {
            return Vec::new();
        };
        node.effects
            .iter()
            .map(|effect| self.effect(node, effect))
            .collect()
    }

    /// One `effect` of `node`.
    fn effect(&self, node: &ResearchNodeDesign, effect: &ResearchEffectType) -> EffectRow {
        let description = node.description();
        let about = |label: String, kind: &'static str| {
            let (icon, tone) = if kind == "Tier" {
                (self.icons.research_tier.clone(), UiColorType::Research)
            } else {
                (self.icons.research_bonus.clone(), UiColorType::Nav)
            };
            // A description that only repeats the effect adds no sentence.
            let about = if description == label {
                String::new()
            } else {
                description.to_string()
            };
            EffectRow {
                hover: EffectHoverType::About {
                    sheet: TooltipSheet::note(label.clone(), about),
                    icon,
                    tone,
                },
                label,
                kind,
            }
        };
        if let Some(text) = effect.craft_speed_text() {
            return about(text, "Bonus");
        }
        match effect {
            ResearchEffectType::ResearchTier(tier) => {
                about(format!("Research {}", tier.tag()), "Tier")
            }
            ResearchEffectType::UnlockRecipe(recipe) => {
                let recipe = self.recipes.design(recipe);
                let output = self.items.design(recipe.output_item());
                EffectRow {
                    label: output.name.clone(),
                    kind: "Recipe",
                    hover: EffectHoverType::Card(item_card(
                        output,
                        self.icons,
                        vec![authored_recipe(recipe, self.items, self.icons)],
                        &ItemPriceType::Reference,
                    )),
                }
            }
            ResearchEffectType::UnlockSection(section) => {
                let card = self.section_card(section);
                EffectRow {
                    label: card.item.name.clone(),
                    kind: "Section",
                    hover: EffectHoverType::Card(card),
                }
            }
            ResearchEffectType::UnlockSectionWith { section, with } => {
                let card = self.section_card(section);
                let with = self
                    .tree
                    .get(with)
                    .unwrap_or_else(|| panic!("research node '{with}' is not in the loaded tree"));
                EffectRow {
                    label: format!("{} with {}", card.item.name, with.display_name()),
                    kind: "Section",
                    hover: EffectHoverType::Card(card),
                }
            }
            ResearchEffectType::Bonus { stat, percent } => about(
                format!("{} {}", stat_word(*stat), percent_text(*percent)),
                "Bonus",
            ),
            ResearchEffectType::Approach { stat, percent } => about(
                format!(
                    "{} closes {percent}% of the gap to its floor per level",
                    stat_word(*stat)
                ),
                "Bonus",
            ),
            ResearchEffectType::SalvageRecovery { percent } => about(
                format!("Strip recovers {percent}% of the parts it would lose"),
                "Salvage",
            ),
        }
    }

    /// The hover of the section `id`.
    fn section_card(&self, id: &str) -> TooltipCard {
        let section = self
            .sections
            .get_section(id)
            .unwrap_or_else(|| panic!("section '{id}' is not in the loaded section catalog"));
        section_card(section, self.items, self.icons)
    }

    /// The hover of a pack: the item card over each recipe that makes it.
    pub(crate) fn pack_card(&self, pack: &ItemDesignId) -> TooltipCard {
        catalog_item_card(
            self.items.design(pack),
            self.items,
            Some(self.recipes),
            self.icons,
            &ItemPriceType::Reference,
        )
    }
}

/// One effect of a node.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EffectRow {
    /// What the node gives.
    pub(crate) label: String,
    /// The kind word at the row's right end.
    pub(crate) kind: &'static str,
    pub(crate) hover: EffectHoverType,
}

/// What an effect's row hovers.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EffectHoverType {
    /// The item or the section the effect opens, over its recipe. The row
    /// takes the card's icon.
    Card(TooltipCard),
    /// A tier or bonus with its own symbol, hovering the effect as a title
    /// over the node's description.
    About {
        sheet: TooltipSheet,
        icon: Handle<Image>,
        tone: UiColorType,
    },
}

/// One pack's `need` against the controlled hull's hold.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PackNeed {
    /// The pack's hover, which is its name and icon too.
    pub(crate) card: TooltipCard,
    pub(crate) need: u32,
    pub(crate) have: u32,
}
