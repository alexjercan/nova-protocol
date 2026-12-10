//! The Stations pane's detail panel: an owned station's hub, or the docked
//! station the player does not own, and their verbs.

use bevy::{prelude::*, ui::InteractionDisabled, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::{HullRenameTargetType, StationLedgerCommand};

use super::{
    stance_tag, CreditPicker, DetailView, DockedView, OwnedView, StationsRuntime, StockRow,
};
use crate::{
    deals::{
        on_station_buy_button, ShipSwitchCommand, BUY_BOX_PX, STATION_BUY_BUTTON,
        STATION_BUY_CANCEL_BUTTON,
    },
    icons::InterfaceIcons,
    inventory::category_color,
    map::{MapChartMarkType, MapRuntime},
    pane::{gated_verb, InterfacePaneType},
    production::{ProductionRuntime, SlotStateType},
    rename::{rename_title, RenamePlaceType},
    research::{percent_text, stat_word},
    ships::{mass_text, raise, tonnes, ShipJobFilterType, ShipsRuntime},
};

/// The name prefix of the Credits amount row's parts.
pub const STATIONS_CREDITS: &str = "StationsCredits";
/// The name of the Credits In.
pub const STATIONS_IN: &str = "StationsIn";
/// The name of the Credits Out.
pub const STATIONS_OUT: &str = "StationsOut";
/// The name of the Production block's Show in Production.
pub const STATIONS_SHOW_PRODUCTION: &str = "StationsShowProduction";
/// The name of the Production table's `+` row, which buys the next slot.
pub const STATIONS_BUY_SLOT: &str = "StationsBuySlot";
/// The name of the Inventory block's Show in Inventory.
pub const STATIONS_SHOW_INVENTORY: &str = "StationsShowInventory";
/// The name of the Ships block's Show in Ships.
pub const STATIONS_SHOW_SHIPS: &str = "StationsShowShips";
/// The name of the head's Show on map.
pub const STATIONS_SHOW_ON_MAP: &str = "StationsShowOnMap";
/// The name of the head's Switch to the station's helm.
pub const STATIONS_SWITCH: &str = "StationsSwitch";

/// The width of a Credits amount field: a balance runs to eight figures.
const CREDITS_FIELD_W: f32 = 96.0;

/// The width of the Inventory block's fill bar.
const FILL_BAR_W: f32 = 90.0;

/// The width of the head's name, and of its field while open: a longer
/// name ends in an ellipsis.
const HEAD_NAME_W: f32 = 320.0;

/// The Production rows' columns: slot, recipe, state, a Blocked slot's
/// cause. The `+` row puts the next slot's price in State.
const PRODUCTION_COLUMNS: &[TableColumn] = &[
    TableColumn::new("#", ColumnWidthType::Px(22.0)),
    TableColumn::new("Recipe", ColumnWidthType::Share(1.0)),
    TableColumn::new("State", ColumnWidthType::Px(90.0)),
    TableColumn::new("", ColumnWidthType::Px(110.0)),
];

/// The Ships rows' columns: ship, state, fee per run.
const SHIP_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Ship", ColumnWidthType::Share(1.0)),
    TableColumn::new("State", ColumnWidthType::Px(110.0)),
    TableColumn::new("Fee", ColumnWidthType::Px(84.0)).end(),
];

/// The Inventory summary's columns.
const STOCK_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)),
    TableColumn::new("Have", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("Weight", ColumnWidthType::Px(84.0)).end(),
];

/// Marks the Credits amount row.
#[derive(Component)]
pub(crate) struct CreditsRow;

/// Marks the Credits head's station balance, red while it is short.
#[derive(Component)]
pub(crate) struct CreditsStationFigure;

/// Marks the Credits head's player balance, red while it is short.
#[derive(Component)]
pub(crate) struct CreditsPlayerFigure;

/// Marks a Credits verb: In (true) or Out (false).
#[derive(Component)]
pub(crate) struct CreditsVerb(bool);

/// Spawn the detail of `view` into the panel, the Credits amount at
/// `amount`.
pub(crate) fn spawn_detail(
    panel: &mut ChildSpawnerCommands,
    view: &DetailView,
    amount: u32,
    icons: &InterfaceIcons,
) {
    match view {
        DetailView::Empty => {}
        DetailView::Owned(owned) => spawn_owned(panel, owned, amount, icons),
        DetailView::Docked(docked) => spawn_docked(panel, docked),
    }
}

/// The press cue of a verb whose action reports no result: the interface
/// click. [`gated_verb`] leaves the cue to the handler.
type Click<'w, 's> = (Option<Res<'w, SoundBank<UiSfx>>>, Commands<'w, 's>);

/// Play the interface click of a [`Click`].
fn click((bank, mut commands): Click) {
    play_menu_select(&mut commands, bank.as_deref());
}

/// Switch to `pane`, with a click, when the button is activated.
fn open_pane(
    pane: InterfacePaneType,
) -> impl FnMut(On<Activate>, ResMut<InterfacePaneType>, Click) {
    move |_activate, mut shown, cue| {
        *shown = pane;
        click(cue);
    }
}

/// An owned station's hub: the head, then Credits, Production, Inventory
/// and Ships.
fn spawn_owned(
    panel: &mut ChildSpawnerCommands,
    view: &OwnedView,
    amount: u32,
    icons: &InterfaceIcons,
) {
    spawn_owned_head(panel, view);
    spawn_credits(panel, view, amount);
    spawn_production(panel, view, icons);
    spawn_inventory(panel, view, icons);
    spawn_ships(panel, view);
}

/// The head: the name with its pen, bounded and cut with an ellipsis, then
/// Show on map at the right end, which opens the Map's Sectors view on the
/// station's mark, with Switch beside it while the station may take the
/// control.
fn spawn_owned_head(panel: &mut ChildSpawnerCommands, view: &OwnedView) {
    let station = view.id.clone();
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: px(metrics::GAP),
                min_height: px(metrics::CONTROL_H),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|head| {
            // A set width, not a cap: the open title hides the name, and a
            // field in a cell sized to its content folds to one word.
            head.spawn((
                Node {
                    width: px(HEAD_NAME_W),
                    min_width: px(0),
                    flex_shrink: 1.0,
                    flex_direction: FlexDirection::Column,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_child(rename_title(
                HullRenameTargetType::Body(station.clone()),
                &view.name,
                RenamePlaceType::Stations,
            ));
            // One group, so Switch stays beside Show on map wherever the
            // head puts it.
            head.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(metrics::GAP),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|verbs| {
                gated_verb(
                    verbs,
                    STATIONS_SHOW_ON_MAP.to_string(),
                    ButtonSpec::row("Show on map"),
                    VerbGate::Ready,
                )
                .observe(
                    move |_activate: On<Activate>,
                          mut map: ResMut<MapRuntime>,
                          mut pane: ResMut<InterfacePaneType>,
                          cue: Click| {
                        map.chart_show = Some(MapChartMarkType::Station(station.clone()));
                        map.view_requested = Some(true);
                        *pane = InterfacePaneType::Map;
                        click(cue);
                    },
                );
                if let Some(target) = view.switch {
                    gated_verb(
                        verbs,
                        STATIONS_SWITCH.to_string(),
                        ButtonSpec::control("Switch").primary(),
                        VerbGate::Ready,
                    )
                    .observe(raise(ShipSwitchCommand { target }));
                }
            });
        });
}

/// A hover hint on a figure the kit spawns unpickable: it takes the hover
/// and lets the press through to what lies under it. Never on a text node:
/// the tooltip's panel spawns as a child, and a text node with a child lays
/// out at zero size.
fn hint(text: String) -> (Tooltip, Pickable) {
    (
        Tooltip(text),
        Pickable {
            should_block_lower: false,
            is_hoverable: true,
        },
    )
}

/// The Production running count's tooltip: each research bonus that changes a
/// slot's batch time, or none.
fn production_bonus_tip(view: &OwnedView) -> String {
    view.production_bonuses
        .iter()
        .map(|(stat, percent)| format!("{} {}", stat_word(*stat), percent_text(*percent)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Credits: both balances in the head, the amount row, In and Out.
fn spawn_credits(panel: &mut ChildSpawnerCommands, view: &OwnedView, amount: u32) {
    let picker = CreditPicker {
        station_cr: view.credits_cr,
        player_cr: view.player_cr,
    };
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Credits", "", |slot| {
            slot.spawn(head_label("Station"));
            slot.spawn((
                CreditsStationFigure,
                value_unit(cr_digits(u64::from(view.credits_cr)), "cr"),
                Short(picker.station_short(amount)),
            ));
            slot.spawn(head_label("You"));
            slot.spawn((
                CreditsPlayerFigure,
                value_unit(cr_digits(u64::from(view.player_cr)), "cr"),
                Short(picker.player_short(amount)),
            ));
        });
        let station = view.id.clone();
        block
            .spawn((
                CreditsRow,
                amount_row(
                    AmountSpec::new(STATIONS_CREDITS)
                        .without_top()
                        .field_width(CREDITS_FIELD_W),
                ),
            ))
            .insert(Amount {
                value: amount,
                min: 0,
                max: picker.max(),
            })
            .observe(
                |change: On<AmountChanged>, mut runtime: ResMut<StationsRuntime>| {
                    runtime.amount = change.value;
                },
            )
            .with_children(|row| {
                for (name, label, inward) in
                    [(STATIONS_IN, "In", true), (STATIONS_OUT, "Out", false)]
                {
                    let gate = if (inward && picker.can_in(amount))
                        || (!inward && picker.can_out(amount))
                    {
                        VerbGate::Ready
                    } else {
                        VerbGate::Disabled
                    };
                    let station = station.clone();
                    gated_verb(row, name.to_string(), ButtonSpec::control(label), gate)
                        .insert(CreditsVerb(inward))
                        .observe(
                            move |_activate: On<Activate>,
                                  q_row: Query<&Amount, With<CreditsRow>>,
                                  mut writer: MessageWriter<StationLedgerCommand>,
                                  cue: Click| {
                                let Ok(amount) = q_row.single() else {
                                    return;
                                };
                                let moved = i64::from(amount.value);
                                writer.write(StationLedgerCommand::Transfer {
                                    station: station.clone(),
                                    credits_cr: if inward { moved } else { -moved },
                                });
                                click(cue);
                            },
                        );
                }
            });
    });
}

/// Keep the Credits row in step with the balances and its amount: the top
/// at the larger balance, each side red while it cannot pay the amount, each
/// verb disabled while it cannot move it. The amount itself is the row's: a
/// typed value or Max moves it, never this system, past the clamp to a new
/// top.
#[expect(clippy::type_complexity, reason = "the picker's parts in one set")]
pub(crate) fn sync_station_credits(
    runtime: Res<StationsRuntime>,
    mut q_row: Query<&mut Amount, With<CreditsRow>>,
    mut q_figures: Query<
        (&mut Short, Has<CreditsStationFigure>),
        Or<(With<CreditsStationFigure>, With<CreditsPlayerFigure>)>,
    >,
    mut q_verbs: Query<(&mut VerbGate, &CreditsVerb)>,
) {
    let Some(DetailView::Owned(view)) = runtime.view.detail.as_ref() else {
        return;
    };
    let picker = CreditPicker {
        station_cr: view.credits_cr,
        player_cr: view.player_cr,
    };
    let Ok(mut row) = q_row.single_mut() else {
        return;
    };
    if row.max != picker.max() {
        row.max = picker.max();
        row.value = row.value.min(row.max);
    }
    let amount = row.value;
    for (mut short, station) in &mut q_figures {
        let want = Short(if station {
            picker.station_short(amount)
        } else {
            picker.player_short(amount)
        });
        if *short != want {
            *short = want;
        }
    }
    for (mut gate, verb) in &mut q_verbs {
        let ready = if verb.0 {
            picker.can_in(amount)
        } else {
            picker.can_out(amount)
        };
        let want = if ready {
            VerbGate::Ready
        } else {
            VerbGate::Disabled
        };
        if *gate != want {
            *gate = want;
        }
    }
}

/// Production: how many slots run, Show in Production, each slot's recipe
/// and state, and the next slot's `+` row while its price fits in a `u32` of
/// credits.
fn spawn_production(panel: &mut ChildSpawnerCommands, view: &OwnedView, icons: &InterfaceIcons) {
    let station = view.id.clone();
    let running = view
        .slots
        .iter()
        .filter(|row| row.state == SlotStateType::Running)
        .count();
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Production", "", |slot| {
            slot.spawn((
                Node {
                    align_items: AlignItems::Center,
                    ..default()
                },
                hint(production_bonus_tip(view)),
            ))
            .with_child(dim_line(format!(
                "{running} / {} running",
                view.slots.len()
            )));
            let station = station.clone();
            gated_verb(
                slot,
                STATIONS_SHOW_PRODUCTION.to_string(),
                ButtonSpec::row("Show in Production"),
                VerbGate::Ready,
            )
            .observe(
                move |_activate: On<Activate>,
                      mut production: ResMut<ProductionRuntime>,
                      mut pane: ResMut<InterfacePaneType>,
                      cue: Click| {
                    production.show(Some(station.clone()));
                    *pane = InterfacePaneType::Production;
                    click(cue);
                },
            );
        });
        let cols = PRODUCTION_COLUMNS;
        block.spawn(data_table(cols, None)).with_children(|table| {
            for row in &view.slots {
                let mut entity = table.spawn(table_row());
                if row.recipe.is_none() {
                    entity.insert(TableRow { muted: true });
                }
                entity.with_children(|cells| {
                    cells
                        .spawn(table_cell(&cols[0]))
                        .with_child(cell_text((row.key.slot + 1).to_string(), CellInkType::Dim));
                    cells
                        .spawn(table_cell(&cols[1]))
                        .with_children(|cell| match &row.recipe {
                            Some(recipe) => {
                                cell.spawn(cell_icon(
                                    icons.category(recipe.category),
                                    category_color(recipe.category),
                                ));
                                cell.spawn(cell_text(recipe.name.clone(), CellInkType::Body));
                            }
                            None => {
                                cell.spawn(cell_text("Empty", CellInkType::Dim));
                            }
                        });
                    cells
                        .spawn(table_cell(&cols[2]))
                        .with_child(state_chip(row.state.word(), row.state.chip()));
                    cells.spawn(table_cell(&cols[3])).with_child(cell_text(
                        row.missing.clone().unwrap_or_default(),
                        CellInkType::Dim,
                    ));
                });
            }
            if let Some(price) = view.next_slot_cr {
                spawn_buy_slot_row(table, view, station.clone(), price);
            }
        });
    });
}

/// The `+` row: the next slot's number and its price, which one press buys.
/// A price the player cannot pay is red, and the row is dim and takes no
/// press.
fn spawn_buy_slot_row(
    table: &mut ChildSpawnerCommands,
    view: &OwnedView,
    station: GeneratedBodyId,
    price: u32,
) {
    let cols = PRODUCTION_COLUMNS;
    let short = view.player_cr < price;
    let mut entity = table.spawn((Name::new(STATIONS_BUY_SLOT), table_row()));
    entity.with_children(|cells| {
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(cell_text("+", CellInkType::Body));
        cells.spawn(table_cell(&cols[1])).with_child(cell_text(
            format!("Buy slot {}", view.slots.len() + 1),
            CellInkType::Body,
        ));
        cells
            .spawn(table_cell(&cols[2]))
            .with_child(value_unit_toned(
                cr_digits(u64::from(price)),
                "cr",
                if short {
                    UiColorType::Danger
                } else {
                    UiColorType::TextBody
                },
            ));
        cells.spawn(table_cell(&cols[3]));
    });
    if short {
        entity.insert((TableRow { muted: true }, InteractionDisabled));
        return;
    }
    entity.observe(
        move |_activate: On<Activate>,
              mut writer: MessageWriter<StationLedgerCommand>,
              cue: Click| {
            writer.write(StationLedgerCommand::BuySlot {
                station: station.clone(),
                price_cr: price,
            });
            click(cue);
        },
    );
}

/// Inventory: the cargo fill and the heaviest stacks.
fn spawn_inventory(panel: &mut ChildSpawnerCommands, view: &OwnedView, icons: &InterfaceIcons) {
    let (used, capacity) = view.hold_g;
    let fill = if capacity == 0 {
        0.0
    } else {
        used as f32 / capacity as f32
    };
    let docked = view.docked;
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Inventory", "", |slot| {
            slot.spawn(Node {
                width: px(FILL_BAR_W),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_child(bar(fill, UiColorType::Text));
            slot.spawn(dim_line(format!(
                "{} / {} t",
                tonnes(used),
                tonnes(capacity)
            )));
            gated_verb(
                slot,
                STATIONS_SHOW_INVENTORY.to_string(),
                ButtonSpec::row("Show in Inventory"),
                if docked {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                },
            )
            .observe(open_pane(InterfacePaneType::Inventory));
        });
        block
            .spawn(data_table(
                STOCK_COLUMNS,
                Some(TableSort {
                    column: 2,
                    descending: true,
                }),
            ))
            .with_children(|table| spawn_stock_rows(table, &view.heaviest, icons));
    });
}

/// A stock table's rows: item, how many, their weight.
fn spawn_stock_rows(table: &mut ChildSpawnerCommands, stock: &[StockRow], icons: &InterfaceIcons) {
    let cols = STOCK_COLUMNS;
    for stock in stock {
        table.spawn(table_row()).with_children(|cells| {
            spawn_item_cell(cells, &cols[0], &stock.name, stock.category, icons);
            cells
                .spawn(table_cell(&cols[1]))
                .with_child(cell_text(stock.count.to_string(), CellInkType::Body));
            let (value, unit) = mass_text(stock.grams);
            cells.spawn(table_cell(&cols[2])).with_child((
                value_unit_toned(value, unit, UiColorType::TextBody),
                CellInkType::Body,
            ));
        });
    }
}

/// An item cell: the category icon and the item's name.
fn spawn_item_cell(
    cells: &mut ChildSpawnerCommands,
    col: &TableColumn,
    name: &str,
    category: ItemCategoryType,
    icons: &InterfaceIcons,
) {
    cells.spawn(table_cell(col)).with_children(|cell| {
        cell.spawn(cell_icon(
            icons.category(category),
            category_color(category),
        ));
        cell.spawn(cell_text(name.to_string(), CellInkType::Body));
    });
}

/// Ships: one row per worker, with its state and its fee per run, as the
/// Ships table writes them: red while the station is short of the fee, a
/// dash while the worker has no job.
fn spawn_ships(panel: &mut ChildSpawnerCommands, view: &OwnedView) {
    let station = view.id.clone();
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Ships", "", |slot| {
            gated_verb(
                slot,
                STATIONS_SHOW_SHIPS.to_string(),
                ButtonSpec::row("Show in Ships"),
                VerbGate::Ready,
            )
            .observe(
                move |_activate: On<Activate>,
                      mut ships: ResMut<ShipsRuntime>,
                      mut pane: ResMut<InterfacePaneType>,
                      cue: Click| {
                    ships.show(ShipJobFilterType::All, Some(station.clone()));
                    *pane = InterfacePaneType::Ships;
                    click(cue);
                },
            );
        });
        if view.ships.is_empty() {
            return;
        }
        let cols = SHIP_COLUMNS;
        block.spawn(data_table(cols, None)).with_children(|table| {
            for (name, state, chip, fee) in &view.ships {
                table.spawn(table_row()).with_children(|cells| {
                    cells
                        .spawn(table_cell(&cols[0]))
                        .with_child(cell_text(name.clone(), CellInkType::Body));
                    cells
                        .spawn(table_cell(&cols[1]))
                        .with_child(state_chip(state, *chip));
                    cells
                        .spawn(table_cell(&cols[2]))
                        .with_children(|cell| match *fee {
                            // As the Ships table writes a worker's fee.
                            Some((fee, true)) => {
                                cell.spawn(text_toned(
                                    cr_digits(fee),
                                    TextRole::Value,
                                    UiColorType::Danger,
                                ));
                            }
                            Some((fee, false)) => {
                                cell.spawn(cell_text(cr_digits(fee), CellInkType::Body));
                            }
                            None => {
                                cell.spawn(cell_text("-", CellInkType::Dim));
                            }
                        });
                });
            }
        });
    });
}

/// The docked station the player does not own: the head, then Buy station
/// at its price while a civilization sells it. The first press arms the buy:
/// Cancel takes Buy's box, and Confirm stands beside it.
fn spawn_docked(panel: &mut ChildSpawnerCommands, view: &DockedView) {
    panel
        .spawn(detail_head(&view.name, ""))
        .with_children(|head| {
            head.spawn(tag("Docked", UiColorType::TextSecondary));
            if !view.civilization.is_empty() {
                head.spawn(detail_sub(view.civilization.clone()));
            }
            if let Some(stance) = view.stance {
                let (word, tone) = stance_tag(stance);
                head.spawn(tag(word, tone));
            }
        });
    let Some(price) = view.price_cr else {
        return;
    };
    panel
        .spawn(control_row(JustifyContent::FlexStart))
        .with_children(|line| {
            if view.confirming {
                // Cancel takes the whole box Buy had, so the second press of
                // a double click lands on it, not on Confirm. Any button but
                // Buy disarms, so it needs no handler of its own.
                line.spawn(Node {
                    width: px(BUY_BOX_PX),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|slot| {
                    slot.spawn((
                        Name::new(STATION_BUY_CANCEL_BUTTON),
                        button(ButtonSpec::control("Cancel").danger().fill()),
                        ButtonCueType::Back,
                    ));
                });
                line.spawn((
                    Name::new(STATION_BUY_BUTTON),
                    button(ButtonSpec::control("Confirm").nominal()),
                    ButtonCueType::Owned,
                ))
                .observe(on_station_buy_button);
            } else {
                gated_verb(
                    line,
                    STATION_BUY_BUTTON.to_string(),
                    ButtonSpec::control("Buy station").primary(),
                    view.buy.clone(),
                )
                .observe(on_station_buy_button);
            }
            line.spawn((value_unit(cr_digits(price), "cr"), Short(view.short)));
        });
}
