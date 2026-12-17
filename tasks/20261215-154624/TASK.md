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

## Progress: damage, effects and mining slice #882-885 (2026-12-16)
- Committed locally as `1a906e17b`; the crater-wall finish followed in `4f0b8d45e`. Both are ancestors of `3812cd849`. Owner decision applied: `RockHeight` is authoritative again for collision, mass, ore and all carve and hit inputs. Withdrawn: the tint slice; the stamp slice (bowl cap sphere carved the field without the warhead `max_radius` cap); the `RockShape` slice (prototype silhouette replaced the field, hull, `BodyRadius`, mass and ore). Kept: chips on `CarveSpew`, sparks at the contact, crater paint.
- Drawing: the body puts its icosphere vertices on the meshed pristine field by a ray from outside, so every facet is a chord of the collided surface. Each mark draws a bowl inside its sphere (deepest where two overlap), pulled in to the carved field. The body appears when the field is seeded. A centre-carved rock is field-drawn. `pristine_rock_mesh` is deleted; callers mesh `pristine_field`.
- Parity (matched probe, `design/ingame/parity/`): hull 325 points, `BodyRadius` 95.1436, unit mass 290.6447, marks (fnv), carved solid, trimesh and mass equal to HEAD; frozen RONs byte-equal to HEAD for both hit sets; cross-loads exact. Body vertex to meshed field: max 0.02 m on 200 m rocks, 0 outside the hull (analytic `RockHeight` body: up to 50 m, 1229 outside).
- Real game on final source (game sha256 `f7d36e7a23af286b`, gate `f4c514eb8c1cd0f8`; Xvfb `:147`, Lavapipe, `NOVA_MUTE`, null ALSA, private profile; 0 owner PipeWire clients, 0 panics, 0 shader or validation errors): mining flips 38 and 13 with 6 StoneOre picked up in both runs, as HEAD; quarry 13, 13, 13 remeshes against HEAD 14, 13, 13; Save/Load struck rock byte-equal after Load, mined rock equal up to the `mined_queue` release; 120 untouched rocks byte-equal, also against HEAD; the HEAD and final mined rock differ only in the visual `drawn` field (HEAD 2.85 MB, final `None`); gate exit 0. [Status report](visual-port-status.html#ingame); kit `design/ingame/`.
- Provenance: the six runs shown before (gate, two Save/Load, two mining, quarry) used the `RockShape` builds (game `849fa340eac3d1c7`, gate `6277b9183da096ac`) and are superseded; their files keep a `rockshape-` prefix. Earlier stamp-slice builds (`after`, `after2`) are superseded too.
- Checks: `nova_scenario --lib` 657 passed; `nova_editor --lib preview` 10; `nova_world --lib frozen` 17; 4 examples checked; `cargo fmt --all --check` clean for the changed files.
- Limits: the deep crater radial sawtooth (gate torpedo and two-burst craters) is absent in the `4f0b8d45e` finish frames; other depths were not surveyed, and the finish has no rendered world Save/Load. Facets cut inside the field by a fraction of a cell; quarry kept at y 24 m for matched runs; HEAD gate example aborts on a Vulkan validation error; Lavapipe only.

## Audit: asset families (2026-12-17)
- Report: [asset-family audit](visual-port-status.html#families). New evidence: one real-game capture on `3812cd849` (binary sha256 `c8290d5cc1314bd1`), generated industrial world, a station, the hauler, AI ships and stock rocks under the world's own lights. Private Xvfb `:151`, Lavapipe, `NOVA_MUTE`, null ALSA, private profile; 0 panics, 0 shader or validation errors, 0 owner PipeWire clients in 46 checks. Provenance: `design/audit-874/`.
- Fits: stock asteroids, craters, chips and sparks; the six planet types, as in the approved prototype frames; the player hauler and the signed-off start hulls; the skybox, tonemapping and three-point light, which the port did not change; effects whose emissive marks drives, signals or fresh damage.
- Mismatch: stations. At 190 to 400 m the arms read as long single-colour boxes. The 390-plate skin (54 windows, 22 radiators, 6 beacons) does not read at flight range, and the station is the flattest object beside the rocks. The silhouette reads. Close-up detail is unverified because teleport refuses points under about 235 m.
- Owner review: `rock` and `metal` accent and vein paint on 100 m-plus rocks reads busier than the prototype's broad regions. The style constants are the approved prototype's.
- Deferred: the photographic `asteroid.png` on `plain` and custom keys (no shipped scenario or generated world spawns them); the gas giant (no production type); the flat-grey 1024 px textures embedded in the hull and turret glTF (a memory cost, not a look); wrecks, canisters, beacons and effects, which the port did not change and which have no current frame.
- Budgets already in code: planet facet target 20 m with 12 to 79 subdivisions and no LOD; atmosphere only on temperate worlds; six types; asteroid body 2 to 5 subdivisions at an 8.5 m facet; carve field 16 to 40 cells; at most 260 chips. Measured: only the deep-crater worker cost.

## Done when
- Asteroids and selected planet styles are in the game. Other audited mismatches are corrected or explicitly deferred.
- Matched in-game before/after views show the changed assets at flight distance and close up under the same lighting. Capture on isolated Xvfb with audio muted from startup. Record asset and build costs and any visual limits.
- Focused gameplay checks show that visual changes preserve the affected interactions. Review all new and changed assets against the standing convention.
