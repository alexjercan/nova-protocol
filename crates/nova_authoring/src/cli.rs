//! The content authoring/validation CLI, reached as the game binary's
//! `content` subcommand: one tool over the repo's content tree, with a
//! subcommand per task.
//!
//! ```text
//! cargo run content gen
//! cargo run content lint [--target <mod-dir-or-id>] \
//!     [--report <path>] [--format md|html]
//! cargo run content migrate --target <mod-dir-or-id>
//! ```
//!
//! - `gen` writes the builder-backed base content files: the
//!   private [`crate::base_content`] inventory serialized by [`crate::generation`] is the
//!   single definition of each built-in; this serializes them into the
//!   committed `assets/base/**/*.content.ron` the game loads. Run it (and
//!   commit the result) after any builder change - the `content_ron_parity`
//!   test asserts the files match and names this command when they drift.
//! - `lint` runs EVERY content check in one pass: the identifier + geometry +
//!   resource checks the load/publish gates cannot make (unknown section
//!   prototypes, dangling NextScenario targets, unspawnable filter targets,
//!   duplicate ids, mount-base adjacency, resource-ref membership, canonical
//!   schemes), the combat balance/fairness audit (spawned-dead ERROR,
//!   close-spawn WARN, graded against the `balance_acks.ron` each bundle
//!   declares beside its own manifest; a stale ack is an
//!   ERROR), and the reserved-source input-overlap check (a content
//!   `input_mapping` section on a source the always-on flight or camera rig
//!   binds drives both on one press, an ERROR unless the section kind shares
//!   that source by default). `--target` lints one mod: a mod
//!   directory anywhere on disk (the dir name is the mod id, portal-style)
//!   or an in-repo id (`webmods/<id>`, `assets/mods/<id>`, or `base`).
//!   `--report <path>` writes a per-mod document that pinpoints, for every
//!   finding, the file + element + explanation + suggested fix
//!   (`--format md|html`, Markdown the default; a `.html` path implies
//!   HTML). Exits non-zero on any Error (broken reference, spawned-dead,
//!   stale ack); CI runs the same walks via the `content_lint_gate` and
//!   `balance_audit_gate` tests.
//!
//! - `migrate` moves one RON mod to `.nova` in place, once
//!   ([`crate::migrate`]): the runtime refuses RON gameplay. It prints what it
//!   wrote, deleted and dropped; lint the mod after it.
//!
//! A NATIVE tool over the repo's content tree: `gen` writes files through
//! `storage::write_atomic`, which is native-only by design - hence the
//! `cfg(not(target_arch = "wasm32"))` on this module, which keeps it out of
//! the wasm game bundle entirely.

use std::{ffi::OsString, path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand, ValueEnum};

use crate::content_report::ContentReport;

#[derive(Parser)]
#[command(
    name = "content",
    about = "Author and validate Nova Protocol content (gen/lint/migrate)."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serialize the code-built base content to the committed *.content.ron.
    Gen,
    /// Lint the content tree (or one mod with --target) for every check the
    /// load/publish gates cannot make: references/geometry, combat balance,
    /// and flight-rig input overlaps.
    Lint {
        /// A mod directory (anywhere on disk; the dir name is the mod id) or
        /// an in-repo id (`webmods/<id>`, `assets/mods/<id>`, or `base`).
        /// Omit to lint the whole repo tree.
        #[arg(long)]
        target: Option<String>,
        /// Write a per-mod findings report to this path (a document that names
        /// file + element + fix for every finding). Omit for stdout only.
        #[arg(long)]
        report: Option<PathBuf>,
        /// Report format. Defaults to Markdown, or HTML when `--report` ends
        /// in `.html`.
        #[arg(long, value_enum)]
        format: Option<ReportFormat>,
    },
    /// Move one RON mod's gameplay to `.nova`, in place. The runtime refuses
    /// RON gameplay, so a mod made before `.nova` runs this once.
    Migrate {
        /// A mod directory (the dir name is the mod id) or an in-repo id.
        #[arg(long)]
        target: String,
    },
}

#[derive(Copy, Clone, ValueEnum)]
enum ReportFormat {
    Md,
    Html,
}

/// Parse the forwarded subcommand arguments (everything after `content` on
/// the game binary's command line) and dispatch; the exit code is the gate.
pub fn main(args: &[OsString]) -> ExitCode {
    let cli =
        Cli::parse_from(std::iter::once(OsString::from("content")).chain(args.iter().cloned()));
    match cli.command {
        Command::Gen => run_gen(),
        Command::Lint {
            target,
            report,
            format,
        } => run_lint(target.as_deref(), report, format),
        Command::Migrate { target } => run_migrate(&target),
    }
}

/// Write the builder-backed base content files. CARGO_MANIFEST_DIR is
/// compiled in, so the paths resolve regardless of the invocation directory.
fn run_gen() -> ExitCode {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    for (rel, contents) in crate::generation::content_files() {
        let path = assets.join(&rel);
        nova_assets::storage::write_atomic(&path, contents.as_bytes())
            .unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
        println!("wrote {}", path.display());
    }
    ExitCode::SUCCESS
}

fn run_migrate(target: &str) -> ExitCode {
    let Some(dir) = crate::migrate::resolve(target) else {
        eprintln!("content migrate: no mod named '{target}'");
        return ExitCode::FAILURE;
    };
    match crate::migrate::migrate_dir(&dir) {
        Ok(migration) => {
            for path in &migration.written {
                println!("wrote {path}");
            }
            for path in &migration.removed {
                println!("deleted {path}");
            }
            for note in &migration.notes {
                println!("note: {note}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("content migrate: {}: {error}", dir.display());
            ExitCode::FAILURE
        }
    }
}

fn run_lint(
    target: Option<&str>,
    report: Option<PathBuf>,
    format: Option<ReportFormat>,
) -> ExitCode {
    let report_data = match target {
        None => crate::lint_walk::collect_tree(),
        Some(target) => {
            let Some(dir) = crate::lint_walk::resolve_target(target) else {
                eprintln!(
                    "content lint: no mod named '{target}' (not a directory, not under webmods/ or assets/mods/, not 'base')"
                );
                return ExitCode::FAILURE;
            };
            println!("content lint: target {}", dir.display());
            crate::lint_walk::collect_target(&dir)
        }
    };

    print_summary(&report_data);

    if let Some(path) = report {
        if let Err(err) = write_report(&report_data, &path, format) {
            eprintln!(
                "content lint: failed to write report to {}: {err}",
                path.display()
            );
            return ExitCode::FAILURE;
        }
        println!("content lint: wrote report to {}", path.display());
    }

    // The exit-code rule (preserved from the merged lint + audit): non-zero on
    // any Error - a broken reference, a spawned-dead hostile, a stale ack or an
    // input overlap (all Error-grade in the report). Warnings (close-spawn,
    // authoring smells) never gate.
    if report_data.error_count() > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The concise stdout view: one line per finding, then a count line. The full
/// located document is the `--report` file.
fn print_summary(report: &ContentReport) {
    use crate::content_report::Severity;

    for finding in &report.findings {
        let tag = match finding.severity {
            Severity::Error => "ERROR",
            Severity::Warn => "WARN ",
        };
        let file = finding.file.as_deref().unwrap_or("(unknown file)");
        println!(
            "{tag} [{}] {file} {}: {}",
            finding.bundle, finding.element, finding.message
        );
    }
    for acked in &report.acked {
        println!(
            "ACK   [{}] {}: {} | acked by {}: {}",
            acked.bundle, acked.element, acked.message, acked.ack_task, acked.ack_reason
        );
    }
    // A creative map is not a finding and never gates: the classification says
    // the scenario's runs do not count for records, not that anything is wrong.
    for map in &report.creative_maps {
        println!(
            "MAP   [{}] {}: creative map - {}",
            map.bundle,
            map.scenario,
            map.actions.join(", ")
        );
    }
    println!(
        "content lint: {} error(s), {} warning(s), {} finding(s), {} scenario(s) balance-audited, {} acked, {} creative map(s)",
        report.error_count(),
        report.warn_count(),
        report.findings.len(),
        report.scenarios_audited,
        report.acked.len(),
        report.creative_maps.len(),
    );
}

/// Resolve the format (explicit flag wins, else the path extension, else
/// Markdown) and write the report document.
fn write_report(
    report: &ContentReport,
    path: &std::path::Path,
    format: Option<ReportFormat>,
) -> std::io::Result<()> {
    let html = match format {
        Some(ReportFormat::Html) => true,
        Some(ReportFormat::Md) => false,
        None => path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("html")),
    };
    let contents = if html {
        report.to_html()
    } else {
        report.to_markdown()
    };
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, contents)
}
