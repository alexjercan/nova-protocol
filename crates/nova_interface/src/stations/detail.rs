//! The Stations pane's detail panel: an owned station's hub, or the docked
//! station the player does not own, and their verbs.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::{HullRenameTargetType, StationLedgerCommand};

use super::{
    stance_tag, CreditPicker, DetailView, DockedView, OwnedView, StationsRuntime, StockRow,
};
use crate::{
    deals::{
        on_station_buy_button, ShipSwitchCommand, BUY_BOX_PX, STATION_BUY_ASK, STATION_BUY_BUTTON,
        STATION_BUY_CANCEL_BUTTON,
    },
    icons::InterfaceIcons,
    inventory::category_color,
    pane::{gated_verb, InterfacePaneType},
    production::{ProductionRuntime, SlotStateType},
    rename::{spawn_rename, RenamePlaceType},
    research::{percent_text, ResearchQueueTime, ResearchRuntime},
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
/// The name of the Production block's Buy slot.
pub const STATIONS_BUY_SLOT: &str = "StationsBuySlot";
/// The name of the Research block's Show in Research.
pub const STATIONS_SHOW_RESEARCH: &str = "StationsShowResearch";
/// The name of the Inventory block's Show in Inventory.
pub const STATIONS_SHOW_INVENTORY: &str = "StationsShowInventory";
/// The name of the Ships block's Show in Ships.
pub const STATIONS_SHOW_SHIPS: &str = "StationsShowShips";
/// The name of the Jobs block's Show in Jobs.
pub const STATIONS_SHOW_JOBS: &str = "StationsShowJobs";
/// The name of an owned station's Switch to its helm.
pub const STATIONS_SWITCH: &str = "StationsSwitch";
/// The name of the Open in Market row's verb.
pub const STATIONS_OPEN_MARKET: &str = "StationsOpenMarket";
/// The name of the Open in Jobs here row's verb.
pub const STATIONS_OPEN_JOBS: &str = "StationsOpenJobs";
/// The name of the Open in For hire row's verb.
pub const STATIONS_OPEN_FOR_HIRE: &str = "StationsOpenForHire";
/// The name of the Open in Your ships here row's verb.
pub const STATIONS_OPEN_YOURS: &str = "StationsOpenYours";

/// The width of a Credits amount field: a balance runs to eight figures.
const CREDITS_FIELD_W: f32 = 96.0;

/// The width of the Inventory block's fill bar.
const FILL_BAR_W: f32 = 90.0;

/// The Production rows' columns: slot, recipe, state.
const PRODUCTION_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Px(22.0)),
    TableColumn::new("Recipe", ColumnWidthType::Share(1.0)),
    TableColumn::new("State", ColumnWidthType::Px(120.0)),
];

/// The Inventory summary's columns.
const STOCK_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Item", ColumnWidthType::Share(1.0)),
    TableColumn::new("Have", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("Weight", ColumnWidthType::Px(84.0)).end(),
];

/// The Open in rows' columns: what, how many, the verb.
const OPEN_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(110.0)).end(),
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

/// The column the detail's key values stack in.
fn kv_list() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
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

/// An owned station's hub: the head, the stats, then Credits, Production,
/// Research, Inventory, Ships and, docked there, Jobs.
fn spawn_owned(
    panel: &mut ChildSpawnerCommands,
    view: &OwnedView,
    amount: u32,
    icons: &InterfaceIcons,
) {
    panel
        .spawn(detail_head(&view.name, ""))
        .with_children(|head| {
            if view.docked {
                head.spawn(tag("Docked", UiColorType::TextSecondary));
            }
            head.spawn(tag("Owned", UiColorType::Nav));
            head.spawn(detail_sub(view.sector.clone()));
            if !view.range.is_empty() {
                head.spawn(detail_sub(view.range.clone()));
            }
        });
    let running = view
        .slots
        .iter()
        .filter(|row| row.state == SlotStateType::Running)
        .count();
    let (used, capacity) = view.hold_g;
    panel.spawn(stat_row()).with_children(|stats| {
        stats.spawn(stat(
            "Credits",
            cr_digits(u64::from(view.credits_cr)),
            "cr",
            false,
        ));
        stats.spawn(stat(
            "Hold",
            tonnes(used),
            &format!("/ {} t", tonnes(capacity)),
            false,
        ));
        stats.spawn(stat("Ships", view.ships.to_string(), "", false));
        stats.spawn(stat(
            "Production",
            running.to_string(),
            &format!("/ {} running", view.slots.len()),
            false,
        ));
    });
    spawn_credits(panel, view, amount);
    spawn_production(panel, view, icons);
    spawn_research(panel, view);
    spawn_inventory(panel, view, icons);
    spawn_ships(panel, view);
    if let Some(jobs) = view.jobs {
        spawn_jobs(panel, jobs);
    }
    spawn_rename(
        panel,
        HullRenameTargetType::Body(view.id.clone()),
        &view.name,
        RenamePlaceType::Stations,
    );
    if let Some(station) = view.switch {
        panel.spawn(detail_verbs()).with_children(|verbs| {
            gated_verb(
                verbs,
                STATIONS_SWITCH.to_string(),
                ButtonSpec::control("Switch").primary(),
                VerbGate::Ready,
            )
            .observe(raise(ShipSwitchCommand { target: station }));
        });
    }
}

/// Jobs: how many jobs the docked board offers, and Show in Jobs.
fn spawn_jobs(panel: &mut ChildSpawnerCommands, jobs: usize) {
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Jobs", jobs.to_string(), |slot| {
            let gate = if jobs == 0 {
                VerbGate::Disabled
            } else {
                VerbGate::Ready
            };
            gated_verb(
                slot,
                STATIONS_SHOW_JOBS.to_string(),
                ButtonSpec::row("Show in Jobs"),
                gate,
            )
            .observe(open_pane(InterfacePaneType::Jobs));
        });
    });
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

/// Production: each slot's recipe and state, Show in Production, and the
/// next slot's Buy while the station may buy one.
fn spawn_production(panel: &mut ChildSpawnerCommands, view: &OwnedView, icons: &InterfaceIcons) {
    let station = view.id.clone();
    let count = if view.slots.len() == 1 {
        "1 slot".to_string()
    } else {
        format!("{} slots", view.slots.len())
    };
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Production", count, |slot| {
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
        for row in &view.slots {
            let mut entity = block.spawn(table_row());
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
            });
        }
        let Some(price) = view.next_slot_cr else {
            return;
        };
        block
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|line| {
                line.spawn(head_label(&format!(
                    "Slot {} of {}",
                    view.slots.len() + 1,
                    view.max_slots
                )));
                let gate = if view.player_cr >= price {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                };
                gated_verb(
                    line,
                    STATIONS_BUY_SLOT.to_string(),
                    ButtonSpec::row(format!("Buy slot {} cr", cr_digits(u64::from(price)))),
                    gate,
                )
                .observe(
                    move |_activate: On<Activate>,
                          mut writer: MessageWriter<StationLedgerCommand>,
                          cue: Click| {
                        writer.write(StationLedgerCommand::BuySlot {
                            station: station.clone(),
                        });
                        click(cue);
                    },
                );
            });
    });
}

/// Research: the nodes done, the tier and Show in Research in the head,
/// then the queue, its head with its units, the queue's time and the recipe
/// time bonus.
fn spawn_research(panel: &mut ChildSpawnerCommands, view: &OwnedView) {
    let Some(research) = &view.research else {
        return;
    };
    let station = view.id.clone();
    panel.spawn(block()).with_children(|block| {
        let done = format!("{} / {}", research.done.0, research.done.1);
        spawn_block_header(block, "Research", done, |slot| {
            slot.spawn(tag(research.tier.tag(), UiColorType::Accent));
            let station = station.clone();
            gated_verb(
                slot,
                STATIONS_SHOW_RESEARCH.to_string(),
                ButtonSpec::row("Show in Research"),
                VerbGate::Ready,
            )
            .observe(
                move |_activate: On<Activate>,
                      mut research: ResMut<ResearchRuntime>,
                      mut pane: ResMut<InterfacePaneType>,
                      cue: Click| {
                    research.show(station.clone());
                    *pane = InterfacePaneType::Research;
                    click(cue);
                },
            );
        });
        block.spawn(kv_list()).with_children(|kv| {
            spawn_kv(
                kv,
                "Queue",
                text(research.queue.to_string(), TextRole::Value),
            );
            if let Some((name, units, total)) = &research.head {
                spawn_kv(
                    kv,
                    "Head",
                    value_unit(name.clone(), &format!("{units} / {total}")),
                );
            }
            spawn_kv(
                kv,
                "Time",
                (
                    ResearchQueueTime(Some(station.clone())),
                    text("", TextRole::Value),
                ),
            );
            let tone = if research.craft_time == 0 {
                UiColorType::TextMuted
            } else {
                UiColorType::TextBody
            };
            spawn_kv(
                kv,
                "Recipe time",
                text_toned(percent_text(research.craft_time), TextRole::Value, tone),
            );
        });
    });
}

/// Inventory: the item count, the hold fill and the heaviest stacks.
fn spawn_inventory(panel: &mut ChildSpawnerCommands, view: &OwnedView, icons: &InterfaceIcons) {
    let (used, capacity) = view.hold_g;
    let fill = if capacity == 0 {
        0.0
    } else {
        used as f32 / capacity as f32
    };
    let docked = view.docked;
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(
            block,
            "Inventory",
            format!("{} items", view.items),
            |slot| {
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
            },
        );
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

/// Ships: how many work and idle, and the fees they cost per run.
fn spawn_ships(panel: &mut ChildSpawnerCommands, view: &OwnedView) {
    let station = view.id.clone();
    panel.spawn(block()).with_children(|block| {
        spawn_block_header(block, "Ships", view.ships.to_string(), |slot| {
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
        block.spawn(kv_list()).with_children(|kv| {
            spawn_kv(
                kv,
                "Working",
                text(view.working.to_string(), TextRole::Value),
            );
            spawn_kv(
                kv,
                "Idle",
                text((view.ships - view.working).to_string(), TextRole::Value),
            );
            spawn_kv(
                kv,
                "Fees per run",
                value_unit(cr_digits(view.fees_cr), "cr"),
            );
        });
    });
}

/// The docked station the player does not own: the head, its stats, Buy
/// station and Open in.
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
    panel.spawn(stat_row()).with_children(|stats| {
        stats.spawn(stat("Services", view.services.clone(), "", false));
        if let Some(price) = view.price_cr {
            stats.spawn(stat("Station price", cr_digits(price), "cr", view.short));
        }
    });
    if let Some(price) = view.price_cr {
        panel.spawn(block()).with_children(|block| {
            block.spawn(block_header("Buy station", ""));
            block.spawn(kv_list()).with_children(|kv| {
                spawn_kv(kv, "Price", value_unit(cr_digits(price), "cr")).insert(Short(view.short));
                spawn_kv(
                    kv,
                    "Comes with",
                    value_unit(tonnes(view.stock_g), "t stock"),
                );
                spawn_kv(
                    kv,
                    "You have",
                    value_unit(cr_digits(u64::from(view.player_cr)), "cr"),
                );
            });
            block
                .spawn(control_row(JustifyContent::FlexStart))
                .with_children(|line| {
                    if view.confirming {
                        // Cancel takes the whole box Buy had, so the second
                        // press of a double click lands on it, not on
                        // Confirm. Any button but Buy disarms, so it needs no
                        // handler of its own.
                        line.spawn(Node {
                            width: px(BUY_BOX_PX),
                            flex_shrink: 0.0,
                            ..default()
                        })
                        .with_children(|slot| {
                            slot.spawn((
                                Name::new(STATION_BUY_CANCEL_BUTTON),
                                button(ButtonSpec::control("Cancel").fill()),
                                ButtonCueType::Back,
                            ));
                        });
                        line.spawn((
                            Name::new(STATION_BUY_BUTTON),
                            button(ButtonSpec::control("Confirm").danger()),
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
                });
            if view.confirming {
                block.spawn((
                    Name::new(STATION_BUY_ASK),
                    text("Buy station?", TextRole::Body),
                ));
            }
        });
    }
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Open in", ""));
        let cols = OPEN_COLUMNS;
        let rows: [(&str, usize, &str, &str); 4] = [
            ("Market", view.market, "Inventory", STATIONS_OPEN_MARKET),
            ("Jobs here", view.jobs, "Jobs", STATIONS_OPEN_JOBS),
            ("For hire", view.for_hire, "Ships", STATIONS_OPEN_FOR_HIRE),
            ("Your ships here", view.yours, "Ships", STATIONS_OPEN_YOURS),
        ];
        for (label, count, verb, name) in rows {
            let mut row = block.spawn(table_row());
            if count == 0 {
                row.insert(TableRow { muted: true });
            }
            row.with_children(|cells| {
                cells
                    .spawn(table_cell(&cols[0]))
                    .with_child(cell_text(label, CellInkType::Body));
                cells
                    .spawn(table_cell(&cols[1]))
                    .with_child(cell_text(count.to_string(), CellInkType::Body));
                cells.spawn(table_cell(&cols[2])).with_children(|cell| {
                    let gate = if count == 0 {
                        VerbGate::Disabled
                    } else {
                        VerbGate::Ready
                    };
                    let mut verb = gated_verb(cell, name.to_string(), ButtonSpec::row(verb), gate);
                    match name {
                        STATIONS_OPEN_MARKET => {
                            verb.observe(open_pane(InterfacePaneType::Inventory));
                        }
                        STATIONS_OPEN_JOBS => {
                            verb.observe(open_pane(InterfacePaneType::Jobs));
                        }
                        _ => {
                            let job = if name == STATIONS_OPEN_FOR_HIRE {
                                ShipJobFilterType::ForHire
                            } else {
                                ShipJobFilterType::Fleet
                            };
                            verb.observe(
                                move |_activate: On<Activate>,
                                      mut ships: ResMut<ShipsRuntime>,
                                      mut pane: ResMut<InterfacePaneType>,
                                      cue: Click| {
                                    ships.show(job, None);
                                    *pane = InterfacePaneType::Ships;
                                    click(cue);
                                },
                            );
                        }
                    }
                });
            });
        }
    });
}
