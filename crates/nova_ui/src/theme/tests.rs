//! The theme format, its resolver and its registry, proved on the two shipped
//! themes and on the smallest hand-written ones that isolate one rule each.
//!
//! The claims here are the ones a mod author depends on: what a theme file
//! decodes to, what an omitted alpha means, which theme a role comes from, what
//! a redeclared role does to the states it does not mention, and what happens
//! when the selected theme goes away.

use bevy::prelude::*;

use super::{
    base::{base_ui_themes, phosphor_theme},
    config::{
        BadgeRole, CheckMark, CheckboxRole, ColorValue, Fill, ProgressRingRole, RowPaint, RowRole,
        SliderMeter, ThemeColor, UiColorType, UiMetrics, UiPalette, UiRoles, UiThemeConfig,
        HARDWARE_THEME_ID, PHOSPHOR_THEME_ID,
    },
    registry::{GameUiThemes, SelectedUiTheme, UiThemeDiagnostic},
    resolve::{lint_theme, resolve_theme, RowState, UiMetric},
    ActiveUiTheme,
};
use crate::NovaUiPlugin;

/// A derived theme with nothing of its own - the minimum a mod ships to say
/// "the phosphor look, but".
fn derived(id: &str, roles: UiRoles) -> UiThemeConfig {
    UiThemeConfig {
        id: id.to_string(),
        name: id.to_string(),
        inherit: Some(PHOSPHOR_THEME_ID.to_string()),
        palette: UiPalette::default(),
        metrics: None,
        roles,
    }
}

/// A flat row paint, so a test can say "this row, this colour" in one line.
fn row(hex: &str) -> RowPaint {
    RowPaint {
        fill: Fill::solid(ThemeColor::literal(hex)),
        border: ThemeColor::literal_alpha(hex, 0.5),
    }
}

/// A theme file is ORDINARY RON content: the `Content::UiTheme` wrapper, the
/// enum-tagged colour values, and `deny_unknown_fields` on every struct. Decode
/// is what a mod author's file goes through, so it is proved on text rather
/// than on a builder.
#[test]
fn a_theme_decodes_from_authored_ron() {
    let authored = r##"(
        id: "wildcat/amber_crt",
        name: "Amber CRT",
        inherit: Some("base/phosphor"),
        palette: (
            text: "#ffb84a",
        ),
        metrics: None,
        roles: (
            separator: Some((value: Variable(text), alpha: 0.25)),
        ),
    )"##;
    let config: UiThemeConfig = ron::from_str(authored).expect("the theme decodes");
    assert_eq!(config.id, "wildcat/amber_crt");
    assert_eq!(config.inherit.as_deref(), Some(PHOSPHOR_THEME_ID));
    assert_eq!(config.palette.get(UiColorType::Text), Some("#ffb84a"));
    assert_eq!(
        config.palette.get(UiColorType::Surface),
        None,
        "a colour the file leaves out is inherited"
    );
    assert!(config.metrics.is_none(), "a derived theme may omit metrics");
    let separator = config.roles.separator.expect("the one role it declares");
    assert_eq!(separator.value, ColorValue::Variable(UiColorType::Text));
    assert!((separator.alpha - 0.25).abs() < f32::EPSILON);
}

/// A theme may not size anything: the layout fields an older theme set (the
/// border width, the slider height, the badge padding, border and brackets) no
/// longer parse, so a mod that still sets them fails at load and lint instead
/// of moving a control.
#[test]
fn a_theme_that_sets_a_size_is_refused() {
    for authored in ["(border_width: 1.0, radius: 2.0, panel_radius: 2.0)"] {
        assert!(
            ron::from_str::<UiMetrics>(authored).is_err(),
            "metrics decoded with a border width: {authored}"
        );
    }
    for authored in [
        "(bracketed: true, border_alpha: 0.0, fill_alpha: 0.0)",
        "(padding_x: 2.0, border_alpha: 0.0, fill_alpha: 0.0)",
        "(border_width: 1.0, border_alpha: 0.0, fill_alpha: 0.0)",
    ] {
        assert!(
            ron::from_str::<BadgeRole>(authored).is_err(),
            "a badge decoded with a size: {authored}"
        );
    }
}

/// A disabled button must read as dead in every theme: both shipped themes
/// pass the lint, and a theme whose disabled ghost wears its live face, or a
/// legend above half the live one's authored coverage, is refused by name.
#[test]
fn a_disabled_button_that_looks_live_fails_the_lint() {
    let themes = base_ui_themes();
    for theme in &themes {
        assert_eq!(
            lint_theme(theme, &themes),
            Vec::new(),
            "{} lints clean",
            theme.id
        );
    }

    let phosphor = themes
        .iter()
        .find(|theme| theme.id == PHOSPHOR_THEME_ID)
        .expect("phosphor ships");
    let mut ghost = phosphor
        .roles
        .button_ghost
        .clone()
        .expect("phosphor paints a ghost");
    ghost.disabled = ghost.normal.clone();
    let mut registered = themes.clone();
    let live = derived(
        "t/live_disabled",
        UiRoles {
            button_ghost: Some(ghost),
            ..UiRoles::default()
        },
    );
    registered.push(live.clone());
    let issues = lint_theme(&live, &registered);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("button_ghost"), "{}", issues[0]);

    // 0.63 resolves near 0.36 of linear alpha, under half; the lint judges
    // the authored 0.63, which drew a dead Max as a live one.
    let mut bright = phosphor
        .roles
        .button_ghost
        .clone()
        .expect("phosphor paints a ghost");
    bright.disabled.text = ThemeColor::var_alpha(UiColorType::Text, 0.63);
    let bright = derived(
        "t/bright_disabled",
        UiRoles {
            button_ghost: Some(bright),
            ..UiRoles::default()
        },
    );
    registered.push(bright.clone());
    let issues = lint_theme(&bright, &registered);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].message.contains("button_ghost"), "{}", issues[0]);
}

/// A disabled icon glyph must read as dead and stay visible: the rest glyph's
/// colour at half to 0.7 of its coverage. The 0.4 muted check vanished on a
/// hardware row; a full one reads as live; another ink is refused.
#[test]
fn a_disabled_icon_glyph_that_vanishes_or_looks_live_fails_the_lint() {
    let themes = base_ui_themes();
    let phosphor = themes
        .iter()
        .find(|theme| theme.id == PHOSPHOR_THEME_ID)
        .expect("phosphor ships");
    let base = phosphor
        .roles
        .icon_button
        .clone()
        .expect("phosphor paints an icon button");
    let mut registered = themes.clone();
    for (id, disabled) in [
        (
            "t/faint_icon",
            ThemeColor::var_alpha(UiColorType::TextMuted, 0.4),
        ),
        ("t/live_icon", ThemeColor::var(UiColorType::TextMuted)),
        (
            "t/other_ink_icon",
            ThemeColor::var_alpha(UiColorType::Text, 0.6),
        ),
    ] {
        let mut icon = base.clone();
        icon.disabled = disabled;
        let theme = derived(
            id,
            UiRoles {
                icon_button: Some(icon),
                ..UiRoles::default()
            },
        );
        registered.push(theme.clone());
        let issues = lint_theme(&theme, &registered);
        assert_eq!(issues.len(), 1, "{id}: {issues:?}");
        assert!(issues[0].message.contains("icon_button"), "{}", issues[0]);
    }
}

/// An unknown field is REFUSED rather than ignored - a typo in a theme file is
/// an authoring error, not a silently missing colour.
#[test]
fn an_unknown_theme_field_is_refused() {
    let authored = r##"(
        id: "wildcat/typo",
        name: "Typo",
        inherit: Some("base/phosphor"),
        palette: (),
        metrics: None,
        roles: (),
        glow: 3.0,
    )"##;
    ron::from_str::<UiThemeConfig>(authored).expect_err("an unknown field must be refused");
}

/// An omitted alpha means OPAQUE, and a written one OVERWRITES rather than
/// multiplying - so the same variable at `0.12` reads the same in every theme
/// that defines it.
#[test]
fn an_omitted_alpha_is_opaque_and_a_written_one_replaces_it() {
    let opaque: ThemeColor =
        ron::from_str(r#"(value: Variable(text))"#).expect("the colour decodes");
    assert!((opaque.alpha - 1.0).abs() < f32::EPSILON);

    let mut themes = base_ui_themes();
    themes.push(derived(
        "t/alpha",
        UiRoles {
            separator: Some(ThemeColor::var_alpha(UiColorType::Text, 0.25)),
            ..UiRoles::default()
        },
    ));
    let theme = resolve_theme("t/alpha", &themes).expect("it resolves");
    let primary = theme.color(UiColorType::Text);
    assert_eq!(
        theme.separator(),
        primary.with_alpha(super::css_alpha(0.25)),
        "the authored alpha replaces the variable's own"
    );
}

/// A palette variable resolves through the chain, and a LITERAL resolves
/// without one - the two halves of `ColorValue`.
#[test]
fn a_colour_resolves_from_the_palette_or_from_a_literal() {
    let mut themes = base_ui_themes();
    themes.push(derived(
        "t/literal",
        UiRoles {
            separator: Some(ThemeColor::literal("#112233")),
            ..UiRoles::default()
        },
    ));
    let theme = resolve_theme("t/literal", &themes).expect("it resolves");
    assert_eq!(theme.separator(), Color::srgb_u8(0x11, 0x22, 0x33));
}

/// An unknown palette name is refused when the file is read, in a role and in
/// the palette alike: the set is closed, so nothing can name a colour no theme
/// has.
#[test]
fn an_unknown_palette_name_is_refused() {
    ron::from_str::<ThemeColor>(r#"(value: Variable(nosuchcolour))"#)
        .expect_err("an unknown colour in a role is refused");
    ron::from_str::<UiPalette>(r##"(nosuchcolour: "#112233")"##)
        .expect_err("an unknown colour in a palette is refused");
}

/// Every palette colour reads in a file by the name the editor and the docs
/// show, and back.
#[test]
fn every_palette_colour_reads_by_its_name() {
    for &color in UiColorType::ALL {
        let written = ron::to_string(&color).expect("the colour writes");
        assert_eq!(written, color.name());
        assert_eq!(UiColorType::from_name(color.name()), Some(color));
    }
}

/// A derived theme inherits every role it omits, and its palette override
/// reaches the INHERITED roles too - that is what makes a two-line recolour a
/// complete theme.
#[test]
fn a_derived_theme_inherits_roles_and_recolours_them() {
    let mut themes = base_ui_themes();
    let mut recolour = derived("t/amber", UiRoles::default());
    recolour.palette.text = Some("#ffb84a".to_string());
    themes.push(recolour);

    let base = resolve_theme(PHOSPHOR_THEME_ID, &themes).expect("base resolves");
    let child = resolve_theme("t/amber", &themes).expect("the child resolves");
    assert_eq!(
        child.color(UiColorType::Text),
        Color::srgb_u8(0xff, 0xb8, 0x4a)
    );
    assert_ne!(
        child.list_row(RowState::Selected).fill.base,
        base.list_row(RowState::Selected).fill.base,
        "an inherited role is re-resolved against the child's palette"
    );
    assert_eq!(
        child.metric(UiMetric::Radius),
        base.metric(UiMetric::Radius),
        "metrics it does not declare stay the parent's"
    );
}

/// A role a theme DOES declare replaces the inherited one COMPLETELY - every
/// state of it, not the ones it mentioned. A half-inherited role is how a
/// control ends up painted in two looks at once.
#[test]
fn a_redeclared_role_replaces_every_state_of_it() {
    let mut themes = base_ui_themes();
    themes.push(derived(
        "t/rows",
        UiRoles {
            list_row: Some(RowRole {
                normal: row("#101010"),
                hovered: row("#202020"),
                selected: row("#303030"),
            }),
            ..UiRoles::default()
        },
    ));
    let theme = resolve_theme("t/rows", &themes).expect("it resolves");
    assert_eq!(
        theme.list_row(RowState::Normal).fill.base,
        Color::srgb_u8(0x10, 0x10, 0x10)
    );
    assert_eq!(
        theme.list_row(RowState::Hovered).fill.base,
        Color::srgb_u8(0x20, 0x20, 0x20)
    );
    assert_eq!(
        theme.list_row(RowState::Selected).fill.base,
        Color::srgb_u8(0x30, 0x30, 0x30),
        "the declared role's own selected state, not the parent's"
    );
}

/// An inheritance CYCLE is named and refused rather than hung on.
#[test]
fn an_inheritance_cycle_is_refused() {
    let mut a = derived("t/a", UiRoles::default());
    a.inherit = Some("t/b".to_string());
    let mut b = derived("t/b", UiRoles::default());
    b.inherit = Some("t/a".to_string());
    let issue = resolve_theme("t/a", &[a, b]).expect_err("a cycle is refused");
    assert!(
        issue.message.contains("cycle"),
        "the finding must say what it is: {issue}"
    );
}

/// An unknown PARENT is refused, and the finding names the theme that named it
/// rather than the missing id - that is the file an author has to fix.
#[test]
fn an_unknown_parent_is_refused() {
    let mut orphan = derived("t/orphan", UiRoles::default());
    orphan.inherit = Some("nobody/theme".to_string());
    let issue = resolve_theme("t/orphan", &[orphan]).expect_err("an unknown parent is refused");
    assert_eq!(issue.theme, "t/orphan");
    assert!(
        issue.message.contains("nobody/theme"),
        "the finding must name the parent: {issue}"
    );
}

/// A ROOT theme must be complete: an incomplete one is refused at resolve, and
/// the content lint reports the same sentence.
#[test]
fn an_incomplete_root_theme_is_refused_and_linted() {
    let bare = UiThemeConfig {
        id: "t/bare".to_string(),
        name: "Bare".to_string(),
        inherit: None,
        palette: UiPalette::default(),
        metrics: Some(UiMetrics {
            radius: 2.0,
            panel_radius: 10.0,
        }),
        roles: UiRoles::default(),
    };
    let registered = vec![bare.clone()];
    let issue = resolve_theme("t/bare", &registered).expect_err("an empty root is refused");
    assert!(
        issue.message.contains("palette"),
        "the first thing missing is the palette: {issue}"
    );
    assert_eq!(
        lint_theme(&bare, &registered),
        vec![issue],
        "the lint reports the sentence the resolver produced"
    );
}

/// Button state precedence is resolved in ONE place, so an observer and the
/// theme reconciler cannot disagree about a pressed-and-selected-and-disabled
/// button.
#[test]
fn button_state_precedence_is_resolved_once() {
    use super::resolve::ButtonState;

    assert_eq!(
        ButtonState::resolve(true, true, true, true),
        ButtonState::Disabled,
        "disabled outranks everything"
    );
    assert_eq!(
        ButtonState::resolve(false, true, true, true),
        ButtonState::SelectedPressed
    );
    assert_eq!(
        ButtonState::resolve(false, true, false, true),
        ButtonState::Pressed
    );
    assert_eq!(
        ButtonState::resolve(false, false, true, true),
        ButtonState::Selected
    );
    assert_eq!(
        ButtonState::resolve(false, false, false, true),
        ButtonState::Hovered
    );
    assert_eq!(
        ButtonState::resolve(false, false, false, false),
        ButtonState::Normal
    );
}

/// BOTH shipped themes resolve every role and every palette colour.
/// This is the coverage contract: a role added to `UiRoles` that neither base
/// theme declares fails here rather than on somebody's screen.
#[test]
fn both_base_themes_resolve_completely() {
    let themes = base_ui_themes();
    for id in [PHOSPHOR_THEME_ID, HARDWARE_THEME_ID] {
        let theme = resolve_theme(id, &themes).unwrap_or_else(|issue| panic!("{issue}"));
        assert_eq!(theme.id(), id);
        assert!(!theme.name().is_empty(), "{id} needs a picker label");
        for &color in UiColorType::ALL {
            assert_ne!(
                theme.color(color),
                Color::NONE,
                "{id} leaves {color:?} unpainted"
            );
        }
    }
}

/// The base phosphor look has no round box corner: every radius a box reads
/// from it is zero. The radius fields stay in the format, so the hardware look
/// and a mod theme still round theirs.
#[test]
fn the_phosphor_theme_draws_every_box_corner_square() {
    let themes = base_ui_themes();
    let phosphor = resolve_theme(PHOSPHOR_THEME_ID, &themes).expect("phosphor resolves");
    for (name, radius) in box_corners(&phosphor) {
        assert_eq!(radius, 0.0, "the phosphor {name} corner is round");
    }
}

/// Hardware rounds every box by ONE small radius: a theme that kept a pill
/// toggle beside 2 px buttons reads as two looks glued together.
#[test]
fn the_hardware_theme_rounds_every_box_corner_by_one_small_radius() {
    let themes = base_ui_themes();
    let hardware = resolve_theme(HARDWARE_THEME_ID, &themes).expect("hardware resolves");
    let control = hardware.metric(UiMetric::Radius);
    assert!(
        control > 0.0 && control <= 2.0,
        "the hardware corner is small and not square, got {control}"
    );
    for (name, radius) in box_corners(&hardware) {
        assert_eq!(
            radius, control,
            "the hardware {name} corner left the family"
        );
    }
}

/// Every box corner a theme authors, by role.
fn box_corners(theme: &ActiveUiTheme) -> [(&'static str, f32); 9] {
    [
        ("control", theme.metric(UiMetric::Radius)),
        ("panel", theme.metric(UiMetric::PanelRadius)),
        ("panel surface", theme.panel().radius),
        ("segmented", theme.segmented().radius),
        ("slider track", theme.slider_track().surface.radius),
        ("checkbox", theme.checkbox().radius),
        ("toggle track", theme.toggle().radius),
        ("toggle knob", theme.toggle().knob_radius),
        ("icon button", theme.icon_button().radius),
    ]
}

/// The two shipped looks differ in SHAPE, not only in colour - the blocks/fill
/// meter and the bare-word/chip tag are the authored difference, and a theme
/// that flattened them would be the same look twice.
#[test]
fn the_two_base_themes_differ_in_shape() {
    let themes = base_ui_themes();
    let phosphor = resolve_theme(PHOSPHOR_THEME_ID, &themes).expect("phosphor resolves");
    let hardware = resolve_theme(HARDWARE_THEME_ID, &themes).expect("hardware resolves");
    assert!(
        matches!(phosphor.slider_track().meter, SliderMeter::Blocks { .. }),
        "the terminal draws a block meter"
    );
    assert!(
        matches!(hardware.slider_track().meter, SliderMeter::Fill { .. }),
        "the hardware look draws a solid fill"
    );
    assert_eq!(
        phosphor.badge().border_alpha,
        0.0,
        "the terminal writes the bare word"
    );
    assert!(
        hardware.badge().border_alpha > 0.0,
        "the casing draws a chip"
    );
    let (terminal_box, casing_box) = (phosphor.checkbox(), hardware.checkbox());
    assert_ne!(
        (terminal_box.size, &terminal_box.mark),
        (casing_box.size, &casing_box.mark),
        "the two checkboxes are one shape"
    );
    assert!(
        casing_box
            .state(super::OnOff::On, false)
            .mark_shadow
            .is_some()
            && terminal_box
                .state(super::OnOff::On, false)
                .mark_shadow
                .is_none(),
        "the casing's checked lamp glows; the terminal's square does not"
    );
}

/// The phosphor checkbox role, for a test to break one rule of.
fn phosphor_checkbox() -> CheckboxRole {
    phosphor_theme()
        .roles
        .checkbox
        .expect("phosphor declares a checkbox")
}

/// The lint's finding for a derived theme that redeclares only its checkbox.
fn checkbox_findings(checkbox: CheckboxRole) -> Vec<String> {
    let child = derived(
        "test/box",
        UiRoles {
            checkbox: Some(checkbox),
            ..UiRoles::default()
        },
    );
    let themes = vec![phosphor_theme(), child.clone()];
    lint_theme(&child, &themes)
        .into_iter()
        .map(|issue| issue.to_string())
        .collect()
}

/// A checkbox's shape is the theme's, so the theme can get it wrong: a frame
/// and inset that leave no room for the mark, or a corner wider than half the
/// box, would paint a blank or a blob. The lint refuses both by name.
#[test]
fn a_checkbox_with_no_room_for_its_mark_is_refused() {
    let cramped = CheckboxRole {
        size: 6.0,
        border_width: 1.0,
        mark: CheckMark::Square {
            inset: 2.0,
            radius: 0.0,
        },
        ..phosphor_checkbox()
    };
    let findings = checkbox_findings(cramped);
    assert!(
        findings
            .iter()
            .any(|f| f.contains("checkbox") && f.contains("square mark")),
        "a 0 px mark passed: {findings:?}"
    );

    let blob = CheckboxRole {
        radius: 8.0,
        ..phosphor_checkbox()
    };
    let findings = checkbox_findings(blob);
    assert!(
        findings
            .iter()
            .any(|f| f.contains("checkbox") && f.contains("radius")),
        "a corner wider than half the box passed: {findings:?}"
    );
    assert!(checkbox_findings(phosphor_checkbox()).is_empty());
}

/// A fill slider's `min_width` is theme shape, so the lint refuses one below 0
/// by name, as it does a block meter with no blocks.
#[test]
fn a_slider_meter_with_a_negative_min_width_is_refused() {
    let findings = |meter: SliderMeter| -> Vec<String> {
        let mut track = phosphor_theme()
            .roles
            .slider_track
            .expect("phosphor declares a slider track");
        track.meter = meter;
        let child = derived(
            "test/slider",
            UiRoles {
                slider_track: Some(track),
                ..UiRoles::default()
            },
        );
        let themes = vec![phosphor_theme(), child.clone()];
        lint_theme(&child, &themes)
            .into_iter()
            .map(|issue| issue.to_string())
            .collect()
    };
    let refused = findings(SliderMeter::Fill { min_width: -1.0 });
    assert!(
        refused
            .iter()
            .any(|f| f.contains("slider_track") && f.contains("min_width")),
        "a negative min_width passed: {refused:?}"
    );
    let refused = findings(SliderMeter::Blocks {
        segments: 0,
        gap: 2.0,
    });
    assert!(
        refused.iter().any(|f| f.contains("slider_track")),
        "a block meter with no blocks passed: {refused:?}"
    );
    assert!(findings(SliderMeter::Fill { min_width: 4.0 }).is_empty());
}

/// A progress ring's stroke is theme shape: the lint refuses a band of no
/// width, which would draw nothing while a lock charges.
#[test]
fn a_progress_ring_with_no_stroke_is_refused() {
    let findings = |stroke: f32| -> Vec<String> {
        let child = derived(
            "test/progress_ring",
            UiRoles {
                progress_ring: Some(ProgressRingRole {
                    color: ThemeColor::var(UiColorType::Highlight),
                    stroke,
                }),
                ..UiRoles::default()
            },
        );
        let themes = vec![phosphor_theme(), child.clone()];
        lint_theme(&child, &themes)
            .into_iter()
            .map(|issue| issue.to_string())
            .collect()
    };
    for stroke in [0.0, -1.0, f32::NAN] {
        let refused = findings(stroke);
        assert!(
            refused
                .iter()
                .any(|f| f.contains("progress_ring") && f.contains("stroke")),
            "a {stroke} px stroke passed: {refused:?}"
        );
    }
    assert!(findings(5.0).is_empty());
}

/// A checked box must show a mark that the unchecked box does not: a theme
/// whose checked mark is clear, or the same as the unchecked one, would draw
/// every box unchecked.
#[test]
fn a_checkbox_whose_checked_mark_does_not_show_is_refused() {
    let mut dark = phosphor_checkbox();
    dark.on.mark = ThemeColor::var_alpha(UiColorType::Text, 0.0);
    let findings = checkbox_findings(dark);
    assert!(
        findings.iter().any(|f| f.contains("'on' mark")),
        "a clear checked mark passed: {findings:?}"
    );

    let mut same = phosphor_checkbox();
    same.on_hovered.mark = same.off_hovered.mark.clone();
    let findings = checkbox_findings(same);
    assert!(
        findings.iter().any(|f| f.contains("'on_hovered' mark")),
        "a checked mark equal to the unchecked one passed: {findings:?}"
    );
}

/// Every checkbox field is required: a role that leaves out its size does not
/// decode, so the content lint refuses the file before anything draws.
#[test]
fn a_checkbox_without_its_size_does_not_decode() {
    let authored = ron::to_string(&phosphor_checkbox()).expect("the role encodes");
    assert!(ron::from_str::<CheckboxRole>(&authored).is_ok());
    let sizeless = authored.replacen("size:14.0,", "", 1);
    assert_ne!(sizeless, authored, "the encoded role names its size");
    assert!(
        ron::from_str::<CheckboxRole>(&sizeless).is_err(),
        "a checkbox without a size decoded"
    );
}

/// A mod declaring an existing id RESTYLES it in place; a new id ADDS a look.
/// The Settings picker reads this order, so the shipped default has to stay
/// first in it.
#[test]
fn a_mod_overlays_by_id_and_keeps_the_order() {
    let mut themes = base_ui_themes();
    let base_count = themes.len();
    let mut restyle = base_ui_themes()
        .into_iter()
        .find(|t| t.id == PHOSPHOR_THEME_ID)
        .expect("phosphor ships");
    restyle.name = "Wildcat Phosphor".to_string();
    // What the merge does: overlay in place by id, push a new id.
    match themes.iter_mut().find(|t| t.id == restyle.id) {
        Some(existing) => *existing = restyle,
        None => themes.push(restyle),
    }
    themes.push(derived("wildcat/amber", UiRoles::default()));

    let registry = GameUiThemes(themes);
    assert_eq!(
        registry.listed().len(),
        base_count + 1,
        "a restyle replaces rather than adds"
    );
    assert_eq!(
        registry.listed()[0],
        (PHOSPHOR_THEME_ID, "Wildcat Phosphor"),
        "the restyled default keeps the first row"
    );
}

/// A headless app with the registry wired the way the game wires it.
fn themed_app(themes: Vec<UiThemeConfig>, selected: &str) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, NovaUiPlugin));
    app.insert_resource(GameUiThemes(themes));
    app.insert_resource(SelectedUiTheme(selected.to_string()));
    app.update();
    app
}

/// The selection resolves into the LIVE theme, and moving it moves the live
/// theme in the SAME frame - that is what a widget reconciler runs after.
#[test]
fn moving_the_selection_publishes_the_new_theme() {
    let mut app = themed_app(base_ui_themes(), PHOSPHOR_THEME_ID);
    assert_eq!(
        app.world().resource::<ActiveUiTheme>().id(),
        PHOSPHOR_THEME_ID
    );

    *app.world_mut().resource_mut::<SelectedUiTheme>() =
        SelectedUiTheme(HARDWARE_THEME_ID.to_string());
    app.update();
    assert_eq!(
        app.world().resource::<ActiveUiTheme>().id(),
        HARDWARE_THEME_ID
    );
    assert!(
        app.world().resource::<UiThemeDiagnostic>().0.is_none(),
        "a selection that resolved reports nothing"
    );
}

/// A selection that no longer resolves - a mod turned off since the setting was
/// saved - falls back to `base/phosphor` and SAYS WHY. A player whose theme
/// silently reverted cannot tell a broken mod from a forgotten setting.
#[test]
fn a_selection_that_is_gone_falls_back_and_says_why() {
    let mut themes = base_ui_themes();
    themes.push(derived("wildcat/amber", UiRoles::default()));
    let mut app = themed_app(themes, "wildcat/amber");
    assert_eq!(
        app.world().resource::<ActiveUiTheme>().id(),
        "wildcat/amber"
    );

    // The mod is disabled: the merge republishes the registry without it.
    *app.world_mut().resource_mut::<GameUiThemes>() = GameUiThemes(base_ui_themes());
    app.update();

    assert_eq!(
        app.world().resource::<ActiveUiTheme>().id(),
        PHOSPHOR_THEME_ID,
        "the fallback paints the shipped default"
    );
    let diagnostic = app.world().resource::<UiThemeDiagnostic>();
    let issue = diagnostic.0.as_ref().expect("the player is told why");
    assert_eq!(issue.theme, "wildcat/amber");
    assert_eq!(
        app.world().resource::<SelectedUiTheme>().0,
        "wildcat/amber",
        "the SELECTION is untouched, so re-enabling the mod restores the look"
    );
}

/// A badge role is alpha alone, and it resolves without touching the palette -
/// so a theme may declare one without repeating a colour.
#[test]
fn a_badge_role_is_alpha_alone() {
    let mut themes = base_ui_themes();
    themes.push(derived(
        "t/badge",
        UiRoles {
            badge: Some(BadgeRole {
                border_alpha: 0.5,
                fill_alpha: 0.25,
            }),
            ..UiRoles::default()
        },
    ));
    let theme = resolve_theme("t/badge", &themes).expect("it resolves");
    let badge = theme.badge();
    assert!((badge.fill_alpha - 0.25).abs() < f32::EPSILON);
}

/// The two shipped looks disagree on the ink and the surfaces, not only on
/// their role tables.
///
/// The screens paint their text and their surfaces through these colours, so
/// two themes that share them cannot differ wherever a screen asks by job -
/// which is how the hardware look kept drawing green labels, green body copy
/// and a green mods preview under a moulded grey casing.
#[test]
fn the_two_shipped_looks_do_not_share_one_semantic_palette() {
    let themes = base_ui_themes();
    let phosphor = resolve_theme(PHOSPHOR_THEME_ID, &themes).expect("phosphor resolves");
    let hardware = resolve_theme(HARDWARE_THEME_ID, &themes).expect("hardware resolves");

    // The amber family is the selection in both, red is danger in both, blue is
    // comms in both, cyan is what the player owns in both, and a lamp that is on is green in both. Those are the
    // meaning, not the look.
    let shared = [
        UiColorType::Accent,
        UiColorType::AccentLight,
        UiColorType::AccentDark,
        UiColorType::Danger,
        UiColorType::Info,
        UiColorType::Nav,
        UiColorType::Nominal,
    ];
    for color in shared {
        assert_eq!(
            phosphor.color(color),
            hardware.color(color),
            "{color:?} carries a meaning both looks keep"
        );
    }
    let look = [
        UiColorType::Text,
        UiColorType::TextBody,
        UiColorType::TextSecondary,
        UiColorType::TextMuted,
        UiColorType::TextInverse,
        UiColorType::Surface,
        UiColorType::Background,
    ];
    for color in look {
        assert_ne!(
            phosphor.color(color),
            hardware.color(color),
            "{color:?} is the same in both looks, so no screen painting \
             through it can tell them apart"
        );
    }
}

/// `Nominal` is the lit/healthy tone, and it is NOT the `Text` ink.
///
/// A screen that wanted "good" used to ask for the ink because on a phosphor
/// screen the ink happens to be green. On the casing the ink is bone white, and
/// that turned every ONLINE badge and every enabled dependency white.
#[test]
fn the_lit_tone_is_not_the_ink_on_a_look_whose_ink_is_not_green() {
    let themes = base_ui_themes();
    let hardware = resolve_theme(HARDWARE_THEME_ID, &themes).expect("hardware resolves");
    assert_ne!(
        hardware.color(UiColorType::Nominal),
        hardware.color(UiColorType::Text),
        "the hardware lamp and the hardware ink must be two colours"
    );

    let phosphor = resolve_theme(PHOSPHOR_THEME_ID, &themes).expect("phosphor resolves");
    assert_eq!(
        phosphor.color(UiColorType::Nominal),
        phosphor.color(UiColorType::Text),
        "on a phosphor screen they are the same green, and that is the trap"
    );
}

/// Theme blurs are CSS blur radii. Bevy's shadow takes the Gaussian's standard
/// deviation, half the CSS radius, so the page's 7 px glow draws at 3.5.
#[test]
fn a_theme_blur_draws_at_half_its_css_radius() {
    use super::resolve::{ButtonState, ThemeButton};
    let themes = base_ui_themes();
    let phosphor = resolve_theme(PHOSPHOR_THEME_ID, &themes).expect("phosphor resolves");
    let glow = phosphor
        .button(ThemeButton::Primary, ButtonState::Normal)
        .shadow
        .clone()
        .expect("the phosphor primary glows");
    assert_eq!(glow.0[0].blur_radius, Val::Px(3.5));
}
