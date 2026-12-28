//! What the picker offers, and what it is willing to call wrong.

use bevy::ecs::system::RunSystemOnce;
use nova_assets::{mod_cache::prelude::InstalledModRecord, prelude::DownloadedMod};
use nova_gameplay::prelude::AssetRef;
use nova_modding::prelude::{CatalogEntry, ModEntry, ModMeta};
use nova_scenario::prelude::{InterfaceFeatureType, ScenarioWorldType};

use super::*;

/// A world holding one installed bundle, enabled, shipping `resources`.
fn installed(id: &str, resources: &[&str]) -> World {
    let mut world = World::new();
    let mut bundles = Assets::<BundleAsset>::default();
    let bundle = bundles.add(BundleAsset {
        content: vec![],
        nova_files: vec![],
        meta: ModMeta::default(),
        new_game_scenario: None,
        training_scenario: None,
        rock_designs: None,
        resources: resources.iter().map(|file| (*file).to_string()).collect(),
        resource_base: format!("mods/{id}"),
    });
    let mut catalogs = Assets::<InstalledCatalog>::default();
    catalogs.add(InstalledCatalog {
        entries: vec![CatalogEntry {
            decl: ModEntry {
                id: id.to_string(),
                bundle: format!("mods/{id}/{id}.bundle.nova"),
                base: true,
            },
            bundle: Some(bundle),
        }],
    });
    world.insert_resource(bundles);
    world.insert_resource(catalogs);
    world.insert_resource(EnabledMods([id.to_string()].into_iter().collect()));
    world
}

/// The list a picker shows is the list the MERGE would accept: the declared
/// files of the enabled bundles, under the `dep://` spelling a saved range
/// writes them by.
#[test]
fn the_picker_offers_what_the_installed_bundles_declare() {
    let mut world = installed("base", &["textures/rock.png", "sounds/hit.wav"]);

    let offered = world
        .run_system_once(|files: AssetIndex| files.offers(AssetSort::Image))
        .expect("the index reads");

    assert_eq!(offered, vec!["dep://base/textures/rock.png".to_string()]);
}

/// A mesh ref addresses a SCENE inside the file. The picker writes the label so
/// a builder does not have to know that a `.glb` alone loads nothing.
#[test]
fn a_picked_model_takes_the_scene_label_a_mesh_ref_needs() {
    let mut world = installed("base", &["gltf/hull-01.glb"]);

    let offered = world
        .run_system_once(|files: AssetIndex| files.offers(AssetSort::Model))
        .expect("the index reads");

    assert_eq!(
        offered,
        vec!["dep://base/gltf/hull-01.glb#Scene0".to_string()]
    );
}

/// Install a DOWNLOADED mod under `id` in a world from `installed`, shipping
/// `resources`, and enable it - the cache half of the installed set.
fn download(world: &mut World, id: &str, resources: &[&str]) {
    let asset = BundleAsset {
        content: vec![],
        nova_files: vec![],
        meta: ModMeta::default(),
        new_game_scenario: None,
        training_scenario: None,
        rock_designs: None,
        resources: resources.iter().map(|file| (*file).to_string()).collect(),
        resource_base: format!("mods/{id}"),
    };
    let bundle = world.resource_mut::<Assets<BundleAsset>>().add(asset);
    world.insert_resource(DownloadedMods(vec![DownloadedMod {
        record: InstalledModRecord {
            namespace: None,
            id: id.to_string(),
            version: "1.0.0".to_string(),
            bundle: format!("{id}.bundle.nova"),
        },
        bundle,
    }]));
    world.resource_mut::<EnabledMods>().0.insert(id.to_string());
}

/// The picker offers what the MERGE loads, and the merge drops a downloaded id
/// that shadows a shipped one (`nova_assets::shadows_shipped`): one enable key
/// reads one bundle, the shipped one. Offering the downloaded copy's files
/// would hand a creator a `dep://` ref that resolves against the SHIPPED bundle
/// at load - content picked in the editor, missing in the game.
#[test]
fn a_downloaded_mod_shadowing_a_shipped_id_offers_nothing() {
    let mut world = installed("base", &["textures/rock.png"]);
    download(&mut world, "base", &["textures/impostor.png"]);

    let (offered, impostor) = world
        .run_system_once(|files: AssetIndex| {
            (
                files.offers(AssetSort::Image),
                files.resolves("dep://base/textures/impostor.png"),
            )
        })
        .expect("the index reads");

    assert_eq!(
        offered,
        vec!["dep://base/textures/rock.png".to_string()],
        "a shadowed id offers the SHIPPED bundle's files only"
    );
    assert!(
        !impostor,
        "a file only the shadowed downloaded copy declares is one the merge cannot reach"
    );
}

/// A downloaded mod with an id of its own is merged like any other enabled
/// bundle, so its files are offered like any other bundle's - after the shipped
/// ones, which is the merge's order too.
#[test]
fn a_downloaded_mod_with_its_own_id_is_offered() {
    let mut world = installed("base", &["textures/rock.png"]);
    download(&mut world, "extra", &["textures/extra.png"]);

    let offered = world
        .run_system_once(|files: AssetIndex| files.offers(AssetSort::Image))
        .expect("the index reads");

    assert_eq!(
        offered,
        vec![
            "dep://base/textures/rock.png".to_string(),
            "dep://extra/textures/extra.png".to_string(),
        ]
    );
}

/// A disabled mod's files are not offered: naming one would write a ref the
/// merge leaves literal, which fails at load with nothing said in the editor.
#[test]
fn a_mod_that_is_off_offers_nothing() {
    let mut world = installed("base", &["textures/rock.png"]);
    world.insert_resource(EnabledMods::default());

    let offered = world
        .run_system_once(|files: AssetIndex| files.offers(AssetSort::Image))
        .expect("the index reads");

    assert!(offered.is_empty(), "got {offered:?}");
}

/// A `dep://` ref is the one spelling the panel can judge, and it judges it
/// against the same declared list the picker offered.
#[test]
fn a_dep_ref_the_bundle_does_not_declare_is_wrong() {
    let mut world = installed("base", &["textures/rock.png"]);

    let (declared, undeclared, labelled) = world
        .run_system_once(|files: AssetIndex| {
            (
                files.resolves("dep://base/textures/rock.png"),
                files.resolves("dep://base/textures/gone.png"),
                files.resolves("dep://base/textures/rock.png#Scene0"),
            )
        })
        .expect("the index reads");

    assert!(declared, "the file the bundle declares resolves");
    assert!(!undeclared, "a file it does not declare does not");
    assert!(labelled, "the scene label is not part of the file name");
}

/// What the panel CANNOT judge it leaves alone. `self://` resolves against
/// whichever bundle owns the config - which the base game's own sections do,
/// and marking those wrong would paint a whole panel red over nothing.
#[test]
fn a_ref_the_panel_cannot_resolve_is_left_alone() {
    let mut world = installed("base", &["textures/rock.png"]);

    let (own, bare) = world
        .run_system_once(|files: AssetIndex| {
            (
                files.resolves("self://gltf/hull-01.glb#Scene0"),
                files.resolves("textures/loose.png"),
            )
        })
        .expect("the index reads");

    assert!(own, "a self:// ref is scope-dependent, not wrong");
    assert!(
        bare,
        "a bare path addresses the asset root, which is not indexed"
    );
}

/// A picked sky is written as the ref a SAVE needs, and the sandbox is merged
/// with nothing - so the ref reaches the asset server verbatim and comes up as
/// an unknown source, which is a scenario with no sky at all. Play resolves it
/// the way the merge would.
#[test]
fn the_sandbox_resolves_a_picked_ref_the_merge_will_never_see() {
    let mut world = installed("base", &["textures/cubemap_alt.png"]);
    let picked = ScenarioConfig::new(
        "editor_sandbox".to_string(),
        "Saved Range".to_string(),
        AssetRef::from("dep://base/textures/cubemap_alt.png"),
        ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
    );

    let resolved = world
        .run_system_once(move |files: AssetIndex| files.resolved(picked.clone()))
        .expect("the index reads");

    assert_eq!(
        resolved.cubemap.path(),
        Some("mods/base/textures/cubemap_alt.png"),
        "the sky loads from where the bundle that ships it puts its files"
    );
}

/// A path with no scheme is what the code-built parts of the range carry, and
/// what a builder who never opened the picker keeps. It is already concrete.
#[test]
fn a_direct_path_is_left_exactly_as_it_was_authored() {
    let mut world = installed("base", &["textures/cubemap.png"]);
    let direct = ScenarioConfig::new(
        "editor_sandbox".to_string(),
        "Saved Range".to_string(),
        AssetRef::from("base/textures/cubemap.png"),
        ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
    );

    let resolved = world
        .run_system_once(move |files: AssetIndex| files.resolved(direct.clone()))
        .expect("the index reads");

    assert_eq!(resolved.cubemap.path(), Some("base/textures/cubemap.png"));
}

/// A world with base installed and a mod open that holds `resources`, under the
/// id `id`, or unsaved.
fn with_project(id: Option<&str>, resources: &[&str]) -> World {
    let mut world = installed("base", &["textures/rock.png"]);
    let mut project = ModProject::new(
        id.map(str::to_string),
        "Own",
        "tester",
        crate::template::ScenarioTemplate::Empty,
    );
    project.edit().resources = resources.iter().map(|file| (*file).to_string()).collect();
    world.insert_resource(project);
    world
}

/// A ref into the sandbox's own `sky`.
fn sky_of(path: &str) -> ScenarioConfig {
    ScenarioConfig::new(
        "editor_sandbox".to_string(),
        "Own".to_string(),
        AssetRef::from(path),
        ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
    )
}

/// With a mod open the panel knows who owns a `self://` ref, so it can judge
/// one: what the mod declares resolves, and anything else is a typing error.
#[test]
fn a_self_ref_is_judged_against_the_open_mods_files() {
    let mut world = with_project(Some("editor_own"), &["hull.glb"]);

    let (held, missing) = world
        .run_system_once(|files: AssetIndex| {
            (
                files.resolves("self://hull.glb#Scene0"),
                files.resolves("self://gone.glb#Scene0"),
            )
        })
        .expect("the index reads");

    assert!(held, "the mod declares it");
    assert!(!missing, "the mod does not declare it");
}

/// A self ref of a saved mod reaches the asset server through the source the
/// merge resolves it to, with its scene label kept.
#[test]
fn a_self_ref_resolves_into_the_open_mods_folder() {
    let mut world = with_project(Some("editor_own"), &["hull.glb"]);

    let resolved = world
        .run_system_once(|files: AssetIndex| files.resolved(sky_of("self://hull.glb#Scene0")))
        .expect("the index reads");

    assert_eq!(
        resolved.cubemap.path(),
        Some("mods://editor_own/hull.glb#Scene0")
    );
}

/// A mod with no id has no folder. Its self ref stays literal and fails loudly,
/// where an empty base would turn it into a bare path into the game's assets.
#[test]
fn a_mod_with_no_folder_leaves_a_self_ref_literal() {
    let mut world = with_project(None, &["hull.glb"]);

    let resolved = world
        .run_system_once(|files: AssetIndex| files.resolved(sky_of("self://hull.glb#Scene0")))
        .expect("the index reads");

    assert_eq!(resolved.cubemap.path(), Some("self://hull.glb#Scene0"));
}

/// The picker lists the open mod's own models beside what it can reach.
#[test]
fn the_picker_offers_the_open_mods_own_files() {
    let mut world = with_project(Some("editor_own"), &["hull.glb", "note.txt"]);

    let offered = world
        .run_system_once(|files: AssetIndex| files.offers(AssetSort::Model))
        .expect("the index reads");

    assert_eq!(offered, vec!["self://hull.glb#Scene0".to_string()]);
}
