//! The two UI themes the base mod ships, as builders.
//!
//! A theme is content like a section is content, so this file is a builder and
//! not a table of constants: `content gen` serializes both into
//! `assets/base/ui_themes/base.content.nova`, the content parity test asserts
//! those bytes, and a mod overlays either by declaring its id.
//!
//! Two looks ship:
//!
//! - [`phosphor_theme`] (`base/phosphor`, the default): the CLI-drawn terminal.
//!   Flat phosphor-on-black fills, 1px phosphor borders, inverted selection,
//!   2px corners, a block-meter slider and bare-word tags. Controls
//!   read as elements a terminal drew.
//! - [`hardware_theme`] (`base/hardware`): the light-3D moulded casing.
//!   Case-gradient faces, drop-shadow bevels, amber selection, 7px corners, a
//!   solid slider fill and chip tags.
//!
//! Both are ROOT themes (`inherit: None`) and therefore complete. Hardware does
//! not derive from phosphor: the two disagree about nearly every role, so
//! inheriting would have been a parent whose every role a child replaced.
//!
//! [`phosphor_theme`] is also the BOOTSTRAP theme - `ActiveUiTheme::default()`
//! resolves it - so the loading screen paints before any content exists and the
//! built-in look and the shipped RON can never drift apart.
//!
//! # Where the values came from
//!
//! Verbatim from the accepted PoC `web/design/nova_ui_rework_poc.html` (its
//! `:root` tokens and control rules), by way of the per-widget paint functions
//! this theme replaced. Moving them here changed nothing visually - that is the
//! point, and the round-trip tests pin it.

use super::config::{
    BadgeRole, BarRole, ButtonRole, CardRole, CheckMark, CheckboxPaint, CheckboxRole,
    ChipStatePaint, Effect, FieldRole, Fill, HeadPaint, IconButtonRole, MeterRole,
    ProgressRingRole, RadialAnchor, RecipeRole, RingRole, RowPaint, RowRole, RulesRole,
    SliderMeter, SliderRole, StateChipRole, StatePaint, Stop, SurfacePaint, TableRole, ThemeColor,
    ToggleRole, UiColorType as C, UiMetrics, UiPalette, UiRoles, UiThemeConfig, HARDWARE_THEME_ID,
    PHOSPHOR_THEME_ID,
};

/// Both shipped themes, in the order the generated content file carries them -
/// the default first, so the Settings list reads default-first too.
pub fn base_ui_themes() -> Vec<UiThemeConfig> {
    vec![phosphor_theme(), hardware_theme()]
}

// -- shared shorthand --------------------------------------------------------
//
// Every alpha here is CSS coverage: `resolve` passes it through
// `css_alpha` so the game blends the way the design page does. The phosphor
// numbers are the page's own. The hardware look has no page; its numbers are
// the CSS alphas that draw what it drew before the conversion.

fn var(color: C) -> ThemeColor {
    ThemeColor::var(color)
}

fn va(color: C, alpha: f32) -> ThemeColor {
    ThemeColor::var_alpha(color, alpha)
}

/// The moulded-face drop shadow (PoC `--drop`): outset only, since bevy 0.19
/// `BoxShadow` has no inset shadows - the demo's inner rim and undercut are
/// approximated by the face gradient instead.
fn drop_shadow() -> Effect {
    Effect {
        color: va(C::Shadow, 0.77),
        offset_y: 2.0,
        blur: 8.0,
    }
}

/// A coloured glow (selected and primary faces). Kept subtle so it reads as a
/// lit element, not a halo that fights the text.
fn glow(color: C, alpha: f32) -> Effect {
    Effect {
        color: va(color, alpha),
        offset_y: 0.0,
        blur: 7.0,
    }
}

/// A three-stop moulded face over a base: lit top, body, shaded bottom.
fn bevel3(base: C, top: C, mid: C, bottom: C) -> Fill {
    Fill::linear(
        var(base),
        vec![
            Stop::new(var(top), 0.0),
            Stop::new(var(mid), 55.0),
            Stop::new(var(bottom), 100.0),
        ],
    )
}

/// A two-stop face over a base.
fn bevel2(base: C, top: C, bottom: C) -> Fill {
    Fill::linear(
        var(base),
        vec![Stop::new(var(top), 0.0), Stop::new(var(bottom), 100.0)],
    )
}

fn solid(color: ThemeColor) -> Fill {
    Fill::Solid(color)
}

fn state(fill: Fill, border: ThemeColor, text: ThemeColor, effect: Option<Effect>) -> StatePaint {
    StatePaint {
        fill,
        border,
        text,
        effect,
    }
}

fn hex(value: &str) -> Option<String> {
    Some(value.to_string())
}

// -- base/phosphor -----------------------------------------------------------

/// The phosphor terminal theme: the shipped default, and the bootstrap theme
/// the earliest UI paints in.
pub fn phosphor_theme() -> UiThemeConfig {
    UiThemeConfig {
        id: PHOSPHOR_THEME_ID.to_string(),
        name: "Phosphor".to_string(),
        inherit: None,
        palette: UiPalette {
            text: hex("#36ff79"),
            text_body: hex("#b9ffc9"),
            text_secondary: hex("#19a64f"),
            text_muted: hex("#0d6e35"),
            text_hover: hex("#d6ffe4"),
            text_inverse: hex("#04140a"),
            surface: hex("#001304"),
            // The faces below are the hardware look's. This look's role table
            // does not read them, so each holds the nearest phosphor tone for
            // its job: a derived theme that paints with them stays green.
            surface_sunken: hex("#03060b"),
            surface_raised: hex("#002b0f"),
            surface_lit: hex("#0d6e35"),
            surface_hover: hex("#002b0f"),
            surface_hover_light: hex("#0d6e35"),
            surface_hover_dark: hex("#001304"),
            background: hex("#03060b"),
            border: hex("#0d6e35"),
            accent: hex("#ffb84a"),
            accent_light: hex("#ffd07a"),
            accent_dark: hex("#e6952f"),
            // On a phosphor screen the ink and the lamp are the same green.
            nominal: hex("#36ff79"),
            nominal_light: hex("#7dffab"),
            nominal_dark: hex("#12b552"),
            danger: hex("#ff4e42"),
            danger_text: hex("#ffd9d5"),
            danger_face: hex("#6b2a26"),
            danger_face_dark: hex("#3a1512"),
            info: hex("#36a3ff"),
            nav: hex("#4de6ff"),
            research: hex("#c58cff"),
            control_off: hex("#0d6e35"),
            highlight: hex("#ffffff"),
            shadow: hex("#000000"),
        },
        // Square: a phosphor box is a frame drawn on a screen in cell
        // characters, and a character cell has no round corner.
        metrics: Some(UiMetrics {
            radius: 0.0,
            panel_radius: 0.0,
        }),
        roles: UiRoles {
            button: Some(phosphor_button(
                // Neutral: a lit wash that brightens on hover and deepens on
                // press, the label staying phosphor throughout.
                state(
                    solid(va(C::Text, 0.05)),
                    va(C::Text, 0.4),
                    var(C::Text),
                    None,
                ),
                state(
                    solid(va(C::Text, 0.12)),
                    var(C::Text),
                    var(C::TextHover),
                    None,
                ),
                state(solid(va(C::Text, 0.2)), var(C::Text), var(C::Text), None),
            )),
            button_primary: Some(phosphor_primary_button()),
            button_danger: Some(with_disabled(
                phosphor_button(
                    state(
                        solid(va(C::Danger, 0.06)),
                        va(C::Danger, 0.5),
                        var(C::Danger),
                        None,
                    ),
                    state(
                        solid(va(C::Danger, 0.16)),
                        var(C::Danger),
                        var(C::DangerText),
                        None,
                    ),
                    state(
                        solid(va(C::Danger, 0.2)),
                        var(C::Danger),
                        var(C::Danger),
                        None,
                    ),
                ),
                danger_disabled(0.5, 0.35),
            )),
            // The danger shape in the nominal green: a go-ahead reads apart
            // from the neutral wash before the pointer reaches it.
            button_nominal: Some(phosphor_button(
                state(
                    solid(va(C::Nominal, 0.06)),
                    va(C::Nominal, 0.5),
                    var(C::Nominal),
                    None,
                ),
                state(
                    solid(va(C::Nominal, 0.16)),
                    var(C::Nominal),
                    var(C::NominalLight),
                    None,
                ),
                state(
                    solid(va(C::Nominal, 0.24)),
                    var(C::Nominal),
                    var(C::Nominal),
                    None,
                ),
            )),
            // A live ghost's frame is near three times the disabled one's
            // (0.15), so a ghost verb never reads as a dead one. A selected
            // ghost is a segment in its well, and the well frames the choice,
            // so it casts no glow (the page's `.g-seg span.on`).
            button_ghost: Some(ButtonRole {
                selected: phosphor_inverted_unlit(),
                ..phosphor_button(
                    state(Fill::none(), va(C::Text, 0.42), var(C::Text), None),
                    state(
                        solid(va(C::Text, 0.06)),
                        va(C::Text, 0.6),
                        var(C::Text),
                        None,
                    ),
                    state(solid(va(C::Text, 0.14)), var(C::Text), var(C::Text), None),
                )
            }),
            panel: Some(SurfacePaint {
                // A dark screen face under a phosphor glow blooming down from
                // the top edge (PoC `radial-gradient(ellipse 70% 60% at 50% 0%,
                // phosphor .10, transparent 70%)`).
                fill: Fill::Radial {
                    base: var(C::Surface),
                    anchor: RadialAnchor::Top,
                    stops: vec![
                        Stop::new(va(C::Text, 0.06), 0.0),
                        Stop::new(va(C::Shadow, 0.0), 70.0),
                    ],
                },
                border: va(C::Text, 0.16),
                effect: None,
                radius: None,
            }),
            panel_head: Some(HeadPaint {
                border: va(C::Text, 0.18),
                title: var(C::Text),
                rule: va(C::TextMuted, 0.6),
                tag: var(C::Text),
                tag_border: va(C::Text, 0.4),
            }),
            // An unselected row draws its bottom rule only (`list_row`), so
            // the border here is the faint line between two rows.
            list_row: Some(RowRole {
                normal: RowPaint {
                    fill: Fill::none(),
                    border: va(C::Text, 0.07),
                },
                hovered: RowPaint {
                    fill: solid(va(C::Text, 0.06)),
                    border: va(C::Text, 0.07),
                },
                // Selection INVERTS on this look rather than tinting.
                selected: RowPaint {
                    fill: solid(va(C::Text, 0.14)),
                    border: var(C::Text),
                },
            }),
            segmented: Some(SurfacePaint {
                fill: solid(va(C::Shadow, 0.35)),
                border: va(C::Text, 0.25),
                effect: None,
                radius: None,
            }),
            slider_track: Some(SliderRole {
                surface: SurfacePaint {
                    fill: solid(va(C::Shadow, 0.5)),
                    border: va(C::Text, 0.32),
                    effect: None,
                    radius: None,
                },
                meter: SliderMeter::Blocks {
                    segments: 24,
                    gap: 2.0,
                },
                lit: var(C::Text),
                unlit: va(C::Text, 0.16),
            }),
            text_field: Some(washed_field(0.035, 0.32, 0.65, 0.08)),
            checkbox: Some(phosphor_checkbox()),
            toggle: Some(ToggleRole {
                radius: None,
                knob_radius: 0.0,
                off: state(
                    solid(va(C::Shadow, 0.4)),
                    va(C::Text, 0.35),
                    var(C::ControlOff),
                    None,
                ),
                on: state(
                    solid(va(C::Text, 0.14)),
                    var(C::Text),
                    var(C::Text),
                    Some(Effect {
                        color: va(C::Text, 0.35),
                        offset_y: 0.0,
                        blur: 5.0,
                    }),
                ),
            }),
            badge: Some(BadgeRole {
                border_alpha: 0.0,
                fill_alpha: 0.0,
            }),
            scroll_bar: Some(BarRole {
                track: va(C::Text, 0.07),
                thumb: va(C::Text, 0.35),
            }),
            key_chip: Some(key_chip()),
            separator: Some(va(C::TextMuted, 0.5)),
            state_chip: Some(StateChipRole {
                // A square pip: a character cell, lit or dark.
                pip_radius: 0.0,
                working: chip(
                    var(C::Text),
                    Some(soft_glow(C::Text, 0.45, 4.0)),
                    C::TextBody,
                ),
                waiting: chip(var(C::Accent), None, C::TextBody),
                fault: chip(var(C::Danger), None, C::TextBody),
                nav: chip(var(C::Nav), None, C::TextBody),
                off: chip(var(C::TextMuted), None, C::TextSecondary),
            }),
            icon_button: Some(IconButtonRole {
                rest: var(C::TextMuted),
                disabled: va(C::TextMuted, 0.6),
                hover_fill_alpha: 0.12,
                press_fill_alpha: 0.24,
                radius: 0.0,
            }),
            ring: Some(RingRole {
                hover: var(C::Accent),
                press: var(C::Text),
            }),
            progress_ring: Some(ProgressRingRole {
                color: va(C::Highlight, 0.95),
                stroke: 5.0,
            }),
            recipe: Some(RecipeRole {
                card: surface(solid(va(C::Shadow, 0.28)), va(C::Text, 0.16), None),
                need: surface(solid(va(C::Text, 0.05)), va(C::Text, 0.25), None),
                need_short: surface(solid(va(C::Danger, 0.06)), va(C::Danger, 0.6), None),
                out: surface(
                    solid(va(C::Text, 0.12)),
                    var(C::Text),
                    Some(soft_glow(C::Text, 0.25, 6.0)),
                ),
                arrow: va(C::Text, 0.25),
                arrow_run: var(C::Text),
                arrow_run_effect: Some(soft_glow(C::Text, 0.45, 4.0)),
                arrow_head: va(C::Text, 0.4),
                gain_track: va(C::Text, 0.16),
                gain_base: var(C::TextSecondary),
                gain_add: var(C::Text),
            }),
            rules: Some(RulesRole {
                table_head: va(C::Text, 0.16),
                block: va(C::TextMuted, 0.6),
                divider: va(C::TextSecondary, 0.35),
            }),
            table: Some(TableRole {
                dim: var(C::TextSecondary),
            }),
            card: Some(CardRole {
                card: surface(
                    solid(va(C::TextSecondary, 0.08)),
                    var(C::TextSecondary),
                    None,
                ),
                preview: surface(solid(va(C::Surface, 0.6)), var(C::TextSecondary), None),
            }),
            meter: Some(MeterRole { track_alpha: 0.18 }),
            // CSS 0.8 draws what the old linear 0.6 black drew.
            scrim: Some(va(C::Shadow, 0.8)),
        },
    }
}

/// The three phosphor button states that differ per variant, wrapped with the
/// four this look shares.
///
/// Disabled and the two selected states are IDENTICAL across variants here, and
/// that is the look rather than an accident: a selected phosphor control is
/// solid phosphor with inverted glyphs whatever it does, and a dead one is a
/// ghost of itself. Writing them once keeps the four variants honest about
/// where they actually differ. The one exception is the ghost's selected
/// state, which drops the glow (see `phosphor_inverted_unlit`).
fn phosphor_button(normal: StatePaint, hovered: StatePaint, pressed: StatePaint) -> ButtonRole {
    ButtonRole {
        normal,
        hovered,
        pressed,
        selected: phosphor_inverted(),
        selected_pressed: phosphor_inverted_pressed(),
        disabled: phosphor_disabled(),
    }
}

/// Selected: solid phosphor, inverted glyphs, lit.
fn phosphor_inverted() -> StatePaint {
    state(
        solid(var(C::Text)),
        var(C::Text),
        var(C::TextInverse),
        Some(glow(C::Text, 0.45)),
    )
}

/// Selected without the glow: a segment, whose well already frames it.
fn phosphor_inverted_unlit() -> StatePaint {
    state(solid(var(C::Text)), var(C::Text), var(C::TextInverse), None)
}

/// Selected and held: the lit face SINKS (an inverted control is already at
/// full phosphor, so dimming is the only move left) and the glow goes out.
fn phosphor_inverted_pressed() -> StatePaint {
    state(
        solid(var(C::NominalDark)),
        var(C::Text),
        var(C::TextInverse),
        None,
    )
}

/// Disabled: no fill, a faint frame and a dim legend, so a dead control reads
/// apart from a live ghost at a glance.
fn phosphor_disabled() -> StatePaint {
    state(Fill::none(), va(C::Text, 0.15), va(C::Text, 0.35), None)
}

/// Primary reads as a PERMANENT selection: solid phosphor in every live state,
/// so hovering it changes nothing and pressing it sinks it.
fn phosphor_primary_button() -> ButtonRole {
    ButtonRole {
        normal: phosphor_inverted(),
        hovered: phosphor_inverted(),
        pressed: phosphor_inverted_pressed(),
        selected: phosphor_inverted(),
        selected_pressed: phosphor_inverted_pressed(),
        disabled: phosphor_disabled(),
    }
}

/// A text field in the look's ink: phosphor types in green, hardware in the
/// casing's bone white, both through [`C::Text`]. One builder serves both.
///
/// The ERROR state carries the focused fill on purpose: a field only becomes
/// invalid because somebody typed into it, so it is focused in practice, and
/// giving error the idle wash made a live field flicker darker as it went bad.
fn washed_field(wash: f32, frame: f32, hover_frame: f32, focus_wash: f32) -> FieldRole {
    let ink = C::Text;
    FieldRole {
        placeholder: va(ink, 0.42),
        normal: state(solid(va(ink, wash)), va(ink, frame), var(ink), None),
        hovered: state(solid(va(ink, wash)), va(ink, hover_frame), var(ink), None),
        focused: state(solid(va(ink, focus_wash)), var(C::Accent), var(ink), None),
        error: state(solid(va(ink, focus_wash)), var(C::Danger), var(ink), None),
    }
}

/// A glow of `blur` px round its element, `alpha` of `color`.
fn soft_glow(color: C, alpha: f32, blur: f32) -> Effect {
    Effect {
        color: va(color, alpha),
        offset_y: 0.0,
        blur,
    }
}

/// A surface at the theme's control radius.
fn surface(fill: Fill, border: ThemeColor, effect: Option<Effect>) -> SurfacePaint {
    SurfacePaint {
        fill,
        border,
        effect,
        radius: None,
    }
}

/// One state chip state.
fn chip(pip: ThemeColor, pip_effect: Option<Effect>, word: C) -> ChipStatePaint {
    ChipStatePaint {
        pip,
        pip_effect,
        word: var(word),
    }
}

/// One checkbox state.
fn check(
    face: Fill,
    border: ThemeColor,
    effect: Option<Effect>,
    mark: ThemeColor,
    mark_effect: Option<Effect>,
) -> CheckboxPaint {
    CheckboxPaint {
        face,
        border,
        effect,
        mark,
        mark_effect,
    }
}

/// The page's `.g-chk`: a 14 px terminal box with a 1 px frame. Unchecked it
/// is a faint wash; checked it fills with ink inside a 2 px ring of the
/// screen's own surface.
fn phosphor_checkbox() -> CheckboxRole {
    let mark = CheckMark::Square {
        inset: 2.0,
        radius: 0.0,
    };
    CheckboxRole {
        size: 14.0,
        border_width: 1.0,
        radius: 0.0,
        mark,
        off: check(
            solid(va(C::Text, 0.035)),
            va(C::Text, 0.4),
            None,
            va(C::Text, 0.0),
            None,
        ),
        off_hovered: check(
            solid(va(C::Text, 0.08)),
            va(C::Text, 0.65),
            None,
            va(C::Text, 0.0),
            None,
        ),
        on: check(
            solid(var(C::Surface)),
            var(C::Text),
            None,
            var(C::Text),
            None,
        ),
        on_hovered: check(
            solid(var(C::Surface)),
            var(C::TextHover),
            None,
            var(C::TextHover),
            None,
        ),
    }
}

/// A moulded key with a lamp in it: a 16 px bevelled face on its drop shadow,
/// 2 px corners, and an 8 px lamp that is dark unchecked and glows green
/// checked. Hover lifts the face as a hardware button's does.
fn hardware_checkbox() -> CheckboxRole {
    let face = || bevel3(C::Surface, C::SurfaceLit, C::Surface, C::SurfaceSunken);
    let hover_face = || {
        bevel3(
            C::SurfaceHover,
            C::SurfaceHoverLight,
            C::SurfaceHover,
            C::SurfaceHoverDark,
        )
    };
    let lamp = || Some(soft_glow(C::Nominal, 0.7, 5.0));
    CheckboxRole {
        size: 16.0,
        border_width: 1.0,
        radius: 2.0,
        mark: CheckMark::Square {
            inset: 3.0,
            radius: 1.0,
        },
        off: check(
            face(),
            var(C::Border),
            Some(drop_shadow()),
            va(C::Shadow, 0.74),
            None,
        ),
        off_hovered: check(
            hover_face(),
            var(C::Border),
            Some(drop_shadow()),
            va(C::Shadow, 0.74),
            None,
        ),
        on: check(
            face(),
            var(C::Border),
            Some(drop_shadow()),
            var(C::Nominal),
            lamp(),
        ),
        on_hovered: check(
            hover_face(),
            var(C::Border),
            Some(drop_shadow()),
            var(C::NominalLight),
            lamp(),
        ),
    }
}

/// The keycap chip: an amber legend in a dark well. The well is opaque, so the
/// legend stays readable on the bright face of a primary button. The one role both shipped
/// looks paint identically - a keycap is a keycap.
fn key_chip() -> StatePaint {
    state(
        solid(var(C::Shadow)),
        va(C::Accent, 0.5),
        var(C::Accent),
        None,
    )
}

// -- base/hardware -----------------------------------------------------------

/// The light-3D hardware casing theme: moulded faces, amber selection.
pub fn hardware_theme() -> UiThemeConfig {
    UiThemeConfig {
        id: HARDWARE_THEME_ID.to_string(),
        name: "Hardware".to_string(),
        // A ROOT theme, not a derivation of phosphor: it disagrees with
        // phosphor about nearly every role, so inheriting would name a parent
        // whose every role the child replaced.
        inherit: None,
        palette: UiPalette {
            // The casing's own ink. Copying phosphor's greens here is what
            // made every label, title and body line on this look read green:
            // the screens paint through these colours, so a look that shares
            // them cannot differ from the one it copied, whatever its role
            // table says.
            text: hex("#dcefe0"),
            text_body: hex("#c3d2d8"),
            text_secondary: hex("#8b9aa3"),
            text_muted: hex("#69777f"),
            text_hover: hex("#ffffff"),
            text_inverse: hex("#0a0d10"),
            // The moulded casing tones (PoC `--case-*`).
            surface: hex("#161b20"),
            surface_sunken: hex("#0a0d10"),
            surface_raised: hex("#232a31"),
            surface_lit: hex("#2f383f"),
            surface_hover: hex("#222a31"),
            surface_hover_light: hex("#3a444c"),
            surface_hover_dark: hex("#12171b"),
            background: hex("#05070a"),
            border: hex("#05070a"),
            accent: hex("#ffb84a"),
            accent_light: hex("#ffd07a"),
            accent_dark: hex("#e6952f"),
            // The ink is bone white, but a lamp that is ON is still green.
            nominal: hex("#36ff79"),
            nominal_light: hex("#7dffab"),
            nominal_dark: hex("#12b552"),
            danger: hex("#ff4e42"),
            danger_text: hex("#ffd9d5"),
            danger_face: hex("#6b2a26"),
            danger_face_dark: hex("#3a1512"),
            info: hex("#36a3ff"),
            nav: hex("#4de6ff"),
            research: hex("#c58cff"),
            control_off: hex("#55636c"),
            highlight: hex("#ffffff"),
            shadow: hex("#000000"),
        },
        // One small corner on every box: a moulded casing is rounded, and one
        // radius for every role keeps a button, a field, a panel and a toggle
        // in one family instead of half pill and half box.
        metrics: Some(UiMetrics {
            radius: 2.0,
            panel_radius: 2.0,
        }),
        roles: UiRoles {
            button: Some(hardware_button(
                hardware_face(var(C::Text)),
                state(
                    bevel3(
                        C::SurfaceHover,
                        C::SurfaceHoverLight,
                        C::SurfaceHover,
                        C::SurfaceHoverDark,
                    ),
                    var(C::Border),
                    var(C::TextHover),
                    Some(drop_shadow()),
                ),
                // Pressed SINKS: the bevel inverts and the drop shadow goes.
                state(
                    bevel2(C::SurfaceSunken, C::SurfaceSunken, C::Surface),
                    var(C::Border),
                    var(C::Text),
                    None,
                ),
            )),
            button_primary: Some(hardware_primary_button()),
            // Danger wears its red face at rest: an armed Confirm or Delete
            // carries its state with no sentence beside it, so it must read
            // apart from the neutral face before the pointer reaches it.
            button_danger: Some(with_disabled(
                hardware_button(
                    state(
                        bevel2(C::Danger, C::DangerFace, C::DangerFaceDark),
                        var(C::Border),
                        var(C::DangerText),
                        Some(drop_shadow()),
                    ),
                    state(
                        bevel2(C::Danger, C::Danger, C::DangerFace),
                        var(C::Border),
                        var(C::TextHover),
                        Some(drop_shadow()),
                    ),
                    state(
                        bevel2(C::Danger, C::DangerFaceDark, C::DangerFace),
                        var(C::Border),
                        var(C::Highlight),
                        None,
                    ),
                ),
                danger_disabled(0.5, 0.35),
            )),
            // A lit green face with dark glyphs, the lamp that is ON: an armed
            // Confirm reads apart from the rimmed primary face at rest.
            button_nominal: Some(hardware_button(
                state(
                    bevel3(C::Nominal, C::NominalLight, C::Nominal, C::NominalDark),
                    var(C::Border),
                    var(C::TextInverse),
                    Some(drop_shadow()),
                ),
                state(
                    bevel2(C::NominalLight, C::NominalLight, C::Nominal),
                    var(C::Border),
                    var(C::TextInverse),
                    Some(drop_shadow()),
                ),
                state(
                    bevel2(C::Nominal, C::NominalDark, C::Nominal),
                    var(C::Border),
                    var(C::TextInverse),
                    None,
                ),
            )),
            // Ghost stays fill-less by contract, so its press cannot be a
            // bevel: it is a dark wash under a brightening border instead.
            // Its frame is in the legend's ink, far above the disabled
            // frame's: a faint highlight frame read as a dead verb beside
            // Cancel and Max.
            button_ghost: Some(hardware_button(
                state(Fill::none(), va(C::Text, 0.68), var(C::Text), None),
                state(
                    solid(va(C::Highlight, 0.22)),
                    va(C::Text, 0.8),
                    var(C::Text),
                    None,
                ),
                state(
                    solid(va(C::Shadow, 0.51)),
                    va(C::Text, 0.85),
                    var(C::Text),
                    None,
                ),
            )),
            panel: Some(SurfacePaint {
                // PoC panel: linear-gradient(168deg, case-2, case-0 88%, edge).
                fill: Fill::Linear {
                    base: var(C::Surface),
                    degrees: 168.0,
                    stops: vec![
                        Stop::new(var(C::SurfaceRaised), 0.0),
                        Stop::new(var(C::SurfaceSunken), 88.0),
                        Stop::new(var(C::Border), 100.0),
                    ],
                },
                border: var(C::Border),
                effect: Some(drop_shadow()),
                radius: None,
            }),
            panel_head: Some(HeadPaint {
                border: var(C::Border),
                title: var(C::Highlight),
                rule: var(C::SurfaceLit),
                tag: va(C::Highlight, 0.85),
                tag_border: va(C::Highlight, 0.4),
            }),
            list_row: Some(RowRole {
                normal: RowPaint {
                    fill: solid(va(C::Highlight, 0.15)),
                    border: va(C::Highlight, 0.25),
                },
                hovered: RowPaint {
                    fill: solid(va(C::Highlight, 0.27)),
                    border: va(C::Highlight, 0.35),
                },
                // Selection TINTS amber on this look rather than inverting.
                selected: RowPaint {
                    fill: solid(var(C::SurfaceRaised)),
                    border: va(C::Accent, 0.74),
                },
            }),
            segmented: Some(SurfacePaint {
                fill: solid(va(C::Shadow, 0.67)),
                border: var(C::Border),
                effect: None,
                radius: None,
            }),
            slider_track: Some(SliderRole {
                surface: SurfacePaint {
                    fill: solid(va(C::Shadow, 0.77)),
                    border: var(C::Border),
                    effect: None,
                    radius: None,
                },
                meter: SliderMeter::Fill { min_width: 4.0 },
                lit: var(C::NominalDark),
                // The solid fill draws nothing behind itself: the well IS the
                // unlit part.
                unlit: va(C::Shadow, 0.0),
            }),
            text_field: Some(washed_field(0.21, 0.6, 0.83, 0.31)),
            checkbox: Some(hardware_checkbox()),
            toggle: Some(ToggleRole {
                radius: None,
                knob_radius: 2.0,
                off: state(
                    solid(va(C::Shadow, 0.74)),
                    var(C::Border),
                    var(C::ControlOff),
                    None,
                ),
                on: state(
                    solid(va(C::Nominal, 0.41)),
                    var(C::Nominal),
                    var(C::Nominal),
                    None,
                ),
            }),
            badge: Some(BadgeRole {
                border_alpha: 0.67,
                fill_alpha: 0.27,
            }),
            scroll_bar: Some(BarRole {
                track: va(C::Highlight, 0.22),
                thumb: var(C::SurfaceLit),
            }),
            key_chip: Some(key_chip()),
            separator: Some(va(C::TextMuted, 0.74)),
            state_chip: Some(StateChipRole {
                // A round pip: a panel LED. A lit LED glows in its own colour;
                // a dark one is a dead lamp.
                pip_radius: 3.0,
                working: chip(
                    var(C::Nominal),
                    Some(soft_glow(C::Nominal, 0.6, 4.0)),
                    C::TextBody,
                ),
                waiting: chip(
                    var(C::Accent),
                    Some(soft_glow(C::Accent, 0.6, 4.0)),
                    C::TextBody,
                ),
                fault: chip(
                    var(C::Danger),
                    Some(soft_glow(C::Danger, 0.6, 4.0)),
                    C::TextBody,
                ),
                nav: chip(var(C::Nav), Some(soft_glow(C::Nav, 0.6, 4.0)), C::TextBody),
                off: chip(var(C::ControlOff), None, C::TextSecondary),
            }),
            icon_button: Some(IconButtonRole {
                rest: var(C::TextSecondary),
                disabled: va(C::TextSecondary, 0.6),
                hover_fill_alpha: 0.18,
                press_fill_alpha: 0.32,
                radius: 2.0,
            }),
            ring: Some(RingRole {
                hover: va(C::Accent, 0.74),
                press: var(C::Accent),
            }),
            progress_ring: Some(ProgressRingRole {
                color: va(C::Highlight, 0.95),
                stroke: 5.0,
            }),
            recipe: Some(RecipeRole {
                // A sunken well holding moulded tiles; what the recipe makes
                // sits on a lit tile under a green lamp glow.
                card: surface(solid(va(C::Shadow, 0.67)), var(C::Border), None),
                need: surface(
                    bevel2(C::Surface, C::SurfaceRaised, C::Surface),
                    var(C::Border),
                    Some(drop_shadow()),
                ),
                need_short: surface(
                    bevel2(C::DangerFaceDark, C::DangerFace, C::DangerFaceDark),
                    va(C::Danger, 0.74),
                    Some(drop_shadow()),
                ),
                out: surface(
                    bevel2(C::SurfaceRaised, C::SurfaceLit, C::Surface),
                    va(C::Nominal, 0.74),
                    Some(soft_glow(C::Nominal, 0.41, 6.0)),
                ),
                arrow: va(C::Text, 0.35),
                arrow_run: var(C::NominalDark),
                arrow_run_effect: Some(soft_glow(C::Nominal, 0.5, 4.0)),
                arrow_head: va(C::Text, 0.5),
                gain_track: va(C::Shadow, 0.77),
                gain_base: var(C::TextSecondary),
                gain_add: var(C::NominalDark),
            }),
            rules: Some(RulesRole {
                table_head: var(C::SurfaceLit),
                block: va(C::TextMuted, 0.74),
                divider: va(C::Highlight, 0.15),
            }),
            table: Some(TableRole {
                dim: var(C::TextSecondary),
            }),
            card: Some(CardRole {
                card: surface(
                    bevel2(C::Surface, C::SurfaceRaised, C::Surface),
                    var(C::Border),
                    Some(drop_shadow()),
                ),
                preview: surface(solid(var(C::SurfaceSunken)), var(C::Border), None),
            }),
            meter: Some(MeterRole { track_alpha: 0.3 }),
            scrim: Some(va(C::Shadow, 0.85)),
        },
    }
}

/// `role` with its disabled state replaced.
fn with_disabled(role: ButtonRole, disabled: StatePaint) -> ButtonRole {
    ButtonRole { disabled, ..role }
}

/// A dead danger control, in both looks: the disabled shape - no fill, no
/// effect, a dim legend - round a faint DANGER frame, so a refused or failed
/// choice reads apart from a plain dead one.
fn danger_disabled(frame: f32, legend: f32) -> StatePaint {
    state(
        Fill::none(),
        va(C::Danger, frame),
        va(C::Text, legend),
        None,
    )
}

/// The idle moulded face: a lit top falling to a shaded bottom, standing on its
/// drop shadow. The look's default surface for a neutral button.
fn hardware_face(text: ThemeColor) -> StatePaint {
    state(
        bevel3(C::Surface, C::SurfaceLit, C::Surface, C::SurfaceSunken),
        var(C::Border),
        text,
        Some(drop_shadow()),
    )
}

/// [`hardware_face`] inside a `rim` frame of its own instead of the casing's
/// black seam.
fn hardware_face_rimmed(text: ThemeColor, rim: ThemeColor) -> StatePaint {
    StatePaint {
        border: rim,
        ..hardware_face(text)
    }
}

/// The three hardware button states that differ per variant, wrapped with the
/// four this look shares.
///
/// Selection is AMBER on every variant - a selected hardware control is an
/// amber-lit moulded face whatever it does - and disabled is a bare frame
/// round a dim legend.
fn hardware_button(normal: StatePaint, hovered: StatePaint, pressed: StatePaint) -> ButtonRole {
    ButtonRole {
        normal,
        hovered,
        pressed,
        selected: hardware_amber(),
        selected_pressed: hardware_amber_pressed(),
        disabled: hardware_disabled(),
    }
}

/// Disabled: no face at all - no fill, bevel or shadow - only a faint frame
/// round a dim legend, so a dead control reads apart from every moulded live
/// one at a glance. A sunken flat face read as one more dark button, and a
/// 0.42 frame round a 0.63 legend read as a live ghost.
fn hardware_disabled() -> StatePaint {
    state(Fill::none(), va(C::Text, 0.15), va(C::Text, 0.35), None)
}

fn hardware_amber() -> StatePaint {
    state(
        bevel3(C::Accent, C::AccentLight, C::Accent, C::AccentDark),
        var(C::Border),
        var(C::TextInverse),
        Some(glow(C::Accent, 0.51)),
    )
}

fn hardware_amber_pressed() -> StatePaint {
    state(
        bevel3(C::Accent, C::AccentDark, C::Accent, C::AccentLight),
        var(C::Border),
        var(C::TextInverse),
        None,
    )
}

/// Primary is the casing's own moulded key with a LIT legend: lamp-green
/// glyphs in a lamp-green rim, on the face the neutral button wears. A
/// whole lamp-green face with dark glyphs and a glow read as a neon block
/// whose legend could not be read, and stood outside the casing family.
/// Hover brightens the legend, press sinks the key as the neutral one does,
/// and selection still wins: a selected primary button is amber, like every
/// other selected control here.
fn hardware_primary_button() -> ButtonRole {
    hardware_button(
        hardware_face_rimmed(var(C::Nominal), var(C::NominalDark)),
        state(
            bevel3(
                C::SurfaceHover,
                C::SurfaceHoverLight,
                C::SurfaceHover,
                C::SurfaceHoverDark,
            ),
            var(C::Nominal),
            var(C::NominalLight),
            Some(drop_shadow()),
        ),
        state(
            bevel2(C::SurfaceSunken, C::SurfaceSunken, C::Surface),
            var(C::NominalDark),
            var(C::Nominal),
            None,
        ),
    )
}
