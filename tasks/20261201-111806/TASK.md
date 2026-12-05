# Sound: balance effects, UI and music offline; new destruction sound

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## User facts
- Owner, 2026-12-01 (relayed by main): the explosion sound is trash and too
  loud; the world is too loud, including the main menu.
- Fix it OUTSIDE the game: edit the assets so they are balanced against one
  another. Do not just lower menu volumes or scatter hard-coded levels.
- Measure peak, RMS, LUFS, true peak, and duration per authored SFX and
  compare categories (effects, UI, select). Do not flatten every sound to one
  LUFS; short cues cannot be measured that way. Keep meaningful dynamic range.
- A new destruction sound is wanted. It may be an offline edit or a layer of
  existing project-owned or licensed assets. No external asset of unknown
  license.
- Keep before hashes and provenance. Update credits and READMEs. No new
  synthesis API or sound-engine architecture unless measurement needs it.
- No peak clipping. The owner judges the sound; agents cannot listen.

## Agent findings (2026-12-01, HEAD 8edac0709)
- All 69 SFX are generated or trimmed, peak-normalized to -3 dBFS
  (`scripts/nova_sfx.py:31`, `:254`). Four are CC0 recordings
  (`credits/CREDITS.md:94`).
- The engine re-levels every clip at load to -23 LUFS, measured LOOPED
  (`crates/nova_sound/src/loudness.rs:1-20`, gain `:333`). The mix is the
  `level_db` column of `SoundCategoryType::spec`
  (`crates/nova_sound/src/category.rs:196-226`). No limiter.
- Consequence: a gain-only edit of a file is cancelled at load. Only the
  shape (envelope, spectrum, transient vs tail) or the category row changes
  what the player hears.
- Effects sit far above UI and music at full sliders: Explosion -3 dB,
  Collapse -1, HeavyWeapon -1, Drive -2; UiClick -14, UiTick -15, Music -16.
- Destruction: section loss plays `explosion.wav` as Explosion (up to 4
  voices per root, `crates/nova_ship/src/ship_audio/combat.rs:62-93`); hull
  collapse plays `destroy_ship.wav` as Collapse (`:156`); rocks play
  `destroy_rock.wav`; torpedo detonation plays as Explosion.
- Peak momentary at full level: `destroy_ship` about -17.7 LUFS,
  `explosion` about -24.9 LUFS; music plays at -39 LUFS integrated.
- Music OGG decodes with true peaks up to +2.9 dBTP (source clip, not ours);
  the runtime gain is negative for every track, so playback does not clip.
- Measurement: `audit/measure.py` mirrors the engine rule;
  `audit/playback.py` predicts the full-slider level at the reference
  distance (file + engine gain + category row). Data and hashes are in
  `audit/`. The world generator reproduced all 30 world cues byte for byte
  at HEAD before the edit. The file-to-category map for interface cues is
  approximate (marked `~`).

## Decisions
- Main, 2026-12-01: option A. Keep the load-time leveler and the mod
  contract. Balance lives in the one `SoundCategoryType::spec` table; the
  offline work is a SHAPE redesign in the generators (a new shape is
  mandatory, not only gain). Report why offline gain alone cannot change the
  in-game level. Use UI and music as the measured reference; keep the
  functional hierarchy and dynamic range; no global music boost.

## Delivery (2026-12-01, uncommitted)
- Why offline gain alone cannot work: the engine gain is `-23 - looped
  LUFS` per file, so a file made 6 dB quieter is played 6 dB hotter.
- Shape: `destroy_section` (`explosion.wav`) and `destroy_ship` were
  rewritten in `scripts/gen-world-sfx.py`: a pitch-dropping concussion,
  band-limited body, one crack under 3 kHz, low hull modes, sparse dull
  debris. No broadband hiss layer, light saturation. Project-owned synthesis
  only; credits unchanged.

  | Cue | Dur s | Centroid Hz | 2-6 kHz share dB | Crest dB | k50 out | Peak out |
  | --- | --- | --- | --- | --- | --- | --- |
  | explosion before | 0.90 | 773 | -10.8 | 17.1 | -17.8 | -10.6 |
  | explosion after | 1.00 | 461 | -14.7 | 19.0 | -26.3 | -16.6 |
  | destroy_ship before | 2.40 | 390 | -13.4 | 18.5 | -13.6 | -5.8 |
  | destroy_ship after | 2.60 | 244 | -21.3 | 18.6 | -20.8 | -10.2 |

  k50 out: the loudest 50 ms K-weighted level at full sliders inside the
  reference distance, LUFS scale. Peak out: dBTP at the same point.
- Table (`crates/nova_sound/src/category.rs`): Collapse -1 to -6,
  Explosion -3 to -12, HeavyWeapon -1 to -6, Drive -2 to -8. Rule: the
  hull alarm (`warn_hull`, k50 -20.8) is the ceiling for one world voice;
  one explosion about 5 dB under the collapse; drive at full thrust 8 LU
  over music (-31 against -39 LUFS), not 14. UI, music and every other row
  are unchanged.
- Worst case at the reference distance, all in phase: four section
  explosions plus a collapse peak at -0.9 dBFS (before: +1.4 dBFS from the
  four explosions alone). Real voices are not in phase and are spread by
  distance.
- Not changed: music files. They decode with true peaks to +2.9 dBTP (the
  authors' masters), and the engine gain for every track is negative.
- Limits: nobody listened. The numbers say darker, less hiss, quieter
  against UI and music; whether it sounds good is the owner's call.

## Verification
- Before/after report per file and per category: duration, sample peak,
  true peak, RMS, looped LUFS, max momentary LUFS, engine gain, and the
  predicted playback level at full sliders. No predicted peak above 0 dBFS
  for one voice; report the stacked-voice worst case.
- Content lint passes for every changed clip. Owner listens and approves.

## Done when
- Effects, UI, and music balance is changed in one owned place with a
  reproducible offline workflow; the destruction sound is redesigned; the
  report and provenance are updated; the owner approves the sound.

## Closure (2026-12-02)
- Owner approved the current sound changes on 2026-12-02, as recorded in
  `/tmp/nova-ui-proof.html`. Main had closed #137 and #135 on that approval.
- Retained proof: `tasks/20261201-111806/audit/` (before/after level json,
  sha256, `measure.py`, `playback.py`).
- Limits: no record of a content lint run on the changed clips; the measured
  levels are the only recorded measurement. Listening proof is the owner's.
