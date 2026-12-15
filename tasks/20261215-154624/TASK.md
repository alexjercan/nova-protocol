# Overhaul in-game visuals in the Chunky Facet art style

- STATUS: OPEN
- PRIORITY: 60
- TAGS: v0.19.0

## User facts
- The Chunky Facet art direction is approved. Use it as the project convention for new and changed in-game objects, meshes, textures, and materials.
- Bring existing visuals into line where needed, including geometry, detail density, palette, materials, and textures. Keep assets that already fit.

## Completed prerequisite: playable planet prototype
- The ocean, volcanic, and barren comparison is checkpointed in `1ed4c5672`. The [approved six-world report](planet-surface-prototype.html) adds ice, arid, and gas giant variants, with inspected near and far captures and [repeatability and build measurements](design/extension-proof.txt).
- The gas giant has no current visual equivalent or solid surface. Its collision sphere is an example flight proxy. Approval covers the playable example, not a production renderer or planet roster.

## Production delivery
- Use [the Chunky Facet convention](../../docs/art-direction.md). The [illustrated review](../../docs/art-direction-design.html) includes private reference images with unknown licences. Do not publish those images.
- Audit representative ships, stations, asteroids, planets, and other world objects under matched lighting. Record what fits, what needs work, and what can be deferred by asset family.
- Port the approved [faceted asteroid look](../20261215-121601/TASK.md) and selected planet looks from the completed example. Both ports belong here. Choose production detail levels, material and atmosphere budgets, and the planet roster from evidence before porting. Correct other scoped style mismatches; keep assets that already fit.
- Preserve mining, voxel carving, collision, gravity, placement, scale, targeting, save formats, durable IDs, and faction and hazard cues. Keep planet relief visual; do not add landing or destructibility. Resolve the superseded [asteroid impact effect issue](../20261215-121606/TASK.md). Verify that off-centre hits on translated and rotated asteroids show effects at the contact point and that ship hit effects stay unchanged.

## Progress: asteroid and planet visual port (2026-12-15)
- Implemented in the local commit that adds this note. Stock `rock`, `metal`, `ice` and `carbon` asteroids on `base/textures/asteroid.png` use seeded faceted paint; `plain` and custom images keep triplanar sampling. All six planet types use faceted terrain through one `PlanetVisual` for spawns, streaming and the editor; temperate worlds add an atmosphere shell with no collider.
- Source audit: colliders, body radius, gravity, rock shape and carving, kind and planet type IDs, and saved fields are unchanged.
- Verified: `cargo fmt --check`; `cargo test --locked -p nova_scenario --lib` (655 passed); `cargo test --locked -p nova_editor --lib` (793 passed); `cargo check --locked -p nova_world_base -p nova_assets --tests`; `cargo check --locked --features debug` for examples `asteroid_kinds`, `compare_asteroids`, `planet_surfaces` and `planet_types`.
- Not verified at commit time: no game, capture or GPU run was made, so the three surface shaders and the port's look and cost are unproven. Prototype captures and measurements are not port evidence.
- Regression #880 (2026-12-15): `3e30ca729` made every asteroid invisible. The renderer rejected `asteroid_surface.wesl` for the WGSL reserved word `patch` at line 254. The fix renames the local to `region`. On Lavapipe with the `asteroid_kinds` fixture, the broken run drew 0 of 15 rocks with 1 shader error; the fixed run drew 15 of 15 and the carved rock with 0 errors. The `planet_types` fixture drew all types and the temperate atmosphere with 0 shader errors. Frames, logs and audio audits: [status report](visual-port-status.html), `design/render-880/`. Not verified: hardware GPU drivers, the shipped game binary, and played scenarios.
- Remaining: owner gameplay and performance acceptance; matched in-game before/after captures and production costs; focused mining, carving, collision, gravity and targeting checks; the impact effect contact-point check; the audit of other asset families.

## Done when
- Asteroids and selected planet styles are in the game. Other audited mismatches are corrected or explicitly deferred.
- Matched in-game before/after views show the changed assets at flight distance and close up under the same lighting. Capture on isolated Xvfb with audio muted from startup. Record asset and build costs and any visual limits.
- Focused gameplay checks show that visual changes preserve the affected interactions. Review all new and changed assets against the standing convention.
