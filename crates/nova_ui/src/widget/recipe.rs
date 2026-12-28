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
//! step, each item a line `N × Name` cut with an ellipsis, the time on an
//! inline arrow, no tiles and no well.
//!
//! [`recipe_need_tiles`] lays need tiles out alone, in a row that wraps.
//!
//! The card owns no amount: a caller that makes N puts an
//! [`amount_row`](super::amount_row) under it, with its confirm verb.

use std::f32::consts::{PI, TAU};

use bevy::{
    ecs::{relationship::RelatedSpawner, spawn::SpawnableList},
    prelude::*,
};

use super::{
    metrics::TEXT_LABEL, text, TextRole, ThemedBorder, ThemedFill, ThemedImageTint, ThemedRadius,
    ThemedRoleFill, ThemedSurface, ThemedText, Tooltip, TooltipCard, TooltipSheet, UiPaintType,
    UiSurfaceType, UiText,
};
use crate::{
    screen::EllipsisText,
    theme::{UiColorType, BORDER_W},
};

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
/// The length and the height of the arrow's head, a right-pointing triangle.
const ARROW_HEAD: Vec2 = Vec2::new(8.0, 10.0);
/// The side of a [`recipe_plan`] line's item icon: a table row's.
const PLAN_ICON_PX: f32 = super::TABLE_ICON_PX;
/// The gap between a [`recipe_plan`]'s rows and the dividers between them.
const PLAN_ROW_GAP: f32 = 6.0;
/// The gap between a [`recipe_plan`] row's columns.
const PLAN_COL_GAP: f32 = 8.0;
/// The gap between the lines of a [`recipe_plan`] column.
const PLAN_LINE_GAP: f32 = 6.0;
/// The gap between a plan line's icon and its words.
const PLAN_ICON_GAP: f32 = 5.0;
/// The height of a [`recipe_plan`] arrow.
const PLAN_ARROW_H: f32 = 24.0;
/// The narrowest a [`recipe_plan`] arrow stands, so its time stays whole.
const PLAN_ARROW_MIN_W: f32 = 65.0;

/// The column widths of a [`recipe_plan`] row, as the pane designs set them,
/// and whether its lines hover.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecipePlanColumns {
    /// The width shares of the inputs, the arrow and the outputs.
    pub shares: [f32; 3],
    /// The narrowest the arrow stands, so its time stays whole.
    pub arrow_min: f32,
    /// Each line, credit and timed arrow hovers its card or sheet. A plan
    /// inside a hover has none: a hover panel takes no pointer, so a hover
    /// in it could never show.
    pub hovers: bool,
}

impl RecipePlanColumns {
    /// A recipe in a side panel: the inputs take the most width.
    pub const PANEL: Self = Self {
        shares: [1.3, 1.0, 1.0],
        arrow_min: PLAN_ARROW_MIN_W,
        hovers: true,
    };
    /// A recipe in a hover card: the output takes the most width, so a made
    /// item keeps its name.
    pub const TOOLTIP: Self = Self {
        shares: [1.1, 0.8, 1.4],
        arrow_min: PLAN_ARROW_MIN_W,
        hovers: false,
    };
}
/// The gap between a [`recipe_plan`] arrow's lines and its time.
const PLAN_ARROW_GAP: f32 = 4.0;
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

    /// What a [`recipe_plan`] line prints before the item's name.
    pub fn plan_count(&self) -> RecipePlanCount {
        let pending = self.is_pending();
        let short = self.is_short() && !pending;
        let tone = if pending {
            UiColorType::Accent
        } else if short {
            UiColorType::Danger
        } else if self.bought {
            UiColorType::Accent
        } else {
            UiColorType::TextBody
        };
        let (text, live_tally) = match self.tally {
            RecipeTallyType::Availability { have, total, .. } if have < total => {
                (format!("{have}/{total}"), true)
            }
            RecipeTallyType::Have(have) | RecipeTallyType::CountPending { have, .. }
                if have < self.need =>
            {
                (format!("{have}/{}", self.need), true)
            }
            _ => (self.need.to_string(), false),
        };
        RecipePlanCount {
            text,
            tone,
            tones_name: short || (live_tally && pending),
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

/// What a [`recipe_plan`] line prints before the item's name
/// ([`RecipeNeed::plan_count`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecipePlanCount {
    /// The count: the need, or `have/need` while a live tally is short of it.
    pub text: String,
    /// The count's tone: [`UiColorType::Danger`] while short,
    /// [`UiColorType::Accent`] for a shortage the sources cover or a bought
    /// need, else [`UiColorType::TextBody`].
    pub tone: UiColorType,
    /// The ` × ` and the name take the count's tone.
    pub tones_name: bool,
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
    /// The part's card, which a plan's repair line hovers; `None` hovers the
    /// name.
    pub card: Option<TooltipCard>,
}

impl RecipeOut {
    /// What a [`recipe_plan`] repair line prints: the name, then its count
    /// line's words.
    pub fn plan_label(&self) -> String {
        let words: String = self.line.iter().map(|(word, _)| word.as_str()).collect();
        if words.is_empty() {
            self.name.clone()
        } else {
            format!("{} {words}", self.name)
        }
    }

    /// An item the recipe makes `count` of: `xN`.
    pub fn count(name: &str, icon: Handle<Image>, tone: UiColorType, count: u32) -> Self {
        Self {
            name: name.to_string(),
            icon,
            tone,
            line: vec![("x".to_string(), false), (count.to_string(), true)],
            gain: None,
            card: None,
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
    /// The section a repair restores: its name alone, with its count line
    /// and gain bar only where given.
    Repair(RecipeOut),
}

/// A credit line in a compact recipe, after the material inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipePlanCredit {
    /// The theme-tinted credit icon.
    pub icon: Handle<Image>,
    /// The formatted amount, without its unit.
    pub figure: String,
    /// What the credits pay and how the amount comes about, on hover.
    pub tip: TooltipSheet,
}

impl RecipePlanCredit {
    /// The line as it prints: `120 cr`.
    pub fn text(&self) -> String {
        format!("{} cr", self.figure)
    }
}

/// One row of a [`recipe_plan`]: one operation, in lines.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipePlanStep {
    /// What the step uses, each a line.
    pub needs: Vec<RecipeNeed>,
    /// Credits paid by this operation, if any.
    pub credit: Option<RecipePlanCredit>,
    /// The batch time on the arrow: `92 s`; empty for an arrow with no
    /// time, such as a purchase.
    pub over: String,
    /// The calculation of a live operation's time, not an authored recipe
    /// fact.
    pub time_tip: Option<TooltipSheet>,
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

/// A recipe arrow's run fill on line `at` of the arrow's `of` lines.
#[derive(Component)]
pub(super) struct RecipeArrowFill {
    at: u8,
    of: u8,
}

/// A recipe arrow's head, painted in this colour.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(super) struct RecipeArrowHead(UiPaintType);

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

/// A compact recipe plan for a side panel, with no well. One row per step
/// in the order given, a divider apart: the inputs, an inline arrow with the
/// step's time on it, and the outputs, in `columns`. Every item reads
/// `N × Name` on one line: the count stays whole and the name ends in an
/// ellipsis when the column is too narrow. The outputs stand as one group
/// at the row's right edge, their lines aligned on the left. Where
/// `columns` hovers, a line hovers its card, else the whole name, and a
/// credit line its sheet. A short need reads red; a sourced shortage has an
/// amber count; a credit line reads white.
pub fn recipe_plan(steps: Vec<RecipePlanStep>, columns: RecipePlanColumns) -> impl Bundle {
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
                rows.spawn(plan_row(step, columns));
            }
        })),
    )
}

/// One [`recipe_plan`] row: inputs, arrow, outputs.
fn plan_row(step: RecipePlanStep, columns: RecipePlanColumns) -> impl Bundle {
    let RecipePlanStep {
        needs,
        credit,
        over,
        time_tip,
        progress,
        out,
    } = step;
    let [need_share, arrow_share, out_share] = columns.shares;
    let arrow_min = columns.arrow_min;
    let hovers = columns.hovers;
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(PLAN_COL_GAP),
            min_width: px(0),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn(plan_column(
                need_share,
                SpawnWith(move |lines: &mut RelatedSpawner<ChildOf>| {
                    for need in needs {
                        spawn_plan_line(lines, need, false, hovers);
                    }
                    if let Some(credit) = credit {
                        let mut line = lines.spawn(plan_credit(&credit));
                        if hovers {
                            line.insert((credit.tip, tile_pick()));
                        }
                    }
                }),
            )),
            SpawnWith(move |row: &mut RelatedSpawner<ChildOf>| {
                let mut arrow = row.spawn(inline_arrow(
                    over,
                    progress.is_some(),
                    (arrow_share, arrow_min),
                ));
                if progress.is_some() {
                    arrow.insert(RecipeArrow { progress });
                }
                if let Some(tip) = time_tip.filter(|_| hovers) {
                    arrow.insert((tip, tile_pick()));
                }
            }),
            Spawn(plan_out_column(
                out_share,
                SpawnWith(move |lines: &mut RelatedSpawner<ChildOf>| match out {
                    RecipePlanOutputType::Count(out) => spawn_plan_line(lines, out, true, hovers),
                    RecipePlanOutputType::Refund(parts) => {
                        for part in parts {
                            spawn_plan_line(lines, part, true, hovers);
                        }
                    }
                    RecipePlanOutputType::Repair(out) => spawn_plan_repair(lines, out, hovers),
                }),
            )),
        )),
    )
}

/// A [`recipe_plan`] column: its lines one under the other, `share` of the
/// row's width, cut rather than grown by a long name.
fn plan_column(
    share: f32,
    lines: impl SpawnableList<ChildOf> + Send + Sync + 'static,
) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(PLAN_LINE_GAP),
            flex_grow: share,
            flex_basis: px(0),
            min_width: px(0),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(lines),
    )
}

/// The outputs' column: `share` of the row's width, its lines one group at
/// the right edge, aligned on the left, the group no wider than the column.
fn plan_out_column(
    share: f32,
    lines: impl SpawnableList<ChildOf> + Send + Sync + 'static,
) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            flex_grow: share,
            flex_basis: px(0),
            min_width: px(0),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(Spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(PLAN_LINE_GAP),
                min_width: px(0),
                max_width: percent(100),
                ..default()
            },
            Pickable::IGNORE,
            Children::spawn(lines),
        ))),
    )
}

/// A credit line: the credit icon and `N cr`, in the credit ink.
fn plan_credit(credit: &RecipePlanCredit) -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(PLAN_ICON_GAP),
            min_width: px(0),
            ..default()
        },
        Pickable::IGNORE,
        children![
            plan_icon(credit.icon.clone(), UiColorType::Text),
            (
                super::text_toned(credit.text(), TextRole::Label, UiColorType::Text),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                Pickable::IGNORE,
            ),
        ],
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
            spawn_plan_line(lines, need, false, true);
        })),
    )
}

/// Spawn one [`recipe_plan`] line: the item's icon, the count and ` × ` in
/// the need's tone, then the name, cut with an ellipsis. Where `hovers`, it
/// hovers the need's card or the whole name. The visible ratio is not
/// repeated on hover.
fn spawn_plan_line(
    lines: &mut RelatedSpawner<ChildOf>,
    mut need: RecipeNeed,
    output: bool,
    hovers: bool,
) {
    let RecipePlanCount {
        text: count_text,
        tone: count_tone,
        tones_name,
    } = need.plan_count();
    let (separator_tone, name_tone) = if tones_name {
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
            column_gap: px(PLAN_ICON_GAP),
            min_width: px(0),
            ..default()
        },
        RecipePlanLine { output },
        Pickable::IGNORE,
        Children::spawn((
            Spawn(plan_icon(icon, tone)),
            // The count's ` × ` spaces it from the name, so no gap here.
            Spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    min_width: px(0),
                    ..default()
                },
                Pickable::IGNORE,
                Children::spawn((
                    Spawn((
                        UiText,
                        Text::new(""),
                        TextLayout::new(Justify::Left, LineBreak::NoWrap),
                        TextFont {
                            font_size: FontSize::Px(TEXT_LABEL),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        Node {
                            flex_shrink: 0.0,
                            ..default()
                        },
                        Pickable::IGNORE,
                        Children::spawn((
                            Spawn(plan_span(count_text, count_tone)),
                            Spawn(plan_span(" × ".to_string(), separator_tone)),
                        )),
                    )),
                    Spawn(plan_name(name, name_tone)),
                )),
            )),
        )),
    ));
    if hovers {
        line.insert(tile_pick());
        match card {
            Some(card) => line.insert(card),
            None => line.insert(Tooltip(tip)),
        };
    }
}

/// A plan line's name: one line in a cell that cuts it with an ellipsis.
fn plan_name(name: String, tone: UiColorType) -> impl Bundle {
    (
        Node {
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        Pickable::IGNORE,
        children![(
            super::text_toned(name.clone(), TextRole::Label, tone),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            EllipsisText(name),
            Pickable::IGNORE,
        )],
    )
}

/// One run of a [`spawn_plan_line`]'s text, at label size as the designs set it.
fn plan_span(run: String, tone: UiColorType) -> impl Bundle {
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

fn plan_icon(icon: Handle<Image>, tone: UiColorType) -> impl Bundle {
    (
        ImageNode::new(icon),
        Node {
            width: px(PLAN_ICON_PX),
            height: px(PLAN_ICON_PX),
            flex_shrink: 0.0,
            ..default()
        },
        ThemedImageTint::new(tone),
        Pickable::IGNORE,
    )
}

/// A repair's output line: the part's icon, its name and any condition
/// words on one cut line, and any gain bar under them. Where `hovers`, it
/// hovers the part's card, else its whole name.
fn spawn_plan_repair(lines: &mut RelatedSpawner<ChildOf>, out: RecipeOut, hovers: bool) {
    let label = out.plan_label();
    let RecipeOut {
        icon,
        tone,
        gain,
        card,
        ..
    } = out;
    let mut group = lines.spawn((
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
                column_gap: px(PLAN_ICON_GAP),
                min_width: px(0),
                ..default()
            },
            Pickable::IGNORE,
            Children::spawn((
                Spawn(plan_icon(icon, tone)),
                Spawn(plan_name(label.clone(), UiColorType::TextBody)),
            )),
        ))),
    ));
    if hovers {
        group.insert(tile_pick());
        match card {
            Some(card) => group.insert(card),
            None => group.insert(Tooltip(label)),
        };
    }
    if let Some(gain) = gain {
        group.with_child(gain_bar(gain));
    }
}

/// A plan row's arrow, one line high: a line, the time, and a line ending
/// in the head; a line and its head alone with no time. `share` of the row's
/// width, never under its minimum. A `live` arrow marks its time
/// [`RecipeArrowOver`] for the caller to write; its fill runs across both
/// lines in turn.
fn inline_arrow(over: String, live: bool, (share, min): (f32, f32)) -> impl Bundle {
    let timed = !over.is_empty();
    let lines = if timed { 2 } else { 1 };
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(PLAN_ARROW_GAP),
            height: px(PLAN_ARROW_H),
            flex_grow: share,
            flex_basis: px(0),
            min_width: px(min),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnWith(move |parts: &mut RelatedSpawner<ChildOf>| {
            if timed {
                parts.spawn(arrow_line(0, lines));
                let mut time = parts.spawn((
                    UiText,
                    Text::new(over),
                    TextLayout::new(Justify::Center, LineBreak::NoWrap),
                    TextFont {
                        font_size: FontSize::Px(TEXT_LABEL),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::Accent),
                    Node {
                        flex_shrink: 0.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                if live {
                    time.insert(RecipeArrowOver);
                }
            }
            parts.spawn((
                Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    height: px(ARROW_HEAD.y),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Pickable::IGNORE,
                Children::spawn((Spawn(arrow_line(lines - 1, lines)), Spawn(arrow_head()))),
            ));
        })),
    )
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
                    height: px(ARROW_HEAD.y),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Children::spawn((Spawn(arrow_line(0, 1)), Spawn(arrow_head()))),
            )),
            Spawn(under_line(under_mark, under)),
        )),
    )
}

/// One line of an arrow, `at` of `of` lines the run fill crosses in turn.
fn arrow_line(at: u8, of: u8) -> impl Bundle {
    (
        Node {
            flex_grow: 1.0,
            height: px(ARROW_LINE_H),
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedRoleFill(UiPaintType::RecipeArrow),
        Pickable::IGNORE,
        children![(
            RecipeArrowFill { at, of },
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
            Pickable::IGNORE,
        )],
    )
}

/// An arrow's head: one node that [`head_gradient`] cuts to a triangle. A
/// head of many narrow nodes gaps and overlaps at a fractional UI scale,
/// where layout rounds each node's place and width apart.
fn arrow_head() -> impl Bundle {
    (
        RecipeArrowHead(UiPaintType::RecipeArrowHead),
        Node {
            width: px(ARROW_HEAD.x),
            height: px(ARROW_HEAD.y),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundGradient::default(),
        Pickable::IGNORE,
    )
}

/// The head's triangle in `color`: a wedge that opens to the left from the
/// middle of the right edge, as wide there as the head is high.
fn head_gradient(color: Color) -> BackgroundGradient {
    let half = (ARROW_HEAD.y / 2.0).atan2(ARROW_HEAD.x);
    let clear = color.with_alpha(0.0);
    ConicGradient::new(
        UiPosition::RIGHT,
        vec![
            AngularColorStop::new(color, 0.0),
            AngularColorStop::new(color, 2.0 * half),
            AngularColorStop::new(clear, 2.0 * half),
            AngularColorStop::new(clear, TAU),
        ],
    )
    .with_start(1.5 * PI - half)
    .into()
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

/// The width of a run fill for `progress`: line `at` of `of` fills while
/// the run crosses its share, after the lines before it.
fn fill_width(progress: Option<f32>, fill: &RecipeArrowFill) -> Val {
    let p = progress.map_or(0.0, |p| p.clamp(0.0, 1.0));
    percent((p * f32::from(fill.of) - f32::from(fill.at)).clamp(0.0, 1.0) * 100.0)
}

/// Move each arrow whose run moved: the fill's width, and the head lit
/// while it runs. Put the theme's glow on run fills and its colour on heads
/// on a theme change.
pub(super) fn sync_recipe_arrows(
    theme: Res<crate::theme::ActiveUiTheme>,
    mut commands: Commands,
    q_arrow: Query<(Entity, Ref<RecipeArrow>)>,
    q_children: Query<&Children>,
    mut q_fill: Query<(&mut Node, &RecipeArrowFill)>,
    mut q_head: Query<(&mut RecipeArrowHead, &mut BackgroundGradient)>,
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
        let head = RecipeArrowHead(if arrow.progress.is_some() {
            UiPaintType::RecipeArrowRun
        } else {
            UiPaintType::RecipeArrowHead
        });
        for node in q_children.iter_descendants(entity) {
            if let Ok((mut fill, line)) = q_fill.get_mut(node) {
                fill.width = fill_width(arrow.progress, line);
            }
            if let Ok((mut lit, _)) = q_head.get_mut(node) {
                lit.set_if_neq(head);
            }
        }
    }
    for (head, mut gradient) in &mut q_head {
        if theme.is_changed() || head.is_changed() {
            *gradient = head_gradient(head.0.color(&theme));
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
        world.spawn(recipe_plan(
            vec![RecipePlanStep::counted(
                Vec::new(),
                "12 s".to_string(),
                RecipeNeed::count("Research pack", Handle::default(), UiColorType::Text, 1),
            )],
            RecipePlanColumns::TOOLTIP,
        ));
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
