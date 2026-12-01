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

use crate::integrity::NovaIntegrityPlugin;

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

/// An item catalog with the base game's items and their base values, for
/// tests that move stock without merging content. Mirrors the base content
/// builder (`nova_authoring`'s `base_content::items`); a test that reads a
/// mass or a price reads it through this catalog, never as a literal.
pub fn test_items() -> crate::inventory::GameItems {
    use crate::inventory::{ItemCategoryType::*, *};
    let item = |id: &str, name: &str, category, mass_g, price_lot, ask_cr, bid_cr| ItemDesign {
        id: ItemDesignId::from(id),
        name: name.to_string(),
        about: format!("{name} for tests."),
        category,
        mass_g,
        market: ItemMarketType::Traded {
            lot: price_lot,
            ask_cr,
            bid_cr,
        },
    };
    let pack = |id: &str, name: &str, mass_g| ItemDesign {
        id: ItemDesignId::from(id),
        name: name.to_string(),
        about: format!("{name} for tests."),
        category: Research,
        mass_g,
        market: ItemMarketType::CraftOnly,
    };
    let role = |role: ItemRoleType, name: &str, category, mass_g, price_lot, ask_cr, bid_cr| {
        item(role.id(), name, category, mass_g, price_lot, ask_cr, bid_cr)
    };
    GameItems::new([
        role(
            ItemRoleType::HullPlate,
            "Hull plate",
            Repair,
            10_000,
            1,
            40,
            30,
        ),
        role(ItemRoleType::PdcRound, "PDC round", Ammo, 200, 100, 10, 7),
        role(ItemRoleType::RailSlug, "Rail slug", Ammo, 20_000, 1, 40, 30),
        role(ItemRoleType::Torpedo, "Torpedo", Ammo, 150_000, 1, 400, 300),
        role(ItemRoleType::StoneOre, "Stone ore", Raw, 10_000, 1, 4, 3),
        role(ItemRoleType::IronOre, "Iron ore", Raw, 10_000, 1, 16, 12),
        role(ItemRoleType::WaterIce, "Water ice", Raw, 10_000, 1, 12, 9),
        role(ItemRoleType::CarbonOre, "Carbon ore", Raw, 10_000, 1, 8, 6),
        role(ItemRoleType::Rations, "Rations", Food, 2_000, 1, 8, 6),
        role(
            ItemRoleType::SalvagedParts,
            "Salvaged parts",
            Parts,
            25_000,
            1,
            120,
            90,
        ),
        role(ItemRoleType::Medkit, "Medkit", Repair, 2_000, 1, 60, 45),
        item("IronPlate", "Iron plate", Material, 16_000, 1, 40, 30),
        item("Graphite", "Graphite", Material, 16_000, 1, 20, 15),
        item("Water", "Water", Material, 10_000, 1, 15, 11),
        item("Ceramic", "Ceramic", Material, 20_000, 1, 28, 21),
        item("Silicon", "Silicon", Material, 12_000, 1, 35, 26),
        item("Steel", "Steel", Material, 40_000, 1, 124, 93),
        item("CarbonFibre", "Carbon fibre", Material, 20_000, 1, 75, 56),
        item("Frame", "Frame", Parts, 30_000, 1, 100, 75),
        item("Panel", "Panel", Parts, 30_000, 1, 84, 63),
        item("Mechanism", "Mechanism", Parts, 40_000, 1, 124, 93),
        item("Circuit", "Circuit", Parts, 10_000, 1, 94, 70),
        item("Nozzle", "Nozzle", Parts, 50_000, 1, 95, 71),
        item("Capacitor", "Capacitor", Parts, 40_000, 1, 84, 63),
        item("ArmorPlate", "Armor plate", Parts, 50_000, 1, 190, 142),
        item("Composite", "Composite", Parts, 60_000, 1, 342, 256),
        item(
            "UnmarkedCores",
            "Unmarked cores",
            Contraband,
            10_000,
            1,
            300,
            240,
        ),
        item("RepairKit", "Repair kit", Repair, 20_000, 1, 120, 90),
        pack("ResearchPack", "Research pack", 40_000),
        pack("AdvancedResearchPack", "Advanced research pack", 70_000),
        pack("ExpertResearchPack", "Expert research pack", 90_000),
    ])
}

/// The research pack designs of the [`test_items`] research packs, one per
/// tier, as the base content builder authors them. A test that merges
/// [`test_items`] as content merges these and
/// [`test_research_pack_recipes`] too, or the merge refuses each Research
/// item for its missing design or recipe.
pub fn test_research_packs() -> Vec<crate::research::ResearchPackDesign> {
    use crate::{crafting::CraftTierType, inventory::ItemDesignId};
    [
        ("ResearchPack", CraftTierType::T1),
        ("AdvancedResearchPack", CraftTierType::T2),
        ("ExpertResearchPack", CraftTierType::T3),
    ]
    .into_iter()
    .map(|(item, tier)| crate::research::ResearchPackDesign {
        item: ItemDesignId::from(item),
        tier,
    })
    .collect()
}

/// The recipes that make the [`test_research_packs`] items, at each pack's
/// tier, as the base content builder authors them.
pub fn test_research_pack_recipes() -> Vec<crate::crafting::RecipeDesign> {
    use crate::{
        crafting::{CraftSiteType, CraftTierType, RecipeDesign, RecipeDesignId},
        inventory::ItemDesignId,
    };
    [
        (
            "base/research_pack",
            ["IronPlate", "Ceramic", "Silicon"],
            "ResearchPack",
            CraftSiteType::Ship,
            CraftTierType::T1,
        ),
        (
            "base/advanced_research_pack",
            ["Steel", "Circuit", "Panel"],
            "AdvancedResearchPack",
            CraftSiteType::Station { fee_cr: 8 },
            CraftTierType::T2,
        ),
        (
            "base/expert_research_pack",
            ["Composite", "Circuit", "Capacitor"],
            "ExpertResearchPack",
            CraftSiteType::Station { fee_cr: 20 },
            CraftTierType::T3,
        ),
    ]
    .into_iter()
    .map(|(id, inputs, output, site, tier)| RecipeDesign {
        id: RecipeDesignId::from(id),
        inputs: inputs
            .into_iter()
            .map(|input| (ItemDesignId::from(input), 1))
            .collect(),
        output: (ItemDesignId::from(output), 1),
        duration_secs: 10.0,
        site,
        tier,
    })
    .collect()
}

/// The smallest research tree the merge accepts over [`test_items`],
/// [`test_research_packs`] and [`test_research_pack_recipes`]: a root that
/// opens T1 and `sections` (each must open at advancement 0), a T2 node
/// that opens the Advanced research pack recipe and a T3 node that opens
/// the Expert one, each spending one Research pack per unit.
pub fn test_research_tree(sections: &[&str]) -> Vec<crate::research::ResearchNodeDesign> {
    use crate::{
        crafting::{CraftTierType, RecipeDesignId},
        inventory::ItemDesignId,
        research::{
            ResearchEffectType, ResearchGenerationType, ResearchNodeDesign, ResearchNodeDesignId,
        },
    };
    let node = |id: &str,
                tier: CraftTierType,
                needs: &[&str],
                effects: Vec<ResearchEffectType>,
                threshold: f32| ResearchNodeDesign {
        id: ResearchNodeDesignId::from(id),
        name: id.to_string(),
        about: format!("{id} for tests."),
        tier,
        needs: needs
            .iter()
            .map(|need| ResearchNodeDesignId::from(*need))
            .collect(),
        units: if needs.is_empty() { 0 } else { 1 },
        unit_secs: if needs.is_empty() { 0.0 } else { 1.0 },
        packs: if needs.is_empty() {
            Default::default()
        } else {
            [(ItemDesignId::from("ResearchPack"), 1)].into()
        },
        effects,
        generation: ResearchGenerationType::Always { threshold },
    };
    let root = std::iter::once(ResearchEffectType::UnlockTier(CraftTierType::T1))
        .chain(
            sections
                .iter()
                .map(|section| ResearchEffectType::UnlockSection(section.to_string())),
        )
        .collect();
    vec![
        node("base/t1_core", CraftTierType::T1, &[], root, 0.0),
        node(
            "base/t2",
            CraftTierType::T2,
            &["base/t1_core"],
            vec![
                ResearchEffectType::UnlockTier(CraftTierType::T2),
                ResearchEffectType::UnlockRecipe(RecipeDesignId::from(
                    "base/advanced_research_pack",
                )),
            ],
            0.25,
        ),
        node(
            "base/t3",
            CraftTierType::T3,
            &["base/t2"],
            vec![
                ResearchEffectType::UnlockTier(CraftTierType::T3),
                ResearchEffectType::UnlockRecipe(RecipeDesignId::from("base/expert_research_pack")),
            ],
            0.5,
        ),
    ]
}

/// The id of each spine node of [`test_spine_tree`], lowest tier first.
const TEST_SPINE: [&str; 3] = ["base/t1_core", "base/t2", "base/t3"];

/// A research spine over the station recipes of `recipes`, for a fixture
/// station that crafts by tier: `base/t1_core` opens T1 and every T1
/// station recipe, `base/t2` opens T2 and every T2 one, `base/t3` opens T3
/// and every T3 one. A fixture station holds a spine prefix
/// ([`test_spine_research`]).
pub fn test_spine_tree(
    recipes: &crate::crafting::GameRecipes,
) -> crate::research::GameResearchTree {
    use crate::{
        crafting::{CraftSiteType, CraftTierType},
        research::{
            GameResearchTree, ResearchEffectType, ResearchGenerationType, ResearchNodeDesign,
            ResearchNodeDesignId,
        },
    };
    GameResearchTree::new(
        CraftTierType::ALL
            .into_iter()
            .zip(TEST_SPINE)
            .enumerate()
            .map(|(at, (tier, id))| ResearchNodeDesign {
                id: ResearchNodeDesignId::from(id),
                name: id.to_string(),
                about: format!("{id} for tests."),
                tier,
                needs: at
                    .checked_sub(1)
                    .map(|need| ResearchNodeDesignId::from(TEST_SPINE[need]))
                    .into_iter()
                    .collect(),
                units: u32::from(at > 0),
                unit_secs: if at > 0 { 1.0 } else { 0.0 },
                packs: Default::default(),
                effects: std::iter::once(ResearchEffectType::UnlockTier(tier))
                    .chain(
                        recipes
                            .iter()
                            .filter(|recipe| {
                                recipe.tier == tier && recipe.site != CraftSiteType::Ship
                            })
                            .map(|recipe| ResearchEffectType::UnlockRecipe(recipe.id.clone())),
                    )
                    .collect(),
                generation: ResearchGenerationType::Always {
                    threshold: tier.floor(),
                },
            }),
    )
}

/// The [`test_spine_tree`] nodes a fixture station of `tier` holds: the
/// spine up to that tier.
pub fn test_spine_research(
    tier: crate::crafting::CraftTierType,
) -> crate::research::StationResearch {
    use crate::{crafting::CraftTierType, research::StationResearch};
    StationResearch(
        CraftTierType::ALL
            .into_iter()
            .zip(TEST_SPINE)
            .filter(|(each, _)| *each <= tier)
            .map(|(_, id)| id.into())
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
