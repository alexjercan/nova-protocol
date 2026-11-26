//! The detail panel: the [`SIDE_PANEL_W`] column beside a page's list or view
//! that shows the one picked thing. Top to bottom: a [`detail_head`] (name,
//! sub line, tags, a state chip), key values ([`spawn_kv`](super::spawn_kv),
//! with [`value_unit`] for a figure and its unit), sections
//! ([`spawn_block`](super::spawn_block)) and, last, the verbs in a
//! [`detail_verbs`] row that sits at the panel's foot.

use bevy::prelude::*;

use super::{
    metrics::{CONTROL_H, GAP, GAP_L, GAP_XL, SIDE_PANEL_W, TEXT, TEXT_TITLE},
    panel, text, text_toned, TextRole, ThemedRadius, ThemedText, UiText,
};
use crate::theme::{UiColorType, BORDER_W};

/// Marks a [`detail_head`]'s name.
#[derive(Component)]
pub struct DetailName;

/// Marks a [`detail_head`]'s sub line.
#[derive(Component)]
pub struct DetailSub;

/// A detail panel: [`SIDE_PANEL_W`] wide, the panel surface, [`GAP_L`]
/// padding and [`GAP_L`] between its parts. Content past its height takes
/// `overflow`: clip for a panel that fits, scroll for one that grows.
pub fn detail_panel(overflow: Overflow) -> impl Bundle {
    (
        Node {
            width: px(SIDE_PANEL_W),
            flex_shrink: 0.0,
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_L),
            padding: UiRect::all(px(GAP_L)),
            border: UiRect::all(px(BORDER_W)),
            overflow,
            ..default()
        },
        panel(),
        ThemedRadius::panel(),
    )
}

/// The head of a detail panel: `name` at title size, then `sub` dim (none
/// when empty), [`GAP`] apart on a [`CONTROL_H`] line that wraps. Spawn tags
/// and a [`state_chip`](super::state_chip) after them into the same row; a
/// tag that stands at the right end takes `margin: left auto`.
pub fn detail_head(name: &str, sub: &str) -> impl Bundle {
    let sub = sub.to_string();
    (
        Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            row_gap: px(GAP),
            min_height: px(CONTROL_H),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                DetailName,
                UiText,
                Text::new(name),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT_TITLE),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::Text),
            )),
            SpawnWith(
                move |row: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                    if !sub.is_empty() {
                        row.spawn(detail_sub(sub));
                    }
                },
            ),
        )),
    )
}

/// A dim sub line of a [`detail_head`]: a place, a range, a civilization.
/// Spawn one after the head's tags when it stands after them.
pub fn detail_sub(value: impl Into<String>) -> impl Bundle {
    (
        DetailSub,
        text_toned(value, TextRole::Body, UiColorType::TextSecondary),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
    )
}

/// The verb row at a detail panel's foot: it takes the room left above it,
/// so the verbs stand on the panel's bottom edge, [`GAP`] apart at the right
/// end, the primary verb last.
pub fn detail_verbs() -> Node {
    Node {
        margin: UiRect::top(Val::Auto),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::FlexEnd,
        column_gap: px(GAP),
        row_gap: px(GAP),
        flex_shrink: 0.0,
        ..default()
    }
}

/// A figure and its unit: `value` in the value ink, ` unit` after it dim, as
/// one text so a right-aligned cell keeps them together. Write the figure to
/// the [`Text`]; the unit is a [`TextSpan`] child.
pub fn value_unit(value: impl Into<String>, unit: &str) -> impl Bundle {
    value_unit_toned(value, unit, UiColorType::Text)
}

/// A [`value_unit`] whose figure takes `tone`: a body figure in a table
/// cell, a danger figure that is short.
pub fn value_unit_toned(value: impl Into<String>, unit: &str, tone: UiColorType) -> impl Bundle {
    (
        text_toned(value, TextRole::Value, tone),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        children![unit_span(unit)],
    )
}

/// A dim ` unit` span to put under a [`Text`]: the unit after a figure.
pub fn unit_span(unit: &str) -> impl Bundle {
    (
        UiText,
        TextSpan::new(format!(" {unit}")),
        TextFont {
            font_size: FontSize::Px(TEXT),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::TextSecondary),
    )
}

/// A dim body-size line in a detail panel or a head slot: a balance under an
/// amount row, a hint. Not a sentence about state: a figure with its name.
pub fn dim_line(value: impl Into<String>) -> impl Bundle {
    (
        text(value, TextRole::Label),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
    )
}

/// A page's row of panels: [`GAP_XL`] apart, filling the page.
pub fn page_split() -> Node {
    Node {
        flex_grow: 1.0,
        min_height: px(0),
        flex_direction: FlexDirection::Row,
        column_gap: px(GAP_XL),
        ..default()
    }
}

/// The width of a list-and-detail page's list panel, in logical px.
pub const LIST_PANEL_W: f32 = 300.0;

/// A page panel: the panel surface, [`GAP_L`] padding and [`GAP_L`] between
/// its parts, `width` wide; [`Val::Auto`] takes the width the row's other
/// panels leave. Content past its height takes `overflow`.
pub fn page_panel(width: Val, overflow: Overflow) -> impl Bundle {
    let grow = if width == Val::Auto { 1.0 } else { 0.0 };
    (
        Node {
            width,
            flex_grow: grow,
            flex_basis: if grow > 0.0 { px(0) } else { Val::Auto },
            flex_shrink: 0.0,
            min_width: px(0),
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_L),
            padding: UiRect::all(px(GAP_L)),
            border: UiRect::all(px(BORDER_W)),
            overflow,
            ..default()
        },
        panel(),
        ThemedRadius::panel(),
    )
}

/// The gap between two [`stat`]s of a [`stat_row`].
const STAT_GAP: f32 = 24.0;

/// A row of headline figures under a detail head: [`stat`]s [`STAT_GAP`]
/// apart, wrapping.
pub fn stat_row() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(STAT_GAP),
            row_gap: px(GAP),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// One headline figure of a [`stat_row`]: `label` at label size over
/// `value` at title size with its dim `unit` (none when empty). Short
/// paints the figure in the danger ink.
pub fn stat(label: &str, value: impl Into<String>, unit: &str, short: bool) -> impl Bundle {
    let unit = unit.to_string();
    let tone = if short {
        UiColorType::Danger
    } else {
        UiColorType::Text
    };
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(STAT_LINE_GAP),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                text(label.to_string(), TextRole::Label),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
            )),
            Spawn((
                UiText,
                Text::new(value),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT_TITLE),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(tone),
                Children::spawn(SpawnWith(
                    move |figure: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                        if !unit.is_empty() {
                            figure.spawn(unit_span(&unit));
                        }
                    },
                )),
            )),
        )),
    )
}

/// The gap between a [`stat`]'s label and its figure.
const STAT_LINE_GAP: f32 = 2.0;
