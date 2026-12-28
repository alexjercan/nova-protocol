# Gauntlet Run

The first PORTAL mod: published to the static mod portal by `scripts/gen-portal.py`,
NOT shipped inside the game's `assets/`. A mod is the same shape as the base
game: a folder with a `*.bundle.nova` manifest listing its `*.nova` files.

This mod adds one scenario, `gauntlet/run` - a parkour course (grown from a thin four-gate
slalom in v1.0.0): six ordered gates across three escalating acts
(warmup / slalom / hazard), asteroids crowding the racing line, and
an act-3 gravity well to sling or avoid. Crossing FINISH declares Victory;
wrecking your hull on the rocks declares Defeat with a Retry. Pure flying skill,
no combat. Since v1.3.0 it is a TIME-TRIAL: a live `mm:ss.s` run clock (a
`HudReadout` on the engine `scenario_elapsed` clock) shows from the START gate and
freezes at your final time behind the Victory banner, and a CLEAN-RUN bonus
recognizes a flawless run - hazard-zone grazes bump a `crash` counter, and
crossing FINISH clean (`crash == 0`) earns a CLEAN RUN banner where a grazed run
gets the plain finish (two `crash`-gated `Outcome(Victory)` handlers). The clock
resets on retry via `scenario_elapsed`. It is also the WORKED EXAMPLE for the two scenario-authoring idioms
both shipped mods rely on: the gate-counter ordering pattern (the `gate` counter
+ `Equal(gate, N)` expression filters that force the gates to be threaded in
order) and the act-gating pattern (the FINISH handler bumps `gate` to a terminal
`8.0` so the `gate < 8`-guarded Defeat handler cannot flip an earned Victory).
Both are documented, with excerpts from this file, in the dev wiki's [Scenario
patterns](../../web/src/wiki/dev/scenario-system.md) section (headings
`The gate-counter ordering pattern` and `The act-gating pattern`); that section's
`The Gauntlet worked example` also links back here and to the test rig. It also
exercises the data-driven scenario vocabulary - `ScatterObjects`, `Asteroid`
(per-spawn `destroy_sound`), `Planet` (`mass`),
ordered `OnEnter` gates, `SetSkybox` per act, and `Outcome` frames - all in RON.

No test loads THIS content file. The engine contract behind the gate-counter
pattern (ordered `gate == N` filters, the named-ship filter, repeatable zones,
counter-keyed banners, and a terminal value that disarms the loss handler) is
pinned on a synthetic course by
`crates/nova_assets/tests/integration/scenario_gate_course.rs`
(`cargo test -p nova-protocol -p nova_assets --features debug --test integration scenario_gate_course`).
Content lint checks this bundle's schema, IDs, and references
(`cargo run --features debug -- content lint --target gauntlet`). Nothing checks the two
geometric invariants in the content file's header comments.

## The copy-me publish example

Portal mods live under the repo-root `webmods/<id>/`, outside `assets/`, so they
never ship in the game build. The directory name IS the id. To publish your own,
copy this folder as a template:

- `gauntlet.bundle.nova` - the manifest: a `content` list plus a `meta`
  self-description (`name` and `version` are required by the portal generator).
- `gauntlet.nova` - the content: one `.nova` `scenario` (see
  `web/src/create/scenarios.md`).

## How it publishes

`scripts/gen-portal.py` copies this folder to `site/mods/gauntlet/<version>/` and lists
it in `catalog.json` with per-file `size` + `sha256`. The full flow - the
generator invocation, the validation gates, and the deploy - is in
`web/src/create/publish-a-mod.md`.

Name the manifest after the mod ID, as in `gauntlet.bundle.nova`. See
`web/src/create/mod-files.md`.
