//! The Hull panel's In progress table: one row per running repair job of
//! the player ship, with its section code, its work (a plate Repair or a
//! field Rebuild), its progress bar, its time left and Cancel. The block,
//! its head included, is hidden while no job runs.
//!
//! The jobs themselves live in `nova_ship` ([`ShipRepairJobs`]) and run on
//! the game clock, so the TAB interface that shows this table holds them. A
//! Cancel raises a [`RepairJobCancelRequest`] and the row goes; plates a
//! plate job already fitted stay fitted.
//!
//! Touch this module when changing how the Hull panel shows or cancels a
//! job.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};

use crate::pane::gated_verb;

/// The name of the In progress block, for driven runs.
pub const HULL_REPAIR_JOBS: &str = "HullRepairJobs";

/// The In progress block: its head and table, and the job keys they were
/// built for, so they respawn only when a job starts or ends.
#[derive(Component, Default)]
pub(crate) struct HullRepairJobRows(Option<Vec<RepairJobKey>>);

/// A row's time left, by the index of its job in [`ShipRepairJobs`].
#[derive(Component, Clone, Copy)]
pub(crate) struct HullRepairJobTime(usize);

/// A row's progress bar, by the index of its job.
#[derive(Component, Clone, Copy)]
pub(crate) struct HullRepairJobBar(usize);

/// The In progress table's columns: the section, the work, the bar, the
/// seconds left and Cancel.
const JOB_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Section", ColumnWidthType::Px(62.0)),
    TableColumn::new("Work", ColumnWidthType::Px(64.0)),
    TableColumn::new("Progress", ColumnWidthType::Share(1.0)),
    TableColumn::new("Left", ColumnWidthType::Px(44.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(66.0)).end(),
];

/// Build the In progress block, hidden until a job runs:
/// [`update_hull_repair_jobs`] fills it.
pub(crate) fn spawn_hull_repair_jobs(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            HullRepairJobRows::default(),
            Name::new(HULL_REPAIR_JOBS),
            block(),
        ))
        .entry::<Node>()
        .and_modify(|mut node| node.display = Display::None);
}

/// The work word of `job`: `Repair` for plates, `Rebuild` for a field
/// rebuild.
pub(crate) fn repair_job_work(job: &RepairJob) -> &'static str {
    match &job.work {
        RepairWorkType::Plates { .. } => "Repair",
        RepairWorkType::FieldRebuild { .. } => "Rebuild",
    }
}

/// The seconds left of `job`, as its row shows them.
fn job_left(job: &RepairJob) -> String {
    format!("{:.0} s", job.remaining_secs().ceil())
}

/// Respawn the In progress block when a job starts or ends, and fill each
/// row's bar and time left. The block is hidden while no job runs, so an
/// empty head never shows.
pub(crate) fn update_hull_repair_jobs(
    mut commands: Commands,
    q_player: Query<
        (Entity, Option<&ShipRepairJobs>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    mut q_rows: Query<(Entity, &mut HullRepairJobRows, &mut Node)>,
    mut q_time: Query<(&HullRepairJobTime, &mut Text)>,
    mut q_bar: Query<(&HullRepairJobBar, &mut Bar)>,
) {
    let Ok((rows_entity, mut shown, mut node)) = q_rows.single_mut() else {
        return;
    };
    let (player, jobs) = match q_player.single() {
        Ok((player, jobs)) => (Some(player), jobs.map_or(&[][..], |jobs| jobs.0.as_slice())),
        Err(_) => (None, &[][..]),
    };
    let display = if jobs.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if node.display != display {
        node.display = display;
    }
    let keys: Vec<RepairJobKey> = jobs.iter().map(RepairJob::key).collect();
    if shown.0.as_ref() != Some(&keys) {
        commands.entity(rows_entity).despawn_children();
        commands.entity(rows_entity).with_children(|block| {
            spawn_block_header(block, "In progress", "", |_| {});
            let cols = JOB_COLUMNS;
            block.spawn(data_table(cols, None)).with_children(|table| {
                let Some(player) = player else {
                    return;
                };
                for (index, job) in jobs.iter().enumerate() {
                    spawn_job_row(table, player, index, job);
                }
            });
        });
        shown.0 = Some(keys);
        // The new rows are filled on the next frame, once they exist.
        return;
    }
    for (index, mut text) in &mut q_time {
        if let Some(value) = jobs.get(index.0).map(job_left) {
            if text.0 != value {
                text.0 = value;
            }
        }
    }
    for (index, mut bar) in &mut q_bar {
        if let Some(job) = jobs.get(index.0) {
            let progress = job.progress();
            if bar.0 != progress {
                bar.0 = progress;
            }
        }
    }
}

/// One job row: the section code, the work, the bar, the time left and
/// Cancel.
fn spawn_job_row(table: &mut ChildSpawnerCommands, player: Entity, index: usize, job: &RepairJob) {
    let cols = JOB_COLUMNS;
    table.spawn(table_row()).with_children(|cells| {
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(cell_text(job.code.clone(), CellInkType::Bright));
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(repair_job_work(job), CellInkType::Body));
        cells.spawn(table_cell(&cols[2])).with_child((
            HullRepairJobBar(index),
            bar(job.progress(), UiColorType::Accent),
        ));
        cells.spawn(table_cell(&cols[3])).with_child((
            HullRepairJobTime(index),
            cell_text(job_left(job), CellInkType::Body),
        ));
        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
            gated_verb(
                cell,
                format!("HullRepairCancel-{}", job.code),
                ButtonSpec::control("Cancel"),
                VerbGate::Ready,
            )
            .observe(on_cancel_button(player, job.key()));
        });
    });
}

/// Cancel the job on `key`'s section of `player` when its Cancel button is
/// clicked.
fn on_cancel_button(
    player: Entity,
    key: RepairJobKey,
) -> impl FnMut(On<Activate>, Option<Res<SoundBank<UiSfx>>>, Commands) {
    move |_activate, bank, mut commands| {
        commands.trigger(RepairJobCancelRequest {
            entity: player,
            key: key.clone(),
        });
        play_menu_select(&mut commands, bank.as_deref());
    }
}
