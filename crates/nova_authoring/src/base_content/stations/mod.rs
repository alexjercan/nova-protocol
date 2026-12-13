//! The base game's shipped stations and the station CONTENT entries a
//! scenario spawns them by.
//!
//! One station ships: the waystation, a parked block hull a ship docks with
//! to rebuild, refit, trade and store. Its hull is built the way the block
//! fleet is (`ships::block`), with two flight computers and a collar and no
//! drive. Generated worlds generate their own stations
//! (`nova_world_base`'s `generate_station`).

use nova_gameplay::prelude::{ResearchNodeDesignId, ShipInventoryStock};
use nova_scenario::prelude::{
    ShipDesign, ShipIntegrityConfig, StationDesign, StationDesignPrototype,
    STATION_COLLAPSE_THRESHOLD,
};
use nova_world_base::prelude::BLOCK_WAYSTATION_STATION_ID;

use super::{
    assets::BaseContentAssets,
    items::{CIRCUIT, FRAME, MECHANISM, NOZZLE, PANEL},
    research::T1_CORE,
    ships,
};
use crate::base_content::items::{HULL_PLATE, MEDKIT, RATIONS, SALVAGED_PARTS};

/// Research that opens the waystation's parts and item recipes.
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

/// The waystation's hull, known research, and repair and trade stock.
fn waystation_design(assets: &BaseContentAssets) -> StationDesign {
    StationDesign {
        hull: ShipDesign {
            integrity: ShipIntegrityConfig {
                collapse_threshold: Some(STATION_COLLAPSE_THRESHOLD),
            },
            ..ships::waystation_hull(assets)
        },
        research: WAYSTATION_RESEARCH
            .into_iter()
            .map(ResearchNodeDesignId::from)
            .collect(),
        advancement: 0.25,
        // Repair and rescue stock, the two trade goods and enough section
        // parts to rebuild a PDC, a small drive, a controller and three
        // light hull blocks: 80 kg of plates, 8 kg of medkits, 40 kg of
        // food, 250 kg of salvage and 480 kg of section parts in a 1.7 t
        // hold.
        stock: ShipInventoryStock::new([
            (HULL_PLATE.into(), 8),
            (MEDKIT.into(), 4),
            (RATIONS.into(), 20),
            (SALVAGED_PARTS.into(), 10),
            (PANEL.into(), 6),
            (FRAME.into(), 5),
            (MECHANISM.into(), 2),
            (NOZZLE.into(), 1),
            (CIRCUIT.into(), 2),
        ]),
        credits: 5_000,
        // Its one collar: no AI ship takes it, so the player always docks.
    }
}
