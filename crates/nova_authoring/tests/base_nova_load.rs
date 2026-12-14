//! The shipped base, loaded through the real `AssetServer` and the production
//! merge, publishes the builders' gameplay from its generated `.nova` files,
//! and a dependent `.nova` mod overrides and references a base item.

#![cfg(unix)]

use std::{collections::BTreeMap, path::Path};

use nova_assets::prelude::*;
use nova_authoring::generation::build_items;
use nova_gameplay::prelude::{GameItems, GameNovaWorld, ItemCategoryType, ItemDesignId};
use nova_scenario::prelude::ContentIssues;

#[path = "../../nova_assets/tests/support/nova.rs"]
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

#[test]
fn the_shipped_base_items_load_from_nova_with_every_builder_field() {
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
