//! Tabs: a [`tab_strip`] of [`tab`] buttons, one of them marked
//! [`Selected`](super::Selected).
//!
//! A tab is a [`ThemedButton`](super::ThemedButton) of the default variant, so
//! the button reconciler paints the hover and the mark: a marked tab is the
//! lit, inverted face. Which tab is marked is the caller's state, and the
//! caller inserts the mark.

use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Button};

use super::{
    metrics::{CONTROL_H, GAP_S, TEXT},
    ButtonLabel, ButtonVariant, ThemedButton, UiText,
};
use crate::theme::BORDER_W;

/// The text of a [`tab`], for a caller that writes a count into it.
#[derive(Component)]
pub struct TabLabel;

/// The side padding of a tab: wider than a verb's, so a row of tabs reads as
/// pages and not as verbs.
const TAB_PAD_X: f32 = 14.0;

/// The side padding of a tab in a [`tab_padding`] tight row.
const TAB_PAD_X_TIGHT: f32 = 6.0;

/// The padding of a [`tab`]; `tight` for a row too narrow for the full
/// padding. A caller with a layout breakpoint writes it into the tab's
/// `Node`.
pub fn tab_padding(tight: bool) -> UiRect {
    let side = if tight { TAB_PAD_X_TIGHT } else { TAB_PAD_X };
    UiRect::axes(px(side), px(0))
}

/// One tab: a [`CONTROL_H`] button as wide as its label. The caller adds a
/// [`Name`], its own value marker and an observer. With `fill`, the tabs of a
/// strip share its width equally.
pub fn tab(label: &str, fill: bool) -> impl Bundle {
    (
        ThemedButton,
        ButtonVariant::Default,
        Button,
        Hovered::default(),
        Node {
            flex_grow: if fill { 1.0 } else { 0.0 },
            flex_basis: if fill { px(0) } else { Val::Auto },
            min_width: px(0),
            height: px(CONTROL_H),
            min_height: px(CONTROL_H),
            padding: tab_padding(false),
            border: UiRect::all(px(BORDER_W)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.0,
            overflow: Overflow::clip(),
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        children![(
            ButtonLabel,
            TabLabel,
            UiText,
            Text::new(label),
            TextLayout {
                linebreak: LineBreak::NoWrap,
                ..default()
            },
            TextFont {
                font_size: FontSize::Px(TEXT),
                ..default()
            },
            TextColor(Color::NONE),
        )],
    )
}

/// The row a set of [`tab`]s sits in, [`GAP_S`] apart. The strip draws no
/// frame: each tab carries its own line.
pub fn tab_strip() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(GAP_S),
        flex_shrink: 0.0,
        ..default()
    }
}
