# Investigate floating origin for distant-coordinate jitter

- STATUS: CLOSED
- PRIORITY: 35
- TAGS: v0.19.0

## User facts

- At large world coordinates, the scene shakes even at rest. The user sees it on objects and on distance and path gizmos, including docking guides. Investigate whether chunk-based loading permits an invisible coordinate shift.

- Reproduction suggestion: teleport to a position around 90% of the world's extent and observe the scene at rest. This has not been run.
- Record for v0.19.0 only. Do not start or add it to the session queue without a later request.

## Candidate, not approved for implementation

- Compare a render-only rebasing fix with a floating simulation origin. The latter keeps stable sector IDs plus local offsets and shifts the loaded scene by the same amount at a controlled boundary. It does not teleport only the player.
- `crates/nova_events/src/generated.rs:69` derives sector ownership from floating positions and `centre` converts integer sector indices to f32; `crates/nova_world/src/streaming.rs:719` consumes the result. Audit the coordinate boundary before choosing a design.
- Trace transforms, physics bodies and joints, velocity/interpolation, camera and effects, predictions and locks, streaming, Map and Save/Load. Keep world size and authoritative identities unchanged.

## Done when

- Reproduce the reported shake with the same setup near origin and far away; distinguish render jitter from physics or simulation drift.
- Recommend the narrowest fix backed by measurements. For a rebase proposal, specify ownership and timing plus proof through sector crossings, docking, active navigation, and Save/Load without visible discontinuity. Obtain approval before gameplay or schema edits.

## Finding: translation fix validated in a disposable fixture

The #941 fixture ran at `03bc5b37d`. Its artifacts are in `/tmp/nova-941.J5NpbP/`: `RESULTS.md`, `provenance.txt` (commit, hashes, commands, toolchain), `lerp-check.txt`, `samples.jsonl` per run and `inspection/`. They are temporary and are not in the repository. The fixture has two hulls at rest and no input. The whole scene is placed at spawn near the origin, at 72 km and at 3,600 km. Windows: approach frames 310-499 (107 fixed ticks, 190 render frames) and docked frames 730-869.

### Evidence

- Physics did not drift. In the approach window all positions and rotations were constant and all velocities were exactly zero. Docked: one joint, both bodies asleep, constant anchor residuals of 1.27 / 7.58 / 7.59 um.
- The render moved. Rendered root span, peak-to-peak: spar 0.000019 / 0.0098 / 0.3125 m; tender 0 / 0.0049 / 0.349 m (near / 72 km / 3,600 km).
- Each axis of a rendered hull translation is the constant physics value or one f32 ULP above or below it. At 3,600 km the tender x is 215999.984375 or 216000.0 u (1 ULP = 0.156 m), and z is 288000.0 or 288000.03125 u (0.3125 m). The spar x takes three values at -1, 0 and +1 ULP. Near the origin the spar z also takes +-1 ULP, but that ULP is 9.5e-6 m. The error is always one ULP, so its size grows with distance.
- `lerp-check.txt` reproduces all 190 rendered positions of each hull in each run with `p * (1 - t) + p * t` in f32. The overstep `t` comes from the same frame.
- Source of the error: `bevy_transform_interpolation` 0.6.0 `ease_translation_lerp` (`src/lib.rs:571-589`) writes `start.lerp(end, overstep)`. glam 0.33.12 `Vec3::lerp` (`src/f32/vec3.rs:990`) is `self * (1.0 - s) + rhs * s`. Its doc says that it "may not preserve equal inputs exactly". Avian 0.8.0 adds this plugin through `PhysicsInterpolationPlugin` (`src/interpolation.rs:266-271`). Nova adds `PhysicsPlugins` at `crates/nova_gameplay/src/plugin.rs:54`. Avian runs in f32: no crate manifest enables its `f64` feature.
- How the error spreads: the chase camera anchors on the eased player `Transform` (`crates/nova_ship/src/camera/framing.rs:51-61`) and looks at it (`crates/nova_ship/src/camera/chase.rs:298`). Camera translation stayed constant. At 3,600 km its rotation spanned 0.0231 deg, so the whole frame moved: the fixed world witness by 0.160 px, the spar root by 0.661 px and the docking guide endpoints by up to 0.113 px. The guide reads Avian `Position` (`crates/nova_ship/src/sections/docking_section/port.rs:203-209`, `crates/nova_hud/src/docking_sight.rs:318`). Its world pose stays fixed, so the camera causes its motion on the screen.
- Frames: `inspection/three-radii-diff.png` shows the f0310 to f0311 difference, x5. Near: no difference. 72 km: 4 isolated pixels. 3,600 km: 582 pixels along the hull edges, the port ring and the guide. `inspection/near-far3600-guide.png` shows the same composition at both radii, with edge stepping in the far frames.
- The rendered spar rotation took 5 distinct values, max 5.1e-6 deg apart, at all three radii. It does not scale with distance. It is not the target.

### Limits

- This is one synthetic fixture, placed at spawn. Not run: the owner's save, a teleport to 90% of the world extent, streaming, sector crossing, gravity wells, manual input, active navigation, Save/Load and moving bodies at distance. 3,600 km is a stress point (90% of the 4,000 km advancement saturation), not a world edge. Base Open World is unbounded.
- Software rendering only (lavapipe/llvmpipe). Projections were computed on the CPU. Neither GPU world-space precision nor the stippling in the 3,600 km inset was isolated.
- The owner's report is not diagnosed. The fixture shows one mechanism that matches "shakes at rest". It does not show that this is the only cause in the owner's save.
- No intervention was built or tested. All effects of the candidate below are predictions.

### Candidate, not approved for implementation

End state: when an eased body's translation start and end are bit-equal, it is shown at exactly `end`. All other easing keeps the upstream output. Rotation, scale, physics, `Position`, `PositionCarry`, save fields, sector IDs and world size do not change. Nothing is deleted.

Owner: `nova_gameplay`, beside `PositionCarryPlugin`, added after `PhysicsPlugins` in `NovaGameplayPlugin`. The crate already depends on `bevy_transform_interpolation` (`crates/nova_gameplay/Cargo.toml:17-22`).

```rust
fn hold_unchanged_translation(
    mut bodies: Query<
        (&mut Transform, &TranslationEasingState),
        (Without<NonlinearTranslationEasing>, Without<NoTranslationEasing>),
    >,
) {
    for (mut transform, easing) in &mut bodies {
        if let (Some(start), Some(end)) = (easing.start, easing.end)
            && start == end
        {
            transform.translation = end;
        }
    }
}

app.add_systems(
    RunFixedMainLoop,
    hold_unchanged_translation
        .after(TransformEasingSystems::Ease)
        .before(TransformEasingSystems::UpdateEasingTick),
);
```

```text
FixedLast: end = Position -> RunFixedMainLoop: Ease (lerp) -> hold (start == end ? end) -> UpdateEasingTick
  -> PostUpdate propagation -> chase anchor and look-at, WorldObserver GlobalTransform, Save capture
```

- Ordering: the write must come before `LastEasingTick`. If it does, `reset_easing_states_on_transform_change` (`bevy_transform_interpolation` `src/lib.rs:487`) does not read it as a teleport. The written value equals `end`, so that reset cannot fire on it in any case.
- Must fail loudly: nothing new. The rule has no fallback and no new input. An entity without both endpoints keeps the upstream behavior.
- Not chosen: a `[patch]` of the upstream crate to use `lerp_monotonic` changes the moving output of every eased entity. A per-axis select changes moving bodies on their still axes. No measurement supports either yet. Reconsider them only if the moving check below shows a lerp residual.

Bodies affected (they carry `TransformInterpolation`): ship roots `crates/nova_scenario/src/objects/spaceship.rs:589`, asteroids `crates/nova_scenario/src/objects/asteroid.rs:478` and `:932`, planets `crates/nova_scenario/src/objects/planet.rs:150`, wreck fragments `crates/nova_ship/src/sections/integrity.rs:305` and `:699`, cargo intake `crates/nova_ship/src/sections/cargo_intake_section.rs:348`, `:467` and `:618`, torpedoes `crates/nova_ship/src/sections/torpedo_section/bay.rs:356`, railgun rounds `crates/nova_ship/src/sections/railgun_section/firing.rs:242`, turret bullets `crates/nova_ship/src/sections/turret_section/firing.rs:374` and `:1280`, resumed rounds `crates/nova_gameplay/src/rounds.rs:375`. Rounds normally move every tick, and a resumed round has `end: None`, so they keep the upstream path.

Readers of the eased pose (blast radius):

- The chase framing and look-at above.
- Sector tracking: it reads the `GlobalTransform` of the `WorldObserver`, which is the player ship (`crates/nova_world/src/streaming.rs:714-717`, `crates/nova_world_base/src/lib.rs:715-727`). A ship at rest on a cell face stops alternating by one ULP. This is unverified.
- Save: it captures the eased `Transform` and the easing ends (`crates/nova_ship/src/camera/resume.rs:250-266`, `crates/nova_world_base/src/save/shown.rs:346-352`), and Load restores them. A save taken at rest then stores the physics pose. The format does not change.
- The turret muzzle check composes the muzzle from the eased ship transform (`crates/nova_ship/src/sections/turret_section/firing.rs:1509`).

Verification for the candidate (not run):

1. Unit or ECS asserted example in `nova_gameplay`. A body with `start == end` at (216000, 0, 288000) u shows exactly `end` for several overstep values. Keep the pre-change +-1 ULP output as the before artifact. A body with `start != end` still matches `start.lerp(end, t)` bit for bit (moving regression).
2. A paired at-rest rerun of the #941 fixture with only this change, at the same placements and with the same frame steps. Expected: rendered roots equal physics on all 190 frames; chase rotation span 0; witness and guide projection span 0; the f0310/f0311 ROI difference near the near-origin baseline. Inspect the inset separately.
3. A moving check at 3,600 km: a hull at constant velocity, including a speed under one quantum per tick. Record the rendered step pattern and the jitter in the camera, guide and distance instruments. The result decides the next step below.
4. Acceptance near the origin and far away, through `nova-probe` or `nova-bench`. Sector crossing: one `SectorCrossed` per crossing and no `CurrentSector` flicker at rest on a face. Docking: approach, dock and undock with a steady guide and an unchanged joint residual. Active navigation: lock and path gizmos steady. Save/Load at rest and while moving: the apply frame shows the saved frame, no easing reset and no visible jump.

### Matched candidate proof (#956)

The fixture held the exact endpoint when translation easing had two equal endpoints. At 3,600 km, this reduced the tender and spar position spans from 0.349 m and 0.3125 m to zero, the chase-camera rotation span from 0.0231 degrees to zero, and docking guide endpoint movement from 0.113 px to zero. The same spans went to zero near the origin and at 72 km. Matched physics rows, including the dock joint residual, were bit-identical. At 12 m/s, all 190 sampled translation endpoint pairs differed, and every rendered position was bit-identical to the original blend. At 0.5 m/s, only within-run checks are valid because the runs were one tick apart; the underlying 0.156 m physics steps remain.

The fixture ran the correction after easing and before the easing tick was recorded. Camera and transform propagation observed the corrected pose. A separate exact-equal rotation experiment removed the remaining port-ring pixel flicker at rest, but did not exercise a spinning body. Keep rotation out of the first production slice. The owner's save was not tested.

Evidence: `/tmp/nova-956.dbQtyp/RESULTS.md`, `summary.json`, `frame-stats.json`, schedule dumps and inspected frames under `inspection/`. All 13 runs used private Xvfb, software rendering and startup-muted null audio. No production code, coordinates or save formats changed.

### Production verification (#958)

`crates/nova_gameplay/src/easing_endpoint.rs` now preserves equal translation endpoints after easing and before the tick is recorded. Moving, nonlinear and opted-out interpolation are unchanged, as are rotation, physics coordinates and save format.

The production plugin eliminated measured translation drift at all three fixture distances. The 12 m/s control matched the original blend on all 190 frames; physics was bit-identical in each at-rest pair. The docking and navigation probes and two focused Save/Load continuity tests passed. A live New Game check crossed one sector boundary near the start and one at 3,600 km in both builds. Each crossing emitted one event and loaded the expected 125-cell window. With the fix, four stationary seam placements produced no crossing in 400 frames each; with it disabled, two of those placements emitted 84 and 20 crossings. The standard sector probe panicked during catalog setup in both builds, so the live check supplies the crossing evidence.

Evidence: `/tmp/nova-956.dbQtyp/960/RESULTS.md`, inspected frames under `inspection/`, and sector traces under `cross/`. Far navigation and Save/Load were not exercised end to end. Rotation easing and slow-motion physics quantization remain. The reported save was not tested.

### When to escalate

- Render-relative projection: consider it only if, after this fix, the physics relative pose is stable but the screen still moves. Examples: a residual chase, instrument or inset motion at rest; a GPU world-space precision effect; jitter in a uniformly moving view that the physics poses do not have. It changes only the presentation path.
- Simulation rebase: consider it only if the authoritative f32 quantum itself is visible or matters to gameplay. `PositionCarryPlugin` (`crates/nova_gameplay/src/position_carry.rs:1-20`) keeps the average motion exact, but at 3,600 km `Position` stays on a 0.16-0.31 m grid. Render-relative projection cannot add precision that `Position` does not have. Triggers: visible stepping of slow far motion in check 3; docking tolerance or joint/contact residuals near the quantum; cell ownership errors in `SectorCoord::containing` (`crates/nova_events/src/generated.rs:69`). A rebase needs a fixed-tick ownership boundary, stable sector IDs mapped across it, and one-tick shifts of all world-space state (bodies, predictions, locks, navigation paths, Map, save poses). It must pass the continuity checks in item 4. The current measurements (7.6 um joint residual, no drift) do not support it.
