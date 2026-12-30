# Portrait sources

Generated SVG sources for the speaker portraits: a head and shoulders
on a clear background, because the UI theme draws the frame and the well. Run
`scripts/generate-campaign-portraits.py` from the repository root to regenerate
these files and the shipped PNGs under `assets/base/portraits/`. A mod that
ships faces of its own writes them under its own asset tree.

- The Long Way Home uses `player` and `wick`. The practice lessons use
  `adler` and `range-control`.
- The base bundle also provides the voices `ines`, `marlow`, and `sade`.
- The Waterworks crew includes `jonah`, `leila`, `tomas`, `rina`, `samir`, `nadia` and
  `elena`. These take their skin, hair, eyes and coat straight from the story's
  character palettes in `scripts/nova_illustration/colors.py`, so a reader of
  the book meets the same faces the illustrations use. Change a palette there
  and the game portraits follow on the next run.

The source uses a 24x24 hard-pixel grid and renders at 480x480. The dialogue box
shows a portrait large and the Comms tab shows it small. Keep faces, headsets, and role silhouettes distinct at
that final size; the crew are told apart mostly by coat colour, which is why the
palettes are shared with the story rather than re-picked.

Every PNG must also be listed in `assets/base/base.bundle.nova`, or the scenario
that names it loads without a face.
