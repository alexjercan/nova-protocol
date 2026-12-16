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

/// Live progress of the running queue head.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct HeadProgress {
    /// Overall work-weighted completion fraction `[0, 1]`.
    pub(crate) fraction: f32,
    /// Parallel wall-clock seconds remaining.
    pub(crate) left_secs: f32,
}

/// One node of the tree as the player holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NodeRow {
    pub(crate) id: ResearchNodeDesignId,
    pub(crate) name: String,
    pub(crate) band: usize,
    pub(crate) state: NodeStateType,
    /// The levels the player holds.
    pub(crate) level: u32,
    /// Units done across all cost lines.
    pub(crate) units: u32,
    /// Total units across all cost lines for the next level while researchable,
    /// else the node's level-0 total units.
    pub(crate) total: u32,
    /// Settled completion fraction `[0, 1]` when not the live running head.
    pub(crate) fraction_base: f32,
    /// Parallel wall-clock seconds remaining at settle under queue-ahead
    /// research speed.
    pub(crate) left_secs_base: f32,
    /// Total parallel wall-clock seconds for the node's level under
    /// queue-ahead research speed.
    pub(crate) work_secs: f32,
    /// The research duration scale the node's work runs under: the one the
    /// queue ahead of it leaves on a queued node, else the player's.
    pub(crate) scale: f32,
    /// Whether the node repeats.
    pub(crate) repeats: bool,
}

impl NodeRow {
    /// The share of the node done, 0 to 1, using `head` while the node is the
    /// running head.
    pub(crate) fn fraction(&self, head: HeadProgress) -> f32 {
        if self.total == 0 {
            return 1.0;
        }
        if self.state == NodeStateType::Running {
            head.fraction
        } else {
            self.fraction_base
        }
    }

    /// Parallel wall-clock seconds to the node's end on the play clock, using
    /// `head` while the node is the running head.
    pub(crate) fn left_secs(&self, head: HeadProgress) -> f32 {
        if self.state == NodeStateType::Running {
            head.left_secs
        } else {
            self.left_secs_base
        }
    }

    /// Explain the projected work time and the research duration scale of
    /// the node's parallel pack work.
    pub(crate) fn work_time_tip(&self) -> String {
        let units = self.total.saturating_sub(self.units);
        let scale = self.scale;
        format!("Base: {:.2} s of parallel pack work\nResearch duration: {scale:.2}x ({:+.1}%)\nEffective: {:.2} s\n{units} remaining units: {:.2} s before current progress\n{WORK_TIME_TIP}",
            self.work_secs / scale, (scale - 1.0) * 100.0, self.work_secs, self.left_secs_base)
    }

    /// The node's progress and its time left while it runs.
    pub(crate) fn time_bar(&self, head: HeadProgress) -> TimeBar {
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
    pub(crate) fn left_text(&self, head: HeadProgress) -> String {
        clock_text(self.left_secs(head))
    }
}

/// The tooltip of a research work time: it is no finish time.
pub(crate) const WORK_TIME_TIP: &str =
    "Parallel pack work with packs on hand. Time waiting for missing packs is not counted.";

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
    pub(crate) places: Vec<ResearchNodePlace>,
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

    /// Seconds to the queue's end, with `head` for the running head.
    pub(crate) fn queue_secs(&self, head: HeadProgress) -> f32 {
        self.queued().map(|row| row.left_secs(head)).sum()
    }

    /// The Queue overlay's Work time: [`Self::queue_secs`] as a clock.
    pub(crate) fn queue_time(&self, head: HeadProgress) -> String {
        clock_text(self.queue_secs(head))
    }

    /// Whether the Queue overlay stands over the tree: the queue holds a
    /// node.
    pub(crate) fn queue_shown(&self) -> bool {
        !self.queue.is_empty()
    }

    /// Explain the queue estimate without treating different node modifiers as one effect.
    pub(crate) fn queue_time_tip(&self, head: HeadProgress) -> String {
        let base: f32 = self
            .queued()
            .map(|row| row.left_secs(head) / row.scale)
            .sum();
        let effective = self.queue_secs(head);
        format!("Base remaining: {}\nEffective remaining: {}\nEach node uses the Research duration modifier when it reaches the front.\n{WORK_TIME_TIP}", clock_text(base), clock_text(effective))
    }
}

/// The state of `id` in the player's `research`, with the controlled
/// hull's `hold`: the head runs whenever [`PlayerResearch::head_can_advance`]
/// is true. A queued node reads its queue state, done or not. A start role
/// grant reads as done.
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
        Some(0) if research.head_can_advance(tree, hold) => NodeStateType::Running,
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
    recipes: &GameRecipes,
    hold: Option<&ShipInventory>,
    research: &PlayerResearch,
) -> PlayerResearchView {
    // Each queued node's work time is computed under the research speed the
    // queue ahead of it leaves done.
    let mut ahead = research.clone();
    let mut queued_scale: BTreeMap<&ResearchNodeDesignId, f64> = BTreeMap::new();
    for id in &research.queue {
        if !tree.contains(id) {
            continue;
        }
        queued_scale.insert(id, ahead.time_scale(tree));
        if !ahead.done.insert(id.clone()) {
            let levels = ahead.levels.entry(id.clone()).or_insert(0);
            *levels = levels.saturating_add(1);
        }
    }
    let current_scale = research.time_scale(tree);
    let places = tree.layout(recipes);
    let nodes: Vec<NodeRow> = places
        .iter()
        .map(|place| {
            let node = tree.get(&place.node).expect("layout uses loaded nodes");
            let state = node_state(tree, research, hold, &node.id);
            let scale = queued_scale.get(&node.id).copied().unwrap_or(current_scale);
            let targets = if research.researchable(tree, &node.id) {
                research
                    .next_costs(tree, &node.id)
                    .unwrap_or_else(|| node.costs.clone())
            } else {
                node.costs.clone()
            };
            let work_secs = targets
                .iter()
                .map(|line| f64::from(line.count) * f64::from(line.duration_secs) * scale)
                .fold(0.0_f64, f64::max) as f32;
            let left_secs_base = targets
                .iter()
                .map(|line| {
                    let done = research
                        .line_done(tree, &node.id, &line.item)
                        .min(line.count);
                    let left_units = line.count.saturating_sub(done);
                    if left_units == 0 {
                        return 0.0;
                    }
                    let dur = f64::from(line.duration_secs) * scale;
                    let banked = if research.queue.first() == Some(&node.id) {
                        research.head_banked.get(&line.item).copied().unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    (f64::from(left_units) * dur - banked.min(dur)).max(0.0)
                })
                .fold(0.0_f64, f64::max) as f32;
            NodeRow {
                id: node.id.clone(),
                name: node.name.clone(),
                band: place.band,
                state,
                level: research.level(&node.id),
                units: research.units_of(tree, &node.id),
                total: if research.researchable(tree, &node.id) {
                    research
                        .next_units(tree, &node.id)
                        .unwrap_or_else(|| node.total_units())
                } else {
                    node.total_units()
                },
                fraction_base: research.node_fraction(research.settled_at, tree, &node.id, hold),
                left_secs_base,
                work_secs,
                scale: scale as f32,
                repeats: node.repeats,
            }
        })
        .collect();
    let mut packs: Vec<PackRow> = Vec::new();
    for node in tree.iter() {
        for item in node.items() {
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
        let Some(targets) = research.next_costs(tree, id) else {
            continue;
        };
        for line in targets {
            let done = research.line_done(tree, id, &line.item).min(line.count);
            let left = line.count.saturating_sub(done);
            if let Some(pack) = packs.iter_mut().find(|pack| pack.item == line.item) {
                pack.queue = pack.queue.saturating_add(left);
            }
        }
    }
    let held = research.held();
    PlayerResearchView {
        places,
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
        Some(player_research(
            self.tree()?,
            self.stations.recipes.as_deref()?,
            self.hold(),
            self.research()?,
        ))
    }

    /// Live progress and time left of the queue head now.
    pub(crate) fn head_progress(&self) -> HeadProgress {
        let (Some(tree), Some(research)) = (self.stations.research.as_deref(), self.research())
        else {
            return HeadProgress::default();
        };
        let Some(head) = research.queue.first() else {
            return HeadProgress::default();
        };
        let now = self.stations.now();
        let hold = self.hold();
        HeadProgress {
            fraction: research.node_fraction(now, tree, head, hold),
            left_secs: research.node_left_secs(now, tree, head, hold) as f32,
        }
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

    /// The pack card's needs of `row`: each cost line's remaining pack count
    /// against the controlled hull's hold. A Done node has no packs left, so
    /// it reads every line whole: what it took.
    pub(crate) fn unit_packs(&self, row: &NodeRow) -> Vec<PackNeed> {
        let (Some(content), Some(research)) = (self.content(), self.research()) else {
            return Vec::new();
        };
        let targets = if research.researchable(content.tree, &row.id) {
            research
                .next_costs(content.tree, &row.id)
                .unwrap_or_default()
        } else {
            content
                .tree
                .get(&row.id)
                .map_or_else(Vec::new, |node| node.costs.clone())
        };
        let hold = self.hold();
        let taken = row.state == NodeStateType::Done;
        targets
            .iter()
            .map(|line| {
                let done = if taken {
                    0
                } else {
                    research
                        .line_done(content.tree, &row.id, &line.item)
                        .min(line.count)
                };
                PackNeed {
                    card: content.pack_card(&line.item),
                    need: line.count.saturating_sub(done),
                    have: hold.map_or(0, |hold| hold.count(&line.item)),
                }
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
            // A description that only repeats the effect adds no sentence.
            let about = if *description == *label {
                String::new()
            } else {
                description.to_string()
            };
            EffectRow {
                hover: EffectHoverType::About {
                    sheet: TooltipSheet::note(label.clone(), about),
                    icon: self.icons.research_bonus.clone(),
                    tone: UiColorType::Nav,
                },
                label,
                kind,
            }
        };
        if let Some(text) = effect.craft_speed_text() {
            return about(text, "Bonus");
        }
        match effect {
            ResearchEffectType::UnlockRecipe(recipe) => {
                let recipe = self.recipes.design(recipe);
                match &recipe.output {
                    RecipeOutput::Item(item, _) => {
                        let output = self.items.design(item);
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
                    RecipeOutput::Section(section) => {
                        let card = self.section_card(section);
                        EffectRow {
                            label: card.item.name.clone(),
                            kind: "Section",
                            hover: EffectHoverType::Card(card),
                        }
                    }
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
        section_card(section, self.items, self.recipes, self.icons)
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
    /// A bonus with its own symbol, hovering the effect as a title over the
    /// node's description.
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
