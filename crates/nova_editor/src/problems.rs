//! Live validation of the document: the Problems tab and the Inspector's
//! validity word both read [`Problems`].
//!
//! The lint runs on the lowered document: the range Play would load, on the
//! world the open file states, so a problem here is one the start gate raises
//! when the game loads the file. It is strict, as Package and every load
//! outside the editor are: a ship's one partial overlap is an error here, and
//! the error says only editor Play flies it. Play itself flies every range as
//! a `Void` ([`crate::scenario::sandbox`]), and asks
//! [`ProblemSources::play_blockers`] about that payload, judged as an editor
//! Play launch, before it leaves the editor. The lint runs when the
//! history revision moves, after [`SETTLE_SECS`], and never while a mouse
//! button is held. A frame with no edit costs one comparison.

use std::collections::HashSet;

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_assets::{
    draft::prelude::AssetDraft,
    mod_refs::prelude::{resource_ref_violations, SELF_SCHEME},
};
use nova_gameplay::prelude::{GameItems, GameResearchTree};
use nova_scenario::prelude::*;
use nova_ship::prelude::{GameSections, GameStyles, TargetingSettings};

use crate::{
    asset::{lower_bench, AssetNode, AssetPartType, ItemUseNode, SocketNode},
    asset_index::AssetIndex,
    event::ScriptNodes,
    history::EditHistory,
    node::{
        sections_of, EditContext, NodeId, ObjectNode, ObjectNodes, ScenarioNode, SectionNode,
        SectionNodes, ShipNode,
    },
    project::{package::asset_findings, ModProject, ProjectData},
    scenario::{
        linted_range, lower_fleet, lower_ship, range_scenario, sandbox, ship_design, world_objects,
        world_script, world_settings, LoweredFleet, Range, SessionContent, EDITOR_WORLD,
    },
    station::{short_fault, StationCatalogs},
};

/// How long the document must rest before the lint runs. A burst of typed edits
/// costs one lint.
const SETTLE_SECS: f64 = 0.25;

/// The source a section finding is filed under. The panel shows the message
/// only, so this never reaches the screen.
const LINT_SOURCE: &str = "editor";

/// How bad a problem is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ProblemSeverityType {
    /// The start gate refuses this document.
    Error,
    /// The document runs, and this is almost certainly a mistake.
    Warning,
}

/// One finding about the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Problem {
    /// How bad it is.
    pub(crate) severity: ProblemSeverityType,
    /// What the lint said.
    pub(crate) message: String,
    /// The node the message names. `None` when it names no node, which is a
    /// fact about the message and not an error.
    pub(crate) node: Option<Entity>,
}

/// The findings of the last lint, worst first.
#[derive(Resource, Default)]
pub(crate) struct Problems {
    /// The findings.
    pub(crate) list: Vec<Problem>,
    /// What the last Package found. Kept apart from the document's lint, which
    /// rewrites `list`, and gone with the next edit: the mod has changed.
    project: Vec<Problem>,
    /// The history revision they describe.
    seen: Option<u64>,
    /// When the document last moved, while a lint is owed.
    moved_at: Option<f64>,
}

impl Problems {
    /// Put a project's findings beside the document's.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "only Package reads this, and the web has no Package"
        )
    )]
    pub(crate) fn set_project(&mut self, found: Vec<Problem>) {
        self.project = found;
        self.show_project();
    }

    /// Drop what was found on the last document, and lint the new one next
    /// frame. Its nodes are gone and its revision does not move on a switch.
    pub(crate) fn document_switched(&mut self) {
        self.list.clear();
        self.seen = None;
        self.moved_at = None;
    }

    /// Rebuild the list with the project's findings on it, worst first.
    fn show_project(&mut self) {
        self.list.extend(self.project.iter().cloned());
        self.list.sort_by_key(|problem| problem.severity);
        self.list.dedup();
    }

    /// How many findings are errors and how many are warnings.
    pub(crate) fn counts(&self) -> (usize, usize) {
        let errors = self
            .list
            .iter()
            .filter(|problem| problem.severity == ProblemSeverityType::Error)
            .count();
        (errors, self.list.len() - errors)
    }

    /// The same counts for one node.
    pub(crate) fn counts_of(&self, node: Entity) -> (usize, usize) {
        let named = || self.list.iter().filter(|p| p.node == Some(node));
        let errors = named()
            .filter(|problem| problem.severity == ProblemSeverityType::Error)
            .count();
        (errors, named().count() - errors)
    }
}

/// The node whose id a message names, longest id first, so `rock_12` is not
/// read as `rock_1`.
pub(crate) fn named_node(message: &str, ids: &[(String, Entity)]) -> Option<Entity> {
    let mut ids: Vec<&(String, Entity)> = ids.iter().collect();
    ids.sort_by_key(|(id, _)| std::cmp::Reverse(id.len()));
    ids.into_iter()
        .find(|(id, _)| names_id(message, id))
        .map(|(_, node)| *node)
}

/// Whether `id` stands in `message` as a whole word.
fn names_id(message: &str, id: &str) -> bool {
    let word = |letter: Option<char>| {
        letter.is_some_and(|letter| letter.is_alphanumeric() || letter == '_')
    };
    message.match_indices(id).any(|(at, _)| {
        !word(message[..at].chars().next_back()) && !word(message[at + id.len()..].chars().next())
    })
}

/// Everything the lint reads.
#[derive(SystemParam)]
pub(crate) struct ProblemSources<'w, 's> {
    context: Res<'w, EditContext>,
    q_ships: Query<
        'w,
        's,
        (
            Entity,
            &'static NodeId,
            &'static ShipNode,
            &'static Transform,
        ),
    >,
    q_settings: Query<'w, 's, &'static ScenarioNode>,
    q_objects: ObjectNodes<'w, 's>,
    q_named: Query<
        'w,
        's,
        (Entity, &'static NodeId),
        Or<(
            With<ShipNode>,
            With<ObjectNode>,
            With<SectionNode>,
            With<SocketNode>,
        )>,
    >,
    nodes: SectionNodes<'w, 's>,
    script: ScriptNodes<'w, 's>,
    assets: AssetIndex<'w>,
    project: Option<Res<'w, ModProject>>,
    catalogs: StationCatalogs<'w>,
    targeting: Option<Res<'w, TargetingSettings>>,
    sections: Option<Res<'w, GameSections>>,
    rocks: Option<Res<'w, RockDesigns>>,
    ships: Option<Res<'w, GameShipDesigns>>,
    stations: Option<Res<'w, GameStationDesigns>>,
    research: Option<Res<'w, GameResearchTree>>,
    scenarios: Option<Res<'w, GameScenarios>>,
    items: Option<Res<'w, GameItems>>,
    styles: Option<Res<'w, GameStyles>>,
    nova: Option<Res<'w, nova_gameplay::prelude::GameNovaWorld>>,
    issues: Option<Res<'w, ContentIssues>>,
    bench: Query<'w, 's, &'static AssetNode>,
    item_uses: Query<'w, 's, &'static ItemUseNode>,
    q_sockets: Query<'w, 's, (&'static NodeId, &'static Transform, &'static SocketNode)>,
    q_parts: Query<'w, 's, (Entity, &'static AssetPartType)>,
}

impl ProblemSources<'_, '_> {
    /// What the project holds, with the bench's item as it stands right now.
    fn live_data(&self, project: &ModProject) -> Option<(ProjectData, Entity)> {
        let root = self.context.scenario()?;
        let open = project.data.open_bench()?;
        let mut data = project.data.as_ref().clone();
        if let Ok(held) = self.item_uses.get(root) {
            data.replace_item_use(&open.id, held.0.clone());
        } else {
            let node = self.bench.get(root).ok()?;
            data.replace_item(&open.id, lower_bench(node, self.q_sockets.iter()));
        }
        Some((data, root))
    }

    /// Lint the item on the bench. A bench's root is no scenario to lint.
    fn bench_lint(&self) -> Option<Vec<Problem>> {
        let project = self.project.as_deref()?;
        let (data, root) = self.live_data(project)?;
        let own = project.id.as_deref().unwrap_or(&project.namespace);
        let ids: Vec<(String, Entity)> = self
            .q_named
            .iter()
            .map(|(node, id)| (id.0.clone(), node))
            .collect();
        let mesh = self
            .q_parts
            .iter()
            .find(|(_, part)| **part == AssetPartType::Mesh)
            .map(|(node, _)| node);
        let place = |message: &str| {
            let about_mesh = message.contains("mesh ") || message.contains(SELF_SCHEME);
            about_mesh
                .then_some(mesh)
                .flatten()
                .or_else(|| named_node(message, &ids))
                .or(Some(root))
        };
        let mut found = asset_findings(own, &data, &self.assets);
        for problem in &mut found {
            problem.node = place(&problem.message);
        }
        found.extend(
            self.ref_faults(project, &data)
                .into_iter()
                .map(|message| Problem {
                    severity: ProblemSeverityType::Error,
                    node: place(&message),
                    message,
                }),
        );
        found.sort_by_key(|problem| problem.severity);
        found.dedup();
        Some(found)
    }

    /// The refs in `data` the merge gate would refuse, and the dependencies it
    /// could not find.
    fn ref_faults(&self, project: &ModProject, data: &ProjectData) -> Vec<String> {
        let mut faults = self.assets.scoped(|scope| {
            data.items()
                .flat_map(|item| resource_ref_violations(item, scope))
                .collect::<Vec<_>>()
        });
        for dep in &project.data.meta.dependencies {
            if !self.assets.has_bundle(dep) {
                faults.push(format!("dependency {dep} is not loaded"));
            }
        }
        faults
    }

    /// Lint the ship of a ship's document as a design: its sections and their
    /// links, the station faults Play would refuse, and what the merge gate
    /// would refuse in the mod. A ship's document is no scenario, so nothing a
    /// scenario owes (a player, a world, a script) is asked of it.
    fn ship_lint(&self) -> Option<Vec<Problem>> {
        let project = self.project.as_deref()?;
        let open = project.data.open.as_ref()?;
        if !crate::project::ship::is_ship_kind(open.kind) {
            return None;
        }
        let ids: Vec<(String, Entity)> = self
            .q_named
            .iter()
            .map(|(node, id)| (id.0.clone(), node))
            .collect();
        let fleet = lower_fleet(&self.q_ships, &self.nodes);
        let mut found = Vec::new();
        for (name, faults) in self.catalogs.refused(&fleet) {
            for fault in faults {
                let message = format!("{name} cannot be a station: {}", short_fault(&fault));
                found.push(Problem {
                    severity: ProblemSeverityType::Error,
                    node: named_node(&message, &ids).or_else(|| self.ship_named(&name)),
                    message,
                });
            }
        }
        let no_sections = GameSections::default();
        let sections = self.sections.as_deref().unwrap_or(&no_sections);
        let known_sections = KnownSections::from_configs(&sections.0);
        let no_items = GameItems::default();
        let issues: Vec<LintIssue> = self
            .q_ships
            .iter()
            .flat_map(|(ship, id, node, _)| {
                let lowered = lower_ship(ship, id, node, Transform::IDENTITY, &self.nodes);
                let design = ShipDesignPrototype {
                    id: open.id.as_str().into(),
                    name: node.name.clone(),
                    design: ship_design(&lowered),
                };
                lint_ship_design_config(
                    &design,
                    &known_sections,
                    self.items.as_deref().unwrap_or(&no_items),
                    LINT_SOURCE,
                )
            })
            .collect();
        for issue in issues {
            found.push(Problem {
                severity: match issue.severity {
                    LintSeverity::Error => ProblemSeverityType::Error,
                    LintSeverity::Warn => ProblemSeverityType::Warning,
                },
                node: named_node(&issue.message, &ids),
                message: issue.message,
            });
        }
        let own = project.id.as_deref().unwrap_or(&project.namespace);
        found.extend(asset_findings(own, &project.data, &self.assets));
        found.extend(
            self.ref_faults(project, &project.data)
                .into_iter()
                .map(|message| Problem {
                    severity: ProblemSeverityType::Error,
                    message,
                    node: None,
                }),
        );
        found.sort_by_key(|problem| problem.severity);
        found.dedup();
        Some(found)
    }

    /// The document lowered as `range`, refs resolved: the payload the start
    /// gate reads.
    fn range(&self, range: Range<'_>, fleet: &LoweredFleet) -> ScenarioConfig {
        let targeting = self.targeting.as_deref().cloned().unwrap_or_default();
        self.assets.resolved(self.catalogs.with_stock(|stock| {
            range_scenario(
                &world_settings(&self.context, &self.q_settings),
                range,
                world_objects(&self.context, &self.q_objects, self.sections.as_deref()),
                fleet,
                world_script(&self.context, &self.script, self.rocks.as_deref()),
                &targeting,
                stock,
            )
        }))
    }

    /// The scenario lint over `scenario`, with the catalogs the start gate
    /// reads plus `session`, which Play registers before it loads.
    fn scenario_issues(
        &self,
        scenario: &ScenarioConfig,
        admission: HullAdmissionType,
        fleet: &LoweredFleet,
        session: &SessionContent,
    ) -> Vec<LintIssue> {
        let no_sections = GameSections::default();
        let sections = self.sections.as_deref().unwrap_or(&no_sections);
        let known_sections = KnownSections::from_configs(&sections.0);
        let known_ships = KnownShipDesigns::from_configs(
            self.ships
                .as_deref()
                .map_or(&[][..], |registry| &registry.0)
                .iter()
                .chain(&session.ships),
        );
        // Play registers a marked hull's station design for the session, so the
        // lint has to see those designs or it reports every station as unknown.
        let designs: Vec<StationDesignPrototype> = self
            .catalogs
            .designs(fleet)
            .into_iter()
            .map(|(design, _)| design)
            .collect();
        let no_research = GameResearchTree::default();
        let known_stations = KnownStationDesigns::from_configs(
            self.stations
                .as_deref()
                .map_or(&[][..], |registry| &registry.0)
                .iter()
                .chain(&designs),
            self.research.as_deref().unwrap_or(&no_research),
        );
        let mut known_scenarios: HashSet<String> = self
            .scenarios
            .as_deref()
            .map(|registry| registry.0.keys().cloned().collect())
            .unwrap_or_default();
        known_scenarios.extend(session.scenarios.iter().map(|held| held.id.clone()));
        known_scenarios.insert(scenario.id.clone());
        let no_items = GameItems::default();
        let no_styles = GameStyles::default();
        lint_scenario_for_launch(
            scenario,
            admission,
            &known_sections,
            &known_ships,
            &known_stations,
            &known_scenarios,
            self.items.as_deref().unwrap_or(&no_items),
            self.styles.as_deref().unwrap_or(&no_styles),
            &self
                .nova
                .as_deref()
                .map(|nova| KnownAsteroidDesigns::from_world(&nova.0))
                .unwrap_or_default(),
        )
    }

    /// What the start gate would refuse in the range Play actually flies: the
    /// [`sandbox`] `Void`, with the content Play registers for its session.
    ///
    /// Not the Problems tab's question. The tab holds each block against the
    /// world the open FILE states, and a file the game loads cleanly can still
    /// hold a block a `Void` cannot serve; that is a refusal of this preview,
    /// not a fault in the file. Asked before the hand-off so a refusal costs
    /// the builder nothing: the start gate's own refusal comes after the
    /// editor has been left. The gate keeps its check
    /// (`nova_scenario`'s `start_errors`); this one reads the same payload,
    /// judged for the same [`HullAdmissionType::EditorPlay`] launch.
    pub(crate) fn play_blockers(&self) -> Vec<String> {
        let fleet = lower_fleet(&self.q_ships, &self.nodes);
        let scenario = self.range(sandbox(), &fleet);
        let session = self
            .project
            .as_deref()
            .map(|project| SessionContent::of(project, &self.assets))
            .unwrap_or_default();
        let mut blockers: Vec<String> = self
            .issues
            .as_deref()
            .map(|issues| {
                issues
                    .errors(&scenario.id)
                    .into_iter()
                    .map(|issue| issue.message.clone())
                    .collect()
            })
            .unwrap_or_default();
        blockers.extend(
            self.scenario_issues(&scenario, HullAdmissionType::EditorPlay, &fleet, &session)
                .into_iter()
                .filter(|issue| issue.severity == LintSeverity::Error)
                .map(|issue| issue.message),
        );
        let mut seen = HashSet::new();
        blockers.retain(|message| seen.insert(message.clone()));
        blockers
    }

    /// Lint the document as it stands.
    fn lint(&self) -> Vec<Problem> {
        if let Some(found) = self.bench_lint().or_else(|| self.ship_lint()) {
            return found;
        }
        let fleet = lower_fleet(&self.q_ships, &self.nodes);
        // The world is the open file's: no node holds it. A document that no
        // file stands behind is on the editor's void, as a new scenario is.
        let world = self
            .project
            .as_deref()
            .and_then(|project| project.data.scenario(project.data.open_scenario()?))
            .map_or(&*EDITOR_WORLD, |held| &held.world);
        let scenario = self.range(linted_range(world), &fleet);
        let ids: Vec<(String, Entity)> = self
            .q_named
            .iter()
            .map(|(node, id)| (id.0.clone(), node))
            .collect();
        let mut found = Vec::new();

        // A block the file cannot spell: lowering would drop it, so the lint
        // below never sees it. Said here, with the block that holds the gap.
        if let Some(open) = self.context.scenario() {
            for (node, message) in self.script.gaps(open) {
                found.push(Problem {
                    severity: ProblemSeverityType::Error,
                    message,
                    node: Some(node),
                });
            }
        }

        // Faults Play refuses before the lint ever sees the hull.
        for (name, faults) in self.catalogs.refused(&fleet) {
            for fault in faults {
                let message = format!("{name} cannot be a station: {}", short_fault(&fault));
                found.push(Problem {
                    severity: ProblemSeverityType::Error,
                    node: named_node(&message, &ids).or_else(|| self.ship_named(&name)),
                    message,
                });
            }
        }

        // The file's diagnostics are the strict ones Package and a load apply;
        // a hull only editor Play may fly is an error here that says so.
        let issues = self.scenario_issues(
            &scenario,
            HullAdmissionType::Strict,
            &fleet,
            &SessionContent::default(),
        );

        // Each prototype once, however many hulls carry it.
        let mut linted = HashSet::new();
        let section_issues: Vec<LintIssue> = self
            .q_ships
            .iter()
            .flat_map(|(ship, ..)| sections_of(ship, &self.nodes))
            .filter_map(|(_, _, section, _)| section.resolve(self.sections.as_deref()))
            .filter(|config| linted.insert(config.base.id.clone()))
            .flat_map(|config| lint_section_config(config, LINT_SOURCE))
            .collect();
        for issue in issues.into_iter().chain(section_issues) {
            found.push(Problem {
                severity: match issue.severity {
                    LintSeverity::Error => ProblemSeverityType::Error,
                    LintSeverity::Warn => ProblemSeverityType::Warning,
                },
                node: named_node(&issue.message, &ids).or_else(|| {
                    let open = self.context.scenario()?;
                    self.script.located(open, &issue.message)
                }),
                message: issue.message,
            });
        }
        found.extend(self.project_faults(&scenario));
        found.sort_by_key(|problem| problem.severity);
        found.dedup();
        found
    }

    /// What in the project the merge gate would refuse, with the live document
    /// standing in for what the project holds of the open scenario. Each of
    /// these stops Play as well, because a refusal after saving is too late.
    fn project_faults(&self, live: &ScenarioConfig) -> Vec<Problem> {
        let Some(project) = self.project.as_deref() else {
            return vec![];
        };
        let mut data = project.data.as_ref().clone();
        if let Some(open) = project.data.open_scenario() {
            data.replace_item(open, AssetDraft::Scenario(live.clone()));
        }
        let own = project.id.as_deref().unwrap_or(&project.namespace);
        let mut found = asset_findings(own, &data, &self.assets);
        found.extend(
            self.ref_faults(project, &data)
                .into_iter()
                .map(|message| Problem {
                    severity: ProblemSeverityType::Error,
                    message,
                    node: None,
                }),
        );
        found
    }

    /// The ship a station fault names by its display name.
    fn ship_named(&self, name: &str) -> Option<Entity> {
        self.q_ships
            .iter()
            .find(|(_, _, ship, _)| ship.name == name)
            .map(|(ship, ..)| ship)
    }
}

/// Run the lint once the document has settled.
pub(crate) fn sync_problems(
    time: Res<Time<Real>>,
    history: Res<EditHistory>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    mut problems: ResMut<Problems>,
    sources: ProblemSources,
) {
    let revision = history.revision();
    let now = time.elapsed_secs_f64();
    if problems.seen.is_none() {
        problems.list = sources.lint();
        problems.show_project();
        problems.seen = revision.or(Some(0));
        return;
    }
    if revision.is_none() || revision == problems.seen {
        problems.moved_at = None;
        return;
    }
    let moved_at = *problems.moved_at.get_or_insert(now);
    let held = buttons.is_some_and(|buttons| buttons.get_pressed().next().is_some());
    if held || now - moved_at < SETTLE_SECS {
        return;
    }
    problems.project.clear();
    problems.list = sources.lint();
    problems.seen = revision;
    problems.moved_at = None;
}

/// Forget the last lint, so a new visit to the editor runs one at once.
pub(crate) fn reset_problems(mut problems: ResMut<Problems>) {
    *problems = Problems::default();
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    use nova_lang::prelude::parse_nova;

    use super::{named_node, Problem, ProblemSeverityType, ProblemSources, Problems};
    use crate::{
        history::mark_document_switched,
        project::{
            tests::{data, open, project_app},
            verbs::lower_open_document,
            ContentFile, ModProject, OpenAsset,
        },
    };

    /// The scenario id the job fixture writes.
    const JOBS: &str = "jobs/run";

    /// Open a hand-written scenario that hears a hand-in, posts a job and
    /// spawns the start role, on the world `world_line` states.
    fn open_a_job_scenario(app: &mut App, world_line: &str) {
        let source = format!(
            r#"scenario {JOBS} {{
  name = "Jobs"
  description = "A bonus on a hand-in."
  cubemap = "base/textures/cubemap.png"
  {world_line}
  on OnStart once start {{
    spawn_start_role(())
  }}
  on OnResume once resume {{
    spawn_start_role(())
  }}
  on OnJobHandedIn {{
    grant_credits(ship = "$other_id", amount = 50)
  }}
  on OnDocked once first_dock {{
    post_job(station = "$id", key = "ore_run", item = "base/IronOre", count = 4, reward_cr = 250)
  }}
}}
"#
        );
        let parsed = parse_nova(&source).expect("the scenario parses");
        let lifted = nova_assets::lift_nova_file(&parsed);
        assert!(
            lifted.kept.is_empty(),
            "the scenario lifts: {:?}",
            lifted.kept
        );
        let items = lifted.content;
        let held = app.world().resource::<ModProject>();
        let mut project = ModProject {
            data: Arc::clone(&held.data),
            on_disk: None,
            id: None,
            namespace: held.namespace.clone(),
            bundle: held.bundle.clone(),
            seed: None,
        };
        let data = project.edit();
        data.files.push(ContentFile {
            path: "jobs.nova".to_string(),
            items: items.into_iter().map(Arc::new).collect(),
            kept: Default::default(),
        });
        data.open = Some(OpenAsset::scenario(JOBS));
        open(app, project);
    }

    /// The findings on the open document that speak about its world, errors
    /// and warnings alike.
    fn world_findings(app: &mut App) -> Vec<Problem> {
        app.world_mut()
            .run_system_once(|sources: ProblemSources| sources.lint())
            .expect("the lint runs")
            .into_iter()
            .filter(|problem| {
                problem.message.contains("world") || problem.message.contains("Generated")
            })
            .collect()
    }

    /// The Problems tab reads the world the open file states. A file on a
    /// session-seeded generated world may hear a job, post one, spawn the
    /// start role and answer a Load.
    #[test]
    fn a_generated_world_file_may_use_the_job_blocks() {
        let mut app = project_app();
        open_a_job_scenario(
            &mut app,
            "world = generated(seed = none, bounds = none, extent = unbounded)",
        );

        assert_eq!(world_findings(&mut app), Vec::<Problem>::new());
    }

    /// Play flies every range as a `Void`. A generated-world file whose job
    /// blocks the file's world serves is clean on the tab, and Play refuses it
    /// before it leaves the editor, with the document still open.
    #[test]
    fn play_refuses_what_its_void_preview_cannot_serve_before_leaving_the_editor() {
        use bevy::ui_widgets::Activate;

        use crate::{
            config::EditorStatus, node::EditContext, placement::continue_to_simulation,
            ExampleStates,
        };

        let mut app = project_app();
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<ExampleStates>();
        app.add_observer(continue_to_simulation);
        open_a_job_scenario(
            &mut app,
            "world = generated(seed = none, bounds = none, extent = unbounded)",
        );
        assert_eq!(world_findings(&mut app), Vec::<Problem>::new());

        let blockers = app
            .world_mut()
            .run_system_once(|sources: ProblemSources| sources.play_blockers())
            .expect("the preflight runs");
        for block in ["`OnJobHandedIn`", "`PostJob`", "SpawnStartRole"] {
            assert!(
                blockers.iter().any(|message| message.starts_with(block)),
                "{block}: {blockers:#?}"
            );
        }

        let button = app.world_mut().spawn_empty().id();
        app.world_mut().trigger(Activate { entity: button });
        app.update();

        assert!(
            !matches!(
                app.world().resource::<NextState<ExampleStates>>(),
                NextState::Pending(ExampleStates::Scenario)
            ),
            "a refused Play does not hand off"
        );
        let line = app
            .world()
            .resource::<EditorStatus>()
            .line()
            .map(|(line, _)| line.to_string());
        assert!(
            line.as_deref()
                .is_some_and(|line| line.starts_with("Play's void preview cannot start: ")),
            "{line:?}"
        );
        assert!(app.world().resource::<EditContext>().scenario().is_some());
        assert_eq!(
            app.world()
                .resource::<ModProject>()
                .data
                .open
                .as_ref()
                .map(|open| open.id.as_str()),
            Some(JOBS),
            "the document stays open"
        );
    }

    /// A ship with one partial overlap - a 1.4-cell pod reaching 0.2 cells
    /// into `arm` - is an error on the tab, because Package and every load
    /// outside the editor refuse it, and the error says editor Play flies it.
    /// Play's own preflight, judged as an editor Play launch, does not block
    /// on it.
    #[test]
    fn the_tab_holds_a_play_only_overlap_as_an_error_play_does_not_block_on() {
        use nova_ship::prelude::{
            unit_cube_link_points, BaseSectionConfig, GameSections, HullSectionConfig, LinkPoint,
            SectionCollider, SectionConfig, SectionKind,
        };

        use crate::node::{
            insert_ship_node, spawn_section_node, EditContext, NextChildOrdinal, NodeId,
            ShipDriver, ShipNode,
        };

        let mut app = project_app();
        open_a_job_scenario(
            &mut app,
            "world = generated(seed = none, bounds = none, extent = unbounded)",
        );
        let prototype = |id: &str, size: Vec3, link_points: Vec<LinkPoint>| SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                collider: Some(SectionCollider::Cuboid { size }),
                link_points,
                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let cube = prototype("cube", Vec3::ONE, unit_cube_link_points());
        let pod = prototype(
            "pod",
            Vec3::new(1.0, 1.0, 1.4),
            vec![LinkPoint {
                id: "negative_x".to_string(),
                position: Vec3::NEG_X * 0.5,
                normal: Vec3::NEG_X,
            }],
        );
        app.insert_resource(GameSections(vec![cube.clone(), pod.clone()]));
        let scenario = app.world().resource::<EditContext>().path[0];
        app.world_mut()
            .run_system_once(
                move |mut commands: Commands, mut ordinals: Query<&mut NextChildOrdinal>| {
                    let ship = insert_ship_node(
                        &mut commands,
                        scenario,
                        NodeId("pod_ship".to_string()),
                        ShipNode {
                            driver: ShipDriver::Ai,
                            ..default()
                        },
                        Transform::from_xyz(40.0, 0.0, 0.0),
                    );
                    for (config, at) in [
                        (&cube, Vec3::ZERO),
                        (&cube, Vec3::Z),
                        (&pod, Vec3::X),
                        (&cube, Vec3::new(1.0, 0.0, 1.0)),
                    ] {
                        spawn_section_node(
                            &mut commands,
                            &mut ordinals,
                            ship,
                            config,
                            Transform::from_translation(at),
                            vec![],
                        );
                    }
                },
            )
            .expect("the ship is built");

        let overlap = |message: &str| message.contains("overlap (collider boxes interpenetrate");
        let tab: Vec<Problem> = app
            .world_mut()
            .run_system_once(|sources: ProblemSources| sources.lint())
            .expect("the lint runs")
            .into_iter()
            .filter(|problem| overlap(&problem.message))
            .collect();
        assert_eq!(tab.len(), 1, "{tab:#?}");
        assert_eq!(tab[0].severity, ProblemSeverityType::Error);
        assert!(
            tab[0]
                .message
                .contains("only Mod Editor Play flies one partial overlap"),
            "{tab:#?}"
        );

        let blockers = app
            .world_mut()
            .run_system_once(|sources: ProblemSources| sources.play_blockers())
            .expect("the preflight runs");
        assert!(
            !blockers.iter().any(|message| overlap(message)),
            "{blockers:#?}"
        );
    }

    /// The same blocks with no generated world could never run, and the tab
    /// says so for each.
    #[test]
    fn a_void_file_that_uses_the_job_blocks_shows_each_as_an_error() {
        let mut app = project_app();
        open_a_job_scenario(&mut app, "world = void(interface = [map, hull, inventory])");

        let found = world_findings(&mut app);

        for block in ["`OnJobHandedIn`", "`PostJob`", "SpawnStartRole"] {
            assert!(
                found.iter().any(|problem| {
                    problem.severity == ProblemSeverityType::Error
                        && problem.message.starts_with(block)
                }),
                "{block}: {found:#?}"
            );
        }
    }

    /// The document has no node for the world, so a lowering has to keep the
    /// one the file states.
    #[test]
    fn a_lowering_keeps_the_world_of_the_file() {
        let mut app = project_app();
        open_a_job_scenario(
            &mut app,
            "world = generated(seed = none, bounds = none, extent = unbounded)",
        );
        let root = app
            .world()
            .resource::<crate::node::EditContext>()
            .scenario()
            .expect("it opened");
        app.world_mut()
            .get_mut::<crate::node::ScenarioNode>(root)
            .expect("the root holds the settings")
            .description = "One edit".to_string();

        lower_open_document(app.world_mut());

        let held = data(&app);
        let scenario = held.scenario(JOBS).expect("the scenario stands");
        assert_eq!(scenario.description, "One edit");
        assert!(scenario.world.needs_session(), "{:?}", scenario.world);
    }

    /// A row left over from the asset before the switch names a node that is
    /// gone, and a finding the new asset does not have.
    #[test]
    fn a_switched_document_drops_the_findings_of_the_last() {
        let mut world = World::new();
        let gone = world.spawn_empty().id();
        world.despawn(gone);
        world.insert_resource(Problems {
            list: vec![Problem {
                severity: ProblemSeverityType::Error,
                message: "the other asset's fault".to_string(),
                node: Some(gone),
            }],
            seen: Some(4),
            ..default()
        });

        mark_document_switched(&mut world);

        let problems = world.resource::<Problems>();
        assert!(problems.list.is_empty());
        assert_eq!(problems.seen, None, "the next frame lints the new asset");
    }

    #[test]
    fn a_message_names_the_longest_matching_id() {
        let mut world = World::new();
        let (short, long) = (world.spawn_empty().id(), world.spawn_empty().id());
        let ids = [("rock_1".to_string(), short), ("rock_12".to_string(), long)];
        assert_eq!(named_node("object 'rock_12' overlaps", &ids), Some(long));
        assert_eq!(named_node("object 'rock_1' overlaps", &ids), Some(short));
    }

    #[test]
    fn an_id_inside_a_longer_word_is_not_a_mention() {
        let mut world = World::new();
        let node = world.spawn_empty().id();
        let ids = [("rock".to_string(), node)];
        assert_eq!(named_node("the bedrock_field is empty", &ids), None);
    }
}
