//! How the Inventory pane fits its window: every list beside the detail
//! column while they fit, else one list beside it, else one part at a time.
//!
//! The fit reads the measured width of the page split, so it follows the
//! window and the UI scale alike. [`inventory_layout`] holds the rule. While
//! one list or one part shows, a Ship / Target / Craft switch stands over the
//! page and picks it; a row pick in the one-part layout shows the detail, and
//! a press on the switch shows a list again with the pick and the draft kept.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::BORDER_W};

use super::{InventoryPickType, InventoryRuntime};
use crate::{craft::CraftCard, observe::OptionView};

/// The name prefix of the Ship, Target and Craft switch's options.
pub const INVENTORY_LIST_PREFIX: &str = "InventoryList-";

/// The advance of the 12 px monospace UI font, in logical px.
const TEXT_ADVANCE: f32 = 6.0;

/// The name chars and the count chars (`x99,999`) a dense row shows before
/// its name ends in `...`.
const ROW_NAME_CHARS: f32 = 20.0;
const ROW_COUNT_CHARS: f32 = 7.0;

/// The narrowest list a dense row stays useful in, in logical px: the row
/// border and cell padding, the icon and its gaps, a 20-char name and its
/// count.
pub(crate) const LIST_MIN_W: f32 = 2.0 * BORDER_W
    + 2.0 * metrics::PAD_X
    + TABLE_ICON_PX
    + 2.0 * 6.0
    + (ROW_NAME_CHARS + ROW_COUNT_CHARS) * TEXT_ADVANCE;

/// The narrowest the detail column gets beside one list, in logical px: the
/// amount row (field, "/ stock", Max and the verb) still fits on one line.
pub(crate) const SIDE_MIN_W: f32 = 260.0;

/// The list panel's padding and border, both sides, in logical px.
const LIST_PANEL_CHROME_W: f32 = 2.0 * (metrics::GAP_L + BORDER_W);

/// One of the pane's lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum InventoryListType {
    /// Your ship's items.
    #[default]
    Ship,
    /// The Target's items.
    Target,
    /// The recipes that run here.
    Craft,
}

impl InventoryListType {
    /// The switch's word for the list.
    fn label(self) -> &'static str {
        match self {
            Self::Ship => "Ship",
            Self::Target => "Target",
            Self::Craft => "Craft",
        }
    }

    /// The list a pick's row stands in.
    pub(crate) fn of(pick: &InventoryPickType) -> Self {
        match pick {
            InventoryPickType::Item(super::InventorySideType::Own, _) => Self::Ship,
            InventoryPickType::Item(..) => Self::Target,
            InventoryPickType::Recipe(_) => Self::Craft,
        }
    }
}

/// How the pane fits the width it has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum InventoryLayoutType {
    /// Every list in equal shares beside the full detail column.
    #[default]
    Lists,
    /// The switch's list beside a detail column that gives way down to
    /// [`SIDE_MIN_W`].
    OneList,
    /// One part at the pane's full width: the switch's list, or the detail.
    OneColumn,
}

/// The layout for a page split `width_px` wide, in logical px, that holds
/// `lists` lists (two while the run hides Craft): every list while each gets
/// [`LIST_MIN_W`] beside the [`metrics::SIDE_PANEL_W`] column; one list
/// while it gets [`LIST_MIN_W`] beside a [`SIDE_MIN_W`] column; else one part.
pub(crate) fn inventory_layout(width_px: f32, lists: usize) -> InventoryLayoutType {
    let lists_w =
        |count: f32| count * LIST_MIN_W + (count - 1.0) * metrics::GAP_XL + LIST_PANEL_CHROME_W;
    if width_px >= lists_w(lists as f32) + metrics::GAP_XL + metrics::SIDE_PANEL_W {
        InventoryLayoutType::Lists
    } else if width_px >= lists_w(1.0) + metrics::GAP_XL + SIDE_MIN_W {
        InventoryLayoutType::OneList
    } else {
        InventoryLayoutType::OneColumn
    }
}

/// The lists a run shows, in switch order: Ship, Target, and Craft unless
/// the run hides it.
pub(crate) fn run_lists(craft: bool) -> Vec<InventoryListType> {
    [
        InventoryListType::Ship,
        InventoryListType::Target,
        InventoryListType::Craft,
    ]
    .into_iter()
    .filter(|list| craft || *list != InventoryListType::Craft)
    .collect()
}

/// Whether `list`'s column shows in the fit `runtime` holds: every listed
/// column in the full fit, else only the switch's.
fn column_shown(
    runtime: &InventoryRuntime,
    lists: &[InventoryListType],
    list: InventoryListType,
) -> bool {
    let listed = lists.contains(&list);
    match runtime.layout {
        InventoryLayoutType::Lists => listed,
        InventoryLayoutType::OneList | InventoryLayoutType::OneColumn => {
            listed && list == runtime.list
        }
    }
}

/// Whether the one-part layout shows the detail in place of every list.
fn detail_alone(runtime: &InventoryRuntime) -> bool {
    runtime.layout == InventoryLayoutType::OneColumn && runtime.detail_shown
}

/// Whether the detail column is on screen: beside the lists, or in place of
/// them in the one-part layout once a pick opened it.
pub(crate) fn detail_on_screen(runtime: &InventoryRuntime) -> bool {
    match runtime.layout {
        InventoryLayoutType::Lists | InventoryLayoutType::OneList => true,
        InventoryLayoutType::OneColumn => detail_alone(runtime),
    }
}

/// Whether `list` is on screen: its column shows and the lists panel is not
/// replaced by the detail.
pub(crate) fn list_on_screen(
    runtime: &InventoryRuntime,
    lists: &[InventoryListType],
    list: InventoryListType,
) -> bool {
    !detail_alone(runtime) && column_shown(runtime, lists, list)
}

/// The switch as the player view reads it: its options while the pane is
/// below the full fit, each with its `Name`; empty in the full fit, where
/// the bar is hidden.
pub(crate) fn switch_options(runtime: &InventoryRuntime) -> Vec<OptionView> {
    let Some(view) = runtime
        .view
        .switch
        .as_ref()
        .filter(|_| runtime.layout != InventoryLayoutType::Lists)
    else {
        return Vec::new();
    };
    view.lists
        .iter()
        .map(|list| OptionView {
            label: list.label().to_string(),
            button: switch_name(*list),
            selected: view.shown == Some(*list),
        })
        .collect()
}

/// The `Name` of the switch's option for `list`: `InventoryList-Ship`.
fn switch_name(list: InventoryListType) -> String {
    format!("{INVENTORY_LIST_PREFIX}{}", list.label())
}

impl InventoryLayoutType {
    /// The layout's word in the player view.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Lists => "lists",
            Self::OneList => "one_list",
            Self::OneColumn => "one_column",
        }
    }
}

/// The page split the fit measures.
#[derive(Component)]
pub(crate) struct InventorySplit;

/// The bar over the page that holds the list switch.
#[derive(Component)]
pub(crate) struct InventorySwitchBar;

/// The panel of the lists.
#[derive(Component)]
pub(crate) struct InventoryListsPanel;

/// One list's column.
#[derive(Component)]
pub(crate) struct InventoryListColumn(pub(crate) InventoryListType);

/// The detail column: the item detail or the Craft panel over the queue.
#[derive(Component)]
pub(crate) struct InventorySideColumn;

/// The boxes of the item detail or the hold summary.
#[derive(Component)]
pub(crate) struct InventoryItemDetail;

/// Spawn a list's column head: its title, then `slot`'s parts. The head
/// wraps in a narrow column, so the select and the verbs stay reachable.
pub(crate) fn spawn_column_head(
    head: &mut ChildSpawnerCommands,
    title: impl Into<String>,
    slot: impl FnOnce(&mut ChildSpawnerCommands),
) {
    head.spawn(Node {
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP),
        row_gap: px(metrics::GAP_S),
        min_height: px(metrics::ROW_H),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|row| {
        row.spawn((
            BlockTitle,
            text(title, TextRole::Heading),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
        slot(row);
    });
}

/// A column head's right slot: it takes the rest of the head's line and
/// wraps its parts under the title when the line is short.
pub(crate) fn head_slot() -> impl Bundle {
    (
        BlockHead,
        Node {
            flex_grow: 1.0,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            row_gap: px(metrics::GAP_S),
            ..default()
        },
    )
}

/// The list switch as built.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SwitchView {
    lists: Vec<InventoryListType>,
    /// The option that reads Selected; `None` while the detail shows alone.
    shown: Option<InventoryListType>,
}

/// Spawn the switch's options.
fn spawn_switch(bar: &mut ChildSpawnerCommands, view: &SwitchView) {
    bar.spawn(segmented_container()).with_children(|seg| {
        for list in view.lists.iter().copied() {
            let mut option = seg.spawn((
                Name::new(switch_name(list)),
                segmented_option_fit(list.label()),
                ButtonCueType::Owned,
            ));
            if view.shown == Some(list) {
                option.insert(Selected);
            }
            option.observe(
                move |_activate: On<Activate>,
                      mut runtime: ResMut<InventoryRuntime>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    if runtime.list != list || runtime.detail_shown {
                        runtime.list = list;
                        runtime.detail_shown = false;
                        play_menu_select(&mut commands, bank.as_deref());
                    }
                },
            );
        }
    });
}

/// The parts the fit shows, hides and sizes.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct FitParts<'w, 's> {
    split: Query<'w, 's, &'static ComputedNode, With<InventorySplit>>,
    bar: Query<'w, 's, (Entity, &'static mut Node), With<InventorySwitchBar>>,
    panel:
        Query<'w, 's, &'static mut Node, (With<InventoryListsPanel>, Without<InventorySwitchBar>)>,
    columns: Query<
        'w,
        's,
        (&'static InventoryListColumn, &'static mut Node),
        (Without<InventoryListsPanel>, Without<InventorySwitchBar>),
    >,
    side: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<InventorySideColumn>,
            Without<InventoryListColumn>,
            Without<InventoryListsPanel>,
            Without<InventorySwitchBar>,
        ),
    >,
    detail: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<InventoryItemDetail>,
            Without<InventorySideColumn>,
            Without<InventoryListColumn>,
            Without<InventoryListsPanel>,
            Without<InventorySwitchBar>,
        ),
    >,
    card: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<CraftCard>,
            Without<InventoryItemDetail>,
            Without<InventorySideColumn>,
            Without<InventoryListColumn>,
            Without<InventoryListsPanel>,
            Without<InventorySwitchBar>,
        ),
    >,
}

/// Set `node`'s display, writing only a change.
fn show(node: &mut Node, shown: bool) {
    let display = if shown { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

/// Fit the pane to the page split's measured width: pick the layout, build
/// the switch, and show and size the lists, the detail column and, in it,
/// the item detail or the Craft panel. An unmeasured split keeps the last
/// layout. A run that hides Craft lists two and offers no Craft option.
pub(crate) fn fit_inventory_pane(
    mut commands: Commands,
    mut runtime: ResMut<InventoryRuntime>,
    features: Option<Res<InterfaceFeatures>>,
    mut parts: FitParts,
) {
    let craft = InterfaceFeatures::shown(features.as_deref(), InterfaceFeatureType::Craft);
    let lists = run_lists(craft);
    if !lists.contains(&runtime.list) {
        runtime.list = InventoryListType::Ship;
    }
    if let Ok(split) = parts.split.single() {
        let width = split.size().x * split.inverse_scale_factor();
        if width > 0.0 {
            let layout = inventory_layout(width, lists.len());
            if runtime.layout != layout {
                runtime.layout = layout;
            }
        }
    }
    let layout = runtime.layout;
    let detail_alone = detail_alone(&runtime);

    for (entity, mut node) in &mut parts.bar {
        show(&mut node, layout != InventoryLayoutType::Lists);
        let view = SwitchView {
            lists: lists.clone(),
            shown: (!detail_alone).then_some(runtime.list),
        };
        if runtime.view.switch.as_ref() != Some(&view) {
            commands.entity(entity).despawn_children();
            commands
                .entity(entity)
                .with_children(|bar| spawn_switch(bar, &view));
            runtime.view.switch = Some(view);
        }
    }
    // Beside one list, the detail column gives way before the list does.
    let list_min_w = if layout == InventoryLayoutType::OneList {
        px(LIST_MIN_W + LIST_PANEL_CHROME_W)
    } else {
        px(0)
    };
    for mut node in &mut parts.panel {
        show(&mut node, !detail_alone);
        if node.min_width != list_min_w {
            node.min_width = list_min_w;
        }
    }
    for (column, mut node) in &mut parts.columns {
        show(&mut node, column_shown(&runtime, &lists, column.0));
    }
    for mut node in &mut parts.side {
        let shown = detail_on_screen(&runtime);
        let (width, grow, shrink, min_width) = match layout {
            InventoryLayoutType::Lists => (
                px(metrics::SIDE_PANEL_W),
                0.0,
                0.0,
                px(metrics::SIDE_PANEL_W),
            ),
            InventoryLayoutType::OneList => (px(metrics::SIDE_PANEL_W), 0.0, 1.0, px(SIDE_MIN_W)),
            InventoryLayoutType::OneColumn => (Val::Auto, 1.0, 1.0, px(0)),
        };
        show(&mut node, shown);
        if node.width != width {
            node.width = width;
        }
        if node.flex_grow != grow {
            node.flex_grow = grow;
        }
        if node.flex_shrink != shrink {
            node.flex_shrink = shrink;
        }
        if node.min_width != min_width {
            node.min_width = min_width;
        }
    }
    let recipe = craft && runtime.picked_recipe().is_some();
    for mut node in &mut parts.detail {
        show(&mut node, !recipe);
    }
    for mut node in &mut parts.card {
        show(&mut node, recipe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lists stand side by side while each gets its minimum beside the
    /// full detail column, one list while it gets its minimum beside the
    /// narrowest detail column, and one part below that; a run without
    /// Craft fits its two lists sooner.
    #[test]
    fn the_layout_steps_from_every_list_to_one_list_to_one_part_as_the_width_falls() {
        use InventoryLayoutType::{Lists, OneColumn, OneList};

        let lists =
            |count: f32| count * LIST_MIN_W + (count - 1.0) * metrics::GAP_XL + LIST_PANEL_CHROME_W;
        let three = lists(3.0) + metrics::GAP_XL + metrics::SIDE_PANEL_W;
        let two = lists(2.0) + metrics::GAP_XL + metrics::SIDE_PANEL_W;
        let one = lists(1.0) + metrics::GAP_XL + SIDE_MIN_W;

        assert_eq!(inventory_layout(1860.0, 3), Lists, "1920 x 1080 at 100 %");
        assert_eq!(inventory_layout(three, 3), Lists);
        assert_eq!(inventory_layout(three - 1.0, 3), OneList);
        assert_eq!(inventory_layout(three - 1.0, 2), Lists);
        assert_eq!(inventory_layout(two - 1.0, 2), OneList);
        assert_eq!(inventory_layout(one, 3), OneList);
        assert_eq!(inventory_layout(one - 1.0, 3), OneColumn);
        assert_eq!(inventory_layout(one - 1.0, 2), OneColumn);
    }
}
