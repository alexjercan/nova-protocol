//! The craft queue a ship runs over game time: any number of steps, each N
//! batches of one recipe.
//!
//! A craft (the Craft panel) plans a chain by [`plan_craft`] and pushes its
//! steps onto [`ShipCraftQueue`] on the ship root, the craftable
//! prerequisites first. Every input leaves the stocks and the market at
//! Craft into the step that takes it ([`CraftQueueStep::held`]), and the
//! fees and buys are paid then; the queue holds what it takes, so nothing
//! can short a running step. [`advance_ship_craft_queues`] runs the front
//! step on the game clock, so whatever stops `Time<Virtual>`, such as the
//! pause menu, holds it. A ship flies and fights while it crafts.
//!
//! Each step keeps the per-batch inputs and output it accepted at Craft
//! ([`CraftQueueStep::terms`]). Content that later retunes the recipe does
//! not change them: every batch of that step takes and makes its accepted
//! terms, and a new step takes the recipe's current terms. The batch
//! duration is the recipe's current one.
//!
//! At each batch end the front step takes one batch from its held inputs,
//! gives the steps it feeds the units it owes them, the earliest queued
//! first ([`CraftQueueStep::feeds`]), and adds the rest of the output to
//! the hold. A craft queues one step per recipe, so a step may feed several. A batch whose rest does not fit the
//! hold waits at its end until room frees. Every hull runs its queue, ship
//! or station. Each step runs in the mode the craft picked
//! ([`CraftQueueStep::mode`]). A ship-mode step runs on board: the
//! player's research opened its recipe there at Craft
//! ([`CraftStations::ship_recipes`]), and a later research or content
//! change does not stop a queued step. A station-mode step runs only while
//! the hull is docked at, or is, a living station that crafts the recipe
//! ([`CraftStations::site`], `RecipeDesign::runs_at`).
//! At any other time the step waits, and the steps behind it wait with it.
//! A Load spawns the ship before it rebuilds the dock, so a station step
//! waits over those frames and runs on once the dock is back.
//!
//! A cancel ([`CraftJobCancelRequest`]) takes a top step (one the player
//! asked for) and every step that feeds it off the queue and refunds every
//! item they hold to the hold, never credits; finished batches already in
//! the hold stay. A cancel whose refund does not fit the hold is refused:
//! the view disables Cancel then.
//!
//! A top step that finishes or is cancelled writes one [`CraftJobEnded`]
//! for the HUD notice and the pane note. A save keeps the queue as it is:
//! it names recipes by id and holds no entity.
//!
//! [`plan_craft`]: nova_gameplay::prelude::plan_craft

use std::collections::{BTreeMap, BTreeSet};

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::{
    ship_recipes, CraftBatchTerms, CraftModeType, CraftPlanStep, CraftSpeed, CraftStationAt,
    DerelictShipMarker, GameItems, GameRecipes, GameResearchTree, ItemDesignId, OwnedStationMarker,
    PlayerResearch, RecipeDesign, RecipeDesignId, ShipInventory, SpaceshipRootMarker,
    StationMarker, StationResearch, CRAFT_BATCHES_MAX,
};

use super::prelude::{DockedShip, DockingConnection};

/// The craft queue, its tick, cancel and end.
pub mod prelude {
    pub use super::{
        advance_ship_craft_queues, CraftJobCancelRequest, CraftJobEndType, CraftJobEnded,
        CraftJobSystems, CraftQueueFault, CraftQueueStep, CraftStations, ShipCraftQueue,
    };
}

/// One way a saved [`ShipCraftQueue`] breaks the rules a craft and the tick
/// keep ([`ShipCraftQueue::faults`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CraftQueueFault {
    /// A step names a recipe the catalog lacks. A save refuses it as a
    /// missing reference.
    UnknownRecipe {
        /// The step's id.
        step: u32,
        /// The recipe it names.
        recipe: RecipeDesignId,
    },
    /// Any other rule broken: a queue no session wrote.
    Invalid(String),
}

impl std::fmt::Display for CraftQueueFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownRecipe { step, recipe } => {
                write!(f, "craft step {step} names unknown recipe '{recipe}'")
            }
            Self::Invalid(fault) => f.write_str(fault),
        }
    }
}

/// One queued step: `queued` batches of `recipe`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct CraftQueueStep {
    /// Its id in the queue, unique while it is queued.
    pub id: u32,
    /// The recipe.
    pub recipe: RecipeDesignId,
    /// How it runs: the mode the craft picked, and paid for.
    pub mode: CraftModeType,
    /// What each of its batches takes and makes, accepted at Craft.
    pub terms: CraftBatchTerms,
    /// Batches asked for, above zero.
    pub queued: u32,
    /// Batches finished, below `queued` while the step is queued.
    pub done: u32,
    /// Work done in the current batch, in unmodified recipe seconds.
    /// At the recipe's `duration_secs`, the batch waits for hold room.
    /// Saves made at the old unmodified speed already use these units. A
    /// save may keep more than a duration changed content lowered: that
    /// batch is then done, and the next tick finishes it.
    pub elapsed_secs: f32,
    /// The steps whose inputs this one makes, by id, each with the units of
    /// the output it is still owed; the rest goes to the hold. A paid step
    /// stays at zero. Empty for a top step, one the player asked for.
    pub feeds: BTreeMap<u32, u32>,
    /// The inputs the step holds for its unfinished batches: what left at
    /// Craft, and what its feeding steps made since.
    pub held: BTreeMap<ItemDesignId, u32>,
    /// The design id of the section whose rebuild job queued this top step;
    /// `None` for a craft the player asked for. Only a top step carries one.
    /// It leaves with the step, and the job's end clears it, so the step's
    /// output then goes to the hold as any craft's does.
    pub job: Option<String>,
}

impl CraftQueueStep {
    /// The share of the step done, in `[0, 1]`, with `recipe` its recipe.
    pub fn progress(&self, recipe: &RecipeDesign) -> f32 {
        let done = self.done as f32 + self.elapsed_secs / recipe.batch_secs();
        (done / self.queued.max(1) as f32).clamp(0.0, 1.0)
    }

    /// Game seconds the step has left to run, never below zero.
    pub fn remaining_secs(
        &self,
        recipe: &RecipeDesign,
        speed: CraftSpeed,
        items: &GameItems,
    ) -> f32 {
        let mut timing = speed.timing(recipe, self.queued.saturating_sub(self.done), items);
        timing.base_secs = (timing.base_secs - f64::from(self.elapsed_secs)).max(0.0);
        timing.seconds() as f32
    }

    /// Whether the step is a top step: one the player asked for.
    pub fn is_top(&self) -> bool {
        self.feeds.is_empty()
    }

    /// Units of the output the steps it feeds are still owed.
    pub fn owed(&self) -> u32 {
        self.feeds.values().sum()
    }

    /// Units of its output its unfinished batches add to the hold: what
    /// they make under its accepted terms less what the step owes the steps
    /// it feeds.
    pub fn unowed_output(&self) -> u32 {
        let made = self
            .terms
            .count
            .saturating_mul(self.queued.saturating_sub(self.done));
        made.saturating_sub(self.owed())
    }
}

/// The craft queue on a ship root: its steps in run order, every step after the steps that feed it. Only the front step runs.
/// Removed when its last step leaves.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ShipCraftQueue {
    /// The steps, front first.
    pub steps: Vec<CraftQueueStep>,
    /// The id the next pushed step takes.
    pub next_id: u32,
}

impl ShipCraftQueue {
    /// Push a planned chain behind the queued steps, as
    /// [`plan_craft`](nova_gameplay::prelude::plan_craft) ordered it. Each
    /// step keeps the terms the plan accepted ([`CraftQueueStep::terms`]).
    /// Its top steps carry the label `job` ([`CraftQueueStep::job`]).
    ///
    /// # Panics
    ///
    /// When a fed step does not stand later in the chain: the planner never
    /// orders one so.
    pub fn push(&mut self, chain: &[CraftPlanStep], job: Option<&str>) {
        let base = self.next_id;
        for (index, step) in chain.iter().enumerate() {
            let feeds = step
                .feeds
                .iter()
                .map(|(&taker, &units)| {
                    assert!(
                        taker > index && taker < chain.len(),
                        "craft queue: step {index} feeds step {taker}, not a later one"
                    );
                    (base + taker as u32, units)
                })
                .collect();
            self.steps.push(CraftQueueStep {
                id: base + index as u32,
                recipe: step.recipe.clone(),
                mode: step.mode,
                terms: step.terms.clone(),
                queued: step.batches,
                done: 0,
                elapsed_secs: 0.0,
                job: step
                    .feeds
                    .is_empty()
                    .then(|| job.map(str::to_string))
                    .flatten(),
                feeds,
                held: step.held.clone(),
            });
        }
        self.next_id = base + chain.len() as u32;
    }

    /// Clear the label `job` from every step that carries it.
    pub fn clear_job(&mut self, job: &str) {
        for step in &mut self.steps {
            if step.job.as_deref() == Some(job) {
                step.job = None;
            }
        }
    }

    /// The step with id `id`.
    pub fn step(&self, id: u32) -> Option<&CraftQueueStep> {
        self.steps.iter().find(|step| step.id == id)
    }

    /// The ids of step `id` and every step that feeds it, at any depth.
    pub fn chain_of(&self, id: u32) -> BTreeSet<u32> {
        let mut chain = BTreeSet::from([id]);
        // Steps run after the steps that feed them, so one back-to-front
        // pass sees every parent before its children.
        for step in self.steps.iter().rev() {
            if step.feeds.keys().any(|taker| chain.contains(taker)) {
                chain.insert(step.id);
            }
        }
        chain
    }

    /// The stacks a cancel of top step `id` refunds, including its feeders.
    /// Keep each step's stacks separate until the refund is known to fit.
    pub fn refund_of(&self, id: u32) -> Vec<(ItemDesignId, u32)> {
        let chain = self.chain_of(id);
        self.steps
            .iter()
            .filter(|step| chain.contains(&step.id))
            .flat_map(|step| step.held.iter().map(|(item, count)| (item.clone(), *count)))
            .collect()
    }

    /// Game seconds every queued step has left, one after another.
    pub fn remaining_secs(
        &self,
        recipes: &GameRecipes,
        speed: CraftSpeed,
        items: &GameItems,
    ) -> f32 {
        self.steps
            .iter()
            .map(|step| step.remaining_secs(recipes.design(&step.recipe), speed, items))
            .sum()
    }

    /// Every item id the queue names: each step's accepted terms and held
    /// inputs. A save checks them against the loaded item catalog.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.steps.iter().flat_map(|step| {
            step.terms
                .inputs
                .keys()
                .chain(std::iter::once(&step.terms.output))
                .chain(step.held.keys())
        })
    }

    /// Every way this queue breaks the rules a craft and the tick keep, for
    /// the save check: a step at least, unique ids below `next_id`, a known
    /// item recipe and batch range per step, finite run time at or above zero (more than a batch is earned work
    /// under a lowered duration), accepted terms that take and make units
    /// above zero, every fed step queued after the steps that feed it and
    /// taking their output, held items that are accepted inputs, enough
    /// held and owed input for every unfinished batch under its accepted
    /// terms, and a job label only on a top step. The recipe's current
    /// inputs and output are not read: a step keeps the terms it accepted.
    /// The player's research is not read either: a ship-mode step the
    /// research opened at Craft runs on. A free ship-mode step is never
    /// read as a paid station step. An
    /// unknown recipe is [`CraftQueueFault::UnknownRecipe`]; every other
    /// rule is [`CraftQueueFault::Invalid`].
    pub fn faults(&self, recipes: &GameRecipes) -> Vec<CraftQueueFault> {
        let mut faults = Vec::new();
        if self.steps.is_empty() {
            faults.push(CraftQueueFault::Invalid(
                "craft queue holds no step".to_string(),
            ));
        }
        let mut seen = BTreeSet::new();
        for (index, step) in self.steps.iter().enumerate() {
            let id = step.id;
            if !seen.insert(id) || id >= self.next_id {
                faults.push(CraftQueueFault::Invalid(format!(
                    "craft step {id} repeats or is not below next id {}",
                    self.next_id
                )));
            }
            let Some(recipe) = recipes.get(&step.recipe) else {
                faults.push(CraftQueueFault::UnknownRecipe {
                    step: id,
                    recipe: step.recipe.clone(),
                });
                continue;
            };
            if recipe.item_output().is_none() {
                faults.push(CraftQueueFault::Invalid(format!(
                    "craft step {id} names section recipe '{}'",
                    step.recipe
                )));
                continue;
            }
            if step.queued == 0 || step.queued > CRAFT_BATCHES_MAX || step.done >= step.queued {
                faults.push(CraftQueueFault::Invalid(format!(
                    "craft step {id} has {} of {} batches done",
                    step.done, step.queued
                )));
            }
            if !step.elapsed_secs.is_finite() || step.elapsed_secs < 0.0 {
                faults.push(CraftQueueFault::Invalid(format!(
                    "craft step {id} has {} s run of its batch",
                    step.elapsed_secs
                )));
            }
            if step.job.is_some() && !step.is_top() {
                faults.push(CraftQueueFault::Invalid(format!(
                    "craft step {id} feeds another step but carries job label '{}'",
                    step.job.as_deref().unwrap_or_default()
                )));
            }
            if step.terms.count == 0 || step.terms.inputs.values().any(|units| *units == 0) {
                faults.push(CraftQueueFault::Invalid(format!(
                    "craft step {id} accepted a batch that takes or makes 0 units"
                )));
            }
            let output = &step.terms.output;
            for taker in step.feeds.keys() {
                let later = self.steps[index + 1..].iter().find(|p| p.id == *taker);
                if !later.is_some_and(|taker| taker.terms.inputs.contains_key(output)) {
                    faults.push(CraftQueueFault::Invalid(format!(
                        "craft step {id} feeds step {taker}, which is not a later step taking \
                         '{output}'"
                    )));
                }
            }
            let left = step.queued.saturating_sub(step.done);
            for (item, count) in &step.terms.inputs {
                let need = u64::from(*count) * u64::from(left);
                let owed: u64 = self
                    .steps
                    .iter()
                    .filter(|child| child.terms.output == *item)
                    .filter_map(|child| child.feeds.get(&id))
                    .map(|units| u64::from(*units))
                    .sum();
                let held = u64::from(step.held.get(item).copied().unwrap_or(0));
                if held + owed < need {
                    faults.push(CraftQueueFault::Invalid(format!(
                        "craft step {id} holds {held} and is owed {owed} of '{item}' but its \
                         batches take {need}"
                    )));
                }
            }
            for item in step.held.keys() {
                if !step.terms.inputs.contains_key(item) {
                    faults.push(CraftQueueFault::Invalid(format!(
                        "craft step {id} holds '{item}', which its batch does not take"
                    )));
                }
            }
        }
        faults
    }
}

/// Where a hull crafts: the living stations that offer Craft, as a hull
/// sees them (the one it is docked at, or itself), and the recipes the
/// player's research runs on board.
#[derive(SystemParam)]
pub struct CraftStations<'w, 's> {
    connections: Query<'w, 's, &'static DockingConnection>,
    /// The merged recipes; a rig that merged no content has none, and no
    /// recipe runs on board.
    recipes: Option<Res<'w, GameRecipes>>,
    /// The merged tree; a rig that merged no content has none, and its
    /// stations hold no node.
    tree: Option<Res<'w, GameResearchTree>>,
    /// The player's research, which opens recipes on board
    /// ([`Self::ship_recipes`]); a rig with no station ledger has none, and
    /// the player holds no node there.
    player: Option<Res<'w, PlayerResearch>>,
    stations: Query<
        'w,
        's,
        (
            Option<&'static StationResearch>,
            Has<DerelictShipMarker>,
            Has<OwnedStationMarker>,
        ),
        With<StationMarker>,
    >,
}

impl CraftStations<'_, '_> {
    /// The craft site of the hull `ship`, with its tier, what its own
    /// research opens and whether the player owns it, when it is a living
    /// station: the root it is docked at, or the hull
    /// itself while it is a station. The player's research adds no recipe
    /// here, owned or not. `docked` is the hull's [`DockedShip`].
    ///
    /// # Panics
    ///
    /// When that station carries no [`StationResearch`] or
    /// [`StationAdvancement`]: every station root spawns and thaws with
    /// both. On a held node the tree lacks, or any held
    /// node with no tree loaded: the station lint and Load refuse both.
    pub fn site(
        &self,
        ship: Entity,
        docked: Option<&DockedShip>,
    ) -> Option<(Entity, CraftStationAt)> {
        let partner = match docked {
            Some(docked) => self.partner(ship, docked)?,
            None => ship,
        };
        let (research, derelict, owned) = self.stations.get(partner).ok()?;
        if derelict {
            return None;
        }
        let Some(research) = research else {
            panic!("living station {partner:?} carries no StationResearch");
        };
        let no_tree = GameResearchTree::default();
        let tree = self.tree.as_deref().unwrap_or(&no_tree);
        Some((partner, CraftStationAt::new(tree, research, owned, None)))
    }

    /// The recipes the player's hulls run on board ([`ship_recipes`]) with
    /// the player's held research, done and granted. A rig with no tree or no player
    /// research holds no node.
    pub fn ship_recipes(&self) -> BTreeSet<RecipeDesignId> {
        let Some(recipes) = self.recipes.as_deref() else {
            return BTreeSet::new();
        };
        let no_tree = GameResearchTree::default();
        let tree = self.tree.as_deref().unwrap_or(&no_tree);
        let held = self
            .player
            .as_deref()
            .map(PlayerResearch::held)
            .unwrap_or_default();
        ship_recipes(recipes, tree, &held)
    }

    /// The player's duration scales, independent of the craft site or mode.
    /// Rigs without player research or a tree run at the authored speed.
    pub fn speed(&self) -> CraftSpeed {
        self.player
            .as_deref()
            .zip(self.tree.as_deref())
            .map_or_else(CraftSpeed::default, |(player, tree)| {
                player.craft_speed(tree)
            })
    }

    /// The other root of `ship`'s dock, while its connection exists.
    fn partner(&self, ship: Entity, docked: &DockedShip) -> Option<Entity> {
        let connection = self.connections.get(docked.connection).ok()?;
        Some(if connection.first_ship == ship {
            connection.second_ship
        } else {
            connection.first_ship
        })
    }
}

/// Asks to cancel top step `step` of ship `entity`'s craft queue with the
/// steps that feed it. A step that is not a queued top step does nothing.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct CraftJobCancelRequest {
    /// The ship root.
    pub entity: Entity,
    /// The top step's id.
    pub step: u32,
}

/// A top step of ship `ship`'s craft queue ended.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct CraftJobEnded {
    /// The ship root.
    pub ship: Entity,
    /// The recipe it ran.
    pub recipe: RecipeDesignId,
    /// How it ended.
    pub end: CraftJobEndType,
}

/// How a top [`CraftQueueStep`] ended.
#[derive(Clone, Debug, PartialEq)]
pub enum CraftJobEndType {
    /// Every queued batch finished.
    Crafted {
        /// Batches finished.
        batches: u32,
    },
    /// The player cancelled it; the batches finished before it stay.
    Cancelled {
        /// Batches finished.
        batches: u32,
    },
}

/// System set for the craft queue tick, in `Update`, after
/// `RepairJobSystems`: both write the hold, and a batch end adds only what
/// the room the repair jobs left fits.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CraftJobSystems;

/// Run every ship's front craft step for this frame's game time; time left
/// after a step finishes runs the next one. See the module docs for what a
/// batch end does.
///
/// # Panics
///
/// When a step names a recipe the loaded catalog lacks, holds less than a
/// batch takes, or the tick runs before the recipe and item catalogs
/// loaded: a craft pushes whole chains from loaded recipes, and the save
/// check refuses a queue that breaks [`ShipCraftQueue::faults`].
pub fn advance_ship_craft_queues(
    time: Res<Time>,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    mut commands: Commands,
    mut q_ship: Query<
        (
            Entity,
            &mut ShipCraftQueue,
            &mut ShipInventory,
            Option<&DockedShip>,
        ),
        With<SpaceshipRootMarker>,
    >,
    sites: CraftStations,
    mut ended: MessageWriter<CraftJobEnded>,
) {
    if q_ship.is_empty() {
        return;
    }
    let speed = sites.speed();
    let dt = time.delta_secs_f64();
    for (ship, mut queue, mut hold, docked) in &mut q_ship {
        let recipes = recipes
            .as_deref()
            .expect("craft queue: a step runs only after the recipe catalog loads");
        let items = items
            .as_deref()
            .expect("craft queue: a step runs only after the item catalog loads");
        let site = sites.site(ship, docked).map(|(_, at)| at);
        let mut budget = dt;
        while let Some(front) = queue.steps.first() {
            let recipe = recipes.design(&front.recipe);
            let runs = match front.mode {
                CraftModeType::Ship => true,
                CraftModeType::Station => site.as_ref().is_some_and(|at| recipe.runs_at(at)),
            };
            if !runs {
                break;
            }
            let scale = speed.timing(recipe, 1, items).scale;
            let (step, ended_step) =
                run_front_step(&mut queue, recipe, items, &mut hold, budget, scale);
            budget = step;
            let Some(done) = ended_step else {
                break;
            };
            if let Some(batches) = done {
                debug!("craft queue: {} on {ship:?} crafted", recipe.id);
                ended.write(CraftJobEnded {
                    ship,
                    recipe: recipe.id.clone(),
                    end: CraftJobEndType::Crafted { batches },
                });
            }
        }
        if queue.steps.is_empty() {
            commands.entity(ship).remove::<ShipCraftQueue>();
        }
    }
}

/// Run the front step for `budget` game seconds, each batch `recipe`'s
/// current duration under the step's accepted terms. Returns the seconds
/// left over, and `Some` when the step finished and left the queue: with
/// its batch count when it was a top step.
///
/// # Panics
///
/// When the step holds less of an accepted input than a batch takes: a
/// craft takes every input at Craft, and the save check refuses a queue
/// that holds and is owed less than its batches take.
fn run_front_step(
    queue: &mut ShipCraftQueue,
    recipe: &RecipeDesign,
    items: &GameItems,
    hold: &mut ShipInventory,
    budget: f64,
    scale: f64,
) -> (f64, Option<Option<u32>>) {
    let duration = f64::from(recipe.batch_secs());
    let terms = queue.steps[0].terms.clone();
    let output = &terms.output;
    // Convert only this tick's time to work. A research change does not
    // rescale work already done or add time while a batch waits for room.
    // Work kept past a duration changed content lowered pays this batch
    // only: it does not carry into the next one.
    let mut work = f64::from(queue.steps[0].elapsed_secs).min(duration) + budget / scale;
    loop {
        let front = &mut queue.steps[0];
        if work < duration {
            front.elapsed_secs = work as f32;
            return (0.0, None);
        }
        let made = terms.count;
        let rest = made - made.min(front.owed());
        if rest > 0 && items.design(output).stack_mass_g(rest) > u64::from(hold.free_g(items)) {
            front.elapsed_secs = recipe.batch_secs();
            return (0.0, None);
        }
        work -= duration;
        for (item, count) in &terms.inputs {
            let held = front.held.get_mut(item).filter(|held| **held >= *count);
            let Some(held) = held else {
                panic!(
                    "craft queue: step {} of '{}' holds less '{item}' than a batch takes",
                    front.id, recipe.id
                );
            };
            *held -= count;
            if *held == 0 {
                front.held.remove(item);
            }
        }
        // The earliest queued taker runs first, so it is paid first.
        let mut left = made - rest;
        let mut paid = Vec::new();
        for (taker, owed) in &mut front.feeds {
            let units = left.min(*owed);
            if units > 0 {
                *owed -= units;
                left -= units;
                paid.push((*taker, units));
            }
        }
        front.done += 1;
        let finished = front.done >= front.queued;
        if rest > 0 {
            hold.add(items, output, rest);
        }
        for (taker, units) in paid {
            let taker = queue
                .steps
                .iter_mut()
                .find(|step| step.id == taker)
                .expect("craft queue: a feeding step's taker is queued after it");
            *taker.held.entry(output.clone()).or_insert(0) += units;
        }
        if finished {
            let step = queue.steps.remove(0);
            return (work * scale, Some(step.is_top().then_some(step.done)));
        }
    }
}

/// Cancel the top step a [`CraftJobCancelRequest`] names with the steps that
/// feed it, and refund what they hold to the hold. Refused, with a warning,
/// when the refund does not fit: the view disables Cancel then.
pub(crate) fn cancel_craft_step(
    request: On<CraftJobCancelRequest>,
    items: Option<Res<GameItems>>,
    mut commands: Commands,
    mut q_ship: Query<(&mut ShipCraftQueue, &mut ShipInventory)>,
    mut ended: MessageWriter<CraftJobEnded>,
) {
    let ship = request.entity;
    let Ok((mut queue, mut hold)) = q_ship.get_mut(ship) else {
        return;
    };
    let Some(top) = queue.step(request.step).filter(|step| step.is_top()) else {
        return;
    };
    let (recipe, batches) = (top.recipe.clone(), top.done);
    let items = items.expect("craft queue: a step is queued only after the item catalog loads");
    let refund = queue.refund_of(request.step);
    let mass = refund
        .iter()
        .map(|(item, count)| items.design(item).stack_mass_g(*count))
        .fold(0, u64::saturating_add);
    if mass > u64::from(hold.free_g(&items)) {
        warn!(
            "craft queue: cancel of step {} on {ship:?} refused, the refund does not fit",
            request.step
        );
        return;
    }
    let chain = queue.chain_of(request.step);
    queue.steps.retain(|step| !chain.contains(&step.id));
    for (item, count) in &refund {
        hold.add(&items, item, *count);
    }
    if queue.steps.is_empty() {
        commands.entity(ship).remove::<ShipCraftQueue>();
    }
    ended.write(CraftJobEnded {
        ship,
        recipe,
        end: CraftJobEndType::Cancelled { batches },
    });
}
