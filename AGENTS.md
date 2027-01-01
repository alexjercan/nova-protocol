# AGENTS.md
`~/AGENTS.md` applies. Root: `crates/nova_core/src/lib.rs` -> `AppBuilder`.
Plugin order: Bevy -> input -> assets -> gameplay -> scenario -> UI -> debug.

## Work
- Start with `nova-implement` unless the user requests another mode.
- Read code and real content before proposing changes. Use local sources first.
- State the end state, what dies, what may break, and what must fail loudly.
- Map one feature slice: owner, entry point, inputs, state, outputs, ordering,
  IDs, content, UI, docs, callers, and closest proof. Expand only on evidence.
- Continue approved mechanical work. Do not ask only whether to continue.
- Do not edit while answering a question. At stops use `Delta`, `Verified`,
  `Next`; put one decision question on its own final line.
- Work on `master`. Use Sprout only when the user requests an isolated worktree.
- Stage explicit paths. Never leave the index staged across tool calls.
- Do not ask questions unless the user wants a grilling session. Do not block
  work.
- Use subagents to do work, don't block the main orchestrator agent with work
  or running commands/tests.

## Change policy
- Treat Nova as the sole consumer of internal crates and unshipped formats.
- Replace obsolete interfaces. Delete old paths, adapters, aliases, and tests.
- Do not add compatibility for unshipped behavior. Migrate shipped formats only.
- Require explicit content fields and known IDs; fail at lint, then load.
- Use `Option` only when absence has defined behavior. Keep a fallback only for
  a valid runtime condition; never use one to hide invalid authoring.
- Change the owning interface first. Use compiler errors to update every caller.
- Delete comments that repeat code or history. Explain a concrete reason,
  constraint, owner, failure, or debt. Avoid vague terms such as load-bearing.
- Use `TODO`, `FIXME`, `WTF`, or `XXX` only with the problem and removal rule.

## Evidence
- Report Claim, Evidence (`path:line`), Change, Blast radius, and Verification.
  Show proposed code and short graphs. Label unverified claims.
- Reproduce bugs before fixing them. Preserve before/after artifacts.
- Add permanent proof only for named, important, stable behavior or a reproduced
  failure. Do not add tests for coverage, prose, paths, inventories, or tests.
- Use unit tests for pure logic and validation; asserted examples for ECS;
  `nova-probe` for deterministic flows; `nova-bench` for player flows.
- Judge assertions, state, audits, logs, reports, and frames, not exit zero or
  pilot prose. Inspect rendered output for visual claims.
- Run affected checks only. Do not run workspace tests or Clippy unless asked.
- Never assert timing. Compare matched repeat sets to a named reference.

## Code and content
- Use `nix develop --command ...`, pinned nightly, and `rustfmt.toml`.
- Use `#[expect(<lint>, reason = "...")]`, not bare `#[allow]`. Document public
  APIs. Do not add workspace pedantic, nursery, wildcard-import,
  redundant-pub-crate, needless-pass-by-value, or private-missing-doc lints.
- Export module preludes from crate roots and import through them.
- Use `<Subsystem>Plugin` and `<Subsystem>Systems`; state cross-plugin ordering.
- Solve cameras that track or aim at a physics body in `PostUpdate`, after
  `TransformEasingSystems::Ease` in `RunFixedMainLoop` and before
  `TransformSystems::Propagate`. Read the current eased root `Transform`.
  For a child, compose the current local transforms with `TransformHelper`.
  Use the live anchor frame for both ends of a blend between anchor offsets.
- Put unit tests inline or in `src/**/tests/`; use `crates/*/tests/` for
  integration tests. Name tests as behavior statements.
- Build apps with `AppBuilder`; seed gameplay through `bevy_rand`.
- Do not share `CARGO_TARGET_DIR` across worktrees or exceed the job cap.
  Do not impose a checkout-wide build or capture lock. Coordinate only work
  that needs the same resource.
- Author `nova_events` quantities in meters. Convert at named engine/grid edges.
  One engine unit is 10 m and one cell. Display meters.
- Edit Rust builders; regenerate, lint, and run content. Never hand-edit
  generated base .nova files. Search every runtime-ID consumer.
- Put shared IDs in the lowest shared crate. Keep fixture IDs local.
- Name a closed Rust enum `<Name>Type`, an open registry ID `<Name>KindId`, and
  an authored catalog ID `<Name>DesignId`. Owning lookups take the typed ID.
- Ship invalidated docs with code. Remove docs for removed unshipped behavior.
  Do not cite tasks in durable docs except an active `TODO(<task-id>)`.

## Game art
- New and changed in-game objects, meshes, textures, and materials must follow
  the [Chunky Facet art convention](docs/art-direction.md).
- Review changes beside existing assets in-game under the same lighting. Check
  silhouette, detail density, palette, and material readability.

## Changelog
- This section owns changelog policy. Other docs may point here but must not
  define conflicting rules.
- Add one entry per released change under `## [Unreleased]`.
- Base entries on the last release. Group them under the subsystem headings
  that the `CHANGELOG.md` banner names.
- Keep each entry at most 200 characters with its lines joined.
- Mark a format break `**(breaking)**`.
- Collapse pre-release revisions. Omit a bug that was introduced and fixed
  since the last release.
- Reread all `[Unreleased]` entries after several edits.

## Team workflow & approvals
- **Simple / non-breaking tasks** (bug fixes, small UI polish, tests, refactors,
  additive changes that do not break the running version or saved formats): once
  reviewed and READY, approve and merge directly (`work_approve` / merge to
  `master`) without waiting for owner sign-off. Send a brief FYI mail
  (`needs_answer: false`) only if helpful, or skip mail for trivial tasks.
- **Big / breaking changes** (architecture changes, saved-format or protocol
  changes that could break the running version, new windows/major UI designs, or
  anything uncertain): ask the owner in mail (`needs_answer: true`) and wait for
  a reply before approving or merging.
- **Load-balanced staffing:** Keep all agents productively busy. Specialties are
  an organizational hint, not a hard wall — any engineer can implement, fix, or
  review across lanes to clear bottlenecks, and engineers should pick up the
  next unrelated/parallel to-do while a branch is waiting on review.
- **Persistent worktrees & two-tier testing:** Each agent keeps a warm worktree
  under `~/.local/share/nova-worktrees/nova-protocol-<name>`, always builds
  with `--features debug` (never `--release` in dev worktrees), and merges
  verified branches to `master`. For single-crate tests, include `-p nova-protocol`
  (`cargo test -p nova-protocol -p <crate> --lib --features debug -- <filter>`)
  so feature unification reuses the warm Bevy graph instead of recompiling Bevy.
  Run fast **smoke tests only** during development (targeted unit tests for what
  changed, or `python3 scripts/test-tier.py smoke1` for the ~5% per-PR gate;
  compile/run a single example only when proof/screenshots are needed).
  At the end of a sprint on `master`, run `python3 scripts/test-tier.py smoke2`
  (~20% cross-subsystem gate) — run `python3 scripts/test-tier.py full` on
  release or if `smoke2` fails. Respect the 31 GiB RAM ceiling. `nix develop`
  (`nova-rustc-wrapper`) and `scripts/test-tier.py` automatically run compiles,
  links, and tests at `nice -n 19` + `ionice -c 3` so interactive desktop/game
  frames stay stutter-free (opt out via `NOVA_BUILD_NICE=0`). `nix develop`
  also enforces a host-wide 6-slot `rustc` cap (`NOVA_RUSTC_SLOTS=6`, default
  in `flake.nix` — never hardcode `NOVA_RUSTC_SLOTS=...` in job commands), a
  host-wide 1-slot `ld.mold` linker lock (`NOVA_MOLD_THREADS=4`, NI=19 + idle
  I/O), and `CARGO_BUILD_JOBS=4` so builds stay brisk without exceeding the
  31 GiB RAM ceiling, thrashing swap, or saturating the DRAM-less NVMe (opt out
  via `NOVA_BUILD_LOCK=0`). On the Clanker server rack:
  - **At most two agents build at the same time** (others plan, review, or write
    code while build slots are busy).
  - Iterate with `cargo check -p <crate>` on the crate you change; do **one**
    full build + `content lint` + targeted tests in **one combined job** per
    commit before review (do not rebuild the same commit again).
  - Submit normal build/test/lint jobs with `load: "medium", gpu: false`, run
    `cargo` commands sequentially inside a job (never spawn parallel `cargo`
    invocations), reserve `load: "heavy"` for `smoke2`/`full` suites, and split
    CPU build/test (`gpu: false`) from short targeted screenshot captures
    (`gpu: true`, no full playthrough `.webm` recordings — owner playtests live).
  - **Exclusive jobs (`load: "exclusive"`):** Start ONLY when no other job
    waits or runs (e.g., end of a sprint or explicitly coordinated idle window),
    because Office promotes waiting jobs every 15 min so a queued exclusive job
    will starve the whole rack. Split exclusive suites into **one job per
    scenario/drill** so normal work can interleave between them.
  Never run bare `cargo test` or `cargo test --examples` in agent worktrees (it links dozens
  of ~370 MB example binaries); always pass `--lib`, `--test <name>`, or
  `--example <single>`. Prefix any other
  heavyweight agent command with `nice -n 19 ionice -c 3`; keep timed Xvfb
  perf drills (`scripts/run-drills.py`) at normal priority on a quiet host.
- **Worktree & scratch disk budget (100 GiB cap):** Each agent owns keeping
  their persistent worktree under **100 GiB** (target ~30–50 GiB). Cargo never
  garbage-collects old hashed `.rlib`/`.dwo`/example binaries or `incremental/`
  sessions, so check `du -sh` periodically and after profile/flag changes or
  sprint boundaries: prune `target/debug/incremental` and `target/debug/examples`
  — or wipe `target/` cleanly (`rm -rf target`, letting `sccache` warm-rebuild
  deps) — whenever a worktree approaches 100 GiB. Delete your own
  `/tmp/claude-1000/<scratch>` directories once a branch is merged.
