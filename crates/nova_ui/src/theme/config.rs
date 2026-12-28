//! The authored UI-theme format: the serde types a `ContentDeclarationType::UiTheme` item
//! carries.
//!
//! A theme is DATA - a palette of named colour variables, three metrics, and a
//! table of semantic ROLES that name the paint of every player-facing control
//! in every state it has. Nothing here touches bevy: resolution into live
//! bevy `Color`s, gradients and shadows is [`super::resolve`]'s job, so a theme can
//! be parsed, linted and diffed by the offline content tools with no renderer.
//!
//! # What a theme may say
//!
//! Foreground, background and border colour; corner radius; solid and
//! gradient fills; glow and drop shadows; and the paint of every interaction
//! state a role requires. Some roles additionally carry SHAPE, because the
//! shipped looks differ there and the difference is the look:
//! [`SliderRole::meter`] picks the block meter or the solid fill, and
//! [`CheckboxRole`] owns the whole box - its side, frame width, corners and
//! the shape of its mark - and [`ProgressRingRole`] sets the ring's band width
//! inside the ring's fixed size.
//!
//! Otherwise a theme may NOT say where anything goes or how big it is: no
//! position, padding, gap, flex/grid, z order, visibility, pointer behaviour
//! or font size. Those are structure, and structure is the screen's
//! (`crate::widget::metrics`), so two themes lay a screen out to the same
//! rects. A checkbox is the one control whose box a theme sizes; a row lays it
//! out by its own height, not by the box's.
//!
//! # The palette
//!
//! Every theme names its colours from ONE fixed set, [`UiColorType`], held in
//! a [`UiPalette`]. A role, a screen and the editor all ask for a colour by
//! that job name, so two themes differ only in the values they set, never in
//! the names they offer. An unknown name fails when the file is parsed.
//!
//! # Inheritance
//!
//! `inherit: None` marks a ROOT theme, which must define every role and set
//! every palette colour. `inherit: Some("base/phosphor")` marks a derived
//! theme: the palette colours it does not set and the roles it omits come
//! from its parent. A role it DOES declare replaces the inherited one
//! COMPLETELY - individual interaction states are never inherited, so a theme
//! can never leave a control half-painted in two looks.

use bevy::reflect::Reflect;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The stable id of the phosphor terminal theme the base mod ships - the
/// shipped default, and the theme a missing or broken selection falls back to.
pub const PHOSPHOR_THEME_ID: &str = "base/phosphor";

/// The stable id of the light-3D hardware casing theme the base mod ships.
pub const HARDWARE_THEME_ID: &str = "base/hardware";

/// One authored UI theme: identity, what it inherits, its palette, its metrics
/// and its role table.
///
/// Registered by id into `GameUiThemes` exactly like any other content kind, so
/// a mod ships a look by declaring a new id and restyles a base one by
/// declaring its id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Reflect)]
#[serde(deny_unknown_fields)]
pub struct UiThemeConfig {
    /// Stable id - the overlay key, the persisted setting's value, and what
    /// [`inherit`](Self::inherit) names. Conventionally `<mod>/<name>`.
    pub id: String,
    /// Display name for the Settings row.
    pub name: String,
    /// The theme this one derives from, or `None` for a root theme. A root
    /// theme must be complete; a derived theme inherits every role it omits.
    pub inherit: Option<String>,
    /// The colours a [`ColorValue::Variable`] resolves through. A root theme
    /// sets every one; a derived theme sets the ones it changes.
    #[serde(default)]
    pub palette: UiPalette,
    /// The two corner radii, or `None` to inherit the parent's whole. A root
    /// theme must carry them.
    pub metrics: Option<UiMetrics>,
    /// The per-control paint tables.
    #[serde(default)]
    #[reflect(ignore)]
    pub roles: UiRoles,
}

/// The two shared corner radii every screen's chrome is drawn with.
///
/// Not per-role: these are what a corner MEANS in a theme. A role that needs
/// its own radius carries one (see [`SurfacePaint::radius`]). Radius is paint:
/// it rounds a box without moving it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Reflect)]
#[serde(deny_unknown_fields)]
pub struct UiMetrics {
    /// Control corner radius (phosphor is square at 0, hardware a small 2).
    pub radius: f32,
    /// Panel corner radius (both base themes use their control radius, so a
    /// panel and its controls share one corner).
    pub panel_radius: f32,
}

/// A colour: a palette variable or a literal, at an alpha.
///
/// The wrapper's `alpha` OVERWRITES the source's rather than multiplying it, so
/// the same variable at `0.12` reads the same whichever theme defines it.
/// Transparent paint is alpha `0.0`, never a missing colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeColor {
    /// Where the RGB comes from.
    pub value: ColorValue,
    /// Opacity `0.0..=1.0`. An `f32` with a serde default of `1.0` rather than
    /// an `Option`: an opaque colour is the common case, and an absent alpha
    /// has one meaning, not two.
    #[serde(default = "opaque")]
    pub alpha: f32,
}

fn opaque() -> f32 {
    1.0
}

impl ThemeColor {
    /// A palette colour at full opacity.
    pub fn var(color: UiColorType) -> Self {
        Self {
            value: ColorValue::Variable(color),
            alpha: 1.0,
        }
    }

    /// A palette colour at an explicit alpha.
    pub fn var_alpha(color: UiColorType, alpha: f32) -> Self {
        Self {
            value: ColorValue::Variable(color),
            alpha,
        }
    }

    /// A six-digit `#rrggbb` literal at full opacity.
    pub fn literal(hex: &str) -> Self {
        Self {
            value: ColorValue::Literal(hex.to_string()),
            alpha: 1.0,
        }
    }

    /// A six-digit `#rrggbb` literal at an explicit alpha.
    pub fn literal_alpha(hex: &str, alpha: f32) -> Self {
        Self {
            value: ColorValue::Literal(hex.to_string()),
            alpha,
        }
    }
}

/// Where a [`ThemeColor`]'s RGB comes from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ColorValue {
    /// A colour of the theme's palette, or of the nearest ancestor that sets
    /// it. The set is closed, so an unknown name fails at parse.
    Variable(UiColorType),
    /// A six-digit `#rrggbb` literal. For a one-off tone no other role shares;
    /// anything reused belongs in the palette.
    Literal(String),
}

/// Declares [`UiColorType`] and [`UiPalette`] from one list, so the enum a
/// role names and the struct a theme sets can never disagree.
macro_rules! ui_palette {
    ($($(#[doc = $doc:literal])* $field:ident => $variant:ident,)*) => {
        /// One colour of the fixed UI palette, named by its job.
        ///
        /// Every theme offers the same set. Screens paint through it
        /// ([`ActiveUiTheme::color`](super::ActiveUiTheme::color)) and role
        /// tables name it ([`ColorValue::Variable`]). The authored name is the
        /// snake_case [`name`](Self::name).
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Reflect,
        )]
        #[serde(rename_all = "snake_case")]
        pub enum UiColorType {
            $($(#[doc = $doc])* $variant,)*
        }

        impl UiColorType {
            /// Every palette colour, in the order the palette lists them.
            pub const ALL: &'static [UiColorType] = &[$(UiColorType::$variant,)*];

            /// The authored name: the [`UiPalette`] field and the
            /// `Variable(...)` word.
            pub fn name(self) -> &'static str {
                match self {
                    $(UiColorType::$variant => stringify!($field),)*
                }
            }

            /// The colour an authored name stands for.
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|color| color.name() == name)
            }
        }

        /// A theme's palette: one `#rrggbb` per [`UiColorType`].
        ///
        /// A field left out takes the parent's colour, so a root theme must
        /// set every field and a derived theme sets only what it changes. The
        /// lint and the resolver name a field no theme in the chain sets.
        #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Reflect)]
        #[serde(deny_unknown_fields)]
        pub struct UiPalette {
            $(
                $(#[doc = $doc])*
                #[serde(default, skip_serializing_if = "Option::is_none", with = "hex_slot")]
                pub $field: Option<String>,
            )*
        }

        impl UiPalette {
            /// The colour this palette sets for `color`, if it sets one.
            pub fn get(&self, color: UiColorType) -> Option<&str> {
                match color {
                    $(UiColorType::$variant => self.$field.as_deref(),)*
                }
            }

            /// The slot for `color`: `None` takes the parent's colour.
            pub fn slot_mut(&mut self, color: UiColorType) -> &mut Option<String> {
                match color {
                    $(UiColorType::$variant => &mut self.$field,)*
                }
            }
        }
    };
}

ui_palette! {
    /// The main ink: live text, titles, glyphs, and on a terminal look its
    /// lines too.
    text => Text,
    /// Readable body copy.
    text_body => TextBody,
    /// Secondary text and idle fills.
    text_secondary => TextSecondary,
    /// Labels, section heads, tags and rules.
    text_muted => TextMuted,
    /// A control's legend under the pointer.
    text_hover => TextHover,
    /// Glyphs on a lit fill: a selected control, a checked box.
    text_inverse => TextInverse,
    /// The panel and screen face.
    surface => Surface,
    /// A face set below the panel: a pressed control, an unchecked box.
    surface_sunken => SurfaceSunken,
    /// A face raised above the panel: a selected row.
    surface_raised => SurfaceRaised,
    /// The lit top edge of a raised face, a rule, a scroll thumb.
    surface_lit => SurfaceLit,
    /// A control's face under the pointer.
    surface_hover => SurfaceHover,
    /// The lit top of `surface_hover`.
    surface_hover_light => SurfaceHoverLight,
    /// The shaded foot of `surface_hover`.
    surface_hover_dark => SurfaceHoverDark,
    /// The deepest field, behind everything.
    background => Background,
    /// The dark outline round a raised face.
    border => Border,
    /// Selection, keycaps and warnings.
    accent => Accent,
    /// The bright end of the accent family.
    accent_light => AccentLight,
    /// The deep end of the accent family.
    accent_dark => AccentDark,
    /// The healthy, online, lit tone: a passed check, a lamp that is on. Not
    /// `text`: the two agree only on a look whose ink is green.
    nominal => Nominal,
    /// The bright end of the nominal family.
    nominal_light => NominalLight,
    /// The deep end of the nominal family.
    nominal_dark => NominalDark,
    /// Destructive actions and faults.
    danger => Danger,
    /// A legend on or beside a danger face.
    danger_text => DangerText,
    /// A danger control's face.
    danger_face => DangerFace,
    /// The shaded end of `danger_face`.
    danger_face_dark => DangerFaceDark,
    /// Information, and what a thing holds that is neither good nor bad:
    /// ammunition, a comms line.
    info => Info,
    /// What the player owns and where the player goes: an owned station or
    /// ship, a route, the own ship's mark. Cyan on both shipped looks.
    nav => Nav,
    /// Research, a research pack and what it unlocks, and a planet on the Map
    /// and charts. Violet on both shipped looks, apart from every goods tone.
    research => Research,
    /// An off switch's knob.
    control_off => ControlOff,
    /// Light washes and the brightest legend.
    highlight => Highlight,
    /// Drop shadows and dark wells.
    shadow => Shadow,
}

/// A palette colour reads as a plain `"#rrggbb"`, not `Some("#rrggbb")`: a
/// field that is absent is the one that inherits.
mod hex_slot {
    use super::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        hex: &Option<String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match hex {
            Some(hex) => serializer.serialize_str(hex),
            None => serializer.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<String>, D::Error> {
        String::deserialize(deserializer).map(Some)
    }
}

/// One stop of a gradient: a colour at a percentage along it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    /// The colour at this stop.
    pub color: ThemeColor,
    /// Position along the gradient, `0.0..=100.0`.
    pub percent: f32,
}

impl Stop {
    /// A stop at a percentage.
    pub fn new(color: ThemeColor, percent: f32) -> Self {
        Self { color, percent }
    }
}

/// Where a radial gradient is centred.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RadialAnchor {
    /// Centred on the top edge - the phosphor panel's bloom.
    Top,
    /// Centred on the surface.
    Center,
}

/// A surface's background: flat, a linear bevel, or a radial bloom.
///
/// Both gradient forms carry an explicit `base` - the flat colour PAINTED
/// UNDER the gradient. It is not derivable from the stops: the phosphor panel
/// is a dark screen face under a translucent glow, so its stops say nothing
/// about the colour a player actually sees. A theme states it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fill {
    /// One flat colour.
    Solid(ThemeColor),
    /// A linear gradient at an angle in degrees (180 = top to bottom), which is
    /// how a moulded face gets its light.
    Linear {
        /// The flat colour under the gradient.
        base: ThemeColor,
        /// Gradient angle in degrees.
        degrees: f32,
        /// Two or more stops, in order.
        stops: Vec<Stop>,
    },
    /// A radial gradient - the phosphor panel's glow blooming from one edge.
    /// Always shaped to the farthest side, which is the only bloom the shipped
    /// looks draw.
    Radial {
        /// The flat colour under the gradient.
        base: ThemeColor,
        /// Where the gradient is centred.
        anchor: RadialAnchor,
        /// Two or more stops, in order.
        stops: Vec<Stop>,
    },
}

impl Fill {
    /// A flat colour fill.
    pub fn solid(color: ThemeColor) -> Self {
        Fill::Solid(color)
    }

    /// A top-to-bottom bevel over a base, with stops at the given percentages.
    pub fn linear(base: ThemeColor, stops: Vec<Stop>) -> Self {
        Fill::Linear {
            base,
            degrees: 180.0,
            stops,
        }
    }

    /// Nothing drawn: the surface behind shows through.
    pub fn none() -> Self {
        Fill::Solid(ThemeColor {
            value: ColorValue::Literal("#000000".to_string()),
            alpha: 0.0,
        })
    }
}

/// A glow or drop shadow cast by a surface.
///
/// One type for both: a drop shadow is an offset dark blur and a glow is an
/// un-offset coloured one, and separating them would be two names for one
/// primitive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    /// The cast colour.
    pub color: ThemeColor,
    /// Vertical offset in logical pixels; `0.0` for a centred glow.
    pub offset_y: f32,
    /// Blur radius in logical pixels.
    pub blur: f32,
}

/// The complete paint of one control in one interaction state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatePaint {
    /// The background.
    pub fill: Fill,
    /// The border colour. Its width is layout (`crate::theme::BORDER_W`).
    pub border: ThemeColor,
    /// The label colour.
    pub text: ThemeColor,
    /// A glow or shadow, or `None` for a flat face. `Option` because absence
    /// here has one defined meaning - cast nothing - and a "transparent shadow"
    /// would still cost a `BoxShadow` component per control.
    pub effect: Option<Effect>,
}

/// A button's paint in every state it resolves, in precedence order: disabled,
/// then selected-and-pressed, pressed, selected, hovered, normal.
///
/// Every state is explicit. A theme cannot leave one out and inherit it from
/// another state, because the six are what a button IS - a control that painted
/// five of them would be a control with a dead state nobody noticed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonRole {
    /// Idle.
    pub normal: StatePaint,
    /// Pointer over it.
    pub hovered: StatePaint,
    /// Held down.
    pub pressed: StatePaint,
    /// The active choice of its group.
    pub selected: StatePaint,
    /// The active choice, held down.
    pub selected_pressed: StatePaint,
    /// Not interactive.
    pub disabled: StatePaint,
}

/// A plain bordered surface: a panel, a segmented container, a slider well.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurfacePaint {
    /// The background.
    pub fill: Fill,
    /// The border colour.
    pub border: ThemeColor,
    /// A glow or shadow, or `None`.
    pub effect: Option<Effect>,
    /// This surface's own corner radius, or `None` to take
    /// [`UiMetrics::radius`]. The panel and its head take the panel radius by
    /// naming it here; a control takes the control radius by omitting it.
    pub radius: Option<f32>,
}

/// A panel header band: the rule under it and the three text tones on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeadPaint {
    /// The band's bottom border.
    pub border: ThemeColor,
    /// The header title.
    pub title: ThemeColor,
    /// The rule that fills the rest of the row.
    pub rule: ThemeColor,
    /// The trailing tag chip's text.
    pub tag: ThemeColor,
    /// The trailing tag chip's frame.
    pub tag_border: ThemeColor,
}

/// A list row's three states. Selection outranks hover, so there is no
/// selected-and-hovered state to author.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowRole {
    /// Idle.
    pub normal: RowPaint,
    /// Pointer over it.
    pub hovered: RowPaint,
    /// The active row.
    pub selected: RowPaint,
}

/// A list row's paint. A row carries no text colour of its own: what it holds
/// is arbitrary (icons, badges, several spans), each already themed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowPaint {
    /// The background.
    pub fill: Fill,
    /// The border colour.
    pub border: ThemeColor,
}

/// How a slider shows its value.
///
/// SHAPE, not paint - and authored because the two shipped looks differ here
/// and the difference is the look: the terminal draws a row of lit blocks, the
/// hardware a continuous fill behind a moulded well.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SliderMeter {
    /// A row of discrete blocks, lit up to the value.
    Blocks {
        /// How many blocks the track holds.
        segments: usize,
        /// Gap between blocks, in logical pixels.
        gap: f32,
    },
    /// One continuous bar filled to the value.
    Fill {
        /// The narrowest the bar draws for a value above the minimum, in
        /// logical pixels. A block meter lights one block for any such value;
        /// a plain width drew 12,500 of a 50,000,000 cr range as 0.3 px, so
        /// the slider read empty.
        min_width: f32,
    },
}

impl SliderMeter {
    /// How many blocks this meter draws, or `None` when it is a solid fill.
    /// The block count is the THEME's, so a caller that counts children (a
    /// test, a layout that reserves room) asks the theme rather than a
    /// constant.
    pub fn segments(self) -> Option<usize> {
        match self {
            SliderMeter::Blocks { segments, .. } => Some(segments),
            SliderMeter::Fill { .. } => None,
        }
    }
}

/// A slider track: the well it sits in and how it meters. Its height is
/// layout (`crate::widget::metrics::SLIDER_TRACK_H`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SliderRole {
    /// The well.
    pub surface: SurfacePaint,
    /// How the value is shown.
    pub meter: SliderMeter,
    /// The lit part of the meter.
    pub lit: ThemeColor,
    /// The unlit part - a dark block in the terminal look, the well itself in
    /// the moulded one.
    pub unlit: ThemeColor,
}

/// A text field's four states. Error outranks focus, which outranks hover.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldRole {
    /// Idle.
    pub normal: StatePaint,
    /// Pointer over it.
    pub hovered: StatePaint,
    /// Holding the caret.
    pub focused: StatePaint,
    /// Holding an invalid value.
    pub error: StatePaint,
    /// The hint an empty, unfocused field shows.
    pub placeholder: ThemeColor,
}

/// The mark inside a checkbox, and so the checkbox's look as much as its
/// colours: a lit square, a full fill, a lamp, or a glyph.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CheckMark {
    /// A square `inset` logical px inside the frame, cut to `radius`. An
    /// inset of `0.0` fills the whole box.
    Square {
        /// The ring between the frame and the mark.
        inset: f32,
        /// The mark's corner radius.
        radius: f32,
    },
    /// A glyph centred in the box, at `size` logical px.
    Glyph {
        /// The character drawn, such as `x`.
        glyph: String,
        /// The glyph's font size.
        size: f32,
    },
}

/// One checkbox state: the box and its mark.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckboxPaint {
    /// The box's face.
    pub face: Fill,
    /// The box's frame.
    pub border: ThemeColor,
    /// What the box casts, or `None`.
    pub effect: Option<Effect>,
    /// The mark. Alpha `0.0` draws no mark: an unchecked terminal box is an
    /// empty well, an unchecked lamp is a dark lamp.
    pub mark: ThemeColor,
    /// What the mark casts, or `None`: a lamp's glow.
    pub mark_effect: Option<Effect>,
}

/// A checkbox: the whole box is the theme's, not only its colours.
///
/// Every field is required. The box's side and frame width are shape, and
/// the theme owns them: a terminal box and a moulded switch are different
/// sizes. The row that holds a checkbox keeps its own height.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckboxRole {
    /// The box's side, in logical px.
    pub size: f32,
    /// The frame's width, in logical px.
    pub border_width: f32,
    /// The box's corner radius.
    pub radius: f32,
    /// What draws inside the box.
    pub mark: CheckMark,
    /// Unchecked.
    pub off: CheckboxPaint,
    /// Unchecked, pointer over it.
    pub off_hovered: CheckboxPaint,
    /// Checked.
    pub on: CheckboxPaint,
    /// Checked, pointer over it.
    pub on_hovered: CheckboxPaint,
}

/// A pill toggle: a track with a knob that slides across it.
///
/// Held apart from [`CheckboxRole`] rather than sharing one on/off type: a
/// toggle has a knob and a checkbox does not, and one type for both would carry
/// a knob field the checkbox leaves meaningless.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToggleRole {
    /// The track's corner radius, or `None` to take [`UiMetrics::radius`].
    pub radius: Option<f32>,
    /// The knob's corner radius. Both base themes give it their control
    /// radius, so the knob is a small box in the same family as the track.
    pub knob_radius: f32,
    /// Off. Its `text` is the knob colour; its `effect` the knob's glow.
    pub off: StatePaint,
    /// On. Its `text` is the knob colour; its `effect` the knob's glow.
    pub on: StatePaint,
}

/// A tag's chip paint. The tag's size, padding and border width are layout
/// (`crate::widget::tag`); a `border_alpha` and `fill_alpha` of zero draw the
/// bare word at the same size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BadgeRole {
    /// Alpha applied to the badge family's colour for its border.
    pub border_alpha: f32,
    /// Alpha applied to the badge family's colour for its fill.
    pub fill_alpha: f32,
}

/// One state of a [`state_chip`](crate::widget::state_chip): the pip, its
/// glow and the word beside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChipStatePaint {
    /// The pip.
    pub pip: ThemeColor,
    /// What the pip casts, or `None`.
    pub pip_effect: Option<Effect>,
    /// The word.
    pub word: ThemeColor,
}

/// A state chip: a pip and a word for what a thing does now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateChipRole {
    /// The pip's corner radius: `0.0` is a square, half its side a lamp.
    pub pip_radius: f32,
    /// It works: mining, selling, running.
    pub working: ChipStatePaint,
    /// It waits on something that will come.
    pub waiting: ChipStatePaint,
    /// It cannot go on.
    pub fault: ChipStatePaint,
    /// It moves with or toward something the player owns.
    pub nav: ChipStatePaint,
    /// It does nothing, or is gone.
    pub off: ChipStatePaint,
}

/// A glyph-only icon button (a close, a delete). Its lit colour is what the
/// button does - the theme's `text` for a dismiss, `danger` for a delete - so
/// the role carries the alphas of that colour and the two colours that are not
/// lit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IconButtonRole {
    /// The glyph at rest.
    pub rest: ThemeColor,
    /// The glyph of a dead button.
    pub disabled: ThemeColor,
    /// The alpha of the lit colour behind the glyph under the pointer.
    pub hover_fill_alpha: f32,
    /// The alpha of the lit colour behind the glyph while held.
    pub press_fill_alpha: f32,
    /// The button's corner radius.
    pub radius: f32,
}

/// The ring a plain button (a pane's own clickable box, which no button table
/// paints) wears under the pointer and while held. The widths are layout: a
/// scroll viewport's clip margin is sized to the wider one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RingRole {
    /// The ring under the pointer.
    pub hover: ThemeColor,
    /// The ring while held.
    pub press: ThemeColor,
}

/// A radial progress ring: a band of fixed screen size that fills clockwise,
/// such as the lock dwell over a target. Its diameter is layout (the widget's);
/// the theme sets the paint and how thick the band is drawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProgressRingRole {
    /// The filled band.
    pub color: ThemeColor,
    /// The band's width, in logical pixels. Above 0.
    pub stroke: f32,
}

/// The recipe card: a well holding need tiles, an arrow, and out tiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeRole {
    /// The card's well.
    pub card: SurfacePaint,
    /// A need the player has enough of.
    pub need: SurfacePaint,
    /// A need the player is short of.
    pub need_short: SurfacePaint,
    /// What the recipe makes or gives.
    pub out: SurfacePaint,
    /// The arrow's line while the recipe waits.
    pub arrow: ThemeColor,
    /// The arrow's run fill, and its head while it runs.
    pub arrow_run: ThemeColor,
    /// What the run fill casts, or `None`.
    pub arrow_run_effect: Option<Effect>,
    /// The arrow's head while the recipe waits.
    pub arrow_head: ThemeColor,
    /// The track of a repair's gain bar.
    pub gain_track: ThemeColor,
    /// The share of a gain bar the part already has.
    pub gain_base: ThemeColor,
    /// The share of a gain bar the repair adds.
    pub gain_add: ThemeColor,
}

/// The thin rules that split a pane: lines, not surfaces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesRole {
    /// The rule under a data table's head row.
    pub table_head: ThemeColor,
    /// The rule over a block, above its header.
    pub block: ThemeColor,
    /// The rule between groups of a panel.
    pub divider: ThemeColor,
}

/// A data table's cell inks that no palette colour names. Body and full ink
/// cells take the palette's `text_body` and `text`; a picked row lights to
/// `text_hover` and a muted row dims to `text_muted`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableRole {
    /// An empty or placeholder cell, such as "-": dimmer than body text, and
    /// brighter than a muted row so a gone row still reads as gone.
    pub dim: ThemeColor,
}

/// A small framed card: an inspector card, a preview frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardRole {
    /// An inspector or editor card.
    pub card: SurfacePaint,
    /// The frame round a selection's icon or picture: the preview square
    /// and the image well.
    pub preview: SurfacePaint,
}

/// A progress or condition bar. Its colour is what it measures; the theme
/// sets how much of that colour the empty track shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeterRole {
    /// The alpha of the measured colour on the empty track.
    pub track_alpha: f32,
}

/// A scrollbar: the track it runs in and the thumb that rides it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarRole {
    /// The track behind the thumb.
    pub track: ThemeColor,
    /// The thumb.
    pub thumb: ThemeColor,
}

/// Every semantic role a theme paints.
///
/// `None` means INHERIT THIS ROLE WHOLE from the parent - absence has exactly
/// one defined behaviour, which is what an `Option` is for here. A root theme
/// (`inherit: None`) must fill every field; [`super::resolve`] rejects one that
/// does not, by name, at lint and again at load.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiRoles {
    /// The neutral button.
    pub button: Option<ButtonRole>,
    /// The call-to-action button - a permanent selection in both shipped looks.
    pub button_primary: Option<ButtonRole>,
    /// The destructive button.
    pub button_danger: Option<ButtonRole>,
    /// The go-ahead button, in the nominal family.
    pub button_nominal: Option<ButtonRole>,
    /// The border-only button.
    pub button_ghost: Option<ButtonRole>,
    /// A bordered panel surface.
    pub panel: Option<SurfacePaint>,
    /// A panel's header band.
    pub panel_head: Option<HeadPaint>,
    /// A list row.
    pub list_row: Option<RowRole>,
    /// A segmented control's recessed container: its fill and its corner.
    /// The options carry the control's only line, so the container draws no
    /// border and this surface's `border` is not painted.
    pub segmented: Option<SurfacePaint>,
    /// A slider track.
    pub slider_track: Option<SliderRole>,
    /// A text field.
    pub text_field: Option<FieldRole>,
    /// A checkbox.
    pub checkbox: Option<CheckboxRole>,
    /// A pill toggle.
    pub toggle: Option<ToggleRole>,
    /// A status badge.
    pub badge: Option<BadgeRole>,
    /// A scrollbar.
    pub scroll_bar: Option<BarRole>,
    /// A keycap chip.
    pub key_chip: Option<StatePaint>,
    /// A horizontal rule between sections.
    pub separator: Option<ThemeColor>,
    /// A state chip's pip and word.
    pub state_chip: Option<StateChipRole>,
    /// A glyph-only icon button.
    pub icon_button: Option<IconButtonRole>,
    /// The ring on a plain button.
    pub ring: Option<RingRole>,
    /// A radial progress ring.
    pub progress_ring: Option<ProgressRingRole>,
    /// The recipe card.
    pub recipe: Option<RecipeRole>,
    /// The rules that split a pane.
    pub rules: Option<RulesRole>,
    /// A data table's cell inks.
    pub table: Option<TableRole>,
    /// Inspector cards and preview frames.
    pub card: Option<CardRole>,
    /// A progress or condition bar.
    pub meter: Option<MeterRole>,
    /// The dark wash behind an overlay.
    pub scrim: Option<ThemeColor>,
}
