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
//! pane plays the payout sound, and the pane hides the HUD and holds its
//! clock, so the line shows for its whole dwell once the pane shuts. A hail
//! job has no station hand-in: its done posts nothing, and the dock with
//! its caller that pays it, or the pane's hand-in while that dock holds,
//! posts the same `PAID` line with the payout sound
//! ([`HudNotice::payout`]): the pane plays none for it. The role goal's
//! current step turning met ([`GoalStepDone`]) posts `GOAL-n done: hand in`
//! with the cue, and its hand-in ([`GoalStepHandedIn`]) posts `GOAL-n PAID
//! 3,000 CR` silent, as a job's do. A hull that hails the player
//! ([`HailRaised`]) posts `HAIL <CALLER>`. A dock with a held supply job's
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
//! Load rebuilds and a dock damage takes apart raise neither. A player repair
//! job that ends on its own ([`RepairJobEnded`]) posts how: `HULL-3
//! REPAIRED: 2 PLATES` or `HULL-3 REPAIR STOPPED: NO
//! PLATES`. A player rescue call that ends on its own ([`RescueCallEnded`])
//! posts how: `SOS ANSWERED: PAID 1,400 CR` when the answer takes the bill,
//! `SOS FAILED: NO ANSWER` when the station refuses and nothing is taken,
//! `SOS ENDED: DOCKED` when the ship docks before the answer, and `NO FREE
//! BERTH: SHIP FIXED` when the paid berth gives up. A craft step the player
//! asked for that finishes ([`CraftJobEnded`]) posts `CRAFTED 500 PDC
//! ROUND`; a step that feeds it posts nothing, and a craft never stops on its
//! own. A cancel posts nothing: the player pressed it in the Inventory pane,
//! where its row goes. The player's hold reserve of an ammunition item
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
//! at the bottom and stays quiet. Pickups repeat by item ID, sum the amounts
//! moved, and use the latest hold total. A new line plays its cue unless it
//! was posted silent, and a frame plays each cue once however many lines it posts. The dwell
//! runs on virtual time, so a paused game and an open interface hold the
//! lines.
//!
//! What a line is about ([`HudNoticeType`]) sets its look: jobs and goals in
//! the objective amber, a completed objective in amber and struck through,
//! the ship's and the place's news in the plain readout tone. A line may end
//! in a dimmer tail in the tone's unit ink: the `- FIRST VISIT` of a sector
//! line, the name and total of a pickup line. The theme owns every colour and corner.

use bevy::{ecs::relationship::RelatedSpawner, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::{
    flight::prelude::{MatchRefusal, MatchRefusalType},
    input::prelude::FlightVerbHints,
    sections::prelude::{
        AmmoReserveCrossed, AmmoReserveWarningType, CraftJobEndType, CraftJobEnded, DockClamped,
        DockPressRefusal, DockPressRefusalType, DockReleased, RepairJobEndType, RepairJobEnded,
        RescueCallEnded, RescueEndType, TakenStack,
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
    /// The amount moved across takes merged into this line.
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

    /// Add a dimmer tail to a text notice.
    ///
    /// # Panics
    ///
    /// On a pickup, whose tail is derived from the item and hold count.
    pub fn tail(mut self, new_tail: impl Into<String>) -> Self {
        let HudNoticeLineType::Text { tail, .. } = &mut self.line else {
            panic!("a pickup notice has no authored tail");
        };
        *tail = new_tail.into();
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
/// repair job's end to it, and runs `post_dock_refusal_notice`,
/// `post_match_refusal_notice`, `post_dock_press_notice`,
/// `post_repair_job_notice`, `post_rescue_notice`, `post_craft_job_notice`,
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
        app.add_message::<RepairJobEnded>();
        app.add_message::<RescueCallEnded>();
        app.add_message::<CraftJobEnded>();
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
                post_repair_job_notice,
                post_rescue_notice,
                post_craft_job_notice,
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

/// Post how a player ship's repair job ended, unless the player cancelled it.
fn post_repair_job_notice(
    mut ended: MessageReader<RepairJobEnded>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut notices: MessageWriter<HudNotice>,
) {
    for ended in ended.read() {
        if !q_player.contains(ended.ship) {
            continue;
        }
        if let Some(line) = repair_job_end_line(&ended.code, &ended.end) {
            debug!("hud_notice: {line}");
            notices.write(HudNotice::new(line));
        }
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

/// Post how a player ship's craft job ended, unless the player cancelled
/// it. A job runs only once the item and recipe catalogs load.
fn post_craft_job_notice(
    mut ended: MessageReader<CraftJobEnded>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    mut notices: MessageWriter<HudNotice>,
) {
    for ended in ended.read() {
        if !q_player.contains(ended.ship) {
            continue;
        }
        let (Some(items), Some(recipes)) = (items.as_deref(), recipes.as_deref()) else {
            continue;
        };
        if let Some(line) = craft_job_end_line(items, recipes.design(&ended.recipe), &ended.end) {
            debug!("hud_notice: {line}");
            notices.write(HudNotice::new(line));
        }
    }
}

/// The notice line for a craft step of `recipe` the player asked for that
/// finished; `None` for a cancel, whose pane row goes.
fn craft_job_end_line(
    items: &GameItems,
    recipe: &RecipeDesign,
    end: &CraftJobEndType,
) -> Option<String> {
    match end {
        CraftJobEndType::Crafted { batches } => Some(format!(
            "CRAFTED {} {}",
            u64::from(*batches) * u64::from(recipe.output_count()),
            items.design(recipe.output_item()).name.to_uppercase()
        )),
        CraftJobEndType::Cancelled { .. } => None,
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

/// The notice line for a repair job that ended on its own; `None` for a
/// cancel.
fn repair_job_end_line(code: &str, end: &RepairJobEndType) -> Option<String> {
    let plates = |count: u32| {
        if count == 1 {
            "1 PLATE".to_string()
        } else {
            format!("{count} PLATES")
        }
    };
    Some(match end {
        RepairJobEndType::Repaired { plates: count } => {
            format!("{code} REPAIRED: {}", plates(*count))
        }
        RepairJobEndType::RepairStopped { reason, .. } => {
            let why = match reason {
                PlateRepairRefusalType::NoPlates | PlateRepairRefusalType::InsufficientPlates => {
                    "NO PLATES"
                }
                PlateRepairRefusalType::Destroyed | PlateRepairRefusalType::NoIntegrity => {
                    "SECTION LOST"
                }
                PlateRepairRefusalType::Full | PlateRepairRefusalType::ExcessPlates => "FULL",
            };
            format!("{code} REPAIR STOPPED: {why}")
        }
        RepairJobEndType::Cancelled { .. } => return None,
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
/// in the refusal lines' register. A hull with no name posts `DOCKED`.
fn post_dock_clamped_notice(
    clamped: On<DockClamped>,
    q_child_of: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    q_names: Query<&Name>,
    mut notices: MessageWriter<HudNotice>,
) {
    let Some(partner) =
        player_dock_partner(clamped.entity, clamped.partner, &q_child_of, &q_player)
    else {
        return;
    };
    let line = match q_names.get(partner) {
        Ok(name) => format!("DOCKED {}", name.as_str().to_uppercase()),
        Err(_) => "DOCKED".to_string(),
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

/// Post `HAIL <CALLER>` when a hull hails the player with a job.
fn post_hail_notice(raised: On<HailRaised>, mut notices: MessageWriter<HudNotice>) {
    let line = format!("HAIL {}", raised.caller.to_uppercase());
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
fn show_hud_notices(
    time: Res<Time<Virtual>>,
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
    if !column.0.is_empty() {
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
        let mut line = notice.line.clone();
        if let Some(index) = earlier {
            let old = column.0.remove(index).line;
            if let (HudNoticeLineType::Pickup(old), HudNoticeLineType::Pickup(new)) =
                (old, &mut line)
            {
                new.amount = new.amount.saturating_add(old.amount);
            }
        }
        column.0.push(HudNoticeLine {
            line,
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

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};

    use super::*;

    /// Virtual time each `app.update()` advances in this rig, measured: the
    /// strategy asks for 0.5 s and `Time<Virtual>`'s `max_delta` clamps every
    /// frame to 0.25 s (the first frame advances 0.0).
    const FRAME_SECS: f32 = 0.25;

    /// Which cues reached `PlaySound`, by handle identity and category.
    #[derive(Resource, Default)]
    struct NoticeCues {
        interface: usize,
        payout: usize,
        other: usize,
    }

    /// The notice wiring on a manual clock, with a real UI sound bank and a
    /// `PlaySound` capture.
    fn notice_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(StatesPlugin);
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<AudioSource>();
        app.init_asset::<Image>();
        app.init_resource::<ItemCategoryIcons>();
        app.insert_resource(nova_gameplay::test_support::test_items());
        app.init_resource::<ActiveUiTheme>();
        app.init_resource::<FlightVerbHints>();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.5,
        )));
        let bank = SoundBank::load(
            app.world().resource::<AssetServer>(),
            nova_sound::UI_SFX_FILES,
        );
        app.insert_resource(bank);
        app.init_resource::<NoticeCues>();
        app.add_observer(
            |sfx: On<PlaySound>, bank: Res<SoundBank<UiSfx>>, mut cues: ResMut<NoticeCues>| {
                if sfx.sound == bank.get(UiSfx::HudNotice)
                    && sfx.category == SoundCategoryType::Notice
                    && sfx.at == SoundAt::Ui
                {
                    cues.interface += 1;
                } else if sfx.sound == bank.get(UiSfx::Payout)
                    && sfx.category == SoundCategoryType::UiConfirm
                    && sfx.at == SoundAt::Ui
                {
                    cues.payout += 1;
                } else {
                    cues.other += 1;
                }
            },
        );
        app.add_plugins(HudNoticePlugin);
        app.world_mut().spawn(hud_notice_column_hud());
        app.update();
        app
    }

    fn refuse(app: &mut App, line: Option<&str>) {
        app.world_mut()
            .resource_mut::<FlightVerbHints>()
            .dock_refusal = line.map(str::to_string);
    }

    fn post(app: &mut App, notice: HudNotice) {
        app.world_mut()
            .resource_mut::<Messages<HudNotice>>()
            .write(notice);
    }

    fn pickup(item: &str, count: u32, hold_total: u32) -> HudNotice {
        HudNotice::pickup(&TakenStack {
            item: item.into(),
            count,
            hold_total,
        })
    }

    fn advance(app: &mut App, secs: f32) {
        for _ in 0..(secs / FRAME_SECS).ceil() as usize {
            app.update();
        }
    }

    /// Every drawn line, top first: its whole text and its text alpha.
    fn drawn(app: &mut App) -> Vec<(String, f32)> {
        let world = app.world_mut();
        let column = world
            .query_filtered::<Option<&Children>, With<HudNoticeColumnMarker>>()
            .single(world)
            .expect("one column")
            .map(|children| children.iter().collect::<Vec<_>>())
            .unwrap_or_default();
        column
            .into_iter()
            .filter(|chip| world.get::<HudNoticeLineMarker>(*chip).is_some())
            .map(|chip| {
                let mut words = Vec::new();
                let mut alpha = 0.0;
                for word in world
                    .get::<Children>(chip)
                    .expect("a line has words")
                    .iter()
                {
                    let Some(text) = world.get::<Text>(word) else {
                        continue;
                    };
                    if world.get::<HudNoticeText>(word).is_some() {
                        alpha = world.get::<TextColor>(word).unwrap().0.alpha();
                    }
                    words.push(text.0.clone());
                }
                (words.join(" "), alpha)
            })
            .collect()
    }

    /// The newest drawn line and its alpha, or an empty line and zero.
    fn newest(app: &mut App) -> (String, f32) {
        drawn(app).pop().unwrap_or_default()
    }

    fn texts(app: &mut App) -> Vec<String> {
        drawn(app).into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn a_line_holds_its_dwell_then_fades_and_leaves_with_one_cue() {
        let mut app = notice_app();
        refuse(&mut app, Some("ENEMY POST REFUSES DOCKING"));
        app.update();

        assert_eq!(
            drawn(&mut app),
            [("ENEMY POST REFUSES DOCKING".to_string(), 1.0)],
            "a fresh line shows at full strength"
        );
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);

        // Still full strength just before the dwell ends.
        advance(&mut app, NOTICE_DWELL_SECS - 2.0 * FRAME_SECS);
        assert_eq!(newest(&mut app).1, 1.0, "the line holds through its dwell");

        // Fading partway through the fade, gone after it.
        advance(&mut app, 2.0 * FRAME_SECS + FRAME_SECS);
        let (_, fading) = newest(&mut app);
        assert!(
            fading > 0.0 && fading < 1.0,
            "the line fades after its dwell, read {fading}"
        );
        advance(&mut app, NOTICE_FADE_SECS);
        assert!(
            drawn(&mut app).is_empty(),
            "the column empties after the fade"
        );

        let cues = app.world().resource::<NoticeCues>();
        assert_eq!(cues.interface, 1, "one line, one cue");
        assert_eq!(cues.other, 0, "the cue plays only on the interface route");
    }

    /// Lines join at the bottom and keep their own clocks, so the oldest is
    /// first and leaves first while the newer ones hold.
    #[test]
    fn lines_join_at_the_bottom_and_the_oldest_leaves_first() {
        let mut app = notice_app();
        post(
            &mut app,
            HudNotice::new("SECTOR (4, -2, 0)").tail("- FIRST VISIT"),
        );
        app.update();
        advance(&mut app, 1.0);
        post(&mut app, HudNotice::objective_done("Hold station"));
        app.update();
        post(&mut app, pickup("base/IronOre", 4, 16));
        app.update();
        assert_eq!(
            texts(&mut app),
            [
                "SECTOR (4, -2, 0) - FIRST VISIT",
                "HOLD STATION",
                "+ 4 IRON ORE (16)"
            ],
            "oldest first, newest at the bottom"
        );

        // Past the first line's dwell and fade, inside the others'.
        advance(&mut app, NOTICE_DWELL_SECS + NOTICE_FADE_SECS - 1.0);
        let shown = drawn(&mut app);
        assert_eq!(
            shown
                .iter()
                .map(|(text, _)| text.as_str())
                .collect::<Vec<_>>(),
            ["HOLD STATION", "+ 4 IRON ORE (16)"],
            "the oldest left first"
        );
        assert!(
            shown.iter().all(|(_, alpha)| *alpha == 1.0),
            "the newer lines hold full strength: {shown:?}"
        );
    }

    /// The column holds three lines: a fourth pushes the oldest out at once,
    /// whatever its dwell left.
    #[test]
    fn a_fourth_line_pushes_the_oldest_out_at_once() {
        let mut app = notice_app();
        for line in ["UNDOCKED", "DOCK: TOO FAR", "TORPEDO DRY"] {
            post(&mut app, HudNotice::new(line));
        }
        app.update();
        assert_eq!(
            texts(&mut app),
            ["UNDOCKED", "DOCK: TOO FAR", "TORPEDO DRY"]
        );
        assert_eq!(
            app.world().resource::<NoticeCues>().interface,
            1,
            "a frame plays each cue once"
        );

        post(&mut app, HudNotice::new("CRAFTED 20 STEEL"));
        app.update();
        assert_eq!(
            texts(&mut app),
            ["DOCK: TOO FAR", "TORPEDO DRY", "CRAFTED 20 STEEL"],
            "without pickups, the oldest went at once"
        );
        assert_eq!(drawn(&mut app).len(), NOTICE_LINES);
    }

    #[test]
    fn the_oldest_pickup_leaves_before_older_text_notices_at_the_cap() {
        let mut app = notice_app();
        post(&mut app, HudNotice::new("UNDOCKED"));
        post(&mut app, pickup("base/IronOre", 4, 16));
        post(&mut app, HudNotice::new("DOCK: TOO FAR"));
        app.update();
        post(&mut app, pickup("base/HullPlate", 2, 6));
        app.update();
        assert_eq!(
            texts(&mut app),
            ["UNDOCKED", "DOCK: TOO FAR", "+ 2 HULL PLATE (6)"]
        );
        post(&mut app, HudNotice::new("TORPEDO DRY"));
        app.update();
        assert_eq!(
            texts(&mut app),
            ["UNDOCKED", "DOCK: TOO FAR", "TORPEDO DRY"]
        );
    }

    #[test]
    fn a_repeat_restarts_its_line_quietly() {
        let mut app = notice_app();
        post(&mut app, HudNotice::new("DOCK: TOO FAR"));
        app.update();
        post(&mut app, HudNotice::new("UNDOCKED"));
        app.update();
        advance(&mut app, 2.0);
        post(&mut app, HudNotice::new("DOCK: TOO FAR"));
        app.update();
        assert_eq!(texts(&mut app), ["UNDOCKED", "DOCK: TOO FAR"]);
        assert_eq!(
            app.world().resource::<NoticeCues>().interface,
            2,
            "the repeat plays no cue"
        );
        advance(&mut app, NOTICE_DWELL_SECS + NOTICE_FADE_SECS - 2.0);
        assert_eq!(
            texts(&mut app),
            ["DOCK: TOO FAR"],
            "the repeat restarted its dwell"
        );
    }

    #[test]
    fn a_fading_pickup_merges_by_item_at_the_bottom_with_a_fresh_dwell_and_latest_total() {
        let mut app = notice_app();
        post(&mut app, pickup("base/IronOre", 1_200, 1_210));
        app.update();
        advance(&mut app, 1.0);
        post(&mut app, pickup("base/HullPlate", 2, 6));
        app.update();
        advance(&mut app, 3.0);
        let original = drawn(&mut app)[0].1;
        assert!(original > 0.0 && original < 1.0);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        post(&mut app, pickup("base/IronOre", 50, 99));
        app.update();
        assert_eq!(
            texts(&mut app),
            ["+ 2 HULL PLATE (6)", "+ 1,250 IRON ORE (99)"]
        );
        assert_eq!(newest(&mut app).1, 1.0);
        assert_eq!(hud_notice_lines(app.world())[1].age_secs, 0.0);
        let cues = app.world().resource::<NoticeCues>();
        assert_eq!((cues.interface, cues.payout, cues.other), (0, 0, 0));
    }

    /// A job line and a completed objective draw in the objective amber, a
    /// plain line and a pickup in the readout tone, and only the completed
    /// objective is struck through. The tail draws in the tone's unit ink.
    #[test]
    fn the_tone_follows_what_the_line_is_about() {
        let mut app = notice_app();
        post(&mut app, HudNotice::new("JOB-1 PAID 300 CR").job());
        post(&mut app, HudNotice::objective_done("Hold station"));
        post(&mut app, pickup("base/IronOre", 4, 1_216));
        app.update();
        let theme = app.world().resource::<ActiveUiTheme>().clone();
        let world = app.world_mut();
        let mut q_words = world.query::<(&Text, &TextColor, &ChildOf, Has<HudNoticeTailText>)>();
        let mut q_struck = world.query_filtered::<&ChildOf, With<HudNoticeStrike>>();
        let struck: Vec<Entity> = q_struck.iter(world).map(ChildOf::parent).collect();
        let words: Vec<(String, Color, bool, bool)> = q_words
            .iter(world)
            .map(|(text, color, chip, tail)| {
                (
                    text.0.clone(),
                    color.0,
                    struck.contains(&chip.parent()),
                    tail,
                )
            })
            .collect();
        let find = |want: &str| {
            words
                .iter()
                .find(|(text, ..)| text == want)
                .cloned()
                .unwrap_or_else(|| panic!("no word {want}: {words:?}"))
        };
        assert_eq!(
            find("JOB-1 PAID 300 CR"),
            (
                "JOB-1 PAID 300 CR".to_string(),
                ChipTone::Amber.text(&theme),
                false,
                false
            )
        );
        assert_eq!(
            find("HOLD STATION"),
            (
                "HOLD STATION".to_string(),
                ChipTone::Amber.text(&theme),
                true,
                false
            )
        );
        assert_eq!(
            find("+ 4"),
            (
                "+ 4".to_string(),
                ChipTone::Readout.text(&theme),
                false,
                false
            )
        );
        assert_eq!(
            find("IRON ORE (1,216)"),
            (
                "IRON ORE (1,216)".to_string(),
                ChipTone::Readout.unit(&theme),
                false,
                true
            )
        );
    }

    /// A held job marked done posts `JOB-n done: hand in at STN-m` once, with
    /// one cue and no credits; a `Jobs` restored done, as a Load does, posts
    /// nothing.
    #[test]
    fn a_done_job_posts_one_notice_naming_its_hand_in_station() {
        use nova_events::prelude::{GeneratedBodyId, SectorCoord};

        let mut app = notice_app();
        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let id = JobId::slot(station.clone(), 0, 0);
        let job = Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: id.clone(),
            kind: JobType::Escort {
                hauler: GeneratedBodyId::new(
                    SectorCoord::ORIGIN,
                    "cluster_0_0_0_station_job_0_0_hauler",
                    0,
                ),
                cargo_cr: 1_500,
                raiders: 1,
            },
            target: station.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(100),
        };
        let mut jobs = Jobs::default();
        jobs.accept(job.clone());
        app.insert_resource(jobs);
        let mut chart = Chart::default();
        chart.find_station(&station, false, false, None, 0.0);
        app.insert_resource(chart);

        app.world_mut().resource_mut::<Jobs>().mark_done(&id);
        app.world_mut().trigger(JobDone { job });
        app.update();
        assert_eq!(newest(&mut app).0, "JOB-1 done: hand in at STN-1");
        assert!(
            matches!(
                hud_notice_lines(app.world())[0].line,
                HudNoticeLineType::Text {
                    kind: HudNoticeType::Job,
                    ..
                }
            ),
            "a job line draws in the objective amber"
        );
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);

        advance(&mut app, NOTICE_DWELL_SECS + NOTICE_FADE_SECS + 1.0);
        assert!(drawn(&mut app).is_empty(), "the line fades out");

        // A Load restores a done job whole and raises no `JobDone`.
        let restored = app.world().resource::<Jobs>().clone();
        *app.world_mut().resource_mut::<Jobs>() = restored;
        app.update();
        assert!(
            drawn(&mut app).is_empty(),
            "a restored done job posts nothing"
        );
        assert_eq!(
            app.world().resource::<NoticeCues>().interface,
            1,
            "one done, one cue"
        );
    }

    /// A paid hand-in posts `JOB-n PAID <reward> CR`, the terms summed, and
    /// plays no cue: the Jobs pane plays the payout sound. The next notice
    /// plays its cue as before.
    #[test]
    fn a_hand_in_posts_what_it_paid_and_plays_no_notice_cue() {
        use nova_events::prelude::{GeneratedBodyId, SectorCoord};

        let mut app = notice_app();
        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let job = Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::slot(station.clone(), 0, 0),
            kind: JobType::Escort {
                hauler: GeneratedBodyId::new(
                    SectorCoord::ORIGIN,
                    "cluster_0_0_0_station_job_0_0_hauler",
                    0,
                ),
                cargo_cr: 1_600,
                raiders: 1,
            },
            target: station,
            leg_m: 8_000,
            threat: 1,
            reward: JobReward {
                base_cr: 520,
                goods_cr: 400,
                range_cr: 240,
                threat_cr: 300,
            },
        };

        app.world_mut().trigger(JobHandedIn {
            job,
            code: "JOB-2".to_string(),
            hull: Entity::PLACEHOLDER,
        });
        app.update();
        assert_eq!(newest(&mut app), ("JOB-2 PAID 1,460 CR".to_string(), 1.0));
        let cues = app.world().resource::<NoticeCues>();
        assert_eq!(
            (cues.interface, cues.other),
            (0, 0),
            "the paid notice plays no cue"
        );

        refuse(&mut app, Some("RELAY DOCK OCCUPIED"));
        app.update();
        assert_eq!(
            texts(&mut app),
            ["JOB-2 PAID 1,460 CR", "RELAY DOCK OCCUPIED"]
        );
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);
    }

    /// A hail posts `HAIL <CALLER>` with the notice cue. Its job's done posts
    /// nothing, and its pay posts the `PAID` line with the payout sound once:
    /// no pane is open in space to play it.
    #[test]
    fn a_hail_posts_its_caller_and_its_paid_job_plays_the_payout_sound() {
        use nova_events::prelude::{GeneratedBodyId, SectorCoord};

        let mut app = notice_app();
        let caller = GeneratedBodyId::new(SectorCoord::ORIGIN, "encounter_0_caller", 0);
        let job = Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::hail(caller.clone(), 0),
            kind: JobType::Distress {
                caller: caller.clone(),
            },
            target: caller,
            leg_m: 6_000,
            threat: 0,
            reward: JobReward::flat(300),
        };
        app.init_resource::<Chart>();
        app.world_mut().trigger(HailRaised {
            caller: "Vell civilian".to_string(),
            job: job.clone(),
        });
        app.update();
        assert_eq!(newest(&mut app).0, "HAIL VELL CIVILIAN");
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);

        let mut jobs = Jobs::default();
        jobs.accept(job.clone());
        jobs.mark_done(&job.id);
        app.insert_resource(jobs);
        app.world_mut().trigger(JobDone { job: job.clone() });
        app.update();
        assert_eq!(
            texts(&mut app),
            ["HAIL VELL CIVILIAN"],
            "a done hail job names no hand-in"
        );

        app.world_mut().trigger(JobHandedIn {
            job,
            code: "JOB-1".to_string(),
            hull: Entity::PLACEHOLDER,
        });
        app.update();
        assert_eq!(newest(&mut app), ("JOB-1 PAID 300 CR".to_string(), 1.0));
        app.update();
        let cues = app.world().resource::<NoticeCues>();
        assert_eq!(
            (cues.interface, cues.payout, cues.other),
            (1, 1, 0),
            "the paid line plays the payout sound once"
        );
    }

    /// A refused supply dock posts `JOB-n: SHORT <missing> <ITEM>` under the
    /// `DOCKED <NAME>` line of the same dock, one cue for the two, and again
    /// on the next refused dock.
    #[test]
    fn a_refused_supply_dock_posts_what_the_hold_lacks_under_the_docked_line() {
        use nova_events::prelude::{GeneratedBodyId, SectorCoord};

        let mut app = notice_app();
        app.insert_resource(nova_gameplay::test_support::test_items());
        let (_, player_port) = hull(&mut app, "Kestrel", true);
        let (caller, _) = hull(&mut app, "Vell caller", false);
        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let id = JobId::slot(station.clone(), 0, 0);
        let mut jobs = Jobs::default();
        jobs.accept(Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: id.clone(),
            kind: JobType::Supply {
                caller: GeneratedBodyId::new(
                    SectorCoord::ORIGIN,
                    "cluster_0_0_0_station_job_0_0_caller",
                    0,
                ),
                item: "base/Medkit".into(),
                count: 4,
            },
            target: station,
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(700),
        });
        app.insert_resource(jobs);
        let short = || SupplyRefused {
            id: id.clone(),
            refusal: SupplyRefusalType::ShortItems {
                item: "base/Medkit".into(),
                need: 4,
                have: 1,
            },
        };

        app.world_mut().trigger(DockClamped {
            entity: player_port,
            partner: caller,
        });
        app.world_mut().trigger(short());
        app.update();
        assert_eq!(
            texts(&mut app),
            ["DOCKED VELL CALLER", "JOB-1: SHORT 3 MEDKIT"]
        );
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);

        advance(&mut app, NOTICE_DWELL_SECS + NOTICE_FADE_SECS + 1.0);
        app.world_mut().trigger(short());
        app.update();
        assert_eq!(
            texts(&mut app),
            ["JOB-1: SHORT 3 MEDKIT"],
            "the next refused dock posts again"
        );
        assert_eq!(app.world().resource::<NoticeCues>().interface, 2);
    }

    /// A hull with a port on it, named.
    fn hull(app: &mut App, name: &str, player: bool) -> (Entity, Entity) {
        let mut root = app.world_mut().spawn(Name::new(name.to_string()));
        if player {
            root.insert(PlayerSpaceshipMarker);
        }
        let root = root.id();
        let port = app.world_mut().spawn(ChildOf(root)).id();
        (root, port)
    }

    /// The player's clamp closing posts `DOCKED <NAME>` once and letting go
    /// posts `UNDOCKED` once, from either end of the dock; a dock between two
    /// other hulls posts nothing.
    #[test]
    fn the_players_dock_posts_docked_and_undocked_once_and_another_pairs_dock_posts_nothing() {
        let mut app = notice_app();
        let (player, player_port) = hull(&mut app, "Tender", true);
        let (station, station_port) = hull(&mut app, "Waystation", false);
        let (raider, raider_port) = hull(&mut app, "Raider", false);

        app.world_mut().trigger(DockClamped {
            entity: player_port,
            partner: station,
        });
        app.update();
        assert_eq!(newest(&mut app).0, "DOCKED WAYSTATION");
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);

        // The partner lets go: the player's hull is the other end.
        app.world_mut().trigger(DockReleased {
            entity: station_port,
            partner: player,
        });
        app.update();
        assert_eq!(newest(&mut app).0, "UNDOCKED");
        assert_eq!(app.world().resource::<NoticeCues>().interface, 2);

        advance(&mut app, NOTICE_DWELL_SECS + NOTICE_FADE_SECS + 1.0);
        app.world_mut().trigger(DockClamped {
            entity: raider_port,
            partner: station,
        });
        app.world_mut().trigger(DockReleased {
            entity: station_port,
            partner: raider,
        });
        app.update();
        assert!(
            drawn(&mut app).is_empty(),
            "another pair's dock is not news"
        );
        assert_eq!(app.world().resource::<NoticeCues>().interface, 2);
    }

    /// A player reserve crossing posts its line with one cue; another ship's
    /// crossing posts nothing.
    #[test]
    fn a_reserve_crossing_posts_the_item_and_what_is_left() {
        let mut app = notice_app();
        app.insert_resource(nova_gameplay::test_support::test_items());
        let (player, _) = hull(&mut app, "Kestrel", true);
        let (raider, _) = hull(&mut app, "Raider", false);
        let crossed = |ship, item: &str, warning, reserve| AmmoReserveCrossed {
            ship,
            item: item.into(),
            warning,
            reserve,
        };

        app.world_mut().trigger(crossed(
            raider,
            "base/PdcRound",
            AmmoReserveWarningType::Low,
            400,
        ));
        app.update();
        assert!(
            drawn(&mut app).is_empty(),
            "another ship's hold is not news"
        );

        app.world_mut().trigger(crossed(
            player,
            "base/PdcRound",
            AmmoReserveWarningType::Low,
            400,
        ));
        app.update();
        assert_eq!(newest(&mut app).0, "PDC ROUND LOW: 400");
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);

        app.world_mut().trigger(crossed(
            player,
            "base/Torpedo",
            AmmoReserveWarningType::Dry,
            0,
        ));
        app.update();
        assert_eq!(newest(&mut app).0, "TORPEDO DRY");
        assert_eq!(app.world().resource::<NoticeCues>().interface, 2);
    }

    #[test]
    fn a_held_refusal_does_not_repeat_the_cue() {
        let mut app = notice_app();
        refuse(&mut app, Some("ENEMY POST REFUSES DOCKING"));
        // The hints carry the line every frame the lock holds, past the dwell
        // and the fade.
        advance(&mut app, NOTICE_DWELL_SECS + NOTICE_FADE_SECS + 1.0);
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);
        assert!(
            drawn(&mut app).is_empty(),
            "a held refusal posts once and leaves"
        );

        // Another station's line is a new notice.
        refuse(&mut app, Some("RELAY DOCK OCCUPIED"));
        app.update();
        assert_eq!(newest(&mut app).0, "RELAY DOCK OCCUPIED");
        assert_eq!(app.world().resource::<NoticeCues>().interface, 2);
    }

    /// A finished craft step names the output it made; a cancel posts
    /// nothing.
    #[test]
    fn a_craft_end_names_its_output_and_a_cancel_posts_nothing() {
        let items = nova_gameplay::test_support::test_items();
        let recipe = RecipeDesign {
            id: RecipeDesignId::from("base/pdc_round"),
            inputs: vec![("base/IronOre".into(), 1), ("base/StoneOre".into(), 1)],
            output: nova_gameplay::prelude::RecipeOutput::Item("base/PdcRound".into(), 100),
            duration_secs: Some(8.0),
        };
        let line = |end| craft_job_end_line(&items, &recipe, &end);
        assert_eq!(
            line(CraftJobEndType::Crafted { batches: 5 }).as_deref(),
            Some("CRAFTED 500 PDC ROUND")
        );
        assert_eq!(line(CraftJobEndType::Cancelled { batches: 2 }), None);
    }

    /// A bounty hand-in that the station paid as `code`.
    fn bounty_paid(code: &str) -> JobHandedIn {
        use nova_events::prelude::{GeneratedBodyId, SectorCoord};

        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        JobHandedIn {
            job: Job {
                job_id: None,
                item_ask_cr: 0,
                target_sections: 0,
                id: JobId::slot(station.clone(), 0, 0),
                kind: JobType::Bounty {
                    hull: GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_hull", 0),
                    hull_name: "Raider".to_string(),
                },
                target: station,
                leg_m: 0,
                threat: 0,
                reward: JobReward::flat(400),
            },
            code: code.to_string(),
            hull: Entity::PLACEHOLDER,
        }
    }

    /// A step turning met posts `GOAL-n done: hand in` with the notice cue,
    /// and its hand-in posts `GOAL-n PAID <reward> CR` under it, silent: the
    /// Jobs pane plays the payout sound.
    #[test]
    fn a_done_step_posts_goal_done_and_a_paid_step_posts_goal_paid() {
        let mut app = notice_app();
        app.world_mut().trigger(GoalStepDone {
            step: 0,
            reward_cr: 3_000,
        });
        app.update();
        assert_eq!(newest(&mut app), ("GOAL-1 done: hand in".to_string(), 1.0));
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);

        app.world_mut().trigger(GoalStepHandedIn {
            step: 0,
            reward_cr: 3_000,
        });
        app.update();
        assert_eq!(
            texts(&mut app),
            ["GOAL-1 done: hand in", "GOAL-1 PAID 3,000 CR"]
        );
        let cues = app.world().resource::<NoticeCues>();
        assert_eq!(
            (cues.interface, cues.payout, cues.other),
            (1, 0, 0),
            "the paid line plays no cue"
        );
    }

    /// The third bounty's hand-in meets step 1 on the same frame: its `JOB-3
    /// PAID` line shows first and the goal's line joins under it with its
    /// cue, so the player sees both at once.
    #[test]
    fn a_goal_line_joins_under_the_job_paid_line_of_the_same_hand_in() {
        let mut app = notice_app();
        app.world_mut().trigger(bounty_paid("JOB-3"));
        app.world_mut().trigger(GoalStepDone {
            step: 0,
            reward_cr: 3_000,
        });
        app.update();
        assert_eq!(
            texts(&mut app),
            ["JOB-3 PAID 400 CR", "GOAL-1 done: hand in"]
        );
        assert_eq!(app.world().resource::<NoticeCues>().interface, 1);
    }

    /// The column stands at the empty stack's top, then one stack gap under
    /// the stack's last chip once the stack shows one.
    #[test]
    fn the_column_stands_under_the_objective_stack() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.spawn(hud_notice_column_hud());
        let top = |world: &mut World| {
            let node = world
                .query_filtered::<&Node, With<HudNoticeColumnMarker>>()
                .single(world)
                .expect("one column");
            match node.top {
                Val::Px(px) => px,
                other => panic!("the column is placed in pixels, got {other:?}"),
            }
        };
        let stack = world
            .spawn((
                ObjectiveStackHudMarker,
                Node {
                    top: Val::Px(95.0),
                    ..default()
                },
                ComputedNode::DEFAULT,
            ))
            .id();
        world
            .run_system_once(stand_under_the_objective_stack)
            .unwrap();
        assert_eq!(top(&mut world), 95.0, "an empty stack: its own top");

        world.get_mut::<ComputedNode>(stack).unwrap().size.y = 60.0;
        world
            .run_system_once(stand_under_the_objective_stack)
            .unwrap();
        assert_eq!(top(&mut world), 95.0 + 60.0 + metrics::GAP_S);
    }

    /// A line of any length stands centred on the screen midline, on a 1280
    /// and a 1024 px wide window, as the objective chips above it do.
    #[test]
    fn a_line_of_any_length_is_centred_on_the_midline() {
        use crate::chip_layout_rig::{chip_layout_app, measure, set_rig_width, settle};

        let mut app = chip_layout_app();
        let theme = app.world().resource::<ActiveUiTheme>().clone();
        let column = app.world_mut().spawn(hud_notice_column_hud()).id();
        let mut widths = Vec::new();
        for view_width in [1280_u32, 1024] {
            set_rig_width(&mut app, view_width);
            for text in ["UNDOCKED", "HULL-3 REPAIR STOPPED: NO PLATES"] {
                app.world_mut()
                    .entity_mut(column)
                    .despawn_related::<Children>();
                let line = HudNoticeLine {
                    line: HudNotice::new(text).line,
                    age_secs: 0.0,
                };
                let bundle = notice_line(&line, &theme, app.world());
                let chip = app.world_mut().spawn((bundle, ChildOf(column))).id();
                settle(&mut app);
                let rect = measure(&app, chip).rect;
                let midline = view_width as f32 / 2.0;
                assert!(
                    (rect.center().x - midline).abs() <= 1.0,
                    "`{text}` at {view_width} px: line {rect:?} centres at {} not {midline}",
                    rect.center().x
                );
                widths.push(rect.width());
            }
        }
        assert!(
            widths[1] > 2.0 * widths[0],
            "delivery guard: the long line draws a much wider chip: {widths:?}"
        );
    }
}
