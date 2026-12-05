# Weave menu camera: framing proposal (scratch, not applied)

## Owner of the camera
- `crates/nova_authoring/src/base_content/scenarios/main_menu/weave.rs:178`
  `backdrop_camera(Meters3::new(0.0, 1_010.0, 3_380.0))`.
- `main_menu/shared.rs:64-70` `backdrop_camera(position)`: `SetCamera`,
  `blend: None`, `look_at: Meters3::ZERO`. Shared by every menu backdrop, so
  the look-at cannot change per scene without a new parameter (not proposed).
- Projection: Bevy default perspective, vertical FOV 45 deg. Window in the
  runs: 1024x768 (4:3).
- The change is ONE position literal in `weave.rs`. Marks, clearances, the
  150 s timer, other backdrops, the shared helper, and the gameplay camera stay
  unchanged.

## Calibration (no new captures)
- Pinhole model, camera (0, 1010, 3380) m, look at the origin, +Y up, FOV 45,
  1024x768. It predicts the 3 visible NAV beacons in `weave-ship-1` at
  (526,503) (181,312) (518,291) px; measured (525,502) (180,312) (518,291).
- Panel rectangles, measured from the same frames (window px):
  - menu panel x 704-986, y 213-727
  - left cards (NEW PILOT + FIELD NOTE) x 39-450, y 508-728

## Route projection (straight legs, 40 samples a leg; detours not modelled)

| Camera (m) | Dist m | Route samples in open view | Route box px (x0,y0,x1,y1) | Rocks in open view (of 34) |
|---|---|---|---|---|
| current (0, 1010, 3380) | 3528 | 61% | (-12,291,777,888) 789x597 | 19 |
| old marks, current camera | 3528 | 64% | (11,377,767,733) | - |
| A (600, 2400, 3000) | 3888 | 75% | (62,216,760,774) 698x558 | 20 |
| B (-1000, 1600, 4200) | 4604 | 80% | (157,297,703,773) 546x476 | 22 |
| C (1200, 1900, 4400) | 4941 | 85% | (166,295,704,677) 538x382 | 25 |

- Current camera, per mark: 0 behind the menu panel; 3 below the frame
  (y 888); 4 off the left edge (x -12); 5 behind the cards; 1 on the bottom
  edge (y 763 of 768). Open: 2, 6, 7, 8, 9.
- C, per mark: all open except 3 (267,677) and 5 (234,510), which fall
  behind the left cards. 0 sits on the menu panel's left edge (704,386).
- The old mid-band marks were 64% open under the current camera, so the old
  scene also hid part of the loop; the new marks add the bottom-edge loss.

## Recommendation
- C: `backdrop_camera(Meters3::new(1_200.0, 1_900.0, 4_400.0))`. It takes
  the route from 61% to 85% in open view, with no part off-frame. Cost: the
  camera is 1.4x farther away, so the tug and rocks draw at about 0.7x
  their current size.
- The remaining 15% is behind the left cards (fresh state). See the window
  size and menu state section for 1280x720 and the returning player.

## Status
- Main, 2026-12-01: C approved as a menu-only CANDIDATE for one regen/lint
  and one rendered proof run, in a later gate slot. Not accepted footage.

## Window size and menu state (offline, `cam_eval2.py`, `cam-eval2-out.txt`)
- Panels at 1024x768 fresh are measured. The rest come from `nova_menu`
  layout code: menu card 282 px wide at right/bottom 40
  (`menu_ui.rs:405,434-457`); aside at left/bottom 40, width min(520, 40% W)
  (`training.rs:200,324-341`).
- Returning player (ESTIMATES, not measured): a save adds the Continue group
  to the card (`load_screen.rs:520-558`: 40 px button, 4 px gap, 12 px
  caption, plus 8 px group gap, about +67 px). The training offer is gone
  once answered (`training.rs:1525-1580`); the field note stays unless
  switched off in Settings. Note height 96 px as at 1024 (the text rotates).
- Onboarding persistence is not touched; the proof only records which
  state the frames show.

Route samples, share by region (open / off-window / menu card / left cards):

| Layout | current (0,1010,3380) | C (1200,1900,4400) |
|---|---|---|
| 1024x768 fresh | 60 / 8 / 15 / 16 | 84 / 0 / 1 / 15 |
| 1024x768 returning | 72 / 8 / 15 / 4 | 95 / 0 / 1 / 4 |
| 1280x720 fresh | 74 / 6 / 0 / 20 | 81 / 0 / 0 / 19 |
| 1280x720 returning | 89 / 6 / 0 / 5 | 95 / 0 / 0 / 5 |

- Marks (. open, X off, M menu, C cards):
  - current 1024 fresh: 0:M 3:X 4:X 5:C; 1280 fresh: 3:X 5:C 7:C.
  - C 1024 fresh: 0:M 3:C 5:C; 1280 fresh: 3:C 5:C; returning: 3:C only.
- What C fixes: the off-window share (6-8% to 0) and the menu-card share
  at 1024 (15% to 1%). What it does not fix: the left cards. Marks 3 and 5
  (low marks) stay behind them in the fresh state; mark 3 also when only the
  note shows. Do not claim every low leg is visible.
- Size: route median 25.3 to 17.2 px per 100 m at 1024 (0.68x); 23.7 to
  16.1 at 1280. Tug pixel size is not modelled; the run measures it.
- Grid search by WORST share over the 4 layouts (`cam_search2.py`,
  off-window 0): at >= 17 px/100 m the best is (1200, -600, 5200), 83.5%
  worst vs C's 81%. Not proposed: the camera sits at band height, so the
  ring reads edge-on and loses the loop shape, for 2.5 points.

## Proof plan (gate slot from main; existing binary, content regen only)
- Change: the one position literal in `weave.rs:178` and the camera
  comment at `weave.rs:173-176` (measured numbers, not the stale
  (0, 1,270, 4,250) m). Regen, lint. Course, timer, other scenes, the
  shared helper and the gameplay camera unchanged; diff checked to show it.
- One normal shipped 150 s run, isolated Xvfb, 1024x768, the same runner and
  frame spacing as `weave-ship-1`, sandboxed fresh profile (so fresh state).
- Judge, against `weave-ship-1` frames at matched route points (same leg,
  same time from start, since the tug timing is unchanged):
  - beacons at C's predicted px (calibration holds);
  - each leg tagged by where the tug is: open, behind the menu card, behind
    the left cards, or off-window. Off-window must be gone; card occlusion
    on legs 2-5 is expected and reported, not counted as a pass;
  - tug size in px (bounding box from background difference) on a high and
    a low leg, both cameras;
  - no stretch over about 20 s with the tug visible and not moving.
- Returning state: the 1024 run shows only the fresh state. The returning
  layout is the model above plus the frame's real card rectangle; a second
  profile state is not rendered unless main grants it.
- 1280x720: model only, unless main grants a second run.
- Reject if: the tug is not readable at C's size, or it looks stuck for long
  intervals, or the beacons miss the prediction (model wrong).

## Limits
- The model ignores detours (up to ~450 m off a leg). Panels other than
  1024x768 fresh are derived from layout code, not measured.
- Rock coverage uses the logged centres only.
