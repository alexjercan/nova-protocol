//! The Map's standing facts: where every civilization the player has met
//! stands, and the fine that clears an Enemy.
//!
//! With nothing picked the detail panel's Standing section lists one row per
//! civilization in [`CivilizationStances::entries`] or charted as a living
//! station's owner ([`standing_rows`]): its name, seeded advancement, table
//! stance and compact detail labels. A living, unowned station picked adds
//! a Fines section: a row per Enemy neighbour of its civilization
//! ([`enemy_neighbours`]) with its fine and a Pay fine button
//! ([`fine_rows`]). The button shows only docked at that station, and is
//! disabled with the fine painted red while the balance is short of it. A
//! click raises [`StanceSettleCommand`], which
//! [`apply_station_settle_commands`](super::apply_station_settle_commands)
//! applies at the docked station.
//!
//! Touch this module when changing what the Standing and Fines sections
//! show.

use std::collections::BTreeSet;

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::prelude::VerbGate;
use nova_world_base::prelude::{enemy_neighbours, standing, CivilizationField};

use super::{chart_mark_code, MapChartMarkType, StanceSettleCommand};

/// One civilization's standing, as the Standing section draws it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StandingRowView {
    /// The civilization's name.
    pub(crate) name: String,
    /// Its seeded advancement, in whole percent.
    pub(crate) advancement: u32,
    /// Its table stance.
    pub(crate) table: StanceType,
    /// The compact detail labels that apply, in [`stance_details`] order.
    pub(crate) details: Vec<String>,
}

/// One Enemy neighbour of a picked station's civilization, as the Fines
/// section draws it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FineRowView {
    /// The civilization the fine settles with.
    pub(crate) civilization: CivilizationId,
    /// The fine, in credits.
    pub(crate) fine: u32,
    /// The player's balance is short of it.
    pub(crate) short: bool,
    /// Its Pay fine button's gate.
    pub(crate) gate: VerbGate,
}

/// The chart mark codes of every charted living, not-owned station that
/// admits the player at `now` and whose civilization's Enemy neighbours name
/// `enemy`, and the fine those stations take: the same figure for each,
/// since the fine is a function of `enemy` alone. A station whose own
/// civilization reads Enemy refuses the dock, so it takes no fine.
fn fine_takers(
    chart: &Chart,
    jobs: &Jobs,
    stances: &CivilizationStances,
    enemy: CivilizationId,
    now: f64,
) -> (Vec<String>, Option<u32>) {
    let mut codes = Vec::new();
    let mut fine = None;
    for station in chart.stations() {
        if station.derelict || station.owned {
            continue;
        }
        let Some(civilization) = station.civilization else {
            continue;
        };
        if standing(stances, &civilization, now).effective == StanceType::Enemy {
            continue;
        }
        let Some((_, found)) = enemy_neighbours(civilization, stances)
            .into_iter()
            .find(|(id, _)| *id == enemy)
        else {
            continue;
        };
        fine = Some(found);
        codes.push(
            chart_mark_code(chart, jobs, &MapChartMarkType::Station(station.id.clone()))
                .expect("a charted station has a mark code"),
        );
    }
    (codes, fine)
}

/// The compact detail labels of `civilization`'s standing that apply, in
/// order: a live provocation, an Enemy's decay or seeded note, an Enemy's
/// fine and where it is taken, offences, merits.
fn stance_details(
    chart: &Chart,
    jobs: &Jobs,
    stances: &CivilizationStances,
    civilization: CivilizationId,
    now: f64,
) -> (StanceType, Vec<String>) {
    let standing = standing(stances, &civilization, now);
    let mut details = Vec::new();
    if let Some(left) = standing.provoked_left {
        details.push(format!("Hostile {}", play_time_text(left)));
    }
    if standing.table == StanceType::Enemy {
        details.push(match standing.decay_left {
            Some(left) => format!("Clears {}", play_time_text(left)),
            None => "Seeded".to_string(),
        });
        let (codes, fine) = fine_takers(chart, jobs, stances, civilization, now);
        if let Some(fine) = fine {
            details.push(format!(
                "Fine {} at {}",
                cr_text(u64::from(fine)),
                codes.join(", ")
            ));
        }
    }
    if standing.offences > 0 {
        details.push(format!("Offences {}/{OFFENCE_STEP}", standing.offences));
    }
    if standing.merits > 0 {
        details.push(format!("Merits {}/{MERIT_STEP}", standing.merits));
    }
    (standing.table, details)
}

/// `civilization`'s row of the Standing section.
pub(crate) fn standing_row(
    chart: &Chart,
    jobs: &Jobs,
    stances: &CivilizationStances,
    civilization: CivilizationId,
    now: f64,
) -> StandingRowView {
    let (table, details) = stance_details(chart, jobs, stances, civilization, now);
    let advancement = CivilizationField::new(civilization.world_seed)
        .civilization(civilization.node)
        .advancement;
    assert!(advancement.is_finite(), "seeded advancement must be finite");
    StandingRowView {
        name: civilization.name(),
        advancement: (advancement.clamp(0.0, 1.0) * 100.0).round() as u32,
        table,
        details,
    }
}

/// The Standing rows: one per civilization in the union of
/// [`CivilizationStances::entries`] and the civilization of every charted,
/// living station, in [`CivilizationId`] order.
pub(crate) fn standing_rows(
    chart: &Chart,
    jobs: &Jobs,
    stances: &CivilizationStances,
    now: f64,
) -> Vec<StandingRowView> {
    let mut civs: BTreeSet<CivilizationId> = stances.entries().map(|(id, _)| *id).collect();
    for station in chart.stations() {
        if !station.derelict {
            if let Some(civilization) = station.civilization {
                civs.insert(civilization);
            }
        }
    }
    civs.into_iter()
        .map(|civilization| standing_row(chart, jobs, stances, civilization, now))
        .collect()
}

/// The Fines rows of a picked station whose civilization is
/// `civilization`: one per Enemy neighbour. Pay fine shows only while the
/// player is docked there, and is disabled while `own_credits` is short.
pub(crate) fn fine_rows(
    stances: &CivilizationStances,
    civilization: CivilizationId,
    docked_here: bool,
    own_credits: u32,
) -> Vec<FineRowView> {
    enemy_neighbours(civilization, stances)
        .into_iter()
        .map(|(enemy, fine)| {
            let short = own_credits < fine;
            let gate = match (docked_here, short) {
                (false, _) => VerbGate::Hidden,
                (true, true) => VerbGate::Disabled,
                (true, false) => VerbGate::Ready,
            };
            FineRowView {
                civilization: enemy,
                fine,
                short,
                gate,
            }
        })
        .collect()
}

/// Raise a [`StanceSettleCommand`] for `civilization` when its Pay fine
/// button is activated. The press is silent: the Map's outcome cue is the
/// one sound.
pub(crate) fn on_pay_fine_button(
    civilization: CivilizationId,
) -> impl FnMut(On<Activate>, MessageWriter<StanceSettleCommand>) {
    move |_activate, mut settles| {
        settles.write(StanceSettleCommand { civilization });
    }
}
