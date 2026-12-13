//! Named cargo tables for generated holds and station scarcity.

use std::{collections::BTreeMap, fmt};

use bevy::prelude::*;
use nova_lang::expr::eval_expr;
use rand::{Rng, RngExt};

use crate::{inventory::prelude::*, nova_world::GameCargoConsts};

/// Cargo catalog and runtime helpers.
pub mod prelude {
    pub use super::{CargoDesign, CargoDesignId, CargoItemEntry, GameCargoTables};
}

/// The authored ID of a cargo table.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
pub struct CargoDesignId(pub String);

impl CargoDesignId {
    /// The ID as authored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for CargoDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_owned())
    }
}

impl fmt::Display for CargoDesignId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One guaranteed or weighted item in a cargo table.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct CargoItemEntry {
    /// Item in the merged item catalog.
    pub item: ItemDesignId,
    /// Inclusive quantity bounds at zero advancement.
    pub qty: (u32, u32),
    /// Draw weight, or `None` for guaranteed stock.
    pub weight: Option<u32>,
}

/// Starting items and credits from one authored table.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct CargoDesign {
    /// Table ID.
    pub id: CargoDesignId,
    /// Guaranteed and weighted entries in draw order.
    pub items: Vec<CargoItemEntry>,
    /// Inclusive starting credits, absent for zero credits.
    pub credits: Option<(u32, u32)>,
    /// Number of weighted draws with replacement.
    pub rolls: u32,
}

/// Cargo tables merged by authored ID.
#[derive(Resource, Clone, Debug, Default)]
pub struct GameCargoTables {
    /// Named tables by ID.
    pub tables: BTreeMap<CargoDesignId, CargoDesign>,
    /// Cargo selection by faction palette ID and authored role.
    pub factions: BTreeMap<String, BTreeMap<String, Vec<CargoDesignId>>>,
    /// Scaling constants pinned with these tables.
    pub constants: GameCargoConsts,
}

impl GameCargoTables {
    /// Builds a catalog from authored tables with the base scaling constants.
    pub fn new(tables: impl IntoIterator<Item = CargoDesign>) -> Self {
        Self {
            tables: tables
                .into_iter()
                .map(|table| (table.id.clone(), table))
                .collect(),
            ..Self::default()
        }
    }

    /// Looks up a table by its authored ID.
    pub fn get(&self, id: &CargoDesignId) -> Option<&CargoDesign> {
        self.tables.get(id)
    }
}

impl CargoDesign {
    /// Rolls a starting hold and credit balance using the caller's seeded stream.
    pub fn roll<R: Rng>(
        &self,
        constants: &GameCargoConsts,
        adv: f32,
        rng: &mut R,
    ) -> (ShipInventoryStock, u32) {
        let vars = BTreeMap::from([("adv", f64::from(adv.clamp(0.0, 1.0)))]);
        let qty_scale = eval_expr(&constants.0.item_qty_adv_scale, &vars)
            .expect("validated cargo quantity scale");
        let credit_scale =
            eval_expr(&constants.0.credits_adv_scale, &vars).expect("validated cargo credit scale");
        let mut stock = BTreeMap::<_, u32>::new();
        let mut add = |entry: &CargoItemEntry, rng: &mut R| {
            let count = scaled(
                f64::from(rng.random_range(entry.qty.0..=entry.qty.1)),
                qty_scale,
            );
            if count > 0 {
                let held = stock.entry(entry.item.clone()).or_default();
                *held = held.checked_add(count).expect("cargo quantity overflow");
            }
        };
        let mut total = 0u64;
        for entry in &self.items {
            if let Some(weight) = entry.weight {
                total += u64::from(weight);
            } else {
                add(entry, rng);
            }
        }
        if total > 0 {
            for _ in 0..self.rolls {
                let mut draw = rng.random_range(0..total);
                for entry in &self.items {
                    if let Some(weight) = entry.weight.map(u64::from) {
                        if draw < weight {
                            add(entry, rng);
                            break;
                        }
                        draw -= weight;
                    }
                }
            }
        }
        let credits = self.credits.map_or(0, |(min, max)| {
            scaled(f64::from(rng.random_range(min..=max)), credit_scale)
        });
        (ShipInventoryStock::new(stock), credits)
    }

    /// Returns each item's scaled midpoint target, independent of the spawn roll.
    pub fn station_targets(
        &self,
        constants: &GameCargoConsts,
        adv: f32,
    ) -> BTreeMap<ItemDesignId, u32> {
        let vars = BTreeMap::from([("adv", f64::from(adv.clamp(0.0, 1.0)))]);
        let scale = eval_expr(&constants.0.item_qty_adv_scale, &vars)
            .expect("validated cargo quantity scale");
        let mut target = BTreeMap::<_, u32>::new();
        for entry in &self.items {
            let midpoint = f64::midpoint(f64::from(entry.qty.0), f64::from(entry.qty.1));
            let count = scaled(midpoint, scale);
            if count > 0 {
                let held = target.entry(entry.item.clone()).or_default();
                *held = held.checked_add(count).expect("cargo target overflow");
            }
        }
        target
    }
}

fn scaled(base: f64, scale: f64) -> u32 {
    let value = (base * scale.max(0.0)).round();
    assert!(value <= f64::from(u32::MAX), "scaled cargo exceeds u32");
    value as u32
}

#[cfg(test)]
mod tests {
    use rand::{rngs::StdRng, SeedableRng};

    use super::*;

    #[test]
    fn rolled_cargo_and_station_midpoints_scale_independently() {
        let table = CargoDesign {
            id: "test/cargo".into(),
            items: vec![
                CargoItemEntry {
                    item: "ore".into(),
                    qty: (2, 4),
                    weight: None,
                },
                CargoItemEntry {
                    item: "parts".into(),
                    qty: (2, 2),
                    weight: Some(5),
                },
            ],
            rolls: 3,
            credits: Some((20, 20)),
        };
        let constants = GameCargoConsts::default();
        let roll = |adv| table.roll(&constants, adv, &mut StdRng::seed_from_u64(7));
        let (base, zero) = roll(0.0);
        let (grown, full) = roll(1.0);
        assert_eq!((zero, full), (20, 80));
        let base: BTreeMap<_, _> = base.stacks().collect();
        let grown: BTreeMap<_, _> = grown.stacks().collect();
        assert_eq!(base[&ItemDesignId::from("parts")], 6);
        for (item, count) in base {
            assert_eq!(grown[item], count * 2);
        }
        assert_eq!(
            table.station_targets(&constants, 1.0),
            BTreeMap::from([("ore".into(), 6), ("parts".into(), 4),])
        );
    }
}
