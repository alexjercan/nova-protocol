//! The Factions pane's detail panel: the picked civilization's head, its key
//! values, its Neighbours, and for a table Enemy the Ceasefire section and
//! Open in Ceasefire at.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiColorType};

use super::{CeasefireCommand, CeasefireView, FactionDetail, NeighbourRow};
use crate::{
    map::{MapChartMarkType, MapRuntime},
    pane::{gated_verb, InterfacePaneType},
    stations::stance_tag,
};

/// The name of the Neighbours section.
pub const FACTIONS_NEIGHBOURS: &str = "FactionsNeighbours";
/// The name of the Ceasefire section.
pub const FACTIONS_CEASEFIRE: &str = "FactionsCeasefire";
/// The name of the Ceasefire button.
pub const FACTIONS_CEASEFIRE_BUTTON: &str = "FactionsCeasefireButton";
/// The name of the Ceasefire Price value.
pub const FACTIONS_CEASEFIRE_PRICE: &str = "FactionsCeasefirePrice";
/// The name of the Ceasefire At value.
pub const FACTIONS_CEASEFIRE_AT: &str = "FactionsCeasefireAt";
/// The name of the Open in Ceasefire at row's Map button.
pub const FACTIONS_OPEN_MAP: &str = "FactionsOpenMap";

/// The Neighbours table's columns.
const NEIGHBOUR_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Name", ColumnWidthType::Share(1.0)),
    TableColumn::new("Edge", ColumnWidthType::Px(84.0)),
    TableColumn::new("Standing", ColumnWidthType::Px(132.0)),
];

/// The Open in rows' columns: what, where, the verb.
const OPEN_COLUMNS: &[TableColumn] = &[
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(64.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(96.0)).end(),
];

/// The column the detail's key values stack in.
fn kv_list() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
    }
}

/// A count toward the next step: `2 / 3`.
fn step_value(count: u32, step: u32) -> impl Bundle {
    value_unit(count.to_string(), &format!("/ {step}"))
}

/// A standing as tags: the table stance, then Hostile while provoked.
pub(crate) fn spawn_standing_tags(
    parent: &mut ChildSpawnerCommands,
    table: StanceType,
    hostile: bool,
) {
    let (word, tone) = stance_tag(table);
    parent.spawn(tag(word, tone));
    if hostile {
        parent.spawn(tag("Hostile", UiColorType::Danger));
    }
}

/// Spawn the detail of `view` into the panel.
pub(crate) fn spawn_detail(panel: &mut ChildSpawnerCommands, view: &FactionDetail) {
    let row = &view.row;
    panel
        .spawn(detail_head(&row.name, ""))
        .with_children(|head| {
            spawn_standing_tags(head, row.table, row.hostile);
            head.spawn(detail_sub(format!("Adv {} %", row.advancement)));
        });
    panel.spawn(kv_list()).with_children(|kv| {
        spawn_kv(kv, "Clears", text(row.clears.text(), TextRole::Value));
        spawn_kv(kv, "Offences", step_value(row.offences, OFFENCE_STEP));
        spawn_kv(kv, "Merits", step_value(row.merits, MERIT_STEP));
        spawn_kv(
            kv,
            "Stations",
            text(row.stations.to_string(), TextRole::Value),
        );
        if view.lawful {
            spawn_kv(kv, "Contraband", text("Refused", TextRole::Value));
        }
    });
    spawn_neighbours(panel, &view.neighbours);
    if let Some(ceasefire) = &row.ceasefire {
        spawn_ceasefire(panel, row.civilization, ceasefire, view.own_credits);
        spawn_open_in(panel, ceasefire);
    }
}

/// Neighbours: each living neighbour with its seeded edge and, once met, its
/// standing. One not met is muted and reads `-`.
fn spawn_neighbours(panel: &mut ChildSpawnerCommands, neighbours: &[NeighbourRow]) {
    if neighbours.is_empty() {
        return;
    }
    panel
        .spawn((Name::new(FACTIONS_NEIGHBOURS), block()))
        .with_children(|block| {
            block.spawn(block_header("Neighbours", neighbours.len().to_string()));
            block
                .spawn(data_table(NEIGHBOUR_COLUMNS, None))
                .with_children(|table| {
                    for neighbour in neighbours {
                        let mut line = table.spawn((table_row(), Pickable::IGNORE));
                        if neighbour.standing.is_none() {
                            line.insert(TableRow { muted: true });
                        }
                        line.with_children(|cells| {
                            let cols = NEIGHBOUR_COLUMNS;
                            cells
                                .spawn(table_cell(&cols[0]))
                                .with_child(cell_text(neighbour.name.clone(), CellInkType::Body));
                            cells.spawn(table_cell(&cols[1])).with_children(|cell| {
                                let (word, tone) = stance_tag(neighbour.edge);
                                cell.spawn(tag(word, tone));
                            });
                            cells
                                .spawn(table_cell(&cols[2]))
                                .with_children(|cell| match neighbour.standing {
                                    Some((table, hostile)) => {
                                        spawn_standing_tags(cell, table, hostile);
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

/// Ceasefire: the price, red while short; the stations that take it, with
/// `here` while docked at one; the balance; and the verb, disabled unless
/// docked at one with the price in hand.
fn spawn_ceasefire(
    panel: &mut ChildSpawnerCommands,
    civilization: CivilizationId,
    view: &CeasefireView,
    own_credits: u32,
) {
    panel
        .spawn((Name::new(FACTIONS_CEASEFIRE), block()))
        .with_children(|block| {
            block.spawn(block_header("Ceasefire", ""));
            block.spawn(kv_list()).with_children(|kv| {
                spawn_kv(
                    kv,
                    "Price",
                    (
                        Name::new(FACTIONS_CEASEFIRE_PRICE),
                        value_unit(cr_digits(u64::from(view.price)), "cr"),
                    ),
                )
                .insert(Short(view.short));
                spawn_kv(
                    kv,
                    "At",
                    (
                        Name::new(FACTIONS_CEASEFIRE_AT),
                        control_row(JustifyContent::FlexEnd),
                    ),
                )
                .with_children(|at| {
                    if view.at.is_empty() {
                        at.spawn(text_toned("-", TextRole::Value, UiColorType::TextSecondary));
                        return;
                    }
                    if view.here {
                        at.spawn(tag("here", UiColorType::TextSecondary));
                    }
                    at.spawn(text(view.at.join(", "), TextRole::Value));
                });
                spawn_kv(
                    kv,
                    "You have",
                    value_unit(cr_digits(u64::from(own_credits)), "cr"),
                );
            });
            block
                .spawn(control_row(JustifyContent::FlexEnd))
                .with_children(|line| {
                    let mut spec = ButtonSpec::control("Ceasefire");
                    if view.gate == VerbGate::Ready {
                        spec = spec.primary();
                    }
                    gated_verb(
                        line,
                        FACTIONS_CEASEFIRE_BUTTON.to_string(),
                        spec,
                        view.gate.clone(),
                    )
                    .observe(
                        move |_activate: On<Activate>,
                              mut writer: MessageWriter<CeasefireCommand>| {
                            writer.write(CeasefireCommand { civilization });
                        },
                    );
                });
        });
}

/// Open in Ceasefire at: the nearest station that takes it, on the Map's
/// Sectors view with it picked. With none charted, the row is muted.
fn spawn_open_in(panel: &mut ChildSpawnerCommands, view: &CeasefireView) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Open in", ""));
        let cols = OPEN_COLUMNS;
        let mut line = block.spawn(table_row());
        if view.nearest.is_none() {
            line.insert(TableRow { muted: true });
        }
        line.with_children(|cells| {
            cells
                .spawn(table_cell(&cols[0]))
                .with_child(cell_text("Ceasefire at", CellInkType::Body));
            let (code, ink) = view
                .nearest
                .as_ref()
                .map_or(("-", CellInkType::Dim), |(_, code)| {
                    (code.as_str(), CellInkType::Body)
                });
            cells
                .spawn(table_cell(&cols[1]))
                .with_child(cell_text(code, ink));
            cells.spawn(table_cell(&cols[2])).with_children(|cell| {
                let station = view.nearest.as_ref().map(|(id, _)| id.clone());
                let gate = if station.is_some() {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                };
                gated_verb(
                    cell,
                    FACTIONS_OPEN_MAP.to_string(),
                    ButtonSpec::row("Map"),
                    gate,
                )
                .observe(
                    move |_activate: On<Activate>,
                          mut map: ResMut<MapRuntime>,
                          mut pane: ResMut<InterfacePaneType>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        let Some(station) = &station else {
                            return;
                        };
                        map.chart_show = Some(MapChartMarkType::Station(station.clone()));
                        map.view_requested = Some(true);
                        *pane = InterfacePaneType::Map;
                        play_menu_select(&mut commands, bank.as_deref());
                    },
                );
            });
        });
    });
}
