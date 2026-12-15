//! The base manifest's rock designs and Basic Training start, through the
//! production merge over the shipped base: what the open-world generator
//! draws, what a mod may add or override, and what the merge refuses.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use nova_assets::prelude::*;
use nova_events::prelude::WorldExtentType;
use nova_gameplay::prelude::{GameCargoTables, GameItems, GameRecipes, GameResearchTree};
use nova_scenario::prelude::{
    ContentIssues, RockDesigns, TrainingStart, KIND_CARBON, KIND_ICE, KIND_METAL, KIND_ROCK,
};
use nova_ship::prelude::GameStyles;
use nova_world::prelude::{generate_sector, SectorCoord, WorldConfig};
use nova_world_base::prelude::{
    NovaLayeredWorld, OPEN_WORLD_ACTIVE_RADIUS, OPEN_WORLD_SECTOR_EDGE,
};

#[path = "../../nova_assets/tests/support/nova.rs"]
mod fixture;

/// The rock defaults `assets/base/base.bundle.ron` names.
const SHIPPED_ROCKS: &str = r#"rock_designs: Some((
        rock: "base/rock",
        metal: "base/metal",
        ice: "base/ice",
        carbon: "base/carbon",
    )),"#;

/// The shipped base, read in place: every entry of `assets/base` linked into
/// `root/base`, with `manifest` the base manifest, or the shipped one.
fn link_base(root: &Path, manifest: Option<String>) {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/base")
        .canonicalize()
        .expect("the shipped base exists");
    let Some(manifest) = manifest else {
        std::os::unix::fs::symlink(&shipped, root.join("base")).expect("link the shipped base");
        return;
    };
    let base = root.join("base");
    std::fs::create_dir_all(&base).expect("create the base folder");
    for entry in std::fs::read_dir(&shipped).expect("read the shipped base") {
        let entry = entry.expect("a base entry");
        if entry.file_name() != "base.bundle.ron" {
            std::os::unix::fs::symlink(entry.path(), base.join(entry.file_name()))
                .expect("link a base entry");
        }
    }
    std::fs::write(base.join("base.bundle.ron"), manifest).expect("write the base manifest");
}

/// The shipped base manifest with its rock defaults replaced by `rocks`.
fn base_manifest_with(rocks: &str) -> String {
    let shipped = shipped_manifest();
    assert!(
        shipped.contains(SHIPPED_ROCKS),
        "the shipped rock defaults moved"
    );
    shipped.replace(SHIPPED_ROCKS, rocks)
}

fn shipped_manifest() -> String {
    let path: PathBuf =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/base/base.bundle.ron");
    std::fs::read_to_string(path).expect("read the shipped base manifest")
}

fn write_catalog(root: &Path, mods: &[&str]) {
    let mut entries = String::from(r#"(id: "base", bundle: "base/base.bundle.ron", base: true),"#);
    for id in mods {
        entries.push_str(&format!(
            r#"(id: "{id}", bundle: "mods/{id}/{id}.bundle.ron"),"#
        ));
    }
    fixture::write_asset(root, "mods.catalog.ron", &format!("(mods: [{entries}])"));
}

/// A mod of one `.nova` file and the RON presentations it needs.
fn write_mod(root: &Path, id: &str, nova: &str, art: &str, extra_manifest: &str) {
    fixture::write_asset(
        root,
        &format!("mods/{id}/{id}.bundle.ron"),
        &format!(
            r#"(content: ["{id}.nova", "{id}_art.content.ron"], meta: (name: "{id}", version: "0.1.0"){extra_manifest})"#
        ),
    );
    fixture::write_asset(root, &format!("mods/{id}/{id}.nova"), nova);
    fixture::write_asset(
        root,
        &format!("mods/{id}/{id}_art.content.ron"),
        &format!("[{art}]"),
    );
}

fn world_errors(app: &bevy::prelude::App) -> Vec<String> {
    app.world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .into_iter()
        .map(|issue| issue.message.clone())
        .collect()
}

/// The design each natural kind resolves to.
fn designs(rocks: &RockDesigns) -> [String; 4] {
    [KIND_ROCK, KIND_METAL, KIND_ICE, KIND_CARBON].map(|kind| {
        rocks
            .design(kind)
            .expect("every natural kind has a design")
            .to_string()
    })
}

/// Arm the open world from the merged resources and generate the cells
/// round the origin; every rock is the design `rocks` names for its kind.
fn generated_rocks(app: &bevy::prelude::App) -> Vec<(String, String)> {
    let world = app.world();
    let generator = NovaLayeredWorld::from_loaded(
        world.resource::<LoadedSectionPacks>(),
        world.resource::<GameStyles>(),
        world.resource::<GameItems>(),
        world.resource::<GameRecipes>(),
        world.resource::<GameResearchTree>(),
        world.resource::<GameCargoTables>(),
        world.resource::<RockDesigns>(),
        WorldExtentType::Unbounded,
    )
    .unwrap_or_else(|faults| panic!("the merged content arms the generator: {faults:?}"));
    let config = WorldConfig {
        seed: 42,
        sector_edge: OPEN_WORLD_SECTOR_EDGE,
        active_radius: OPEN_WORLD_ACTIVE_RADIUS,
        generator,
    };
    let mut rocks = Vec::new();
    for x in -1..=1 {
        for z in -1..=1 {
            let coord = SectorCoord::new(x, 0, z);
            let sector =
                generate_sector(&config, coord).unwrap_or_else(|fault| panic!("{coord}: {fault}"));
            rocks.extend(sector.asteroids().iter().map(|rock| {
                (
                    rock.config.kind.as_str().to_string(),
                    rock.config.design.to_string(),
                )
            }));
        }
    }
    rocks
}

#[test]
fn the_shipped_base_names_each_rock_design_and_the_basic_training_start() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(root, None);
    write_catalog(root, &[]);

    let app = fixture::load_catalog_and_merge(root, &["base"]);
    assert_eq!(world_errors(&app), Vec::<String>::new());
    let rocks = app.world().resource::<RockDesigns>().clone();
    assert_eq!(
        designs(&rocks),
        ["base/rock", "base/metal", "base/ice", "base/carbon"]
    );
    assert_eq!(
        app.world().resource::<TrainingStart>().0.as_deref(),
        Some("base/tutorial")
    );

    let generated = generated_rocks(&app);
    assert!(
        !generated.is_empty(),
        "the cells round the origin hold rocks"
    );
    for (kind, design) in &generated {
        assert_eq!(
            Some(design.as_str()),
            rocks.design(kind).map(|id| id.as_str()),
            "a generated {kind} rock is the design the manifest names"
        );
    }
}

#[test]
fn a_mod_may_add_a_same_kind_design_and_cannot_move_the_base_entries() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(root, None);
    write_mod(
        root,
        "granite",
        "mod \"granite\"\n\nasteroid granite/granite {\n  kind = rock\n}\n\nasteroid base/metal {\n  kind = metal\n}\n",
        r#"AsteroidPresentation((id: "granite/granite", texture: "dep://base/textures/asteroid.png")),"#,
        r#", training_scenario: Some("base/open_world"), rock_designs: Some((rock: "granite/granite", metal: "base/metal", ice: "base/ice", carbon: "base/carbon"))"#,
    );
    write_catalog(root, &["granite"]);

    let app = fixture::load_catalog_and_merge(root, &["base", "granite"]);
    assert_eq!(world_errors(&app), Vec::<String>::new());
    assert_eq!(
        designs(app.world().resource::<RockDesigns>()),
        ["base/rock", "base/metal", "base/ice", "base/carbon"],
        "a second rock design and a same-kind override leave the base defaults valid"
    );
    assert_eq!(
        app.world().resource::<TrainingStart>().0.as_deref(),
        Some("base/tutorial"),
        "only the base bundle names the training start"
    );
    let generated = generated_rocks(&app);
    assert!(!generated.is_empty());
    assert!(
        generated
            .iter()
            .all(|(_, design)| design != "granite/granite"),
        "the generator draws the named defaults, not every rock of a kind"
    );
}

#[test]
fn an_override_to_another_kind_refuses_the_rock_defaults() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(root, None);
    write_mod(
        root,
        "slush",
        "mod \"slush\"\n\nasteroid base/ice {\n  kind = rock\n}\n",
        "",
        "",
    );
    write_catalog(root, &["slush"]);

    let app = fixture::load_catalog_and_merge(root, &["base", "slush"]);
    assert_eq!(
        world_errors(&app),
        ["rock_designs names 'base/ice' for kind 'ice', but that asteroid is kind 'rock'"]
    );
    assert!(!app.world().contains_resource::<RockDesigns>());
}

#[test]
fn a_base_manifest_naming_an_unknown_or_wrong_kind_design_is_refused() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(
        root,
        Some(base_manifest_with(
            r#"rock_designs: Some((rock: "base/rock", metal: "base/nope", ice: "base/plain", carbon: "base/carbon")),"#,
        )),
    );
    write_catalog(root, &[]);

    let app = fixture::load_catalog_and_merge(root, &["base"]);
    assert_eq!(
        world_errors(&app),
        [
            "rock_designs names 'base/nope' for kind 'metal', but no .nova asteroid declares it",
            "rock_designs names 'base/plain' for kind 'ice', but that asteroid is kind 'plain'",
        ]
    );
    assert!(!app.world().contains_resource::<RockDesigns>());
}

#[test]
fn a_base_manifest_missing_a_rock_kind_does_not_load() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(
        root,
        Some(base_manifest_with(
            r#"rock_designs: Some((rock: "base/rock", metal: "base/metal", ice: "base/ice")),"#,
        )),
    );

    let failure = fixture::bundle_load_failure(root, "base/base.bundle.ron");
    assert!(failure.contains("carbon"), "{failure}");
}

#[test]
fn a_base_manifest_naming_a_missing_training_start_offers_none() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    let manifest = shipped_manifest().replace(
        r#"training_scenario: Some("base/tutorial"),"#,
        r#"training_scenario: Some("base/nope"),"#,
    );
    link_base(root, Some(manifest));
    write_catalog(root, &[]);

    let app = fixture::load_catalog_and_merge(root, &["base"]);
    assert_eq!(
        world_errors(&app),
        ["base declares training_scenario 'base/nope', which no bundle provides"]
    );
    assert_eq!(app.world().resource::<TrainingStart>().0, None);
}
