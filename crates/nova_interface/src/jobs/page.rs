//! The Jobs pane's parts as spawned: the Available, Assigned and Goal
//! sections of the table panel, each row ending in its verbs column: the
//! objective's Map, the row's verb and its X.

use bevy::prelude::*;
use nova_events::prelude::SectorCoord;
use nova_gameplay::prelude::{cr_digits, JobId, JOB_OFFER_REFRESH_FEE_CR};
use nova_ui::{prelude::*, theme::UiColorType};

use super::{
    discard_hint, on_goal_hand_in_button, on_hail_decline, on_job_button, on_job_drop_button,
    on_job_refresh_button, on_job_row, on_show_on_map, AssignedRow, AvailableRow, GoalHandInButton,
    GoalStepRow, GoalStepStateType, GoalView, HailDeclineButton, HandInSlotType, JobActionButton,
    JobAskStepType, JobDropButton, JobListType, JobRefreshButton, JobRow, JobShowOnMap,
    JobsPickType, SectionsView, GOAL_HAND_IN, JOBS_ASSIGNED, JOBS_ASSIGNED_ROW_PREFIX,
    JOBS_AVAILABLE, JOBS_AVAILABLE_ROW_PREFIX, JOBS_GOAL, JOBS_GOAL_STEP_PREFIX, JOB_ACCEPT_PREFIX,
    JOB_ASK_BACK, JOB_ASK_CONFIRM, JOB_DROP_PREFIX, JOB_HAIL_DECLINE, JOB_HAND_IN_AT_PREFIX,
    JOB_HAND_IN_PREFIX, JOB_MAP_PREFIX, JOB_OFFER_MAP_PREFIX, JOB_REFRESH_PREFIX,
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
/// `FULL` tag in the verb's place or a paid time such as `Paid 59 min
/// ago`, and the cell's sides.
const VERBS_PX: f32 = 160.0;

/// The Step column in a narrow UI: a goal step's code.
const STEP_NARROW: ColumnWidthType = ColumnWidthType::Px(56.0);
/// The bar column in a narrow UI: the figure without its bar.
const FIGURE_NARROW: ColumnWidthType = ColumnWidthType::Px(70.0);
/// The Reward column in a narrow UI.
const REWARD_NARROW: ColumnWidthType = ColumnWidthType::Px(78.0);
/// The verbs column in a narrow UI: three icon boxes and the cell's sides.
const VERBS_NARROW: ColumnWidthType = ColumnWidthType::Px(98.0);

/// The Available table's columns.
const AVAILABLE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)).wide_only(),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Time left", ColumnWidthType::Px(BAR_COLUMN_PX)).narrow(FIGURE_NARROW),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX))
        .end()
        .narrow(REWARD_NARROW),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX))
        .end()
        .narrow(VERBS_NARROW),
];

/// The Assigned table's columns: the same widths as Available.
const ASSIGNED_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Type", ColumnWidthType::Px(TYPE_PX)).wide_only(),
    TableColumn::new("Job", ColumnWidthType::Share(1.0)),
    TableColumn::new("Progress", ColumnWidthType::Px(BAR_COLUMN_PX)).narrow(FIGURE_NARROW),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX))
        .end()
        .narrow(REWARD_NARROW),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX))
        .end()
        .narrow(VERBS_NARROW),
];

/// The Goal table's columns: the same widths again.
const GOAL_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Step", ColumnWidthType::Px(TYPE_PX)).narrow(STEP_NARROW),
    TableColumn::new("Goal", ColumnWidthType::Share(1.0)),
    TableColumn::new("Progress", ColumnWidthType::Px(BAR_COLUMN_PX)).narrow(FIGURE_NARROW),
    TableColumn::new("Reward", ColumnWidthType::Px(REWARD_PX))
        .end()
        .narrow(REWARD_NARROW),
    TableColumn::new("", ColumnWidthType::Px(VERBS_PX))
        .end()
        .narrow(VERBS_NARROW),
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
        cell.spawn((
            Node {
                width: px(CELL_BAR_PX),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                ..default()
            },
            NarrowFitType::Hidden,
        ))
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
        row_name(JOBS_AVAILABLE_ROW_PREFIX, index),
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
        cells
            .spawn(table_cell(&cols[4]))
            .with_children(|cell| spawn_verbs(cell, &available_verbs(index, row), icons));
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

/// One icon's box in the verbs column.
fn icon_box() -> Node {
    Node {
        width: px(ICON_BUTTON_PX),
        height: px(ICON_BUTTON_PX),
        flex_shrink: 0.0,
        ..default()
    }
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
        row_name(JOBS_ASSIGNED_ROW_PREFIX, index),
        JobsPickType::Job(row.id.clone()),
        picked,
        false,
    )
    .with_children(|cells| {
        spawn_type_cell(cells, &cols[0], icons, row.icon, row.kind);
        spawn_title_cell(cells, &cols[1], held_title(&row.code, &row.title));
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
                progress_text(row.have, row.need),
                row.short,
                &row.sources,
            );
        }
        spawn_reward_cell(cells, &cols[3], row.reward_cr);
        cells
            .spawn(table_cell(&cols[4]))
            .with_children(|cell| spawn_verbs(cell, &assigned_verbs(index, row), icons));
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
        row_name(JOBS_GOAL_STEP_PREFIX, index),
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
            progress_text(step.line.have, step.line.need),
            false,
            "",
        );
        spawn_reward_cell(cells, &cols[3], step.reward_cr.into());
        cells
            .spawn(table_cell(&cols[4]))
            .with_children(|cell| spawn_verbs(cell, &goal_verbs(index, step), icons));
    });
}

/// The `Name` of row `index` of the section whose rows take `prefix`.
pub(super) fn row_name(prefix: &str, index: usize) -> String {
    format!("{prefix}{index}")
}

/// The hover of a row's Map.
const SHOW_ON_MAP: &str = "Show on map";

/// A progress figure as a bar cell reads it: `3 / 10`.
pub(super) fn progress_text(have: impl std::fmt::Display, need: impl std::fmt::Display) -> String {
    format!("{have} / {need}")
}

/// An Assigned row's Job cell: its `JOB-n`, then the title.
pub(super) fn held_title(code: &str, title: &str) -> String {
    format!("{code}  {title}")
}

/// A paid goal step's verb text: `Paid 3 min ago`.
fn paid_text(ago: &str) -> String {
    format!("Paid {ago}")
}

/// One button of a row's verbs column, as the page spawns it and the
/// player view reads it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct JobVerb {
    /// The button's `Name`.
    pub(super) name: String,
    pub(super) kind: JobVerbType,
    /// The gate the button carries; `None` for a button that carries none
    /// and always works.
    pub(super) gate: Option<VerbGate>,
    /// Its hover; empty for none.
    pub(super) hint: String,
}

/// What a verbs-column button does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum JobVerbType {
    /// A row's Map: opens the Sectors view on the objective's cell.
    Map(JobShowOnMap),
    /// A held job's hand-in station mark: opens the Sectors view on it.
    HandInAt(JobShowOnMap),
    /// Accept on an offer.
    Accept(JobActionButton),
    /// The Hand in claim on a held job.
    HandIn(JobActionButton),
    /// The Hand in claim on the current goal step: its index.
    GoalHandIn(usize),
    /// The hail offer's Decline.
    Decline,
    /// A held job's Drop, Confirm or Back.
    Drop(JobDropButton),
    /// A board offer's paid Drop, Confirm or Back.
    Refresh(JobRefreshButton),
}

impl JobVerbType {
    /// The verb's word, as a player names the button.
    pub(super) fn word(&self) -> &'static str {
        let step = |step: JobAskStepType| match step {
            JobAskStepType::Ask => "Drop",
            JobAskStepType::Confirm => "Confirm",
            JobAskStepType::Back => "Back",
        };
        match self {
            Self::Map(_) => "Map",
            Self::HandInAt(_) => "Hand in at",
            Self::Accept(_) => "Accept",
            Self::HandIn(_) | Self::GoalHandIn(_) => "Hand in",
            Self::Decline => "Decline",
            Self::Drop(button) => step(button.step),
            Self::Refresh(button) => step(button.step),
        }
    }
}

/// What stands in a row's verb place, between its Map box and its X box.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum VerbPlaceType {
    /// A button.
    Button(JobVerb),
    /// A refused hand-in: its word as a tag, its hover the refusal.
    Refused { word: &'static str, hint: String },
    /// A paid goal step: when it was paid.
    Paid(String),
    /// An empty icon box, so the X stands in its column.
    EmptyBox,
    /// Nothing.
    Nothing,
}

/// A row's verbs column: the Map box, the verb place and the X box. The one
/// rule [`spawn_verbs`] draws and the player view reads, so the two cannot
/// name different buttons.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RowVerbs {
    /// The Map box: `None` for a row with no Map box (a goal step), and
    /// `Some(None)` for an empty box (an offer whose target is gone).
    pub(super) map: Option<Option<JobVerb>>,
    pub(super) verb: VerbPlaceType,
    /// The X box's button; the box stands empty with none. A goal step's
    /// box is always empty.
    pub(super) x: Option<JobVerb>,
}

/// An ask's Back, in the verb place.
fn back(kind: JobVerbType) -> JobVerb {
    JobVerb {
        name: JOB_ASK_BACK.to_string(),
        kind,
        gate: None,
        hint: "Back".to_string(),
    }
}

/// An ask's Confirm, in the X box, gated as the X was.
fn confirm(kind: JobVerbType, gate: VerbGate, cost: String) -> JobVerb {
    JobVerb {
        name: JOB_ASK_CONFIRM.to_string(),
        kind,
        gate: Some(gate),
        hint: cost,
    }
}

/// A row's Map, on `objective`, lighting `job`'s row there.
fn map_verb(name: String, objective: SectorCoord, job: Option<JobId>) -> JobVerb {
    JobVerb {
        name,
        kind: JobVerbType::Map(JobShowOnMap {
            mark: MapChartMarkType::Cell(objective),
            job,
        }),
        gate: None,
        hint: SHOW_ON_MAP.to_string(),
    }
}

/// An Available row's verbs: the Map, while the target stands; Accept,
/// its hover the refusal; then the X: the hail offer's Decline, at one
/// press, or a board offer's paid Drop, which asks. A paid Drop that cannot
/// happen here, such as on a scripted posting, leaves its box empty, so every
/// Accept stands in one column. While the Drop asks, Back takes Accept's
/// place and Confirm the X's.
pub(super) fn available_verbs(index: usize, row: &AvailableRow) -> RowVerbs {
    let map = Some(
        row.objective
            .map(|objective| map_verb(format!("{JOB_OFFER_MAP_PREFIX}{index}"), objective, None)),
    );
    let step = |step| {
        JobVerbType::Refresh(JobRefreshButton {
            step,
            id: row.id.clone(),
        })
    };
    if row.asking {
        return RowVerbs {
            map,
            verb: VerbPlaceType::Button(back(step(JobAskStepType::Back))),
            x: Some(confirm(
                step(JobAskStepType::Confirm),
                row.drop.clone(),
                discard_hint(JOB_OFFER_REFRESH_FEE_CR),
            )),
        };
    }
    let accept = JobVerb {
        name: format!("{JOB_ACCEPT_PREFIX}{index}"),
        kind: JobVerbType::Accept(JobActionButton {
            list: if row.hail {
                JobListType::Hail
            } else {
                JobListType::Posted
            },
            id: row.id.clone(),
        }),
        gate: Some(row.accept.clone()),
        hint: row.accept_hint.clone(),
    };
    let x = if row.hail {
        Some(JobVerb {
            name: JOB_HAIL_DECLINE.to_string(),
            kind: JobVerbType::Decline,
            gate: Some(row.drop.clone()),
            hint: discard_hint(0),
        })
    } else if row.drop != VerbGate::Hidden {
        Some(JobVerb {
            name: format!("{JOB_REFRESH_PREFIX}{index}"),
            kind: step(JobAskStepType::Ask),
            gate: Some(row.drop.clone()),
            hint: discard_hint(JOB_OFFER_REFRESH_FEE_CR),
        })
    } else {
        None
    };
    RowVerbs {
        map,
        verb: VerbPlaceType::Button(accept),
        x,
    }
}

/// An Assigned row's verbs: the Map, the hand-in place, then the X, Drop,
/// which asks. The hand-in place is the claim, the hand-in station's mark
/// or the refusal's tag, or an empty box ([`HandInSlotType`]). While Drop
/// asks, Back takes the hand-in place and Confirm the X's.
pub(super) fn assigned_verbs(index: usize, row: &AssignedRow) -> RowVerbs {
    let map = Some(Some(map_verb(
        format!("{JOB_MAP_PREFIX}{index}"),
        row.objective,
        Some(row.id.clone()),
    )));
    let step = |step| {
        JobVerbType::Drop(JobDropButton {
            step,
            id: row.id.clone(),
        })
    };
    if row.asking {
        return RowVerbs {
            map,
            verb: VerbPlaceType::Button(back(step(JobAskStepType::Back))),
            x: Some(confirm(
                step(JobAskStepType::Confirm),
                VerbGate::Ready,
                discard_hint(0),
            )),
        };
    }
    let verb = match &row.hand_in {
        HandInSlotType::Claim => VerbPlaceType::Button(JobVerb {
            name: format!("{JOB_HAND_IN_PREFIX}{index}"),
            kind: JobVerbType::HandIn(JobActionButton {
                list: if row.hail {
                    JobListType::HailHeld
                } else {
                    JobListType::Held
                },
                id: row.id.clone(),
            }),
            gate: None,
            hint: String::new(),
        }),
        HandInSlotType::Station { mark, name } => VerbPlaceType::Button(JobVerb {
            name: format!("{JOB_HAND_IN_AT_PREFIX}{index}"),
            kind: JobVerbType::HandInAt(JobShowOnMap {
                mark: mark.clone(),
                job: None,
            }),
            gate: None,
            hint: format!("Hand in at {name}"),
        }),
        HandInSlotType::Refused { word, hint } => VerbPlaceType::Refused {
            word,
            hint: hint.clone(),
        },
        HandInSlotType::Empty => VerbPlaceType::EmptyBox,
    };
    RowVerbs {
        map,
        verb,
        x: Some(JobVerb {
            name: format!("{JOB_DROP_PREFIX}{index}"),
            kind: step(JobAskStepType::Ask),
            gate: None,
            hint: discard_hint(0),
        }),
    }
}

/// A Goal row's verbs: on the current step, the claim once its line is met
/// or its refusal; on a paid step, when it was paid. No Map, and the X's box
/// stays empty, so the claim stands where an Assigned row's does.
pub(super) fn goal_verbs(index: usize, step: &GoalStepRow) -> RowVerbs {
    let verb = match (&step.state, &step.ago) {
        (
            GoalStepStateType::Current {
                hand_in: HandInSlotType::Refused { word, hint },
            },
            _,
        ) => VerbPlaceType::Refused {
            word,
            hint: hint.clone(),
        },
        (
            GoalStepStateType::Current {
                hand_in: HandInSlotType::Claim,
            },
            _,
        ) => VerbPlaceType::Button(JobVerb {
            name: GOAL_HAND_IN.to_string(),
            kind: JobVerbType::GoalHandIn(index),
            gate: None,
            hint: String::new(),
        }),
        (GoalStepStateType::Paid(_), Some(ago)) => VerbPlaceType::Paid(paid_text(ago)),
        _ => VerbPlaceType::Nothing,
    };
    RowVerbs {
        map: None,
        verb,
        x: None,
    }
}

/// Spawn a row's verbs column: the Map box, the verb place, then the X box.
fn spawn_verbs(cell: &mut ChildSpawnerCommands, verbs: &RowVerbs, icons: &InterfaceIcons) {
    if let Some(map) = &verbs.map {
        cell.spawn(icon_box()).with_children(|slot| {
            if let Some(verb) = map {
                spawn_verb(slot, verb, icons);
            }
        });
    }
    match &verbs.verb {
        VerbPlaceType::Button(verb) => spawn_verb(cell, verb, icons),
        VerbPlaceType::Refused { word, hint } => spawn_refusal(cell, word, hint),
        VerbPlaceType::Paid(text) => {
            cell.spawn(cell_text(text.clone(), CellInkType::Body));
        }
        VerbPlaceType::EmptyBox => {
            cell.spawn(icon_box());
        }
        VerbPlaceType::Nothing => {}
    }
    cell.spawn(icon_box()).with_children(|slot| {
        if let Some(verb) = &verbs.x {
            spawn_verb(slot, verb, icons);
        }
    });
}

/// Spawn one verbs-column button with its observer.
fn spawn_verb(parent: &mut ChildSpawnerCommands, verb: &JobVerb, icons: &InterfaceIcons) {
    let name = Name::new(verb.name.clone());
    let mut button = match &verb.kind {
        JobVerbType::Map(show) => {
            let mut button = parent.spawn((
                name,
                icon_image_button(
                    IconButtonType::Confirm,
                    icons.chart(ChartIconType::Sector),
                    verb.hint.clone(),
                ),
                ButtonCueType::Owned,
                show.clone(),
            ));
            button.observe(on_show_on_map);
            button
        }
        JobVerbType::HandInAt(show) => {
            let mut button = parent.spawn((
                name,
                icon_image_button(
                    IconButtonType::Confirm,
                    icons.chart(ChartIconType::Station),
                    verb.hint.clone(),
                ),
                ButtonCueType::Owned,
                show.clone(),
            ));
            button.observe(on_show_on_map);
            button
        }
        JobVerbType::Accept(action) => {
            let mut button = parent.spawn((
                name,
                icon_button(IconButtonType::Confirm, CHECK_GLYPH, verb.hint.clone()),
                ButtonCueType::Owned,
                action.clone(),
            ));
            button.observe(on_job_button);
            button
        }
        JobVerbType::HandIn(action) => {
            let mut button = parent.spawn((name, claim(icons), action.clone()));
            button.observe(on_job_button);
            button
        }
        JobVerbType::GoalHandIn(step) => {
            let mut button = parent.spawn((name, claim(icons), GoalHandInButton(*step)));
            button.observe(on_goal_hand_in_button);
            button
        }
        JobVerbType::Decline => {
            let mut button = parent.spawn((
                name,
                icon_button(IconButtonType::Delete, CLOSE_GLYPH, verb.hint.clone()),
                ButtonCueType::Owned,
                HailDeclineButton,
            ));
            button.observe(on_hail_decline);
            button
        }
        JobVerbType::Drop(step) => {
            let mut button = spawn_step(parent, name, step.step, &verb.hint);
            button.insert(step.clone()).observe(on_job_drop_button);
            button
        }
        JobVerbType::Refresh(step) => {
            let mut button = spawn_step(parent, name, step.step, &verb.hint);
            button.insert(step.clone()).observe(on_job_refresh_button);
            button
        }
    };
    if let Some(gate) = &verb.gate {
        button.insert(gate.clone());
    }
}

/// An ask's step button: the X that asks, the Confirm lit red in its place,
/// or Back with its own back cue.
fn spawn_step<'a>(
    parent: &'a mut ChildSpawnerCommands,
    name: Name,
    step: JobAskStepType,
    hint: &str,
) -> EntityCommands<'a> {
    match step {
        JobAskStepType::Ask => parent.spawn((
            name,
            icon_button(IconButtonType::Delete, CLOSE_GLYPH, hint.to_string()),
            ButtonCueType::Owned,
        )),
        JobAskStepType::Confirm => parent.spawn((
            name,
            icon_button(IconButtonType::Delete, CLOSE_GLYPH, hint.to_string()),
            IconButtonArmed,
            ButtonCueType::Owned,
        )),
        JobAskStepType::Back => parent.spawn((
            name,
            icon_button(IconButtonType::Dismiss, BACK_GLYPH, hint.to_string()),
            ButtonCueType::Back,
        )),
    }
}
