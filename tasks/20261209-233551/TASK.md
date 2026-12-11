# Investigate the missing Research tab

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog

## Blocker
Research opened in Open World New Game and Load on the restored checkout, and could start without an owned station. The reported disappearance did not reproduce. The global Research commit is not a confirmed fix.

## Resume when
An affected scenario, build, save, or exact steps are available. Reproduce in a disposable profile; trace the owning InterfaceFeatures gate and change it only if a regression is confirmed. Do not require station ownership.

## Outcome

The owner reports it fixed. Open World New Game and Load showed the tab and
started research without an owned station. Limit: never reproduced, so the
cause is unknown and no commit is credited. Reopen on an affected case.
