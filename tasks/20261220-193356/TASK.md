# Add Steam and local achievements

- STATUS: OPEN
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
