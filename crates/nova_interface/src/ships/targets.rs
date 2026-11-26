//! A trader's Trade targets: its station's KEEP targets, shared by every
//! trader of the station, set from the trader's detail.
//!
//! One row per item the station holds or keeps: Have, the Target field
//! ([`StationLedgerCommand::Keep`] on submit) and what the next run does with
//! it, `Sell` the surplus ([`station_surplus`]) or `Buy` the shortfall
//! ([`keep_shortfall`]). Add item keeps [`KEEP_ADD_COUNT`] of an item the
//! table does not list yet.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ui::prelude::*;
use nova_world_base::prelude::StationLedgerCommand;

use crate::{icons::InterfaceIcons, inventory::category_color};

/// The name of the Trade targets' Add item list.
pub const SHIPS_TARGET_ADD: &str = "ShipsTargetAdd";
/// The name prefix of a Target field; the item id follows.
pub const SHIPS_TARGET_PREFIX: &str = "ShipsTarget-";
/// The first option of the Add item list, shown while nothing is picked.
const ADD_LABEL: &str = "Add item";
/// What Add item keeps of the item it adds.
pub(crate) const KEEP_ADD_COUNT: u32 = 10;
/// The longest target a field takes.
const TARGET_DIGITS: usize = 6;

/// The Trade targets table's columns: the item, what the station has, its
/// target and what the next run does.
const TARGET_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)),
    TableColumn::new("Have", ColumnWidthType::Px(44.0)).end(),
    TableColumn::new("Target", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("Next run", ColumnWidthType::Px(78.0)).end(),
];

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
    /// By item name.
    pub(crate) rows: Vec<TargetRow>,
    /// The items Add item offers, by name.
    pub(crate) addable: Vec<(ItemDesignId, String)>,
}

/// The Trade targets of the station `station` that holds `hold` and keeps
/// `keep`: a row per item it holds or keeps, and every other item to add.
pub(crate) fn targets_view(
    (station, station_name, traders): (GeneratedBodyId, String, usize),
    hold: &ShipInventory,
    keep: &BTreeMap<ItemDesignId, u32>,
    items: &GameItems,
) -> TargetsView {
    let surplus = station_surplus(hold, keep);
    let shortfall = keep_shortfall(hold, keep);
    let count_in = |list: &[(ItemDesignId, u32)], item: &ItemDesignId| {
        list.iter()
            .find(|(each, _)| each == item)
            .map(|(_, count)| *count)
    };
    let mut listed: Vec<ItemDesignId> = hold
        .stacks()
        .map(|(item, _)| item.clone())
        .chain(keep.keys().cloned())
        .collect();
    listed.sort();
    listed.dedup();
    let mut rows: Vec<TargetRow> = listed
        .into_iter()
        .filter_map(|item| {
            let design = items.get(&item)?;
            let next = match (count_in(&surplus, &item), count_in(&shortfall, &item)) {
                (Some(sell), _) => NextRunType::Sell(sell),
                (None, Some(buy)) => NextRunType::Buy(buy),
                (None, None) => NextRunType::Hold,
            };
            Some(TargetRow {
                name: design.name.clone(),
                category: design.category,
                have: hold.count(&item),
                target: keep.get(&item).copied().unwrap_or(0),
                next,
                item,
            })
        })
        .collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    let mut addable: Vec<(ItemDesignId, String)> = items
        .iter()
        .filter(|design| !rows.iter().any(|row| row.item == design.id))
        .map(|design| (design.id.clone(), design.name.clone()))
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

/// Spawn the Trade targets block of `view`.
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
                    });
                }
            });
        if view.addable.is_empty() {
            return;
        }
        let mut options = vec![ADD_LABEL.to_string()];
        options.extend(view.addable.iter().map(|(_, name)| name.clone()));
        let picks: Vec<ItemDesignId> = view.addable.iter().map(|(id, _)| id.clone()).collect();
        let station = view.station.clone();
        block
            .spawn(control_row(JustifyContent::FlexStart))
            .with_children(|row| {
                row.spawn((
                    Name::new(SHIPS_TARGET_ADD),
                    select(options, 0, MENU_POPUP_Z),
                    ButtonCueType::Owned,
                ))
                .entry::<Node>()
                .and_modify(|mut node| node.flex_grow = 1.0)
                .entity()
                .observe(
                    move |change: On<SelectChanged>,
                          mut writer: MessageWriter<StationLedgerCommand>| {
                        let Some(item) = change.chosen.checked_sub(1).and_then(|at| picks.get(at))
                        else {
                            return;
                        };
                        writer.write(StationLedgerCommand::Keep {
                            station: station.clone(),
                            item: item.clone(),
                            count: KEEP_ADD_COUNT,
                        });
                    },
                );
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
            price_lot: 1,
            ask_cr: 16,
            bid_cr: 12,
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
            [(ItemDesignId::from("Copper"), "Copper".to_string())]
        );
    }

    #[test]
    fn an_item_held_with_no_target_sells_whole() {
        let items = items();
        let hold = ShipInventory::new(&items, 100_000, [("Copper".into(), 7)]);
        let view = targets_view(
            (home(), "Home".to_string(), 1),
            &hold,
            &BTreeMap::new(),
            &items,
        );
        assert_eq!(view.rows[0].target, 0);
        assert_eq!(view.rows[0].next, NextRunType::Sell(7));
    }
}
