//! A `.nova` section, asteroid, ship or station is gameplay only: the load
//! dresses it with the RON `SectionPresentation`, `AsteroidPresentation` or
//! `ShipPresentation` of its id, and refuses the `.nova` world when the two do
//! not fit or the presentations do not resolve.

use std::path::Path;

use nova_assets::prelude::*;
use nova_gameplay::prelude::GameNovaWorld;
use nova_scenario::prelude::{
    ContentIssues, EventActionConfig, GameScenarios, GameShipDesigns, GameStationDesigns,
    ScenarioObjectConfig, ScenarioObjectKind,
};
use nova_ship::prelude::{default_joint_speed, GameSections, SectionKind};
use tempfile::TempDir;

#[path = "support/nova.rs"]
mod fixture;
use fixture::{
    add_base_art, assert_refused, asteroid_art, load_catalog_and_merge, refused, ship_art,
    write_asset, write_base_and_frontier,
};

const FRONTIER_ART: &str = "mods/frontier/section_art.content.ron";

fn edit(root: &Path, rel: &str, change: impl FnOnce(String) -> String) {
    let text = std::fs::read_to_string(root.join(rel)).expect("read fixture file");
    write_asset(root, rel, &change(text));
}

/// A base `.nova` asteroid, dressed by the base art, and a scenario that
/// spawns it.
fn add_base_rock(root: &Path) {
    edit(root, "base/world.nova", |nova| {
        nova + r#"
asteroid base/rock {
  kind = rock
}
scenario base/belt {
  name = "Belt"
  description = "A rock."
  role = chapter
  cubemap = "skyboxes/belt.ktx2"
  world = void(interface = [map, inventory, hull])
  on OnStart once {
    spawn_asteroid(id = "rock", asteroid = base/rock, radius_m = 30, pos = (0, 0, -85))
  }
}
"#
    });
    add_base_art(root, &asteroid_art("base/rock"));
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
    // A base fault ends the load; a mod fault refuses that mod alone.
    if let Some(fatal) = app.world().get_resource::<FatalAssetFailure>() {
        assert!(!app.world().contains_resource::<LoadedSectionPacks>());
        return vec![fatal.detail.clone()];
    }
    let refused = refused(&app);
    assert!(
        !refused.is_empty(),
        "a refused presentation refuses its mod"
    );
    assert!(app.world().contains_resource::<GameNovaWorld>());
    assert!(app
        .world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .is_empty());
    refused.into_iter().map(|(_, reason)| reason).collect()
}

#[test]
fn a_nova_section_and_its_presentation_must_fit_or_the_load_refuses_their_mod() {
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
        (
            "missing asteroid",
            Box::new(|root| {
                add_base_rock(root);
                edit(root, "base/section_art.content.ron", |art| {
                    art.replace(&asteroid_art("base/rock"), "")
                });
            }),
            both,
            "ERR[missing_asteroid_presentation]: asteroid 'base/rock' has no RON \
             `AsteroidPresentation` with its id",
        ),
        (
            "orphan asteroid",
            Box::new(|root| {
                edit(root, FRONTIER_ART, |art| {
                    art.replacen("[", &format!("[{}", asteroid_art("frontier/ghost")), 1)
                });
            }),
            both,
            "ERR[orphan_asteroid_presentation]: mod `frontier` dresses asteroid \
             `frontier/ghost`, which no .nova asteroid declares",
        ),
        (
            "foreign asteroid",
            Box::new(|root| {
                add_base_rock(root);
                edit(root, "mods/frontier/frontier.nova", |nova| {
                    nova + "\nasteroid frontier/ice {\n  kind = ice\n}\n"
                });
                edit(root, FRONTIER_ART, |art| {
                    art.replacen("[", &format!("[{}", asteroid_art("frontier/ice")), 1)
                });
                write_refit(root, &format!("[{}]", asteroid_art("frontier/ice")));
            }),
            all,
            "ERR[foreign_asteroid_presentation]: mod `refit` dresses asteroid `frontier/ice` \
             of namespace `frontier` but does not depend on mod `frontier`",
        ),
        (
            "missing ship",
            Box::new(|root| {
                edit(root, "base/section_art.content.ron", |art| {
                    art.replace(&ship_art("base/courier"), "")
                });
            }),
            both,
            "ERR[missing_ship_presentation]: ship 'base/courier' has no RON `ShipPresentation` \
             with its id",
        ),
        (
            "missing station",
            Box::new(|root| {
                edit(root, "base/section_art.content.ron", |art| {
                    art.replace(&ship_art("base/outpost"), "")
                });
            }),
            both,
            "ERR[missing_ship_presentation]: station 'base/outpost' has no RON \
             `ShipPresentation` with its id",
        ),
        (
            "orphan ship",
            Box::new(|root| {
                edit(root, FRONTIER_ART, |art| {
                    art.replacen("[", &format!("[{}", ship_art("frontier/ghost")), 1)
                });
            }),
            both,
            "ERR[orphan_ship_presentation]: mod `frontier` dresses ship `frontier/ghost`, which \
             no .nova ship or station declares",
        ),
        (
            "ship collision",
            Box::new(|root| {
                write_refit(root, &format!("[{}]", ship_art("base/courier")));
                edit(root, FRONTIER_ART, |art| {
                    art.replacen("[", &format!("[{}", ship_art("base/courier")), 1)
                });
            }),
            all,
            "ERR[ship_presentation_collision]: ship `base/courier` is dressed by unrelated mods \
             `frontier`, `refit` (add a dependency to override)",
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

#[test]
fn a_dependent_mod_redresses_a_base_nova_asteroid_and_the_spawn_wears_its_presentation() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    add_base_rock(tmp.path());
    edit(tmp.path(), FRONTIER_ART, |art| {
        art.replacen(
            "[",
            r#"[AsteroidPresentation((
                id: "base/rock",
                texture: "dep://base/textures/iron.png",
                destroy_sound: Some("dep://base/sounds/hull_break.ogg"),
            )),"#,
            1,
        )
    });
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    let errors = app
        .world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY);
    assert!(errors.is_empty(), "{errors:?}");
    let scenario = &app.world().resource::<GameScenarios>().0["base/belt"];
    let rock = scenario
        .events
        .iter()
        .flat_map(|event| &event.actions)
        .find_map(|action| match action {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                kind: ScenarioObjectKind::Asteroid(rock),
                ..
            }) => Some(rock),
            _ => None,
        })
        .expect("the scenario spawns the rock");
    // The frontier presentation wins over the base one, which has no sound.
    assert_eq!(rock.texture.path(), Some("base/textures/iron.png"));
    assert_eq!(
        rock.destroy_sound.as_ref().and_then(|sound| sound.path()),
        Some("base/sounds/hull_break.ogg")
    );
}

#[test]
fn a_dependent_mod_revoices_a_base_nova_ship_and_station_and_the_designs_carry_no_style() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    edit(tmp.path(), FRONTIER_ART, |art| {
        let voice = |id: &str| {
            format!(
                r#"ShipPresentation((
                    id: "{id}",
                    warn_hull_fraction: 0.5,
                    lock_on_sound: Some("dep://base/sounds/intake_take.wav"),
                )),"#
            )
        };
        art.replacen(
            "[",
            &format!("[{}{}", voice("base/courier"), voice("base/outpost")),
            1,
        )
    });
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    let errors = app
        .world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY);
    assert!(errors.is_empty(), "{errors:?}");
    let courier = &app
        .world()
        .resource::<GameShipDesigns>()
        .get_design(&"base/courier".into())
        .expect("base/courier is registered")
        .design
        .presentation;
    let outpost = &app
        .world()
        .resource::<GameStationDesigns>()
        .get_design(&"base/outpost".into())
        .expect("base/outpost is registered")
        .design
        .hull
        .presentation;
    // The frontier voice wins over the base one, which has a collapse sound.
    for presentation in [courier, outpost] {
        assert_eq!(presentation.warn_hull_fraction, 0.5);
        assert_eq!(
            presentation
                .lock_on_sound
                .as_ref()
                .and_then(|sound| sound.path()),
            Some("base/sounds/intake_take.wav")
        );
        assert!(presentation.collapse_sound.is_none());
        // The spawn, start role or faction names the style.
        assert!(presentation.style.is_none() && presentation.palette.is_none());
    }
}

#[test]
fn a_section_presentation_in_a_world_without_nova_sections_refuses_its_mod() {
    let tmp = TempDir::new().expect("create temp asset dir");
    let root = tmp.path();
    write_asset(
        root,
        "base/ore.nova",
        "mod \"base\"\n\nitem base/ore {\n  name = \"Ore\"\n  description = \"A fixture ore.\"\n  category = raw\n  mass_g = 500\n}\n",
    );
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
    assert!(app
        .world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .is_empty());
    assert!(app.world().contains_resource::<LoadedSectionPacks>());
}
