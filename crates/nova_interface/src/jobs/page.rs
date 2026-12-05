//! The Jobs pane's parts as spawned: the Available, Assigned and Goal
//! sections of the table panel, each job row ending in its Accept, Hand in
//! or Drop icon, the current goal step's in its Hand in, and the detail
//! panel of the picked row.

use bevy::prelude::*;
use nova_gameplay::prelude::{cr_digits, JOB_OFFER_REFRESH_FEE_CR};
use nova_ui::{prelude::*, theme::UiColorType};

use super::{
    accept_hint, cost_hint, on_goal_hand_in_button, on_hail_decline, on_job_button,
    on_job_drop_button, on_job_refresh_button, on_job_row, on_show_on_map, AssignedRow,
    AvailableRow, DetailMeter, DetailView, GoalDetail, GoalHandInButton, GoalStepRow,
    GoalStepStateType, GoalView, HailDeclineButton, JobActionButton, JobAskStepType, JobDetail,
    JobDropButton, JobListType, JobRefreshButton, JobRow, JobShowOnMap, JobsPickType, KvLine,
    SectionsView, GOAL_HAND_IN, JOBS_ASSIGNED, JOBS_ASSIGNED_ROW_PREFIX, JOBS_AVAILABLE,
    JOBS_AVAILABLE_ROW_PREFIX, JOBS_GOAL, JOBS_GOAL_STEP_PREFIX, JOB_ACCEPT_PREFIX, JOB_ASK_BACK,
    JOB_ASK_CONFIRM, JOB_DROP_PREFIX, JOB_HAIL_DECLINE, JOB_HAND_IN_PREFIX, JOB_REFRESH_PREFIX,
    JOB_SHOW_ON_MAP,
};
use crate::icons::InterfaceIcons;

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
/// Width of Ship needs, Hand in at, or when a step was paid.
const LAST_PX: f32 = 140.0;
/// Width of the verbs column: two icon buttons, room for a `GONE` tag
/// before them, and the cell's sides.
const VERBS_PX: f32 = 112.0;

/// The Available table's columns.
const AVAILABLE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Time left", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("Ship needs", ColumnWidthType::Px(LAST_PX)),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX)).end(),
];

/// The Assigned table's columns: the same widths as Available.
const ASSIGNED_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Progress", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("Hand in at", ColumnWidthType::Px(LAST_PX)),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX)).end(),
];

/// The Goal rows' columns: the same widths again, with no head.
const GOAL_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("", ColumnWidthType::Px(LAST_PX)),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX)).end(),
];

/// The detail's "Where to get it" rows: the source, then its figure.
const SOURCE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(96.0)).end(),
];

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
            spawn_block_header(section, "Available", "", |slot| {
                if let Some(board) = &view.board {
                    slot.spawn(head_label("Board"));
                    slot.spawn(tag(board, UiColorType::Text));
                }
            });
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
            section.spawn(block_header("Assigned", ""));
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
        cells
            .spawn(table_cell(&cols[5]))
            .with_children(|cell| spawn_available_verbs(cell, index, row));
    });
}

/// An Available row's verbs: Accept, then the X in its box. The X is the
/// hail offer's Decline, at one press, or a board offer's paid Drop, which
/// asks: Confirm takes Accept's place and Back the X's box. A paid Drop that
/// cannot happen here, such as on a visit posting, is not spawned, and its
/// box stays empty so every Accept stands in one column.
fn spawn_available_verbs(cell: &mut ChildSpawnerCommands, index: usize, row: &AvailableRow) {
    let id = &row.id;
    let cost = cost_hint(if row.hail {
        0
    } else {
        JOB_OFFER_REFRESH_FEE_CR.into()
    });
    let step = |step| JobRefreshButton {
        step,
        id: id.clone(),
    };
    if row.asking {
        spawn_confirm(cell, cost, row.drop.clone(), step(JobAskStepType::Confirm))
            .observe(on_job_refresh_button);
        cell.spawn(drop_box()).with_children(|slot| {
            spawn_back(slot, step(JobAskStepType::Back)).observe(on_job_refresh_button);
        });
        return;
    }
    cell.spawn((
        Name::new(format!("{JOB_ACCEPT_PREFIX}{index}")),
        icon_button(
            IconButtonType::Confirm,
            CHECK_GLYPH,
            accept_hint(row.reward_cr),
        ),
        ButtonCueType::Owned,
        row.accept.clone(),
        JobActionButton {
            list: if row.hail {
                JobListType::Hail
            } else {
                JobListType::Posted
            },
            id: id.clone(),
        },
    ))
    .observe(on_job_button);
    cell.spawn(drop_box()).with_children(|slot| {
        if row.hail {
            slot.spawn((
                Name::new(JOB_HAIL_DECLINE),
                icon_button(IconButtonType::Delete, CLOSE_GLYPH, cost),
                ButtonCueType::Owned,
                row.drop.clone(),
                HailDeclineButton,
            ))
            .observe(on_hail_decline);
        } else if row.drop != VerbGate::Hidden {
            slot.spawn((
                Name::new(format!("{JOB_REFRESH_PREFIX}{index}")),
                icon_button(IconButtonType::Delete, CLOSE_GLYPH, cost),
                ButtonCueType::Owned,
                row.drop.clone(),
                step(JobAskStepType::Ask),
            ))
            .observe(on_job_refresh_button);
        }
    });
}

/// An Assigned row's verbs: Hand in, then the X, Drop, in its box. Hand in
/// is a check like an offer's Accept, gated by the row's hand-in plan and
/// its hover the reward. Drop asks: Confirm takes Hand in's place and Back
/// the box.
fn spawn_assigned_verbs(cell: &mut ChildSpawnerCommands, index: usize, row: &AssignedRow) {
    let step = |step| JobDropButton {
        step,
        id: row.id.clone(),
    };
    let cost = cost_hint(0);
    if row.asking {
        spawn_confirm(
            cell,
            cost.clone(),
            VerbGate::Ready,
            step(JobAskStepType::Confirm),
        )
        .observe(on_job_drop_button);
    } else {
        cell.spawn((
            Name::new(format!("{JOB_HAND_IN_PREFIX}{index}")),
            icon_button(
                IconButtonType::Confirm,
                CHECK_GLYPH,
                accept_hint(row.reward_cr),
            ),
            ButtonCueType::Owned,
            row.hand_in.clone(),
            JobActionButton {
                list: if row.hail {
                    JobListType::HailHeld
                } else {
                    JobListType::Held
                },
                id: row.id.clone(),
            },
        ))
        .observe(on_job_button);
    }
    cell.spawn(drop_box()).with_children(|slot| {
        if row.asking {
            spawn_back(slot, step(JobAskStepType::Back)).observe(on_job_drop_button);
        } else {
            slot.spawn((
                Name::new(format!("{JOB_DROP_PREFIX}{index}")),
                icon_button(IconButtonType::Delete, CLOSE_GLYPH, cost),
                ButtonCueType::Owned,
                step(JobAskStepType::Ask),
            ))
            .observe(on_job_drop_button);
        }
    });
}

/// The box the X stands in, and Back after it while its drop asks, so the
/// second press of a double click lands on Back.
fn drop_box() -> Node {
    Node {
        width: px(ICON_BUTTON_PX),
        height: px(ICON_BUTTON_PX),
        flex_shrink: 0.0,
        ..default()
    }
}

/// An ask's Confirm: the X lit red, its hover the credits it costs, gated
/// as the X was.
fn spawn_confirm<'a>(
    cell: &'a mut ChildSpawnerCommands,
    cost: String,
    gate: VerbGate,
    step: impl Bundle,
) -> EntityCommands<'a> {
    cell.spawn((
        Name::new(JOB_ASK_CONFIRM),
        icon_button(IconButtonType::Delete, CLOSE_GLYPH, cost),
        IconButtonArmed,
        ButtonCueType::Owned,
        gate,
        step,
    ))
}

/// An ask's Back: it keeps the job or the offer, with its own back cue.
fn spawn_back<'a>(slot: &'a mut ChildSpawnerCommands, step: impl Bundle) -> EntityCommands<'a> {
    slot.spawn((
        Name::new(JOB_ASK_BACK),
        icon_button(IconButtonType::Dismiss, BACK_GLYPH, "Back"),
        ButtonCueType::Back,
        step,
    ))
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
        cells.spawn(table_cell(&cols[1])).with_child(cell_text(
            format!("{}  {}", row.code, row.title),
            CellInkType::Body,
        ));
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
        cells
            .spawn(table_cell(&cols[5]))
            .with_children(|cell| spawn_assigned_verbs(cell, index, row));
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
    spawn_block_header(section, "Goal", "", |slot| {
        if !goal.role.is_empty() {
            slot.spawn(head_label("Role"));
            slot.spawn(tag(&goal.role, UiColorType::Text));
        }
    });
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
        cells.spawn(table_cell(&cols[5])).with_children(|cell| {
            if let GoalStepStateType::Current { ready } = step.state {
                spawn_goal_hand_in(cell, index, ready, step.reward_cr);
            }
        });
    });
}

/// The current goal step's Hand in: a check like an offer's Accept, its
/// hover the reward, disabled until the step's line is met. The box after
/// it stays empty, so it stands in the Hand in column of the jobs above.
fn spawn_goal_hand_in(cell: &mut ChildSpawnerCommands, step: usize, ready: bool, reward_cr: u32) {
    cell.spawn((
        Name::new(GOAL_HAND_IN),
        icon_button(
            IconButtonType::Confirm,
            CHECK_GLYPH,
            accept_hint(reward_cr.into()),
        ),
        ButtonCueType::Owned,
        if ready {
            VerbGate::Ready
        } else {
            VerbGate::Disabled
        },
        GoalHandInButton(step),
    ))
    .observe(on_goal_hand_in_button);
    cell.spawn(drop_box());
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
///
/// The head is one line, not the wrapping [`detail_head`]: a title wider
/// than the panel would push the kind tag off its right edge. The title
/// gives up its width first and ends in `...`; its hover reads it whole.
fn spawn_job_detail(panel: &mut ChildSpawnerCommands, job: &JobDetail) {
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                min_height: px(metrics::CONTROL_H),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|head| {
            head.spawn((
                Node {
                    min_width: px(0),
                    overflow: Overflow::clip(),
                    ..default()
                },
                Tooltip(job.title.clone()),
                Pickable {
                    should_block_lower: false,
                    is_hoverable: true,
                },
            ))
            .with_child((
                DetailName,
                text_toned(job.title.clone(), TextRole::Title, UiColorType::Text),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                EllipsisText(job.title.clone()),
            ));
            if let Some(code) = &job.code {
                head.spawn(detail_sub(code.clone()));
            }
            head.spawn(Node {
                margin: UiRect::left(Val::Auto),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|end| {
                end.spawn(tag(job.kind, UiColorType::Text));
                if job.done {
                    end.spawn(state_chip("Done", StateChipType::Working));
                }
            });
        });
    spawn_meter(panel, &job.meter);
    panel.spawn(kv_list()).with_children(|kv| {
        for line in &job.lines {
            spawn_line(kv, line);
        }
    });
    if !job.sources.is_empty() {
        panel.spawn(block()).with_children(|block| {
            block.spawn(block_header("Where to get it", ""));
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
        .with_children(|verbs| spawn_show_on_map(verbs, job));
}

/// Show on map, on the job's mark: the job detail's one verb. Accept, Hand
/// in and Drop stand at the end of the job's row.
fn spawn_show_on_map(verbs: &mut ChildSpawnerCommands, job: &JobDetail) {
    verbs
        .spawn((
            Name::new(JOB_SHOW_ON_MAP),
            JobShowOnMap {
                mark: job.show.clone(),
                job: job.code.as_ref().map(|_| job.id.clone()),
            },
            button(ButtonSpec::control("Show on map")),
        ))
        .observe(on_show_on_map);
}

/// A goal step's detail: head, bar and key values. The current step's Hand
/// in stands at the end of its row.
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
}
