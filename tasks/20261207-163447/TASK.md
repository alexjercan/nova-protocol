# Polish New Game World Setup and Role Selection

- STATUS: CLOSED
- PRIORITY: 65
- TAGS: v0.19.0

Initial Role Selection polish is implemented in `480ff316f`. The owner
approved the following additions after reviewing the proof:

- Use mock A: a compact legend inside the World Setup chart frame.
- Use mock C: an expanded ship visual with callouts anchored to the ship.
  Omit the Technical details section.
- Show starting bonuses as visual elements with prose on hover. Keep fitted
  equipment distinct from research grants.
- Shorten objective labels and hide reward amounts on this screen. Keep the
  sequence, completion rules, and payouts. Keep the rest of Role Selection.

## Verification

Local report: `/tmp/claude-1000/nova-651/report.html`. All six roles and both
setup steps were checked at 1920x1080 (100%) and 960x720 (150%) on isolated
Xvfb. Seed edit, Randomize, chart controls, Back and Create worked. Create
stayed visible while details scrolled. All 14 focused menu tests passed;
base content lint found no issues and generated RON matched the builders.
Objective wording was checked against the predicates, not by playing through
payouts. The report includes the optional preview and legend mock.

Follow-up proof: `/tmp/claude-1000/nova-651-followup/report.html`. Both themes
and both sizes were checked. The expanded preview tracks fitted parts and
restores role, focus and scroll on close. Close, Escape, Back, wheel isolation
and Create were checked. The 14 World Setup and 8 Load tests passed. Gamepad,
web, and modded layouts were not tested.

## User facts

- Preserve World Setup (1/2): world name, editable seed, randomize, and the initial sectors preview. Consider a compact legend in the preview without crowding the page.
- Simplify Role Selection (2/2). Drop standalone Length, Sections, Weapons and Drives rows; keep the ship preview. Use **thrusters**, not **drives**, in this UI. Keep starting credits and avoid repeating the role description below the preview.
- Show starting cargo as item icons with `xN` counts. Keep large cargo lists bounded and scrollable if needed. Show role bonuses, including starting research where granted; do not imply an absent bonus.
- Describe actual starting objectives rather than milestone keys. Consider showing the whole sequence, not just the first objective. Review shared in-game milestone labels too; examples of the desired wording are “Neutralize 3 ships” and “Buy a station,” where those are the actual requirements.

## Preview design context

- Mock up an affordance on the rotating preview that opens a larger ship view. Consider compact weapon and thruster counts on the preview and anchored callouts for weapons, thrusters, intake, and docking ports in the expanded view. Keep technical detail optional.
- Audit authored cargo, credits, role grants, milestones, and preview markers before choosing final labels, ordering, and empty states. This is presentation work, not a balance change.

## References

- World Setup: `/home/alex/Pictures/Screenshots/20261207_162657.png`
- Role Selection: `/home/alex/Pictures/Screenshots/20261207_162718.png`

## Done when

- The approved design keeps World Setup usable and makes starting cargo, credits, bonuses, and objectives clear across all roles; long content does not move or hide Create.
- Preview navigation, Back, Create, and world seed controls still work. Verify both steps and the reviewed preview design with isolated Xvfb captures at full size and narrow/high-scale layouts. Never capture on DISPLAY=:0.
