# Migrate game graphics to the Chunky Facet art style

- STATUS: OPEN
- PRIORITY: 60
- TAGS: v0.19.0

## User facts
- The Chunky Facet art direction is approved. Use it as the project convention for new and changed in-game objects, meshes, textures, and materials.
- Bring existing visuals into line where needed, including geometry, detail density, palette, materials, and textures. Keep assets that already fit.

## Delivery
- Use `docs/art-direction.md` as the standing convention. The illustrated review at `docs/art-direction-design.html` contains private reference images with unknown licences. Do not publish those images.
- Audit representative ships, stations, asteroids, planets, and other world objects in the current build. Record what already fits and what should change, with rendered evidence. Group changes by asset family.
- Use the approved faceted asteroid prototype as a reference. Its production port is separate; do not duplicate it. Planet terrain, water, and atmosphere generation are separate design work.
- Preserve gameplay, collision, scale, placement, targeting, and existing faction and hazard cues. Do not change asset IDs or save formats as part of this visual migration.

## Done when
- Existing visuals are reviewed and mismatches are corrected or explicitly deferred.
- Matched in-game before/after views show that the changed assets fit the convention at flight distance and close up, under the same lighting. Capture on isolated Xvfb with audio muted from startup.
- New and changed assets are reviewed against the standing art convention.
