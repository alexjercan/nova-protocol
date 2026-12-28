//! The interface list of a scenario's world.
//!
//! The parse refuses the rest: a scenario with no `world`, a world with no
//! `interface`, and an id that is not an [`InterfaceFeatureType`].

use super::LintIssue;
use crate::prelude::*;

/// Refuse an interface list that names a feature twice, leaves out Map, lists
/// a view without its tab, names on a void world a feature only a generated
/// world shows, or shows anything over a menu backdrop. Errors: the
/// start gate refuses the same scenario, so the list a player sees is the
/// list the author wrote.
pub(super) fn check_interface_features(
    scenario: &ScenarioConfig,
    id: &str,
    issues: &mut Vec<LintIssue>,
) {
    let interface = scenario.world.interface();
    let generated = scenario.world.is_generated();
    for (at, feature) in interface.iter().enumerate() {
        if !generated && feature.needs_generated_world() {
            issues.push(LintIssue::error(
                id,
                format!(
                    "interface lists {name}; {name} needs a generated world",
                    name = feature.name()
                ),
            ));
        }
        if interface[..at].contains(feature) {
            issues.push(LintIssue::error(
                id,
                format!("interface lists {} twice", feature.name()),
            ));
        }
    }
    if interface.is_empty() {
        return;
    }
    if scenario.role.is_backdrop() {
        issues.push(LintIssue::error(
            id,
            "interface lists features on a menu backdrop; the menu owns input over a backdrop, \
             so the list must be []"
                .to_string(),
        ));
    }
    if !interface.contains(&InterfaceFeatureType::Map) {
        issues.push(LintIssue::error(
            id,
            "interface leaves out Map; the interface opens on Map first".to_string(),
        ));
    }
    for feature in interface {
        let Some(tab) = feature.tab() else {
            continue;
        };
        if !interface.contains(&tab) {
            issues.push(LintIssue::error(
                id,
                format!(
                    "interface lists {} without {}; a view needs its tab",
                    feature.name(),
                    tab.name()
                ),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lint::fixtures::*;

    fn messages(scenario: &ScenarioConfig) -> Vec<String> {
        let mut issues = Vec::new();
        check_interface_features(scenario, &scenario.id, &mut issues);
        assert!(issues
            .iter()
            .all(|issue| issue.severity == crate::lint::LintSeverity::Error));
        issues.into_iter().map(|issue| issue.message).collect()
    }

    fn void(id: &str, interface: &[InterfaceFeatureType]) -> ScenarioConfig {
        with_world(id, ScenarioWorldType::void(interface))
    }

    #[test]
    fn a_void_world_that_lists_an_open_world_feature_is_an_error() {
        use InterfaceFeatureType::*;
        for feature in [
            Sectors, Refit, Jobs, Ships, Stations, Production, Research, Factions,
        ] {
            let name = feature.name();
            assert_eq!(
                messages(&void("void", &[Map, Hull, feature])),
                [format!(
                    "interface lists {name}; {name} needs a generated world"
                )],
            );
        }
        assert!(messages(&void("void", &InterfaceFeatureType::VOID_WORLD)).is_empty());
        assert!(messages(&void("void", &[])).is_empty());
    }

    #[test]
    fn a_generated_world_lists_any_feature_by_the_same_rules() {
        use InterfaceFeatureType::*;
        let listed = |interface: &[InterfaceFeatureType]| {
            let mut world = generated(Some(7));
            if let ScenarioWorldType::Generated(config) = &mut world {
                config.interface = interface.to_vec();
            }
            messages(&with_world("generated", world))
        };
        assert!(listed(&InterfaceFeatureType::ALL).is_empty());
        assert!(listed(&[Map, Jobs]).is_empty());
        assert_eq!(
            listed(&[Map, Refit]),
            ["interface lists Refit without Hull; a view needs its tab"],
        );
        assert_eq!(
            listed(&[Jobs]),
            ["interface leaves out Map; the interface opens on Map first"],
        );
    }

    #[test]
    fn a_feature_listed_twice_is_an_error() {
        use InterfaceFeatureType::*;
        assert_eq!(
            messages(&void("void", &[Map, Hull, Map])),
            ["interface lists Map twice"],
        );
    }

    #[test]
    fn a_list_without_map_is_an_error() {
        use InterfaceFeatureType::*;
        assert_eq!(
            messages(&void("void", &[Hull, Inventory])),
            ["interface leaves out Map; the interface opens on Map first"],
        );
    }

    #[test]
    fn craft_without_inventory_is_an_error() {
        use InterfaceFeatureType::*;
        assert_eq!(
            messages(&void("void", &[Map, Craft])),
            ["interface lists Craft without Inventory; a view needs its tab"],
        );
    }

    #[test]
    fn a_backdrop_that_lists_features_is_an_error() {
        use InterfaceFeatureType::*;
        let backdrop = ScenarioConfig {
            role: ScenarioRole::Backdrop,
            ..void("menu", &[Map])
        };
        assert_eq!(
            messages(&backdrop),
            ["interface lists features on a menu backdrop; the menu owns input over a backdrop, \
              so the list must be []"],
        );
        let quiet = ScenarioConfig {
            role: ScenarioRole::Backdrop,
            ..void("menu", &[])
        };
        assert!(messages(&quiet).is_empty());
    }

    /// The parse holds the rest of the rules, so a missing or misplaced list
    /// never reaches the lint.
    #[test]
    fn the_parse_refuses_a_missing_world_a_missing_list_and_an_unknown_id() {
        let parse = |world: &str| {
            let source =
                format!(r#"(id: "s", name: "S", description: "", cubemap: "sky.png"{world})"#);
            ron::from_str::<ScenarioConfig>(&source).map_err(|error| error.to_string())
        };
        let refused = |world: &str, why: &str| {
            let error = parse(world).expect_err(world);
            assert!(error.contains(why), "{world}: {error}");
        };
        refused("", "missing field named `world`");
        refused(", world: Void(())", "missing field named `interface`");
        refused(
            ", world: Generated((seed: None, bounds: None, extent: Unbounded))",
            "missing field named `interface`",
        );
        refused(", world: Void((interface: [Map, Fleet]))", "Fleet");
        refused(", world: Void", "Expected opening `(`");
        let parsed = parse(", world: Void((interface: [Map, Hull, Inventory]))").unwrap();
        assert_eq!(
            parsed.world,
            ScenarioWorldType::void(&[
                InterfaceFeatureType::Map,
                InterfaceFeatureType::Hull,
                InterfaceFeatureType::Inventory,
            ])
        );
        assert!(parse(", world: Void((interface: []))").is_ok());
    }
}
