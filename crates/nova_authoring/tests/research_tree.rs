//! Base research and procedural station progression.

use nova_authoring::generation::{
    build_palettes, build_recipes, build_research_nodes, build_section_catalog,
};
use nova_gameplay::prelude::{GameRecipes, GameResearchTree, PlayerResearch, SectionFitting};
use nova_world_base::prelude::{ShipPartPack, ShipPartSnapshot};

#[test]
fn a_generated_station_knows_point_defence_at_zero_but_the_player_must_research_it() {
    let recipes = GameRecipes::new(build_recipes());
    let tree = GameResearchTree::new(build_research_nodes());
    let pdc = "pdc_kinetic_turret_section";
    assert_eq!(tree.section_advancement(&recipes, pdc), Some(0.0));
    let parts = ShipPartSnapshot::build(
        &[ShipPartPack {
            id: "base".to_owned(),
            dependencies: vec![],
            sections: build_section_catalog(),
        }],
        &build_palettes(),
        &tree,
        &recipes,
    )
    .expect("base meets the generator's zero-advancement requirements");
    assert!(parts.known(0.0).iter().any(|part| part.id() == pdc));
    assert!(tree
        .sections(&recipes, &tree.universal())
        .iter()
        .any(|id| id == pdc));
    let mut player = PlayerResearch::new(&tree, &[]);
    assert!(SectionFitting::at(&tree, &recipes, &player)
        .allows(pdc)
        .is_err());
    player.unlock(&tree, &"base/pdc_ammo".into()).unwrap();
    assert!(SectionFitting::at(&tree, &recipes, &player)
        .allows(pdc)
        .is_ok());
}

#[test]
fn twin_pierce_research_requires_both_mounts_in_either_order() {
    let recipes = GameRecipes::new(build_recipes());
    let tree = GameResearchTree::new(build_research_nodes());
    let id = "base/twin_pierce_pdc".into();
    let recipe = &recipes
        .section_recipe("pdc_twin_pierce_turret_section")
        .unwrap()
        .id;
    for needs in [
        ["base/pierce_pdc", "base/twin_pdc"],
        ["base/twin_pdc", "base/pierce_pdc"],
    ] {
        let mut player = PlayerResearch::new(&tree, &[]);
        assert!(!tree
            .get(&id)
            .unwrap()
            .needs
            .iter()
            .all(|need| player.holds(need)));
        player.unlock(&tree, &needs[0].into()).unwrap();
        assert!(!tree.recipe_unlocked(recipe, &player.held()));
        assert!(!tree
            .get(&id)
            .unwrap()
            .needs
            .iter()
            .all(|need| player.holds(need)));
        player.unlock(&tree, &needs[1].into()).unwrap();
        assert!(tree
            .get(&id)
            .unwrap()
            .needs
            .iter()
            .all(|need| player.holds(need)));
        assert!(!tree.recipe_unlocked(recipe, &player.held()));
        player.unlock(&tree, &id).unwrap();
        assert!(tree.recipe_unlocked(recipe, &player.held()));
    }
}
