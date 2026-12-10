//! The Factions rows: every civilization the player has met, where it stands,
//! when that clears and what a Ceasefire with it costs.
//!
//! The values are pure functions of the stance table, the play clock and
//! the balance ([`FactionsFacts`]), so a Load that restores those restores
//! every row.

use nova_gameplay::prelude::*;
use nova_ui::prelude::{TableSort, VerbGate};
use nova_world_base::prelude::{ceasefire_cr, standing, CivilizationField};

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

/// The Ceasefire with one table Enemy: its price and whether the balance
/// holds it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CeasefireView {
    /// The price, in credits ([`ceasefire_cr`]).
    pub(crate) price: u32,
    /// The player's balance is short of the price.
    pub(crate) short: bool,
    /// The Ceasefire button's gate: ready with the price in hand, docked or
    /// not; disabled while short, as the red Price shows.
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
}

/// The picked civilization's detail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FactionDetail {
    /// Its row.
    pub(crate) row: FactionRow,
    /// Its living neighbours, in node order.
    pub(crate) neighbours: Vec<NeighbourRow>,
}

/// The Relation filter: every row, or one table stance.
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
    pub(crate) stances: &'a CivilizationStances,
    pub(crate) now: f64,
    /// The player's balance.
    pub(crate) own_credits: u32,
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
    /// The Ceasefire with `enemy`.
    fn ceasefire(&self, enemy: &CivilizationId) -> CeasefireView {
        let price = u32::try_from(ceasefire_cr(enemy)).expect("CEASEFIRE_CR's ends fit a balance");
        let short = self.own_credits < price;
        let gate = if short {
            VerbGate::Disabled
        } else {
            VerbGate::Ready
        };
        CeasefireView { price, short, gate }
    }

    /// `civilization`'s row.
    fn row(&self, civilization: CivilizationId) -> FactionRow {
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
        FactionRow {
            civilization,
            name: civilization.name(),
            table: standing.table,
            hostile: !enemy && standing.provoked_left.is_some(),
            clears,
            advancement: advancement_percent(&civilization),
            ceasefire: enemy.then(|| self.ceasefire(&civilization)),
        }
    }

    /// Every met civilization's row, in [`CivilizationId`] order.
    pub(crate) fn rows(&self) -> Vec<FactionRow> {
        self.stances
            .met()
            .iter()
            .map(|civilization| self.row(*civilization))
            .collect()
    }

    /// The detail of `row`: its neighbours.
    pub(crate) fn detail(&self, row: &FactionRow) -> FactionDetail {
        let field = CivilizationField::new(row.civilization.world_seed);
        let neighbours = field
            .neighbours(row.civilization.node)
            .into_iter()
            .map(|neighbour| {
                let edge = field
                    .edge(row.civilization.node, neighbour.id.node)
                    .expect("a living neighbour holds an edge");
                NeighbourRow {
                    name: neighbour.id.name(),
                    edge,
                }
            })
            .collect();
        FactionDetail {
            row: row.clone(),
            neighbours,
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
        3 => row.advancement,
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
