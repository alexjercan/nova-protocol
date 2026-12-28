//! Message text with the player's own keys drawn inside it.
//!
//! [`MessageText`] is one text block whose [key tokens](nova_input::message)
//! come out as keycaps on the text line. The dialogue box, the Comms log and
//! the handbook all draw their words with it, so a line reads the same in the
//! three places and follows a rebind, a device change and a theme change while
//! it is on screen.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages, image::TextureFormatPixelInfo, prelude::*,
    render::render_resource::Extent3d,
};
use nova_input::prelude::*;
use nova_ship::prelude::taught_keys;
use nova_ui::{
    theme::UiColorType,
    widget::{ThemedText, UiText},
};

use super::{key_glyphs::KeyCap, NovaHudAssets};

/// The widget, its letter count and its plugin.
pub mod prelude {
    pub use super::{message_letters, MessageText, MessageTextPlugin, MessageTextSystems};
}

/// The keycap's height against the font size: the cap stands a little over
/// the capital letters, inside one line of text.
const KEY_HEIGHT: f32 = 1.2;

/// A text block that draws the key tokens in `text` as keycaps.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Text, UiText = UiText)]
pub struct MessageText {
    /// The words, with their tokens.
    pub text: String,
    /// How many letters are out, for a line that types. The rest is laid out
    /// and unseen, so the text never jumps. `None` draws the whole line.
    pub typed: Option<usize>,
    /// The font size, in logical px.
    pub px: f32,
    /// The colour of the words.
    pub tone: UiColorType,
}

impl MessageText {
    /// The whole of `text`, with nothing left to type.
    pub fn new(text: impl Into<String>, px: f32, tone: UiColorType) -> Self {
        Self {
            text: text.into(),
            typed: None,
            px,
            tone,
        }
    }
}

/// How many letters `text` types: a key counts as one.
pub fn message_letters(text: &str) -> usize {
    message_parts_or_words(text)
        .into_iter()
        .map(|part| match part {
            MessagePart::Words(words) => words.chars().count(),
            MessagePart::Key(_) => 1,
            // The two words it can read as differ by nothing: both have five.
            MessagePart::Look => look_word(InputDeviceType::Desk).len(),
        })
        .sum()
}

fn look_word(device: InputDeviceType) -> &'static str {
    match device {
        InputDeviceType::Desk => "mouse",
        InputDeviceType::Pad => "stick",
    }
}

/// One laid-out piece of the line.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Words(String),
    Picture {
        image: Handle<Image>,
        size: Vec2,
    },
    /// A key with no picture, by its label.
    Label(String),
}

impl Piece {
    fn letters(&self) -> usize {
        match self {
            Self::Words(words) => words.chars().count(),
            Self::Picture { .. } | Self::Label(_) => 1,
        }
    }

    /// The words of this piece that are out, and the ones that are not, with
    /// `typed` letters of the line's rest out.
    fn split(&self, typed: usize) -> (&str, &str) {
        match self {
            Self::Words(words) => {
                let at = words
                    .char_indices()
                    .nth(typed)
                    .map_or(words.len(), |(at, _)| at);
                words.split_at(at)
            }
            Self::Label(label) if typed > 0 => (label, ""),
            Self::Label(label) => ("", label),
            Self::Picture { .. } => ("", ""),
        }
    }
}

/// What the block's children were built from.
#[derive(Component, Default)]
struct LaidOutMessage {
    pieces: Vec<Piece>,
    px: f32,
    tone: Option<UiColorType>,
}

/// One child of the block: which piece it draws, and which half of it.
#[derive(Component, Clone, Copy)]
struct MessagePiece {
    index: usize,
    untyped: bool,
}

/// The message text system set, in `Update`. A system that writes a
/// [`MessageText`] runs before it to show in the same frame.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MessageTextSystems;

/// Draws every [`MessageText`].
pub struct MessageTextPlugin;

impl Plugin for MessageTextPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (lay_out_messages, type_messages)
                .chain()
                .in_set(MessageTextSystems)
                .after(super::NovaHudSystems),
        );
    }
}

/// `image` cut down to the keycap it draws. An inline picture has no crop of
/// its own, and the canvas around the cap would leave a gap in the text.
fn cropped(image: &Image, cap: Rect) -> Option<Image> {
    let pixel = image.texture_descriptor.format.pixel_size().ok()?;
    let data = image.data.as_ref()?;
    let (min, size) = (cap.min.as_uvec2(), cap.size().as_uvec2());
    let row = image.width() as usize * pixel;
    let cut: Vec<u8> = (min.y..min.y + size.y)
        .flat_map(|y| {
            let start = y as usize * row + min.x as usize * pixel;
            data[start..start + size.x as usize * pixel].iter().copied()
        })
        .collect();
    let mut cut = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        image.texture_descriptor.dimension,
        cut,
        image.texture_descriptor.format,
        RenderAssetUsages::default(),
    );
    cut.sampler = image.sampler.clone();
    Some(cut)
}

/// The cut-down keycaps, by the picture they come from.
#[derive(Default)]
struct CroppedCaps(HashMap<AssetId<Image>, Handle<Image>>);

impl CroppedCaps {
    fn get(&mut self, cap: &KeyCap, images: &mut Assets<Image>) -> Option<Handle<Image>> {
        if let Some(known) = self.0.get(&cap.image().id()) {
            return Some(known.clone());
        }
        let cut = cropped(images.get(cap.image())?, cap.cap()?)?;
        let handle = images.add(cut);
        self.0.insert(cap.image().id(), handle.clone());
        Some(handle)
    }
}

/// Build the children of every block whose words, size or keys changed.
fn lay_out_messages(
    mut commands: Commands,
    assets: Option<Res<NovaHudAssets>>,
    bindings: Option<Res<InputBindings>>,
    device: Option<Res<InputDeviceType>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut caps: Local<CroppedCaps>,
    mut q_message: Query<(Entity, Ref<MessageText>, Option<&mut LaidOutMessage>)>,
) {
    let keys_changed = assets.as_ref().is_some_and(|assets| assets.is_changed())
        || bindings.as_ref().is_some_and(|table| table.is_changed())
        || device.as_ref().is_some_and(|device| device.is_changed());
    let on = device.as_deref().copied().unwrap_or_default();
    for (entity, message, laid_out) in &mut q_message {
        if !message.is_changed() && !keys_changed {
            continue;
        }
        let mut pieces: Vec<Piece> = Vec::new();
        for part in message_parts_or_words(&message.text) {
            let action = match part {
                MessagePart::Words(words) => {
                    push_words(&mut pieces, words);
                    continue;
                }
                MessagePart::Look => {
                    push_words(&mut pieces, look_word(on));
                    continue;
                }
                MessagePart::Key(action) => action,
            };
            let labels = bindings
                .as_deref()
                .map(|table| taught_keys(table, action, on))
                .unwrap_or_default();
            if labels.is_empty() {
                pieces.push(Piece::Label("[no key]".to_string()));
            }
            for (at, label) in labels.iter().enumerate() {
                if at > 0 {
                    push_words(&mut pieces, " + ");
                }
                let picture = assets
                    .as_deref()
                    .and_then(|assets| assets.key_glyphs.get(label))
                    .zip(images.as_deref_mut())
                    .and_then(|(cap, images)| {
                        let size = cap.row_size(message.px * KEY_HEIGHT);
                        caps.get(&cap, images).map(|image| (image, size))
                    });
                pieces.push(match picture {
                    Some((image, size)) => Piece::Picture { image, size },
                    None => Piece::Label(format!("[{label}]")),
                });
            }
        }
        let same = laid_out.as_ref().is_some_and(|old| {
            old.pieces == pieces && old.px == message.px && old.tone == Some(message.tone)
        });
        if same {
            continue;
        }
        commands
            .entity(entity)
            .insert(TextFont::from_font_size(message.px))
            .despawn_related::<Children>()
            .with_children(|line| spawn_pieces(line, &pieces, &message));
        commands.entity(entity).insert(LaidOutMessage {
            pieces,
            px: message.px,
            tone: Some(message.tone),
        });
    }
}

/// Words join the words before them, so a line lays out as few runs as it can.
fn push_words(pieces: &mut Vec<Piece>, words: &str) {
    if let Some(Piece::Words(before)) = pieces.last_mut() {
        before.push_str(words);
    } else {
        pieces.push(Piece::Words(words.to_string()));
    }
}

fn spawn_pieces(line: &mut ChildSpawnerCommands, pieces: &[Piece], message: &MessageText) {
    let mut rest = message.typed.unwrap_or(usize::MAX);
    for (index, piece) in pieces.iter().enumerate() {
        if let Piece::Picture { image, size } = piece {
            line.spawn((
                MessagePiece {
                    index,
                    untyped: false,
                },
                InlineImage {
                    image: image.clone(),
                    color: picture_tint(rest),
                    width: Some(size.x),
                    height: Some(size.y),
                    ..default()
                },
            ));
        } else {
            let (typed, untyped) = piece.split(rest);
            let tone = match piece {
                Piece::Label(_) => UiColorType::Accent,
                _ => message.tone,
            };
            line.spawn((
                MessagePiece {
                    index,
                    untyped: false,
                },
                UiText,
                TextSpan::new(typed),
                TextFont::from_font_size(message.px),
                TextColor(Color::NONE),
                ThemedText::new(tone),
            ));
            line.spawn((
                MessagePiece {
                    index,
                    untyped: true,
                },
                UiText,
                TextSpan::new(untyped),
                TextFont::from_font_size(message.px),
                TextColor(Color::NONE),
            ));
        }
        rest = rest.saturating_sub(piece.letters());
    }
}

fn picture_tint(typed: usize) -> Color {
    if typed > 0 {
        Color::WHITE
    } else {
        Color::NONE
    }
}

/// Move the split between the letters that are out and the ones that are not.
/// On diff, so a line that rests costs no text layout.
fn type_messages(
    q_message: Query<(&MessageText, &LaidOutMessage, &Children), Changed<MessageText>>,
    mut q_words: Query<(&MessagePiece, &mut TextSpan)>,
    mut q_picture: Query<(&MessagePiece, &mut InlineImage)>,
) {
    for (message, laid_out, children) in &q_message {
        let typed = message.typed.unwrap_or(usize::MAX);
        let before =
            |index: usize| -> usize { laid_out.pieces[..index].iter().map(Piece::letters).sum() };
        for child in children.iter() {
            if let Ok((piece, mut span)) = q_words.get_mut(child) {
                let split =
                    laid_out.pieces[piece.index].split(typed.saturating_sub(before(piece.index)));
                let wanted = if piece.untyped { split.1 } else { split.0 };
                if span.0 != wanted {
                    span.0 = wanted.to_string();
                }
            } else if let Ok((piece, mut picture)) = q_picture.get_mut(child) {
                let tint = picture_tint(typed.saturating_sub(before(piece.index)));
                if picture.color != tint {
                    picture.color = tint;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, MessageTextPlugin));
        app.init_resource::<InputDeviceType>();
        app.insert_resource(InputBindings::from_actions(
            nova_ship::prelude::flight_bindings(),
        ));
        app
    }

    /// The line as the player reads it: what is out, and what is not.
    fn read(app: &mut App, line: Entity) -> (String, String) {
        let children = app
            .world()
            .get::<Children>(line)
            .expect("children")
            .to_vec();
        let mut halves = (String::new(), String::new());
        for child in children {
            let entity = app.world().entity(child);
            let piece = entity.get::<MessagePiece>().expect("a piece");
            let span = entity.get::<TextSpan>().expect("no art, so all is text");
            if piece.untyped {
                halves.1.push_str(&span.0);
            } else {
                halves.0.push_str(&span.0);
            }
        }
        halves
    }

    #[test]
    fn a_key_in_the_text_follows_a_rebind_and_the_device() {
        let mut app = app();
        let line = app
            .world_mut()
            .spawn(MessageText::new(
                "Move the {look}. Press {key:autopilot_stop}.",
                20.0,
                UiColorType::Text,
            ))
            .id();
        app.update();
        assert_eq!(read(&mut app, line).0, "Move the mouse. Press [X].");

        app.world_mut().resource_mut::<InputBindings>().rebind(
            "autopilot_stop",
            BindingSpec {
                keyboard: vec![InputSource::Keyboard(KeyCode::KeyK)],
                gamepad: vec![InputSource::Gamepad(GamepadButton::East)],
            },
        );
        app.update();
        assert_eq!(read(&mut app, line).0, "Move the mouse. Press [K].");

        app.insert_resource(InputDeviceType::Pad);
        app.update();
        assert_eq!(read(&mut app, line).0, "Move the stick. Press [Pad B].");
    }

    #[test]
    fn a_line_types_out_with_its_keys_and_lays_out_whole() {
        let mut app = app();
        let text = "Hit {key:autopilot_stop} now";
        assert_eq!(message_letters(text), "Hit X now".len());
        let line = app
            .world_mut()
            .spawn(MessageText {
                typed: Some(0),
                ..MessageText::new(text, 20.0, UiColorType::Text)
            })
            .id();
        for (typed, out, rest) in [
            (0, "", "Hit [X] now"),
            (2, "Hi", "t [X] now"),
            (4, "Hit ", "[X] now"),
            (5, "Hit [X]", " now"),
            (99, "Hit [X] now", ""),
        ] {
            app.world_mut()
                .get_mut::<MessageText>(line)
                .expect("the line")
                .typed = Some(typed);
            app.update();
            assert_eq!(read(&mut app, line), (out.to_string(), rest.to_string()));
        }
    }

    #[test]
    fn a_keycap_is_cut_out_of_its_canvas() {
        let mut image = Image::new_fill(
            Extent3d {
                width: 4,
                height: 4,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            &[0, 0, 0, 0],
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        for (x, y) in [(1, 2), (2, 2)] {
            image
                .set_color_at(x, y, Color::WHITE)
                .expect("a pixel of the canvas");
        }
        let cut = cropped(&image, Rect::new(1.0, 2.0, 3.0, 3.0)).expect("readable pixels");
        assert_eq!((cut.width(), cut.height()), (2, 1));
        let drawn = cut.data.expect("the pixels of the cap");
        assert!(drawn.iter().all(|byte| *byte > 250), "{drawn:?}");
    }
}
