//! Reference checks over one start role: its hull resolves, carries a cargo
//! intake clear of its docking ports and advancement-0 parts only but for
//! its fitted perks, its kit fits, its goal has at least one step, each with
//! a count and a reward above zero, each research grant names a known node
//! other than the root, once, and each fitted perk names a known section on
//! the hull, once.

use std::collections::HashSet;

use nova_gameplay::prelude::{GameItems, GameResearchTree, ResearchNodeDesignId};
use nova_ship::prelude::{intake_in_dock_approach, RefitPlacedSection, SectionKind};

use super::{ship::check_stock, KnownSections, KnownShipDesigns, LintIssue};
use crate::prelude::*;

/// Static well-formedness of one start role, run where the role catalog is
/// walked. Pure over the config, like [`lint_station_design`] beside it.
///
/// Errors:
/// - `hull` names a ship design `designs` does not hold;
/// - the hull carries no cargo intake section: an open-world ship jettisons
///   and takes cargo in through one;
/// - an intake reaches a docking port's face, where a berthed hull parks
///   (see [`intake_in_dock_approach`]);
/// - a hull section's advancement is above 0 (named by prototype id and
///   value) and the role does not list it in `fitted_section_perks`: the
///   starting station builds advancement-0 parts only, so a lost one there
///   could never be rebuilt;
/// - a fitted perk names no known section, is listed twice, or is not on
///   the hull;
/// - the kit's `stock` names an item `items` does not hold, or weighs more
///   than the hull's hold;
/// - the goal has no step: there is nothing to hand in;
/// - a goal step asks for a zero count: it would read met before any work;
/// - a goal step's reward is zero: its hand-in would pay nothing;
/// - a research grant names a node `research` does not hold, names its
///   root, which every run holds done, or is listed twice.
pub fn lint_start_role(
    role: &StartRole,
    designs: &KnownShipDesigns,
    sections: &KnownSections,
    items: &GameItems,
    research: &GameResearchTree,
    source: &str,
) -> Vec<LintIssue> {
    let mut issues = Vec::new();
    let id = role.id.as_str();
    let capacity_g = match designs.get(&role.hull) {
        Some(design) => {
            let (resolved, _) = resolve_ship_design(
                &ShipDesignSource::Inline(design.clone()),
                &GameShipDesigns::default(),
                sections.catalog(),
            );
            check_intake(id, role, &resolved, source, &mut issues);
            check_advancement(id, role, &resolved, source, &mut issues);
            check_perks(id, role, &resolved, sections, source, &mut issues);
            Some(resolved.cargo_capacity_g())
        }
        None => {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': hull '{}' is no known ship design",
                    role.hull
                ),
            ));
            None
        }
    };
    check_stock(
        "start role",
        id,
        &role.kit.stock,
        capacity_g,
        items,
        source,
        &mut issues,
    );
    check_goal(id, &role.goal, source, &mut issues);
    check_grants(id, &role.research_grants, research, source, &mut issues);
    issues
}

/// Refuse a fitted perk that names no known section, is listed twice, or is
/// not on the starting hull.
fn check_perks(
    id: &str,
    role: &StartRole,
    resolved: &ResolvedShipDesign,
    sections: &KnownSections,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let mut seen = HashSet::new();
    for perk in &role.fitted_section_perks {
        let fault = if !sections.contains(perk) {
            "is no known section"
        } else if !seen.insert(perk) {
            "is listed twice"
        } else if !resolved
            .sections
            .iter()
            .any(|section| section.config.base.id == *perk)
        {
            "is not on the starting hull"
        } else {
            continue;
        };
        issues.push(LintIssue::error(
            source,
            format!("start role '{id}': fitted section perk '{perk}' {fault}"),
        ));
    }
}

/// Refuse a research grant of a node `research` does not hold, of its root,
/// or listed twice.
fn check_grants(
    id: &str,
    grants: &[ResearchNodeDesignId],
    research: &GameResearchTree,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let root = research.root().map(|root| &root.id);
    let mut seen = HashSet::new();
    for grant in grants {
        let fault = if !research.contains(grant) {
            "is no known research node"
        } else if Some(grant) == root {
            "is the research root, which every run holds"
        } else if !seen.insert(grant) {
            "is listed twice"
        } else {
            continue;
        };
        issues.push(LintIssue::error(
            source,
            format!("start role '{id}': research grant '{grant}' {fault}"),
        ));
    }
}

/// Refuse a goal with no step, and a step whose count or reward is zero: a
/// zero count would read met before any work, a zero reward would pay
/// nothing for its hand-in.
fn check_goal(id: &str, goal: &RoleGoal, source: &str, issues: &mut Vec<LintIssue>) {
    if goal.steps.is_empty() {
        issues.push(LintIssue::error(
            source,
            format!("start role '{id}': goal '{}' has no step", goal.title),
        ));
    }
    for (index, step) in goal.steps.iter().enumerate() {
        let number = index + 1;
        let (count, what) = match &step.kind {
            RoleGoalType::OreDeliveries { jobs }
            | RoleGoalType::Recoveries { jobs }
            | RoleGoalType::CargoRuns { jobs }
            | RoleGoalType::Patrols { jobs } => (*jobs, "jobs"),
            RoleGoalType::KillList { hulls } | RoleGoalType::Outlaw { hulls } => (*hulls, "hulls"),
            RoleGoalType::StationsOwned { stations } => (*stations, "stations"),
        };
        if count == 0 {
            issues.push(LintIssue::error(
                source,
                format!("start role '{id}': goal step {number} asks for 0 {what}"),
            ));
        }
        if step.reward_cr == 0 {
            issues.push(LintIssue::error(
                source,
                format!("start role '{id}': goal step {number} pays a reward_cr of 0"),
            ));
        }
    }
}

/// Refuse a start hull with no cargo intake, or with an intake where a
/// berthed hull parks.
fn check_intake(
    id: &str,
    role: &StartRole,
    resolved: &ResolvedShipDesign,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let hull = &role.hull;
    let has_intake = resolved
        .sections
        .iter()
        .any(|section| matches!(section.config.kind, SectionKind::CargoIntake(_)));
    if !has_intake {
        issues.push(LintIssue::error(
            source,
            format!(
                "start role '{id}': hull '{hull}' has no cargo intake section; an open-world \
                 ship jettisons and takes cargo in through one"
            ),
        ));
        return;
    }
    let placed: Vec<RefitPlacedSection<'_>> = resolved
        .sections
        .iter()
        .map(|section| RefitPlacedSection {
            position: section.position,
            rotation: section.rotation,
            config: &section.config,
            working: true,
        })
        .collect();
    if let Some((intake, port)) = intake_in_dock_approach(&placed) {
        issues.push(LintIssue::error(
            source,
            format!(
                "start role '{id}': hull '{hull}' intake '{}' reaches docking port '{}''s \
                 face, where a berthed hull parks",
                resolved.sections[intake].id, resolved.sections[port].id
            ),
        ));
    }
}

/// Refuse a start hull with a section above advancement 0 that is not one of
/// the role's fitted perks: the starting station builds the parts every
/// civilization knows, and a section above 0 is not one of them, so a lost
/// one could never be rebuilt there.
fn check_advancement(
    id: &str,
    role: &StartRole,
    resolved: &ResolvedShipDesign,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let hull = &role.hull;
    let mut seen = HashSet::new();
    for section in &resolved.sections {
        let a = section.config.base.advancement;
        let prototype = &section.config.base.id;
        if a > 0.0
            && !role.fitted_section_perks.contains(prototype)
            && seen.insert(prototype.clone())
        {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': hull '{hull}' section '{prototype}' needs \
                     advancement {a}; a start hull carries advancement-0 parts only"
                ),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::{JobMixType, RoleIconType, ShipInventoryStock};

    use super::*;
    use crate::lint::{
        fixtures::{fixture_recipe, sections, ships},
        LintSeverity,
    };

    /// A goal of the one step `kind`, paying 3,000 cr.
    fn one_step_goal(kind: RoleGoalType) -> RoleGoal {
        RoleGoal {
            title: "A goal".to_string(),
            steps: vec![RoleGoalStep {
                kind,
                reward_cr: 3_000,
            }],
        }
    }

    fn role(hull: &str) -> StartRole {
        StartRole {
            id: "military".into(),
            name: "Military".to_string(),
            icon: RoleIconType::Shield,
            difficulty: StartRoleDifficultyType::Two,
            about: String::new(),
            hull: hull.into(),
            kit: StartKit {
                credits: 0,
                stock: ShipInventoryStock::default(),
            },
            jobs: JobMixType::Trade,
            goal: one_step_goal(RoleGoalType::KillList { hulls: 3 }),
            research_grants: Vec::new(),
            fitted_section_perks: Vec::new(),
            lore: String::new(),
        }
    }

    /// Every open-world ship takes cargo in: a role hull of one plain hull
    /// section, with no intake, is refused by name.
    #[test]
    fn a_start_role_whose_hull_has_no_cargo_intake_is_refused() {
        let found = lint_start_role(
            &role("picket"),
            &ships(&["picket"]),
            &sections(&["hull"]),
            &GameItems::default(),
            &GameResearchTree::default(),
            "test",
        );
        assert!(
            found
                .iter()
                .any(|issue| issue.severity == LintSeverity::Error
                    && issue.message.contains("start role 'military'")
                    && issue.message.contains("'picket' has no cargo intake")),
            "{found:?}"
        );
    }

    /// A grant of a node the tree holds passes without its prerequisite; a
    /// grant of an unknown node, of the root or listed twice is refused by
    /// name.
    #[test]
    fn a_research_grant_of_an_unknown_node_the_root_or_twice_is_refused() {
        use nova_gameplay::prelude::{CraftTierType, ResearchGenerationType, ResearchNodeDesign};
        let node = |id: &str, needs: &[&str]| ResearchNodeDesign {
            id: id.into(),
            name: id.to_string(),
            about: id.to_string(),
            tier: CraftTierType::T1,
            needs: needs.iter().map(|need| (*need).into()).collect(),
            units: 1,
            unit_secs: 1.0,
            packs: Default::default(),
            effects: Vec::new(),
            repeats: false,
            generation: ResearchGenerationType::Always { threshold: 0.0 },
        };
        let tree = GameResearchTree::new([
            node("core", &[]),
            node("electronics", &["core"]),
            node("mining_beam", &["electronics"]),
        ]);
        let grant_errors = |grants: &[&str]| -> Vec<String> {
            let mut role = role("picket");
            role.research_grants = grants.iter().map(|grant| (*grant).into()).collect();
            lint_start_role(
                &role,
                &ships(&["picket"]),
                &sections(&["hull"]),
                &GameItems::default(),
                &tree,
                "test",
            )
            .into_iter()
            .filter(|issue| {
                issue.severity == LintSeverity::Error && issue.message.contains("research grant")
            })
            .map(|issue| issue.message)
            .collect()
        };
        assert_eq!(grant_errors(&[]), Vec::<String>::new());
        assert_eq!(grant_errors(&["mining_beam"]), Vec::<String>::new());
        assert_eq!(
            grant_errors(&["no_such_node", "core", "mining_beam", "mining_beam"]),
            [
                "start role 'military': research grant 'no_such_node' is no known research node",
                "start role 'military': research grant 'core' is the research root, which every \
                 run holds",
                "start role 'military': research grant 'mining_beam' is listed twice",
            ]
        );
    }

    #[test]
    fn a_start_role_naming_an_unknown_hull_is_refused() {
        let role = StartRole {
            id: "industrial".into(),
            name: "Industrial".to_string(),
            icon: RoleIconType::Drill,
            difficulty: StartRoleDifficultyType::One,
            about: String::new(),
            hull: "no_such_hull".into(),
            kit: StartKit {
                credits: 0,
                stock: ShipInventoryStock::default(),
            },
            jobs: JobMixType::Trade,
            goal: one_step_goal(RoleGoalType::KillList { hulls: 3 }),
            research_grants: Vec::new(),
            fitted_section_perks: Vec::new(),
            lore: String::new(),
        };
        let found = lint_start_role(
            &role,
            &KnownShipDesigns::default(),
            &KnownSections::default(),
            &GameItems::default(),
            &GameResearchTree::default(),
            "test",
        );
        assert!(
            found
                .iter()
                .any(|issue| issue.severity == LintSeverity::Error
                    && issue.message.contains("start role 'industrial'")
                    && issue.message.contains("'no_such_hull'")),
            "{found:?}"
        );
    }

    /// A goal with no step, a step of any kind with a zero count and a step
    /// with a zero reward are refused, each named by its step; a count and a
    /// reward above zero pass for every kind.
    #[test]
    fn a_goal_with_no_steps_or_a_zero_count_or_reward_is_refused() {
        let goal_errors = |goal: RoleGoal| -> Vec<String> {
            let mut role = role("picket");
            role.goal = goal;
            lint_start_role(
                &role,
                &ships(&["picket"]),
                &sections(&["hull"]),
                &GameItems::default(),
                &GameResearchTree::default(),
                "test",
            )
            .into_iter()
            .filter(|issue| issue.severity == LintSeverity::Error && issue.message.contains("goal"))
            .map(|issue| issue.message)
            .collect()
        };
        let sound = [
            RoleGoalType::OreDeliveries { jobs: 3 },
            RoleGoalType::Recoveries { jobs: 3 },
            RoleGoalType::CargoRuns { jobs: 3 },
            RoleGoalType::KillList { hulls: 3 },
            RoleGoalType::Patrols { jobs: 3 },
            RoleGoalType::Outlaw { hulls: 3 },
            RoleGoalType::StationsOwned { stations: 1 },
        ];
        for kind in sound {
            assert!(
                goal_errors(one_step_goal(kind.clone())).is_empty(),
                "{kind:?}"
            );
        }
        let zero = [
            (RoleGoalType::OreDeliveries { jobs: 0 }, "0 jobs"),
            (RoleGoalType::Recoveries { jobs: 0 }, "0 jobs"),
            (RoleGoalType::CargoRuns { jobs: 0 }, "0 jobs"),
            (RoleGoalType::KillList { hulls: 0 }, "0 hulls"),
            (RoleGoalType::Patrols { jobs: 0 }, "0 jobs"),
            (RoleGoalType::Outlaw { hulls: 0 }, "0 hulls"),
            (RoleGoalType::StationsOwned { stations: 0 }, "0 stations"),
        ];
        for (kind, text) in zero {
            let mut goal = one_step_goal(RoleGoalType::KillList { hulls: 3 });
            goal.steps.push(RoleGoalStep {
                kind: kind.clone(),
                reward_cr: 10_000,
            });
            let errors = goal_errors(goal);
            assert_eq!(
                errors,
                [format!(
                    "start role 'military': goal step 2 asks for {text}"
                )],
                "{kind:?}"
            );
        }
        let mut unpaid = one_step_goal(RoleGoalType::KillList { hulls: 3 });
        unpaid.steps[0].reward_cr = 0;
        assert_eq!(
            goal_errors(unpaid),
            ["start role 'military': goal step 1 pays a reward_cr of 0"]
        );
        let empty = RoleGoal {
            title: "A goal".to_string(),
            steps: Vec::new(),
        };
        assert_eq!(
            goal_errors(empty),
            ["start role 'military': goal 'A goal' has no step"]
        );
    }

    /// The ship `flagship`, two cubes of the advancement-0.3 hull
    /// `advanced`, over the fixture sections, `advanced` and `spare`, a
    /// second advancement-0.3 hull no design carries.
    fn advanced_flagship() -> (KnownShipDesigns, KnownSections) {
        use bevy::prelude::{default, Quat, Vec3};
        use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig, SectionConfig};

        let mut configs = sections(&["hull"]).catalog().0.clone();
        for id in ["advanced", "spare"] {
            configs.push(SectionConfig {
                base: BaseSectionConfig {
                    id: id.to_string(),
                    build: fixture_recipe(),
                    advancement: 0.3,
                    draw_weight: 1.0,
                    ..default()
                },
                kind: SectionKind::Hull(HullSectionConfig::default()),
            });
        }
        let cube = |id: &str, z: f32| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype("advanced"),
        };
        let design = ShipDesign {
            sections: vec![cube("a", 0.0), cube("b", 1.0)],
            ..default()
        };
        let designs = KnownShipDesigns::from_configs(&[ShipDesignPrototype {
            id: "flagship".into(),
            name: "Flagship".to_string(),
            design,
        }]);
        (designs, KnownSections::from_configs(&configs))
    }

    /// The errors `role` flying the flagship of [`advanced_flagship`] gets
    /// whose message holds `text`.
    fn flagship_errors(role: &StartRole, text: &str) -> Vec<String> {
        let (designs, known_sections) = advanced_flagship();
        lint_start_role(
            role,
            &designs,
            &known_sections,
            &GameItems::default(),
            &GameResearchTree::default(),
            "test",
        )
        .into_iter()
        .filter(|issue| issue.severity == LintSeverity::Error && issue.message.contains(text))
        .map(|issue| issue.message)
        .collect()
    }

    /// The starting station builds advancement-0 parts only: a hull section
    /// above advancement 0 is refused once per prototype, not once per cube.
    #[test]
    fn a_start_role_whose_hull_carries_a_part_above_advancement_zero_is_refused() {
        let errors = flagship_errors(&role("flagship"), "needs advancement 0.3");
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("'advanced'"), "{errors:?}");
    }

    /// A fitted perk lets its own above-0 part onto the start hull; a perk
    /// that is no known section, is listed twice or is not on the hull is
    /// refused by name.
    #[test]
    fn a_fitted_section_perk_allows_its_part_and_names_a_known_hull_section_once() {
        let mut fitted = role("flagship");
        fitted.fitted_section_perks = vec!["advanced".to_string()];
        assert_eq!(
            flagship_errors(&fitted, "needs advancement"),
            Vec::<String>::new()
        );
        assert_eq!(flagship_errors(&fitted, "perk"), Vec::<String>::new());

        fitted.fitted_section_perks = ["no_such_section", "advanced", "advanced", "spare"]
            .map(ToString::to_string)
            .to_vec();
        assert_eq!(
            flagship_errors(&fitted, "perk"),
            [
                "start role 'military': fitted section perk 'no_such_section' is no known \
                 section",
                "start role 'military': fitted section perk 'advanced' is listed twice",
                "start role 'military': fitted section perk 'spare' is not on the starting hull",
            ]
        );
    }
}
