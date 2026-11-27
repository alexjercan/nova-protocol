//! The Jobs pane's parts as spawned: the Available, Assigned and Goal
//! sections of the table panel, and the detail panel of the picked row.

use bevy::prelude::*;
use nova_gameplay::prelude::cr_digits;
use nova_ui::{prelude::*, theme::UiColorType};

use super::{
    on_goal_hand_in_button, on_hail_decline, on_job_button, on_job_drop_button,
    on_job_refresh_button, on_job_row, on_show_on_map, refresh_label, AssignedRow, AvailableRow,
    DetailMeter, DetailView, GoalDetail, GoalHandInButton, GoalStepRow, GoalStepStateType,
    GoalView, HailDeclineButton, JobActionButton, JobAskStepType, JobDetail, JobDropButton,
    JobListType, JobRefreshButton, JobRow, JobShowOnMap, JobVerbsType, JobsPickType, KvLine,
    SectionsView, GOAL_HAND_IN, JOBS_ASSIGNED, JOBS_ASSIGNED_ROW_PREFIX, JOBS_AVAILABLE,
    JOBS_AVAILABLE_ROW_PREFIX, JOBS_GOAL, JOBS_GOAL_STEP_PREFIX, JOB_ACCEPT, JOB_ASK_BACK,
    JOB_ASK_CONFIRM, JOB_DROP, JOB_HAIL_DECLINE, JOB_HAND_IN, JOB_REFRESH, JOB_SHOW_ON_MAP,
};
use crate::{icons::InterfaceIcons, pane::gated_verb};

/// Width of the Type column: the kind icon and the widest name,
/// `Neutralize`.
const TYPE_PX: f32 = 110.0;
/// Width of the bar column: the bar and the widest figure beside it,
/// `10 / 10` or `60 min`.
const BAR_COLUMN_PX: f32 = 160.0;
/// Width of the bar in a bar column, so every row's bar starts and ends at
/// the same place.
const CELL_BAR_PX: f32 = 80.0;
/// Width of the Reward column: six digits and the unit.
const REWARD_PX: f32 = 110.0;
/// Width of the last column: Ship needs, Hand in at, or when a step was
/// paid.
const LAST_PX: f32 = 140.0;

/// The Available table's columns.
const AVAILABLE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Time left", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("Ship needs", ColumnWidthType::Px(LAST_PX)),
];

/// The Assigned table's columns: the same widths as Available.
const ASSIGNED_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Progress", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("Hand in at", ColumnWidthType::Px(LAST_PX)),
];

/// The Goal rows' columns: the same widths again, with no head.
const GOAL_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("", ColumnWidthType::Px(LAST_PX)),
];

/// The detail's "Where to get it" rows: the source, then its figure.
const SOURCE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(96.0)).end(),
];

/// Width of the box Drop stands in, and Back after it while Drop asks.
const DROP_BOX_PX: f32 = 104.0;

/// Spawn the three sections into the table panel's scroll container.
pub(super) fn spawn_sections(
    scroll: &mut ChildSpawnerCommands,
    view: &SectionsView,
    icons: &InterfaceIcons,
) {
    let picked = view.picked.as_ref();
    scroll
        .spawn((
            Name::new(JOBS_AVAILABLE),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_children(|section| {
            spawn_block_header(
                section,
                "Available",
                view.available.len().to_string(),
                |slot| {
                    if let Some(board) = &view.board {
                        slot.spawn(head_label("Board"));
                        slot.spawn(tag(board, UiColorType::Text));
                    }
                },
            );
            section
                .spawn(data_table(AVAILABLE_COLUMNS, None))
                .with_children(|table| {
                    for (index, row) in view.available.iter().enumerate() {
                        spawn_available_row(table, index, row, picked, icons);
                    }
                });
        });
    scroll
        .spawn((Name::new(JOBS_ASSIGNED), block()))
        .with_children(|section| {
            section.spawn(block_header("Assigned", view.assigned.len().to_string()));
            section
                .spawn(data_table(ASSIGNED_COLUMNS, None))
                .with_children(|table| {
                    for (index, row) in view.assigned.iter().enumerate() {
                        spawn_assigned_row(table, index, row, picked, icons);
                    }
                });
        });
    if let Some(goal) = &view.goal {
        scroll
            .spawn((Name::new(JOBS_GOAL), block()))
            .with_children(|section| spawn_goal(section, goal, picked));
    }
}

/// A row that picks `pick` when pressed, lit while picked.
fn spawn_row<'a>(
    table: &'a mut ChildSpawnerCommands,
    name: String,
    pick: JobsPickType,
    picked: Option<&JobsPickType>,
    muted: bool,
) -> EntityCommands<'a> {
    let lit = picked == Some(&pick);
    let mut row = table.spawn((
        Name::new(name),
        JobRow(pick),
        table_row(),
        ButtonCueType::Owned,
    ));
    if lit {
        row.insert(Selected);
    }
    if muted {
        row.insert(TableRow { muted: true });
    }
    row.observe(on_job_row);
    row
}

/// The Type cell: the kind's icon and its name.
fn spawn_type_cell(
    cells: &mut ChildSpawnerCommands,
    column: &TableColumn,
    icons: &InterfaceIcons,
    icon: crate::icons::JobIconType,
    kind: &str,
) {
    cells.spawn(table_cell(column)).with_children(|cell| {
        cell.spawn(cell_icon(icons.job(icon), icon.color()));
        cell.spawn(cell_text(kind, CellInkType::Body));
    });
}

/// A bar cell: the bar at [`CELL_BAR_PX`], then its figure, red while
/// `short`.
fn spawn_bar_cell(
    cells: &mut ChildSpawnerCommands,
    column: &TableColumn,
    fraction: f32,
    tone: UiColorType,
    value: String,
    short: bool,
) {
    cells.spawn(table_cell(column)).with_children(|cell| {
        cell.spawn(Node {
            width: px(CELL_BAR_PX),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_child(bar(fraction, tone));
        if short {
            cell.spawn((
                text_toned(value, TextRole::Body, UiColorType::Danger),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                Pickable::IGNORE,
            ));
        } else {
            cell.spawn(cell_text(value, CellInkType::Body));
        }
    });
}

/// A Reward cell: the credits, then the dim unit.
fn spawn_reward_cell(cells: &mut ChildSpawnerCommands, column: &TableColumn, reward_cr: u64) {
    cells.spawn(table_cell(column)).with_child((
        value_unit_toned(cr_digits(reward_cr), "cr", UiColorType::TextBody),
        CellInkType::Body,
    ));
}

/// One Available row.
fn spawn_available_row(
    table: &mut ChildSpawnerCommands,
    index: usize,
    row: &AvailableRow,
    picked: Option<&JobsPickType>,
    icons: &InterfaceIcons,
) {
    let cols = AVAILABLE_COLUMNS;
    spawn_row(
        table,
        format!("{JOBS_AVAILABLE_ROW_PREFIX}{index}"),
        JobsPickType::Job(row.id.clone()),
        picked,
        false,
    )
    .with_children(|cells| {
        spawn_type_cell(cells, &cols[0], icons, row.icon, row.kind);
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(row.title.clone(), CellInkType::Body));
        spawn_bar_cell(
            cells,
            &cols[2],
            row.time_left.0,
            UiColorType::Text,
            row.time_left.1.clone(),
            false,
        );
        spawn_reward_cell(cells, &cols[3], row.reward_cr);
        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
            match (row.needs.word, row.needs.short) {
                (word, true) => {
                    cell.spawn((
                        text_toned(word, TextRole::Body, UiColorType::Danger),
                        TextLayout::new(Justify::Left, LineBreak::NoWrap),
                        Pickable::IGNORE,
                    ));
                }
                ("-", false) => {
                    cell.spawn(cell_text("-", CellInkType::Dim));
                }
                (word, false) => {
                    cell.spawn(cell_text(word, CellInkType::Body));
                }
            }
        });
    });
}

/// One Assigned row.
fn spawn_assigned_row(
    table: &mut ChildSpawnerCommands,
    index: usize,
    row: &AssignedRow,
    picked: Option<&JobsPickType>,
    icons: &InterfaceIcons,
) {
    let cols = ASSIGNED_COLUMNS;
    spawn_row(
        table,
        format!("{JOBS_ASSIGNED_ROW_PREFIX}{index}"),
        JobsPickType::Job(row.id.clone()),
        picked,
        false,
    )
    .with_children(|cells| {
        spawn_type_cell(cells, &cols[0], icons, row.icon, row.kind);
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(row.title.clone(), CellInkType::Body));
        if row.done {
            cells
                .spawn(table_cell(&cols[2]))
                .with_child(state_chip("Done", StateChipType::Working));
        } else {
            spawn_bar_cell(
                cells,
                &cols[2],
                fraction(row.have.into(), row.need.into()),
                UiColorType::Text,
                format!("{} / {}", row.have, row.need),
                row.short,
            );
        }
        spawn_reward_cell(cells, &cols[3], row.reward_cr);
        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
            cell.spawn(cell_text(row.hand_in_at.clone(), CellInkType::Body));
            if row.here {
                cell.spawn(tag("here", UiColorType::TextSecondary));
            }
        });
    });
}

/// `have` of `need` as a bar's fill; empty for a need of zero.
fn fraction(have: u64, need: u64) -> f32 {
    if need == 0 {
        0.0
    } else {
        (have as f32 / need as f32).min(1.0)
    }
}

/// The Goal section: its head, then one row per step.
fn spawn_goal(section: &mut ChildSpawnerCommands, goal: &GoalView, picked: Option<&JobsPickType>) {
    spawn_block_header(
        section,
        "Goal",
        format!("{} / {}", goal.paid, goal.steps.len()),
        |slot| {
            if !goal.role.is_empty() {
                slot.spawn(head_label("Role"));
                slot.spawn(tag(&goal.role, UiColorType::Text));
            }
        },
    );
    section
        .spawn(Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|table| {
            for (index, step) in goal.steps.iter().enumerate() {
                spawn_goal_row(table, index, step, picked);
            }
        });
}

/// One Goal row: muted unless it is the current step, whose code is lit.
fn spawn_goal_row(
    table: &mut ChildSpawnerCommands,
    index: usize,
    step: &GoalStepRow,
    picked: Option<&JobsPickType>,
) {
    let cols = GOAL_COLUMNS;
    let current = matches!(step.state, GoalStepStateType::Current { .. });
    spawn_row(
        table,
        format!("{JOBS_GOAL_STEP_PREFIX}{index}"),
        JobsPickType::Goal(index),
        picked,
        !current,
    )
    .with_children(|cells| {
        let code = if current {
            CellInkType::Bright
        } else {
            CellInkType::Body
        };
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(cell_text(step.code.clone(), code));
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(step.line.label.clone(), CellInkType::Body));
        let tone = if current {
            UiColorType::Text
        } else {
            UiColorType::TextMuted
        };
        spawn_bar_cell(
            cells,
            &cols[2],
            fraction(step.line.have, step.line.need),
            tone,
            format!("{} / {}", step.line.have, step.line.need),
            false,
        );
        spawn_reward_cell(cells, &cols[3], step.reward_cr.into());
        cells
            .spawn(table_cell(&cols[4]))
            .with_child(cell_text(step.place.clone(), CellInkType::Body));
    });
}

/// The column the detail's key values stack in.
fn kv_list() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
    }
}

/// One key value: the figure and its unit, red while short.
fn spawn_line(kv: &mut ChildSpawnerCommands, line: &KvLine) {
    let mut value = if line.unit.is_empty() {
        spawn_kv(kv, &line.label, text(line.value.clone(), TextRole::Value))
    } else {
        spawn_kv(kv, &line.label, value_unit(line.value.clone(), &line.unit))
    };
    if line.short {
        value.insert(Short(true));
    }
}

/// The bar under a detail head and its figure.
fn spawn_meter(panel: &mut ChildSpawnerCommands, meter: &DetailMeter) {
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                min_height: px(metrics::ROW_H),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            row.spawn(Node {
                flex_grow: 1.0,
                min_width: px(0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_child(bar(meter.fraction, UiColorType::Text));
            let tone = if meter.short {
                UiColorType::Danger
            } else {
                UiColorType::Text
            };
            row.spawn(value_unit_toned(meter.value.clone(), &meter.unit, tone));
        });
}

/// Spawn the detail of `view` into the panel.
pub(super) fn spawn_detail(panel: &mut ChildSpawnerCommands, view: &DetailView) {
    match view {
        DetailView::Summary {
            available,
            assigned,
        } => {
            panel.spawn(detail_head("Jobs", ""));
            panel.spawn(kv_list()).with_children(|kv| {
                spawn_line(kv, &KvLine::plain("Available", available.to_string()));
                spawn_line(kv, &KvLine::plain("Assigned", assigned.to_string()));
            });
        }
        DetailView::Job(job) => spawn_job_detail(panel, job),
        DetailView::Goal(goal) => spawn_goal_detail(panel, goal),
    }
}

/// A job's detail: head, bar, key values, sources, verbs.
fn spawn_job_detail(panel: &mut ChildSpawnerCommands, job: &JobDetail) {
    panel
        .spawn(detail_head(&job.title, ""))
        .with_children(|head| {
            head.spawn(tag(job.kind, UiColorType::Text));
            if job.done {
                head.spawn(state_chip("Done", StateChipType::Working));
            }
        });
    spawn_meter(panel, &job.meter);
    panel.spawn(kv_list()).with_children(|kv| {
        for line in &job.lines {
            spawn_line(kv, line);
        }
    });
    if !job.sources.is_empty() {
        panel.spawn(block()).with_children(|block| {
            block.spawn(block_header(
                "Where to get it",
                job.sources.len().to_string(),
            ));
            let cols = SOURCE_COLUMNS;
            for source in &job.sources {
                block.spawn(table_row()).with_children(|cells| {
                    cells
                        .spawn(table_cell(&cols[0]))
                        .with_child(cell_text(source.label.clone(), CellInkType::Body));
                    let tone = if source.short {
                        UiColorType::Danger
                    } else {
                        UiColorType::TextBody
                    };
                    cells
                        .spawn(table_cell(&cols[1]))
                        .with_child(value_unit_toned(source.value.clone(), &source.unit, tone));
                });
            }
        });
    }
    panel
        .spawn(detail_verbs())
        .with_children(|verbs| spawn_job_verbs(verbs, job));
}

/// A job's verbs, the primary last.
fn spawn_job_verbs(verbs: &mut ChildSpawnerCommands, job: &JobDetail) {
    let id = &job.id;
    match &job.verbs {
        JobVerbsType::Board {
            accept,
            refresh,
            confirming,
        } => {
            if *refresh != VerbGate::Hidden {
                let step = |step| JobRefreshButton {
                    step,
                    id: id.clone(),
                };
                spawn_drop_ask(
                    verbs,
                    *confirming,
                    (JOB_REFRESH, ButtonSpec::control(refresh_label()), refresh),
                    (
                        step(JobAskStepType::Ask),
                        step(JobAskStepType::Confirm),
                        step(JobAskStepType::Back),
                    ),
                    |entity| {
                        entity.observe(on_job_refresh_button);
                    },
                );
            }
            spawn_show_on_map(verbs, job);
            gated_verb(
                verbs,
                JOB_ACCEPT.to_string(),
                ButtonSpec::control("Accept").primary(),
                accept.clone(),
            )
            .insert(JobActionButton {
                list: JobListType::Posted,
                id: id.clone(),
            })
            .observe(on_job_button);
        }
        JobVerbsType::Hail { accept } => {
            verbs
                .spawn((
                    Name::new(JOB_HAIL_DECLINE),
                    HailDeclineButton,
                    button(ButtonSpec::control("Decline")),
                    ButtonCueType::Owned,
                ))
                .observe(on_hail_decline);
            spawn_show_on_map(verbs, job);
            gated_verb(
                verbs,
                JOB_ACCEPT.to_string(),
                ButtonSpec::control("Accept").primary(),
                accept.clone(),
            )
            .insert(JobActionButton {
                list: JobListType::Hail,
                id: id.clone(),
            })
            .observe(on_job_button);
        }
        JobVerbsType::Held {
            hand_in,
            hail,
            confirming,
        } => {
            let step = |step| JobDropButton {
                step,
                id: id.clone(),
            };
            spawn_drop_ask(
                verbs,
                *confirming,
                (
                    JOB_DROP,
                    ButtonSpec::control("Drop").danger(),
                    &VerbGate::Ready,
                ),
                (
                    step(JobAskStepType::Ask),
                    step(JobAskStepType::Confirm),
                    step(JobAskStepType::Back),
                ),
                |entity| {
                    entity.observe(on_job_drop_button);
                },
            );
            spawn_show_on_map(verbs, job);
            let list = if *hail {
                JobListType::HailHeld
            } else {
                JobListType::Held
            };
            gated_verb(
                verbs,
                JOB_HAND_IN.to_string(),
                ButtonSpec::control("Hand in").primary(),
                hand_in.clone(),
            )
            .insert(JobActionButton {
                list,
                id: id.clone(),
            })
            .observe(on_job_button);
        }
    }
}

/// Drop and its ask. At rest: Drop, in its box, gated by `gate`. Asking:
/// Confirm, then Back in Drop's box, so the second press of a double click
/// lands on Back. `steps` are the Drop, Confirm and Back components, and
/// `observe` adds their handler to each; Back plays its own back cue, the
/// others leave theirs to the handler.
fn spawn_drop_ask<C: Component>(
    verbs: &mut ChildSpawnerCommands,
    confirming: bool,
    (name, spec, gate): (&'static str, ButtonSpec, &VerbGate),
    (ask, confirm, back): (C, C, C),
    observe: fn(&mut EntityCommands),
) {
    let boxed = Node {
        width: px(DROP_BOX_PX),
        flex_shrink: 0.0,
        ..default()
    };
    if confirming {
        observe(&mut verbs.spawn((
            Name::new(JOB_ASK_CONFIRM),
            confirm,
            button(ButtonSpec::control("Confirm").danger()),
            ButtonCueType::Owned,
            gate.clone(),
        )));
        verbs.spawn(boxed).with_children(|slot| {
            observe(&mut slot.spawn((
                Name::new(JOB_ASK_BACK),
                back,
                button(ButtonSpec::control("Back").fill()),
                ButtonCueType::Back,
            )));
        });
    } else {
        verbs.spawn(boxed).with_children(|slot| {
            observe(gated_verb(slot, name.to_string(), spec.fill(), gate.clone()).insert(ask));
        });
    }
}

/// Show on map, on the job's mark.
fn spawn_show_on_map(verbs: &mut ChildSpawnerCommands, job: &JobDetail) {
    verbs
        .spawn((
            Name::new(JOB_SHOW_ON_MAP),
            JobShowOnMap(job.show.clone()),
            button(ButtonSpec::control("Show on map")),
        ))
        .observe(on_show_on_map);
}

/// A goal step's detail: head, bar, key values, and Hand in on the current
/// step.
fn spawn_goal_detail(panel: &mut ChildSpawnerCommands, goal: &GoalDetail) {
    let row = &goal.row;
    panel
        .spawn(detail_head(&row.line.label, &row.code))
        .with_children(|head| {
            head.spawn(tag("Goal", UiColorType::Text));
            if matches!(row.state, GoalStepStateType::Paid(_)) {
                head.spawn(state_chip("Paid", StateChipType::Off));
            }
        });
    spawn_meter(
        panel,
        &DetailMeter {
            fraction: fraction(row.line.have, row.line.need),
            value: format!("{} / {}", row.line.have, row.line.need),
            unit: String::new(),
            short: false,
        },
    );
    panel.spawn(kv_list()).with_children(|kv| {
        spawn_line(
            kv,
            &KvLine::unit(
                "Step",
                (goal.step + 1).to_string(),
                &format!("/ {}", goal.steps),
            ),
        );
        spawn_line(kv, &KvLine::plain("Goal", goal.title.clone()));
        if !goal.role.is_empty() {
            spawn_line(kv, &KvLine::plain("Role", goal.role.clone()));
        }
        spawn_line(
            kv,
            &KvLine::unit("Reward", cr_digits(row.reward_cr.into()), "cr"),
        );
        match &row.ago {
            Some(ago) => spawn_line(kv, &KvLine::plain("Paid", ago.clone())),
            None => spawn_line(kv, &KvLine::plain("Hand in at", "Anywhere")),
        }
    });
    if let GoalStepStateType::Current { ready } = row.state {
        panel.spawn(detail_verbs()).with_children(|verbs| {
            gated_verb(
                verbs,
                GOAL_HAND_IN.to_string(),
                ButtonSpec::control("Hand in").primary(),
                if ready {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                },
            )
            .insert(GoalHandInButton(goal.step))
            .observe(on_goal_hand_in_button);
        });
    }
}
