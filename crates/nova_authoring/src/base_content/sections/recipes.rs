//! Instant assembly recipes for the base section prototypes.

use nova_gameplay::prelude::{RecipeDesign, RecipeOutput};

use crate::base_content::items::{
    ARMOR_PLATE, CAPACITOR, CIRCUIT, COMPOSITE, FRAME, MECHANISM, NOZZLE, PANEL,
};

pub(crate) fn assembly_recipes() -> impl Iterator<Item = RecipeDesign> {
    const HEAVY_HULL: &[(&str, u32)] = &[(ARMOR_PLATE, 1), (FRAME, 1), (PANEL, 2)];
    const BAY: &[(&str, u32)] = &[(CIRCUIT, 1), (FRAME, 2), (MECHANISM, 1), (PANEL, 2)];
    const ROWS: &[(&str, &[(&str, u32)])] = &[
        ("base/reinforced_hull_section", HEAVY_HULL),
        ("base/light_hull_section", &[(FRAME, 1), (PANEL, 1)]),
        ("base/cargo_hull_section", HEAVY_HULL),
        ("base/tank_hull_section", HEAVY_HULL),
        ("base/truss_hull_section", &[(FRAME, 2)]),
        (
            "base/solar_panel_section",
            &[(CIRCUIT, 2), (COMPOSITE, 1), (FRAME, 1)],
        ),
        (
            "base/capital_bulkhead_section",
            &[(ARMOR_PLATE, 2), (FRAME, 2), (PANEL, 3)],
        ),
        (
            "base/basic_thruster_section",
            &[(FRAME, 1), (NOZZLE, 1), (PANEL, 1)],
        ),
        (
            "base/vector_thruster_section",
            &[(ARMOR_PLATE, 1), (FRAME, 2), (NOZZLE, 4), (PANEL, 2)],
        ),
        (
            "base/capital_thruster_section",
            &[(COMPOSITE, 2), (FRAME, 6), (NOZZLE, 10), (PANEL, 4)],
        ),
        ("base/basic_controller_section", &[(CIRCUIT, 2), (PANEL, 1)]),
        (
            "base/armoured_controller_section",
            &[(ARMOR_PLATE, 1), (CIRCUIT, 2), (PANEL, 1)],
        ),
        (
            "base/pdc_kinetic_turret_section",
            &[(FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "base/pdc_pierce_turret_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "base/pdc_twin_kinetic_turret_section",
            &[(FRAME, 1), (MECHANISM, 3), (PANEL, 1)],
        ),
        (
            "base/pdc_twin_pierce_turret_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 3), (PANEL, 1)],
        ),
        ("base/torpedo_section", BAY),
        ("base/lance_torpedo_section", BAY),
        (
            "base/dart_torpedo_section",
            &[
                (ARMOR_PLATE, 1),
                (CIRCUIT, 1),
                (FRAME, 2),
                (MECHANISM, 1),
                (PANEL, 2),
            ],
        ),
        (
            "base/railgun_lance_section",
            &[(CAPACITOR, 3), (COMPOSITE, 1), (FRAME, 2), (PANEL, 2)],
        ),
        (
            "base/heavy_railgun_section",
            &[(CAPACITOR, 3), (COMPOSITE, 2), (FRAME, 2), (PANEL, 2)],
        ),
        (
            "base/docking_port_section",
            &[(FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "base/wide_docking_port_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "base/cargo_intake_section",
            &[(FRAME, 1), (MECHANISM, 2), (PANEL, 2)],
        ),
        (
            "base/wide_intake_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 2), (PANEL, 2)],
        ),
        (
            "base/mining_beam_section",
            &[(CAPACITOR, 1), (MECHANISM, 1), (PANEL, 1)],
        ),
        (
            "base/long_mining_beam_section",
            &[(ARMOR_PLATE, 1), (CAPACITOR, 1), (MECHANISM, 1), (PANEL, 1)],
        ),
    ];
    ROWS.iter().map(|&(section, parts)| RecipeDesign {
        id: format!("base/assemble_{}", super::super::base_local_name(section))
            .as_str()
            .into(),
        inputs: parts
            .iter()
            .map(|&(item, count)| (item.into(), count))
            .collect(),
        output: RecipeOutput::Section(section.to_owned()),
        duration_secs: None,
    })
}
