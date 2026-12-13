//! The base game's shipped stations and the station CONTENT entries a
//! scenario spawns them by.
//!
//! One station ships: the waystation, a parked block hull a ship docks with
//! to rebuild, refit, trade and store. Its hull is built the way the block
//! fleet is (`ships::block`), with two flight computers and a collar and no
//! drive. Generated worlds generate their own stations
//! (`nova_world_base`'s `generate_station`).

use nova_gameplay::prelude::ResearchNodeDesignId;
use nova_scenario::prelude::{StationDesign, StationDesignPrototype};
use nova_world_base::prelude::BLOCK_WAYSTATION_STATION_ID;

use super::{assets::BaseContentAssets, research::T1_CORE, ships};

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

/// The waystation's hull and known research. A spawn states its stock.
fn waystation_design(assets: &BaseContentAssets) -> StationDesign {
    StationDesign {
        hull: ships::waystation_hull(assets),
        research: WAYSTATION_RESEARCH
            .into_iter()
            .map(ResearchNodeDesignId::from)
            .collect(),
        // Its one collar: no AI ship takes it, so the player always docks.
    }
}
