//! Cargo carried by base ships and stations at zero advancement.

use nova_gameplay::prelude::{CargoDesign, CargoItemEntry};

use super::items::{
    CARBON_ORE, HULL_PLATE, IRON_ORE, MEDKIT, PDC_ROUND, RATIONS, SALVAGED_PARTS, STONE_ORE,
    WATER_ICE,
};
use crate::base_content::items::{RAIL_SLUG, TORPEDO};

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
                (SALVAGED_PARTS, 2, 8),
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
            ARMOR_PLATE, CAPACITOR, CIRCUIT, COMPOSITE, FRAME, MECHANISM, NOZZLE, PANEL, REPAIR_KIT,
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
    let mut tables = vec![
        table(
            "base/ship_industrial",
            (60, 120),
            &[(IRON_ORE, 1, 4), (STONE_ORE, 1, 4), (RATIONS, 1, 3)],
        ),
        table(
            "base/ship_civilian",
            (80, 160),
            &[(RATIONS, 2, 8), (MEDKIT, 1, 4), (WATER_ICE, 1, 3)],
        ),
        table(
            "base/ship_scavenger",
            (60, 120),
            &[(SALVAGED_PARTS, 1, 3), (HULL_PLATE, 1, 4)],
        ),
        table(
            "base/ship_armored",
            (80, 160),
            &[(PDC_ROUND, 8, 32), (RATIONS, 1, 4), (HULL_PLATE, 1, 3)],
        ),
        station("base/station_ring", RATIONS),
        station("base/station_spire", PDC_ROUND),
        station("base/station_yard", IRON_ORE),
    ];
    for (kind, item) in [
        ("rock", Some(STONE_ORE)),
        ("metal", Some(IRON_ORE)),
        ("ice", Some(WATER_ICE)),
        ("carbon", Some(CARBON_ORE)),
        ("plain", None),
    ] {
        tables.push(CargoDesign {
            id: format!("asteroid/{kind}").as_str().into(),
            items: item
                .into_iter()
                .map(|item| CargoItemEntry {
                    item: item.into(),
                    qty: (1, 1),
                    weight: None,
                })
                .collect(),
            credits: None,
            rolls: 0,
        });
    }
    tables
}
