//! The Production pane's detail panel: the picked slot's head, its station
//! and slot, the recipe select with Stop above the slot's recipe card, and
//! Open in.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

use super::{SlotDetail, SlotKey, SlotRun};
use crate::{
    craft::CraftRuntime,
    icons::InterfaceIcons,
    inventory::{category_color, InventoryRuntime},
    pane::{gated_verb, InterfacePaneType},
    stations::{StationPickType, StationsRuntime},
};

/// The name of the detail's recipe select.
pub const PRODUCTION_RECIPE: &str = "ProductionRecipe";
/// The name of the detail's Stop.
pub const PRODUCTION_STOP: &str = "ProductionStop";
/// The name of the Open in Station row's verb.
pub const PRODUCTION_OPEN_STATIONS: &str = "ProductionOpenStations";
/// The name of the Open in Stock row's verb.
pub const PRODUCTION_OPEN_INVENTORY: &str = "ProductionOpenInventory";

/// The recipe select's first option on an empty slot: it picks nothing.
const PICK_RECIPE: &str = "Pick recipe";

/// The word an empty slot's head and row read.
pub(crate) const EMPTY: &str = "Empty";

/// The Open in rows' columns: what, how many, the verb.
const OPEN_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(110.0)).end(),
];

/// The over and under words of a recipe arrow for `run`: the time left
/// over `of` the batch while it runs, else the batch time alone.
pub(crate) fn arrow_words(run: &SlotRun) -> (String, String) {
    let duration = run.duration_secs.unwrap_or(0.0);
    match run.left_secs {
        Some(left) => (format!("{left} s"), format!("of {} s", secs(duration))),
        None => (format!("{} s", secs(duration)), String::new()),
    }
}

/// A duration as the card writes it: whole seconds.
fn secs(duration: f32) -> u32 {
    duration.round().max(0.0) as u32
}

/// Spawn the detail of `view` into the panel, its card at `run`.
pub(crate) fn spawn_detail(
    panel: &mut ChildSpawnerCommands,
    view: &SlotDetail,
    run: &SlotRun,
    icons: &InterfaceIcons,
) {
    let row = &view.row;
    let name = row
        .recipe
        .as_ref()
        .map_or(EMPTY, |recipe| recipe.name.as_str());
    panel.spawn(detail_head(name, "")).with_children(|head| {
        head.spawn(tag(&row.station, UiColorType::Nav));
        head.spawn(detail_sub(format!("Slot {}", row.key.slot + 1)));
        head.spawn(state_chip(row.state.word(), row.state.chip()));
    });
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|kv| {
            if view.range.is_empty() {
                spawn_kv(kv, "Station", text(row.station.clone(), TextRole::Value));
            } else {
                spawn_kv(kv, "Station", value_unit(row.station.clone(), &view.range));
            }
            spawn_kv(
                kv,
                "Slot",
                value_unit(
                    (row.key.slot + 1).to_string(),
                    &format!("/ {}", view.slots.1),
                ),
            );
        });
    spawn_recipe(panel, view, run, icons);
    spawn_open_in(panel, view);
}

/// Recipe: the select and Stop in one row, then the slot's recipe card.
fn spawn_recipe(
    panel: &mut ChildSpawnerCommands,
    view: &SlotDetail,
    run: &SlotRun,
    icons: &InterfaceIcons,
) {
    let key = view.row.key.clone();
    let current = view.row.recipe.as_ref().map(|recipe| recipe.id.clone());
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Recipe", ""));
        block
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|line| {
                let mut options = Vec::new();
                let mut picks: Vec<Option<RecipeDesignId>> = Vec::new();
                let mut dimmed = Vec::new();
                if current.is_none() {
                    options.push(PICK_RECIPE.to_string());
                    picks.push(None);
                    dimmed.push(None);
                }
                for (id, label, locked) in &view.recipes {
                    options.push(label.clone());
                    picks.push(Some(id.clone()));
                    dimmed.push(locked.map(|tier| tier.tag().to_string()));
                }
                let chosen = picks
                    .iter()
                    .position(|pick| pick.is_some() && *pick == current)
                    .unwrap_or(0);
                let select_key = key.clone();
                line.spawn((
                    Name::new(PRODUCTION_RECIPE),
                    select(options, chosen, MENU_POPUP_Z),
                    SelectDimmed(dimmed),
                ))
                .entry::<Node>()
                .and_modify(|mut node| node.flex_grow = 1.0)
                .entity()
                .observe(
                    move |change: On<SelectChanged>,
                          mut writer: MessageWriter<StationLedgerCommand>| {
                        if let Some(Some(recipe)) = picks.get(change.chosen) {
                            writer.write(make(&select_key, Some(recipe.clone())));
                        }
                    },
                );
                let gate = if current.is_some() {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                };
                gated_verb(
                    line,
                    PRODUCTION_STOP.to_string(),
                    ButtonSpec::control("Stop"),
                    gate,
                )
                .observe(
                    move |_activate: On<Activate>,
                          mut writer: MessageWriter<StationLedgerCommand>| {
                        writer.write(make(&key, None));
                    },
                );
            });
        let Some((out, category, count)) = &view.makes else {
            return;
        };
        let (over, under) = arrow_words(run);
        block.spawn(recipe_card(RecipeSpec {
            needs: view
                .needs
                .iter()
                .map(|need| RecipeNeed {
                    name: need.name.clone(),
                    icon: icons.category(need.category),
                    tone: category_color(need.category),
                    need: need.need,
                    have: Some(need.have),
                })
                .collect(),
            over,
            under,
            progress: run.left_secs.map(|_| run.progress),
            out_label: "Makes",
            outs: vec![RecipeOut::make(
                out,
                icons.category(*category),
                category_color(*category),
                *count,
            )],
        }));
    });
}

/// The Make that sets slot `key` to `recipe`.
fn make(key: &SlotKey, recipe: Option<RecipeDesignId>) -> StationLedgerCommand {
    StationLedgerCommand::Make {
        station: key.station.clone(),
        slot: key.slot,
        recipe,
    }
}

/// Open in: the station on the Stations page, its stock in Inventory: the
/// partner table while docked there, read only otherwise.
fn spawn_open_in(panel: &mut ChildSpawnerCommands, view: &SlotDetail) {
    let station = view.row.key.station.clone();
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Open in", ""));
        let cols = OPEN_COLUMNS;
        block.spawn(table_row()).with_children(|cells| {
            cells
                .spawn(table_cell(&cols[0]))
                .with_child(cell_text("Station", CellInkType::Body));
            cells
                .spawn(table_cell(&cols[1]))
                .with_child(cell_text("-", CellInkType::Dim));
            cells.spawn(table_cell(&cols[2])).with_children(|cell| {
                gated_verb(
                    cell,
                    PRODUCTION_OPEN_STATIONS.to_string(),
                    ButtonSpec::row("Stations"),
                    VerbGate::Ready,
                )
                .observe(
                    move |_activate: On<Activate>,
                          mut stations: ResMut<StationsRuntime>,
                          mut pane: ResMut<InterfacePaneType>| {
                        stations.picked = Some(StationPickType::Owned(station.clone()));
                        *pane = InterfacePaneType::Stations;
                    },
                );
            });
        });
        block.spawn(table_row()).with_children(|cells| {
            cells
                .spawn(table_cell(&cols[0]))
                .with_child(cell_text("Stock", CellInkType::Body));
            cells
                .spawn(table_cell(&cols[1]))
                .with_child(cell_text(view.stock.to_string(), CellInkType::Body));
            cells.spawn(table_cell(&cols[2])).with_children(|cell| {
                let station = view.row.key.station.clone();
                gated_verb(
                    cell,
                    PRODUCTION_OPEN_INVENTORY.to_string(),
                    ButtonSpec::row("Inventory"),
                    VerbGate::Ready,
                )
                .observe(
                    move |_activate: On<Activate>,
                          mut inventory: ResMut<InventoryRuntime>,
                          mut craft: ResMut<CraftRuntime>,
                          mut pane: ResMut<InterfacePaneType>| {
                        inventory.show_station(station.clone());
                        craft.close();
                        *pane = InterfacePaneType::Inventory;
                    },
                );
            });
        });
    });
}
