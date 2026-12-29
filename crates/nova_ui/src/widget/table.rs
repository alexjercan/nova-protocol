//! The data table: one look for every list of records a page shows.
//!
//! A [`data_table`] holds its [`TableColumn`]s and spawns their heads; the
//! caller spawns [`table_row`]s after the head, each a [`table_cell`] per
//! column. A row is a [`ListRow`], so it takes the list row paint: the faint
//! rule under it, the hover wash, and the framed pick when it carries
//! [`Selected`]. Its [`TableRow::muted`] flag dims a row that is gone or out
//! of reach.
//!
//! A sortable head is a button: a press sorts by that column, a second press
//! flips the order, and the table fires [`TableSortChanged`]. The rows are
//! the caller's, so the caller re-orders them, through [`TableSort::order`].
//!
//! A table with no rows keeps its heads: the empty state is the heads and a
//! count of 0 in the section head, never a sentence.

use bevy::{
    picking::hover::Hovered,
    platform::collections::HashSet,
    prelude::*,
    ui_widgets::{Activate, Button},
};

use super::{
    metrics::{LIST_ROW_H, PAD_X, ROW_H, TEXT, TEXT_LABEL},
    ListRow, NarrowFitType, Selected, ThemedImageTint, ThemedRoleBorder, ThemedText, Tooltip,
    UiPaintType, UiText,
};
use crate::{
    screen::EllipsisText,
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
};

/// The side of an icon in a table cell.
pub const TABLE_ICON_PX: f32 = 12.0;
/// The gap after an icon in a table cell.
const CELL_ICON_GAP: f32 = 6.0;

/// How wide a [`TableColumn`] is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnWidthType {
    /// A fixed width in logical px.
    Px(f32),
    /// A share of the width the fixed columns leave, by weight.
    Share(f32),
}

impl ColumnWidthType {
    /// The width, the grow and the basis of a cell this wide.
    pub(super) fn flex(self) -> (Val, f32, Val) {
        match self {
            Self::Px(width) => (px(width), 0.0, Val::Auto),
            Self::Share(weight) => (Val::Auto, weight, px(0)),
        }
    }
}

/// What a column does in a narrow UI ([`NarrowFitType`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ColumnNarrowType {
    /// It keeps its width.
    Same,
    /// It takes this width.
    Width(ColumnWidthType),
    /// It is not shown.
    Hidden,
}

/// Which end of its cell a column holds its content at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnAlignType {
    /// The left end: names, words.
    Start,
    /// The right end: figures, and the verb of a row.
    End,
}

/// One column of a [`data_table`]: its head word, its width, where its
/// content sits, whether a press on its head sorts the table, and its head's
/// hover hint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableColumn {
    /// The head word. Empty for a verb column.
    pub label: &'static str,
    /// The width.
    pub width: ColumnWidthType,
    /// Where the content sits.
    pub align: ColumnAlignType,
    /// A press on the head sorts by this column.
    pub sortable: bool,
    /// The head's hover hint: what the column's figures mean where the head
    /// word cannot say it. `None` puts no hover on the head.
    pub hint: Option<&'static str>,
    /// What it does in a narrow UI.
    pub narrow: ColumnNarrowType,
}

impl TableColumn {
    /// A start-aligned column that does not sort.
    pub const fn new(label: &'static str, width: ColumnWidthType) -> Self {
        Self {
            label,
            width,
            align: ColumnAlignType::Start,
            sortable: false,
            hint: None,
            narrow: ColumnNarrowType::Same,
        }
    }

    /// Hold the content at the right end: a figure column.
    pub const fn end(mut self) -> Self {
        self.align = ColumnAlignType::End;
        self
    }

    /// A press on the head sorts by this column.
    pub const fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    /// Take `width` in a narrow UI.
    pub const fn narrow(mut self, width: ColumnWidthType) -> Self {
        self.narrow = ColumnNarrowType::Width(width);
        self
    }

    /// Leave the table in a narrow UI: a figure the detail panel or a wider
    /// window shows.
    pub const fn wide_only(mut self) -> Self {
        self.narrow = ColumnNarrowType::Hidden;
        self
    }

    /// Show `hint` while the pointer is over the head.
    pub const fn hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }
}

/// The column a table is sorted by, and which way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableSort {
    /// The column index.
    pub column: usize,
    /// Largest first. The head shows `v` for this and `^` for smallest
    /// first, as the design's `th.s` and `th.s.up` heads do.
    pub descending: bool,
}

impl TableSort {
    /// Smallest first by `column`.
    pub const fn ascending(column: usize) -> Self {
        Self {
            column,
            descending: false,
        }
    }

    /// The sort a press on the head of `column` moves to from `current`:
    /// another column sorts smallest first, the sorted column flips.
    pub fn pressed(current: Option<Self>, column: usize) -> Self {
        match current {
            Some(sort) if sort.column == column => Self {
                column,
                descending: !sort.descending,
            },
            _ => Self::ascending(column),
        }
    }

    /// The row order for this sort: indices into `keys`, the sort column's
    /// value of each row. Equal keys keep the order they came in, either
    /// way.
    pub fn order<K: Ord>(self, keys: &[K]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..keys.len()).collect();
        order.sort_by(|&a, &b| {
            let by = keys[a].cmp(&keys[b]);
            if self.descending {
                by.reverse()
            } else {
                by
            }
        });
        order
    }
}

/// A table's columns and its sort. Write `sort` to move the sort mark; a
/// head press writes it and fires [`TableSortChanged`].
#[derive(Component, Clone, Debug)]
pub struct DataTable {
    /// The columns, in order.
    pub columns: &'static [TableColumn],
    /// The sort, or `None` for the caller's own order.
    pub sort: Option<TableSort>,
}

/// A press on a sortable head moved the table's sort.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct TableSortChanged {
    /// The table.
    pub entity: Entity,
    /// The new sort.
    pub sort: TableSort,
}

/// Marks a table's head row.
#[derive(Component)]
pub struct TableHead;

/// A head cell and its column index.
#[derive(Component, Clone, Copy, Debug)]
pub struct TableHeadCell(pub usize);

/// Marks a head cell's word.
#[derive(Component)]
pub(super) struct TableHeadLabel;

/// Marks a head cell's sort mark span.
#[derive(Component)]
pub(super) struct TableHeadMark;

/// A table row's state beside its selection.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TableRow {
    /// The row stands for something gone or out of reach: its text dims to
    /// the muted ink.
    pub muted: bool,
}

/// Which ink a [`cell_text`] takes while its row is neither picked nor
/// muted.
///
/// The table owns the `TextColor` of every span that carries this: a
/// [`ThemedText`] on the same span is not painted.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellInkType {
    /// Body ink: most cells.
    Body,
    /// Full ink: the cell that names the row's thing, when it is a code.
    Bright,
    /// Dim ink: an empty or placeholder cell, such as "-".
    Dim,
}

impl CellInkType {
    /// This ink in `theme`, in a row in `state`.
    fn color(self, theme: &ActiveUiTheme, state: CellRowState) -> Color {
        match (state, self) {
            (CellRowState::Picked, _) => theme.color(UiColorType::TextHover),
            (CellRowState::Muted, _) => theme.color(UiColorType::TextMuted),
            (CellRowState::Plain, Self::Body) => theme.color(UiColorType::TextBody),
            (CellRowState::Plain, Self::Bright) => theme.color(UiColorType::Text),
            (CellRowState::Plain, Self::Dim) => theme.table().dim,
        }
    }
}

/// The state of the row a cell text sits in, as its ink sees it. A cell
/// text outside any [`TableRow`] is [`Plain`](Self::Plain).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellRowState {
    /// Neither picked nor muted.
    Plain,
    /// The row carries [`Selected`].
    Picked,
    /// The row is [`TableRow::muted`].
    Muted,
}

/// A table: a column the width of its parent, the head row first. Spawn
/// [`table_row`]s into it after the head.
pub fn data_table(columns: &'static [TableColumn], sort: Option<TableSort>) -> impl Bundle {
    (
        DataTable { columns, sort },
        table_rows(),
        children![(
            TableHead,
            Node {
                width: percent(100),
                height: px(ROW_H),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Stretch,
                border: UiRect::bottom(px(BORDER_W)),
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(Color::NONE),
            ThemedRoleBorder(UiPaintType::TableHeadRule),
            Children::spawn(SpawnIter(
                columns
                    .iter()
                    .enumerate()
                    .map(|(index, column)| head_cell(index, column))
            )),
        )],
    )
}

/// A table with no head row: a column the width of its parent. Spawn
/// [`table_row`]s into it.
pub fn table_rows() -> Node {
    Node {
        width: percent(100),
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
    }
}

/// The node of one cell of `column`, and its narrow layout.
fn cell_node(column: &TableColumn) -> impl Bundle {
    let (width, grow, basis) = column.width.flex();
    let node = Node {
        width,
        flex_grow: grow,
        flex_basis: basis,
        flex_shrink: 0.0,
        min_width: px(0),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: match column.align {
            ColumnAlignType::Start => JustifyContent::FlexStart,
            ColumnAlignType::End => JustifyContent::FlexEnd,
        },
        column_gap: px(CELL_ICON_GAP),
        padding: UiRect::axes(px(PAD_X), px(0)),
        overflow: Overflow::clip(),
        ..default()
    };
    (
        node,
        NarrowFitType::Cell {
            width: column.width,
            narrow: column.narrow,
        },
    )
}

/// One head cell: the column word, label size, and the sort mark after it.
fn head_cell(index: usize, column: &TableColumn) -> impl Bundle {
    (
        TableHeadCell(index),
        cell_node(column),
        Children::spawn(Spawn((
            TableHeadLabel,
            UiText,
            Text::new(column.label),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            TextFont {
                font_size: FontSize::Px(TEXT_LABEL),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextSecondary),
            Pickable::IGNORE,
            children![(
                TableHeadMark,
                UiText,
                TextSpan::new(""),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::Accent),
            )],
        ))),
    )
}

/// One table row: [`LIST_ROW_H`] high, the list row paint, picked by
/// [`Selected`] and dimmed by [`TableRow::muted`]. Spawn one
/// [`table_cell`] per column into it.
pub fn table_row() -> impl Bundle {
    (
        ListRow,
        TableRow::default(),
        Button,
        Hovered::default(),
        Node {
            width: percent(100),
            height: px(LIST_ROW_H),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Stretch,
            border: UiRect::all(px(BORDER_W)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
    )
}

/// One cell of `column`: its width, its end, [`PAD_X`] sides. Spawn the
/// content into it: a [`cell_text`], a [`cell_icon`] before one, a
/// [`state_chip`](super::state_chip), a row-size verb.
pub fn table_cell(column: &TableColumn) -> impl Bundle {
    (cell_node(column), Pickable::IGNORE)
}

/// A cell's text: body size in `ink`, lit while its row is picked and muted
/// while its row is muted.
pub fn cell_text(value: impl Into<String>, ink: CellInkType) -> impl Bundle {
    (
        ink,
        UiText,
        Text::new(value),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
        TextFont {
            font_size: FontSize::Px(TEXT),
            ..default()
        },
        TextColor(Color::NONE),
        Pickable::IGNORE,
    )
}

/// A cell's title: a [`cell_text`] in a clip that takes the cell's width
/// left after an icon before it, and ends in `...` only when the whole text
/// does not fit there. Spawn it last into a [`ColumnWidthType::Share`] cell,
/// whose width the row decides; a fixed column sizes its text itself.
pub fn cell_title(value: impl Into<String>, ink: CellInkType) -> impl Bundle {
    let value = value.into();
    (
        Node {
            flex_grow: 1.0,
            flex_basis: px(0),
            min_width: px(0),
            overflow: Overflow::clip(),
            ..default()
        },
        Pickable::IGNORE,
        children![(cell_text(value.clone(), ink), EllipsisText(value))],
    )
}

/// The game's icon for a row's thing (an item category mask), tinted `tone`,
/// [`TABLE_ICON_PX`] square, before the cell's text.
pub fn cell_icon(image: Handle<Image>, tone: UiColorType) -> impl Bundle {
    (
        ImageNode::new(image),
        Node {
            width: px(TABLE_ICON_PX),
            height: px(TABLE_ICON_PX),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedImageTint::new(tone),
        Pickable::IGNORE,
    )
}

/// A head press: move the sort and say so. A head of a column that does not
/// sort does nothing.
pub(super) fn table_head_pressed(
    activate: On<Activate>,
    mut commands: Commands,
    q_cell: Query<(&TableHeadCell, &ChildOf)>,
    q_parent: Query<&ChildOf, With<TableHead>>,
    mut q_table: Query<&mut DataTable>,
) {
    let Ok((cell, head)) = q_cell.get(activate.entity) else {
        return;
    };
    let Ok(table) = q_parent.get(head.parent()).map(ChildOf::parent) else {
        return;
    };
    let Ok(mut data) = q_table.get_mut(table) else {
        return;
    };
    if !data
        .columns
        .get(cell.0)
        .is_some_and(|column| column.sortable)
    {
        return;
    }
    let sort = TableSort::pressed(data.sort, cell.0);
    data.sort = Some(sort);
    commands.trigger(TableSortChanged {
        entity: table,
        sort,
    });
}

/// Give each sortable head of a new table its button and each hinted head
/// its hover, and write every head's
/// ink and sort mark when the table's sort moves: the sorted head in full
/// ink with an amber `^` (smallest first) or `v`, the rest in label ink.
pub(super) fn sync_table_heads(
    mut commands: Commands,
    q_table: Query<(Ref<DataTable>, &Children)>,
    q_head: Query<&Children, With<TableHead>>,
    q_cell: Query<(&TableHeadCell, &Children)>,
    mut q_label: Query<(&mut ThemedText, &Children), With<TableHeadLabel>>,
    mut q_mark: Query<&mut TextSpan, With<TableHeadMark>>,
) {
    for (table, children) in &q_table {
        if !table.is_changed() {
            continue;
        }
        for head in children.iter().filter_map(|child| q_head.get(child).ok()) {
            for &cell_entity in head {
                let Ok((cell, cell_children)) = q_cell.get(cell_entity) else {
                    continue;
                };
                let column = table.columns[cell.0];
                if table.is_added() && column.sortable {
                    commands
                        .entity(cell_entity)
                        .try_insert((Button, Hovered::default()));
                }
                if let (true, Some(hint)) = (table.is_added(), column.hint) {
                    commands
                        .entity(cell_entity)
                        .try_insert(Tooltip(hint.to_string()));
                }
                let sorted = table.sort.filter(|sort| sort.column == cell.0);
                let (tone, mark) = match sorted {
                    Some(sort) if sort.descending => (UiColorType::Text, " v"),
                    Some(_) => (UiColorType::Text, " ^"),
                    None => (UiColorType::TextSecondary, ""),
                };
                for &label_entity in cell_children {
                    let Ok((mut label, spans)) = q_label.get_mut(label_entity) else {
                        continue;
                    };
                    if label.color != tone {
                        label.color = tone;
                    }
                    for &span in spans {
                        if let Ok(mut text) = q_mark.get_mut(span) {
                            if text.0 != mark {
                                text.0 = mark.to_string();
                            }
                        }
                    }
                }
            }
        }
    }
}

/// How many parents up from a cell text its row can be: a [`cell_title`]'s
/// clip, the cell, the row.
const CELL_TEXT_DEPTH: usize = 3;

/// Write the ink of every cell text in a row whose pick or mute moved, and
/// of every new or re-inked cell text: lit in a picked row, muted in a muted
/// row, its own ink otherwise. A theme change repaints every cell text.
pub(super) fn sync_table_row_ink(
    theme: Res<ActiveUiTheme>,
    q_row: Query<(Entity, Ref<TableRow>, Has<Selected>)>,
    added_selected: Query<Entity, (Added<Selected>, With<TableRow>)>,
    mut removed_selected: RemovedComponents<Selected>,
    changed_text: Query<Entity, Changed<CellInkType>>,
    q_ink: Query<Entity, With<CellInkType>>,
    q_parent: Query<&ChildOf>,
    q_children: Query<&Children>,
    mut q_text: Query<(&CellInkType, &mut TextColor)>,
) {
    let mut rows: HashSet<Entity> = added_selected.iter().collect();
    rows.extend(removed_selected.read().filter(|row| q_row.contains(*row)));
    rows.extend(
        q_row
            .iter()
            .filter(|(_, row, _)| row.is_changed())
            .map(|(entity, _, _)| entity),
    );
    let mut texts: HashSet<Entity> = if theme.is_changed() {
        q_ink.iter().collect()
    } else {
        changed_text.iter().collect()
    };
    for row in rows {
        texts.extend(
            q_children
                .iter_descendants(row)
                .filter(|node| q_text.contains(*node)),
        );
    }
    for text in texts {
        let row = q_parent
            .iter_ancestors(text)
            .take(CELL_TEXT_DEPTH)
            .find_map(|ancestor| q_row.get(ancestor).ok());
        let state = match row {
            Some((_, _, true)) => CellRowState::Picked,
            Some((_, row, false)) if row.muted => CellRowState::Muted,
            _ => CellRowState::Plain,
        };
        if let Ok((ink, mut color)) = q_text.get_mut(text) {
            color.set_if_neq(TextColor(ink.color(&theme, state)));
        }
    }
}
