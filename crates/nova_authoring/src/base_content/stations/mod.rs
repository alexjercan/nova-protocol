//! The base game's shipped stations and the station CONTENT entries a
//! scenario spawns them by.
//!
//! One station ships: the waystation, a parked block hull a ship docks with
//! to rebuild, refit, trade and store. Its hull is built the way the block
//! fleet is (`ships::block`), with two flight computers and a collar and no
//! drive. Generated worlds generate their own stations
//! (`nova_world_base`'s `generate_station`).

use nova_gameplay::prelude::{ItemRoleType, ShipInventoryStock};
use nova_scenario::prelude::{
    ShipDesign, ShipIntegrityConfig, StationDesign, StationDesignPrototype, StationServiceType,
    STATION_COLLAPSE_THRESHOLD,
};
use nova_ship::prelude::{
    BASIC_CONTROLLER_SECTION_ID, BASIC_THRUSTER_SECTION_ID, DOCKING_PORT_SECTION_ID,
    LIGHT_HULL_SECTION_ID, PDC_KINETIC_TURRET_SECTION_ID, TORPEDO_SECTION_ID,
};
use nova_world_base::prelude::{BLOCK_WAYSTATION_STATION_ID, CRAFT_ADVANCEMENT};

use super::{
    assets::BaseContentAssets,
    items::{
        ACTUATOR_PACK, DRIVE_BELL, FLIGHT_CORE, FRAME_SPAR, SECTION_PANEL, TURRET_BARREL,
        TURRET_BODY,
    },
    sections::{
        CARGO_INTAKE_SECTION_ID, LANCE_TORPEDO_SECTION_ID, MINING_BEAM_SECTION_ID,
        PDC_TWIN_KINETIC_TURRET_SECTION_ID,
    },
    ships,
};

/// Grams the waystation stores for the ships that dock with it: ten hull
/// plates' worth, a tenth of its own 1.7 t hold.
const WAYSTATION_STORAGE_CAP_G: u32 = 100_000;

/// The sections the waystation builds: every base section open at
/// advancement 0. It has no civilization to know a subset, and it must not
/// craft a mid-advancement railgun lance or capital drive for a ring-0
/// hull, whatever parts its hold carries.
const WAYSTATION_BUILDS: [&str; 10] = [
    LIGHT_HULL_SECTION_ID,
    BASIC_THRUSTER_SECTION_ID,
    BASIC_CONTROLLER_SECTION_ID,
    PDC_KINETIC_TURRET_SECTION_ID,
    PDC_TWIN_KINETIC_TURRET_SECTION_ID,
    TORPEDO_SECTION_ID,
    LANCE_TORPEDO_SECTION_ID,
    DOCKING_PORT_SECTION_ID,
    CARGO_INTAKE_SECTION_ID,
    MINING_BEAM_SECTION_ID,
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
/// advancement-0 sections it builds and a repair and trade stock. It offers
/// Craft, so it stands at [`CRAFT_ADVANCEMENT`], where a generated station
/// starts to: it crafts alloy plates and torpedoes, and no rail slugs, as it
/// builds no railgun.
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
        builds: WAYSTATION_BUILDS.iter().map(ToString::to_string).collect(),
        advancement: CRAFT_ADVANCEMENT,
        storage_cap_g: WAYSTATION_STORAGE_CAP_G,
        // Repair and rescue stock, the two trade goods and enough section
        // parts to rebuild a PDC, a small drive, a controller and a few hull
        // blocks: 80 kg of plates, 8 kg of medkits, 40 kg of food, 250 kg of
        // salvage and 500 kg of section parts in a 1.7 t hold.
        stock: ShipInventoryStock::new([
            (ItemRoleType::HullPlate.into(), 8),
            (ItemRoleType::Medkit.into(), 4),
            (ItemRoleType::Rations.into(), 20),
            (ItemRoleType::SalvagedParts.into(), 10),
            (SECTION_PANEL.into(), 20),
            (FRAME_SPAR.into(), 2),
            (ACTUATOR_PACK.into(), 2),
            (TURRET_BODY.into(), 1),
            (TURRET_BARREL.into(), 2),
            (DRIVE_BELL.into(), 1),
            (FLIGHT_CORE.into(), 1),
        ]),
        credits: 5_000,
        // Its one collar: no AI ship takes it, so the player always docks.
        kept_port: ships::BLOCK_PORT_COLLAR_SECTION_ID.to_string(),
    }
}
