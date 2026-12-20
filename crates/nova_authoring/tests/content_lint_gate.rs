//! The CI half of the content lint: the same tree walk the `content` CLI's
//! `lint` subcommand runs, asserted clean of Error-level issues. Warns are
//! printed but do not fail - they are authoring smells, not broken references.
//! See `nova_scenario::lint` for the check list and `cargo run content lint`
//! for the author CLI.

use nova_scenario::prelude::LintSeverity;

#[test]
fn repo_content_tree_has_no_lint_errors() {
    let issues = nova_authoring::lint_walk::lint_content_tree();
    let mut errors = Vec::new();
    for (bundle, issue) in &issues {
        match issue.severity {
            LintSeverity::Error => errors.push(format!(
                "[{bundle}] scenario '{}': {}",
                issue.scenario, issue.message
            )),
            LintSeverity::Warn => println!(
                "WARN [{bundle}] scenario '{}': {}",
                issue.scenario, issue.message
            ),
        }
    }
    assert!(
        errors.is_empty(),
        "content lint errors (fix the content or the lint):\n{}",
        errors.join("\n")
    );
}

/// `--target` mode scopes the report to exactly one bundle: an in-repo id
/// resolves and reports only its own findings. An EXTERNAL mod directory - the
/// mod-developer case, a tree this repository has never seen - sees the base
/// section catalog (a base prototype passes) while a bad prototype still flags,
/// attributed to the target's dir-name id.
#[test]
fn target_mode_lints_one_mod_in_repo_or_external() {
    // In-repo by id: target mode scopes to exactly that bundle, error-free.
    let dir = nova_authoring::lint_walk::resolve_target("example").expect("example resolves");
    let report = nova_authoring::lint_walk::collect_target(&dir);
    assert_eq!(
        report.error_count(),
        0,
        "the example mod ships error-clean: {:?}",
        report.findings
    );
    assert!(
        report.findings.iter().all(|f| f.bundle == "example")
            && report.acked.iter().all(|a| a.bundle == "example"),
        "target mode scopes findings and acks to the target: {report:?}"
    );

    // External path: a temp mod using a real base prototype AND a bogus one.
    let external = tempfile::tempdir().expect("tempdir");
    let dir = external.path().join("my-mod");
    write_mod(
        &dir,
        r#"scenario my_mod/my_scenario {
  name = "My Scenario"
  description = "external lint fixture"
  role = chapter
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [map, hull, inventory])
  on OnStart {
    spawn_scenario_object(
      base = { id = "ship", name = "Ship", position = (0, 0, 0), rotation = (0, 0, 0, 1) },
      kind = spaceship(
        design = inline(
          sections = [
            {
              id = "a",
              position = (0, 0, 0),
              rotation = (0, 0, 0, 1),
              source = prototype(id = "base/basic_controller_section"),
            },
            {
              id = "b",
              position = (0, 0, 1),
              rotation = (0, 0, 0, 1),
              source = prototype(id = "imaginary_hull"),
            },
          ],
          voice = { warn_hull_fraction = 0.3 },
        ),
        controller = ai(),
        initial_velocity = (0, 0, 0),
        inventory = {},
        lootable = false,
        credits = 0,
      ),
    )
  }
}
"#,
        None,
    );

    let issues = nova_authoring::lint_walk::lint_target(&dir);
    let errors: Vec<_> = issues
        .iter()
        .filter(|(_, i)| i.severity == LintSeverity::Error)
        .collect();
    assert_eq!(
        errors.len(),
        1,
        "only the bogus prototype flags: {issues:?}"
    );
    assert!(errors[0].1.message.contains("imaginary_hull"));
    assert!(
        errors[0].0 == "my-mod",
        "the finding is attributed to the target's dir-name id: {errors:?}"
    );
}

#[test]
fn scope_overlap_fails_lint_at_the_local_handler() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("scope-overlap");
    write_mod(
        &dir,
        r#"scenario scope_overlap/check {
  name = "Overlap"
  description = "Duplicate base repair."
  role = chapter
  cubemap = "dep://base/textures/cubemap.png"
  world = generated(seed = none, bounds = none, extent = unbounded)
  on OnItemUsed {
    filter item(id = base/RepairKit)
    repair_section(target = most_damaged, health = 50, duration = 1s)
  }
}
"#,
        None,
    );
    let issues = nova_authoring::lint_walk::lint_target(&dir);
    assert!(
        issues.iter().any(|(bundle, issue)| {
            bundle == "scope-overlap"
                && issue.severity == LintSeverity::Error
                && issue.message.contains("ERR[scope_overlap]")
                && issue.message.contains("mod.nova:7:3")
                && issue.message.contains("base/RepairKit")
        }),
        "{issues:?}"
    );
}

#[test]
fn an_unknown_hull_repair_item_is_refused_at_the_declaration() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("bad-repair");
    write_mod(
        &dir,
        r#"hull_repair bad_repair/* {
  item = bad_repair/missing_plate
  health = 35
  duration = 2s
}"#,
        None,
    );
    let report = nova_authoring::lint_walk::collect_target(&dir);
    let errors: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| finding.severity == nova_authoring::content_report::Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{report:?}");
    assert_eq!(errors[0].bundle, "bad-repair");
    assert!(errors[0].message.contains("unknown_item"));
    assert!(errors[0].message.contains("bad_repair/missing_plate"));
    assert_eq!(errors[0].file.as_deref(), Some("mod.nova"));
}

/// A section's hit point pool is authored `integrity` in every `.nova` form
/// that sets it. The old key `health` is one Error in each form, never a
/// silently dropped field.
#[test]
fn the_old_section_health_key_is_refused_in_every_form() {
    let section = r#"section NS/plate {
  name = "Plate"
  description = "Old key"
  health = 140
  density = 1
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}"#;
    let placed = |source: &str| {
        format!(
            r#"inline(sections = [{{ id = "a", position = (0, 0, 0), rotation = (0, 0, 0, 1), source = {source} }}], voice = {{ warn_hull_fraction = 0.3 }})"#
        )
    };
    let base = |key: &str| {
        format!(
            r#"inline(base = {{ id = "a", name = "A", description = "A", {key} = 80, density = 1, collider = cuboid(size = (1, 1, 1)), link_points = [{{ id = "positive_z", position = (0, 0, 0.5), normal = (0, 0, 1) }}] }}, kind = hull())"#
        )
    };
    let cases = [
        (
            "old-section",
            section.to_string(),
            "unknown `section` field `health`",
        ),
        (
            "old-config",
            spawn_design(
                r#"prototype(id = "base/training_picket", section_patches = { bridge = { config = { health = 1300 } } })"#,
            ),
            "config: unknown field `health`, expected one of integrity, kind",
        ),
        (
            "old-patch",
            spawn_design(&placed(
                r#"prototype(id = "base/basic_controller_section", patch = { health = 600 })"#,
            )),
            "patch: unknown field `health`, expected one of integrity, kind",
        ),
        (
            "old-inline",
            spawn_design(&placed(&base("health"))),
            "base: unknown field `health`",
        ),
    ];
    let tmp = tempfile::tempdir().expect("tempdir");
    for (id, content, needle) in cases {
        let dir = tmp.path().join(id);
        write_mod(
            &dir,
            &content.replace("NS/", &format!("{}/", id.replace('-', "_"))),
            None,
        );
        let report = nova_authoring::lint_walk::collect_target(&dir);
        let errors: Vec<_> = report
            .findings
            .iter()
            .filter(|finding| finding.severity == nova_authoring::content_report::Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{id}: {report:?}");
        assert!(errors[0].message.contains(needle), "{id}: {errors:?}");
    }

    let dir = tmp.path().join("new-inline");
    let content = spawn_design(&placed(&base("integrity")));
    write_mod(&dir, &content.replace("NS/", "new_inline/"), None);
    let report = nova_authoring::lint_walk::collect_target(&dir);
    assert_eq!(report.error_count(), 0, "{report:?}");
}

/// A one-scenario mod that spawns one AI ship of `design`. `NS` stands for
/// the mod's namespace.
fn spawn_design(design: &str) -> String {
    format!(
        r#"scenario NS/s {{
  name = "S"
  description = "Section key fixture"
  role = chapter
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [map, hull, inventory])
  on OnStart {{
    spawn_scenario_object(
      base = {{ id = "ship", name = "Ship", position = (0, 0, 0), rotation = (0, 0, 0, 1) }},
      kind = spaceship(
        design = {design},
        controller = ai(),
        initial_velocity = (0, 0, 0),
        inventory = {{}},
        lootable = false,
        credits = 0,
      ),
    )
  }}
}}"#
    )
}

/// A mod from before `.nova` keeps its gameplay in RON. Lint reports that file
/// as one Error that names the kind and `content migrate`, as the load refuses
/// it, rather than stop the walk.
#[test]
fn a_ron_gameplay_file_is_a_lint_error_that_names_content_migrate() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("old-mod");
    std::fs::create_dir_all(&dir).expect("mod dir");
    std::fs::write(
        dir.join("old-mod.bundle.ron"),
        r#"(content: ["old.content.ron"], meta: (name: "Old Mod", version: "0.1.0"))"#,
    )
    .expect("bundle");
    std::fs::write(
        dir.join("old.content.ron"),
        r#"[Item((id: "old_mod/core", name: "Core"))]"#,
    )
    .expect("content");

    let issues = nova_authoring::lint_walk::lint_target(&dir);
    let errors: Vec<_> = issues
        .iter()
        .filter(|(_, issue)| issue.severity == LintSeverity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{issues:?}");
    let (bundle, issue) = errors[0];
    assert_eq!(bundle, "old-mod");
    assert_eq!(issue.scenario, "old.content.ron");
    assert!(
        issue.message.contains("`Item` is not a RON asset kind")
            && issue.message.contains("content migrate"),
        "{}",
        issue.message
    );
}

/// A mod DECLARES its own balance acknowledgments beside its manifest, and the
/// linter resolves them from the bundle it is linting - no list in this
/// repository names anybody's content.
///
/// The fixture plants one close-spawn WARN (an armed hostile arriving from a
/// TRIGGERED handler inside its own weapon envelope). Unacked it reports as an
/// open warning; with the mod's own ack it reports as ACKED, carrying the
/// reason and task the mod's author wrote; with an ack that names nothing it
/// reports as a STALE-ack Error the author must prune.
#[test]
fn a_mod_declares_its_own_balance_acks_and_the_linter_reads_them_there() {
    let ack = |hostile: &str| {
        format!(
            r#"[(scenario: "ack_mod/acked_scenario", hostile: "{hostile}", kind: "close-spawn", reason: "Intended: the drama entrance.", task: "20260816-122142")]"#
        )
    };

    // 1. No ack file: the finding is an open warning.
    let plain = tempfile::tempdir().expect("tempdir");
    let dir = plain.path().join("ack-mod");
    write_mod(&dir, ACKED_SCENARIO_NOVA, None);
    let report = nova_authoring::lint_walk::collect_target(&dir);
    assert_eq!(report.error_count(), 0, "a WARN never gates: {report:?}");
    assert!(
        report.acked.is_empty(),
        "nothing is acked without a declaration: {:?}",
        report.acked
    );
    let warned = report
        .findings
        .iter()
        .find(|f| f.message.contains("close-spawn"))
        .expect("the fixture raises a close-spawn WARN");
    assert!(
        warned.element.contains("hostile_1"),
        "the finding names the hostile: {}",
        warned.element
    );

    // 2. The mod's own ack file: the same finding reports as ACKED, with the
    // author's reason and task, and no longer counts as an open warning.
    let acked = tempfile::tempdir().expect("tempdir");
    let dir = acked.path().join("ack-mod");
    write_mod(&dir, ACKED_SCENARIO_NOVA, Some(&ack("hostile_1")));
    let report = nova_authoring::lint_walk::collect_target(&dir);
    assert_eq!(report.error_count(), 0, "an ack never gates: {report:?}");
    assert!(
        report
            .findings
            .iter()
            .all(|f| !f.message.contains("close-spawn")),
        "the acked finding left the open list: {:?}",
        report.findings
    );
    let entry = report
        .acked
        .iter()
        .find(|a| a.element.contains("hostile_1"))
        .expect("the finding reports as acked");
    assert_eq!(entry.bundle, "ack-mod", "attributed to the declaring mod");
    assert_eq!(entry.ack_task, "20260816-122142");
    assert!(entry.ack_reason.contains("drama entrance"));

    // 3. An ack naming nothing is STALE, and stale is an Error the mod's
    // author must prune - the exception list cannot rot quietly.
    let stale = tempfile::tempdir().expect("tempdir");
    let dir = stale.path().join("ack-mod");
    write_mod(&dir, ACKED_SCENARIO_NOVA, Some(&ack("nobody")));
    let report = nova_authoring::lint_walk::collect_target(&dir);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.message.contains("stale ack")),
        "an unmatched ack surfaces as a stale-ack finding: {:?}",
        report.findings
    );
    assert!(
        report.error_count() > 0,
        "a stale ack gates the build: {report:?}"
    );
}

/// A scenario whose TRIGGERED handler brings an armed hostile in inside its own
/// weapon envelope: the close-spawn WARN the ack test acknowledges. Kept
/// deliberately minimal - a player ship, a beacon to enter, and the arrival.
const ACKED_SCENARIO_NOVA: &str = r#"scenario ack_mod/acked_scenario {
  name = "Acked Scenario"
  description = "close-spawn ack fixture"
  role = chapter
  cubemap = "dep://base/textures/cubemap.png"
  world = void(interface = [map, hull, inventory])
  on OnStart {
    spawn_scenario_object(
      base = { id = "player", name = "Player", position = (0, 0, 0), rotation = (0, 0, 0, 1) },
      kind = spaceship(
        design = inline(
          sections = [
            {
              id = "controller",
              position = (0, 0, 0),
              rotation = (0, 0, 0, 1),
              source = prototype(id = "base/basic_controller_section"),
            },
            {
              id = "guns",
              position = (0, 0.75, 0),
              rotation = (0, 0, 0, 1),
              source = prototype(id = "base/pdc_kinetic_turret_section"),
            },
          ],
          voice = { warn_hull_fraction = 0.3 },
        ),
        controller = player(),
        initial_velocity = (0, 0, 0),
        inventory = {},
        lootable = false,
        credits = 0,
      ),
    )
    spawn_scenario_object(
      base = { id = "beacon", name = "Beacon", position = (0, 0, -50), rotation = (0, 0, 0, 1) },
      kind = beacon(
        label = "GO",
        radius = 3,
        color = srgba(red = 1, green = 1, blue = 1, alpha = 1),
        area_radius = 20,
      ),
    )
  }
  on OnEnter {
    filter entity(id = "beacon", other_id = "player")
    spawn_scenario_object(
      base = {
        id = "hostile_1",
        name = "Hostile One",
        position = (0, 0, -30),
        rotation = (0, 0, 0, 1),
      },
      kind = spaceship(
        design = inline(
          sections = [
            {
              id = "controller",
              position = (0, 0, 0),
              rotation = (0, 0, 0, 1),
              source = prototype(id = "base/basic_controller_section"),
            },
            {
              id = "turret",
              position = (0, 0.75, 0),
              rotation = (0, 0, 0, 1),
              source = prototype(id = "base/pdc_kinetic_turret_section"),
            },
          ],
          voice = { warn_hull_fraction = 0.3 },
        ),
        controller = ai(),
        initial_velocity = (0, 0, 0),
        inventory = {},
        lootable = false,
        credits = 0,
      ),
    )
  }
}
"#;

/// Write a one-`.nova`-file mod at `dir` (its dir name is its id, portal-style),
/// optionally with a declared `balance_acks.ron` beside the manifest.
fn write_mod(dir: &std::path::Path, content: &str, acks: Option<&str>) {
    let id = dir.file_name().expect("named dir").to_string_lossy();
    std::fs::create_dir_all(dir).expect("mod dir");
    std::fs::write(
        dir.join(format!("{id}.bundle.ron")),
        r#"(content: ["mod.nova"], meta: (name: "Fixture Mod", version: "0.1.0"))"#,
    )
    .expect("bundle");
    std::fs::write(dir.join("mod.nova"), content).expect("content");
    if let Some(acks) = acks {
        std::fs::write(dir.join("balance_acks.ron"), acks).expect("acks");
    }
}
