//! Instant assembly recipes for the base section prototypes.

use nova_gameplay::prelude::{RecipeDesign, RecipeOutput};

use crate::base_content::items::{
    ARMOR_PLATE, CAPACITOR, CIRCUIT, COMPOSITE, FRAME, MECHANISM, NOZZLE, PANEL,
};

pub(crate) fn assembly_recipes() -> impl Iterator<Item = RecipeDesign> {
    const HEAVY_HULL: &[(&str, u32)] = &[(ARMOR_PLATE, 1), (FRAME, 1), (PANEL, 2)];
    const BAY: &[(&str, u32)] = &[(CIRCUIT, 1), (FRAME, 2), (MECHANISM, 1), (PANEL, 2)];
    const ROWS: &[(&str, &[(&str, u32)])] = &[
        ("reinforced_hull_section", HEAVY_HULL),
        ("light_hull_section", &[(FRAME, 1), (PANEL, 1)]),
        ("cargo_hull_section", HEAVY_HULL),
        ("tank_hull_section", HEAVY_HULL),
        ("truss_hull_section", &[(FRAME, 2)]),
        (
            "solar_panel_section",
            &[(CIRCUIT, 2), (COMPOSITE, 1), (FRAME, 1)],
        ),
        (
            "capital_bulkhead_section",
            &[(ARMOR_PLATE, 2), (FRAME, 2), (PANEL, 3)],
        ),
        (
            "basic_thruster_section",
            &[(FRAME, 1), (NOZZLE, 1), (PANEL, 1)],
        ),
        (
            "vector_thruster_section",
            &[(ARMOR_PLATE, 1), (FRAME, 2), (NOZZLE, 4), (PANEL, 2)],
        ),
        (
            "capital_thruster_section",
            &[(COMPOSITE, 2), (FRAME, 6), (NOZZLE, 10), (PANEL, 4)],
        ),
        ("basic_controller_section", &[(CIRCUIT, 2), (PANEL, 1)]),
        (
            "armoured_controller_section",
            &[(ARMOR_PLATE, 1), (CIRCUIT, 2), (PANEL, 1)],
        ),
        (
            "pdc_kinetic_turret_section",
            &[(FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "pdc_pierce_turret_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "pdc_twin_kinetic_turret_section",
            &[(FRAME, 1), (MECHANISM, 3), (PANEL, 1)],
        ),
        (
            "pdc_twin_pierce_turret_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 3), (PANEL, 1)],
        ),
        ("torpedo_section", BAY),
        ("lance_torpedo_section", BAY),
        (
            "dart_torpedo_section",
            &[
                (ARMOR_PLATE, 1),
                (CIRCUIT, 1),
                (FRAME, 2),
                (MECHANISM, 1),
                (PANEL, 2),
            ],
        ),
        (
            "railgun_lance_section",
            &[(CAPACITOR, 3), (COMPOSITE, 1), (FRAME, 2), (PANEL, 2)],
        ),
        (
            "heavy_railgun_section",
            &[(CAPACITOR, 3), (COMPOSITE, 2), (FRAME, 2), (PANEL, 2)],
        ),
        (
            "docking_port_section",
            &[(FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "wide_docking_port_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 2), (PANEL, 1)],
        ),
        (
            "cargo_intake_section",
            &[(FRAME, 1), (MECHANISM, 2), (PANEL, 2)],
        ),
        (
            "wide_intake_section",
            &[(ARMOR_PLATE, 1), (FRAME, 1), (MECHANISM, 2), (PANEL, 2)],
        ),
        (
            "mining_beam_section",
            &[(CAPACITOR, 1), (MECHANISM, 1), (PANEL, 1)],
        ),
        (
            "long_mining_beam_section",
            &[(ARMOR_PLATE, 1), (CAPACITOR, 1), (MECHANISM, 1), (PANEL, 1)],
        ),
    ];
    ROWS.iter().map(|&(section, parts)| RecipeDesign {
        id: format!("base/assemble_{section}").as_str().into(),
        inputs: parts
            .iter()
            .map(|&(item, count)| (item.into(), count))
            .collect(),
        output: RecipeOutput::Section(section.to_owned()),
        duration_secs: None,
    })
}
