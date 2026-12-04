//! Single-line text entry for menus and editor forms.

use bevy::{
    ecs::relationship::RelatedSpawner,
    input::{
        keyboard::{Key, KeyboardInput},
        ButtonState,
    },
    picking::{hover::Hovered, pointer::PointerButton},
    prelude::*,
    ui_widgets::Button,
    window::WindowEvent,
};

use super::{metrics::MENU_H, UiText};
use crate::{
    input_mode::InputMode,
    theme::{density, ActiveUiTheme, FieldState, UiColorType, UiMetric, BORDER_W},
};

const FONT_SIZE: f32 = 14.0;
const CHARACTER_WIDTH: f32 = 8.4;
/// The side padding of a field. A click is measured against it.
const SIDE_PAD: f32 = 10.0;
/// The side padding of a tool field.
const TOOL_SIDE_PAD: f32 = 6.0;
/// The width of one character of the tool field's face: the same ratio as
/// [`CHARACTER_WIDTH`] to [`FONT_SIZE`].
const TOOL_CHARACTER_WIDTH: f32 = density::TEXT * CHARACTER_WIDTH / FONT_SIZE;

/// Everything the field does with the keyboard and the pointer, as one handle.
///
/// A field's Enter both drops the focus and reports the typed text, and what
/// the reader of that report decides (accept it, refuse it) has to land before
/// anything repaints the field. Owners of that decision order themselves
/// `after` this set.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextFieldSystems;

/// Mutable text held by a [`TextField`].
#[derive(Component, Clone, Debug, Default, Deref, DerefMut, PartialEq, Eq)]
pub struct TextFieldValue(pub String);

/// Marks a focused text field.
#[derive(Component, Clone, Debug)]
pub struct TextFieldFocused {
    original: String,
    caret: usize,
    grant: FocusGrantType,
}

/// The window event a focus binds to: [`text_field_keyboard`] drops the keys
/// before it on the frame the focus arrives. The inserter declares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusGrantType {
    /// A primary press on the field.
    Press,
    /// The primary release that ended a click on another widget.
    Release,
    /// No window event, whatever caused the focus: every key of the frame
    /// types.
    Unbound,
}

impl TextFieldFocused {
    /// Focus a field holding `value`, caret at the end - the way to open a
    /// screen with its field already ready, without a pointer press. Every key
    /// of the frame the focus arrives types.
    ///
    /// Inserting it displaces whatever else held the focus, which commits
    /// (the widget keeps exactly one). The fields stay private because
    /// the caret is a BYTE index into the value: one set from outside to a
    /// position that is not a character boundary would panic the next edit.
    pub fn at_end(value: &str) -> Self {
        Self {
            original: value.to_string(),
            caret: value.len(),
            grant: FocusGrantType::Unbound,
        }
    }

    /// Focus a field holding `value`, caret at the end, from the click on
    /// another widget whose release gave it - a pen's `Activate`. On the frame
    /// the focus arrives, the keys before the last primary release of that
    /// frame are dropped: they were typed before the field had the caret. The
    /// keys after it type.
    ///
    /// The release is the frame's last primary release, not the one the click
    /// ended: two clicks in one frame bind to the later. A frame with no
    /// primary release keeps every key, as [`Self::at_end`] does.
    pub fn at_end_on_release(value: &str) -> Self {
        Self {
            grant: FocusGrantType::Release,
            ..Self::at_end(value)
        }
    }
}

/// Marks invalid text and supplies the message rendered below the field. A
/// field built [`outline_only`](TextFieldSpec::outline_only) draws the
/// invalid outline and no message.
#[derive(Component, Clone, Debug, Deref, DerefMut, PartialEq, Eq)]
pub struct TextFieldError(pub String);

/// Sent when Enter or an outside pointer press commits a field.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct TextFieldSubmitted {
    /// Submitted field entity.
    pub entity: Entity,
    /// Submitted value.
    pub value: String,
}

/// Build settings for a single-line text field.
#[derive(Clone, Debug)]
pub struct TextFieldSpec {
    /// Initial value.
    pub value: String,
    /// Text shown while an unfocused field is empty.
    pub placeholder: String,
    /// Maximum Unicode scalar count.
    pub max_chars: usize,
    /// Draw it at the size of a tool surface: see [`density`].
    pub tool: bool,
    /// Show a [`TextFieldError`] by the invalid outline alone, with no message
    /// under the field: a menu field, where state is drawn, not written.
    pub outline_only: bool,
    /// Take ASCII digits only; any other typed character is dropped.
    pub digits: bool,
    /// A whole amount: digits only, right-aligned, shown grouped by thousands
    /// (`12,500`). The value stays the bare digits.
    pub amount: bool,
}

impl TextFieldSpec {
    /// A field with an initial value and a 256-character limit.
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            placeholder: String::new(),
            max_chars: 256,
            tool: false,
            outline_only: false,
            digits: false,
            amount: false,
        }
    }

    /// Set the empty, unfocused hint.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Set the character limit.
    pub fn max_chars(mut self, max_chars: usize) -> Self {
        self.max_chars = max_chars;
        self
    }

    /// Draw it at the size of a tool surface: a smaller face and a thinner
    /// padding as well as a shorter box.
    pub fn tool(mut self) -> Self {
        self.tool = true;
        self
    }

    /// Draw a refusal as the invalid outline only, with no message under the
    /// field.
    pub fn outline_only(mut self) -> Self {
        self.outline_only = true;
        self
    }

    /// Take ASCII digits only.
    pub fn digits(mut self) -> Self {
        self.digits = true;
        self
    }

    /// Hold a whole amount: digits only, right-aligned, grouped by thousands
    /// on screen.
    pub fn amount(mut self) -> Self {
        self.digits = true;
        self.amount = true;
        self
    }
}

/// Marks a themed single-line text entry root.
#[derive(Component)]
pub struct TextField;

#[derive(Component)]
pub(super) struct TextFieldConfig {
    placeholder: String,
    max_chars: usize,
    tool: bool,
    digits: bool,
    amount: bool,
}

#[derive(Component)]
pub(super) struct TextFieldDisplay;

#[derive(Component)]
pub(super) struct TextFieldErrorDisplay;

/// Build a themed single-line text field.
pub fn text_field(spec: TextFieldSpec) -> impl Bundle {
    // A tool field is a control: CONTROL_H high, the tool face. A menu field
    // is MENU_H high, the height of the menu button beside it, in the menu
    // face. The horizontal padding is what `caret_for_pointer` measures a
    // click against, and the face is what `CHARACTER_WIDTH` is derived from,
    // so neither may move without the other.
    let (height, vertical_pad) = if spec.tool {
        (px(density::CONTROL_H), px(0))
    } else {
        (px(MENU_H), px(9))
    };
    let (side_pad, font_size) = if spec.tool {
        (TOOL_SIDE_PAD, density::TEXT)
    } else {
        (SIDE_PAD, FONT_SIZE)
    };
    let message = !spec.outline_only;
    let justify = if spec.amount {
        Justify::Right
    } else {
        Justify::Left
    };
    (
        TextField,
        TextFieldValue(spec.value),
        TextFieldConfig {
            placeholder: spec.placeholder,
            max_chars: spec.max_chars,
            tool: spec.tool,
            digits: spec.digits,
            amount: spec.amount,
        },
        Button,
        Hovered::default(),
        Node {
            width: percent(100),
            height,
            align_items: AlignItems::Center,
            padding: UiRect::axes(px(side_pad), vertical_pad),
            border: UiRect::all(px(BORDER_W)),
            position_type: PositionType::Relative,
            ..default()
        },
        // Unpainted: `paint_text_fields` is the single paint path, and it runs
        // every frame, so a field takes its theme on the frame it appears.
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        Children::spawn(SpawnWith(move |parent: &mut RelatedSpawner<ChildOf>| {
            parent.spawn((
                TextFieldDisplay,
                UiText,
                Text::new(String::new()),
                TextFont {
                    font_size: FontSize::Px(font_size),
                    ..default()
                },
                TextColor(Color::NONE),
                TextLayout::new(justify, LineBreak::WordBoundary),
                // Sized by the box, not by the text: a shrink-only child wrapped
                // long text a few pixels past the right padding.
                Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_width: px(0),
                    ..default()
                },
            ));
            if !message {
                return;
            }
            parent.spawn((
                TextFieldErrorDisplay,
                UiText,
                Text::new(String::new()),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::NONE),
                Node {
                    position_type: PositionType::Absolute,
                    top: percent(100),
                    left: px(2),
                    ..default()
                },
                Visibility::Hidden,
            ));
        })),
    )
}

fn character_boundary_before(value: &str, caret: usize) -> usize {
    value[..caret]
        .char_indices()
        .next_back()
        .map_or(0, |(index, _)| index)
}

fn character_boundary_after(value: &str, caret: usize) -> usize {
    value[caret..]
        .char_indices()
        .nth(1)
        .map_or(value.len(), |(index, _)| caret + index)
}

/// `digits` grouped by thousands: `12500` reads `12,500`.
pub(super) fn group_thousands(digits: &str) -> String {
    grouped_with_caret(digits, None)
}

/// `digits` grouped by thousands, with the caret glyph before byte `caret`.
fn grouped_with_caret(digits: &str, caret: Option<usize>) -> String {
    let count = digits.chars().count();
    let mut shown = String::with_capacity(digits.len() + count / 3 + 1);
    for (column, (index, digit)) in digits.char_indices().enumerate() {
        if column > 0 && (count - column).is_multiple_of(3) {
            shown.push(',');
        }
        if caret == Some(index) {
            shown.push('|');
        }
        shown.push(digit);
    }
    if caret == Some(digits.len()) {
        shown.push('|');
    }
    shown
}

/// The byte index into `digits` of the caret that sits before `column` of
/// its grouped form: a comma is not a place the caret can stop, so a press
/// on one lands after the digit before it.
fn caret_for_grouped_column(digits: &str, column: usize) -> usize {
    let shown_digits = group_thousands(digits)
        .chars()
        .take(column)
        .filter(|c| *c != ',')
        .count();
    digits
        .char_indices()
        .nth(shown_digits)
        .map_or(digits.len(), |(index, _)| index)
}

/// The character column of the shown text a press lands before, from the
/// press's x in the field's own frame (the centre is 0) and the field's
/// width. Left-aligned text starts at the left padding; right-aligned text
/// ends at the right padding, so its columns count back from `shown_chars`.
fn press_column(local_x: f32, width: f32, tool: bool, shown_chars: usize, right: bool) -> usize {
    let (side_pad, character) = if tool {
        (TOOL_SIDE_PAD, TOOL_CHARACTER_WIDTH)
    } else {
        (SIDE_PAD, CHARACTER_WIDTH)
    };
    if right {
        let from_right = ((width * 0.5 - side_pad - local_x) / character)
            .round()
            .max(0.0) as usize;
        shown_chars.saturating_sub(from_right)
    } else {
        ((local_x + width * 0.5 - side_pad) / character)
            .round()
            .max(0.0) as usize
    }
}

fn caret_for_pointer(
    value: &str,
    node: &ComputedNode,
    transform: &UiGlobalTransform,
    x: f32,
    config: &TextFieldConfig,
) -> usize {
    let local = transform.try_inverse().map_or(Vec2::ZERO, |inverse| {
        inverse.transform_point2(Vec2::new(x, 0.0))
    });
    if config.amount {
        let shown = group_thousands(value).chars().count();
        let column = press_column(local.x, node.size().x, config.tool, shown, true);
        return caret_for_grouped_column(value, column);
    }
    let column = press_column(local.x, node.size().x, config.tool, 0, false);
    value
        .char_indices()
        .map(|(index, _)| index)
        .nth(column)
        .unwrap_or(value.len())
}

pub(super) fn text_field_on_pointer(
    press: On<PointerPress>,
    mut commands: Commands,
    q_parent: Query<&ChildOf>,
    q_fields: Query<
        (
            &TextFieldValue,
            &TextFieldConfig,
            &ComputedNode,
            &UiGlobalTransform,
        ),
        With<TextField>,
    >,
    q_focused: Query<(Entity, &TextFieldValue), With<TextFieldFocused>>,
    mut submitted: MessageWriter<TextFieldSubmitted>,
) {
    // A press bubbles to every ancestor and then the window. Above the field
    // this walk finds no field, and would blur the one just pressed.
    if press.button != PointerButton::Primary || press.entity != press.original_event_target() {
        return;
    }
    let mut target = Some(press.entity);
    let mut field = None;
    while let Some(entity) = target {
        if q_fields.contains(entity) {
            field = Some(entity);
            break;
        }
        target = q_parent.get(entity).ok().map(ChildOf::parent);
    }

    for (entity, value) in &q_focused {
        if Some(entity) != field {
            // `try_`: press observers have no fixed order, and a press outside
            // a popup closes the popup that holds this field. If that despawn
            // lands first the field is gone and nothing stays focused.
            commands.entity(entity).try_remove::<TextFieldFocused>();
            submitted.write(TextFieldSubmitted {
                entity,
                value: value.0.clone(),
            });
        }
    }

    let Some(entity) = field else {
        return;
    };
    let Ok((value, config, node, transform)) = q_fields.get(entity) else {
        return;
    };
    let caret = caret_for_pointer(&value.0, node, transform, press.pointer.position.x, config);
    commands.entity(entity).insert(TextFieldFocused {
        original: value.0.clone(),
        caret,
        grant: FocusGrantType::Press,
    });
}

/// Keep the focus on ONE field.
///
/// [`text_field_on_pointer`] already drops the field it leaves, but focus is a
/// component and anything can insert it ([`TextFieldFocused::at_end`]). Two
/// focused fields is not a key landing in the wrong box - it is
/// [`text_field_keyboard`] reading no field at all, so every key in the app
/// goes nowhere until one of them is dropped. The newest focus wins, and the
/// one it displaces commits like any other field left behind.
pub(super) fn one_field_holds_the_focus(
    mut commands: Commands,
    arrived: Query<Entity, Added<TextFieldFocused>>,
    focused: Query<(Entity, &TextFieldValue), With<TextFieldFocused>>,
    mut submitted: MessageWriter<TextFieldSubmitted>,
) {
    let Some(keeps) = arrived.iter().next() else {
        return;
    };
    for (entity, value) in &focused {
        if entity != keeps {
            // `try_`: press observers have no fixed order, and a press outside
            // a popup closes the popup that holds this field. If that despawn
            // lands first the field is gone and nothing stays focused.
            commands.entity(entity).try_remove::<TextFieldFocused>();
            submitted.write(TextFieldSubmitted {
                entity,
                value: value.0.clone(),
            });
        }
    }
}

/// Type the frame's keys into the focused field.
///
/// Runs every frame and reads every key, typed or not. A reader that skips
/// frames keeps its place, and the open interface pauses the clock that
/// retires old messages, so a field that took the focus later typed every key
/// pressed since the interface opened. Keys read while no field holds the
/// focus, or while a mode above Insert holds the keyboard, are dropped.
///
/// On the frame a focus arrives, the keys that came before its bound window
/// event in the window's own event order are dropped too: they were typed at
/// the field before it had the caret. The keys after it type, whatever button
/// events follow. A press on the field binds to the frame's last primary
/// press; [`TextFieldFocused::at_end_on_release`] binds to its last primary
/// release. [`TextFieldFocused::at_end`] binds to no event, even when a click
/// caused it, and a focus whose event the frame does not hold binds to none:
/// both keep every key of the frame.
pub(super) fn text_field_keyboard(
    mut keyboard: MessageReader<KeyboardInput>,
    mut window_events: MessageReader<WindowEvent>,
    mode: Option<Res<InputMode>>,
    mut commands: Commands,
    mut q_field: Query<
        (
            Entity,
            &TextFieldConfig,
            &mut TextFieldValue,
            &mut TextFieldFocused,
        ),
        With<TextField>,
    >,
    mut submitted: MessageWriter<TextFieldSubmitted>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
) {
    // The window's order of keys and primary buttons: the keys before the
    // frame's last primary press, and before its last primary release. A field
    // focused this frame drops the count of the event that gave it the focus
    // from the front of its own reader.
    let mut keys_seen = 0;
    let mut keys_before_press = 0;
    let mut keys_before_release = 0;
    for event in window_events.read() {
        match event {
            WindowEvent::KeyboardInput(_) => keys_seen += 1,
            WindowEvent::MouseButtonInput(button) if button.button == MouseButton::Left => {
                match button.state {
                    ButtonState::Pressed => keys_before_press = keys_seen,
                    ButtonState::Released => keys_before_release = keys_seen,
                }
            }
            _ => {}
        }
    }
    // The field is Insert's owner, so it types under Insert and under Normal -
    // the frame a click gives it the caret, the arbiter has not resolved yet.
    // A mode above its own (a keybind capture) takes the keyboard off it.
    let typing = mode.is_none_or(|mode| matches!(*mode, InputMode::Insert | InputMode::Normal));
    let field = if typing {
        q_field.single_mut().ok()
    } else {
        None
    };
    let Some((entity, config, mut value, mut focus)) = field else {
        keyboard.clear();
        return;
    };
    let stale = match focus.grant {
        _ if !focus.is_added() => 0,
        FocusGrantType::Press => keys_before_press,
        FocusGrantType::Release => keys_before_release,
        FocusGrantType::Unbound => 0,
    };
    // `logical_key` ignores Ctrl, so a chord arrives as its plain letter. AltGr
    // reaches Windows as Ctrl and Alt together, and that one types.
    let chord = keys.is_some_and(|keys| {
        keys.any_pressed([
            KeyCode::ControlLeft,
            KeyCode::ControlRight,
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
        ]) && !keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
    });
    for event in keyboard.read().skip(stale) {
        if event.state != ButtonState::Pressed {
            continue;
        }
        match &event.logical_key {
            Key::Enter => {
                commands.entity(entity).remove::<TextFieldFocused>();
                submitted.write(TextFieldSubmitted {
                    entity,
                    value: value.0.clone(),
                });
            }
            Key::Escape => {
                value.0.clone_from(&focus.original);
                focus.caret = value.0.len();
                commands.entity(entity).remove::<TextFieldFocused>();
            }
            Key::Backspace if focus.caret > 0 => {
                let before = character_boundary_before(&value.0, focus.caret);
                value.0.replace_range(before..focus.caret, "");
                focus.caret = before;
            }
            Key::Delete if focus.caret < value.0.len() => {
                let after = character_boundary_after(&value.0, focus.caret);
                value.0.replace_range(focus.caret..after, "");
            }
            Key::ArrowLeft => {
                focus.caret = character_boundary_before(&value.0, focus.caret);
            }
            Key::ArrowRight => {
                focus.caret = character_boundary_after(&value.0, focus.caret);
            }
            Key::Home => focus.caret = 0,
            Key::End => focus.caret = value.0.len(),
            Key::Space if !config.digits && value.0.chars().count() < config.max_chars => {
                value.0.insert(focus.caret, ' ');
                focus.caret += 1;
            }
            Key::Character(text) if !chord => {
                let room = config.max_chars.saturating_sub(value.0.chars().count());
                let inserted: String = text
                    .chars()
                    .filter(|c| !config.digits || c.is_ascii_digit())
                    .take(room)
                    .collect();
                value.0.insert_str(focus.caret, &inserted);
                focus.caret += inserted.len();
            }
            _ => {}
        }
    }
}

pub(super) fn paint_text_fields(
    theme: Res<ActiveUiTheme>,
    mut q_fields: Query<
        (
            Entity,
            &TextFieldValue,
            &TextFieldConfig,
            Option<&TextFieldFocused>,
            Option<&TextFieldError>,
            &Hovered,
            &mut Node,
            &mut BorderColor,
            &mut BackgroundColor,
            &Children,
        ),
        With<TextField>,
    >,
    mut q_display: Query<
        (
            &mut Text,
            &mut TextColor,
            Option<&TextFieldErrorDisplay>,
            &mut Visibility,
        ),
        Or<(With<TextFieldDisplay>, With<TextFieldErrorDisplay>)>,
    >,
) {
    let radius = theme.metric(UiMetric::Radius);
    let error_ink = theme.color(UiColorType::Danger);
    let placeholder = theme.text_field_placeholder();
    for (
        entity,
        value,
        config,
        focus,
        error,
        hovered,
        mut node,
        mut border,
        mut background,
        children,
    ) in &mut q_fields
    {
        let _ = entity;
        let paint = theme.text_field(FieldState::resolve(
            error.is_some(),
            focus.is_some(),
            hovered.get(),
        ));
        let ink = paint.text;
        // Runs every frame, so each part is written only on a difference:
        // an idle field changes nothing a change detector sees.
        border.set_if_neq(BorderColor::all(paint.border));
        background.set_if_neq(paint.fill.base.into());
        let rounded = BorderRadius::all(px(radius));
        if node.border_radius != rounded {
            node.border_radius = rounded;
        }

        for child in children.iter() {
            let Ok((mut text, mut color, error_display, mut visibility)) = q_display.get_mut(child)
            else {
                continue;
            };
            if error_display.is_some() {
                color.set_if_neq(TextColor(error_ink));
                let (shown, seen) = match error {
                    Some(error) => (error.0.as_str(), Visibility::Inherited),
                    None => ("", Visibility::Hidden),
                };
                if text.0 != shown {
                    text.0 = shown.to_string();
                }
                visibility.set_if_neq(seen);
                continue;
            }
            visibility.set_if_neq(Visibility::Inherited);
            let shown = if value.0.is_empty() && focus.is_none() {
                color.set_if_neq(TextColor(placeholder));
                config.placeholder.clone()
            } else if config.amount {
                color.set_if_neq(TextColor(ink));
                grouped_with_caret(&value.0, focus.map(|focus| focus.caret))
            } else {
                color.set_if_neq(TextColor(ink));
                let mut shown = value.0.clone();
                if let Some(focus) = focus {
                    shown.insert(focus.caret, '|');
                }
                shown
            };
            if text.0 != shown {
                text.0 = shown;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::mouse::MouseButtonInput;

    use super::*;
    use crate::{
        theme::PHOSPHOR_THEME_ID,
        widget::fixtures::{self, spawn_window, themed_app},
    };

    #[test]
    fn a_press_inside_the_focused_field_keeps_it_focused() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        app.update();
        let window = spawn_window(&mut app);
        let panel = app.world_mut().spawn(Node::default()).id();
        let field = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("kept")),
                TextFieldFocused::at_end("kept"),
                ChildOf(panel),
            ))
            .id();

        fixtures::press(&mut app, field, window);

        assert!(app.world().get::<TextFieldFocused>(field).is_some());
        assert!(app
            .world()
            .resource::<Messages<TextFieldSubmitted>>()
            .is_empty());

        // The focus is still new to the keyboard, and the press re-binds it:
        // the key before the press drops, and the keys after it type, the
        // release between them included. The press puts the caret at the
        // start of this unlaid, zero-width field.
        app.add_message::<KeyboardInput>();
        type_key(&mut app, window, 'a');
        primary_button(&mut app, window, ButtonState::Pressed);
        type_key(&mut app, window, 'b');
        primary_button(&mut app, window, ButtonState::Released);
        type_key(&mut app, window, 'c');
        app.update();

        assert_eq!(
            app.world().get::<TextFieldValue>(field).unwrap().0,
            "bckept"
        );
    }

    /// A pen's click focuses its field on the release. A key typed before the
    /// release went to the page, not the field.
    #[test]
    fn a_release_focus_types_only_the_keys_after_the_release() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        app.add_message::<KeyboardInput>();
        app.update();
        let window = spawn_window(&mut app);
        let field = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("Tender")),
                TextFieldFocused::at_end_on_release("Tender"),
            ))
            .id();

        type_key(&mut app, window, 'x');
        primary_button(&mut app, window, ButtonState::Released);
        type_key(&mut app, window, 'k');
        app.update();

        assert_eq!(
            app.world().get::<TextFieldValue>(field).unwrap().0,
            "Tenderk"
        );
    }

    /// Type `letter`, as winit writes it: the key in the window's event order
    /// and the key the field reads.
    fn type_key(app: &mut App, window: Entity, letter: char) {
        let input = KeyboardInput {
            key_code: KeyCode::KeyA,
            logical_key: Key::Character(letter.to_string().into()),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        };
        app.world_mut()
            .write_message(WindowEvent::KeyboardInput(input.clone()));
        app.world_mut().write_message(input);
    }

    /// Change the primary button in the window's event order.
    fn primary_button(app: &mut App, window: Entity, state: ButtonState) {
        app.world_mut()
            .write_message(WindowEvent::MouseButtonInput(MouseButtonInput {
                button: MouseButton::Left,
                state,
                window,
            }));
    }

    #[test]
    fn a_press_elsewhere_submits_the_focused_field_once() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        app.update();
        let window = spawn_window(&mut app);
        let panel = app.world_mut().spawn(Node::default()).id();
        let elsewhere = app
            .world_mut()
            .spawn((Node::default(), ChildOf(panel)))
            .id();
        let field = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("kept")),
                TextFieldFocused::at_end("kept"),
            ))
            .id();

        fixtures::press(&mut app, elsewhere, window);

        assert!(app.world().get::<TextFieldFocused>(field).is_none());
        assert_eq!(
            app.world().resource::<Messages<TextFieldSubmitted>>().len(),
            1
        );
    }

    fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    #[test]
    fn an_amount_reads_grouped_by_thousands() {
        assert_eq!(group_thousands(""), "");
        assert_eq!(group_thousands("1"), "1");
        assert_eq!(group_thousands("500"), "500");
        assert_eq!(group_thousands("12500"), "12,500");
        assert_eq!(group_thousands("80000"), "80,000");
        assert_eq!(group_thousands("1234567"), "1,234,567");
    }

    #[test]
    fn the_amount_caret_sits_between_digits_never_beside_a_comma() {
        assert_eq!(grouped_with_caret("12500", Some(0)), "|12,500");
        assert_eq!(grouped_with_caret("12500", Some(2)), "12,|500");
        assert_eq!(grouped_with_caret("12500", Some(5)), "12,500|");
        assert_eq!(grouped_with_caret("", Some(0)), "|");
    }

    /// A press on a right-aligned `12,500` lands before the character under
    /// it, counted back from the right padding, and a press on the comma
    /// lands after the `2`.
    #[test]
    fn a_press_on_a_right_aligned_amount_lands_under_the_pointer() {
        let width = 64.0;
        let right_edge = width * 0.5 - TOOL_SIDE_PAD;
        let column_at = |columns_from_right: f32| {
            let x = right_edge - columns_from_right * TOOL_CHARACTER_WIDTH;
            caret_for_grouped_column("12500", press_column(x, width, true, 6, true))
        };
        assert_eq!(column_at(0.0), 5, "the right edge is the end");
        assert_eq!(column_at(3.0), 2, "before `500`, after the comma");
        assert_eq!(column_at(4.0), 2, "on the comma: after the `2`");
        assert_eq!(column_at(5.0), 1, "between `1` and `2`");
        assert_eq!(column_at(9.0), 0, "left of the text: the start");
    }

    #[test]
    fn caret_boundaries_follow_unicode_characters() {
        assert_eq!(character_boundary_after("aéz", 1), 3);
        assert_eq!(character_boundary_before("aéz", 3), 1);
    }

    #[test]
    fn focused_field_edits_at_the_caret() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        app.add_message::<KeyboardInput>();
        let field = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("13")),
                TextFieldFocused {
                    original: "13".to_string(),
                    caret: 1,
                    grant: FocusGrantType::Unbound,
                },
            ))
            .id();

        press(&mut app, KeyCode::Digit2, Key::Character("2".into()));

        assert_eq!(app.world().get::<TextFieldValue>(field).unwrap().0, "123");
    }

    fn focused_on(app: &mut App, text: &str) -> Entity {
        app.init_resource::<ButtonInput<KeyCode>>();
        app.add_message::<KeyboardInput>();
        app.world_mut()
            .spawn((
                text_field(TextFieldSpec::new(text)),
                TextFieldFocused::at_end(text),
            ))
            .id()
    }

    /// winit's `logical_key` is not changed by Ctrl, so a chord arrives as its
    /// plain letter, and Ctrl+S in a field would type an `s`.
    #[test]
    fn a_ctrl_chord_types_nothing() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        let field = focused_on(&mut app, "13");
        for modifier in [KeyCode::ControlLeft, KeyCode::SuperLeft] {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(modifier);
            press(&mut app, KeyCode::KeyS, Key::Character("s".into()));
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(modifier);
        }

        assert_eq!(app.world().get::<TextFieldValue>(field).unwrap().0, "13");
    }

    /// A digits field is the seed's: a letter or a space typed into it is
    /// dropped, so the field cannot hold what is not a number.
    #[test]
    fn a_digits_field_drops_everything_but_digits() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        app.init_resource::<ButtonInput<KeyCode>>();
        app.add_message::<KeyboardInput>();
        let field = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("13").digits()),
                TextFieldFocused::at_end("13"),
            ))
            .id();

        press(&mut app, KeyCode::KeyA, Key::Character("a".into()));
        press(&mut app, KeyCode::Space, Key::Space);
        press(&mut app, KeyCode::Digit2, Key::Character("2".into()));

        assert_eq!(app.world().get::<TextFieldValue>(field).unwrap().0, "132");
    }

    /// An outline-only field has no message node, so an error marks the
    /// outline and writes nothing under the field.
    #[test]
    fn an_outline_only_field_draws_no_message() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        let field = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("x").outline_only()),
                TextFieldError("refused".to_string()),
            ))
            .id();
        app.update();

        let children: Vec<Entity> = app
            .world()
            .get::<Children>(field)
            .expect("the field draws its text")
            .iter()
            .collect();
        assert!(children
            .iter()
            .all(|child| app.world().get::<TextFieldErrorDisplay>(*child).is_none()));
    }

    /// AltGr reaches Windows as Ctrl and Alt together, and it types: `@` on a
    /// German keyboard.
    #[test]
    fn altgr_still_types() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        let field = focused_on(&mut app, "13");
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::ControlLeft);
            keys.press(KeyCode::AltRight);
        }

        press(&mut app, KeyCode::KeyQ, Key::Character("@".into()));

        assert_eq!(app.world().get::<TextFieldValue>(field).unwrap().0, "13@");
    }

    /// A second focus is a state the widget cannot type in: `single_mut` reads
    /// NO field, so every key in the app goes nowhere. It resolves the way a
    /// click into another field resolves - the older one commits and lets go.
    #[test]
    fn a_second_focus_takes_the_field_over_instead_of_killing_the_keyboard() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        app.add_message::<KeyboardInput>();
        let first = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("13")),
                TextFieldFocused::at_end("13"),
            ))
            .id();
        let second = app
            .world_mut()
            .spawn(text_field(TextFieldSpec::new("40")))
            .id();
        app.update();

        app.world_mut()
            .entity_mut(second)
            .insert(TextFieldFocused::at_end("40"));
        press(&mut app, KeyCode::Digit2, Key::Character("2".into()));

        assert!(
            app.world().get::<TextFieldFocused>(first).is_none(),
            "the field that was left lets go"
        );
        assert_eq!(
            app.world().get::<TextFieldValue>(second).unwrap().0,
            "402",
            "and the key lands in the field that took over"
        );
        assert_eq!(
            app.world().get::<TextFieldValue>(first).unwrap().0,
            "13",
            "the one that was left keeps what it held"
        );
    }

    #[test]
    fn escape_restores_the_focus_entry_value() {
        let mut app = themed_app(PHOSPHOR_THEME_ID);
        app.add_message::<KeyboardInput>();
        let field = app
            .world_mut()
            .spawn((
                text_field(TextFieldSpec::new("13")),
                TextFieldFocused {
                    original: "13".to_string(),
                    caret: 2,
                    grant: FocusGrantType::Unbound,
                },
            ))
            .id();
        press(&mut app, KeyCode::Digit7, Key::Character("7".into()));
        press(&mut app, KeyCode::Escape, Key::Escape);

        let entity = app.world().entity(field);
        assert_eq!(entity.get::<TextFieldValue>().unwrap().0, "13");
        assert!(!entity.contains::<TextFieldFocused>());
    }
}
