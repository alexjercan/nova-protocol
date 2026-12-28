//! The Ships pane's block of the player view ([`crate::observe`]), read off
//! the head, the table and the detail the pane last built
//! ([`ShipsRuntime`]'s view), never off the world: the rows are those the
//! filter shows, and an offer appears only while the table lists it, docked
//! at a living station that refits. No hull or section id appears: the pane
//! prints none.
//!
//! Touch this module when the Ships pane draws a new cell, block or verb.

use bevy::prelude::*;
use nova_gameplay::prelude::cr_digits;
use nova_ui::prelude::{select_option_name, VerbGate};

use super::{
    cargo_cell, condition_text, fee_cell, job_option_name, job_presses, name_tags,
    order_option_name, ore_option_name, rename_target, row_name, shift_line, station_choice,
    station_tag, switch_of,
    targets::{target_field_name, target_remove_name, SHIPS_TARGET_ADD},
    where_cell, DetailView, HeadView, JobPressType, ShipRow, ShipRowKindType, ShipsRuntime,
    CR_UNIT, HIRE_HINT, NO_ROCK, ORDER_OPTIONS, OUT_OF_SECTOR, SHIPS_DISMISS, SHIPS_HIRE,
    SHIPS_HIRE_CANCEL, SHIPS_HIRE_CONFIRM, SHIPS_INFO, SHIPS_JOB_FILTER, SHIPS_STATE_FILTER,
    SHIPS_STATION, SHIPS_STATION_FILTER, SHIPS_SWITCH, SHIP_CREDITS,
};
use crate::{
    observe::{
        ChoiceView, HireOfferView, OptionView, SelectView, ShipDetailView, ShipRowView,
        ShipsPaneView, TradeTargetRowView, TradeTargetsView, VerbStateType, VerbView,
    },
    rename::HULL_RENAME,
};

/// The Ships pane as last built; `None` until the pane built its head and
/// table.
pub(crate) fn observe_ships(world: &World) -> Option<ShipsPaneView> {
    let runtime = world.get_resource::<ShipsRuntime>()?;
    let view = &runtime.view;
    let head = view.head.as_ref()?;
    let (rows, picked, _) = view.table.as_ref()?;
    let (station, job, state) = head_selects(head);
    Some(ShipsPaneView {
        station,
        job,
        state,
        rows: rows
            .iter()
            .map(|row| row_view(row, picked.as_ref() == Some(&row.key)))
            .collect(),
        detail: view
            .detail
            .as_ref()
            .map(|detail| detail_view(detail, runtime.amount)),
    })
}

/// A select named `select` of `labels`, `at` picked.
fn select_view<'a>(
    select: &str,
    labels: impl IntoIterator<Item = &'a str>,
    at: usize,
) -> SelectView {
    SelectView {
        select: select.to_string(),
        options: labels
            .into_iter()
            .enumerate()
            .map(|(index, label)| OptionView {
                label: label.to_string(),
                button: select_option_name(label),
                selected: index == at,
            })
            .collect(),
    }
}

/// The head's Station, Job and State selects.
fn head_selects(head: &HeadView) -> (SelectView, SelectView, SelectView) {
    let (jobs, job_at) = head.job_options();
    (
        select_view(
            SHIPS_STATION_FILTER,
            head.stations.iter().map(|(_, name)| name.as_str()),
            head.station_at,
        ),
        select_view(
            SHIPS_JOB_FILTER,
            jobs.iter().map(|(_, label)| *label),
            job_at,
        ),
        select_view(
            SHIPS_STATE_FILTER,
            head.states.iter().map(String::as_str),
            head.state_at,
        ),
    )
}

/// A figure and its unit as a cell prints them: `1,200 cr`.
fn with_unit(figure: String, unit: &str) -> String {
    if unit.is_empty() {
        figure
    } else {
        format!("{figure} {unit}")
    }
}

/// One table row as its cells print it.
fn row_view(row: &ShipRow, picked: bool) -> ShipRowView {
    let (place, range) = where_cell(row);
    let fee = fee_cell(row);
    ShipRowView {
        row: row_name(row),
        ship: row.name.clone(),
        tags: name_tags(row),
        station: station_tag(row).0,
        job: row.job.word(),
        state: row.state,
        state_hint: row.state_hint.clone().unwrap_or_default(),
        place: with_unit(place, range),
        cargo: cargo_cell(row)
            .map_or_else(|| "-".to_string(), |(cargo, unit)| with_unit(cargo, unit)),
        integrity: row
            .condition
            .map_or_else(|| "-".to_string(), condition_text),
        short: fee.as_ref().is_some_and(|(_, short)| *short),
        fee: fee.map_or_else(|| "-".to_string(), |(fee, _)| with_unit(fee, CR_UNIT)),
        offer: row.job.is_offer(),
        picked,
    }
}

/// A segment or list option.
fn choice(label: &str, button: String, selected: bool, off: bool, hint: &str) -> ChoiceView {
    ChoiceView {
        label: label.to_string(),
        button,
        selected,
        state: if off {
            VerbStateType::Disabled
        } else {
            VerbStateType::Ready
        },
        hint: hint.to_string(),
    }
}

/// The detail panel as drawn, its Credits row at `amount`.
fn detail_view(detail: &DetailView, amount: u32) -> ShipDetailView {
    let row = &detail.row;
    let info = match row.live_hull() {
        Some(_) => VerbView::gated(
            "Info",
            SHIPS_INFO.to_string(),
            &VerbGate::Ready,
            String::new(),
        ),
        None => VerbView::gated(
            "Info",
            SHIPS_INFO.to_string(),
            &VerbGate::Disabled,
            OUT_OF_SECTOR.to_string(),
        ),
    }
    .expect("Info always shows");
    let jobs = job_presses(row)
        .into_iter()
        .map(|(job, press)| {
            let (selected, off, hint) = match press {
                JobPressType::Lit => (true, false, ""),
                JobPressType::Off(why) => (false, true, why.unwrap_or_default()),
                JobPressType::Raise(_) => (false, false, ""),
            };
            choice(job.word(), job_option_name(job), selected, off, hint)
        })
        .collect();
    let mut view = ShipDetailView {
        name: row.name.clone(),
        rename: rename_target(row).map(|_| HULL_RENAME.to_string()),
        hired: row.hired,
        state: row.state,
        state_hint: row.state_hint.clone().unwrap_or_default(),
        info,
        switch: switch_of(row).and_then(|(_, gate)| {
            VerbView::gated("Switch", SHIPS_SWITCH.to_string(), &gate, String::new())
        }),
        jobs,
        station: None,
        order: Vec::new(),
        ores: Vec::new(),
        credits: detail
            .credits
            .map(|(_, picker)| SHIP_CREDITS.view(picker, amount)),
        targets: None,
        dismiss: None,
        hire: None,
    };
    match &row.kind {
        ShipRowKindType::Worker {
            station,
            stations,
            ores,
            targets,
            ..
        } => {
            if !stations.is_empty() {
                view.station = Some(select_view(
                    SHIPS_STATION,
                    stations.iter().map(|(_, name)| name.as_str()),
                    station_choice(station, stations),
                ));
            }
            if let Some(ores) = ores {
                view.ores = ores
                    .options
                    .iter()
                    .enumerate()
                    .map(|(at, option)| {
                        let hint = if option.open { "" } else { NO_ROCK };
                        choice(
                            &option.label,
                            ore_option_name(&option.ore),
                            at == ores.chosen,
                            !option.open,
                            hint,
                        )
                    })
                    .collect();
            }
            view.targets = targets.as_ref().map(|targets| TradeTargetsView {
                rows: targets
                    .rows
                    .iter()
                    .map(|target| TradeTargetRowView {
                        item: target.name.clone(),
                        have: target.have,
                        target: target.target,
                        next: target.next.text(),
                        field: target_field_name(&target.item),
                        remove: target_remove_name(&target.item),
                    })
                    .collect(),
                add: SHIPS_TARGET_ADD.to_string(),
            });
        }
        ShipRowKindType::Fleet { order, .. } => {
            view.order = ORDER_OPTIONS
                .iter()
                .map(|(option, word, hint)| {
                    choice(word, order_option_name(word), option == order, false, hint)
                })
                .collect();
            if row.hired {
                view.dismiss = VerbView::gated(
                    "Dismiss",
                    SHIPS_DISMISS.to_string(),
                    &VerbGate::Ready,
                    String::new(),
                );
            }
        }
        ShipRowKindType::Parked { .. } => {}
        ShipRowKindType::Hire {
            fee_cr,
            shift,
            hire,
            short,
            ..
        } => {
            let asking = detail.hire_confirm;
            let verb = if asking {
                VerbView::gated("Hire", SHIPS_HIRE_CONFIRM.to_string(), hire, String::new())
            } else {
                VerbView::gated("Hire", SHIPS_HIRE.to_string(), hire, HIRE_HINT.to_string())
            };
            view.hire = Some(HireOfferView {
                fee: with_unit(cr_digits(u64::from(*fee_cr)), CR_UNIT),
                short: *short,
                shift: shift_line(shift),
                asking,
                hire: verb,
                cancel: asking.then(|| SHIPS_HIRE_CANCEL.to_string()),
            });
        }
    }
    view
}
