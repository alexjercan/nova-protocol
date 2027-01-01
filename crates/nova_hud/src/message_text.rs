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
    text::{ComputedTextBlock, LetterSpacing, LineHeight, TextLayoutInfo},
    ui::UiSystems,
};
use nova_input::prelude::*;
use nova_ship::prelude::taught_keys;
use nova_ui::{
    theme::UiColorType,
    widget::{ThemedText, UiText},
};

use super::{key_glyphs::KeyCap, NovaHudAssets, OBJECTIVE_GOLD};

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

/// A cap this many times as wide as it is tall has a word in small letters on
/// it, as `Space` has. It draws larger by [`WIDE_KEY_GROWTH`], so the word reads
/// like the letters on the other caps. The leading of the line has the room.
const WIDE_KEY_ASPECT: f32 = 1.7;
const WIDE_KEY_GROWTH: f32 = 1.25;

/// The light rim of a key: a black cap is lost on a dark panel without it. Its
/// width as a share of the cap's height, and how far it goes to white.
const KEY_RIM: f32 = 1.0 / 30.0;
const KEY_RIM_LIGHT: f32 = 0.45;

/// The width of a letter of the font against the font size. Every letter has the
/// same one.
const LETTER_WIDTH: f32 = 0.5;

/// The unseen letter that holds a keycap's place in the text. A capital: its
/// middle is where the cap goes.
const KEYCAP_LETTER: &str = "H";

/// What stands before the words of an objective: the diamond of its mark in the
/// world. The space does not break, so the diamond never ends a line alone.
const GOAL_MARK: &str = "\u{25c6}\u{a0}";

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
    /// The words of the objective, in the gold of its mark in the world.
    Goal,
}

impl WordStyleType {
    /// The theme colour of the words, in a text of the colour `plain`. `None`
    /// for the objective, whose gold is the same in every theme.
    fn tone(self, plain: UiColorType) -> Option<UiColorType> {
        match self {
            Self::Plain => Some(plain),
            Self::Bold => Some(UiColorType::Accent),
            Self::Code => Some(UiColorType::Info),
            Self::Goal => None,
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
            MessagePart::Goal => GOAL_MARK.chars().count(),
            MessagePart::GoalEnd => 0,
        })
        .sum()
}

fn look_word(device: InputDeviceType) -> &'static str {
    match device {
        InputDeviceType::Desk => "mouse",
        InputDeviceType::Pad => "stick",
    }
}

/// The room a keycap takes in a line, in letters: the widest cap, `Space`.
const KEYCAP_LETTERS: usize = 7;

/// The letters that take room in a line of `text`, with a run of marks for each
/// keycap.
fn message_room(text: &str) -> String {
    message_parts_or_words(text)
        .into_iter()
        .map(|part| match part {
            MessagePart::Words(words) => words.to_string(),
            MessagePart::Key(_) => "#".repeat(KEYCAP_LETTERS),
            MessagePart::Look => look_word(InputDeviceType::Desk).to_string(),
            MessagePart::Goal => GOAL_MARK.to_string(),
            MessagePart::GoalEnd => String::new(),
        })
        .collect()
}

/// How tall `text` draws at the font size `px` in a column `width` wide, in
/// logical px. An estimate from the letter count, for a box that must pick a
/// size before the layout runs.
pub(crate) fn message_height(text: &str, px: f32, width: f32) -> f32 {
    let columns = ((width / (px * LETTER_WIDTH)) as usize).max(1);
    let mut lines = 0;
    for line in message_room(text).split('\n') {
        lines += 1;
        let mut used = 0;
        for word in line.split_whitespace() {
            let letters = word.chars().count();
            let wanted = if used == 0 {
                letters
            } else {
                used + 1 + letters
            };
            if used > 0 && wanted > columns {
                lines += 1;
                used = letters;
            } else {
                used = wanted;
            }
            // A word longer than the column breaks inside.
            while used > columns {
                lines += 1;
                used -= columns;
            }
        }
    }
    let line = match message_line_height(text) {
        LineHeight::RelativeToFont(share) => share * px,
        LineHeight::Px(height) => height,
    };
    lines as f32 * line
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

/// The unseen letter that holds a keycap's place, with the index of its piece.
#[derive(Component, Clone, Copy)]
struct KeycapSpace(usize);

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
    let mut cut: Vec<u8> = (min.y..min.y + size.y)
        .flat_map(|y| {
            let start = y as usize * row + min.x as usize * pixel;
            data[start..start + size.x as usize * pixel].iter().copied()
        })
        .collect();
    if pixel == 4 {
        light_the_rim(&mut cut, size.x as usize);
    }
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

/// How large `cap` draws in a text at the font size `px`.
fn key_size(cap: &KeyCap, px: f32) -> Vec2 {
    let size = cap.row_size(px * KEY_HEIGHT);
    if cap.aspect() > WIDE_KEY_ASPECT {
        size * WIDE_KEY_GROWTH
    } else {
        size
    }
}

/// Give the black cap in `data`, `width` pixels of RGBA in a row, its light rim.
/// The mouse and the pad buttons are drawn with a light one, and keep it.
fn light_the_rim(data: &mut [u8], width: usize) {
    const RGBA: usize = 4;
    const SOLID: u8 = 128;
    let height = data.len() / (width * RGBA);
    let depth = ((height as f32 * KEY_RIM).round() as usize).max(1);
    let solid = |x: usize, y: usize| data[(y * width + x) * RGBA + 3] >= SOLID;
    let rim: Vec<usize> = (0..width * height)
        .filter(|at| {
            let (x, y) = (at % width, at / width);
            let inside = x >= depth && y >= depth && x + depth < width && y + depth < height;
            solid(x, y)
                && !(inside
                    && solid(x - depth, y)
                    && solid(x + depth, y)
                    && solid(x, y - depth)
                    && solid(x, y + depth))
        })
        .map(|at| at * RGBA)
        .collect();
    let light: usize = rim.iter().map(|at| usize::from(data[*at])).sum();
    if light > rim.len() * usize::from(SOLID) {
        return;
    }
    for at in rim {
        for part in &mut data[at..at + RGBA - 1] {
            *part += (f32::from(u8::MAX - *part) * KEY_RIM_LIGHT) as u8;
        }
    }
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
                MessagePart::Goal => {
                    style = WordStyleType::Goal;
                    push_words(&mut pieces, GOAL_MARK, style);
                    continue;
                }
                MessagePart::GoalEnd => {
                    style = WordStyleType::Plain;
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
                        let size = key_size(&cap, message.px);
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
                // No size: the letter below takes the room.
                InlineImage {
                    image: image.clone(),
                    color: picture_tint(rest),
                    width: Some(0.0),
                    height: Some(0.0),
                    ..default()
                },
            ));
            line.spawn((
                KeycapSpace(index),
                UiText,
                TextSpan::new(KEYCAP_LETTER),
                TextFont::from_font_size(message.px),
                LetterSpacing::Px(size.x - message.px * LETTER_WIDTH),
                line_height,
                TextColor(Color::NONE),
            ));
        } else {
            let (typed, untyped) = piece.split(rest);
            let tone = match piece {
                Piece::Label(_) => Some(UiColorType::Accent),
                Piece::Words(_, style) => style.tone(message.tone),
                Piece::Picture { .. } => Some(message.tone),
            };
            let mut out = line.spawn((
                MessagePiece {
                    index,
                    untyped: false,
                },
                UiText,
                TextSpan::new(typed),
                TextFont::from_font_size(message.px),
                line_height,
                TextColor(OBJECTIVE_GOLD),
            ));
            if let Some(tone) = tone {
                out.insert((TextColor(Color::NONE), ThemedText::new(tone)));
            }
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

/// Draw each keycap over the unseen letter that holds its place.
///
/// The text layout may always end a line after an inline picture, which would
/// put the comma after a key alone on the next line. It never does so between a
/// letter and a comma. So a letter as wide as the cap takes the room, and the
/// picture itself has none. The layout is written past change detection: a text
/// laid out this frame is already marked, and a mark from here would move its
/// caps again.
fn center_keycaps(
    mut q_text: Query<
        (&LaidOutMessage, &ComputedTextBlock, &mut TextLayoutInfo),
        Changed<TextLayoutInfo>,
    >,
    q_piece: Query<&MessagePiece>,
    q_space: Query<&KeycapSpace>,
) {
    for (message, block, mut layout) in &mut q_text {
        let TextLayoutInfo {
            scale_factor,
            glyphs,
            run_geometry,
            inline_boxes,
            ..
        } = layout.bypass_change_detection();
        for (entity, _, rect) in inline_boxes {
            let Ok(piece) = q_piece.get(*entity) else {
                continue;
            };
            let Some(Piece::Picture { size, .. }) = message.pieces.get(piece.index) else {
                continue;
            };
            let section = block.entities().iter().position(|section| {
                q_space
                    .get(section.entity)
                    .is_ok_and(|space| space.0 == piece.index)
            });
            let run = run_geometry
                .iter()
                .find(|run| Some(run.section_index as usize) == section);
            let letter = glyphs
                .iter()
                .find(|glyph| Some(glyph.section_index as usize) == section);
            if let (Some(run), Some(letter)) = (run, letter) {
                let middle = Vec2::new(run.bounds.center().x, letter.position.y);
                *rect = centered_on(middle, *size * *scale_factor);
            }
        }
    }
}

/// A box of `size` around `middle`, on whole pixels so the letter on the cap
/// stays sharp.
fn centered_on(middle: Vec2, size: Vec2) -> Rect {
    let min = (middle - size / 2.0).round();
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
    use super::{
        super::chip_layout_rig::{chip_layout_app, settle},
        *,
    };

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

    /// `Press [cap]<mark> it opens on Hull`, laid out `width` px wide at 20 px.
    fn spawn_line(app: &mut App, mark: char, width: f32) -> Entity {
        let message = MessageText::new("Press {key:pause}", 20.0, UiColorType::Text);
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        let pieces = vec![
            Piece::Words("Press ".to_string(), WordStyleType::Plain),
            Piece::Picture {
                image,
                size: Vec2::new(50.0, 30.0),
            },
            Piece::Words(format!("{mark} it opens on Hull"), WordStyleType::Plain),
        ];
        let mut commands = app.world_mut().commands();
        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(width),
                    ..default()
                },
                Text::default(),
                UiText,
                TextFont::from_font_size(message.px),
            ))
            .with_children(|line| spawn_pieces(line, &pieces, &message))
            .insert(LaidOutMessage {
                pieces,
                px: message.px,
                tone: Some(message.tone),
            })
            .id()
    }

    /// The drawn cap, and the middle of the first glyph of piece `index`.
    fn cap_and_glyph(app: &App, line: Entity, index: usize) -> (Rect, Vec2) {
        let world = app.world();
        let layout = world.get::<TextLayoutInfo>(line).unwrap();
        let block = world.get::<ComputedTextBlock>(line).unwrap();
        let glyph = layout
            .glyphs
            .iter()
            .find(|glyph| {
                let entity = block.entities()[glyph.section_index as usize].entity;
                world
                    .get::<MessagePiece>(entity)
                    .is_some_and(|piece| piece.index == index)
            })
            .expect("the piece has a glyph");
        (layout.inline_boxes[0].2, glyph.position)
    }

    #[test]
    fn punctuation_stays_on_the_line_of_the_key_before_it() {
        let mut app = chip_layout_app();
        app.add_systems(PostUpdate, center_keycaps.after(UiSystems::PostLayout));
        // From the cap and its mark alone on a line to the whole text on one.
        let lines: Vec<_> = [',', '.', ';', ':', '!', '?', ')']
            .into_iter()
            .flat_map(|mark| (62..320).step_by(3).map(move |width| (mark, width as f32)))
            .map(|(mark, width)| (mark, width, spawn_line(&mut app, mark, width)))
            .collect();
        settle(&mut app);

        let mut wrapped_before_the_key = 0;
        for (mark, width, line) in lines {
            let (cap, glyph) = cap_and_glyph(&app, line, 2);
            assert!(
                glyph.x > cap.max.x && glyph.y > cap.min.y && glyph.y < cap.max.y,
                "{mark:?} at {width} px: the cap is at {cap:?}, the mark at {glyph:?}"
            );
            assert!(cap.max.x <= width, "{width} px: the cap is at {cap:?}");
            let (_, first) = cap_and_glyph(&app, line, 0);
            wrapped_before_the_key += usize::from(cap.min.y > first.y);
        }
        assert!(wrapped_before_the_key > 0, "a line still breaks at a key");
    }

    /// A black cap gets a light rim inside its edge. One with a light rim of its
    /// own stays as it is.
    #[test]
    fn only_a_black_key_gets_a_light_rim() {
        const SIDE: usize = 6;
        let key = |rim: u8| -> Vec<u8> {
            (0..SIDE * SIDE)
                .flat_map(|at| {
                    let (x, y) = (at % SIDE, at / SIDE);
                    let edge = x == 0 || y == 0 || x == SIDE - 1 || y == SIDE - 1;
                    let tone = if edge { rim } else { 10 };
                    [tone, tone, tone, 255]
                })
                .collect()
        };
        let mut black = key(10);
        light_the_rim(&mut black, SIDE);
        assert!(black[0] > 100, "the corner");
        assert_eq!(black[(SIDE + 1) * 4], 10, "inside the rim");
        let mut outlined = key(230);
        light_the_rim(&mut outlined, SIDE);
        assert_eq!(outlined, key(230));
    }

    #[test]
    fn a_keycap_is_drawn_around_the_middle_of_the_capital_letters() {
        let mut app = chip_layout_app();
        app.add_systems(PostUpdate, center_keycaps.after(UiSystems::PostLayout));
        let line = spawn_line(&mut app, ',', 600.0);
        settle(&mut app);

        // The glyph is the P of "Press", on the same line.
        let (cap, capital) = cap_and_glyph(&app, line, 0);
        assert_eq!(cap.size(), Vec2::new(50.0, 30.0));
        // Whole pixels cost at most half a pixel, for the cap and for the glyph.
        assert!((cap.center().y - capital.y).abs() <= 1.0);
    }
}
