//! The base manifest's rock designs and first mission, through the
//! production merge over the shipped base: what the open-world generator
//! draws, what a mod may add or override, and what the merge refuses.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use nova_assets::{prelude::*, test_support as fixture};
use nova_events::prelude::WorldExtentType;
use nova_gameplay::prelude::{GameCargoTables, GameItems, GameRecipes, GameResearchTree};
use nova_scenario::prelude::{ContentIssues, RockDesigns, TrainingStart};
use nova_ship::prelude::GameStyles;
use nova_world::prelude::{generate_sector, SectorCoord, WorldConfig};
use nova_world_base::prelude::{
    NovaLayeredWorld, OPEN_WORLD_ACTIVE_RADIUS, OPEN_WORLD_SECTOR_EDGE,
};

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
        if entry.file_name() != "base.bundle.nova" {
            std::os::unix::fs::symlink(entry.path(), base.join(entry.file_name()))
                .expect("link a base entry");
        }
    }
    std::fs::write(base.join("base.bundle.nova"), manifest).expect("write the base manifest");
}

/// The shipped base manifest with its rock defaults replaced by `rocks`.
fn base_manifest_with(rocks: &str) -> String {
    let shipped = shipped_manifest();
    let (before, _) = shipped.split_once("rock_designs =").unwrap();
    format!("{before}{rocks}\n}}")
}

fn shipped_manifest() -> String {
    let path: PathBuf =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/base/base.bundle.nova");
    std::fs::read_to_string(path).expect("read the shipped base manifest")
}

fn write_catalog(root: &Path, mods: &[&str]) {
    let mut entries =
        String::from(r#"{ id = "base", bundle = "base/base.bundle.nova", base = true },"#);
    for id in mods {
        entries.push_str(&format!(
            r#"{{ id = "{id}", bundle = "mods/{id}/{id}.bundle.nova" }},"#
        ));
    }
    fixture::write_asset(
        root,
        "mods.catalog.nova",
        &format!("catalog {{ mods = [{entries}] }}"),
    );
}

/// A mod of one `.nova` file and the RON presentations it needs.
fn write_mod(root: &Path, id: &str, nova: &str, art: &str, extra_manifest: &str) {
    fixture::write_asset(
        root,
        &format!("mods/{id}/{id}.bundle.nova"),
        &format!(
            r#"bundle {{ content = ["{id}.nova", "{id}_art.content.nova"], meta = {{ name = "{id}", version = "0.1.0" }}{extra_manifest} }}"#
        ),
    );
    fixture::write_asset(root, &format!("mods/{id}/{id}.nova"), nova);
    fixture::write_asset(root, &format!("mods/{id}/{id}_art.content.nova"), art);
}

fn world_errors(app: &bevy::prelude::App) -> Vec<String> {
    app.world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .into_iter()
        .map(|issue| issue.message.clone())
        .collect()
}

fn designs(rocks: &RockDesigns) -> Vec<String> {
    rocks
        .belt()
        .map(|(design, _, _)| design.to_string())
        .collect()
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
fn the_shipped_base_names_each_rock_design_and_the_first_mission() {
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
        Some("base/main_01_wake_up")
    );

    let generated = generated_rocks(&app);
    assert!(
        !generated.is_empty(),
        "the cells round the origin hold rocks"
    );
    assert_eq!(rocks.stock().0.as_str(), "base/rock");
    for (kind, design) in &generated {
        assert_eq!(design, &format!("base/{kind}"));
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
        r#"asteroid_presentation { id = "granite/granite", texture = "dep://base/textures/asteroid.png" }
"#,
        r#", training_scenario = "base/open_world", rock_designs = { default = "granite/granite", natural = [{ design = "granite/granite", weight = 1.0, boost = 0.0, influence = dry_material, belt_weight = 1 }] }"#,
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
        Some("base/main_01_wake_up"),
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
fn a_pool_can_select_only_one_custom_design_with_a_cosmetic_preset() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(
        root,
        Some(base_manifest_with(
            r#"rock_designs = {
        default = "slush/glass",
        natural = [{design = "slush/glass", weight = 1.0, boost = 0.0, influence = dry_material, belt_weight = 1}],
    },"#,
        )),
    );
    write_mod(
        root,
        "slush",
        "asteroid slush/glass { kind = ice }",
        r#"asteroid_presentation { id = "slush/glass", texture = "dep://base/textures/asteroid.png" }
"#,
        "",
    );
    write_catalog(root, &["slush"]);

    let app = fixture::load_catalog_and_merge(root, &["base", "slush"]);
    assert!(world_errors(&app).is_empty(), "{:?}", world_errors(&app));
    let generated = generated_rocks(&app);
    assert!(!generated.is_empty());
    assert!(generated
        .iter()
        .all(|(look, design)| look == "ice" && design == "slush/glass"));
    let stock = app.world().resource::<RockDesigns>().stock();
    assert_eq!((stock.0.as_str(), stock.1.as_str()), ("slush/glass", "ice"));
}

#[test]
fn a_base_manifest_naming_an_unknown_design_is_refused() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(
        root,
        Some(base_manifest_with(
            r#"rock_designs = {default = "base/nope", natural = [{design = "base/rock", weight = 1.0, boost = 0.0, influence = dry_material, belt_weight = 1}]},"#,
        )),
    );
    write_catalog(root, &[]);

    let app = fixture::load_catalog_and_merge(root, &["base"]);
    assert_eq!(
        world_errors(&app),
        ["rock_designs names unknown .nova asteroid 'base/nope'"]
    );
    assert!(!app.world().contains_resource::<RockDesigns>());
}

#[test]
fn a_base_manifest_missing_a_stock_design_does_not_load() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    link_base(
        root,
        Some(base_manifest_with(r#"rock_designs = {natural = [] },"#)),
    );

    let failure = fixture::bundle_load_failure(root, "base/base.bundle.nova");
    assert!(failure.contains("default"), "{failure}");
}

#[test]
fn a_base_manifest_naming_a_missing_training_start_offers_none() {
    let tmp = tempfile::tempdir().expect("create temp asset root");
    let root = tmp.path();
    let shipped = shipped_manifest();
    let manifest = shipped.replace(
        r#"training_scenario = "base/main_01_wake_up""#,
        r#"training_scenario = "base/nope""#,
    );
    assert_ne!(
        manifest, shipped,
        "the base manifest names its first mission"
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
