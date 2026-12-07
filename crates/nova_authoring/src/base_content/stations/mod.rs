//! The base game's shipped stations and the station CONTENT entries a
//! scenario spawns them by.
//!
//! One station ships: the waystation, a parked block hull a ship docks with
//! to rebuild, refit, trade and store. Its hull is built the way the block
//! fleet is (`ships::block`), with two flight computers and a collar and no
//! drive. Generated worlds generate their own stations
//! (`nova_world_base`'s `generate_station`).

use nova_gameplay::prelude::{
    CraftTierType, ItemRoleType, ResearchNodeDesignId, ShipInventoryStock,
};
use nova_scenario::prelude::{
    ShipDesign, ShipIntegrityConfig, StationDesign, StationDesignPrototype, StationServiceType,
    STATION_COLLAPSE_THRESHOLD,
};
use nova_world_base::prelude::BLOCK_WAYSTATION_STATION_ID;

use super::{
    assets::BaseContentAssets,
    items::{CIRCUIT, FRAME, MECHANISM, NOZZLE, PANEL},
    research::T1_CORE,
    ships,
};

/// Grams the waystation stores for the ships that dock with it: ten hull
/// plates' worth, a tenth of its own 1.7 t hold.
const WAYSTATION_STORAGE_CAP_G: u32 = 100_000;

/// The research nodes the waystation holds: the T2 spine, Steel among it,
/// and the T1 nodes every generated station holds. It opens the root's
/// sections, the single and twin PDC, the mining beam and the Serpent and
/// Lance bays. It has no
/// civilization to draw a branch, and it must not build a mid-tier railgun
/// lance or capital drive for a ring-0 hull, whatever parts its hold
/// carries.
const WAYSTATION_RESEARCH: [&str; 12] = [
    T1_CORE,
    "base/pdc_ammo",
    "base/structural_parts",
    "base/gear_parts",
    "base/electronics",
    "base/mining_beam",
    "base/hull_repair",
    "base/twin_pdc",
    "base/torpedo_bays",
    "base/line_speed_1",
    "base/steel_smelting",
    "base/t2_metallurgy",
];

/// Every shipped station, in stable generated-content order.
pub(crate) fn station_catalog(assets: &BaseContentAssets) -> Vec<StationDesignPrototype> {
    vec![waystation(assets)]
}

/// The waystation: a parked block, unarmed, with one collar.
fn waystation(assets: &BaseContentAssets) -> StationDesignPrototype {
    StationDesignPrototype {
        id: BLOCK_WAYSTATION_STATION_ID.into(),
        name: "Waystation".to_string(),
        about: "A plated two-deck block with a bridge set into the top deck, a second flight \
                computer in the lower deck and a docking collar off the port flank. Ships \
                dock to rebuild, refit, trade, craft and leave cargo in its store."
            .to_string(),
        design: waystation_design(assets),
    }
}

/// The waystation's design: the block hull, the five dock services, the
/// T2 spine it holds and a repair and trade stock. It stands
/// at the [`CraftTierType::T2`] floor: it crafts steel, armor plate and
/// torpedoes, and no T3 recipe such as rail slugs, as it builds no railgun.
fn waystation_design(assets: &BaseContentAssets) -> StationDesign {
    StationDesign {
        hull: ShipDesign {
            integrity: ShipIntegrityConfig {
                collapse_threshold: Some(STATION_COLLAPSE_THRESHOLD),
            },
            ..ships::waystation_hull(assets)
        },
        services: vec![
            StationServiceType::Rebuild,
            StationServiceType::Refit,
            StationServiceType::Trade,
            StationServiceType::Storage,
            StationServiceType::Craft,
        ],
        research: WAYSTATION_RESEARCH
            .into_iter()
            .map(ResearchNodeDesignId::from)
            .collect(),
        advancement: CraftTierType::T2.floor(),
        storage_cap_g: WAYSTATION_STORAGE_CAP_G,
        // Repair and rescue stock, the two trade goods and enough section
        // parts to rebuild a PDC, a small drive, a controller and three
        // light hull blocks: 80 kg of plates, 8 kg of medkits, 40 kg of
        // food, 250 kg of salvage and 480 kg of section parts in a 1.7 t
        // hold.
        stock: ShipInventoryStock::new([
            (ItemRoleType::HullPlate.into(), 8),
            (ItemRoleType::Medkit.into(), 4),
            (ItemRoleType::Rations.into(), 20),
            (ItemRoleType::SalvagedParts.into(), 10),
            (PANEL.into(), 6),
            (FRAME.into(), 5),
            (MECHANISM.into(), 2),
            (NOZZLE.into(), 1),
            (CIRCUIT.into(), 2),
        ]),
        credits: 5_000,
        // Its one collar: no AI ship takes it, so the player always docks.
        kept_port: ships::BLOCK_PORT_COLLAR_SECTION_ID.to_string(),
    }
}
