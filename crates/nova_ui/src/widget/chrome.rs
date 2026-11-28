//! Small chrome: section headers, separators, colour swatches,
//! checkboxes and pill toggles.
//!
//! Every factory here spawns UNPAINTED and carries a marker, and every marker
//! has a reconciler below. That is what makes a theme flip reach chrome that is
//! already on screen: before, this whole module read the current look ONCE at
//! spawn, so a header or a toggle kept its old colours until its
//! screen was next rebuilt.
//!
//! The on/off controls ([`checkbox`], [`toggle`]) keep their state in their own
//! marker, so a caller flips the control by writing the component and the
//! reconciler owns the paint - there is no second "restyle it in place" path to
//! keep in step.

use bevy::{
    ecs::relationship::RelatedSpawner, picking::hover::Hovered, platform::collections::HashSet,
    prelude::*, text::TextColor,
};

use super::{metrics::GAP, CellInkType, UiText};
use crate::theme::{
    ActiveUiTheme, CheckMark, OnOff, ResolvedCheckbox, UiColorType, UiMetric, BORDER_W,
};

/// Marks a text span whose colour is a theme colour, so it re-tints live.
///
/// The general case for chrome text that is not a button label or a panel head:
/// a section header, a row legend, a readout. `alpha` multiplies the theme
/// colour, so "label at 60%" needs no palette entry of its own.
#[derive(Component, Debug, Clone, Copy)]
pub struct ThemedText {
    /// Which theme colour the span takes.
    pub color: UiColorType,
    /// Alpha applied to it.
    pub alpha: f32,
}

impl ThemedText {
    /// A span at the theme colour's own alpha.
    pub fn new(color: UiColorType) -> Self {
        Self { color, alpha: 1.0 }
    }

    /// A span at a fraction of the theme colour.
    pub fn alpha(color: UiColorType, alpha: f32) -> Self {
        Self { color, alpha }
    }
}

/// Re-tint [`ThemedText`] spans on a theme change and on spawn. A table cell
/// text ([`CellInkType`]) is skipped: its table paints it.
pub(super) fn reconcile_themed_text(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(Entity, &ThemedText, &mut TextColor), Without<CellInkType>>,
    changed: Query<Entity, Changed<ThemedText>>,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    for (entity, themed, mut color) in &mut q {
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        *color = TextColor(theme.color_alpha(themed.color, themed.alpha));
    }
}

/// Marks a span whose `TextShadow` is a theme colour, so the glow under it
/// follows the theme the ink above it already does.
///
/// Separate from [`ThemedText`] because the two are independent: the menu
/// title is body-coloured ink over a primary-coloured bloom.
#[derive(Component, Debug, Clone, Copy)]
pub struct ThemedTextShadow {
    /// Which theme colour the shadow takes.
    pub color: UiColorType,
    /// Alpha applied to it.
    pub alpha: f32,
}

impl ThemedTextShadow {
    /// A shadow at the theme colour's own alpha.
    pub fn new(color: UiColorType) -> Self {
        Self { color, alpha: 1.0 }
    }

    /// A shadow at a fraction of the theme colour.
    pub fn alpha(color: UiColorType, alpha: f32) -> Self {
        Self { color, alpha }
    }
}

/// Re-tint [`ThemedTextShadow`] glows on a theme change and on spawn. The
/// shadow's OFFSET is the caller's - only its colour is the theme's.
pub(super) fn reconcile_themed_text_shadows(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(Entity, &ThemedTextShadow, &mut TextShadow)>,
    changed: Query<Entity, Changed<ThemedTextShadow>>,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    for (entity, themed, mut shadow) in &mut q {
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        shadow.color = theme.color_alpha(themed.color, themed.alpha);
    }
}

/// Marks an [`ImageNode`] whose TINT is a theme colour, so a picture that is
/// chrome - a keycap, a glyph sheet - dims and lights with the rest of it.
///
/// Art that carries its own colour wears no marker: this is for the white-on-
/// transparent sheets the UI tints, never for an illustration.
#[derive(Component, Debug, Clone, Copy)]
pub struct ThemedImageTint {
    /// Which theme colour the picture is tinted with.
    pub color: UiColorType,
    /// Alpha applied to it.
    pub alpha: f32,
}

impl ThemedImageTint {
    /// A picture at the theme colour's own alpha.
    pub fn new(color: UiColorType) -> Self {
        Self { color, alpha: 1.0 }
    }

    /// A picture at a fraction of the theme colour.
    pub fn alpha(color: UiColorType, alpha: f32) -> Self {
        Self { color, alpha }
    }
}

/// Re-tint [`ThemedImageTint`] pictures on a theme change and on spawn.
pub(super) fn reconcile_themed_images(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(Entity, &ThemedImageTint, &mut ImageNode)>,
    changed: Query<Entity, Changed<ThemedImageTint>>,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    for (entity, themed, mut image) in &mut q {
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        image.color = theme.color_alpha(themed.color, themed.alpha);
    }
}

/// Marks a node whose BACKGROUND is a theme colour, so it repaints live.
///
/// The general case for a surface that is not one of the widget families above:
/// a screen backdrop, a card, a readout well. Pair it with `BackgroundColor`.
#[derive(Component, Debug, Clone, Copy)]
pub struct ThemedFill {
    /// Which theme colour the surface takes.
    pub color: UiColorType,
    /// Alpha applied to it.
    pub alpha: f32,
}

impl ThemedFill {
    /// A surface at the theme colour's own alpha.
    pub fn new(color: UiColorType) -> Self {
        Self { color, alpha: 1.0 }
    }

    /// A surface at a fraction of the theme colour.
    pub fn alpha(color: UiColorType, alpha: f32) -> Self {
        Self { color, alpha }
    }
}

/// Marks a node whose BORDER is a theme colour, so it repaints live. Pair it
/// with `BorderColor`.
#[derive(Component, Debug, Clone, Copy)]
pub struct ThemedBorder {
    /// Which theme colour the border takes.
    pub color: UiColorType,
    /// Alpha applied to it.
    pub alpha: f32,
}

impl ThemedBorder {
    /// A border at the theme colour's own alpha.
    pub fn new(color: UiColorType) -> Self {
        Self { color, alpha: 1.0 }
    }

    /// A border at a fraction of the theme colour.
    pub fn alpha(color: UiColorType, alpha: f32) -> Self {
        Self { color, alpha }
    }
}

/// Marks a node whose CORNER RADIUS is a theme metric, so it follows a look
/// that rounds its corners differently. This is how a hand-built box gets the
/// themed corner: never write a radius literal on a box, square or round.
///
/// [`reconcile_themed_nodes`] writes `Node::border_radius` when the marker
/// lands and on every theme change. A system that later replaces the WHOLE
/// `Node` drops the corner until the next theme change, so such a system sets
/// the corner from `theme.metric(..)` itself.
#[derive(Component, Debug, Clone, Copy)]
pub struct ThemedRadius(pub UiMetric);

impl ThemedRadius {
    /// The control radius - buttons, chips, wells.
    pub fn control() -> Self {
        Self(UiMetric::Radius)
    }

    /// The panel radius - cards and modals.
    pub fn panel() -> Self {
        Self(UiMetric::PanelRadius)
    }
}

/// Paint [`ThemedFill`], [`ThemedBorder`] and [`ThemedRadius`] nodes on a theme
/// change and whenever their marker is written.
///
/// One system for the three because they land on the same entities and a node
/// that takes two of them should take them in one pass, not in whichever order
/// three systems happened to be registered.
#[expect(
    clippy::type_complexity,
    reason = "three optional paint markers against three optional targets"
)]
pub(super) fn reconcile_themed_nodes(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(
        Entity,
        Option<&ThemedFill>,
        Option<&ThemedBorder>,
        Option<&ThemedRadius>,
        Option<&mut BackgroundColor>,
        Option<&mut BorderColor>,
        Option<&mut Node>,
    )>,
    changed: Query<
        Entity,
        Or<(
            Changed<ThemedFill>,
            Changed<ThemedBorder>,
            Changed<ThemedRadius>,
        )>,
    >,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    for (entity, fill, border, radius, bg, border_color, node) in &mut q {
        if fill.is_none() && border.is_none() && radius.is_none() {
            continue;
        }
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        if let (Some(fill), Some(mut bg)) = (fill, bg) {
            *bg = theme.color_alpha(fill.color, fill.alpha).into();
        }
        if let (Some(border), Some(mut border_color)) = (border, border_color) {
            border_color.set_all(theme.color_alpha(border.color, border.alpha));
        }
        if let (Some(radius), Some(mut node)) = (radius, node) {
            node.border_radius = BorderRadius::all(px(theme.metric(radius.0)));
        }
    }
}

/// A whole theme surface a hand-built box wears: its face, frame, glow and
/// corner come from one theme role, so a look that moulds a card or lights a
/// tile reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiSurfaceType {
    /// An inspector or editor card.
    Card,
    /// The frame round a selection's icon or picture: the preview square
    /// and the image well.
    Preview,
    /// The recipe card's well.
    RecipeCard,
    /// A need the player has.
    RecipeNeed,
    /// A need the player is short of.
    RecipeNeedShort,
    /// What a recipe makes.
    RecipeOut,
}

/// Marks a node painted as a [`UiSurfaceType`]. Pair it with
/// `BackgroundColor` and `BorderColor`; the node's border WIDTH stays the
/// caller's.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemedSurface(pub UiSurfaceType);

/// A single theme colour a role names for one job: a rule, a line, a wash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiPaintType {
    /// The rule under a table head.
    TableHeadRule,
    /// The rule over a block.
    BlockRule,
    /// The rule between panel groups.
    Divider,
    /// The recipe arrow's line.
    RecipeArrow,
    /// The recipe arrow's run fill, and its head while it runs.
    RecipeArrowRun,
    /// The recipe arrow's head while it waits.
    RecipeArrowHead,
    /// A gain bar's track.
    GainTrack,
    /// The share of a gain bar a part has.
    GainBase,
    /// The share of a gain bar a repair adds.
    GainAdd,
    /// The wash behind an overlay.
    Scrim,
}

impl UiPaintType {
    /// This job's colour in `theme`.
    pub fn color(self, theme: &ActiveUiTheme) -> Color {
        let recipe = theme.recipe();
        match self {
            Self::TableHeadRule => theme.rules().table_head,
            Self::BlockRule => theme.rules().block,
            Self::Divider => theme.rules().divider,
            Self::RecipeArrow => recipe.arrow,
            Self::RecipeArrowRun => recipe.arrow_run,
            Self::RecipeArrowHead => recipe.arrow_head,
            Self::GainTrack => recipe.gain_track,
            Self::GainBase => recipe.gain_base,
            Self::GainAdd => recipe.gain_add,
            Self::Scrim => theme.scrim(),
        }
    }
}

/// Marks a node whose BACKGROUND is a [`UiPaintType`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemedRoleFill(pub UiPaintType);

/// Marks a node whose BORDER is a [`UiPaintType`].
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemedRoleBorder(pub UiPaintType);

/// The theme's wash behind a modal or overlay: what it covers dims, the same
/// on every screen.
pub fn scrim() -> impl Bundle {
    (
        BackgroundColor(Color::NONE),
        ThemedRoleFill(UiPaintType::Scrim),
    )
}

/// Marks a bar's empty track: its measured colour at the theme's meter track
/// alpha.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemedMeterTrack(pub UiColorType);

/// Paint [`ThemedSurface`], [`ThemedRoleFill`], [`ThemedRoleBorder`] and
/// [`ThemedMeterTrack`] nodes on a theme change and whenever their marker is
/// written.
#[expect(
    clippy::type_complexity,
    reason = "three optional role markers against their paint targets"
)]
pub(super) fn reconcile_role_paint(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut q: Query<(
        Entity,
        Option<&ThemedSurface>,
        Option<&ThemedRoleFill>,
        Option<&ThemedRoleBorder>,
        Option<&ThemedMeterTrack>,
        &mut Node,
        &mut BackgroundColor,
        Option<&mut BorderColor>,
    )>,
    changed: Query<
        Entity,
        Or<(
            Changed<ThemedSurface>,
            Changed<ThemedRoleFill>,
            Changed<ThemedRoleBorder>,
            Changed<ThemedMeterTrack>,
        )>,
    >,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    for (entity, surface, fill, border, track, mut node, mut bg, border_color) in &mut q {
        if surface.is_none() && fill.is_none() && border.is_none() && track.is_none() {
            continue;
        }
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        if let Some(surface) = surface {
            let paint = match surface.0 {
                UiSurfaceType::Card => theme.card(),
                UiSurfaceType::Preview => theme.preview(),
                UiSurfaceType::RecipeCard => &theme.recipe().card,
                UiSurfaceType::RecipeNeed => &theme.recipe().need,
                UiSurfaceType::RecipeNeedShort => &theme.recipe().need_short,
                UiSurfaceType::RecipeOut => &theme.recipe().out,
            };
            *bg = paint.fill.base.into();
            if let Some(mut border_color) = border_color {
                border_color.set_all(paint.border);
            }
            node.border_radius = BorderRadius::all(px(paint.radius));
            set_decor(
                &mut commands,
                entity,
                paint.fill.gradient.as_ref(),
                paint.shadow.as_ref(),
            );
            continue;
        }
        if let Some(fill) = fill {
            *bg = fill.0.color(&theme).into();
        }
        if let Some(track) = track {
            *bg = theme.color_alpha(track.0, theme.meter_track_alpha()).into();
        }
        if let (Some(border), Some(mut border_color)) = (border, border_color) {
            border_color.set_all(border.0.color(&theme));
        }
    }
}

/// A small uppercase section header (e.g. "COMPONENTS"). No TextShadow: a hard
/// drop shadow makes the header feel floaty; a header should read as imprinted
/// on the surface, not hovering over it.
pub fn panel_header(text: &str) -> impl Bundle {
    (
        UiText,
        ThemedText::new(UiColorType::Text),
        Text::new(text.to_uppercase()),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::NONE),
        Node {
            margin: UiRect::bottom(px(GAP)),
            ..default()
        },
    )
}

/// Marks a rule drawn in the theme's separator tone, and says WHICH channel of
/// the node carries it.
///
/// Explicit, because `Node` requires a `BackgroundColor`: an entity that means
/// to draw the rule as a border still has a background for a "paint whichever
/// channel exists" reconciler to find, and painting it washes the whole node in
/// the separator tone. That is what turned the details pane beside every list
/// into a flat green slab under the hardware look.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemedSeparator {
    /// The node's own background - a node that IS the rule ([`separator`]).
    Rule,
    /// The node's borders - a pane that draws the rule as one of its edges
    /// (the details pane beside a list).
    Edge,
}

/// A thin horizontal separator rule.
pub fn separator() -> impl Bundle {
    (
        ThemedSeparator::Rule,
        Node {
            width: percent(100),
            height: px(BORDER_W),
            // An overfull column must not shrink the rule away: the nodes
            // under it would move up by its height.
            min_height: px(BORDER_W),
            margin: UiRect::vertical(px(GAP)),
            ..default()
        },
        BackgroundColor(Color::NONE),
    )
}

/// Paint separator rules on a theme change and on spawn.
pub(super) fn reconcile_separators(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(
        Entity,
        &ThemedSeparator,
        Option<&mut BackgroundColor>,
        Option<&mut BorderColor>,
    )>,
    added: Query<Entity, Added<ThemedSeparator>>,
) {
    let restyle_all = theme.is_changed();
    let just_added: HashSet<Entity> = added.iter().collect();
    if !restyle_all && just_added.is_empty() {
        return;
    }
    let rule = theme.separator();
    for (entity, channel, bg, border) in &mut q {
        if !restyle_all && !just_added.contains(&entity) {
            continue;
        }
        match channel {
            ThemedSeparator::Rule => {
                if let Some(mut bg) = bg {
                    *bg = rule.into();
                }
            }
            ThemedSeparator::Edge => {
                if let Some(mut border) = border {
                    border.set_all(rule);
                }
            }
        }
    }
}

/// Marks a [`checkbox`], carrying whether it is checked.
///
/// Flip the box by writing this component; the reconciler repaints it. There
/// is no separate "recolour it in place" helper, because two paint paths for
/// one control is how they drift.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemedCheckbox(pub bool);

/// Marks the mark inside a checkbox: a square or a glyph, as the theme's
/// [`CheckMark`](crate::theme::CheckMark) says.
#[derive(Component)]
pub(super) struct CheckboxMark;

/// A checkbox. Its whole look is the theme's checkbox role: the box's side,
/// frame, corners, the shape of its mark and the paint of each state. Put its
/// label beside it, [`GAP_S`](super::metrics::GAP_S) plus two px away, in a
/// row. Add `Hovered` to light the hover state: a box a pointer can click
/// wears it already, with its `Button`.
pub fn checkbox(on: bool) -> impl Bundle {
    (
        ThemedCheckbox(on),
        Node {
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        children![(
            CheckboxMark,
            UiText,
            Text::new(""),
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
            TextFont::default(),
            TextColor(Color::NONE),
            Node::default(),
            BackgroundColor(Color::NONE),
            Pickable::IGNORE,
        )],
    )
}

/// The glyph a menu row draws as its check mark: `x` when checked, empty
/// otherwise. A row that lists toggles draws the mark as text beside its
/// label, with no box.
pub fn checkbox_glyph(on: bool) -> &'static str {
    if on {
        "x"
    } else {
        ""
    }
}

/// Put `gradient` and `shadow` on `entity`, or take them off. `try_`: a
/// control can go with its screen in the same flush.
pub(super) fn set_decor(
    commands: &mut Commands,
    entity: Entity,
    gradient: Option<&BackgroundGradient>,
    shadow: Option<&BoxShadow>,
) {
    let mut ent = commands.entity(entity);
    match gradient {
        Some(gradient) => {
            ent.try_insert(gradient.clone());
        }
        None => {
            ent.try_remove::<BackgroundGradient>();
        }
    }
    match shadow {
        Some(shadow) => {
            ent.try_insert(shadow.clone());
        }
        None => {
            ent.try_remove::<BoxShadow>();
        }
    }
}

/// The mark node of a checkbox in `paint`'s shape.
fn checkbox_mark_node(paint: &ResolvedCheckbox) -> Node {
    match (&paint.mark, paint.square_side()) {
        (CheckMark::Square { radius, .. }, Some(side)) => Node {
            width: px(side),
            height: px(side),
            border_radius: BorderRadius::all(px(*radius)),
            ..default()
        },
        _ => Node::default(),
    }
}

/// Paint checkboxes on a theme change, when their state is written, and
/// when the pointer comes or goes: the box's shape and face, the frame, and
/// the mark in the theme's shape.
#[expect(
    clippy::type_complexity,
    reason = "a box and its mark, each with paint and shape"
)]
pub(super) fn reconcile_checkboxes(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut q: Query<(
        Entity,
        &ThemedCheckbox,
        Option<&Hovered>,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    changed: Query<
        Entity,
        Or<(
            Changed<ThemedCheckbox>,
            (Changed<Hovered>, With<ThemedCheckbox>),
        )>,
    >,
    mut q_mark: Query<
        (
            Entity,
            &mut Node,
            &mut BackgroundColor,
            &mut Text,
            &mut TextFont,
            &mut TextColor,
        ),
        (With<CheckboxMark>, Without<ThemedCheckbox>),
    >,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    let paint = theme.checkbox();
    for (entity, checkbox, hovered, mut node, mut bg, mut border, children) in &mut q {
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        let state = paint.state(OnOff::from(checkbox.0), hovered.is_some_and(Hovered::get));
        node.width = px(paint.size);
        node.height = px(paint.size);
        node.border = UiRect::all(px(paint.border_width));
        node.border_radius = BorderRadius::all(px(paint.radius));
        *bg = state.face.base.into();
        border.set_all(state.border);
        set_decor(
            &mut commands,
            entity,
            state.face.gradient.as_ref(),
            state.shadow.as_ref(),
        );
        for &child in children {
            let Ok((mark, mut mark_node, mut fill, mut text, mut font, mut ink)) =
                q_mark.get_mut(child)
            else {
                continue;
            };
            *mark_node = checkbox_mark_node(paint);
            match &paint.mark {
                CheckMark::Square { .. } => {
                    *fill = state.mark.into();
                    text.0.clear();
                    *ink = TextColor(Color::NONE);
                }
                CheckMark::Glyph { glyph, size } => {
                    *fill = Color::NONE.into();
                    if text.0 != *glyph {
                        text.0.clone_from(glyph);
                    }
                    font.font_size = FontSize::Px(*size);
                    *ink = TextColor(state.mark);
                }
            }
            set_decor(&mut commands, mark, None, state.mark_shadow.as_ref());
        }
    }
}

/// Marks a colour [`swatch`], whose BORDER is the theme's and whose fill is the
/// colour being shown.
#[derive(Component)]
pub struct ThemedSwatch;

/// A 22px block of one colour, for a row that edits a colour.
///
/// `None` - text that is not a colour yet, because it is half typed - paints
/// the empty case rather than black: a swatch showing a colour nobody chose
/// would be a lie, and black is a colour somebody might have.
pub fn swatch(colour: Option<Color>) -> impl Bundle {
    (
        ThemedSwatch,
        Node {
            width: px(22),
            height: px(22),
            flex_shrink: 0.0,
            border: UiRect::all(px(BORDER_W)),
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(colour.unwrap_or(Color::NONE)),
    )
}

/// Paint swatch BORDERS on a theme change and on spawn. The fill is the caller's
/// colour and is never touched - that is the whole content of the widget.
pub(super) fn reconcile_swatches(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(Entity, &mut Node, &mut BorderColor), With<ThemedSwatch>>,
    added: Query<Entity, Added<ThemedSwatch>>,
) {
    let restyle_all = theme.is_changed();
    let just_added: HashSet<Entity> = added.iter().collect();
    if !restyle_all && just_added.is_empty() {
        return;
    }
    // A swatch is a well that shows a value, as a field is: it wears the idle
    // field's frame.
    let border = theme.text_field(crate::theme::FieldState::Normal).border;
    let radius = theme.metric(UiMetric::Radius);
    for (entity, mut node, mut border_color) in &mut q {
        if !restyle_all && !just_added.contains(&entity) {
            continue;
        }
        node.border_radius = BorderRadius::all(px(radius));
        border_color.set_all(border);
    }
}

/// Marks a [`toggle`], carrying whether it is on. Write the component to flip
/// it; the reconciler moves and repaints the knob.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemedToggle(pub bool);

/// Marks a toggle's sliding knob.
#[derive(Component)]
pub(super) struct ToggleKnob;

/// A pill toggle switch: a 44x22 track with a sliding knob. Off: the knob sits
/// left, muted. On: it slides right and the track lights. Not a
/// `ThemedButton` - toggles carry their own click handler.
pub fn toggle(on: bool) -> impl Bundle {
    (
        ThemedToggle(on),
        Node {
            width: px(44),
            height: px(22),
            flex_shrink: 0.0,
            border: UiRect::all(px(BORDER_W)),
            align_items: AlignItems::Center,
            padding: UiRect::all(px(2)),
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        Children::spawn(SpawnWith(move |parent: &mut RelatedSpawner<ChildOf>| {
            parent.spawn((
                ToggleKnob,
                Node {
                    width: px(16),
                    height: px(16),
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ));
        })),
    )
}

/// Paint toggles on a theme change and whenever their state is written: the
/// track, the knob's tone and corner, the knob's glow, and which end it sits at.
pub(super) fn reconcile_toggles(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut q: Query<(
        Entity,
        &ThemedToggle,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
        &Children,
    )>,
    changed: Query<Entity, Changed<ThemedToggle>>,
    mut q_knob: Query<(&mut Node, &mut BackgroundColor), (With<ToggleKnob>, Without<ThemedToggle>)>,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    let paint = theme.toggle();
    for (entity, toggle, mut node, mut bg, mut border, children) in &mut q {
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        let state = paint.state(OnOff::from(toggle.0));
        node.border_radius = BorderRadius::all(px(paint.radius));
        node.justify_content = if toggle.0 {
            JustifyContent::FlexEnd
        } else {
            JustifyContent::FlexStart
        };
        *bg = state.fill.base.into();
        border.set_all(state.border);
        for &child in children {
            let Ok((mut knob_node, mut knob_bg)) = q_knob.get_mut(child) else {
                continue;
            };
            knob_node.border_radius = BorderRadius::all(px(paint.knob_radius));
            // The state's TEXT tone is the knob and its EFFECT is the knob's
            // glow: a toggle has no legend, so the label slot carries the one
            // mark it does have.
            *knob_bg = state.text.into();
            // `try_*`: a toggle can be despawned the same frame this deferred
            // command is queued (a state teardown).
            let mut knob = commands.entity(child);
            match &state.shadow {
                Some(shadow) => {
                    knob.try_insert(shadow.clone());
                }
                None => {
                    knob.try_remove::<BoxShadow>();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        theme::{HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
        widget::fixtures::{bg, hardware, phosphor, select, themed_app},
    };

    fn mark_of(app: &mut App, entity: Entity) -> Color {
        let child = app.world().entity(entity).get::<Children>().unwrap()[0];
        app.world()
            .entity(child)
            .get::<BackgroundColor>()
            .unwrap()
            .0
    }

    /// Writing [`ThemedCheckbox`] is the only way to flip a box: the reconciler
    /// owns the frame and the mark together, so a caller cannot set one and
    /// forget the other.
    #[test]
    fn writing_the_checkbox_state_lights_its_mark() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        let box_e = app.world_mut().spawn(checkbox(false)).id();
        app.update();
        assert_eq!(
            mark_of(&mut app, box_e).alpha(),
            0.0,
            "an unchecked phosphor box draws no mark"
        );

        *app.world_mut()
            .entity_mut(box_e)
            .get_mut::<ThemedCheckbox>()
            .unwrap() = ThemedCheckbox(true);
        app.update();
        assert_eq!(
            mark_of(&mut app, box_e),
            phosphor().checkbox().state(OnOff::On, false).mark,
            "the mark filled"
        );
        assert_eq!(
            bg(&app, box_e),
            phosphor().checkbox().state(OnOff::On, false).face.base,
            "and the box took the checked face"
        );
    }

    /// Chrome re-themes LIVE. Every widget here used to read the look once at
    /// spawn, so a header, a separator and a toggle kept their old colours
    /// until the screen was rebuilt.
    #[test]
    fn chrome_repaints_on_a_theme_change() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        let rule = app.world_mut().spawn(separator()).id();
        let switch = app.world_mut().spawn(toggle(true)).id();
        app.update();
        assert_eq!(bg(&app, rule), phosphor().separator());

        select(&mut app, HARDWARE_THEME_ID);
        app.update();
        assert_eq!(bg(&app, rule), hardware().separator());
        assert_eq!(
            app.world()
                .entity(switch)
                .get::<Node>()
                .unwrap()
                .border_radius
                .top_left,
            CornerRadius::from(px(hardware().toggle().radius)),
            "the toggle took the hardware pill corner"
        );
    }
}

#[cfg(test)]
mod separator_tests {
    use super::*;
    use crate::{
        screen::details_pane,
        theme::HARDWARE_THEME_ID,
        widget::fixtures::{bg, hardware, themed_app},
    };

    /// A pane that draws the rule as one of its EDGES keeps its face unpainted.
    ///
    /// `Node` requires a `BackgroundColor`, so a reconciler that painted
    /// whichever channel it found painted this one too - and washed the whole
    /// details pane beside every list in the separator tone. On the hardware
    /// look that was a flat green slab where the mod and lesson previews go.
    #[test]
    fn a_pane_takes_the_rule_on_its_border_and_not_on_its_face() {
        let mut app = themed_app(HARDWARE_THEME_ID);
        let pane = app.world_mut().spawn(details_pane()).id();
        app.update();

        assert_eq!(
            bg(&app, pane),
            Color::NONE,
            "the details pane painted its whole face in the separator tone"
        );
        let border = app.world().entity(pane).get::<BorderColor>().unwrap();
        assert_eq!(border.left, hardware().separator(), "the pane's own rule");
    }

    /// A node that IS the rule still takes it on its face.
    #[test]
    fn a_rule_takes_the_separator_tone_on_its_face() {
        let mut app = themed_app(HARDWARE_THEME_ID);
        let rule = app.world_mut().spawn(separator()).id();
        app.update();
        assert_eq!(bg(&app, rule), hardware().separator());
    }
}
