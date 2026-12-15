//! `.nova` cargo tables that override RON cargo tables of a dependency,
//! through the production `register_bundles` merge. Cargo is the one
//! gameplay kind a RON content file still holds.

use std::path::Path;

use bevy::prelude::App;
use nova_assets::prelude::*;
use nova_gameplay::prelude::{CargoDesignId, GameCargoTables, GameNovaWorld};
use nova_scenario::prelude::ContentIssues;
use tempfile::TempDir;

#[path = "support/nova.rs"]
mod fixture;
use fixture::{assert_refused, load_catalog_and_merge, refused, write_asset};

/// The item every fixture table holds.
const BASE_ORE_NOVA: &str = r#"mod "base"

item base/ore {
  name = "Ore"
  description = "A fixture ore."
  category = raw
  mass_g = 500
}
"#;

/// One fixture mod: its id, dependencies, and the ore quantity of the
/// `base/hold` table it declares in RON and in `.nova`, if any. The quantity
/// names the declaration that won.
#[derive(Clone, Copy)]
struct Hold<'a> {
    id: &'a str,
    deps: &'a [&'a str],
    ron: Option<u32>,
    nova: Option<u32>,
}

fn ron_hold(qty: u32) -> String {
    format!(
        r#"[Cargo((id: "base/hold", items: [(item: "base/ore", qty: ({qty}, {qty}), weight: None)], credits: None, rolls: 0))]"#
    )
}

fn nova_hold(id: &str, qty: u32) -> String {
    format!(
        "mod \"{id}\"\n\ncargo base/hold {{\n  items = [{{ item = base/ore, qty = {qty} }}]\n  rolls = 0\n}}\n"
    )
}

/// Writes `mods` (the first is the base game) and loads them all.
fn load_holds(root: &Path, mods: &[Hold<'_>]) -> App {
    let mut catalog = String::from("(mods: [\n");
    for (index, hold) in mods.iter().enumerate() {
        let dir = if index == 0 {
            hold.id.to_owned()
        } else {
            format!("mods/{}", hold.id)
        };
        let mut files = Vec::new();
        if index == 0 {
            write_asset(root, &format!("{dir}/ore.nova"), BASE_ORE_NOVA);
            files.push("\"ore.nova\"".to_owned());
        }
        if let Some(qty) = hold.ron {
            write_asset(root, &format!("{dir}/hold.content.ron"), &ron_hold(qty));
            files.push("\"hold.content.ron\"".to_owned());
        }
        if let Some(qty) = hold.nova {
            write_asset(root, &format!("{dir}/hold.nova"), &nova_hold(hold.id, qty));
            files.push("\"hold.nova\"".to_owned());
        }
        let deps: Vec<String> = hold.deps.iter().map(|dep| format!("\"{dep}\"")).collect();
        write_asset(
            root,
            &format!("{dir}/{}.bundle.ron", hold.id),
            &format!(
                "(content: [{}], meta: (name: \"{}\", version: \"0.1.0\", dependencies: [{}]))",
                files.join(", "),
                hold.id,
                deps.join(", ")
            ),
        );
        catalog.push_str(&format!(
            "(id: \"{}\", bundle: \"{dir}/{}.bundle.ron\", base: {}),\n",
            hold.id,
            hold.id,
            index == 0
        ));
    }
    catalog.push_str("])");
    write_asset(root, "mods.catalog.ron", &catalog);
    let enabled: Vec<&str> = mods.iter().map(|hold| hold.id).collect();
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

/// The ore quantity of the merged `base/hold` table.
fn merged_hold(app: &App) -> u32 {
    let tables = app.world().resource::<GameCargoTables>();
    let hold = tables
        .get(&CargoDesignId::from("base/hold"))
        .expect("base/hold is merged");
    hold.items[0].qty.1
}

#[test]
fn a_ron_and_a_nova_declaration_the_dependency_order_does_not_resolve_refuse_their_mods() {
    let base = Hold {
        id: "base",
        deps: &[],
        ron: Some(1),
        nova: None,
    };
    for (mods, refused_mods, code, winner) in [
        (
            vec![
                Hold {
                    id: "relay",
                    deps: &[],
                    ron: Some(2),
                    nova: None,
                },
                Hold {
                    id: "refit",
                    deps: &[],
                    ron: None,
                    nova: Some(3),
                },
            ],
            &["relay", "refit"][..],
            "ERR[id_collision]: cargo `base/hold` is declared by unrelated mods `refit` (.nova) and `relay` (RON)",
            1,
        ),
        (
            vec![
                Hold {
                    id: "refit",
                    deps: &[],
                    ron: None,
                    nova: Some(3),
                },
                Hold {
                    id: "later",
                    deps: &["refit"],
                    ron: Some(4),
                    nova: None,
                },
            ],
            &["later"][..],
            "ERR[ron_overrides_nova]: RON cargo `base/hold` of mod `later` overrides the .nova declaration of mod `refit`",
            3,
        ),
        (
            vec![Hold {
                id: "refit",
                deps: &[],
                ron: Some(2),
                nova: Some(3),
            }],
            &["refit"][..],
            "ERR[cross_format_duplicate]: mod `refit` declares cargo `base/hold` in both .nova and RON",
            1,
        ),
    ] {
        let tmp = TempDir::new().expect("create temp asset dir");
        let all: Vec<Hold<'_>> = std::iter::once(base).chain(mods).collect();
        let app = load_holds(tmp.path(), &all);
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
        assert_eq!(merged_hold(&app), winner, "{code}");
    }
}

#[test]
fn a_nova_cargo_override_of_a_ron_dependency_wins_the_registry_in_dependency_order() {
    let base = Hold {
        id: "base",
        deps: &[],
        ron: Some(1),
        nova: None,
    };
    for (mods, winner) in [
        (
            vec![Hold {
                id: "refit",
                deps: &[],
                ron: None,
                nova: Some(3),
            }],
            3,
        ),
        (
            vec![
                Hold {
                    id: "relay",
                    deps: &[],
                    ron: Some(2),
                    nova: None,
                },
                Hold {
                    id: "refit",
                    deps: &["relay"],
                    ron: None,
                    nova: Some(3),
                },
            ],
            3,
        ),
        (
            vec![
                Hold {
                    id: "mid",
                    deps: &[],
                    ron: None,
                    nova: Some(5),
                },
                Hold {
                    id: "top",
                    deps: &["mid"],
                    ron: None,
                    nova: Some(6),
                },
            ],
            6,
        ),
    ] {
        let tmp = TempDir::new().expect("create temp asset dir");
        let all: Vec<Hold<'_>> = std::iter::once(base).chain(mods).collect();
        let app = load_holds(tmp.path(), &all);
        assert_eq!(nova_world_errors(&app), Vec::<String>::new(), "{winner}");
        assert!(refused(&app).is_empty(), "{winner}");
        assert!(app.world().contains_resource::<GameNovaWorld>(), "{winner}");
        assert_eq!(merged_hold(&app), winner);
    }
}

#[test]
fn a_section_presentation_in_a_world_without_nova_sections_refuses_its_mod() {
    let tmp = TempDir::new().expect("create temp asset dir");
    let root = tmp.path();
    write_asset(root, "base/ore.nova", BASE_ORE_NOVA);
    write_asset(
        root,
        "base/base.bundle.ron",
        r#"(content: ["ore.nova"], meta: (name: "base", version: "0.1.0"))"#,
    );
    write_asset(
        root,
        "mods/refit/plate_art.content.ron",
        r#"[SectionPresentation((id: "base/plate", kind: Hull(())))]"#,
    );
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
