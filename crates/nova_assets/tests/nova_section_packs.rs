//! `.nova` sections reach the open-world section packs, credited to the mod
//! that won their id, proved through the production `register_bundles` merge.

use std::path::Path;

use nova_assets::prelude::*;
use nova_gameplay::prelude::GameNovaWorld;
use nova_scenario::prelude::ContentIssues;
use tempfile::TempDir;

#[path = "support/nova.rs"]
mod fixture;
use fixture::{load_catalog_and_merge, write_asset, write_base_and_frontier};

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
  health = 140
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  render_mesh = "models/hull.glb"
  destroy_sound = "audio/hull_break.ogg"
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
    let issues = app.world().resource::<ContentIssues>();
    let errors = issues.errors(NOVA_WORLD_ISSUES_KEY);
    assert!(
        errors.iter().any(|issue| {
            issue.message.contains("base/turret")
                && issue
                    .message
                    .contains("carries a socket on the face it fires through")
        }),
        "{errors:?}"
    );
}

/// Adds the RON mod `refit`, whose one hull section has id `section_id`.
fn write_refit_mod(root: &Path, section_id: &str) {
    write_asset(
        root,
        "mods/refit/refit.bundle.ron",
        r#"(
            content: ["refit.content.ron"],
            meta: (
                name: "Refit",
                version: "1.0.0",
            ),
        )"#,
    );
    write_asset(
        root,
        "mods/refit/refit.content.ron",
        &format!(
            r#"[
    Section((
        base: (
            id: "{section_id}",
            name: "Refit Plate",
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
]"#
        ),
    );
    write_asset(
        root,
        "mods.catalog.ron",
        r#"(mods: [
            (id: "base", bundle: "base/base.bundle.ron", base: true),
            (id: "frontier", bundle: "mods/frontier/frontier.bundle.ron"),
            (id: "refit", bundle: "mods/refit/refit.bundle.ron"),
        ])"#,
    );
}

#[test]
fn a_ron_section_and_a_nova_section_with_one_id_publish_no_section_packs() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    write_refit_mod(tmp.path(), "refit/plate");
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier", "refit"]);
    let loaded = app
        .world()
        .get_resource::<LoadedSectionPacks>()
        .expect("a RON section with its own id publishes section packs");
    assert_eq!(pack_section_ids(loaded, "refit"), ["refit/plate"]);

    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    write_refit_mod(tmp.path(), "frontier/ion_thruster");
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier", "refit"]);
    assert!(
        app.world().contains_resource::<GameNovaWorld>(),
        "the .nova world itself compiled"
    );
    assert!(!app.world().contains_resource::<LoadedSectionPacks>());
}
