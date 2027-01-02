//! Cargo carried by base ships and stations at zero advancement.

use nova_assets::draft::prelude::RoleCargoPools;
use nova_gameplay::prelude::{CargoDesign, CargoItemEntry};

use super::items::{
    CARBON_ORE, FRAME, HULL_PLATE, IRON_ORE, MEDKIT, PDC_ROUND, RATIONS, STONE_ORE, WATER_ICE,
};
use crate::base_content::items::{RAIL_SLUG, TORPEDO};

const SHIP_INDUSTRIAL: &str = "base/ship_industrial";
const SHIP_CIVILIAN: &str = "base/ship_civilian";
const SHIP_SCAVENGER: &str = "base/ship_scavenger";
const SHIP_ARMORED: &str = "base/ship_armored";
const STATION_RING: &str = "base/station_ring";
const STATION_SPIRE: &str = "base/station_spire";
const STATION_YARD: &str = "base/station_yard";

pub(crate) const OPEN_WORLD_LOOT: &str = "base/open_world_loot";

/// The cargo pools of every base faction profile: one table per ship role,
/// and every station table for a station, since the station role has no
/// archetype selector. The generator rolls one table of a pool per hull.
pub(crate) fn faction_role_cargo() -> RoleCargoPools {
    let pool = |ids: &[&str]| ids.iter().map(|id| (*id).into()).collect();
    RoleCargoPools {
        civilian: pool(&[SHIP_CIVILIAN]),
        industrial: pool(&[SHIP_INDUSTRIAL]),
        scavenger: pool(&[SHIP_SCAVENGER]),
        armored: pool(&[SHIP_ARMORED]),
        station: pool(&[STATION_RING, STATION_SPIRE, STATION_YARD]),
    }
}

pub(crate) fn cargo_catalog() -> Vec<CargoDesign> {
    let table = |id: &str, credits, items: &[(&str, u32, u32)]| CargoDesign {
        id: id.into(),
        items: items
            .iter()
            .map(|&(item, lo, hi)| CargoItemEntry {
                item: item.into(),
                qty: (lo, hi),
                weight: None,
            })
            .collect(),
        credits: Some(credits),
        rolls: 0,
    };
    let station = |id, primary: &str| {
        let mut cargo = table(
            id,
            (10_000, 10_000),
            &[
                (IRON_ORE, 3, 10),
                (STONE_ORE, 3, 10),
                (CARBON_ORE, 3, 10),
                (WATER_ICE, 4, 12),
                (HULL_PLATE, 12, 24),
                (PDC_ROUND, 4_000, 5_000),
                (RATIONS, 6, 18),
                (MEDKIT, 2, 8),
                (RAIL_SLUG, 30, 60),
                (TORPEDO, 4, 10),
            ],
        );
        cargo
            .items
            .iter_mut()
            .filter(|entry| entry.item.as_str() == primary)
            .for_each(|entry| {
                entry.qty.0 *= 2;
                entry.qty.1 *= 2;
            });
        use super::items::{
            ARMOR_PLATE, CAPACITOR, CIRCUIT, COMPOSITE, MECHANISM, NOZZLE, PANEL, REPAIR_KIT,
        };
        cargo.items.extend(
            [
                FRAME,
                PANEL,
                MECHANISM,
                CIRCUIT,
                NOZZLE,
                CAPACITOR,
                ARMOR_PLATE,
                COMPOSITE,
                REPAIR_KIT,
            ]
            .map(|item| CargoItemEntry {
                item: item.into(),
                qty: (4, 10),
                weight: None,
            }),
        );
        cargo
    };
    vec![
        table(
            SHIP_INDUSTRIAL,
            (60, 120),
            &[(IRON_ORE, 1, 4), (STONE_ORE, 1, 4), (RATIONS, 1, 3)],
        ),
        table(
            SHIP_CIVILIAN,
            (80, 160),
            &[(RATIONS, 2, 8), (MEDKIT, 1, 4), (WATER_ICE, 1, 3)],
        ),
        table(
            SHIP_SCAVENGER,
            (60, 120),
            &[(FRAME, 1, 3), (HULL_PLATE, 1, 4)],
        ),
        table(
            SHIP_ARMORED,
            (80, 160),
            &[(PDC_ROUND, 8, 32), (RATIONS, 1, 4), (HULL_PLATE, 1, 3)],
        ),
        station(STATION_RING, RATIONS),
        station(STATION_SPIRE, PDC_ROUND),
        station(STATION_YARD, IRON_ORE),
        CargoDesign {
            id: OPEN_WORLD_LOOT.into(),
            items: [
                (HULL_PLATE, (2, 6), 4),
                (FRAME, (1, 3), 3),
                (PDC_ROUND, (12, 48), 3),
                (RATIONS, (2, 6), 2),
                (MEDKIT, (1, 3), 1),
            ]
            .into_iter()
            .map(|(item, qty, weight)| CargoItemEntry {
                item: item.into(),
                qty,
                weight: Some(weight),
            })
            .collect(),
            credits: None,
            rolls: 1,
        },
    ]
}
