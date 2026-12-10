//! Shared menu widget primitives: the button constructors every menu surface
//! spawns, and the chip of its back-out key. Every button's voice is
//! `nova_gameplay`'s `ButtonCuePlugin`.

use bevy::prelude::*;
use nova_input::prelude::{gamepad_label, InputDeviceType};
use nova_ui::{
    theme::UiColorType,
    widget::{
        button_stack,
        metrics::{CONTROL_H, GAP, GAP_L, GAP_S, PANEL_PAD_MENU},
        ButtonCueType, ButtonSpec, ButtonVariant, KeyChipLabel, ThemedText, UiText,
    },
};

/// Marks a [`back_button`], whose key chip names the back-out input of the
/// device the player pressed last.
#[derive(Component)]
pub(crate) struct MenuBackChip;

/// Marks the root of a main-menu screen that sits over the menu card: Settings,
/// Mods, Scenarios, Load and Lessons. Back hides it, and so does Escape
/// ([`back_out_of_the_menu_screen`](crate::back_out::back_out_of_the_menu_screen)).
#[derive(Component)]
pub(crate) struct MenuScreen;

/// Hide a menu screen: the body of every Back button that closes one.
pub(crate) fn close_screen(visibility: &mut Visibility) {
    *visibility = Visibility::Hidden;
}

/// The main-menu / pause / outcome button: a [`ButtonSpec::menu`] button that
/// fills its column.
pub(crate) fn button(text: &str) -> impl Bundle {
    nova_ui::widget::button(ButtonSpec::menu(text).fill())
}

/// A menu button carrying an emphasis variant (primary call-to-action / danger)
/// and an optional trailing key-chip, at the menu size.
pub(crate) fn button_variant(text: &str, variant: ButtonVariant, key: Option<&str>) -> impl Bundle {
    let mut spec = ButtonSpec::menu(text).fill();
    spec.variant = variant;
    if let Some(key) = key {
        spec = spec.key(key);
    }
    nova_ui::widget::button(spec)
}

/// A danger button at the control size, beside the other verbs of a details
/// pane. [`button_variant`] is the menu-column size.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn danger_button(text: &str) -> impl Bundle {
    nova_ui::widget::button(ButtonSpec::control(text).danger().fill())
}

/// The key a back-out answers to. Escape is fixed by design (see
/// `toggle_pause`), so the chip may name it as a literal.
pub(crate) const BACK_KEY: &str = "Esc";

/// The pad button a back-out answers to, fixed like [`BACK_KEY`].
pub(crate) const BACK_PAD_BUTTON: GamepadButton = GamepadButton::East;

/// Name the back-out input of the device the player pressed last on every
/// [`back_button`] chip: [`BACK_KEY`] at the desk, [`BACK_PAD_BUTTON`] on a
/// pad. Repaints on a device change and on a new button.
pub(crate) fn refresh_back_keys(
    device: Res<InputDeviceType>,
    q_new: Query<(), Added<MenuBackChip>>,
    q_back: Query<Entity, With<MenuBackChip>>,
    q_children: Query<&Children>,
    mut q_label: Query<&mut Text, With<KeyChipLabel>>,
) {
    if !device.is_changed() && q_new.is_empty() {
        return;
    }
    let key = match *device {
        InputDeviceType::Desk => BACK_KEY.to_string(),
        InputDeviceType::Pad => gamepad_label(BACK_PAD_BUTTON),
    };
    for button in &q_back {
        for node in q_children.iter_descendants(button) {
            if let Ok(mut text) = q_label.get_mut(node) {
                if text.0 != key {
                    text.0.clone_from(&key);
                }
            }
        }
    }
}

/// A menu button that pops the panel it sits on: [`button`] in the
/// [`ButtonCueType::Back`] voice, and a trailing [`BACK_KEY`] chip because
/// Escape runs it. A button that pops but is not the one Escape runs is a plain
/// [`button`] with [`ButtonCueType::Back`].
pub(crate) fn back_button(text: &str) -> impl Bundle {
    (
        button_variant(text, ButtonVariant::Default, Some(BACK_KEY)),
        ButtonCueType::Back,
        MenuBackChip,
    )
}

/// A dialog panel's node: `width` wide, the menu padding, its parts centred and
/// [`GAP_L`] apart, so the title stands off the text and the text off the
/// answers.
pub(crate) fn dialog_node(width: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        width: px(width),
        row_gap: px(GAP_L),
        padding: UiRect::all(px(PANEL_PAD_MENU)),
        border: UiRect::all(px(nova_ui::theme::BORDER_W)),
        ..default()
    }
}

/// A dialog's words: the title, the text under it and its list, centred and
/// [`GAP`] apart, as wide as the dialog so a long line wraps inside it.
pub(crate) fn dialog_text(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            align_self: AlignSelf::Stretch,
            row_gap: px(GAP),
            ..default()
        },
    )
}

/// The rows a dialog lists under its text, [`GAP_S`] apart.
pub(crate) fn dialog_list(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            align_self: AlignSelf::Stretch,
            row_gap: px(GAP_S),
            ..default()
        },
    )
}

/// One span of a dialog's words: the UI face, `size` px, wrapped inside the
/// dialog. The caller adds the colour.
pub(crate) fn dialog_span(text: impl Into<String>, size: f32) -> impl Bundle {
    (
        UiText,
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        Node {
            max_width: percent(100),
            ..default()
        },
    )
}

/// A dialog's answers: a [`button_stack`] as wide as the dialog.
pub(crate) fn dialog_buttons(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        Node {
            align_self: AlignSelf::Stretch,
            ..button_stack()
        },
    )
}

/// A fixed-width slot for one button: a themed button fills its parent, so
/// without the slot it spans the whole pane.
pub(crate) fn button_slot(name: &'static str, width: f32) -> impl Bundle {
    (
        Name::new(name),
        Node {
            width: px(width),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// An action row whose buttons stay on one line in a pane narrower than their
/// slots: its [`fitted_button_slot`]s give up width together instead of
/// wrapping one button under another of a different width.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn fitted_action_row() -> Node {
    Node {
        flex_wrap: FlexWrap::NoWrap,
        ..nova_ui::widget::action_row(JustifyContent::FlexStart)
    }
}

/// A [`button_slot`] for a [`fitted_action_row`]: `width` wide where the row
/// has the room, narrower where it does not.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn fitted_button_slot(name: &'static str, width: f32) -> impl Bundle {
    (
        Name::new(name),
        Node {
            width: px(width),
            min_width: px(0),
            flex_shrink: 1.0,
            ..default()
        },
    )
}

/// The side inset of the kit's `list_row`: its 13 px padding inside its border.
/// A column head or a note over a list takes it, so its text starts on the
/// edge the row text starts on. Off the spacing scale because the row's own
/// box is.
pub(crate) const LIST_ROW_INSET_X: f32 = 13.0 + nova_ui::theme::BORDER_W;

/// The gap between the two lines of one row label: a name over its status.
/// Under [`GAP_S`] on purpose, so the pair reads as one label and a fixed-height
/// row holds both lines.
pub(crate) const LABEL_LINE_GAP: f32 = 2.0;

/// A column of rows, [`GAP_S`] apart, that keeps its height in a scroll
/// column: the detail rows of a pane, the rows of one group.
pub(crate) fn row_group(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_S),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// The main action's slot width: Load, Create, the Mods Enable/Disable slot.
pub(crate) const MAIN_SLOT_W: f32 = 180.0;
/// A side action's slot width: Delete, Back, Cancel, the Mods portal slots.
pub(crate) const SIDE_SLOT_W: f32 = 140.0;

/// The label column width of a [`detail_row`], so every value in a pane
/// starts on one vertical line.
pub(crate) const DETAIL_LABEL_W: f32 = 110.0;

/// One `LABEL  value` line of a details pane: an uppercase label in a fixed
/// column beside its value.
pub(crate) fn detail_row(
    name: &'static str,
    label: &str,
    value: String,
    color: UiColorType,
) -> impl Bundle {
    (
        detail_line(name),
        children![
            detail_label(label),
            (
                UiText,
                Text::new(value),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(color),
            ),
        ],
    )
}

/// The row of a [`detail_row`]: its label column, then its value. A caller
/// whose value is no text spawns [`detail_label`] and its value into it.
pub(crate) fn detail_line(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP_L),
            min_height: px(CONTROL_H),
            // The explicit minimum replaces the content minimum, so a full
            // scroll column would squeeze a value of two lines into one row
            // height without this.
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// The uppercase label column of a [`detail_line`].
pub(crate) fn detail_label(label: &str) -> impl Bundle {
    (
        UiText,
        Text::new(label.to_uppercase()),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        // One line: a two-word label measured as wrapped lifts itself above
        // its value.
        TextLayout {
            linebreak: LineBreak::NoWrap,
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::TextMuted),
        Node {
            width: px(DETAIL_LABEL_W),
            flex_shrink: 0.0,
            ..default()
        },
    )
}
