//! Built-in item recipes. Research nodes name the recipes they unlock.

use nova_gameplay::prelude::{ItemDesignId, RecipeDesign, RecipeDesignId, RecipeOutput};

use super::items::{
    ADVANCED_RESEARCH_PACK, ARMOR_PLATE, CAPACITOR, CARBON_FIBRE, CARBON_ORE, CERAMIC, CIRCUIT,
    COMPOSITE, EXPERT_RESEARCH_PACK, FRAME, GRAPHITE, HULL_PLATE, IRON_ORE, IRON_PLATE, MECHANISM,
    MEDKIT, NOZZLE, PANEL, PDC_ROUND, RAIL_SLUG, REPAIR_KIT, RESEARCH_PACK, SILICON, STEEL,
    STONE_ORE, TORPEDO, WATER, WATER_ICE,
};

/// The base game's recipes, in tree order: refined, combined, the parts,
/// the products, then the research packs.
pub(crate) fn recipe_catalog() -> Vec<RecipeDesign> {
    let recipe =
        |id: &str, inputs: &[(&str, u32)], output: (&str, u32), duration_secs: f32| RecipeDesign {
            id: RecipeDesignId::from(id),
            inputs: inputs
                .iter()
                .map(|(item, count)| (ItemDesignId::from(*item), *count))
                .collect(),
            output: RecipeOutput::Item(ItemDesignId::from(output.0), output.1),
            duration_secs: Some(duration_secs),
        };
    let mut recipes = vec![
        // Refined: one input.
        recipe("base/iron_plate", &[(IRON_ORE, 2)], (IRON_PLATE, 1), 6.0),
        recipe("base/graphite", &[(CARBON_ORE, 2)], (GRAPHITE, 1), 6.0),
        recipe("base/water", &[(WATER_ICE, 1)], (WATER, 1), 4.0),
        // Combined: stone enters only here.
        recipe(
            "base/ceramic",
            &[(STONE_ORE, 2), (WATER, 1)],
            (CERAMIC, 1),
            8.0,
        ),
        recipe(
            "base/silicon",
            &[(STONE_ORE, 2), (GRAPHITE, 1)],
            (SILICON, 1),
            8.0,
        ),
        recipe(
            "base/steel",
            &[(IRON_PLATE, 2), (GRAPHITE, 1)],
            (STEEL, 1),
            12.0,
        ),
        recipe(
            "base/carbon_fibre",
            &[(GRAPHITE, 3)],
            (CARBON_FIBRE, 1),
            16.0,
        ),
        // The parts a ship assembles anywhere from carried materials.
        recipe("base/frame", &[(IRON_PLATE, 2)], (FRAME, 1), 8.0),
        recipe(
            "base/panel",
            &[(IRON_PLATE, 1), (CERAMIC, 1)],
            (PANEL, 1),
            8.0,
        ),
        recipe(
            "base/mechanism",
            &[(IRON_PLATE, 2), (GRAPHITE, 1)],
            (MECHANISM, 1),
            10.0,
        ),
        recipe(
            "base/circuit",
            &[(SILICON, 1), (IRON_PLATE, 1)],
            (CIRCUIT, 1),
            10.0,
        ),
        recipe(
            "base/nozzle",
            &[(CERAMIC, 2), (GRAPHITE, 1)],
            (NOZZLE, 1),
            10.0,
        ),
        recipe(
            "base/capacitor",
            &[(GRAPHITE, 2), (CERAMIC, 1)],
            (CAPACITOR, 1),
            10.0,
        ),
        recipe(
            "base/armor_plate",
            &[(STEEL, 1), (CERAMIC, 1)],
            (ARMOR_PLATE, 1),
            15.0,
        ),
        recipe(
            "base/composite",
            &[(CARBON_FIBRE, 2), (STEEL, 1)],
            (COMPOSITE, 1),
            20.0,
        ),
        // Field supply: plates, rounds, kits and medkits from carried
        // materials, away from a station. 40 rounds per 8 s refill a PDC
        // between fights without outpricing the refined inputs.
        recipe("base/hull_plate", &[(IRON_PLATE, 1)], (HULL_PLATE, 1), 4.0),
        recipe(
            "base/pdc_round",
            &[(IRON_PLATE, 1), (GRAPHITE, 1)],
            (PDC_ROUND, 40),
            8.0,
        ),
        recipe(
            "base/repair_kit",
            &[(HULL_PLATE, 2), (PANEL, 1)],
            (REPAIR_KIT, 1),
            12.0,
        ),
        recipe(
            "base/medkit",
            &[(WATER, 2), (GRAPHITE, 1)],
            (MEDKIT, 1),
            8.0,
        ),
        recipe(
            "base/torpedo",
            &[(STEEL, 2), (NOZZLE, 1), (CIRCUIT, 1), (MECHANISM, 1)],
            (TORPEDO, 1),
            30.0,
        ),
        recipe("base/rail_slug", &[(STEEL, 1)], (RAIL_SLUG, 2), 10.0),
        recipe(
            "base/research_pack",
            &[(IRON_PLATE, 1), (CERAMIC, 1), (SILICON, 1)],
            (RESEARCH_PACK, 1),
            12.0,
        ),
        recipe(
            "base/advanced_research_pack",
            &[(STEEL, 1), (CIRCUIT, 1), (PANEL, 1)],
            (ADVANCED_RESEARCH_PACK, 1),
            20.0,
        ),
        recipe(
            "base/expert_research_pack",
            &[(COMPOSITE, 1), (CIRCUIT, 1), (CAPACITOR, 1)],
            (EXPERT_RESEARCH_PACK, 1),
            30.0,
        ),
    ];
    recipes.extend(super::sections::recipes::assembly_recipes());
    recipes
}
