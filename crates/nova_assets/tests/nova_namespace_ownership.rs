//! A `.nova` declaration outside its mod namespace overrides a declaration of
//! a dependency, including a transitional RON one, through the production
//! `register_bundles` merge. Every other foreign-namespace declaration and a
//! header that names another mod refuse that mod.

use nova_assets::prelude::*;
use nova_gameplay::prelude::{GameItems, GameNovaWorld, ItemDesignId};
use nova_scenario::prelude::ContentIssues;
use tempfile::TempDir;

#[path = "support/nova.rs"]
mod fixture;
use fixture::{load_catalog_and_merge, refused, write_asset};

/// A RON-only base with the item `base/plate`, a RON-only `relay` mod that
/// depends on it, and the `.nova` mod `refit` that depends on `relay` and
/// carries `refit_nova`.
fn write_world(root: &std::path::Path, refit_nova: &str) {
    write_asset(
        root,
        "base/base.bundle.ron",
        r#"(
            content: ["items.content.ron"],
            meta: (name: "Base Game", version: "0.1.0"),
        )"#,
    );
    write_asset(
        root,
        "base/items.content.ron",
        r#"[
    Item((
        id: "base/plate",
        name: "Plate",
        about: "A RON base plate.",
        category: Repair,
        mass_g: 1000,
        target_price_cr: Some(20),
        craft_only: false,
    )),
]"#,
    );
    write_asset(
        root,
        "mods/relay/relay.bundle.ron",
        r#"(
            content: [],
            meta: (name: "Relay", version: "0.1.0", dependencies: ["base"]),
        )"#,
    );
    write_asset(
        root,
        "mods/refit/refit.bundle.ron",
        r#"(
            content: ["refit.nova"],
            meta: (name: "Refit", version: "0.1.0", dependencies: ["relay"]),
        )"#,
    );
    write_asset(root, "mods/refit/refit.nova", refit_nova);
    write_asset(
        root,
        "mods.catalog.ron",
        r#"(mods: [
            (id: "base", bundle: "base/base.bundle.ron", base: true),
            (id: "relay", bundle: "mods/relay/relay.bundle.ron"),
            (id: "refit", bundle: "mods/refit/refit.bundle.ron"),
        ])"#,
    );
}

fn item(header: &str, keyword: &str, id: &str) -> String {
    format!(
        r#"mod "{header}"

{keyword} {id} {{
  name = "Refit Plate"
  description = "A .nova plate."
  category = material
  mass_g = 1200
  target_price_cr = 30
}}
"#
    )
}

/// Why the load refused `refit` after loading `refit_nova`, or `None` when
/// every mod loaded.
fn refit_refusal(refit_nova: &str) -> Option<String> {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_world(tmp.path(), refit_nova);
    let app = load_catalog_and_merge(tmp.path(), &["base", "relay", "refit"]);
    assert!(app
        .world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .is_empty());
    let refused = refused(&app);
    assert!(
        refused.iter().all(|(id, _)| id == "refit"),
        "only refit may be refused: {refused:?}"
    );
    refused.into_iter().next().map(|(_, reason)| reason)
}

#[test]
fn a_nova_item_overrides_a_ron_base_item_through_a_ron_only_dependency() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_world(tmp.path(), &item("refit", "item", "base/plate"));
    let app = load_catalog_and_merge(tmp.path(), &["base", "relay", "refit"]);
    assert!(
        app.world().contains_resource::<GameNovaWorld>(),
        "{:?}",
        app.world()
            .resource::<ContentIssues>()
            .errors(NOVA_WORLD_ISSUES_KEY)
    );
    let plate = app
        .world()
        .resource::<GameItems>()
        .design(&ItemDesignId::from("base/plate"))
        .clone();
    assert_eq!((plate.name.as_str(), plate.mass_g), ("Refit Plate", 1200));
}

#[test]
fn a_foreign_namespace_declaration_without_a_dependency_target_refuses_its_mod() {
    for (nova, code) in [
        (item("refit", "item", "base/ghost"), "missing_override_target"),
        (item("refit", "item", "nobody/plate"), "foreign_namespace"),
        (item("other", "item", "refit/plate"), "mod_header_mismatch"),
        (
            "mod \"refit\"\n\ncargo base/plate {\n  credits = 0..10\n  rolls = 1\n  items = [{ item = base/plate, qty = 1..2 }]\n}\n"
                .to_owned(),
            "wrong_override_kind",
        ),
    ] {
        let reason = refit_refusal(&nova).unwrap_or_else(|| panic!("{code}: refit loaded"));
        assert!(reason.contains(&format!("ERR[{code}]")), "{code}: {reason}");
    }
    assert_eq!(refit_refusal(&item("refit", "item", "refit/plate")), None);
}
