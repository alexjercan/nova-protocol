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
        // Packs are not traded, so the value rule does not price their output.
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

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use nova_gameplay::{
        prelude::{
            plan_craft, recipe_faults, recipe_output_faults, ship_recipes, CraftStationAt,
            CraftStocks, GameRecipes, GameResearchTree, ResearchNodeDesignId, StationResearch,
        },
        test_support::test_items,
    };

    use super::*;

    #[test]
    fn base_recipes_have_no_faults() {
        let items = test_items();
        for recipe in recipe_catalog() {
            assert_eq!(
                recipe_faults(&recipe, &items),
                Vec::<String>::new(),
                "{}",
                recipe.id
            );
        }
        let catalog = recipe_catalog();
        assert_eq!(recipe_output_faults(&catalog), Vec::new());
    }

    /// A torpedo from ore at a station that researched torpedoes queues ten
    /// steps, one per recipe of the chain, each after the steps that feed
    /// it: every iron plate and every graphite the chain takes is one step.
    #[test]
    fn a_torpedo_from_ore_plans_one_step_per_recipe_inputs_first() {
        let recipes = GameRecipes::new(recipe_catalog());
        let ore = [
            (IRON_ORE, 14),
            (CARBON_ORE, 10),
            (STONE_ORE, 6),
            (WATER_ICE, 2),
        ];
        let tree = GameResearchTree::new(crate::base_content::research::research_node_catalog());
        let held = tree.closure(&ResearchNodeDesignId::from("base/torpedo_bays"));
        let stocks = CraftStocks {
            ship: ship_recipes(&recipes, &tree, &BTreeSet::new()),
            station: Some(CraftStationAt::new(
                &tree,
                &StationResearch(held),
                false,
                None,
            )),
            stocks: vec![ore
                .iter()
                .map(|(role, count)| ((*role).into(), *count))
                .collect()],
            market: BTreeMap::new(),
            station_cr: Some(0),
            own_cr: 1_000,
        };
        let torpedo = recipes.design(&RecipeDesignId::from("base/torpedo"));
        let plan =
            plan_craft(&recipes, &[(torpedo, 1)], &stocks).expect("the ore covers a torpedo");
        let steps: Vec<(&str, u32)> = plan
            .steps
            .iter()
            .map(|step| (step.recipe.as_str(), step.batches))
            .collect();
        assert_eq!(
            steps,
            [
                ("base/iron_plate", 7),
                ("base/graphite", 5),
                ("base/steel", 2),
                ("base/water", 2),
                ("base/ceramic", 2),
                ("base/nozzle", 1),
                ("base/silicon", 1),
                ("base/circuit", 1),
                ("base/mechanism", 1),
                ("base/torpedo", 1),
            ]
        );
        for (index, step) in plan.steps.iter().enumerate() {
            assert!(
                step.feeds.keys().all(|taker| *taker > index),
                "{} feeds an earlier step",
                step.recipe
            );
        }
        assert!(plan.takes.iter().all(|take| take.bought == 0));
    }
}
