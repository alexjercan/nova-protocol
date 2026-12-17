//! Reference checks over one start role: its hull resolves, carries a cargo
//! intake clear of its docking ports, its kit fits, its goal has at least one
//! step, each with a count and a reward above zero, and each research grant
//! names a known node other than the root, once.

use std::collections::HashSet;

use nova_gameplay::prelude::{
    CargoDesign, GameItems, GameResearchTree, JobDesignId, ResearchNodeDesignId,
};
use nova_ship::prelude::{intake_in_dock_approach, GameStyles, RefitPlacedSection, SectionKind};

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
/// - the kit's `stock` names an item `items` does not hold, or weighs more
///   than the hull's hold;
/// - the goal has no step: there is nothing to hand in;
/// - a goal step asks for a zero count: it would read met before any work;
/// - a goal step names an unknown job definition;
/// - a goal step's id is blank or not a local name, or two steps share
///   one: a save records a paid step by it;
/// - a research grant names a node `research` does not hold, names its
///   root, which every run holds done, or is listed twice.
pub fn lint_start_role(
    role: &StartRole,
    designs: &KnownShipDesigns,
    sections: &KnownSections,
    items: &GameItems,
    styles: &GameStyles,
    research: &GameResearchTree,
    source: &str,
    known_job: impl Fn(&JobDesignId) -> bool,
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
    if styles.get_style(&role.style).is_none() {
        issues.push(LintIssue::error(
            source,
            format!(
                "start role '{id}': style '{}' is no known style",
                role.style
            ),
        ));
    }
    check_stock(
        "start role",
        id,
        &role.kit.stock,
        capacity_g,
        items,
        source,
        &mut issues,
    );
    if let Some(cargo) = &role.cargo {
        check_cargo_table(id, cargo, capacity_g, items, source, &mut issues);
    }
    check_goal(id, &role.goal, source, &mut issues, known_job);
    check_grants(id, &role.research_grants, research, source, &mut issues);
    issues
}

fn check_cargo_table(
    id: &str,
    cargo: &CargoDesign,
    capacity_g: Option<u32>,
    items: &GameItems,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let mut guaranteed_mass_g = 0u64;
    let mut max_weighted_mass_g = 0u64;
    for entry in &cargo.items {
        let Some(item) = items.get(&entry.item) else {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': cargo names unknown item '{}'",
                    entry.item
                ),
            ));
            continue;
        };
        if entry.qty.0 > entry.qty.1 || entry.qty.1 == 0 {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': cargo item '{}' has invalid quantity bounds {:?}",
                    entry.item, entry.qty
                ),
            ));
        }
        if entry.weight == Some(0) {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': cargo item '{}' has zero weight",
                    entry.item
                ),
            ));
        }
        let mass = u64::from(item.mass_g).saturating_mul(u64::from(entry.qty.1));
        if entry.weight.is_some() {
            max_weighted_mass_g = max_weighted_mass_g.max(mass);
        } else {
            guaranteed_mass_g = guaranteed_mass_g.saturating_add(mass);
        }
    }
    if cargo.credits.is_some_and(|(lo, hi)| lo > hi) {
        issues.push(LintIssue::error(
            source,
            format!("start role '{id}': cargo has invalid credit bounds"),
        ));
    }
    if let Some(capacity_g) = capacity_g {
        let worst_mass = guaranteed_mass_g
            .saturating_add(max_weighted_mass_g.saturating_mul(u64::from(cargo.rolls)));
        if worst_mass > u64::from(capacity_g) {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': cargo ({worst_mass} g) exceeds hull capacity ({capacity_g} g)"
                ),
            ));
        }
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
    let mut seen = HashSet::new();
    for grant in grants {
        let fault = if !research.contains(grant) {
            "is no known research node"
        } else if research.starting_nodes().any(|root| &root.id == grant) {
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

fn check_goal(
    id: &str,
    goal: &RoleGoal,
    source: &str,
    issues: &mut Vec<LintIssue>,
    known_job: impl Fn(&JobDesignId) -> bool,
) {
    if goal.steps.is_empty() {
        issues.push(LintIssue::error(
            source,
            format!("start role '{id}': goal '{}' has no step", goal.title),
        ));
    }
    let mut ids = std::collections::BTreeSet::new();
    for (index, step) in goal.steps.iter().enumerate() {
        let number = index + 1;
        if !super::is_local_id(step.id.as_str()) {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': goal step {number} has the id '{}'; a step id is a local name",
                    step.id
                ),
            ));
        } else if !ids.insert(&step.id) {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': goal step id '{}' is listed twice",
                    step.id
                ),
            ));
        }
        if step.count == 0 {
            issues.push(LintIssue::error(
                source,
                format!("start role '{id}': goal step {number} asks for 0"),
            ));
        }
        if !known_job(&step.job) {
            issues.push(LintIssue::error(
                source,
                format!(
                    "start role '{id}': goal step {number} names unknown job '{}'",
                    step.job
                ),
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

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::{RoleIconType, ShipInventoryStock};

    use super::*;
    use crate::lint::{
        fixtures::{sections, ships},
        LintSeverity,
    };

    fn one_step_goal(count: u32) -> RoleGoal {
        RoleGoal {
            title: "A goal".into(),
            steps: vec![RoleGoalStep {
                id: "bounties".into(),
                job: "test/bounty".into(),
                count,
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
            style: "test/style".to_string(),
            kit: StartKit {
                credits: 0,
                stock: ShipInventoryStock::default(),
            },
            cargo: None,
            goal: one_step_goal(3),
            research_grants: Vec::new(),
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
            &GameStyles::default(),
            &GameResearchTree::default(),
            "test",
            |job| job.as_str() == "test/bounty",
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
        use nova_gameplay::prelude::{ItemDesignId, ResearchCostLine, ResearchNodeDesign};
        let node = |id: &str, needs: &[&str]| ResearchNodeDesign {
            id: id.into(),
            name: id.to_string(),
            about: id.to_string(),
            needs: needs.iter().map(|need| (*need).into()).collect(),
            costs: if needs.is_empty() {
                Vec::new()
            } else {
                vec![ResearchCostLine {
                    item: ItemDesignId::from("base/pack"),
                    count: 1,
                    duration_secs: 1.0,
                }]
            },
            effects: Vec::new(),
            repeats: false,
            repeat_scale: None,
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
                &GameStyles::default(),
                &tree,
                "test",
                |job| job.as_str() == "test/bounty",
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
            style: "test/style".to_string(),
            kit: StartKit {
                credits: 0,
                stock: ShipInventoryStock::default(),
            },
            cargo: None,
            goal: one_step_goal(3),
            research_grants: Vec::new(),
            lore: String::new(),
        };
        let found = lint_start_role(
            &role,
            &KnownShipDesigns::default(),
            &KnownSections::default(),
            &GameItems::default(),
            &GameStyles::default(),
            &GameResearchTree::default(),
            "test",
            |job| job.as_str() == "test/bounty",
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

    #[test]
    fn charter_steps_require_known_jobs_and_positive_counts() {
        let mut issues = Vec::new();
        check_goal("military", &one_step_goal(3), "test", &mut issues, |job| {
            job.as_str() == "test/bounty"
        });
        assert!(issues.is_empty());
        check_goal("military", &one_step_goal(0), "test", &mut issues, |_| {
            false
        });
        assert_eq!(issues.len(), 2);
        assert!(issues[0].message.contains("asks for 0"));
        assert!(issues[1].message.contains("unknown job 'test/bounty'"));
    }

    /// A save records a paid step by its id, so a goal refuses a step id
    /// that two steps share, or one that is blank or not a local name.
    #[test]
    fn charter_step_ids_are_unique_local_names() {
        for (ids, expected) in [
            (
                ["bounties", "bounties"],
                "goal step id 'bounties' is listed twice",
            ),
            (["bounties", ""], "goal step 2 has the id ''"),
            (
                ["bounties", "test/station"],
                "goal step 2 has the id 'test/station'",
            ),
        ] {
            let mut goal = one_step_goal(3);
            goal.steps = ids
                .iter()
                .map(|id| RoleGoalStep {
                    id: (*id).into(),
                    job: "test/bounty".into(),
                    count: 1,
                })
                .collect();
            let mut issues = Vec::new();
            check_goal("military", &goal, "test", &mut issues, |_| true);
            assert_eq!(issues.len(), 1, "{ids:?}: {issues:?}");
            assert!(issues[0].message.contains(expected), "{issues:?}");
        }
    }
}
