# AI patrol stalls on a waypoint buried in a body clearance

- STATUS: CLOSED
- PRIORITY: 90
- TAGS: v0.19.0

## User facts
- Owner decision, 2026-12-01 (relayed by main): fix the menu weave stall in
  menu content only (task 20261201-111808). Track the shared patrol fault
  here as an OPEN task. Do not implement a shared fix without a decision.

## Agent findings (reproduced in the menu weave, run `weave-c1`)
- The patrol gate measures the AUTHORED waypoint: arrival radius = rest
  radius + `waypoint_slack` (`crates/nova_ship/src/input/ai/passive.rs:205,223`).
- The GOTO planner moves a goal that sits inside a body's clearance out to
  the clearance edge before it flies the leg
  (`crates/nova_ship/src/flight/navigation.rs:149-162` `goal_outside`,
  called at `navigation.rs:220`; obstacles and policy at
  `crates/nova_ship/src/flight/autopilot.rs:2136-2143`).
- The autopilot completes at the moved goal. The gate still sees the ship
  outside its radius and engages the same GOTO again
  (`passive.rs:243-252`). The route never advances.
- Repro (menu weave, HEAD 8edac0709, sandboxed Xvfb, real controller, 300 s):
  the tug advanced 0 -> 1, then engaged GOTO waypoint 1 524 times in about
  200 s. Each engage: goal (73.3, -50, 82.3) u, ship fixed at
  (63.69, -26.22, 85.31) u, distance 25.8 u, gate 21.4 u. The ship stood
  46.1 u from a rock of radius 10.3 u with clear clearance 36.4 u, i.e. on
  the clearance edge. Frames at 32 s, 98 s and 175 s are identical.
- Any AI patrol, escort or authored waypoint inside about
  `body radius + hull radius + avoid margin + hysteresis` of a sized body
  stalls the same way. The menu fix moves its marks; other content is not
  audited.

## Open decision
- B1: the gate measures the planner's adjusted goal (the same
  `goal_outside` result), so a buried mark counts as reached at its
  clearance edge. Needs the adjusted goal exposed to the passive routine.
- B2: the patrol advances when its GOTO completes (autopilot completion
  event), not on a separate distance gate.
- B3: lint fails an authored waypoint inside a static body's clearance.
  Does not cover scattered or moving bodies.
- Owner chooses. Each changes every AI patrol; none is implemented.

## Verification
- Named gate: a patrol with a waypoint buried in a rock clearance advances
  past it with the real controller, shown in a disposable or asserted run.

## Closure
- Closed at the owner's request without a shared patrol fix. The stall was
  reproduced in the menu weave and avoided there by moving its waypoints.
  Shared patrol behavior is unchanged; buried waypoints can still stall it.
