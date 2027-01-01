//! The HUD notices: lines the game posts once. They show one at a time in the
//! middle of the bottom of the screen, where people talk to the player
//! ([`comms_panel`](super::comms_panel)), in the same box without a face.
//!
//! A STATUS holds while its state holds and stays where it is: the speed
//! chip, the keybind dock. A NOTICE says that something just
//! happened, so a status surface never swaps its own text for it. A station's
//! dock refusal ([`FlightVerbHints::dock_refusal`]) posts here when it starts
//! or names another station; the DOCK chip only goes dark. A held job whose
//! work is done ([`JobDone`]) posts `JOB-n done: hand in at STN-m`, naming
//! no credits: the hand-in pays. A paid hand-in ([`JobHandedIn`]) posts
//! `JOB-n PAID 1,460 CR` without the cue ([`HudNotice::silent`]): the Jobs
//! pane plays the payout sound. The queue holds its lines while the pane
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
//! clamp closes, so it comes after that dock's `DOCKED <NAME>`. A MATCH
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
//! and write the same message, among them an objective that no spoken line
//! gives (`objective_feedback`), a stack the intake took (`pickup_tick`) and a
//! research node that completes (`nova_world_base`'s
//! `settle_player_research`, `RESEARCHED STEEL`).
//!
//! A line shows for its reading time, or for [`NOTICE_SHORT_SECS`] when
//! another one waits; an objective gets its reading time while it stands. Nothing shows
//! while somebody talks or behind the TAB interface, and the lines wait. A line
//! about the ship is news, so it goes after [`NOTICE_STALE_SECS`] of waiting. A
//! job, a goal and an objective wait as long as it takes; an objective that is
//! done before its turn goes too. A repeat takes the place of the line it
//! repeats and stays quiet. Pickups repeat by item ID and show the latest
//! amount moved and the resulting hold total. The queue holds at most
//! [`NOTICE_LINES`] lines. Over the cap the oldest waiting pickup goes first,
//! then the oldest waiting line. A line plays its cue when it comes up, unless
//! it was posted silent. The clock is the virtual one, so a paused game holds
//! the lines.
//!
//! What a line is about ([`HudNoticeType`]) sets its look: jobs and goals in
//! the accent amber, an objective in its gold with a gold border, the ship's
//! and the place's news in the plain ink. A line may end in a dimmer tail, such
//! as the name and total of a pickup line.
//!
//! A stranded player ship with no rescue call placed gets one line that names
//! the interface key ([`CallSosObjective`]). That key then opens on the Hull
//! pane and its Distress block. The line never places the call; the player
//! does, in that block.

use bevy::{ecs::relationship::RelatedSpawner, prelude::*};
use nova_gameplay::prelude::*;
use nova_input::prelude::message_parts;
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
    prelude::{panel, HUD_FRONT_Z},
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
    widget::{metrics, ThemedRadius},
};

use super::{
    comms_panel::{comms_reading_secs, CommsQueue},
    message_text::MessageText,
    NovaHudSystems, OBJECTIVE_GOLD,
};
use crate::prelude::HudKeepOutPanel;

/// `HudNotice`, the column spawner, its markers and lines, and
/// `HudNoticePlugin`.
pub mod prelude {
    pub use super::{
        hud_notice_column_hud, hud_notice_lines, hud_notice_texts, restore_hud_notice_lines,
        CallSosObjective, HudNotice, HudNoticeColumnMarker, HudNoticeCueType, HudNoticeLine,
        HudNoticeLineMarker, HudNoticeLineType, HudNoticePlugin, HudNoticeTailText, HudNoticeText,
        HudNoticeType, HudPickup, NOTICE_LINES,
    };
}

/// How long a short line of HUD text holds (virtual seconds).
pub(crate) const NOTICE_DWELL_SECS: f32 = 4.0;

/// How long a line holds when another one waits.
const NOTICE_SHORT_SECS: f32 = 1.5;

/// How long the ship's own news may wait for its turn.
const NOTICE_STALE_SECS: f32 = 10.0;

/// How long a line takes to come and to go, and how far it moves.
const NOTICE_SLIDE_SECS: f32 = 0.25;
const NOTICE_SLIDE_PX: f32 = metrics::GAP;

/// The most lines the queue holds.
pub const NOTICE_LINES: usize = 5;

/// The widest a line grows, in logical px, and the share of the window it
/// leaves free at each side.
const NOTICE_MAX_WIDTH_PX: f32 = 1060.0;
const NOTICE_SIDE_PERCENT: f32 = 8.0;

/// Notice text size (px).
const NOTICE_FONT_PX: f32 = 22.0;

/// The side of a pickup's category icon (px).
const NOTICE_ICON_PX: f32 = 20.0;

/// The border of an objective's line: its gold, as quiet as any other border.
const OBJECTIVE_BORDER_ALPHA: f32 = 0.55;

/// The sound a new notice line plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudNoticeCueType {
    /// The notice cue.
    Notice,
    /// The payout sound: credits just came in and no pane is open to play
    /// it.
    Payout,
    /// The new-objective cue.
    Objective,
    /// None: the line's event plays a sound of its own.
    Silent,
}

/// What a text notice is about, which sets its tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum HudNoticeType {
    /// The ship's or the place's news: the plain readout tone.
    Plain,
    /// A job or a goal step: the accent amber.
    Job,
    /// An objective that no spoken line gives: its gold, and a gold border.
    Objective,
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
    fn kind(&self) -> HudNoticeType {
        match self {
            Self::Pickup(_) => HudNoticeType::Plain,
            Self::Text { kind, .. } => *kind,
        }
    }

    /// Whether the line gives an objective that still stands.
    fn is_open_objective(&self, objectives: Option<&GameObjectives>) -> bool {
        match self {
            Self::Text {
                text,
                kind: HudNoticeType::Objective,
                ..
            } => objectives.is_none_or(|list| list.objectives.iter().any(|o| o.message == *text)),
            _ => false,
        }
    }

    /// Whether both say the same thing: the same words, or a take of the same
    /// item.
    fn repeats(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Pickup(old), Self::Pickup(new)) => old.item == new.item,
            (old, new) => old == new,
        }
    }

    /// How long the line holds: its reading time.
    fn hold_secs(&self) -> f32 {
        match self {
            Self::Pickup(_) => NOTICE_DWELL_SECS,
            Self::Text { text, .. } => comms_reading_secs(text),
        }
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

/// A line to post to the HUD notices.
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

    /// An objective that no spoken line gives, with the new-objective cue.
    /// `message` may name a key with the tokens of a message.
    pub fn objective(message: impl Into<String>) -> Self {
        Self {
            cue: HudNoticeCueType::Objective,
            ..Self::new(message)
        }
        .with_kind(HudNoticeType::Objective)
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

/// One line of the queue as a save keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct HudNoticeLine {
    /// What the line displays.
    pub line: HudNoticeLineType,
    /// What sounds when it shows.
    pub cue: HudNoticeCueType,
    /// Virtual seconds it has shown; zero while it waits.
    pub age_secs: f32,
    /// Virtual seconds it has waited since it was posted or said again.
    pub waited_secs: f32,
}

impl HudNoticeLine {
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

    /// Whether the line is still worth its turn.
    fn is_due(&self, objectives: Option<&GameObjectives>) -> bool {
        if self.age_secs > 0.0 {
            return true;
        }
        match self.line.kind() {
            HudNoticeType::Objective => self.line.is_open_objective(objectives),
            HudNoticeType::Job => true,
            HudNoticeType::Plain => self.waited_secs < NOTICE_STALE_SECS,
        }
    }
}

/// The lines, oldest first. The first one is on screen unless `held`.
#[derive(Resource, Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
struct HudNoticeColumn {
    lines: Vec<HudNoticeLine>,
    /// Somebody talks, or the interface covers the HUD.
    held: bool,
}

/// Every line in the queue, oldest first: the one on screen and the ones that
/// wait. A world without [`HudNoticePlugin`] has none.
pub fn hud_notice_lines(world: &World) -> Vec<HudNoticeLine> {
    world
        .get_resource::<HudNoticeColumn>()
        .map(|queue| queue.lines.clone())
        .unwrap_or_default()
}

/// Every line in the queue as the player reads it, oldest first. Probes judge
/// the notices by this.
pub fn hud_notice_texts(world: &World) -> Vec<String> {
    hud_notice_lines(world)
        .iter()
        .map(|line| line.read(world))
        .collect()
}

/// Put a saved queue back, oldest first, in place of any line there is.
pub fn restore_hud_notice_lines(world: &mut World, lines: Vec<HudNoticeLine>) {
    world.insert_resource(HudNoticeColumn { lines, held: false });
}

/// Whether the player ship is stranded and can call a rescue. Written by the
/// interface, by the rule its SOS offer shows by; nothing else does. A run
/// without that owner leaves it off.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CallSosObjective {
    shown: bool,
}

impl CallSosObjective {
    /// The offer starts or ends. Each start tells the player once.
    pub fn show(&mut self, shown: bool) {
        self.shown = shown;
    }

    /// Whether the offer stands.
    pub fn shown(&self) -> bool {
        self.shown
    }
}

/// What a stranded player reads.
const CALL_SOS: &str = "The ship is stranded. Press {key:interface_toggle} to call for help.";

/// Marker for the column root; spawned by [`hud_notice_column_hud`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct HudNoticeColumnMarker;

/// The box of the line on screen, naming the line it draws.
#[derive(Component, Debug, Clone, PartialEq, Reflect)]
pub struct HudNoticeLineMarker(HudNoticeLineType);

/// Marker for a line's text.
#[derive(Component, Debug, Clone, Reflect)]
pub struct HudNoticeText;

/// Marker for a line's dimmer tail.
#[derive(Component, Debug, Clone, Reflect)]
pub struct HudNoticeTailText;

/// UI bundle for the slot the line on screen stands in. The dialogue box places
/// both itself and this.
pub fn hud_notice_column_hud() -> impl Bundle {
    (
        Name::new("HudNoticeColumn"),
        HudNoticeColumnMarker,
        // A lock bracket on a near planet would cross the words.
        ZIndex(HUD_FRONT_Z),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(metrics::GAP_XL),
            left: Val::Px(0.0),
            width: Val::Percent(100.0),
            padding: UiRect::horizontal(Val::Percent(NOTICE_SIDE_PERCENT)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        UiTransform::default(),
        Pickable::IGNORE,
    )
}

/// Registers [`HudNotice`], posts a station's dock refusal, a MATCH refusal,
/// a refused `DOCK` press, the player's clamp closing and letting go, a held
/// job's done, a paid hand-in, a hail, a refused supply dock and a player
/// rescue call's end to it, and runs `post_dock_refusal_notice`,
/// `post_match_refusal_notice`, `post_dock_press_notice`, `post_rescue_notice`,
/// `post_call_sos_notice`, `show_hud_notices` and `draw_hud_notice` chained in
/// Update within [`NovaHudSystems`]. The slot itself is a player-scoped widget spawned by `NovaHudPlugin`.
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
        app.init_resource::<CallSosObjective>();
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
                post_call_sos_notice.run_if(resource_changed::<CallSosObjective>),
                show_hud_notices,
                draw_hud_notice,
                color_hud_notice_border,
            )
                .chain()
                .in_set(NovaHudSystems),
        );
    }
}

/// Tell a stranded player how to call for help, once for each time the offer
/// starts.
fn post_call_sos_notice(
    sos: Res<CallSosObjective>,
    mut stood: Local<bool>,
    mut notices: MessageWriter<HudNotice>,
) {
    if sos.shown && !*stood {
        notices.write(HudNotice::new(CALL_SOS).job());
    }
    *stood = sos.shown;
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

/// Apply this frame's posts in order, drop what is no longer worth its turn,
/// age the line on screen and bring up the next one. Each line plays its cue
/// when it comes up, on the interface route, so the master, interface and
/// harness mutes apply.
///
/// The queue empties while no slot exists: the slot is player-scoped, and a
/// line left over from a ship that despawned must not show on the next one's
/// HUD.
#[expect(
    clippy::too_many_arguments,
    reason = "the clock, the posts, and what holds or ends a line"
)]
fn show_hud_notices(
    time: Res<Time<Virtual>>,
    pause: Option<Res<State<PauseStates>>>,
    talk: Option<Res<CommsQueue>>,
    objectives: Option<Res<GameObjectives>>,
    mut notices: MessageReader<HudNotice>,
    mut queue: ResMut<HudNoticeColumn>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    q_column: Query<(), With<HudNoticeColumnMarker>>,
    mut commands: Commands,
) {
    if q_column.is_empty() {
        notices.clear();
        queue.lines.clear();
        return;
    }
    for notice in notices.read() {
        let earlier = queue
            .lines
            .iter_mut()
            .find(|queued| queued.line.repeats(&notice.line));
        if let Some(queued) = earlier {
            queued.line = notice.line.clone();
            // Up it stays up, without a second slide.
            queued.age_secs = queued.age_secs.min(NOTICE_SLIDE_SECS);
            queued.waited_secs = 0.0;
            continue;
        }
        queue.lines.push(HudNoticeLine {
            line: notice.line.clone(),
            cue: notice.cue,
            age_secs: 0.0,
            waited_secs: 0.0,
        });
    }

    let delta = time.delta_secs();
    queue.held = pause
        .is_some_and(|pause| matches!(pause.get(), PauseStates::Interface | PauseStates::Commands))
        || talk.is_some_and(|talk| talk.is_talking());
    queue
        .lines
        .retain(|queued| queued.is_due(objectives.as_deref()));
    while queue.lines.len() > NOTICE_LINES {
        let waiting = |queued: &HudNoticeLine| queued.age_secs == 0.0;
        let oldest = queue
            .lines
            .iter()
            .position(|queued| {
                waiting(queued) && matches!(queued.line, HudNoticeLineType::Pickup(_))
            })
            .or_else(|| queue.lines.iter().position(waiting))
            .unwrap_or(0);
        queue.lines.remove(oldest);
    }

    let held = queue.held;
    let others_wait = queue.lines.len() > 1;
    if let Some(front) = queue.lines.first_mut() {
        if !held && front.age_secs > 0.0 {
            front.age_secs += delta;
        }
        let hold = front.line.hold_secs();
        let read = !front.line.is_open_objective(objectives.as_deref())
            && (held || others_wait)
            && front.age_secs >= NOTICE_SHORT_SECS;
        if read || front.age_secs >= hold + NOTICE_SLIDE_SECS {
            queue.lines.remove(0);
        }
    }
    let mut cue = HudNoticeCueType::Silent;
    for (index, queued) in queue.lines.iter_mut().enumerate() {
        if index == 0 && !held {
            if queued.age_secs == 0.0 {
                cue = queued.cue;
                queued.age_secs = f32::EPSILON;
            }
        } else {
            queued.waited_secs += delta;
        }
    }

    let (sound, category) = match cue {
        HudNoticeCueType::Notice => (UiSfx::HudNotice, SoundCategoryType::Notice),
        // The category the Jobs pane plays a station hand-in's payout on.
        HudNoticeCueType::Payout => (UiSfx::Payout, SoundCategoryType::UiConfirm),
        HudNoticeCueType::Objective => (UiSfx::ObjectiveNew, SoundCategoryType::Objective),
        HudNoticeCueType::Silent => return,
    };
    if let Some(bank) = bank.as_deref() {
        commands.trigger(PlaySound::ui(bank.get(sound), category));
    }
}

/// The box of one line: its text, and the icon and the tail when it has them.
fn notice_box(line: &HudNoticeLineType, world: &World) -> impl Bundle + use<> {
    let (text, tail, category) = line.parts(world);
    let (text, tone) = match line.kind() {
        // Words with a token that does not read draw as they are.
        HudNoticeType::Objective if message_parts(&text).is_ok() => {
            (format!("{{goal}}{text}{{/goal}}"), UiColorType::TextHover)
        }
        HudNoticeType::Objective | HudNoticeType::Job => (text, UiColorType::Accent),
        HudNoticeType::Plain => (text, UiColorType::TextHover),
    };
    let icon = category.map(|category| {
        (
            ImageNode::new(world.resource::<ItemCategoryIcons>().icon(category))
                .with_color(world.resource::<ActiveUiTheme>().color(category.tone())),
            Node {
                width: Val::Px(NOTICE_ICON_PX),
                height: Val::Px(NOTICE_ICON_PX),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        )
    });
    (
        Name::new("HudNoticeLine"),
        HudNoticeLineMarker(line.clone()),
        HudKeepOutPanel,
        Node {
            max_width: Val::Px(NOTICE_MAX_WIDTH_PX),
            border: UiRect::all(Val::Px(BORDER_W)),
            padding: UiRect::axes(Val::Px(metrics::GAP_XL), Val::Px(metrics::GAP)),
            align_items: AlignItems::Center,
            column_gap: Val::Px(metrics::GAP_L),
            ..default()
        },
        panel(),
        ThemedRadius::panel(),
        Pickable::IGNORE,
        Children::spawn(SpawnWith(move |row: &mut RelatedSpawner<ChildOf>| {
            row.spawn((
                HudNoticeText,
                MessageText::new(text, NOTICE_FONT_PX, tone),
                Pickable::IGNORE,
            ));
            if let Some(icon) = icon {
                row.spawn(icon);
            }
            if !tail.is_empty() {
                row.spawn((
                    HudNoticeTailText,
                    MessageText::new(tail, NOTICE_FONT_PX, UiColorType::TextSecondary),
                    Pickable::IGNORE,
                ));
            }
        })),
    )
}

/// Draw the line on screen: rebuild its box when the line is another one, and
/// slide it in and out.
///
/// The rebuild is one silenced entity command: the player HUD's teardown can
/// despawn the slot in the same frame.
fn draw_hud_notice(
    queue: Res<HudNoticeColumn>,
    mut q_root: Query<(Entity, Option<&Children>, &mut UiTransform), With<HudNoticeColumnMarker>>,
    q_box: Query<&HudNoticeLineMarker>,
    mut commands: Commands,
) {
    let front = queue.lines.first().filter(|_| !queue.held);
    for (root, children, mut transform) in &mut q_root {
        let slide = front.map_or(0.0, |front| {
            let age = front.age_secs;
            let coming = (age / NOTICE_SLIDE_SECS).min(1.0);
            let going = ((age - front.line.hold_secs()) / NOTICE_SLIDE_SECS).clamp(0.0, 1.0);
            NOTICE_SLIDE_PX * ((1.0 - coming).powi(2) + going.powi(2))
        });
        transform.set_if_neq(UiTransform::from_translation(Val2::px(0.0, slide)));
        let drawn = children
            .and_then(|children| children.iter().find_map(|child| q_box.get(child).ok()))
            .map(|marker| &marker.0);
        let wanted = front.map(|front| &front.line);
        if drawn == wanted {
            continue;
        }
        let wanted = wanted.cloned();
        commands
            .entity(root)
            .queue_silenced(move |mut entity: EntityWorldMut| {
                entity.despawn_related::<Children>();
                if let Some(line) = wanted {
                    let built = notice_box(&line, entity.world());
                    entity.with_child(built);
                }
            });
    }
}

/// Gold for an objective, the panel's own colour for any other line.
fn color_hud_notice_border(
    theme: Res<ActiveUiTheme>,
    mut q_box: Query<(&HudNoticeLineMarker, &mut BorderColor)>,
) {
    for (marker, mut border) in &mut q_box {
        border.set_if_neq(BorderColor::all(
            if marker.0.kind() == HudNoticeType::Objective {
                OBJECTIVE_GOLD.with_alpha(OBJECTIVE_BORDER_ALPHA)
            } else {
                theme.panel().border
            },
        ));
    }
}
