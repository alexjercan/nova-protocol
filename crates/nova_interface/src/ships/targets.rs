//! A trader's Trade targets: its station's target list, shared by every
//! trader of the station, set from the trader's detail.
//!
//! The station's traders trade only the items on the list
//! ([`TradeKeepType::Listed`]); an item off it is ignored, never sold or
//! bought. One row per item on the list: Have, the Target field
//! ([`StationLedgerCommand::Keep`] on submit), what the next run does with
//! it, `Sell` the surplus or `Buy` the shortfall ([`keep_shortfall`]), and
//! Remove ([`StationLedgerCommand::Ignore`]), which takes it off. Add item is
//! a table of the items off the list; a click on a row puts its item on the
//! list at [`KEEP_ADD_COUNT`].

use std::collections::BTreeMap;

use bevy::{picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ui::prelude::*;
use nova_world_base::prelude::StationLedgerCommand;

use super::ShipsScroll;
use crate::{icons::InterfaceIcons, inventory::category_color};

/// The name of the Trade targets' Add item table.
pub const SHIPS_TARGET_ADD: &str = "ShipsTargetAdd";
/// The name prefix of a row of the Add item table; the item id follows.
pub const SHIPS_TARGET_ADD_ROW_PREFIX: &str = "ShipsTargetAddRow-";
/// The name prefix of a Target field; the item id follows.
pub const SHIPS_TARGET_PREFIX: &str = "ShipsTarget-";
/// The name prefix of a row's Remove; the item id follows.
pub const SHIPS_TARGET_REMOVE_PREFIX: &str = "ShipsTargetRemove-";
/// What Add item keeps of the item it adds.
pub(crate) const KEEP_ADD_COUNT: u32 = 10;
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

/// The Add item table's column: the item.
const ADD_COLUMNS: &[TableColumn] = &[TableColumn::new("Item", ColumnWidthType::Share(1.0))];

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
    pub(crate) station_name: String,
    /// The station's ships on a Trade run.
    pub(crate) traders: usize,
    /// The items on the list, by item name.
    pub(crate) rows: Vec<TargetRow>,
    /// The items off the list, which Add item offers, by name, each with its
    /// category.
    pub(crate) addable: Vec<(ItemDesignId, String, ItemCategoryType)>,
}

/// The Trade targets of the station `station` that holds `hold` and keeps
/// the list `keep`: a row per item on it, and every other item to add.
pub(crate) fn targets_view(
    (station, station_name, traders): (GeneratedBodyId, String, usize),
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
        station_name,
        traders,
        rows,
        addable,
    }
}

/// A Target field: the station and the item its submit keeps.
#[derive(Component, Clone, Debug)]
pub(crate) struct TargetField {
    station: GeneratedBodyId,
    item: ItemDesignId,
}

/// Spawn the Trade targets block of `view`, then its Add item block while
/// any item is off the list.
pub(crate) fn spawn_targets(
    panel: &mut ChildSpawnerCommands,
    view: &TargetsView,
    icons: &InterfaceIcons,
) {
    panel.spawn(block()).with_children(|block| {
        let traders = match view.traders {
            1 => "1 trader".to_string(),
            count => format!("{count} traders"),
        };
        block.spawn(block_header(
            "Trade targets",
            format!("{}, {traders}", view.station_name),
        ));
        block
            .spawn(data_table(TARGET_COLUMNS, None))
            .with_children(|table| {
                let cols = TARGET_COLUMNS;
                for row in &view.rows {
                    table.spawn(table_row()).with_children(|cells| {
                        cells.spawn(table_cell(&cols[0])).with_children(|cell| {
                            cell.spawn(cell_icon(
                                icons.category(row.category),
                                category_color(row.category),
                            ));
                            cell.spawn(cell_text(row.name.clone(), CellInkType::Body));
                        });
                        cells
                            .spawn(table_cell(&cols[1]))
                            .with_child(cell_text(row.have.to_string(), CellInkType::Body));
                        cells.spawn(table_cell(&cols[2])).with_child((
                            Name::new(format!("{SHIPS_TARGET_PREFIX}{}", row.item)),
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
                                Name::new(format!("{SHIPS_TARGET_REMOVE_PREFIX}{}", row.item)),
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
            });
    });
    if view.addable.is_empty() {
        return;
    }
    // At most half the detail, then the list scrolls inside, as the Craft
    // progress panel and the Research Queue overlay do: a long catalogue
    // never pushes the ship's verbs under it. The list is a ShipsScroll, so
    // once it overflows it takes the wheel over it from the detail
    // (`scroll_ships_pane`).
    panel
        .spawn(block())
        .entry::<Node>()
        .and_modify(|mut node| node.max_height = percent(50))
        .entity()
        .with_children(|block| {
            block.spawn(block_header("Add item", ""));
            block
                .spawn((
                    ShipsScroll,
                    Node {
                        flex_direction: FlexDirection::Column,
                        min_height: px(0),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollPosition::default(),
                    Hovered::default(),
                ))
                .with_children(|scroll| {
                    scroll
                        .spawn((Name::new(SHIPS_TARGET_ADD), data_table(ADD_COLUMNS, None)))
                        .with_children(|table| {
                            for (item, name, category) in &view.addable {
                                let keep = StationLedgerCommand::Keep {
                                    station: view.station.clone(),
                                    item: item.clone(),
                                    count: KEEP_ADD_COUNT,
                                };
                                table
                                    .spawn((
                                        Name::new(format!("{SHIPS_TARGET_ADD_ROW_PREFIX}{item}")),
                                        table_row(),
                                    ))
                                    .with_children(|cells| {
                                        cells.spawn(table_cell(&ADD_COLUMNS[0])).with_children(
                                            |cell| {
                                                cell.spawn(cell_icon(
                                                    icons.category(*category),
                                                    category_color(*category),
                                                ));
                                                cell.spawn(cell_text(
                                                    name.clone(),
                                                    CellInkType::Body,
                                                ));
                                            },
                                        );
                                    })
                                    .observe(
                                        move |_activate: On<Activate>,
                                              mut writer: MessageWriter<StationLedgerCommand>| {
                                            writer.write(keep.clone());
                                        },
                                    );
                            }
                        });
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

#[cfg(test)]
mod tests {
    use nova_events::prelude::SectorCoord;

    use super::*;

    fn home() -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "home_station", 0)
    }

    fn items() -> GameItems {
        let design = |id: &str, name: &str| ItemDesign {
            id: id.into(),
            name: name.into(),
            about: String::new(),
            category: ItemCategoryType::Raw,
            mass_g: 1_000,
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr: 16,
                bid_cr: 12,
            },
        };
        GameItems::new([
            design("IronOre", "Iron ore"),
            design("Ice", "Ice"),
            design("Fuel", "Fuel"),
            design("Copper", "Copper"),
        ])
    }

    #[test]
    fn a_trader_sells_over_its_target_buys_under_it_and_holds_at_it() {
        let items = items();
        let hold = ShipInventory::new(
            &items,
            100_000,
            [
                ("IronOre".into(), 13),
                ("Ice".into(), 4),
                ("Fuel".into(), 5),
            ],
        );
        let keep = BTreeMap::from([
            (ItemDesignId::from("IronOre"), 10),
            (ItemDesignId::from("Ice"), 40),
            (ItemDesignId::from("Fuel"), 5),
        ]);
        let view = targets_view((home(), "Home".to_string(), 1), &hold, &keep, &items);
        let rows: Vec<(&str, u32, u32, String)> = view
            .rows
            .iter()
            .map(|row| (row.name.as_str(), row.have, row.target, row.next.text()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Fuel", 5, 5, "-".to_string()),
                ("Ice", 4, 40, "Buy 36".to_string()),
                ("Iron ore", 13, 10, "Sell 3".to_string()),
            ]
        );
        assert_eq!(
            view.addable,
            [(
                ItemDesignId::from("Copper"),
                "Copper".to_string(),
                ItemCategoryType::Raw
            )]
        );
    }

    #[test]
    fn a_zero_target_sells_whole_and_an_item_off_the_list_is_no_row() {
        let items = items();
        let hold = ShipInventory::new(&items, 100_000, [("Copper".into(), 7), ("Ice".into(), 3)]);
        let keep = BTreeMap::from([(ItemDesignId::from("Copper"), 0)]);
        let view = targets_view((home(), "Home".to_string(), 1), &hold, &keep, &items);
        let rows: Vec<(&str, u32, NextRunType)> = view
            .rows
            .iter()
            .map(|row| (row.name.as_str(), row.target, row.next))
            .collect();
        assert_eq!(rows, [("Copper", 0, NextRunType::Sell(7))]);
        let addable: Vec<&str> = view
            .addable
            .iter()
            .map(|(_, name, _)| name.as_str())
            .collect();
        assert_eq!(
            addable,
            ["Fuel", "Ice", "Iron ore"],
            "held Ice is off the list: Add item offers it"
        );
    }

    /// A row's Remove asks the station to ignore its item; Add item asks it
    /// to keep a picked item off the list again.
    #[test]
    fn remove_takes_an_item_off_the_list_and_add_item_puts_one_back() {
        let mut app = App::new();
        app.add_message::<StationLedgerCommand>();
        let items = items();
        let hold = ShipInventory::new(&items, 100_000, [("Ice".into(), 4)]);
        let keep = BTreeMap::from([
            (ItemDesignId::from("IronOre"), 10),
            (ItemDesignId::from("Ice"), 40),
        ]);
        let view = targets_view((home(), "Home".to_string(), 1), &hold, &keep, &items);
        assert_eq!(
            view.addable,
            [
                (
                    ItemDesignId::from("Copper"),
                    "Copper".to_string(),
                    ItemCategoryType::Raw,
                ),
                (
                    ItemDesignId::from("Fuel"),
                    "Fuel".to_string(),
                    ItemCategoryType::Raw,
                ),
            ]
        );
        let panel = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .commands()
            .entity(panel)
            .with_children(|panel| spawn_targets(panel, &view, &InterfaceIcons::blank()));
        app.world_mut().flush();
        let named = |world: &mut World, name: &str| {
            world
                .query::<(Entity, &Name)>()
                .iter(world)
                .find(|(_, each)| each.as_str() == name)
                .map(|(entity, _)| entity)
                .unwrap_or_else(|| panic!("no '{name}'"))
        };

        let remove = named(app.world_mut(), &format!("{SHIPS_TARGET_REMOVE_PREFIX}Ice"));
        app.world_mut().trigger(Activate { entity: remove });
        let add = named(
            app.world_mut(),
            &format!("{SHIPS_TARGET_ADD_ROW_PREFIX}Fuel"),
        );
        app.world_mut().trigger(Activate { entity: add });

        let messages = app.world().resource::<Messages<StationLedgerCommand>>();
        let sent: Vec<StationLedgerCommand> =
            messages.iter_current_update_messages().cloned().collect();
        assert_eq!(
            sent,
            [
                StationLedgerCommand::Ignore {
                    station: home(),
                    item: "Ice".into(),
                },
                StationLedgerCommand::Keep {
                    station: home(),
                    item: "Fuel".into(),
                    count: KEEP_ADD_COUNT,
                },
            ]
        );
    }
}
