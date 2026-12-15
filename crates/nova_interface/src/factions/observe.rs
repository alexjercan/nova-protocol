//! The Factions pane's block of the player view ([`crate::observe`]), read
//! off the head, the table and the detail the pane last built
//! ([`FactionsRuntime`]'s view), never off the world: the rows are the met
//! civilizations the filter shows, and the detail is the picked row's. No
//! civilization id or seed appears: the pane prints none.
//!
//! The detail's Neighbours list every living neighbour by name, met or not,
//! as the pane draws them.
//!
//! Touch this module when the Factions pane draws a new cell, block or verb.

use bevy::prelude::*;

use super::{
    adv_cell, adv_words, price_cell, relation_option_name, row_name, FactionDetail, FactionRow,
    FactionsFilter, FactionsRuntime, CEASEFIRE_VERB, FACTIONS_CEASEFIRE_BUTTON,
};
use crate::{
    observe::{
        FactionCeasefireView, FactionDetailView, FactionNeighbourView, FactionRowView,
        FactionsPaneView, OptionView, VerbView,
    },
    stations::relation_tag,
};

/// The Factions pane as last built; `None` until the pane built its head
/// and table.
pub(crate) fn observe_factions(world: &World) -> Option<FactionsPaneView> {
    let view = &world.get_resource::<FactionsRuntime>()?.view;
    let filter = view.head?;
    let (rows, picked, _) = view.table.as_ref()?;
    Some(FactionsPaneView {
        relation: FactionsFilter::OPTIONS
            .iter()
            .map(|(relation, label)| OptionView {
                label: (*label).to_string(),
                button: relation_option_name(label),
                selected: filter.0 == *relation,
            })
            .collect(),
        rows: rows
            .iter()
            .map(|row| row_view(row, *picked == Some(row.civilization)))
            .collect(),
        detail: view.detail.as_ref().map(detail_view),
    })
}

/// A figure and its unit as a cell prints them: `1,200 cr`.
fn with_unit((figure, unit): (String, &str)) -> String {
    format!("{figure} {unit}")
}

/// One table row as its cells print it.
fn row_view(row: &FactionRow, picked: bool) -> FactionRowView {
    FactionRowView {
        row: row_name(row),
        name: row.name.clone(),
        relation: relation_tag(row.relation).0,
        clears: row.clears.text(),
        adv: with_unit(adv_cell(row)),
        ceasefire: row.ceasefire.as_ref().map_or_else(
            || "-".to_string(),
            |ceasefire| with_unit(price_cell(ceasefire)),
        ),
        picked,
    }
}

/// The detail panel as drawn.
fn detail_view(detail: &FactionDetail) -> FactionDetailView {
    let row = &detail.row;
    FactionDetailView {
        name: row.name.clone(),
        advancement: adv_words(row),
        neighbours: detail
            .neighbours
            .iter()
            .map(|neighbour| FactionNeighbourView {
                name: neighbour.name.clone(),
                edge: relation_tag(neighbour.edge).0,
            })
            .collect(),
        ceasefire: row
            .ceasefire
            .as_ref()
            .map(|ceasefire| FactionCeasefireView {
                price: with_unit(price_cell(ceasefire)),
                short: ceasefire.short,
                verb: VerbView::gated(
                    CEASEFIRE_VERB,
                    FACTIONS_CEASEFIRE_BUTTON.to_string(),
                    &ceasefire.gate,
                    String::new(),
                )
                .expect("the Ceasefire gate is never hidden"),
            }),
    }
}
