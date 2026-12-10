//! The Jobs pane's parts as spawned: the Available, Assigned and Goal
//! sections of the table panel, each row ending in its verbs column: the
//! objective's Map, the row's verb and its X.

use bevy::prelude::*;
use nova_events::prelude::SectorCoord;
use nova_gameplay::prelude::{cr_digits, JobId};
use nova_ui::{prelude::*, theme::UiColorType};

use super::{
    cost_hint, discard_hint, on_goal_hand_in_button, on_hail_decline, on_job_button,
    on_job_drop_button, on_job_refresh_button, on_job_row, on_show_on_map, AssignedRow,
    AvailableRow, GoalHandInButton, GoalStepRow, GoalStepStateType, GoalView, HailDeclineButton,
    HandInSlotType, JobActionButton, JobAskStepType, JobDropButton, JobListType, JobRefreshButton,
    JobRow, JobShowOnMap, JobsPickType, SectionsView, GOAL_HAND_IN, JOBS_ASSIGNED,
    JOBS_ASSIGNED_ROW_PREFIX, JOBS_AVAILABLE, JOBS_AVAILABLE_ROW_PREFIX, JOBS_GOAL,
    JOBS_GOAL_STEP_PREFIX, JOB_ACCEPT_PREFIX, JOB_ASK_BACK, JOB_ASK_CONFIRM, JOB_DROP_PREFIX,
    JOB_HAIL_DECLINE, JOB_HAND_IN_AT_PREFIX, JOB_HAND_IN_PREFIX, JOB_MAP_PREFIX,
    JOB_OFFER_MAP_PREFIX, JOB_REFRESH_PREFIX,
};
use crate::{
    icons::{ChartIconType, InterfaceIcons},
    map::MapChartMarkType,
};

/// Width of the Type column: the kind icon and the widest name,
/// `Delivery` or `Distress`.
const TYPE_PX: f32 = 110.0;
/// Width of the bar column: the bar and the widest figure beside it,
/// `10 / 10` or `60 min`.
const BAR_COLUMN_PX: f32 = 160.0;
/// Width of the bar in a bar column, so every row's bar starts and ends at
/// the same place.
const CELL_BAR_PX: f32 = 80.0;
/// Width of the Reward column: six digits and the unit.
const REWARD_PX: f32 = 110.0;
/// Width of the verbs column: three icon boxes, room for a `GONE` or
/// `NO FUNDS` tag in the verb's place or a paid time such as `Paid 59 min
/// ago`, and the cell's sides.
const VERBS_PX: f32 = 160.0;

/// The Available table's columns.
const AVAILABLE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Time left", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX)).end(),
];

/// The Assigned table's columns: the same widths as Available.
const ASSIGNED_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Progress", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX)).end(),
];

/// The Goal table's columns: the same widths again.
const GOAL_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Step", ColumnWidthType::Px(TYPE_PX)),
    TableColumn::new("Goal", ColumnWidthType::Share(1.0)),
    TableColumn::new("Progress", ColumnWidthType::Px(BAR_COLUMN_PX)),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX)).end(),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX)).end(),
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
            .with_children(|section| spawn_goal(section, goal, picked, icons));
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

/// A hover a cell or a tag reads without taking the row's press.
fn hover(hint: String) -> impl Bundle {
    (
        Tooltip(hint),
        Pickable {
            should_block_lower: false,
            is_hoverable: true,
        },
    )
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

/// The Job cell: the title, ending in `...` when it does not fit, its hover
/// the title whole.
fn spawn_title_cell(cells: &mut ChildSpawnerCommands, column: &TableColumn, title: String) {
    cells
        .spawn(table_cell(column))
        .insert(hover(title.clone()))
        .with_child(cell_title(title, CellInkType::Body));
}

/// A bar cell: the bar at [`CELL_BAR_PX`], then its figure, red while
/// `short`, its hover `hint` unless empty.
fn spawn_bar_cell(
    cells: &mut ChildSpawnerCommands,
    column: &TableColumn,
    fraction: f32,
    tone: UiColorType,
    value: String,
    short: bool,
    hint: &str,
) {
    let mut cell = cells.spawn(table_cell(column));
    if !hint.is_empty() {
        cell.insert(hover(hint.to_string()));
    }
    cell.with_children(|cell| {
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
        spawn_title_cell(cells, &cols[1], row.title.clone());
        spawn_bar_cell(
            cells,
            &cols[2],
            row.time_left.0,
            UiColorType::Text,
            row.time_left.1.clone(),
            false,
            "",
        );
        spawn_reward_cell(cells, &cols[3], row.reward_cr);
        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
            spawn_objective_map(
                cell,
                format!("{JOB_OFFER_MAP_PREFIX}{index}"),
                row.objective,
                None,
                icons,
            );
            spawn_available_verbs(cell, index, row);
        });
    });
}

/// The Map box: a sector mark that opens the Sectors view on `objective`,
/// the cell selected and `job`'s row lit there, or an empty box with none,
/// so every row's verb stands in one column.
fn spawn_objective_map(
    cell: &mut ChildSpawnerCommands,
    name: String,
    objective: Option<SectorCoord>,
    job: Option<JobId>,
    icons: &InterfaceIcons,
) {
    cell.spawn(icon_box()).with_children(|slot| {
        let Some(objective) = objective else {
            return;
        };
        slot.spawn((
            Name::new(name),
            icon_image_button(
                IconButtonType::Confirm,
                icons.chart(ChartIconType::Sector),
                "Show on map",
            ),
            ButtonCueType::Owned,
            JobShowOnMap {
                mark: MapChartMarkType::Cell(objective),
                job,
            },
        ))
        .observe(on_show_on_map);
    });
}

/// An Available row's verbs after its Map: Accept, then the X in its box.
/// Accept's hover is its refusal, none while it works. The X is the hail
/// offer's Decline, at one press, or a board offer's paid Drop, which asks:
/// Back takes Accept's place and Confirm the X's box, so a second press
/// where the first one was confirms. A paid Drop that cannot happen here,
/// such as on a visit posting, is not spawned, and its box stays empty so
/// every Accept stands in one column.
fn spawn_available_verbs(cell: &mut ChildSpawnerCommands, index: usize, row: &AvailableRow) {
    let id = &row.id;
    let step = |step| JobRefreshButton {
        step,
        id: id.clone(),
    };
    if row.asking {
        spawn_back(cell, step(JobAskStepType::Back)).observe(on_job_refresh_button);
        cell.spawn(icon_box()).with_children(|slot| {
            spawn_confirm(
                slot,
                discard_hint(),
                row.drop.clone(),
                step(JobAskStepType::Confirm),
            )
            .observe(on_job_refresh_button);
        });
        return;
    }
    cell.spawn((
        Name::new(format!("{JOB_ACCEPT_PREFIX}{index}")),
        icon_button(
            IconButtonType::Confirm,
            CHECK_GLYPH,
            row.accept_hint.clone(),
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
    cell.spawn(icon_box()).with_children(|slot| {
        if row.hail {
            slot.spawn((
                Name::new(JOB_HAIL_DECLINE),
                icon_button(IconButtonType::Delete, CLOSE_GLYPH, cost_hint(0)),
                ButtonCueType::Owned,
                row.drop.clone(),
                HailDeclineButton,
            ))
            .observe(on_hail_decline);
        } else if row.drop != VerbGate::Hidden {
            slot.spawn((
                Name::new(format!("{JOB_REFRESH_PREFIX}{index}")),
                icon_button(IconButtonType::Delete, CLOSE_GLYPH, discard_hint()),
                ButtonCueType::Owned,
                row.drop.clone(),
                step(JobAskStepType::Ask),
            ))
            .observe(on_job_refresh_button);
        }
    });
}

/// The Hand in claim: a green credit, with no hover, as the Reward cell
/// reads what it pays.
fn claim(icons: &InterfaceIcons) -> impl Bundle {
    (
        icon_image_button(IconButtonType::Claim, icons.credit(), ""),
        ButtonCueType::Owned,
    )
}

/// A refused hand-in where its claim would stand: the refusal's `word`, not
/// a button, with `hint` as its hover.
fn spawn_refusal(cell: &mut ChildSpawnerCommands, word: &str, hint: &str) {
    cell.spawn(tag(word, UiColorType::TextSecondary))
        .insert(hover(hint.to_string()));
}

/// An Assigned row's verbs after its Map: the hand-in box, then the X,
/// Drop, in its box. The hand-in box is the claim, the hand-in station's
/// mark or the refusal's tag, or empty ([`HandInSlotType`]). Drop asks:
/// Confirm takes the hand-in box's place and Back the X's box.
fn spawn_assigned_verbs(
    cell: &mut ChildSpawnerCommands,
    index: usize,
    row: &AssignedRow,
    icons: &InterfaceIcons,
) {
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
        match &row.hand_in {
            HandInSlotType::Claim => {
                cell.spawn((
                    Name::new(format!("{JOB_HAND_IN_PREFIX}{index}")),
                    claim(icons),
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
            HandInSlotType::Station { mark, name } => {
                cell.spawn((
                    Name::new(format!("{JOB_HAND_IN_AT_PREFIX}{index}")),
                    icon_image_button(
                        IconButtonType::Confirm,
                        icons.chart(ChartIconType::Station),
                        format!("Hand in at {name}"),
                    ),
                    ButtonCueType::Owned,
                    JobShowOnMap {
                        mark: mark.clone(),
                        job: None,
                    },
                ))
                .observe(on_show_on_map);
            }
            HandInSlotType::Refused { word, hint } => spawn_refusal(cell, word, hint),
            HandInSlotType::Empty => {
                cell.spawn(icon_box());
            }
        }
    }
    cell.spawn(icon_box()).with_children(|slot| {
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

/// One icon's box in the verbs column. While a held job's Drop asks, Back
/// stands in the X's box, so the second press of a double click lands on
/// Back; while a board offer's paid Drop asks, its Confirm does.
fn icon_box() -> Node {
    Node {
        width: px(ICON_BUTTON_PX),
        height: px(ICON_BUTTON_PX),
        flex_shrink: 0.0,
        ..default()
    }
}

/// An ask's Confirm: the X lit red, its hover the X's, gated as the X was.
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
        spawn_title_cell(cells, &cols[1], format!("{}  {}", row.code, row.title));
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
                &row.sources,
            );
        }
        spawn_reward_cell(cells, &cols[3], row.reward_cr);
        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
            spawn_objective_map(
                cell,
                format!("{JOB_MAP_PREFIX}{index}"),
                row.objective,
                Some(row.id.clone()),
                icons,
            );
            spawn_assigned_verbs(cell, index, row, icons);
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

/// The Goal section: the goal's title as its head, then its table of one
/// row per step.
fn spawn_goal(
    section: &mut ChildSpawnerCommands,
    goal: &GoalView,
    picked: Option<&JobsPickType>,
    icons: &InterfaceIcons,
) {
    section.spawn(block_header(goal.title.clone(), ""));
    section
        .spawn(data_table(GOAL_COLUMNS, None))
        .with_children(|table| {
            for (index, step) in goal.steps.iter().enumerate() {
                spawn_goal_row(table, index, step, picked, icons);
            }
        });
}

/// One Goal row: muted unless it is the current step, whose code is lit.
fn spawn_goal_row(
    table: &mut ChildSpawnerCommands,
    index: usize,
    step: &GoalStepRow,
    picked: Option<&JobsPickType>,
    icons: &InterfaceIcons,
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
        spawn_title_cell(cells, &cols[1], step.line.label.clone());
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
            "",
        );
        spawn_reward_cell(cells, &cols[3], step.reward_cr.into());
        cells
            .spawn(table_cell(&cols[4]))
            .with_children(|cell| spawn_goal_verbs(cell, index, step, icons));
    });
}

/// A Goal row's verbs: on the current step, the claim once its line is
/// met or its refusal; on a paid step, when it was paid. The X's box after it stays empty,
/// so the claim stands where an Assigned row's does.
fn spawn_goal_verbs(
    cell: &mut ChildSpawnerCommands,
    index: usize,
    step: &GoalStepRow,
    icons: &InterfaceIcons,
) {
    match (&step.state, &step.ago) {
        (
            GoalStepStateType::Current {
                hand_in: HandInSlotType::Refused { word, hint },
            },
            _,
        ) => spawn_refusal(cell, word, hint),
        (
            GoalStepStateType::Current {
                hand_in: HandInSlotType::Claim,
            },
            _,
        ) => {
            cell.spawn((
                Name::new(GOAL_HAND_IN),
                claim(icons),
                GoalHandInButton(index),
            ))
            .observe(on_goal_hand_in_button);
        }
        (GoalStepStateType::Paid(_), Some(ago)) => {
            cell.spawn(cell_text(format!("Paid {ago}"), CellInkType::Body));
        }
        _ => {}
    }
    cell.spawn(icon_box());
}
