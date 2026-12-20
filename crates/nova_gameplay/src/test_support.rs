//! The crate's headless avian test app, behind the `test-support` feature.
//!
//! The avian-free halves of nova's pipelines are unit-tested directly in their
//! own modules (driving `ConnectedTo` / `HealthApplyDamage` by hand). These
//! helpers cover the other half - anything whose inputs are physics-driven
//! (collision and blast damage, ship graph publication, the flight controller,
//! the turret and torpedo sections) and
//! so needs a real avian world to produce `ColliderOf` links and
//! `ComputedMass`.
//!
//! Behind a FEATURE, not `#[cfg(test)]`: a `cfg(test)` module is invisible
//! across a crate boundary, and the crates split out of `nova_gameplay` test
//! against this same harness. The feature keeps avian's test wiring out of
//! every release build, which a plain `pub` would not.

use core::time::Duration;

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};

use crate::{
    integrity::NovaIntegrityPlugin,
    prelude::{RecipeDesign, RecipeOutput},
};

/// A `.nova` world of the five base asteroids, each `base/<kind>` at its own
/// kind. An ore rock rolls one guaranteed ore of [`test_items`] per cut
/// corner; `base/plain` has no reward rule.
pub fn test_asteroid_rules() -> crate::nova_world::ActiveEngineRules {
    use nova_lang::{
        compile::{compile_world, ModPackage},
        parser::parse_nova,
    };
    let items = test_items();
    let mut source = String::new();
    for (kind, ore) in [
        ("rock", Some("StoneOre")),
        ("metal", Some("IronOre")),
        ("ice", Some("WaterIce")),
        ("carbon", Some("CarbonOre")),
        ("plain", None),
    ] {
        source += &format!("asteroid base/{kind} {{ kind = {kind} }}\n");
        if let Some(ore) = ore {
            let price = items
                .design(&format!("base/{ore}").as_str().into())
                .target_price_cr;
            source += &format!(
                "item base/{ore} {{ name = \"{ore}\", description = \"{ore}\", category = raw, \
                 mass_g = 10000, target_price_cr = {price} }}\n\
                 cargo base/{kind}_ore {{ items = [{{ item = base/{ore}, qty = 1 }}] }}\n\
                 world {{ on OnAsteroidMined {{\n  filter asteroid(id = base/{kind})\n  \
                 spawn_canister(cargo = base/{kind}_ore)\n}} }}\n"
            );
        }
    }
    let file = parse_nova(&source).expect("the asteroid fixture parses");
    crate::nova_world::GameNovaWorld(
        compile_world(&[ModPackage {
            id: "base".into(),
            namespace: "base".into(),
            dependencies: vec![],
            external: Vec::new(),
            files: vec![file],
        }])
        .expect("the asteroid fixture compiles"),
    )
    .rules_for("", true)
}

/// An instant assembly recipe for a fixture section prototype.
pub fn test_section_recipe(id: &str, inputs: &[(&str, u32)]) -> RecipeDesign {
    RecipeDesign {
        id: format!("fixture/assemble_{id}").as_str().into(),
        inputs: inputs
            .iter()
            .map(|&(item, count)| (item.into(), count))
            .collect(),
        output: RecipeOutput::Section(id.to_owned()),
        duration_secs: None,
    }
}

/// Wildcard hull repair rule using `HullPlate`, for tests that exercise repair
/// views or jobs without loading base content bundles.
pub fn test_hull_repairs() -> crate::nova_world::GameHullRepairs {
    use std::collections::BTreeMap;

    use nova_lang::ast::{HullRepairDecl, IdPattern, SlashId};

    crate::nova_world::GameHullRepairs(BTreeMap::from([(
        IdPattern::Any,
        HullRepairDecl {
            target: IdPattern::Any,
            item: SlashId::new("base/HullPlate"),
            health: 20.0,
            duration_secs: 4.0,
            span: default(),
        },
    )]))
}

/// A headless avian app wired with the full integrity pipeline.
///
/// Mirrors avian's own test harness (`MinimalPlugins` + `TransformPlugin` + `AssetPlugin` +
/// `MeshPlugin` + `PhysicsPlugins`); `MeshPlugin` is required because nova enables avian's
/// `collider-from-mesh` feature, whose collider backend reads `AssetEvent<Mesh>` and panics
/// on a `Messages<AssetEvent<Mesh>>` that was never initialized. A fixed manual timestep
/// makes stepping deterministic, and gravity is zeroed so a body stays exactly where the
/// test puts it.
pub fn integrity_physics_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.finish();
    app
}

/// The same harness without `finish()`, for tests that must add further
/// plugins first (the flight tests add the bcs PD controller); the caller
/// finishes the app itself.
pub fn unfinished_integrity_physics_app() -> App {
    unfinished_integrity_physics_app_with(PhysicsPlugins::default())
}

/// The same harness with a caller-supplied physics plugin group, for tests
/// that need a non-default physics setup (the projectile-hook tests register
/// `with_collision_hooks`, as `NovaGameplayPlugin` does).
pub fn unfinished_integrity_physics_app_with(physics: impl PluginGroup) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        bevy::asset::AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
    ));
    app.add_plugins(physics);
    app.add_plugins(crate::contact_model::ContactModelPlugin);
    app.add_plugins(crate::position_carry::PositionCarryPlugin);
    app.add_plugins(crate::contact_carry::ContactCarryPlugin);
    // NovaIntegrityPlugin brings the health store with it.
    app.add_plugins(NovaIntegrityPlugin);
    app.insert_resource(Gravity(Vec3::ZERO));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        1.0 / 60.0,
    )));
    app
}

/// Step the app enough times for avian to link colliders (`ColliderOf`) and finalize masses
/// (`ComputedMass`). A single update is not enough - mass is computed over the first few
/// steps, and reading it too early yields `NaN`.
pub fn settle(app: &mut App) {
    for _ in 0..4 {
        app.update();
    }
}

/// A compiled world with no authored content, for systems tests without the asset merge.
pub fn test_nova_world() -> crate::nova_world::GameNovaWorld {
    crate::nova_world::GameNovaWorld(
        nova_lang::compile::compile_world(&[]).expect("empty fixture compiles"),
    )
}

/// One authored item and its compiled repair, for use-system tests without the asset merge.
pub fn test_item_use_rules(
    item: &str,
    health: f32,
    duration_secs: f32,
) -> crate::nova_world::ActiveEngineRules {
    use nova_lang::{
        ast::{Decl, EventHandler, SlashId},
        compile::{compile_world, ModPackage},
    };
    let (namespace, _) = item.split_once('/').expect("fixture id is namespaced");
    let mut file = nova_lang::parser::parse_nova(&format!(
        "item {item} {{ name = \"Repair fixture\" description = \"Repair stock\" category = repair mass_g = 100 target_price_cr = 10 }}"
    ))
    .expect("fixture item parses");
    file.decls
        .push(Decl::World(vec![EventHandler::repair_item_use(
            SlashId::new(item),
            f64::from(health),
            f64::from(duration_secs),
        )]));
    crate::nova_world::GameNovaWorld(
        compile_world(&[ModPackage {
            id: namespace.into(),
            namespace: namespace.into(),
            dependencies: vec![],
            files: vec![file],
            external: vec![],
        }])
        .expect("fixture item use compiles"),
    )
    .rules_for("", true)
}

/// An item catalog with the base game's items and their base values, for
/// tests that move stock without merging content. Mirrors the base content
/// builder (`nova_authoring`'s `base_content::items`); a test that reads a
/// mass or a price reads it through this catalog, never as a literal.
pub fn test_items() -> crate::inventory::GameItems {
    use crate::inventory::{ItemCategoryType::*, *};
    let item = |id: &str, name: &str, category, mass_g, target_price_cr| ItemDesign {
        id: ItemDesignId::from(id),
        name: name.to_string(),
        about: format!("{name} for tests."),
        category,
        mass_g,
        target_price_cr,
    };
    GameItems::new([
        item("base/HullPlate", "Hull plate", Repair, 10_000, 28),
        item("base/PdcRound", "PDC round", Ammo, 200, 1),
        item("base/RailSlug", "Rail slug", Ammo, 20_000, 35),
        item("base/Torpedo", "Torpedo", Ammo, 150_000, 304),
        item("base/StoneOre", "Stone ore", Raw, 10_000, 3),
        item("base/IronOre", "Iron ore", Raw, 10_000, 14),
        item("base/WaterIce", "Water ice", Raw, 10_000, 10),
        item("base/CarbonOre", "Carbon ore", Raw, 10_000, 7),
        item("base/Rations", "Rations", Food, 2_000, 7),
        item("base/Medkit", "Medkit", Medical, 2_000, 34),
        item("base/IronPlate", "Iron plate", Material, 16_000, 28),
        item("base/Graphite", "Graphite", Material, 16_000, 14),
        item("base/Water", "Water", Material, 10_000, 10),
        item("base/Ceramic", "Ceramic", Material, 20_000, 16),
        item("base/Silicon", "Silicon", Material, 12_000, 20),
        item("base/Steel", "Steel", Material, 40_000, 70),
        item("base/CarbonFibre", "Carbon fibre", Material, 20_000, 42),
        item("base/Frame", "Frame", Parts, 30_000, 56),
        item("base/Panel", "Panel", Parts, 30_000, 44),
        item("base/Mechanism", "Mechanism", Parts, 40_000, 70),
        item("base/Circuit", "Circuit", Parts, 10_000, 48),
        item("base/Nozzle", "Nozzle", Parts, 50_000, 46),
        item("base/Capacitor", "Capacitor", Parts, 40_000, 44),
        item("base/ArmorPlate", "Armor plate", Parts, 50_000, 86),
        item("base/Composite", "Composite", Parts, 60_000, 154),
        item(
            "base/UnmarkedCores",
            "Unmarked cores",
            Contraband,
            10_000,
            270,
        ),
        item("base/RepairKit", "Repair kit", Repair, 20_000, 100),
        item("base/ResearchPack", "Research pack", Research, 1_000, 64),
        item(
            "base/AdvancedResearchPack",
            "Advanced research pack",
            Research,
            1_000,
            162,
        ),
        item(
            "base/ExpertResearchPack",
            "Expert research pack",
            Research,
            1_000,
            246,
        ),
    ])
}

/// The recipes for the research inputs in [`test_items`].
pub fn test_research_pack_recipes() -> Vec<crate::crafting::RecipeDesign> {
    use crate::{
        crafting::{RecipeDesign, RecipeDesignId, RecipeOutput},
        inventory::ItemDesignId,
    };
    [
        (
            "base/research_pack",
            ["base/IronPlate", "base/Ceramic", "base/Silicon"],
            "base/ResearchPack",
        ),
        (
            "base/advanced_research_pack",
            ["base/Steel", "base/Circuit", "base/Panel"],
            "base/AdvancedResearchPack",
        ),
        (
            "base/expert_research_pack",
            ["base/Composite", "base/Circuit", "base/Capacitor"],
            "base/ExpertResearchPack",
        ),
    ]
    .into_iter()
    .map(|(id, inputs, output)| RecipeDesign {
        id: RecipeDesignId::from(id),
        inputs: inputs
            .into_iter()
            .map(|input| (ItemDesignId::from(input), 1))
            .collect(),
        output: RecipeOutput::Item(ItemDesignId::from(output), 1),
        duration_secs: Some(10.0),
    })
    .collect()
}

/// The smallest research tree the merge accepts over [`test_items`],
/// and [`test_research_pack_recipes`]: a root that
/// opens T1 and `sections` (each must open at advancement 0), a T2 node
/// that opens the Advanced research pack recipe and a T3 node that opens
/// the Expert one, each spending one Research pack per unit.
pub fn test_research_tree(sections: &[&str]) -> Vec<crate::research::ResearchNodeDesign> {
    use crate::{
        crafting::RecipeDesignId,
        inventory::ItemDesignId,
        research::{
            ResearchCostLine, ResearchEffectType, ResearchNodeDesign, ResearchNodeDesignId,
        },
    };
    let node = |id: &str, needs: &[&str], effects: Vec<ResearchEffectType>| ResearchNodeDesign {
        id: ResearchNodeDesignId::from(id),
        name: id.to_string(),
        about: format!("{id} for tests."),
        needs: needs
            .iter()
            .map(|need| ResearchNodeDesignId::from(*need))
            .collect(),
        costs: if needs.is_empty() {
            Vec::new()
        } else {
            vec![ResearchCostLine {
                item: ItemDesignId::from("base/ResearchPack"),
                count: 1,
                duration_secs: 1.0,
            }]
        },
        effects,
        repeats: false,
        repeat_scale: None,
    };
    let root = sections
        .iter()
        .map(|section| {
            ResearchEffectType::UnlockRecipe(format!("fixture/assemble_{section}").as_str().into())
        })
        .collect();
    vec![
        node("base/t1_core", &[], root),
        node(
            "base/t2",
            &["base/t1_core"],
            vec![ResearchEffectType::UnlockRecipe(RecipeDesignId::from(
                "base/advanced_research_pack",
            ))],
        ),
        node(
            "base/t3",
            &["base/t2"],
            vec![ResearchEffectType::UnlockRecipe(RecipeDesignId::from(
                "base/expert_research_pack",
            ))],
        ),
    ]
}

/// Fixture research IDs in prerequisite order.
const TEST_SPINE: [&str; 3] = ["base/t1_core", "base/t2", "base/t3"];

/// A prerequisite chain with no recipe locks.
pub fn test_spine_tree() -> crate::research::GameResearchTree {
    use crate::{
        inventory::ItemDesignId,
        research::{GameResearchTree, ResearchCostLine, ResearchNodeDesign},
    };
    GameResearchTree::new(TEST_SPINE.into_iter().enumerate().map(|(depth, id)| {
        ResearchNodeDesign {
            id: id.into(),
            name: id.into(),
            about: format!("{id} for tests."),
            needs: depth
                .checked_sub(1)
                .map(|need| TEST_SPINE[need].into())
                .into_iter()
                .collect(),
            costs: if depth > 0 {
                vec![ResearchCostLine {
                    item: ItemDesignId::from("base/ResearchPack"),
                    count: 1,
                    duration_secs: 1.0,
                }]
            } else {
                Vec::new()
            },
            effects: vec![],
            repeats: false,
            repeat_scale: None,
        }
    }))
}

/// The nodes a fixture station holds through `depth`.
pub fn test_spine_research(depth: usize) -> crate::research::StationResearch {
    crate::research::StationResearch(
        TEST_SPINE
            .into_iter()
            .take(depth + 1)
            .map(Into::into)
            .collect(),
    )
}

/// Show every interface feature, as a generated world does, in a test app
/// that never runs the scenario loader. The loader inserts
/// [`InterfaceFeatures`](crate::interface_features::InterfaceFeatures) at
/// load; without it the interface does not open.
pub fn show_every_interface_feature(app: &mut App) {
    app.insert_resource(crate::interface_features::InterfaceFeatures::every());
}
