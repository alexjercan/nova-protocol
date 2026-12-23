# Add Steam and local achievements

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog

## User facts
- Add achievements with Steam integration when built with the Steam feature enabled.
- Builds without the Steam feature must still award and persist achievements locally. Non-Steam targets must not need the Steam SDK or client.

## Design to settle
- Finalize any additional tiered achievements beyond the initial 31-item starter set.
- Decide how Steam-enabled builds handle offline play, unavailable Steam services, and any reconciliation with local progress.
- Decide whether in-flight `HudNotice` unlock toasts show when Steam overlay is active and whether modded sessions allow achievements.

## Design handoff
- [Interactive HTML design](achievements-design.html): 31-achievement starter catalog, minimal Main Menu `Achievements` overlay mock in both Phosphor (`base/phosphor`) and Hardware (`base/hardware`) themes (title + unlock count, flat list with no filters or category headers, detail pane, and `Back [Esc]`), in-flight `HudNotice` unlock toast mock, and local-first `achievements.ron` + feature-gated Steam architecture notes.
- Owner feedback applied: `academy_graduate` covers Tutorial completion only; `custom_scenario` rewards playing a scenario from the Scenarios tab; credits split into `10k` and `100k` tiers; no category/status filters, category headers, or extra sync/storage chrome in the menu overlay.
- Offline Chromium checked at 1280 px and 320 px (Phosphor and Hardware). Mock evidence only, not runtime validation.

## Done when
- With Steam enabled, earning a test achievement unlocks the corresponding Steam achievement. Repeating the trigger does not award it twice.
- Without Steam enabled, earning the same achievement records it locally, and it remains unlocked after restarting the game without Steam.
- A non-Steam build compiles and runs without Steam dependencies.

## Progress: local record, triggers, menu screen, Steam feature (2026-12-23)
- Crate `nova_achievements`: the 31-entry `AchievementType` catalog (ids are the Steam API names), career counts (best credits, contracts, kills, chartered roles), the gameplay triggers, `achievements.ron` / localStorage `nova_protocol.achievements`, and the `ACHIEVEMENT UNLOCKED: <TITLE>` `HudNotice` in the job (amber) tone. An id this build does not know is kept, so a downgrade does not drop it.
- Gate: awards only when `GameMode::NewGame` (New Game, Load, Lessons, Scenarios, modded or not) and no harness env is set. The Sandbox editor and scripted runs award nothing and write nothing.
- `nova_menu` adds the plugin, gives it the write direction, and puts the record under the settings root. Main menu `Achievements` (Learn group): flat list with `[+]`/`[~]`/`[ ]`, `UNLOCKED`/`have / need`/`LOCKED`, details pane, `Back [Esc]`, head `X / 31 UNLOCKED · Y%`. Scenarios-tab Play writes `PlayedFromScenarioMenu` for `custom_scenario`.
- Gameplay seams: `PlayerKillConfirmed` carries `railgun` (the kill credit records whether a railgun slug landed the last hit); Strip all fires `HullStrippedWhole`.
- Steam: root `steam` -> `nova_core/steam` -> `nova_menu/steam` -> `nova_achievements/steam` (`steamworks` 0.13.1, native only). Startup merges both records with no notice; each in-play unlock calls `set` once and `store_stats` once. If `Client::init` fails, the game logs once and keeps the local record.
- Verified: `cargo test -p nova_achievements` 10 passed (unlock once and reload after restart; Sandbox and harness award nothing; quiet boot writes no file; contract tiers; railgun kill; fake platform: startup union with no notice, one push per unlock). `cargo test -p nova_menu` 253 passed (menu column still fits 720p). `cargo test -p nova_ship kill_credit` passed. `cargo check -p nova_core --features steam` and `-p nova_achievements --features steam` pass. `cargo fmt --check` clean for the changed crates.
- Rendered: `nova-protocol` debug binary on private Xvfb, null ALSA, private profile with a 13-of-31 fixture: [main menu](captures/phosphor-menu.png), panel in [`base/phosphor`](captures/phosphor-panel.png) and [`base/hardware`](captures/hardware-panel.png). The `·` glyph renders. Details card: [in progress](captures/phosphor-progress.png), [locked](captures/hardware-locked.png).
- Not verified: a real Steam client and app (no client or app id here, so Done-when 1 is proven only against a fake platform); whether this SDK needs a stats request before the first read; the HUD notice in a rendered flight; most triggers in live play (only dock, contract, kill and railgun have ECS tests).
- Achievement art: `cargo run -p nova_achievements --example achievement_art -- steam <out>` writes the Steam Bulk Import CSVs (definitions in the Steamworks export shape, english localization) and `<id>_ACHIEVED.png` / `<id>_UNACHIEVED.png` (256x256). `-- glyphs` writes the 14 white glyph masks in `assets/icons/achievements/` that the menu badge tints. Uploaded to Steamworks app 5925260 on 2026-12-23; all rows imported with names, descriptions and icons.
- Remaining: upload those files to Steamworks; run the Steam build once under the Steam client. Shipping the Steam library and the upload are [task 20261223-111831](../20261223-111831/TASK.md). A kill credit restored from a save reads `railgun: false`.

## Resolution

Closed on 2026-12-23 at the owner's request. Local achievements, the menu
screen and the Steam mirror shipped; the 31 achievements and icons are
imported into Steamworks. Not proven here: a real Steam client unlock.
Packaging `libsteam_api` and the Steam CI upload move to
[task 20261223-111831](../20261223-111831/TASK.md), whose done-when includes
an unlock on a Steam profile.
