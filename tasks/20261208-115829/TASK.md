# Simplify Map Local and Sectors UI

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: v0.19.0

## User feedback (verbatim)

```text
1. Map/Local
- I selected one station "STN-1"; in the side panel details I can see "<icon> STN-1 <name> STATION * Living" let's keep only "<icon> STN-1 <name>" mainly because you know it's a station allied from the icon
- I can also see the visual image, the sector (remove), distance (keep!), route (remove), standing (remove), found (remove), bearing (remove) -> here i want to see only the distance and relation
- "OPEN IN" I would say is uselss in map view, let's remove it for now for all cases (both stations, ships, planets etc anything that has it)
- I selected a ship "ALLY-3"; I can see the same stuff (almost) at the top I see "<icon> ALLY-3 <name> ALLY" let's keep only "<icon> ALLY-3 <name>" mainly because you can see it's an ally from the icon
- then I see the image, and below I see distance and bearing -> I would keep only the distance
- extra: would be useful to have a "chip" that adds "NEUTRALIZED" maybe in the top row where the name is, if the ship is neutralized + also maybe something like "WRECK" or just "NEUTRALIZED" still if it's a derelict - I think I would go with neutralized for the second case JSUT BECAUSE it adds less words for the player to "know" ("ah it's just a neutralized/wrecked ship" is simpler to have one word for any ship that is in neutralized state)
- I selected own ship, I should see "<icon> SELF <name>" and no reason to show distance, it's zero but sure, we can keep it to keep the details consistent
- add a keybind for "Reframe" + also include hints for Q/E and R/F rotation
2. Map/Sectors
- when I switch between local vs sectors let's make sure the keybind hints do NOT change size/shape, what happens right now is that "C Local" and "C Sectors" has different width so it makes the text move, make it such that the width are constant to the max width of the keybind (C Sectors) that way it won't move the other keybinds
- make the colors in sectors for the visited sectors more obvious to what they are, if it's a dense asteroid sector make it a color that is more visible, right now it's to bland/dead
- the sectors should focus on showing: stations -> allies, neutral, enemy (blue, white/grey, red) -> dead station *NO* that's just a neutral station basically;
- still sectors: JOB is ok, but only for the JOBS you are assigned, not available, like in this sector you still have a job that could be fine
- not visited is fine in terms of color; I would just change the color to "visited" that's just a mostly empty sector, "asteroids" a sector that is mostly asteroids, "planet" a sector that has mostly planets -> so you can see planet dense vs asteroid dense vs sparse, but that's kind of it, then you can see stations that are in a sector on top with color for ally/neutral/enemy
- side panel with no selection: don't show OBJECTIVES, don't show RELATION, with no selection it should be empty;
- side panel select sector: show the icon/image with the density just like now, no need for "SECTOR" chip at the top, just coords and type; and in the details keep only "Distance", no need for "visited" or "route"
- side panel select jobs -> you shouldn't be able to select jobs, it just selects the sector so basically selecting something selects just the sector
- side panel select sector: should show the jobs - you see just like now the list of jobs that are in that sector assigned to you
- so the "jobs" icon on the sector is more of a "notification" that there are jobs in that sector
- side panel select station -> it works exaclty like the select station on the map
```

## Done when

- Local uses the reduced station, ship and SELF detail layouts above. No target type shows OPEN IN. Reframe and rotation bindings are discoverable in the hints.
- Local/Sectors switching does not move adjacent hints. Visited sparse, asteroid and planet sectors are distinct, with station relation colors above them and no separate dead-station class.
- Sectors has an empty detail panel without selection. JOB markers select their sector and show only assigned jobs; selecting a station uses Local station details.
- Verify both views with inspected 1920x1080 scale-1 captures through the isolated X runner, never DISPLAY=:0. Check active bindings, selection and filtering as well as appearance.

## Acceptance

The owner accepted the isolated report at `/tmp/claude-1000/map-proof/index.html`.
The report covers the empty detail panel, assigned-job sector picks, visited
classes, station colors, and active input hints. The later approved Sectors
station detail omits Relation; Local retains it. Distance is to the station
in Local and to the sector center in Sectors. Local commits `0fb56d272` and
`11fddb55b` contain the implementation. Archived news media were not rerun.
