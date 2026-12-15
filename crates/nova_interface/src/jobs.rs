//! The TAB interface's Jobs pane: the jobs the player can take now, the
//! jobs the player holds and the start role's goal, on one table panel.
//!
//! The panel holds three sections of the same column widths, each under its
//! head and its column heads, with no count. A section with no row keeps
//! both.
//!
//! - Available: the standing hail offer ([`Encounters::offer`]) first, then,
//!   docked at a living station, each offer of its board
//!   the player neither holds nor completed and whose window has not passed.
//!   The head names the board's station. Columns: Type (kind icon and name),
//!   Job, Time left (bar and minutes), Reward.
//! - Assigned: every held job. Columns: Type, Job (its `JOB-n` and title),
//!   Progress, Reward. Progress is the `have / need` bar, its count red
//!   while short and its hover where to get the item (a recipe on board, a
//!   charted station's stock); a `Done` chip once only the hand-in is left
//!   ([`Jobs::is_ready`]), docked or not.
//! - Goal: headed by the goal's title, the start role's goal steps in chain
//!   order ([`GoalProgress`]). Columns: Step (the `GOAL-n` code), Goal (the
//!   step's line), Progress, Reward. A paid step and a later step are muted;
//!   the current step ([`open_objectives`]) has a lit code. A role with no
//!   goal has no Goal section.
//!
//! A Job cell ends in `...` when the title does not fit; its hover reads the
//! title whole.
//!
//! A row is picked only by its press or by its X ([`JobsRuntime`]). The pick
//! lights the row and goes when the row goes.
//!
//! Every row ends in the verbs column, the same width in each section: a
//! Map box, the row's verb, then the X's box, each [`ICON_BUTTON_PX`] wide.
//!
//! - Map, a sector mark with the hover `Show on map`, on an offer or a held
//!   job. It opens the Map's Sectors view on the cell the Map marks the job
//!   in ([`job_cell`]): the cell of the wreck, the hauler, the caller or the
//!   hull, or of the posting station for a procurement. The cell is selected
//!   ([`MapRuntime::chart_show`]) and a held job's row lit there
//!   ([`MapRuntime::chart_job`]). An offer whose target is gone and a goal
//!   step have no Map.
//! - Accept, a check, on an offer: no hover while it works; while refused,
//!   why, such as `Needs a docking section` or `Cargo too small: needs 120 kg,
//!   has 100 kg`. Disabled while the hull lacks a part, tagged `GONE` when
//!   the target is gone.
//! - On a held station job, Hand in, a green credit claim with no hover,
//!   once [`plan_job_hand_in`] allows it. Until then, while the work is left
//!   or the player is docked elsewhere, a station mark with the hover `Hand
//!   in at <station>` opens the Sectors view with the hand-in station
//!   selected, or its cell while the chart has not found it. Done and docked
//!   there but refused, it reads the refusal: `NO FUNDS` while the station
//!   cannot pay, `FULL` while the reward would overflow the balance, each
//!   with its hover.
//! - On a held hail job, the claim once [`plan_hail_hand_in`] allows it,
//!   docked with the caller, or `FULL` while the reward would overflow the
//!   balance ([`plan_hail_pay`]). Away from the caller the box is empty:
//!   its Map finds it.
//! - On the current goal step, the claim once its line is met, or `FULL`
//!   while its reward would overflow the balance. A paid step reads when it
//!   was paid, muted.
//! - The X: on a board offer, the paid Drop, hover `Discard <fee> cr`; on
//!   the hail offer, Decline, and on a held job, Drop, both free, hover
//!   `Discard`.
//!
//! A Drop asks with Back in the verb's place and Confirm, the X lit red, in
//! the X's, under the pointer that pressed the X; Back puts the X back in
//! the same place. Each step is a press of its own: the ask is a new button.
//!
//! A goal step's Hand in raises a [`GoalHandInCommand`];
//! [`apply_goal_hand_ins`] plans it with [`plan_goal_hand_in`], pays the
//! step's reward to the player with cause `GoalReward` (no station pays),
//! stamps the step in [`GoalRecord`] with the world clock, plays the payout
//! cue, counts the balance up and raises [`GoalStepHandedIn`]. A refusal
//! pays nothing and plays the deny sound.
//!
//! Accept and Hand in raise a [`JobAcceptCommand`] or a
//! [`JobHandInCommand`]; [`apply_job_commands`] plans it with
//! [`plan_board_accept`], the plan the pane gates Accept on, or
//! [`plan_job_hand_in`], moves the goods and the credits, moves the job in
//! [`Jobs`] and raises [`JobAccepted`] so the open world puts the job's
//! bodies in place. The result plays one sound and the changed balance and
//! lists show it; the buttons are silent on press. A paid hand-in plays the
//! payout cue in place of the click, and the pane head counts the balance
//! up with the gain beside it ([`BalanceCountUp`]).
//!
//! Drop asks first and picks its row. Picking another row or Escape cancels
//! the ask. On a held job, Confirm raises a [`JobDropCommand`], and
//! [`apply_job_commands`] drops the job ([`Jobs::drop`]) with no payout,
//! whatever station it is docked at, and takes out the bodies its accept put
//! in the world, as a loss does. A drop of a job no longer held is refused
//! with the deny sound.
//!
//! On a board offer, docked at its issuing station, Drop costs the fee
//! ([`JOB_OFFER_REFRESH_FEE_CR`]) and swaps the offer for a fresh one: it is
//! disabled while the balance is short. Confirm raises a
//! [`JobOfferRefreshCommand`]; [`apply_job_commands`] revalidates the slot
//! is still current, unheld, unexpired and docked before it moves the fee
//! ([`plan_job_offer_refresh`]) and marks the slot for a fresh offer
//! ([`JobPostings::request_paid_refresh`]), same as a hand-in skips the
//! wait. A slot already marked counts as stale, so a second
//! [`JobOfferRefreshCommand`] for the same id, the same frame or the next,
//! refuses instead of paying the fee twice. A refusal, including one an
//! accept the same frame raises by holding the job first, changes nothing
//! and plays the deny sound.
//!
//! The standing hail offer is the first Available row, in space and docked:
//! its window counts down from [`HAIL_OFFER_SECONDS`], Accept is gated by
//! [`plan_hail_accept`] and its X, Decline, declines at one press, with no
//! fee and no confirm. Both raise a [`HailAnswerCommand`], which the open
//! world's encounter director answers; its [`HailAnswered`] plays the one
//! cue. The accept, by the press or by the dock with the caller, moves the
//! offer to Assigned. A hail job names its caller as target and hand-in: the
//! dock with that hull does and pays it. While that dock holds and the goods
//! are aboard, the claim shows ([`plan_hail_hand_in`]): the press raises the
//! hand-in answer, so goods that came aboard after the clamp closed need no
//! second dock. The paid line on the HUD plays that payout's sound.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `page` | The sections and their rows as spawned, and each row's verbs rule. |
//!
//! Touch this module when changing what the sections show, what gates an
//! offer, or what a hand-in moves.

mod page;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use bevy::{
    ecs::system::{RunSystemOnce, SystemParam},
    input::mouse::MouseWheel,
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::Activate,
};
use nova_events::prelude::{CreditChangeCauseType, GeneratedBodyId, JobDropCauseType, SectorCoord};
use nova_gameplay::prelude::*;
use nova_ship::prelude::CraftStations;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, screen::drive_wheel_scroll};
use nova_world_base::prelude::{record_merit, run_hail_answer, HailAnswerRefusalType, PlayerHull};

use self::page::{spawn_sections, JobVerb, RowVerbs, VerbPlaceType};
use crate::{
    hull::{StationSite, StationSiteType},
    icons::{InterfaceIcons, JobIconType},
    map::{job_cell, MapChartMarkType, MapRuntime},
    observe::{
        GoalSectionView, GoalStepPhaseType, GoalStepView, HeldJobView, JobOfferView, JobsPaneView,
        VerbView,
    },
    pane::{ActionCue, ActionOutcomeType, BalanceCountUp, InterfacePaneType},
};

/// Glob-import surface: `use nova_interface::jobs::prelude::*`.
pub mod prelude {
    pub use super::{
        jobs_view, run_job_command, run_job_operation, GoalHandInCommand, JobAcceptCommand,
        JobCommandRefusal, JobCommandRefusalType, JobHandInCommand, JobOperationDone,
        JobOperationRefusalType, JobOperationType, JobRowType, JobVerbType, JobsRuntime,
        GOAL_HAND_IN, JOBS_ASSIGNED, JOBS_ASSIGNED_ROW_PREFIX, JOBS_AVAILABLE,
        JOBS_AVAILABLE_ROW_PREFIX, JOBS_GOAL, JOBS_GOAL_STEP_PREFIX, JOBS_PANE, JOB_ACCEPT_PREFIX,
        JOB_ASK_BACK, JOB_ASK_CONFIRM, JOB_DROP_PREFIX, JOB_HAIL_DECLINE, JOB_HAND_IN_AT_PREFIX,
        JOB_HAND_IN_PREFIX, JOB_MAP_PREFIX, JOB_OFFER_MAP_PREFIX, JOB_REFRESH_PREFIX,
    };
}

/// The `Name` of the pane's body: the table panel.
pub const JOBS_PANE: &str = "JobsPane";
/// The `Name` of the Available section.
pub const JOBS_AVAILABLE: &str = "JobsAvailable";
/// The `Name` of the Assigned section.
pub const JOBS_ASSIGNED: &str = "JobsAssigned";
/// The `Name` of the Goal section, present while the start role has a goal.
pub const JOBS_GOAL: &str = "JobsGoal";
/// The `Name` prefix of an Available row: `JobsAvailableRow-<row>`, from 0.
pub const JOBS_AVAILABLE_ROW_PREFIX: &str = "JobsAvailableRow-";
/// The `Name` prefix of an Assigned row: `JobsAssignedRow-<row>`, from 0.
pub const JOBS_ASSIGNED_ROW_PREFIX: &str = "JobsAssignedRow-";
/// The `Name` prefix of a Goal row: `JobsGoalStep-<step>`, the step's index
/// in the chain.
pub const JOBS_GOAL_STEP_PREFIX: &str = "JobsGoalStep-";
/// The `Name` prefix of an Available row's Accept icon: `JobAccept-<row>`,
/// the row's index as in [`JOBS_AVAILABLE_ROW_PREFIX`].
pub const JOB_ACCEPT_PREFIX: &str = "JobAccept-";
/// The `Name` prefix of an Available row's Map icon: `JobOfferMap-<row>`,
/// the row's index as in [`JOBS_AVAILABLE_ROW_PREFIX`].
pub const JOB_OFFER_MAP_PREFIX: &str = "JobOfferMap-";
/// The `Name` prefix of an Assigned row's Map icon: `JobMap-<row>`, the
/// row's index as in [`JOBS_ASSIGNED_ROW_PREFIX`].
pub const JOB_MAP_PREFIX: &str = "JobMap-";
/// The `Name` prefix of an Assigned row's hand-in station mark:
/// `JobHandInAt-<row>`, the row's index as in [`JOBS_ASSIGNED_ROW_PREFIX`].
pub const JOB_HAND_IN_AT_PREFIX: &str = "JobHandInAt-";
/// The `Name` prefix of an Assigned row's Hand in claim: `JobHandIn-<row>`,
/// the row's index as in [`JOBS_ASSIGNED_ROW_PREFIX`].
pub const JOB_HAND_IN_PREFIX: &str = "JobHandIn-";
/// The `Name` of the current goal step's Hand in claim, at the end of its
/// Goal row.
pub const GOAL_HAND_IN: &str = "GoalHandIn";
/// The `Name` prefix of an Assigned row's Drop icon: `JobDrop-<row>`, the
/// row's index as in [`JOBS_ASSIGNED_ROW_PREFIX`]. It asks.
pub const JOB_DROP_PREFIX: &str = "JobDrop-";
/// The `Name` prefix of a board offer's paid Drop icon: `JobRefresh-<row>`,
/// the Available row's index. It asks.
pub const JOB_REFRESH_PREFIX: &str = "JobRefresh-";
/// The `Name` of the Back that takes the verb's box in the asking row.
pub const JOB_ASK_BACK: &str = "JobAskBack";
/// The `Name` of the Confirm that takes the X's box in the asking row.
pub const JOB_ASK_CONFIRM: &str = "JobAskConfirm";
/// The `Name` of the hail offer row's Decline icon.
pub const JOB_HAIL_DECLINE: &str = "JobHailDecline";

/// A request to accept the posted job `id` off the docked station's board,
/// raised by Accept on a board offer.
#[derive(Message, Clone, Debug)]
pub struct JobAcceptCommand {
    /// The posted job.
    pub id: JobId,
}

/// A request to hand the held job `id` in at the docked station, raised by
/// Hand in on a held job.
#[derive(Message, Clone, Debug)]
pub struct JobHandInCommand {
    /// The held job.
    pub id: JobId,
}

/// A request to hand the role goal's step `step` in, raised by its Hand in.
/// It needs no dock: a goal step is handed in from anywhere.
#[derive(Message, Clone, Copy, Debug)]
pub struct GoalHandInCommand {
    /// The step's index in the chain.
    pub step: usize,
}

/// A confirmed request to drop the held job `id`, raised only by Confirm
/// while a held job's Drop asks.
#[derive(Message, Clone, Debug)]
pub(crate) struct JobDropCommand {
    /// The held job.
    pub(crate) id: JobId,
}

/// A confirmed request to pay the fee ([`JOB_OFFER_REFRESH_FEE_CR`]) that
/// swaps the current, unheld board offer `id` ahead of its window for a
/// fresh one, raised only by Confirm while a board offer's Drop asks.
/// [`apply_job_commands`] revalidates the slot's live state before it moves
/// the fee, rather than trusting the ask.
#[derive(Message, Clone, Debug)]
pub(crate) struct JobOfferRefreshCommand {
    /// The posted offer.
    pub(crate) id: JobId,
}

/// What a Jobs row stands for: a job, offered or held, or a goal step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JobsPickType {
    /// An Available or an Assigned row. A job keeps its id across the
    /// accept, so the pick follows it from Available to Assigned.
    Job(JobId),
    /// A Goal row: the step's index in the chain.
    Goal(usize),
}

/// What the Jobs pane shows beyond the records: the picked row, the drop
/// that waits for its confirm and the result cue. Kept while the interface
/// is closed, like the pane itself. [`update_jobs_pane`] clears a pick no
/// row shows, and an ask for a job no longer held or offered, or not
/// picked.
#[derive(Resource, Default, Debug)]
pub struct JobsRuntime {
    /// The lit row, picked by its press or its X.
    pub(crate) picked: Option<JobsPickType>,
    /// The held job whose Drop was pressed: its row asks Confirm or Back.
    pub(crate) confirm_drop: Option<JobId>,
    /// The board offer whose Drop was pressed: its row asks Confirm or
    /// Back.
    pub(crate) confirm_refresh: Option<JobId>,
    /// The last command result's sound.
    pub cue: ActionCue,
    /// The pane body the sections were last built into, and the sections
    /// as built: what the pane shows, read back by [`observe_jobs`].
    pub(crate) built: (Option<Entity>, Option<SectionsView>),
}

impl JobsRuntime {
    /// Cancel a drop or refresh ask, as Back does. Returns whether one was
    /// up.
    pub(crate) fn clear_ask(&mut self) -> bool {
        let asking = self.confirm_drop.is_some() || self.confirm_refresh.is_some();
        self.confirm_drop = None;
        self.confirm_refresh = None;
        asking
    }
}

/// The pane's body, rebuilt in parts by [`update_jobs_pane`].
#[derive(Component)]
pub(crate) struct JobsPaneMarker;

/// The table panel's scroll container: the three sections.
#[derive(Component)]
pub(crate) struct JobsSections;

/// A row of a section: a press picks it.
#[derive(Component, Clone, Debug)]
pub(crate) struct JobRow(pub(crate) JobsPickType);

/// Which kind of job a verb acts for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum JobListType {
    /// A board offer: Accept.
    Posted,
    /// A held station job: Hand in.
    Held,
    /// The standing hail offer: Accept, docked or not.
    Hail,
    /// The held hail job: Hand in, docked with its caller.
    HailHeld,
}

/// The hail offer's Decline.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct HailDeclineButton;

/// Accept or Hand in.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct JobActionButton {
    pub(crate) list: JobListType,
    pub(crate) id: JobId,
}

/// Which step of Drop's two-press ask a button takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum JobAskStepType {
    /// Drop: ask for a confirm.
    Ask,
    /// Confirm: raise the command.
    Confirm,
    /// Back: keep the job or the offer as it was.
    Back,
}

/// A held job's Drop, Confirm or Back.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct JobDropButton {
    pub(crate) step: JobAskStepType,
    pub(crate) id: JobId,
}

/// A board offer's paid Drop, Confirm or Back.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct JobRefreshButton {
    pub(crate) step: JobAskStepType,
    pub(crate) id: JobId,
}

/// The current goal step's Hand in: the step's index in the chain.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct GoalHandInButton(pub(crate) usize);

/// A row's Map or hand-in station mark: the mark it opens the Sectors view
/// on, and the held job whose row it lights there; none for an offer and
/// for the station.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct JobShowOnMap {
    pub(crate) mark: MapChartMarkType,
    pub(crate) job: Option<JobId>,
}

/// Build the Jobs pane body: the table panel, alone in its page row.
pub(crate) fn jobs_body(body: &mut ChildSpawnerCommands) {
    body.spawn((JobsPaneMarker, Name::new(JOBS_PANE), page_split()))
        .with_children(|split| {
            split
                .spawn((
                    Name::new("JobsTablePanel"),
                    page_panel(Val::Auto, Overflow::clip()),
                ))
                .with_child((
                    JobsSections,
                    Node {
                        flex_grow: 1.0,
                        min_height: px(0),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(metrics::GAP_L),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollPosition::default(),
                    Hovered::default(),
                ));
        });
}

/// The bodies a located job can name, read where they stand.
type JobTargets<'w, 's> = Query<
    'w,
    's,
    (
        &'static GeneratedBodyId,
        Option<&'static ShipInventory>,
        Has<NeutralizedMarker>,
    ),
>;

/// Whether the body a recovery or a neutralize names still qualifies: the
/// wreck carries the whole stack, or the hull stands un-neutralized. Read
/// for those two kinds only; every other kind reads `true`.
fn target_standing(job: &Job, q_targets: &JobTargets) -> bool {
    let standing = |body: &GeneratedBodyId| q_targets.iter().find(|(id, _, _)| *id == body);
    match &job.kind {
        JobType::Recover {
            wreck, item, count, ..
        } => standing(wreck)
            .and_then(|(_, hold, _)| hold)
            .is_some_and(|hold| hold.count(item) >= *count),
        JobType::Neutralize { hull, .. } => {
            standing(hull).is_some_and(|(_, _, neutralized)| !neutralized)
        }
        JobType::Procure { .. }
        | JobType::Escort { .. }
        | JobType::Distress { .. }
        | JobType::Supply { .. } => true,
    }
}

/// The docked station the sections and the handler plan against: the
/// player, the station entity and its id, while it is a living station
/// offering Jobs.
fn jobs_partner(
    site: &StationSite,
    q_ids: &Query<&GeneratedBodyId>,
) -> Option<(Entity, Entity, GeneratedBodyId)> {
    let resolved = site.resolve(StationSiteType::Docked)?;
    let (station, true, _) = resolved.partner? else {
        return None;
    };
    let id = q_ids.get(station).ok()?.clone();
    Some((resolved.player, station, id))
}

/// A found station's name, or its id while the chart has no name for it.
pub(crate) fn station_name(chart: &Chart, id: &GeneratedBodyId) -> String {
    chart
        .station(id)
        .and_then(|station| station.summary.as_ref())
        .map_or_else(|| id.to_string(), |summary| summary.name.clone())
}

/// Where the held `job` hands in, as the Map reads it: a hail job is paid
/// docked with its caller, named while its encounter stands; any other job
/// at the station it is sent to.
pub(crate) fn hand_in_name(chart: &Chart, encounters: &Encounters, job: &Job) -> String {
    encounters
        .caller_name(&job.id)
        .map_or_else(|| station_name(chart, &job.target), str::to_string)
}

/// A job's leg as a list writes it: to the tenth of a kilometre under
/// 10 km (`4.2 km`), to the kilometre from there (`33 km`), so the widest
/// is six characters, and nothing for a job with no leg.
pub(crate) fn range_text(leg_m: u32) -> String {
    let tenths = leg_m.saturating_add(50) / 100;
    match (tenths / 10, tenths % 10) {
        (0, 0) => String::new(),
        (10.., _) => format!("{} km", leg_m.saturating_add(500) / 1_000),
        (km, 0) => format!("{km} km"),
        (km, tenth) => format!("{km}.{tenth} km"),
    }
}

/// The time since a goal step was paid: whole minutes under an hour, from
/// `1 min ago`, then whole hours.
fn ago_text(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0).floor() as u64;
    if minutes < 60 {
        format!("{} min ago", minutes.max(1))
    } else {
        format!("{} h ago", minutes / 60)
    }
}

/// How Accept answers a refused accept: hidden where the offer cannot be
/// taken, tagged when its target is gone. The second value is the hover of
/// an Accept that shows: the refusal.
fn accept_gate(refusal: &JobAcceptRefusalType) -> (VerbGate, String) {
    match refusal {
        JobAcceptRefusalType::NotDocked
        | JobAcceptRefusalType::NotPostedHere
        | JobAcceptRefusalType::AlreadyHeld
        | JobAcceptRefusalType::AlreadyDone
        | JobAcceptRefusalType::Expired => (VerbGate::Hidden, String::new()),
        JobAcceptRefusalType::TargetGone => {
            (VerbGate::Tagged("GONE"), "The target is gone".to_string())
        }
    }
}

/// How Accept answers a hull that cannot do the job: disabled, its hover
/// the part the hull lacks.
fn hull_gate(refusal: &JobHullRefusalType) -> (VerbGate, String) {
    let hint = match refusal {
        JobHullRefusalType::HoldTooSmall { need_g, have_g } => format!(
            "Cargo too small: needs {}, has {}",
            kg_text(*need_g),
            kg_text((*have_g).into())
        ),
        JobHullRefusalType::NoClamp => "Needs a docking section".to_string(),
        JobHullRefusalType::NoWeapon => "Needs a weapon section".to_string(),
    };
    (VerbGate::Disabled, hint)
}

/// How Accept answers a refused hail accept: the board's own answers, and
/// disabled while the hull lacks a part.
fn hail_gate(refusal: &HailAcceptRefusalType) -> (VerbGate, String) {
    match refusal {
        HailAcceptRefusalType::Accept(refusal) => accept_gate(refusal),
        HailAcceptRefusalType::Hull(refusal) => hull_gate(refusal),
    }
}

/// How a board offer's paid Drop and its Confirm answer a refused refresh:
/// hidden where no refresh can happen, disabled while the fee is short.
fn offer_refresh_gate(refusal: &JobOfferRefreshRefusalType) -> VerbGate {
    match refusal {
        JobOfferRefreshRefusalType::Stale
        | JobOfferRefreshRefusalType::Held
        | JobOfferRefreshRefusalType::Expired
        | JobOfferRefreshRefusalType::NotDocked => VerbGate::Hidden,
        JobOfferRefreshRefusalType::CreditsShort { .. }
        | JobOfferRefreshRefusalType::CreditOverflow => VerbGate::Disabled,
    }
}

/// The gate and the hover of Accept on a board offer whose accept
/// [`plan_board_accept`] judged `plan`: disabled while the hull lacks a
/// part. A ready Accept has no hover.
fn board_listing(plan: Result<(), BoardAcceptRefusalType>) -> (VerbGate, String) {
    match plan {
        Err(BoardAcceptRefusalType::Hull(refusal)) => hull_gate(&refusal),
        Err(BoardAcceptRefusalType::Accept(refusal)) => accept_gate(&refusal),
        Ok(()) => (VerbGate::Ready, String::new()),
    }
}

/// What a board offer reads where the minutes left go, for an offer with
/// no window: a scenario's posting.
const NO_WINDOW_TEXT: &str = "open";

/// One Available row: a board offer or the standing hail offer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AvailableRow {
    pub(crate) id: JobId,
    pub(crate) icon: JobIconType,
    /// The kind's player-facing name ([`JobType::display_name`]).
    pub(crate) kind: &'static str,
    pub(crate) title: String,
    /// The window left: the share and the minutes. A scenario posting has
    /// no window: a full bar and [`NO_WINDOW_TEXT`].
    pub(crate) time_left: (f32, String),
    pub(crate) reward_cr: u64,
    /// The cell the row's Map opens on ([`job_cell`]); none while the target
    /// is gone.
    pub(crate) objective: Option<SectorCoord>,
    /// The gate of the row's Accept.
    pub(crate) accept: VerbGate,
    /// The hover of the row's Accept: why it refuses, empty while it works.
    pub(crate) accept_hint: String,
    /// The gate of the row's X: Decline on the hail offer, else the paid
    /// Drop, hidden away from the board and on a visit posting.
    pub(crate) drop: VerbGate,
    /// The standing hail offer: its X declines at one press.
    pub(crate) hail: bool,
    /// Its paid Drop was pressed: the row asks Confirm or Back.
    pub(crate) asking: bool,
}

/// What a held job's verb box shows, from the hand-in plan
/// ([`plan_job_hand_in`], [`plan_hail_hand_in`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum HandInSlotType {
    /// The plan allows the hand-in: the claim.
    Claim,
    /// The work is left or the player is docked elsewhere: the hand-in
    /// station's mark and its name.
    Station {
        mark: MapChartMarkType,
        name: String,
    },
    /// Done and docked where it hands in, but refused: the refusal's word
    /// and its hover.
    Refused { word: &'static str, hint: String },
    /// A hail job away from its caller or short of its goods: nothing, as
    /// its Map finds the caller.
    Empty,
}

/// The refusal of a hand-in whose reward would overflow the balance.
fn balance_full() -> HandInSlotType {
    HandInSlotType::Refused {
        word: "FULL",
        hint: "Your balance is full".to_string(),
    }
}

/// One Assigned row: a held job.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AssignedRow {
    pub(crate) id: JobId,
    /// Its `JOB-n`, as the Map and the HUD chip call it.
    pub(crate) code: String,
    pub(crate) icon: JobIconType,
    pub(crate) kind: &'static str,
    pub(crate) title: String,
    pub(crate) have: u32,
    pub(crate) need: u32,
    /// Only the hand-in is left ([`Jobs::is_ready`]): an event job's work is
    /// done, or a procurement's or a recovery's stack is aboard. The
    /// Progress cell reads a `Done` chip, docked or not.
    pub(crate) done: bool,
    /// An item job short of its stack: the count reads red. A located job
    /// is never short: it waits on the work, not the hold.
    pub(crate) short: bool,
    /// Where to get a short item ([`item_sources`]), one line each: the
    /// Progress cell's hover. Empty with none.
    pub(crate) sources: String,
    pub(crate) reward_cr: u64,
    /// The cell the row's Map opens on ([`job_cell`]).
    pub(crate) objective: SectorCoord,
    /// The verb box: the claim, the hand-in station or the refusal.
    pub(crate) hand_in: HandInSlotType,
    /// A hail job: its Hand in answers the caller it is docked with.
    pub(crate) hail: bool,
    /// Its Drop was pressed: the row asks Confirm or Back.
    pub(crate) asking: bool,
}

/// Where a goal step stands in its chain.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GoalStepStateType {
    /// Handed in at this play time.
    Paid(f64),
    /// The first step not paid: the claim once its line is met,
    /// [`balance_full`] while its reward would overflow the balance, else
    /// [`HandInSlotType::Empty`].
    Current { hand_in: HandInSlotType },
    /// After the current step.
    Later,
}

/// One Goal row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GoalStepRow {
    /// `GOAL-n`, numbered from 1.
    pub(crate) code: String,
    pub(crate) line: GoalLine,
    pub(crate) reward_cr: u32,
    pub(crate) state: GoalStepStateType,
    /// When it was paid ([`ago_text`]), for a paid step.
    pub(crate) ago: Option<String>,
}

/// The Goal section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GoalView {
    /// The goal's heading, as the role authored it: the section's head.
    pub(crate) title: String,
    pub(crate) steps: Vec<GoalStepRow>,
}

impl GoalView {
    /// The section for `progress` and `record` at play time `now`, the
    /// current step as [`open_objectives`] lists it in `objectives`, its
    /// reward added to the balance `own_cr`; `None` with no goal.
    fn of(
        progress: &GoalProgress,
        record: &GoalRecord,
        objectives: &[OpenObjectiveType],
        own_cr: u32,
        now: f64,
    ) -> Option<Self> {
        if progress.is_empty() {
            return None;
        }
        let current = objectives.iter().find_map(|objective| match objective {
            OpenObjectiveType::Milestone { step, ready, .. } => Some((*step, *ready)),
            OpenObjectiveType::Job { .. } => None,
        });
        let steps = progress
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let state = match (record.paid_at.get(index), current) {
                    (Some(at), _) => GoalStepStateType::Paid(*at),
                    (None, Some((current, ready))) if current == index => {
                        GoalStepStateType::Current {
                            hand_in: match ready {
                                false => HandInSlotType::Empty,
                                true if own_cr.checked_add(step.reward_cr).is_none() => {
                                    balance_full()
                                }
                                true => HandInSlotType::Claim,
                            },
                        }
                    }
                    (None, _) => GoalStepStateType::Later,
                };
                let ago = match &state {
                    GoalStepStateType::Paid(at) => Some(ago_text(now - *at)),
                    GoalStepStateType::Current { .. } | GoalStepStateType::Later => None,
                };
                GoalStepRow {
                    code: format!("GOAL-{}", index + 1),
                    line: step.line.clone(),
                    reward_cr: step.reward_cr,
                    state,
                    ago,
                }
            })
            .collect();
        Some(Self {
            title: progress.title.clone(),
            steps,
        })
    }
}

/// The three sections as spawned, so they are rebuilt only on a
/// difference.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct SectionsView {
    /// The docked board's station, for the Available head.
    pub(crate) board: Option<String>,
    pub(crate) available: Vec<AvailableRow>,
    pub(crate) assigned: Vec<AssignedRow>,
    pub(crate) goal: Option<GoalView>,
    pub(crate) picked: Option<JobsPickType>,
}

impl SectionsView {
    /// Every row's pick, top to bottom.
    fn picks(&self) -> Vec<JobsPickType> {
        self.available
            .iter()
            .map(|row| JobsPickType::Job(row.id.clone()))
            .chain(
                self.assigned
                    .iter()
                    .map(|row| JobsPickType::Job(row.id.clone())),
            )
            .chain(
                self.goal
                    .iter()
                    .flat_map(|goal| (0..goal.steps.len()).map(JobsPickType::Goal)),
            )
            .collect()
    }
}

/// The hover of a row's X and its Confirm: `Discard`, with the price when
/// the press costs one. A held job's Drop and the hail offer's Decline are
/// free; a board offer's paid Drop costs [`JOB_OFFER_REFRESH_FEE_CR`].
pub(crate) fn discard_hint(cost_cr: u32) -> String {
    match cost_cr {
        0 => "Discard".to_string(),
        cost_cr => format!("Discard {} cr", cr_digits(cost_cr.into())),
    }
}

/// The most of an item the sources list for a short job.
const SOURCES_MAX: usize = 4;

/// Where a short `item` comes from, one line each: each recipe in `aboard`,
/// the recipes the player's research runs on board, that makes it,
/// with the units the hold and the balance cover now (`Craft on your ship:
/// 4 max`), then each charted station whose last seen stock holds it, with
/// the units it had (`Vell Yard sells 12`).
fn item_sources(
    item: &ItemDesignId,
    recipes: Option<&GameRecipes>,
    aboard: &BTreeSet<RecipeDesignId>,
    chart: &Chart,
    hold: Option<&ShipInventory>,
    own_cr: u32,
) -> Vec<String> {
    let crafted = recipes.into_iter().flat_map(|recipes| {
        recipes
            .iter()
            .filter(|recipe| recipe.output_item() == item && aboard.contains(&recipe.id))
            .map(|recipe| {
                let max = hold.map_or(0, |hold| {
                    craft_batches_max(recipe, CraftModeType::Ship, false, hold, own_cr)
                        * recipe.output_count()
                });
                format!("Craft on your ship: {max} max")
            })
    });
    let stocked = chart.stations().iter().filter_map(|station| {
        let summary = station.summary.as_ref()?;
        let (_, count) = summary
            .stock
            .iter()
            .find(|(each, count)| each == item && *count > 0)?;
        Some(format!("{} sells {count}", summary.name))
    });
    crafted.chain(stocked).take(SOURCES_MAX).collect()
}

/// Everything the Jobs list reads: the catalog, the table, the chart, the
/// jobs, the postings, the clock, the goal, the hail offer, the site, the
/// hull, the boards, the targets, both balances and the hold. The pane's
/// rebuild and [`jobs_view`] build the list through it, so a command reads
/// the rows, the order and the gates the pane shows.
#[derive(SystemParam)]
pub(crate) struct JobsRead<'w, 's> {
    items: Option<Res<'w, GameItems>>,
    table: Option<Res<'w, GamePriceTable>>,
    recipes: Option<Res<'w, GameRecipes>>,
    crafts: CraftStations<'w, 's>,
    chart: Res<'w, Chart>,
    jobs: Res<'w, Jobs>,
    postings: Res<'w, JobPostings>,
    clock: Res<'w, WorldClock>,
    progress: Res<'w, GoalProgress>,
    record: Res<'w, GoalRecord>,
    encounters: Res<'w, Encounters>,
    site: StationSite<'w, 's>,
    hull: PlayerHull<'w, 's>,
    q_ids: Query<'w, 's, &'static GeneratedBodyId>,
    q_targets: JobTargets<'w, 's>,
    q_boards: Query<'w, 's, &'static JobBoard>,
    q_credits: Query<'w, 's, &'static ShipCredits>,
    q_holds: Query<'w, 's, &'static ShipInventory>,
}

impl JobsRead<'_, '_> {
    /// The three sections, with no row picked and no row asking; `None`
    /// until the item catalog and the price table load.
    fn sections(&self) -> Option<SectionsView> {
        let Self {
            items,
            table,
            recipes,
            crafts,
            chart,
            jobs,
            postings,
            clock,
            progress,
            record,
            encounters,
            site,
            hull,
            q_ids,
            q_targets,
            q_boards,
            q_credits,
            q_holds,
        } = self;
        let (Some(items), Some(table)) = (items, table) else {
            return None;
        };
        let fit = hull.fit();
        let partner = jobs_partner(&site, &q_ids);
        let now = clock.play_seconds;
        let rule = table.0.jobs;
        // The bar's share of the window `SlotPosting::remaining` counts down.
        let time_left = |job: &Job, remaining: f64| {
            let window = if matches!(job.kind, JobType::Escort { .. }) {
                rule.escort_offer_seconds
            } else {
                rule.offer_seconds
            };
            (
                (remaining / f64::from(window)) as f32,
                format!("{} min", (remaining.max(0.0) / 60.0).ceil()),
            )
        };

        let player = partner
            .as_ref()
            .map(|(player, _, _)| *player)
            .or_else(|| hull.entity());
        let hold = player.and_then(|player| q_holds.get(player).ok());
        let own_cr = player.and_then(|player| q_credits.get(player).ok().map(|credits| credits.0));
        let hand_in_partner = partner.as_ref().and_then(|(_, station, station_id)| {
            Some(JobHandInPartner {
                id: station_id.clone(),
                credits_cr: q_credits.get(*station).ok()?.0,
            })
        });
        let hand_in_check = |job: &Job| {
            let (Some(hold), Some(own_cr)) = (hold, own_cr) else {
                return Some(JobHandInRefusalType::NotDocked);
            };
            plan_job_hand_in(job, hand_in_partner.as_ref(), hold, own_cr, &jobs).err()
        };
        // The station mark while the chart has found the station, else its
        // cell, which the Sectors view selects whatever it holds.
        let station_mark = |id: &GeneratedBodyId| {
            if chart.station(id).is_some() {
                MapChartMarkType::Station(id.clone())
            } else {
                MapChartMarkType::Cell(id.origin)
            }
        };
        // The plan's refusal decides the box: the station stays until the work
        // is done and the player is docked there, where only the station's
        // purse or the player's balance can refuse.
        let station_hand_in = |job: &Job| match hand_in_check(job) {
            None => HandInSlotType::Claim,
            Some(JobHandInRefusalType::StationCannotPay { have, .. }) => HandInSlotType::Refused {
                word: "NO FUNDS",
                hint: format!("The station holds {} cr", cr_digits(have.into())),
            },
            Some(JobHandInRefusalType::CreditOverflow) => balance_full(),
            Some(
                JobHandInRefusalType::NotDocked
                | JobHandInRefusalType::WrongStation { .. }
                | JobHandInRefusalType::ShortItems { .. }
                | JobHandInRefusalType::NotDone,
            ) => HandInSlotType::Station {
                mark: station_mark(&job.target),
                name: station_name(&chart, &job.target),
            },
        };
        // The paid Drop reads the fee and the shortfall off the same check order
        // as `apply_job_commands`.
        let offer_refresh = |job: &Job| -> VerbGate {
            let docked = partner.as_ref().filter(|(_, _, id)| *id == job.id.poster);
            let station_cr = docked
                .and_then(|(_, station, _)| q_credits.get(*station).ok())
                .map_or(0, |credits| credits.0);
            plan_job_offer_refresh(
                &job.id,
                postings
                    .slot(&job.id)
                    .is_some_and(|slot| !slot.paid_refresh_requested),
                jobs.holds(&job.id),
                postings
                    .slot(&job.id)
                    .is_none_or(|slot| slot.is_expired(rule, now)),
                partner.as_ref().map(|(_, _, id)| id),
                own_cr.unwrap_or(0),
                station_cr,
            )
            .err()
            .map_or(VerbGate::Ready, |refusal| offer_refresh_gate(&refusal))
        };

        // The share and the minutes left of a hail offer's window.
        let hail_time_left = |offer: &EncounterOffer| {
            let remaining = offer.expires_at - now;
            (
                (remaining / HAIL_OFFER_SECONDS) as f32,
                format!("{} min", (remaining.max(0.0) / 60.0).ceil()),
            )
        };
        // First: its window is the shortest of the list.
        let hail = encounters.offer.as_ref();
        let mut offers: Vec<(&Job, (VerbGate, String), (f32, String))> = hail
            .map(|offer| {
                let job = &offer.job;
                let gate = plan_hail_accept(job, &jobs, encounters.offer_expired(now), &items, fit)
                    .map_or_else(
                        |refusal| hail_gate(&refusal),
                        |()| (VerbGate::Ready, String::new()),
                    );
                (job, gate, hail_time_left(offer))
            })
            .into_iter()
            .collect();
        let board = partner.as_ref().and_then(|(_, station, station_id)| {
            let board = q_boards.get(*station).ok()?;
            offers.extend(
                board
                    .0
                    .iter()
                    .filter(|job| {
                        !jobs.holds(&job.id)
                            && !jobs.is_completed(&job.id)
                            && !jobs.is_dropped(&job.id)
                            && postings.offers(&job.id, rule, now)
                    })
                    .map(|job| {
                        // A scenario posting has no window to count down.
                        let left = postings.remaining(&job.id, rule, now).map_or_else(
                            || (1.0, NO_WINDOW_TEXT.to_string()),
                            |remaining| time_left(job, remaining),
                        );
                        let gate = board_listing(plan_board_accept(
                            job,
                            Some(station_id),
                            &jobs,
                            false,
                            target_standing(job, &q_targets),
                            &items,
                            fit,
                        ));
                        (job, gate, left)
                    }),
            );
            Some(station_name(&chart, station_id))
        });
        let available: Vec<AvailableRow> = offers
            .iter()
            .map(|(job, accept, left)| {
                let hail = job.id.is_hail();
                AvailableRow {
                    id: job.id.clone(),
                    icon: JobIconType::of(&job.kind),
                    kind: job.kind.display_name(),
                    title: job.title(&items),
                    time_left: left.clone(),
                    reward_cr: job.reward.total_cr().into(),
                    objective: (job.spawns_target() || target_standing(job, &q_targets))
                        .then(|| job_cell(job)),
                    accept: accept.0.clone(),
                    accept_hint: accept.1.clone(),
                    drop: if hail {
                        VerbGate::Ready
                    } else if postings.slot(&job.id).is_some() {
                        offer_refresh(job)
                    } else {
                        VerbGate::Hidden
                    },
                    hail,
                    // Set once the asks are checked below.
                    asking: false,
                }
            })
            .collect();

        // The body the hull is docked with, a caller's hull too: a hail job is
        // handed in there.
        let docked_body = hull.docked_with();
        // A done hail job is held only while its reward would overflow the
        // balance; its goods may be gone, so its dock plan no longer allows it.
        let hail_hand_in = |job: &Job| {
            let allowed = jobs.is_done(&job.id)
                || hold.is_some_and(|hold| plan_hail_hand_in(job, docked_body, hold).is_ok());
            if !allowed {
                return HandInSlotType::Empty;
            }
            match plan_hail_pay(job, own_cr.unwrap_or(0), true) {
                Err(JobHandInRefusalType::CreditOverflow) => balance_full(),
                _ => HandInSlotType::Claim,
            }
        };
        let sources = |job: &Job, done: bool| {
            let (JobType::Procure { item, count } | JobType::Supply { item, count, .. }) =
                &job.kind
            else {
                return String::new();
            };
            if done || hold.map_or(0, |hold| hold.count(item)) >= *count {
                return String::new();
            }
            item_sources(
                item,
                recipes.as_deref(),
                &crafts.ship_recipes(),
                &chart,
                hold,
                own_cr.unwrap_or(0),
            )
            .join("\n")
        };
        let assigned: Vec<AssignedRow> = jobs
            .held()
            .iter()
            .map(|job| {
                let done = jobs.is_ready(job, hold);
                let (have, need) = jobs.progress(job, hold);
                let hail = job.id.is_hail();
                AssignedRow {
                    id: job.id.clone(),
                    code: jobs.mark_code(&job.id).expect("a held job has a mark code"),
                    icon: JobIconType::of(&job.kind),
                    kind: job.kind.display_name(),
                    title: job.title(&items),
                    have,
                    need,
                    done,
                    short: have < need && job.item_ids().next().is_some(),
                    sources: sources(job, done),
                    reward_cr: job.reward.total_cr().into(),
                    objective: job_cell(job),
                    hand_in: if hail {
                        hail_hand_in(job)
                    } else {
                        station_hand_in(job)
                    },
                    hail,
                    asking: false,
                }
            })
            .collect();

        let objectives = open_objectives(&chart, &jobs, Some(&items), hold, &progress, &record);
        let goal = GoalView::of(&progress, &record, &objectives, own_cr.unwrap_or(0), now);

        Some(SectionsView {
            board,
            available,
            assigned,
            goal,
            picked: None,
        })
    }
}

/// Rebuild the sections whenever what they show changes: the board, the
/// hail offer, the jobs, the hold, the hull, the dock, the clock, the role
/// goal or the pick.
fn update_jobs_pane(
    mut commands: Commands,
    mut runtime: ResMut<JobsRuntime>,
    icons: Res<InterfaceIcons>,
    read: JobsRead,
    q_parts: (
        Query<Entity, With<JobsPaneMarker>>,
        Query<Entity, With<JobsSections>>,
    ),
) {
    let (q_pane, q_sections) = q_parts;
    let Ok(pane) = q_pane.single() else {
        if runtime.built != (None, None) {
            runtime.built = (None, None);
        }
        return;
    };
    if runtime.built.0 != Some(pane) {
        runtime.built = (Some(pane), None);
    }
    let Some(mut sections) = read.sections() else {
        return;
    };
    let (jobs, postings) = (&read.jobs, &read.postings);
    let rule = read
        .table
        .as_ref()
        .expect("the sections were built, so the price table is loaded")
        .0
        .jobs;
    let now = read.clock.play_seconds;
    // A pick stays only while its row shows: with no detail to fill, no
    // row is picked for the player.
    let picks = sections.picks();
    if runtime
        .picked
        .as_ref()
        .is_some_and(|pick| !picks.contains(pick))
    {
        runtime.picked = None;
    }
    let picked = runtime.picked.clone();
    let picked_job = match &picked {
        Some(JobsPickType::Job(id)) => Some(id),
        _ => None,
    };
    if runtime
        .confirm_drop
        .as_ref()
        .is_some_and(|id| !jobs.holds(id) || picked_job != Some(id))
    {
        runtime.confirm_drop = None;
    }
    if runtime.confirm_refresh.as_ref().is_some_and(|id| {
        jobs.holds(id)
            || picked_job != Some(id)
            || postings
                .slot(id)
                .is_none_or(|slot| slot.is_expired(rule, now))
    }) {
        runtime.confirm_refresh = None;
    }
    for row in &mut sections.available {
        row.asking = runtime.confirm_refresh.as_ref() == Some(&row.id);
    }
    for row in &mut sections.assigned {
        row.asking = runtime.confirm_drop.as_ref() == Some(&row.id);
    }
    sections.picked = picked;

    if runtime.built.1.as_ref() != Some(&sections) {
        debug!(
            "nova_interface: the Jobs sections rebuild: {} available, {} assigned, docked {}",
            sections.available.len(),
            sections.assigned.len(),
            sections.board.is_some()
        );
        if let Ok(scroll) = q_sections.single() {
            commands.entity(scroll).despawn_children();
            commands
                .entity(scroll)
                .with_children(|scroll| spawn_sections(scroll, &sections, &icons));
        }
        runtime.built.1 = Some(sections);
    }
}

/// The Jobs pane as last built, as the player view reads it; `None` until
/// the pane has built its sections.
pub(crate) fn observe_jobs(world: &World) -> Option<JobsPaneView> {
    let sections = world.get_resource::<JobsRuntime>()?.built.1.as_ref()?;
    Some(sections.observe())
}

/// A Reward cell's text: `1,200 cr`.
fn reward_text(reward_cr: u64) -> String {
    format!("{} cr", cr_digits(reward_cr))
}

/// A verbs column as the player view lists it, left to right.
fn verb_views(verbs: &RowVerbs) -> Vec<VerbView> {
    let button = |verb: &JobVerb| {
        VerbView::gated(
            verb.kind.word(),
            verb.name.clone(),
            verb.gate.as_ref().unwrap_or(&VerbGate::Ready),
            verb.hint.clone(),
        )
    };
    let mut views: Vec<VerbView> = verbs.map.iter().flatten().filter_map(button).collect();
    match &verbs.verb {
        VerbPlaceType::Button(verb) => views.extend(button(verb)),
        VerbPlaceType::Refused { word, hint } => {
            views.push(VerbView::refused("Hand in", word, hint.clone()));
        }
        VerbPlaceType::Paid(_) | VerbPlaceType::EmptyBox | VerbPlaceType::Nothing => {}
    }
    views.extend(verbs.x.iter().filter_map(button));
    views
}

impl SectionsView {
    /// The sections as the player view reads them: each row's cells as the
    /// page prints them and its verbs from the page's own verbs rule.
    fn observe(&self) -> JobsPaneView {
        let picked = |pick: JobsPickType| self.picked.as_ref() == Some(&pick);
        let available = self
            .available
            .iter()
            .enumerate()
            .map(|(index, row)| JobOfferView {
                row: page::row_name(JOBS_AVAILABLE_ROW_PREFIX, index),
                kind: row.kind,
                title: row.title.clone(),
                time_left: row.time_left.1.clone(),
                reward: reward_text(row.reward_cr),
                hail: row.hail,
                picked: picked(JobsPickType::Job(row.id.clone())),
                asking: row.asking,
                verbs: verb_views(&page::available_verbs(index, row)),
            })
            .collect();
        let assigned = self
            .assigned
            .iter()
            .enumerate()
            .map(|(index, row)| HeldJobView {
                row: page::row_name(JOBS_ASSIGNED_ROW_PREFIX, index),
                code: row.code.clone(),
                kind: row.kind,
                title: row.title.clone(),
                progress: if row.done {
                    "Done".to_string()
                } else {
                    page::progress_text(row.have, row.need)
                },
                short: row.short,
                sources: row.sources.lines().map(str::to_string).collect(),
                reward: reward_text(row.reward_cr),
                picked: picked(JobsPickType::Job(row.id.clone())),
                asking: row.asking,
                verbs: verb_views(&page::assigned_verbs(index, row)),
            })
            .collect();
        let goal = self.goal.as_ref().map(|goal| GoalSectionView {
            title: goal.title.clone(),
            steps: goal
                .steps
                .iter()
                .enumerate()
                .map(|(index, step)| {
                    let verbs = page::goal_verbs(index, step);
                    GoalStepView {
                        row: page::row_name(JOBS_GOAL_STEP_PREFIX, index),
                        code: step.code.clone(),
                        line: step.line.label.clone(),
                        progress: page::progress_text(step.line.have, step.line.need),
                        reward: reward_text(step.reward_cr.into()),
                        phase: match step.state {
                            GoalStepStateType::Paid(_) => GoalStepPhaseType::Paid,
                            GoalStepStateType::Current { .. } => GoalStepPhaseType::Current,
                            GoalStepStateType::Later => GoalStepPhaseType::Later,
                        },
                        paid: match &verbs.verb {
                            VerbPlaceType::Paid(text) => Some(text.clone()),
                            _ => None,
                        },
                        picked: picked(JobsPickType::Goal(index)),
                        verbs: verb_views(&verbs),
                    }
                })
                .collect(),
        });
        JobsPaneView {
            board: self.board.clone(),
            available,
            assigned,
            goal,
        }
    }
}

/// Pick a row when it is activated, with one click if the pick changes. A
/// new pick cancels a drop ask.
fn on_job_row(
    activate: On<Activate>,
    q_row: Query<&JobRow>,
    mut runtime: ResMut<JobsRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(JobRow(pick)) = q_row.get(activate.entity) else {
        return;
    };
    if runtime.picked.as_ref() != Some(pick) {
        runtime.picked = Some(pick.clone());
        runtime.clear_ask();
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// Raise the command of Accept or Hand in when it is activated. The press
/// is silent: the result plays the one cue.
fn on_job_button(
    activate: On<Activate>,
    q_button: Query<&JobActionButton>,
    mut accepts: MessageWriter<JobAcceptCommand>,
    mut hand_ins: MessageWriter<JobHandInCommand>,
    mut answers: MessageWriter<HailAnswerCommand>,
) {
    let Ok(button) = q_button.get(activate.entity) else {
        return;
    };
    match button.list {
        JobListType::Hail => {
            answers.write(HailAnswerCommand {
                answer: HailAnswerType::Accept,
            });
        }
        JobListType::Posted => {
            accepts.write(JobAcceptCommand {
                id: button.id.clone(),
            });
        }
        JobListType::Held => {
            hand_ins.write(JobHandInCommand {
                id: button.id.clone(),
            });
        }
        JobListType::HailHeld => {
            answers.write(HailAnswerCommand {
                answer: HailAnswerType::HandIn,
            });
        }
    }
}

/// Raise the [`GoalHandInCommand`] for the button's step when it is
/// activated. The press is silent: the result plays the one cue.
fn on_goal_hand_in_button(
    activate: On<Activate>,
    q_button: Query<&GoalHandInButton>,
    mut hand_ins: MessageWriter<GoalHandInCommand>,
) {
    if let Ok(GoalHandInButton(step)) = q_button.get(activate.entity) {
        hand_ins.write(GoalHandInCommand { step: *step });
    }
}

/// Decline the standing hail offer when Decline is activated. The press is
/// silent: the result plays the one cue.
fn on_hail_decline(
    activate: On<Activate>,
    q_button: Query<(), With<HailDeclineButton>>,
    mut answers: MessageWriter<HailAnswerCommand>,
) {
    if q_button.contains(activate.entity) {
        answers.write(HailAnswerCommand {
            answer: HailAnswerType::Decline,
        });
    }
}

/// Raise the cue of each hail answer the encounter director gave: the click
/// for a taken accept or decline, the deny sound for a refused answer. A
/// taken hand-in raises none, as the paid line on the HUD plays the payout
/// sound, and starts the pane head's count-up ([`BalanceCountUp`]).
fn cue_hail_answers(
    mut answered: MessageReader<HailAnswered>,
    mut runtime: ResMut<JobsRuntime>,
    mut count_up: ResMut<BalanceCountUp>,
) {
    for answer in answered.read() {
        match (answer.answer, answer.taken) {
            (HailAnswerType::HandIn, true) => count_up.raise(),
            (HailAnswerType::Accept | HailAnswerType::Decline, true) => {
                runtime.cue.raise(ActionOutcomeType::Done);
            }
            (_, false) => runtime.cue.raise(ActionOutcomeType::Refused),
        }
    }
}

/// Take a held job's drop step when it is activated: Drop picks its row
/// and asks for a confirm with one click; Back keeps the job with its own back cue;
/// Confirm raises the [`JobDropCommand`] silently, as the result plays the
/// one cue.
fn on_job_drop_button(
    activate: On<Activate>,
    q_button: Query<&JobDropButton>,
    mut runtime: ResMut<JobsRuntime>,
    mut drops: MessageWriter<JobDropCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(button) = q_button.get(activate.entity) else {
        return;
    };
    match button.step {
        JobAskStepType::Ask => {
            runtime.clear_ask();
            runtime.confirm_drop = Some(button.id.clone());
            runtime.picked = Some(JobsPickType::Job(button.id.clone()));
            play_menu_select(&mut commands, bank.as_deref());
        }
        JobAskStepType::Back => {
            runtime.confirm_drop = None;
        }
        JobAskStepType::Confirm => {
            runtime.confirm_drop = None;
            drops.write(JobDropCommand {
                id: button.id.clone(),
            });
        }
    }
}

/// Take a board offer's paid drop step when it is activated: Drop picks
/// its row and asks for a confirm with one click; Back keeps the offer with its own back cue;
/// Confirm raises the [`JobOfferRefreshCommand`] silently, as the result
/// plays the one cue.
fn on_job_refresh_button(
    activate: On<Activate>,
    q_button: Query<&JobRefreshButton>,
    mut runtime: ResMut<JobsRuntime>,
    mut refreshes: MessageWriter<JobOfferRefreshCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(button) = q_button.get(activate.entity) else {
        return;
    };
    match button.step {
        JobAskStepType::Ask => {
            runtime.clear_ask();
            runtime.confirm_refresh = Some(button.id.clone());
            runtime.picked = Some(JobsPickType::Job(button.id.clone()));
            play_menu_select(&mut commands, bank.as_deref());
        }
        JobAskStepType::Back => {
            runtime.confirm_refresh = None;
        }
        JobAskStepType::Confirm => {
            runtime.confirm_refresh = None;
            refreshes.write(JobOfferRefreshCommand {
                id: button.id.clone(),
            });
        }
    }
}

/// Open the Map pane's Sectors view on the button's mark, selected, when
/// it is activated, with a held job's row lit: the map takes the mark as it
/// activates ([`MapRuntime::chart_show`], [`MapRuntime::chart_job`]) and
/// plays the one cue. The press is silent.
fn on_show_on_map(
    activate: On<Activate>,
    q_button: Query<&JobShowOnMap>,
    mut map: ResMut<MapRuntime>,
    mut pane: ResMut<InterfacePaneType>,
) {
    let Ok(JobShowOnMap { mark, job }) = q_button.get(activate.entity) else {
        return;
    };
    map.chart_show = Some(mark.clone());
    map.chart_job.clone_from(job);
    map.view_requested = Some(true);
    *pane = InterfacePaneType::Map;
}

/// Wheel-scroll the sections while the pointer is over them.
fn scroll_jobs_pane(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<JobsSections>,
    >,
) {
    if !q_panel
        .iter()
        .any(|(_, _, hovered)| hovered.is_some_and(Hovered::get))
    {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_panel);
}

/// Play the cue a Jobs result owes once the sound bank is present. It runs
/// whatever pane shows, like the deals' cue, so a result raised with the
/// Jobs pane closed still plays its one cue.
fn play_jobs_cue(
    mut runtime: ResMut<JobsRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    runtime.cue.tick(bank.as_deref(), &mut commands);
}

/// One player operation on a station job. The Jobs pane's verbs and
/// [`run_job_operation`] run each through the same [`JobOps`] method, so a
/// press and any other caller pass the same gates and make the same change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobOperationType {
    /// Accept a board offer of the docked station, by [`plan_board_accept`].
    Accept,
    /// Hand a held job in at the docked station, by [`plan_job_hand_in`].
    HandIn,
    /// Drop a held job, from anywhere, with no payout.
    Drop,
    /// Pay [`JOB_OFFER_REFRESH_FEE_CR`] to swap a current board offer for a
    /// fresh one, by [`plan_job_offer_refresh`].
    Refresh,
}

/// What an allowed job operation did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobOperationDone {
    /// The job's title as the pane prints it.
    pub title: String,
    /// The job's `JOB-n` while the player holds or held it: the code an
    /// accept gave it, or the one a hand-in or a drop retired. `None` for a
    /// refresh, which holds nothing.
    pub code: Option<String>,
    /// The credits that moved: the reward a hand-in paid the player, the fee
    /// a refresh charged it, `0` for an accept or a drop.
    pub credits_cr: u32,
}

/// Why a job operation changed nothing. Every refusal is decided before
/// the first write, so a refused operation leaves the jobs, the holds and
/// both balances as they were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobOperationRefusalType {
    /// The item catalog or the price table is not loaded: no world runs.
    NoWorld,
    /// The ship is not docked at a living station that posts jobs. Read by
    /// an accept and a hand-in.
    NotDocked,
    /// The docked station's board does not post the job: its slot renewed
    /// since the board was read, or another station posted it.
    OffBoard,
    /// An accept rule refuses.
    Accept(BoardAcceptRefusalType),
    /// The player does not hold the job. Read by a hand-in and a drop.
    NotHeld,
    /// A hand-in rule refuses.
    HandIn(JobHandInRefusalType),
    /// A paid refresh rule refuses.
    Refresh(JobOfferRefreshRefusalType),
}

/// The two balances a hand-in and a refresh read, then write.
type JobCredits<'w, 's> = ParamSet<
    'w,
    's,
    (
        Query<'w, 's, &'static ShipCredits>,
        Query<'w, 's, (&'static mut ShipCredits, &'static mut ShipInventoryReports)>,
    ),
>;

/// The hull an accept is planned for, and the hold a hand-in writes.
type JobHolds<'w, 's> = ParamSet<
    'w,
    's,
    (
        JobTargets<'w, 's>,
        Query<'w, 's, &'static mut ShipInventory>,
        PlayerHull<'w, 's>,
    ),
>;

/// Everything a job operation reads and writes: the board, the jobs, the
/// postings, the clock, the docked site, the targets, the hold, both
/// balances, the count-up and the relations. The owner of the job
/// operations: [`apply_job_commands`] runs the pane's commands through it,
/// and [`run_job_operation`] runs one at once.
#[derive(SystemParam)]
pub(crate) struct JobOps<'w, 's> {
    commands: Commands<'w, 's>,
    count_up: ResMut<'w, BalanceCountUp>,
    items: Option<Res<'w, GameItems>>,
    table: Option<Res<'w, GamePriceTable>>,
    jobs: ResMut<'w, Jobs>,
    postings: ResMut<'w, JobPostings>,
    clock: Res<'w, WorldClock>,
    site: StationSite<'w, 's>,
    q_ids: Query<'w, 's, &'static GeneratedBodyId>,
    q_boards: Query<'w, 's, &'static JobBoard>,
    q_holds: JobHolds<'w, 's>,
    q_credits: JobCredits<'w, 's>,
    /// The civilization a hand-in merits: the station's, read with the
    /// player's table of relations. A station the player owns left its
    /// civilization and earns it no merit.
    q_markets: Query<'w, 's, &'static TraderMarket, Without<OwnedStationMarker>>,
    relations: ResMut<'w, CivilizationRelations>,
}

impl JobOps<'_, '_> {
    /// Whether the item catalog and the price table are loaded.
    fn has_world(&self) -> bool {
        self.items.is_some() && self.table.is_some()
    }

    /// Run `operation` on the job `id`.
    fn run(
        &mut self,
        operation: JobOperationType,
        id: &JobId,
    ) -> Result<JobOperationDone, JobOperationRefusalType> {
        match operation {
            JobOperationType::Accept => self.accept(id),
            JobOperationType::HandIn => self.hand_in(id),
            JobOperationType::Drop => self.drop_held(id),
            JobOperationType::Refresh => self.refresh(id),
        }
    }

    /// Accept the docked station's board offer `id` by the
    /// [`plan_board_accept`] rule: hold the job and raise [`JobAccepted`].
    /// An offer the board no longer posts is refused as off the board: the
    /// slot renewed between the read and this call.
    fn accept(&mut self, id: &JobId) -> Result<JobOperationDone, JobOperationRefusalType> {
        let (Some(items), Some(table)) = (self.items.as_deref(), self.table.as_deref()) else {
            return Err(JobOperationRefusalType::NoWorld);
        };
        let Some((_, station, station_id)) = jobs_partner(&self.site, &self.q_ids) else {
            return Err(JobOperationRefusalType::NotDocked);
        };
        let Some(job) = self
            .q_boards
            .get(station)
            .ok()
            .and_then(|board| board.job(id))
            .cloned()
        else {
            info!("nova_interface: the accept of '{id}' finds it off the board: expired");
            return Err(JobOperationRefusalType::OffBoard);
        };
        let expired = !self
            .postings
            .offers(&job.id, table.0.jobs, self.clock.play_seconds);
        let fit = self.q_holds.p2().fit();
        let standing = target_standing(&job, &self.q_holds.p0());
        plan_board_accept(
            &job,
            Some(&station_id),
            &self.jobs,
            expired,
            standing,
            items,
            fit,
        )
        .map_err(|refusal| {
            debug!("nova_interface: refused an accept: {refusal:?}");
            JobOperationRefusalType::Accept(refusal)
        })?;
        let title = job.title(items);
        self.jobs.accept(job.clone());
        let code = self.jobs.mark_code(&job.id);
        info!("nova_interface: accepted the job '{}' ({title})", job.id);
        self.commands.trigger(JobAccepted { job });
        Ok(JobOperationDone {
            title,
            code,
            credits_cr: 0,
        })
    }

    /// Hand the held job `id` in at the docked station by the
    /// [`plan_job_hand_in`] rule: take a procurement's goods out of the
    /// hold, pay the reward with `JobReward` credit changes on both sides,
    /// complete the job, raise [`JobHandedIn`] under the code the job was
    /// held by, start the pane head's count-up and record the station's
    /// civilization's merit.
    fn hand_in(&mut self, id: &JobId) -> Result<JobOperationDone, JobOperationRefusalType> {
        let Some(items) = self.items.as_deref().filter(|_| self.table.is_some()) else {
            return Err(JobOperationRefusalType::NoWorld);
        };
        let Some(job) = self.jobs.job(id).cloned() else {
            return Err(JobOperationRefusalType::NotHeld);
        };
        let title = job.title(items);
        let partner = jobs_partner(&self.site, &self.q_ids);
        let hand_in_partner = partner.as_ref().and_then(|(_, station, station_id)| {
            Some(JobHandInPartner {
                id: station_id.clone(),
                credits_cr: self.q_credits.p0().get(*station).ok()?.0,
            })
        });
        let Some((player, station, _)) = partner else {
            return Err(JobOperationRefusalType::NotDocked);
        };
        let own_cr = self
            .q_credits
            .p0()
            .get(player)
            .expect("the player ship carries ShipCredits")
            .0;
        let mut holds = self.q_holds.p1();
        let Ok(hold) = holds.get(player) else {
            panic!("hand in: the player ship {player:?} has no hold");
        };
        let plan = plan_job_hand_in(&job, hand_in_partner.as_ref(), hold, own_cr, &self.jobs)
            .map_err(|refusal| {
                debug!("nova_interface: refused: {refusal:?}");
                JobOperationRefusalType::HandIn(refusal)
            })?;
        if let Some((item, count)) = &plan.goods {
            let mut hold = holds
                .get_mut(player)
                .expect("the player ship's hold was read above");
            hold.remove(item, *count);
        }
        let mut balances = self.q_credits.p1();
        let Ok([(mut own_cr, mut own_reports), (mut station_cr, mut station_reports)]) =
            balances.get_many_mut([player, station])
        else {
            panic!("hand in: the player ship and station {station:?} each carry credits");
        };
        own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::JobReward);
        station_reports.change_credits(
            &mut station_cr,
            plan.station_cr,
            CreditChangeCauseType::JobReward,
        );
        self.count_up.raise();
        let code = self
            .jobs
            .mark_code(&job.id)
            .expect("the hand-in was planned for a held job");
        let handed_in = self.jobs.complete(&job.id);
        self.commands.trigger(JobHandedIn {
            job: handed_in,
            code: code.clone(),
            hull: player,
        });
        info!(
            "nova_interface: handed in the job '{}' ({title}) for {} cr",
            job.id, plan.reward_cr
        );
        if let Ok(market) = self.q_markets.get(station) {
            if let Some(step) = record_merit(
                &mut self.relations,
                market.civilization,
                self.clock.play_seconds,
            ) {
                self.commands.trigger(RelationChanged(step));
                info!(
                    "relation: {} moved from {:?} to {:?} on the hand-in at {:.1} s of play",
                    step.civilization.name(),
                    step.from,
                    step.to,
                    self.clock.play_seconds
                );
            }
        }
        Ok(JobOperationDone {
            title,
            code: Some(code),
            credits_cr: plan.reward_cr,
        })
    }

    /// Drop the held job `id` ([`Jobs::drop`]) with no payout and raise
    /// [`JobDropped`] with the cause `Abandoned`, whatever station it is
    /// docked at; the open world crate answers every drop by taking the
    /// bodies the accept put in the world out of it, live or frozen.
    fn drop_held(&mut self, id: &JobId) -> Result<JobOperationDone, JobOperationRefusalType> {
        let Some(items) = self.items.as_deref().filter(|_| self.table.is_some()) else {
            return Err(JobOperationRefusalType::NoWorld);
        };
        if !self.jobs.holds(id) {
            warn!("nova_interface: the drop of '{id}' finds it not held");
            return Err(JobOperationRefusalType::NotHeld);
        }
        let code = self.jobs.mark_code(id);
        let job = self.jobs.drop(id);
        let title = job.title(items);
        info!("nova_interface: dropped the job '{}' ({title})", job.id);
        self.commands.trigger(JobDropped {
            job,
            cause: JobDropCauseType::Abandoned,
        });
        Ok(JobOperationDone {
            title,
            code,
            credits_cr: 0,
        })
    }

    /// Pay [`JOB_OFFER_REFRESH_FEE_CR`] to delete the current, unheld board
    /// offer `id` ahead of its window, for a fresh one in its place: planned
    /// by [`plan_job_offer_refresh`] against the slot's live state, read
    /// fresh rather than trusted from the ask (never held, since an accept
    /// the same frame already moved the job into [`Jobs`]). It moves the fee
    /// from the player to the station with `JobRefresh` credit changes on
    /// both sides and marks the slot for a fresh offer
    /// ([`JobPostings::request_paid_refresh`]), both only once the plan
    /// holds.
    fn refresh(&mut self, id: &JobId) -> Result<JobOperationDone, JobOperationRefusalType> {
        let (Some(items), Some(table)) = (self.items.as_deref(), self.table.as_deref()) else {
            return Err(JobOperationRefusalType::NoWorld);
        };
        let partner = jobs_partner(&self.site, &self.q_ids);
        let current = self
            .postings
            .slot(id)
            .is_some_and(|slot| !slot.paid_refresh_requested);
        let held = self.jobs.holds(id);
        let expired = self
            .postings
            .slot(id)
            .is_none_or(|slot| slot.is_expired(table.0.jobs, self.clock.play_seconds));
        let docked = partner
            .as_ref()
            .filter(|(_, _, station)| *station == id.poster);
        let (own_cr, station_cr) = match docked {
            Some((player, station, _)) => (
                self.q_credits.p0().get(*player).map_or(0, |c| c.0),
                self.q_credits.p0().get(*station).map_or(0, |c| c.0),
            ),
            None => (0, 0),
        };
        let plan = plan_job_offer_refresh(
            id,
            current,
            held,
            expired,
            docked.map(|(_, _, station)| station),
            own_cr,
            station_cr,
        )
        .map_err(|refusal| {
            debug!("nova_interface: refused: {refusal:?}");
            JobOperationRefusalType::Refresh(refusal)
        })?;
        let title = self
            .postings
            .slot(id)
            .expect("an allowed refresh plan reads a current slot")
            .offer
            .title(items);
        let (player, station, _) =
            docked.expect("an allowed refresh plan is docked at the issuing station");
        let mut balances = self.q_credits.p1();
        let Ok([(mut own_credits, mut own_reports), (mut station_credits, mut station_reports)]) =
            balances.get_many_mut([*player, *station])
        else {
            panic!("offer refresh: the player ship and station {station:?} each carry credits");
        };
        own_reports.change_credits(
            &mut own_credits,
            plan.own_cr,
            CreditChangeCauseType::JobRefresh,
        );
        station_reports.change_credits(
            &mut station_credits,
            plan.station_cr,
            CreditChangeCauseType::JobRefresh,
        );
        self.postings.request_paid_refresh(id);
        info!(
            "nova_interface: paid {} cr to refresh the offer '{id}' ({title})",
            plan.fee_cr
        );
        Ok(JobOperationDone {
            title,
            code: None,
            credits_cr: plan.fee_cr,
        })
    }
}

/// Run one job operation now, through the [`JobOps`] method the Jobs pane's
/// verbs run, and answer what it did or why it changed nothing. The events
/// it raises ([`JobAccepted`], [`JobHandedIn`], [`JobDropped`],
/// [`RelationChanged`]) and the observers they reach have run when it
/// returns. A world the operation cannot read (no Jobs pane plugin, no
/// player record) answers [`JobOperationRefusalType::NoWorld`].
pub fn run_job_operation(
    world: &mut World,
    operation: JobOperationType,
    id: &JobId,
) -> Result<JobOperationDone, JobOperationRefusalType> {
    world
        .run_system_once_with(
            |In((operation, id)): In<(JobOperationType, JobId)>, mut ops: JobOps| {
                ops.run(operation, &id)
            },
            (operation, id.clone()),
        )
        .unwrap_or(Err(JobOperationRefusalType::NoWorld))
}

/// The Jobs list as the pane would build it now, with no row picked: the
/// rows, their order and their verbs. `None` with no run, or until the item
/// catalog and the price table load. The pane need not be open.
pub fn jobs_view(world: &mut World) -> Option<JobsPaneView> {
    world
        .run_system_once(|read: JobsRead| read.sections().map(|sections| sections.observe()))
        .ok()
        .flatten()
}

/// A Jobs row as a player names it outside the pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobRowType {
    /// An Available row, by its place in the list from 0.
    Offer(usize),
    /// A held job, by its `JOB-n`. Any case.
    Held(String),
}

/// A Jobs pane verb as a player names it outside the pane. A board row runs
/// it through [`run_job_operation`]; a hail row through [`run_hail_answer`],
/// as the pane's hail verbs do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobVerbType {
    /// Accept an offer: a board offer, or the standing hail offer.
    Accept,
    /// Hand a held job in: at its station, or docked with a hail's caller.
    HandIn,
    /// Drop a held job, from anywhere, with no payout.
    Drop,
    /// Pay to swap a board offer for a fresh one: a board offer's paid Drop.
    Refresh,
    /// Decline the standing hail offer: the hail offer's X.
    Decline,
}

/// Why a job command changed nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobCommandRefusalType {
    /// No run reads a Jobs list.
    NoWorld,
    /// The Available list has no row there; it has `rows` rows.
    NoOffer {
        /// The rows the list has now.
        rows: usize,
    },
    /// No held job carries the code.
    NoHeld {
        /// The codes the player holds now.
        codes: Vec<String>,
    },
    /// A decline names a board offer: only the hail offer declines.
    NotHail,
    /// A refresh names the hail offer: it declines, for no fee.
    HailRefresh,
    /// The board operation refuses.
    Operation(JobOperationRefusalType),
    /// The hail answer refuses.
    HailAnswer(HailAnswerRefusalType),
}

/// A refused job command: what refused, and the reason in the words the
/// player reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobCommandRefusal {
    /// What refused.
    pub refusal: JobCommandRefusalType,
    /// One sentence that says why and what to do.
    pub reason: String,
}

/// Run `verb` on the Jobs row `row`, read off the list as it stands now: a
/// board row through [`run_job_operation`], a hail row through
/// [`run_hail_answer`], with the gates, the change and the events of the
/// pane's verb. A row the list no longer shows refuses; nothing read
/// earlier is trusted.
pub fn run_job_command(
    world: &mut World,
    verb: JobVerbType,
    row: &JobRowType,
) -> Result<JobOperationDone, JobCommandRefusal> {
    let refuse = |world: &World, refusal: JobCommandRefusalType| JobCommandRefusal {
        reason: job_refusal_reason(world, &refusal),
        refusal,
    };
    let Some(sections) = world
        .run_system_once(|read: JobsRead| read.sections())
        .ok()
        .flatten()
    else {
        return Err(refuse(world, JobCommandRefusalType::NoWorld));
    };
    let (id, hail) = match row {
        JobRowType::Offer(at) => {
            let Some(row) = sections.available.get(*at) else {
                let rows = sections.available.len();
                return Err(refuse(world, JobCommandRefusalType::NoOffer { rows }));
            };
            (row.id.clone(), row.hail)
        }
        JobRowType::Held(code) => {
            let Some(row) = sections
                .assigned
                .iter()
                .find(|row| row.code.eq_ignore_ascii_case(code))
            else {
                let codes = sections
                    .assigned
                    .iter()
                    .map(|row| row.code.clone())
                    .collect();
                return Err(refuse(world, JobCommandRefusalType::NoHeld { codes }));
            };
            (row.id.clone(), row.hail)
        }
    };
    let held = matches!(row, JobRowType::Held(_));
    let hail_answer = match (verb, hail, held) {
        (JobVerbType::Decline, false, _) | (JobVerbType::Decline, true, true) => {
            return Err(refuse(world, JobCommandRefusalType::NotHail));
        }
        (JobVerbType::Refresh, true, false) => {
            return Err(refuse(world, JobCommandRefusalType::HailRefresh));
        }
        (JobVerbType::Accept, true, false) => Some(HailAnswerType::Accept),
        (JobVerbType::Decline, true, false) => Some(HailAnswerType::Decline),
        (JobVerbType::HandIn, true, true) => Some(HailAnswerType::HandIn),
        _ => None,
    };
    if let Some(answer) = hail_answer {
        return run_hail_command(world, answer, &id)
            .map_err(|refusal| refuse(world, JobCommandRefusalType::HailAnswer(refusal)));
    }
    let operation = match verb {
        JobVerbType::Accept => JobOperationType::Accept,
        JobVerbType::HandIn => JobOperationType::HandIn,
        JobVerbType::Drop => JobOperationType::Drop,
        JobVerbType::Refresh => JobOperationType::Refresh,
        JobVerbType::Decline => unreachable!("a decline is a hail answer or refused above"),
    };
    run_job_operation(world, operation, &id)
        .map_err(|refusal| refuse(world, JobCommandRefusalType::Operation(refusal)))
}

/// Answer the hail with `answer` for the row's job `id`, and report what
/// the player can see it did: the job's title, the code it is held or was
/// held by, and the credits the player's balance gained. A hail job is paid
/// by the observer its [`JobDone`] reaches, so the gain is read off the
/// balance, not assumed.
fn run_hail_command(
    world: &mut World,
    answer: HailAnswerType,
    id: &JobId,
) -> Result<JobOperationDone, HailAnswerRefusalType> {
    let balance = |world: &mut World| {
        world
            .query_filtered::<&ShipCredits, With<PlayerSpaceshipMarker>>()
            .single(world)
            .map_or(0, |credits| credits.0)
    };
    let code_before = world.resource::<Jobs>().mark_code(id);
    let before = balance(world);
    let job = run_hail_answer(world, answer)?;
    debug_assert_eq!(&job.id, id, "the hail answered is the row's job");
    let after = balance(world);
    let title = job_title(&job, world.get_resource::<GameItems>());
    let code = match answer {
        HailAnswerType::Accept => world.resource::<Jobs>().mark_code(&job.id),
        HailAnswerType::HandIn => code_before,
        HailAnswerType::Decline => None,
    };
    Ok(JobOperationDone {
        title,
        code,
        credits_cr: after.saturating_sub(before),
    })
}

/// The reason a refused accept rule gives.
fn accept_reason(refusal: &JobAcceptRefusalType) -> String {
    match refusal {
        JobAcceptRefusalType::NotDocked => "Dock at the station that posts it first".to_string(),
        JobAcceptRefusalType::NotPostedHere => "Another station posts it".to_string(),
        JobAcceptRefusalType::AlreadyHeld => "You already hold it".to_string(),
        JobAcceptRefusalType::AlreadyDone => "It is already done".to_string(),
        JobAcceptRefusalType::Expired => "The offer has expired".to_string(),
        JobAcceptRefusalType::TargetGone => accept_gate(refusal).1,
    }
}

/// The reason a refused hand-in rule gives. `hail` says whether the job
/// hands in docked with a hail's caller, not at a station.
fn hand_in_reason(world: &World, refusal: &JobHandInRefusalType, hail: bool) -> String {
    match refusal {
        JobHandInRefusalType::NotDocked | JobHandInRefusalType::WrongStation { .. } if hail => {
            "Dock with the caller to hand it in".to_string()
        }
        JobHandInRefusalType::NotDocked => "Dock at its hand-in station first".to_string(),
        JobHandInRefusalType::WrongStation { needed } => format!(
            "Hand it in at {}",
            world.get_resource::<Chart>().map_or_else(
                || "its station".to_string(),
                |chart| station_name(chart, needed)
            )
        ),
        JobHandInRefusalType::ShortItems {
            item: id,
            need,
            have,
        } => format!(
            "Short of {}: needs {need}, you have {have}",
            world
                .get_resource::<GameItems>()
                .map_or_else(|| id.to_string(), |items| items.design(id).name.clone())
        ),
        JobHandInRefusalType::NotDone => "Its work is not done yet".to_string(),
        JobHandInRefusalType::StationCannotPay { need, have } => format!(
            "The station holds {} cr of the {} cr reward",
            cr_digits((*have).into()),
            cr_digits((*need).into())
        ),
        JobHandInRefusalType::CreditOverflow => "Your balance is full".to_string(),
    }
}

/// The reason a refused job command gives, in the pane's words where the
/// pane has them.
fn job_refusal_reason(world: &World, refusal: &JobCommandRefusalType) -> String {
    match refusal {
        JobCommandRefusalType::NoWorld
        | JobCommandRefusalType::Operation(JobOperationRefusalType::NoWorld) => {
            "No run is loaded".to_string()
        }
        JobCommandRefusalType::NoOffer { rows: 0 } => {
            "No offer is listed; dock at a station that posts jobs".to_string()
        }
        JobCommandRefusalType::NoOffer { rows } => {
            format!("No such offer; the list has {rows}, numbered from 1")
        }
        JobCommandRefusalType::NoHeld { codes } if codes.is_empty() => {
            "You hold no jobs".to_string()
        }
        JobCommandRefusalType::NoHeld { codes } => {
            format!("You hold no such job; you hold {}", codes.join(", "))
        }
        JobCommandRefusalType::NotHail => {
            "Only a hail offer is declined; `job refresh` replaces a board offer".to_string()
        }
        JobCommandRefusalType::HailRefresh => {
            "A hail offer is not refreshed; `job decline` declines it for no fee".to_string()
        }
        JobCommandRefusalType::HailAnswer(refusal) => match refusal {
            HailAnswerRefusalType::NoWorld => "Hails come only in the open world".to_string(),
            HailAnswerRefusalType::NoOffer => {
                "The hail offer has ended; read the list again".to_string()
            }
            HailAnswerRefusalType::NotHeld => "Its work is already done".to_string(),
            HailAnswerRefusalType::Accept(HailAcceptRefusalType::Accept(refusal)) => {
                accept_reason(refusal)
            }
            HailAnswerRefusalType::Accept(HailAcceptRefusalType::Hull(refusal)) => {
                hull_gate(refusal).1
            }
            HailAnswerRefusalType::HandIn(refusal) => hand_in_reason(world, refusal, true),
        },
        JobCommandRefusalType::Operation(refusal) => match refusal {
            JobOperationRefusalType::NoWorld => unreachable!("matched above"),
            JobOperationRefusalType::NotDocked => {
                "Dock at a station that posts jobs first".to_string()
            }
            JobOperationRefusalType::OffBoard => {
                "The offer has left the board; read the list again".to_string()
            }
            JobOperationRefusalType::NotHeld => "You do not hold that job".to_string(),
            JobOperationRefusalType::Accept(BoardAcceptRefusalType::Hull(refusal)) => {
                hull_gate(refusal).1
            }
            JobOperationRefusalType::Accept(BoardAcceptRefusalType::Accept(refusal)) => {
                accept_reason(refusal)
            }
            JobOperationRefusalType::HandIn(refusal) => hand_in_reason(world, refusal, false),
            JobOperationRefusalType::Refresh(refusal) => match refusal {
                JobOfferRefreshRefusalType::Stale => {
                    "The offer has changed; read the list again".to_string()
                }
                JobOfferRefreshRefusalType::Held => "You hold that job".to_string(),
                JobOfferRefreshRefusalType::Expired => "The offer has expired".to_string(),
                JobOfferRefreshRefusalType::NotDocked => {
                    "Dock at the station that posts it first".to_string()
                }
                JobOfferRefreshRefusalType::CreditsShort { need, have } => format!(
                    "The fee is {} cr; you have {} cr",
                    cr_digits((*need).into()),
                    cr_digits((*have).into())
                ),
                JobOfferRefreshRefusalType::CreditOverflow => {
                    "The station's balance is full".to_string()
                }
            },
        },
    }
}

/// Apply the pane's [`JobAcceptCommand`]s, [`JobHandInCommand`]s,
/// [`JobDropCommand`]s and [`JobOfferRefreshCommand`]s, in that order,
/// through [`JobOps`]. Each result raises one cue: a paid hand-in the payout
/// cue, any other allowed operation the click, a refusal the deny buzz; a
/// refusal changes nothing. With no item catalog or price table the
/// commands are dropped silently.
fn apply_job_commands(
    (mut accepts, mut hand_ins, mut drops, mut refreshes): (
        MessageReader<JobAcceptCommand>,
        MessageReader<JobHandInCommand>,
        MessageReader<JobDropCommand>,
        MessageReader<JobOfferRefreshCommand>,
    ),
    mut runtime: ResMut<JobsRuntime>,
    mut ops: JobOps,
) {
    if accepts.is_empty() && hand_ins.is_empty() && drops.is_empty() && refreshes.is_empty() {
        return;
    }
    if !ops.has_world() {
        accepts.clear();
        hand_ins.clear();
        drops.clear();
        refreshes.clear();
        return;
    }
    let mut cue = |result: Result<JobOperationDone, JobOperationRefusalType>, done| {
        runtime.cue.raise(match result {
            Ok(_) => done,
            Err(_) => ActionOutcomeType::Refused,
        });
    };
    for command in accepts.read() {
        cue(
            ops.run(JobOperationType::Accept, &command.id),
            ActionOutcomeType::Done,
        );
    }
    for command in hand_ins.read() {
        cue(
            ops.run(JobOperationType::HandIn, &command.id),
            ActionOutcomeType::Paid,
        );
    }
    for command in drops.read() {
        cue(
            ops.run(JobOperationType::Drop, &command.id),
            ActionOutcomeType::Done,
        );
    }
    for command in refreshes.read() {
        cue(
            ops.run(JobOperationType::Refresh, &command.id),
            ActionOutcomeType::Done,
        );
    }
}

/// Apply [`GoalHandInCommand`]s by the [`plan_goal_hand_in`] rule, from
/// anywhere: an allowed hand-in pays the step's reward to the player ship
/// with cause `GoalReward` (no station pays it), stamps the step in
/// [`GoalRecord`] at the world clock's reading, raises [`GoalStepHandedIn`],
/// plays the payout cue and starts the pane head's count-up
/// ([`BalanceCountUp`]). A refused hand-in, a reward that would overflow the
/// balance and a session with no player ship change nothing and play the
/// deny sound. A step past the chain is a stale button: it warns.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the command, the goal, the clock, the player's balance, the count-up and the cue"
)]
fn apply_goal_hand_ins(
    mut commands: Commands,
    mut hand_ins: MessageReader<GoalHandInCommand>,
    progress: Res<GoalProgress>,
    mut record: ResMut<GoalRecord>,
    clock: Res<WorldClock>,
    mut runtime: ResMut<JobsRuntime>,
    mut count_up: ResMut<BalanceCountUp>,
    mut q_player: Query<
        (&mut ShipCredits, &mut ShipInventoryReports),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    for command in hand_ins.read() {
        let reward_cr = match plan_goal_hand_in(&progress, &record, command.step) {
            Ok(reward_cr) => reward_cr,
            Err(refusal) => {
                if refusal == GoalHandInRefusalType::NoGoal {
                    warn!(
                        "nova_interface: the goal hand-in of step {} finds no such step in {} \
                         steps",
                        command.step + 1,
                        progress.steps.len()
                    );
                } else {
                    debug!(
                        "nova_interface: refused the goal hand-in of step {}: {refusal:?}",
                        command.step + 1
                    );
                }
                runtime.cue.raise(ActionOutcomeType::Refused);
                continue;
            }
        };
        let Ok((mut credits, mut reports)) = q_player.single_mut() else {
            debug!("nova_interface: refused the goal hand-in: no player ship");
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let Some(paid_cr) = credits.0.checked_add(reward_cr) else {
            debug!("nova_interface: refused the goal hand-in: the balance would overflow");
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        reports.change_credits(&mut credits, paid_cr, CreditChangeCauseType::GoalReward);
        record.paid_at.push(clock.play_seconds);
        count_up.raise();
        commands.trigger(GoalStepHandedIn {
            step: command.step,
            reward_cr,
        });
        info!(
            "nova_interface: handed in goal step {} of '{}' for {reward_cr} cr at {:.1} s of play",
            command.step + 1,
            progress.title,
            clock.play_seconds
        );
        runtime.cue.raise(ActionOutcomeType::Paid);
    }
}

/// Drives the Jobs pane's lists and actions.
pub(crate) struct JobsPanePlugin;

impl Plugin for JobsPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<JobsRuntime>();
        app.add_message::<JobAcceptCommand>();
        app.add_message::<JobHandInCommand>();
        app.add_message::<JobDropCommand>();
        app.add_message::<JobOfferRefreshCommand>();
        app.add_message::<GoalHandInCommand>();
        // Owned by the open world's encounter director; registered here as
        // well so the pane stands alone. A second registration is a no-op.
        app.add_message::<HailAnswerCommand>();
        app.add_message::<HailAnswered>();
        app.init_resource::<Encounters>();
        app.add_systems(
            Update,
            (
                apply_job_commands,
                apply_goal_hand_ins,
                cue_hail_answers,
                scroll_jobs_pane,
                update_jobs_pane,
                play_jobs_cue,
            )
                .chain()
                .in_set(JobsPaneSystems),
        );
    }
}

/// System set for the Jobs pane's per-frame work. It runs after
/// `InterfaceSystems`, which builds the pane body it fills.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct JobsPaneSystems;
