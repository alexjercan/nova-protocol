//! The Sections view's In progress panel: the one shared craft queue at the
//! foot of the side column, under the detail, with the player ship's repair
//! jobs in the same table. It shows whether a section is picked or not, and
//! only while a step or a job is in it.
//!
//! The rows, top to bottom: every craft step no job owns, in run order, as
//! the Inventory pane draws them (`crate::craft::spawn_step_row`); then each
//! job of [`ShipRepairJobs`] in press order, its section's family icon, code
//! and work (`Repair` or `Rebuild`), each followed by the steps its Rebuild
//! queued, one level deeper. A step belongs to a job by its label, or by the
//! labeled step it feeds. A plate job's count is the plates fitted of those
//! queued and its time-left bar fills and counts down on the game clock; a
//! rebuild job runs no clock, its count is empty and its bar stays empty and
//! muted with no time. The head is the Inventory
//! pane's, with Done in for the craft steps, and the title alone while only
//! jobs run.
//!
//! Cancel keeps each owner's rule: a step's Cancel is the Inventory pane's
//! ([`CraftJobCancelRequest`], on the steps the player or a job asked for),
//! a job's raises a [`RepairJobCancelRequest`]. The jobs live in `nova_ship`
//! ([`ShipRepairJobs`]); a plate job runs on the game clock, so the TAB
//! interface that shows this table holds it.
//!
//! Touch this module when changing what the Sections view's queue shows or
//! how it cancels a job.

use std::collections::BTreeMap;

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};

use super::{
    scene::{HullRuntime, HullViewType},
    sections::{HullSubjectType, HullViewSubject, SectionCode},
};
use crate::{
    craft::{
        player_site, queue_view, spawn_job_head, spawn_step_row, PlayerCraftQuery, StepView,
        JOB_COLUMNS,
    },
    icons::{InterfaceIcons, SectionIconType},
    inventory::InventoryShips,
    pane::gated_verb,
};

/// The name of the Sections view's In progress panel, for driven runs.
pub const HULL_QUEUE_PANEL: &str = "HullQueuePanel";

/// The name prefix of a job row's Cancel, by the job's shown code:
/// `HullRepairCancel-HULL-3`.
pub const HULL_JOB_CANCEL_PREFIX: &str = "HullRepairCancel-";

/// The In progress panel, shown only while it holds a row.
#[derive(Component)]
pub(crate) struct HullQueuePanel;

/// The In progress panel's head.
#[derive(Component)]
pub(crate) struct HullQueueHead;

/// The In progress panel's rows, with what they last drew: `Some(None)`
/// drew nothing.
#[derive(Component, Default)]
pub(crate) struct HullQueueRows(Option<Option<HullQueueView>>);

/// A job row's time-left bar, by the index of its job in
/// [`ShipRepairJobs`].
#[derive(Component, Clone, Copy)]
pub(crate) struct HullQueueJobBar(usize);

/// The In progress panel as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HullQueueView {
    ship: Entity,
    /// Whether a craft step is queued: the head shows Done in then.
    steps: bool,
    rows: Vec<QueueRowType>,
}

/// One row of the panel.
#[derive(Clone, Debug, PartialEq)]
enum QueueRowType {
    /// A craft step, as the Inventory pane draws it.
    Step(StepView),
    /// A repair job.
    Job(JobRowView),
}

/// One job row as drawn; the bar is written in place.
#[derive(Clone, Debug, PartialEq)]
struct JobRowView {
    /// The job's index in [`ShipRepairJobs`].
    index: usize,
    /// The section's design id: the job's identity.
    section: String,
    /// The section's shown code.
    code: String,
    /// The section's family, from the ship's design; `None` for a hull with
    /// no design record.
    family: Option<SectionIconType>,
    work: &'static str,
    /// A plate job's plates fitted and queued; `None` for a rebuild.
    plates: Option<(u32, u32)>,
}

/// The work word of `job`: `Repair` for plates, `Rebuild` for a rebuild.
fn repair_job_work(job: &RepairJob) -> &'static str {
    match &job.work {
        RepairWorkType::Plates { .. } => "Repair",
        RepairWorkType::Rebuild { .. } => "Rebuild",
    }
}

/// The code a job's row shows: a plate job's section's current
/// [`SectionCode`], or the code the job started under once that section is
/// gone and for a rebuild job.
fn job_code(job: &RepairJob, q_codes: &Query<&SectionCode>) -> String {
    job.entity()
        .and_then(|entity| q_codes.get(entity).ok())
        .map_or_else(|| job.code.clone(), |code| code.0.clone())
}

/// The job each step of `queue` serves, in queue order: its own label, or
/// the job of a step it feeds. A step feeds only steps queued after it, so
/// one pass from the back sees every taker first.
fn step_jobs(queue: &ShipCraftQueue) -> Vec<Option<String>> {
    let mut jobs: BTreeMap<u32, Option<String>> = BTreeMap::new();
    for step in queue.steps.iter().rev() {
        let job = step.job.clone().or_else(|| {
            step.feeds
                .keys()
                .find_map(|taker| jobs.get(taker).cloned().flatten())
        });
        jobs.insert(step.id, job);
    }
    queue
        .steps
        .iter()
        .map(|step| jobs.remove(&step.id).flatten())
        .collect()
}

/// Respawn the In progress panel when its rows change, show it while it
/// holds one, and move each job's time-left bar. The player ship's queue and
/// jobs only: a hull the view shows read-only draws none. It draws only
/// while the Sections view shows, so its rows never share a name with the
/// Catalogue's In progress, and builds nothing while the pane is closed.
#[expect(
    clippy::too_many_arguments,
    reason = "the view, the queue, the jobs, their codes and families, and the panel's three parts"
)]
pub(crate) fn update_hull_queue(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    subject: Res<HullViewSubject>,
    recipes: Option<Res<GameRecipes>>,
    icons: Res<InterfaceIcons>,
    (ships, q_player, stations): (InventoryShips, PlayerCraftQuery, CraftStations),
    q_ship: Query<
        (Entity, Option<&ShipDesignSections>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_codes: Query<&SectionCode>,
    mut q_rows: Query<(Entity, &mut HullQueueRows)>,
    mut q_panel: Query<&mut Node, With<HullQueuePanel>>,
    q_head: Query<Entity, With<HullQueueHead>>,
    mut q_bar: Query<(&HullQueueJobBar, &mut TimeBar)>,
) {
    let shown = runtime.active
        && runtime.view() == HullViewType::Sections
        && subject.0 == HullSubjectType::Player;
    let player = q_ship
        .single()
        .ok()
        .filter(|_| shown)
        .and_then(|(ship, design)| {
            let (jobs, queue, _) = q_player.get(ship).ok()?;
            Some((
                ship,
                design,
                jobs.map_or(&[][..], |jobs| jobs.0.as_slice()),
                queue,
            ))
        });
    let jobs = player.map_or(&[][..], |(_, _, jobs, _)| jobs);
    let view = player.and_then(|(ship, design, jobs, queue)| {
        // A rig that merged no recipes runs no craft.
        let steps: Vec<(StepView, Option<String>)> = queue
            .zip(recipes.as_deref())
            .and_then(|(queue, recipes)| {
                let site = player_site(&ships, &q_player, &stations)?;
                Some(
                    queue_view(queue, recipes, ships.items(), &site)
                        .steps
                        .into_iter()
                        .zip(step_jobs(queue))
                        .collect(),
                )
            })
            .unwrap_or_default();
        let owned = |job: &Option<String>| {
            job.as_ref()
                .is_some_and(|job| jobs.iter().any(|each| each.section == *job))
        };
        let mut rows: Vec<QueueRowType> = steps
            .iter()
            .filter(|(_, job)| !owned(job))
            .map(|(step, _)| QueueRowType::Step(step.clone()))
            .collect();
        for (index, job) in jobs.iter().enumerate() {
            rows.push(QueueRowType::Job(JobRowView {
                index,
                section: job.section.clone(),
                code: job_code(job, &q_codes),
                family: design
                    .and_then(|design| design.get(&job.section))
                    .map(|section| SectionIconType::of(section.config.kind.class())),
                work: repair_job_work(job),
                plates: match &job.work {
                    RepairWorkType::Plates { queued, spent, .. } => Some((*spent, *queued)),
                    RepairWorkType::Rebuild { .. } => None,
                },
            }));
            rows.extend(
                steps
                    .iter()
                    .filter(|(_, owner)| owner.as_deref() == Some(job.section.as_str()))
                    .map(|(step, _)| {
                        let mut step = step.clone();
                        step.depth += 1;
                        QueueRowType::Step(step)
                    }),
            );
        }
        (!rows.is_empty()).then_some(HullQueueView {
            ship,
            steps: !steps.is_empty(),
            rows,
        })
    });
    for (entity, mut drawn) in &mut q_rows {
        if drawn.0.as_ref() == Some(&view) {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(view) = &view {
            commands.entity(entity).with_children(|rows| {
                rows.spawn(table_rows()).with_children(|table| {
                    for row in &view.rows {
                        match row {
                            QueueRowType::Step(step) => {
                                spawn_step_row(table, view.ship, step, &icons);
                            }
                            QueueRowType::Job(job) => {
                                let run =
                                    jobs.get(job.index).map_or_else(TimeBar::default, job_run);
                                spawn_job_row(table, view.ship, job, run, &icons);
                            }
                        }
                    }
                });
            });
        }
        for head in &q_head {
            commands.entity(head).despawn_children();
            match &view {
                Some(view) if view.steps => {
                    commands.entity(head).with_children(spawn_job_head);
                }
                Some(_) => {
                    commands.entity(head).with_children(|head| {
                        spawn_block_header(head, "In progress", "", |_| {});
                    });
                }
                None => {}
            }
        }
        let display = if view.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        for mut node in &mut q_panel {
            node.display = display;
        }
        drawn.0 = Some(view.clone());
        // The new bars start at their job's run; the old ones are going.
        return;
    }
    for (index, mut run) in &mut q_bar {
        if let Some(job) = jobs.get(index.0) {
            run.set_if_neq(job_run(job));
        }
    }
}

/// The time-left bar of `job`: a plate job's share fitted and time left on
/// the game clock, and a rebuild's empty held bar.
fn job_run(job: &RepairJob) -> TimeBar {
    TimeBar {
        progress: job.progress(),
        left_secs: job.remaining_secs(),
    }
}

/// One job row: the section's family icon, its code and work, the plates
/// fitted of those queued, the time-left bar at `run` and Cancel.
fn spawn_job_row(
    table: &mut ChildSpawnerCommands,
    ship: Entity,
    job: &JobRowView,
    run: TimeBar,
    icons: &InterfaceIcons,
) {
    let cols = JOB_COLUMNS;
    table.spawn(table_row()).with_children(|cells| {
        cells.spawn(table_cell(&cols[0])).with_children(|cell| {
            if let Some(family) = job.family {
                cell.spawn(cell_icon(icons.section(family), family.color()));
            }
            cell.spawn(cell_text(job.code.clone(), CellInkType::Bright));
            cell.spawn(cell_text(job.work, CellInkType::Dim));
        });
        cells.spawn(table_cell(&cols[1])).with_children(|cell| {
            if let Some((spent, queued)) = job.plates {
                cell.spawn((
                    value_unit_toned(
                        spent.to_string(),
                        &format!("/ {queued}"),
                        UiColorType::TextBody,
                    ),
                    CellInkType::Body,
                ));
            }
        });
        cells
            .spawn(table_cell(&cols[2]))
            .with_child((HullQueueJobBar(job.index), time_bar(run)));
        cells.spawn(table_cell(&cols[3])).with_children(|cell| {
            gated_verb(
                cell,
                format!("{HULL_JOB_CANCEL_PREFIX}{}", job.code),
                ButtonSpec::row("Cancel"),
                VerbGate::Ready,
            )
            .observe(on_cancel_button(ship, job.section.clone()));
        });
    });
}

/// Cancel the job on section `section` of `player` when its Cancel button
/// is clicked.
fn on_cancel_button(
    player: Entity,
    section: String,
) -> impl FnMut(On<Activate>, Option<Res<SoundBank<UiSfx>>>, Commands) {
    move |_activate, bank, mut commands| {
        commands.trigger(RepairJobCancelRequest {
            entity: player,
            section: section.clone(),
        });
        play_menu_select(&mut commands, bank.as_deref());
    }
}
