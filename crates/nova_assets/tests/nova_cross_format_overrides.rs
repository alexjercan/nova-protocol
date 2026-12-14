//! `.nova` declarations that override RON declarations of a dependency,
//! through the production `register_bundles` merge.

use std::path::Path;

use bevy::prelude::App;
use nova_assets::prelude::*;
use nova_gameplay::prelude::GameNovaWorld;
use nova_scenario::prelude::ContentIssues;
use nova_ship::prelude::GameSections;
use tempfile::TempDir;

#[path = "support/nova.rs"]
mod fixture;
use fixture::{assert_refused, load_catalog_and_merge, refused, write_asset};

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

/// The presentation a `.nova` `base/plate` needs.
const PLATE_ART_RON: &str = r#"[SectionPresentation((id: "base/plate", kind: Hull(())))]"#;

/// One fixture mod: its id, dependencies, and the name of the `base/plate`
/// it declares in RON and in `.nova`, if any.
#[derive(Clone, Copy)]
struct Plate<'a> {
    id: &'a str,
    deps: &'a [&'a str],
    ron: Option<&'a str>,
    nova: Option<&'a str>,
}

fn ron_plate(name: &str) -> String {
    BASE_PLATE_RON.replace("name: \"Plate\"", &format!("name: \"{name}\""))
}

fn nova_plate(id: &str, name: &str) -> String {
    REFIT_PLATE_NOVA
        .replace("mod \"refit\"", &format!("mod \"{id}\""))
        .replace("Refit Plate", name)
}

/// Writes `mods` (the first is the base game) and loads them all.
fn load_plates(root: &Path, mods: &[Plate<'_>]) -> App {
    let mut catalog = String::from("(mods: [\n");
    for (index, plate) in mods.iter().enumerate() {
        let dir = if index == 0 {
            plate.id.to_owned()
        } else {
            format!("mods/{}", plate.id)
        };
        let mut files = Vec::new();
        if let Some(name) = plate.ron {
            write_asset(root, &format!("{dir}/plate.content.ron"), &ron_plate(name));
            files.push("\"plate.content.ron\"".to_owned());
        }
        if let Some(name) = plate.nova {
            write_asset(
                root,
                &format!("{dir}/plate.nova"),
                &nova_plate(plate.id, name),
            );
            files.push("\"plate.nova\"".to_owned());
            write_asset(root, &format!("{dir}/plate_art.content.ron"), PLATE_ART_RON);
            files.push("\"plate_art.content.ron\"".to_owned());
        }
        let deps: Vec<String> = plate.deps.iter().map(|dep| format!("\"{dep}\"")).collect();
        write_asset(
            root,
            &format!("{dir}/{}.bundle.ron", plate.id),
            &format!(
                "(content: [{}], meta: (name: \"{}\", version: \"0.1.0\", dependencies: [{}]))",
                files.join(", "),
                plate.id,
                deps.join(", ")
            ),
        );
        catalog.push_str(&format!(
            "(id: \"{}\", bundle: \"{dir}/{}.bundle.ron\", base: {}),\n",
            plate.id,
            plate.id,
            index == 0
        ));
    }
    catalog.push_str("])");
    write_asset(root, "mods.catalog.ron", &catalog);
    let enabled: Vec<&str> = mods.iter().map(|plate| plate.id).collect();
    load_catalog_and_merge(root, &enabled)
}

fn nova_world_errors(app: &App) -> Vec<String> {
    app.world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .iter()
        .map(|issue| issue.message.clone())
        .collect()
}

#[test]
fn a_ron_and_a_nova_declaration_the_dependency_order_does_not_resolve_refuse_their_mods() {
    let base = Plate {
        id: "base",
        deps: &[],
        ron: Some("Plate"),
        nova: None,
    };
    for (mods, refused_mods, code) in [
        (
            vec![
                Plate {
                    id: "relay",
                    deps: &[],
                    ron: Some("Relay Plate"),
                    nova: None,
                },
                Plate {
                    id: "refit",
                    deps: &[],
                    ron: None,
                    nova: Some("Refit Plate"),
                },
            ],
            &["relay", "refit"][..],
            "ERR[id_collision]: section `base/plate` is declared by unrelated mods `refit` (.nova) and `relay` (RON)",
        ),
        (
            vec![
                Plate {
                    id: "refit",
                    deps: &[],
                    ron: None,
                    nova: Some("Refit Plate"),
                },
                Plate {
                    id: "later",
                    deps: &["refit"],
                    ron: Some("Later Plate"),
                    nova: None,
                },
            ],
            &["later"][..],
            "ERR[ron_overrides_nova]: RON section `base/plate` of mod `later` overrides the .nova declaration of mod `refit`",
        ),
        (
            vec![Plate {
                id: "refit",
                deps: &[],
                ron: Some("Refit RON Plate"),
                nova: Some("Refit Plate"),
            }],
            &["refit"][..],
            "ERR[cross_format_duplicate]: mod `refit` declares section `base/plate` in both .nova and RON",
        ),
    ] {
        let tmp = TempDir::new().expect("create temp asset dir");
        let all: Vec<Plate<'_>> = std::iter::once(base).chain(mods).collect();
        let app = load_plates(tmp.path(), &all);
        let refused = refused(&app);
        assert_eq!(
            refused.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            refused_mods,
            "{code}"
        );
        assert!(
            refused.iter().all(|(_, reason)| reason.contains(code)),
            "{code}: {refused:?}"
        );
        assert!(nova_world_errors(&app).is_empty(), "{code}");
        // A refused mod's plate is gone; an unrefused `.nova` override stays.
        let mut expected = vec![("base".to_string(), "Plate".to_string())];
        if !refused_mods.contains(&"refit") {
            expected.push(("refit".to_string(), "Refit Plate".to_string()));
        }
        assert_eq!(plate_packs(&app), expected, "{code}");
    }
}

/// The `base/plate` sections in each pack, as `(pack, name)`.
fn plate_packs(app: &App) -> Vec<(String, String)> {
    app.world()
        .resource::<LoadedSectionPacks>()
        .packs
        .iter()
        .flat_map(|pack| {
            pack.sections
                .iter()
                .filter(|section| section.base.id == "base/plate")
                .map(|section| (pack.id.clone(), section.base.name.clone()))
        })
        .collect()
}

#[test]
fn a_nova_section_override_of_a_ron_dependency_wins_the_registry_in_dependency_order() {
    let base = Plate {
        id: "base",
        deps: &[],
        ron: Some("Plate"),
        nova: None,
    };
    for (mods, packs) in [
        (
            vec![Plate {
                id: "refit",
                deps: &[],
                ron: None,
                nova: Some("Refit Plate"),
            }],
            vec![("base", "Plate"), ("refit", "Refit Plate")],
        ),
        (
            vec![
                Plate {
                    id: "relay",
                    deps: &[],
                    ron: Some("Relay Plate"),
                    nova: None,
                },
                Plate {
                    id: "refit",
                    deps: &["relay"],
                    ron: None,
                    nova: Some("Refit Plate"),
                },
            ],
            vec![
                ("base", "Plate"),
                ("relay", "Relay Plate"),
                ("refit", "Refit Plate"),
            ],
        ),
        (
            vec![
                Plate {
                    id: "mid",
                    deps: &[],
                    ron: None,
                    nova: Some("Mid Plate"),
                },
                Plate {
                    id: "top",
                    deps: &["mid"],
                    ron: None,
                    nova: Some("Top Plate"),
                },
            ],
            vec![("base", "Plate"), ("top", "Top Plate")],
        ),
    ] {
        let tmp = TempDir::new().expect("create temp asset dir");
        let all: Vec<Plate<'_>> = std::iter::once(base).chain(mods).collect();
        let app = load_plates(tmp.path(), &all);
        let winner = packs.last().expect("a chain has a winner").1;
        assert_eq!(nova_world_errors(&app), Vec::<String>::new(), "{winner}");
        assert!(app.world().contains_resource::<GameNovaWorld>(), "{winner}");
        let registered: Vec<(&str, f32)> = app
            .world()
            .resource::<GameSections>()
            .0
            .iter()
            .filter(|section| section.base.id == "base/plate")
            .map(|section| (section.base.name.as_str(), section.base.health))
            .collect();
        assert_eq!(registered, [(winner, 140.0)]);
        let expected: Vec<(String, String)> = packs
            .iter()
            .map(|(pack, name)| ((*pack).to_owned(), (*name).to_owned()))
            .collect();
        assert_eq!(plate_packs(&app), expected, "{winner}");
    }
}

#[test]
fn a_section_presentation_in_a_world_without_nova_sections_refuses_its_mod() {
    let tmp = TempDir::new().expect("create temp asset dir");
    let root = tmp.path();
    write_asset(root, "base/plate.content.ron", &ron_plate("Plate"));
    write_asset(
        root,
        "base/base.bundle.ron",
        r#"(content: ["plate.content.ron"], meta: (name: "base", version: "0.1.0"))"#,
    );
    write_asset(root, "mods/refit/plate_art.content.ron", PLATE_ART_RON);
    write_asset(
        root,
        "mods/refit/refit.bundle.ron",
        r#"(content: ["plate_art.content.ron"], meta: (name: "refit", version: "0.1.0"))"#,
    );
    write_asset(
        root,
        "mods.catalog.ron",
        r#"(mods: [
            (id: "base", bundle: "base/base.bundle.ron", base: true),
            (id: "refit", bundle: "mods/refit/refit.bundle.ron"),
        ])"#,
    );
    let app = load_catalog_and_merge(root, &["base", "refit"]);
    assert_refused(&app, "refit", "ERR[orphan_section_presentation]");
    assert!(nova_world_errors(&app).is_empty());
    assert!(app.world().contains_resource::<LoadedSectionPacks>());
}
