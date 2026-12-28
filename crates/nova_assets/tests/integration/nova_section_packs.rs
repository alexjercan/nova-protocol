//! `.nova` sections reach the open-world section packs, credited to the mod
//! that won their id, proved through the production `register_bundles` merge.

use std::path::Path;

use fixture::{bundle_load_failure, load_catalog_and_merge, write_asset, write_base_and_frontier};
use nova_assets::{prelude::*, test_support as fixture};
use nova_gameplay::prelude::GameNovaWorld;
use tempfile::TempDir;

/// The ids of the sections in pack `id`, in pack order.
fn pack_section_ids(loaded: &LoadedSectionPacks, id: &str) -> Vec<String> {
    loaded
        .packs
        .iter()
        .find(|pack| pack.id == id)
        .unwrap_or_else(|| panic!("no '{id}' pack"))
        .sections
        .iter()
        .map(|section| section.base.id.clone())
        .collect()
}

fn append(root: &Path, rel: &str, extra: &str) {
    let text = std::fs::read_to_string(root.join(rel)).expect("read fixture file");
    write_asset(root, rel, &format!("{text}{extra}"));
}

#[test]
fn a_nova_section_lands_in_the_pack_of_the_mod_that_declared_it() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());

    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    let loaded = app
        .world()
        .get_resource::<LoadedSectionPacks>()
        .expect("the fixture catalog publishes section packs");
    assert_eq!(
        pack_section_ids(loaded, "base"),
        [
            "base/hull",
            "base/controller",
            "base/thruster",
            "base/turret",
            "base/docking",
            "base/intake",
        ],
        "base sections, by manifest file and then by position"
    );
    assert_eq!(
        pack_section_ids(loaded, "frontier"),
        ["frontier/ion_thruster"]
    );
}

const HULL_OVERLAY: &str = r#"
section base/hull {
  name = "Frontier Hull"
  description = "A frontier-refitted cargo frame."
  integrity = 140
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
"#;

#[test]
fn a_dependent_mod_that_redeclares_a_base_nova_section_is_credited_with_it() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    append(tmp.path(), "mods/frontier/frontier.nova", HULL_OVERLAY);

    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    let loaded = app
        .world()
        .get_resource::<LoadedSectionPacks>()
        .expect("the overlaid catalog publishes section packs");
    let hulls: Vec<(&str, f32)> = loaded
        .packs
        .iter()
        .flat_map(|pack| {
            pack.sections
                .iter()
                .filter(|section| section.base.id == "base/hull")
                .map(|section| (pack.id.as_str(), section.base.health))
        })
        .collect();
    assert_eq!(hulls, [("frontier", 140.0)]);
}

#[test]
fn a_nova_section_with_a_socket_on_its_exit_face_refuses_the_load() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    let rel = "base/world.nova";
    let text = std::fs::read_to_string(tmp.path().join(rel)).expect("read fixture file");
    let turret = "  kind = turret(";
    let start = text
        .find("section base/turret {")
        .expect("the fixture declares base/turret");
    let links = start
        + text[start..]
            .find("  link_points = [")
            .expect("base/turret lists its link points");
    let kind = start + text[start..].find(turret).expect("base/turret has a kind");
    write_asset(
        tmp.path(),
        rel,
        &format!(
            "{}  link_points = all_six_faces()\n{}",
            &text[..links],
            &text[kind..]
        ),
    );

    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    assert!(!app.world().contains_resource::<LoadedSectionPacks>());
    assert!(!app.world().contains_resource::<GameNovaWorld>());
    let fatal = &app.world().resource::<FatalAssetFailure>().detail;
    assert!(
        fatal.contains("base/turret")
            && fatal.contains("carries a socket on the face it fires through"),
        "{fatal}"
    );
}

/// Add a mod that puts gameplay in its presentation file.
fn write_refit_mod(root: &Path, section_id: &str) {
    write_asset(
        root,
        "mods/refit/refit.bundle.nova",
        r#"bundle {
            content = ["refit.content.nova"],
            meta = {
                name = "Refit",
                version = "1.0.0",
            },
        }"#,
    );
    write_asset(
        root,
        "mods/refit/refit.content.nova",
        &format!(r#"section {{ id = "{section_id}" }}"#),
    );
    write_asset(
        root,
        "mods.catalog.nova",
        r#"catalog {mods = [
            {id = "base", bundle = "base/base.bundle.nova", base = true},
            {id = "frontier", bundle = "mods/frontier/frontier.bundle.nova"},
            {id = "refit", bundle = "mods/refit/refit.bundle.nova"},
        ]}"#,
    );
}

#[test]
fn a_gameplay_declaration_in_a_presentation_file_fails_to_load() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_refit_mod(tmp.path(), "refit/plate");
    let reason = bundle_load_failure(tmp.path(), "mods/refit/refit.bundle.nova");
    assert!(
        reason.contains("`section`") && reason.contains("variant"),
        "{reason}"
    );
}
