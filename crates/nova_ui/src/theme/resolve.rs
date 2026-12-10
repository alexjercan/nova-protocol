//! Resolving an authored [`UiThemeConfig`] chain into the live
//! [`ActiveUiTheme`] the widgets paint from.
//!
//! Three things happen here, in order, and each one fails LOUDLY rather than
//! substituting a colour nobody chose:
//!
//! 1. the inheritance chain is walked from the selected theme to its root,
//!    rejecting an unknown parent and a cycle;
//! 2. each role is taken from the NEAREST ancestor that declares it, whole - a
//!    declared role replaces the inherited one completely, so no control is
//!    ever painted half in one look and half in another; and
//! 3. each palette colour is taken from the nearest theme that sets it, and
//!    every [`ThemeColor`] resolved against that palette, rejecting a colour
//!    no theme sets and a malformed hex. An unknown colour name never gets
//!    this far: [`UiColorType`] is closed, so the file fails to parse.
//!
//! A theme that survives all three paints every role in every state. That is
//! the contract [`ActiveUiTheme`] carries, and it is why the widget layer can
//! index a role without an `Option` in sight.

use bevy::prelude::*;

use super::config::{
    BadgeRole, ButtonRole, CheckMark, CheckboxPaint, CheckboxRole, ChipStatePaint, ColorValue,
    Effect, Fill, HeadPaint, RadialAnchor, RecipeRole, RowPaint, SliderMeter, SliderRole,
    StateChipRole, StatePaint, SurfacePaint, ThemeColor, ToggleRole, UiColorType, UiMetrics,
    UiThemeConfig,
};

/// A shared metric the screens ask for by meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiMetric {
    /// Control corner radius.
    Radius,
    /// Panel corner radius.
    PanelRadius,
}

/// Which button emphasis a paint table belongs to. Mirrors
/// [`ButtonVariant`](crate::widget::ButtonVariant), which is the component
/// side of the same choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeButton {
    /// The neutral button.
    Default,
    /// The call-to-action button.
    Primary,
    /// The destructive button.
    Danger,
    /// The go-ahead button.
    Nominal,
    /// The border-only button.
    Ghost,
}

/// Which of a button's six states is showing, in resolution precedence order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonState {
    /// Not interactive - outranks everything.
    Disabled,
    /// The active choice, held down.
    SelectedPressed,
    /// Held down.
    Pressed,
    /// The active choice of its group.
    Selected,
    /// Pointer over it.
    Hovered,
    /// Idle.
    Normal,
}

impl ButtonState {
    /// The state a button is in, resolved from its flags in precedence order.
    ///
    /// The one place that order is written down. The observers and the theme
    /// reconciler both come through here, so the two paths cannot disagree
    /// about what a pressed-and-selected-and-disabled button looks like.
    pub fn resolve(disabled: bool, pressed: bool, selected: bool, hovered: bool) -> Self {
        if disabled {
            ButtonState::Disabled
        } else if selected && pressed {
            ButtonState::SelectedPressed
        } else if pressed {
            ButtonState::Pressed
        } else if selected {
            ButtonState::Selected
        } else if hovered {
            ButtonState::Hovered
        } else {
            ButtonState::Normal
        }
    }
}

/// A resolved background: the flat colour, plus the gradient painted over it
/// when the theme authored one.
///
/// Both, not either: bevy paints a `BackgroundGradient` over a
/// `BackgroundColor`, and a control whose gradient is removed on a theme flip
/// must still have a colour underneath.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedFill {
    /// The flat background colour.
    pub base: Color,
    /// The gradient over it, or `None` for a flat face.
    pub gradient: Option<BackgroundGradient>,
}

/// A resolved control state: everything one widget needs to paint itself.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedState {
    /// The background.
    pub fill: ResolvedFill,
    /// The border colour.
    pub border: Color,
    /// The label colour.
    pub text: Color,
    /// The cast glow or shadow, or `None`.
    pub shadow: Option<BoxShadow>,
}

/// A resolved bordered surface.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedSurface {
    /// The background.
    pub fill: ResolvedFill,
    /// The border colour.
    pub border: Color,
    /// The cast glow or shadow, or `None`.
    pub shadow: Option<BoxShadow>,
    /// The corner radius, already defaulted to the theme's control radius.
    pub radius: f32,
}

/// A resolved panel header band.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedHead {
    /// The band's bottom border.
    pub border: Color,
    /// The header title.
    pub title: Color,
    /// The rule filling the row.
    pub rule: Color,
    /// The trailing tag chip's text.
    pub tag: Color,
    /// The trailing tag chip's frame.
    pub tag_border: Color,
}

/// A resolved list-row state.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedRow {
    /// The background.
    pub fill: ResolvedFill,
    /// The border colour.
    pub border: Color,
}

/// A resolved slider track.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedSlider {
    /// The well.
    pub surface: ResolvedSurface,
    /// How the value is shown.
    pub meter: SliderMeter,
    /// The lit part of the meter.
    pub lit: Color,
    /// The unlit part.
    pub unlit: Color,
}

/// A resolved status badge.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedBadge {
    /// Alpha applied to the family colour for the border.
    pub border_alpha: f32,
    /// Alpha applied to the family colour for the fill.
    pub fill_alpha: f32,
}

/// A resolved scrollbar.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedBar {
    /// The track.
    pub track: Color,
    /// The thumb.
    pub thumb: Color,
}

/// One resolved checkbox state: the box and its mark.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCheckState {
    /// The box's face.
    pub face: ResolvedFill,
    /// The box's frame.
    pub border: Color,
    /// What the box casts, or `None`.
    pub shadow: Option<BoxShadow>,
    /// The mark; alpha 0 draws none.
    pub mark: Color,
    /// What the mark casts, or `None`.
    pub mark_shadow: Option<BoxShadow>,
}

/// One resolved state-chip state.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedChipState {
    /// The pip.
    pub pip: Color,
    /// What the pip casts, or `None`.
    pub pip_shadow: Option<BoxShadow>,
    /// The word.
    pub word: Color,
}

/// A resolved state chip.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedStateChip {
    /// The pip's corner radius.
    pub pip_radius: f32,
    /// It works.
    pub working: ResolvedChipState,
    /// It waits.
    pub waiting: ResolvedChipState,
    /// It cannot go on.
    pub fault: ResolvedChipState,
    /// It follows something the player owns.
    pub nav: ResolvedChipState,
    /// It does nothing.
    pub off: ResolvedChipState,
}

/// A resolved icon button.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedIconButton {
    /// The glyph at rest.
    pub rest: Color,
    /// The glyph of a dead button.
    pub disabled: Color,
    /// The authored alpha of the lit colour under the pointer; pass it to
    /// [`ActiveUiTheme::color_alpha`].
    pub hover_fill_alpha: f32,
    /// The authored alpha of the lit colour while held.
    pub press_fill_alpha: f32,
    /// The corner radius.
    pub radius: f32,
}

/// A resolved plain-button ring.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedRing {
    /// Under the pointer.
    pub hover: Color,
    /// While held.
    pub press: Color,
}

/// A resolved radial progress ring.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedProgressRing {
    /// The filled band.
    pub color: Color,
    /// The band's width, in logical pixels.
    pub stroke: f32,
}

/// A resolved recipe card.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedRecipe {
    /// The card's well.
    pub card: ResolvedSurface,
    /// A need the player has.
    pub need: ResolvedSurface,
    /// A need the player is short of.
    pub need_short: ResolvedSurface,
    /// An out tile.
    pub out: ResolvedSurface,
    /// The waiting arrow line.
    pub arrow: Color,
    /// The run fill, and the head while running.
    pub arrow_run: Color,
    /// What the run fill casts, or `None`.
    pub arrow_run_shadow: Option<BoxShadow>,
    /// The waiting arrow head.
    pub arrow_head: Color,
    /// The gain bar's track.
    pub gain_track: Color,
    /// The share a part has.
    pub gain_base: Color,
    /// The share a repair adds.
    pub gain_add: Color,
}

/// The resolved pane rules.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedRules {
    /// Under a table head.
    pub table_head: Color,
    /// Over a block.
    pub block: Color,
    /// Between panel groups.
    pub divider: Color,
}

/// The resolved data table cell inks.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedTable {
    /// An empty or placeholder cell.
    pub dim: Color,
}

/// The live theme: a fully resolved, complete paint table.
///
/// Every accessor returns a value, never an `Option`, because a theme that
/// could not resolve one never became an `ActiveUiTheme` - [`resolve_theme`]
/// returned the naming error instead and the caller fell back. That is what
/// lets the widget layer read paint without a default in sight.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ActiveUiTheme {
    id: String,
    name: String,
    /// One colour per [`UiColorType`], indexed by its discriminant.
    colors: Vec<Color>,
    metrics: UiMetrics,
    button: ResolvedButtons,
    panel: ResolvedSurface,
    panel_head: ResolvedHead,
    list_row: ResolvedRows,
    segmented: ResolvedSurface,
    slider_track: ResolvedSlider,
    text_field: ResolvedField,
    checkbox: ResolvedCheckbox,
    toggle: ResolvedToggle,
    badge: ResolvedBadge,
    scroll_bar: ResolvedBar,
    key_chip: ResolvedState,
    separator: Color,
    state_chip: ResolvedStateChip,
    icon_button: ResolvedIconButton,
    ring: ResolvedRing,
    progress_ring: ResolvedProgressRing,
    recipe: ResolvedRecipe,
    rules: ResolvedRules,
    table: ResolvedTable,
    card: ResolvedSurface,
    preview: ResolvedSurface,
    meter_track_alpha: f32,
    scrim: Color,
}

#[derive(Debug, Clone, PartialEq)]
struct ResolvedButtons {
    default: [ResolvedState; 6],
    primary: [ResolvedState; 6],
    danger: [ResolvedState; 6],
    nominal: [ResolvedState; 6],
    ghost: [ResolvedState; 6],
}

#[derive(Debug, Clone, PartialEq)]
struct ResolvedRows {
    normal: ResolvedRow,
    hovered: ResolvedRow,
    selected: ResolvedRow,
}

#[derive(Debug, Clone, PartialEq)]
struct ResolvedField {
    normal: ResolvedState,
    hovered: ResolvedState,
    focused: ResolvedState,
    error: ResolvedState,
    placeholder: Color,
}

/// A resolved checkbox: the box's shape, its mark, and its four states.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCheckbox {
    /// The box's side.
    pub size: f32,
    /// The frame's width.
    pub border_width: f32,
    /// The box's corner radius.
    pub radius: f32,
    /// What draws inside the box.
    pub mark: CheckMark,
    off: ResolvedCheckState,
    off_hovered: ResolvedCheckState,
    on: ResolvedCheckState,
    on_hovered: ResolvedCheckState,
}

impl ResolvedCheckbox {
    /// One state's paint.
    pub fn state(&self, state: OnOff, hovered: bool) -> &ResolvedCheckState {
        match (state, hovered) {
            (OnOff::Off, false) => &self.off,
            (OnOff::Off, true) => &self.off_hovered,
            (OnOff::On, false) => &self.on,
            (OnOff::On, true) => &self.on_hovered,
        }
    }

    /// The side of a [`CheckMark::Square`] mark: the box less its frame and
    /// the inset on both sides. `None` for a glyph mark.
    pub fn square_side(&self) -> Option<f32> {
        match self.mark {
            CheckMark::Square { inset, .. } => Some(self.size - 2.0 * (self.border_width + inset)),
            CheckMark::Glyph { .. } => None,
        }
    }
}

/// A resolved toggle: the track's corner, the knob's, and its two states.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedToggle {
    /// The track's corner radius, already defaulted.
    pub radius: f32,
    /// The knob's corner radius.
    pub knob_radius: f32,
    off: ResolvedState,
    on: ResolvedState,
}

impl ResolvedToggle {
    /// One state's paint. Its `text` is the knob colour and its `shadow` the
    /// knob's glow.
    pub fn state(&self, state: OnOff) -> &ResolvedState {
        match state {
            OnOff::Off => &self.off,
            OnOff::On => &self.on,
        }
    }
}

/// Which state of an on/off control is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnOff {
    /// Unchecked / off.
    Off,
    /// Checked / on.
    On,
}

impl From<bool> for OnOff {
    fn from(on: bool) -> Self {
        if on {
            OnOff::On
        } else {
            OnOff::Off
        }
    }
}

/// Which state of a list row is showing. Selection outranks hover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    /// Idle.
    Normal,
    /// Pointer over it.
    Hovered,
    /// The active row.
    Selected,
}

impl RowState {
    /// The state a row is in, resolved from its flags in precedence order.
    pub fn resolve(selected: bool, hovered: bool) -> Self {
        if selected {
            RowState::Selected
        } else if hovered {
            RowState::Hovered
        } else {
            RowState::Normal
        }
    }
}

/// Which state of a text field is showing. Error outranks focus outranks hover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldState {
    /// Idle.
    Normal,
    /// Pointer over it.
    Hovered,
    /// Holding the caret.
    Focused,
    /// Holding an invalid value.
    Error,
}

impl FieldState {
    /// The state a field is in, resolved from its flags in precedence order.
    pub fn resolve(error: bool, focused: bool, hovered: bool) -> Self {
        if error {
            FieldState::Error
        } else if focused {
            FieldState::Focused
        } else if hovered {
            FieldState::Hovered
        } else {
            FieldState::Normal
        }
    }
}

impl ActiveUiTheme {
    /// The theme's stable id - what the setting persists.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The theme's display name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// One palette colour.
    pub fn color(&self, color: UiColorType) -> Color {
        self.colors[color as usize]
    }

    /// One semantic colour at an explicit alpha - the themed replacement for
    /// the retired `theme::PHOSPHOR.with_alpha(0.4)` idiom.
    pub fn color_alpha(&self, color: UiColorType, alpha: f32) -> Color {
        self.color(color).with_alpha(css_alpha(alpha))
    }

    /// One shared metric.
    pub fn metric(&self, metric: UiMetric) -> f32 {
        match metric {
            UiMetric::Radius => self.metrics.radius,
            UiMetric::PanelRadius => self.metrics.panel_radius,
        }
    }

    /// One button variant in one state.
    pub fn button(&self, variant: ThemeButton, state: ButtonState) -> &ResolvedState {
        let table = match variant {
            ThemeButton::Default => &self.button.default,
            ThemeButton::Primary => &self.button.primary,
            ThemeButton::Danger => &self.button.danger,
            ThemeButton::Nominal => &self.button.nominal,
            ThemeButton::Ghost => &self.button.ghost,
        };
        &table[state as usize]
    }

    /// The panel surface.
    pub fn panel(&self) -> &ResolvedSurface {
        &self.panel
    }

    /// The panel header band.
    pub fn panel_head(&self) -> &ResolvedHead {
        &self.panel_head
    }

    /// A list row in one state.
    pub fn list_row(&self, state: RowState) -> &ResolvedRow {
        match state {
            RowState::Normal => &self.list_row.normal,
            RowState::Hovered => &self.list_row.hovered,
            RowState::Selected => &self.list_row.selected,
        }
    }

    /// The segmented control's container.
    pub fn segmented(&self) -> &ResolvedSurface {
        &self.segmented
    }

    /// The slider track.
    pub fn slider_track(&self) -> &ResolvedSlider {
        &self.slider_track
    }

    /// A text field in one state.
    pub fn text_field(&self, state: FieldState) -> &ResolvedState {
        match state {
            FieldState::Normal => &self.text_field.normal,
            FieldState::Hovered => &self.text_field.hovered,
            FieldState::Focused => &self.text_field.focused,
            FieldState::Error => &self.text_field.error,
        }
    }

    /// The checkbox.
    pub fn checkbox(&self) -> &ResolvedCheckbox {
        &self.checkbox
    }

    /// The pill toggle.
    pub fn toggle(&self) -> &ResolvedToggle {
        &self.toggle
    }

    /// The status badge's chrome.
    pub fn badge(&self) -> &ResolvedBadge {
        &self.badge
    }

    /// The scrollbar.
    pub fn scroll_bar(&self) -> &ResolvedBar {
        &self.scroll_bar
    }

    /// The keycap chip.
    pub fn key_chip(&self) -> &ResolvedState {
        &self.key_chip
    }

    /// The rule drawn between sections.
    pub fn separator(&self) -> Color {
        self.separator
    }

    /// The hint an empty text field shows.
    pub fn text_field_placeholder(&self) -> Color {
        self.text_field.placeholder
    }

    /// The state chip.
    pub fn state_chip(&self) -> &ResolvedStateChip {
        &self.state_chip
    }

    /// The glyph-only icon button.
    pub fn icon_button(&self) -> &ResolvedIconButton {
        &self.icon_button
    }

    /// The ring on a plain button.
    pub fn ring(&self) -> &ResolvedRing {
        &self.ring
    }

    /// The radial progress ring.
    pub fn progress_ring(&self) -> &ResolvedProgressRing {
        &self.progress_ring
    }

    /// The recipe card.
    pub fn recipe(&self) -> &ResolvedRecipe {
        &self.recipe
    }

    /// The rules that split a pane.
    pub fn rules(&self) -> &ResolvedRules {
        &self.rules
    }

    /// A data table's cell inks.
    pub fn table(&self) -> &ResolvedTable {
        &self.table
    }

    /// An inspector or editor card.
    pub fn card(&self) -> &ResolvedSurface {
        &self.card
    }

    /// The square that frames a selection's icon.
    pub fn preview(&self) -> &ResolvedSurface {
        &self.preview
    }

    /// The alpha of a bar's measured colour on its empty track.
    pub fn meter_track_alpha(&self) -> f32 {
        self.meter_track_alpha
    }

    /// The wash behind an overlay.
    pub fn scrim(&self) -> Color {
        self.scrim
    }
}

impl Default for ActiveUiTheme {
    /// The BOOTSTRAP theme: base phosphor, resolved from the builders that also
    /// generate its RON.
    ///
    /// Here rather than behind an `Option` because the loading screen and the
    /// asset-failure screen draw BEFORE any content has loaded - the earliest
    /// UI cannot wait on the merge that publishes `GameUiThemes`. The builders
    /// are the one definition, so the bootstrap and the base mod's
    /// `base/phosphor` are the same theme by construction, not by two lists
    /// somebody keeps in step.
    fn default() -> Self {
        resolve_theme(
            super::config::PHOSPHOR_THEME_ID,
            &[super::base::phosphor_theme()],
        )
        .expect("the built-in phosphor theme resolves")
    }
}

/// Why a theme could not be resolved, named so a player-visible diagnostic and
/// a content-lint finding can carry the same sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeIssue {
    /// The theme id the problem is about.
    pub theme: String,
    /// What is wrong, in the authoring vocabulary.
    pub message: String,
}

impl std::fmt::Display for ThemeIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ui theme '{}': {}", self.theme, self.message)
    }
}

fn issue(theme: &str, message: impl Into<String>) -> ThemeIssue {
    ThemeIssue {
        theme: theme.to_string(),
        message: message.into(),
    }
}

/// The ancestry of `id`, nearest first, ending at its root.
///
/// Rejects an unknown id, an unknown parent and a cycle by name. The depth cap
/// is the theme count: a chain longer than that has revisited something, and
/// the visited set catches it first - the cap is the belt to that braces.
fn chain<'a>(id: &str, themes: &'a [UiThemeConfig]) -> Result<Vec<&'a UiThemeConfig>, ThemeIssue> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out: Vec<&UiThemeConfig> = Vec::new();
    let mut cursor = id.to_string();
    loop {
        let Some(config) = themes.iter().find(|t| t.id == cursor) else {
            return Err(if out.is_empty() {
                issue(&cursor, "no theme with this id is registered")
            } else {
                issue(
                    &out[out.len() - 1].id,
                    format!("inherits from unknown theme '{cursor}'"),
                )
            });
        };
        if seen.contains(&config.id.as_str()) {
            return Err(issue(
                &config.id,
                format!("inheritance cycle: {} -> {}", seen.join(" -> "), config.id),
            ));
        }
        seen.push(&config.id);
        out.push(config);
        match &config.inherit {
            Some(parent) => cursor = parent.clone(),
            None => return Ok(out),
        }
    }
}

/// Resolve one theme id against the registered set.
///
/// The whole gate: chain, role completeness, palette completeness, then every
/// colour. An `Err` names one problem in the authoring vocabulary; the caller
/// logs it and falls back rather than painting something nobody authored.
pub fn resolve_theme(id: &str, themes: &[UiThemeConfig]) -> Result<ActiveUiTheme, ThemeIssue> {
    let chain = chain(id, themes)?;
    let head = chain[0];

    // Each colour comes from the nearest theme in the chain that sets it.
    let mut colors = Vec::with_capacity(UiColorType::ALL.len());
    for &color in UiColorType::ALL {
        let name = color.name();
        let Some(hex) = chain.iter().find_map(|config| config.palette.get(color)) else {
            return Err(issue(
                id,
                format!("no theme in the inheritance chain sets the palette colour '{name}'"),
            ));
        };
        colors.push(parse_hex(id, name, hex)?);
    }

    let metrics = *chain
        .iter()
        .find_map(|c| c.metrics.as_ref())
        .ok_or_else(|| issue(id, "no theme in the inheritance chain declares metrics"))?;

    let ctx = Ctx {
        id,
        colors: &colors,
        metrics,
    };

    // Each role comes from the nearest ancestor that declares it, whole.
    macro_rules! role {
        ($field:ident) => {
            chain
                .iter()
                .find_map(|c| c.roles.$field.as_ref())
                .ok_or_else(|| {
                    issue(
                        id,
                        concat!(
                            "no theme in the inheritance chain declares the role '",
                            stringify!($field),
                            "'"
                        ),
                    )
                })?
        };
    }

    let theme = ActiveUiTheme {
        id: head.id.clone(),
        name: head.name.clone(),
        colors: colors.clone(),
        metrics,
        button: ResolvedButtons {
            default: ctx.button(role!(button))?,
            primary: ctx.button(role!(button_primary))?,
            danger: ctx.button(role!(button_danger))?,
            nominal: ctx.button(role!(button_nominal))?,
            ghost: ctx.button(role!(button_ghost))?,
        },
        panel: ctx.surface(role!(panel), metrics.panel_radius)?,
        panel_head: ctx.head(role!(panel_head))?,
        list_row: {
            let row = role!(list_row);
            ResolvedRows {
                normal: ctx.row(&row.normal)?,
                hovered: ctx.row(&row.hovered)?,
                selected: ctx.row(&row.selected)?,
            }
        },
        segmented: ctx.surface(role!(segmented), metrics.radius)?,
        slider_track: ctx.slider(role!(slider_track))?,
        text_field: {
            let field = role!(text_field);
            ResolvedField {
                normal: ctx.state(&field.normal)?,
                hovered: ctx.state(&field.hovered)?,
                focused: ctx.state(&field.focused)?,
                error: ctx.state(&field.error)?,
                placeholder: ctx.color(&field.placeholder)?,
            }
        },
        checkbox: ctx.checkbox(role!(checkbox))?,
        toggle: ctx.toggle(role!(toggle))?,
        badge: ctx.badge(role!(badge)),
        scroll_bar: {
            let bar = role!(scroll_bar);
            ResolvedBar {
                track: ctx.color(&bar.track)?,
                thumb: ctx.color(&bar.thumb)?,
            }
        },
        key_chip: ctx.state(role!(key_chip))?,
        separator: ctx.color(role!(separator))?,
        state_chip: ctx.state_chip(role!(state_chip))?,
        icon_button: {
            let role = role!(icon_button);
            ResolvedIconButton {
                rest: ctx.color(&role.rest)?,
                disabled: ctx.color(&role.disabled)?,
                hover_fill_alpha: role.hover_fill_alpha,
                press_fill_alpha: role.press_fill_alpha,
                radius: role.radius,
            }
        },
        ring: {
            let role = role!(ring);
            ResolvedRing {
                hover: ctx.color(&role.hover)?,
                press: ctx.color(&role.press)?,
            }
        },
        progress_ring: {
            let role = role!(progress_ring);
            if !(role.stroke.is_finite() && role.stroke > 0.0) {
                return Err(issue(id, "role 'progress_ring': stroke must be above 0"));
            }
            ResolvedProgressRing {
                color: ctx.color(&role.color)?,
                stroke: role.stroke,
            }
        },
        recipe: ctx.recipe(role!(recipe))?,
        rules: {
            let role = role!(rules);
            ResolvedRules {
                table_head: ctx.color(&role.table_head)?,
                block: ctx.color(&role.block)?,
                divider: ctx.color(&role.divider)?,
            }
        },
        table: ResolvedTable {
            dim: ctx.color(&role!(table).dim)?,
        },
        card: ctx.surface(&role!(card).card, metrics.radius)?,
        preview: ctx.surface(&role!(card).preview, metrics.radius)?,
        meter_track_alpha: role!(meter).track_alpha,
        scrim: ctx.color(role!(scrim))?,
    };
    Ok(theme)
}

/// Every problem with one registered theme, for the content lint.
///
/// [`resolve_theme`] stops at the FIRST problem because a half-resolved theme
/// cannot paint anything; the lint wants the whole list, so it resolves and
/// reports what it got. One finding per theme is enough to refuse it, and the
/// author fixes them one at a time anyway.
pub fn lint_theme(config: &UiThemeConfig, registered: &[UiThemeConfig]) -> Vec<ThemeIssue> {
    match resolve_theme(&config.id, registered) {
        Ok(theme) => disabled_issues(&theme),
        Err(issue) => vec![issue],
    }
}

/// The most a disabled legend's coverage may be, as a share of the idle
/// legend's.
const DISABLED_LEGEND_SHARE: f32 = 0.5;

/// The authored CSS coverage of a resolved alpha: the inverse of
/// [`css_alpha`]. The share is judged on what the author wrote and the page
/// shows, not on the linear alpha Bevy draws with, which [`css_alpha`] pulls
/// far below the authored value: a 0.63 legend resolves near 0.36 and read
/// as live on the hardware look.
fn css_coverage(alpha: f32) -> f32 {
    if alpha <= 0.0 || alpha >= 1.0 {
        return alpha;
    }
    bevy::color::Srgba::gamma_function_inverse(alpha)
}

/// Every button table whose disabled face could pass for a live one: its
/// legend must be at most [`DISABLED_LEGEND_SHARE`] of the idle legend's
/// coverage, and its face flat - no gradient and no cast shadow. A gated
/// verb says nothing else, so its paint is the whole message. The icon
/// button's disabled glyph is judged too, by [`icon_disabled_issue`].
fn disabled_issues(theme: &ActiveUiTheme) -> Vec<ThemeIssue> {
    [
        (ThemeButton::Default, "button"),
        (ThemeButton::Primary, "button_primary"),
        (ThemeButton::Danger, "button_danger"),
        (ThemeButton::Nominal, "button_nominal"),
        (ThemeButton::Ghost, "button_ghost"),
    ]
    .into_iter()
    .filter_map(|(table, role)| {
        let normal = theme.button(table, ButtonState::Normal);
        let disabled = theme.button(table, ButtonState::Disabled);
        let dim = css_coverage(disabled.text.alpha())
            <= css_coverage(normal.text.alpha()) * DISABLED_LEGEND_SHARE;
        let flat = disabled.fill.gradient.is_none() && disabled.shadow.is_none();
        (!dim || !flat).then(|| {
            issue(
                theme.id(),
                format!(
                    "role '{role}': the disabled state must read as dead - a legend coverage \
                     at most {DISABLED_LEGEND_SHARE} of the normal legend's, no gradient and no \
                     shadow"
                ),
            )
        })
    })
    .chain(icon_disabled_issue(theme))
    .collect()
}

/// The coverage a disabled icon glyph may have, as a share of its rest
/// glyph's. A glyph is a thin stroke, so it needs more than a button legend
/// to stay visible: a check at 0.4 of the muted ink drew about 10 levels over
/// a hardware row and vanished. Above the top it reads as a live one.
const ICON_DISABLED_SHARE: std::ops::RangeInclusive<f32> = 0.5..=0.7;

/// The icon button's disabled glyph, if it cannot read as dead yet visible:
/// it must be the rest glyph's colour at a coverage in
/// [`ICON_DISABLED_SHARE`] of the rest glyph's.
fn icon_disabled_issue(theme: &ActiveUiTheme) -> Option<ThemeIssue> {
    let role = theme.icon_button();
    let (rest, dead) = (role.rest.to_srgba(), role.disabled.to_srgba());
    let same_ink = rest.with_alpha(1.0) == dead.with_alpha(1.0);
    let share = css_coverage(dead.alpha) / css_coverage(rest.alpha);
    (!same_ink || !ICON_DISABLED_SHARE.contains(&share)).then(|| {
        issue(
            theme.id(),
            format!(
                "role 'icon_button': the disabled glyph must be the rest glyph's colour at {} \
                 to {} of its coverage, so it reads as dead and stays visible",
                ICON_DISABLED_SHARE.start(),
                ICON_DISABLED_SHARE.end()
            ),
        )
    })
}

/// The smallest side a square check mark may have, in logical px: below it the
/// mark is a speck that reads as dirt on the box, not as checked.
const MIN_CHECK_MARK: f32 = 2.0;

/// Why a checkbox's shape cannot draw, or `None`. A box with no room for its
/// mark, or a corner wider than half the box, is an authoring error that
/// would otherwise paint as a blank or a blob.
/// What is wrong with a slider meter's shape, if anything: a block meter needs
/// a block and a gap of at least 0; a fill's `min_width` must be at least 0.
fn slider_meter_issue(meter: SliderMeter) -> Option<String> {
    match meter {
        SliderMeter::Blocks { segments, gap } => (segments == 0 || !gap.is_finite() || gap < 0.0)
            .then(|| "a block meter needs at least 1 segment and a gap of at least 0".to_string()),
        SliderMeter::Fill { min_width } => (!min_width.is_finite() || min_width < 0.0)
            .then(|| format!("the fill's min_width {min_width} must be at least 0")),
    }
}

fn checkbox_shape_issue(role: &CheckboxRole) -> Option<String> {
    let finite = [role.size, role.border_width, role.radius]
        .into_iter()
        .all(f32::is_finite);
    if !finite || role.size <= 0.0 || role.border_width < 0.0 || role.radius < 0.0 {
        return Some("size must be above 0, border_width and radius at least 0".to_string());
    }
    if role.radius > role.size / 2.0 {
        return Some(format!(
            "radius {} is more than half the box ({})",
            role.radius, role.size
        ));
    }
    match &role.mark {
        CheckMark::Square { inset, radius } => {
            let side = role.size - 2.0 * (role.border_width + inset);
            if !inset.is_finite() || *inset < 0.0 || !radius.is_finite() || *radius < 0.0 {
                return Some("the square mark's inset and radius must be at least 0".to_string());
            }
            (side < MIN_CHECK_MARK).then(|| {
                format!(
                    "the square mark is {side} px: the frame and inset leave less than \
                     {MIN_CHECK_MARK} px of a {} px box",
                    role.size
                )
            })
        }
        CheckMark::Glyph { glyph, size } => (glyph.is_empty() || !size.is_finite() || *size <= 0.0)
            .then(|| "the glyph mark needs a character and a size above 0".to_string()),
    }
}

/// Converts an authored alpha to the alpha Bevy UI must draw with.
///
/// Theme alphas are CSS coverage: the design page blends in sRGB, and the
/// game must look like it. Bevy UI blends in linear light, so a 0.05 wash over
/// near-black draws several times brighter than the page. Passing the alpha
/// through the sRGB-to-linear curve puts the blended result back on the CSS
/// value for the dark panels the themes paint on. Opaque and clear stay exact.
pub fn css_alpha(alpha: f32) -> f32 {
    if alpha <= 0.0 || alpha >= 1.0 {
        return alpha;
    }
    bevy::color::Srgba::gamma_function(alpha)
}

/// Converts an authored blur to the blur Bevy UI must draw with.
///
/// Theme blurs are CSS `box-shadow` blur radii, as the design page writes
/// them. CSS draws a blur radius `b` as a Gaussian of standard deviation
/// `b / 2`; Bevy's `BoxShadow` takes the standard deviation itself. Passing
/// the CSS number through drew every glow and drop shadow twice as wide as
/// the page, a halo that read as bloom round lit buttons and their neighbours.
pub fn css_blur(blur: f32) -> f32 {
    blur / 2.0
}

/// The resolved palette + metrics one theme resolves its colours against.
struct Ctx<'a> {
    id: &'a str,
    colors: &'a [Color],
    metrics: UiMetrics,
}

impl Ctx<'_> {
    fn color(&self, color: &ThemeColor) -> Result<Color, ThemeIssue> {
        let rgb = match &color.value {
            ColorValue::Variable(color) => self.colors[*color as usize],
            ColorValue::Literal(hex) => parse_hex(self.id, "literal", hex)?,
        };
        Ok(rgb.with_alpha(css_alpha(color.alpha)))
    }

    fn fill(&self, fill: &Fill) -> Result<ResolvedFill, ThemeIssue> {
        match fill {
            Fill::Solid(color) => Ok(ResolvedFill {
                base: self.color(color)?,
                gradient: None,
            }),
            Fill::Linear {
                base,
                degrees,
                stops,
            } => {
                let stops = self.stops(stops)?;
                Ok(ResolvedFill {
                    base: self.color(base)?,
                    gradient: Some(BackgroundGradient(vec![LinearGradient::degrees(
                        *degrees,
                        stops
                            .into_iter()
                            .map(|(c, p)| ColorStop::percent(c, p))
                            .collect(),
                    )
                    .into()])),
                })
            }
            Fill::Radial {
                base,
                anchor,
                stops,
            } => {
                let stops = self.stops(stops)?;
                Ok(ResolvedFill {
                    base: self.color(base)?,
                    gradient: Some(BackgroundGradient(vec![Gradient::from(
                        RadialGradient::new(
                            match anchor {
                                RadialAnchor::Top => UiPosition::TOP,
                                RadialAnchor::Center => UiPosition::CENTER,
                            },
                            RadialGradientShape::FarthestSide,
                            stops
                                .into_iter()
                                .map(|(c, p)| ColorStop::percent(c, p))
                                .collect(),
                        ),
                    )])),
                })
            }
        }
    }

    fn stops(&self, stops: &[super::config::Stop]) -> Result<Vec<(Color, f32)>, ThemeIssue> {
        if stops.len() < 2 {
            return Err(issue(self.id, "a gradient needs at least two stops"));
        }
        stops
            .iter()
            .map(|stop| Ok((self.color(&stop.color)?, stop.percent)))
            .collect()
    }

    fn shadow(&self, effect: Option<&Effect>) -> Result<Option<BoxShadow>, ThemeIssue> {
        effect
            .map(|e| {
                Ok(BoxShadow::new(
                    self.color(&e.color)?,
                    Val::ZERO,
                    Val::Px(e.offset_y),
                    Val::ZERO,
                    Val::Px(css_blur(e.blur)),
                ))
            })
            .transpose()
    }

    fn state(&self, paint: &StatePaint) -> Result<ResolvedState, ThemeIssue> {
        Ok(ResolvedState {
            fill: self.fill(&paint.fill)?,
            border: self.color(&paint.border)?,
            text: self.color(&paint.text)?,
            shadow: self.shadow(paint.effect.as_ref())?,
        })
    }

    fn button(&self, role: &ButtonRole) -> Result<[ResolvedState; 6], ThemeIssue> {
        // Indexed by `ButtonState as usize`, so the array order IS the
        // precedence order the enum declares.
        Ok([
            self.state(&role.disabled)?,
            self.state(&role.selected_pressed)?,
            self.state(&role.pressed)?,
            self.state(&role.selected)?,
            self.state(&role.hovered)?,
            self.state(&role.normal)?,
        ])
    }

    fn surface(
        &self,
        paint: &SurfacePaint,
        fallback_radius: f32,
    ) -> Result<ResolvedSurface, ThemeIssue> {
        Ok(ResolvedSurface {
            fill: self.fill(&paint.fill)?,
            border: self.color(&paint.border)?,
            shadow: self.shadow(paint.effect.as_ref())?,
            radius: paint.radius.unwrap_or(fallback_radius),
        })
    }

    fn head(&self, paint: &HeadPaint) -> Result<ResolvedHead, ThemeIssue> {
        Ok(ResolvedHead {
            border: self.color(&paint.border)?,
            title: self.color(&paint.title)?,
            rule: self.color(&paint.rule)?,
            tag: self.color(&paint.tag)?,
            tag_border: self.color(&paint.tag_border)?,
        })
    }

    fn row(&self, paint: &RowPaint) -> Result<ResolvedRow, ThemeIssue> {
        Ok(ResolvedRow {
            fill: self.fill(&paint.fill)?,
            border: self.color(&paint.border)?,
        })
    }

    fn slider(&self, role: &SliderRole) -> Result<ResolvedSlider, ThemeIssue> {
        slider_meter_issue(role.meter).map_or(Ok(()), |message| {
            Err(issue(self.id, format!("role 'slider_track': {message}")))
        })?;
        Ok(ResolvedSlider {
            surface: self.surface(&role.surface, self.metrics.radius)?,
            meter: role.meter,
            lit: self.color(&role.lit)?,
            unlit: self.color(&role.unlit)?,
        })
    }

    fn checkbox(&self, role: &CheckboxRole) -> Result<ResolvedCheckbox, ThemeIssue> {
        checkbox_shape_issue(role).map_or(Ok(()), |message| {
            Err(issue(self.id, format!("role 'checkbox': {message}")))
        })?;
        let resolved = ResolvedCheckbox {
            size: role.size,
            border_width: role.border_width,
            radius: role.radius,
            mark: role.mark.clone(),
            off: self.check_state(&role.off)?,
            off_hovered: self.check_state(&role.off_hovered)?,
            on: self.check_state(&role.on)?,
            on_hovered: self.check_state(&role.on_hovered)?,
        };
        for (on, off, name) in [
            (&resolved.on, &resolved.off, "on"),
            (&resolved.on_hovered, &resolved.off_hovered, "on_hovered"),
        ] {
            if on.mark.alpha() <= 0.0 || on.mark == off.mark {
                return Err(issue(
                    self.id,
                    format!(
                        "role 'checkbox': the '{name}' mark must be visible and differ from \
                         the unchecked mark, or a checked box reads unchecked"
                    ),
                ));
            }
        }
        Ok(resolved)
    }

    fn check_state(&self, paint: &CheckboxPaint) -> Result<ResolvedCheckState, ThemeIssue> {
        Ok(ResolvedCheckState {
            face: self.fill(&paint.face)?,
            border: self.color(&paint.border)?,
            shadow: self.shadow(paint.effect.as_ref())?,
            mark: self.color(&paint.mark)?,
            mark_shadow: self.shadow(paint.mark_effect.as_ref())?,
        })
    }

    fn chip_state(&self, paint: &ChipStatePaint) -> Result<ResolvedChipState, ThemeIssue> {
        Ok(ResolvedChipState {
            pip: self.color(&paint.pip)?,
            pip_shadow: self.shadow(paint.pip_effect.as_ref())?,
            word: self.color(&paint.word)?,
        })
    }

    fn state_chip(&self, role: &StateChipRole) -> Result<ResolvedStateChip, ThemeIssue> {
        Ok(ResolvedStateChip {
            pip_radius: role.pip_radius,
            working: self.chip_state(&role.working)?,
            waiting: self.chip_state(&role.waiting)?,
            fault: self.chip_state(&role.fault)?,
            nav: self.chip_state(&role.nav)?,
            off: self.chip_state(&role.off)?,
        })
    }

    fn recipe(&self, role: &RecipeRole) -> Result<ResolvedRecipe, ThemeIssue> {
        let radius = self.metrics.radius;
        Ok(ResolvedRecipe {
            card: self.surface(&role.card, radius)?,
            need: self.surface(&role.need, radius)?,
            need_short: self.surface(&role.need_short, radius)?,
            out: self.surface(&role.out, radius)?,
            arrow: self.color(&role.arrow)?,
            arrow_run: self.color(&role.arrow_run)?,
            arrow_run_shadow: self.shadow(role.arrow_run_effect.as_ref())?,
            arrow_head: self.color(&role.arrow_head)?,
            gain_track: self.color(&role.gain_track)?,
            gain_base: self.color(&role.gain_base)?,
            gain_add: self.color(&role.gain_add)?,
        })
    }

    fn toggle(&self, role: &ToggleRole) -> Result<ResolvedToggle, ThemeIssue> {
        Ok(ResolvedToggle {
            radius: role.radius.unwrap_or(self.metrics.radius),
            knob_radius: role.knob_radius,
            off: self.state(&role.off)?,
            on: self.state(&role.on)?,
        })
    }

    fn badge(&self, role: &BadgeRole) -> ResolvedBadge {
        ResolvedBadge {
            border_alpha: role.border_alpha,
            fill_alpha: role.fill_alpha,
        }
    }
}

/// Parse a six-digit `#rrggbb`. Anything else is an error by name, because a
/// mistyped colour that silently became black is a bug a player reports as
/// "the menu went dark".
fn parse_hex(theme: &str, name: &str, hex: &str) -> Result<Color, ThemeIssue> {
    let body = hex.strip_prefix('#').ok_or_else(|| {
        issue(
            theme,
            format!("colour '{name}' is '{hex}'; expected a six-digit #rrggbb"),
        )
    })?;
    if body.len() != 6 || !body.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(issue(
            theme,
            format!("colour '{name}' is '{hex}'; expected a six-digit #rrggbb"),
        ));
    }
    let byte = |at: usize| u8::from_str_radix(&body[at..at + 2], 16).unwrap_or(0);
    Ok(Color::srgb_u8(byte(0), byte(2), byte(4)))
}
