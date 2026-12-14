//! A `.nova` section is gameplay only: the load dresses it with the RON
//! `SectionPresentation` of its id, and refuses the `.nova` world when the two
//! do not fit or the presentations do not resolve.

use std::path::Path;

use nova_assets::prelude::*;
use nova_gameplay::prelude::GameNovaWorld;
use nova_scenario::prelude::ContentIssues;
use nova_ship::prelude::{default_joint_speed, GameSections, SectionKind};
use tempfile::TempDir;

#[path = "support/nova.rs"]
mod fixture;
use fixture::{load_catalog_and_merge, write_asset, write_base_and_frontier};

const FRONTIER_ART: &str = "mods/frontier/section_art.content.ron";

fn edit(root: &Path, rel: &str, change: impl FnOnce(String) -> String) {
    let text = std::fs::read_to_string(root.join(rel)).expect("read fixture file");
    write_asset(root, rel, &change(text));
}

/// Writes the `refit` mod, which depends on nothing but the base game.
fn write_refit(root: &Path, art: &str) {
    write_asset(
        root,
        "mods/refit/refit.bundle.ron",
        r#"(content: ["art.content.ron"], meta: (name: "Refit", version: "1.0.0"))"#,
    );
    write_asset(root, "mods/refit/art.content.ron", art);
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

/// Loads the fixture after `change` and returns the `.nova` world errors.
fn refusal(change: impl FnOnce(&Path), enabled: &[&str]) -> Vec<String> {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    change(tmp.path());
    let app = load_catalog_and_merge(tmp.path(), enabled);
    assert!(
        !app.world().contains_resource::<GameNovaWorld>(),
        "a refused presentation refuses the .nova world"
    );
    assert!(!app.world().contains_resource::<LoadedSectionPacks>());
    app.world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .iter()
        .map(|issue| issue.message.clone())
        .collect()
}

#[test]
fn a_nova_section_and_its_presentation_must_fit_or_the_load_refuses_the_nova_world() {
    let both = &["base", "frontier"][..];
    let all = &["base", "frontier", "refit"][..];
    let thruster_art =
        r#"SectionPresentation((id: "frontier/ion_thruster", kind: Thruster((mesh: ())))),"#;
    let cases: Vec<(&str, Box<dyn FnOnce(&Path)>, &[&str], &str)> = vec![
        (
            "missing",
            Box::new(|root| write_asset(root, FRONTIER_ART, "[]")),
            both,
            "ERR[missing_section_presentation]: section 'frontier/ion_thruster' has no RON \
             `SectionPresentation` with its id",
        ),
        (
            "wrong kind",
            Box::new(|root| {
                edit(root, FRONTIER_ART, |art| {
                    art.replace("Thruster((mesh: ()))", "Hull(())")
                });
            }),
            both,
            "section 'frontier/ion_thruster' is a `thruster` but its presentation is a `hull`",
        ),
        (
            "rig role the .nova section does not tune",
            Box::new(|root| {
                edit(root, "base/section_art.content.ron", |art| {
                    art.replace(r#"role: "yaw""#, r#"role: "azimuth""#)
                });
            }),
            both,
            "the rig pivot role `azimuth` has no `.nova` `pivot(role = \"azimuth\", ...)`",
        ),
        (
            ".nova muzzle the rig does not have",
            Box::new(|root| {
                edit(root, "base/world.nova", |nova| {
                    nova.replace(
                        r#"muzzles = [muzzle(id = "main", rpm = 240)]"#,
                        r#"muzzles = [muzzle(id = "main", rpm = 240), muzzle(id = "spare", rpm = 60)]"#,
                    )
                });
            }),
            both,
            "section 'base/turret' tunes muzzle `spare` that its presentation rig does not have",
        ),
        (
            "orphan",
            Box::new(|root| {
                edit(root, FRONTIER_ART, |art| {
                    art.replacen(
                        "[",
                        r#"[SectionPresentation((id: "frontier/ghost", kind: Hull(()))),"#,
                        1,
                    )
                });
            }),
            both,
            "ERR[orphan_section_presentation]: mod `frontier` dresses section `frontier/ghost`, \
             which no .nova section declares",
        ),
        (
            "duplicate",
            Box::new(move |root| {
                edit(root, FRONTIER_ART, |art| {
                    art.replacen("[", &format!("[{thruster_art}"), 1)
                });
            }),
            both,
            "ERR[duplicate_section_presentation]: mod `frontier` dresses section \
             `frontier/ion_thruster` twice",
        ),
        (
            "foreign namespace",
            Box::new(move |root| write_refit(root, &format!("[{thruster_art}]"))),
            all,
            "ERR[foreign_section_presentation]: mod `refit` dresses section \
             `frontier/ion_thruster` of namespace `frontier` but does not depend on mod \
             `frontier`",
        ),
        (
            "collision",
            Box::new(|root| {
                let hull = r#"[SectionPresentation((id: "base/hull", kind: Hull(())))]"#;
                write_refit(root, hull);
                edit(root, FRONTIER_ART, |art| {
                    art.replacen(
                        "[",
                        r#"[SectionPresentation((id: "base/hull", kind: Hull(()))),"#,
                        1,
                    )
                });
            }),
            all,
            "ERR[section_presentation_collision]: section `base/hull` is dressed by unrelated \
             mods `frontier`, `refit` (add a dependency to override)",
        ),
    ];
    for (label, change, enabled, expected) in cases {
        let errors = refusal(change, enabled);
        assert!(
            errors.iter().any(|error| error.contains(expected)),
            "{label}: {errors:?}"
        );
    }
}

#[test]
fn a_dependent_mod_redresses_a_base_nova_section_and_the_tuned_turret_reaches_the_registry() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    edit(tmp.path(), FRONTIER_ART, |art| {
        art.replacen(
            "[",
            r#"[SectionPresentation((id: "base/hull", kind: Hull(()))),"#,
            1,
        )
    });
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    let errors = app
        .world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY);
    assert!(errors.is_empty(), "{errors:?}");
    let sections = &app.world().resource::<GameSections>().0;
    let section = |id: &str| {
        sections
            .iter()
            .find(|section| section.base.id == id)
            .unwrap_or_else(|| panic!("{id} is registered"))
    };

    // The frontier presentation wins over the base one, which has a mesh and
    // a destroy sound.
    let hull = section("base/hull");
    assert!(matches!(&hull.kind, SectionKind::Hull(hull) if hull.render_mesh.is_none()));
    assert!(hull.base.destroy_sound.is_none());

    // The rig's geometry with the `.nova` rates and arcs, in engine units.
    let SectionKind::Turret(turret) = &section("base/turret").kind else {
        panic!("base/turret is a turret");
    };
    let yaw = &turret.root.children[0];
    let pitch = &yaw.children[0];
    let muzzle = pitch.children[0].muzzle.as_ref().expect("the rig muzzle");
    assert_eq!(yaw.axis, Some(bevy::math::Vec3::Y));
    let close = |radians: Option<f32>, degrees: f32| {
        radians.is_some_and(|radians| (radians - degrees.to_radians()).abs() < 1e-6)
    };
    assert!(close(Some(yaw.speed), 180.0), "{}", yaw.speed);
    assert!(
        close(pitch.min, -10.0) && close(pitch.max, 90.0),
        "{pitch:?}"
    );
    assert_eq!((muzzle.id.as_str(), muzzle.fire_rate), ("main", 4.0));
    assert_eq!(turret.root.speed, default_joint_speed());
    assert_eq!(turret.projectile_lifetime, 0.6);
}
