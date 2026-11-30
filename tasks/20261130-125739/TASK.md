# Switch hands over full control of any owned hull

- STATUS: CLOSED
- PRIORITY: 36
- TAGS: v0.19.0

## User facts
- Owner, 2026-11-30, after the station helm landed (492b73ce2): "when I
  switch to a station or another ship I should be able to see the catalog
  and "craft"/"place" sections on the thing I control now; I should also be
  able to "fly" the station (at least using RCS) and I should be able to
  "take over" the guns, basically just swap the control over, don't keep
  the controller on the old ship, I don't want to use my guns of the old
  ship!!"
- Owner, 2026-11-30: "if a ship is docked to the station I am docked to I
  can also switch to it; the idea is to be able to call ships back to the
  station, dock them to the station, switch to them and modify them in the
  catalog editor"; "**AGAIN** stations and ships are the same thing just
  that stations cannot have thrusters".
- Owner, 2026-11-30: "i said its the fucking same thing" - no station-keyed
  figure, cap, rate or limit; a station flies as a ship with no Thruster.
- Original ask (2026-11-30): "you should be able to "swap" to a station if
  you own it; that way you should be able to "refit" with catalog items a
  station (e.g add sections to it)".

## Decisions
- Spec: sections 3 to 8 of
  `tasks/20261130-091537/DESIGN-research-and-station-switch.html`
  (version 7), decisions 23 to 33 and slice 5b (which absorbs slice 6,
  station refit). Decision 27 is the owner's: one flight path and one RCS
  rate for every hull. The rest awaits approval.

- Approved 2026-11-30 by the owner: "switch hands over full control
  sounds good", "the rest sounds good" - decisions 23 to 34 of spec
  version 7, with 27 as the owner decided (one flight path) and 32 as an
  existing feature.

## Agent findings
- Slice 5 landed a "helm" that keeps `PlayerSpaceshipMarker` on the docked
  ship (`StationHelm`, `ShipSubjectType::Station`, `SavedPlayer.
  station_helm`). All of it dies here.
- `PlayerSpaceshipMarker` has 426 references in 130 files.
- `PointDefenseMount` is never removed and turret bindings are set at
  spawn only, so the swap must move both.

## Delivery
1. One Switch for every hull: marker, controller, bindings, PD mounts,
   `WorldObserver`, escort leader move; the hull left keeps its terms.
2. Switch between hulls docked to each other or at one station.
3. Flight: RCS and turning on any controlled hull at `rcs_accel`; the
   keeper stands down; `station_rcs_accel` dies.
4. Guns: the controlled hull's; the old hull's go cold or back to its AI.
5. Catalogue, Craft and Place on the controlled hull, one site rule; a
   station pays from its own books.
6. Save names the controlled hull; delete the helm and its save field.

## Verification
- ECS tests named in slice 5b; `save_continuity` with a station under
  control (zero diff); `station_switch_sandbox` rewritten to the swap;
  frames in both themes.

## Done when
- The core loop plays: dock a ship at a station, Switch to it, refit it,
  Switch to the station, fly it by RCS with its guns, Switch back.
