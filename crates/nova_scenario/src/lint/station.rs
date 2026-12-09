//! Structural checks over one station design: a parked hull that can be
//! docked with, offers something, and holds only what fits.

use std::collections::{BTreeSet, HashSet};

use nova_gameplay::prelude::{kg_text, GameItems, GameResearchTree, ItemCategoryType};
use nova_ship::prelude::{GameStyles, SectionKind};

use super::{ship::check_design_sections, KnownSections, LintIssue};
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
/// - the hull has a Docking section but `kept_port` names none of them;
/// - the hull authors no `integrity.collapse_threshold` in `0..=1`: a
///   station states the share of its hull it collapses at;
/// - `services` is empty;
/// - `research` names a node the merged `research` tree lacks, lists one
///   twice, lacks the tree's root or holds a node without one it needs;
/// - `stock` names an item `items` does not hold or a Research item, which
///   no station stock lists, or weighs more than the hull's hold;
/// - `storage_cap_g` is above zero without a Storage service, or zero with
///   one.
///
/// Warns on a service listed twice.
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
    // A hull with no Docking section has no port to keep: the missing port
    // is the one fault, not a second one about `kept_port`.
    if !has(|kind| matches!(kind, SectionKind::Docking(_))) {
        issues.push(LintIssue::error(
            source,
            format!("station '{id}': no Docking section; nothing could dock with it"),
        ));
    } else if !resolved.sections.iter().any(|section| {
        section.id == design.kept_port && matches!(section.config.kind, SectionKind::Docking(_))
    }) {
        issues.push(LintIssue::error(
            source,
            format!(
                "station '{id}': kept_port '{}' names no Docking section of the hull",
                design.kept_port
            ),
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

    match design.hull.integrity.collapse_threshold {
        Some(threshold) if (0.0..=1.0).contains(&threshold) => {}
        Some(threshold) => issues.push(LintIssue::error(
            source,
            format!("station '{id}': integrity collapse_threshold {threshold} is outside 0..=1"),
        )),
        None => issues.push(LintIssue::error(
            source,
            format!(
                "station '{id}': the hull authors no integrity collapse_threshold; a \
                 station states the share it collapses at"
            ),
        )),
    }

    if design.services.is_empty() {
        issues.push(LintIssue::error(
            source,
            format!("station '{id}': services is empty; a station offers at least one"),
        ));
    }
    if !(0.0..=1.0).contains(&design.advancement) {
        issues.push(LintIssue::error(
            source,
            format!(
                "station '{id}': advancement must be a finite number in [0, 1], got {}",
                design.advancement
            ),
        ));
    }
    let mut seen = HashSet::new();
    for service in &design.services {
        if !seen.insert(service) {
            issues.push(LintIssue::warn(
                source,
                format!("station '{id}': service {service:?} is listed more than once"),
            ));
        }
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
    if let Some(root) = research.root() {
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
    let offers_storage = design.services.contains(&StationServiceType::Storage);
    if design.storage_cap_g > 0 && !offers_storage {
        issues.push(LintIssue::error(
            source,
            format!(
                "station '{id}': storage_cap_g is {} but services lists no Storage",
                design.storage_cap_g
            ),
        ));
    }
    if design.storage_cap_g == 0 && offers_storage {
        issues.push(LintIssue::error(
            source,
            format!("station '{id}': services lists Storage but storage_cap_g is 0"),
        ));
    }

    let mut known_stock = true;
    for (item, _) in design.stock.stacks() {
        match items.get(item) {
            None => {
                known_stock = false;
                issues.push(LintIssue::error(
                    source,
                    format!("station '{id}': unknown item '{item}'"),
                ));
            }
            Some(stocked) if stocked.category == ItemCategoryType::Research => {
                issues.push(LintIssue::error(
                    source,
                    format!(
                        "station '{id}': stock lists the Research item '{item}'; no station \
                         stock lists a research pack"
                    ),
                ));
            }
            Some(_) => {}
        }
    }
    // The spawn fills the hold from this stock and panics when it does not
    // fit. An unknown item has no mass to weigh.
    if known_stock {
        let capacity_g = u64::from(resolved.cargo_capacity_g());
        let stock_g = design.stock.mass_g(items);
        if stock_g > capacity_g {
            issues.push(LintIssue::error(
                source,
                format!(
                    "station '{id}': stock of {} exceeds its {} cargo capacity",
                    kg_text(stock_g),
                    kg_text(capacity_g),
                ),
            ));
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use nova_gameplay::prelude::{
        Allegiance, GameItems, ItemCategoryType, ItemDesign, ItemDesignId, ItemMarketType,
        ResearchNodeDesignId, ShipInventoryStock,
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
        use nova_gameplay::prelude::{
            CraftTierType, ResearchEffectType, ResearchGenerationType, ResearchNodeDesign,
        };
        let node = |id: &str, needs: &[&str]| ResearchNodeDesign {
            id: ResearchNodeDesignId::from(id),
            name: id.to_string(),
            about: id.to_string(),
            tier: CraftTierType::T1,
            needs: needs
                .iter()
                .map(|need| ResearchNodeDesignId::from(*need))
                .collect(),
            units: 0,
            unit_secs: 0.0,
            packs: Default::default(),
            effects: vec![ResearchEffectType::UnlockSection(PLATE.to_string())],
            repeats: false,
            generation: ResearchGenerationType::Always { threshold: 0.0 },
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
                market: ItemMarketType::Traded {
                    lot: 1,
                    ask_cr: 1,
                    bid_cr: 1,
                },
            },
            ItemDesign {
                id: ItemDesignId::from("pack"),
                name: "Pack".to_string(),
                about: String::new(),
                category: ItemCategoryType::Research,
                mass_g: 40_000,
                market: ItemMarketType::CraftOnly,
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

    /// A station that passes every rule: dock, bridge, two plates, Trade and
    /// Storage with a cap, one crate in a 200 kg hold.
    fn sound() -> StationDesign {
        StationDesign {
            hull: ShipDesign {
                sections: vec![
                    placed("port", DOCK, 0.0),
                    placed("bridge", BRIDGE, 1.0),
                    placed("plate_0", PLATE, 2.0),
                    placed("plate_1", PLATE, 3.0),
                ],
                integrity: ShipIntegrityConfig {
                    collapse_threshold: Some(0.5),
                },
                ..default()
            },
            services: vec![StationServiceType::Trade, StationServiceType::Storage],
            research: vec![ResearchNodeDesignId::from(CORE)],
            advancement: 0.0,
            storage_cap_g: 100_000,
            stock: ShipInventoryStock::new([(ItemDesignId::from("crate"), 1)]),
            credits: 100,
            kept_port: "port".to_string(),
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
    fn a_kept_port_that_names_no_docking_section_is_refused() {
        for kept in ["bridge", "no_such_port"] {
            let mut design = sound();
            design.kept_port = kept.to_string();
            let found = errors(&design);
            assert!(
                found.iter().any(|message| message
                    .contains(&format!("kept_port '{kept}' names no Docking section"))),
                "{found:?}"
            );
        }
    }

    #[test]
    fn a_station_offering_no_service_is_refused() {
        let mut design = sound();
        design.services.clear();
        design.storage_cap_g = 0;
        let found = errors(&design);
        assert!(
            found
                .iter()
                .any(|message| message.contains("services is empty")),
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
    fn a_station_with_no_collapse_threshold_is_refused() {
        let mut design = sound();
        design.hull.integrity.collapse_threshold = None;
        let found = errors(&design);
        assert!(
            found
                .iter()
                .any(|message| message.contains("no integrity collapse_threshold")),
            "{found:?}"
        );
        design.hull.integrity.collapse_threshold = Some(1.5);
        let found = errors(&design);
        assert!(
            found
                .iter()
                .any(|message| message.contains("outside 0..=1")),
            "{found:?}"
        );
    }

    #[test]
    fn a_storage_cap_disagreeing_with_the_storage_service_is_refused() {
        let mut capped = sound();
        capped.services = vec![StationServiceType::Trade];
        assert!(errors(&capped)
            .iter()
            .any(|message| message.contains("lists no Storage")),);
        let mut uncapped = sound();
        uncapped.storage_cap_g = 0;
        assert!(errors(&uncapped)
            .iter()
            .any(|message| message.contains("storage_cap_g is 0")),);
    }

    #[test]
    fn stock_the_hull_cannot_hold_or_nobody_defines_is_refused() {
        let mut heavy = sound();
        heavy.stock = ShipInventoryStock::new([(ItemDesignId::from("crate"), 5)]);
        assert!(
            errors(&heavy)
                .iter()
                .any(|message| message.contains("exceeds its 200 kg cargo capacity")),
            "{:?}",
            errors(&heavy)
        );
        let mut unknown = sound();
        unknown.stock = ShipInventoryStock::new([(ItemDesignId::from("ghost"), 1)]);
        assert!(errors(&unknown)
            .iter()
            .any(|message| message.contains("unknown item 'ghost'")),);
    }

    #[test]
    fn a_research_item_in_a_station_stock_is_refused() {
        let mut stocked = sound();
        stocked.stock = ShipInventoryStock::new([(ItemDesignId::from("pack"), 1)]);
        assert!(
            errors(&stocked)
                .iter()
                .any(|message| message.contains("stock lists the Research item 'pack'")),
            "{:?}",
            errors(&stocked)
        );
    }

    /// A spawn naming a station no bundle authored is an Error, the same
    /// reference class an unknown ship design is. A known id is clean; its
    /// hull is linted where the station catalog is walked, not here.
    #[test]
    fn a_station_spawn_naming_an_unknown_design_is_refused() {
        use crate::lint::fixtures::{errors, known, scenario, sections, ships, stations};
        let by_id = |design: &str| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "post".to_string(),
                    name: "Post".to_string(),
                    position: nova_events::prelude::Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Station(StationConfig {
                    design: StationDesignSource::Prototype(design.into()),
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
                &nova_gameplay::prelude::GameTradeProfiles::default(),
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

    #[test]
    fn a_service_listed_twice_warns_without_refusing() {
        let mut design = sound();
        design.services.push(StationServiceType::Trade);
        let issues = lint_station_design(
            "post",
            &design,
            &sections(),
            &items(),
            &GameStyles::default(),
            &tree(),
            "test",
        );
        assert!(issues
            .iter()
            .all(|issue| issue.severity == LintSeverity::Warn));
        assert_eq!(issues.len(), 1, "{issues:?}");
    }
}
