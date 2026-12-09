//! Built-in RECIPE content: the crafting tree from mined ore to ammunition,
//! repair stock and section parts.
//!
//! `content gen` serializes this builder into
//! `assets/base/recipes/base.content.ron`. A ship or a station refines and
//! combines ore into materials; a ship assembles materials into parts and
//! field supply. Ship recipes run on every player hull, anywhere, and are
//! T1; station recipes run docked at a living station whose
//! advancement reaches the recipe's tier, for a fee per batch. A recipe's
//! tier is never below an input recipe's tier, and a station recipe of ammo
//! sits at or above the lowest section that fires it (`recipe_floor_fault`),
//! so rail slugs are T3 with the railgun lance.
//!
//! The tree: two ore refine to one material (water: one ice to one water);
//! stone enters only combined, in ceramic and silicon; steel takes iron
//! plate and graphite at T2, carbon fibre is graphite again at T3. Eight
//! parts take two or three materials each. Armor plate (T2) and composite
//! (T3) are the tier marks of the second- and third-tier sections.
//!
//! Durations, counts and fees are provisional, like the item prices. Each
//! recipe passes the shared rule (`recipe_faults`): its inputs at ask plus
//! the fee are worth at least its output at bid, and its output weighs at
//! most its inputs, so it always fits the hold they leave.

use nova_gameplay::prelude::{
    CraftSiteType, CraftTierType, ItemDesignId, ItemRoleType, RecipeDesign, RecipeDesignId,
};

use super::items::{
    ADVANCED_RESEARCH_PACK, ARMOR_PLATE, CAPACITOR, CARBON_FIBRE, CERAMIC, CIRCUIT, COMPOSITE,
    EXPERT_RESEARCH_PACK, FRAME, GRAPHITE, IRON_PLATE, MECHANISM, NOZZLE, PANEL, REPAIR_KIT,
    RESEARCH_PACK, SILICON, STEEL, WATER,
};

/// The fee per batch of a T1 station recipe.
const T1_FEE_CR: u32 = 2;
/// The fee per batch of a T2 station recipe.
const T2_FEE_CR: u32 = 8;
/// The fee per batch of a T3 station recipe.
const T3_FEE_CR: u32 = 20;

/// The base game's recipes, in tree order: refined, combined, the parts,
/// the products, then the research packs.
pub(crate) fn recipe_catalog() -> Vec<RecipeDesign> {
    use CraftTierType::{T1, T2, T3};
    use ItemRoleType::{
        CarbonOre, HullPlate, IronOre, Medkit, PdcRound, RailSlug, StoneOre, Torpedo, WaterIce,
    };
    let recipe = |id: &str,
                  inputs: &[(&str, u32)],
                  output: (&str, u32),
                  duration_secs: f32,
                  site: CraftSiteType,
                  tier: CraftTierType| RecipeDesign {
        id: RecipeDesignId::from(id),
        inputs: inputs
            .iter()
            .map(|(item, count)| (ItemDesignId::from(*item), *count))
            .collect(),
        output: (ItemDesignId::from(output.0), output.1),
        duration_secs,
        site,
        tier,
    };
    // A ship recipe run at a station, without the node that opens it on
    // board, pays the T1 fee.
    let ship = CraftSiteType::Ship {
        station_fee_cr: T1_FEE_CR,
    };
    let station = |fee_cr| CraftSiteType::Station { fee_cr };
    vec![
        // Refined: one input.
        recipe(
            "base/iron_plate",
            &[(IronOre.id(), 2)],
            (IRON_PLATE, 1),
            6.0,
            ship,
            T1,
        ),
        recipe(
            "base/graphite",
            &[(CarbonOre.id(), 2)],
            (GRAPHITE, 1),
            6.0,
            ship,
            T1,
        ),
        recipe(
            "base/water",
            &[(WaterIce.id(), 1)],
            (WATER, 1),
            4.0,
            ship,
            T1,
        ),
        // Combined: stone enters only here.
        recipe(
            "base/ceramic",
            &[(StoneOre.id(), 2), (WATER, 1)],
            (CERAMIC, 1),
            8.0,
            ship,
            T1,
        ),
        recipe(
            "base/silicon",
            &[(StoneOre.id(), 2), (GRAPHITE, 1)],
            (SILICON, 1),
            8.0,
            ship,
            T1,
        ),
        recipe(
            "base/steel",
            &[(IRON_PLATE, 2), (GRAPHITE, 1)],
            (STEEL, 1),
            12.0,
            station(T2_FEE_CR),
            T2,
        ),
        recipe(
            "base/carbon_fibre",
            &[(GRAPHITE, 3)],
            (CARBON_FIBRE, 1),
            16.0,
            station(T3_FEE_CR),
            T3,
        ),
        // The parts a ship assembles anywhere from carried materials.
        recipe("base/frame", &[(IRON_PLATE, 2)], (FRAME, 1), 8.0, ship, T1),
        recipe(
            "base/panel",
            &[(IRON_PLATE, 1), (CERAMIC, 1)],
            (PANEL, 1),
            8.0,
            ship,
            T1,
        ),
        recipe(
            "base/mechanism",
            &[(IRON_PLATE, 2), (GRAPHITE, 1)],
            (MECHANISM, 1),
            10.0,
            ship,
            T1,
        ),
        recipe(
            "base/circuit",
            &[(SILICON, 1), (IRON_PLATE, 1)],
            (CIRCUIT, 1),
            10.0,
            ship,
            T1,
        ),
        recipe(
            "base/nozzle",
            &[(CERAMIC, 2), (GRAPHITE, 1)],
            (NOZZLE, 1),
            10.0,
            ship,
            T1,
        ),
        recipe(
            "base/capacitor",
            &[(GRAPHITE, 2), (CERAMIC, 1)],
            (CAPACITOR, 1),
            10.0,
            ship,
            T1,
        ),
        // The tier marks, station-made.
        recipe(
            "base/armor_plate",
            &[(STEEL, 1), (CERAMIC, 1)],
            (ARMOR_PLATE, 1),
            15.0,
            station(T2_FEE_CR),
            T2,
        ),
        recipe(
            "base/composite",
            &[(CARBON_FIBRE, 2), (STEEL, 1)],
            (COMPOSITE, 1),
            20.0,
            station(T3_FEE_CR),
            T3,
        ),
        // Field supply: plates, rounds, kits and medkits from carried
        // materials, away from a station. 150 rounds per 8 s refill a PDC
        // between fights.
        recipe(
            "base/hull_plate",
            &[(IRON_PLATE, 1)],
            (HullPlate.id(), 1),
            4.0,
            ship,
            T1,
        ),
        recipe(
            "base/pdc_round",
            &[(IRON_PLATE, 1), (GRAPHITE, 1)],
            (PdcRound.id(), 150),
            8.0,
            ship,
            T1,
        ),
        recipe(
            "base/repair_kit",
            &[(HullPlate.id(), 2), (PANEL, 1)],
            (REPAIR_KIT, 1),
            12.0,
            ship,
            T1,
        ),
        recipe(
            "base/medkit",
            &[(WATER, 2), (GRAPHITE, 1)],
            (Medkit.id(), 1),
            8.0,
            ship,
            T1,
        ),
        // The deliberate, expensive ammo stays station-made: torpedoes need
        // steel, so T2; slugs open with the railgun lance, T3.
        recipe(
            "base/torpedo",
            &[(STEEL, 2), (NOZZLE, 1), (CIRCUIT, 1), (MECHANISM, 1)],
            (Torpedo.id(), 1),
            30.0,
            station(T2_FEE_CR),
            T2,
        ),
        recipe(
            "base/rail_slug",
            &[(STEEL, 1)],
            (RailSlug.id(), 2),
            10.0,
            station(T3_FEE_CR),
            T3,
        ),
        // Research packs: one per tier, each at the tier of its dearest
        // input. Craft-only, so the value rule does not price them.
        recipe(
            "base/research_pack",
            &[(IRON_PLATE, 1), (CERAMIC, 1), (SILICON, 1)],
            (RESEARCH_PACK, 1),
            12.0,
            ship,
            T1,
        ),
        recipe(
            "base/advanced_research_pack",
            &[(STEEL, 1), (CIRCUIT, 1), (PANEL, 1)],
            (ADVANCED_RESEARCH_PACK, 1),
            20.0,
            station(T2_FEE_CR),
            T2,
        ),
        recipe(
            "base/expert_research_pack",
            &[(COMPOSITE, 1), (CIRCUIT, 1), (CAPACITOR, 1)],
            (EXPERT_RESEARCH_PACK, 1),
            30.0,
            station(T3_FEE_CR),
            T3,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use nova_gameplay::{
        prelude::{
            plan_craft, recipe_faults, recipe_output_faults, recipe_tier_faults, ship_recipes,
            CraftStationAt, CraftStocks, GameRecipes, GameResearchTree, ResearchNodeDesignId,
            StationAdvancement, StationResearch,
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
        assert_eq!(recipe_tier_faults(&catalog), Vec::new());
        assert_eq!(recipe_output_faults(&catalog), Vec::new());
    }

    /// A torpedo from ore at a station that researched torpedoes queues ten
    /// steps, one per recipe of the chain, each after the steps that feed
    /// it: every iron plate and every graphite the chain takes is one step.
    #[test]
    fn a_torpedo_from_ore_plans_one_step_per_recipe_inputs_first() {
        let recipes = GameRecipes::new(recipe_catalog());
        let ore = [
            (ItemRoleType::IronOre, 14),
            (ItemRoleType::CarbonOre, 10),
            (ItemRoleType::StoneOre, 6),
            (ItemRoleType::WaterIce, 2),
        ];
        let tree = GameResearchTree::new(crate::base_content::research::research_node_catalog());
        let held = tree.closure(&ResearchNodeDesignId::from("base/torpedo_bays"));
        let stocks = CraftStocks {
            ship: ship_recipes(&recipes, &tree, &BTreeSet::new()),
            station: Some(CraftStationAt::new(
                &tree,
                &StationResearch(held),
                StationAdvancement(CraftTierType::T2.floor()),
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
