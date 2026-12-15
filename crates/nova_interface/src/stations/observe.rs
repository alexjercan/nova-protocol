//! The Stations pane's block of the player view ([`crate::observe`]), read
//! off the list and the detail the pane last built ([`StationsRuntime`]'s
//! view), never off the world: a station shows only while the list holds
//! it, docked at it or owned. No station id appears: the pane prints none.
//!
//! Touch this module when the Stations pane draws a new block, cell or verb.

use bevy::prelude::*;
use nova_gameplay::prelude::cr_digits;
use nova_ui::prelude::VerbGate;

use super::{
    fill_line, production_bonus_tip, relation_tag, row_name, row_tags, running_line,
    show_inventory_gate, slot_cells, worker_fee, CreditPicker, DetailView, DockedView, OwnedView,
    StationsRuntime, CREDIT_VERBS, STATIONS_BUY_SLOT, STATIONS_CREDITS, STATIONS_SHOW_INVENTORY,
    STATIONS_SHOW_ON_MAP, STATIONS_SHOW_PRODUCTION, STATIONS_SHOW_SHIPS, STATIONS_SWITCH,
};
use crate::{
    deals::{STATION_BUY_BUTTON, STATION_BUY_CANCEL_BUTTON},
    inventory::category_label,
    observe::{
        DockedStationView, OwnedStationView, StationCreditsView, StationInventoryView,
        StationListRowView, StationProductionView, StationShipsView, StationSlotView,
        StationStockView, StationWorkerView, StationsPaneView, VerbView,
    },
    rename::HULL_RENAME,
    ships::mass_text,
    slot_buy::slot_buy_view,
};

/// The Stations pane as last built; `None` until the pane built its list
/// and detail.
pub(crate) fn observe_stations(world: &World) -> Option<StationsPaneView> {
    let runtime = world.get_resource::<StationsRuntime>()?;
    let (rows, picked) = runtime.view.rows.as_ref()?;
    let detail = runtime.view.detail.as_ref()?;
    let (owned, docked) = match detail {
        DetailView::Empty => (None, None),
        DetailView::Owned(owned) => (Some(owned_view(owned, runtime.amount)), None),
        DetailView::Docked(docked) => (None, Some(docked_view(docked))),
    };
    Some(StationsPaneView {
        rows: rows
            .iter()
            .map(|row| StationListRowView {
                row: row_name(row),
                name: row.name.clone(),
                tags: row_tags(row).into_iter().map(|(word, _)| word).collect(),
                picked: picked.as_ref() == Some(&row.pick),
            })
            .collect(),
        owned,
        docked,
    })
}

/// A verb the pane always draws.
fn shown(word: &'static str, name: &str, gate: &VerbGate) -> VerbView {
    VerbView::gated(word, name.to_string(), gate, String::new())
        .unwrap_or_else(|| panic!("{name} always shows"))
}

/// An owned station's hub as drawn, its Credits row at `amount`.
fn owned_view(view: &OwnedView, amount: u32) -> OwnedStationView {
    let picker = CreditPicker {
        station_cr: view.credits_cr,
        player_cr: view.player_cr,
    };
    OwnedStationView {
        name: view.name.clone(),
        rename: HULL_RENAME.to_string(),
        show_on_map: shown("Show on map", STATIONS_SHOW_ON_MAP, &VerbGate::Ready),
        switch: view
            .switch
            .map(|_| shown("Switch", STATIONS_SWITCH, &VerbGate::Ready)),
        credits: StationCreditsView {
            station: format!("{} cr", cr_digits(u64::from(view.credits_cr))),
            short: picker.station_short(amount),
            amount,
            field: format!("{STATIONS_CREDITS}Field"),
            max: format!("{STATIONS_CREDITS}Max"),
            verbs: CREDIT_VERBS
                .iter()
                .map(|(name, word, inward)| shown(word, name, &picker.gate(*inward, amount)))
                .collect(),
        },
        production: StationProductionView {
            running: running_line(view),
            bonuses: production_bonus_tip(view),
            show: shown(
                "Show in Production",
                STATIONS_SHOW_PRODUCTION,
                &VerbGate::Ready,
            ),
            slots: view
                .slots
                .iter()
                .map(|row| {
                    let (slot, recipe) = slot_cells(row);
                    StationSlotView {
                        slot,
                        recipe: recipe.to_string(),
                        state: row.state.word(),
                        missing: row.missing.clone(),
                    }
                })
                .collect(),
            add: view
                .add_slot
                .as_ref()
                .map(|add| slot_buy_view(STATIONS_BUY_SLOT.to_string(), add, view.slot_armed)),
        },
        inventory: StationInventoryView {
            fill: fill_line(view),
            stacks: view
                .heaviest
                .iter()
                .map(|stock| {
                    let (weight, unit) = mass_text(stock.grams);
                    StationStockView {
                        item: stock.name.clone(),
                        category: category_label(stock.category),
                        have: stock.count,
                        weight: format!("{weight} {unit}"),
                    }
                })
                .collect(),
            show: shown(
                "Show in Inventory",
                STATIONS_SHOW_INVENTORY,
                &show_inventory_gate(view),
            ),
        },
        ships: StationShipsView {
            show: shown("Show in Ships", STATIONS_SHOW_SHIPS, &VerbGate::Ready),
            workers: view
                .ships
                .iter()
                .map(|(ship, state, _, fee)| StationWorkerView {
                    ship: ship.clone(),
                    state,
                    fee: worker_fee(*fee),
                    short: fee.is_some_and(|(_, short)| short),
                })
                .collect(),
        },
    }
}

/// The docked station the player does not own, as drawn: Buy station and
/// its ask only while it has a price.
fn docked_view(view: &DockedView) -> DockedStationView {
    let price = view
        .price_cr
        .map(|price| format!("{} cr", cr_digits(price)));
    let (buy, cancel) = match (&price, view.confirming) {
        (None, _) => (None, None),
        (Some(_), false) => (
            VerbView::gated(
                "Buy station",
                STATION_BUY_BUTTON.to_string(),
                &view.buy,
                String::new(),
            ),
            None,
        ),
        (Some(_), true) => (
            Some(shown("Confirm", STATION_BUY_BUTTON, &VerbGate::Ready)),
            Some(STATION_BUY_CANCEL_BUTTON.to_string()),
        ),
    };
    DockedStationView {
        name: view.name.clone(),
        civilization: view.civilization.clone(),
        relation: view.relation.map(|relation| relation_tag(relation).0),
        price,
        short: view.short,
        asking: view.confirming,
        buy,
        cancel,
    }
}
