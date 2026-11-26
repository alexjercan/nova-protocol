# Review fixes after the v0.19.0 features

- STATUS: CLOSED
- PRIORITY: 38
- TAGS: v0.19.0, fixes

Planned 2026-11-24. The owner approved fixing the findings of the
post-v0.19.0 review in one task.

## Fixes
1. Budget hulls (escort raiders) are not held to their own section
   count; `check` only enforces 2000
   (`crates/nova_world_base/src/ship_layout.rs:2441-2445`, `:2025-2028`).
   The raider sweep must assert the count.
2. The role goal counts frozen stations by scanning every frozen body
   every frame (`crates/nova_world_base/src/goal.rs:210-216`); count on
   change instead.
3. A palette accent whose fixture id matches the worn style's fixture
   silently uses the style's model
   (`crates/nova_ship/src/sections/faction_palette.rs:449`, lint `:309`).
4. Basic Training draws Start when the tutorial scenario is missing
   (`crates/nova_menu/src/training.rs:973-994`); fail loudly.
5. An edge pointer that yields to an objective chip still takes room in
   the label fit (`edge_indicators.rs:364`, `screen_indicator.rs:912`).
6. Silent fallbacks: rescue uses time 0 and the seeded stance when a
   resource is missing (`crates/nova_world_base/src/rescue.rs:49-55`);
   music clamps a bad fade (`crates/nova_scenario/src/actions/music.rs:56`).
7. Docs that contradict code: `web/src/wiki/factions.md:3` (no
   reputation), `web/src/wiki/getting-started.md:184` (ore sells only to
   ships), `crates/nova_world_base/src/station_layout.rs:126` (boost
   cells and flares).
8. Cleanup: the stale `examples/playable/ui_app_variants.rs` sketch, the
   Bevy 0.19 `ZIndex` TODO at `crates/nova_interface/src/pane.rs:1062`,
   18 playable examples without a README row, and the three open v0.14.0
   store tasks (owner decides close or retag).

## Done when
- Each fix lands with the proof its item names, or is closed with a
  reason.

## Build
2026-11-24. Not committed.

1. Budget hulls: `check` now refuses a design over `section_budget(size)`:
   a `Budget`'s own `sections`, or `MAX_SHIP_SECTIONS`
   (`ship_layout.rs`). `TooManySections` carries `sections` and `budget`.
   The raider sweep asserts each cell's most sections against its band.
   Repro with the old check: band 2 (budget 108) drew raiders of 110
   sections; the new assert panics. After: 14,400 raiders, 0 fails,
   20.4% redrawn (was 20.2%), most sections 36/68/108. No band fails.
   Unit test `a_budget_design_over_its_own_sections_is_refused`.
   Changelog Fixes entry: the budget and the gap shipped in v0.18.0.
2. Role goal: `track_role_goal` caches the owned frozen station count in
   a `Local` and counts again only when `FrozenSectors` changes. The other
   `frozen.iter()` users are not per-frame: waypoint pose (gated on
   change or a new waypoint), save `owned_ships` (save only),
   `retire_job_bodies` (drop or renewal), the encounter ledger (throttled),
   map scene (click). No change there.
3. Palette accent collision: `faults` refuses an accent whose fixture id
   another style lists for a different piece (`AccentCollision`).
   `StyleFixtureConfig` derives `PartialEq`. Test
   `an_accent_whose_id_another_style_lists_for_another_piece_is_refused`.
   `content lint`: 0 errors on base and mods.
4. Basic Training: no tutorial scenario logs an `error!` and draws no
   Start, as `start_new_game_scenario` does for a missing start. The Start
   test now inserts a tutorial fixture. No new test.
5. Edge pointer yield: `yield_edge_pointers_to_objective_chips` marks an
   edge indicator `ScreenIndicatorYieldedMarker` before
   `ScreenIndicatorSystems`; the widget hides a yielded indicator and its
   arrows and leaves it out of the label fit. The dwell read
   (`leads_from_the_edge`) is gone. Test
   `a_yielded_edge_pointer_takes_no_room_in_the_label_fit`; the old
   `a_marked_target_behind_shows_its_gold_chip_and_no_red_arrow` passes.
   Live `objective_chip_sandbox` under lavapipe: three PASS lines, frame
   shows JOB-5 pinned at the edge with no red arrow.
6. Rescue reads `WorldClock` and `CivilizationStances` as required
   resources (documented panic). Music actions assert the fade lint
   already refuses (`check_music_fade`, run at load too); the clamp is
   gone. The misplaced `check_action` doc moved back to its function.
7. `factions.md`: keeps three allegiances, drops "no reputation", names
   the Open World stance. `getting-started.md`: ore sells to a living
   station or ship that trades, and Bring jobs ask for it.
   `station_layout.rs:126` left alone.
8. `ui_app_variants.rs` and its Cargo entry deleted (no README, CI or
   code reference). `ui_gallery` kept: live, README row, recent commits.
   Pane head `ZIndex(1)` removed: bevy_ui 0.20 clips picking by every
   ancestor; `a_tab_click_lands_while_the_ship_panel_is_scrolled_under_the_head`
   passes. README rows for 17 examples. `src/main.rs` uses a
   `cfg_attr(..., expect(unused_variables, reason))`; native and wasm32
   checks pass with no unfulfilled expectation. Store tasks untouched.

## Closed (2026-11-26)
- Items 1-6 and the 8 cleanups landed in d8534a79b.
- Item 7, `station_layout.rs:126`: the boost cells and flares text is
  gone; the station ports work rewrote that doc (`STATION_VISITORS`).
- Item 8, the three open v0.14.0 store tasks: left as they are. Closing
  or retagging them is the owner's call.
