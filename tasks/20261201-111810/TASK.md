# Menu: duel armored hull wins sooner

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01 (relayed by main): the main-menu duel (armored ship
  versus pirate) lasts too long. The armored ship must win sooner.
- An explicit bias in the menu-script fixture is allowed. Change the menu
  scene only, not weapon balance or global AI.

## Agent findings (static reading, NOT reproduced)
- Scene: `crates/nova_authoring/src/base_content/scenarios/main_menu/duel.rs`
  (generated `assets/base/scenarios/menu_duel.content.ron`). Armored victor
  `duel_victor` (interceptor, armoured style, :476-492); pirate `duel_rival`
  (scene-local `inline_raider`, :496-513). The win is not forced: rival
  defeat or exit decides (:648-689). Watchdog 300 s (:570).
- Existing scene bias: rival PDC damage 0.25 against 1.0 (:265-270); rival
  collapse threshold 0.8 (:257); bridge health 500 both (:252).
- Scene-local knobs: collapse threshold, spawns (:39-40), patrols, leash and
  engage delay (:333-338), arena radius (:91), `inline_raider`.
- Leaks (not allowed): shared hull builders, weapon prototypes, AI ranges.
- Risk: `7c354875` stopped a fight ending 0.5 s after first hit; a higher
  threshold can bring that back. `f4ad44e5` (paths round hulls) postdates
  the duel retune and may lengthen the merge. Unverified.
- Candidates, chosen after a baseline shows where time goes: A threshold
  0.8 to 0.9 (earlier decision); B spawns inward (shorter approach).

## Baseline (reproduced)
- Reference HEAD 8edac0709 (production tree dirty, duel files clean), debug
  build, sandboxed Xvfb, lavapipe, `--mute --norender`, `NOVA_MENU_BACKDROP=menu_duel`,
  probe timeline. Times are `scenario_elapsed` s. Run 1 overlapped a build.

| Run | First rival plate lost | Rival defeated | Victor erased |
|---|---|---|---|
| duel-b1 | 28.99 | 55.71 | 77.25 |
| duel-b2 | 28.96 | 55.92 | 77.27 |
| duel-b3 | 29.04 | 55.63 | 77.14 |

- The armoured victor wins in every run. The first pass breaks two rival
  plates (28.99, 30.09 in b1); the rival falls on the SECOND pass, about
  27 s later. The approach takes the other 29 s.
- Choice: victor PDC damage 1 to 4 (menu-only patch in `duel.rs`), so the
  first pass takes the fifth. Spawns and threshold unchanged: the threshold
  does not shorten a pass that misses, and the spawns stay off frame.

## Delivery
- `VICTOR_PDC_DAMAGE` 1 to 2 in `duel.rs` (menu-only spawn patch on the
  victor's two PDC mounts); regenerated `menu_duel.content.ron`, only the
  two `bullet_damage` values change; lint 0 errors, 0 warnings.
- Reference HEAD 8edac0709 (damage 1), `--norender`: rival defeated 55.71,
  55.92, 55.63 s; reset 85.3 s.
- Candidate 4, `--norender`: 26.79, 26.78, 26.80 s; rendered: 26.99, 27.00,
  27.17 s. Frames (0.5 s): about 1.5 s of victor fire, then the rival breaks
  at the frame's top edge behind the menu title. Rejected: no readable
  exchange.
- Chosen 2, rendered (asset copy identical to the regenerated RON): 29.16,
  29.05, 29.19 s; first plate lost 26.52-26.63 s. Frames: about 3 s of
  victor fire as the rival comes out into the open frame; it sheds sections
  in view for about 6 s. Finale intact in frames: hold, torpedo, blast;
  victor erased 51.03-51.09 s; reset 59.3 s.
- Armoured victor wins in all 12 runs. Rival defeat 26.6 s sooner than the
  reference; cycle to reset 26 s shorter.
- Limit: the exchange is one-sided by design (rival guns masked, damage
  0.25); frames show victor fire, not a trade of fire.

## Acceptance
- Main, 2026-12-01: accepted under the original shortening request after
  review of the damage-2 sheets; no separate owner re-approval needed.
- Evidence: logs `audit/duel-runs-damage-1-vs-4.txt`,
  `audit/duel-rendered-damage-4-vs-2.txt`; run logs and frames in
  `/tmp/claude-1000/nova-menu-runs/duel-w2-{1,2,3}/`. Sheets (gitignored,
  local only): `audit/duel-sheet-d2.jpg` (3 runs x 4 frames around the rival's
  defeat), `audit/duel-finale-d2.jpg` (finale), `audit/duel-sheet-d4.jpg`
  (rejected value).
- What the frames show: victor fire into the rival and the rival's section
  breakup above the menu panel; in the finale, the later projectile sequence
  and the blast. One-sided fire, not a trade of fire.
- The finale blast draws as a large opaque gray disc. Recorded as seen; its
  effect quality was not judged or changed here.

## Verification
- Named gate: the armored ship wins, and the time to the winner is compared
  over matched repeat runs against the named reference HEAD 8edac0709. Raw
  observed times are reported; no timing assertion is added.

## Done when
- In a sandboxed menu run the armored ship wins sooner than the reference,
  the bias lives only in the menu scene builder, and generated content and
  lint are clean.
