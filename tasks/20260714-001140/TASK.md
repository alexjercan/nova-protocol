# Gamepad navigation, and a real playthrough on hardware

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog,input,gamepad,wontdo

Rescoped 2026-08-31 for v0.13.0. The mobile virtual pad (old Part B) split
to `20260831-145917` and stays backlog, so its layout targets interactions
proven with a pad first. This task is the gamepad, and the point is a REAL
gamepad in hand - the pad support so far shipped against the harness, not
against hardware. The settled surface this task waited for exists:
v0.12.0 landed the editor rework and the settings rebinding
(`20260824-120527`). Current-state audit:
`tasks/20260815-231945/INPUT-AND-PROCESS.md` (it corrects this task's
older stale paths: the flight rig is
nova_ship/src/input/player/flight_rig.rs, the HUD crate is nova_hud).

## Part A - Gamepad navigation for menus and the editor

Make the whole out-of-cockpit UI operable with a gamepad (no mouse):

- Menus (main menu + ESC pause menu, `nova_menu`): directional focus
  movement (D-Pad / left stick), confirm (South), back/cancel (East), with a
  visible focus ring.
- Editor (`nova_editor`): navigate the gallery and rail, place and rebind
  sections, trigger play-test from the pad.
- Prefer Bevy's UI focus/navigation primitives if they fit; otherwise a
  small focus-ring + gamepad-driven focus system.
- The existing raw pad reads are inventoried in INPUT-AND-PROCESS.md
  section 5 (pause Start, HUD Select, editor L3, placement capture, NOVA OS
  RightThumb/Start). They should be registry actions (`20260820-174148`,
  landed v0.12.0) or documented fixed chords.

## Part B - The hardware playthrough

With a physical pad plugged in, play the game end to end: boot, navigate
the menus, rebind in settings, build in the editor, fly a campaign
chapter, pause, quit. Fix what the harness never caught - dead zones,
stick response, chord conflicts, focus traps, prompts that show keyboard
glyphs to a pad player.

- Record the playthrough findings with this task; each fix is evidence.
- Record which pad(s) were tested.

Done when: the menus and the editor are fully operable with a gamepad, a
full hardware playthrough completes without touching the keyboard, and
the findings list is closed or explicitly deferred.

## Scheduling

Pulled onto the v0.14.0 board on 2026-09-09 because a Steam page draws pad and
Deck players, then returned to the backlog by owner decision on 2026-09-18. The
initial release does not claim full controller support. Part A (menu and editor
navigation) and Part B (the hardware playthrough) both remain in scope when the
task is scheduled again; Part B is the deliverable that matters for a later
Steam build.

Known before the playthrough starts, from the v0.13.0 review
(`20260905-231735`, group I, "NOT fixed - a gamepad binding collision"):
`default_binds` gives `SectionKind::Torpedo` `GamepadButton::LeftTrigger2`
(`crates/nova_editor/src/.../placement.rs`) and `camera_bindings`'
`combat_stance` ("Raise Weapons") holds the same button
(`crates/nova_ship/src/input/bindings.rs`). On a pad, pulling L2 raises the
weapons AND fires the tubes. The arena test
`no_arena_weapon_binding_lands_on_a_key_the_flight_rig_spends` cannot see it
because `flight_rig_reserved_sources` is derived from `flight_bindings()`
only. Decide the pad layout, fix the collision, and extend that test to
cover `camera_bindings()` too.

## v0.15.0 scheduling and cut

Pulled back onto the board at priority 50 on 2026-09-21 by owner decision, in
epic `20260921-231507`. On 2026-10-06, the release proceeds without a hardware
pad playthrough or full menu/editor gamepad navigation. This task is cut from
v0.15.0, remains OPEN on the backlog, and the game does not claim full pad
support. Both parts stay in scope when rescheduled. The findings from Part B
are what `20260831-145917` (mobile virtual pad) waits on.

## Deferred from the contextual key row (2026-11-11, task 20261111-122531)
- DOCK (`D`) and HELM (`H`) have no pad button: every face button, bumper,
  trigger, thumb and D-pad direction is taken (`crates/nova_ship/src/input/bindings.rs`,
  `crates/nova_interface/src/bindings.rs`, scenario advance on DPadDown in
  `crates/nova_scenario/src/loader/lifecycle.rs:701-721`). Needs a pad layout
  decision (a chord, or a button moved off a maneuver) before a binding.
- Section defaults collide with pad rig buttons: torpedo LT2 is also
  `combat_stance` (`crates/nova_editor/src/placement.rs:234`), railgun R3 is
  also `interface_toggle` (`placement.rs:235`). `flight_rig_reserved_sources`
  reads `flight_bindings` only, so neither is refused at lint. Widen the
  reservation to camera and `Always` interface sources once the defaults
  have somewhere else to go.
