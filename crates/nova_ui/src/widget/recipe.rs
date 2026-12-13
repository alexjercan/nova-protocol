//! The recipe card: one look for everything that turns goods into goods or
//! into a repair. Needs on the left, an arrow with the time (or the cost)
//! in the middle, what it makes or gives on the right. The sides carry the
//! labels `Needs` and the out label (`Makes`, `Gives`), or none at all.
//!
//! A need tile shows `xN`, what one run takes. A tile's name ends where the
//! tile does, so every tile's tooltip names the whole item; a need tile with
//! a held count adds it on a second line, `Have M`; a need the player is
//! short of frames itself in the danger tone, paints its count red and adds
//! `Short, have M`, so the colour is not the only sign. A need whose shortage
//! queued or craftable units may cover ([`RecipeTallyType::CountPending`])
//! is pending instead: an amber count, frame and tint over the plain face.
//! Its tooltip lists `Have`, then `Queued`, `Craft` and `Missing`, each of
//! the last three only above zero; short past them it draws red. A need the
//! caller buys ([`RecipeNeed::bought`]) takes the same amber frame and tint;
//! the caller supplies the source. A need with a
//! [`RecipeNeed::card`] hovers that item card in place of the tooltip. The
//! arrow runs empty while the recipe waits and fills while it runs
//! ([`RecipeArrow`]). A repair's out tile carries a gain bar: what the part
//! has, and what the repair adds.
//!
//! A [`recipe_plan`] is the compact form for a side panel: one row per
//! step, each item a line `N x Name`, no tiles and no well.
//!
//! [`recipe_need_tiles`] lays need tiles out alone, in a row that wraps.
//!
//! The card owns no amount: a caller that makes N puts an
//! [`amount_row`](super::amount_row) under it, with its confirm verb.

use bevy::{
    ecs::{relationship::RelatedSpawner, spawn::SpawnableList},
    prelude::*,
};

use super::{
    metrics::TEXT_LABEL, text, TextRole, ThemedBorder, ThemedFill, ThemedImageTint, ThemedRadius,
    ThemedRoleFill, ThemedSurface, ThemedText, Tooltip, TooltipCard, UiPaintType, UiSurfaceType,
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
/// The narrowest a tile of [`recipe_need_tiles`] stands before its row
/// wraps.
const WRAP_TILE_W: f32 = 160.0;
/// How far down the arrow sits, so it lines up with the first tile under
/// the side labels.
const ARROW_DROP: f32 = 16.0;
/// The thickness of the arrow's line.
const ARROW_LINE_H: f32 = 2.0;
/// The line of the text over the arrow, kept when the text is empty so the
/// arrow stays beside the first tile.
const ARROW_OVER_H: f32 = 14.0;
/// The column heights of the arrow's head, left to right: a right-pointing
/// triangle eight px long and ten high, one px column at a time.
const ARROW_HEAD: [f32; 8] = [10.0, 9.0, 8.0, 6.0, 5.0, 4.0, 3.0, 1.0];
/// The side of a [`recipe_plan`] line's item icon: a table row's.
const PLAN_ICON_PX: f32 = super::TABLE_ICON_PX;
/// The gap between a [`recipe_plan`]'s rows and the dividers between them.
const PLAN_ROW_GAP: f32 = 6.0;
/// The height of a repair tile's gain bar.
const GAIN_H: f32 = 6.0;
/// The alpha of a bought or pending need's amber frame.
const ACCENT_FRAME_ALPHA: f32 = 0.75;
/// The alpha of a bought or pending need's amber tint.
const ACCENT_TINT_ALPHA: f32 = 0.07;

/// What a need tile reads beside its count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeTallyType {
    /// `xN`, with how many the player has where the recipe draws from in
    /// the tooltip. Short below the need.
    Have(u32),
    /// `xN` alone: a count the caller's plan covers.
    Count,
    /// `xN`, short: a count the caller's plan does not cover.
    CountShort,
    /// A compact plan input: show `have/total` below the live requirement.
    /// Use the authored count when stock covers the requirement.
    Availability {
        /// Total input for the live batch count.
        total: u32,
        /// Units drawn from eligible stock.
        have: u32,
        /// Units a feasible purchase covers.
        buy: u32,
        /// Units a feasible sub-craft covers.
        craft: u32,
    },
    /// `xN` of a need whose shortage output not yet made may cover. Short
    /// while `have` is below the need; pending while all three reach it.
    CountPending {
        /// The units held where the recipe draws from.
        have: u32,
        /// The units the craft queue still owes.
        queued: u32,
        /// The units a craft that can be queued where the ship is now would
        /// make; 0 while that craft would be refused, for example for an
        /// input nothing covers.
        craft: u32,
    },
}

/// The second tooltip line of a short count tile.
const SHORT_TOOLTIP: &str = "Short";

/// A tile's picking: it takes the hover and lets the pointer through to the
/// scroll under it.
fn tile_pick() -> Pickable {
    Pickable {
        should_block_lower: false,
        is_hoverable: true,
    }
}

/// One input of a recipe: an item, how many one run takes, and what the
/// tile reads beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeNeed {
    /// The item's name.
    pub name: String,
    /// The game's icon for the item (its category mask).
    pub icon: Handle<Image>,
    /// The icon's tint (the category colour).
    pub tone: UiColorType,
    /// How many one run takes.
    pub need: u32,
    /// The held count, or a count alone.
    pub tally: RecipeTallyType,
    /// The caller buys some of the need: the tile takes the amber frame and
    /// tint.
    pub bought: bool,
    /// The item card the tile hovers; `None` hovers the name and the tally.
    pub card: Option<TooltipCard>,
}

impl RecipeNeed {
    /// `need` of the item `card` shows, hovering that card alone: the tally
    /// colours the count and adds no words.
    pub fn carded(card: TooltipCard, need: u32, tally: RecipeTallyType) -> Self {
        Self {
            name: card.item.name.clone(),
            icon: card.item.icon.clone(),
            tone: card.item.tone,
            need,
            tally,
            bought: false,
            card: Some(card),
        }
    }

    /// A chain input: `count` of the item, with no held count.
    pub fn count(name: &str, icon: Handle<Image>, tone: UiColorType, count: u32) -> Self {
        Self {
            name: name.to_string(),
            icon,
            tone,
            need: count,
            tally: RecipeTallyType::Count,
            bought: false,
            card: None,
        }
    }

    /// The player has fewer than one run takes, or the caller's plan does
    /// not cover the count.
    pub fn is_short(&self) -> bool {
        match self.tally {
            RecipeTallyType::Have(have) => have < self.need,
            RecipeTallyType::Count => false,
            RecipeTallyType::CountShort => true,
            RecipeTallyType::Availability { have, total, .. } => have < total,
            RecipeTallyType::CountPending { have, .. } => have < self.need,
        }
    }

    /// Short, with the held, queued and craftable units together reaching the
    /// need: the tile draws amber instead of red.
    fn is_pending(&self) -> bool {
        match self.tally {
            RecipeTallyType::Availability {
                total,
                have,
                buy,
                craft,
            } => self.is_short() && have.saturating_add(buy).saturating_add(craft) >= total,
            RecipeTallyType::CountPending {
                have,
                queued,
                craft,
            } => self.is_short() && have.saturating_add(queued).saturating_add(craft) >= self.need,
            RecipeTallyType::Have(_) | RecipeTallyType::Count | RecipeTallyType::CountShort => {
                false
            }
        }
    }
}

/// One output of a recipe: an item made, or a part repaired.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeOut {
    /// The item's or the part's name.
    pub name: String,
    /// The game's icon for it (an item category mask, a section icon).
    pub icon: Handle<Image>,
    /// The icon's tint.
    pub tone: UiColorType,
    /// The count line, as runs of text: `(word, false)` dim, `(figure, true)`
    /// in body ink. `x1` is `[("x", false), ("1", true)]`.
    pub line: Vec<(String, bool)>,
    /// A repair's gain bar: the share the part has and the share the repair
    /// adds, both `0..=1`.
    pub gain: Option<(f32, f32)>,
}

impl RecipeOut {
    /// An item the recipe makes `count` of: `xN`.
    pub fn count(name: &str, icon: Handle<Image>, tone: UiColorType, count: u32) -> Self {
        Self {
            name: name.to_string(),
            icon,
            tone,
            line: vec![("x".to_string(), false), (count.to_string(), true)],
            gain: None,
        }
    }
}

/// What a [`recipe_card`] shows.
#[derive(Clone, Debug)]
pub struct RecipeSpec {
    /// The inputs.
    pub needs: Vec<RecipeNeed>,
    /// The time (`10 s`) over the arrow; empty for none.
    pub over: String,
    /// The dim line under the arrow: `of 10 s` while it runs, `20 s each`.
    /// Empty for none; the card keeps the line's height either way.
    pub under: String,
    /// The share of the run done, while it runs.
    pub progress: Option<f32>,
    /// The out side's label, `Makes` or `Gives`, with `Needs` over the
    /// needs; `None` labels neither side and lifts the arrow to the tiles.
    pub out_label: Option<&'static str>,
    /// The outputs.
    pub outs: Vec<RecipeOut>,
}

/// What a compact recipe produces.
#[derive(Clone, Debug, PartialEq)]
pub enum RecipePlanOutputType {
    /// A counted item or section.
    Count(RecipeNeed),
    /// The parts returned by removing a section.
    Refund(Vec<RecipeNeed>),
    /// A section's condition after repair, with a gain bar.
    Repair(RecipeOut),
}

/// A credit line in a compact recipe, after the material inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipePlanCredit {
    /// The theme-tinted credit icon.
    pub icon: Handle<Image>,
    /// The formatted amount, without its unit.
    pub figure: String,
}

/// One row of a [`recipe_plan`]: one operation, in lines.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipePlanStep {
    /// What the step uses, each a line.
    pub needs: Vec<RecipeNeed>,
    /// Credits paid by this operation, if any.
    pub credit: Option<RecipePlanCredit>,
    /// The batch time over the arrow: `92 s`.
    pub over: String,
    /// Explanation of a live operation's time, not an authored recipe fact.
    pub time_tip: Option<String>,
    /// Total batch time below the arrow when showing time left.
    pub under: String,
    /// Live progress, if the batch runs.
    pub progress: Option<f32>,
    /// What the step produces.
    pub out: RecipePlanOutputType,
}

impl RecipePlanStep {
    /// A row with a counted output and no live clock or credit line.
    pub fn counted(needs: Vec<RecipeNeed>, over: String, out: RecipeNeed) -> Self {
        Self {
            needs,
            credit: None,
            over,
            time_tip: None,
            under: String::new(),
            progress: None,
            out: RecipePlanOutputType::Count(out),
        }
    }
}

/// A quantity line in a compact plan; `output` distinguishes the right side.
#[derive(Component)]
pub struct RecipePlanLine {
    /// The line is a step's output rather than an input.
    pub output: bool,
}

/// A recipe card's arrow and its run. Write `progress` to move the fill;
/// write the [`RecipeArrowOver`] and [`RecipeArrowUnder`] texts with it. The
/// arrow of a chain or of a hover never runs and carries none of them.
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
        ThemedSurface(UiSurfaceType::RecipeCard),
        Children::spawn(Spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: px(TILE_GAP),
                min_width: px(0),
                ..default()
            },
            Children::spawn((
                Spawn(side(out_label.map(|_| "Needs"), need_tiles(needs))),
                Spawn((
                    RecipeArrow { progress },
                    arrow(
                        (RecipeArrowOver, RecipeArrowUnder),
                        over,
                        under,
                        if out_label.is_some() { ARROW_DROP } else { 0.0 },
                    ),
                )),
                Spawn(side(out_label, SpawnIter(outs.into_iter().map(out_tile)))),
            )),
        ))),
    )
}

/// Need tiles alone, with no arrow and no outs: a row that wraps, its
/// tiles sharing the width, none narrower than [`WRAP_TILE_W`].
pub fn recipe_need_tiles(needs: Vec<RecipeNeed>) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(TILE_GAP),
            row_gap: px(SIDE_GAP),
            min_width: px(0),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnIter(needs.into_iter().map(|need| {
            (
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    flex_basis: px(WRAP_TILE_W),
                    min_width: px(0),
                    ..default()
                },
                Pickable::IGNORE,
                Children::spawn(need_tiles(vec![need])),
            )
        }))),
    )
}

/// A compact recipe plan for a side panel,
/// with no well. One row per step in the order given, a divider apart: each
/// input on a line of its own, the step's time over its arrow, and the
/// output aligns right and wraps long names. Refund outputs align right as a
/// group with their icons on the same left edge. An input reads `N x Name`
/// on one line and clips its name if needed. The tooltip keeps the whole
/// name. A short need reads red; a sourced shortage has an amber count.
pub fn recipe_plan(steps: Vec<RecipePlanStep>) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(PLAN_ROW_GAP),
            min_width: px(0),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnWith(move |rows: &mut RelatedSpawner<ChildOf>| {
            for (at, step) in steps.into_iter().enumerate() {
                if at > 0 {
                    rows.spawn(super::divider());
                }
                let RecipePlanStep {
                    needs,
                    credit,
                    over,
                    time_tip,
                    under,
                    progress,
                    out,
                } = step;
                rows.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(TILE_GAP),
                        min_width: px(0),
                        ..default()
                    },
                    Pickable::IGNORE,
                    Children::spawn((
                        Spawn(side(
                            None,
                            SpawnWith(move |lines: &mut RelatedSpawner<ChildOf>| {
                                for need in needs {
                                    spawn_plan_line(lines, need, false, false);
                                }
                                if let Some(credit) = credit {
                                    lines.spawn((
                                        Node {
                                            align_items: AlignItems::Center,
                                            column_gap: px(TILE_GAP),
                                            ..default()
                                        },
                                        Pickable::IGNORE,
                                        children![
                                            plan_icon(credit.icon, UiColorType::Accent, false),
                                            super::value_unit(credit.figure, "cr"),
                                        ],
                                    ));
                                }
                            }),
                        )),
                        SpawnWith(move |row: &mut RelatedSpawner<ChildOf>| {
                            let mut arrow = if progress.is_some() {
                                row.spawn((
                                    RecipeArrow { progress },
                                    arrow((RecipeArrowOver, RecipeArrowUnder), over, under, 0.0),
                                ))
                            } else {
                                row.spawn(arrow(((), ()), over, under, 0.0))
                            };
                            if let Some(tip) = time_tip {
                                arrow.insert((Tooltip(tip), tile_pick()));
                            }
                        }),
                        Spawn(side(
                            None,
                            SpawnWith(move |line: &mut RelatedSpawner<ChildOf>| match out {
                                RecipePlanOutputType::Count(out) => {
                                    spawn_plan_line(line, out, true, true)
                                }
                                RecipePlanOutputType::Refund(parts) => {
                                    line.spawn((
                                        Node {
                                            flex_direction: FlexDirection::Column,
                                            align_self: AlignSelf::FlexEnd,
                                            row_gap: px(SIDE_GAP),
                                            max_width: percent(100),
                                            ..default()
                                        },
                                        Pickable::IGNORE,
                                        Children::spawn(SpawnWith(
                                            move |rows: &mut RelatedSpawner<ChildOf>| {
                                                for part in parts {
                                                    spawn_plan_line(rows, part, true, false);
                                                }
                                            },
                                        )),
                                    ));
                                }
                                RecipePlanOutputType::Repair(out) => spawn_plan_repair(line, out),
                            }),
                        )),
                    )),
                ));
            }
        })),
    )
}

/// A standalone input line, for a cost with no recipe output.
pub fn recipe_plan_need(need: RecipeNeed) -> impl Bundle {
    (
        Node {
            min_width: px(0),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnWith(move |lines: &mut RelatedSpawner<ChildOf>| {
            spawn_plan_line(lines, need, false, false);
        })),
    )
}

/// Spawn one [`recipe_plan`] line: the item's icon, then
/// `N x Name`, its count in the need's tone. It hovers the need's card
/// or the whole name. The visible ratio is not repeated on hover.
fn spawn_plan_line(
    lines: &mut RelatedSpawner<ChildOf>,
    mut need: RecipeNeed,
    output: bool,
    align_right: bool,
) {
    let pending = need.is_pending();
    let short = need.is_short() && !pending;
    let count_tone = if pending {
        UiColorType::Accent
    } else if short {
        UiColorType::Danger
    } else if need.bought {
        UiColorType::Accent
    } else {
        UiColorType::TextBody
    };
    let (count_text, live_tally) = match need.tally {
        RecipeTallyType::Availability { have, total, .. } if have < total => {
            (format!("{have}/{total}"), true)
        }
        RecipeTallyType::Have(have) | RecipeTallyType::CountPending { have, .. }
            if have < need.need =>
        {
            (format!("{have}/{}", need.need), true)
        }
        _ => (need.need.to_string(), false),
    };
    let (separator_tone, name_tone) = if short || (live_tally && pending) {
        (count_tone, count_tone)
    } else {
        (UiColorType::TextSecondary, UiColorType::TextBody)
    };
    let tip = need.name.clone();
    let card = need.card.take();
    let RecipeNeed {
        name, icon, tone, ..
    } = need;
    let mut line = lines.spawn((
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(TILE_GAP),
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        RecipePlanLine { output },
        tile_pick(),
        Children::spawn((
            Spawn(plan_icon(icon, tone, align_right)),
            Spawn((
                UiText,
                Text::new(""),
                TextLayout::new(
                    if align_right {
                        Justify::Right
                    } else {
                        Justify::Left
                    },
                    if output {
                        LineBreak::WordBoundary
                    } else {
                        LineBreak::NoWrap
                    },
                ),
                TextFont {
                    font_size: FontSize::Px(TextRole::Body.size()),
                    ..default()
                },
                TextColor(Color::NONE),
                Pickable::IGNORE,
                Children::spawn((
                    Spawn(plan_span(count_text, count_tone)),
                    Spawn(plan_span(" x ".to_string(), separator_tone)),
                    Spawn(plan_span(name, name_tone)),
                )),
            )),
        )),
    ));
    match card {
        Some(card) => line.insert(card),
        None => line.insert(Tooltip(tip)),
    };
}

/// One run of a [`spawn_plan_line`]'s text, at body size.
fn plan_span(run: String, tone: UiColorType) -> impl Bundle {
    (
        UiText,
        TextSpan::new(run),
        TextFont {
            font_size: FontSize::Px(TextRole::Body.size()),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(tone),
    )
}

fn plan_icon(icon: Handle<Image>, tone: UiColorType, align_right: bool) -> impl Bundle {
    (
        ImageNode::new(icon),
        Node {
            width: px(PLAN_ICON_PX),
            height: px(PLAN_ICON_PX),
            flex_shrink: 0.0,
            margin: UiRect::left(if align_right { Val::Auto } else { px(0) }),
            ..default()
        },
        ThemedImageTint::new(tone),
        Pickable::IGNORE,
    )
}

fn spawn_plan_repair(line: &mut RelatedSpawner<ChildOf>, out: RecipeOut) {
    let RecipeOut {
        name,
        icon,
        tone,
        line: words,
        gain,
    } = out;
    let mut group = line.spawn((
        RecipePlanLine { output: true },
        Node {
            flex_direction: FlexDirection::Column,
            min_width: px(0),
            row_gap: px(2),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(Spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(TILE_GAP),
                overflow: Overflow::clip(),
                ..default()
            },
            Pickable::IGNORE,
            Children::spawn((
                Spawn(plan_icon(icon, tone, true)),
                Spawn((
                    text(
                        format!(
                            "{name} {}",
                            words
                                .iter()
                                .map(|(word, _)| word.as_str())
                                .collect::<String>()
                        ),
                        TextRole::Body,
                    ),
                    TextLayout::new(Justify::Left, LineBreak::NoWrap),
                    Pickable::IGNORE,
                )),
            )),
        ))),
    ));
    if let Some(gain) = gain {
        group.with_child(gain_bar(gain));
    }
}

/// A card side: its dim label, if any, then its tiles, [`SIDE_GAP`] apart.
fn side(
    label: Option<&str>,
    tiles: impl SpawnableList<ChildOf> + Send + Sync + 'static,
) -> impl Bundle {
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
            SpawnIter(label.map(str::to_string).into_iter().map(|label| {
                (
                    text(label, TextRole::Label),
                    TextLayout::new(Justify::Left, LineBreak::NoWrap),
                )
            })),
            tiles,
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

/// A tile's name, broken by `name_break`, and count line, one over the other.
fn tile_words(
    name: String,
    name_break: LineBreak,
    line: Vec<(String, UiColorType)>,
) -> impl Bundle {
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
                TextLayout::new(Justify::Left, name_break),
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

/// A need tile each: its [`need_face`], hovering its card, else a tooltip
/// that names the item, with the held count or the shortage under it.
fn need_tiles(
    needs: Vec<RecipeNeed>,
) -> SpawnWith<impl FnOnce(&mut RelatedSpawner<ChildOf>) + Send + Sync + 'static> {
    SpawnWith(move |tiles: &mut RelatedSpawner<ChildOf>| {
        for mut need in needs {
            let card = need.card.take();
            let tip = match need_tally(&need) {
                Some(tally) => format!("{}\n{tally}", need.name),
                None => need.name.clone(),
            };
            let mut tile = tiles.spawn((
                RecipeNeedTile,
                tile_pick(),
                need_face(need, LineBreak::NoWrap),
            ));
            match card {
                Some(card) => tile.insert(card),
                None => tile.insert(Tooltip(tip)),
            };
        }
    })
}

/// The second tooltip line of a need tile: what the player has of it.
fn need_tally(need: &RecipeNeed) -> Option<String> {
    match need.tally {
        RecipeTallyType::Have(have) if have < need.need => Some(format!("Short, have {have}")),
        RecipeTallyType::Have(have) => Some(format!("Have {have}")),
        RecipeTallyType::Count => None,
        RecipeTallyType::CountShort => Some(SHORT_TOOLTIP.to_string()),
        RecipeTallyType::Availability {
            total,
            have,
            buy,
            craft,
        } => {
            let mut lines = vec![format!("Have {have} / {total}")];
            lines.extend(
                [("Buy", buy), ("Craft", craft)]
                    .into_iter()
                    .filter(|&(_, count)| count > 0)
                    .map(|(word, count)| format!("{word} {count}")),
            );
            Some(lines.join("\n"))
        }
        RecipeTallyType::CountPending {
            have,
            queued,
            craft,
        } => {
            let missing = need
                .need
                .saturating_sub(have)
                .saturating_sub(queued)
                .saturating_sub(craft);
            let mut lines = vec![format!("Have {have}")];
            lines.extend(
                [("Queued", queued), ("Craft", craft), ("Missing", missing)]
                    .into_iter()
                    .filter(|&(_, count)| count > 0)
                    .map(|(word, count)| format!("{word} {count}")),
            );
            Some(lines.join("\n"))
        }
    }
}

/// A need tile's face: `xN`, framed red with a red count when short, amber
/// while pending or while the caller buys some.
fn need_face(need: RecipeNeed, name_break: LineBreak) -> impl Bundle {
    let pending = need.is_pending();
    let short = need.is_short() && !pending;
    let count_tone = if pending {
        UiColorType::Accent
    } else if short {
        UiColorType::Danger
    } else {
        UiColorType::TextBody
    };
    let surface = ThemedSurface(if short {
        UiSurfaceType::RecipeNeedShort
    } else {
        UiSurfaceType::RecipeNeed
    });
    let line = vec![
        ("x".to_string(), UiColorType::TextSecondary),
        (need.need.to_string(), count_tone),
    ];
    let accent = pending || need.bought;
    (
        tile_node(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        surface,
        Children::spawn((
            // First, so the icon and the words draw over their tint.
            SpawnIter(accent.then(accent_overlay).into_iter()),
            Spawn(tile_icon(need.icon, need.tone)),
            Spawn(tile_words(need.name, name_break, line)),
        )),
    )
}

/// A node that covers a tile's face and frame.
fn overlay_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(-BORDER_W),
        right: px(-BORDER_W),
        top: px(-BORDER_W),
        bottom: px(-BORDER_W),
        border: UiRect::all(px(BORDER_W)),
        ..default()
    }
}

/// An amber frame and tint laid over the tile's own face and frame, so no
/// theme surface of its own is needed.
fn accent_overlay() -> impl Bundle {
    (
        overlay_node(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        ThemedBorder::alpha(UiColorType::Accent, ACCENT_FRAME_ALPHA),
        ThemedFill::alpha(UiColorType::Accent, ACCENT_TINT_ALPHA),
        ThemedRadius::control(),
        Pickable::IGNORE,
    )
}

/// An out tile: its [`out_face`], and its whole name in its tooltip.
fn out_tile(out: RecipeOut) -> impl Bundle {
    (
        RecipeOutTile,
        Tooltip(out.name.clone()),
        tile_pick(),
        out_face(out, LineBreak::NoWrap),
    )
}

/// An out tile's face: lit frame with a glow, its count line, a gain bar for
/// a repair.
fn out_face(out: RecipeOut, name_break: LineBreak) -> impl Bundle {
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
        tile_node(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        ThemedSurface(UiSurfaceType::RecipeOut),
        Children::spawn((
            Spawn(tile_icon(out.icon, out.tone)),
            Spawn(tile_words(out.name, name_break, line)),
            SpawnIter(gain.into_iter().map(gain_bar)),
        )),
    )
}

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
        ThemedRoleFill(UiPaintType::GainTrack),
        Pickable::IGNORE,
        children![
            (
                Node {
                    width: percent(base * 100.0),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedRoleFill(UiPaintType::GainBase),
            ),
            (
                Node {
                    width: percent(add * 100.0),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedRoleFill(UiPaintType::GainAdd),
            ),
        ],
    )
}

/// The arrow column: the text over it, the line with its head and its run
/// fill, and the dim text under it, `drop` px down from the column's top.
/// The marks go on the two texts.
fn arrow(
    (over_mark, under_mark): (impl Bundle, impl Bundle),
    over: String,
    under: String,
    drop: f32,
) -> impl Bundle {
    (
        Node {
            width: px(ARROW_W),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: px(SIDE_GAP),
            padding: UiRect::top(px(drop)),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                over_mark,
                UiText,
                Text::new(over),
                Node {
                    min_height: px(ARROW_OVER_H),
                    ..default()
                },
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
                        ThemedRoleFill(UiPaintType::RecipeArrow),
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
                            ThemedRoleFill(UiPaintType::RecipeArrowRun),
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
                            ThemedRoleFill(UiPaintType::RecipeArrowHead),
                        )
                    })),
                )),
            )),
            Spawn(under_line(under_mark, under)),
        )),
    )
}

/// The dim line under the arrow. An empty text measures no height, so a
/// blank line of no width beside it holds the row: the card keeps one height
/// whether the line reads `20 s each`, `of 10 s` or nothing, and a control
/// under the card never moves.
fn under_line(mark: impl Bundle, under: String) -> impl Bundle {
    let line = |words: String| {
        (
            UiText,
            Text::new(words),
            TextLayout::new(Justify::Center, LineBreak::NoWrap),
            TextFont {
                font_size: FontSize::Px(TEXT_LABEL),
                ..default()
            },
            TextColor(Color::NONE),
            Pickable::IGNORE,
        )
    };
    (
        Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                line(" ".to_string()),
                Node {
                    width: px(0),
                    ..default()
                },
            )),
            Spawn((
                mark,
                line(under),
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
/// while it runs. Put the theme's glow on run fills on a theme change.
#[expect(clippy::type_complexity, reason = "one query per part of the arrow")]
pub(super) fn sync_recipe_arrows(
    theme: Res<crate::theme::ActiveUiTheme>,
    mut commands: Commands,
    q_arrow: Query<(Entity, Ref<RecipeArrow>)>,
    q_children: Query<&Children>,
    mut q_fill: Query<&mut Node, With<RecipeArrowFill>>,
    mut q_head: Query<&mut ThemedRoleFill, With<RecipeArrowHead>>,
    q_glow: Query<Entity, With<RecipeArrowFill>>,
    added_glow: Query<(), Added<RecipeArrowFill>>,
) {
    if theme.is_changed() || !added_glow.is_empty() {
        let glow = theme.recipe().arrow_run_shadow.as_ref();
        for fill in &q_glow {
            super::chrome::set_decor(&mut commands, fill, None, glow);
        }
    }
    for (entity, arrow) in &q_arrow {
        if !arrow.is_changed() {
            continue;
        }
        let head = ThemedRoleFill(if arrow.progress.is_some() {
            UiPaintType::RecipeArrowRun
        } else {
            UiPaintType::RecipeArrowHead
        });
        for node in q_children.iter_descendants(entity) {
            if let Ok(mut fill) = q_fill.get_mut(node) {
                fill.width = fill_width(arrow.progress);
            }
            if let Ok(mut fill) = q_head.get_mut(node) {
                fill.set_if_neq(head);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pane writes its running card's time to every [`RecipeArrow`] it
    /// shows; a hover over that card keeps its own recipe's time.
    #[test]
    fn a_hover_recipe_has_no_arrow_a_running_card_writes() {
        let mut world = World::new();
        world.spawn(recipe_plan(vec![RecipePlanStep::counted(
            Vec::new(),
            "12 s".to_string(),
            RecipeNeed::count("Research pack", Handle::default(), UiColorType::Text, 1),
        )]));
        assert!(world
            .query::<&Text>()
            .iter(&world)
            .any(|text| text.0 == "12 s"));
        let mut live = world.query_filtered::<(), Or<(
            With<RecipeArrow>,
            With<RecipeArrowOver>,
            With<RecipeArrowUnder>,
        )>>();
        assert_eq!(live.iter(&world).count(), 0);
    }

    /// A need is short only when the player has fewer than one run takes:
    /// exactly enough is not short.
    #[test]
    fn a_need_is_short_only_below_one_run() {
        let need = |need, have| RecipeNeed {
            name: "Carbon ore".to_string(),
            icon: Handle::default(),
            tone: UiColorType::Text,
            need,
            tally: RecipeTallyType::Have(have),
            bought: false,
            card: None,
        };
        assert!(need(1, 0).is_short());
        assert!(!need(2, 2).is_short());
        assert!(!need(2, 60).is_short());
        let chain = RecipeNeed::count("Carbon ore", Handle::default(), UiColorType::Text, 4);
        assert!(!chain.is_short());
        // Queued and craftable units never count as held; they only turn a
        // shortage from red to pending when together they reach the need.
        let pending = |have, queued, craft| RecipeNeed {
            tally: RecipeTallyType::CountPending {
                have,
                queued,
                craft,
            },
            ..need(4, have)
        };
        assert!(!pending(4, 0, 0).is_short() && !pending(4, 0, 0).is_pending());
        assert!(pending(1, 2, 1).is_short() && pending(1, 2, 1).is_pending());
        assert!(pending(0, 0, 8).is_short() && pending(0, 0, 8).is_pending());
        assert!(pending(1, 1, 1).is_short() && !pending(1, 1, 1).is_pending());
        assert!(!need(4, 1).is_pending());
    }
}
