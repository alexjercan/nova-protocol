//! The TAB interface's Jobs pane: the jobs the player can take now, the
//! jobs the player holds and the start role's goal, on one table panel
//! beside the detail panel of the picked row.
//!
//! The table panel holds three sections of the same column widths, each
//! under its head, with no count. A section with no row keeps its head and
//! its column heads.
//!
//! - Available: the standing hail offer ([`Encounters::offer`]) first, then,
//!   docked at a living station that offers Jobs, each offer of its board
//!   the player neither holds nor completed and whose window has not passed.
//!   The head names the board's station. Columns: Type (kind icon and name),
//!   Job, Time left (bar and minutes), Reward, Ship needs: the part the job
//!   asks of the hull ([`plan_job_hull_fit`]), red while the hull lacks it.
//! - Assigned: every held job. Progress is the `have / need` bar, its count
//!   red while short. Hand in at names the station or the caller, tagged
//!   `here` while the player is docked there.
//! - Goal: the start role's goal steps in chain order ([`GoalProgress`]),
//!   with no column heads. The head names the role. A paid step and a later step are muted; the current step
//!   ([`open_objectives`]) has a lit code. The last column reads when a
//!   step was paid, else `Anywhere`: a step hands in from anywhere. A role
//!   with no goal has no Goal section.
//!
//! One row is picked at a time ([`JobsRuntime`]). With none, or one no
//! longer shown, the first row is picked; with no row at all the detail
//! panel shows the page's counts. The detail panel reads the picked row:
//! its head and kind, its bar, its key values, where to get a short item
//! (a ship recipe, a charted station's stock), then its verbs at the foot.
//! A job's key values stand in one order for every kind: Reward (the total
//! only), Sector, From, Hand in at for a held job, then the kind's own
//! lines, so a pick of another kind moves no common line. An offer has no
//! Hand in at: it is the poster, which From already names. The verbs:
//!
//! - A job, offered or held: Show on map.
//! - A goal step: none.
//!
//! Accept, Hand in and Drop are kit icon buttons at the end of their own
//! row, not in the detail, so the verb sits beside the job it acts on.
//! Owner-directed for Jobs only. Each hover reads the credits the press
//! moves:
//!
//! - An offer's Accept, a check: `Pays <reward> cr`.
//! - A held job's Hand in and the current goal step's, a check: `Pays
//!   <reward> cr`.
//! - A board offer's Drop, an X: `Costs <fee> cr`.
//! - The hail offer's Decline and a held job's Drop, an X: `Costs 0 cr`.
//!
//! A verb that cannot work is hidden, disabled or tagged by its
//! [`VerbGate`], and a disabled icon keeps its hover: Accept is disabled
//! while the hull lacks a part (Ship needs shows which) and tagged `GONE`
//! when the target is gone; a board offer's Drop is disabled while the fee
//! is short; Hand in is hidden away from the hand-in place, disabled while
//! the count is short and tagged `NO FUNDS` when the station cannot pay.
//! Show on map opens the Map's chart view on the job's mark
//! ([`MapRuntime::chart_show`]).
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
//! Drop asks first and picks its row. Back then takes Drop's box, so the
//! second press of a double click lands on it, and Confirm, the X lit red,
//! stands before it. Picking another row or Escape cancels the ask. On a
//! held job, Confirm raises a [`JobDropCommand`], and [`apply_job_commands`]
//! drops the job ([`Jobs::drop`]) with no payout, whatever station it is
//! docked at, and takes out the bodies its accept put in the world, as a
//! loss does. A drop of a job no longer held is refused with the deny sound.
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
//! offer to Assigned. A hail job names its caller as target and hand-in: the dock
//! with that hull does and pays it. While that dock holds, its row is tagged
//! `here` and Hand in shows ([`plan_hail_hand_in`]), disabled while a supply
//! job's goods are short: the press raises the hand-in answer, so goods that
//! came aboard after the clamp closed need no second dock. The paid line on
//! the HUD plays that payout's sound.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `page` | The sections, their rows and the detail panel, as spawned. |
//!
//! Touch this module when changing what the sections show, what gates an
//! offer, or what a hand-in moves.

mod page;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_events::prelude::{
    CreditChangeCauseType, GeneratedBodyId, JobDropCauseType, Meters, SectorCoord,
};
use nova_gameplay::prelude::*;
use nova_ship::prelude::CraftStations;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, screen::drive_wheel_scroll};
use nova_world_base::prelude::{record_merit, PlayerHull};

use self::page::{spawn_detail, spawn_sections};
use crate::{
    hull::StationSite,
    icons::{InterfaceIcons, JobIconType},
    map::{job_cell, MapChartMarkType, MapRuntime},
    pane::{ActionCue, ActionOutcomeType, BalanceCountUp, InterfacePaneType},
};

/// Glob-import surface: `use nova_interface::jobs::prelude::*`.
pub mod prelude {
    pub use super::{
        GoalHandInCommand, JobAcceptCommand, JobHandInCommand, JobsRuntime, GOAL_HAND_IN,
        JOBS_ASSIGNED, JOBS_ASSIGNED_ROW_PREFIX, JOBS_AVAILABLE, JOBS_AVAILABLE_ROW_PREFIX,
        JOBS_DETAIL, JOBS_GOAL, JOBS_GOAL_STEP_PREFIX, JOBS_PANE, JOB_ACCEPT_PREFIX, JOB_ASK_BACK,
        JOB_ASK_CONFIRM, JOB_DROP_PREFIX, JOB_HAIL_DECLINE, JOB_HAND_IN_PREFIX, JOB_REFRESH_PREFIX,
        JOB_SHOW_ON_MAP,
    };
}

/// The `Name` of the pane's body: the table panel and the detail panel.
pub const JOBS_PANE: &str = "JobsPane";
/// The `Name` of the detail panel.
pub const JOBS_DETAIL: &str = "JobsDetail";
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
/// The `Name` prefix of an Assigned row's Hand in icon: `JobHandIn-<row>`,
/// the row's index as in [`JOBS_ASSIGNED_ROW_PREFIX`].
pub const JOB_HAND_IN_PREFIX: &str = "JobHandIn-";
/// The `Name` of the current goal step's Hand in icon, at the end of its
/// Goal row.
pub const GOAL_HAND_IN: &str = "GoalHandIn";
/// The `Name` prefix of an Assigned row's Drop icon: `JobDrop-<row>`, the
/// row's index as in [`JOBS_ASSIGNED_ROW_PREFIX`]. It asks.
pub const JOB_DROP_PREFIX: &str = "JobDrop-";
/// The `Name` prefix of a board offer's paid Drop icon: `JobRefresh-<row>`,
/// the Available row's index. It asks.
pub const JOB_REFRESH_PREFIX: &str = "JobRefresh-";
/// The `Name` of the Back that takes Drop's box in the asking row.
pub const JOB_ASK_BACK: &str = "JobAskBack";
/// The `Name` of the Confirm before Back in the asking row.
pub const JOB_ASK_CONFIRM: &str = "JobAskConfirm";
/// The `Name` of the hail offer row's Decline icon.
pub const JOB_HAIL_DECLINE: &str = "JobHailDecline";
/// The `Name` of the detail's Show on map.
pub const JOB_SHOW_ON_MAP: &str = "JobShowOnMap";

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
/// is closed, like the pane itself. [`update_jobs_pane`] moves a pick no
/// row shows to the first row, and clears an ask for a job no longer held
/// or offered, or not picked.
#[derive(Resource, Default, Debug)]
pub struct JobsRuntime {
    /// The row the detail panel reads.
    pub(crate) picked: Option<JobsPickType>,
    /// The held job whose Drop was pressed: the detail asks Confirm or Back.
    pub(crate) confirm_drop: Option<JobId>,
    /// The board offer whose Drop was pressed: the detail asks Confirm or
    /// Back.
    pub(crate) confirm_refresh: Option<JobId>,
    /// The last command result's sound.
    pub cue: ActionCue,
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

/// The detail panel.
#[derive(Component)]
pub(crate) struct JobsDetail;

/// A node the mouse wheel scrolls while the pointer is over it.
#[derive(Component)]
pub(crate) struct JobsScroll;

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
#[derive(Component, Clone, Debug)]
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
#[derive(Component, Clone, Debug)]
pub(crate) struct JobDropButton {
    pub(crate) step: JobAskStepType,
    pub(crate) id: JobId,
}

/// A board offer's paid Drop, Confirm or Back.
#[derive(Component, Clone, Debug)]
pub(crate) struct JobRefreshButton {
    pub(crate) step: JobAskStepType,
    pub(crate) id: JobId,
}

/// The current goal step's Hand in: the step's index in the chain.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct GoalHandInButton(pub(crate) usize);

/// Show on map: the mark it opens the chart on, and the held job whose row
/// it lights there; none for an offer, whose mark is its poster.
#[derive(Component, Clone, Debug)]
pub(crate) struct JobShowOnMap {
    pub(crate) mark: MapChartMarkType,
    pub(crate) job: Option<JobId>,
}

/// Build the Jobs pane body: the table panel and the detail panel.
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
                    JobsScroll,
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
            split.spawn((
                JobsDetail,
                JobsScroll,
                Name::new(JOBS_DETAIL),
                detail_panel(Overflow::scroll_y()),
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
    let resolved = site.resolve(StationServiceType::Jobs)?;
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

/// Where the held `job` hands in, as its Assigned row and the Map read it: a
/// hail job is paid docked with its caller, named while its encounter
/// stands; any other job at the station it is sent to.
pub(crate) fn hand_in_name(chart: &Chart, encounters: &Encounters, job: &Job) -> String {
    encounters
        .caller_name(&job.id)
        .map_or_else(|| station_name(chart, &job.target), str::to_string)
}

/// The distance from the player's cell to `to`, cell centre to cell centre:
/// `this sector`, or `48 km`. `None` while the player's cell is unknown.
fn cell_distance_text(from: Option<SectorCoord>, to: SectorCoord, edge: Meters) -> Option<String> {
    let from = from?;
    if from == to {
        return Some("this sector".to_string());
    }
    let dx = f64::from(to.x - from.x);
    let dy = f64::from(to.y - from.y);
    let dz = f64::from(to.z - from.z);
    let km = (dx * dx + dy * dy + dz * dz).sqrt() * f64::from(edge.get()) / 1_000.0;
    Some(format!("{km:.0} km"))
}

/// What a job is about: the poster for a procurement, else the wreck, the
/// hauler, the caller or the hull. A hail job's caller reads by its name,
/// `hailer`.
fn target_name(job: &Job, chart: &Chart, hailer: Option<&str>) -> String {
    match &job.kind {
        JobType::Procure { .. } => station_name(chart, &job.target),
        JobType::Recover { wreck_name, .. } => wreck_name.clone(),
        JobType::Escort { .. } => "Hauler".to_string(),
        JobType::Distress { .. } | JobType::Supply { .. } => hailer.unwrap_or("Caller").to_string(),
        JobType::Neutralize { hull_name, .. } => hull_name.clone(),
    }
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

/// The part of the hull a job asks for, as Ship needs reads it: the part
/// the hull lacks when `refusal` names one, then red; else the part the
/// kind always asks for, a docking section or a weapon, or `-` for a
/// procurement, which asks only for hold room the hull has.
fn ship_needs(kind: &JobType, refusal: Option<&JobHullRefusalType>) -> ShipNeeds {
    let word = match refusal {
        Some(JobHullRefusalType::HoldTooSmall { .. }) => "Hold",
        Some(JobHullRefusalType::NoClamp) => "Docking",
        Some(JobHullRefusalType::NoWeapon) => "Weapon",
        None => match kind {
            JobType::Procure { .. } => "-",
            JobType::Recover { .. } | JobType::Distress { .. } | JobType::Supply { .. } => {
                "Docking"
            }
            JobType::Escort { .. } | JobType::Neutralize { .. } => "Weapon",
        },
    };
    ShipNeeds {
        word,
        short: refusal.is_some(),
    }
}

/// One key value of the detail panel: `label`, then `value` and its dim
/// `unit` (none when empty), red while `short`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KvLine {
    pub(crate) label: String,
    pub(crate) value: String,
    pub(crate) unit: String,
    pub(crate) short: bool,
}

impl KvLine {
    /// A line with no unit that is never short.
    fn plain(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self::unit(label, value, "")
    }

    /// A line with a unit that is never short.
    fn unit(label: impl Into<String>, value: impl Into<String>, unit: &str) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            unit: unit.to_string(),
            short: false,
        }
    }
}

/// How Accept answers a refused accept: hidden where the offer cannot be
/// taken, tagged when its target is gone.
fn accept_gate(refusal: &JobAcceptRefusalType) -> VerbGate {
    match refusal {
        JobAcceptRefusalType::NotDocked
        | JobAcceptRefusalType::NotPostedHere
        | JobAcceptRefusalType::AlreadyHeld
        | JobAcceptRefusalType::AlreadyDone
        | JobAcceptRefusalType::Expired => VerbGate::Hidden,
        JobAcceptRefusalType::TargetGone => VerbGate::Tagged("GONE"),
    }
}

/// How Accept answers a refused hail accept: the board's own answers, and
/// disabled while the hull lacks a part, which Ship needs shows red.
fn hail_gate(refusal: &HailAcceptRefusalType) -> VerbGate {
    match refusal {
        HailAcceptRefusalType::Accept(refusal) => accept_gate(refusal),
        HailAcceptRefusalType::Hull(_) => VerbGate::Disabled,
    }
}

/// How Hand in answers a refused hand-in: hidden away from the hand-in
/// station (the `here` tag marks it), disabled while the work or the hold
/// is short (the Progress count shows it), tagged when the station cannot
/// pay.
fn hand_in_gate(refusal: &JobHandInRefusalType) -> VerbGate {
    match refusal {
        JobHandInRefusalType::NotDocked | JobHandInRefusalType::WrongStation { .. } => {
            VerbGate::Hidden
        }
        JobHandInRefusalType::ShortItems { .. }
        | JobHandInRefusalType::NotDone
        | JobHandInRefusalType::CreditOverflow => VerbGate::Disabled,
        JobHandInRefusalType::StationCannotPay { .. } => VerbGate::Tagged("NO FUNDS"),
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

/// The gate of Accept on a board offer whose accept [`plan_board_accept`]
/// judged `plan`: disabled while the hull lacks a part, which Ship needs
/// shows red.
fn board_listing(plan: Result<(), BoardAcceptRefusalType>) -> VerbGate {
    match plan {
        Err(BoardAcceptRefusalType::Hull(_)) => VerbGate::Disabled,
        Err(BoardAcceptRefusalType::Accept(refusal)) => accept_gate(&refusal),
        Ok(()) => VerbGate::Ready,
    }
}

/// What a board offer reads where the minutes left go, for an offer with
/// no window: a scenario's posting.
const NO_WINDOW_TEXT: &str = "open";

/// The Ship needs cell: the part's word and whether the hull lacks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShipNeeds {
    pub(crate) word: &'static str,
    pub(crate) short: bool,
}

/// One Available row: a board offer or the standing hail offer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AvailableRow {
    pub(crate) id: JobId,
    pub(crate) icon: JobIconType,
    /// The kind's name ([`JobType::name`]).
    pub(crate) kind: &'static str,
    pub(crate) title: String,
    /// The window left: the share and the minutes. A scenario posting has
    /// no window: a full bar and [`NO_WINDOW_TEXT`].
    pub(crate) time_left: (f32, String),
    pub(crate) reward_cr: u64,
    pub(crate) needs: ShipNeeds,
    /// The gate of the row's Accept.
    pub(crate) accept: VerbGate,
    /// The gate of the row's X: Decline on the hail offer, else the paid
    /// Drop, hidden away from the board and on a visit posting.
    pub(crate) drop: VerbGate,
    /// The standing hail offer: its X declines at one press.
    pub(crate) hail: bool,
    /// Its paid Drop was pressed: the row asks Confirm or Back.
    pub(crate) asking: bool,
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
    pub(crate) reward_cr: u64,
    /// The station or the caller the job hands in at.
    pub(crate) hand_in_at: String,
    /// Docked there: the cell is tagged `here`.
    pub(crate) here: bool,
    /// The gate of the row's Hand in ([`hand_in_gate`]).
    pub(crate) hand_in: VerbGate,
    /// A hail job: its Hand in answers the caller it is docked with.
    pub(crate) hail: bool,
    /// Its Drop was pressed: the row asks Confirm or Back.
    pub(crate) asking: bool,
}

/// Where a goal step stands in its chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum GoalStepStateType {
    /// Handed in at this play time.
    Paid(f64),
    /// The first step not paid: its Hand in is enabled once `ready`.
    Current {
        /// Its line is met.
        ready: bool,
    },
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
    /// The last column: `Paid` and when ([`ago_text`]), else `Anywhere`.
    pub(crate) place: String,
    /// When it was paid ([`ago_text`]), for a paid step.
    pub(crate) ago: Option<String>,
}

/// The Goal section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GoalView {
    /// The start role's name, for the head; empty outside an open world.
    pub(crate) role: String,
    /// The goal's heading, as the role authored it.
    pub(crate) title: String,
    pub(crate) steps: Vec<GoalStepRow>,
}

impl GoalView {
    /// The section for `progress` and `record` at play time `now`, the
    /// current step as [`open_objectives`] lists it in `objectives`; `None`
    /// with no goal.
    fn of(
        progress: &GoalProgress,
        record: &GoalRecord,
        objectives: &[OpenObjectiveType],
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
                    (None, Some((step, ready))) if step == index => {
                        GoalStepStateType::Current { ready }
                    }
                    (None, _) => GoalStepStateType::Later,
                };
                let ago = match state {
                    GoalStepStateType::Paid(at) => Some(ago_text(now - at)),
                    GoalStepStateType::Current { .. } | GoalStepStateType::Later => None,
                };
                let place = ago
                    .as_ref()
                    .map_or_else(|| "Anywhere".to_string(), |ago| format!("Paid {ago}"));
                GoalStepRow {
                    code: format!("GOAL-{}", index + 1),
                    line: step.line.clone(),
                    reward_cr: step.reward_cr,
                    state,
                    place,
                    ago,
                }
            })
            .collect();
        Some(Self {
            role: progress.role.clone(),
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

/// The bar under a detail head: its fill, its figure and unit, the figure
/// red while `short`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DetailMeter {
    pub(crate) fraction: f32,
    pub(crate) value: String,
    pub(crate) unit: String,
    pub(crate) short: bool,
}

/// A picked job as the detail panel reads it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct JobDetail {
    pub(crate) id: JobId,
    /// A held job's `JOB-n`; none for an offer.
    pub(crate) code: Option<String>,
    pub(crate) kind: &'static str,
    pub(crate) title: String,
    pub(crate) done: bool,
    pub(crate) meter: DetailMeter,
    pub(crate) lines: Vec<KvLine>,
    /// Where to get a short item: one line per source.
    pub(crate) sources: Vec<KvLine>,
    /// The mark Show on map opens the chart on.
    pub(crate) show: MapChartMarkType,
}

/// A picked goal step as the detail panel reads it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GoalDetail {
    /// The step's index in the chain.
    pub(crate) step: usize,
    pub(crate) row: GoalStepRow,
    pub(crate) role: String,
    pub(crate) title: String,
    /// How many steps the chain has.
    pub(crate) steps: usize,
}

/// What the detail panel shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DetailView {
    /// No row to pick: the page's counts.
    Summary {
        available: usize,
        assigned: usize,
    },
    Job(Box<JobDetail>),
    Goal(GoalDetail),
}

/// The hover of an offer's Accept, a held job's Hand in and the current goal
/// step's Hand in: the reward the press earns.
pub(crate) fn accept_hint(reward_cr: u64) -> String {
    format!("Pays {} cr", cr_digits(reward_cr))
}

/// The hover of a Drop or a Decline: the credits the press costs, `0` for
/// a held job's Drop and the hail offer's Decline.
pub(crate) fn cost_hint(cost_cr: u64) -> String {
    format!("Costs {} cr", cr_digits(cost_cr))
}

/// The most of an item the sources list for a short job.
const SOURCES_MAX: usize = 4;

/// Where a short `item` comes from: each recipe in `aboard`, the ship
/// recipes the player's research runs on board, that makes it, with the
/// units the hold and the balance cover now, then each charted station whose
/// last seen stock holds it, with the units it had.
fn item_sources(
    item: &ItemDesignId,
    recipes: Option<&GameRecipes>,
    aboard: &BTreeSet<RecipeDesignId>,
    chart: &Chart,
    hold: Option<&ShipInventory>,
    own_cr: u32,
) -> Vec<KvLine> {
    let crafted = recipes.into_iter().flat_map(|recipes| {
        recipes
            .iter()
            .filter(|recipe| recipe.output_item() == item && aboard.contains(&recipe.id))
            .map(|recipe| {
                let max = hold.map_or(0, |hold| {
                    craft_batches_max(recipe, CraftModeType::Ship, false, hold, own_cr)
                        * recipe.output_count()
                });
                KvLine {
                    label: "Craft on your ship".to_string(),
                    value: max.to_string(),
                    unit: "max".to_string(),
                    short: max == 0,
                }
            })
    });
    let stocked = chart.stations().iter().filter_map(|station| {
        let summary = station.summary.as_ref()?;
        let (_, count) = summary
            .stock
            .iter()
            .find(|(each, count)| each == item && *count > 0)?;
        Some(KvLine::unit(
            format!("{} sells", summary.name),
            count.to_string(),
            "in stock",
        ))
    });
    crafted.chain(stocked).take(SOURCES_MAX).collect()
}

/// Rebuild the sections and the detail panel whenever what they show
/// changes: the board, the hail offer, the jobs, the hold, the hull, the
/// dock, the clock, the role goal or the pick.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the catalog, the table, the chart, the jobs, the postings, the clock, the edge, the goal, the site, the hull, the boards, the targets, both balances and the pane"
)]
#[expect(
    clippy::type_complexity,
    reason = "the records, the station queries and the pane parts each grouped in one tuple"
)]
fn update_jobs_pane(
    mut commands: Commands,
    mut runtime: ResMut<JobsRuntime>,
    icons: Res<InterfaceIcons>,
    (items, table, recipes, crafts): (
        Option<Res<GameItems>>,
        Option<Res<GamePriceTable>>,
        Option<Res<GameRecipes>>,
        CraftStations,
    ),
    (chart, jobs, postings, clock, edge, progress, record, encounters): (
        Res<Chart>,
        Res<Jobs>,
        Res<JobPostings>,
        Res<WorldClock>,
        Option<Res<ChartSectorEdge>>,
        Res<GoalProgress>,
        Res<GoalRecord>,
        Res<Encounters>,
    ),
    site: StationSite,
    hull: PlayerHull,
    (q_ids, q_targets, q_boards, q_credits, q_holds): (
        Query<&GeneratedBodyId>,
        JobTargets,
        Query<&JobBoard>,
        Query<&ShipCredits>,
        Query<&ShipInventory>,
    ),
    q_parts: (
        Query<Entity, With<JobsPaneMarker>>,
        Query<Entity, With<JobsSections>>,
        Query<Entity, With<JobsDetail>>,
    ),
    mut built: Local<(Option<Entity>, Option<SectionsView>, Option<DetailView>)>,
) {
    let (q_pane, q_sections, q_detail) = q_parts;
    let Ok(pane) = q_pane.single() else {
        *built = (None, None, None);
        return;
    };
    if built.0 != Some(pane) {
        *built = (Some(pane), None, None);
    }
    let (Some(items), Some(table)) = (items, table) else {
        return;
    };
    let edge = edge.map(|edge| edge.0);
    let player_cell = hull.cell(edge);
    let fit = hull.fit();
    let partner = jobs_partner(&site, &q_ids);
    let place = |cell: SectorCoord| {
        let distance = edge.and_then(|edge| cell_distance_text(player_cell, cell, edge));
        (cell.to_string(), distance.unwrap_or_default())
    };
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
    let station_hand_in_gate =
        |job: &Job| hand_in_check(job).map_or(VerbGate::Ready, |refusal| hand_in_gate(&refusal));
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
    let needs = |job: &Job| {
        ship_needs(
            &job.kind,
            plan_job_hull_fit(job, &items, fit).err().as_ref(),
        )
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
    let mut offers: Vec<(&Job, VerbGate, (f32, String))> = hail
        .map(|offer| {
            let job = &offer.job;
            let gate = plan_hail_accept(job, &jobs, encounters.offer_expired(now), &items, fit)
                .map_or_else(|refusal| hail_gate(&refusal), |()| VerbGate::Ready);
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
                kind: job.kind.name(),
                title: job.title(&items),
                time_left: left.clone(),
                reward_cr: job.reward.total_cr().into(),
                needs: needs(job),
                accept: accept.clone(),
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
    let hail_hand_in_gate =
        |job: &Job| match hold.map(|hold| plan_hail_hand_in(job, docked_body, hold)) {
            None => VerbGate::Hidden,
            Some(Err(refusal)) => hand_in_gate(&refusal),
            // A done hail job is held only while its reward would overflow the
            // balance.
            Some(Ok(())) if jobs.is_done(&job.id) => VerbGate::Disabled,
            Some(Ok(())) => VerbGate::Ready,
        };
    let here = |job: &Job| {
        if job.id.is_hail() {
            docked_body == Some(&job.id.poster)
        } else {
            matches!(&partner, Some((_, _, station_id)) if *station_id == job.target)
        }
    };
    let hand_in_at = |job: &Job| hand_in_name(&chart, &encounters, job);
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
                kind: job.kind.name(),
                title: job.title(&items),
                have,
                need,
                done,
                short: have < need && job.item_ids().next().is_some(),
                reward_cr: job.reward.total_cr().into(),
                hand_in_at: hand_in_at(job),
                here: here(job),
                hand_in: if hail {
                    hail_hand_in_gate(job)
                } else {
                    station_hand_in_gate(job)
                },
                hail,
                asking: false,
            }
        })
        .collect();

    let objectives = open_objectives(&chart, &jobs, Some(&items), hold, &progress, &record);
    let goal = GoalView::of(&progress, &record, &objectives, now);

    let mut sections = SectionsView {
        board,
        available,
        assigned,
        goal,
        picked: None,
    };
    let picks = sections.picks();
    let picked = runtime
        .picked
        .as_ref()
        .filter(|pick| picks.contains(pick))
        .or_else(|| picks.first())
        .cloned();
    if runtime.picked != picked {
        runtime.picked.clone_from(&picked);
    }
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
    sections.picked.clone_from(&picked);

    let detail = match &picked {
        None => DetailView::Summary {
            available: sections.available.len(),
            assigned: sections.assigned.len(),
        },
        Some(JobsPickType::Goal(step)) => {
            let goal = sections.goal.as_ref().expect("a goal pick is a shown row");
            DetailView::Goal(GoalDetail {
                step: *step,
                row: goal.steps[*step].clone(),
                role: goal.role.clone(),
                title: goal.title.clone(),
                steps: goal.steps.len(),
            })
        }
        Some(JobsPickType::Job(id)) => {
            let held = jobs.job(id);
            let (job, offer) = match held {
                Some(job) => (job, None),
                None => {
                    let (job, gate, left) = offers
                        .iter()
                        .find(|(job, _, _)| job.id == *id)
                        .expect("a job pick is a shown row");
                    (*job, Some((gate.clone(), left.clone())))
                }
            };
            let done = jobs.is_ready(job, hold);
            let hailer = encounters.caller_name(&job.id);
            let (have, need) = jobs.progress(job, hold);
            let item_count = match &job.kind {
                JobType::Procure { item, count }
                | JobType::Recover { item, count, .. }
                | JobType::Supply { item, count, .. } => Some((item, *count)),
                JobType::Escort { .. } | JobType::Distress { .. } | JobType::Neutralize { .. } => {
                    None
                }
            };
            let item_name = |item: &ItemDesignId| {
                items
                    .get(item)
                    .map_or_else(|| item.to_string(), |design| design.name.clone())
            };
            let meter = match &offer {
                Some((_, (share, minutes))) => DetailMeter {
                    fraction: *share,
                    value: minutes.clone(),
                    unit: "left".to_string(),
                    short: false,
                },
                None => DetailMeter {
                    fraction: if need == 0 {
                        0.0
                    } else {
                        have as f32 / need as f32
                    },
                    value: format!("{have} / {need}"),
                    unit: String::new(),
                    short: have < need && item_count.is_some(),
                },
            };
            // The common lines first, in one order for every kind, so a
            // pick of another kind moves none of them; the kind's own after.
            let (cell, distance) = place(job_cell(job));
            let mut lines = vec![
                KvLine::unit("Reward", cr_digits(job.reward.total_cr().into()), "cr"),
                KvLine::unit("Sector", cell, &distance),
                if job.id.is_hail() {
                    KvLine::unit("From", hailer.unwrap_or("Caller"), "hail")
                } else {
                    KvLine::unit("From", station_name(&chart, job.posted_by()), "board")
                },
            ];
            if offer.is_none() {
                lines.push(KvLine::unit(
                    "Hand in at",
                    hand_in_at(job),
                    if here(job) { "docked" } else { "" },
                ));
            }
            match &job.kind {
                JobType::Procure { item, count } | JobType::Supply { item, count, .. } => {
                    lines.push(KvLine::plain(
                        job.kind.label(),
                        format!("{count} {}", item_name(item)),
                    ));
                }
                JobType::Recover {
                    item,
                    count,
                    wreck_name,
                    ..
                } => {
                    lines.push(KvLine::plain(
                        job.kind.label(),
                        format!("{count} {}", item_name(item)),
                    ));
                    lines.push(KvLine::plain("Wreck", wreck_name.clone()));
                }
                JobType::Escort {
                    cargo_cr, raiders, ..
                } => {
                    lines.push(KvLine::plain(job.kind.label(), "Hauler"));
                    lines.push(KvLine::unit("Cargo", cr_digits((*cargo_cr).into()), "cr"));
                    lines.push(KvLine::plain("Raiders", raiders.to_string()));
                }
                // A board distress offer has no caller to name yet: its
                // line would read the placeholder `Caller`, so it has none.
                JobType::Distress { .. } if offer.is_some() && hailer.is_none() => {}
                JobType::Distress { .. } | JobType::Neutralize { .. } => {
                    lines.push(KvLine::plain(
                        job.kind.label(),
                        target_name(job, &chart, hailer),
                    ));
                }
            }
            if let Some((item, count)) = item_count {
                let have = hold.map_or(0, |hold| hold.count(item));
                lines.push(KvLine {
                    short: have < count && !done,
                    ..KvLine::plain("You have", have.to_string())
                });
            }
            let sources = match item_count {
                Some((item, count))
                    if have < count && !done && !matches!(job.kind, JobType::Recover { .. }) =>
                {
                    item_sources(
                        item,
                        recipes.as_deref(),
                        &crafts.ship_recipes(),
                        &chart,
                        hold,
                        own_cr.unwrap_or(0),
                    )
                }
                _ => Vec::new(),
            };
            let show = if offer.is_none() {
                MapChartMarkType::Jobs(job_cell(job))
            } else if chart.station(job.posted_by()).is_some() {
                MapChartMarkType::Station(job.posted_by().clone())
            } else {
                MapChartMarkType::Cell(job.posted_by().origin)
            };
            DetailView::Job(Box::new(JobDetail {
                id: job.id.clone(),
                code: jobs.mark_code(&job.id),
                kind: job.kind.name(),
                title: job.title(&items),
                done,
                meter,
                lines,
                sources,
                show,
            }))
        }
    };

    if built.1.as_ref() != Some(&sections) {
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
        built.1 = Some(sections);
    }
    if built.2.as_ref() != Some(&detail) {
        if let Ok(panel) = q_detail.single() {
            commands.entity(panel).despawn_children();
            commands
                .entity(panel)
                .with_children(|panel| spawn_detail(panel, &detail));
        }
        built.2 = Some(detail);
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

/// Open the Map pane's chart view on the button's mark when it is
/// activated, with the held job's row lit: the map takes the mark as it
/// activates ([`MapRuntime::chart_show`], [`MapRuntime::chart_job`]).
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

/// Wheel-scroll the sections or the detail while the pointer is over it.
fn scroll_jobs_pane(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<JobsScroll>,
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

/// Apply [`JobAcceptCommand`]s by the [`plan_board_accept`] rule and
/// [`JobHandInCommand`]s by the [`plan_job_hand_in`] rule: an accept holds
/// the job and raises [`JobAccepted`]; a hand-in takes a procurement's goods
/// out of the hold, pays the reward with `JobReward` credit changes on both
/// sides, completes the job, raises [`JobHandedIn`] under the code the job
/// was held by and starts the pane head's count-up ([`BalanceCountUp`]). Each
/// result raises one cue, a paid hand-in the payout cue; a refusal changes
/// nothing. An accept of a job the docked
/// station's board no longer posts is refused as expired: the slot renewed
/// between the click and this frame. A [`JobDropCommand`] drops the held job
/// ([`Jobs::drop`]) with no payout and raises [`JobDropped`] with the cause
/// `Abandoned`, whatever station it is docked at; the open world crate
/// answers every drop by taking the bodies the accept put in the world out
/// of it, live or frozen. A drop of a job no
/// longer held, lost or handed in since the confirm, is refused. A
/// [`JobOfferRefreshCommand`] instead pays to delete a current, unheld
/// board offer ahead of its window, for a fresh one in its place: planned
/// by [`plan_job_offer_refresh`] against the slot's live state, read fresh
/// rather than trusted from the ask (never held, since an accept the same
/// frame already moved the job into [`Jobs`]), it moves
/// [`JOB_OFFER_REFRESH_FEE_CR`] from the player to the station with
/// `JobRefresh` credit changes on both sides and marks the slot for a
/// fresh offer ([`JobPostings::request_paid_refresh`]), both only once the
/// plan holds; a refusal changes nothing.
///
/// # Panics
///
/// On a hand-in of a job the player does not hold: the list only shows a
/// button for a job it lists. On an allowed offer refresh whose docked
/// station carries no `ShipCredits`: a station the board lists always does.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the four commands, the board, the jobs, the postings, the clock, the table, the site, the ids, the targets, the hold, both balances, the count-up and the stances"
)]
#[expect(
    clippy::type_complexity,
    reason = "both balances and report queues in one query"
)]
fn apply_job_commands(
    mut commands: Commands,
    (mut accepts, mut hand_ins, mut drops, mut refreshes): (
        MessageReader<JobAcceptCommand>,
        MessageReader<JobHandInCommand>,
        MessageReader<JobDropCommand>,
        MessageReader<JobOfferRefreshCommand>,
    ),
    mut runtime: ResMut<JobsRuntime>,
    mut count_up: ResMut<BalanceCountUp>,
    items: Option<Res<GameItems>>,
    table: Option<Res<GamePriceTable>>,
    mut jobs: ResMut<Jobs>,
    mut postings: ResMut<JobPostings>,
    clock: Res<WorldClock>,
    site: StationSite,
    q_ids: Query<&GeneratedBodyId>,
    q_boards: Query<&JobBoard>,
    // The hull an accept is planned for reads the hold a hand-in writes.
    mut q_holds: ParamSet<(JobTargets, Query<&mut ShipInventory>, PlayerHull)>,
    mut q_credits: ParamSet<(
        Query<&ShipCredits>,
        Query<(&mut ShipCredits, &mut ShipInventoryReports)>,
    )>,
    // The civilization a hand-in merits: the station's, read with the
    // player's table of stances.
    (q_markets, mut stances): (
        Query<&TraderMarket, Without<OwnedStationMarker>>,
        ResMut<CivilizationStances>,
    ),
) {
    if accepts.is_empty() && hand_ins.is_empty() && drops.is_empty() && refreshes.is_empty() {
        return;
    }
    let (Some(items), Some(table)) = (items, table) else {
        accepts.clear();
        hand_ins.clear();
        drops.clear();
        refreshes.clear();
        return;
    };
    let partner = jobs_partner(&site, &q_ids);
    for command in accepts.read() {
        let Some((_, station, station_id)) = &partner else {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let Some(job) = q_boards
            .get(*station)
            .ok()
            .and_then(|board| board.job(&command.id))
        else {
            info!(
                "nova_interface: the accept of '{}' finds it off the board: expired",
                command.id
            );
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let expired = !postings.offers(&job.id, table.0.jobs, clock.play_seconds);
        let fit = q_holds.p2().fit();
        match plan_board_accept(
            job,
            Some(station_id),
            &jobs,
            expired,
            target_standing(job, &q_holds.p0()),
            &items,
            fit,
        ) {
            Ok(()) => {
                let title = job.title(&items);
                jobs.accept(job.clone());
                commands.trigger(JobAccepted { job: job.clone() });
                info!("nova_interface: accepted the job '{}' ({title})", job.id);
                runtime.cue.raise(ActionOutcomeType::Done);
            }
            Err(refusal) => {
                debug!("nova_interface: refused an accept: {refusal:?}");
                runtime.cue.raise(ActionOutcomeType::Refused);
            }
        }
    }
    for command in hand_ins.read() {
        let job = jobs
            .job(&command.id)
            .unwrap_or_else(|| panic!("hand in: the job '{}' is not held", command.id))
            .clone();
        let title = job.title(&items);
        let hand_in_partner = partner.as_ref().and_then(|(_, station, station_id)| {
            Some(JobHandInPartner {
                id: station_id.clone(),
                credits_cr: q_credits.p0().get(*station).ok()?.0,
            })
        });
        let Some((player, station, _)) = &partner else {
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        };
        let own_cr = q_credits
            .p0()
            .get(*player)
            .expect("the player ship carries ShipCredits")
            .0;
        let mut holds = q_holds.p1();
        let Ok(hold) = holds.get(*player) else {
            panic!("hand in: the player ship {player:?} has no hold");
        };
        let plan = match plan_job_hand_in(&job, hand_in_partner.as_ref(), hold, own_cr, &jobs) {
            Ok(plan) => plan,
            Err(refusal) => {
                debug!("nova_interface: refused: {refusal:?}");
                runtime.cue.raise(ActionOutcomeType::Refused);
                continue;
            }
        };
        if let Some((item, count)) = &plan.goods {
            let mut hold = holds
                .get_mut(*player)
                .expect("the player ship's hold was read above");
            hold.remove(item, *count);
        }
        let mut balances = q_credits.p1();
        let Ok([(mut own_cr, mut own_reports), (mut station_cr, mut station_reports)]) =
            balances.get_many_mut([*player, *station])
        else {
            panic!("hand in: the player ship and station {station:?} each carry credits");
        };
        own_reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::JobReward);
        station_reports.change_credits(
            &mut station_cr,
            plan.station_cr,
            CreditChangeCauseType::JobReward,
        );
        count_up.raise();
        let code = jobs
            .mark_code(&job.id)
            .expect("the hand-in was planned for a held job");
        let handed_in = jobs.complete(&job.id);
        commands.trigger(JobHandedIn {
            job: handed_in,
            code,
            hull: *player,
        });
        info!(
            "nova_interface: handed in the job '{}' ({title}) for {} cr",
            job.id, plan.reward_cr
        );
        // A station the player owns left its civilization: its hand-in
        // earns that civilization no merit.
        if let Ok(market) = q_markets.get(*station) {
            if let Some(step) = record_merit(&mut stances, market.civilization, clock.play_seconds)
            {
                commands.trigger(StanceChanged(step));
                info!(
                    "stance: {} moved from {:?} to {:?} on the hand-in at {:.1} s of play",
                    step.civilization.name(),
                    step.from,
                    step.to,
                    clock.play_seconds
                );
            }
        }
        runtime.cue.raise(ActionOutcomeType::Paid);
    }
    for command in drops.read() {
        if !jobs.holds(&command.id) {
            warn!(
                "nova_interface: the drop of '{}' finds it not held",
                command.id
            );
            runtime.cue.raise(ActionOutcomeType::Refused);
            continue;
        }
        let job = jobs.drop(&command.id);
        commands.trigger(JobDropped {
            job: job.clone(),
            cause: JobDropCauseType::Abandoned,
        });
        let title = job.title(&items);
        info!("nova_interface: dropped the job '{}' ({title})", job.id);
        runtime.cue.raise(ActionOutcomeType::Done);
    }
    for command in refreshes.read() {
        let current = postings
            .slot(&command.id)
            .is_some_and(|slot| !slot.paid_refresh_requested);
        let held = jobs.holds(&command.id);
        let expired = postings
            .slot(&command.id)
            .is_none_or(|slot| slot.is_expired(table.0.jobs, clock.play_seconds));
        let docked = partner
            .as_ref()
            .filter(|(_, _, id)| *id == command.id.poster);
        let (own_cr, station_cr) = match docked {
            Some((player, station, _)) => (
                q_credits.p0().get(*player).map_or(0, |c| c.0),
                q_credits.p0().get(*station).map_or(0, |c| c.0),
            ),
            None => (0, 0),
        };
        let plan = plan_job_offer_refresh(
            &command.id,
            current,
            held,
            expired,
            docked.map(|(_, _, id)| id),
            own_cr,
            station_cr,
        );
        let plan = match plan {
            Ok(plan) => plan,
            Err(refusal) => {
                debug!("nova_interface: refused: {refusal:?}");
                runtime.cue.raise(ActionOutcomeType::Refused);
                continue;
            }
        };
        let title = postings
            .slot(&command.id)
            .expect("an allowed refresh plan reads a current slot")
            .offer
            .title(&items);
        let (player, station, _) =
            docked.expect("an allowed refresh plan is docked at the issuing station");
        let mut balances = q_credits.p1();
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
        postings.request_paid_refresh(&command.id);
        info!(
            "nova_interface: paid {} cr to refresh the offer '{}' ({title})",
            plan.fee_cr, command.id
        );
        runtime.cue.raise(ActionOutcomeType::Done);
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
