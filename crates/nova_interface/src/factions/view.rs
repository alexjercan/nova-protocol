//! The Factions rows: every civilization the player has met, where it stands,
//! what moves it next and what a Ceasefire with it costs and where.
//!
//! The values are pure functions of the chart, the stance table, the play
//! clock, the dock and the balance ([`FactionsFacts`]), so a Load that
//! restores those restores every row.

use std::collections::{BTreeMap, BTreeSet};

use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ui::prelude::{TableSort, VerbGate};
use nova_world_base::prelude::{
    ceasefire_cr, enemy_neighbours, seeded_lawful, standing, CivilizationField,
};

/// What the Clears column reads: when the standing changes on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClearsType {
    /// Nothing clears on its own.
    Nothing,
    /// Whole play seconds until a provocation ends, or an Enemy the player
    /// made decays to Neutral.
    Left(u64),
    /// An Enemy the seed drew: time never clears it.
    Never,
}

impl ClearsType {
    /// The cell and key value text.
    pub(crate) fn text(self) -> String {
        match self {
            Self::Nothing => "-".to_string(),
            Self::Left(left) => play_time_text(left as f64),
            Self::Never => "Never".to_string(),
        }
    }
}

/// The Ceasefire with one table Enemy: its price and the charted stations
/// that take it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CeasefireView {
    /// The price, in credits ([`ceasefire_cr`]).
    pub(crate) price: u32,
    /// The charted stations that take it, in found order: each by the name
    /// seen on a dock, else by its chart code.
    pub(crate) at: Vec<String>,
    /// The player is docked at one of them.
    pub(crate) here: bool,
    /// The station that takes it nearest the player ship, with its label as
    /// in [`at`](Self::at): the docked one while here.
    pub(crate) nearest: Option<(GeneratedBodyId, String)>,
    /// The player's balance is short of the price.
    pub(crate) short: bool,
    /// The Ceasefire button's gate: ready only docked at a station that
    /// takes it with the price in hand.
    pub(crate) gate: VerbGate,
}

/// One civilization's row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FactionRow {
    /// The civilization.
    pub(crate) civilization: CivilizationId,
    /// Its name.
    pub(crate) name: String,
    /// Its table stance.
    pub(crate) table: StanceType,
    /// A provocation makes it read Enemy while its table stance is not.
    pub(crate) hostile: bool,
    /// When it changes on its own.
    pub(crate) clears: ClearsType,
    /// Offences in the window toward the next step down.
    pub(crate) offences: u32,
    /// Merits toward the next step up.
    pub(crate) merits: u32,
    /// Its charted, living stations the player does not own.
    pub(crate) stations: u32,
    /// Its seeded advancement, in whole percent.
    pub(crate) advancement: u32,
    /// The Ceasefire, for a table Enemy only.
    pub(crate) ceasefire: Option<CeasefireView>,
}

/// One neighbour of the picked civilization.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NeighbourRow {
    /// Its name.
    pub(crate) name: String,
    /// The seeded edge between it and the picked civilization.
    pub(crate) edge: StanceType,
    /// Its table stance and Hostile flag, once met; `None` reads `-`.
    pub(crate) standing: Option<(StanceType, bool)>,
}

/// The picked civilization's detail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FactionDetail {
    /// Its row.
    pub(crate) row: FactionRow,
    /// Its markets refuse contraband.
    pub(crate) lawful: bool,
    /// Its living neighbours, in node order.
    pub(crate) neighbours: Vec<NeighbourRow>,
    /// The player's balance.
    pub(crate) own_credits: u32,
}

/// The Standing filter: every row, or one table stance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FactionsFilter(pub(crate) Option<StanceType>);

impl FactionsFilter {
    /// The filter's options in head order, with their words.
    pub(crate) const OPTIONS: [(Option<StanceType>, &'static str); 4] = [
        (None, "All"),
        (Some(StanceType::Ally), "Ally"),
        (Some(StanceType::Neutral), "Neutral"),
        (Some(StanceType::Enemy), "Enemy"),
    ];

    /// Whether `row` shows under the filter. A filter changes rows only.
    pub(crate) fn shows(self, row: &FactionRow) -> bool {
        self.0.is_none_or(|stance| row.table == stance)
    }
}

/// What the rows read.
pub(crate) struct FactionsFacts<'a> {
    pub(crate) chart: &'a Chart,
    pub(crate) stances: &'a CivilizationStances,
    pub(crate) now: f64,
    /// The station the player is docked at.
    pub(crate) docked_at: Option<&'a GeneratedBodyId>,
    /// The player's balance.
    pub(crate) own_credits: u32,
    /// The distance from the player ship to a charted station, where known.
    pub(crate) distance: &'a dyn Fn(&GeneratedBodyId) -> Option<f32>,
}

/// The civilizations the player has met: every one with a stance record and
/// the civilization of every charted living station, in [`CivilizationId`]
/// order. The Map's Standing list reads the same set.
pub(crate) fn met_civilizations(
    chart: &Chart,
    stances: &CivilizationStances,
) -> BTreeSet<CivilizationId> {
    let mut met: BTreeSet<CivilizationId> = stances.entries().map(|(id, _)| *id).collect();
    met.extend(
        chart
            .stations()
            .iter()
            .filter(|station| !station.derelict)
            .filter_map(|station| station.civilization),
    );
    met
}

/// A civilization's seeded advancement, in whole percent.
pub(crate) fn advancement_percent(civilization: &CivilizationId) -> u32 {
    let advancement = CivilizationField::new(civilization.world_seed)
        .civilization(civilization.node)
        .advancement;
    assert!(advancement.is_finite(), "seeded advancement must be finite");
    (advancement.clamp(0.0, 1.0) * 100.0).round() as u32
}

impl FactionsFacts<'_> {
    /// The charted stations that take a Ceasefire, by the Enemy it ends:
    /// living, not owned, kept by a civilization that does not read Enemy
    /// (it would refuse the dock) and has that Enemy as a neighbour.
    fn takers(&self) -> BTreeMap<CivilizationId, Vec<&ChartStation>> {
        let mut takers: BTreeMap<CivilizationId, Vec<&ChartStation>> = BTreeMap::new();
        for station in self.chart.stations() {
            if station.derelict || station.owned {
                continue;
            }
            let Some(keeper) = station.civilization else {
                continue;
            };
            if standing(self.stances, &keeper, self.now).effective == StanceType::Enemy {
                continue;
            }
            for (enemy, _) in enemy_neighbours(keeper, self.stances) {
                takers.entry(enemy).or_default().push(station);
            }
        }
        takers
    }

    /// The Ceasefire with `enemy` from the stations that take it.
    fn ceasefire(&self, enemy: &CivilizationId, takers: &[&ChartStation]) -> CeasefireView {
        let price = u32::try_from(ceasefire_cr(enemy)).expect("CEASEFIRE_CR's ends fit a balance");
        let code = |station: &ChartStation| {
            station.summary.as_ref().map_or_else(
                || {
                    self.chart
                        .station_code(&station.id)
                        .expect("a charted station has a code")
                },
                |summary| summary.name.clone(),
            )
        };
        let here = takers
            .iter()
            .find(|station| Some(&station.id) == self.docked_at);
        let nearest = here.or_else(|| {
            takers.iter().min_by(|a, b| {
                let far = |station: &ChartStation| (self.distance)(&station.id).unwrap_or(f32::MAX);
                far(a).total_cmp(&far(b))
            })
        });
        let short = self.own_credits < price;
        CeasefireView {
            price,
            at: takers.iter().map(|station| code(station)).collect(),
            here: here.is_some(),
            nearest: nearest.map(|station| (station.id.clone(), code(station))),
            short,
            gate: if here.is_some() && !short {
                VerbGate::Ready
            } else {
                VerbGate::Disabled
            },
        }
    }

    /// `civilization`'s row.
    fn row(
        &self,
        civilization: CivilizationId,
        takers: &BTreeMap<CivilizationId, Vec<&ChartStation>>,
    ) -> FactionRow {
        let standing = standing(self.stances, &civilization, self.now);
        let enemy = standing.table == StanceType::Enemy;
        let clears = if enemy {
            standing
                .decay_left
                .map_or(ClearsType::Never, |left| ClearsType::Left(left as u64))
        } else {
            standing
                .provoked_left
                .map_or(ClearsType::Nothing, |left| ClearsType::Left(left as u64))
        };
        let stations = self
            .chart
            .stations()
            .iter()
            .filter(|station| {
                !station.derelict && !station.owned && station.civilization == Some(civilization)
            })
            .count() as u32;
        FactionRow {
            civilization,
            name: civilization.name(),
            table: standing.table,
            hostile: !enemy && standing.provoked_left.is_some(),
            clears,
            offences: standing.offences,
            merits: standing.merits,
            stations,
            advancement: advancement_percent(&civilization),
            ceasefire: enemy.then(|| {
                self.ceasefire(
                    &civilization,
                    takers.get(&civilization).map_or(&[][..], Vec::as_slice),
                )
            }),
        }
    }

    /// Every met civilization's row, in [`CivilizationId`] order.
    pub(crate) fn rows(&self) -> Vec<FactionRow> {
        let takers = self.takers();
        met_civilizations(self.chart, self.stances)
            .into_iter()
            .map(|civilization| self.row(civilization, &takers))
            .collect()
    }

    /// The detail of `row`: its law, its neighbours and the balance.
    pub(crate) fn detail(&self, row: &FactionRow) -> FactionDetail {
        let field = CivilizationField::new(row.civilization.world_seed);
        let met = met_civilizations(self.chart, self.stances);
        let neighbours = field
            .neighbours(row.civilization.node)
            .into_iter()
            .map(|neighbour| {
                let edge = field
                    .edge(row.civilization.node, neighbour.id.node)
                    .expect("a living neighbour holds an edge");
                let standing = met.contains(&neighbour.id).then(|| {
                    let standing = standing(self.stances, &neighbour.id, self.now);
                    (
                        standing.table,
                        standing.table != StanceType::Enemy && standing.provoked_left.is_some(),
                    )
                });
                NeighbourRow {
                    name: neighbour.id.name(),
                    edge,
                    standing,
                }
            })
            .collect();
        FactionDetail {
            row: row.clone(),
            lawful: seeded_lawful(&row.civilization),
            neighbours,
            own_credits: self.own_credits,
        }
    }
}

/// The rows `filter` shows, in `sort` order. Equal keys fall back to the
/// name.
pub(crate) fn shown_rows(
    rows: &[FactionRow],
    filter: FactionsFilter,
    sort: Option<TableSort>,
) -> Vec<FactionRow> {
    let shown: Vec<&FactionRow> = rows.iter().filter(|row| filter.shows(row)).collect();
    let order = match sort {
        Some(sort) => {
            let keys: Vec<(u32, String)> =
                shown.iter().map(|row| sort_key(row, sort.column)).collect();
            sort.order(&keys)
        }
        None => (0..shown.len()).collect(),
    };
    order.into_iter().map(|at| shown[at].clone()).collect()
}

/// A row's sort key in `column`: the column's figure, then the name.
fn sort_key(row: &FactionRow, column: usize) -> (u32, String) {
    let figure = match column {
        1 => row.table as u32,
        6 => row.advancement,
        _ => 0,
    };
    (figure, row.name.clone())
}

/// The row picked among `shown`: `picked` while it shows, else the first.
pub(crate) fn picked_row(
    shown: &[FactionRow],
    picked: Option<CivilizationId>,
) -> Option<CivilizationId> {
    picked
        .filter(|civilization| shown.iter().any(|row| row.civilization == *civilization))
        .or_else(|| shown.first().map(|row| row.civilization))
}
