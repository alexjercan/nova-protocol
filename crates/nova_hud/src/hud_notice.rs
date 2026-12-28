//! The HUD notice column: lines the game posts once, under the objective
//! stack at the top of the screen. Each line holds for a moment and fades.
//!
//! A STATUS holds while its state holds and stays where it is: the speed
//! chip, the keybind dock. A NOTICE says that something just
//! happened, so a status surface never swaps its own text for it. A station's
//! dock refusal ([`FlightVerbHints::dock_refusal`]) posts here when it starts
//! or names another station; the DOCK chip only goes dark. A held job whose
//! work is done ([`JobDone`]) posts `JOB-n done: hand in at STN-m`, naming
//! no credits: the hand-in pays. A paid hand-in ([`JobHandedIn`]) posts
//! `JOB-n PAID 1,460 CR` without the cue ([`HudNotice::silent`]): the Jobs
//! pane plays the payout sound. The column holds its lines while the pane
//! hides the HUD, so the line shows for its whole dwell once the pane shuts. A hail
//! job has no station hand-in: its done posts nothing, and the dock with
//! its caller that pays it, or the pane's hand-in while that dock holds,
//! posts the same `PAID` line with the payout sound
//! ([`HudNotice::payout`]): the pane plays none for it. The role goal's
//! current step turning met ([`GoalStepDone`]) posts `GOAL-n done: hand in`
//! with the cue, and its hand-in ([`GoalStepHandedIn`]) posts `GOAL-n PAID
//! 3,000 CR` silent, as a job's do. A hull that hails the player
//! ([`HailRaised`]) posts `DISTRESS CALL: <CALLER>`. A dock with a held supply job's
//! caller that delivers nothing ([`SupplyRefused`]) posts what the hold
//! lacks, `JOB-n: SHORT 3 MEDKIT`, once per dock; it is raised after the
//! clamp closes, so it joins under that dock's `DOCKED <NAME>`. A MATCH
//! refused for its target, RCS or magazine, or cut short ([`MatchRefusal`]),
//! posts why. The gates the chord shares with STOP (no STOP capability,
//! docked without the helm, the docked partner) stay silent, as STOP does. A
//! `DOCK` press that did nothing ([`DockPressRefusal`]) posts why, once per
//! press; a target that refuses writes no press line, so a station's line is
//! never said twice. The player's clamp closing ([`DockClamped`]) posts
//! `DOCKED <NAME>` and letting go on a request ([`DockReleased`]) posts
//! `UNDOCKED`, on whichever end of the dock the player's hull is; a dock a
//! Load rebuilds and a dock damage takes apart raise neither. A player
//! rescue call that ends on its own ([`RescueCallEnded`]) posts how: `SOS
//! ANSWERED: PAID 1,400 CR` when the answer takes the bill,
//! `SOS FAILED: NO ANSWER` when the station refuses and nothing is taken,
//! `SOS ENDED: DOCKED` when the ship docks before the answer, and `NO FREE
//! BERTH: SHIP FIXED` when the paid berth gives up. An ammunition reserve
//! crossing into LOW or DRY ([`AmmoReserveCrossed`]) posts `PDC ROUND LOW:
//! 400` or `TORPEDO DRY`, once per crossing. Other posters live elsewhere
//! and write the same message, among them a completed objective
//! (`objective_feedback`), a stack the intake took (`pickup_tick`) and a
//! research node that completes (`nova_world_base`'s
//! `settle_player_research`, `RESEARCHED STEEL`).
//!
//! The column holds at most [`NOTICE_LINES`] lines. A new line joins at the
//! bottom. Over the cap, the oldest pickup goes first, or the oldest line
//! if there are no pickups. A repeat while its line shows restarts its dwell
//! at the bottom and stays quiet. Pickups repeat by item ID and show the latest
//! amount moved and the resulting hold total. A new line plays its cue unless it
//! was posted silent, and a frame plays each cue once however many lines it posts. The dwell
//! runs on virtual time and not behind the TAB interface, so a paused game and
//! an open interface hold the lines.
//!
//! What a line is about ([`HudNoticeType`]) sets its look: jobs and goals in
//! the objective amber, a completed objective in amber and struck through,
//! the ship's and the place's news in the plain readout tone. A line may end
//! in a dimmer tail in the tone's unit ink, such as the name and total of
//! a pickup line. The theme owns every colour and corner.

use bevy::{ecs::relationship::RelatedSpawner, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::{
    flight::prelude::{MatchRefusal, MatchRefusalType},
    input::prelude::FlightVerbHints,
    sections::prelude::{
        AmmoReserveCrossed, AmmoReserveWarningType, DockClamped, DockPressRefusal,
        DockPressRefusalType, DockReleased, RescueCallEnded, RescueEndType, TakenStack,
    },
};
use nova_sound::prelude::*;
use nova_ui::{
    hud::{chip_node, ChipTone},
    prelude::bottom_edge_px,
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
    widget::{metrics, ThemedRadius, UiText},
};

use super::{
    objective_stack::{ObjectiveStackHudMarker, STACK_TOP_MIN_PX},
    NovaHudSystems,
};
use crate::prelude::HudKeepOutPanel;

/// `HudNotice`, the column spawner, its markers and lines, and
/// `HudNoticePlugin`.
pub mod prelude {
    pub use super::{
        hud_notice_column_hud, hud_notice_lines, hud_notice_texts, restore_hud_notice_lines,
        HudNotice, HudNoticeColumnMarker, HudNoticeCueType, HudNoticeLine, HudNoticeLineMarker,
        HudNoticeLineType, HudNoticePlugin, HudNoticeStrike, HudNoticeTailText, HudNoticeText,
        HudNoticeType, HudPickup, NOTICE_LINES,
    };
}

/// How long a notice holds at full strength (virtual seconds).
pub(crate) const NOTICE_DWELL_SECS: f32 = 4.0;

/// The fade after the dwell, matching the objective chip's and the comms
/// card's tail.
const NOTICE_FADE_SECS: f32 = 0.4;

/// The most lines the column shows.
pub const NOTICE_LINES: usize = 3;

/// The widest a line grows, as a share of the window. Centred, that leaves
/// 27.5 % at each side; a longer line clips instead of wrapping.
const NOTICE_MAX_WIDTH_PERCENT: f32 = 45.0;

/// Notice text size (px).
const NOTICE_FONT_PX: f32 = 13.0;

/// The sound a new notice line plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudNoticeCueType {
    /// The notice cue.
    Notice,
    /// The payout sound: credits just came in and no pane is open to play
    /// it.
    Payout,
    /// None: the line's event plays a sound of its own.
    Silent,
}

/// What a text notice is about, which sets its tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum HudNoticeType {
    /// The ship's or the place's news: the plain readout tone.
    Plain,
    /// A job or a goal step: the objective amber.
    Job,
    /// A completed objective: its text in the objective amber, struck through.
    ObjectiveDone,
}

/// The contents of one notice line, independent of its dwell and cue.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
pub enum HudNoticeLineType {
    /// A notice with authored or preformatted text.
    Text {
        /// The main text.
        text: String,
        /// The dimmer tail, empty when absent.
        tail: String,
        /// What the text is about.
        kind: HudNoticeType,
    },
    /// A stack taken into the player's hold.
    Pickup(HudPickup),
}

/// The quantities a player pickup notice displays.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
pub struct HudPickup {
    /// The item the intake moved.
    pub item: ItemDesignId,
    /// The amount moved by the latest take.
    pub amount: u32,
    /// The amount in the player's hold immediately after the newest take.
    pub hold_total: u32,
}

impl HudNoticeLineType {
    fn tone(&self) -> ChipTone {
        match self {
            Self::Pickup(_)
            | Self::Text {
                kind: HudNoticeType::Plain,
                ..
            } => ChipTone::Readout,
            Self::Text { .. } => ChipTone::Amber,
        }
    }

    fn struck(&self) -> bool {
        matches!(
            self,
            Self::Text {
                kind: HudNoticeType::ObjectiveDone,
                ..
            }
        )
    }

    /// The text parts, with the icon's category when this is a pickup.
    fn parts(&self, world: &World) -> (String, String, Option<ItemCategoryType>) {
        match self {
            Self::Text { text, tail, .. } => (text.clone(), tail.clone(), None),
            Self::Pickup(pickup) => {
                let items = world.resource::<GameItems>();
                let item = items.design(&pickup.item);
                (
                    format!("+ {}", cr_digits(pickup.amount.into())),
                    format!(
                        "{} ({})",
                        item.name.to_uppercase(),
                        cr_digits(pickup.hold_total.into())
                    ),
                    Some(item.category),
                )
            }
        }
    }
}

/// A line to post to the HUD notice column.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct HudNotice {
    /// The line to post.
    pub line: HudNoticeLineType,
    /// The sound a new line plays.
    pub cue: HudNoticeCueType,
}

impl HudNotice {
    /// A plain line that plays the notice cue when it shows.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            line: HudNoticeLineType::Text {
                text: text.into(),
                tail: String::new(),
                kind: HudNoticeType::Plain,
            },
            cue: HudNoticeCueType::Notice,
        }
    }

    /// A plain line that shows without a cue: its event has its own sound.
    pub fn silent(text: impl Into<String>) -> Self {
        Self {
            cue: HudNoticeCueType::Silent,
            ..Self::new(text)
        }
    }

    /// A plain line that plays the payout sound when it shows.
    pub fn payout(text: impl Into<String>) -> Self {
        Self {
            cue: HudNoticeCueType::Payout,
            ..Self::new(text)
        }
    }

    /// The line of a completed objective, `message` as its chip read it.
    /// Silent: the completion chime plays for it.
    pub fn objective_done(message: &str) -> Self {
        Self::silent(message.to_uppercase()).with_kind(HudNoticeType::ObjectiveDone)
    }

    /// The stack the intake moved and the resulting hold count. Silent: the
    /// intake plays the take sound.
    pub fn pickup(stack: &TakenStack) -> Self {
        Self {
            line: HudNoticeLineType::Pickup(HudPickup {
                item: stack.item.clone(),
                amount: stack.count,
                hold_total: stack.hold_total,
            }),
            cue: HudNoticeCueType::Silent,
        }
    }

    /// Mark a text notice as being about a job or a goal step.
    ///
    /// # Panics
    ///
    /// On a pickup, which has its own style.
    pub fn job(self) -> Self {
        self.with_kind(HudNoticeType::Job)
    }

    fn with_kind(mut self, new_kind: HudNoticeType) -> Self {
        let HudNoticeLineType::Text { kind, .. } = &mut self.line else {
            panic!("a pickup notice has no text notice kind");
        };
        *kind = new_kind;
        self
    }
}

/// One line in the column as a save keeps it. Its age sets both the dwell
/// left and the fade share.
#[derive(Clone, Debug, PartialEq)]
pub struct HudNoticeLine {
    /// What the line displays.
    pub line: HudNoticeLineType,
    /// Virtual seconds it has shown.
    pub age_secs: f32,
}

impl HudNoticeLine {
    /// Full strength through the dwell, then a linear fade to zero.
    fn alpha(&self) -> f32 {
        (1.0 - (self.age_secs - NOTICE_DWELL_SECS) / NOTICE_FADE_SECS).clamp(0.0, 1.0)
    }

    fn gone(&self) -> bool {
        self.age_secs >= NOTICE_DWELL_SECS + NOTICE_FADE_SECS
    }

    /// The whole line as the player reads it, without the icon. Pickups read
    /// the item name from the world's loaded catalog.
    ///
    /// # Panics
    ///
    /// If a pickup names an item absent from the loaded catalog.
    pub fn read(&self, world: &World) -> String {
        let (text, tail, _) = self.line.parts(world);
        if tail.is_empty() {
            text
        } else {
            format!("{text} {tail}")
        }
    }
}

/// The lines in the column, oldest first.
#[derive(Resource, Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
struct HudNoticeColumn(Vec<HudNoticeLine>);

/// Every line in the column, oldest first. A world without
/// [`HudNoticePlugin`] shows none.
pub fn hud_notice_lines(world: &World) -> Vec<HudNoticeLine> {
    world
        .get_resource::<HudNoticeColumn>()
        .map(|column| column.0.clone())
        .unwrap_or_default()
}

/// Every line in the column as the player reads it, oldest first. Probes
/// judge the column by this.
pub fn hud_notice_texts(world: &World) -> Vec<String> {
    hud_notice_lines(world)
        .iter()
        .map(|line| line.read(world))
        .collect()
}

/// Put a saved column back, oldest first, in place of any line it shows. The
/// lines play no cue: each played when it first showed.
pub fn restore_hud_notice_lines(world: &mut World, lines: Vec<HudNoticeLine>) {
    world.insert_resource(HudNoticeColumn(lines));
}

/// Marker for the column root; spawned by [`hud_notice_column_hud`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct HudNoticeColumnMarker;

/// One line's chip in the column, naming the line it draws.
#[derive(Component, Debug, Clone, PartialEq, Reflect)]
pub struct HudNoticeLineMarker(HudNoticeLineType);

/// The item's theme tone, repainted at the notice's fade alpha.
#[derive(Component)]
struct HudNoticePickupIcon(UiColorType);

impl HudNoticePickupIcon {
    fn color(&self, theme: &ActiveUiTheme, alpha: f32) -> Color {
        let color = theme.color(self.0);
        color.with_alpha(color.alpha() * alpha)
    }
}

/// Marker for a line's text.
#[derive(Component, Debug, Clone, Reflect)]
pub struct HudNoticeText;

/// Marker for a line's dimmer tail.
#[derive(Component, Debug, Clone, Reflect)]
pub struct HudNoticeTailText;

/// Marker for the rule across a completed objective's line. A drawn rule
/// and not bevy's `Strikethrough`: the font's strikeout stroke is 0.05 em,
/// under one pixel at the notice size, and does not show.
#[derive(Component, Debug, Clone, Reflect)]
pub struct HudNoticeStrike;

/// UI bundle for the column: a top-centre column the lines are reconciled
/// into, under the objective stack. Empty until a line posts.
pub fn hud_notice_column_hud() -> impl Bundle {
    (
        Name::new("HudNoticeColumn"),
        HudNoticeColumnMarker,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(STACK_TOP_MIN_PX),
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(metrics::GAP_S),
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// Registers [`HudNotice`], posts a station's dock refusal, a MATCH refusal,
/// a refused `DOCK` press, the player's clamp closing and letting go, a held
/// job's done, a paid hand-in, a hail, a refused supply dock and a player
/// rescue call's end to it, and runs `post_dock_refusal_notice`,
/// `post_match_refusal_notice`, `post_dock_press_notice`, `post_rescue_notice`,
/// `show_hud_notices`, `stand_under_the_objective_stack` and
/// `paint_hud_notices` chained in Update within [`NovaHudSystems`]. The
/// column itself is a player-scoped widget spawned by `NovaHudPlugin`.
#[derive(Default)]
pub struct HudNoticePlugin;

impl Plugin for HudNoticePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<HudNotice>();
        // Owned by `nova_ship`'s flight layer; registered here as well so the
        // notice reader stands alone. A second registration is a no-op.
        app.add_message::<MatchRefusal>();
        app.add_message::<DockPressRefusal>();
        app.add_message::<RescueCallEnded>();
        app.init_resource::<HudNoticeColumn>();
        app.register_type::<HudNoticeColumn>();
        app.register_type::<HudNoticeColumnMarker>();
        app.register_type::<HudNoticeLineMarker>();
        app.register_type::<HudNoticeText>();
        app.register_type::<HudNoticeTailText>();
        app.add_observer(post_job_done_notice);
        app.add_observer(post_job_paid_notice);
        app.add_observer(post_goal_step_done_notice);
        app.add_observer(post_goal_step_paid_notice);
        app.add_observer(post_hail_notice);
        app.add_observer(post_supply_refused_notice);
        app.add_observer(post_dock_clamped_notice);
        app.add_observer(post_dock_released_notice);
        app.add_observer(post_ammo_reserve_notice);
        app.add_systems(
            Update,
            (
                post_dock_refusal_notice,
                post_match_refusal_notice,
                post_dock_press_notice,
                post_rescue_notice,
                show_hud_notices,
                stand_under_the_objective_stack,
                paint_hud_notices,
            )
                .chain()
                .in_set(NovaHudSystems),
        );
    }
}

/// Post the refusal line when it starts or names another station. The hints
/// carry it every frame the lock holds, so only the edge posts.
fn post_dock_refusal_notice(
    hints: Res<FlightVerbHints>,
    mut last: Local<Option<String>>,
    mut notices: MessageWriter<HudNotice>,
) {
    if hints.dock_refusal == *last {
        return;
    }
    if let Some(line) = &hints.dock_refusal {
        notices.write(HudNotice::new(line.clone()));
    }
    *last = hints.dock_refusal.clone();
}

/// Post why a MATCH was refused or ended short of the match.
fn post_match_refusal_notice(
    mut refusals: MessageReader<MatchRefusal>,
    mut notices: MessageWriter<HudNotice>,
) {
    for MatchRefusal(refusal) in refusals.read() {
        notices.write(HudNotice::new(match_refusal_line(*refusal)));
    }
}

/// The notice line for a MATCH refusal.
fn match_refusal_line(refusal: MatchRefusalType) -> &'static str {
    match refusal {
        MatchRefusalType::NoTarget => "MATCH: NO TARGET",
        MatchRefusalType::RcsDisabled => "MATCH: NO RCS",
        MatchRefusalType::RcsEmpty => "MATCH: RCS EMPTY",
        MatchRefusalType::TargetLost => "MATCH: TARGET LOST",
        MatchRefusalType::NoFlightComputer => "MATCH: NO FLIGHT COMPUTER",
    }
}

/// Post why a `DOCK` press did nothing.
fn post_dock_press_notice(
    mut refusals: MessageReader<DockPressRefusal>,
    mut notices: MessageWriter<HudNotice>,
) {
    for DockPressRefusal(refusal) in refusals.read() {
        notices.write(HudNotice::new(dock_press_refusal_line(*refusal)));
    }
}

/// The notice line for a refused `DOCK` press.
fn dock_press_refusal_line(refusal: DockPressRefusalType) -> &'static str {
    match refusal {
        DockPressRefusalType::NoLock => "DOCK: NO LOCK",
        DockPressRefusalType::NoFreePort => "DOCK: NO FREE PORT",
        DockPressRefusalType::TooFar => "DOCK: TOO FAR",
        DockPressRefusalType::NotFacing => "DOCK: NOT FACING",
        DockPressRefusalType::TooFast => "DOCK: TOO FAST",
    }
}

/// Post how a player ship's rescue call ended, unless the player cancelled
/// it.
fn post_rescue_notice(
    mut ended: MessageReader<RescueCallEnded>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut notices: MessageWriter<HudNotice>,
) {
    for ended in ended.read() {
        if !q_player.contains(ended.ship) {
            continue;
        }
        if let Some(line) = rescue_end_line(&ended.end) {
            debug!("hud_notice: {line}");
            notices.write(HudNotice::new(line));
        }
    }
}

/// The notice line for a rescue call that ended on its own; `None` for a
/// cancel, whose pane row goes.
///
/// A refused call took nothing and leaves the ship stranded, so the pane
/// offers SOS again. A berth that gives up after a paid answer leaves the
/// ship fixed beside the station, to dock by itself.
fn rescue_end_line(end: &RescueEndType) -> Option<String> {
    Some(match end {
        RescueEndType::Answered { paid_cr } => {
            format!("SOS ANSWERED: PAID {}", cr_text(*paid_cr).to_uppercase())
        }
        RescueEndType::Docked => "SOS ENDED: DOCKED".to_string(),
        RescueEndType::Refused => "SOS FAILED: NO ANSWER".to_string(),
        RescueEndType::NoBerth => "NO FREE BERTH: SHIP FIXED".to_string(),
        RescueEndType::Cancelled => return None,
    })
}

/// The hull the player is docked with, when the player's hull is one end of
/// the dock `port` reported against `partner`: the partner when the port is
/// the player's, the port's own hull when the partner is the player. `None`
/// for a dock between two other hulls.
fn player_dock_partner(
    port: Entity,
    partner: Entity,
    q_child_of: &Query<&ChildOf>,
    q_player: &Query<(), With<PlayerSpaceshipMarker>>,
) -> Option<Entity> {
    let hull = q_child_of.get(port).ok().map(ChildOf::parent)?;
    if q_player.contains(hull) {
        Some(partner)
    } else if q_player.contains(partner) {
        Some(hull)
    } else {
        None
    }
}

/// Post `DOCKED <NAME>` when the player's clamp closes, naming the other hull
/// by its [`ContactName`] in the refusal lines' register. A hull with no name
/// posts `DOCKED`.
fn post_dock_clamped_notice(
    clamped: On<DockClamped>,
    q_child_of: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    q_names: Query<(Option<&Name>, Option<&HullIdentity>)>,
    mut notices: MessageWriter<HudNotice>,
) {
    let Some(partner) =
        player_dock_partner(clamped.entity, clamped.partner, &q_child_of, &q_player)
    else {
        return;
    };
    let name = q_names
        .get(partner)
        .ok()
        .and_then(|(name, identity)| ContactName::of(name, identity));
    let line = match name {
        Some(name) => format!("DOCKED {}", name.to_string().to_uppercase()),
        None => "DOCKED".to_string(),
    };
    debug!("hud_notice: {line}");
    notices.write(HudNotice::new(line));
}

/// Post `UNDOCKED` when the player's dock lets go on a request, from either
/// end.
fn post_dock_released_notice(
    released: On<DockReleased>,
    q_child_of: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut notices: MessageWriter<HudNotice>,
) {
    if player_dock_partner(released.entity, released.partner, &q_child_of, &q_player).is_none() {
        return;
    }
    debug!("hud_notice: UNDOCKED");
    notices.write(HudNotice::new("UNDOCKED"));
}

/// Post `JOB-n done: hand in at STN-m` when a held job's work is done. The
/// poster is charted: the accept docked there. A hail job posts nothing
/// here: it has no hand-in, and the dock that does it pays it.
///
/// # Panics
///
/// When the done job is not held or its poster is not charted: the world
/// raises [`JobDone`] for a held job it just marked, and the accept charted
/// the poster.
fn post_job_done_notice(
    done: On<JobDone>,
    jobs: Res<Jobs>,
    chart: Res<Chart>,
    mut notices: MessageWriter<HudNotice>,
) {
    if done.job.id.is_hail() {
        return;
    }
    let code = jobs
        .mark_code(&done.job.id)
        .expect("a done job is held: the world marks a held job done");
    let station = chart
        .station_code(&done.job.target)
        .expect("a held job's poster is charted: the accept docked there");
    notices.write(HudNotice::new(format!("{code} done: hand in at {station}")).job());
}

/// Post `JOB-n PAID <reward> CR` when a held job is paid. A station hand-in
/// posts without a cue: the Jobs pane plays the payout sound. A hail job is
/// paid by its caller's dock, mostly with no pane open, so its line plays
/// the payout sound and the pane plays none.
fn post_job_paid_notice(handed_in: On<JobHandedIn>, mut notices: MessageWriter<HudNotice>) {
    let line = job_paid_line(&handed_in.code, handed_in.job.reward.total_cr());
    debug!("hud_notice: {line} ('{}')", handed_in.job.id);
    notices.write(if handed_in.job.id.is_hail() {
        HudNotice::payout(line).job()
    } else {
        HudNotice::silent(line).job()
    });
}

/// Post `GOAL-n done: hand in` with the notice cue when the role goal's
/// current step reads met. The step a job hand-in meets joins under that
/// hand-in's `PAID` line.
fn post_goal_step_done_notice(done: On<GoalStepDone>, mut notices: MessageWriter<HudNotice>) {
    let line = format!("GOAL-{} done: hand in", done.step + 1);
    debug!("hud_notice: {line}");
    notices.write(HudNotice::new(line).job());
}

/// Post `GOAL-n PAID <reward> CR` when a goal step is handed in, without a
/// cue: the Jobs pane plays the payout sound.
fn post_goal_step_paid_notice(
    handed_in: On<GoalStepHandedIn>,
    mut notices: MessageWriter<HudNotice>,
) {
    let line = job_paid_line(&format!("GOAL-{}", handed_in.step + 1), handed_in.reward_cr);
    debug!("hud_notice: {line}");
    notices.write(HudNotice::silent(line).job());
}

/// Post `DISTRESS CALL: <CALLER>` when a hull hails the player with a job.
fn post_hail_notice(raised: On<HailRaised>, mut notices: MessageWriter<HudNotice>) {
    let line = format!("DISTRESS CALL: {}", raised.caller.to_uppercase());
    debug!("hud_notice: {line} ('{}')", raised.job.id);
    notices.write(HudNotice::new(line).job());
}

/// The notice line of the held job `code` for a hand-in that paid
/// `reward_cr`.
fn job_paid_line(code: &str, reward_cr: u32) -> String {
    format!("{code} PAID {}", cr_text(reward_cr).to_uppercase())
}

/// Post what the hold lacks when a dock with a held supply job's caller
/// delivered nothing: `JOB-n: SHORT <missing> <ITEM>`. An item the catalog
/// lacks reads by its id.
///
/// # Panics
///
/// When the refused job is not held: the world refuses a held job's dock.
fn post_supply_refused_notice(
    refused: On<SupplyRefused>,
    jobs: Res<Jobs>,
    items: Res<GameItems>,
    mut notices: MessageWriter<HudNotice>,
) {
    let code = jobs
        .mark_code(&refused.id)
        .expect("a refused supply job is held: the world refuses a held job's dock");
    let line = supply_refusal_line(&code, &refused.refusal, &items);
    debug!("hud_notice: {line} ('{}')", refused.id);
    notices.write(HudNotice::new(line).job());
}

/// The notice line of the held job `code` for a refused supply dock.
fn supply_refusal_line(code: &str, refusal: &SupplyRefusalType, items: &GameItems) -> String {
    match refusal {
        SupplyRefusalType::ShortItems { item, need, have } => {
            let name = items
                .get(item)
                .map_or_else(|| item.to_string(), |design| design.name.clone());
            format!("{code}: SHORT {} {}", need - have, name.to_uppercase())
        }
    }
}

/// Post `<ITEM> LOW: <reserve>` or `<ITEM> DRY` when the player's hold
/// reserve of an ammunition item crosses into that level. An item the
/// catalog lacks reads by its id.
fn post_ammo_reserve_notice(
    crossed: On<AmmoReserveCrossed>,
    items: Res<GameItems>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut notices: MessageWriter<HudNotice>,
) {
    if !q_player.contains(crossed.ship) {
        return;
    }
    let line = ammo_reserve_line(&crossed, &items);
    debug!("hud_notice: {line}");
    notices.write(HudNotice::new(line));
}

/// The notice line for a reserve crossing.
fn ammo_reserve_line(crossed: &AmmoReserveCrossed, items: &GameItems) -> String {
    let name = items
        .get(&crossed.item)
        .map_or_else(|| crossed.item.to_string(), |design| design.name.clone())
        .to_uppercase();
    match crossed.warning {
        AmmoReserveWarningType::Low => format!("{name} LOW: {}", crossed.reserve),
        AmmoReserveWarningType::Dry => format!("{name} DRY"),
    }
}

/// Age the lines, drop the faded ones, then apply this frame's posts in
/// order before enforcing the column cap. Each cue a new line asks for plays once on the
/// interface route, so the master, interface and harness mutes apply.
///
/// The column empties while no column node exists: the node is
/// player-scoped, and a line left over from a ship that despawned must not
/// show on the next one's HUD.
///
/// The lines do not age behind the TAB interface, which hides the column.
fn show_hud_notices(
    time: Res<Time<Virtual>>,
    pause: Option<Res<State<PauseStates>>>,
    mut notices: MessageReader<HudNotice>,
    mut column: ResMut<HudNoticeColumn>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    q_column: Query<(), With<HudNoticeColumnMarker>>,
    mut commands: Commands,
) {
    if q_column.is_empty() {
        notices.clear();
        if !column.0.is_empty() {
            column.0.clear();
        }
        return;
    }
    // Checked through `Deref` first: an empty column must not mark the
    // resource changed, or the painter would repaint every frame.
    let hidden = pause.is_some_and(|pause| *pause.get() == PauseStates::Interface);
    if !column.0.is_empty() && !hidden {
        let delta = time.delta_secs();
        for line in &mut column.0 {
            line.age_secs += delta;
        }
        column.0.retain(|line| !line.gone());
    }
    let mut cues: Vec<HudNoticeCueType> = Vec::new();
    for notice in notices.read() {
        let earlier = column
            .0
            .iter()
            .position(|shown| match (&shown.line, &notice.line) {
                (HudNoticeLineType::Pickup(old), HudNoticeLineType::Pickup(new)) => {
                    old.item == new.item
                }
                (old, new) => old == new,
            });
        if let Some(index) = earlier {
            column.0.remove(index);
        }
        column.0.push(HudNoticeLine {
            line: notice.line.clone(),
            age_secs: 0.0,
        });
        if earlier.is_none()
            && notice.cue != HudNoticeCueType::Silent
            && !cues.contains(&notice.cue)
        {
            cues.push(notice.cue);
        }
    }
    while column.0.len() > NOTICE_LINES {
        let oldest = column
            .0
            .iter()
            .position(|line| matches!(line.line, HudNoticeLineType::Pickup(_)))
            .unwrap_or(0);
        column.0.remove(oldest);
    }
    let Some(bank) = bank.as_deref() else {
        return;
    };
    for cue in cues {
        let (sound, category) = match cue {
            HudNoticeCueType::Notice => (UiSfx::HudNotice, SoundCategoryType::Notice),
            // The category the Jobs pane plays a station hand-in's payout on.
            HudNoticeCueType::Payout => (UiSfx::Payout, SoundCategoryType::UiConfirm),
            HudNoticeCueType::Silent => continue,
        };
        commands.trigger(PlaySound::ui(bank.get(sound), category));
    }
}

/// Stand the column under the objective stack's live bottom edge, one stack
/// gap below its last chip, or at the stack's own top while it shows none.
/// The stack clears the scenario readout strip, so the column does too.
/// Without a stack the column sits where an empty stack would.
///
/// Measured, so one frame late when the stack grows, as the stack is behind
/// the strip.
fn stand_under_the_objective_stack(
    q_stack: Query<(&Node, &ComputedNode), With<ObjectiveStackHudMarker>>,
    mut q_column: Query<
        &mut Node,
        (
            With<HudNoticeColumnMarker>,
            Without<ObjectiveStackHudMarker>,
        ),
    >,
) {
    let top = q_stack
        .iter()
        .map(|(node, computed)| {
            let bottom = bottom_edge_px(node, computed);
            if computed.size().y > 0.0 {
                bottom + metrics::GAP_S
            } else {
                bottom
            }
        })
        .reduce(f32::max)
        .unwrap_or(STACK_TOP_MIN_PX);
    let want = Val::Px(top);
    for mut node in &mut q_column {
        if node.top != want {
            node.top = want;
        }
    }
}

/// A line's paint at its alpha: the chip fill and border, the text and the
/// tail, each a fraction of what the tone draws at rest.
struct LinePaint {
    fill: Color,
    border: Color,
    text: Color,
    tail: Color,
}

impl LinePaint {
    fn of(line: &HudNoticeLine, theme: &ActiveUiTheme) -> Self {
        let tone = line.line.tone();
        let alpha = line.alpha();
        let scaled = |color: Color| color.with_alpha(color.alpha() * alpha);
        Self {
            fill: scaled(tone.fill()),
            border: scaled(tone.border(theme)),
            text: scaled(tone.text(theme)),
            tail: scaled(tone.unit(theme)),
        }
    }
}

/// One line's chip, painted at its alpha: the text, and the tail when the
/// line has one, struck through on a completed objective.
fn notice_line(line: &HudNoticeLine, theme: &ActiveUiTheme, world: &World) -> impl Bundle + use<> {
    let paint = LinePaint::of(line, theme);
    let mut node = chip_node();
    node.max_width = Val::Percent(NOTICE_MAX_WIDTH_PERCENT);
    node.overflow = Overflow::clip();
    let struck = line.line.struck();
    let words = |text: String, color: Color| {
        (
            Text::new(text),
            TextFont::from_font_size(NOTICE_FONT_PX),
            UiText,
            TextLayout {
                linebreak: LineBreak::NoWrap,
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    };
    let (text, tail, category) = line.line.parts(world);
    let text = words(text, paint.text);
    let tail = (!tail.is_empty()).then(|| words(tail, paint.tail));
    let icon = category.map(|category| {
        let icon = HudNoticePickupIcon(category.tone());
        let mut image = ImageNode::new(world.resource::<ItemCategoryIcons>().icon(category));
        image.color = icon.color(theme, line.alpha());
        (
            icon,
            image,
            Node {
                width: Val::Px(12.0),
                height: Val::Px(12.0),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        )
    });
    (
        Name::new("HudNoticeLine"),
        HudNoticeLineMarker(line.line.clone()),
        HudKeepOutPanel,
        node,
        // The line paints itself for its fade, so the themed corner is named
        // here.
        ThemedRadius::control(),
        BackgroundColor(paint.fill),
        BorderColor::all(paint.border),
        Pickable::IGNORE,
        Children::spawn(SpawnWith(move |chip: &mut RelatedSpawner<ChildOf>| {
            chip.spawn((HudNoticeText, text));
            if let Some(icon) = icon {
                chip.spawn(icon);
            }
            if let Some(tail) = tail {
                chip.spawn((HudNoticeTailText, tail));
            }
            if struck {
                chip.spawn(strike_rule(paint.text));
            }
        })),
    )
}

/// The rule across a struck line: the chip's hairline in the text ink, over
/// the text's midline from padding to padding. Spawned after the words so it
/// draws over them.
fn strike_rule(ink: Color) -> impl Bundle {
    (
        HudNoticeStrike,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(metrics::PAD_X),
            right: Val::Px(metrics::PAD_X),
            top: Val::Percent(50.0),
            height: Val::Px(BORDER_W),
            ..default()
        },
        BackgroundColor(ink),
        Pickable::IGNORE,
    )
}

/// Draw the column from [`HudNoticeColumn`]: rebuild its chips when the
/// lines differ from the drawn ones, else repaint each at its alpha. Runs on
/// a column change, a theme change and a column node's first frame.
///
/// The rebuild is one silenced entity command, as the objective stack's is:
/// the player HUD's teardown can despawn the column the same frame.
fn paint_hud_notices(
    column: Res<HudNoticeColumn>,
    theme: Res<ActiveUiTheme>,
    q_root: Query<(Entity, Option<&Children>), With<HudNoticeColumnMarker>>,
    q_added: Query<(), Added<HudNoticeColumnMarker>>,
    mut q_chip: Query<(
        &HudNoticeLineMarker,
        &Children,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut q_text: Query<(&mut TextColor, Has<HudNoticeTailText>)>,
    mut q_icon: Query<(&mut ImageNode, &HudNoticePickupIcon)>,
    mut q_strike: Query<
        &mut BackgroundColor,
        (With<HudNoticeStrike>, Without<HudNoticeLineMarker>),
    >,
    mut commands: Commands,
) {
    if !column.is_changed() && !theme.is_changed() && q_added.is_empty() {
        return;
    }
    for (root, children) in &q_root {
        let drawn: Vec<Entity> = children
            .map(|children| {
                children
                    .iter()
                    .filter(|chip| q_chip.contains(*chip))
                    .collect()
            })
            .unwrap_or_default();
        let same = drawn.len() == column.0.len()
            && drawn.iter().zip(&column.0).all(|(chip, line)| {
                q_chip
                    .get(*chip)
                    .is_ok_and(|(marker, ..)| marker.0 == line.line)
            });
        if !same {
            let lines = column.0.clone();
            let theme = theme.clone();
            commands
                .entity(root)
                .queue_silenced(move |mut entity: EntityWorldMut| {
                    entity.despawn_related::<Children>();
                    let chips: Vec<_> = lines
                        .iter()
                        .map(|line| notice_line(line, &theme, entity.world()))
                        .collect();
                    if !chips.is_empty() {
                        entity.insert(Children::spawn(SpawnWith(
                            move |stack: &mut RelatedSpawner<ChildOf>| {
                                for chip in chips {
                                    stack.spawn(chip);
                                }
                            },
                        )));
                    }
                });
            continue;
        }
        for (chip, line) in drawn.iter().zip(&column.0) {
            let paint = LinePaint::of(line, &theme);
            let Ok((_, words, mut fill, mut border)) = q_chip.get_mut(*chip) else {
                continue;
            };
            fill.set_if_neq(BackgroundColor(paint.fill));
            border.set_if_neq(BorderColor::all(paint.border));
            for word in words.iter() {
                if let Ok((mut color, tail)) = q_text.get_mut(word) {
                    color.set_if_neq(TextColor(if tail { paint.tail } else { paint.text }));
                }
                if let Ok((image, icon)) = q_icon.get_mut(word) {
                    image
                        .map_unchanged(|node| &mut node.color)
                        .set_if_neq(icon.color(&theme, line.alpha()));
                }
                if let Ok(mut rule) = q_strike.get_mut(word) {
                    rule.set_if_neq(BackgroundColor(paint.text));
                }
            }
        }
    }
}
