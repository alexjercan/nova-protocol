//! The shipped base, loaded through the real `AssetServer` and the production
//! merge, publishes the builders' gameplay from its generated `.nova` files,
//! and a dependent `.nova` mod overrides and references a base item.

#![cfg(unix)]

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use nova_assets::prelude::*;
use nova_authoring::generation::{
    build_asteroid_ore_tables, build_cargo, build_consumables, build_encounters, build_items,
    build_jobs, build_palettes, build_recipes, build_research_nodes, build_scenarios,
    build_section_catalog, build_ships, build_start_roles, build_stations,
};
use nova_gameplay::prelude::{
    GameCargoTables, GameConsumables, GameEncounters, GameHullRepairs, GameItems, GameJobDesigns,
    GameNovaWorld, GameRecipes, GameResearchTree, ItemCategoryType, ItemDesignId,
};
use nova_lang::ast::SlashId;
use nova_scenario::prelude::{
    ContentIssues, GameScenarios, GameShipDesigns, GameStartRoles, GameStationDesigns, ShipDesign,
};
use nova_ship::prelude::{GameSections, GameStyles, SectionCollider, SectionConfig};
use serde_json::Value;

#[path = "../../nova_assets/tests/support/nova.rs"]
#[expect(
    dead_code,
    reason = "this test loads the shipped base, not the fixture worlds the support file also builds"
)]
mod fixture;

/// A mod that overrides a base item and adds one that sits beside it.
const REFIT_NOVA: &str = r#"mod "refit"

item base/HullPlate {
  name = "Refit hull plate"
  description = "A lighter plate."
  category = repair
  mass_g = 9000
  target_price_cr = 26
}

item refit/Bolt {
  name = "Bolt"
  description = "A bolt."
  category = parts
  mass_g = 50
  target_price_cr = 2
}
"#;

fn load(root: &Path, refit: Option<&str>) -> bevy::prelude::App {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/base")
        .canonicalize()
        .expect("the shipped base exists");
    std::os::unix::fs::symlink(shipped, root.join("base")).expect("link the shipped base");
    let mut catalog = r#"(id: "base", bundle: "base/base.bundle.ron", base: true),"#.to_string();
    if let Some(source) = refit {
        fixture::write_asset(
            root,
            "mods/refit/refit.bundle.ron",
            r#"(content: ["refit.nova"], meta: (name: "Refit", version: "0.1.0"))"#,
        );
        fixture::write_asset(root, "mods/refit/refit.nova", source);
        catalog.push_str(r#"(id: "refit", bundle: "mods/refit/refit.bundle.ron"),"#);
    }
    fixture::write_asset(root, "mods.catalog.ron", &format!("(mods: [{catalog}])"));
    let enabled: &[&str] = if refit.is_some() {
        &["base", "refit"]
    } else {
        &["base"]
    };
    let app = fixture::load_catalog_and_merge(root, enabled);
    if let Some(fatal) = app.world().get_resource::<FatalAssetFailure>() {
        panic!("the load failed: {}", fatal.detail);
    }
    app
}

/// The mods the load refused, with why.
fn refused(app: &bevy::prelude::App) -> Vec<(String, String)> {
    app.world()
        .resource::<ModQuarantine>()
        .disabled
        .iter()
        .map(|refused| (refused.id.clone(), refused.reason.clone()))
        .collect()
}

/// Every place `a` and `b` differ beyond float rounding, as JSON paths. A
/// lifted section field can sit one rounding step off its builder value (a
/// degree arc read back as radians). A builder's `self://` asset path is the
/// loaded `base/` one: the load resolves it against the bundle.
fn differences(path: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
    match (a, b) {
        (Value::String(x), Value::String(y))
            if x.strip_prefix("self://")
                .is_some_and(|rest| y.strip_prefix("base/") == Some(rest)) => {}
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if (x - y).abs() > 1e-5 * x.abs().max(y.abs()).max(1.0) {
                out.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (index, (x, y)) in x.iter().zip(y).enumerate() {
                differences(&format!("{path}[{index}]"), x, y, out);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                match (x.get(key), y.get(key)) {
                    (Some(x), Some(y)) => differences(&format!("{path}.{key}"), x, y, out),
                    (x, y) => out.push(format!("{path}.{key}: {x:?} != {y:?}")),
                }
            }
        }
        _ if a == b => {}
        _ => out.push(format!("{path}: {a} != {b}")),
    }
}

/// A builder hull as `.nova` states it: no style, which the spawn names.
fn hull_as_nova_states(mut design: ShipDesign) -> ShipDesign {
    design.presentation.style = None;
    design
}

/// `design` with each section turn written as the one of `q` and `-q` whose
/// first non-zero component is positive. Both are the same turn; a half turn
/// read back from Euler degrees can come out as either.
fn one_sign_per_turn(mut design: ShipDesign) -> ShipDesign {
    for section in &mut design.sections {
        let q = section.rotation;
        let first = [q.w, q.x, q.y, q.z]
            .into_iter()
            .find(|component| component.abs() > 1e-6)
            .unwrap_or(1.0);
        if first < 0.0 {
            section.rotation = -q;
        }
    }
    design
}

/// A builder section as `.nova` states it: a section with no collider is a
/// unit cube.
fn as_nova_states(mut config: SectionConfig) -> SectionConfig {
    config.base.collider.get_or_insert(SectionCollider::Cuboid {
        size: bevy::prelude::Vec3::ONE,
    });
    config
}

#[test]
fn the_shipped_base_loads_from_nova_with_every_builder_field() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let app = load(tmp.path(), None);
    let world = app.world();
    let errors = world
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY);
    assert!(errors.is_empty(), "{errors:?}");
    let nova = world.resource::<GameNovaWorld>();
    assert_eq!(nova.items.len(), build_items().len());

    let loaded: BTreeMap<_, _> = world
        .resource::<GameItems>()
        .iter()
        .map(|item| (item.id.clone(), item.clone()))
        .collect();
    let built: BTreeMap<_, _> = build_items()
        .into_iter()
        .map(|item| (item.id.clone(), item))
        .collect();
    assert_eq!(loaded, built);

    // The craft-only packs have a single-output recipe each, yet no anchor:
    // neither the compiled world nor the live registry prices them.
    for pack in [
        "base/ResearchPack",
        "base/AdvancedResearchPack",
        "base/ExpertResearchPack",
    ] {
        assert_eq!(nova.anchor_price(&SlashId::new(pack)), None, "{pack}");
        let design = &loaded[&ItemDesignId::from(pack)];
        assert!(design.craft_only && !design.is_traded(), "{pack}");
    }

    let recipes = world.resource::<GameRecipes>();
    let built: BTreeMap<_, _> = build_recipes()
        .into_iter()
        .map(|recipe| (recipe.id.clone(), recipe))
        .collect();
    assert_eq!(recipes.0, built);

    let research: Vec<_> = world
        .resource::<GameResearchTree>()
        .iter()
        .cloned()
        .collect();
    assert_eq!(research, build_research_nodes());

    // Ship, station and asteroid ore tables all load from `.nova`.
    let built: BTreeMap<_, _> = build_cargo()
        .into_iter()
        .chain(build_asteroid_ore_tables())
        .map(|cargo| (cargo.id.clone(), cargo))
        .collect();
    assert_eq!(world.resource::<GameCargoTables>().tables, built);

    let consumables: Vec<_> = world
        .resource::<GameConsumables>()
        .iter()
        .cloned()
        .collect();
    assert_eq!(consumables, build_consumables());
    let hull_repairs = world.resource::<GameHullRepairs>();
    let rule = hull_repairs
        .resolve("base/light_hull_section")
        .expect("the base repairs every section");
    assert_eq!(
        (rule.item.as_str(), rule.health, rule.duration_secs),
        ("base/HullPlate", 45.0, 4.0)
    );

    let sections: BTreeMap<_, _> = world
        .resource::<GameSections>()
        .0
        .iter()
        .map(|section| (section.base.id.clone(), section))
        .collect();
    let built = build_section_catalog();
    assert_eq!(sections.len(), built.len());
    let mut found = Vec::new();
    for built in built {
        let id = built.base.id.clone();
        let loaded = sections[&id];
        differences(
            &id,
            &serde_json::to_value(as_nova_states(built)).expect("serialize"),
            &serde_json::to_value(loaded).expect("serialize"),
            &mut found,
        );
    }
    assert!(found.is_empty(), "{}", found.join("\n"));

    // Ships and stations load from `.nova` hulls dressed by their RON voices.
    let ships = world.resource::<GameShipDesigns>();
    let built = build_ships();
    assert_eq!(ships.len(), built.len());
    for built in built {
        let loaded = ships.get_design(&built.id).expect("the base ship loads");
        assert_eq!(loaded.name, built.name);
        differences(
            built.id.as_str(),
            &serde_json::to_value(one_sign_per_turn(hull_as_nova_states(built.design)))
                .expect("serialize"),
            &serde_json::to_value(one_sign_per_turn(loaded.design.clone())).expect("serialize"),
            &mut found,
        );
    }
    // A `.nova` station holds the research at advancement 0, the roots.
    let roots: Vec<_> = build_research_nodes()
        .into_iter()
        .filter(|node| node.needs.is_empty())
        .map(|node| node.id)
        .collect();
    let stations = world.resource::<GameStationDesigns>();
    let built = build_stations();
    assert_eq!(stations.len(), built.len());
    for built in built {
        let loaded = stations
            .get_design(&built.id.as_str().into())
            .expect("the base station loads");
        assert_eq!(
            (loaded.name.as_str(), loaded.about.as_str()),
            (built.name.as_str(), "")
        );
        assert_eq!(loaded.design.research, roots);
        differences(
            built.id.as_str(),
            &serde_json::to_value(one_sign_per_turn(hull_as_nova_states(built.design)))
                .expect("serialize"),
            &serde_json::to_value(one_sign_per_turn(loaded.design.hull.clone()))
                .expect("serialize"),
            &mut found,
        );
    }
    assert!(found.is_empty(), "{}", found.join("\n"));

    // The faction palettes load from `.nova` profiles; a builder colour is
    // 8-bit sRGB, so it reads back the same.
    let palettes = &world.resource::<GameStyles>().palettes;
    let built = build_palettes();
    assert_eq!(palettes.len(), built.len());
    for (built, loaded) in built.iter().zip(palettes) {
        differences(
            built.id.as_str(),
            &serde_json::to_value(built).expect("serialize"),
            &serde_json::to_value(loaded).expect("serialize"),
            &mut found,
        );
    }
    assert!(found.is_empty(), "{}", found.join("\n"));

    // Jobs, start roles and encounters load from `.nova` as built: a
    // delivery keeps its item category, and a role its kit and style.
    differences(
        "jobs",
        &serde_json::to_value(&build_jobs().0).expect("serialize"),
        &serde_json::to_value(&world.resource::<GameJobDesigns>().0).expect("serialize"),
        &mut found,
    );
    differences(
        "start roles",
        &serde_json::to_value(build_start_roles()).expect("serialize"),
        &serde_json::to_value(&world.resource::<GameStartRoles>().0).expect("serialize"),
        &mut found,
    );
    let built: BTreeMap<_, _> = build_encounters()
        .into_iter()
        .map(|encounter| (encounter.id.clone(), encounter))
        .collect();
    differences(
        "encounters",
        &serde_json::to_value(&built).expect("serialize"),
        &serde_json::to_value(&world.resource::<GameEncounters>().0).expect("serialize"),
        &mut found,
    );
    assert!(found.is_empty(), "{}", found.join("\n"));

    // Scenarios load from `.nova` as built: every world, watch, filter and
    // action, handler labels and canvas points included.
    let built: BTreeMap<_, _> = build_scenarios()
        .into_iter()
        .map(|scenario| (scenario.id.clone(), scenario))
        .collect();
    let loaded: BTreeMap<_, _> = world
        .resource::<GameScenarios>()
        .0
        .iter()
        .filter(|(id, _)| built.contains_key(*id))
        .collect();
    differences(
        "scenarios",
        &serde_json::to_value(&built).expect("serialize"),
        &serde_json::to_value(&loaded).expect("serialize"),
        &mut found,
    );
    assert!(found.is_empty(), "{}", found.join("\n"));

    // The base handler keeps a destroyed ship's hold dropping.
    assert!(nova.ejects_ship_cargo_on_destroy(None));
    assert!(nova.ejects_ship_cargo_on_destroy(Some("base/any_ship")));
}

#[test]
fn a_nova_mod_overrides_a_base_item_and_adds_its_own() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let app = load(tmp.path(), Some(REFIT_NOVA));
    assert_eq!(refused(&app), []);
    let world = app.world();
    let errors = world
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY);
    assert!(errors.is_empty(), "{errors:?}");
    let items = world.resource::<GameItems>();
    let plate = items.design(&ItemDesignId::from("base/HullPlate"));
    assert_eq!(
        (
            plate.name.as_str(),
            plate.mass_g,
            plate.target_price_cr,
            plate.category
        ),
        (
            "Refit hull plate",
            9_000,
            Some(26),
            ItemCategoryType::Repair
        )
    );
    let bolt = items.design(&ItemDesignId::from("refit/Bolt"));
    assert_eq!(bolt.category, ItemCategoryType::Parts);
    assert_eq!(items.iter().count(), build_items().len() + 1);
}

#[test]
fn an_invalid_nova_mod_is_refused_alone_and_the_base_items_stay() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let app = load(
        tmp.path(),
        Some(&REFIT_NOVA.replace("mass_g = 50", "mass_g = 0")),
    );
    let refused = refused(&app);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0].0, "refit");
    assert!(refused[0].1.contains("refit/Bolt"), "{refused:?}");
    let world = app.world();
    assert!(world.contains_resource::<GameNovaWorld>());
    let items = world.resource::<GameItems>();
    assert_eq!(items.iter().count(), build_items().len());
    assert_eq!(
        items.design(&ItemDesignId::from("base/HullPlate")).name,
        "Hull plate"
    );
}
