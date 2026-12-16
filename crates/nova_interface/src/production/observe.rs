//! The Production pane's block of the player view ([`crate::observe`]),
//! read off the head, the table, the detail and the slot runs the pane last
//! built ([`ProductionRuntime`]), never off the world: a slot shows only
//! while the table lists it, a slot of an owned station under the filters.
//! No station id appears: the pane prints none.
//!
//! Touch this module when the Production pane draws a new cell, block or
//! verb.

use bevy::prelude::*;
use nova_ui::{
    prelude::{select_option_name, RecipeNeed, VerbGate},
    theme::UiColorType,
};

use super::{
    add_slot_name, arrow_words, need_tally, recipe_row_name, row_name, slot_cells, slot_time_bar,
    state_option_name, state_options, ProductionRuntime, SlotDetail, SlotRow, NO_TIME,
    PRODUCTION_STATION_FILTER, PRODUCTION_STOP,
};
use crate::{
    inventory::category_label,
    observe::{
        OptionView, ProductionAddView, ProductionCardView, ProductionDetailView,
        ProductionNeedView, ProductionPaneView, ProductionRecipeRowView, ProductionRowView,
        SelectView, StationSlotView, VerbView,
    },
    slot_buy::slot_buy_view,
};

/// The Production pane as last built; `None` until the pane built its head
/// and table.
pub(crate) fn observe_production(world: &World) -> Option<ProductionPaneView> {
    let runtime = world.get_resource::<ProductionRuntime>()?;
    let head = runtime.view.head.as_ref()?;
    let (rows, picked, _, adds, armed) = runtime.view.table.as_ref()?;
    Some(ProductionPaneView {
        station: SelectView {
            select: PRODUCTION_STATION_FILTER.to_string(),
            options: head
                .stations
                .iter()
                .enumerate()
                .map(|(at, (_, label))| OptionView {
                    label: label.clone(),
                    button: select_option_name(label),
                    selected: at == head.station_at,
                })
                .collect(),
        },
        state: state_options()
            .map(|(state, label)| OptionView {
                label: label.to_string(),
                button: state_option_name(label),
                selected: state == head.state,
            })
            .collect(),
        rows: rows
            .iter()
            .map(|row| ProductionRowView {
                row: row_name(row),
                station: row.station.clone(),
                cells: slot_view(row),
                time_left: time_left(runtime, row),
                picked: picked.as_ref() == Some(&row.key),
            })
            .collect(),
        adds: adds
            .iter()
            .map(|add| ProductionAddView {
                station: add.name.clone(),
                buy: slot_buy_view(
                    add_slot_name(add),
                    add,
                    armed.as_ref() == Some(&add.station),
                ),
            })
            .collect(),
        detail: runtime
            .view
            .detail
            .as_ref()
            .map(|(detail, _)| detail_view(runtime, detail)),
    })
}

/// A slot row's `#`, Recipe and State cells and the red cell after State,
/// here and in the Stations pane's Production block.
pub(crate) fn slot_view(row: &SlotRow) -> StationSlotView {
    let (slot, recipe) = slot_cells(row);
    StationSlotView {
        slot,
        recipe: recipe.to_string(),
        state: row.state.word(),
        missing: row.missing.clone(),
    }
}

/// The Time left cell of `row`: its bar's figure, or [`NO_TIME`] on an
/// empty slot.
fn time_left(runtime: &ProductionRuntime, row: &SlotRow) -> String {
    row.recipe.as_ref().map_or_else(
        || NO_TIME.to_string(),
        |recipe| {
            let run = runtime
                .run_of(&row.key, &recipe.id)
                .expect("a configured slot has a run for its recipe");
            slot_time_bar(run).left_text()
        },
    )
}

/// The picked slot's detail as drawn: the recipe table on an empty slot,
/// else Stop and the recipe card at the slot's run.
fn detail_view(runtime: &ProductionRuntime, detail: &SlotDetail) -> ProductionDetailView {
    let row = &detail.row;
    let (_, recipe) = slot_cells(row);
    let running =
        row.recipe
            .as_ref()
            .zip(detail.makes.as_ref())
            .map(|(recipe, (makes, _, count))| {
                let run = runtime
                    .run_of(&row.key, &recipe.id)
                    .expect("a configured slot has a run for its recipe");
                ProductionCardView {
                    stop: VerbView::gated(
                        "Stop",
                        PRODUCTION_STOP.to_string(),
                        &VerbGate::Ready,
                        String::new(),
                    )
                    .expect("Stop always shows"),
                    needs: detail
                        .needs
                        .iter()
                        .map(|need| {
                            let line = RecipeNeed {
                                tally: need_tally(need, run),
                                ..RecipeNeed::count(
                                    &need.name,
                                    Handle::default(),
                                    UiColorType::Text,
                                    need.need,
                                )
                            };
                            ProductionNeedView {
                                item: need.name.clone(),
                                need: need.need,
                                have: line.is_short().then_some(need.have),
                            }
                        })
                        .collect(),
                    time: arrow_words(run),
                    makes: makes.clone(),
                    count: *count,
                }
            });
    ProductionDetailView {
        recipe: recipe.to_string(),
        state: row.state.word(),
        recipes: detail.makes.is_none().then(|| {
            detail
                .recipes
                .iter()
                .map(|(id, item, category)| ProductionRecipeRowView {
                    row: recipe_row_name(id),
                    item: item.clone(),
                    category: category_label(*category),
                })
                .collect()
        }),
        running,
    }
}
