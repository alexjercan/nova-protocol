//! The base game's shipped station blueprints.
//!
//! One station ships: the waystation, a parked block hull a ship docks with
//! to rebuild, refit, trade and store. Its hull is built the way the block
//! fleet is (`ships::block`), with two flight computers and a collar and no
//! drive. Generated worlds generate their own stations
//! (`nova_world_base`'s `generate_station`).
//!
//! A `.nova` station is a name and a hull. The load gives it the research at
//! advancement 0, and the spawn names its style.

use nova_scenario::prelude::ShipDesignPrototype;
use nova_world_base::prelude::BLOCK_WAYSTATION_STATION_ID;

use super::{assets::BaseContentAssets, ships};

/// Every shipped station blueprint, in stable generated-content order: an
/// id, a name and the hull, dressed in the style its block hull names.
pub(crate) fn station_catalog(assets: &BaseContentAssets) -> Vec<ShipDesignPrototype> {
    vec![ShipDesignPrototype {
        id: BLOCK_WAYSTATION_STATION_ID.into(),
        name: "Waystation".to_string(),
        design: ships::waystation_hull(assets),
    }]
}
