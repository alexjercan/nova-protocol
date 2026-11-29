# Map detail panel: pick image and job links

- STATUS: CLOSED
- PRIORITY: 42
- TAGS: v0.19.0, interface

## User facts
- Owner, 2026-11-28: the Map detail side panel gets an image at the top
  for a picked objective, asteroid, planet, ship, station and the rest.
  An objective links to its job, so the player knows which job it is.
- Owner rules that apply: game icons and images kept as they are; UI
  implies state with no prose; plain labels; dense layout; the theme
  owns every look; no diplomacy on the Map; everything saves.

## Decisions
- Owner, 2026-11-28: the design page `DESIGN-map-detail.html` in this
  folder (Artifact https://claude.ai/artifact/JUC1wD995VD8E2qhXDqm7P,
  version 1) "looks very good; go ahead". All 12 decisions in its
  section 7 are approved as recommended (A):
  1. Image well 336 x 168 (2:1) under the head.
  2. A pick camera on the real body, posed by the target inset rule
     shared from `nova_hud::preview`.
  3. A still render; the camera stops after it.
  4. No art: the pick's own icon at 64 px in the same well.
  5. A body a held job points at: the head names the job (`JOB-n`,
     title, kind, state); the body moves to a Target row. A station
     keeps its head and gets a `JOB-n` tag per job.
  6. Local blip label `JOB-n`; `OBJ-n` stays for scenario markers.
  7. One Open in row per job; Jobs opens that job.
  8. Sectors job mark rows add `JOB-n` and a Jobs verb; reward and the
     Jobs here row die.
  9. The Jobs page shows `JOB-n` in Assigned rows and the detail head.
  10. Show on map opens the Sectors job mark with that job's row lit.
  11. A station picked in Sectors that is not streamed shows its icon.
  12. Map and Jobs picks save in a new interface record **(breaking)**.

## Delivery
Slices from section 8 of the design page, in order:
1. Kit `image_well` in `nova_ui` and the 64 px icon fallback.
2. Pick camera and the image block for every pick kind.
3. Job links: head, Target row, Open in rows, `JOB-n` blip, job mark
   rows, `JOB-n` on the Jobs page, Show on map lights the row.
4. Save the interface record.
5. Wiki interface page and changelog.
Each slice ships its playable example change, frames in both themes,
its wiki lines and one changelog entry.

## Verification
- Frames from `map_sectors_sandbox` under Xvfb and lavapipe, silent
  (empty ALSA config), in both themes, kept in `frames/`.
- Unit tests for the body-to-jobs lookup; a save round trip for the
  interface record; save_continuity state rows.

## Done when
- Every pick kind shows a render or its icon in the well, in both
  themes, proven by frames.
- A job-marked body names its `JOB-n`, and one press opens that job on
  the Jobs page; Show on map lights the job's row.
- A Load gives the same Map view, picks and Jobs pick. Delivered as: the
  Map clears its view and picks on every close and every save runs closed,
  so a Load matches a game that never exited; the Jobs pick is saved.
