//! The tile row: a main-menu entry as a line of text beside its icon, which
//! stands in a square tile at the right end. It has no box of its own, so a
//! list of them leaves the picture behind it in view.
//!
//! [`paint_tile_rows`] is the one paint path and the one that sizes a row. It
//! writes a row when its state, its size or the theme changes.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, Pressed},
    ui_widgets::Button,
};

use super::{metrics::TEXT, ThemedText, UiText};
use crate::{
    screen::EllipsisText,
    theme::{
        ActiveUiTheme, ButtonState, ResolvedFill, RowState, ThemeButton, UiColorType, UiMetric,
        BORDER_W,
    },
};

/// What a tile row stands for, which picks its ink and its size.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileRowType {
    /// The one entry the screen offers first: larger, on a lit tile.
    Lead,
    /// Every other entry.
    Plain,
    /// An entry that ends something: danger ink.
    Danger,
}

/// How large the rows of a list are. The list's owner sets it on each row
/// from the room that the window has.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TileRowSizeType {
    /// The desktop size.
    #[default]
    Full,
    /// For a narrow or a short window. Also drops the caption's tail.
    Compact,
}

/// Marks the row that the arrow keys stand on. It is drawn as a hovered row is,
/// and while a row has it, no other row lights under the pointer. The list's
/// owner moves it, and takes it away when the player goes back to the pointer.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct TileRowKeyed;

/// The measures of one row, in logical px.
struct TileRowSize {
    /// The height of the row.
    row: f32,
    /// The label's text size.
    text: f32,
    /// The side of the tile.
    tile: f32,
    /// The side of the icon in the tile.
    icon: f32,
    /// Between the label and the tile.
    gap: f32,
}

impl TileRowSizeType {
    fn measure(self, kind: TileRowType) -> TileRowSize {
        let lead = kind == TileRowType::Lead;
        let (row, text, tile, icon, gap) = match (self, lead) {
            (Self::Full, true) => (44.0, 22.0, 40.0, 20.0, 14.0),
            (Self::Full, false) => (40.0, 18.0, 40.0, 20.0, 14.0),
            (Self::Compact, true) => (34.0, 16.0, 26.0, 14.0, 10.0),
            (Self::Compact, false) => (28.0, 14.0, 26.0, 14.0, 10.0),
        };
        TileRowSize {
            row,
            text,
            tile,
            icon,
            gap,
        }
    }
}

/// The parts of a tile row that [`paint_tile_rows`] writes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileRowPartType {
    /// The label.
    Label,
    /// The end of the caption, which a compact row does not show.
    CaptionTail,
    /// The square behind the icon.
    Tile,
    /// The icon.
    Icon,
}

/// What [`paint_tile_rows`] last drew a row as. `None` is a new row.
#[derive(Component, Default)]
pub struct TileRowPainted(Option<(TileRowSizeType, ButtonState)>);

/// The build recipe of a [`tile_row`].
#[derive(Clone, Debug)]
pub struct TileRowSpec {
    label: String,
    icon: Handle<Image>,
    kind: TileRowType,
    caption: Option<(String, String)>,
}

impl TileRowSpec {
    /// A plain row: `label` beside the white mask `icon`.
    pub fn new(label: impl Into<String>, icon: Handle<Image>) -> Self {
        Self {
            label: label.into(),
            icon,
            kind: TileRowType::Plain,
            caption: None,
        }
    }

    /// The row as the screen's first entry, if `lead`.
    pub fn lead(mut self, lead: bool) -> Self {
        if lead {
            self.kind = TileRowType::Lead;
        }
        self
    }

    /// The row in danger ink.
    pub fn danger(mut self) -> Self {
        self.kind = TileRowType::Danger;
        self
    }

    /// A small line under the label: `name`, cut with an ellipsis where it
    /// does not fit, then `tail`, which a compact row leaves out.
    pub fn caption(mut self, name: impl Into<String>, tail: impl Into<String>) -> Self {
        self.caption = Some((name.into(), tail.into()));
        self
    }
}

/// A line of a tile row, never wrapped.
fn line(value: String, size: f32) -> impl Bundle {
    (
        UiText,
        Text::new(value),
        TextLayout::new(Justify::Right, LineBreak::NoWrap),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(Color::NONE),
        Pickable::IGNORE,
    )
}

/// A menu entry that fills its column: the label, its caption and the icon's
/// tile, all at the right end. Spawns unpainted at [`TileRowSizeType::Full`].
pub fn tile_row(spec: TileRowSpec) -> impl Bundle {
    let TileRowSpec {
        label,
        icon,
        kind,
        caption,
    } = spec;
    (
        kind,
        TileRowSizeType::default(),
        TileRowPainted::default(),
        Button,
        Hovered::default(),
        Node {
            width: percent(100),
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::NONE),
        Children::spawn((
            Spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    min_width: px(0),
                    ..default()
                },
                Pickable::IGNORE,
                Children::spawn((
                    Spawn((TileRowPartType::Label, line(label, TEXT))),
                    SpawnIter(caption.into_iter().map(caption_line)),
                )),
            )),
            Spawn((
                TileRowPartType::Tile,
                Node {
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(px(BORDER_W)),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor::all(Color::NONE),
                Pickable::IGNORE,
                children![(
                    TileRowPartType::Icon,
                    ImageNode::new(icon).with_color(Color::NONE),
                    Node::default(),
                    Pickable::IGNORE,
                )],
            )),
        )),
    )
}

/// The caption: the name in a cell that cuts it, then the tail. In body ink,
/// because a dimmer one gets lost over a bright backdrop.
fn caption_line((name, tail): (String, String)) -> impl Bundle {
    (
        Node {
            max_width: percent(100),
            ..default()
        },
        Pickable::IGNORE,
        children![
            (
                Node {
                    min_width: px(0),
                    overflow: Overflow::clip(),
                    ..default()
                },
                Pickable::IGNORE,
                children![(
                    line(name.clone(), TEXT),
                    EllipsisText(name),
                    ThemedText::new(UiColorType::TextBody),
                )],
            ),
            (
                TileRowPartType::CaptionTail,
                line(tail, TEXT),
                Node {
                    flex_shrink: 0.0,
                    ..default()
                },
                ThemedText::new(UiColorType::TextBody),
            ),
        ],
    )
}

/// The colours of one row.
struct TileRowPaint {
    /// Behind the whole row.
    wash: Color,
    label: Color,
    tile: ResolvedFill,
    border: Color,
    icon: Color,
}

impl TileRowPaint {
    fn resolve(theme: &ActiveUiTheme, kind: TileRowType, state: ButtonState) -> Self {
        let flat = |base| ResolvedFill {
            base,
            gradient: None,
        };
        if state == ButtonState::Disabled {
            let dead = theme.button(ThemeButton::Default, state);
            return Self {
                wash: Color::NONE,
                label: dead.text,
                tile: dead.fill.clone(),
                border: dead.border,
                icon: dead.text,
            };
        }
        let lit = state != ButtonState::Normal;
        let wash = |on: Color| if lit { on } else { Color::NONE };
        let row = theme.list_row(RowState::resolve(false, true)).fill.base;
        let nominal = theme.color(UiColorType::Nominal);
        match kind {
            TileRowType::Lead => Self {
                wash: wash(row),
                label: if lit {
                    theme.color(UiColorType::TextHover)
                } else {
                    nominal
                },
                tile: flat(nominal),
                border: nominal,
                icon: theme.color(UiColorType::TextInverse),
            },
            TileRowType::Plain => Self {
                wash: wash(row),
                label: theme.color(if lit {
                    UiColorType::TextHover
                } else {
                    UiColorType::TextBody
                }),
                tile: theme.button(ThemeButton::Default, state).fill.clone(),
                border: if lit {
                    nominal
                } else {
                    theme.button(ThemeButton::Ghost, state).border
                },
                icon: theme.color(if lit {
                    UiColorType::TextHover
                } else {
                    UiColorType::Text
                }),
            },
            TileRowType::Danger => {
                let danger = theme.color(UiColorType::Danger);
                // Plain danger red is dim for a small word over the scene.
                let ink = if lit {
                    theme.color(UiColorType::DangerText)
                } else {
                    danger.mix(&theme.color(UiColorType::Highlight), 0.34)
                };
                Self {
                    wash: wash(danger.with_alpha(0.16)),
                    label: ink,
                    tile: theme.button(ThemeButton::Default, state).fill.clone(),
                    border: if lit { danger } else { danger.with_alpha(0.6) },
                    icon: ink,
                }
            }
        }
    }
}

/// The parts of a tile row, each with what it can be painted by.
type TileRowParts<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static TileRowPartType,
        &'static mut Node,
        Option<&'static mut TextColor>,
        Option<&'static mut TextFont>,
        Option<&'static mut ImageNode>,
        Option<&'static mut BackgroundColor>,
        Option<&'static mut BorderColor>,
    ),
    Without<TileRowType>,
>;

/// Size and paint each row that is new or whose state or size changed, and
/// every row on a theme change.
pub(super) fn paint_tile_rows(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut rows: Query<(
        Entity,
        &TileRowType,
        &TileRowSizeType,
        &Hovered,
        Has<TileRowKeyed>,
        Has<Pressed>,
        Has<InteractionDisabled>,
        &mut TileRowPainted,
        &mut Node,
        &mut BackgroundColor,
    )>,
    keyed_rows: Query<(), With<TileRowKeyed>>,
    children: Query<&Children>,
    mut parts: TileRowParts,
) {
    let keys_lead = !keyed_rows.is_empty();
    for (row, kind, size, hovered, keyed, pressed, disabled, mut painted, mut node, mut wash) in
        &mut rows
    {
        let lit = if keys_lead { keyed } else { hovered.get() };
        let state = ButtonState::resolve(disabled, pressed, false, lit);
        if painted.0 == Some((*size, state)) && !theme.is_changed() {
            continue;
        }
        painted.0 = Some((*size, state));
        let paint = TileRowPaint::resolve(&theme, *kind, state);
        let measure = size.measure(*kind);
        let radius = BorderRadius::all(px(theme.metric(UiMetric::Radius)));
        node.height = px(measure.row);
        node.column_gap = px(measure.gap);
        node.border_radius = radius;
        wash.0 = paint.wash;
        for descendant in children.iter_descendants(row) {
            let Ok((entity, part, mut node, ink, font, image, fill, border)) =
                parts.get_mut(descendant)
            else {
                continue;
            };
            match part {
                TileRowPartType::Label => {
                    if let (Some(mut ink), Some(mut font)) = (ink, font) {
                        ink.0 = paint.label;
                        font.font_size = FontSize::Px(measure.text);
                    }
                }
                TileRowPartType::CaptionTail => {
                    node.display = match size {
                        TileRowSizeType::Full => Display::Flex,
                        TileRowSizeType::Compact => Display::None,
                    };
                }
                TileRowPartType::Tile => {
                    node.width = px(measure.tile);
                    node.height = px(measure.tile);
                    node.border_radius = radius;
                    if let (Some(mut fill), Some(mut border)) = (fill, border) {
                        fill.0 = paint.tile.base;
                        border.set_all(paint.border);
                    }
                    // `try_`: a redraw of the list despawns rows in the frame
                    // that paints them.
                    let mut tile = commands.entity(entity);
                    match &paint.tile.gradient {
                        Some(gradient) => tile.try_insert(gradient.clone()),
                        None => tile.try_remove::<BackgroundGradient>(),
                    };
                }
                TileRowPartType::Icon => {
                    node.width = px(measure.icon);
                    node.height = px(measure.icon);
                    if let Some(mut image) = image {
                        image.color = paint.icon;
                    }
                }
            }
        }
    }
}
