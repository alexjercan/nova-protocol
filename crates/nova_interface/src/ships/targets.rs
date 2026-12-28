//! A trader's Trade targets: its station's target list, shared by every
//! trader of the station, set from the trader's detail. A station's list
//! starts empty.
//!
//! The station's traders trade only the items on the list
//! ([`TradeKeepType::Listed`]); an item off it is ignored, never sold or
//! bought. One row per item on the list: Have, the Target field
//! ([`StationLedgerCommand::Keep`] on submit), what the next run does with
//! it, `Sell` the surplus or `Buy` the shortfall ([`keep_shortfall`]), and
//! Remove ([`StationLedgerCommand::Ignore`]), which takes it off. The last
//! row is Add item: the shared list editor's search of the items off the
//! list, each row the item's category icon and name, at most ten rows tall
//! with its rows scrolling, whose pick puts its item on the list at
//! [`KEEP_ADD_COUNT`].

use std::collections::BTreeMap;

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ui::prelude::*;
use nova_world_base::prelude::StationLedgerCommand;

use crate::icons::InterfaceIcons;

/// The name of the Trade targets table.
pub const SHIPS_TARGETS: &str = "ShipsTargets";
/// The name of the Trade targets' Add item, the table's last row.
pub const SHIPS_TARGET_ADD: &str = "ShipsTargetAdd";
/// The name prefix of a Target field; the item id follows.
pub const SHIPS_TARGET_PREFIX: &str = "ShipsTarget-";
/// The name prefix of a row's Remove; the item id follows.
pub const SHIPS_TARGET_REMOVE_PREFIX: &str = "ShipsTargetRemove-";
/// What Add item keeps of the item it adds.
pub const KEEP_ADD_COUNT: u32 = 10;
/// The longest target a field takes.
const TARGET_DIGITS: usize = 6;

/// The Trade targets table's columns: the item, what the station has, its
/// target, what the next run does and its Remove.
const TARGET_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)),
    TableColumn::new("Have", ColumnWidthType::Px(44.0)).end(),
    TableColumn::new("Target", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("Next run", ColumnWidthType::Px(78.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(ICON_BUTTON_PX)).end(),
];

/// Why Add item offers nothing: its one greyed row.
const NOTHING_TO_ADD: &str = "Every item is on the list";

/// What a trader's next run does with one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NextRunType {
    /// Sells this many: the station has more than its target.
    Sell(u32),
    /// Buys this many: the station has less than its target.
    Buy(u32),
    /// Leaves it: the station has its target.
    Hold,
}

impl NextRunType {
    /// The Next run cell's ink: a run that leaves the item reads dim.
    pub(crate) fn ink(self) -> CellInkType {
        match self {
            Self::Sell(_) | Self::Buy(_) => CellInkType::Body,
            Self::Hold => CellInkType::Dim,
        }
    }

    /// The Next run cell: `Sell 3`, `Buy 36`, `-`.
    pub(crate) fn text(self) -> String {
        match self {
            Self::Sell(count) => format!("Sell {count}"),
            Self::Buy(count) => format!("Buy {count}"),
            Self::Hold => "-".to_string(),
        }
    }
}

/// One item of the Trade targets.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TargetRow {
    pub(crate) item: ItemDesignId,
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
    pub(crate) have: u32,
    pub(crate) target: u32,
    pub(crate) next: NextRunType,
}

/// A station's Trade targets as a trader's detail shows them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TargetsView {
    pub(crate) station: GeneratedBodyId,
    /// The items on the list, by item name.
    pub(crate) rows: Vec<TargetRow>,
    /// The items off the list, which Add item offers, by name.
    pub(crate) addable: Vec<(ItemDesignId, String, ItemCategoryType)>,
}

/// The Trade targets of the station `station` that holds `hold` and keeps
/// the list `keep`: a row per item on it, and every other item to add.
pub(crate) fn targets_view(
    station: GeneratedBodyId,
    hold: &ShipInventory,
    keep: &BTreeMap<ItemDesignId, u32>,
    items: &GameItems,
) -> TargetsView {
    let surplus = TradeKeepType::Listed(keep).surplus(hold);
    let shortfall = keep_shortfall(hold, keep);
    let count_in = |list: &[(ItemDesignId, u32)], item: &ItemDesignId| {
        list.iter()
            .find(|(each, _)| each == item)
            .map(|(_, count)| *count)
    };
    let mut rows: Vec<TargetRow> = keep
        .iter()
        .filter_map(|(item, target)| {
            let design = items.get(item)?;
            let item = item.clone();
            let next = match (count_in(&surplus, &item), count_in(&shortfall, &item)) {
                (Some(sell), _) => NextRunType::Sell(sell),
                (None, Some(buy)) => NextRunType::Buy(buy),
                (None, None) => NextRunType::Hold,
            };
            Some(TargetRow {
                name: design.name.clone(),
                category: design.category,
                have: hold.count(&item),
                target: *target,
                next,
                item,
            })
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    let mut addable: Vec<(ItemDesignId, String, ItemCategoryType)> = items
        .iter()
        .filter(|design| !keep.contains_key(&design.id))
        .map(|design| (design.id.clone(), design.name.clone(), design.category))
        .collect();
    addable.sort_by(|a, b| a.1.cmp(&b.1));
    TargetsView {
        station,
        rows,
        addable,
    }
}

/// The `Name` of the Target field of `item`.
pub(crate) fn target_field_name(item: &ItemDesignId) -> String {
    format!("{SHIPS_TARGET_PREFIX}{item}")
}

/// The `Name` of the Remove of `item`.
pub(crate) fn target_remove_name(item: &ItemDesignId) -> String {
    format!("{SHIPS_TARGET_REMOVE_PREFIX}{item}")
}

/// A Target field: the station and the item its submit keeps.
#[derive(Component, Clone, Debug)]
pub(crate) struct TargetField {
    station: GeneratedBodyId,
    item: ItemDesignId,
}

/// Spawn the Trade targets block of `view`: a row per item on the list,
/// then Add item.
pub(crate) fn spawn_targets(
    panel: &mut ChildSpawnerCommands,
    view: &TargetsView,
    icons: &InterfaceIcons,
) {
    let choices = view
        .addable
        .iter()
        .map(|(item, name, category)| {
            ListChoice::new(item.to_string(), name.clone())
                .icon(icons.item_categories.icon(*category), category.tone())
        })
        .collect();
    let station = view.station.clone();
    panel.spawn(block()).with_children(|block| {
        block
            .spawn((
                Name::new(SHIPS_TARGETS),
                data_table(TARGET_COLUMNS, None),
                ListEditor {
                    choices,
                    empty_reason: NOTHING_TO_ADD.to_string(),
                    z: MENU_POPUP_Z,
                    height: CascadeHeightType::Capped,
                },
            ))
            .observe(
                move |added: On<ListEntryAdded>,
                      mut writer: MessageWriter<StationLedgerCommand>| {
                    writer.write(StationLedgerCommand::Keep {
                        station: station.clone(),
                        item: ItemDesignId::from(added.id.as_str()),
                        count: KEEP_ADD_COUNT,
                    });
                },
            )
            .with_children(|table| {
                let cols = TARGET_COLUMNS;
                for row in &view.rows {
                    table.spawn(table_row()).with_children(|cells| {
                        cells.spawn(table_cell(&cols[0])).with_children(|cell| {
                            cell.spawn(cell_icon(
                                icons.item_categories.icon(row.category),
                                row.category.tone(),
                            ));
                            cell.spawn(cell_text(row.name.clone(), CellInkType::Body));
                        });
                        cells
                            .spawn(table_cell(&cols[1]))
                            .with_child(cell_text(row.have.to_string(), CellInkType::Body));
                        cells.spawn(table_cell(&cols[2])).with_child((
                            Name::new(target_field_name(&row.item)),
                            text_field(
                                TextFieldSpec::new(row.target.to_string())
                                    .tool()
                                    .amount()
                                    .max_chars(TARGET_DIGITS),
                            ),
                            TargetField {
                                station: view.station.clone(),
                                item: row.item.clone(),
                            },
                        ));
                        cells
                            .spawn(table_cell(&cols[3]))
                            .with_child(cell_text(row.next.text(), row.next.ink()));
                        let ignore = StationLedgerCommand::Ignore {
                            station: view.station.clone(),
                            item: row.item.clone(),
                        };
                        cells.spawn(table_cell(&cols[4])).with_children(|cell| {
                            cell.spawn((
                                Name::new(target_remove_name(&row.item)),
                                icon_button(IconButtonType::Dismiss, CLOSE_GLYPH, "Remove"),
                            ))
                            .observe(
                                move |_activate: On<Activate>,
                                      mut writer: MessageWriter<StationLedgerCommand>| {
                                    writer.write(ignore.clone());
                                },
                            );
                        });
                    });
                }
                let list = table.target_entity();
                table.spawn((Name::new(SHIPS_TARGET_ADD), list_add(list, "Add item")));
            });
    });
}

/// Keep what a submitted Target field holds. An empty field keeps none.
pub(crate) fn submit_trade_targets(
    mut submitted: MessageReader<TextFieldSubmitted>,
    q_field: Query<&TargetField>,
    mut writer: MessageWriter<StationLedgerCommand>,
) {
    for submit in submitted.read() {
        let Ok(field) = q_field.get(submit.entity) else {
            continue;
        };
        let count = if submit.value.is_empty() {
            0
        } else {
            match submit.value.parse::<u32>() {
                Ok(count) => count,
                Err(_) => {
                    warn!(
                        "ships pane: target '{}' for {} is no whole count",
                        submit.value, field.item
                    );
                    continue;
                }
            }
        };
        writer.write(StationLedgerCommand::Keep {
            station: field.station.clone(),
            item: field.item.clone(),
            count,
        });
    }
}

/// A Target field holds the focus: the detail keeps its parts while the
/// player types.
pub(crate) type TypingTarget<'w, 's> =
    Query<'w, 's, (), (With<TargetField>, With<TextFieldFocused>)>;
