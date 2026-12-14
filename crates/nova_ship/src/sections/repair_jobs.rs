//! Recovery work on a ship: timed plate repair jobs on damaged sections and
//! pending station rebuilds of lost sections.
//!
//! [`ShipRepairJobs`] sits on a ship root and holds every job in press
//! order. The Hull pane plans a job and pushes it. A section has at most one
//! job, and a job names its section by design id ([`RepairJob::section`]).
//!
//! A plate job runs on the game clock in [`advance_ship_repair_jobs`], so the
//! TAB interface and the pause menu, which stop `Time<Virtual>`, hold it. It
//! fits one unit at the end of each rule interval by [`plan_plate_step`]:
//! it spends the repair item and restores the rule's health amount. Nothing is spent when the job starts, so a cancel,
//! a reload or a lost section never loses an unspent plate. The job stops
//! with a reason when the section is destroyed, full or the hold has no
//! plate it may take. Every end writes one [`RepairJobEnded`] for the HUD
//! notice and the pane note. A job that spent a plate queues one `Repaired`
//! report.
//!
//! A rebuild job waits for a lost section's parts. The Hull pane starts one
//! only docked at a living station, when the parts are short, and
//! rebuilds the section at once when the job's claimed parts and the live
//! station can pay; the pane runs that check, not the tick here.
//!
//! Parts stay in the hold until a job uses them. [`claim_parts`] shares the
//! hold and the craft queue's output between the jobs in press order; a
//! claim reserves nothing, so when stock or queued output goes, a job waits.
//! A rebuild job labels the top craft steps it queued with its section id
//! ([`CraftQueueStep::job`]); a cancel ([`RepairJobCancelRequest`]) removes
//! only the labeled crafts no other job claims.
//!
//! A save keeps the jobs as [`SavedRepairJob`]s, keyed by section id, never
//! by entity. A Load resumes each plate job with its elapsed time and its
//! queued and spent plates, and each rebuild job with its section's parts.
//!
//! [`plan_plate_step`]: nova_gameplay::prelude::plan_plate_step

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use nova_gameplay::prelude::{
    plan_plate_step, GameHullRepairs, GameItems, GameRecipes, Health, IntegrityDisabledMarker,
    ItemDesignId, PlateRepairRefusalType, SectionMarker, ShipInventory, ShipInventoryReport,
    ShipInventoryReports, SpaceshipRootMarker,
};

use super::prelude::{CraftQueueStep, ShipCraftQueue};

/// The recovery jobs, their claims, tick, cancel and end.
pub mod prelude {
    pub use super::{
        advance_ship_repair_jobs, claim_parts, plan_rebuild_cancel, resolve_repair_rule, JobClaim,
        RebuildCancel, RebuildCancelRefusal, RepairJob, RepairJobCancelRequest, RepairJobEndType,
        RepairJobEnded, RepairJobSystems, RepairWorkType, SavedRepairJob, SavedRepairWorkType,
        ShipRepairJobs,
    };
}

/// The recovery jobs of a ship, in press order, on its root.
///
/// Inserted by the Hull pane with the first job. A section has at most one
/// job: [`ShipRepairJobs::push`] refuses a second.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[reflect(Component)]
pub struct ShipRepairJobs(pub Vec<RepairJob>);

/// One recovery job.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub struct RepairJob {
    /// The design id of the section: the job's identity, the save key and
    /// the label of the craft steps it queued.
    pub section: String,
    /// Pane code of the section (`HULL-3`), for the pane, the HUD and the
    /// reports.
    pub code: String,
    /// What the job does.
    pub work: RepairWorkType,
}

/// Resolves the item, health and seconds per unit for a section prototype.
///
/// # Panics
///
/// A section must have an authored repair rule before it can be queued.
pub fn resolve_repair_rule(
    section_id: &str,
    hull_repairs: Option<&GameHullRepairs>,
) -> (ItemDesignId, f32, f32) {
    let rule = hull_repairs
        .and_then(|rules| rules.resolve(section_id))
        .unwrap_or_else(|| panic!("no hull repair rule for '{section_id}'"));
    (
        rule.item.as_str().into(),
        rule.health as f32,
        rule.duration_secs as f32,
    )
}

/// What a [`RepairJob`] does.
#[derive(Clone, Debug, PartialEq, Reflect)]
pub enum RepairWorkType {
    /// Fit `queued` units of the repair item to the live section.
    Plates {
        /// The live section, a child of the ship root. Runtime only: a Load
        /// resolves it from [`RepairJob::section`].
        entity: Entity,
        /// Item consumed per step.
        item: ItemDesignId,
        /// Health restored per step.
        health: f32,
        /// Seconds per step.
        duration_secs: f32,
        /// Plates the player queued; above zero.
        queued: u32,
        /// Plates fitted so far.
        spent: u32,
        /// Game seconds run in the current interval.
        elapsed_secs: f32,
    },
    /// Rebuild the lost section docked at a living station once the
    /// job's parts are held.
    Rebuild {
        /// The section's build parts, copied from the ship's design at the
        /// press and at a Load. Runtime only.
        parts: BTreeMap<ItemDesignId, u32>,
    },
}

impl RepairJob {
    /// A plate job fitting `queued` plates to the live section `entity`
    /// with design id `section`, coded `code`.
    pub fn plates(
        section: String,
        entity: Entity,
        code: String,
        queued: u32,
        rule: (ItemDesignId, f32, f32),
    ) -> Self {
        let (item, health, duration_secs) = rule;
        Self {
            section,
            code,
            work: RepairWorkType::Plates {
                entity,
                item,
                health,
                duration_secs,
                queued,
                spent: 0,
                elapsed_secs: 0.0,
            },
        }
    }

    /// A rebuild job of lost section `section`, coded `code`, that needs
    /// `parts`.
    pub fn rebuild(section: String, code: String, parts: BTreeMap<ItemDesignId, u32>) -> Self {
        Self {
            section,
            code,
            work: RepairWorkType::Rebuild { parts },
        }
    }

    /// The live section a plate job works on; `None` for a rebuild job.
    pub fn entity(&self) -> Option<Entity> {
        match &self.work {
            RepairWorkType::Plates { entity, .. } => Some(*entity),
            RepairWorkType::Rebuild { .. } => None,
        }
    }

    /// The parts the job still needs: the plates a plate job has still to
    /// fit, or a rebuild job's parts.
    pub fn needs(&self) -> BTreeMap<ItemDesignId, u32> {
        match &self.work {
            RepairWorkType::Plates {
                item,
                queued,
                spent,
                ..
            } => {
                let left = queued.saturating_sub(*spent);
                if left == 0 {
                    BTreeMap::new()
                } else {
                    BTreeMap::from([(item.clone(), left)])
                }
            }
            RepairWorkType::Rebuild { parts } => parts.clone(),
        }
    }

    /// The share of the whole job done, in `[0, 1]`. A rebuild job is
    /// instant once it runs, so it shows none.
    pub fn progress(&self) -> f32 {
        match &self.work {
            RepairWorkType::Plates {
                queued,
                spent,
                elapsed_secs,
                duration_secs,
                ..
            } => {
                let done = *spent as f32 + elapsed_secs / duration_secs;
                (done / (*queued).max(1) as f32).clamp(0.0, 1.0)
            }
            RepairWorkType::Rebuild { .. } => 0.0,
        }
    }

    /// Game seconds left if nothing stops a plate job, never below zero;
    /// `None` for a rebuild job, which runs no clock.
    pub fn remaining_secs(&self) -> Option<f32> {
        match &self.work {
            RepairWorkType::Plates {
                queued,
                spent,
                elapsed_secs,
                duration_secs,
                ..
            } => {
                Some((queued.saturating_sub(*spent) as f32 * duration_secs - elapsed_secs).max(0.0))
            }
            RepairWorkType::Rebuild { .. } => None,
        }
    }
}

impl ShipRepairJobs {
    /// The job on section `section`, if one runs.
    pub fn get(&self, section: &str) -> Option<&RepairJob> {
        self.0.iter().find(|job| job.section == section)
    }

    /// Start `job` behind the jobs already pressed.
    ///
    /// # Panics
    ///
    /// When a job already runs on the same section: the pane plans a job
    /// only for a section with none.
    pub fn push(&mut self, job: RepairJob) {
        assert!(
            self.get(&job.section).is_none(),
            "ShipRepairJobs: {} already has a job",
            job.code
        );
        self.0.push(job);
    }

    /// The units each job claims from the hold `own`, in job order: each job
    /// in press order takes what it still needs of what the jobs before it
    /// left.
    pub fn held_claims(&self, own: &ShipInventory) -> Vec<BTreeMap<ItemDesignId, u32>> {
        let mut left: BTreeMap<ItemDesignId, u32> = own
            .stacks()
            .map(|(item, count)| (item.clone(), count))
            .collect();
        self.0
            .iter()
            .map(|job| take_held(&mut left, &job.needs()))
            .collect()
    }

    /// What the hold `own` has left for anything that is not a job: `own`
    /// less every job's held claim ([`Self::held_claims`]).
    pub fn free_hold(&self, own: &ShipInventory) -> ShipInventory {
        let mut free = own.clone();
        for claim in self.held_claims(own) {
            for (item, count) in claim {
                free.remove(&item, count);
            }
        }
        free
    }
}

/// Take from `left` up to each count of `needs`, and return what was taken.
fn take_held(
    left: &mut BTreeMap<ItemDesignId, u32>,
    needs: &BTreeMap<ItemDesignId, u32>,
) -> BTreeMap<ItemDesignId, u32> {
    let mut taken = BTreeMap::new();
    for (item, &need) in needs {
        let Some(stock) = left.get_mut(item) else {
            continue;
        };
        let units = need.min(*stock);
        if units > 0 {
            *stock -= units;
            taken.insert(item.clone(), units);
        }
    }
    taken
}

/// What one job claims of the hold and the craft queue: see
/// [`claim_parts`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JobClaim {
    /// Units held in the hold.
    pub held: BTreeMap<ItemDesignId, u32>,
    /// Units of queued output, by step id, each with the units claimed: the
    /// exact steps the job relies on.
    pub steps: Vec<(u32, u32)>,
    /// Units neither held nor queued for the job.
    pub short: BTreeMap<ItemDesignId, u32>,
}

/// Share the hold `own` and the unowed output of `queue` between `jobs`, in
/// press order.
///
/// Each job takes, per part it needs: held units first, then the output of
/// the top steps labeled with its own section, then any other step's output,
/// both in run order. A step's claimable output is what its unfinished
/// batches make less what it owes the steps it feeds. With `last` set, the
/// steps labeled `last` rank after every other step: a cancel of job `last`
/// learns which of its crafts the other jobs still need. Nothing is stored:
/// the claims are read again whenever the hold or the queue changes.
///
/// # Panics
///
/// When a step names a recipe `recipes` lacks: the save check and the craft
/// planner take only loaded recipes.
pub fn claim_parts(
    jobs: &ShipRepairJobs,
    own: &ShipInventory,
    queue: Option<&ShipCraftQueue>,
    recipes: &GameRecipes,
    last: Option<&str>,
) -> Vec<JobClaim> {
    let steps = queue.map_or(&[][..], |queue| queue.steps.as_slice());
    let mut output: BTreeMap<u32, u32> = steps
        .iter()
        .map(|step| (step.id, step.unowed_output(recipes)))
        .collect();
    let made = |step: &CraftQueueStep| recipes.design(&step.recipe).output_item().clone();
    let mut held = own
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect();
    let mut claims = Vec::with_capacity(jobs.0.len());
    for job in &jobs.0 {
        let needs = job.needs();
        let mut claim = JobClaim {
            held: take_held(&mut held, &needs),
            ..JobClaim::default()
        };
        let own_tops = steps
            .iter()
            .filter(|step| step.job.as_deref() == Some(job.section.as_str()));
        let others = steps.iter().filter(|step| {
            let label = step.job.as_deref();
            label != Some(job.section.as_str()) && (last.is_none() || label != last)
        });
        let lasts = steps
            .iter()
            .filter(|step| last.is_some() && step.job.as_deref() == last);
        let mut wants: BTreeMap<ItemDesignId, u32> = needs
            .iter()
            .map(|(item, need)| {
                let got = claim.held.get(item).copied().unwrap_or(0);
                (item.clone(), need - got)
            })
            .filter(|(_, want)| *want > 0)
            .collect();
        for step in own_tops.chain(others).chain(lasts) {
            let item = made(step);
            let Some(want) = wants.get_mut(&item).filter(|want| **want > 0) else {
                continue;
            };
            let free = output.get_mut(&step.id).expect("every step has an output");
            let units = (*want).min(*free);
            if units > 0 {
                *want -= units;
                *free -= units;
                claim.steps.push((step.id, units));
            }
        }
        claim.short = wants.into_iter().filter(|(_, want)| *want > 0).collect();
        claims.push(claim);
    }
    claims
}

/// A [`RepairJob`] as a save keeps it, keyed by its section's design id.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct SavedRepairJob {
    /// See [`RepairJob::section`].
    pub section: String,
    /// Pane code of the section.
    pub code: String,
    /// What the job does.
    pub work: SavedRepairWorkType,
}

/// What a [`SavedRepairJob`] does: [`RepairWorkType`] without its runtime
/// fields.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub enum SavedRepairWorkType {
    /// See [`RepairWorkType::Plates`].
    Plates {
        /// Plates the player queued.
        queued: u32,
        /// Plates fitted so far.
        spent: u32,
        /// Game seconds run in the current interval.
        elapsed_secs: f32,
    },
    /// See [`RepairWorkType::Rebuild`].
    Rebuild,
}

impl SavedRepairJob {
    /// `job` as a save keeps it. `None` for a plate job whose section entity
    /// `alive` says is gone: the next tick would end it as destroyed, and
    /// every plate it fitted was taken and reported already.
    pub fn save(job: &RepairJob, alive: impl Fn(Entity) -> bool) -> Option<Self> {
        let work = match &job.work {
            RepairWorkType::Plates {
                entity,
                queued,
                spent,
                elapsed_secs,
                ..
            } => {
                if !alive(*entity) {
                    return None;
                }
                SavedRepairWorkType::Plates {
                    queued: *queued,
                    spent: *spent,
                    elapsed_secs: *elapsed_secs,
                }
            }
            RepairWorkType::Rebuild { .. } => SavedRepairWorkType::Rebuild,
        };
        Some(Self {
            section: job.section.clone(),
            code: job.code.clone(),
            work,
        })
    }

    /// The running job again, with `section` giving the thawed entity of a
    /// plate job's section and `parts` the build parts of a rebuild job's
    /// section, from the ship's design. `rule` resolves the current repair rule.
    ///
    /// # Panics
    ///
    /// When `section` has no entity for a plate job's section, or `parts`
    /// none for a rebuild job's: the save check refuses a plate job on a
    /// section the ship did not keep and any job on a section its design
    /// lacks.
    pub fn restore(
        self,
        section: impl Fn(&str) -> Option<Entity>,
        parts: impl Fn(&str) -> Option<BTreeMap<ItemDesignId, u32>>,
        rule: impl Fn(&str) -> (ItemDesignId, f32, f32),
    ) -> RepairJob {
        let work = match self.work {
            SavedRepairWorkType::Plates {
                queued,
                spent,
                elapsed_secs,
            } => {
                let (item, health, duration_secs) = rule(&self.section);
                RepairWorkType::Plates {
                    item,
                    health,
                    duration_secs,
                    entity: section(&self.section).unwrap_or_else(|| {
                        panic!(
                            "SavedRepairJob::restore: plate job {} names section '{}' the thawed \
                         ship lacks",
                            self.code, self.section
                        )
                    }),
                    queued,
                    spent,
                    elapsed_secs,
                }
            }
            SavedRepairWorkType::Rebuild => RepairWorkType::Rebuild {
                parts: parts(&self.section).unwrap_or_else(|| {
                    panic!(
                        "SavedRepairJob::restore: rebuild job {} names section '{}' the design \
                         lacks",
                        self.code, self.section
                    )
                }),
            },
        };
        RepairJob {
            section: self.section,
            code: self.code,
            work,
        }
    }
}

/// Asks to cancel the job on section `section` of ship `entity`. Plates a
/// plate job already fitted stay fitted and are reported; nothing else is
/// spent. A rebuild job's cancel removes the crafts it labeled that no other
/// job claims ([`cancel_repair_job`]). A section with no job does nothing.
#[derive(EntityEvent, Clone, Debug)]
pub struct RepairJobCancelRequest {
    /// The ship root.
    pub entity: Entity,
    /// The design id of the section whose job to cancel.
    pub section: String,
}

/// One plate job ended on ship `ship`.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct RepairJobEnded {
    /// The ship root.
    pub ship: Entity,
    /// Pane code of the section (`HULL-3`).
    pub code: String,
    /// How the job ended.
    pub end: RepairJobEndType,
}

/// How a plate [`RepairJob`] ended.
#[derive(Clone, Debug, PartialEq)]
pub enum RepairJobEndType {
    /// A plate job fitted every queued plate.
    Repaired {
        /// Plates fitted.
        plates: u32,
    },
    /// A plate job stopped early.
    RepairStopped {
        /// Plates fitted before the stop.
        plates: u32,
        /// Why it stopped.
        reason: PlateRepairRefusalType,
    },
    /// The player cancelled the job.
    Cancelled {
        /// Plates fitted before the cancel.
        plates: u32,
    },
}

/// System set for the repair job tick, in `Update`. Runs on the game clock;
/// a pane that starts a job may run before or after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct RepairJobSystems;

/// Queue the `Repaired` report of a plate job that fitted `plates` plates
/// to section `code`; nothing for none.
fn report_plates(reports: &mut ShipInventoryReports, code: &str, item: &ItemDesignId, plates: u32) {
    if plates == 0 {
        return;
    }
    reports.0.push(ShipInventoryReport::Repaired {
        section: code.to_string(),
        item: item.clone(),
        count: plates,
    });
}

/// Run every ship's plate jobs for this frame's game time.
///
/// A plate job ends as destroyed as soon as its section is gone, is no
/// longer a section of the ship, is disabled or is at zero Health. At the end
/// of each interval it takes one [`plan_plate_step`] step, from the plates
/// the rebuild jobs pressed before it do not claim. See the module docs for
/// what each end does. Rebuild jobs do not tick here.
pub fn advance_ship_repair_jobs(
    time: Res<Time>,
    mut q_ship: Query<
        (
            Entity,
            &mut ShipRepairJobs,
            &mut ShipInventory,
            &mut ShipInventoryReports,
        ),
        With<SpaceshipRootMarker>,
    >,
    mut q_health: Query<(&ChildOf, &mut Health, Has<IntegrityDisabledMarker>), With<SectionMarker>>,
    mut ended: MessageWriter<RepairJobEnded>,
) {
    let dt = time.delta_secs();
    for (ship, mut jobs, mut own, mut reports) in &mut q_ship {
        if jobs.0.is_empty() {
            continue;
        }
        let mut index = 0;
        // Plates the rebuild jobs before `index` claim.
        let mut rebuild_parts = BTreeMap::<ItemDesignId, u32>::new();
        while index < jobs.0.len() {
            if matches!(jobs.0[index].work, RepairWorkType::Rebuild { .. }) {
                for (item, count) in &jobs.held_claims(&own)[index] {
                    *rebuild_parts.entry(item.clone()).or_default() += count;
                }
                index += 1;
                continue;
            }
            let job = &mut jobs.0[index];
            let RepairWorkType::Plates {
                entity,
                item,
                health: repair_health,
                duration_secs,
                queued,
                spent,
                elapsed_secs,
            } = &mut job.work
            else {
                unreachable!("a rebuild job was skipped above");
            };
            let end = match q_health.get_mut(*entity) {
                Ok((child, mut health, disabled))
                    if child.parent() == ship && !disabled && health.current > 0.0 =>
                {
                    *elapsed_secs += dt;
                    if *elapsed_secs < *duration_secs {
                        None
                    } else {
                        *elapsed_secs -= *duration_secs;
                        let free = own
                            .count(item)
                            .saturating_sub(rebuild_parts.get(item).copied().unwrap_or(0));
                        match plan_plate_step(Some(&health), disabled, free, *repair_health) {
                            Ok(current) => {
                                own.remove(item, 1);
                                health.current = current;
                                *spent += 1;
                                (*spent >= *queued)
                                    .then_some(RepairJobEndType::Repaired { plates: *spent })
                            }
                            Err(reason) => Some(RepairJobEndType::RepairStopped {
                                plates: *spent,
                                reason,
                            }),
                        }
                    }
                }
                _ => Some(RepairJobEndType::RepairStopped {
                    plates: *spent,
                    reason: PlateRepairRefusalType::Destroyed,
                }),
            };
            let Some(end) = end else {
                index += 1;
                continue;
            };
            let job = jobs.0.remove(index);
            if let RepairJobEndType::Repaired { plates }
            | RepairJobEndType::RepairStopped { plates, .. } = end
            {
                let RepairWorkType::Plates { item, .. } = &job.work else {
                    unreachable!("only plate jobs tick")
                };
                report_plates(&mut reports, &job.code, item, plates);
            }
            debug!("repair job: {} on {ship:?} ended: {end:?}", job.code);
            ended.write(RepairJobEnded {
                ship,
                code: job.code,
                end,
            });
        }
    }
}

/// The ids of the top steps labeled `section`, grouped so that two tops
/// sharing a feeding step stand in one group, each group in run order.
fn labeled_groups(queue: &ShipCraftQueue, section: &str) -> Vec<Vec<u32>> {
    let mut groups: Vec<(BTreeSet<u32>, Vec<u32>)> = Vec::new();
    for step in &queue.steps {
        if step.job.as_deref() != Some(section) {
            continue;
        }
        let chain = queue.chain_of(step.id);
        let joined: Vec<usize> = groups
            .iter()
            .enumerate()
            .filter(|(_, (steps, _))| !steps.is_disjoint(&chain))
            .map(|(index, _)| index)
            .collect();
        let mut merged = (chain, vec![step.id]);
        for index in joined.into_iter().rev() {
            let (steps, tops) = groups.remove(index);
            merged.0.extend(steps);
            merged.1.extend(tops);
        }
        merged.1.sort_unstable();
        groups.push(merged);
    }
    groups.into_iter().map(|(_, tops)| tops).collect()
}

/// What cancelling a rebuild job does, as [`plan_rebuild_cancel`] planned
/// it; [`RebuildCancel::apply`] does it.
#[derive(Clone, Debug, PartialEq)]
pub struct RebuildCancel {
    /// The job's section.
    section: String,
    /// The steps that leave the queue.
    removed: BTreeSet<u32>,
    /// The top steps that stay, each with the section of the job that now
    /// claims it.
    relabel: Vec<(u32, String)>,
    /// The items the removed steps hold, back to the hold.
    refund: BTreeMap<ItemDesignId, u32>,
}

/// Why a rebuild job's cancel is refused: its refund of `need_g` grams does
/// not fit the `free_g` grams the hold has free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RebuildCancelRefusal {
    /// Grams the hold has free.
    pub free_g: u32,
    /// Grams the refund weighs.
    pub need_g: u64,
}

/// Plan the cancel of the rebuild job on `section` of `jobs`, with the ship's
/// `hold` and craft `queue`.
///
/// Its labeled crafts go group by group, a group being tops that share a
/// feeding step: a group no other job claims (by [`claim_parts`] with the
/// job's own steps ranked last) leaves the queue with its feeders, and every
/// item they hold returns to the hold, never credits. A group another job
/// claims stays, relabeled to the first job that claims it. Crafts with no
/// label are never removed. Refused when the refund does not fit the hold.
///
/// # Panics
///
/// When `jobs` has no rebuild job on `section`.
pub fn plan_rebuild_cancel(
    jobs: &ShipRepairJobs,
    section: &str,
    hold: &ShipInventory,
    queue: Option<&ShipCraftQueue>,
    items: &GameItems,
    recipes: &GameRecipes,
) -> Result<RebuildCancel, RebuildCancelRefusal> {
    let index = jobs
        .0
        .iter()
        .position(|job| {
            job.section == section && matches!(job.work, RepairWorkType::Rebuild { .. })
        })
        .unwrap_or_else(|| panic!("plan_rebuild_cancel: no rebuild job on '{section}'"));
    let mut cancel = RebuildCancel {
        section: section.to_string(),
        removed: BTreeSet::new(),
        relabel: Vec::new(),
        refund: BTreeMap::new(),
    };
    let Some(queue) = queue else {
        return Ok(cancel);
    };
    let mut others = jobs.clone();
    others.0.remove(index);
    let claims = claim_parts(&others, hold, Some(queue), recipes, Some(section));
    let claimant = |top: u32| {
        others
            .0
            .iter()
            .zip(&claims)
            .find(|(_, claim)| claim.steps.iter().any(|(step, _)| *step == top))
            .map(|(job, _)| job.section.clone())
    };
    for tops in labeled_groups(queue, section) {
        match tops.iter().find_map(|top| claimant(*top)) {
            Some(owner) => cancel
                .relabel
                .extend(tops.into_iter().map(|top| (top, owner.clone()))),
            None => {
                for top in tops {
                    cancel.removed.extend(queue.chain_of(top));
                }
            }
        }
    }
    for step in queue
        .steps
        .iter()
        .filter(|step| cancel.removed.contains(&step.id))
    {
        for (item, count) in &step.held {
            *cancel.refund.entry(item.clone()).or_insert(0) += count;
        }
    }
    let need_g: u64 = cancel
        .refund
        .iter()
        .map(|(item, count)| items.design(item).stack_mass_g(*count))
        .sum();
    let free_g = hold.free_g(items);
    if need_g > u64::from(free_g) {
        return Err(RebuildCancelRefusal { free_g, need_g });
    }
    Ok(cancel)
}

impl RebuildCancel {
    /// End the job, drop and relabel its crafts and refund the held items,
    /// on the ship whose `jobs`, `hold` and `queue` it was planned from.
    /// Returns whether the queue is left empty.
    ///
    /// # Panics
    ///
    /// When `jobs` no longer has the job: apply a plan in the step that made
    /// it.
    pub fn apply(
        self,
        jobs: &mut ShipRepairJobs,
        hold: &mut ShipInventory,
        queue: Option<&mut ShipCraftQueue>,
        items: &GameItems,
    ) -> bool {
        let index = jobs
            .0
            .iter()
            .position(|job| job.section == self.section)
            .unwrap_or_else(|| panic!("RebuildCancel::apply: no job on '{}'", self.section));
        jobs.0.remove(index);
        let Some(queue) = queue else {
            return true;
        };
        queue.steps.retain(|step| !self.removed.contains(&step.id));
        for (top, owner) in self.relabel {
            if let Some(step) = queue.steps.iter_mut().find(|step| step.id == top) {
                step.job = Some(owner);
            }
        }
        for (item, count) in &self.refund {
            hold.add(items, item, *count);
        }
        queue.steps.is_empty()
    }
}

/// Cancel the job a [`RepairJobCancelRequest`] names.
///
/// A plate job reports the plates it fitted and ends as cancelled. A rebuild
/// job ends with no report, as [`plan_rebuild_cancel`] plans; refused, with
/// a warning, when the refund does not fit the hold.
///
/// # Panics
///
/// On a rebuild job's cancel before the item and recipe catalogs loaded: a
/// rebuild job is started only after both.
pub(crate) fn cancel_repair_job(
    request: On<RepairJobCancelRequest>,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    mut commands: Commands,
    mut q_ship: Query<(
        &mut ShipRepairJobs,
        &mut ShipInventoryReports,
        &mut ShipInventory,
        Option<&mut ShipCraftQueue>,
    )>,
    mut ended: MessageWriter<RepairJobEnded>,
) {
    let ship = request.entity;
    let Ok((mut jobs, mut reports, mut hold, mut queue)) = q_ship.get_mut(ship) else {
        return;
    };
    let Some(index) = jobs.0.iter().position(|job| job.section == request.section) else {
        return;
    };
    match &jobs.0[index].work {
        RepairWorkType::Plates { item, spent, .. } => {
            report_plates(&mut reports, &jobs.0[index].code, item, *spent);
            let plates = *spent;
            let job = jobs.0.remove(index);
            ended.write(RepairJobEnded {
                ship,
                code: job.code,
                end: RepairJobEndType::Cancelled { plates },
            });
        }
        RepairWorkType::Rebuild { .. } => {
            let items = items.expect("a rebuild job starts after the item catalog loads");
            let recipes = recipes.expect("a rebuild job starts after the recipe catalog loads");
            let planned = plan_rebuild_cancel(
                &jobs,
                &request.section,
                &hold,
                queue.as_deref(),
                &items,
                &recipes,
            );
            match planned {
                Ok(cancel) => {
                    let had_queue = queue.is_some();
                    let empty = cancel.apply(&mut jobs, &mut hold, queue.as_deref_mut(), &items);
                    if had_queue && empty {
                        commands.entity(ship).remove::<ShipCraftQueue>();
                    }
                }
                Err(refusal) => warn!(
                    "repair job: cancel of rebuild {} on {ship:?} refused, the refund does not \
                     fit: {refusal:?}",
                    request.section
                ),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{ecs::message::Messages, time::TimeUpdateStrategy};
    use nova_gameplay::test_support::test_items;

    use super::*;

    const HULL_PLATE_HEALTH: f32 = 20.0;
    const PLATE_REPAIR_SECS: f32 = 4.0;

    fn fixture_rule() -> (ItemDesignId, f32, f32) {
        (
            "base/HullPlate".into(),
            HULL_PLATE_HEALTH,
            PLATE_REPAIR_SECS,
        )
    }

    /// A ship with one hull section at `current` of 100 HP and `plates` in
    /// its hold, its clock stepping one plate interval per frame, after the
    /// warm-up frame whose delta is zero.
    fn plate_app(current: f32, plates: u32) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            PLATE_REPAIR_SECS,
        )));
        // The virtual clock clamps a frame to 0.25 s by default.
        app.world_mut()
            .resource_mut::<Time<Virtual>>()
            .set_max_delta(Duration::from_secs(60));
        app.add_message::<RepairJobEnded>();
        app.add_observer(cancel_repair_job);
        app.add_systems(Update, advance_ship_repair_jobs);
        let items = test_items();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                ShipInventory::new(
                    &items,
                    1_000_000,
                    [(ItemDesignId::from("base/HullPlate"), plates)],
                ),
            ))
            .id();
        let section = app
            .world_mut()
            .spawn((
                SectionMarker,
                Health {
                    current,
                    max: 100.0,
                },
                ChildOf(ship),
            ))
            .id();
        app.update();
        (app, ship, section)
    }

    fn health(app: &App, section: Entity) -> f32 {
        app.world().get::<Health>(section).unwrap().current
    }

    fn plates(app: &App, ship: Entity) -> u32 {
        app.world()
            .get::<ShipInventory>(ship)
            .unwrap()
            .count(&ItemDesignId::from("base/HullPlate"))
    }

    fn ends(app: &mut App) -> Vec<RepairJobEndType> {
        app.world_mut()
            .resource_mut::<Messages<RepairJobEnded>>()
            .drain()
            .map(|ended| ended.end)
            .collect()
    }

    fn repaired_reports(app: &App, ship: Entity) -> Vec<u32> {
        app.world()
            .get::<ShipInventoryReports>(ship)
            .unwrap()
            .0
            .iter()
            .filter_map(|report| match report {
                ShipInventoryReport::Repaired { count, .. } => Some(*count),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_authored_rule_sets_the_items_health_and_interval_of_a_job() {
        use nova_lang::ast::{HullRepairDecl, IdPattern, SlashId};

        let target = IdPattern::Namespace("parts".into());
        let rules = GameHullRepairs(BTreeMap::from([(
            target.clone(),
            HullRepairDecl {
                target,
                item: SlashId::new("parts/patch"),
                health: 13.0,
                duration_secs: 2.0 * f64::from(PLATE_REPAIR_SECS),
                span: default(),
            },
        )]));
        let rule = resolve_repair_rule("parts/drive", Some(&rules));
        let patch = ItemDesignId::from("parts/patch");
        assert_eq!(rule, (patch.clone(), 13.0, 2.0 * PLATE_REPAIR_SECS));
        assert!(rules.resolve("legacy_hull").is_none());

        let (mut app, ship, section) = plate_app(30.0, 1);
        let mut design = test_items()
            .design(&ItemDesignId::from("base/HullPlate"))
            .clone();
        let legacy = design.clone();
        design.id = patch.clone();
        let items = GameItems::new([design, legacy]);
        app.world_mut()
            .get_mut::<ShipInventory>(ship)
            .unwrap()
            .add(&items, &patch, 1);
        let job = RepairJob::plates("drive_slot".into(), section, "DRIVE-1".into(), 1, rule);
        assert_eq!(job.needs(), BTreeMap::from([(patch.clone(), 1)]));
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipRepairJobs(vec![job]));

        app.update();
        assert_eq!(health(&app, section), 30.0);
        app.update();
        assert_eq!(health(&app, section), 43.0);
        assert_eq!(
            app.world()
                .get::<ShipInventory>(ship)
                .unwrap()
                .count(&patch),
            0
        );
        assert_eq!(plates(&app, ship), 1);
        assert!(app.world().get::<ShipInventoryReports>(ship).unwrap().0.iter().any(|report| matches!(report, ShipInventoryReport::Repaired { item, count: 1, .. } if item == &patch)));
    }

    /// Each interval fits exactly one plate: one plate leaves the hold and
    /// the section gains one plate's Health. Nothing is spent at the start,
    /// and the job ends with one report of every plate it fitted.
    #[test]
    fn a_plate_job_fits_one_plate_per_interval_and_reports_them_at_the_end() {
        let (mut app, ship, section) = plate_app(30.0, 5);
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipRepairJobs(vec![RepairJob::plates(
                "hull_1".into(),
                section,
                "HULL-1".into(),
                3,
                fixture_rule(),
            )]));
        assert_eq!(plates(&app, ship), 5, "a queued job spends nothing");

        for step in 1..=3u32 {
            app.update();
            assert_eq!(
                health(&app, section),
                30.0 + HULL_PLATE_HEALTH * step as f32
            );
            assert_eq!(plates(&app, ship), 5 - step);
        }
        assert!(app
            .world()
            .get::<ShipRepairJobs>(ship)
            .unwrap()
            .0
            .is_empty());
        assert_eq!(
            ends(&mut app),
            vec![RepairJobEndType::Repaired { plates: 3 }]
        );
        assert_eq!(repaired_reports(&app, ship), vec![3]);

        app.update();
        assert_eq!(
            health(&app, section),
            90.0,
            "an ended job fits nothing more"
        );
    }

    /// The TAB interface and the pause menu stop `Time<Virtual>`; a job
    /// holds while they do and goes on when the clock runs again.
    #[test]
    fn a_plate_job_does_not_progress_while_the_clocks_are_frozen() {
        let (mut app, ship, section) = plate_app(30.0, 5);
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipRepairJobs(vec![RepairJob::plates(
                "hull_1".into(),
                section,
                "HULL-1".into(),
                2,
                fixture_rule(),
            )]));
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(health(&app, section), 30.0);
        assert_eq!(plates(&app, ship), 5);
        assert_eq!(
            app.world().get::<ShipRepairJobs>(ship).unwrap().0[0].progress(),
            0.0
        );

        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        app.update();
        assert_eq!(health(&app, section), 50.0);
        assert_eq!(plates(&app, ship), 4);
    }

    /// A hold that runs dry stops the job at the next interval with the plates
    /// it fitted reported; a destroyed section stops it at once.
    #[test]
    fn a_plate_job_stops_on_an_empty_hold_or_a_destroyed_section() {
        let (mut app, ship, section) = plate_app(30.0, 1);
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipRepairJobs(vec![RepairJob::plates(
                "hull_1".into(),
                section,
                "HULL-1".into(),
                3,
                fixture_rule(),
            )]));
        app.update();
        app.update();
        assert_eq!(health(&app, section), 50.0);
        assert_eq!(
            ends(&mut app),
            vec![RepairJobEndType::RepairStopped {
                plates: 1,
                reason: PlateRepairRefusalType::NoPlates,
            }]
        );
        assert_eq!(repaired_reports(&app, ship), vec![1]);

        let (mut app, ship, section) = plate_app(30.0, 5);
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipRepairJobs(vec![RepairJob::plates(
                "hull_1".into(),
                section,
                "HULL-1".into(),
                3,
                fixture_rule(),
            )]));
        app.world_mut().despawn(section);
        app.update();
        assert_eq!(
            ends(&mut app),
            vec![RepairJobEndType::RepairStopped {
                plates: 0,
                reason: PlateRepairRefusalType::Destroyed,
            }]
        );
        assert_eq!(plates(&app, ship), 5);
        assert!(repaired_reports(&app, ship).is_empty());
    }

    /// A cancel ends the job it keys and no other; the plates that job fitted
    /// stay fitted and are reported, and it spends no more.
    #[test]
    fn a_cancelled_plate_job_keeps_the_fitted_plates_and_spends_no_more() {
        let (mut app, ship, section) = plate_app(30.0, 5);
        let health_30 = Health {
            current: 30.0,
            max: 100.0,
        };
        let other = app
            .world_mut()
            .spawn((SectionMarker, health_30, ChildOf(ship)))
            .id();
        // The other job is first, so the cancel cannot pass by position.
        app.world_mut().entity_mut(ship).insert(ShipRepairJobs(vec![
            RepairJob::plates("hull_2".into(), other, "HULL-2".into(), 3, fixture_rule()),
            RepairJob::plates("hull_1".into(), section, "HULL-1".into(), 3, fixture_rule()),
        ]));
        app.update();
        app.world_mut().trigger(RepairJobCancelRequest {
            entity: ship,
            section: "hull_1".into(),
        });
        let jobs = app.world().get::<ShipRepairJobs>(ship).unwrap();
        let keys: Vec<&str> = jobs.0.iter().map(|job| job.section.as_str()).collect();
        assert_eq!(keys, vec!["hull_2"]);
        app.update();
        assert_eq!(health(&app, section), 50.0);
        assert_eq!(health(&app, other), 70.0, "the other job goes on");
        assert_eq!(plates(&app, ship), 2);
        assert_eq!(
            ends(&mut app),
            vec![RepairJobEndType::Cancelled { plates: 1 }]
        );
        assert_eq!(repaired_reports(&app, ship), vec![1]);
    }

    /// Plates a plate job has still to fit are not free for a new job.
    #[test]
    fn running_jobs_hold_back_their_plates_from_a_new_job() {
        let items = test_items();
        let own = ShipInventory::new(
            &items,
            1_000_000,
            [
                (ItemDesignId::from("base/HullPlate"), 4),
                (ItemDesignId::from("base/Panel"), 3),
            ],
        );
        let mut plate_job = RepairJob::plates(
            "hull_1".into(),
            Entity::PLACEHOLDER,
            "HULL-1".into(),
            3,
            fixture_rule(),
        );
        let RepairWorkType::Plates { spent, .. } = &mut plate_job.work else {
            unreachable!("a plate job");
        };
        *spent = 1;
        let free = ShipRepairJobs(vec![plate_job]).free_hold(&own);
        assert_eq!(free.count(&ItemDesignId::from("base/HullPlate")), 2);
        assert_eq!(free.count(&ItemDesignId::from("base/Panel")), 3);
    }
}
