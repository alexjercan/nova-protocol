# Plan paths around ships and stations

- STATUS: CLOSED
- PRIORITY: 32
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-30: "when planning ship path take into account other
  ships + stations not only asteroids/planets".
- Owner rule: stations and ships are the same thing.

## Agent findings (read-only map, 2026-11-30)
- Only `BodyRadius` bodies (rocks, planets) are obstacles; ships and
  stations are excluded on purpose (`flight/autopilot.rs:366-371`,
  `hull_radius.rs:37-42`). Player GOTO, AI legs, the Map/HUD GOTO line and
  DOCK leg A never avoid hulls. Only escort formation avoids hulls
  (`follow.rs:357-389`).
- Planners: `plan_leg` and `search_leg` in `flight/navigation.rs`;
  prediction freezes obstacles at the seed (`prediction.rs:343-345`).
- Size source: `HullEnvelopeRadius` about the live centre of mass.

## Decisions
- Proposed, not approved: every hull is an obstacle sized by its envelope,
  same `avoid_margin` as rocks; exclude the mover's assembly, the target
  and hulls docked to it, the leader and escorts, torpedoes; live snapshot
  per tick, ballistic hulls in the prediction; wrecks count; a fixed-hand
  side for head-on meetings.
- Approved 2026-11-30 by the owner ("the rest sounds good"): the
  proposal above as written.

## Delivery
1. One obstacle source for rocks and hulls; one exclusion filter used by
   GOTO, DOCK, the prediction and formation.
2. Formation sizes hulls by envelope.
3. Update the docs that say hulls are never detoured.

## Verification
- ECS tests in `flight/tests/detour.rs` and `dock.rs` (station on the leg,
  parked ship, target never detoured, leader ignores escorts, prediction
  bends round a station); a small Xvfb example judged on minimum daylight.

## Done when
- GOTO lines and AI legs route round ships and stations, and docking at a
  busy station still completes.
