# #876 art acceptance kit (2026-12-17)

Matched runs of the pre-port and current game binaries. Not shipped content.

## Binaries and run setup

- Pre-port: `f9a323438`, `/tmp/claude-1000/vp/bin/preport`, sha256 `3536ebeda55bc506...`
  (full hash in `binaries.txt`). Asset root: the `f9a323438` source view.
- Current: `3812cd849`, `/tmp/claude-1000/art884/bin/nova-protocol`, sha256
  `c8290d5cc1314bd1...`. Asset root: the main checkout.
- Every run: private Xvfb `:176`, Lavapipe (Mesa 26.1.4, CPU software Vulkan),
  1280x720, `NOVA_MUTE=1`, null ALSA (`alsa-null.conf`), unreachable Pulse and
  PipeWire, private HOME, XDG, config and mod-cache roots under
  `/tmp/claude-1000/t876/`. Host: i9-12900F, 24 threads. No hardware GPU run.
- Scenes: the pre-port binary loads RON; the current binary loads `.nova`
  only. Each `.nova` file is a hand-written twin of its RON file (`content
  migrate` fails on the drifted schema). Tick-1 contact positions and
  `BodyRadius` are identical in both arms for every scene, which proves each
  twin. The hauler `look = { style = "base/salvage" }` restates the pre-port
  design style.

## Gate 1: radar lock and gravity (`lockgrav/`)

- Driver: `drive_lockgrav.py`, `--norender --channel step --record`, plan
  `lock`. Stops every 10 ticks to 240, `targeting.radar_hold` from tick 240
  to 420, then stops every 30 ticks to 720. Each stop records ship position,
  velocity, well, locks, radar and contacts (`trace.jsonl`).
- Scenes: `lockgrav.content.ron` / `lockgrav.nova`.
  - `lg_rock`: Target Rock, radius 15, seed 20261217, about 5 degrees off the
    centre ray. Massive planet Kestrel (600 m, mass 10000) off screen.
  - `lg_planet`: Kestrel about 13 degrees off the ray. Drift Rock metal r 8.
  - Off-ray placement means only a hull hit can pick the body, not the
    anchor tolerance.
- Runs: 2 per arm per scene. `compare_lockgrav.py` output in
  `lockgrav/compare-*.txt`.

| Scene | Arm | First travel lock | dwell_needed | Well | Repeat spread (ship) |
| --- | --- | --- | --- | --- | --- |
| lg_rock | pre | tick 290, Target Rock | 0.6089 | PLN-1 from tick 10 | 0.000 m |
| lg_rock | post | tick 290, Target Rock | 0.6089 | PLN-1 from tick 10 | 1.398 m |
| lg_planet | pre | tick 295, Kestrel | 0.6582 | PLN-1 from tick 10 | 0.000 m |
| lg_planet | post | tick 295, Kestrel | 0.6582 | PLN-1 from tick 10 | 0.000 m |

- Cross arm, max ship separation over 720 ticks: lg_rock 1.405 m (run 1) and
  0.502 m (run 2); lg_planet 0.020 m (both runs). Body BodyRadius: Target Rock
  73.1254 m, Kestrel 632.9999 m, Drift Rock 40.6471 m, equal in both arms.
- The current-arm lg_rock spread comes from run 1 starting one fixed step
  early: `|v|` at tick 10 is 1.020 m/s there and 0.918 m/s in the other three
  runs. Run 2 of each arm matches to 0.001 m/s through tick 300. The cross-arm
  difference is inside the current arm's own repeat spread.

## Gate 2: matched views (`*.jpg`, `captures/`)

| Pair | Scene, tick | Shows |
| --- | --- | --- |
| `pre-field-299.jpg` / `post-field-299.jpg` | vp_field, 299 | Flight range: 5 rocks, 2 planets, hauler |
| `pre-planetclose-299.jpg` / `post-planetclose-299.jpg` | vp_planet, 299 | Close: barren and temperate worlds |
| `pre-rock-1-240.jpg` / `post-rock-1-240.jpg` | lg_rock, 240 | Close: the Target Rock and hauler |
| `pre-planet-1-240.jpg` / `post-planet-1-240.jpg` | lg_planet, 240 | Close: Kestrel and Drift Rock under way |

- Same scene file pair, light rig, cubemap, seed, pose, tick and 1280x720.
  Camera at the tick-300 stop, both scenes: pre (-0.0469, 5.195, 20.1747),
  post (-0.0454, 5.1944, 20.1775) engine units (about 0.03 m apart), same
  rotation.
- vp_field uses the tracked pre-port RON (`../ingame/visual_proof.content.ron`)
  with the quarry at y 6 m in both arms. The earlier report pair put the
  quarry at y 6 m (pre-port) and y 24 m (final), so it was not matched.
- Hauler cladding and greebles differ between arms; that change is not part of
  the port.

## Gate 3: performance (`perf/`, `perf-summary.txt`)

- Runner: `perf.sh`, windowed, `NOVA_AUTOPILOT=1`, probe warm-up 60 frames,
  300 measured frames, present `immediate`, census at frame 90, fixed loop
  pinned to 1 step per frame (`NOVA_PROBE_MAX_DELTA=0.015625`), render
  diagnostics on, deadline 900 s. 3 reps, order per rep: pre field, post field,
  pre roster, post roster. Host otherwise idle.
- Scenes: vp_field (above) and `pp_roster.*`: the five production planet
  configs and three field rocks (25, 60, 120 m), with 1 m sentinel rocks
  between planets.
- All 12 runs: exit 0, 0 errors, 0 panics, fixed steps 1 per frame for 300 of
  300 frames, 0 owner PipeWire clients in 239 checks.

Lavapipe CPU software rendering only (Xvfb). These are not hardware GPU numbers.
Values: mean of 3 runs [min..max].

| Scene | Arm | Frame mean ms | framecost gpu ms | main world ms |
| --- | --- | --- | --- | --- |
| field | pre | 164.1 [163.1..165.4] | 140.4 [139.8..141.5] | 8.8 [8.8..8.9] |
| field | post | 156.0 [155.4..156.3] | 132.0 [131.2..133.0] | 9.6 [9.4..9.7] |
| roster | pre | 376.0 [369.9..386.6] | 353.4 [347.8..364.6] | 10.5 [10.4..10.6] |
| roster | post | 289.3 [284.0..297.3] | 265.9 [261.6..272.9] | 11.7 [11.5..11.9] |

Draw-count proxy (census at frame 90; identical in all 3 reps):

| Scene | Arm | mesh_instances | distinct_meshes | distinct_materials | image_assets |
| --- | --- | --- | --- | --- | --- |
| field | pre | 817 | 245 | 77 | 189 |
| field | post | 731 | 234 | 83 | 189 |
| roster | pre | 824 | 252 | 77 | 189 |
| roster | post | 738 | 241 | 83 | 189 |

- Per body: every rock and planet is 1 instance in both arms. A temperate
  world is 2 instances in the current arm (the atmosphere shell). The rest of
  the difference is the hauler: cladding and greeble rows (not the port).

Rock build, trace line `prepare_asteroid_geometry` (pre: "meshed and hulled";
post: "built and hulled"), ms, 3 reps:

| Rock | pre | post |
| --- | --- | --- |
| 1 m sentinels (18 samples) | 2.6 [2.2..4.0] | 3.6 [3.3..5.9] |
| field r 8 m, seeds 101/202/303/404 | 2.5 to 4.1 | 3.8 to 4.8 |
| rock r 25 m, seed 31 | 14.9 [13.7..16.7] | 24.1 [23.9..24.4] |
| metal r 60 m, seed 32 | 13.9 [13.8..14.1] | 34.6 [34.3..35.0] |
| ice r 120 m, seed 33 | 13.8 [13.7..13.8] | 38.2 [36.8..40.8] |

- Scene build window (hold_for_scenario_load to release_when_scenario_is_built):
  field 2474.4 [2467.5..2478.7] pre, 2525.0 [2511.4..2548.8] post; roster
  2982.3 [2972.6..3001.5] pre, 3529.4 [3470.0..3647.5] post.
- Planet build per planet: blocked. Neither binary times `prepare_planet`.
  `samply` refuses with `perf_event_paranoid=2`. Sentinel brackets
  (`parse_perf.py`) hold a one-time stall of 1.4 to 1.8 s, which falls on
  the 600 m world in pre-port and the 900 m world in current. They are not a
  planet build time.

Triangle counts (derived from code, not counted at runtime):

| Body | Subdivisions | Triangles |
| --- | --- | --- |
| 600 m barren (body 633 m) | 34 | 24,500 |
| 900 m temperate (body 945 m) | 51 | 54,080 plus coast splits |
| 1350 m ice (body 1410.75 m) | 77 | 121,680 |
| 1900 m barren, 2600 m greenhouse | 79 (cap) | 128,000 each |
| rock r 6 or 8 m | 2 | 320 |
| rock r 15 m | 3 | 1,280 |
| rock r 25 m | 4 | 5,120 |
| rock r 120 m | 5 | 20,480 |

- Planets: `planet_subdivisions` (`crates/nova_scenario/src/objects/planet_surface.rs:38`),
  20(n+1)^2 triangles for Bevy `ico(n)`. Pre-port uses the same target and
  cap (`planet_surface.rs:74`, `:91` at `f9a323438`). Pre-port shares
  vertices (10(n+1)^2+2); current is flat, 3 vertices per triangle.
- Rocks: `asteroid_body.rs:285`, 20*4^s triangles. The pre-port draws the
  surface-nets field mesh; its count is not measured.
- Texture: current stock paint clears the rock texture
  (`asteroid_surface.rs:101`); the pre-port rock samples
  `base/textures/asteroid.png`, 736x736 RGB, about 2.07 MiB as RGBA8 without
  mips. `image_assets` is 189 in both arms: the port adds no image asset.
  That the current arm still holds `asteroid.png` is inferred from the equal
  count and the kept `AsteroidTexture` handle, not checked per image.
  Per-image GPU bytes are not measured.

## Files

- `drive_lockgrav.py`, `compare_lockgrav.py`, `perf.sh`, `parse_perf.py`:
  drivers and parsers. `alsa-null.conf`: null ALSA config.
- `lockgrav.*`, `visual_proof.nova`, `pp_roster.*`: scenes.
- `lockgrav/<run>/`: trace, snapshot at tick 420, audio audit, trimmed log.
- `captures/<run>/`: trace, audio audit, log for the view pairs.
- `perf/<run>/`: probe JSON, census, frame times, audio audit, binary hash,
  trimmed log.
- Driver audio audits also list one unnamed unix socket per game process
  (peer not recorded; likely the X11 client socket). 0 owner PipeWire clients
  in every check.
