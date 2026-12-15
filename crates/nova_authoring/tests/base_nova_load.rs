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
    build_cargo, build_consumables, build_items, build_recipes, build_research_nodes,
    build_section_catalog,
};
use nova_gameplay::prelude::{
    GameCargoTables, GameConsumables, GameHullRepairs, GameItems, GameNovaWorld, GameRecipes,
    GameResearchTree, ItemCategoryType, ItemDesignId,
};
use nova_lang::ast::SlashId;
use nova_scenario::prelude::ContentIssues;
use nova_ship::prelude::{GameSections, SectionCollider, SectionConfig};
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

    // Ship and station tables load from `.nova`, asteroid drop tables from
    // RON; together they are the builders' catalog.
    let built: BTreeMap<_, _> = build_cargo()
        .into_iter()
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
