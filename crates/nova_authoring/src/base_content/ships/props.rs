//! The base game's props: buoys, signs and work rigs made of a few sections.
//!
//! A prop is a ship design with the `prop` flag: an object that floats in the
//! world, not a ship. It has no radar contact, no marker and no Map contact.
//! Cells are BUILD-GRID cells of 10 m.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;

use super::block::{part, BlockShip, Special};
use crate::base_content::{
    sections::{
        BEACON_LIGHT_SECTION_ID, CRANE_HEAD_SECTION_ID, DIRECTION_SIGN_SECTION_ID,
        LIGHT_BAR_SECTION_ID, LIGHT_HULL_SECTION_ID, MINING_DRILL_SECTION_ID, PUMP_SECTION_ID,
        SOLAR_PANEL_SECTION_ID, TANK_HULL_SECTION_ID, TRUSS_HULL_SECTION_ID, WORK_LIGHT_SECTION_ID,
        WORK_RACK_SECTION_ID,
    },
    styles::INDUSTRIAL_STYLE_ID,
};

/// Two beacon lights, foot to foot: the smallest lane marker.
const LANE_LIGHT_SHIP_ID: &str = "base/lane_light";
/// A row of light bars with a beacon at each end.
const LIGHT_LINE_SHIP_ID: &str = "base/light_line";
/// A buoy with two solar panels, a beacon on each panel and one at the top and
/// the bottom.
const SPACE_BUOY_SHIP_ID: &str = "base/space_buoy";
/// A buoy with a direction sign on two faces, which point to its beacon.
const DIRECTION_BUOY_SHIP_ID: &str = "base/direction_buoy";
/// A work light on a girder mast, with a rack beside it.
const WORK_MAST_SHIP_ID: &str = "base/work_mast";
/// A drill rig with a crane, a rack and a work light.
const DRILL_RIG_SHIP_ID: &str = "base/drill_rig";
/// A tank between two pumps, with a rack and beacons.
const PUMP_LINE_SHIP_ID: &str = "base/pump_line";

/// Every shipped prop with its id and name, in stable generated-content order.
pub(super) fn props() -> [(&'static str, &'static str, BlockShip); 7] {
    [
        (LANE_LIGHT_SHIP_ID, "Lane Light", lane_light()),
        (LIGHT_LINE_SHIP_ID, "Light Line", light_line()),
        (SPACE_BUOY_SHIP_ID, "Space Buoy", space_buoy()),
        (DIRECTION_BUOY_SHIP_ID, "Direction Buoy", direction_buoy()),
        (WORK_MAST_SHIP_ID, "Work Mast", work_mast()),
        (DRILL_RIG_SHIP_ID, "Drill Rig", drill_rig()),
        (PUMP_LINE_SHIP_ID, "Pump Line", pump_line()),
    ]
}

/// The turn that points a part's own `+Y` down.
fn down() -> Quat {
    Quat::from_rotation_x(PI)
}

/// The turn that points a part's own `+Y` to `-Z`.
fn to_bow() -> Quat {
    Quat::from_rotation_x(-FRAC_PI_2)
}

/// The turn that points a part's own `+Y` to `+Z`.
fn to_stern() -> Quat {
    Quat::from_rotation_x(FRAC_PI_2)
}

fn prop(cubes: &[IVec3], parts: Vec<Special>) -> BlockShip {
    BlockShip {
        cells: cubes.to_vec(),
        specials: parts,
        plate: LIGHT_HULL_SECTION_ID,
        zones: vec![],
        style: INDUSTRIAL_STYLE_ID,
    }
}

fn lane_light() -> BlockShip {
    prop(
        &[],
        vec![
            part(
                "lamp_up",
                BEACON_LIGHT_SECTION_ID,
                Vec3::ZERO,
                Quat::IDENTITY,
            ),
            part("lamp_down", BEACON_LIGHT_SECTION_ID, Vec3::NEG_Y, down()),
        ],
    )
}

fn light_line() -> BlockShip {
    let mut parts = vec![
        part(
            "lamp_bow",
            BEACON_LIGHT_SECTION_ID,
            Vec3::NEG_Z * 2.0,
            to_bow(),
        ),
        part(
            "lamp_stern",
            BEACON_LIGHT_SECTION_ID,
            Vec3::Z * 2.0,
            to_stern(),
        ),
    ];
    parts.extend((-1..=1).map(|z| {
        part(
            &format!("bar_{}", z + 1),
            LIGHT_BAR_SECTION_ID,
            Vec3::Z * z as f32,
            Quat::IDENTITY,
        )
    }));
    prop(&[], parts)
}

fn space_buoy() -> BlockShip {
    prop(
        &[IVec3::ZERO],
        vec![
            part("lamp_up", BEACON_LIGHT_SECTION_ID, Vec3::Y, Quat::IDENTITY),
            part("lamp_down", BEACON_LIGHT_SECTION_ID, Vec3::NEG_Y, down()),
            part(
                "panel_starboard",
                SOLAR_PANEL_SECTION_ID,
                Vec3::X,
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            part(
                "panel_port",
                SOLAR_PANEL_SECTION_ID,
                Vec3::NEG_X,
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            // A lamp closes each panel: a free socket there gets a hull cap.
            part(
                "lamp_starboard",
                BEACON_LIGHT_SECTION_ID,
                Vec3::X * 2.0,
                Quat::from_rotation_z(-FRAC_PI_2),
            ),
            part(
                "lamp_port",
                BEACON_LIGHT_SECTION_ID,
                Vec3::NEG_X * 2.0,
                Quat::from_rotation_z(FRAC_PI_2),
            ),
        ],
    )
}

fn direction_buoy() -> BlockShip {
    prop(
        &[IVec3::ZERO],
        vec![
            part("lamp", BEACON_LIGHT_SECTION_ID, Vec3::Y, Quat::IDENTITY),
            part(
                "sign_bow",
                DIRECTION_SIGN_SECTION_ID,
                Vec3::NEG_Z,
                Quat::IDENTITY,
            ),
            part(
                "sign_stern",
                DIRECTION_SIGN_SECTION_ID,
                Vec3::Z,
                Quat::from_rotation_y(PI),
            ),
        ],
    )
}

fn work_mast() -> BlockShip {
    prop(
        &[IVec3::ZERO, IVec3::X],
        vec![
            part("mast_0", TRUSS_HULL_SECTION_ID, Vec3::Y, to_bow()),
            part("mast_1", TRUSS_HULL_SECTION_ID, Vec3::Y * 2.0, to_bow()),
            part(
                "work_light",
                WORK_LIGHT_SECTION_ID,
                Vec3::Y * 3.0,
                Quat::IDENTITY,
            ),
            part(
                "rack",
                WORK_RACK_SECTION_ID,
                Vec3::new(1.0, 1.0, 0.0),
                Quat::IDENTITY,
            ),
            part("lamp", BEACON_LIGHT_SECTION_ID, Vec3::NEG_Y, down()),
        ],
    )
}

fn drill_rig() -> BlockShip {
    prop(
        &[IVec3::ZERO, IVec3::Y, IVec3::new(1, 1, 0)],
        vec![
            // The drill's own -Z, the bit, points down.
            part("drill", MINING_DRILL_SECTION_ID, Vec3::NEG_Y, to_bow()),
            part(
                "jib",
                TRUSS_HULL_SECTION_ID,
                Vec3::new(0.0, 1.0, -1.0),
                Quat::IDENTITY,
            ),
            part(
                "crane",
                CRANE_HEAD_SECTION_ID,
                Vec3::new(0.0, 1.0, -2.0),
                Quat::IDENTITY,
            ),
            part(
                "work_light",
                WORK_LIGHT_SECTION_ID,
                Vec3::Y * 2.0,
                Quat::IDENTITY,
            ),
            part(
                "rack",
                WORK_RACK_SECTION_ID,
                Vec3::new(1.0, 2.0, 0.0),
                Quat::IDENTITY,
            ),
            part(
                "lamp",
                BEACON_LIGHT_SECTION_ID,
                Vec3::new(2.0, 1.0, 0.0),
                Quat::from_rotation_z(-FRAC_PI_2),
            ),
        ],
    )
}

fn pump_line() -> BlockShip {
    let tank = IVec3::ZERO;
    let ends = [IVec3::new(0, 0, -2), IVec3::new(0, 0, 2)];
    BlockShip {
        zones: vec![(TANK_HULL_SECTION_ID, vec![tank])],
        ..prop(
            &[ends[0], tank, ends[1]],
            vec![
                part("pump_bow", PUMP_SECTION_ID, Vec3::NEG_Z, Quat::IDENTITY),
                part(
                    "pump_stern",
                    PUMP_SECTION_ID,
                    Vec3::Z,
                    Quat::from_rotation_y(PI),
                ),
                part("rack", WORK_RACK_SECTION_ID, Vec3::Y, Quat::IDENTITY),
                part(
                    "lamp_bow",
                    BEACON_LIGHT_SECTION_ID,
                    Vec3::new(0.0, 1.0, -2.0),
                    Quat::IDENTITY,
                ),
                part(
                    "lamp_stern",
                    BEACON_LIGHT_SECTION_ID,
                    Vec3::new(0.0, 1.0, 2.0),
                    Quat::IDENTITY,
                ),
            ],
        )
    }
}
