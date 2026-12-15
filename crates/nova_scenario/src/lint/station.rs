//! Structural checks over one station design: a parked hull that can be
//! docked with, keeps storage, and holds only what fits.

use std::collections::BTreeSet;

use nova_gameplay::prelude::{GameItems, GameResearchTree};
use nova_ship::prelude::{GameStyles, SectionKind};

use super::{
    ship::{check_design_sections, check_stock},
    KnownSections, LintIssue,
};
use crate::prelude::*;

/// Static well-formedness of one station design, labelled `id` in its
/// findings: a catalog design, run where the catalog is walked so it is
/// checked once however many scenarios spawn it, or an inline one, run where
/// it is spawned. Pure over the config, like [`lint_ship_design_config`]
/// beside it.
///
/// Errors:
/// - the hull's section list fails the ship design checks: an unknown
///   prototype, a reserved or duplicate section id, a style `styles` lacks,
///   overlapping sections, a broken link graph ([`check_design_sections`]);
/// - the hull has no Docking section (nothing could dock), any Thruster
///   section (a station never flies) or no Controller section (nothing holds
///   its attitude);
/// - `research` names a node the merged `research` tree lacks, lists one
///   twice, lacks the tree's root or holds a node without one it needs;
/// - the hull has no Hull section, leaving zero derived storage capacity.
pub fn lint_station_design(
    id: &str,
    design: &StationDesign,
    sections: &KnownSections,
    items: &GameItems,
    styles: &GameStyles,
    research: &GameResearchTree,
    source: &str,
) -> Vec<LintIssue> {
    let mut issues = Vec::new();
    check_design_sections(
        "station",
        id,
        &design.hull,
        source,
        sections,
        items,
        styles,
        &mut issues,
    );

    let (resolved, _) = resolve_ship_design(
        &ShipDesignSource::Inline(design.hull.clone()),
        &GameShipDesigns::default(),
        sections.catalog(),
    );
    let has = |wanted: fn(&SectionKind) -> bool| {
        resolved
            .sections
            .iter()
            .any(|section| wanted(&section.config.kind))
    };
    if !has(|kind| matches!(kind, SectionKind::Docking(_))) {
        issues.push(LintIssue::error(
            source,
            format!("station '{id}': no Docking section; nothing could dock with it"),
        ));
    }
    for section in &resolved.sections {
        if matches!(section.config.kind, SectionKind::Thruster(_)) {
            issues.push(LintIssue::error(
                source,
                format!(
                    "station '{id}': section '{}' is a Thruster; a station never flies",
                    section.id
                ),
            ));
        }
    }
    if !has(|kind| matches!(kind, SectionKind::Controller(_))) {
        issues.push(LintIssue::error(
            source,
            format!("station '{id}': no Controller section; nothing would hold its attitude"),
        ));
    }

    let mut held = BTreeSet::new();
    for node in &design.research {
        if !held.insert(node.clone()) {
            issues.push(LintIssue::error(
                source,
                format!("station '{id}': research lists '{node}' more than once"),
            ));
        }
    }
    for root in research.starting_nodes() {
        if !held.contains(&root.id) {
            issues.push(LintIssue::error(
                source,
                format!(
                    "station '{id}': research lacks the root '{}'; every station holds it",
                    root.id
                ),
            ));
        }
    }
    if let Some(fault) = research.set_fault(&held) {
        issues.push(LintIssue::error(
            source,
            format!("station '{id}': research {fault}"),
        ));
    }
    if resolved.cargo_capacity_g() == 0 {
        issues.push(LintIssue::error(
            source,
            format!(
                "station '{id}': hull has no Hull section; every living station offers storage"
            ),
        ));
    }

    issues
}

/// What one station spawn holds, labelled `id` in its findings: run where a
/// scenario spawns a station and over generated stations, beside
/// [`lint_station_design`].
///
/// Errors:
/// - `advancement` is not a finite number in `[0, 1]`;
/// - `inventory` names an item `items` does not hold or an unpriced item,
///   which no station stock lists, or weighs more than the hold of `design`
///   (`None` when the design is unknown, which reports its own error).
pub fn lint_station_spawn(
    id: &str,
    station: &StationConfig,
    design: Option<&StationDesign>,
    sections: &KnownSections,
    items: &GameItems,
    source: &str,
) -> Vec<LintIssue> {
    let mut issues = Vec::new();
    if !(0.0..=1.0).contains(&station.advancement) {
        issues.push(LintIssue::error(
            source,
            format!(
                "station '{id}': advancement must be a finite number in [0, 1], got {}",
                station.advancement
            ),
        ));
    }
    for (item, _) in station.inventory.stacks() {
        if items.get(item).is_some_and(|stocked| !stocked.is_traded()) {
            issues.push(LintIssue::error(
                source,
                format!("station '{id}': stock lists unpriced item '{item}'"),
            ));
        }
    }
    let capacity_g = design.map(|design| {
        let (resolved, _) = resolve_ship_design(
            &ShipDesignSource::Inline(design.hull.clone()),
            &GameShipDesigns::default(),
            sections.catalog(),
        );
        resolved.cargo_capacity_g()
    });
    check_stock(
        "station",
        id,
        &station.inventory,
        capacity_g,
        items,
        source,
        &mut issues,
    );
    issues
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use nova_gameplay::prelude::{
        Allegiance, GameItems, ItemCategoryType, ItemDesign, ItemDesignId, ResearchNodeDesignId,
        ShipInventoryStock,
    };
    use nova_ship::prelude::{
        BaseSectionConfig, ControllerSectionConfig, DockingSectionConfig, HullSectionConfig,
        SectionConfig, SectionKind, ThrusterSectionConfig,
    };

    use super::*;
    use crate::lint::{KnownSections, LintSeverity};

    const DOCK: &str = "dock";
    const BRIDGE: &str = "bridge";
    const PLATE: &str = "plate";
    const DRIVE: &str = "drive";
    const CORE: &str = "base/core";
    const PLATING: &str = "base/plating";

    /// A root that opens the plate, and a node past it.
    fn tree() -> GameResearchTree {
        use nova_gameplay::prelude::{ResearchEffectType, ResearchNodeDesign};
        let node = |id: &str, needs: &[&str]| ResearchNodeDesign {
            id: ResearchNodeDesignId::from(id),
            name: id.to_string(),
            about: id.to_string(),
            needs: needs
                .iter()
                .map(|need| ResearchNodeDesignId::from(*need))
                .collect(),
            costs: Vec::new(),
            effects: vec![ResearchEffectType::UnlockRecipe(
                format!("assemble_{}", PLATE).as_str().into(),
            )],
            repeats: false,
            repeat_scale: None,
        };
        GameResearchTree::new([node(CORE, &[]), node(PLATING, &[CORE])])
    }

    /// The four prototypes a station lint resolves against.
    fn sections() -> KnownSections {
        let section = |id: &str, kind: SectionKind| SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                link_points: nova_ship::prelude::unit_cube_link_points(),
                ..default()
            },
            kind,
        };
        let configs = vec![
            section(DOCK, SectionKind::Docking(DockingSectionConfig::default())),
            section(
                BRIDGE,
                SectionKind::Controller(ControllerSectionConfig::default()),
            ),
            section(PLATE, SectionKind::Hull(HullSectionConfig::default())),
            section(
                DRIVE,
                SectionKind::Thruster(ThrusterSectionConfig::default()),
            ),
        ];
        KnownSections::from_configs(&configs)
    }

    fn items() -> GameItems {
        GameItems::new([
            ItemDesign {
                id: ItemDesignId::from("crate"),
                name: "Crate".to_string(),
                about: String::new(),
                category: ItemCategoryType::Parts,
                mass_g: 50_000,
                target_price_cr: Some(1),
                craft_only: false,
            },
            ItemDesign {
                id: ItemDesignId::from("pack"),
                name: "Pack".to_string(),
                about: String::new(),
                category: ItemCategoryType::Material,
                mass_g: 40_000,
                target_price_cr: None,
                craft_only: false,
            },
        ])
    }

    fn placed(id: &str, prototype: &str, z: f32) -> SpaceshipSectionConfig {
        SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype(prototype),
        }
    }

    /// A station that passes every rule: dock, bridge and two plates, a
    /// 200 kg hold.
    fn sound() -> StationDesign {
        StationDesign {
            hull: ShipDesign {
                sections: vec![
                    placed("port", DOCK, 0.0),
                    placed("bridge", BRIDGE, 1.0),
                    placed("plate_0", PLATE, 2.0),
                    placed("plate_1", PLATE, 3.0),
                ],
                ..default()
            },
            research: vec![ResearchNodeDesignId::from(CORE)],
        }
    }

    fn errors(design: &StationDesign) -> Vec<String> {
        lint_station_design(
            "post",
            design,
            &sections(),
            &items(),
            &GameStyles::default(),
            &tree(),
            "test",
        )
        .into_iter()
        .filter(|issue| issue.severity == LintSeverity::Error)
        .map(|issue| issue.message)
        .collect()
    }

    /// The errors a spawn of `design` with `inventory` at `advancement` finds.
    fn spawn_errors(
        design: &StationDesign,
        inventory: ShipInventoryStock,
        advancement: f32,
    ) -> Vec<String> {
        lint_station_spawn(
            "post",
            &StationConfig {
                market: None,
                design: StationDesignSource::Inline(design.clone()),
                advancement,
                inventory,
                credits: 100,
                allegiance: Allegiance::Neutral,
                derelict: false,
                initial_velocity: nova_events::prelude::MetersPerSecond3::ZERO,
            },
            Some(design),
            &sections(),
            &items(),
            "test",
        )
        .into_iter()
        .filter(|issue| issue.severity == LintSeverity::Error)
        .map(|issue| issue.message)
        .collect()
    }

    #[test]
    fn a_sound_station_design_lints_clean() {
        assert!(
            lint_station_design(
                "post",
                &sound(),
                &sections(),
                &items(),
                &GameStyles::default(),
                &tree(),
                "test"
            )
            .is_empty(),
            "{:?}",
            errors(&sound())
        );
    }

    #[test]
    fn a_station_naming_an_unknown_section_id_is_refused() {
        let mut design = sound();
        design.hull.sections[2] = placed("plate_0", "no_such_plate", 2.0);
        let found = errors(&design);
        assert!(
            found
                .iter()
                .any(|message| message.contains("station 'post'")
                    && message.contains("no_such_plate")),
            "{found:?}"
        );
    }

    #[test]
    fn a_station_with_no_docking_section_is_refused() {
        let mut design = sound();
        design.hull.sections[0] = placed("port", PLATE, 0.0);
        let found = errors(&design);
        assert!(
            found
                .iter()
                .any(|message| message.contains("no Docking section")),
            "{found:?}"
        );
    }

    #[test]
    fn a_station_with_a_thruster_or_no_controller_is_refused() {
        let mut design = sound();
        design.hull.sections[1] = placed("bridge", DRIVE, 1.0);
        let found = errors(&design);
        assert!(
            found
                .iter()
                .any(|message| message.contains("'bridge' is a Thruster")),
            "{found:?}"
        );
        assert!(
            found
                .iter()
                .any(|message| message.contains("no Controller section")),
            "{found:?}"
        );
    }

    #[test]
    fn a_station_with_no_hull_section_is_refused() {
        let mut uncapped = sound();
        uncapped.hull.sections.truncate(2);
        assert!(errors(&uncapped)
            .iter()
            .any(|message| message.contains("no Hull section")),);
    }

    #[test]
    fn a_station_spawn_with_stock_that_fits_lints_clean() {
        let one = ShipInventoryStock::new([(ItemDesignId::from("crate"), 1)]);
        let found = spawn_errors(&sound(), one, 0.5);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn spawn_stock_the_hull_cannot_hold_or_nobody_defines_is_refused() {
        let heavy = ShipInventoryStock::new([(ItemDesignId::from("crate"), 5)]);
        let found = spawn_errors(&sound(), heavy, 0.0);
        assert!(
            found
                .iter()
                .any(|message| message.contains("exceeds its 200 kg cargo capacity")),
            "{found:?}"
        );
        let unknown = ShipInventoryStock::new([(ItemDesignId::from("ghost"), 1)]);
        assert!(spawn_errors(&sound(), unknown, 0.0)
            .iter()
            .any(|message| message.contains("unknown item 'ghost'")));
    }

    #[test]
    fn an_unpriced_item_in_station_spawn_stock_is_refused() {
        let pack = ShipInventoryStock::new([(ItemDesignId::from("pack"), 1)]);
        let found = spawn_errors(&sound(), pack, 0.0);
        assert!(
            found
                .iter()
                .any(|message| message.contains("stock lists unpriced item 'pack'")),
            "{found:?}"
        );
    }

    #[test]
    fn a_station_spawn_advancement_outside_unit_range_is_refused() {
        let found = spawn_errors(&sound(), ShipInventoryStock::default(), 1.5);
        assert!(
            found
                .iter()
                .any(|message| message.contains("advancement must be a finite number")),
            "{found:?}"
        );
    }

    /// A spawn naming a station no bundle authored is an Error, the same
    /// reference class an unknown ship design is. A known id is clean; its
    /// hull is linted where the station catalog is walked, not here.
    #[test]
    fn a_station_spawn_naming_an_unknown_design_is_refused() {
        use crate::lint::fixtures::{
            asteroids, errors, known, scenario, sections, ships, stations,
        };
        let by_id = |design: &str| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "post".to_string(),
                    name: "Post".to_string(),
                    position: nova_events::prelude::Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Station(StationConfig {
                    market: None,
                    design: StationDesignSource::Prototype(design.into()),
                    advancement: 0.0,
                    inventory: ShipInventoryStock::default(),
                    credits: 0,
                    allegiance: Allegiance::Neutral,
                    derelict: false,
                    initial_velocity: nova_events::prelude::MetersPerSecond3::ZERO,
                }),
            })
        };
        let lint = |design: &str| {
            lint_scenario(
                &scenario(vec![by_id(design)], vec![]),
                &sections(&["hull"]),
                &ships(&[]),
                &stations(&["waystation"]),
                &known(&["test_scenario"]),
                &GameItems::default(),
                &GameStyles::default(),
                &asteroids(),
            )
        };
        let unknown = lint("no_such_station");
        let found = errors(&unknown);
        assert_eq!(found.len(), 1, "{unknown:?}");
        assert!(found[0]
            .message
            .contains("unknown station design 'no_such_station'"));
        let clean = lint("waystation");
        assert!(errors(&clean).is_empty(), "{clean:?}");
    }

    /// A station's research set holds the root, names only nodes of the
    /// tree, each once, and every node it needs.
    #[test]
    fn a_station_research_set_holds_the_root_and_is_closed_under_needs() {
        let mut rootless = sound();
        rootless.research = vec![ResearchNodeDesignId::from(PLATING)];
        let found = errors(&rootless);
        assert!(
            found
                .iter()
                .any(|error| error.contains("research lacks the root 'base/core'")),
            "{found:?}"
        );
        assert!(
            found.iter().any(|error| error
                .contains("holds the research node 'base/plating' without 'base/core'")),
            "{found:?}"
        );

        let mut odd = sound();
        odd.research = ["base/core", "base/laser", "base/core"]
            .map(ResearchNodeDesignId::from)
            .to_vec();
        let found = errors(&odd);
        assert!(
            found
                .iter()
                .any(|error| error.contains("lists 'base/core' more than once")),
            "{found:?}"
        );
        assert!(
            found.iter().any(|error| error
                .contains("names the research node 'base/laser', which is not in the tree")),
            "{found:?}"
        );

        let mut closed = sound();
        closed.research = [CORE, PLATING].map(ResearchNodeDesignId::from).to_vec();
        assert_eq!(errors(&closed), Vec::<String>::new());
    }
}
