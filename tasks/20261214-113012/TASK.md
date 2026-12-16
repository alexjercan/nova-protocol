# List charted stations in Map sector details

- STATUS: CLOSED
- PRIORITY: 100
- TAGS: v0.19.0

## Approved design

See [Sectors Stations before/after mock](sectors-stations.html). The owner approved this design for v0.19.0. Start after Map contact details (20261214-111205) are implemented and verified.

## Delivery

- In Map > Sectors, selecting a sector shows its charted stations above the existing Jobs rows. Hide Stations when there are no charted stations. Do not list ships or reveal undiscovered stations.
- Each station row shows its icon in the existing relation color, its STN code, and its name when known. Show only the code as text if the name is unknown.
- Clicking a station row selects the same station and opens the same detail as clicking its map chip. Neither starts flight. Preserve the existing Go to action, eligibility, and map-chip behavior.

## Done when

- Wide and narrow game views match the approved layout, including a sector with no charted stations and a station with no known name.
- Real input proves both clicks select the same station without starting flight. Verify the separate Go to action and unchanged Jobs. Use isolated Xvfb with silent audio from startup.

## Accepted evidence

- The owner accepted `/tmp/claude-1000/n788/report-standalone.html` (local proof). Isolated real-input runs at 1600x900 and 1024x768 verified row and chip selection parity, separate Go to, code-only unknown names, and no Stations block in an empty sector. All 12 sandbox smoke checks and 56 focused Map tests passed.
- There is no pre-change runtime frame of Jobs. The sandbox smoke verified the Jobs navigation. No new Back to sector control was added.
