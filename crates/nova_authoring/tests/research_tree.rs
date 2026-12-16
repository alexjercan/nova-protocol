//! Base research and procedural station progression.

use nova_authoring::generation::{
    build_palettes, build_recipes, build_research_nodes, build_section_catalog,
};
use nova_gameplay::prelude::{
    CivilizationId, GameRecipes, GameResearchTree, PlayerResearch, SectionFitting, ShipRoleType,
    ShipSizeType,
};
use nova_world_base::prelude::{
    generate_ship, ShipLayoutRequest, ShipMiningType, ShipPartPack, ShipPartSnapshot,
    ShipSpareDriveType,
};

#[test]
fn a_generated_station_knows_point_defence_at_zero_but_the_player_must_research_it() {
    let recipes = GameRecipes::new(build_recipes());
    let tree = GameResearchTree::new(build_research_nodes());
    let pdc = "base/pdc_kinetic_turret_section";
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
fn a_station_miner_at_zero_fits_the_first_beam_but_the_player_must_research_it() {
    let recipes = GameRecipes::new(build_recipes());
    let tree = GameResearchTree::new(build_research_nodes());
    let beam = "base/mining_beam_section";
    assert!(tree
        .section_advancement(&recipes, beam)
        .is_some_and(|at| at > 0.0));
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
    for seed in 0..4 {
        let miner = ShipLayoutRequest {
            seed,
            civilization: CivilizationId {
                world_seed: 42,
                node: [0, 1, 1],
            },
            role: ShipRoleType::Industrial,
            advancement: 0.0,
            size: ShipSizeType::Advancement,
            spare_drive: ShipSpareDriveType::Without,
            mining: ShipMiningType::Required,
        };
        let layout = generate_ship(&parts, miner).expect("a station's miner generates at 0");
        assert!(
            layout
                .design
                .sections
                .iter()
                .any(|section| section.source.prototype_id() == beam),
            "seed {seed}"
        );
    }
    let mut player = PlayerResearch::new(&tree, &[]);
    assert!(SectionFitting::at(&tree, &recipes, &player)
        .allows(beam)
        .is_err());
    player.unlock(&tree, &"base/mining_beam".into()).unwrap();
    assert!(SectionFitting::at(&tree, &recipes, &player)
        .allows(beam)
        .is_ok());
}

#[test]
fn twin_pierce_research_requires_both_mounts_in_either_order() {
    let recipes = GameRecipes::new(build_recipes());
    let tree = GameResearchTree::new(build_research_nodes());
    let id = "base/twin_pierce_pdc".into();
    let recipe = &recipes
        .section_recipe("base/pdc_twin_pierce_turret_section")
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
