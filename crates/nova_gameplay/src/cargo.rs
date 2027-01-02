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

    /// Resolve a table that can be used to fill loose cargo canisters.
    ///
    /// # Errors
    ///
    /// The table is absent or [`CargoDesign::canister_loot_faults`] refuses it.
    pub fn canister_loot(
        &self,
        id: &CargoDesignId,
        items: &GameItems,
    ) -> Result<&CargoDesign, String> {
        let table = self
            .get(id)
            .ok_or_else(|| format!("unknown loot table '{id}'"))?;
        let faults = table.canister_loot_faults(items);
        if faults.is_empty() {
            Ok(table)
        } else {
            Err(faults.join("; "))
        }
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
        let total = self.total_weight();
        for entry in self.items.iter().filter(|entry| entry.weight.is_none()) {
            add(entry, rng);
        }
        if total > 0 {
            for _ in 0..self.rolls {
                add(self.pick_weighted(total, rng), rng);
            }
        }
        let credits = self.credits.map_or(0, |(min, max)| {
            scaled(f64::from(rng.random_range(min..=max)), credit_scale)
        });
        (ShipInventoryStock::new(stock), credits)
    }

    /// Refuse a cargo table that cannot fill one loose canister per roll.
    /// Loot tables contain one weighted roll, no credit payout and no
    /// guaranteed stock. They use authored quantities without advancement.
    pub fn canister_loot_faults(&self, items: &GameItems) -> Vec<String> {
        let mut faults = Vec::new();
        if self.rolls != 1 || self.credits.is_some() || self.items.is_empty() {
            faults.push(format!(
                "loot table '{}' must have items, one roll and no credits",
                self.id
            ));
        }
        for entry in &self.items {
            if !entry.weight.is_some_and(|weight| weight > 0) {
                faults.push(format!(
                    "loot table '{}' needs a positive weight for '{}'",
                    self.id, entry.item
                ));
            }
            if entry.qty.0 == 0 || entry.qty.0 > entry.qty.1 {
                faults.push(format!(
                    "loot table '{}' has invalid quantity bounds {:?} for '{}'",
                    self.id, entry.qty, entry.item
                ));
            }
            match items.get(&entry.item) {
                None => faults.push(format!(
                    "loot table '{}' names unknown item '{}'",
                    self.id, entry.item
                )),
                Some(item)
                    if item.stack_mass_g(entry.qty.1) > u64::from(CARGO_CANISTER_MAX_MASS_G) =>
                {
                    faults.push(format!(
                        "loot table '{}' can put more than {} g of '{}' in one canister",
                        self.id, CARGO_CANISTER_MAX_MASS_G, entry.item
                    ));
                }
                Some(_) => {}
            }
        }
        faults
    }

    /// Roll one loose canister from a table checked by
    /// [`Self::canister_loot_faults`].
    ///
    /// # Panics
    ///
    /// If there is no positive weight to draw or the chosen stack does not fit.
    pub fn roll_canister_loot<R: Rng>(&self, items: &GameItems, rng: &mut R) -> CargoCanister {
        let entry = self.pick_weighted(self.total_weight(), rng);
        let count = rng.random_range(entry.qty.0..=entry.qty.1);
        CargoCanister::new(items, &entry.item, count)
    }

    fn total_weight(&self) -> u64 {
        self.items
            .iter()
            .filter_map(|entry| entry.weight)
            .map(u64::from)
            .sum()
    }

    fn pick_weighted<R: Rng>(&self, total: u64, rng: &mut R) -> &CargoItemEntry {
        let mut draw = rng.random_range(0..total);
        for entry in &self.items {
            if let Some(weight) = entry.weight.map(u64::from) {
                if draw < weight {
                    return entry;
                }
                draw -= weight;
            }
        }
        unreachable!("the cargo weight total comes from the same entries")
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
    fn loose_loot_rejects_an_invalid_table_before_rolling() {
        let items = crate::test_support::test_items();
        let mut table = CargoDesign {
            id: "test/loot".into(),
            items: vec![CargoItemEntry {
                item: "base/IronOre".into(),
                qty: (1, 4),
                weight: Some(1),
            }],
            credits: None,
            rolls: 1,
        };
        assert!(table.canister_loot_faults(&items).is_empty());
        let mut rng = StdRng::seed_from_u64(42);
        let loot = table.roll_canister_loot(&items, &mut rng);
        let mut stacks = loot.stacks();
        let (item, count) = stacks.next().expect("one loot stack");
        assert!(stacks.next().is_none());
        assert_eq!(item.as_str(), "base/IronOre");
        assert!((1..=4).contains(&count));

        table.items[0].weight = Some(0);
        table.items[0].qty = (0, u32::MAX);
        table.credits = Some((0, 0));
        table.rolls = 2;
        assert_eq!(table.canister_loot_faults(&items).len(), 4);
    }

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
