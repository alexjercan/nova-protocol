//! The dialogue box: the HUD surface for what people SAY to the player.
//!
//! Data path: a scenario's `NarrativeCue` action appends to the event world's
//! story log (nova_scenario), whose sync copies it into [`StoryFeed`] here
//! (write-on-diff). The box says that feed ONE line at a time, in the middle
//! of the screen above the key row: the speaker's face, the name, and the
//! words typed out. Every speaker is drawn the same way.
//!
//! A line stays for the time its words take to read ([`comms_reading_secs`]),
//! or for its authored dwell, and then the next one comes by itself. The
//! next-message key ([`MESSAGE_NEXT_ACTION`]) goes on sooner: one press puts
//! the whole line up, the next press takes the next line.
//! [`MessageNextType::Key`] leaves going on to the key alone, except in a
//! skippable scene: its lines come on the scene's own clock, so there they go
//! on by themselves in either setting. Passing the last queued line also asks
//! the scenario for the next dialogue beat ([`MessagePassed`]).
//!
//! A line may give an objective: its words for it are gold, behind the diamond
//! of its mark in the world. A line may also have a hint: how to do it, and
//! with which keys, in a darker strip at the foot of the box. The box is the
//! one place for both, and they leave with it; the Comms log keeps them.
//!
//! The notices of the ship ([`hud_notice`](super::hud_notice)) show in the same
//! place while nobody talks.
//!
//! Waiting lines queue up to [`COMMS_PENDING_CAP`]; past that the oldest
//! waiting line goes. The story log, and the Comms pane that draws it, keep
//! every line.
//!
//! Scenario teardown clears the event world, the sync writes an empty feed,
//! and the box resets at once, so a line cannot leak into the next scenario or
//! the menu.

use std::collections::VecDeque;

use bevy::{prelude::*, ui::ComputedUiRenderTargetInfo};
use nova_gameplay::{
    asset_ref::AssetRef,
    prelude::{ClockFreeze, FreezeOwner, GameObjectives},
    PauseStates,
};
use nova_input::prelude::{InputBindings, InputDeviceType, InputSources};
use nova_sound::prelude::{PlaySound, SoundBank, SoundCategoryType, UiSfx};
use nova_ui::{
    prelude::{in_input_mode, panel, InputMode, ThemedSurface, UiSurfaceType, HUD_FRONT_Z},
    theme::{UiColorType, BORDER_W},
    widget::{
        key_chip, metrics, KeyChipLabel, ThemedFill, ThemedRadius, ThemedRoleBorder, ThemedText,
        UiPaintType, UiText,
    },
};
use serde::{Deserialize, Serialize};

use super::{
    cinematic_prompt::{CinematicPrompt, CinematicPromptMarker, CINEMATIC_SKIP_HOLD_SECS},
    cinematic_title::{low_bar_top_px, LaidOutLowBar},
    hud_notice::HudNoticeColumnMarker,
    keybind_dock::{column_floor_px, LaidOutDock},
    message_text::{message_height, message_letters, MessageText},
    target_inset::{TargetInsetHudMarker, INSET_MIN_HEIGHT_PX},
    HudInterfaceExempt, HudSelfDrivenVisibility, HudTier,
};
use crate::prelude::HudKeepOutPanel;

/// The story feed, the dialogue box's checkpoint, its setting and its timing.
pub mod prelude {
    pub use super::{
        capture_comms_display, comms_line_secs, comms_reading_secs, reset_comms_display,
        restore_comms_display, CommsBox, CommsQueue, MessageNextType, MessagePassed, OutcomeBand,
        OutcomeScreen, SavedCommsCard, SavedCommsDisplay, StoryFeed, StoryLine,
        COMMS_DWELL_MAX_SECS, COMMS_DWELL_MIN_SECS, MESSAGE_NEXT_ACTION,
    };
}

/// One line somebody says, as delivered to the HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct StoryLine {
    /// Who says it.
    pub speaker: String,
    /// The words.
    pub text: String,
    /// The id of the objective that the line gives. Its words for it are the
    /// gold ones in `text`.
    pub objective: Option<String>,
    /// How to do it, and with which keys. Never empty.
    pub hint: Option<String>,
    /// Authored on-screen hold (seconds); `None` holds the line for its
    /// reading time. Clamped to the documented range at use.
    pub dwell: Option<f32>,
    /// The speaker's face. `None` draws the first letter of the name.
    pub icon: Option<AssetRef<Image>>,
    /// The scenario clock when it was said, in seconds. `None` for a message
    /// of an older save, which did not keep it.
    pub said_at: Option<f64>,
}

/// The loaded scenario's story-message log, in delivery order. Written by
/// nova_scenario's event-world sync (append-only within a scenario, emptied
/// on teardown); the dialogue box says it line by line.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct StoryFeed(pub Vec<StoryLine>);

/// What takes the player from one message to the next, kept in
/// `settings.ron`. The key works in both.
///
/// `Resource`-only on purpose, like the menu's settings: on Bevy 0.20 a
/// `#[derive(Resource)]` type is component-backed, so this doubles as the
/// `Component` that `button_on_setting::<MessageNextType>` needs.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect, Serialize, Deserialize)]
#[reflect(Resource)]
pub enum MessageNextType {
    /// The next message comes when this one had its reading time.
    #[default]
    Auto,
    /// A message stays until the player presses the key.
    Key,
}

impl MessageNextType {
    /// The options, in row order.
    pub const ALL: [Self; 2] = [Self::Auto, Self::Key];

    /// What the option reads.
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Key => "On key",
        }
    }
}

/// The player pressed on past the last queued line.
#[derive(Message, Clone, Copy, Debug)]
pub struct MessagePassed {
    /// The dismissed line's index in the scenario story log.
    pub story_index: usize,
}

/// The input action that goes to the next message. It follows
/// `scenario_advance`, so it shares that key and moves with it on a rebind.
pub const MESSAGE_NEXT_ACTION: &str = "message_next";

/// The shortest hold an authored `dwell` gets (content_lint warns against the
/// same numbers).
pub const COMMS_DWELL_MIN_SECS: f32 = 3.0;
/// The longest hold of any line, authored or read.
pub const COMMS_DWELL_MAX_SECS: f32 = 30.0;

/// Reading time: this long to notice a new line and find its start, and then
/// this long for each word (about 160 a minute, slow enough to read while
/// flying), never less than the floor.
const READ_NOTICE_SECS: f32 = 2.2;
const READ_WORD_SECS: f32 = 0.38;
const READ_MIN_SECS: f32 = 4.0;

/// How many lines may WAIT before the oldest is dropped: more than any scene
/// says at once, and few enough that the box is never minutes behind a
/// scenario that posts without end.
const COMMS_PENDING_CAP: usize = 24;

/// The cards a v0.19.0 save may have on screen. That version drew a stack of
/// three; the box says the first and queues the others.
const SAVED_VISIBLE_MAX: usize = 3;

/// Letters typed out a second.
const TYPE_RATE: f32 = 42.0;

/// How long the box takes to come and to go, and how far it moves.
const SLIDE_SECS: f32 = 0.25;
const SLIDE_PX: f32 = metrics::GAP;

/// The box, its face and its two text sizes, in logical px. Wide and flat: it
/// stands in front of the player's own ship, which the camera holds in the
/// middle of the lower half.
const BOX_WIDTH_PX: f32 = 1480.0;
const BOX_MAX_WIDTH_PERCENT: f32 = 84.0;
/// The face is this share of the window's height, so the box leaves a small
/// window to the ship, and never larger than [`FACE_MAX_PX`].
const FACE_HEIGHT_VH: f32 = 13.5;
const FACE_MAX_PX: f32 = 146.0;
/// The face over the TAB interface: the box covers the foot of the open pane,
/// so it takes less.
const INTERFACE_FACE_PX: f32 = 84.0;
const FOOT_FONT_PX: f32 = 14.0;
const READ_BAR_PX: f32 = 4.0;

/// How far off the bottom of the screen the box stands with no keybind dock
/// on screen: the HUD's screen edge inset.
const COMMS_BOTTOM_PX: f32 = metrics::GAP_XL;

/// Seconds `text` takes to read, and so how long its line stays when nobody
/// presses the key. A scenario paces a talk with this: the next line, or the
/// objective the line introduces, comes when this one has been read.
pub fn comms_reading_secs(text: &str) -> f32 {
    let words = text.split_whitespace().count() as f32;
    (READ_NOTICE_SECS + words * READ_WORD_SECS).clamp(READ_MIN_SECS, COMMS_DWELL_MAX_SECS)
}

/// [`comms_reading_secs`] of a line with a `hint` under it: the player reads
/// both.
pub fn comms_line_secs(text: &str, hint: Option<&str>) -> f32 {
    match hint {
        Some(hint) => comms_reading_secs(&format!("{text} {hint}")),
        None => comms_reading_secs(text),
    }
}

fn hold_secs(line: &StoryLine) -> f32 {
    line.dwell.map_or_else(
        || comms_line_secs(&line.text, line.hint.as_deref()),
        |secs| secs.clamp(COMMS_DWELL_MIN_SECS, COMMS_DWELL_MAX_SECS),
    )
}

/// Seconds the line takes to type out: at [`TYPE_RATE`], and never past half
/// of its hold.
fn typing_secs(line: &StoryLine) -> f32 {
    (message_letters(&line.text) as f32 / TYPE_RATE).min(hold_secs(line) / 2.0)
}

/// The box's full, laid-out root.
#[derive(Component)]
pub(crate) struct CommsPanelMarker;

/// The box itself. The TAB interface measures it to keep its panes clear.
#[derive(Component)]
pub struct CommsBox;

/// The root of the VICTORY or DEFEAT screen. Its first button shows the key
/// that the box shows for the next message, so the box hides its own.
#[derive(Component)]
pub struct OutcomeScreen;

/// The lower-third VICTORY or DEFEAT band. The comms box stands above it during
/// live `OnOutcome` scenes so the two never overlap.
#[derive(Component)]
pub struct OutcomeBand;

/// The well the face stands in.
#[derive(Component)]
struct CommsFaceWell;

/// The speaker's picture.
#[derive(Component)]
struct CommsFace;

/// The words, typed out.
#[derive(Component)]
struct CommsWords;

/// The words of the strip at the foot of the box.
#[derive(Component)]
struct CommsHint;

/// The room the words stand in, as wide as a line can be.
#[derive(Component)]
struct CommsWordsRoom;

/// The least the words shrink to, in logical px, for a long line in a small
/// window.
const WORDS_MIN_PX: f32 = 16.0;

/// The height of the box without its words: the border, the padding, the name
/// row, the foot, and the gaps between them.
const BOX_FRAME_PX: f32 = 2.0 * (BORDER_W + metrics::GAP_L + metrics::GAP)
    + NAME_FONT_PX * NAME_LINE_HEIGHT
    + FOOT_MIN_PX;
const NAME_FONT_PX: f32 = 22.0;
/// Bevy's default line height against the font size.
const NAME_LINE_HEIGHT: f32 = 1.2;
const FOOT_MIN_PX: f32 = 20.0;

/// The most of the screen's height the box takes while its words can still
/// shrink: the marks it talks about are in the other half.
const BOX_MAX_HEIGHT_SHARE: f32 = 0.5;

/// The hint's size against the words, and its limits in logical px.
const HINT_SHARE: f32 = 0.75;
const HINT_MAX_PX: f32 = 22.0;

/// The size of the hint under words of the size `words`.
fn hint_px(words: f32) -> f32 {
    (words * HINT_SHARE)
        .round()
        .clamp(WORDS_MIN_PX, HINT_MAX_PX)
}

/// How tall the strip of `hint` is under words of the size `words`, in a box
/// `width` wide (logical px).
fn hint_strip_px(hint: &str, words: f32, width: f32) -> f32 {
    message_height(hint, hint_px(words), width - 2.0 * metrics::GAP_L)
        + 2.0 * metrics::GAP_S
        + BORDER_W
}

/// The largest whole size, from `most` down to [`WORDS_MIN_PX`], at which the
/// words of `line` fit a room `words_width` wide, and the words and the strip of
/// its hint together fit `height` (logical px). The strip is as wide as the box.
fn fitting_words_px(
    line: &StoryLine,
    most: f32,
    words_width: f32,
    box_width: f32,
    height: f32,
) -> f32 {
    let tall = |px: f32| {
        message_height(&line.text, px, words_width)
            + line
                .hint
                .as_deref()
                .map_or(0.0, |hint| hint_strip_px(hint, px, box_width))
    };
    let mut px = most;
    while px > WORDS_MIN_PX && tall(px) > height {
        px -= 1.0;
    }
    px
}

/// The largest size of the words in logical px, in flight and over the TAB
/// interface.
fn words_px(over_the_interface: bool) -> f32 {
    if over_the_interface {
        22.0
    } else {
        30.0
    }
}

/// The texts the box writes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum CommsTextType {
    /// The first letter of a speaker with no picture.
    Letter,
    Name,
}

impl CommsTextType {
    /// The text's size in logical px, in flight and over the TAB interface.
    fn size(self, over_the_interface: bool) -> f32 {
        match (self, over_the_interface) {
            (Self::Letter, false) => FACE_MAX_PX / 2.0,
            (Self::Letter, true) => INTERFACE_FACE_PX / 2.0,
            (Self::Name, false) => NAME_FONT_PX,
            (Self::Name, true) => 18.0,
        }
    }
}

/// The parts of the box that come and go or change size.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum CommsPartType {
    Letter,
    /// The track of the bar that shows the reading time.
    ReadTrack,
    ReadBar,
    /// The key and its word.
    Next,
    /// The strip with the hint.
    HintStrip,
}

/// The line on screen.
#[derive(Clone, Debug)]
struct LiveLine {
    story_index: usize,
    line: StoryLine,
    /// Play time since it came up. Past its hold the box is going.
    age_secs: f32,
}

impl LiveLine {
    /// How many letters are out.
    fn typed(&self) -> usize {
        let letters = message_letters(&self.line.text);
        let secs = typing_secs(&self.line);
        if self.age_secs >= secs {
            return letters;
        }
        (letters as f32 * self.age_secs / secs) as usize
    }
}

/// The line on screen at the save point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedCommsCard {
    /// Index in the append-only story, not a match by text or speaker.
    pub story_index: usize,
    /// Age on the play clock.
    pub age_secs: f32,
}

/// The dialogue box at the save point, separate from the full story log.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedCommsDisplay {
    /// Number of story entries the display queue has consumed.
    pub seen: usize,
    /// Story indexes waiting to appear, oldest first.
    pub pending: Vec<usize>,
    /// The line on screen. A v0.19.0 save holds up to three, oldest first.
    pub visible: Vec<SavedCommsCard>,
}

impl SavedCommsDisplay {
    /// Check the cursor, indexes, queue order and ages against a story of
    /// `story_len` lines.
    ///
    /// # Errors
    ///
    /// If this checkpoint could not have come from the dialogue box.
    pub fn validate(&self, story_len: usize) -> Result<(), String> {
        if self.seen > story_len {
            return Err(format!(
                "cursor {} is past {story_len} story entries",
                self.seen
            ));
        }
        if self.visible.len() > SAVED_VISIBLE_MAX
            || self.pending.len() + self.visible.len() > COMMS_PENDING_CAP + SAVED_VISIBLE_MAX
        {
            return Err("visible or pending queue exceeds its capacity".into());
        }
        let mut previous = None;
        for index in self
            .visible
            .iter()
            .map(|card| card.story_index)
            .chain(self.pending.iter().copied())
        {
            if index >= self.seen || previous.is_some_and(|last| index <= last) {
                return Err(format!(
                    "story index {index} is not in increasing consumed order (cursor {})",
                    self.seen
                ));
            }
            previous = Some(index);
        }
        if !self.pending.is_empty() && self.visible.is_empty() {
            return Err("lines wait behind an empty dialogue box".into());
        }
        for card in &self.visible {
            if !(0.0..COMMS_DWELL_MAX_SECS + 1.0).contains(&card.age_secs) {
                return Err(format!(
                    "story index {} has invalid visible age {}",
                    card.story_index, card.age_secs
                ));
            }
        }
        Ok(())
    }
}

/// The queue between [`StoryFeed`] (the log) and the line on screen.
#[derive(Resource, Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
pub struct CommsQueue {
    /// Feed entries consumed so far (the feed is append-only in-scenario).
    seen: usize,
    /// Story indexes waiting their turn, oldest first. Bounded by
    /// [`COMMS_PENDING_CAP`].
    pending: VecDeque<usize>,
    /// The line on screen.
    live: Option<LiveLine>,
    /// Play time since the box came up; it stays up between two lines.
    open_secs: f32,
    /// Whether the overflow in progress has been reported: one warning for a
    /// burst, not one for each line it costs.
    warned_overflow: bool,
}

impl CommsQueue {
    /// Whether somebody is talking now, and so whether the key is the box's.
    pub fn line_is_up(&self) -> bool {
        self.live.is_some()
    }

    /// Whether a line of `feed` is up or still to come.
    pub fn has_more_to_say(&self, feed: &StoryFeed) -> bool {
        self.line_is_up() || !self.pending.is_empty() || self.seen < feed.0.len()
    }

    /// Take these lines of the feed off the box: the one on screen and the
    /// waiting ones, also when the queue has not read them yet. The next line
    /// that waits comes up at once.
    pub fn let_go(&mut self, lines: &[usize]) {
        let end = lines.iter().max().map_or(0, |last| last + 1);
        if self.seen < end {
            self.pending.extend(self.seen..end);
            self.seen = end;
        }
        self.pending.retain(|index| !lines.contains(index));
        if self
            .live
            .as_ref()
            .is_some_and(|live| lines.contains(&live.story_index))
        {
            self.live = None;
        }
    }

    /// Drop the oldest waiting lines until the backlog fits
    /// [`COMMS_PENDING_CAP`]. What waits at the back is the scene the player is
    /// in; what is at the front answers a beat that has ended.
    fn trim_backlog(&mut self) {
        let over = self.pending.len().saturating_sub(COMMS_PENDING_CAP);
        if over == 0 {
            return;
        }
        self.pending.drain(..over);
        if !self.warned_overflow {
            self.warned_overflow = true;
            warn!(
                "comms backlog is over {COMMS_PENDING_CAP} waiting lines; dropping the oldest. \
                 A scenario is posting story faster than the player can read it."
            );
        }
    }

    /// Drop the waiting lines of the first `said` in the feed, also those the
    /// queue has not read yet. The line on screen stays up.
    pub fn drop_waiting(&mut self, said: usize) {
        self.seen = self.seen.max(said);
        self.pending.retain(|index| *index >= said);
    }

    /// Whether the box holds the bottom of the screen: a line is up, or the
    /// next one comes at once.
    pub(crate) fn is_talking(&self) -> bool {
        self.live.is_some() || !self.pending.is_empty()
    }

    /// Put the next waiting line up, if there is one.
    fn promote(&mut self, feed: &StoryFeed) -> bool {
        let Some(index) = self.pending.pop_front() else {
            return false;
        };
        if self.live.is_none() {
            self.open_secs = 0.0;
        }
        self.live = Some(LiveLine {
            story_index: index,
            line: feed.0[index].clone(),
            age_secs: 0.0,
        });
        if self.pending.len() < COMMS_PENDING_CAP {
            self.warned_overflow = false;
        }
        true
    }

    /// The key: the whole line first, then on to the next one, or away.
    /// Returns the story index when it passed the last queued line.
    fn next(&mut self) -> Option<usize> {
        let live = self.live.as_mut()?;
        let typed_at = typing_secs(&live.line);
        if live.age_secs < typed_at {
            live.age_secs = typed_at;
            return None;
        }
        live.age_secs = live
            .age_secs
            .max(hold_secs(&live.line) + f32::EPSILON * 64.0);
        self.pending.is_empty().then_some(live.story_index)
    }
}

/// Capture the delivered, waiting and visible parts of the story feed.
///
/// # Panics
///
/// If the world does not have the dialogue box's queue.
pub fn capture_comms_display(world: &World) -> SavedCommsDisplay {
    let queue = world.resource::<CommsQueue>();
    SavedCommsDisplay {
        seen: queue.seen,
        pending: queue.pending.iter().copied().collect(),
        visible: queue
            .live
            .iter()
            .map(|live| SavedCommsCard {
                story_index: live.story_index,
                age_secs: live.age_secs,
            })
            .collect(),
    }
}

/// Drop the old scenario's display state before its successor can post.
pub fn reset_comms_display(world: &mut World) {
    if let Some(mut queue) = world.get_resource_mut::<CommsQueue>() {
        *queue = CommsQueue::default();
    }
}

/// Install a validated checkpoint and its feed together, before the next
/// queue update. The line on screen makes no sound again.
/// A scenario rig without a dialogue box has no queue to restore.
///
/// # Panics
///
/// If a visible index is outside the feed supplied by the caller.
pub fn restore_comms_display(world: &mut World, feed: StoryFeed, saved: &SavedCommsDisplay) {
    let Some(mut queue) = world.get_resource_mut::<CommsQueue>() else {
        return;
    };
    let mut visible = saved.visible.iter();
    *queue = CommsQueue {
        seen: saved.seen,
        live: visible.next().map(|card| LiveLine {
            story_index: card.story_index,
            line: feed.0[card.story_index].clone(),
            age_secs: card.age_secs,
        }),
        pending: visible
            .map(|card| card.story_index)
            .chain(saved.pending.iter().copied())
            .collect(),
        // A line that was up is up again at once; with none, the box is away.
        open_secs: if saved.visible.is_empty() {
            0.0
        } else {
            SLIDE_SECS
        },
        warned_overflow: false,
    };
    queue.trim_backlog();
    world.insert_resource(feed);
}

/// Drives the dialogue box over [`StoryFeed`].
pub struct CommsPanelPlugin;

impl Plugin for CommsPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StoryFeed>();
        app.init_resource::<CommsQueue>();
        app.init_resource::<MessageNextType>();
        app.add_message::<MessagePassed>();
        app.register_type::<CommsQueue>();
        app.register_type::<MessageNextType>();
        app.add_systems(Startup, spawn_comms_panel);
        app.add_systems(
            Update,
            (
                (
                    drop_the_talk_of_done_tasks
                        .run_if(resource_exists_and_changed::<GameObjectives>),
                    enqueue_new_lines,
                    next_on_the_key
                        .run_if(a_key_can_come)
                        .run_if(in_input_mode(InputMode::Normal)),
                    drive_the_talk,
                )
                    .chain()
                    .run_if(comms_can_advance),
                (
                    size_the_box,
                    write_the_line,
                    show_the_parts,
                    draw_the_next_key,
                )
                    .chain(),
                fit_the_words,
            )
                .chain()
                .in_set(super::NovaHudSystems),
        );
        app.add_systems(
            Update,
            stand_on_the_column_floor.in_set(super::NovaHudSystems),
        );
    }
}

/// The box, built once and hidden until a line comes.
/// `HudSelfDrivenVisibility`: this widget drives its own `Visibility`, so the
/// HUD-level restore must not stomp it; the tier-off enforcement still hides
/// it with the rest of the Chrome tier.
fn spawn_comms_panel(mut commands: Commands) {
    commands
        .spawn((
            Name::new("CommsPanelHUD"),
            CommsPanelMarker,
            HudTier::Chrome,
            HudSelfDrivenVisibility,
            HudInterfaceExempt,
            GlobalZIndex::default(),
            // A lock bracket on a near planet would cross the words.
            ZIndex(HUD_FRONT_Z),
            Visibility::Hidden,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                bottom: px(COMMS_BOTTOM_PX),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            UiTransform::default(),
        ))
        .with_children(|middle| {
            middle
                .spawn((
                    Name::new("CommsDialogue"),
                    CommsBox,
                    HudKeepOutPanel,
                    Node {
                        width: px(BOX_WIDTH_PX),
                        max_width: percent(BOX_MAX_WIDTH_PERCENT),
                        border: UiRect::all(px(BORDER_W)),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                    panel(),
                    ThemedRadius::panel(),
                ))
                .with_children(|talk_box| {
                    spawn_talk(talk_box);
                    spawn_hint_strip(talk_box);
                });
        });
}

/// The face, and beside it the name, the words and the foot.
fn spawn_talk(talk_box: &mut ChildSpawnerCommands) {
    talk_box
        .spawn(Node {
            padding: UiRect::all(px(metrics::GAP_L)),
            column_gap: px(metrics::GAP_XL),
            align_items: AlignItems::Stretch,
            ..default()
        })
        .with_children(|talk| {
            spawn_face(talk);
            talk.spawn(Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                min_width: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(metrics::GAP),
                ..default()
            })
            .with_children(|column| {
                column.spawn((
                    CommsTextType::Name,
                    ink(CommsTextType::Name.size(false), UiColorType::Accent),
                ));
                column
                    .spawn((
                        CommsWordsRoom,
                        Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    ))
                    .with_children(|words| {
                        words.spawn((
                            CommsWords,
                            MessageText::new("", words_px(false), UiColorType::TextHover),
                        ));
                    });
                spawn_foot(column);
            });
        });
}

/// The strip at the foot of the box: darker than the box, under a rule.
fn spawn_hint_strip(talk_box: &mut ChildSpawnerCommands) {
    talk_box
        .spawn((
            Name::new("CommsHint"),
            CommsPartType::HintStrip,
            Node {
                display: Display::None,
                padding: UiRect::axes(px(metrics::GAP_L), px(metrics::GAP_S)),
                border: UiRect::top(px(BORDER_W)),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::SurfaceSunken, 1.0),
            BorderColor::all(Color::NONE),
            ThemedRoleBorder(UiPaintType::BlockRule),
        ))
        .with_child((
            CommsHint,
            MessageText::new("", hint_px(words_px(false)), UiColorType::TextBody),
        ));
}

fn ink(size: f32, tone: UiColorType) -> impl Bundle {
    (
        UiText,
        Text::default(),
        TextFont::from_font_size(size),
        TextColor(Color::NONE),
        ThemedText::new(tone),
    )
}

/// The speaker's face in the theme's picture well.
fn spawn_face(talk: &mut ChildSpawnerCommands) {
    talk.spawn((
        CommsFaceWell,
        Node {
            width: vh(FACE_HEIGHT_VH),
            height: vh(FACE_HEIGHT_VH),
            max_width: px(FACE_MAX_PX),
            max_height: px(FACE_MAX_PX),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(BORDER_W)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        ThemedSurface(UiSurfaceType::Preview),
    ))
    .with_children(|well| {
        well.spawn((
            CommsFace,
            ImageNode::default(),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
        ));
        well.spawn((
            CommsTextType::Letter,
            CommsPartType::Letter,
            ink(CommsTextType::Letter.size(false), UiColorType::Accent),
        ));
    });
}

/// Under the words: the reading time that is left, and the key.
fn spawn_foot(column: &mut ChildSpawnerCommands) {
    column
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_L),
            // The row keeps its height with the key gone, so the words above
            // it stay where they are.
            min_height: px(FOOT_MIN_PX),
            ..default()
        })
        .with_children(|foot| {
            foot.spawn((
                CommsPartType::ReadTrack,
                Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    height: px(READ_BAR_PX),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedFill::alpha(UiColorType::Accent, 0.18),
            ))
            .with_child((
                CommsPartType::ReadBar,
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedFill::alpha(UiColorType::Accent, 0.9),
            ));
            foot.spawn((
                CommsPartType::Next,
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(metrics::GAP),
                    margin: UiRect::left(Val::Auto),
                    ..default()
                },
            ))
            .with_children(|next| {
                next.spawn(key_chip(""));
                next.spawn((
                    UiText,
                    Text::new("NEXT"),
                    TextFont::from_font_size(FOOT_FONT_PX),
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::Accent),
                ));
            });
        });
}

/// The skip prompt as the last layout pass left it.
type LaidOutPrompt<'w, 's> = Query<
    'w,
    's,
    (
        &'static Node,
        &'static ComputedNode,
        &'static InheritedVisibility,
    ),
    (
        With<CinematicPromptMarker>,
        Without<CommsPanelMarker>,
        Without<HudNoticeColumnMarker>,
    ),
>;

/// The lower-third outcome band as the last layout pass left it.
type LaidOutOutcomeBand<'w, 's> =
    Query<'w, 's, (&'static ComputedNode, &'static InheritedVisibility), With<OutcomeBand>>;

/// Stand the box and the notices on the bottom-centre column floor
/// ([`column_floor_px`]): over the keybind dock, over the letterbox bar of a
/// title card, over the skip prompt while a scene shows it, and over the lower-third outcome band while a
/// live `OnOutcome` scene talks. The box grows upward from its bottom edge, so
/// that edge is the one thing to place.
fn stand_on_the_column_floor(
    q_dock: LaidOutDock,
    q_bar: LaidOutLowBar,
    q_prompt: LaidOutPrompt,
    q_outcome_band: LaidOutOutcomeBand,
    mut q_panel: Query<&mut Node, Or<(With<CommsPanelMarker>, With<HudNoticeColumnMarker>)>>,
) {
    let prompt_floor = q_prompt
        .iter()
        .filter(|(_, _, visible)| visible.get())
        .filter_map(|(place, node, _)| match place.bottom {
            Val::Px(bottom) => {
                Some(bottom + node.size().y * node.inverse_scale_factor + metrics::GAP)
            }
            _ => None,
        })
        .fold(0.0_f32, f32::max);
    let bar_floor = low_bar_top_px(&q_bar).map_or(0.0, |top| top + metrics::GAP);
    let outcome_floor = q_outcome_band
        .iter()
        .filter(|(_, visible)| visible.get())
        .map(|(node, _)| node.size().y * node.inverse_scale_factor + metrics::GAP)
        .fold(0.0_f32, f32::max);
    let floor = column_floor_px(&q_dock)
        .unwrap_or(COMMS_BOTTOM_PX)
        .max(prompt_floor)
        .max(bar_floor)
        .max(outcome_floor);
    let bottom = px(floor);
    for mut node in &mut q_panel {
        if node.bottom != bottom {
            node.bottom = bottom;
        }
    }
}

// Draw the restored line under the Load cover, but do not deliver new feed
// entries, take the key or advance the clock before play resumes.
fn comms_can_advance(freeze: Option<Res<ClockFreeze>>) -> bool {
    !ClockFreeze::is_resuming(freeze.as_deref())
}

/// Whether the key can be pressed at all: a capture script or a headless rig
/// has no input backend, and a menu, the outcome and the command line hold the
/// clock and own their keys.
fn a_key_can_come(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    bindings: Option<Res<InputBindings>>,
    freeze: Option<Res<ClockFreeze>>,
) -> bool {
    keys.is_some()
        && mouse.is_some()
        && bindings.is_some()
        && !freeze.is_some_and(|freeze| freeze.is_held())
}

/// Whether a scene that can be skipped plays now. It says its lines on its own
/// clock.
fn a_scene_plays(prompt: Option<&CinematicPrompt>) -> bool {
    prompt.is_some_and(|prompt| prompt.skip_action.is_some())
}

/// A player who is faster than the talk has no use for the rest of it: when an
/// objective leaves the list, the lines that still wait go. The line on screen
/// stays up, and the Comms log keeps them all. Runs before
/// [`enqueue_new_lines`], so what the completion itself says still comes.
fn drop_the_talk_of_done_tasks(
    objectives: Res<GameObjectives>,
    mut open: Local<Vec<String>>,
    mut queue: ResMut<CommsQueue>,
) {
    let now = &objectives.objectives;
    let done = open
        .iter()
        .any(|id| !now.iter().any(|objective| objective.id == *id));
    if done && !queue.pending.is_empty() {
        queue.pending.clear();
    }
    *open = now.iter().map(|objective| objective.id.clone()).collect();
}

/// New feed entries join the queue. An EMPTIED feed (scenario teardown) resets
/// everything at once.
fn enqueue_new_lines(feed: Res<StoryFeed>, mut queue: ResMut<CommsQueue>) {
    if feed.0.len() == queue.seen {
        return;
    }
    if feed.0.len() < queue.seen {
        *queue = CommsQueue::default();
    }
    let seen = queue.seen;
    queue.pending.extend(seen..feed.0.len());
    queue.seen = feed.0.len();
    queue.trim_backlog();
}

/// The key goes on when it goes down. A skippable scene is left by HOLDING the
/// same key, so there it goes on when a short press lets go.
fn next_on_the_key(
    sources: InputSources,
    bindings: Res<InputBindings>,
    prompt: Option<Res<CinematicPrompt>>,
    time: Res<Time>,
    mut held_secs: Local<Option<f32>>,
    mut queue: ResMut<CommsQueue>,
    mut passed: MessageWriter<MessagePassed>,
) {
    let Some(action) = bindings.get(MESSAGE_NEXT_ACTION) else {
        return;
    };
    let let_go = if sources.pressed(action) {
        *held_secs = Some(held_secs.unwrap_or_default() + time.delta_secs());
        None
    } else {
        held_secs.take()
    };
    let asked = if a_scene_plays(prompt.as_deref()) {
        let_go.is_some_and(|secs| secs < CINEMATIC_SKIP_HOLD_SECS)
    } else {
        sources.just_pressed(action)
    };
    if !asked {
        return;
    }
    if let Some(story_index) = queue.next() {
        passed.write(MessagePassed { story_index });
    }
}

/// Age the line on screen, and put the next one up when its time is over.
fn drive_the_talk(
    time: Res<Time>,
    feed: Res<StoryFeed>,
    setting: Res<MessageNextType>,
    prompt: Option<Res<CinematicPrompt>>,
    mut queue: ResMut<CommsQueue>,
    mut commands: Commands,
    bank: Option<Res<SoundBank<UiSfx>>>,
) {
    if queue.live.is_none() && queue.pending.is_empty() {
        return;
    }
    let by_itself = *setting == MessageNextType::Auto || a_scene_plays(prompt.as_deref());
    let delta = time.delta_secs();
    let queue = &mut *queue;
    queue.open_secs += delta;
    if let Some(live) = &mut queue.live {
        let hold = hold_secs(&live.line);
        // Without the key the age stops at the hold and the line stays.
        let stays = !by_itself && live.age_secs <= hold;
        live.age_secs += delta;
        if stays {
            live.age_secs = live.age_secs.min(hold);
        }
        if live.age_secs <= hold {
            return;
        }
    }
    if queue.promote(&feed) {
        if let Some(bank) = &bank {
            commands.trigger(PlaySound::ui(
                bank.get(UiSfx::CommsLine),
                SoundCategoryType::Comms,
            ));
        }
        return;
    }
    // Nothing waits: the box leaves.
    if queue
        .live
        .as_ref()
        .is_some_and(|live| live.age_secs >= hold_secs(&live.line) + SLIDE_SECS)
    {
        queue.live = None;
    }
}

/// Draw the box smaller over the TAB interface, whose panes stay where they
/// are under it.
fn size_the_box(
    pause: Option<Res<State<PauseStates>>>,
    mut q_well: Query<&mut Node, With<CommsFaceWell>>,
    mut q_text: Query<(&CommsTextType, &mut TextFont)>,
) {
    let Some(pause) = pause.filter(|pause| pause.is_changed()) else {
        return;
    };
    let small = *pause.get() == PauseStates::Interface;
    let face = px(if small {
        INTERFACE_FACE_PX
    } else {
        FACE_MAX_PX
    });
    for mut node in &mut q_well {
        node.max_width = face;
        node.max_height = face;
    }
    for (text, mut font) in &mut q_text {
        font.font_size = FontSize::Px(text.size(small));
    }
}

/// Size the words so the whole line fits between the box's floor and the top
/// of the screen, with room for the smallest lock view while one shows, and in
/// half of the screen if it can. The size is for the full line, so it holds
/// while the line types.
fn fit_the_words(
    queue: Res<CommsQueue>,
    pause: Option<Res<State<PauseStates>>>,
    q_panel: Query<(&Node, &ComputedUiRenderTargetInfo), With<CommsPanelMarker>>,
    q_box: Query<&ComputedNode, With<CommsBox>>,
    q_room: Query<&ComputedNode, With<CommsWordsRoom>>,
    q_inset: Query<(&Node, &InheritedVisibility), With<TargetInsetHudMarker>>,
    mut q_words: Query<&mut MessageText, (With<CommsWords>, Without<CommsHint>)>,
    mut q_hint: Query<&mut MessageText, With<CommsHint>>,
) {
    let (Some(live), Ok((panel, target)), Ok(talk_box), Ok(room)) = (
        &queue.live,
        q_panel.single(),
        q_box.single(),
        q_room.single(),
    ) else {
        return;
    };
    let width = room.size().x * room.inverse_scale_factor;
    let box_width = talk_box.size().x * talk_box.inverse_scale_factor;
    let Val::Px(floor) = panel.bottom else {
        return;
    };
    // Before the first layout there is nothing to fit into.
    if width <= 0.0 {
        return;
    }
    let ceiling = q_inset
        .iter()
        .filter(|(_, visible)| visible.get())
        .filter_map(|(inset, _)| match inset.top {
            Val::Px(top) => Some(top + INSET_MIN_HEIGHT_PX + metrics::GAP),
            _ => None,
        })
        .fold(metrics::GAP_XL, f32::max);
    let screen = target.logical_size().y;
    let height = (screen - floor - ceiling).min(screen * BOX_MAX_HEIGHT_SHARE) - BOX_FRAME_PX;
    let most = words_px(pause.is_some_and(|pause| *pause.get() == PauseStates::Interface));
    let px = fitting_words_px(&live.line, most, width, box_width, height);
    for mut words in &mut q_words {
        if words.px != px {
            words.px = px;
        }
    }
    for mut hint in &mut q_hint {
        if hint.px != hint_px(px) {
            hint.px = hint_px(px);
        }
    }
}

/// Write the line on screen into the box: the face, the name, the words typed
/// so far. On diff, so a line that rests costs no text layout.
fn write_the_line(
    queue: Res<CommsQueue>,
    pause: Option<Res<State<PauseStates>>>,
    asset_server: Option<Res<AssetServer>>,
    mut q_panel: Query<(&mut Visibility, &mut UiTransform), With<CommsPanelMarker>>,
    mut q_text: Query<(&CommsTextType, &mut Text)>,
    mut q_words: Query<&mut MessageText, (With<CommsWords>, Without<CommsHint>)>,
    mut q_hint: Query<&mut MessageText, With<CommsHint>>,
    mut q_face: Query<&mut ImageNode, With<CommsFace>>,
) {
    // The command modal types where the box stands, and it holds the talk.
    let covered = pause.is_some_and(|pause| *pause.get() == PauseStates::Commands);
    let shown = if queue.live.is_some() && !covered {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for (mut visibility, _) in &mut q_panel {
        visibility.set_if_neq(shown);
    }
    let Some(live) = &queue.live else {
        return;
    };

    let coming = (queue.open_secs / SLIDE_SECS).min(1.0);
    let going = ((live.age_secs - hold_secs(&live.line)) / SLIDE_SECS).clamp(0.0, 1.0);
    let slide = SLIDE_PX * ((1.0 - coming).powi(2) + going.powi(2));
    for (_, mut transform) in &mut q_panel {
        transform.set_if_neq(UiTransform::from_translation(Val2::px(0.0, slide)));
    }

    let line = &live.line;
    for (part, mut text) in &mut q_text {
        let wanted = match part {
            CommsTextType::Letter if line.icon.is_some() => String::new(),
            CommsTextType::Letter => line
                .speaker
                .chars()
                .take(1)
                .collect::<String>()
                .to_uppercase(),
            CommsTextType::Name => line.speaker.to_uppercase(),
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
    let typed = Some(live.typed());
    for mut words in &mut q_words {
        if words.text != line.text || words.typed != typed {
            words.text.clone_from(&line.text);
            words.typed = typed;
        }
    }
    let wanted = line.hint.as_deref().unwrap_or_default();
    for mut hint in &mut q_hint {
        if hint.text != wanted {
            hint.text = wanted.to_string();
        }
    }
    let face = line
        .icon
        .as_ref()
        .zip(asset_server.as_deref())
        .map(|(icon, server)| icon.resolve(server))
        .unwrap_or_default();
    let tint = if line.icon.is_some() {
        Color::WHITE
    } else {
        Color::NONE
    };
    for mut image in &mut q_face {
        if image.image != face || image.color != tint {
            image.image = face.clone();
            image.color = tint;
        }
    }
}

/// Size the reading bar, and show the parts this moment has a use for.
fn show_the_parts(
    queue: Res<CommsQueue>,
    setting: Res<MessageNextType>,
    prompt: Option<Res<CinematicPrompt>>,
    bindings: Option<Res<InputBindings>>,
    freeze: Option<Res<ClockFreeze>>,
    q_outcome: Query<(), With<OutcomeScreen>>,
    mut q_part: Query<(&CommsPartType, &mut Node)>,
) {
    let Some(live) = &queue.live else {
        return;
    };
    let by_itself = *setting == MessageNextType::Auto || a_scene_plays(prompt.as_deref());
    let bound = bindings
        .as_ref()
        .is_some_and(|bindings| bindings.get(MESSAGE_NEXT_ACTION).is_some());
    // Keep the hint behind the pause menu and in the F10 screenshot.
    // The input gate still blocks the key while either holds the clock.
    let taken = !q_outcome.is_empty()
        || freeze.is_some_and(|freeze| {
            freeze
                .owners()
                .any(|owner| !matches!(owner, FreezeOwner::PauseMenu | FreezeOwner::Report))
        });
    let left = 1.0 - (live.age_secs / hold_secs(&live.line)).clamp(0.0, 1.0);
    for (part, mut node) in &mut q_part {
        if *part == CommsPartType::ReadBar {
            let width = percent(left * 100.0);
            if node.width != width {
                node.width = width;
            }
            continue;
        }
        let shown = match part {
            CommsPartType::Letter => live.line.icon.is_none(),
            CommsPartType::ReadTrack => by_itself,
            CommsPartType::Next => bound && !taken,
            CommsPartType::HintStrip => live.line.hint.is_some(),
            CommsPartType::ReadBar => unreachable!("handled above"),
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

/// The key the player has bound, on the device they pressed last.
fn draw_the_next_key(
    bindings: Option<Res<InputBindings>>,
    device: Option<Res<InputDeviceType>>,
    q_next: Query<(Entity, &CommsPartType)>,
    q_children: Query<&Children>,
    mut q_label: Query<&mut Text, With<KeyChipLabel>>,
) {
    let (Some(bindings), Some(device)) = (bindings, device) else {
        return;
    };
    let Some(key) = bindings
        .get(MESSAGE_NEXT_ACTION)
        .map(|action| action.hint_display(*device))
    else {
        return;
    };
    for (next, part) in &q_next {
        if *part != CommsPartType::Next {
            continue;
        }
        for node in q_children.iter_descendants(next) {
            if let Ok(mut text) = q_label.get_mut(node) {
                if text.0 != key {
                    text.0.clone_from(&key);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_gameplay::prelude::Clocks;
    use nova_input::prelude::{ActionBinding, InputSource};

    use super::*;

    /// A line on screen, the key bound to it, and the clocks running.
    fn talking_world() -> World {
        let mut world = World::new();
        world.init_resource::<ClockFreeze>();
        world.init_resource::<Time<Virtual>>();
        world.init_resource::<MessageNextType>();
        world.init_resource::<ButtonInput<KeyCode>>();
        world.init_resource::<ButtonInput<MouseButton>>();
        world.insert_resource(InputBindings::from_actions([ActionBinding::new(
            MESSAGE_NEXT_ACTION,
            "SCENARIO",
            "Next Message",
        )
        .keyboard([InputSource::Keyboard(KeyCode::Enter)])]));
        world.insert_resource(CommsQueue {
            live: Some(LiveLine {
                story_index: 0,
                line: StoryLine {
                    objective: None,
                    speaker: "Adler".into(),
                    text: "Look around.".into(),
                    hint: None,
                    dwell: None,
                    icon: None,
                    said_at: None,
                },
                age_secs: 0.0,
            }),
            ..default()
        });
        world.spawn((CommsPartType::Next, Node::default()));
        world
    }

    fn next_shows(world: &mut World) -> bool {
        world.run_system_once(show_the_parts).unwrap();
        world
            .query::<(&CommsPartType, &Node)>()
            .iter(world)
            .any(|(part, node)| *part == CommsPartType::Next && node.display == Display::Flex)
    }

    fn hold(world: &mut World, owner: FreezeOwner) {
        world
            .run_system_once(move |mut clocks: Clocks| clocks.hold(owner))
            .unwrap();
    }

    #[test]
    fn a_long_line_shrinks_to_fit_a_small_window_and_a_large_one_keeps_its_size() {
        let line = "Reading journal logs... We departed from the Alpha mining colony 31 \
                    years ago with five ships. We are nine years from...";
        let said = |text: &str, hint: Option<&str>| StoryLine {
            speaker: "WICK".into(),
            text: text.into(),
            objective: None,
            hint: hint.map(Into::into),
            dwell: None,
            icon: None,
            said_at: None,
        };
        let most = words_px(false);
        let small = |line: &StoryLine| fitting_words_px(line, most, 250.0, 358.0, 200.0);
        let px = small(&said(line, None));
        assert!((WORDS_MIN_PX..most).contains(&px), "{px}");
        assert!(message_height(line, px, 250.0) <= 200.0);
        assert_eq!(small(&said("Go.", None)), most);

        let hint = "Turn with the mouse. Hold {key:main_drive} to thrust.";
        let with_hint = small(&said(line, Some(hint)));
        assert!(with_hint < px, "the strip takes room from the words");

        let large = said(line, Some(hint));
        assert_eq!(fitting_words_px(&large, most, 880.0, 1076.0, 450.0), most);
    }

    #[test]
    fn a_hint_shows_with_its_line_and_adds_its_reading_time() {
        let mut world = talking_world();
        world.spawn((CommsPartType::HintStrip, Node::default()));
        let strip = |world: &mut World| {
            world.run_system_once(show_the_parts).unwrap();
            world
                .query::<(&CommsPartType, &Node)>()
                .iter(world)
                .find(|(part, _)| **part == CommsPartType::HintStrip)
                .map(|(_, node)| node.display)
        };
        assert_eq!(strip(&mut world), Some(Display::None));

        let mut queue = world.resource_mut::<CommsQueue>();
        let line = &mut queue.live.as_mut().unwrap().line;
        line.text = "You have control. Fly to the wreckage.".into();
        let alone = hold_secs(line);
        line.hint = Some("Turn with the mouse. Hold {key:main_drive} to thrust.".into());
        assert!(hold_secs(line) > alone);
        assert_eq!(strip(&mut world), Some(Display::Flex));
    }

    #[test]
    fn the_talk_that_ends_leaves_the_line_on_screen_and_what_is_said_after() {
        let mut queue = talking_world().remove_resource::<CommsQueue>().unwrap();
        queue.pending.extend(1..4);
        queue.seen = 4;
        queue.drop_waiting(3);
        assert_eq!(queue.pending, [3]);
        assert!(queue.line_is_up());

        queue.drop_waiting(6);
        assert!(queue.pending.is_empty());
        assert_eq!(queue.seen, 6);
    }

    #[test]
    fn the_pause_menu_keeps_the_next_key_on_show_but_dead() {
        let mut world = talking_world();
        assert!(next_shows(&mut world));
        assert!(world.run_system_once(a_key_can_come).unwrap());

        hold(&mut world, FreezeOwner::PauseMenu);
        assert!(next_shows(&mut world));
        assert!(!world.run_system_once(a_key_can_come).unwrap());
    }

    #[test]
    fn the_report_keeps_next_in_the_picture_without_taking_game_input() {
        let mut world = talking_world();
        assert!(next_shows(&mut world));

        hold(&mut world, FreezeOwner::Report);
        assert!(next_shows(&mut world));
        assert!(!world.run_system_once(a_key_can_come).unwrap());

        world
            .run_system_once(|mut clocks: Clocks| clocks.release(FreezeOwner::Report))
            .unwrap();
        assert!(next_shows(&mut world));
        assert!(world.run_system_once(a_key_can_come).unwrap());
    }

    #[test]
    fn a_surface_with_its_own_use_for_the_key_hides_next() {
        let mut world = talking_world();
        hold(&mut world, FreezeOwner::PauseMenu);
        let outcome = world.spawn(OutcomeScreen).id();
        assert!(!next_shows(&mut world));

        world.despawn(outcome);
        assert!(next_shows(&mut world));
        hold(&mut world, FreezeOwner::Interface);
        assert!(!next_shows(&mut world));
    }
}
