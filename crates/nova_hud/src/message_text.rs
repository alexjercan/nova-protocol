//! Message text with the player's own keys drawn inside it.
//!
//! [`MessageText`] is one text block whose [key tokens](nova_input::message)
//! come out as keycaps on the text line. The dialogue box, the Comms log and
//! the handbook all draw their words with it, so a line reads the same in the
//! three places and follows a rebind, a device change and a theme change while
//! it is on screen.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    image::TextureFormatPixelInfo,
    prelude::*,
    render::render_resource::Extent3d,
    text::{LineHeight, TextLayoutInfo},
    ui::UiSystems,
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
    pub use super::{
        message_letters, message_line_height, MessageText, MessageTextPlugin, MessageTextSystems,
    };
}

/// The keycap's height against the font size: about the size the keybind
/// ribbon draws, for the letter on the cap to read beside the words.
const KEY_HEIGHT: f32 = 1.5;

/// The line height, against the font size, of a text with a keycap in it. As
/// tall as the cap, so a cap covers no letters of the lines around it.
const KEY_LINE_HEIGHT: f32 = KEY_HEIGHT;

/// The height of the font's capital letters against the font size, from its
/// OS/2 table.
const CAPITAL_HEIGHT: f32 = 0.735;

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
    /// Whether `**bold**` and `` `code` `` in `text` style the words, as in a
    /// lesson. Without it the marks are words, as in what a person says.
    pub marked: bool,
}

impl MessageText {
    /// The whole of `text`, with nothing left to type.
    pub fn new(text: impl Into<String>, px: f32, tone: UiColorType) -> Self {
        Self {
            text: text.into(),
            typed: None,
            px,
            tone,
            marked: false,
        }
    }

    /// [`Self::new`] for text whose `**bold**` and `` `code` `` style the words.
    pub fn marked(text: impl Into<String>, px: f32, tone: UiColorType) -> Self {
        Self {
            marked: true,
            ..Self::new(text, px, tone)
        }
    }
}

/// How a run of words stands out. The game's font has one weight, so a style is
/// a colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum WordStyleType {
    #[default]
    Plain,
    Bold,
    Code,
}

impl WordStyleType {
    /// The colour of the words, in a text of the colour `plain`.
    fn tone(self, plain: UiColorType) -> UiColorType {
        match self {
            Self::Plain => plain,
            Self::Bold => UiColorType::Accent,
            Self::Code => UiColorType::Info,
        }
    }
}

/// Split `words` at its style marks. `style` is what the words before left open,
/// and what this run leaves open for the words after a key.
fn styled_words<'a>(words: &'a str, style: &mut WordStyleType) -> Vec<(&'a str, WordStyleType)> {
    let mut runs = Vec::new();
    let mut rest = words;
    loop {
        // Inside code only its own mark counts.
        let bold = (*style != WordStyleType::Code)
            .then(|| rest.find("**"))
            .flatten();
        let next = match (bold, rest.find('`')) {
            (Some(bold), code) if code.is_none_or(|code| bold < code) => {
                Some((bold, "**", WordStyleType::Bold))
            }
            (_, Some(code)) => Some((code, "`", WordStyleType::Code)),
            _ => None,
        };
        let Some((at, mark, opens)) = next else {
            runs.push((rest, *style));
            break;
        };
        runs.push((&rest[..at], *style));
        *style = if *style == opens {
            WordStyleType::Plain
        } else {
            opens
        };
        rest = &rest[at + mark.len()..];
    }
    runs.retain(|(words, _)| !words.is_empty());
    runs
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
    Words(String, WordStyleType),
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
            Self::Words(words, _) => words.chars().count(),
            Self::Picture { .. } | Self::Label(_) => 1,
        }
    }

    /// The words of this piece that are out, and the ones that are not, with
    /// `typed` letters of the line's rest out.
    fn split(&self, typed: usize) -> (&str, &str) {
        match self {
            Self::Words(words, _) => {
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
        )
        .add_systems(PostUpdate, center_keycaps.after(UiSystems::PostLayout));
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
        let mut style = WordStyleType::default();
        for part in message_parts_or_words(&message.text) {
            let action = match part {
                MessagePart::Words(words) => {
                    if message.marked {
                        for (words, style) in styled_words(words, &mut style) {
                            push_words(&mut pieces, words, style);
                        }
                    } else {
                        push_words(&mut pieces, words, style);
                    }
                    continue;
                }
                MessagePart::Look => {
                    push_words(&mut pieces, look_word(on), style);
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
                    push_words(&mut pieces, " + ", style);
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

/// Words join the words before them in the same style, so a line lays out as few
/// runs as it can.
fn push_words(pieces: &mut Vec<Piece>, words: &str, style: WordStyleType) {
    match pieces.last_mut() {
        Some(Piece::Words(before, same)) if *same == style => before.push_str(words),
        _ => pieces.push(Piece::Words(words.to_string(), style)),
    }
}

/// The line height a [`MessageText`] of `text` draws with, for a mark that
/// stands beside it. Every line of one text gets the same height, so the lines
/// stay even.
pub fn message_line_height(text: &str) -> LineHeight {
    if message_parts_or_words(text)
        .iter()
        .any(|part| matches!(part, MessagePart::Key(_)))
    {
        LineHeight::RelativeToFont(KEY_LINE_HEIGHT)
    } else {
        LineHeight::default()
    }
}

fn spawn_pieces(line: &mut ChildSpawnerCommands, pieces: &[Piece], message: &MessageText) {
    let mut rest = message.typed.unwrap_or(usize::MAX);
    let line_height = message_line_height(&message.text);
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
                    height: Some(message.px * CAPITAL_HEIGHT),
                    ..default()
                },
            ));
        } else {
            let (typed, untyped) = piece.split(rest);
            let tone = match piece {
                Piece::Label(_) => UiColorType::Accent,
                Piece::Words(_, style) => style.tone(message.tone),
                Piece::Picture { .. } => message.tone,
            };
            line.spawn((
                MessagePiece {
                    index,
                    untyped: false,
                },
                UiText,
                TextSpan::new(typed),
                TextFont::from_font_size(message.px),
                line_height,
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
                line_height,
                TextColor(Color::NONE),
            ));
        }
        rest = rest.saturating_sub(piece.letters());
    }
}

/// Put each keycap's middle on the middle of the capital letters.
///
/// The text layout stands an inline picture on the baseline and has no other
/// alignment. So the layout only reserves the cap's width, in a box as tall as
/// a capital letter, and the cap is drawn around the middle of that box. The
/// layout is written past change detection: a text laid out this frame is
/// already marked, and a mark from here would move its caps again.
fn center_keycaps(
    mut q_text: Query<(&LaidOutMessage, &mut TextLayoutInfo), Changed<TextLayoutInfo>>,
    q_piece: Query<&MessagePiece>,
) {
    for (message, mut layout) in &mut q_text {
        let layout = layout.bypass_change_detection();
        let scale = layout.scale_factor;
        for (entity, _, rect) in &mut layout.inline_boxes {
            let Ok(piece) = q_piece.get(*entity) else {
                continue;
            };
            if let Some(Piece::Picture { size, .. }) = message.pieces.get(piece.index) {
                *rect = centered_on(*rect, *size * scale);
            }
        }
    }
}

/// A box of `size` around the middle of `reserved`, on whole pixels so the
/// letter on the cap stays sharp.
fn centered_on(reserved: Rect, size: Vec2) -> Rect {
    let min = (reserved.center() - size / 2.0).round();
    Rect::from_corners(min, min + size)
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

    #[test]
    fn a_style_reaches_over_a_key_and_ends_at_its_mark() {
        use WordStyleType::{Bold, Code, Plain};
        let mut style = Plain;
        assert_eq!(
            styled_words("Press **STOP ", &mut style),
            [("Press ", Plain), ("STOP ", Bold)]
        );
        // The key stands here, between two runs of words.
        assert_eq!(
            styled_words(" now** or `a ** b`.", &mut style),
            [
                (" now", Bold),
                (" or ", Plain),
                ("a ** b", Code),
                (".", Plain)
            ]
        );
        assert_eq!(style, Plain);
    }

    #[test]
    fn a_keycap_is_drawn_around_the_middle_of_the_capital_letters() {
        // The layout stands the reserved box on the baseline, here y = 40.
        let capital = 20.0 * CAPITAL_HEIGHT;
        let reserved = Rect::new(100.0, 40.0 - capital, 130.0, 40.0);
        let cap = centered_on(reserved, Vec2::splat(20.0 * KEY_HEIGHT));

        assert_eq!(cap.size(), Vec2::splat(30.0));
        // Whole pixels cost at most half a pixel.
        assert!((cap.center() - reserved.center()).abs().max_element() <= 0.5);
        assert!(cap.max.y > 40.0, "the cap reaches under the baseline");
    }
}
