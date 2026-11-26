//! The recipe card: one look for everything that turns goods into goods or
//! into a repair. Needs on the left, an arrow with the time (or the cost)
//! in the middle, what it makes or gives on the right.
//!
//! A need tile shows `need N have M`; a need the player is short of frames
//! itself in the danger tone and paints its `have` figure red. The arrow runs
//! empty while the recipe waits and fills while it runs ([`RecipeArrow`]).
//! A repair's out tile carries a gain bar: what the part has, and what the
//! repair adds.
//!
//! The card owns no amount: a caller that makes N puts an
//! [`amount_row`](super::amount_row) under it, with its confirm verb.

use bevy::prelude::*;

use super::{
    metrics::TEXT_LABEL, text, TextRole, ThemedBorder, ThemedFill, ThemedImageTint, ThemedText,
    UiText,
};
use crate::theme::{UiColorType, BORDER_W};

/// The side of a tile's item icon.
const TILE_ICON_PX: f32 = 22.0;
/// The gap between a card's sides and between a tile's icon and its text.
const TILE_GAP: f32 = 6.0;
/// The gap between the tiles of a side and its label.
const SIDE_GAP: f32 = 4.0;
/// The width of the arrow column.
const ARROW_W: f32 = 52.0;
/// How far down the arrow sits, so it lines up with the first tile under
/// the side labels.
const ARROW_DROP: f32 = 16.0;
/// The thickness of the arrow's line.
const ARROW_LINE_H: f32 = 2.0;
/// The column heights of the arrow's head, left to right: a right-pointing
/// triangle eight px long and ten high, one px column at a time.
const ARROW_HEAD: [f32; 8] = [10.0, 9.0, 8.0, 6.0, 5.0, 4.0, 3.0, 1.0];
/// The height of a repair tile's gain bar.
const GAIN_H: f32 = 6.0;

/// One input of a recipe: an item, how many one run takes, and how many the
/// player has where the recipe draws from.
#[derive(Clone, Debug)]
pub struct RecipeNeed {
    /// The item's name.
    pub name: String,
    /// The game's icon for the item (its category mask).
    pub icon: Handle<Image>,
    /// The icon's tint (the category colour).
    pub tone: UiColorType,
    /// How many one run takes.
    pub need: u32,
    /// How many the player has.
    pub have: u32,
}

impl RecipeNeed {
    /// The player has fewer than one run takes.
    pub fn is_short(&self) -> bool {
        self.have < self.need
    }
}

/// One output of a recipe: an item made, or a part repaired.
#[derive(Clone, Debug)]
pub struct RecipeOut {
    /// The item's or the part's name.
    pub name: String,
    /// The game's icon for it (an item category mask, a section icon).
    pub icon: Handle<Image>,
    /// The icon's tint.
    pub tone: UiColorType,
    /// The count line, as runs of text: `(word, false)` dim, `(figure, true)`
    /// in body ink. `make 1` is `[("make ", false), ("1", true)]`.
    pub line: Vec<(String, bool)>,
    /// A repair's gain bar: the share the part has and the share the repair
    /// adds, both `0..=1`.
    pub gain: Option<(f32, f32)>,
}

impl RecipeOut {
    /// An item the recipe makes `count` of: `make N`.
    pub fn make(name: &str, icon: Handle<Image>, tone: UiColorType, count: u32) -> Self {
        Self {
            name: name.to_string(),
            icon,
            tone,
            line: vec![("make ".to_string(), false), (count.to_string(), true)],
            gain: None,
        }
    }
}

/// What a [`recipe_card`] shows.
#[derive(Clone, Debug)]
pub struct RecipeSpec {
    /// The inputs.
    pub needs: Vec<RecipeNeed>,
    /// The time (`10 s`) or the cost (`1,200 cr`) over the arrow.
    pub over: String,
    /// The dim line under the arrow: `of 10 s` while it runs, `20 s each`.
    /// Empty for none.
    pub under: String,
    /// The share of the run done, while it runs.
    pub progress: Option<f32>,
    /// The out side's label: `Makes`, `Gives`.
    pub out_label: &'static str,
    /// The outputs.
    pub outs: Vec<RecipeOut>,
}

/// A recipe card's arrow and its run. Write `progress` to move the fill;
/// write the [`RecipeArrowOver`] and [`RecipeArrowUnder`] texts with it.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct RecipeArrow {
    /// The share of the run done, `0..=1`, or `None` while it waits.
    pub progress: Option<f32>,
}

/// Marks the text over a recipe arrow.
#[derive(Component)]
pub struct RecipeArrowOver;

/// Marks the dim text under a recipe arrow.
#[derive(Component)]
pub struct RecipeArrowUnder;

/// Marks a recipe arrow's run fill.
#[derive(Component)]
pub(super) struct RecipeArrowFill;

/// Marks a column of a recipe arrow's head.
#[derive(Component)]
pub(super) struct RecipeArrowHead;

/// Marks a recipe need tile; the caller names it.
#[derive(Component)]
pub struct RecipeNeedTile;

/// Marks a recipe out tile; the caller names it.
#[derive(Component)]
pub struct RecipeOutTile;

/// A recipe card: a framed dark well holding the needs, the arrow and the
/// outs side by side. The sides share the width; the arrow keeps
/// [`ARROW_W`].
pub fn recipe_card(spec: RecipeSpec) -> impl Bundle {
    let RecipeSpec {
        needs,
        over,
        under,
        progress,
        out_label,
        outs,
    } = spec;
    (
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(px(8)),
            row_gap: px(8),
            border: UiRect::all(px(BORDER_W)),
            min_width: px(0),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        ThemedBorder::alpha(UiColorType::Text, 0.16),
        ThemedFill::alpha(UiColorType::Shadow, 0.28),
        Children::spawn(Spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: px(TILE_GAP),
                min_width: px(0),
                ..default()
            },
            Children::spawn((
                Spawn(side(
                    "Needs",
                    needs.into_iter().map(need_tile).collect::<Vec<_>>(),
                )),
                Spawn(arrow(over, under, progress)),
                Spawn(side(
                    out_label,
                    outs.into_iter().map(out_tile).collect::<Vec<_>>(),
                )),
            )),
        ))),
    )
}

/// A card side: its dim label, then its tiles, [`SIDE_GAP`] apart.
fn side<B: Bundle>(label: &str, tiles: Vec<B>) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(SIDE_GAP),
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                text(label.to_string(), TextRole::Label),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
            )),
            SpawnIter(tiles.into_iter()),
        )),
    )
}

/// The frame of a tile: icon and text side by side, [`TILE_GAP`] apart.
fn tile_node() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: px(TILE_GAP),
        padding: UiRect::axes(px(TILE_GAP), px(4)),
        border: UiRect::all(px(BORDER_W)),
        min_width: px(0),
        ..default()
    }
}

/// A tile's item icon: the game's art at [`TILE_ICON_PX`], tinted.
fn tile_icon(icon: Handle<Image>, tone: UiColorType) -> impl Bundle {
    (
        ImageNode::new(icon),
        Node {
            width: px(TILE_ICON_PX),
            height: px(TILE_ICON_PX),
            flex_shrink: 0.0,
            ..default()
        },
        ThemedImageTint::new(tone),
        Pickable::IGNORE,
    )
}

/// A tile's name and count line, one over the other.
fn tile_words(name: String, line: Vec<(String, UiColorType)>) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                text(name, TextRole::Value),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
            )),
            Spawn((
                UiText,
                Text::new(""),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                Children::spawn(SpawnIter(
                    line.into_iter().map(|(run, tone)| count_span(run, tone)),
                )),
            )),
        )),
    )
}

/// One run of a tile's count line.
fn count_span(run: String, tone: UiColorType) -> impl Bundle {
    (
        UiText,
        TextSpan::new(run),
        TextFont {
            font_size: FontSize::Px(TEXT_LABEL),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(tone),
    )
}

/// A need tile: `need N have M`, framed red when short.
fn need_tile(need: RecipeNeed) -> impl Bundle {
    let short = need.is_short();
    let have_tone = if short {
        UiColorType::Danger
    } else {
        UiColorType::TextBody
    };
    let (border, fill) = if short {
        (
            ThemedBorder::alpha(UiColorType::Danger, 0.6),
            ThemedFill::alpha(UiColorType::Danger, 0.06),
        )
    } else {
        (
            ThemedBorder::alpha(UiColorType::Text, 0.25),
            ThemedFill::alpha(UiColorType::Text, 0.05),
        )
    };
    let line = vec![
        ("need ".to_string(), UiColorType::TextSecondary),
        (need.need.to_string(), UiColorType::TextBody),
        (" have ".to_string(), UiColorType::TextSecondary),
        (need.have.to_string(), have_tone),
    ];
    (
        RecipeNeedTile,
        tile_node(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        border,
        fill,
        Pickable::IGNORE,
        Children::spawn((
            Spawn(tile_icon(need.icon, need.tone)),
            Spawn(tile_words(need.name, line)),
        )),
    )
}

/// An out tile: lit frame with a glow, its count line, and a gain bar for a
/// repair.
fn out_tile(out: RecipeOut) -> impl Bundle {
    let line = out
        .line
        .into_iter()
        .map(|(run, figure)| {
            let tone = if figure {
                UiColorType::TextBody
            } else {
                UiColorType::TextSecondary
            };
            (run, tone)
        })
        .collect();
    let gain = out.gain;
    (
        RecipeOutTile,
        tile_node(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        ThemedBorder::new(UiColorType::Text),
        ThemedFill::alpha(UiColorType::Text, 0.12),
        BoxShadow::new(Color::NONE, Val::ZERO, Val::ZERO, Val::ZERO, px(6)),
        OutGlow,
        Pickable::IGNORE,
        Children::spawn((
            Spawn(tile_icon(out.icon, out.tone)),
            Spawn(tile_words(out.name, line)),
            SpawnIter(gain.into_iter().map(gain_bar)),
        )),
    )
}

/// Marks an out tile's glow, painted by [`sync_recipe_arrows`].
#[derive(Component)]
pub(super) struct OutGlow;

/// A repair's gain bar across the whole tile: the share the part has dim,
/// the share the repair adds lit.
fn gain_bar((base, add): (f32, f32)) -> impl Bundle {
    let base = base.clamp(0.0, 1.0);
    let add = add.clamp(0.0, 1.0 - base);
    (
        Node {
            width: percent(100),
            height: px(GAIN_H),
            margin: UiRect::top(px(SIDE_GAP)),
            flex_direction: FlexDirection::Row,
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(UiColorType::Text, 0.16),
        Pickable::IGNORE,
        children![
            (
                Node {
                    width: percent(base * 100.0),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedFill::new(UiColorType::TextSecondary),
            ),
            (
                Node {
                    width: percent(add * 100.0),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedFill::new(UiColorType::Text),
            ),
        ],
    )
}

/// The arrow column: the text over it, the line with its head and its run
/// fill, and the dim text under it.
fn arrow(over: String, under: String, progress: Option<f32>) -> impl Bundle {
    (
        RecipeArrow { progress },
        Node {
            width: px(ARROW_W),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(SIDE_GAP),
            padding: UiRect::top(px(ARROW_DROP)),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                RecipeArrowOver,
                UiText,
                Text::new(over),
                TextLayout::new(Justify::Center, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::Accent),
            )),
            Spawn((
                Node {
                    width: percent(100),
                    height: px(ARROW_HEAD[0]),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Children::spawn((
                    Spawn((
                        Node {
                            flex_grow: 1.0,
                            height: px(ARROW_LINE_H),
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        ThemedFill::alpha(UiColorType::Text, 0.25),
                        children![(
                            RecipeArrowFill,
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(0),
                                top: px(-1),
                                bottom: px(-1),
                                width: percent(0),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            ThemedFill::new(UiColorType::Text),
                            BoxShadow::new(Color::NONE, Val::ZERO, Val::ZERO, Val::ZERO, px(4)),
                        )],
                    )),
                    SpawnIter(ARROW_HEAD.into_iter().map(|h| {
                        (
                            RecipeArrowHead,
                            Node {
                                width: px(1),
                                height: px(h),
                                flex_shrink: 0.0,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            ThemedFill::alpha(UiColorType::Text, 0.4),
                        )
                    })),
                )),
            )),
            Spawn((
                RecipeArrowUnder,
                UiText,
                Text::new(under),
                TextLayout::new(Justify::Center, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextSecondary),
            )),
        )),
    )
}

/// The width of a run fill for `progress`.
fn fill_width(progress: Option<f32>) -> Val {
    percent(progress.map_or(0.0, |p| p.clamp(0.0, 1.0)) * 100.0)
}

/// Move each arrow whose run moved: the fill's width, and the head lit
/// while it runs. Hide an empty under line. Light out-tile and fill glows on
/// a theme change.
pub(super) fn sync_recipe_arrows(
    theme: Res<crate::theme::ActiveUiTheme>,
    q_arrow: Query<(Entity, Ref<RecipeArrow>)>,
    q_children: Query<&Children>,
    mut q_fill: Query<&mut Node, With<RecipeArrowFill>>,
    mut q_head: Query<&mut ThemedFill, With<RecipeArrowHead>>,
    mut q_under: Query<(&Text, &mut Node), (With<RecipeArrowUnder>, Without<RecipeArrowFill>)>,
    mut q_glow: Query<(&mut BoxShadow, Has<OutGlow>), Or<(With<OutGlow>, With<RecipeArrowFill>)>>,
    added_glow: Query<(), Or<(Added<OutGlow>, Added<RecipeArrowFill>)>>,
) {
    if theme.is_changed() || !added_glow.is_empty() {
        for (mut shadow, out) in &mut q_glow {
            let alpha = if out { 0.25 } else { 0.45 };
            if let Some(first) = shadow.0.first_mut() {
                first.color = theme.color_alpha(UiColorType::Text, alpha);
            }
        }
    }
    for (entity, arrow) in &q_arrow {
        if !arrow.is_changed() {
            continue;
        }
        let head = if arrow.progress.is_some() {
            ThemedFill::new(UiColorType::Text)
        } else {
            ThemedFill::alpha(UiColorType::Text, 0.4)
        };
        for node in q_children.iter_descendants(entity) {
            if let Ok(mut fill) = q_fill.get_mut(node) {
                fill.width = fill_width(arrow.progress);
            }
            if let Ok(mut fill) = q_head.get_mut(node) {
                if fill.color != head.color || fill.alpha != head.alpha {
                    *fill = head;
                }
            }
            if let Ok((text, mut under)) = q_under.get_mut(node) {
                let display = if text.0.is_empty() {
                    Display::None
                } else {
                    Display::Flex
                };
                if under.display != display {
                    under.display = display;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A need is short only when the player has fewer than one run takes:
    /// exactly enough is not short.
    #[test]
    fn a_need_is_short_only_below_one_run() {
        let need = |need, have| RecipeNeed {
            name: "Carbon ore".to_string(),
            icon: Handle::default(),
            tone: UiColorType::Text,
            need,
            have,
        };
        assert!(need(1, 0).is_short());
        assert!(!need(2, 2).is_short());
        assert!(!need(2, 60).is_short());
    }
}
