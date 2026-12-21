# Add Steam and local achievements

- STATUS: OPEN
- PRIORITY: 0
- TAGS: backlog

## User facts
- Add achievements with Steam integration when built with the Steam feature enabled.
- Builds without the Steam feature must still award and persist achievements locally. Non-Steam targets must not need the Steam SDK or client.

## Design to settle
- Define the first achievement set and its unlock conditions.
- Decide how Steam-enabled builds handle offline play, unavailable Steam services, and any reconciliation with local progress.

## Done when
- With Steam enabled, earning a test achievement unlocks the corresponding Steam achievement. Repeating the trigger does not award it twice.
- Without Steam enabled, earning the same achievement records it locally, and it remains unlocked after restarting the game without Steam.
- A non-Steam build compiles and runs without Steam dependencies.
