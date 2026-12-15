//! The Factions pane's detail panel: the picked civilization's head, its
//! Neighbours, and for a table Enemy the Ceasefire section. The table owns
//! every other figure, the player's own relation with each civilization
//! included.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::prelude::*;

use super::{price_cell, CeasefireCommand, CeasefireView, FactionDetail, FactionRow, NeighbourRow};
use crate::{pane::gated_verb, stations::relation_tag};

/// The name of the Neighbours section.
pub const FACTIONS_NEIGHBOURS: &str = "FactionsNeighbours";
/// The name of the Ceasefire section.
pub const FACTIONS_CEASEFIRE: &str = "FactionsCeasefire";
/// The name of the Ceasefire button.
pub const FACTIONS_CEASEFIRE_BUTTON: &str = "FactionsCeasefireButton";
/// The Ceasefire button's word.
pub(crate) const CEASEFIRE_VERB: &str = "Ceasefire";
/// The name of the Ceasefire price.
pub const FACTIONS_CEASEFIRE_PRICE: &str = "FactionsCeasefirePrice";

/// The Neighbours table's columns: the neighbour and the seeded edge
/// between it and the picked civilization.
const NEIGHBOUR_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Name", ColumnWidthType::Share(1.0)),
    TableColumn::new("Relation", ColumnWidthType::Px(84.0)),
];

/// Spawn the detail of `view` into the panel.
pub(crate) fn spawn_detail(panel: &mut ChildSpawnerCommands, view: &FactionDetail) {
    let row = &view.row;
    // The advancement stands at the right end, so its text never moves the
    // name.
    panel
        .spawn(detail_head(&row.name, ""))
        .with_children(|head| {
            head.spawn(detail_sub(adv_words(row)))
                .entry::<Node>()
                .and_modify(|mut node| node.margin.left = Val::Auto);
        });
    spawn_neighbours(panel, &view.neighbours);
    if let Some(ceasefire) = &row.ceasefire {
        spawn_ceasefire(panel, row.civilization, ceasefire);
    }
}

/// The head's advancement words: `Adv 42 %`.
pub(crate) fn adv_words(row: &FactionRow) -> String {
    format!("Adv {} %", row.advancement)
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
                                    let (word, tone) = relation_tag(neighbour.edge);
                                    cell.spawn(tag(word, tone));
                                });
                            });
                    }
                });
        });
}

/// Ceasefire: one line of the price, red while short, and the verb, gated
/// as [`CeasefireView::gate`] says.
fn spawn_ceasefire(
    panel: &mut ChildSpawnerCommands,
    civilization: CivilizationId,
    view: &CeasefireView,
) {
    panel
        .spawn((Name::new(FACTIONS_CEASEFIRE), block()))
        .with_children(|block| {
            block.spawn(block_header("Ceasefire", ""));
            block.spawn(pay_line()).with_children(|line| {
                let (figure, unit) = price_cell(view);
                line.spawn((
                    Name::new(FACTIONS_CEASEFIRE_PRICE),
                    value_unit(figure, unit),
                    Short(view.short),
                ));
                line.spawn(pay_verbs()).with_children(|verbs| {
                    let mut spec = ButtonSpec::control(CEASEFIRE_VERB);
                    if view.gate == VerbGate::Ready {
                        spec = spec.primary();
                    }
                    gated_verb(
                        verbs,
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
        });
}
