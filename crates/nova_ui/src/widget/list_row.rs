//! List rows: the [`list_row`] container and the observers + reconciler that
//! paint it from its `(selected, hovered)` state and the active theme.

use bevy::{picking::hover::Hovered, platform::collections::HashSet, prelude::*, reflect::Is};

use super::{text, Selected, TextRole, ThemedText, UiText};
use crate::theme::{ActiveUiTheme, RowState, UiColorType, UiMetric, BORDER_W};

/// Marks a list row, so the reconciler paints it and repaints it live.
///
/// A row that ALSO carries `Button` + `Hovered` is interactive and rides the
/// observers below as well; a plain row is a static display row. One marker
/// serves both, because the paint is the same lookup either way - a static row
/// simply never leaves [`RowState::Normal`].
#[derive(Component)]
pub struct ListRow;

/// The vertical padding of a [`list_row`]: a one-line row stands
/// [`LIST_ROW_H`](crate::widget::metrics::LIST_ROW_H) high with it.
const LIST_ROW_PAD_Y: f32 = 5.0;

/// A list row container (spawn an icon / text / trailing widget into it):
/// [`LIST_ROW_H`](crate::widget::metrics::LIST_ROW_H) high at least, cells
/// [`GAP`](crate::widget::metrics::GAP) apart. A two-line row is a column
/// child of two lines.
///
/// Spawns UNSELECTED and unpainted. Selection is the `Selected` component,
/// which the caller inserts and removes as its own state moves; the reconciler
/// and the observers both read it, so it is never a colour baked in at spawn.
pub fn list_row() -> impl Bundle {
    use crate::widget::metrics::{GAP, LIST_ROW_H, PAD_X};
    (
        ListRow,
        Node {
            width: percent(100),
            min_height: px(LIST_ROW_H),
            // A list taller than its pane scrolls. A row that shrinks there
            // draws its lines over the next row.
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            padding: UiRect::axes(px(PAD_X), px(LIST_ROW_PAD_Y)),
            border: UiRect::all(px(BORDER_W)),
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
    )
}

/// The lines of a two-line [`list_row`]: a column that takes the row's
/// width, its lines [`LIST_LINE_GAP`] apart. Spawn a [`list_row_title`] and a
/// [`list_row_figures`] into it.
pub fn list_row_lines() -> impl Bundle {
    (
        Node {
            flex_grow: 1.0,
            min_width: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(LIST_LINE_GAP),
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// The gap between the two lines of a [`list_row_lines`].
const LIST_LINE_GAP: f32 = 2.0;

/// Marks the right end of a [`list_row_title`], where its tags stand.
#[derive(Component)]
pub struct ListRowTags;

/// A two-line row's first line: `name` in full ink, then `tags` (word and
/// tone) at the line's right end, in a [`ListRowTags`] slot.
pub fn list_row_title(name: &str, tags: Vec<(String, UiColorType)>) -> impl Bundle {
    use crate::widget::metrics::GAP;
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            ..default()
        },
        Pickable::IGNORE,
        children![
            (
                text(name.to_string(), TextRole::Value),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                Pickable::IGNORE,
            ),
            (
                ListRowTags,
                Node {
                    margin: UiRect::left(Val::Auto),
                    column_gap: px(GAP),
                    align_items: AlignItems::Center,
                    ..default()
                },
                Pickable::IGNORE,
                Children::spawn(SpawnIter(
                    tags.into_iter()
                        .map(|(word, tone)| (super::tag(&word, tone), Pickable::IGNORE))
                )),
            )
        ],
    )
}

/// A two-line row's second line at label size: `groups` [`GAP_L`] apart,
/// each a run of `(text, tone)` spans. A figure takes body ink, a word the
/// secondary ink, a figure that is short the danger ink.
///
/// [`GAP_L`]: crate::widget::metrics::GAP_L
pub fn list_row_figures(groups: Vec<Vec<(String, UiColorType)>>) -> impl Bundle {
    use crate::widget::metrics::{GAP_L, TEXT_LABEL};
    let span_font = || TextFont {
        font_size: FontSize::Px(TEXT_LABEL),
        ..default()
    };
    (
        Node {
            flex_direction: FlexDirection::Row,
            column_gap: px(GAP_L),
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnIter(groups.into_iter().map(move |group| {
            (
                UiText,
                Text::new(""),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                span_font(),
                TextColor(Color::NONE),
                Pickable::IGNORE,
                Children::spawn(SpawnIter(group.into_iter().map(move |(word, tone)| {
                    (
                        UiText,
                        TextSpan::new(word),
                        span_font(),
                        TextColor(Color::NONE),
                        ThemedText::new(tone),
                    )
                }))),
            )
        }))),
    )
}

/// A tool-surface list row: [`LIST_ROW_H`] high at least, [`PAD_X`] sides and
/// no vertical padding, so a [`CONTROL_H`] verb in it sits centred. Cells
/// [`GAP_L`] apart; cells that do not fit beside a growing cell wrap to a
/// second line [`GAP_S`] under it. Painted and selected like [`list_row`].
///
/// [`LIST_ROW_H`]: crate::widget::metrics::LIST_ROW_H
/// [`PAD_X`]: crate::widget::metrics::PAD_X
/// [`CONTROL_H`]: crate::widget::metrics::CONTROL_H
/// [`GAP_L`]: crate::widget::metrics::GAP_L
/// [`GAP_S`]: crate::widget::metrics::GAP_S
pub fn tool_list_row() -> impl Bundle {
    use crate::widget::metrics::{GAP_L, GAP_S, LIST_ROW_H, PAD_X};
    (
        ListRow,
        Node {
            width: percent(100),
            min_height: px(LIST_ROW_H),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: px(GAP_L),
            row_gap: px(GAP_S),
            padding: UiRect::axes(px(PAD_X), px(0)),
            border: UiRect::all(px(BORDER_W)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
    )
}

/// A row's `(background, border)` in the active theme. An unselected row
/// draws `border` as its bottom rule only. - the accessor for a
/// caller that paints its OWN row entity (the editor's stage highlight, its
/// rail and its menus, which light rows from state the widget layer cannot
/// see). A row that is a plain [`list_row`] needs none of this: the reconciler
/// paints it.
pub fn list_row_colors(theme: &ActiveUiTheme, selected: bool, hovered: bool) -> (Color, Color) {
    let paint = theme.list_row(RowState::resolve(selected, hovered));
    (paint.fill.base, paint.border)
}

fn paint_list_row(
    theme: &ActiveUiTheme,
    state: RowState,
    node: &mut Node,
    bg: &mut BackgroundColor,
    border: &mut BorderColor,
) {
    let paint = theme.list_row(state);
    *bg = paint.fill.base.into();
    // A selected row is framed; any other row draws only the rule under it,
    // so a list reads as lines and the pick as the one box.
    if state == RowState::Selected {
        border.set_all(paint.border);
    } else {
        *border = BorderColor {
            bottom: paint.border,
            ..BorderColor::all(Color::NONE)
        };
    }
    node.border_radius = BorderRadius::all(px(theme.metric(UiMetric::Radius)));
}

/// Repaint one [`ListRow`] on a hover/selection change (the removed component
/// still reads present in its own `Remove` observer, so it is forced false).
pub(super) fn list_row_on_interaction<P: EventPattern<Event: EntityEvent>>(
    event: On<P>,
    theme: Res<ActiveUiTheme>,
    mut q: Query<
        (
            &Hovered,
            Has<Selected>,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<ListRow>,
    >,
) {
    if let Ok((hovered, selected, mut node, mut bg, mut border)) = q.get_mut(event.event_target()) {
        let selected = selected && !P::is::<Remove<Selected>>();
        paint_list_row(
            &theme,
            RowState::resolve(selected, hovered.get()),
            &mut node,
            &mut bg,
            &mut border,
        );
    }
}

/// Restyle LIVE list rows on a theme change, and paint just-spawned rows
/// (`Added<ListRow>`) - the same override the button reconciler uses.
///
/// `Hovered` is optional here: a static display row has no picking components
/// at all, and requiring one left every such row unpainted.
#[expect(
    clippy::type_complexity,
    reason = "one query term per row visual state plus the just-added set"
)]
pub(super) fn reconcile_list_row_themes(
    theme: Res<ActiveUiTheme>,
    mut q: Query<
        (
            Entity,
            Option<&Hovered>,
            Has<Selected>,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        With<ListRow>,
    >,
    added: Query<Entity, Added<ListRow>>,
) {
    let restyle_all = theme.is_changed();
    let just_added: HashSet<Entity> = added.iter().collect();
    if !restyle_all && just_added.is_empty() {
        return;
    }
    for (entity, hovered, selected, mut node, mut bg, mut border) in &mut q {
        if !restyle_all && !just_added.contains(&entity) {
            continue;
        }
        let hovered = hovered.is_some_and(Hovered::get);
        paint_list_row(
            &theme,
            RowState::resolve(selected, hovered),
            &mut node,
            &mut bg,
            &mut border,
        );
    }
}
