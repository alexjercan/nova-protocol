# Review fixes after the v0.19.0 features

- STATUS: OPEN
- PRIORITY: 38
- TAGS: v0.19.0,fixes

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
