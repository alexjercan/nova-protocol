//! A dependent `.nova` mod that overrides a shipped `.nova` base section with
//! its own RON presentation, loaded beside the real base content through the
//! production merge, reaches the section registry and the open-world
//! generator, and a New Game start resolves.

#![cfg(unix)]

use std::path::Path;

use nova_assets::prelude::*;
use nova_events::prelude::WorldExtentType;
use nova_gameplay::prelude::{
    GameCargoTables, GameItems, GameNovaWorld, GameRecipes, GameResearchTree,
};
use nova_scenario::prelude::{ContentIssues, RockDesigns};
use nova_ship::prelude::{GameSections, GameStyles, SectionKind};
use nova_world_base::prelude::{starting_station, NovaLayeredWorld};

#[path = "../../nova_assets/tests/support/nova.rs"]
mod fixture;

/// A shipped base hull section that `assets/base/sections/base.nova` declares.
const SECTION: &str = "base/light_hull_section";

const REFIT_NOVA: &str = r#"mod "refit"

section base/light_hull_section {
  name = "Refit Hull Section"
  description = "A .nova refit of the base hull section."
  integrity = 260
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
"#;

/// The presentation the `.nova` override needs: it dresses the base hull
/// with the base hull's own shipped mesh.
const REFIT_ART_RON: &str = r#"[SectionPresentation((
    id: "base/light_hull_section",
    kind: Hull((render_mesh: Some("dep://base/gltf/hull_personnel.glb#Scene0"))),
))]"#;

/// The seed the save continuity test starts its New Game on.
const SEED: u32 = 42;

#[test]
fn a_nova_override_of_a_shipped_base_section_reaches_the_generator_and_a_start() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    // The shipped base, read in place: the asset root holds a link to it, the
    // `.nova` mod and a catalog of the two.
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/base")
        .canonicalize()
        .expect("the shipped base exists");
    std::os::unix::fs::symlink(shipped, root.join("base")).expect("link the shipped base");
    fixture::write_asset(
        root,
        "mods/refit/refit.bundle.ron",
        r#"(content: ["refit.nova", "refit_art.content.ron"], meta: (name: "Refit", version: "0.1.0"))"#,
    );
    fixture::write_asset(root, "mods/refit/refit.nova", REFIT_NOVA);
    fixture::write_asset(root, "mods/refit/refit_art.content.ron", REFIT_ART_RON);
    fixture::write_asset(
        root,
        "mods.catalog.ron",
        r#"(mods: [
            (id: "base", bundle: "base/base.bundle.ron", base: true),
            (id: "refit", bundle: "mods/refit/refit.bundle.ron"),
        ])"#,
    );

    let app = fixture::load_catalog_and_merge(root, &["base", "refit"]);
    let world = app.world();
    let errors = world
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(world.contains_resource::<GameNovaWorld>());

    let registered: Vec<(&str, f32)> = world
        .resource::<GameSections>()
        .0
        .iter()
        .filter(|section| section.base.id == SECTION)
        .map(|section| (section.base.name.as_str(), section.base.health))
        .collect();
    assert_eq!(registered, [("Refit Hull Section", 260.0)]);
    let mesh = world
        .resource::<GameSections>()
        .0
        .iter()
        .find(|section| section.base.id == SECTION)
        .and_then(|section| match &section.kind {
            SectionKind::Hull(hull) => hull.render_mesh.as_ref()?.path().map(str::to_owned),
            _ => None,
        });
    assert_eq!(
        mesh.as_deref(),
        Some("base/gltf/hull_personnel.glb#Scene0"),
        "the RON presentation dresses the .nova section"
    );

    let loaded = world.resource::<LoadedSectionPacks>();
    let generator = NovaLayeredWorld::from_loaded(
        loaded,
        world.resource::<GameStyles>(),
        world.resource::<GameItems>(),
        world.resource::<GameRecipes>(),
        world.resource::<GameResearchTree>(),
        world.resource::<GameCargoTables>(),
        world.resource::<RockDesigns>(),
        WorldExtentType::Unbounded,
    )
    .unwrap_or_else(|faults| panic!("the overridden base builds the generator: {faults:?}"));
    let parts: Vec<(&str, &str)> = generator
        .parts()
        .parts()
        .iter()
        .filter(|part| part.config.base.id == SECTION)
        .map(|part| (part.source.as_str(), part.config.base.name.as_str()))
        .collect();
    assert_eq!(parts, [("refit", "Refit Hull Section")]);
    starting_station(SEED, &generator).expect("the overridden base has a New Game start");
}
