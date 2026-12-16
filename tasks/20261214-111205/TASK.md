# Show contact status and closing speed on the Map

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## Decisions

- Show contact identity as `Faction / Ship` or `Faction / Station`, with no former-role prose and no duplicate Relation text. Use actual identity fields, not display-string parsing.
- In Map details, show `Status: Live` or `Status: Wreck` for known live contacts, not a Wreck badge. Keep Distance. Show Closing or Opening only with live motion data. Keep the approved mock behavior for unloaded stations: omit Status and motion.
- Keep held-job details separate from the hull heading. Stack Job (code, kind, state) and the objective text on separate lines. Preserve reward, hand-in information and actions.
- Keep the locked HUD layout and cues; separate status from identity. In the Inventory Target picker show only the slash-separated identity. Audit other shared name consumers.

## Design and verification

- Save the revised before/after mock as [Map contact details](map-contact-details.html). Reconstructed before panels are design references, not new runtime evidence.
- Verify actual Map, lock HUD, and Inventory at wide and narrow sizes in startup-silent isolated Xvfb. Include a live ship, wreck, held-job target, and loaded and unloaded stations. No gameplay, targeting, discovery, or save change.

## Accepted limitations

- A hired ship reads its plain name after a Load. The saved fleet record keeps no hull identity, and its assignment keeps the run, not the worker type. The owner accepted the plain name for now: no save format change.
- An encounter ship (hail caller, ambush raider, derelict find) keeps its plain name. Its saved record holds no civilization.
- At 1024x768 the Ships table clips the Ship column: a hired ship reads `Renpra / Civi` and its HIRED tag does not show. Where and Cargo also overlap at this width.
- The owner accepted the proof report and the limitations above. Report: `/tmp/claude-1000/n786/report.html` (temporary, outside the repository).
