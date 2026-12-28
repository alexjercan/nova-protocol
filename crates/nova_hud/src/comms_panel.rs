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
//! on by themselves in either setting. The key that passes the last line of
//! such a scene also asks for its next beat ([`MessagePassed`]).
//!
//! Waiting lines queue up to [`COMMS_PENDING_CAP`]; past that the oldest
//! waiting line goes. The story log, and the Comms pane that draws it, keep
//! every line.
//!
//! Scenario teardown clears the event world, the sync writes an empty feed,
//! and the box resets at once, so a line cannot leak into the next scenario or
//! the menu.

use std::collections::VecDeque;

use bevy::prelude::*;
use nova_gameplay::{
    asset_ref::AssetRef,
    prelude::{ClockFreeze, GameObjectives},
    PauseStates,
};
use nova_input::prelude::{InputBindings, InputDeviceType, InputSources};
use nova_sound::prelude::{PlaySound, SoundBank, SoundCategoryType, UiSfx};
use nova_ui::{
    prelude::{in_input_mode, panel, InputMode, ThemedSurface, UiSurfaceType, HUD_FRONT_Z},
    theme::{UiColorType, BORDER_W},
    widget::{key_chip, metrics, KeyChipLabel, ThemedFill, ThemedRadius, ThemedText, UiText},
};
use serde::{Deserialize, Serialize};

use super::{
    cinematic_prompt::{CinematicPrompt, CinematicPromptMarker, CINEMATIC_SKIP_HOLD_SECS},
    keybind_dock::{column_floor_px, LaidOutDock},
    message_text::{message_letters, MessageText},
    HudInterfaceExempt, HudSelfDrivenVisibility, HudTier,
};
use crate::prelude::HudKeepOutPanel;

/// The story feed, the dialogue box's checkpoint, its setting and its timing.
pub mod prelude {
    pub use super::{
        capture_comms_display, comms_reading_secs, reset_comms_display, restore_comms_display,
        CommsBox, CommsQueue, MessageNextType, MessagePassed, SavedCommsCard, SavedCommsDisplay,
        StoryFeed, StoryLine, COMMS_DWELL_MAX_SECS, COMMS_DWELL_MIN_SECS, MESSAGE_NEXT_ACTION,
    };
}

/// One line somebody says, as delivered to the HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct StoryLine {
    /// Who says it.
    pub speaker: String,
    /// The words.
    pub text: String,
    /// Authored on-screen hold (seconds); `None` holds the line for its
    /// reading time. Clamped to the documented range at use.
    pub dwell: Option<f32>,
    /// The speaker's face. `None` draws the first letter of the name.
    pub icon: Option<AssetRef<Image>>,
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

/// The player pressed on past the last line there was. A scene that is timing
/// its lines goes to its next beat on it.
#[derive(Message, Clone, Copy, Debug)]
pub struct MessagePassed;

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

fn hold_secs(line: &StoryLine) -> f32 {
    line.dwell.map_or_else(
        || comms_reading_secs(&line.text),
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

/// The well the face stands in.
#[derive(Component)]
struct CommsFaceWell;

/// The speaker's picture.
#[derive(Component)]
struct CommsFace;

/// The words, typed out.
#[derive(Component)]
struct CommsWords;

/// The size of the words in logical px, in flight and over the TAB interface.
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
    /// How many lines wait.
    Waiting,
}

impl CommsTextType {
    /// The text's size in logical px, in flight and over the TAB interface.
    fn size(self, over_the_interface: bool) -> f32 {
        match (self, over_the_interface) {
            (Self::Letter, false) => FACE_MAX_PX / 2.0,
            (Self::Letter, true) => INTERFACE_FACE_PX / 2.0,
            (Self::Name, false) => 22.0,
            (Self::Name, true) => 18.0,
            (Self::Waiting, _) => FOOT_FONT_PX,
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
    /// Returns whether it passed the last line there is.
    fn next(&mut self) -> bool {
        let Some(live) = &mut self.live else {
            return false;
        };
        let typed_at = typing_secs(&live.line);
        if live.age_secs < typed_at {
            live.age_secs = typed_at;
            return false;
        }
        live.age_secs = live
            .age_secs
            .max(hold_secs(&live.line) + f32::EPSILON * 64.0);
        self.pending.is_empty()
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
                ),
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
                        padding: UiRect::all(px(metrics::GAP_L)),
                        column_gap: px(metrics::GAP_XL),
                        align_items: AlignItems::Stretch,
                        ..default()
                    },
                    panel(),
                    ThemedRadius::panel(),
                ))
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
                            .spawn(Node {
                                flex_grow: 1.0,
                                ..default()
                            })
                            .with_children(|words| {
                                words.spawn((
                                    CommsWords,
                                    MessageText::new("", words_px(false), UiColorType::TextHover),
                                ));
                            });
                        spawn_foot(column);
                    });
                });
        });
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

/// Under the words: the reading time that is left, how many lines wait, and
/// the key.
fn spawn_foot(column: &mut ChildSpawnerCommands) {
    column
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_L),
            // The row keeps its height with the key gone, so the words above
            // it stay where they are.
            min_height: px(20.0),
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
                CommsTextType::Waiting,
                ink(
                    CommsTextType::Waiting.size(false),
                    UiColorType::TextSecondary,
                ),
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
    (&'static ComputedNode, &'static InheritedVisibility),
    With<CinematicPromptMarker>,
>;

/// Stand the box on the bottom-centre column floor ([`column_floor_px`]): over
/// the keybind dock, and over the skip prompt while a scene shows it. The box
/// grows upward from its bottom edge, so that edge is the one thing to place.
fn stand_on_the_column_floor(
    q_dock: LaidOutDock,
    q_prompt: LaidOutPrompt,
    mut q_panel: Query<&mut Node, With<CommsPanelMarker>>,
) {
    let prompt = q_prompt
        .iter()
        .filter(|(_, visible)| visible.get())
        .map(|(node, _)| node.size().y * node.inverse_scale_factor + metrics::GAP)
        .fold(0.0_f32, f32::max);
    let bottom = px(column_floor_px(&q_dock).unwrap_or(COMMS_BOTTOM_PX) + prompt);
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
    if asked && queue.next() {
        passed.write(MessagePassed);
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
    mut q_words: Query<&mut MessageText, With<CommsWords>>,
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
    for mut words in &mut q_words {
        words.px = words_px(small);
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
    mut q_words: Query<&mut MessageText, With<CommsWords>>,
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
            CommsTextType::Waiting => match queue.pending.len() {
                0 => String::new(),
                more => format!("{more} MORE"),
            },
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
    mut q_part: Query<(&CommsPartType, &mut Node)>,
) {
    let Some(live) = &queue.live else {
        return;
    };
    let by_itself = *setting == MessageNextType::Auto || a_scene_plays(prompt.as_deref());
    let bound = bindings
        .as_ref()
        .is_some_and(|bindings| bindings.get(MESSAGE_NEXT_ACTION).is_some());
    // What holds the clock owns the keys, and a loss shows its own Enter.
    let held = freeze.is_some_and(|freeze| freeze.is_held());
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
            CommsPartType::Next => bound && !held,
            CommsPartType::ReadBar => unreachable!("sized above"),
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
    use core::time::Duration;

    use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};

    use super::*;

    /// Seconds one update of [`comms_app`] takes.
    const TICK: f32 = 0.25;

    /// The box and its queue on a hand-driven clock, with no input backend.
    fn comms_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK,
        )));
        app.add_plugins(CommsPanelPlugin);
        app.update();
        app
    }

    fn line(text: &str, dwell: Option<f32>) -> StoryLine {
        StoryLine {
            speaker: "Kestrel".to_string(),
            text: text.to_string(),
            dwell,
            icon: None,
        }
    }

    fn say(app: &mut App, text: &str, dwell: Option<f32>) {
        let mut feed = app.world_mut().resource_mut::<StoryFeed>();
        feed.0.push(line(text, dwell));
    }

    fn run_secs(app: &mut App, secs: f32) {
        for _ in 0..(secs / TICK).round() as usize {
            app.update();
        }
    }

    /// The text of one part of the box.
    fn read(app: &mut App, part: CommsTextType) -> String {
        let world = app.world_mut();
        world
            .query::<(&CommsTextType, &Text)>()
            .iter(world)
            .find(|(found, _)| **found == part)
            .map(|(_, text)| text.0.clone())
            .expect("the box has every part")
    }

    /// The words in the box, and how many letters of them are out.
    fn words(app: &mut App) -> (String, usize) {
        let world = app.world_mut();
        let words = world
            .query_filtered::<&MessageText, With<CommsWords>>()
            .single(world)
            .expect("one block of words");
        (words.text.clone(), words.typed.unwrap_or(usize::MAX))
    }

    fn up(app: &App) -> Option<usize> {
        let queue = app.world().resource::<CommsQueue>();
        queue.live.as_ref().map(|live| live.story_index)
    }

    fn waiting(app: &App) -> usize {
        app.world().resource::<CommsQueue>().pending.len()
    }

    /// Press the key. Returns whether that passed the last line.
    fn press(app: &mut App) -> bool {
        app.world_mut().resource_mut::<CommsQueue>().next()
    }

    #[test]
    fn a_line_shows_over_the_tab_interface_and_not_over_the_command_line() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin));
        app.init_state::<PauseStates>();
        app.add_plugins(CommsPanelPlugin);
        app.update();
        say(&mut app, "Dock with the wreck.", Some(COMMS_DWELL_MAX_SECS));
        for (state, shown) in [
            (PauseStates::Unpaused, Visibility::Inherited),
            (PauseStates::Interface, Visibility::Inherited),
            (PauseStates::Commands, Visibility::Hidden),
            (PauseStates::Interface, Visibility::Inherited),
        ] {
            app.world_mut()
                .resource_mut::<NextState<PauseStates>>()
                .set(state);
            app.update();
            let world = app.world_mut();
            let found = *world
                .query_filtered::<&Visibility, With<CommsPanelMarker>>()
                .single(world)
                .expect("one box");
            assert_eq!(found, shown, "{state:?}");
        }
    }

    #[test]
    fn a_line_stays_for_the_time_its_words_take_to_read() {
        assert_eq!(comms_reading_secs("Go."), READ_MIN_SECS);
        let short = comms_reading_secs("Hold at the marker until the lane is clear of traffic.");
        let long = comms_reading_secs(&"word ".repeat(30));
        assert!(READ_MIN_SECS < short && short < long);
        assert_eq!(
            comms_reading_secs(&"word ".repeat(500)),
            COMMS_DWELL_MAX_SECS
        );

        assert_eq!(hold_secs(&line("Go.", Some(0.1))), COMMS_DWELL_MIN_SECS);
        assert_eq!(hold_secs(&line("Go.", Some(12.0))), 12.0);
        assert_eq!(hold_secs(&line("Go.", Some(99.0))), COMMS_DWELL_MAX_SECS);
    }

    #[test]
    fn lines_come_one_at_a_time_and_the_box_leaves_after_the_last() {
        let mut app = comms_app();
        say(&mut app, "First.", Some(4.0));
        say(&mut app, "Second.", Some(4.0));
        app.update();
        assert_eq!((up(&app), waiting(&app)), (Some(0), 1));
        assert_eq!(read(&mut app, CommsTextType::Name), "KESTREL");
        assert_eq!(read(&mut app, CommsTextType::Waiting), "1 MORE");

        run_secs(&mut app, 3.5);
        assert_eq!(up(&app), Some(0), "the first line has its whole hold");
        run_secs(&mut app, 1.0);
        assert_eq!((up(&app), waiting(&app)), (Some(1), 0));
        assert_eq!(read(&mut app, CommsTextType::Waiting), "");
        run_secs(&mut app, 5.0);
        assert_eq!(up(&app), None);
    }

    #[test]
    fn the_words_type_out_and_the_whole_line_is_laid_out_from_the_start() {
        let mut app = comms_app();
        let text = "Hold at the marker, pilot. \u{c9}t\u{e9} \u{2014} the lane is not clear yet.";
        say(&mut app, text, None);
        app.update();
        run_secs(&mut app, 0.5);
        let letters = message_letters(text);
        let (whole, typed) = words(&mut app);
        assert_eq!(whole, text);
        assert!((1..letters).contains(&typed), "{typed}");
        run_secs(&mut app, 2.5);
        assert_eq!(words(&mut app), (text.to_string(), letters));
    }

    #[test]
    fn the_key_puts_the_whole_line_up_and_then_goes_on() {
        let mut app = comms_app();
        let text = "Hold at the marker until the lane is clear of all traffic.";
        say(&mut app, text, None);
        say(&mut app, "Go.", None);
        app.update();
        press(&mut app);
        app.update();
        assert_eq!(up(&app), Some(0));
        assert_eq!(words(&mut app), (text.to_string(), message_letters(text)));
        assert!(!press(&mut app), "one more line waits");
        app.update();
        assert_eq!(up(&app), Some(1));
        assert!(!press(&mut app), "this one is still typing");
        assert!(press(&mut app));
        run_secs(&mut app, 0.75);
        assert_eq!(up(&app), None, "the key also closes the last line");
    }

    #[test]
    fn on_key_a_line_waits_for_the_player_and_a_scene_still_goes_on() {
        let mut app = comms_app();
        app.insert_resource(MessageNextType::Key);
        say(&mut app, "First.", Some(3.0));
        say(&mut app, "Second.", Some(3.0));
        say(&mut app, "Third.", Some(3.0));
        run_secs(&mut app, 40.0);
        assert_eq!(up(&app), Some(0), "nobody pressed the key");
        press(&mut app);
        app.update();
        assert_eq!(up(&app), Some(1));

        // A skippable scene says its lines on its own clock.
        app.insert_resource(CinematicPrompt {
            skip_action: Some("cinematic_skip".to_string()),
        });
        run_secs(&mut app, 4.0);
        assert_eq!(up(&app), Some(2));
    }

    #[test]
    fn a_done_task_drops_its_waiting_lines_and_not_what_it_says_itself() {
        let mut app = comms_app();
        let set = |app: &mut App, ids: &[&str]| {
            app.insert_resource(GameObjectives {
                objectives: ids
                    .iter()
                    .map(|id| nova_gameplay::prelude::Objective::new(id, "do it"))
                    .collect(),
                ..default()
            });
        };
        set(&mut app, &["burn"]);
        for text in ["Burn now.", "Hold it longer.", "Mind the rock."] {
            say(&mut app, text, None);
        }
        app.update();
        assert_eq!((up(&app), waiting(&app)), (Some(0), 2));

        set(&mut app, &["burn", "stop"]);
        app.update();
        assert_eq!(waiting(&app), 2, "a new task ends nothing");

        set(&mut app, &["stop"]);
        say(&mut app, "Good. Now stop.", None);
        app.update();
        assert_eq!((up(&app), waiting(&app)), (Some(0), 1));
        run_secs(&mut app, READ_MIN_SECS + 1.0);
        assert_eq!(up(&app), Some(3), "the line on screen was read to its end");
    }

    #[test]
    fn a_backlog_past_its_cap_drops_the_oldest_waiting_line() {
        let mut app = comms_app();
        for n in 0..COMMS_PENDING_CAP + 5 {
            say(&mut app, &format!("Line {n}."), Some(3.0));
        }
        app.update();
        let queue = app.world().resource::<CommsQueue>();
        assert_eq!(queue.live.as_ref().map(|live| live.story_index), Some(5));
        assert_eq!(queue.pending.back(), Some(&(COMMS_PENDING_CAP + 4)));
        assert_eq!(queue.seen, COMMS_PENDING_CAP + 5);
    }

    #[test]
    fn an_emptied_feed_takes_the_box_away_at_once() {
        let mut app = comms_app();
        say(&mut app, "First.", None);
        say(&mut app, "Second.", None);
        app.update();
        app.world_mut().resource_mut::<StoryFeed>().0.clear();
        app.update();
        assert_eq!((up(&app), waiting(&app)), (None, 0));
        let world = app.world_mut();
        let shown = world
            .query_filtered::<&Visibility, With<CommsPanelMarker>>()
            .single(world)
            .expect("one box");
        assert_eq!(*shown, Visibility::Hidden);
    }

    #[test]
    fn a_saved_talk_goes_on_where_it_was() {
        let mut app = comms_app();
        for text in ["First.", "Second.", "Third."] {
            say(&mut app, text, Some(6.0));
        }
        run_secs(&mut app, 2.0);
        let saved = capture_comms_display(app.world());
        assert_eq!(saved.validate(3), Ok(()));
        let feed = app.world().resource::<StoryFeed>().clone();

        let mut again = comms_app();
        restore_comms_display(again.world_mut(), feed, &saved);
        assert_eq!(capture_comms_display(again.world()), saved);
        again.update();
        assert_eq!((up(&again), waiting(&again)), (Some(0), 2));
    }

    #[test]
    fn a_save_with_a_stack_of_three_cards_shows_them_one_by_one() {
        let saved = SavedCommsDisplay {
            seen: 5,
            pending: vec![4],
            visible: (1..4)
                .map(|story_index| SavedCommsCard {
                    story_index,
                    age_secs: 1.0,
                })
                .collect(),
        };
        assert_eq!(saved.validate(5), Ok(()));
        let mut app = comms_app();
        let feed = StoryFeed((0..5).map(|n| line(&format!("Line {n}."), None)).collect());
        restore_comms_display(app.world_mut(), feed, &saved);
        let queue = app.world().resource::<CommsQueue>();
        assert_eq!(queue.live.as_ref().map(|live| live.story_index), Some(1));
        assert_eq!(queue.pending, [2, 3, 4]);
    }

    #[test]
    fn a_checkpoint_no_box_could_have_written_is_refused() {
        let card = |story_index, age_secs| SavedCommsCard {
            story_index,
            age_secs,
        };
        let saved = |seen, pending: &[usize], visible: &[SavedCommsCard]| SavedCommsDisplay {
            seen,
            pending: pending.to_vec(),
            visible: visible.to_vec(),
        };
        for (what, bad) in [
            ("a cursor past the story", saved(4, &[], &[])),
            ("an index not consumed yet", saved(1, &[], &[card(1, 0.0)])),
            ("lines out of order", saved(3, &[0], &[card(1, 0.0)])),
            ("lines behind an empty box", saved(3, &[2], &[])),
            ("an age no line reaches", saved(3, &[], &[card(0, 99.0)])),
            (
                "an age that is no number",
                saved(3, &[], &[card(0, f32::NAN)]),
            ),
        ] {
            assert!(bad.validate(3).is_err(), "{what}");
        }
    }

    /// The rig's window height, in physical px.
    const RIG_HEIGHT: f32 = 720.0;

    /// The real dock with every verb on the row, and the box over it, at UI
    /// scale `scale` on a `width` px wide window. Returns the dock's chips.
    fn box_over_dock_app(scale: f32, width: u32) -> (App, Vec<Entity>) {
        use crate::{
            chip_layout_rig::set_rig_width,
            keybind_dock::{keycap_sizing_tests::dock_app, prelude::KeybindDockMarker},
        };

        let (mut app, chips) = dock_app();
        set_rig_width(&mut app, width);
        app.insert_resource(UiScale(scale));
        app.init_resource::<StoryFeed>();
        app.init_resource::<CommsQueue>();
        app.init_resource::<MessageNextType>();
        app.world_mut()
            .run_system_once(spawn_comms_panel)
            .expect("the box spawns");
        // The rig runs no visibility propagation. The box stands only on a
        // dock that is on screen, and a chip avoids only a box that is.
        let mut shown = app.world_mut().query_filtered::<Entity, Or<(
            With<KeybindDockMarker>,
            With<CommsPanelMarker>,
            With<CommsBox>,
        )>>();
        for root in shown.iter(app.world()).collect::<Vec<_>>() {
            app.world_mut()
                .entity_mut(root)
                .insert(InheritedVisibility::VISIBLE);
        }
        app.add_systems(
            Update,
            (
                (enqueue_new_lines, drive_the_talk, write_the_line).chain(),
                stand_on_the_column_floor,
            ),
        );
        (app, chips)
    }

    fn box_rect(app: &mut App) -> Rect {
        let panel = app
            .world_mut()
            .query_filtered::<Entity, With<CommsBox>>()
            .single(app.world())
            .expect("one box");
        crate::chip_layout_rig::measure(app, panel).rect
    }

    #[test]
    fn a_line_of_any_length_stands_above_the_key_row_inside_the_window() {
        use crate::chip_layout_rig::{measure, settle};

        let long = "First delivery logged. A 50 cr bonus is on your account. The board has more \
                    work. Open the Jobs pane at this station to take the next one, and bring the \
                    crates back before the shift ends.";
        for (scale, width) in [(1.0, 1280_u32), (1.0, 1024), (1.5, 1920)] {
            for text in ["Docked.", long] {
                let (mut app, chips) = box_over_dock_app(scale, width);
                say(&mut app, text, None);
                settle(&mut app);
                settle(&mut app);
                let place = box_rect(&mut app);
                let row_top = chips
                    .iter()
                    .filter(|&&chip| {
                        app.world().get::<Node>(chip).unwrap().display != Display::None
                    })
                    .map(|&chip| measure(&app, chip).rect.min.y)
                    .fold(f32::MAX, f32::min);
                assert!(row_top < RIG_HEIGHT, "delivery guard: the row draws chips");
                assert!(
                    place.max.y <= row_top,
                    "the box prints through the key row at {scale}: {place:?} vs {row_top}"
                );
                assert!(
                    place.min.x >= 0.0 && place.min.y >= 0.0 && place.max.x <= width as f32,
                    "the box leaves the window at {scale}, {width} px: {place:?}"
                );
            }
        }
    }

    /// An objective chip pinned to the bottom of the screen, where the box
    /// stands, keeps clear of it.
    #[test]
    fn an_edge_pinned_chip_never_overlaps_the_box() {
        use std::f32::consts::FRAC_PI_2;

        use nova_gameplay::prelude::ObjectiveMarkerTarget;

        use crate::{
            anchored_chip::prelude::AnchoredChipNodeMarker,
            chip_layout_rig::{measure, only_descendant_with, settle},
            objective_markers::prelude::{ObjectiveMarkerChipHudMarker, ObjectiveMarkersHudPlugin},
            screen_indicator::prelude::{ScreenIndicatorCamera, ScreenIndicatorPlugin},
        };

        let width = 1280_u32;
        let (mut app, _) = box_over_dock_app(1.0, width);
        app.add_plugins((ScreenIndicatorPlugin, ObjectiveMarkersHudPlugin));
        // The rig's camera stands at the origin looking down -Z, so a target
        // at +Z is behind it and its chip pins to the edge it points at.
        let mut q_camera = app.world_mut().query::<(Entity, &mut Camera)>();
        let (camera, mut lens) = q_camera
            .single_mut(app.world_mut())
            .expect("the rig has one camera");
        lens.computed.clip_from_view = bevy::math::proj::perspective_infinite_reverse(
            FRAC_PI_2,
            width as f32 / RIG_HEIGHT,
            0.1,
        );
        app.world_mut()
            .entity_mut(camera)
            .insert(ScreenIndicatorCamera);
        app.world_mut().spawn((
            ObjectiveMarkerTarget::new("JOB-1 Escort"),
            Transform::from_xyz(0.0, -10.0, 10.0),
        ));
        say(&mut app, "Hold at the marker.", None);
        for _ in 0..3 {
            settle(&mut app);
        }
        let place = box_rect(&mut app);
        let layer = app
            .world_mut()
            .query_filtered::<Entity, With<ObjectiveMarkerChipHudMarker>>()
            .single(app.world())
            .expect("the marker grew a chip layer");
        let chip = only_descendant_with::<AnchoredChipNodeMarker>(&mut app, layer);
        let chip = measure(&app, chip).rect;
        assert!(
            chip.width() > 0.0 && chip.min.x < place.max.x && chip.max.x > place.min.x,
            "delivery guard: the chip is over the box's columns: {chip:?} vs {place:?}"
        );
        assert!(
            place.intersect(chip).is_empty(),
            "the chip prints over the box: {chip:?} vs {place:?}"
        );
    }
}
