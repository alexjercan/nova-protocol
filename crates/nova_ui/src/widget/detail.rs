//! The detail panel: the [`SIDE_PANEL_W`] column beside a page's list or view
//! that shows the one picked thing. Top to bottom: a [`detail_head`] (name,
//! sub line, tags, a state chip), key values ([`spawn_kv`](super::spawn_kv),
//! with [`value_unit`] for a figure and its unit), sections
//! ([`spawn_block`](super::spawn_block)) and, last, the verbs in a
//! [`detail_verbs`] row that sits at the panel's foot. An item's detail opens
//! with a [`spawn_item_head`], which the item's hover card shares.

use bevy::prelude::*;

use super::{
    cell_icon,
    metrics::{
        CONTROL_H, GAP, GAP_L, GAP_S, GAP_XL, ROW_H, SIDE_PANEL_W, TEXT, TEXT_LABEL, TEXT_TITLE,
    },
    panel, tag, text, text_toned, EllipsisTooltip, TextRole, ThemedRadius, ThemedText, Tooltip,
    TooltipSheet, UiText,
};
use crate::{
    screen::EllipsisText,
    theme::{UiColorType, BORDER_W},
};

/// Marks a [`detail_head`]'s name.
#[derive(Component)]
pub struct DetailName;

/// Marks a [`detail_head`]'s sub line.
#[derive(Component)]
pub struct DetailSub;

/// A detail panel: [`SIDE_PANEL_W`] wide, the panel surface, [`GAP_L`]
/// padding and [`GAP_L`] between its parts. Content past its height takes
/// `overflow`: clip for a panel that fits, scroll for one that grows.
pub fn detail_panel(overflow: Overflow) -> impl Bundle {
    (
        Node {
            width: px(SIDE_PANEL_W),
            flex_shrink: 0.0,
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_L),
            padding: UiRect::all(px(GAP_L)),
            border: UiRect::all(px(BORDER_W)),
            overflow,
            ..default()
        },
        panel(),
        ThemedRadius::panel(),
    )
}

/// The head of a detail panel: `name` at title size, then `sub` dim (none
/// when empty), [`GAP`] apart on a [`CONTROL_H`] line that wraps. Spawn tags
/// and a [`state_chip`](super::state_chip) after them into the same row; a
/// tag that stands at the right end takes `margin: left auto`.
pub fn detail_head(name: &str, sub: &str) -> impl Bundle {
    let sub = sub.to_string();
    (
        Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            row_gap: px(GAP),
            min_height: px(CONTROL_H),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                DetailName,
                UiText,
                Text::new(name),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT_TITLE),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::Text),
            )),
            SpawnWith(
                move |row: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                    if !sub.is_empty() {
                        row.spawn(detail_sub(sub));
                    }
                },
            ),
        )),
    )
}

/// A dim sub line of a [`detail_head`]: a place, a range, a civilization.
/// Spawn one after the head's tags when it stands after them.
pub fn detail_sub(value: impl Into<String>) -> impl Bundle {
    (
        DetailSub,
        text_toned(value, TextRole::Body, UiColorType::TextSecondary),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
    )
}

/// One fact of an item or a section head: `Weight`, `Price`.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemFact {
    /// What the figure is.
    pub label: String,
    /// The figure.
    pub value: String,
    /// The unit after the figure; empty for the figure alone.
    pub unit: String,
    /// The small words after the unit, such as `(120 cr +6.85%)`; empty
    /// for none.
    pub note: FigureNote,
    /// A credit figure: figure and unit both read in the value ink.
    pub credit: bool,
    /// The value's ink in place of the value ink, such as a state word's
    /// tone; `None` for the value ink.
    pub tone: Option<UiColorType>,
    /// What the label means, on its hover; `None` for no hover.
    pub tip: Option<TooltipSheet>,
}

impl ItemFact {
    /// A plain fact with no hover.
    pub fn new(
        label: impl Into<String>,
        value: impl Into<String>,
        unit: impl Into<String>,
    ) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            unit: unit.into(),
            note: FigureNote::default(),
            credit: false,
            tone: None,
            tip: None,
        }
    }

    /// The fact with `tip` on its label.
    #[must_use]
    pub fn tip(mut self, tip: TooltipSheet) -> Self {
        self.tip = Some(tip);
        self
    }

    /// The fact with `note` after its unit.
    #[must_use]
    pub fn note(mut self, note: FigureNote) -> Self {
        self.note = note;
        self
    }

    /// The fact as a credit figure.
    #[must_use]
    pub fn credit(mut self) -> Self {
        self.credit = true;
        self
    }

    /// The fact with its value in `tone`.
    #[must_use]
    pub fn toned(mut self, tone: UiColorType) -> Self {
        self.tone = Some(tone);
        self
    }
}

/// What an item is, as its detail and its hover card both show it.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemHeadSpec {
    /// The game's icon for the item (its category mask).
    pub icon: Handle<Image>,
    /// The tint of the icon and the category tag (the category colour).
    pub tone: UiColorType,
    /// The item's whole name.
    pub name: String,
    /// The item's category.
    pub category: String,
    /// The facts under the description, in Status, Type, Size, Weight,
    /// Price order, each only where it applies.
    pub facts: Vec<ItemFact>,
    /// The ship or the place that holds the item; empty in a hover.
    pub place: String,
    /// The item's description; empty for none.
    pub about: String,
}

/// The widest share of the head line a place takes before it is cut.
const PLACE_MAX_SHARE: f32 = 30.0;

/// A label hover takes the pointer and lets it through to the scroll under
/// it.
fn hint_pick() -> Pickable {
    Pickable {
        should_block_lower: false,
        is_hoverable: true,
    }
}

/// A section's heading inside a detail or a hover, such as `RECIPE` or
/// `CRAFTING PLAN`: the block-title size and case in the secondary ink, so it
/// sorts the panel without competing with the accent block titles.
pub fn section_heading(title: impl Into<String>) -> impl Bundle {
    (
        text_toned(title, TextRole::Heading, UiColorType::TextSecondary),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        Pickable::IGNORE,
    )
}

/// A one-line text in a cell that cuts it with an ellipsis and hovers the
/// whole text while it is cut. `node` lays the cell out in its row.
pub fn ellipsis_cell(value: &str, role: TextRole, node: Node) -> impl Bundle {
    let value = value.to_string();
    (
        Node {
            min_width: px(0),
            overflow: Overflow::clip(),
            ..node
        },
        Tooltip::default(),
        hint_pick(),
        children![(
            text(value.clone(), role),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            EllipsisText(value),
            EllipsisTooltip,
            Pickable::IGNORE,
        )],
    )
}

/// Spawn an item's head: the icon at `icon_px`, the name in `name_role`, the
/// place after a `|` and, at the right end, the category tag; then the
/// description and the facts. A detail takes [`TextRole::Title`] and
/// [`DETAIL_ICON`](super::metrics::DETAIL_ICON): its name and place stay on
/// one line, cut with an ellipsis, and hover their whole text while cut. A
/// hover card takes [`TABLE_ICON_PX`](super::TABLE_ICON_PX) and its name
/// wraps. The caller owns the surface it stands on.
pub fn spawn_item_head(
    parent: &mut ChildSpawnerCommands,
    spec: &ItemHeadSpec,
    name_role: TextRole,
    icon_px: f32,
) {
    let one_line = name_role == TextRole::Title;
    let icon_drop = (name_role.size() * 1.2 - icon_px).max(0.0) / 2.0;
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_S),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|head| {
            head.spawn(Node {
                align_items: if one_line {
                    AlignItems::Center
                } else {
                    AlignItems::FlexStart
                },
                column_gap: px(GAP_S + 2.0),
                min_height: px(CONTROL_H),
                margin: UiRect::bottom(px(GAP_S)),
                ..default()
            })
            .with_children(|line| {
                line.spawn(cell_icon(spec.icon.clone(), spec.tone))
                    .entry::<Node>()
                    .and_modify(move |mut node| {
                        node.width = px(icon_px);
                        node.height = px(icon_px);
                        node.flex_shrink = 0.0;
                        node.margin = if one_line {
                            UiRect::ZERO
                        } else {
                            UiRect::top(px(icon_drop))
                        };
                    });
                if one_line {
                    line.spawn(ellipsis_cell(&spec.name, name_role, Node::default()));
                    if !spec.place.is_empty() {
                        line.spawn((
                            text_toned("|", TextRole::Body, UiColorType::TextMuted),
                            Node {
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        line.spawn(ellipsis_cell(
                            &spec.place,
                            TextRole::Label,
                            Node {
                                flex_shrink: 0.0,
                                max_width: percent(PLACE_MAX_SHARE),
                                ..default()
                            },
                        ));
                    }
                } else {
                    line.spawn((
                        text(&spec.name, name_role),
                        TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
                        Node {
                            flex_basis: px(0),
                            flex_grow: 1.0,
                            min_width: px(0),
                            ..default()
                        },
                    ));
                }
                line.spawn(tag(&spec.category, spec.tone))
                    .entry::<Node>()
                    .and_modify(|mut node| node.margin = UiRect::left(Val::Auto));
            });
            if !spec.about.is_empty() {
                head.spawn((
                    text(&spec.about, TextRole::Label),
                    TextLayout::new(Justify::Left, LineBreak::WordBoundary),
                    Node {
                        margin: UiRect::bottom(px(GAP_S)),
                        ..default()
                    },
                ));
            }
            head.spawn(Node {
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|facts| {
                for fact in &spec.facts {
                    spawn_fact(facts, fact, ());
                }
            });
        });
}

/// One fact row: the label at the left and the figure at the right end. The
/// whole row hovers the fact's tip. `mark` goes on the figure's text, for a
/// caller that names or writes it. Returns the row, for a caller that
/// writes its tip in place.
pub fn spawn_fact<'a>(
    parent: &'a mut ChildSpawnerCommands,
    fact: &ItemFact,
    mark: impl Bundle,
) -> EntityCommands<'a> {
    let mut row = parent.spawn((
        Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: px(GAP_L),
            min_height: px(ROW_H),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    ));
    if let Some(tip) = &fact.tip {
        row.insert((tip.clone(), hint_pick()));
    }
    let tone = fact.tone.unwrap_or(UiColorType::Text);
    row.with_children(|row| {
        row.spawn((
            text(&fact.label, TextRole::Label),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
        if fact.note.is_empty() {
            spawn_fact_value(row, fact, tone, mark);
        } else {
            // A note reads after the value, dim: the two share the right end.
            row.spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(GAP_S),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|end| {
                spawn_fact_value(end, fact, tone, mark);
                spawn_figure_note(end, &fact.note).insert((
                    TextLayout::new(Justify::Right, LineBreak::NoWrap),
                    Pickable::IGNORE,
                ));
            });
        }
    });
    row
}

/// A fact's figure in `tone`, with its unit; `mark` goes on its text.
fn spawn_fact_value(
    parent: &mut ChildSpawnerCommands,
    fact: &ItemFact,
    tone: UiColorType,
    mark: impl Bundle,
) {
    if fact.unit.is_empty() || fact.credit {
        let value = if fact.unit.is_empty() {
            fact.value.clone()
        } else {
            format!("{} {}", fact.value, fact.unit)
        };
        parent.spawn((
            text_toned(value, TextRole::Value, tone),
            TextLayout::new(Justify::Right, LineBreak::NoWrap),
            Pickable::IGNORE,
            mark,
        ));
    } else {
        parent.spawn((
            value_unit_toned(&fact.value, &fact.unit, tone),
            Pickable::IGNORE,
            mark,
        ));
    }
}

/// The verb row at a detail panel's foot: it takes the room left above it,
/// so the verbs stand on the panel's bottom edge, [`GAP`] apart at the right
/// end, the primary verb last.
pub fn detail_verbs() -> Node {
    Node {
        margin: UiRect::top(Val::Auto),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::FlexEnd,
        column_gap: px(GAP),
        row_gap: px(GAP),
        flex_shrink: 0.0,
        ..default()
    }
}

/// A figure and its unit: `value` in the value ink, ` unit` after it dim, as
/// one text so a right-aligned cell keeps them together. Write the figure to
/// the [`Text`]; the unit is a [`TextSpan`] child.
pub fn value_unit(value: impl Into<String>, unit: &str) -> impl Bundle {
    value_unit_toned(value, unit, UiColorType::Text)
}

/// A [`value_unit`] whose figure takes `tone`: a body figure in a table
/// cell, a danger figure that is short.
pub fn value_unit_toned(value: impl Into<String>, unit: &str, tone: UiColorType) -> impl Bundle {
    (
        text_toned(value, TextRole::Value, tone),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        children![unit_span(unit)],
    )
}

/// A dim ` unit` span to put under a [`Text`]: the unit after a figure.
pub fn unit_span(unit: &str) -> impl Bundle {
    (
        UiText,
        TextSpan::new(format!(" {unit}")),
        TextFont {
            font_size: FontSize::Px(TEXT),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::TextSecondary),
    )
}

/// One run of a [`FigureNote`]: its words and their ink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteRun {
    /// The words.
    pub text: String,
    /// Their ink.
    pub tone: UiColorType,
}

/// The small words after a figure, in label size, run by run so each part
/// takes its own ink: a quote's reference dim and its change apart,
/// `(16 cr −28%)`. Empty for none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FigureNote(pub Vec<NoteRun>);

impl FigureNote {
    /// One run in the label ink: `(craft only)`.
    pub fn dim(text: impl Into<String>) -> Self {
        Self(vec![NoteRun {
            text: text.into(),
            tone: TextRole::Label.tone(),
        }])
    }

    /// The note with `text` added in `tone`.
    #[must_use]
    pub fn then(mut self, text: impl Into<String>, tone: UiColorType) -> Self {
        self.0.push(NoteRun {
            text: text.into(),
            tone,
        });
        self
    }

    /// True for no words.
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|run| run.text.is_empty())
    }

    /// The words of every run, as they read.
    pub fn text(&self) -> String {
        self.0.iter().map(|run| run.text.as_str()).collect()
    }
}

/// Spawn `note` as one label-size [`Text`]: its first run, then a
/// [`TextSpan`] child for each later run.
pub fn spawn_figure_note<'a>(
    parent: &'a mut ChildSpawnerCommands,
    note: &FigureNote,
) -> EntityCommands<'a> {
    let (first, tone, rest) = match note.0.split_first() {
        Some((first, rest)) => (first.text.as_str(), first.tone, rest),
        None => ("", TextRole::Label.tone(), &[][..]),
    };
    let mut text = parent.spawn(text_toned(first, TextRole::Label, tone));
    text.with_children(|spans| {
        for run in rest {
            spans.spawn((
                UiText,
                TextSpan::new(run.text.clone()),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(run.tone),
            ));
        }
    });
    text
}

/// A dim body-size line in a detail panel or a head slot: a balance under an
/// amount row, a hint. Not a sentence about state: a figure with its name.
pub fn dim_line(value: impl Into<String>) -> impl Bundle {
    (
        text(value, TextRole::Label),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
    )
}

/// A page's row of panels: [`GAP_XL`] apart, filling the page.
pub fn page_split() -> Node {
    Node {
        flex_grow: 1.0,
        min_height: px(0),
        flex_direction: FlexDirection::Row,
        column_gap: px(GAP_XL),
        ..default()
    }
}

/// The width of a list-and-detail page's list panel, in logical px.
pub const LIST_PANEL_W: f32 = 300.0;

/// A page panel: the panel surface, [`GAP_L`] padding and [`GAP_L`] between
/// its parts, `width` wide; [`Val::Auto`] takes the width the row's other
/// panels leave. Content past its height takes `overflow`.
pub fn page_panel(width: Val, overflow: Overflow) -> impl Bundle {
    let grow = if width == Val::Auto { 1.0 } else { 0.0 };
    (
        Node {
            width,
            flex_grow: grow,
            flex_basis: if grow > 0.0 { px(0) } else { Val::Auto },
            flex_shrink: 0.0,
            min_width: px(0),
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_L),
            padding: UiRect::all(px(GAP_L)),
            border: UiRect::all(px(BORDER_W)),
            overflow,
            ..default()
        },
        panel(),
        ThemedRadius::panel(),
    )
}

/// The gap between two [`stat`]s of a [`stat_row`].
const STAT_GAP: f32 = 24.0;

/// A row of headline figures under a detail head: [`stat`]s [`STAT_GAP`]
/// apart, wrapping.
pub fn stat_row() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: px(STAT_GAP),
            row_gap: px(GAP),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// One headline figure of a [`stat_row`]: `label` at label size over
/// `value` at title size with its dim `unit` (none when empty). Short
/// paints the figure in the danger ink.
pub fn stat(label: &str, value: impl Into<String>, unit: &str, short: bool) -> impl Bundle {
    let unit = unit.to_string();
    let tone = if short {
        UiColorType::Danger
    } else {
        UiColorType::Text
    };
    (
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(STAT_LINE_GAP),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn((
            Spawn((
                text(label.to_string(), TextRole::Label),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
            )),
            Spawn((
                UiText,
                Text::new(value),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT_TITLE),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(tone),
                Children::spawn(SpawnWith(
                    move |figure: &mut bevy::ecs::relationship::RelatedSpawner<ChildOf>| {
                        if !unit.is_empty() {
                            figure.spawn(unit_span(&unit));
                        }
                    },
                )),
            )),
        )),
    )
}

/// The gap between a [`stat`]'s label and its figure.
const STAT_LINE_GAP: f32 = 2.0;
