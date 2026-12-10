//! The Factions pane's detail panel: the picked civilization's head, its
//! Neighbours, and for a table Enemy the Ceasefire section. The table owns
//! every other figure, the player's own relation with each civilization
//! included.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};

use super::{CeasefireCommand, CeasefireView, FactionDetail, NeighbourRow};
use crate::{pane::gated_verb, stations::stance_tag};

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

/// The Neighbours table's columns: the neighbour and the seeded edge
/// between it and the picked civilization.
const NEIGHBOUR_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Name", ColumnWidthType::Share(1.0)),
    TableColumn::new("Relation", ColumnWidthType::Px(84.0)),
];

/// The column the detail's key values stack in.
fn kv_list() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        ..default()
    }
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
    // The advancement stands at the right end, so its text never moves the
    // name.
    panel
        .spawn(detail_head(&row.name, ""))
        .with_children(|head| {
            head.spawn(detail_sub(format!("Adv {} %", row.advancement)))
                .entry::<Node>()
                .and_modify(|mut node| node.margin.left = Val::Auto);
        });
    spawn_neighbours(panel, &view.neighbours);
    if let Some(ceasefire) = &row.ceasefire {
        spawn_ceasefire(panel, row.civilization, ceasefire);
    }
}

/// Neighbours: each living neighbour with its seeded edge to the picked
/// civilization.
fn spawn_neighbours(panel: &mut ChildSpawnerCommands, neighbours: &[NeighbourRow]) {
    if neighbours.is_empty() {
        return;
    }
    panel
        .spawn((Name::new(FACTIONS_NEIGHBOURS), block()))
        .with_children(|block| {
            block.spawn(block_header("Neighbours", ""));
            block
                .spawn(data_table(NEIGHBOUR_COLUMNS, None))
                .with_children(|table| {
                    for neighbour in neighbours {
                        table
                            .spawn((table_row(), Pickable::IGNORE))
                            .with_children(|cells| {
                                let cols = NEIGHBOUR_COLUMNS;
                                cells.spawn(table_cell(&cols[0])).with_child(cell_text(
                                    neighbour.name.clone(),
                                    CellInkType::Body,
                                ));
                                cells.spawn(table_cell(&cols[1])).with_children(|cell| {
                                    let (word, tone) = stance_tag(neighbour.edge);
                                    cell.spawn(tag(word, tone));
                                });
                            });
                    }
                });
        });
}

/// Ceasefire: the price, red while short; the stations that take it, with
/// `here` while docked at one; and the verb, gated as
/// [`CeasefireView::gate`] says.
fn spawn_ceasefire(
    panel: &mut ChildSpawnerCommands,
    civilization: CivilizationId,
    view: &CeasefireView,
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
