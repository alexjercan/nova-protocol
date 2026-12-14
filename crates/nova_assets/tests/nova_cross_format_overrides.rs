//! `.nova` declarations that override RON declarations of a dependency,
//! through the production `register_bundles` merge.

use nova_assets::prelude::*;
use nova_gameplay::prelude::GameNovaWorld;
use nova_scenario::prelude::ContentIssues;
use tempfile::TempDir;

#[path = "support/nova.rs"]
mod fixture;
use fixture::{load_catalog_and_merge, write_asset};

/// A RON-only base with the hull section `base/plate`.
const BASE_PLATE_RON: &str = r#"[
    Section((
        base: (
            id: "base/plate",
            name: "Plate",
            description: "A RON hull plate.",
            health: 100.0,
            density: 1.0,
            link_points: [
                (id: "positive_x", position: (0.5, 0.0, 0.0), normal: (1.0, 0.0, 0.0)),
                (id: "negative_x", position: (-0.5, 0.0, 0.0), normal: (-1.0, 0.0, 0.0)),
            ],
        ),
        kind: Hull((render_mesh: None)),
    )),
]"#;

const REFIT_PLATE_NOVA: &str = r#"mod "refit"

section base/plate {
  name = "Refit Plate"
  description = "A .nova hull plate."
  health = 140
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
"#;

#[test]
fn a_nova_override_of_a_ron_base_section_refuses_the_open_world_loudly() {
    let tmp = TempDir::new().expect("create temp asset dir");
    let root = tmp.path();
    write_asset(
        root,
        "base/base.bundle.ron",
        r#"(content: ["sections.content.ron"], meta: (name: "Base Game", version: "0.1.0"))"#,
    );
    write_asset(root, "base/sections.content.ron", BASE_PLATE_RON);
    write_asset(
        root,
        "mods/refit/refit.bundle.ron",
        r#"(content: ["refit.nova"], meta: (name: "Refit", version: "0.1.0"))"#,
    );
    write_asset(root, "mods/refit/refit.nova", REFIT_PLATE_NOVA);
    write_asset(
        root,
        "mods.catalog.ron",
        r#"(mods: [
            (id: "base", bundle: "base/base.bundle.ron", base: true),
            (id: "refit", bundle: "mods/refit/refit.bundle.ron"),
        ])"#,
    );

    let app = load_catalog_and_merge(root, &["base", "refit"]);
    let world = app.world();
    assert!(world.contains_resource::<GameNovaWorld>());
    assert!(!world.contains_resource::<LoadedSectionPacks>());
    let errors: Vec<&str> = world
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .iter()
        .map(|issue| issue.message.as_str())
        .collect();
    assert_eq!(
        errors,
        ["section 'base/plate' is declared in .nova by mod 'refit' and in RON by mod 'base'"]
    );
}
