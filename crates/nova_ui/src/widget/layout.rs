//! The layout kit: one metrics scale and the builders every tool surface
//! composes its blocks from.
//!
//! The theme owns paint only. Every size, padding, gap and border width a
//! control takes comes from [`metrics`], so two themes lay a screen out to the
//! same rects and a theme switch never moves a control.
//!
//! The kit also owns three behaviours that used to be copied per pane:
//!
//! - [`VerbGate`]: how a verb answers its place and state. A verb that cannot
//!   work here is hidden, a verb short of a resource is disabled, and a verb
//!   blocked by a hidden cause shows one [`tag`] word. No verb shows a
//!   refusal sentence; a disabled verb may name its cause in a hover.
//! - [`Short`]: a value that blocks its verb paints in the danger tone.
//! - [`amount_row`]: a field, its "/ max", a block meter, Max and an optional
//!   confirm verb on one line, kept in step by [`sync_amount_rows`] and
//!   reported once per move as [`AmountChanged`], and once per detent the
//!   move crosses as [`AmountDetentCrossed`], which the interface voice
//!   ticks on.

use bevy::{
    ecs::relationship::RelatedSpawner,
    picking::hover::Hovered,
    platform::collections::HashSet,
    prelude::*,
    ui::InteractionDisabled,
    ui_widgets::{
        Activate, Slider, SliderPrecision, SliderRange, SliderStep, SliderValue, TrackClick,
    },
};

use super::{
    button, slider_track, text_field, text_field::group_thousands, ButtonSpec, TextFieldFocused,
    TextFieldSpec, TextFieldValue, ThemedFill, ThemedImageTint, ThemedMeterTrack, ThemedRadius,
    ThemedRoleBorder, ThemedRoleFill, ThemedSurface, ThemedText, UiPaintType, UiSurfaceType,
    UiText,
};
use crate::theme::{css_alpha, ActiveUiTheme, UiColorType, UiMetric, BORDER_W};

/// The one size scale of the tool surfaces, in logical px at UI scale 1.
///
/// A theme cannot move any of these: a value here is layout, and layout is
/// the screen's.
///
/// The spacing scale. Every gap and padding on a screen is one of these:
///
/// | Token | px | Use |
/// |---|---|---|
/// | [`GAP_S`](metrics::GAP_S) | 4 | inside a control, tab to tab, chip to chip, list row to list row |
/// | [`GAP`](metrics::GAP) | 8 | button to button in a stack and in a row, heading to content |
/// | [`GAP_L`](metrics::GAP_L) | 12 | group to group, panel to panel, card and side-panel padding, actions row to content |
/// | [`GAP_XL`](metrics::GAP_XL) | 16 | list pane to details pane, interface root padding |
/// | [`PANEL_PAD_MENU`](metrics::PANEL_PAD_MENU) | 20 | menu window and dialog padding |
///
/// The gap between two siblings belongs to their container: a control carries
/// no margin. [`button_stack`], [`action_row`] and [`group_stack`] are the
/// containers with the gap built in.
///
/// Corners are NOT on this scale: a corner radius is the theme's (phosphor 0,
/// hardware 2), so no screen writes one. A hand-built box takes the themed
/// corner from a component:
///
/// | Box | Component |
/// |---|---|
/// | any control-sized box: a frame, a chip, a well, a tag | [`ThemedRadius::control()`] |
/// | a card, a window, a modal | [`ThemedRadius::panel()`] |
///
/// A system that already holds [`ActiveUiTheme`](crate::theme::ActiveUiTheme)
/// and writes the node's corner itself reads the same value with
/// `theme.metric(UiMetric::Radius)`. A shape that is round by nature (a dot, a
/// pip, a ring) is not a box and keeps its own radius.
pub mod metrics {
    /// Every button, field, chip, tab, slider slot and verb row.
    pub const CONTROL_H: f32 = 24.0;
    /// A main-menu button: the menu screens only ([`super::ButtonSpec::menu`]).
    pub const MENU_H: f32 = 40.0;
    /// A key-value row, a block header row.
    pub const ROW_H: f32 = 20.0;
    /// A selectable list row. A verb in it stays [`CONTROL_H`] and centred.
    pub const LIST_ROW_H: f32 = 28.0;
    /// A one-word [`super::tag`].
    pub const TAG_H: f32 = 16.0;
    /// A progress or condition [`super::bar`].
    pub const BAR_H: f32 = 6.0;
    /// The slider track inside its [`CONTROL_H`] slot: the block meter.
    pub const SLIDER_TRACK_H: f32 = 12.0;
    /// Inside a control (icon and label), tab to tab, chip to chip, tag to
    /// tag, list row to list row.
    pub const GAP_S: f32 = 4.0;
    /// Button to button in a stack and in a row, row to row in a block, a
    /// heading to its content.
    pub const GAP: f32 = 8.0;
    /// Group to group, panel to panel, block to block, the padding of a card
    /// and of a side panel, an actions row to the content over it.
    pub const GAP_L: f32 = 12.0;
    /// A list pane to its details pane, and the interface root's padding.
    pub const GAP_XL: f32 = 16.0;
    /// The padding of a menu window and of a dialog.
    pub const PANEL_PAD_MENU: f32 = 20.0;
    /// A control's side padding. Its vertical padding is zero: the height is
    /// fixed.
    pub const PAD_X: f32 = 8.0;
    /// The side padding of a [`CONTROL_H`] verb.
    pub const VERB_PAD_X: f32 = 10.0;
    /// The narrowest a labelled verb gets.
    pub const VERB_MIN_W: f32 = 56.0;
    /// The amount field of an [`super::amount_row`].
    pub const AMOUNT_FIELD_W: f32 = 64.0;
    /// The label column of a [`super::spawn_kv`] row.
    pub const LABEL_W: f32 = 110.0;
    /// The width of a [`super::detail_panel`]:
    /// room for a recipe card's two tile columns.
    pub const SIDE_PANEL_W: f32 = 360.0;
    /// The icon frame at an inspector's head.
    pub const PREVIEW: f32 = 56.0;
    /// The width over the height of an [`super::image_well`]: the hull
    /// preview's 2:1, as hulls and stations are long.
    pub const WELL_ASPECT: f32 = 2.0;
    /// The icon an [`super::image_well`] shows when it has no picture: an
    /// icon mask's own texel size, so the mask draws with no scaling blur.
    pub const WELL_ICON: f32 = 64.0;
    /// Labels, tags, column heads, block titles.
    pub const TEXT_LABEL: f32 = 11.0;
    /// Body text, values, control labels.
    pub const TEXT: f32 = 12.0;
    /// The text of the world-anchored HUD chips: objective, beacon, waypoint
    /// and cargo canister chips, a canister list's rows included.
    pub const TEXT_CHIP: f32 = 14.0;
    /// An inspector title, a pane head title.
    pub const TEXT_TITLE: f32 = 14.0;
    /// The category icon beside an item detail's [`TEXT_TITLE`] name.
    pub const DETAIL_ICON: f32 = 16.0;
    /// A main-menu button's label.
    pub const TEXT_MENU: f32 = 16.0;
}

use metrics::*;

// -- text --------------------------------------------------------------------

/// What a span of text is: its size and its theme colour come from this, never
/// from the spawn site.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRole {
    /// A label, a tag, a column head: small, secondary ink.
    Label,
    /// Running text: body size, body ink.
    Body,
    /// A value: body size, full ink.
    Value,
    /// An inspector or pane title.
    Title,
    /// A block title: label size, upper case, accent ink. The one block-title
    /// style.
    Heading,
}

impl TextRole {
    /// The font size, in logical px.
    pub const fn size(self) -> f32 {
        match self {
            Self::Label | Self::Heading => TEXT_LABEL,
            Self::Body | Self::Value => TEXT,
            Self::Title => TEXT_TITLE,
        }
    }

    /// The theme colour the role paints in.
    pub const fn tone(self) -> UiColorType {
        match self {
            Self::Label => UiColorType::TextSecondary,
            Self::Body => UiColorType::TextBody,
            Self::Value | Self::Title => UiColorType::Text,
            Self::Heading => UiColorType::Accent,
        }
    }
}

/// A text span in `role`'s size and colour. A [`TextRole::Heading`] is upper
/// case.
pub fn text(value: impl Into<String>, role: TextRole) -> impl Bundle {
    text_toned(value, role, role.tone())
}

/// A text span in `role`'s size, painted `tone` instead of the role's own
/// colour: a state colour such as a danger figure or a nominal lamp word.
pub fn text_toned(value: impl Into<String>, role: TextRole, tone: UiColorType) -> impl Bundle {
    let value = value.into();
    let value = if role == TextRole::Heading {
        value.to_uppercase()
    } else {
        value
    };
    (
        role,
        UiText,
        Text::new(value),
        TextFont {
            font_size: FontSize::Px(role.size()),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(tone),
    )
}

/// A value that blocks its verb. While true, [`apply_short_tone`] paints the
/// span in the danger tone; false returns it to the tone it was spawned in.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Short(pub bool);

/// The tone a [`Short`] span returns to, captured the first time it is seen.
#[derive(Component, Clone, Copy, Debug)]
pub(super) struct ShortBase(UiColorType);

/// Paint every [`Short`] span Danger while it is short, and its own tone
/// otherwise.
pub(super) fn apply_short_tone(
    mut commands: Commands,
    mut q: Query<(Entity, &Short, &mut ThemedText, Option<&ShortBase>), Changed<Short>>,
) {
    for (entity, short, mut themed, base) in &mut q {
        let base = match base {
            Some(base) => base.0,
            None => {
                commands.entity(entity).try_insert(ShortBase(themed.color));
                themed.color
            }
        };
        let tone = if short.0 { UiColorType::Danger } else { base };
        if themed.color != tone {
            themed.color = tone;
        }
    }
}

// -- buttons and gates ---------------------------------------------------------

/// How a verb answers its place and its state.
///
/// A verb that cannot work in this place or mode is [`Hidden`](Self::Hidden):
/// the pane head names the mode once. A verb short of a resource is
/// [`Disabled`](Self::Disabled), and the caller marks the blocking value
/// [`Short`]. A verb blocked by a cause the screen does not show is
/// [`Tagged`](Self::Tagged) with one upper-case word. A verb never shows a
/// sentence; a disabled verb may name its cause in a [`Tooltip`](super::Tooltip) hover.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub enum VerbGate {
    /// The verb works.
    #[default]
    Ready,
    /// The verb cannot work here: `Display::None`, so it takes no space.
    Hidden,
    /// A resource is short: disabled, no text.
    Disabled,
    /// A hidden cause: disabled, with this word as a [`tag`] before it.
    Tagged(&'static str),
}

/// The [`tag`] a [`VerbGate::Tagged`] verb shows before itself.
#[derive(Component)]
pub(super) struct GateTag(Entity);

/// Apply each changed [`VerbGate`]: the verb's `Display`, its
/// `InteractionDisabled`, and the tag before it in its row.
pub(super) fn apply_verb_gates(
    mut commands: Commands,
    mut q: Query<
        (
            Entity,
            &VerbGate,
            &mut Node,
            Has<InteractionDisabled>,
            Option<&GateTag>,
            Option<&ChildOf>,
        ),
        Changed<VerbGate>,
    >,
    q_children: Query<&Children>,
) {
    for (entity, gate, mut node, disabled, tag, parent) in &mut q {
        let display = if *gate == VerbGate::Hidden {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        let want_disabled = matches!(gate, VerbGate::Disabled | VerbGate::Tagged(_));
        match (want_disabled, disabled) {
            (true, false) => {
                commands.entity(entity).try_insert(InteractionDisabled);
            }
            (false, true) => {
                commands.entity(entity).try_remove::<InteractionDisabled>();
            }
            _ => {}
        }
        if let Some(tag) = tag {
            commands.entity(tag.0).try_despawn();
            commands.entity(entity).try_remove::<GateTag>();
        }
        if let (VerbGate::Tagged(word), Some(parent)) = (gate, parent) {
            let index = q_children
                .get(parent.parent())
                .ok()
                .and_then(|children| children.iter().position(|child| child == entity))
                .unwrap_or(0);
            let tag = commands
                .spawn((self::tag(word, UiColorType::TextSecondary), GateTagOf))
                .id();
            commands
                .entity(parent.parent())
                .insert_children(index, &[tag]);
            commands.entity(entity).try_insert(GateTag(tag));
        }
    }
}

/// Marks the [`tag`] a [`VerbGate::Tagged`] verb spawned, so a test can find
/// it apart from tags a screen spawns itself.
#[derive(Component)]
pub struct GateTagOf;

/// A square [`CONTROL_H`] verb that shows only `icon`, named `name`.
pub fn icon_verb(icon: Handle<Image>, name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        button(ButtonSpec::control("").ghost().icon(icon)),
    )
}

// -- rows ------------------------------------------------------------------------

/// Which end of a [`verb_row`] the verbs gather at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAlign {
    /// The start of the row.
    Start,
    /// The end of the row: a block's verbs.
    End,
}

/// A row of verbs: [`CONTROL_H`] high, [`GAP`] apart, centred on one line,
/// never shrunk. The primary verb goes last. A fixed-width verb cell spreads
/// it: `Node { width, ..verb_row(RowAlign::End) }`.
pub fn verb_row(align: RowAlign) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: match align {
            RowAlign::Start => JustifyContent::FlexStart,
            RowAlign::End => JustifyContent::FlexEnd,
        },
        column_gap: px(GAP),
        min_height: px(CONTROL_H),
        flex_shrink: 0.0,
        ..default()
    }
}

/// A row of mixed content - text, tags, controls - centred on one line, [`GAP`]
/// apart, never shrunk.
pub fn control_row(justify: JustifyContent) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: justify,
        column_gap: px(GAP),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The widest a [`pay_line`] gets: what a [`super::detail_panel`] holds, so
/// a wider pane keeps the price beside its verb.
const PAY_LINE_W: f32 = 336.0;

/// The line of a paid action: its price first, at the start, then its
/// [`pay_verbs`] at the end. A narrow pane drops the verbs under the price.
pub fn pay_line() -> Node {
    Node {
        max_width: px(PAY_LINE_W),
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(GAP_S),
        ..control_row(JustifyContent::FlexStart)
    }
}

/// The verbs of a [`pay_line`], at its end on either line. An action that
/// asks sets `width` to its widest state, so the line wraps the same way
/// before and after the ask and the ask's verbs stay where the verb was.
pub fn pay_verbs() -> Node {
    Node {
        margin: UiRect::left(Val::Auto),
        ..verb_row(RowAlign::End)
    }
}

/// A column of buttons, [`GAP`] apart: a menu's button list, a dialog's
/// answers. The stack owns the gap, so a button in it carries no margin. Each
/// button takes the stack's width unless the caller sets `align_items`.
pub fn button_stack() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(GAP),
        ..default()
    }
}

/// A row of buttons, [`GAP`] apart, gathered by `justify`. It wraps, so a
/// narrow pane drops a button to a second line [`GAP`] under the first
/// instead of clipping it. For a commit row of any button height; a row of
/// [`CONTROL_H`] verbs that must stay on one line is a [`verb_row`].
pub fn action_row(justify: JustifyContent) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        justify_content: justify,
        column_gap: px(GAP),
        row_gap: px(GAP),
        ..default()
    }
}

/// A column of groups, [`GAP_L`] apart: the [`button_stack`]s of a menu, the
/// cards of a pane. A group is closer inside than it is to the next group,
/// which is what makes it read as one.
pub fn group_stack() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(GAP_L),
        ..default()
    }
}

/// A [`ROW_H`] row: `label` at [`LABEL_W`], `value` right-aligned in the rest.
/// A long value wraps. Returns the value's entity, so the caller can mark it.
pub fn spawn_kv<'a>(
    parent: &'a mut ChildSpawnerCommands,
    label: &str,
    value: impl Bundle,
) -> EntityCommands<'a> {
    let (_, value) = spawn_kv_parts(parent, (), text(label, TextRole::Label), value);
    parent.commands_mut().entity(value)
}

/// A [`spawn_kv`] row whose label word and shown state follow what it reads,
/// as a panel that names a contact's range and a chart cell's coordinates in
/// one slot does. `row` marks the row, whose `Display` hides it whole;
/// `label` marks the [`TextRole::Label`] span, which starts empty. Returns
/// the row.
pub fn spawn_kv_slot(
    parent: &mut ChildSpawnerCommands,
    row: impl Bundle,
    label: impl Bundle,
    value: impl Bundle,
) -> Entity {
    spawn_kv_parts(parent, row, (label, text("", TextRole::Label)), value).0
}

/// Spawn a kv row from its marked row, its label span and its value; returns
/// the row and the value.
fn spawn_kv_parts(
    parent: &mut ChildSpawnerCommands,
    row: impl Bundle,
    label: impl Bundle,
    value: impl Bundle,
) -> (Entity, Entity) {
    let row = parent
        .spawn((
            row,
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(GAP),
                min_height: px(ROW_H),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .id();
    let commands = parent.commands_mut();
    commands.spawn((
        label,
        Node {
            width: px(LABEL_W),
            flex_shrink: 0.0,
            ..default()
        },
        ChildOf(row),
    ));
    let cell = commands
        .spawn((
            Node {
                flex_grow: 1.0,
                min_width: px(0),
                justify_content: JustifyContent::FlexEnd,
                ..default()
            },
            ChildOf(row),
        ))
        .id();
    // A value that sets its own layout keeps it: a [`super::value_unit`] holds
    // its figure and unit on one line.
    let value = commands
        .spawn((value, ChildOf(cell)))
        .insert_if_new(TextLayout::new(Justify::Right, LineBreak::WordBoundary))
        .id();
    (row, value)
}

/// Marks a block's header row, whose right side holds tags or a header verb.
#[derive(Component)]
pub struct BlockHead;

/// Marks a block's title text, so a block whose title follows its state (an
/// Inventory draft names its action) can write it.
#[derive(Component)]
pub struct BlockTitle;

/// The frame of a section block: a column [`GAP`] between rows, under its
/// own top rule (the head rule tone) and [`GAP_L`] of space. The rule belongs to the block, so a
/// hidden block takes its rule with it. A block that rebuilds its rows whole,
/// header included, wears this and spawns its header with [`block_header`];
/// a block with a fixed title uses [`spawn_block`].
pub fn block() -> (Node, BorderColor, ThemedRoleBorder) {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP),
            padding: UiRect::top(px(GAP_L)),
            border: UiRect::top(px(BORDER_W)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(Color::NONE),
        ThemedRoleBorder(UiPaintType::BlockRule),
    )
}

/// Marks a block header's count span: `5 items`, `4 of 6`, `0`.
#[derive(Component)]
pub struct BlockCount;

/// A block's [`ROW_H`] header row: `title` as a [`TextRole::Heading`] marked
/// [`BlockTitle`], `count` as a [`TextRole::Label`] marked [`BlockCount`]
/// ([`GAP`] after it; empty for a block that counts nothing), and a
/// [`BlockHead`] slot filling the rest. The slot holds its content at its
/// right end, [`GAP_S`] apart: a meter, a select, a segmented filter, a
/// label before a filter ([`head_label`]).
pub fn block_header(title: impl Into<String>, count: impl Into<String>) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            min_height: px(ROW_H),
            flex_shrink: 0.0,
            ..default()
        },
        children![
            (
                BlockTitle,
                text(title, TextRole::Heading),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                Pickable::IGNORE,
            ),
            (
                BlockCount,
                text(count, TextRole::Label),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                Pickable::IGNORE,
            ),
            (
                BlockHead,
                Node {
                    flex_grow: 1.0,
                    justify_content: JustifyContent::FlexEnd,
                    align_items: AlignItems::Center,
                    column_gap: px(GAP_S),
                    ..default()
                },
            )
        ],
    )
}

/// Spawn a [`block_header`] for `title` and `count` into `parent`, and fill
/// its [`BlockHead`] slot with `slot`: a label, a select, a verb.
pub fn spawn_block_header<'a>(
    parent: &'a mut ChildSpawnerCommands,
    title: impl Into<String>,
    count: impl Into<String>,
    slot: impl FnOnce(&mut ChildSpawnerCommands),
) -> EntityCommands<'a> {
    let mut row = parent.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(GAP),
        min_height: px(ROW_H),
        flex_shrink: 0.0,
        ..default()
    });
    row.with_children(|head| {
        head.spawn((
            BlockTitle,
            text(title, TextRole::Heading),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
        head.spawn((
            BlockCount,
            text(count, TextRole::Label),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
        head.spawn((
            BlockHead,
            Node {
                flex_grow: 1.0,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                column_gap: px(GAP_S),
                ..default()
            },
        ))
        .with_children(slot);
    });
    row
}

/// The left margin of a [`head_label`]: a label starts a group in a head
/// slot, so it stands further off what comes before it.
const HEAD_LABEL_GAP: f32 = 8.0;

/// A [`TextRole::Label`] word in a [`BlockHead`] slot that names the filter
/// after it: `Station`, `Job`.
pub fn head_label(word: &str) -> impl Bundle {
    (
        text(word.to_string(), TextRole::Label),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Node {
            margin: UiRect::left(px(HEAD_LABEL_GAP)),
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// A section [`block`] whose first row is the [`block_header`] for `title`.
/// `marker` goes on the block; the block is returned, and rows spawned into
/// it follow the header.
pub fn spawn_block<'a>(
    parent: &'a mut ChildSpawnerCommands,
    title: &str,
    marker: impl Bundle,
) -> EntityCommands<'a> {
    parent.spawn((
        marker,
        block(),
        children![block_header(title.to_string(), String::new())],
    ))
}

// -- tags and chips --------------------------------------------------------------

/// Marks a [`tag`], carrying its tone and its word.
#[derive(Component)]
pub struct ThemedTag {
    tone: UiColorType,
}

/// Marks a tag's word span.
#[derive(Component)]
pub(super) struct TagLabel;

/// A one-word tag: [`TAG_H`] high, the word upper case at [`TEXT_LABEL`]. The
/// theme paints its border and fill from the `badge` role. A boxed look gets a
/// [`BORDER_W`] frame and [`GAP_S`] side padding; a box-less look is the bare
/// word, as the design page's `.g-tag`, so it lines up with the text beside it.
pub fn tag(word: &str, tone: UiColorType) -> impl Bundle {
    (
        ThemedTag { tone },
        Node {
            height: px(TAG_H),
            padding: UiRect::axes(px(GAP_S), px(0)),
            border: UiRect::all(px(BORDER_W)),
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        children![(
            TagLabel,
            UiText,
            Text::new(word.to_uppercase()),
            TextFont {
                font_size: FontSize::Px(TEXT_LABEL),
                ..default()
            },
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            TextColor(Color::NONE),
        )],
    )
}

/// Paint tags on a theme change and on spawn.
pub(super) fn reconcile_tags(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(
        Entity,
        &ThemedTag,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    changed: Query<Entity, Changed<ThemedTag>>,
    mut q_label: Query<&mut TextColor, With<TagLabel>>,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    let paint = theme.badge();
    let boxed = paint.border_alpha > 0.0 || paint.fill_alpha > 0.0;
    let radius = theme.metric(UiMetric::Radius);
    for (entity, tag, mut node, mut bg, mut border, children) in &mut q {
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        let color = theme.color(tag.tone);
        node.border_radius = BorderRadius::all(px(radius));
        node.padding = UiRect::axes(px(if boxed { GAP_S } else { 0.0 }), px(0));
        node.border = UiRect::all(px(if boxed { BORDER_W } else { 0.0 }));
        border.set_all(color.with_alpha(color.alpha() * css_alpha(paint.border_alpha)));
        *bg = color
            .with_alpha(color.alpha() * css_alpha(paint.fill_alpha))
            .into();
        for &child in children {
            if let Ok(mut text_color) = q_label.get_mut(child) {
                *text_color = TextColor(color);
            }
        }
    }
}

/// A bar of [`chip`]s, [`GAP_S`] apart, wrapping when the panel is narrow.
pub fn chip_bar() -> impl Bundle {
    Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: px(GAP_S),
        row_gap: px(GAP_S),
        flex_shrink: 0.0,
        ..default()
    }
}

/// One option of a [`chip_bar`]: a [`CONTROL_H`] ghost verb with an optional
/// icon before its label. The caller adds the value and [`super::Selected`].
pub fn chip(label: &str, icon: Option<Handle<Image>>) -> impl Bundle {
    let spec = ButtonSpec::control(label).ghost();
    button(match icon {
        Some(icon) => spec.icon(icon),
        None => spec,
    })
}

// -- surfaces ----------------------------------------------------------------------

/// The face, frame, glow and corner of an inspector or card: the theme's
/// card surface.
pub fn panel_paint() -> impl Bundle {
    (
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        ThemedSurface(UiSurfaceType::Card),
    )
}

/// A card: [`GAP_L`] padding, [`GAP`] between rows, the panel paint.
pub fn card() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP),
            padding: UiRect::all(px(GAP_L)),
            border: UiRect::all(px(BORDER_W)),
            ..default()
        },
        panel_paint(),
    )
}

/// The [`PREVIEW`] square at an inspector's head that frames the selection's
/// icon.
pub fn preview_frame() -> impl Bundle {
    (
        Node {
            width: px(PREVIEW),
            height: px(PREVIEW),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(BORDER_W)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        ThemedSurface(UiSurfaceType::Preview),
    )
}

/// What an [`image_well`] shows.
#[derive(Clone, Debug, PartialEq)]
pub enum ImageWellType {
    /// A picture as it is drawn, never tinted: a render or an illustration.
    Picture(Handle<Image>),
    /// No picture: a white icon mask at [`WELL_ICON`], centred, tinted in
    /// the theme colour.
    Icon(Handle<Image>, UiColorType),
}

/// The picture child of an [`image_well`].
#[derive(Component, Debug, Clone, Copy)]
pub struct ImageWellPicture;

/// The icon child of an [`image_well`] with no picture.
#[derive(Component, Debug, Clone, Copy)]
pub struct ImageWellIcon;

/// A well the full width of its column at [`WELL_ASPECT`] that holds a
/// picture, or the icon of a thing with no picture. The [`preview_frame`]'s
/// surface paints its fill, frame and corner, so the theme owns the look;
/// the picture takes the same corner and fills the well inside the frame,
/// cut to its aspect ([`fit_well_pictures`]) and never tinted.
pub fn image_well(content: ImageWellType) -> impl Bundle {
    (
        Node {
            width: percent(100),
            aspect_ratio: Some(WELL_ASPECT),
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
        Pickable::IGNORE,
        Children::spawn(SpawnWith(
            move |well: &mut RelatedSpawner<ChildOf>| match content {
                ImageWellType::Picture(image) => {
                    well.spawn((
                        ImageWellPicture,
                        ImageNode::new(image),
                        Node {
                            width: percent(100),
                            height: percent(100),
                            ..default()
                        },
                        ThemedRadius::control(),
                        Pickable::IGNORE,
                    ));
                }
                ImageWellType::Icon(mask, tone) => {
                    well.spawn((
                        ImageWellIcon,
                        ImageNode::new(mask),
                        Node {
                            width: px(WELL_ICON),
                            height: px(WELL_ICON),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        ThemedImageTint::new(tone),
                        Pickable::IGNORE,
                    ));
                }
            },
        )),
    )
}

/// The part of a `size` picture an [`image_well`] shows: the largest
/// [`WELL_ASPECT`] rect about its centre, so a picture of another shape is
/// cut, never stretched. `None` for a picture already at the aspect.
pub(super) fn well_crop(size: Vec2) -> Option<Rect> {
    if size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }
    let shown = if size.x > size.y * WELL_ASPECT {
        Vec2::new(size.y * WELL_ASPECT, size.y)
    } else {
        Vec2::new(size.x, size.x / WELL_ASPECT)
    };
    ((shown - size).abs().max_element() >= 0.5).then(|| Rect::from_center_size(size / 2.0, shown))
}

/// Cut each well picture to [`well_crop`] once its image is loaded.
pub(super) fn fit_well_pictures(
    images: Option<Res<Assets<Image>>>,
    mut q_picture: Query<&mut ImageNode, With<ImageWellPicture>>,
) {
    let Some(images) = images else {
        return;
    };
    for mut node in &mut q_picture {
        let Some(image) = images.get(&node.image) else {
            continue;
        };
        let rect = well_crop(image.size_f32());
        if node.rect != rect {
            node.rect = rect;
        }
    }
}

/// A fixed list column `width` wide that holds its content at its left edge,
/// so a column head and every value under it share one edge. A fixed-width
/// right-justified text does not right-align in bevy_ui; flex placement is
/// what aligns a cell.
pub fn cell(width: f32) -> impl Bundle {
    (
        Node {
            width: px(width),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// A one-pixel rule between groups of a panel.
pub fn divider() -> impl Bundle {
    (
        Node {
            height: px(BORDER_W),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedRoleFill(UiPaintType::Divider),
    )
}

/// A progress or condition bar at a fraction `[0, 1]`. Write the fraction to
/// [`Bar`]; [`sync_bars`] moves the fill.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Bar(pub f32);

/// Marks a [`bar`]'s fill.
#[derive(Component)]
pub struct BarFill;

/// A [`BAR_H`] bar in `tone`: the one bar look.
pub fn bar(fraction: f32, tone: UiColorType) -> impl Bundle {
    let fraction = fraction.clamp(0.0, 1.0);
    (
        Bar(fraction),
        Node {
            width: percent(100),
            height: px(BAR_H),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedMeterTrack(tone),
        ThemedRadius::control(),
        children![(
            BarFill,
            Node {
                width: percent(fraction * 100.0),
                height: percent(100),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::new(tone),
            ThemedRadius::control(),
        )],
    )
}

/// Move each changed [`Bar`]'s fill to its fraction.
pub(super) fn sync_bars(
    q_bar: Query<(&Bar, &Children), Changed<Bar>>,
    mut q_fill: Query<&mut Node, With<BarFill>>,
) {
    for (bar, children) in &q_bar {
        for &child in children {
            if let Ok(mut node) = q_fill.get_mut(child) {
                node.width = percent(bar.0.clamp(0.0, 1.0) * 100.0);
            }
        }
    }
}

// -- amount row ----------------------------------------------------------------------

/// The value of an [`amount_row`] and its range. The caller writes it to set
/// the row; the row writes `value` back when the player moves it, and fires
/// [`AmountChanged`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Amount {
    /// The amount.
    pub value: u32,
    /// The least it can be.
    pub min: u32,
    /// The most it can be.
    pub max: u32,
}

impl Amount {
    /// `value` clamped into the range.
    pub fn clamped(self, value: u32) -> u32 {
        value.clamp(self.min, self.max.max(self.min))
    }
}

/// Fired on an [`amount_row`] when the field, the slider, the wheel or Max
/// moves its value. Not fired when the caller writes [`Amount`].
#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmountChanged {
    /// The row.
    pub entity: Entity,
    /// The new value.
    pub value: u32,
}

/// Fired on an [`amount_row`] when the field, the slider or the wheel moves
/// its value onto a new detent ([`Amount::detent`]). `nova_gameplay`'s
/// button voice ticks on it, so every amount row is heard with no code at
/// the caller. Max is a button and clicks instead. Not fired when the caller
/// writes [`Amount`].
#[derive(EntityEvent, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AmountDetentCrossed {
    /// The row.
    pub entity: Entity,
}

/// The most detents an [`amount_row`] ticks over its range: a credit amount
/// that runs to millions ticks as often as a volume slider, not on every
/// credit.
pub const AMOUNT_DETENTS: u32 = 20;

impl Amount {
    /// The detent `value` falls in: `value` itself over a range of at most
    /// [`AMOUNT_DETENTS`] steps, else one of [`AMOUNT_DETENTS`] even parts of
    /// the range.
    pub fn detent(self, value: u32) -> u32 {
        let span = u64::from(self.max.saturating_sub(self.min));
        if span <= u64::from(AMOUNT_DETENTS) {
            return value;
        }
        let offset = u64::from(value.saturating_sub(self.min));
        ((offset * u64::from(AMOUNT_DETENTS) + span / 2) / span) as u32
    }

    /// Nothing can be had: the top is under the least. The row paints its
    /// "/ max" in the danger tone and disables Max.
    pub fn is_short(self) -> bool {
        self.max < self.min
    }
}

/// What an [`amount_row`] holds and what its parts are named: `{name}Field`,
/// `{name}Top`, `{name}Slider`, `{name}Max` and `{name}Confirm`, so a walk can
/// find them.
#[derive(Clone)]
pub struct AmountSpec {
    /// The name prefix.
    pub name: &'static str,
    /// Show "/ max" after the field. A credit amount has no top to show: its
    /// two sides show their balances under the row.
    pub top: bool,
    /// The verb at the row's right end that commits the amount, marked
    /// [`AmountConfirm`]. The caller gates it ([`VerbGate`]).
    pub confirm: Option<ButtonSpec>,
    /// The field's width in logical px: [`AMOUNT_FIELD_W`] for a count, more
    /// for a credit amount that runs to eight figures.
    pub field_w: f32,
    /// The [`Amount`] the row spawns at, so a row rebuilt over a kept amount
    /// shows it on its first frame. `1 / 1` by default.
    pub start: Amount,
}

impl AmountSpec {
    /// A row named `name` with "/ max", no confirm verb and an
    /// [`AMOUNT_FIELD_W`] field.
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            top: true,
            confirm: None,
            field_w: AMOUNT_FIELD_W,
            start: Amount {
                value: 1,
                min: 1,
                max: 1,
            },
        }
    }

    /// Spawn at `amount`: its field, "/ max", meter and Max show it on the
    /// first frame, before [`sync_amount_rows`] runs.
    pub fn start(mut self, amount: Amount) -> Self {
        self.start = amount;
        self
    }

    /// A field `width` logical px wide.
    pub fn field_width(mut self, width: f32) -> Self {
        self.field_w = width;
        self
    }

    /// No "/ max" after the field.
    pub fn without_top(mut self) -> Self {
        self.top = false;
        self
    }

    /// `verb` at the row's right end.
    pub fn confirm(mut self, verb: ButtonSpec) -> Self {
        self.confirm = Some(verb);
        self
    }
}

/// What the parts of an amount row show, so [`sync_amount_rows`] writes a
/// part only when the [`Amount`] moved past it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct AmountShown {
    value: u32,
    min: u32,
    max: u32,
}

/// Marks an amount row's field.
#[derive(Component)]
pub struct AmountField;

/// Marks an amount row's "/ max" label.
#[derive(Component)]
pub struct AmountTop;

/// Marks an amount row's slider.
#[derive(Component)]
pub struct AmountSlider;

/// Marks an amount row's Max verb.
#[derive(Component)]
pub struct AmountMax;

/// Marks an amount row's confirm verb ([`AmountSpec::confirm`]).
#[derive(Component)]
pub struct AmountConfirm;

/// The most digits an amount field takes: every [`Amount`] value, up to
/// `u32::MAX`, which has ten.
const AMOUNT_DIGITS: usize = 10;

/// One amount line: field | "/ max" | block meter | Max | confirm, on one
/// [`CONTROL_H`] centre line. Max is a [`ROW_H`] verb; the confirm verb is
/// the caller's. Starts at [`AmountSpec::start`]; the caller writes
/// [`Amount`].
pub fn amount_row(spec: AmountSpec) -> impl Bundle {
    let AmountSpec {
        name,
        top,
        confirm,
        field_w,
        start,
    } = spec;
    // The slider's spawn range and fill, as `sync_amount_rows` writes them.
    let short = start.is_short();
    let slider_top = if short {
        start.min + 1
    } else {
        start.max.max(start.min)
    };
    let fraction = if short {
        0.0
    } else if slider_top <= start.min {
        1.0
    } else {
        (start.value.clamp(start.min, slider_top) - start.min) as f32
            / (slider_top - start.min) as f32
    };
    (
        start,
        AmountShown {
            value: start.value,
            min: start.min,
            max: start.max,
        },
        Hovered::default(),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            height: px(CONTROL_H),
            flex_shrink: 0.0,
            ..default()
        },
        Children::spawn(SpawnWith(move |row: &mut RelatedSpawner<ChildOf>| {
            row.spawn(Node {
                width: px(field_w),
                flex_shrink: 0.0,
                ..default()
            })
            .with_child((
                AmountField,
                Name::new(format!("{name}Field")),
                text_field(
                    TextFieldSpec::new(start.value.to_string())
                        .max_chars(AMOUNT_DIGITS)
                        .tool()
                        .amount(),
                ),
            ));
            if top {
                row.spawn((
                    AmountTop,
                    Name::new(format!("{name}Top")),
                    text_toned(
                        format!("/ {}", group_thousands(&start.max.to_string())),
                        TextRole::Body,
                        UiColorType::TextSecondary,
                    ),
                    Short(short),
                    TextLayout::new(Justify::Left, LineBreak::NoWrap),
                    Node {
                        flex_shrink: 0.0,
                        ..default()
                    },
                ));
            }
            row.spawn(Node {
                flex_grow: 1.0,
                min_width: px(0),
                height: px(CONTROL_H),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|slot| {
                let mut slider = slot.spawn((
                    AmountSlider,
                    Name::new(format!("{name}Slider")),
                    Slider {
                        track_click: TrackClick::Snap,
                        ..default()
                    },
                    SliderValue(start.value as f32),
                    SliderRange::new(start.min as f32, slider_top as f32),
                    SliderStep(1.0),
                    SliderPrecision(0),
                    slider_track(fraction),
                ));
                if short {
                    slider.insert(InteractionDisabled);
                }
            });
            let mut max = row.spawn((
                AmountMax,
                Name::new(format!("{name}Max")),
                button(ButtonSpec::row("Max")),
            ));
            if short {
                max.insert(InteractionDisabled);
            }
            if let Some(verb) = confirm {
                row.spawn((
                    AmountConfirm,
                    Name::new(format!("{name}Confirm")),
                    button(verb),
                ));
            }
        })),
    )
}

/// The amount row an entity sits in, walking up from a part.
fn amount_row_of(
    mut entity: Entity,
    q_parent: &Query<&ChildOf>,
    is_row: impl Fn(Entity) -> bool,
) -> Option<Entity> {
    for _ in 0..4 {
        if is_row(entity) {
            return Some(entity);
        }
        entity = q_parent.get(entity).ok()?.parent();
    }
    None
}

/// Keep every [`amount_row`] in step: a typed field or a dragged slider moves
/// the [`Amount`] (clamped) and fires one [`AmountChanged`]; then a moved
/// [`Amount`] is written to the field, the "/ max" label and the slider.
#[expect(
    clippy::type_complexity,
    reason = "one system owns every part of the row"
)]
pub(super) fn sync_amount_rows(
    mut commands: Commands,
    mut q_rows: Query<(Entity, &mut Amount, &mut AmountShown)>,
    q_parent: Query<&ChildOf>,
    q_children: Query<&Children>,
    mut q_field: Query<
        (Entity, &mut TextFieldValue, Has<TextFieldFocused>),
        (With<AmountField>, Without<AmountSlider>),
    >,
    q_slider: Query<
        (
            Entity,
            Ref<SliderValue>,
            &SliderRange,
            Has<InteractionDisabled>,
        ),
        With<AmountSlider>,
    >,
    mut q_top: Query<(&mut Text, &mut Short), With<AmountTop>>,
    q_max: Query<Has<InteractionDisabled>, With<AmountMax>>,
) {
    if q_rows.is_empty() {
        return;
    }
    // The player's moves first: a typed field, a dragged slider. A part
    // spawned this frame holds the row's spawn values, not a move: a caller
    // that writes the [`Amount`] on the row's first frame (a view reopened
    // on a kept count) would otherwise get it reset to 1.
    let mut moved: Vec<(Entity, u32, bool)> = Vec::new();
    for (field, value, _) in &mut q_field {
        if !value.is_changed() || value.is_added() {
            continue;
        }
        // The field's digits can spell more than a `u32`: still past any top.
        if let Ok(typed) = value.0.trim().parse::<u64>() {
            moved.push((field, u32::try_from(typed).unwrap_or(u32::MAX), true));
        }
    }
    for (slider, value, _, _) in &q_slider {
        if value.is_changed() && !value.is_added() {
            moved.push((slider, value.0.round().max(0.0) as u32, false));
        }
    }
    for (part, typed, from_field) in moved {
        let Some(row) = amount_row_of(part, &q_parent, |e| q_rows.contains(e)) else {
            continue;
        };
        let Ok((_, mut amount, shown)) = q_rows.get_mut(row) else {
            continue;
        };
        // The slider's change is the row's own write of the last frame, not a
        // drag: it would undo a key typed in this one, and an `f32` rounds a
        // large amount.
        if !from_field && typed as f32 == shown.value as f32 {
            continue;
        }
        // A short row has nothing to pick: its slider is disabled, and the
        // value the row writes to it is not a move. Clamping it would lift
        // a caller's `0 / 0` to the least, and the caller writes 0 back the
        // next frame, so the field would flicker. A typed field is rewritten.
        if amount.is_short() {
            if from_field {
                amount.set_changed();
            }
            continue;
        }
        let next = amount.clamped(typed);
        if next != amount.value {
            let crossed = amount.detent(amount.value) != amount.detent(next);
            amount.value = next;
            commands.trigger(AmountChanged {
                entity: row,
                value: next,
            });
            if crossed {
                commands.trigger(AmountDetentCrossed { entity: row });
            }
        } else if from_field && typed != next {
            // Clamped back to the value it already holds: rewrite the field.
            amount.set_changed();
        }
    }

    // Then every moved amount out to its parts.
    for (row, amount, mut shown) in &mut q_rows {
        let next = AmountShown {
            value: amount.value,
            min: amount.min,
            max: amount.max,
        };
        if !amount.is_changed() && *shown == next {
            continue;
        }
        *shown = next;
        for part in q_children.iter_descendants(row) {
            if let Ok((_, mut field, focused)) = q_field.get_mut(part) {
                let text = amount.value.to_string();
                let typed = field.0.trim().parse::<u32>().ok();
                // A focused field that already reads the value keeps what the
                // player typed (a leading zero, a space).
                if field.0 != text && !(focused && typed == Some(amount.value)) {
                    field.0 = text;
                }
            }
            if let Ok((_, value, range, disabled)) = q_slider.get(part) {
                // Both are immutable components: a write is an insert. A
                // short row holds its meter empty and still: the value sits
                // at the bottom of a one-step range.
                let top = if amount.is_short() {
                    amount.min + 1
                } else {
                    amount.max.max(amount.min)
                };
                let wanted = SliderRange::new(amount.min as f32, top as f32);
                match (amount.is_short(), disabled) {
                    (true, false) => {
                        commands.entity(part).try_insert(InteractionDisabled);
                    }
                    (false, true) => {
                        commands.entity(part).try_remove::<InteractionDisabled>();
                    }
                    _ => {}
                }
                if *range != wanted {
                    commands.entity(part).try_insert(wanted);
                }
                if value.0 != amount.value as f32 {
                    commands
                        .entity(part)
                        .try_insert(SliderValue(amount.value as f32));
                }
            }
            if let Ok((mut top, mut short)) = q_top.get_mut(part) {
                let text = format!("/ {}", group_thousands(&amount.max.to_string()));
                if top.0 != text {
                    top.0 = text;
                }
                if short.0 != amount.is_short() {
                    short.0 = amount.is_short();
                }
            }
            if let Ok(disabled) = q_max.get(part) {
                match (amount.is_short(), disabled) {
                    (true, false) => {
                        commands.entity(part).try_insert(InteractionDisabled);
                    }
                    (false, true) => {
                        commands.entity(part).try_remove::<InteractionDisabled>();
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Max on an [`amount_row`]: move the amount to its top.
pub(super) fn amount_max_pressed(
    activate: On<Activate>,
    mut commands: Commands,
    q_max: Query<(), With<AmountMax>>,
    q_parent: Query<&ChildOf>,
    mut q_amount: Query<&mut Amount>,
) {
    if !q_max.contains(activate.entity) {
        return;
    }
    let Some(row) = amount_row_of(activate.entity, &q_parent, |e| q_amount.contains(e)) else {
        return;
    };
    if let Ok(mut amount) = q_amount.get_mut(row) {
        let top = amount.clamped(amount.max);
        if amount.value != top {
            amount.value = top;
            commands.trigger(AmountChanged {
                entity: row,
                value: top,
            });
        }
    }
}

/// The wheel over an [`amount_row`]: one step per notch.
pub(super) fn amount_wheel(
    scroll: On<PointerScroll>,
    mut commands: Commands,
    mut q_amount: Query<&mut Amount>,
) {
    if scroll.y == 0.0 {
        return;
    }
    let row = scroll.event_target();
    let Ok(mut amount) = q_amount.get_mut(row) else {
        return;
    };
    let step: i64 = if scroll.y > 0.0 { 1 } else { -1 };
    let next = amount.clamped((i64::from(amount.value) + step).max(0) as u32);
    if next != amount.value {
        let crossed = amount.detent(amount.value) != amount.detent(next);
        amount.value = next;
        commands.trigger(AmountChanged {
            entity: row,
            value: next,
        });
        if crossed {
            commands.trigger(AmountDetentCrossed { entity: row });
        }
    }
}
