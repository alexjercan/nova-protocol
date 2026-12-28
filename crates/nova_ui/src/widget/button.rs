//! The themed button: paint application, interaction observers, live-theme
//! reconciler and the [`ButtonSpec`] build recipe.
//!
//! The visual is a LOOKUP - `theme.button(variant, state)` - not a function
//! written here: the paint of all four variants in all six states is authored
//! data (`crates/nova_ui/src/theme/base.rs`, serialized into the base mod).
//! This module decides which state a button is IN and puts the resolved paint
//! on it, from both the per-interaction observers (hover/press/disable/select)
//! and [`reconcile_button_themes`], the system that restyles LIVE buttons when
//! the theme changes or a new button is spawned.

use bevy::{
    ecs::relationship::RelatedSpawner,
    picking::hover::Hovered,
    platform::collections::HashSet,
    prelude::*,
    reflect::Is,
    ui::{InteractionDisabled, Pressed},
    ui_widgets::{Activate, Button},
};

use super::{
    layout::metrics::{
        CONTROL_H, GAP_S, MENU_H, PAD_X, ROW_H, TAG_H, TEXT, TEXT_LABEL, TEXT_MENU, VERB_MIN_W,
        VERB_PAD_X,
    },
    Selected, UiText,
};
use crate::theme::{
    ActiveUiTheme, ButtonState, ResolvedState, ThemeButton, UiColorType, UiMetric, BORDER_W,
};

/// Marks a themed button so the colour observers + theme reconciler pick it up.
#[derive(Component)]
pub struct ThemedButton;

/// The emphasis a themed button carries. Absent = [`ButtonVariant::Default`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// Neutral button.
    #[default]
    Default,
    /// Primary call-to-action: the theme's lit face, in every live state.
    Primary,
    /// Destructive action: red family.
    Danger,
    /// A go-ahead that commits a choice: green family.
    Nominal,
    /// Border-only, transparent fill.
    Ghost,
}

/// The cue a press of a button plays, for every `bevy::ui_widgets::Button`
/// whether themed or not. Absent = [`ButtonCueType::Select`], so a new button
/// clicks without opting in. `nova_gameplay`'s audio module plays it; this crate
/// has no sound bank.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonCueType {
    /// A press that goes forward: the interface click.
    #[default]
    Select,
    /// A press that pops the surface it sits on: the click inverted, so going
    /// in and coming back out are audibly a direction.
    Back,
    /// The handler owns the cue, so the press itself plays nothing. For a press
    /// whose sound depends on what it does, which the press cannot know when it
    /// fires: a refusable action buzzes or clicks on its result, a surface
    /// toggle plays its blip, and a selector answers a change.
    ///
    /// The handler cues every live press that acts; only a selector's press of
    /// its current choice stays silent, because it changes nothing. This is not
    /// a way to quiet a button: a control that cannot act takes
    /// `InteractionDisabled`, and a mute the player set is a [`ButtonCueMute`].
    /// Nor does it cover invalid authoring, which fails at lint and load.
    Owned,
}

/// Whether the owner of a button has switched its central voice off: true plays
/// neither the press cue nor the hover tick. The button still takes presses and
/// still lights up.
///
/// For a control with a live mute setting of its own, which its owner writes
/// here so the global voice obeys it: the NOVA OS chin controls follow the
/// monitor's SND switch. Absent reads as false.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonCueMute(pub bool);

/// Marks the primary label text span inside a themed button, so the paint code
/// can recolour it (e.g. inverted glyphs on selection) without touching the
/// key-chip or block-cursor spans.
#[derive(Component)]
pub struct ButtonLabel;

/// Marks the `> ` block-cursor span (block buttons only): shown (opaque) on
/// hover/selection, hidden (transparent) otherwise.
#[derive(Component)]
pub struct ButtonCursor;
/// The value a settings button represents. Kept distinct from the `T` resource so a
/// button can carry a choice without being interpreted as - and clobbering - the resource
/// itself: on Bevy 0.19 a `#[derive(Resource)]` type is component-backed, so putting it on
/// a button entity is treated as a resource insert.
#[derive(Component, Debug, Clone)]
pub struct ButtonValue<T>(pub T);
type LabelText<'w, 's> =
    Query<'w, 's, &'static mut TextColor, (With<ButtonLabel>, Without<ButtonCursor>)>;
type CursorText<'w, 's> =
    Query<'w, 's, &'static mut TextColor, (With<ButtonCursor>, Without<ButtonLabel>)>;

/// Which theme table a [`ButtonVariant`] paints from.
fn table(variant: ButtonVariant) -> ThemeButton {
    match variant {
        ButtonVariant::Default => ThemeButton::Default,
        ButtonVariant::Primary => ThemeButton::Primary,
        ButtonVariant::Danger => ThemeButton::Danger,
        ButtonVariant::Nominal => ThemeButton::Nominal,
        ButtonVariant::Ghost => ThemeButton::Ghost,
    }
}

/// Apply a resolved state to one button: its own fill/border/radius +
/// gradient/shadow (inserted or removed to switch themes) + its label/cursor
/// spans' colours.
#[expect(
    clippy::too_many_arguments,
    reason = "one reconciler over every part of a button"
)]
fn apply_paint(
    paint: &ResolvedState,
    cursor_visible: bool,
    theme: &ActiveUiTheme,
    commands: &mut Commands,
    entity: Entity,
    bg: &mut BackgroundColor,
    border: &mut BorderColor,
    node: &mut Node,
    children: &Children,
    q_label: &mut LabelText,
    q_cursor: &mut CursorText,
) {
    *bg = paint.fill.base.into();
    border.set_all(paint.border);
    node.border_radius = BorderRadius::all(px(theme.metric(UiMetric::Radius)));

    // `try_insert` / `try_remove`, not `insert` / `remove`: a button can be despawned
    // the SAME frame the reconciler paints it (a menu/state teardown despawns
    // its buttons while this deferred command is still queued). The plain forms
    // error via the fallback handler ("Entity despawned") - which the smoke
    // examples promote to a panic; the try_ forms silently no-op on a dead
    // entity. (Repo idiom, e.g. nova_gameplay integrity/glue.rs.)
    let mut ent = commands.entity(entity);
    match &paint.fill.gradient {
        Some(g) => {
            ent.try_insert(g.clone());
        }
        None => {
            ent.try_remove::<BackgroundGradient>();
        }
    }
    match &paint.shadow {
        Some(s) => {
            ent.try_insert(s.clone());
        }
        None => {
            ent.try_remove::<BoxShadow>();
        }
    }

    for &child in children {
        if let Ok(mut tc) = q_label.get_mut(child) {
            *tc = TextColor(paint.text);
        }
        if let Ok(mut tc) = q_cursor.get_mut(child) {
            // The cursor keeps the theme's primary ink; only its alpha toggles.
            *tc = TextColor(
                theme.color_alpha(UiColorType::Text, if cursor_visible { 1.0 } else { 0.0 }),
            );
        }
    }
}

/// The button colour observer: on any hover/press/disable/select change,
/// look up + apply the button's paint in the active theme. Generic over the
/// lifecycle pattern `P` so one body handles Add/Remove/Insert of
/// `Pressed`, `InteractionDisabled`, `Hovered` and `Selected`; the removed
/// component still reads present inside its own `Remove` observer, so its state
/// is forced false there.
pub(super) fn button_on_interaction<P: EventPattern<Event: EntityEvent>>(
    event: On<P>,
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut q_button: Query<
        (
            Option<&ButtonVariant>,
            &Hovered,
            Has<InteractionDisabled>,
            Has<Pressed>,
            Has<Selected>,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Node,
            &Children,
        ),
        With<ThemedButton>,
    >,
    mut q_label: LabelText,
    mut q_cursor: CursorText,
) {
    let entity = event.event_target();
    let Ok((variant, hovered, disabled, pressed, selected, mut bg, mut border, mut node, children)) =
        q_button.get_mut(entity)
    else {
        return;
    };
    if children.is_empty() {
        return;
    }

    let pressed = pressed && !P::is::<Remove<Pressed>>();
    let disabled = disabled && !P::is::<Remove<InteractionDisabled>>();
    let selected = selected && !P::is::<Remove<Selected>>();
    let variant = variant.copied().unwrap_or_default();

    let state = ButtonState::resolve(disabled, pressed, selected, hovered.get());
    apply_paint(
        theme.button(table(variant), state),
        hovered.get() || selected,
        &theme,
        &mut commands,
        entity,
        &mut bg,
        &mut border,
        &mut node,
        children,
        &mut q_label,
        &mut q_cursor,
    );
}

/// The ring a press lights: wider and brighter than a hover's.
const PRESS_RING_PX: f32 = 2.0;
/// The ring a hover lights.
const HOVER_RING_PX: f32 = 1.0;

/// The clip margin of a scroll viewport whose rows are plain buttons. The
/// ring is drawn outside its button, and the first and the last row of a list
/// stand on the viewport's clip edge: without the margin the clip cuts that
/// side of the ring. The margin is the widest ring; it moves the clip only,
/// so no row moves.
pub const fn ring_clip_margin() -> OverflowClipMargin {
    OverflowClipMargin::padding_box().with_margin(PRESS_RING_PX)
}

/// Ring a button no theme table paints: on any hover/press/disable change, put
/// the hover or press outline on it, or take it off. `Outline` draws outside
/// the node, so a pane's own fill and border, which often report selection,
/// stay as they are. The removed component still reads present inside its own
/// `Remove` observer, so its state is forced false there.
pub(super) fn plain_button_on_interaction<P: EventPattern<Event: EntityEvent>>(
    event: On<P>,
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    q_button: Query<
        (&Hovered, Has<InteractionDisabled>, Has<Pressed>),
        (
            With<Button>,
            Without<ThemedButton>,
            Without<super::IconButtonType>,
            // A list or table row paints its own hover, the theme's row
            // wash; a table head lights its label only.
            Without<super::ListRow>,
            Without<super::TableHeadCell>,
            // A checkbox paints its own hover, the theme's checkbox role.
            Without<super::ThemedCheckbox>,
        ),
    >,
) {
    let entity = event.event_target();
    let Ok((hovered, disabled, pressed)) = q_button.get(entity) else {
        return;
    };
    let pressed = pressed && !P::is::<Remove<Pressed>>();
    let disabled = disabled && !P::is::<Remove<InteractionDisabled>>();

    let paint = theme.ring();
    let ring = match (disabled, pressed, hovered.get()) {
        (true, _, _) | (false, false, false) => None,
        (false, true, _) => Some((PRESS_RING_PX, paint.press)),
        (false, false, true) => Some((HOVER_RING_PX, paint.hover)),
    };
    // `try_`: the press that despawns a button lands in the same flush.
    match ring {
        Some((width, color)) => {
            commands
                .entity(entity)
                .try_insert(Outline::new(px(width), Val::ZERO, color));
        }
        None => {
            commands.entity(entity).try_remove::<Outline>();
        }
    }
}

/// Restyle LIVE themed buttons: on a theme change repaint every button;
/// otherwise paint only the just-spawned ones (`Added<ThemedButton>`, an
/// override that must defer past the deferred-spawn flush - hence a SYSTEM, not
/// an `Add` observer - per lesson mode-keyed-reconciler-just-spawned-override).
///
/// This is the ONLY thing that paints a button. [`button`] spawns an unpainted
/// shell, so there is one path from state to pixels instead of a factory that
/// guesses an idle face and a reconciler that corrects it - which is what used
/// to flash a phosphor button on the hardware look for a frame.
#[expect(
    clippy::type_complexity,
    reason = "one query term per button visual state"
)]
pub(super) fn reconcile_button_themes(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut q_button: Query<
        (
            Entity,
            Option<&ButtonVariant>,
            &Hovered,
            Has<InteractionDisabled>,
            Has<Pressed>,
            Has<Selected>,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Node,
            &Children,
        ),
        With<ThemedButton>,
    >,
    added: Query<Entity, Added<ThemedButton>>,
    mut q_label: LabelText,
    mut q_cursor: CursorText,
) {
    let restyle_all = theme.is_changed();
    let just_added: HashSet<Entity> = added.iter().collect();
    if !restyle_all && just_added.is_empty() {
        return;
    }

    for (
        entity,
        variant,
        hovered,
        disabled,
        pressed,
        selected,
        mut bg,
        mut border,
        mut node,
        children,
    ) in &mut q_button
    {
        if !restyle_all && !just_added.contains(&entity) {
            continue;
        }
        if children.is_empty() {
            continue;
        }
        let variant = variant.copied().unwrap_or_default();
        let state = ButtonState::resolve(disabled, pressed, selected, hovered.get());
        apply_paint(
            theme.button(table(variant), state),
            hovered.get() || selected,
            &theme,
            &mut commands,
            entity,
            &mut bg,
            &mut border,
            &mut node,
            children,
            &mut q_label,
            &mut q_cursor,
        );
    }
}

/// On a button activation, copy the activated button's `ButtonValue<T>` into
/// the `T` resource and move the `Selected` marker to it.
///
/// `Activate` (release over the button), not `Add, Pressed` (mouse-down), so a
/// valued button cancels like every other button in the UI: press, drag off,
/// release commits nothing.
pub fn button_on_setting<
    T: Resource + Component<Mutability = bevy::ecs::component::Mutable> + PartialEq + Clone,
>(
    event: On<Activate>,
    mut commands: Commands,
    // Each button carries its value as a `ButtonValue<T>` component (distinct from the T
    // resource, so a button never clobbers the resource), and clicking copies that value
    // into the `ResMut<T>` resource.
    selected: Option<Single<Entity, (With<ButtonValue<T>>, With<Selected>)>>,
    q_t: Query<(Entity, &ButtonValue<T>), (Without<Selected>, With<ThemedButton>)>,
    mut setting: ResMut<T>,
) {
    let Ok((entity, value)) = q_t.get(event.entity) else {
        return;
    };

    if *setting != value.0 {
        if let Some(previous) = selected {
            commands
                .entity(previous.into_inner())
                .try_remove::<Selected>();
        }
        commands.entity(entity).try_insert(Selected);
        *setting = value.0.clone();
    }
}

/// The sizes a [`ThemedButton`] comes in. Each fixes the height, the side
/// padding and the narrowest width; the label never wraps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSizeType {
    /// A [`CONTROL_H`] verb: [`VERB_PAD_X`] sides, at least [`VERB_MIN_W`].
    #[default]
    Control,
    /// A [`ROW_H`] verb that sits in a table row or beside an amount field:
    /// [`PAD_X`] sides, as narrow as its label.
    Row,
    /// One [`ROW_H`] option of a segmented control: no border of its own, the
    /// control's well draws the line.
    Segment,
    /// A [`MENU_H`] main-menu button. The main-menu screens only.
    Menu,
}

impl ButtonSizeType {
    /// The height and the label size.
    fn height_and_font(self) -> (f32, f32) {
        match self {
            Self::Control => (CONTROL_H, TEXT),
            Self::Row | Self::Segment => (ROW_H, TEXT),
            Self::Menu => (MENU_H, TEXT_MENU),
        }
    }

    /// The side padding and the narrowest width of a labelled button.
    fn pad_and_min_width(self) -> (f32, f32) {
        match self {
            Self::Control | Self::Menu => (VERB_PAD_X, VERB_MIN_W),
            Self::Row => (PAD_X, 0.0),
            Self::Segment => (VERB_PAD_X, 0.0),
        }
    }

    /// The border width: a segment draws none.
    fn border(self) -> f32 {
        match self {
            Self::Segment => 0.0,
            _ => BORDER_W,
        }
    }
}

/// The build recipe for a [`ThemedButton`]. Construct with
/// [`ButtonSpec::control`] (every tool surface) or [`ButtonSpec::menu`] (the
/// main-menu screens), then the chainable modifiers.
///
/// The size is one of [`ButtonSizeType`]; a button is as wide as its label
/// unless it asks to [`fill`](Self::fill) its row.
#[derive(Clone)]
pub struct ButtonSpec {
    /// The button label.
    pub text: String,
    /// Emphasis.
    pub variant: ButtonVariant,
    /// Left-aligned with a `> ` hover/selected cursor (menu/list style).
    pub block: bool,
    /// Optional trailing amber key-chip (`Enter`/`Esc`).
    pub key: Option<String>,
    /// Fill the row instead of fitting the label.
    pub fill: bool,
    /// The height, padding and narrowest width.
    pub size: ButtonSizeType,
    /// An icon before the label.
    pub icon: Option<Handle<Image>>,
    /// A [`CONTROL_H`] square around a one-glyph label.
    pub square: bool,
}

impl ButtonSpec {
    /// A [`CONTROL_H`] button: [`TEXT`] label, [`VERB_PAD_X`] sides, no
    /// margin, as wide as its label and at least [`VERB_MIN_W`].
    pub fn control(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            variant: ButtonVariant::Default,
            block: false,
            key: None,
            fill: false,
            size: ButtonSizeType::Control,
            icon: None,
            square: false,
        }
    }

    /// A [`CONTROL_H`] square verb whose label is one glyph, such as `<` or
    /// `>`: the size of an icon verb, with no side padding.
    pub fn glyph(glyph: impl Into<String>) -> Self {
        Self {
            square: true,
            ..Self::control(glyph)
        }
    }

    /// A [`MENU_H`] main-menu button. The main-menu screens only.
    pub fn menu(text: impl Into<String>) -> Self {
        Self {
            size: ButtonSizeType::Menu,
            ..Self::control(text)
        }
    }

    /// A [`ROW_H`] verb: Max beside an amount field, a verb in a table row.
    pub fn row(text: impl Into<String>) -> Self {
        Self {
            size: ButtonSizeType::Row,
            ..Self::control(text)
        }
    }

    /// Fill the row, e.g. an equal pair of verbs. The default fits the label.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Another size than [`ButtonSizeType::Control`].
    pub fn sized(mut self, size: ButtonSizeType) -> Self {
        self.size = size;
        self
    }

    /// Primary call-to-action.
    pub fn primary(mut self) -> Self {
        self.variant = ButtonVariant::Primary;
        self
    }

    /// Destructive action.
    pub fn danger(mut self) -> Self {
        self.variant = ButtonVariant::Danger;
        self
    }

    /// Go-ahead that commits a choice, such as an armed Confirm.
    pub fn nominal(mut self) -> Self {
        self.variant = ButtonVariant::Nominal;
        self
    }

    /// Border-only ghost.
    pub fn ghost(mut self) -> Self {
        self.variant = ButtonVariant::Ghost;
        self
    }

    /// Left-aligned block button with a `> ` cursor.
    pub fn block(mut self) -> Self {
        self.block = true;
        self
    }

    /// Trailing amber key-chip.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Reserve this button's space without drawing or adding a control.
    pub fn footprint(self) -> impl Bundle {
        (button_layout(self), Visibility::Hidden, Pickable::IGNORE)
    }

    /// An icon before the label. With an empty label the button is a
    /// [`CONTROL_H`] square.
    pub fn icon(mut self, icon: Handle<Image>) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// The side of a button's icon, in logical px.
const ICON_PX: f32 = 14.0;

/// The gap between a button's icon, label and key chip.
const LABEL_GAP: f32 = 6.0;

/// Build the button bundle from a [`ButtonSpec`]. Spawns the label span, plus an
/// optional icon, block cursor and key-chip, as children, UNPAINTED:
/// [`reconcile_button_themes`] paints it on the frame it appears, which is the
/// single path from state to pixels. A [`VerbGate`](super::VerbGate) on the
/// same entity hides or disables it.
///
/// An EMPTY `text` spawns no label span at all, which is how a caller that
/// spawns its own content (an icon) gets a button with nothing else in it.
pub fn button(spec: ButtonSpec) -> impl Bundle {
    let variant = spec.variant;
    (
        button_layout(spec),
        ThemedButton,
        variant,
        Button,
        Hovered::default(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
    )
}

/// The same intrinsic size for a button and its passive footprint.
fn button_layout(spec: ButtonSpec) -> impl Bundle {
    let ButtonSpec {
        text,
        block,
        key,
        fill,
        size,
        icon,
        square,
        ..
    } = spec;
    let (height, font_size) = size.height_and_font();
    let (pad_x, min_w) = size.pad_and_min_width();
    let justify = if block {
        JustifyContent::FlexStart
    } else {
        JustifyContent::Center
    };
    let (width, min_width, padding) = if text.is_empty() && !block {
        // An icon or caller-filled button: a square at least.
        (Val::Auto, px(height), UiRect::ZERO)
    } else if square {
        (px(height), px(height), UiRect::ZERO)
    } else {
        (
            if fill { percent(100) } else { Val::Auto },
            px(min_w),
            UiRect::axes(px(pad_x), px(0)),
        )
    };

    (
        Node {
            width,
            min_width,
            height: px(height),
            // A filled button in a full column shrinks nothing: only its
            // width gives.
            min_height: px(height),
            padding,
            // The border WIDTH is layout, so it is set here; its colour, the
            // fill and the radius are the theme's and land on the reconciler's
            // first pass.
            border: UiRect::all(px(size.border())),
            justify_content: justify,
            align_items: AlignItems::Center,
            column_gap: px(LABEL_GAP),
            // A fitted label never squeezes. Filled buttons sharing a row
            // shrink evenly from 100% each, so the row holds them.
            flex_shrink: if fill { 1.0 } else { 0.0 },
            ..default()
        },
        Children::spawn(SpawnWith(move |parent: &mut RelatedSpawner<ChildOf>| {
            if block {
                parent.spawn((
                    ButtonCursor,
                    UiText,
                    Text::new("> "),
                    TextFont {
                        font_size: FontSize::Px(font_size),
                        ..default()
                    },
                    TextColor(Color::NONE),
                ));
            }
            if let Some(icon) = icon {
                parent.spawn((
                    ImageNode::new(icon),
                    Node {
                        width: px(ICON_PX),
                        height: px(ICON_PX),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            // An EMPTY label spawns nothing, not an empty span: the button
            // lays its children out with a `column_gap`, so a zero-width span
            // would still push whatever the caller spawns inside off centre.
            // That is how an icon button (the settings keycap chips) says it
            // brings its own content.
            if !text.is_empty() {
                parent.spawn((
                    ButtonLabel,
                    UiText,
                    Text::new(text),
                    TextLayout::new(Justify::Left, LineBreak::NoWrap),
                    TextFont {
                        font_size: FontSize::Px(font_size),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    // No TextShadow. Bevy's `TextShadow` is a hard drop
                    // shadow (no blur), so its default 4px black offset ghosts
                    // the label on a bright/inverted fill instead of glowing.
                    // Crisp CLI text needs no shadow.
                ));
            }
            if let Some(key) = key {
                parent.spawn(key_chip(&key));
            }
        })),
    )
}

/// The trailing amber key-chip span (`Enter`/`Esc`): [`TAG_H`] high, its
/// legend at [`TEXT_LABEL`].
///
/// Public because a chip is how this UI draws A KEY, and buttons are not the
/// only surface that names one: the editor's menu rows and its key legend say
/// the same thing about the same keyboard, and a second drawing of a chip
/// would be a second answer to what a key looks like.
pub fn key_chip(text: &str) -> impl Bundle {
    (
        KeyChip,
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
            KeyChipLabel,
            UiText,
            Text::new(text.to_string()),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            TextFont {
                font_size: FontSize::Px(TEXT_LABEL),
                ..default()
            },
            TextColor(Color::NONE),
        )],
    )
}

/// Marks a [`key_chip`] so the theme reconciler paints it and repaints it live.
#[derive(Component)]
pub struct KeyChip;

/// Marks a [`key_chip`]'s legend span, so the reconciler recolours the legend
/// without reaching into whatever else a caller spawned beside it.
#[derive(Component)]
pub struct KeyChipLabel;

/// Paint keycap chips from the theme's `key_chip` role, on a theme change and
/// on spawn - the same two triggers every other family reconciles on.
pub(super) fn reconcile_key_chips(
    theme: Res<ActiveUiTheme>,
    mut q: Query<
        (
            Entity,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Node,
            &Children,
        ),
        With<KeyChip>,
    >,
    added: Query<Entity, Added<KeyChip>>,
    mut q_label: Query<&mut TextColor, With<KeyChipLabel>>,
) {
    let restyle_all = theme.is_changed();
    let just_added: HashSet<Entity> = added.iter().collect();
    if !restyle_all && just_added.is_empty() {
        return;
    }
    let paint = theme.key_chip();
    for (entity, mut bg, mut border, mut node, children) in &mut q {
        if !restyle_all && !just_added.contains(&entity) {
            continue;
        }
        *bg = paint.fill.base.into();
        border.set_all(paint.border);
        node.border_radius = BorderRadius::all(px(theme.metric(UiMetric::Radius)));
        for &child in children {
            if let Ok(mut tc) = q_label.get_mut(child) {
                *tc = TextColor(paint.text);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        theme::{HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
        widget::fixtures::{bg, hardware, has_gradient, phosphor, select, themed_app},
    };

    fn label_color(app: &mut App, entity: Entity) -> Color {
        let children: Vec<Entity> = app
            .world()
            .entity(entity)
            .get::<Children>()
            .unwrap()
            .iter()
            .collect();
        let mut q = app
            .world_mut()
            .query_filtered::<&TextColor, With<ButtonLabel>>();
        for child in children {
            if let Ok(tc) = q.get(app.world(), child) {
                return tc.0;
            }
        }
        panic!("a ButtonLabel span exists");
    }

    /// `base/phosphor` renders a button as a CLI element: a flat
    /// phosphor-tinted fill, a 1px phosphor border and NO bevel gradient or
    /// shadow - and selection INVERTS (solid phosphor fill, dark ink glyphs).
    /// Pins the authored state table so an edit that reintroduces a gradient on
    /// the terminal look (a bevelled button on glass) fails here.
    #[test]
    fn phosphor_button_states_render_cli_markers() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        let btn = app
            .world_mut()
            .spawn(button(ButtonSpec::control("Go")))
            .id();
        app.update();

        let theme = phosphor();
        assert_eq!(bg(&app, btn), theme.color_alpha(UiColorType::Text, 0.05));
        assert_eq!(
            app.world().entity(btn).get::<BorderColor>().unwrap().top,
            theme.color_alpha(UiColorType::Text, 0.4)
        );
        assert!(
            !has_gradient(&app, btn),
            "phosphor is a flat CLI element, not a bevel"
        );
        assert!(!app.world().entity(btn).contains::<BoxShadow>());
        assert_eq!(label_color(&mut app, btn), theme.color(UiColorType::Text));

        // Selected inverts: solid phosphor fill, ink glyphs.
        app.world_mut().entity_mut(btn).insert(Selected);
        app.update();
        assert_eq!(bg(&app, btn), theme.color(UiColorType::Text));
        assert_eq!(
            label_color(&mut app, btn),
            theme.color(UiColorType::TextInverse)
        );
        assert!(!has_gradient(&app, btn), "inverted phosphor is still flat");
    }

    /// `base/hardware` renders a button as a moulded control: a case-gradient
    /// face + a drop shadow + soft (7px) corners. Pins the bevel so an edit
    /// that drops the gradient (a flat button on the casing look) fails here.
    #[test]
    fn hardware_button_states_render_bevel() {
        let mut app = themed_app(HARDWARE_THEME_ID);
        let btn = app
            .world_mut()
            .spawn(button(ButtonSpec::control("Go")))
            .id();
        app.update();

        let theme = hardware();
        assert!(has_gradient(&app, btn), "hardware face is a gradient bevel");
        assert!(
            app.world().entity(btn).contains::<BoxShadow>(),
            "hardware has depth"
        );
        assert_eq!(
            app.world().entity(btn).get::<Node>().unwrap().border_radius,
            BorderRadius::all(px(theme.metric(UiMetric::Radius)))
        );

        // Selected -> amber gradient, inverted ink glyphs (still a bevel).
        app.world_mut().entity_mut(btn).insert(Selected);
        app.update();
        assert!(has_gradient(&app, btn));
        assert_eq!(
            label_color(&mut app, btn),
            theme.color(UiColorType::TextInverse)
        );
    }

    /// Moving the SELECTION restyles buttons ALREADY in the tree, and a button
    /// spawned on a frame with NO theme change is still painted for the current
    /// theme (the `Added<ThemedButton>` override). The second half FAILS with
    /// only the `theme.is_changed()` path wired, which is the whole point of the
    /// override (lesson mode-keyed-reconciler-just-spawned-override).
    #[test]
    fn theme_switch_restyles_spawned_widgets() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        let first = app
            .world_mut()
            .spawn(button(ButtonSpec::control("First")))
            .id();
        app.update();
        assert!(!has_gradient(&app, first), "phosphor: flat");

        select(&mut app, HARDWARE_THEME_ID);
        app.update();
        assert!(
            has_gradient(&app, first),
            "live button restyled to the hardware bevel"
        );

        // A button spawned now - a frame with NO theme change - must still be
        // painted hardware by the just-spawned override.
        let second = app
            .world_mut()
            .spawn(button(ButtonSpec::control("Second")))
            .id();
        app.update();
        assert!(
            has_gradient(&app, second),
            "just-spawned button painted for the current theme without a theme change"
        );
    }

    /// EVERY variant must give a press its own face, in BOTH base themes. Two
    /// bugs live here: a variant that reacts in one theme only (the hardware
    /// Danger face - the Exit button - collapsed hover and press into one
    /// paint), and a variant that reacts in NEITHER (`Ghost`, which
    /// `segmented_option` builds, so the Graphics-preset and theme rows had no
    /// press feedback at all). Parity alone would pass the second case, so
    /// assert both.
    ///
    /// Now a check on authored CONTENT rather than on code: it is the base
    /// themes' role tables that must keep pressed distinct from hovered.
    #[test]
    fn press_reads_differently_from_hover_in_both_base_themes() {
        // The visually load-bearing parts of a resolved state, comparable. The
        // gradient is compared by its STOPS, not its stop count: a variant that
        // reacts to press only through gradient colours must still read as
        // reacting.
        let face = |theme: &ActiveUiTheme, variant, state| {
            let p = theme.button(table(variant), state);
            (
                format!("{:?}", p.fill.base),
                format!("{:?}", p.text),
                format!("{:?}", p.fill.gradient),
                p.shadow.is_some(),
            )
        };
        let reacts_to_press = |theme: &ActiveUiTheme, variant| {
            face(theme, variant, ButtonState::Hovered) != face(theme, variant, ButtonState::Pressed)
        };

        let phosphor = phosphor();
        let hardware = hardware();
        for variant in [
            ButtonVariant::Default,
            ButtonVariant::Primary,
            ButtonVariant::Danger,
            ButtonVariant::Nominal,
            ButtonVariant::Ghost,
        ] {
            for theme in [&phosphor, &hardware] {
                assert!(
                    reacts_to_press(theme, variant),
                    "{variant:?} has no press feedback in {}",
                    theme.id()
                );
            }
            assert_eq!(
                reacts_to_press(&phosphor, variant),
                reacts_to_press(&hardware, variant),
                "{variant:?} gives press its own face in one base theme but not the other"
            );
        }
    }

    // `Resource` is component-backed in Bevy 0.19, so it also provides the
    // `Component` impl `button_on_setting` needs - deriving `Component` too would
    // conflict.
    #[derive(Resource, Clone, PartialEq, Eq, Debug, Default)]
    enum Choice {
        #[default]
        None,
        A,
        B,
    }

    /// Activating a `ThemedButton` carrying `ButtonValue<T>` copies that value
    /// into the `T` resource and marks it `Selected`, moving the marker off any
    /// prior selection. This is the exact path the editor's component cards (and
    /// the menu's tool buttons) rely on.
    #[test]
    fn activating_a_valued_button_sets_the_resource_and_selection() {
        let mut app = App::new();
        app.insert_resource(Choice::None);
        app.add_observer(button_on_setting::<Choice>);

        // Two buttons in the same group; give them a child so the (unrelated)
        // colour observer's `Children` guard is satisfied when it also fires.
        let a = app
            .world_mut()
            .spawn((ThemedButton, ButtonValue(Choice::A)))
            .id();
        let b = app
            .world_mut()
            .spawn((ThemedButton, ButtonValue(Choice::B)))
            .id();

        // flush: the observer moves `Selected` through `Commands`, and a bare
        // `World::trigger` outside a schedule leaves that queue unapplied.
        app.world_mut().trigger(Activate { entity: a });
        app.world_mut().flush();
        assert_eq!(*app.world().resource::<Choice>(), Choice::A);
        assert!(app.world().entity(a).contains::<Selected>());

        app.world_mut().trigger(Activate { entity: b });
        app.world_mut().flush();
        assert_eq!(*app.world().resource::<Choice>(), Choice::B);
        assert!(app.world().entity(b).contains::<Selected>());
        assert!(
            !app.world().entity(a).contains::<Selected>(),
            "the previous selection is cleared"
        );

        // CANCEL: mouse-down alone must commit nothing (press, drag off,
        // release). Only `Activate` - release over the button - commits.
        app.world_mut().entity_mut(a).insert(Pressed);
        app.world_mut().flush();
        assert_eq!(
            *app.world().resource::<Choice>(),
            Choice::B,
            "a bare press must not commit the setting"
        );
        assert!(!app.world().entity(a).contains::<Selected>());
    }
}
