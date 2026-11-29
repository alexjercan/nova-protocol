# Diegetic HUD: fewer chips, lock lines in the RTT, ribbon autohide

- STATUS: CLOSED
- PRIORITY: 43
- TAGS: v0.19.0, interface, hud

## User facts
Owner feedback on the in-world (diegetic) HUD, 2026-11-28. There is still
too much clutter.
- Ship status (autopilot, repair, strip, speed and the rest) becomes as
  few chips as possible, ideally one.
- Autopilot goes into the speed chip: a different colour plus a mark
  that says autopilot is on. Do not show the autopilot phase (align,
  burn and so on): "useless IMO".
- Locked-target text (name, ETA, TTI and the rest) moves into the RTT
  view, near its bottom-left edge, in 2 or 3 lines:
  - line 1: name and a short status;
  - line 2 (and 3 if needed): speed, ETA, TTI; combat facts for a combat
    lock, travel facts for a travel lock.
- Keep the "turn around" mark on the GOTO line. The number that floats on
  the line moves into the RTT view, or goes.
- Job chips (job name and distance) are fine for now.
- Keybind ribbon at the bottom:
  - a Settings toggle hides it;
  - it hides by itself after some time, and shows again for about 3 s
    after the player leaves Tab mode;
  - it shows when a keybind is highlighted for a tutorial hint;
  - a new world starts with Tab highlighted; the highlight goes after the
    player opens Tab once;
  - `Q` and `E` are missing from it; add them.
- Strip and repair status: the owner has no place for them yet ("not
  sure yet ... to not take too much space").
- "Entered sector", "objective completed" and similar notification chips
  move to the top of the screen, not the bottom.
- Bug (owner, same day): the lock progress circle scales with the locked
  target's size; on a very close target it grows, looks bad and is
  pixelated, with no antialiasing. It keeps one screen size and draws
  smooth.

## Decisions
Design page `DESIGN-diegetic-hud.html` (Artifact
https://claude.ai/artifact/JAzQ3MVzqae41bzHywaEhr, version 3).
- Owner, 2026-11-28: "the diegetic HUD looks very good ... go ahead".
  All 13 decisions in section 11 are approved as recommended (A). A plain
  running job shows its icon on the speed chip (decision 5 as drawn).
- Owner, 2026-11-28: the RTT lock lines are two lines at most; the
  `LOCK HULL-3` line dies ("kind of useless").
- Owner, 2026-11-28: decision 5 is A, a job icon with a progress ring on
  the speed chip, "like a check engine in a car".

## Delivery
1. Map the current HUD: every chip, ribbon and lock text, its owner
   (path:line), its state source and its save state.
2. Design page in this folder: mockups in both themes for the speed and
   autopilot chip, the RTT lock lines, the ribbon states and the top
   notifications. Offer options for strip and repair.
3. Build after approval, one slice per area, each with a small playable
   example and frames in both themes.
Every state that changes (ribbon seen, Tab highlight done) is saved, and
a Load gives the exact state.

## Verification
- Frames from small xvfb examples in both themes, silent
  (ALSA_CONFIG_PATH set to an empty file), never the full game.
- Unit tests for the ribbon autohide timing rules and the Tab highlight
  latch; a save round trip for the latch.

## Done when
- The HUD shows the owner-approved design; the autopilot phase text,
  the floating GOTO number and the bottom notification chips are gone.
- The ribbon has the Settings toggle, autohides and shows Q and E.
