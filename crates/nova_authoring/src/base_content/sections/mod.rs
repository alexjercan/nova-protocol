//! Built-in section-prototype content.
//!
//! Every built-in prototype is a generic mountable module: the base fleet is
//! block-built, so no prototype here is a part cut off one named craft. A mod
//! that brings modelled craft brings their prototypes with it.
//!
//! CLADDING is not here and is not a prototype at all. A ship's skin is DERIVED
//! from the structure it wraps - see `nova_ship`'s `shell_skin` - so no id names
//! a plate and nothing places one by hand.
//!
//! One module per section family. Each owns its durability baseline, its art
//! and link-point helpers, its prototypes and its tests. This module only
//! concatenates them, and holds the checks that compare one family against
//! another.

use nova_ship::prelude::SectionConfig;

use super::assets::BaseContentAssets;

mod cargo_intake;
mod controller;
mod docking_port;
mod hull;
mod mining_beam;
mod railgun;
pub(crate) mod recipes;
mod thruster;
pub(crate) mod torpedo_bay;
mod turret;
mod work;

/// The authoring-owned prototype ids a block hull mounts by name.
pub(crate) const BASIC_CONTROLLER_SECTION_ID: &str = "base/basic_controller_section";
pub(crate) const BASIC_THRUSTER_SECTION_ID: &str = "base/basic_thruster_section";
pub(crate) const DOCKING_PORT_SECTION_ID: &str = "base/docking_port_section";
pub(crate) const LIGHT_HULL_SECTION_ID: &str = "base/light_hull_section";
pub(crate) const PDC_KINETIC_TURRET_SECTION_ID: &str = "base/pdc_kinetic_turret_section";
pub(crate) const PDC_PIERCE_TURRET_SECTION_ID: &str = "base/pdc_pierce_turret_section";
pub(crate) const RAILGUN_LANCE_SECTION_ID: &str = "base/railgun_lance_section";
pub(crate) const REINFORCED_HULL_SECTION_ID: &str = "base/reinforced_hull_section";
pub(crate) const TORPEDO_SECTION_ID: &str = "base/torpedo_section";

pub(crate) use cargo_intake::CARGO_INTAKE_SECTION_ID;
pub(crate) use hull::{
    BENT_TRUSS_SECTION_ID, CARGO_HULL_SECTION_ID, CUT_SOLAR_PANEL_SECTION_ID, CUT_TRUSS_SECTION_ID,
    SOLAR_PANEL_SECTION_ID, TANK_HULL_SECTION_ID, TORN_SOLAR_PANEL_SECTION_ID,
    TRUSS_HULL_SECTION_ID,
};
pub(crate) use mining_beam::MINING_BEAM_SECTION_ID;
pub(crate) use thruster::VECTOR_THRUSTER_SECTION_ID;
pub(crate) use work::{
    BEACON_LIGHT_SECTION_ID, DIRECTION_SIGN_SECTION_ID, LIGHT_BAR_SECTION_ID,
    MINING_DRILL_SECTION_ID, PUMP_SECTION_ID, ROBOTIC_ARM_SECTION_ID, WORK_LIGHT_SECTION_ID,
    WORK_RACK_SECTION_ID,
};

/// Complete built-in prototype catalog in stable generated-content order.
pub(crate) fn section_catalog(assets: &BaseContentAssets) -> Vec<SectionConfig> {
    [
        hull::prototypes(assets),
        thruster::prototypes(assets),
        controller::prototypes(assets),
        turret::prototypes(assets),
        torpedo_bay::prototypes(assets),
        railgun::prototypes(assets),
        docking_port::prototypes(assets),
        cargo_intake::prototypes(assets),
        mining_beam::prototypes(assets),
        work::prototypes(assets),
    ]
    .concat()
}
